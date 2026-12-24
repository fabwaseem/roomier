// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Generated folders for tests. Everything lives under the crate's own target
//! folder and is deleted again when the fixture goes out of scope.

use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;

pub struct Fixture {
    dir: tempfile::TempDir,
}

impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}

impl Fixture {
    pub fn new() -> Self {
        // CI sets this where the project is not on an NTFS drive.
        let base = match std::env::var_os("ROOMIER_FIXTURES") {
            Some(dir) => PathBuf::from(dir),
            None => Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join("fixtures"),
        };
        std::fs::create_dir_all(&base).unwrap();
        let dir = tempfile::Builder::new()
            .prefix("roomier-fx-")
            .tempdir_in(base)
            .unwrap();
        Self { dir }
    }
    pub fn root(&self) -> &Path {
        self.dir.path()
    }
    pub fn at(&self, rel: &str) -> PathBuf {
        self.root()
            .join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))
    }
    pub fn file(&self, rel: &str, len: usize) -> PathBuf {
        let p = self.at(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let data: Vec<u8> = (0..len).map(|i| (i * 31 + rel.len()) as u8).collect();
        std::fs::write(&p, data).unwrap();
        p
    }
    pub fn dir(&self, rel: &str) -> PathBuf {
        let p = self.at(rel);
        std::fs::create_dir_all(&p).unwrap();
        p
    }
    /// Elsewhere a symbolic link does the same.
    #[cfg(unix)]
    pub fn junction(&self, rel: &str, target: &Path) -> PathBuf {
        let p = self.at(rel);
        std::os::unix::fs::symlink(target, &p).unwrap();
        p
    }
    /// A junction needs no special rights, unlike a symbolic link.
    #[cfg(windows)]
    pub fn junction(&self, rel: &str, target: &Path) -> PathBuf {
        let p = self.at(rel);
        let ok = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&p)
            .arg(target)
            .output()
            .unwrap();
        assert!(ok.status.success(), "{ok:?}");
        p
    }
}
