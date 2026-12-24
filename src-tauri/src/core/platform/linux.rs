// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Linux: drives from the mount table, and the trash as freedesktop.org
//! describes it, so file managers show and restore what Roomier put there.
//! https://specifications.freedesktop.org/trash-spec/

use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::os::fd::BorrowedFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::{self as sys, AtFlags, StatxAttributes, StatxFlags};

use super::unix::{Seen, UNLIMITED, look, move_new};
use super::*;

fn seen(s: &sys::Statx) -> Seen {
    Seen {
        dev: (s.stx_dev_major << 20) | (s.stx_dev_minor & 0xF_FFFF),
        ino: s.stx_ino,
        mode: u32::from(s.stx_mode),
        uid: s.stx_uid,
        links: s.stx_nlink,
        size: s.stx_size,
        blocks: s.stx_blocks,
        secs: s.stx_mtime.tv_sec,
        nanos: i64::from(s.stx_mtime.tv_nsec),
        mount: s.stx_attributes.contains(StatxAttributes::MOUNT_ROOT),
        remote: false,
    }
}

pub fn look_at(dir: BorrowedFd, name: impl AsRef<Path>) -> io::Result<Seen> {
    let how = AtFlags::SYMLINK_NOFOLLOW | AtFlags::NO_AUTOMOUNT;
    Ok(seen(&sys::statx(
        dir,
        name.as_ref(),
        how,
        StatxFlags::BASIC_STATS,
    )?))
}

pub fn look_open(fd: BorrowedFd) -> io::Result<Seen> {
    let how = AtFlags::EMPTY_PATH;
    Ok(seen(&sys::statx(fd, c"", how, StatxFlags::BASIC_STATS)?))
}

/// Only macOS shows its data drive in two places.
pub fn is_mirror(_: &Path, _: &OsStr) -> bool {
    false
}

struct Mount {
    at: PathBuf,
    /// Part of the file system that is mounted; `/` for all of it.
    part: String,
    dev: String,
    kind: String,
    source: String,
}

fn unescape(s: &str) -> OsString {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let code = b
            .get(i + 1..i + 4)
            .filter(|_| b[i] == b'\\')
            .and_then(|d| std::str::from_utf8(d).ok())
            .and_then(|d| u8::from_str_radix(d, 8).ok());
        out.push(code.unwrap_or(b[i]));
        i += if code.is_some() { 4 } else { 1 };
    }
    OsString::from_vec(out)
}

fn mounts(table: &str) -> Vec<Mount> {
    table
        .lines()
        .filter_map(|l| {
            let (left, right) = l.split_once(" - ")?;
            let mut a = left.split(' ').skip(2);
            let (dev, part, at) = (a.next()?, a.next()?, a.next()?);
            let mut b = right.split(' ');
            Some(Mount {
                at: unescape(at).into(),
                part: part.to_owned(),
                dev: dev.to_owned(),
                kind: b.next()?.to_owned(),
                source: b.next()?.to_owned(),
            })
        })
        .collect()
}

const NETWORK: &[&str] = &[
    "nfs",
    "nfs4",
    "cifs",
    "smb3",
    "ceph",
    "glusterfs",
    "9p",
    "fuse.sshfs",
    "fuse.rclone",
    "davfs",
];

/// Drives a person would recognise: no pseudo file systems, no snaps, no boot
/// partitions, no second mounts of the same thing.
fn wanted(all: Vec<Mount>) -> Vec<Mount> {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<Mount> = all
        .into_iter()
        .filter(|m| {
            let net = NETWORK.contains(&m.kind.as_str());
            let disk = m.source.starts_with("/dev/") || m.kind == "zfs";
            let whole = m.part == "/" || m.kind == "btrfs";
            m.at == Path::new("/")
                || ((net || disk)
                    && whole
                    && m.kind != "squashfs"
                    && !["/boot", "/efi", "/snap", "/var/lib", "/var/snap", "/etc"]
                        .iter()
                        .any(|p| m.at.starts_with(p)))
        })
        .filter(|m| seen.insert((m.dev.clone(), m.part.clone())))
        .collect();
    out.sort_by(|a, b| a.at.cmp(&b.at));
    out
}

pub fn volumes() -> Vec<Volume> {
    let table = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    wanted(mounts(&table))
        .into_iter()
        .filter_map(|m| {
            let s = sys::statvfs(&m.at).ok()?;
            let outside = m.at.starts_with("/media") || m.at.starts_with("/run/media");
            Some(Volume {
                label: match m.at.file_name() {
                    Some(n) => n.to_string_lossy().into_owned(),
                    None => "System".into(),
                },
                total: s.f_blocks * s.f_frsize,
                free: s.f_bavail * s.f_frsize,
                kind: if NETWORK.contains(&m.kind.as_str()) {
                    VolumeKind::Network
                } else if m.kind == "iso9660" || m.kind == "udf" {
                    VolumeKind::Optical
                } else if outside {
                    VolumeKind::Removable
                } else {
                    VolumeKind::Fixed
                },
                file_system: m.kind,
                root: m.at,
            })
        })
        .collect()
}

pub fn protected() -> Vec<Protected> {
    let mut out = Vec::new();
    let mut add = |path: Option<PathBuf>, whole_tree, reason| {
        if let Some(path) = path {
            out.push(Protected {
                path,
                whole_tree,
                reason,
            });
        }
    };
    let data = dirs::data_dir();
    let config = dirs::config_dir();
    let below = |d: &Option<PathBuf>, s: &str| d.as_ref().map(|d| d.join(s));
    add(
        below(&data, "Trash"),
        true,
        "This is the Trash. Empty it in your file manager.",
    );
    for s in ["keyrings", "kwalletd", "gnome-shell"] {
        add(below(&data, s), true, "Your desktop needs this folder.");
    }
    for s in ["dconf", "systemd", "autostart"] {
        add(below(&config, s), true, "Your desktop needs this folder.");
    }
    add(
        dirs::home_dir().map(|h| h.join(".local")),
        false,
        "Programs keep their data here.",
    );
    out
}

/// One trash folder.
struct Can {
    dir: PathBuf,
    /// Set for a trash at the top of a drive, whose records are relative to it.
    top: Option<PathBuf>,
}

fn me() -> u32 {
    rustix::process::geteuid().as_raw()
}

/// The highest folder on the same mount.
fn top_of(path: &Path) -> io::Result<PathBuf> {
    let mut at = path.parent().unwrap_or(path);
    let dev = look(at)?.dev;
    while let Some(up) = at.parent() {
        if look(at)?.mount || look(up)?.dev != dev {
            break;
        }
        at = up;
    }
    Ok(at.to_path_buf())
}

/// The trash folders that may take `path`, best first.
fn cans(path: &Path) -> io::Result<Vec<Can>> {
    let dev = look(path)?.dev;
    let mut out = Vec::new();
    if let Some(data) = dirs::data_dir() {
        let near = data
            .ancestors()
            .find_map(|p| look(&p.canonicalize().ok()?).ok());
        if near.is_some_and(|s| s.dev == dev) {
            out.push(Can {
                dir: data.join("Trash"),
                top: None,
            });
        }
    }
    let top = if look(path)?.mount || path.parent().is_none() {
        path.to_path_buf()
    } else {
        top_of(path)?
    };
    // A shared folder made by the administrator counts only if it is safe.
    let shared = top.join(".Trash");
    if look(&shared).is_ok_and(|s| s.is_dir() && s.mode & 0o1000 != 0) {
        out.push(Can {
            dir: shared.join(me().to_string()),
            top: Some(top.clone()),
        });
    }
    out.push(Can {
        dir: top.join(format!(".Trash-{}", me())),
        top: Some(top),
    });
    Ok(out)
}

/// Make sure a trash folder exists, is really a folder and is ours.
fn own_folder(path: &Path) -> io::Result<()> {
    match std::fs::DirBuilder::new().mode(0o700).create(path) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let s = look(path)?;
    if s.is_dir() && s.uid == me() {
        Ok(())
    } else {
        Err(io::Error::other("the Trash folder is not safe to use"))
    }
}

pub fn bin_state(path: &Path) -> BinState {
    let usable = |c: &Can| {
        if look(&c.dir).is_ok() {
            return look(&c.dir).is_ok_and(|s| s.is_dir() && s.uid == me())
                && sys::access(&c.dir, sys::Access::WRITE_OK).is_ok();
        }
        c.dir
            .ancestors()
            .skip(1)
            .find(|p| p.exists())
            .is_some_and(|p| sys::access(p, sys::Access::WRITE_OK).is_ok())
    };
    if cans(path).is_ok_and(|c| c.iter().any(usable)) {
        BinState::On {
            capacity: UNLIMITED,
            used: 0,
        }
    } else {
        BinState::Off
    }
}

pub fn recycle(path: &Path) -> io::Result<PathBuf> {
    let mut last = io::Error::other("this drive has no Trash");
    for can in cans(path)? {
        match put(&can, path) {
            Ok(p) => return Ok(p),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn put(can: &Can, path: &Path) -> io::Result<PathBuf> {
    if can.top.is_none()
        && let Some(up) = can.dir.parent()
    {
        std::fs::create_dir_all(up)?;
    }
    let (files, info) = (can.dir.join("files"), can.dir.join("info"));
    for d in [&can.dir, &files, &info] {
        own_folder(d)?;
    }
    let shown = match &can.top {
        Some(top) => path.strip_prefix(top).unwrap_or(path),
        None => path,
    };
    let record = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encode(shown.as_os_str().as_bytes()),
        local_time()
    );
    let name = path.file_name().unwrap_or_default().as_bytes();
    // Leaves room for a number and for ".trashinfo".
    let name = &name[..name.len().min(200)];
    for n in 1..10_000 {
        let mut as_name = name.to_vec();
        if n > 1 {
            as_name.extend(format!(".{n}").into_bytes());
        }
        let to = files.join(OsStr::from_bytes(&as_name));
        as_name.extend(b".trashinfo");
        let note = info.join(OsStr::from_bytes(&as_name));
        // Making the record first reserves the name, as the standard asks.
        let made = std::fs::File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&note);
        let mut f = match made {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let done = f
            .write_all(record.as_bytes())
            .and_then(|()| move_new(path, &to));
        match done {
            Ok(()) => return Ok(to),
            Err(e) => {
                let _ = std::fs::remove_file(&note);
                if e.kind() != io::ErrorKind::AlreadyExists {
                    return Err(e);
                }
            }
        }
    }
    Err(io::Error::other(
        "the Trash holds too many items with that name",
    ))
}

/// The record that belongs to an item in a trash folder.
pub fn record_of(bin_path: &Path) -> Option<PathBuf> {
    let files = bin_path.parent().filter(|p| p.ends_with("files"))?;
    let mut name = bin_path.file_name()?.to_owned();
    name.push(".trashinfo");
    Some(files.parent()?.join("info").join(name))
}

pub fn forget(bin_path: &Path) {
    if let Some(r) = record_of(bin_path) {
        let _ = std::fs::remove_file(r);
    }
}

pub fn can_look_in_bin(_: &Path) -> bool {
    true
}

fn encode(path: &[u8]) -> String {
    let mut out = String::with_capacity(path.len());
    for &b in path {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The standard wants the time on the wall, without a zone.
fn local_time() -> String {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    // SAFETY: both pointers are valid, and all-zero is a valid `tm`.
    let t = unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut t);
        t
    };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        t.tm_year + 1900,
        t.tm_mon + 1,
        t.tm_mday,
        t.tm_hour,
        t.tm_min,
        t.tm_sec
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_drives_people_know() {
        let table = "\
21 1 8:2 / / rw - ext4 /dev/sda2 rw
22 21 0:5 / /proc rw - proc proc rw
23 21 8:1 / /boot/efi rw - vfat /dev/sda1 rw
24 21 7:0 / /snap/core/1 ro - squashfs /dev/loop0 ro
25 21 8:17 / /media/ana/My\\040Disk rw - exfat /dev/sdb1 rw
26 21 8:2 /etc/x /data/x rw - ext4 /dev/sda2 rw
27 21 0:44 / /mnt/nas rw - nfs4 nas:/all rw
28 21 8:17 / /mnt/again rw - exfat /dev/sdb1 rw";
        let got: Vec<_> = wanted(mounts(table)).into_iter().map(|m| m.at).collect();
        let want = ["/", "/media/ana/My Disk", "/mnt/nas"];
        assert_eq!(got, want.map(PathBuf::from));
    }

    #[test]
    fn records_follow_the_standard() {
        assert_eq!(encode("/a b/ü%".as_bytes()), "/a%20b/%C3%BC%25");
        assert_eq!(local_time().len(), 19);
        assert_eq!(
            record_of(Path::new("/t/files/a.txt")),
            Some("/t/info/a.txt.trashinfo".into())
        );
        assert_eq!(record_of(Path::new("/t/elsewhere/a.txt")), None);
    }

    #[test]
    fn an_unsafe_trash_folder_is_refused() {
        let fx = crate::core::fixtures::Fixture::new();
        fx.dir("elsewhere");
        fx.junction("Trash", &fx.at("elsewhere"));
        assert!(own_folder(&fx.at("Trash")).is_err());
        let file = fx.file("a.txt", 10);
        let can = Can {
            dir: fx.at("Trash"),
            top: Some(fx.root().into()),
        };
        assert!(put(&can, &file).is_err());
        assert!(file.exists());
    }

    #[test]
    fn a_trash_on_another_drive_never_gets_a_copy() {
        // Shared memory is a drive of its own on every Linux system.
        let Ok(other) = tempfile::tempdir_in("/dev/shm") else {
            return;
        };
        let fx = crate::core::fixtures::Fixture::new();
        let file = fx.file("a.txt", 10);
        let can = Can {
            dir: other.path().join("Trash"),
            top: None,
        };
        assert!(put(&can, &file).is_err());
        assert!(file.exists());
        let left = |d: &str| std::fs::read_dir(can.dir.join(d)).unwrap().count();
        assert_eq!((left("files"), left("info")), (0, 0));
    }
}
