// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! What may never be removed, whatever the user picks.

use std::path::{Component, Path, PathBuf};

use super::platform::{OS, Platform, Protected};
use super::tree::flags;

/// Names at the top of a drive that belong to Windows.
#[cfg(windows)]
const DRIVE_ROOT_NAMES: &[&str] = &[
    "$Recycle.Bin",
    "System Volume Information",
    "Recovery",
    "Boot",
    "EFI",
    "PerfLogs",
    "Windows",
    "Windows.old",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
    "Users",
    "Documents and Settings",
    "$WinREAgent",
    "$SysReset",
    "$Windows.~BT",
    "$Windows.~WS",
    "$GetCurrent",
    "WindowsApps",
    "WpSystem",
    "WUDownloadCache",
    "Config.Msi",
    "OneDriveTemp",
    "pagefile.sys",
    "swapfile.sys",
    "hiberfil.sys",
    "bootmgr",
    "BOOTNXT",
    "BOOTSECT.BAK",
    "DumpStack.log",
    "DumpStack.log.tmp",
    "bootTel.dat",
];
/// Folders at the top that belong to the system or to installed programs.
#[cfg(unix)]
const DRIVE_ROOT_NAMES: &[&str] = &[
    // Both
    "bin",
    "boot",
    "dev",
    "etc",
    "home",
    "lost+found",
    "nix",
    "opt",
    "proc",
    "root",
    "run",
    "sbin",
    "srv",
    "sys",
    "tmp",
    "usr",
    "var",
    // Linux
    "efi",
    "gnu",
    "lib",
    "lib32",
    "lib64",
    "libx32",
    "media",
    "mnt",
    "ostree",
    "snap",
    "sysroot",
    // macOS
    ".vol",
    "Applications",
    "cores",
    "Library",
    "Network",
    "private",
    "System",
    "Users",
    "Volumes",
];
/// Of those, the ones where single items below may still be removed.
#[cfg(windows)]
const OPEN_BELOW: &[&[&str]] = &[&["users"]];
/// Users' files, other drives and temporary files. Some systems keep `/home`
/// inside `/var`.
#[cfg(unix)]
const OPEN_BELOW: &[&[&str]] = &[
    &["home"],
    &["users"],
    &["var", "home"],
    &["media"],
    &["mnt"],
    &["volumes"],
    &["run", "media"],
    &["tmp"],
    &["private", "tmp"],
];

/// Trash folders at the top of drives. Windows' own is in the list above.
fn is_trash(name: &str) -> bool {
    name == ".trash" || name == ".trashes" || name.starts_with(".trash-")
}

pub struct Policy {
    protected: Vec<(Vec<String>, Protected)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allowed,
    Blocked(String),
}

/// Lower-case path parts, or `None` when the path is not plain and absolute.
fn parts(path: &Path) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for c in path.components() {
        match c {
            Component::Prefix(p) => {
                use std::path::Prefix::*;
                out.push(match p.kind() {
                    Disk(l) | VerbatimDisk(l) => format!("{}:", (l as char).to_ascii_lowercase()),
                    UNC(a, b) | VerbatimUNC(a, b) => {
                        format!("//{}/{}", a.to_string_lossy(), b.to_string_lossy()).to_lowercase()
                    }
                    _ => return None,
                });
            }
            // Stands for the drive where there are no letters.
            Component::RootDir if cfg!(unix) => out.push("/".into()),
            Component::RootDir => {}
            // Windows ignores trailing dots and spaces, so compare without.
            Component::Normal(n) => out.push(
                n.to_string_lossy()
                    .to_lowercase()
                    .trim_end_matches(['.', ' '])
                    .to_owned(),
            ),
            Component::CurDir | Component::ParentDir => return None,
        }
    }
    (path.is_absolute() && !out.is_empty()).then_some(out)
}

impl Policy {
    pub fn new(platform: &dyn Platform, extra: &[(PathBuf, &'static str)]) -> Self {
        let mut list = platform.protected();
        list.extend(extra.iter().map(|(path, reason)| Protected {
            path: path.clone(),
            whole_tree: true,
            reason,
        }));
        Self::from_list(list)
    }

    pub fn from_list(list: Vec<Protected>) -> Self {
        Self {
            protected: list
                .into_iter()
                .filter_map(|p| Some((parts(&p.path)?, p)))
                .collect(),
        }
    }

    pub fn check(&self, path: &Path, entry_flags: u16) -> Verdict {
        let block = |s: &str| Verdict::Blocked(s.to_owned());
        let Some(p) = parts(path) else {
            return block("Roomier cannot tell exactly where this is.");
        };
        if p.len() == 1 {
            return block("This is a whole drive.");
        }
        if DRIVE_ROOT_NAMES
            .iter()
            .any(|n| n.eq_ignore_ascii_case(&p[1]))
        {
            let open = OPEN_BELOW
                .iter()
                .any(|o| p.len() > o.len() + 1 && p[1..].iter().zip(*o).all(|(a, b)| a == b));
            if !open {
                return Verdict::Blocked(format!("This belongs to {OS} or to installed programs."));
            }
        }
        if cfg!(unix) && p.iter().any(|n| is_trash(n)) {
            return block("This is the Trash. Empty it in your file manager.");
        }
        for (guard, info) in &self.protected {
            if p == *guard {
                return block(info.reason);
            }
            if info.whole_tree && p.starts_with(guard) {
                return block(info.reason);
            }
            if guard.starts_with(&p) {
                return Verdict::Blocked(format!(
                    "It contains {}, which must stay.",
                    info.path.display()
                ));
            }
        }
        if entry_flags & flags::MOUNT != 0 {
            return block("Another drive is mounted here.");
        }
        if entry_flags & flags::LINK != 0 {
            return block("This is a link to another place. It uses no space of its own.");
        }
        if entry_flags & flags::ONLINE_ONLY != 0 {
            return block(
                "This is stored online only. Removing it frees nothing here and would delete the cloud copy.",
            );
        }
        if entry_flags & flags::SYSTEM != 0 {
            return block(if cfg!(windows) {
                "Windows marks this as a system item."
            } else {
                "This is a device or a channel between programs, not a file."
            });
        }
        Verdict::Allowed
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn policy() -> Policy {
        let p = |path: &str, whole_tree| Protected {
            path: path.into(),
            whole_tree,
            reason: "protected",
        };
        Policy::from_list(vec![
            p(r"C:\Windows", true),
            p(r"C:\Program Files", true),
            p(r"C:\Users", false),
            p(r"C:\Users\ada", false),
            p(r"C:\Users\ada\Documents", false),
            p(r"E:\Apps\Roomier\roomier.exe", true),
        ])
    }
    fn blocked(path: &str) -> bool {
        matches!(policy().check(Path::new(path), 0), Verdict::Blocked(_))
    }

    #[test]
    fn blocks_drives_and_system_folders() {
        for p in [
            r"C:\",
            r"D:\",
            r"\\?\D:\",
            r"\\server\share",
            r"C:\Windows",
            r"c:\WINDOWS\System32\x.dll",
            r"C:\Program Files\App",
            r"C:\Program Files (x86)\App\a.exe",
            r"C:\ProgramData\x",
            r"D:\$Recycle.Bin",
            r"D:\$RECYCLE.BIN\S-1-5\x",
            r"D:\System Volume Information\a",
            r"C:\pagefile.sys",
            r"C:\Users",
            r"C:\Users\ada",
            r"C:\Users\ada\Documents",
            r"D:\WindowsApps\x",
            r"C:\Windows.\System32",
            r"C:\Windows \x",
        ] {
            assert!(blocked(p), "{p} must be blocked");
        }
    }

    #[test]
    fn blocks_a_parent_of_something_protected() {
        assert!(blocked(r"E:\Apps"));
        assert!(blocked(r"E:\Apps\Roomier"));
        assert!(!blocked(r"E:\Apps\Other"));
    }

    #[test]
    fn blocks_paths_it_cannot_pin_down() {
        for p in [
            r"C:\Users\ada\x\..\..\..\Windows",
            r"relative\x",
            r"C:x",
            r"\\.\PhysicalDrive0\x",
        ] {
            assert!(blocked(p), "{p} must be blocked");
        }
    }

    #[test]
    fn allows_ordinary_items() {
        for p in [
            r"C:\Users\ada\Documents\old.zip",
            r"D:\code\app\node_modules",
            r"C:\Users\ada\Downloads\x.exe",
            r"D:\Windows Projects\a",
            r"D:\games\Boot Camp",
        ] {
            assert!(!blocked(p), "{p} must be allowed");
        }
    }

    #[test]
    fn blocks_links_online_only_and_system_entries() {
        for f in [flags::LINK, flags::ONLINE_ONLY, flags::SYSTEM] {
            let v = policy().check(Path::new(r"D:\stuff\x"), f);
            assert!(matches!(v, Verdict::Blocked(_)));
        }
    }

    #[test]
    fn real_windows_folders_are_blocked() {
        let policy = Policy::new(&*crate::core::platform::native(), &[]);
        for var in [
            "windir",
            "ProgramFiles",
            "ProgramData",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
        ] {
            let Ok(p) = std::env::var(var) else { continue };
            assert!(
                matches!(policy.check(Path::new(&p), 0), Verdict::Blocked(_)),
                "{var} must be blocked"
            );
        }
    }
}

#[cfg(all(test, unix))]
mod unix_tests {
    use super::*;

    fn policy() -> Policy {
        let p = |path: &str, whole_tree| Protected {
            path: path.into(),
            whole_tree,
            reason: "protected",
        };
        Policy::from_list(vec![
            p("/home/ana", false),
            p("/home/ana/Documents", false),
            p("/home/ana/.ssh", true),
            p("/home/ana/apps/Roomier.AppImage", true),
        ])
    }
    fn blocked(path: &str) -> bool {
        matches!(policy().check(Path::new(path), 0), Verdict::Blocked(_))
    }

    #[test]
    fn blocks_the_system_and_whole_accounts() {
        for p in [
            "/",
            "/usr",
            "/usr/lib/x.so",
            "/etc/passwd",
            "/var",
            "/var/lib/docker",
            "/var/home",
            "/home",
            "/home/ana",
            "/home/ana/Documents",
            "/home/ana/.ssh/id",
            "/home/ana/apps",
            "/mnt",
            "/media",
            "/run/media",
            "/run/user/1000/x",
            "/tmp",
            "/boot/vmlinuz",
            "/System/Library/x",
            "/Applications/Mail.app",
            "/Library/Fonts/a",
            "/private/var/db",
            "/Volumes",
            "/Users",
            "/media/disk/.Trash-1000/files/a",
            "/home/ana/.Trash/a",
            "/home/ana/x/../../../usr",
            "relative/x",
        ] {
            assert!(blocked(p), "{p} must be blocked");
        }
    }

    #[test]
    fn allows_ordinary_items() {
        for p in [
            "/home/ana/Documents/old.zip",
            "/home/ana/code/app/node_modules",
            "/var/home/bo/film.mkv",
            "/mnt/disk/film.mkv",
            "/run/media/ana/disk/film.mkv",
            "/Volumes/Disk/film.mov",
            "/Users/bo/Movies/film.mov",
            "/tmp/build-1/x",
            "/data/usr/x",
        ] {
            assert!(!blocked(p), "{p} must be allowed");
        }
    }

    #[test]
    fn blocks_links_mounts_devices_and_online_only_entries() {
        let all = [flags::LINK, flags::MOUNT, flags::ONLINE_ONLY, flags::SYSTEM];
        for f in all {
            let v = policy().check(Path::new("/data/x"), f);
            assert!(matches!(v, Verdict::Blocked(_)));
        }
    }

    #[test]
    fn the_real_home_folder_is_blocked() {
        let policy = Policy::new(&*crate::core::platform::native(), &[]);
        for p in [dirs::home_dir(), dirs::config_dir(), dirs::data_dir()] {
            let p = p.unwrap();
            assert!(matches!(policy.check(&p, 0), Verdict::Blocked(_)), "{p:?}");
        }
    }
}
