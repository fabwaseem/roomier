// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! macOS: drives below `/Volumes`, and the Trash through the system's own call.

use std::ffi::OsStr;
use std::io;
use std::os::fd::BorrowedFd;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use objc2::rc::autoreleasepool;
use objc2_foundation::{NSFileManager, NSString, NSURL};
use rustix::fs::{self as sys, AtFlags};

use super::unix::{Seen, UNLIMITED};
use super::*;

/// The content of the file is in iCloud only (`SF_DATALESS`).
const DATALESS: u32 = 0x4000_0000;
/// Where macOS mounts the writable half of the system drive.
const DATA: &str = "/System/Volumes/Data";
/// Inode numbers of the two halves may be equal, so mark those of one.
const DATA_MARK: u64 = 1 << 62;

/// The numbers of the system half and the data half of the system drive.
fn halves() -> (i32, i32) {
    static HALVES: OnceLock<(i32, i32)> = OnceLock::new();
    *HALVES.get_or_init(|| {
        let dev = |p: &str| sys::lstat(p).map_or(0, |s| s.st_dev);
        (dev("/"), dev(DATA))
    })
}

fn seen(s: &sys::Stat) -> Seen {
    let (system, data) = halves();
    let on_data = s.st_dev == data && data != system;
    Seen {
        dev: if on_data { system } else { s.st_dev } as u32,
        ino: s.st_ino | if on_data { DATA_MARK } else { 0 },
        mode: u32::from(s.st_mode),
        uid: s.st_uid,
        links: u32::from(s.st_nlink),
        size: s.st_size.max(0) as u64,
        blocks: s.st_blocks.max(0) as u64,
        secs: s.st_mtime,
        nanos: s.st_mtime_nsec,
        mount: false,
        remote: s.st_flags & DATALESS != 0,
    }
}

pub fn look_at(dir: BorrowedFd, name: impl AsRef<Path>) -> io::Result<Seen> {
    let s = sys::statat(dir, name.as_ref(), AtFlags::SYMLINK_NOFOLLOW)?;
    Ok(seen(&s))
}

pub fn look_open(fd: BorrowedFd) -> io::Result<Seen> {
    Ok(seen(&sys::fstat(fd)?))
}

/// `/System/Volumes` shows the drive a second time.
pub fn is_mirror(parent: &Path, name: &OsStr) -> bool {
    parent == Path::new("/System") && name == "Volumes"
}

fn volume(root: PathBuf, label: String) -> Option<Volume> {
    let s = sys::statfs(&root).ok()?;
    let kind: Vec<u8> = s
        .f_fstypename
        .iter()
        .map(|c| *c as u8)
        .take_while(|c| *c != 0)
        .collect();
    let block = u64::from(s.f_bsize);
    Some(Volume {
        root,
        label,
        file_system: String::from_utf8_lossy(&kind).to_uppercase(),
        total: s.f_blocks * block,
        free: s.f_bavail * block,
        kind: if s.f_flags & libc::MNT_LOCAL as u32 == 0 {
            VolumeKind::Network
        } else {
            VolumeKind::Fixed
        },
    })
}

pub fn volumes() -> Vec<Volume> {
    let mut system = "System".to_owned();
    let mut out = Vec::new();
    for e in std::fs::read_dir("/Volumes")
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = e.file_name().to_string_lossy().into_owned();
        // The system drive appears here as a link to `/`.
        if std::fs::read_link(e.path()).is_ok_and(|to| to == Path::new("/")) {
            system = name;
        } else if e.file_type().is_ok_and(|t| t.is_dir()) && !name.starts_with('.') {
            out.extend(volume(e.path(), name));
        }
    }
    out.sort_by(|a, b| a.root.cmp(&b.root));
    let first = volume("/".into(), system);
    first.into_iter().chain(out).collect()
}

pub fn protected() -> Vec<Protected> {
    const NEEDS: &str = "macOS and your apps need this folder.";
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let lib = home.join("Library");
    let one = |path: PathBuf, whole_tree, reason| Protected {
        path,
        whole_tree,
        reason,
    };
    let mut out = vec![
        one(
            home.join(".Trash"),
            true,
            "This is the Trash. Empty it in Finder.",
        ),
        one(lib.clone(), false, NEEDS),
    ];
    for s in [
        "Accounts",
        "Containers",
        "Cookies",
        "Group Containers",
        "Keychains",
        "Mail",
        "Messages",
        "Preferences",
    ] {
        out.push(one(lib.join(s), true, NEEDS));
    }
    for s in ["Mobile Documents", "CloudStorage"] {
        out.push(one(lib.join(s), false, "Your cloud drives live here."));
    }
    out
}

pub fn bin_state(path: &Path) -> BinState {
    let local = sys::statfs(path).is_ok_and(|s| {
        s.f_flags & libc::MNT_LOCAL as u32 != 0
            // The system drive is read-only at its top, but not below.
            && (s.f_flags & libc::MNT_RDONLY as u32 == 0 || path == Path::new("/"))
    });
    if local {
        BinState::On {
            capacity: UNLIMITED,
            used: 0,
        }
    } else {
        BinState::Off
    }
}

/// `trashItemAtURL` moves the item or fails. It never deletes for good.
pub fn recycle(path: &Path) -> io::Result<PathBuf> {
    let text = path
        .to_str()
        .ok_or_else(|| io::Error::other("macOS cannot name it"))?;
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(text));
        let mut place = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, Some(&mut place))
            .map_err(|e| io::Error::other(e.localizedDescription().to_string()))?;
        place
            .and_then(|u| u.path())
            .map(|p| PathBuf::from(p.to_string()))
            .ok_or_else(|| io::Error::other("macOS did not say where the item went"))
    })
}

/// macOS keeps programs out of the Trash unless the user gives them Full Disk
/// Access, even for an item they put there a moment ago.
pub fn can_look_in_bin(bin_path: &Path) -> bool {
    let refused = |e: &io::Error| e.kind() == io::ErrorKind::PermissionDenied;
    match std::fs::symlink_metadata(bin_path) {
        Err(e) => !refused(&e),
        Ok(m) if m.is_dir() => std::fs::read_dir(bin_path).map_or_else(|e| !refused(&e), |_| true),
        Ok(_) => true,
    }
}

/// Finder looks after its own records.
pub fn forget(_: &Path) {}
