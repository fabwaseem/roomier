// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Opening things in other programs, on Linux and macOS.

use std::path::Path;

use crate::error::{AppError, Res};

pub fn open_url(url: &str) -> Res<()> {
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| {
        tracing::warn!("open: {e}");
        AppError::new("Your browser could not be opened. Set a default browser, then try again.")
    })
}

pub fn open_file(path: &Path) -> Res<()> {
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| {
        tracing::warn!("open: {e}");
        AppError::new("No program was found to open that file.")
    })
}

pub fn reveal(path: &Path) -> Res<()> {
    if std::fs::symlink_metadata(path).is_err() {
        return Err(AppError::new(
            "It is no longer there. Survey again to see the current state.",
        ));
    }
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| {
        tracing::warn!("reveal: {e}");
        AppError::new("Your file manager could not be opened.")
    })
}
