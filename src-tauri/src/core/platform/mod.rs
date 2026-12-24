// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Everything that depends on the operating system sits behind [`Platform`],
//! so the survey, checks and layouts stay portable.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use super::owners::Installed;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
mod programs;
#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod win;

/// One line of a folder listing.
#[derive(Debug, Clone)]
pub struct Listed {
    pub name: OsString,
    /// Flags from [`super::tree::flags`].
    pub flags: u16,
    pub size: u64,
    pub alloc: u64,
    pub mtime: i64,
    /// 0 when the file system does not supply one.
    pub file_id: u64,
}

/// Facts read from an open handle to exactly one entry, never through a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub flags: u16,
    pub size: u64,
    pub mtime: i64,
    pub file_id: u64,
    pub volume_serial: u32,
    pub links: u32,
}

#[derive(Debug, Clone)]
pub struct Volume {
    /// Root path such as `D:\`.
    pub root: PathBuf,
    pub label: String,
    pub file_system: String,
    pub total: u64,
    pub free: u64,
    pub kind: VolumeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeKind {
    Fixed,
    Removable,
    Network,
    Optical,
    Other,
}

/// What this system calls the place for removed things.
pub const BIN: &str = if cfg!(windows) {
    "Recycle Bin"
} else {
    "Trash"
};
/// The system by name, for messages.
pub const OS: &str = if cfg!(windows) {
    "Windows"
} else if cfg!(target_os = "macos") {
    "macOS"
} else {
    "Linux"
};

/// How the bin of a volume is set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinState {
    /// Deletes are kept, up to `capacity` bytes; `used` is what it holds now.
    On { capacity: u64, used: u64 },
    /// The user turned it off, or the volume has none.
    Off,
}

/// Where a folder that Windows depends on lives, and how far to protect it.
#[derive(Debug, Clone)]
pub struct Protected {
    pub path: PathBuf,
    /// Protect everything below as well, not only the folder itself.
    pub whole_tree: bool,
    pub reason: &'static str,
}

pub trait Platform: Send + Sync {
    /// Resolve links in the *chosen* folder once, up front.
    fn resolve(&self, path: &Path) -> io::Result<PathBuf>;
    /// Where `path` really is right now, without following it if it is a link.
    fn actual_location(&self, path: &Path) -> io::Result<PathBuf>;
    /// List a folder in place. Must not follow it if it is a link and must not
    /// make a sync provider download anything.
    fn list(&self, path: &Path, buf: &mut Vec<u64>, each: &mut dyn FnMut(Listed))
    -> io::Result<()>;
    fn facts(&self, path: &Path) -> io::Result<Facts>;
    /// Open for reading only if the content is already on this PC.
    fn open_local(&self, path: &Path) -> io::Result<std::fs::File>;
    fn volumes(&self) -> Vec<Volume>;
    fn bin_state(&self, path: &Path) -> BinState;
    fn protected(&self) -> Vec<Protected>;
    /// Windows' list of installed programs, Store apps included.
    fn programs(&self) -> Vec<Installed> {
        Vec::new()
    }
    fn downloads(&self) -> Option<PathBuf>;
    /// Move one entry to the Recycle Bin and say where it went. Must fail
    /// rather than delete for good.
    fn recycle(&self, path: &Path) -> io::Result<PathBuf>;
    /// Whether the system lets us read what it just put in the bin.
    fn can_look_in_bin(&self, _: &Path) -> bool {
        true
    }
    /// Move a recycled entry back. Must never overwrite.
    fn restore(&self, bin_path: &Path, original: &Path) -> io::Result<()>;
    /// Delete one file, link or empty folder for good, but only if `check`
    /// accepts the facts read from the same open handle.
    fn delete_exact(&self, path: &Path, check: &dyn Fn(&Facts) -> bool) -> io::Result<()>;
}

/// The implementation for this build.
#[cfg(unix)]
pub fn native() -> std::sync::Arc<dyn Platform> {
    std::sync::Arc::new(unix::UnixPlatform)
}

/// The implementation for this build.
#[cfg(windows)]
pub fn native() -> std::sync::Arc<dyn Platform> {
    std::sync::Arc::new(win::WindowsPlatform::new())
}
