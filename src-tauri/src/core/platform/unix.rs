// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! What Linux and macOS have in common. The trash, the list of drives and the
//! protected folders differ and sit in `linux.rs` and `macos.rs`.

use std::ffi::{CStr, OsStr, OsString};
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use rustix::fs::{self as sys, AtFlags, Mode, OFlags, RenameFlags};
use rustix::io::Errno;

use super::*;
use crate::core::time::from_unix;
use crate::core::tree::flags;

#[cfg(target_os = "linux")]
use super::linux as here;
#[cfg(target_os = "macos")]
use super::macos as here;

/// Neither system limits its trash. Small enough to stay exact in JavaScript.
pub const UNLIMITED: u64 = 1 << 52;

/// Facts about one entry, read in a single call and never through a link.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    /// The drive. On macOS the system and data halves of one drive count as one.
    pub dev: u32,
    pub ino: u64,
    pub mode: u32,
    pub uid: u32,
    pub links: u32,
    pub size: u64,
    pub blocks: u64,
    pub secs: i64,
    pub nanos: i64,
    /// The top of something mounted, including a folder mounted a second time.
    pub mount: bool,
    /// Its content is in the cloud and would be fetched on reading.
    pub remote: bool,
}

impl Seen {
    pub fn kind(&self) -> sys::FileType {
        sys::FileType::from_raw_mode(self.mode as sys::RawMode)
    }
    pub fn is_dir(&self) -> bool {
        self.kind() == sys::FileType::Directory
    }
    fn mtime(&self) -> i64 {
        from_unix(self.secs, self.nanos)
    }
}

pub fn look(path: &Path) -> io::Result<Seen> {
    here::look_at(sys::CWD, path)
}

fn is_cloud(path: &Path) -> bool {
    let p = path.as_os_str().as_bytes();
    cfg!(target_os = "macos")
        && ["/Library/Mobile Documents/", "/Library/CloudStorage/"]
            .iter()
            .any(|s| p.windows(s.len()).any(|w| w == s.as_bytes()))
}

fn classify(seen: &Seen, name: &OsStr, mounted: bool, cloud: bool) -> u16 {
    let mut f = match seen.kind() {
        // Another drive must never be counted, entered or removed as if it
        // were a part of this one.
        sys::FileType::Directory if mounted => flags::DIR | flags::LINK | flags::MOUNT,
        sys::FileType::Directory => flags::DIR,
        sys::FileType::Symlink => flags::LINK,
        sys::FileType::RegularFile => 0,
        // Devices, pipes and sockets.
        _ => flags::SYSTEM,
    };
    if name.as_bytes().first() == Some(&b'.') {
        f |= flags::HIDDEN;
    }
    if cloud {
        f |= flags::CLOUD;
    }
    if seen.remote {
        f |= flags::ONLINE_ONLY | flags::CLOUD;
    }
    f
}

fn facts_from(seen: &Seen, flags: u16) -> Facts {
    Facts {
        flags,
        size: seen.size,
        mtime: seen.mtime(),
        file_id: seen.ino,
        volume_serial: seen.dev,
        links: seen.links,
    }
}

fn split(path: &Path) -> io::Result<(&Path, &OsStr)> {
    match (path.parent(), path.file_name()) {
        (Some(p), Some(n)) => Ok((p, n)),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "it is a whole drive",
        )),
    }
}

fn open_dir(path: &Path) -> io::Result<OwnedFd> {
    let how = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    Ok(sys::open(path, how, Mode::empty())?)
}

/// Move an entry to a name that must not exist yet. Never overwrites, never
/// copies, and fails if the new place is on another drive.
pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    move_new_at(sys::CWD, from.as_os_str(), sys::CWD, to.as_os_str())
}

fn move_new_at(a: BorrowedFd, from: &OsStr, b: BorrowedFd, to: &OsStr) -> io::Result<()> {
    match sys::renameat_with(a, from, b, to, RenameFlags::NOREPLACE) {
        // The file system cannot promise that itself, as with exFAT drives.
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => reserve_and_move(a, from, b, to),
        other => Ok(other?),
    }
}

/// Take the new name with an empty entry of our own, which fails if anything is
/// there, then move over that.
fn reserve_and_move(a: BorrowedFd, from: &OsStr, b: BorrowedFd, to: &OsStr) -> io::Result<()> {
    let is_dir = here::look_at(a, from)?.is_dir();
    if is_dir {
        sys::mkdirat(b, to, Mode::RWXU)?;
    } else {
        let how = OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::CLOEXEC;
        sys::openat(b, to, how, Mode::RUSR | Mode::WUSR)?;
    }
    sys::renameat(a, from, b, to).map_err(|e| {
        // Only what we just made, and only while it is still empty.
        if is_dir {
            let _ = sys::unlinkat(b, to, AtFlags::REMOVEDIR);
        } else if here::look_at(b, to).is_ok_and(|s| s.size == 0) {
            let _ = sys::unlinkat(b, to, AtFlags::empty());
        }
        e.into()
    })
}

/// A name nobody else uses, for the moment between the last check and the end.
fn private_name() -> OsString {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Relaxed);
    format!(".roomier-removing-{}-{n}", std::process::id()).into()
}

fn changed() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "it changed since the survey")
}

#[derive(Default)]
pub struct UnixPlatform;

impl Platform for UnixPlatform {
    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        path.canonicalize()
    }

    fn actual_location(&self, path: &Path) -> io::Result<PathBuf> {
        look(path)?;
        match split(path) {
            Ok((parent, name)) => Ok(parent.canonicalize()?.join(name)),
            Err(_) => path.canonicalize(),
        }
    }

    fn list(&self, path: &Path, _: &mut Vec<u64>, each: &mut dyn FnMut(Listed)) -> io::Result<()> {
        let dir = open_dir(path)?;
        let dev = here::look_open(dir.as_fd())?.dev;
        let cloud = is_cloud(&path.join("x"));
        for entry in sys::Dir::read_from(&dir)? {
            let entry = entry?;
            let raw: &CStr = entry.file_name();
            let name = OsStr::from_bytes(raw.to_bytes());
            if name == "." || name == ".." {
                continue;
            }
            let seen = match here::look_at(dir.as_fd(), Path::new(name)) {
                Ok(s) => s,
                // Gone since the listing began.
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            let mounted = seen.mount || seen.dev != dev || here::is_mirror(path, name);
            let plain = seen.kind() == sys::FileType::RegularFile;
            each(Listed {
                name: name.to_owned(),
                flags: classify(&seen, name, mounted, cloud),
                size: if plain { seen.size } else { 0 },
                alloc: if plain { seen.blocks * 512 } else { 0 },
                mtime: seen.mtime(),
                file_id: seen.ino,
            });
        }
        Ok(())
    }

    fn facts(&self, path: &Path) -> io::Result<Facts> {
        let seen = look(path)?;
        let (mounted, name) = match split(path) {
            Ok((parent, name)) => {
                let up = std::fs::canonicalize(parent).and_then(|p| look(&p))?;
                let apart = seen.mount || seen.dev != up.dev || here::is_mirror(parent, name);
                (apart, name)
            }
            Err(_) => (false, OsStr::new("")),
        };
        let mut f = facts_from(&seen, classify(&seen, name, mounted, is_cloud(path)));
        if seen.kind() != sys::FileType::RegularFile {
            f.size = 0;
        }
        Ok(f)
    }

    fn open_local(&self, path: &Path) -> io::Result<std::fs::File> {
        // Opening a pipe would otherwise wait for someone to write to it.
        let how = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let not_here = || {
            io::Error::new(
                io::ErrorKind::Unsupported,
                "the content is not stored on this computer",
            )
        };
        if look(path)?.kind() != sys::FileType::RegularFile {
            return Err(not_here());
        }
        let fd = sys::open(path, how, Mode::empty())?;
        let seen = here::look_open(fd.as_fd())?;
        if seen.remote || seen.kind() != sys::FileType::RegularFile {
            return Err(not_here());
        }
        Ok(fd.into())
    }

    fn volumes(&self) -> Vec<Volume> {
        here::volumes()
    }

    fn bin_state(&self, path: &Path) -> BinState {
        here::bin_state(path)
    }

    fn protected(&self) -> Vec<Protected> {
        const PERSONAL: &str = "This is one of your main folders. Remove items inside it instead.";
        const OWN: &str = "Roomier is running from here.";
        let mut out = here::protected();
        let personal = [
            dirs::home_dir(),
            dirs::desktop_dir(),
            dirs::document_dir(),
            dirs::download_dir(),
            dirs::picture_dir(),
            dirs::audio_dir(),
            dirs::video_dir(),
            dirs::public_dir(),
            dirs::cache_dir(),
            dirs::config_dir(),
            dirs::data_dir(),
            dirs::data_local_dir(),
        ];
        let mut add = |path: PathBuf, whole_tree: bool, reason: &'static str| {
            // Protect both the name people see and the place it leads to.
            if let Ok(real) = path.canonicalize()
                && real != path
            {
                out.push(Protected {
                    path: real,
                    whole_tree,
                    reason,
                });
            }
            out.push(Protected {
                path,
                whole_tree,
                reason,
            });
        };
        for p in personal.into_iter().flatten() {
            add(p, false, PERSONAL);
        }
        if let Some(home) = dirs::home_dir() {
            for keys in [".ssh", ".gnupg"] {
                add(home.join(keys), true, "Your personal keys are kept here.");
            }
        }
        for exe in [
            std::env::current_exe().ok(),
            std::env::var_os("APPIMAGE").map(PathBuf::from),
        ]
        .into_iter()
        .flatten()
        {
            add(exe, true, OWN);
        }
        out
    }

    fn downloads(&self) -> Option<PathBuf> {
        dirs::download_dir()?.canonicalize().ok()
    }

    fn recycle(&self, path: &Path) -> io::Result<PathBuf> {
        here::recycle(path)
    }

    fn can_look_in_bin(&self, bin_path: &Path) -> bool {
        here::can_look_in_bin(bin_path)
    }

    fn restore(&self, bin_path: &Path, original: &Path) -> io::Result<()> {
        move_new(bin_path, original).map_err(|e| {
            if cfg!(target_os = "macos") && e.kind() == io::ErrorKind::PermissionDenied {
                return io::Error::other(
                    "macOS keeps apps out of the Trash. Put it back in Finder, or give Roomier Full Disk Access in System Settings",
                );
            }
            e
        })?;
        here::forget(bin_path);
        Ok(())
    }

    fn delete_exact(&self, path: &Path, check: &dyn Fn(&Facts) -> bool) -> io::Result<()> {
        let (parent, name) = split(path)?;
        let before = self.facts(path)?;
        if !check(&before) {
            return Err(changed());
        }
        if before.flags & flags::MOUNT != 0 {
            return Err(io::Error::other("another drive is mounted there"));
        }
        let dir = open_dir(parent)?;
        let dir = dir.as_fd();
        if before.flags & flags::DIR != 0 {
            // Works on an empty folder only, so nothing inside can be lost.
            return Ok(sys::unlinkat(dir, name, AtFlags::REMOVEDIR)?);
        }
        // These systems delete by name, not by open file. Take the entry aside
        // first, so a file saved under the old name in this instant survives.
        let aside = private_name();
        move_new_at(dir, name, dir, &aside)?;
        let same = here::look_at(dir, Path::new(&aside)).is_ok_and(|s| {
            let kind = classify(&s, name, false, before.flags & flags::CLOUD != 0);
            let mut now = facts_from(&s, kind);
            if s.kind() != sys::FileType::RegularFile {
                now.size = 0;
            }
            check(&now)
        });
        let done = if same {
            sys::unlinkat(dir, &aside, AtFlags::empty()).map_err(io::Error::from)
        } else {
            Err(changed())
        };
        done.map_err(|e| match move_new_at(dir, &aside, dir, name) {
            Ok(()) => e,
            Err(_) => io::Error::other(format!(
                "it could not be removed and is now called {}",
                aside.to_string_lossy()
            )),
        })
    }
}
