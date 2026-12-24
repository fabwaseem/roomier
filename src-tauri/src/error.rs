// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use serde::Serialize;

/// Every failure reaches the window as one plain sentence with a next step.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct AppError {
    pub message: String,
}

pub type Res<T> = Result<T, AppError>;

impl AppError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        tracing::error!("database: {e}");
        Self::new(
            "Roomier could not read or save its own records. Check that the drive holding its data folder has free space, then try again.",
        )
    }
}

impl From<crate::core::scan::ScanError> for AppError {
    fn from(e: crate::core::scan::ScanError) -> Self {
        use crate::core::scan::{ScanError, plain_reason};
        match e {
            ScanError::Root { path, source } => Self::new(format!(
                "Roomier could not survey {}: {}. Choose another folder, or check that the drive is connected.",
                path.display(),
                plain_reason(&source)
            )),
            other => Self::new(other.to_string()),
        }
    }
}

impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        tracing::error!("window: {e}");
        Self::new("The task stopped unexpectedly. Try again.")
    }
}
