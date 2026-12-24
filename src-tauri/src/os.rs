// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Opening things in other programs, on Windows.

use std::path::Path;

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

use crate::error::{AppError, Res};

pub fn open_url(url: &str) -> Res<()> {
    let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err(AppError::new(
            "Your browser could not be opened. Set a default browser in Windows Settings.",
        ))
    }
}

pub fn open_file(path: &Path) -> Res<()> {
    open_url(&path.to_string_lossy())
}

pub fn reveal(path: &Path) -> Res<()> {
    use std::os::windows::process::CommandExt;
    if std::fs::symlink_metadata(path).is_err() {
        return Err(AppError::new(
            "It is no longer there. Survey again to see the current state.",
        ));
    }
    // A Windows path cannot contain quotes, so this cannot be split.
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(|_| ())
        .map_err(|_| AppError::new("File Explorer could not be opened. Try again."))
}
