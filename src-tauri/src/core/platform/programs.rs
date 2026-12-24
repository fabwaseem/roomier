// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Reads Windows' list of installed programs. Nothing is written, and every
//! text is treated as untrusted: it only ever becomes a name or a path to
//! compare with the survey.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::core::{PCWSTR, PWSTR};

use crate::core::owners::Installed;

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const STORE: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
/// More entries than any real PC has.
const MOST: u32 = 20_000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

impl Key {
    fn open(root: HKEY, path: &str, view: REG_SAM_FLAGS) -> Option<Self> {
        let p = wide(path);
        let mut out = HKEY::default();
        let r = unsafe { RegOpenKeyExW(root, PCWSTR(p.as_ptr()), None, KEY_READ | view, &mut out) };
        (r == ERROR_SUCCESS).then_some(Self(out))
    }

    fn names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for i in 0..MOST {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            let r = unsafe {
                RegEnumKeyExW(
                    self.0,
                    i,
                    Some(PWSTR(buf.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(
                &buf[..(len as usize).min(buf.len())],
            ));
        }
        out
    }

    fn text(&self, name: &str) -> Option<String> {
        let n = wide(name);
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        let r = unsafe {
            RegGetValueW(
                self.0,
                PCWSTR::null(),
                PCWSTR(n.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut len),
            )
        };
        if r != ERROR_SUCCESS {
            return None;
        }
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..end]).trim().to_owned();
        (!s.is_empty()).then_some(s)
    }

    fn number(&self, name: &str) -> Option<u32> {
        let n = wide(name);
        let (mut v, mut len) = (0u32, 4u32);
        let r = unsafe {
            RegGetValueW(
                self.0,
                PCWSTR::null(),
                PCWSTR(n.as_ptr()),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut v).cast()),
                Some(&mut len),
            )
        };
        (r == ERROR_SUCCESS).then_some(v)
    }
}

/// An absolute folder on a drive, without quotes; anything else is ignored.
fn folder(text: &str) -> Option<PathBuf> {
    let t = text.trim().trim_matches('"').trim_end_matches('\\');
    let b = t.as_bytes();
    let ok = b.len() > 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\" && !t.contains("..");
    ok.then(|| PathBuf::from(t))
}

/// `"C:\App\app.exe",0` → `C:\App`
fn icon_folder(text: &str) -> Option<PathBuf> {
    let t = text.trim();
    let t = match t.rsplit_once(',') {
        Some((file, n)) if n.trim().trim_start_matches('-').parse::<u32>().is_ok() => file,
        _ => t,
    };
    folder(t)?
        .parent()
        .filter(|p| p.parent().is_some())
        .map(Path::to_path_buf)
}

/// `Name_1.2.0.0_x64__hash` → `Name_hash`, the name of its data folder.
fn family(full: &str) -> Option<String> {
    let parts: Vec<&str> = full.split('_').collect();
    let (name, hash) = (parts.first()?, parts.last()?);
    (parts.len() == 5 && !hash.is_empty()).then(|| format!("{name}_{hash}"))
}

/// Store names are often a reference into the package's own resources.
fn resolve(name: String) -> Option<String> {
    if !name.starts_with('@') {
        return (!name.starts_with("ms-resource")).then_some(name);
    }
    let w = wide(&name);
    let mut buf = [0u16; 512];
    unsafe { SHLoadIndirectString(PCWSTR(w.as_ptr()), &mut buf, None) }.ok()?;
    let end = buf.iter().position(|c| *c == 0)?;
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_owned();
    (!s.is_empty() && !s.starts_with("ms-resource")).then_some(s)
}

pub fn list() -> Vec<Installed> {
    let mut out = Vec::new();
    for (root, view) in [
        (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
        (HKEY_CURRENT_USER, REG_SAM_FLAGS(0)),
    ] {
        let Some(all) = Key::open(root, UNINSTALL, view) else {
            continue;
        };
        for name in all.names() {
            let Some(k) = Key::open(all.0, &name, view) else {
                continue;
            };
            // Parts of other programs and updates are not programs.
            if k.number("SystemComponent") == Some(1) || k.text("ParentKeyName").is_some() {
                continue;
            }
            let Some(title) = k.text("DisplayName") else {
                continue;
            };
            out.push(Installed {
                name: title,
                publisher: k.text("Publisher").unwrap_or_default(),
                folder: k.text("InstallLocation").as_deref().and_then(folder),
                icon_folder: k.text("DisplayIcon").as_deref().and_then(icon_folder),
                listed: k
                    .number("EstimatedSize")
                    .filter(|n| *n > 0)
                    .map(|kb| u64::from(kb) * 1024),
                family: None,
            });
        }
    }
    if let Some(all) = Key::open(HKEY_CURRENT_USER, STORE, REG_SAM_FLAGS(0)) {
        for full in all.names() {
            let (Some(k), Some(fam)) = (Key::open(all.0, &full, REG_SAM_FLAGS(0)), family(&full))
            else {
                continue;
            };
            let short = fam.split('_').next().unwrap_or_default();
            let fallback = short.rsplit('.').next().unwrap_or(short).to_owned();
            out.push(Installed {
                name: k.text("DisplayName").and_then(resolve).unwrap_or(fallback),
                folder: k.text("PackageRootFolder").as_deref().and_then(folder),
                family: Some(fam),
                ..Installed::default()
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_registry_texts_do_no_harm() {
        assert_eq!(folder("\"C:\\App\\\""), Some(PathBuf::from("C:\\App")));
        for bad in [
            "",
            "C:\\",
            "App",
            "\\\\server\\x",
            "C:App",
            "C:\\a\\..\\..\\b",
            "%ProgramFiles%\\x",
        ] {
            assert_eq!(folder(bad), None, "{bad}");
        }
        assert_eq!(
            icon_folder("\"C:\\App\\bin\\a.exe\",-101"),
            Some("C:\\App\\bin".into())
        );
        assert_eq!(icon_folder("C:\\App\\a, b.ico"), Some("C:\\App".into()));
        assert_eq!(icon_folder("C:\\setup.exe"), None);
        assert_eq!(family("A.B_1.0_x64__h4sh").as_deref(), Some("A.B_h4sh"));
        assert_eq!(family("nonsense"), None);
    }

    #[test]
    fn this_pc_has_programs() {
        // Only counts, so that nothing about the PC ends up in a log.
        let all = list();
        assert!(!all.is_empty());
        assert!(all.iter().all(|p| !p.name.is_empty()));
    }
}
