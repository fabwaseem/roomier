// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Updates stay off until the owner fills in both constants. While either is
//! empty the plugin is not loaded and Roomier makes no network request at all.

use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::UpdaterExt;

use crate::error::{AppError, Res};

/// Address of the update description, with `{{target}}`, `{{arch}}` and
/// `{{current_version}}` filled in by the updater.
const ENDPOINT: &str = "";
/// Public key printed by `pnpm tauri signer generate`.
const PUBLIC_KEY: &str = "";

pub fn enabled() -> bool {
    !ENDPOINT.is_empty() && !PUBLIC_KEY.is_empty()
}

pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config> {
    tauri_plugin_updater::Builder::new()
        .pubkey(PUBLIC_KEY)
        .build()
}

/// Version on offer, if there is a newer one.
#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Res<Option<String>> {
    if !enabled() {
        return Ok(None);
    }
    let failed = |e: tauri_plugin_updater::Error| {
        tracing::warn!("update check: {e}");
        AppError::new(
            "Roomier could not check for updates. Check your internet connection and try again.",
        )
    };
    let url =
        url::Url::parse(ENDPOINT).map_err(|_| AppError::new("The update address is not valid."))?;
    let update = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(failed)?
        .build()
        .map_err(failed)?
        .check()
        .await
        .map_err(failed)?;
    Ok(update.map(|u| u.version))
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Res<()> {
    if !enabled() {
        return Err(AppError::new("Updates are not set up in this build."));
    }
    let failed = |e: tauri_plugin_updater::Error| {
        tracing::warn!("update: {e}");
        AppError::new(
            "The update could not be installed. Your current version still works. Try again later.",
        )
    };
    let url =
        url::Url::parse(ENDPOINT).map_err(|_| AppError::new("The update address is not valid."))?;
    let update = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(failed)?
        .build()
        .map_err(failed)?
        .check()
        .await
        .map_err(failed)?;
    match update {
        Some(u) => u
            .download_and_install(|_, _| {}, || {})
            .await
            .map_err(failed),
        None => Ok(()),
    }
}
