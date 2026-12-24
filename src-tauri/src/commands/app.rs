// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use super::{gone, heavy};
use crate::core::export::{self, Format};
use crate::core::rules::Rule;
use crate::core::time::{iso, now};
use crate::core::tree::NodeId;
use crate::error::{AppError, Res};
use crate::state::AppState;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: Theme,
    /// Survey threads; 0 lets Roomier choose.
    pub threads: u32,
    pub auto_snapshot: bool,
    pub offer_permanent: bool,
    /// Look at the free space once a day.
    pub watch: bool,
    pub watch_low_gb: u32,
    pub watch_lost_gb: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            threads: 0,
            auto_snapshot: true,
            offer_permanent: false,
            watch: false,
            watch_low_gb: 20,
            watch_lost_gb: 10,
        }
    }
}

pub fn load_settings(st: &AppState) -> Settings {
    let saved = st.db.lock().setting("settings").ok().flatten();
    saved
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn recents(st: &AppState) -> Vec<String> {
    let saved = st.db.lock().setting("recent").ok().flatten();
    saved
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn remember_recent(st: &AppState, path: &str) {
    let mut list = recents(st);
    list.retain(|p| p != path);
    list.insert(0, path.to_owned());
    list.truncate(6);
    if let Ok(s) = serde_json::to_string(&list)
        && let Err(e) = st.db.lock().set_setting("recent", &s)
    {
        tracing::warn!("recent places not saved: {e}");
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    pub settings: Settings,
    pub recent: Vec<String>,
    pub updates: bool,
}

#[tauri::command]
pub async fn app_info(app: AppHandle) -> Res<AppInfo> {
    // `scripts/smoke.ts` waits for this line.
    static FIRST: std::sync::Once = std::sync::Once::new();
    FIRST.call_once(|| tracing::info!("page is ready"));
    heavy(move || {
        let st = app.state::<AppState>();
        let mut settings = load_settings(&st);
        // The user may have removed the task in Windows itself.
        settings.watch = crate::watch::is_on(settings.watch);
        Ok(AppInfo {
            version: env!("CARGO_PKG_VERSION").into(),
            data_dir: st.data_dir.to_string_lossy().into_owned(),
            settings,
            recent: recents(&st),
            updates: crate::updates::enabled(),
        })
    })
    .await
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, settings: Settings) -> Res<()> {
    heavy(move || {
        let text = serde_json::to_string(&settings)
            .map_err(|_| AppError::new("The settings could not be saved. Try again."))?;
        Ok(app
            .state::<AppState>()
            .db
            .lock()
            .set_setting("settings", &text)?)
    })
    .await
}

/// Add or remove the daily task, then remember the choice.
#[tauri::command]
pub async fn set_watch(app: AppHandle, on: bool) -> Res<()> {
    heavy(move || {
        crate::watch::turn(on).map_err(|why| {
            AppError::new(format!(
                "The daily task could not be {}: {why}. Nothing was changed.",
                if on { "added" } else { "removed" }
            ))
        })?;
        let st = app.state::<AppState>();
        let settings = Settings {
            watch: on,
            ..load_settings(&st)
        };
        let text = serde_json::to_string(&settings)
            .map_err(|_| AppError::new("The settings could not be saved. Try again."))?;
        Ok(st.db.lock().set_setting("settings", &text)?)
    })
    .await
}

/// The drive a message from the daily look asked to show, once.
#[tauri::command]
pub fn take_asked(state: tauri::State<'_, AppState>) -> Option<String> {
    state.asked.lock().take()
}

#[tauri::command]
pub async fn clear_recent(app: AppHandle) -> Res<()> {
    heavy(move || {
        Ok(app
            .state::<AppState>()
            .db
            .lock()
            .set_setting("recent", "[]")?)
    })
    .await
}

#[tauri::command]
pub async fn all_rules(app: AppHandle) -> Res<Vec<Rule>> {
    heavy(move || Ok(app.state::<AppState>().rules.list.clone())).await
}

#[derive(Debug, Clone, Copy, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    Csv,
    Json,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    pub path: String,
    pub rows: u64,
}

fn ask_where(app: &AppHandle, name: &str, kind: &str, ext: &str) -> Option<PathBuf> {
    let mut d = app
        .dialog()
        .file()
        .set_file_name(name)
        .add_filter(kind, &[ext]);
    if let Some(w) = app.get_webview_window("main") {
        d = d.set_parent(&w);
    }
    // Debug builds can be driven without the system dialog.
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("ROOMIER_TEST_EXPORT_DIR") {
        return Some(PathBuf::from(dir).join(name));
    }
    d.blocking_save_file().and_then(|p| p.into_path().ok())
}

/// Write beside the target first, so a failed export never leaves half a file
/// under the chosen name.
fn write_whole(
    to: &Path,
    fill: impl FnOnce(&mut BufWriter<File>) -> std::io::Result<u64>,
) -> Res<u64> {
    let mut part = to.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let run = || {
        let mut w = BufWriter::with_capacity(1 << 20, File::create(&part)?);
        let rows = fill(&mut w)?;
        w.flush()?;
        w.get_ref().sync_all()?;
        drop(w);
        std::fs::rename(&part, to)?;
        Ok(rows)
    };
    run().map_err(|e: std::io::Error| {
        let _ = std::fs::remove_file(&part);
        AppError::new(format!(
            "The file could not be written: {}. Choose another folder or free some space there.",
            crate::core::scan::plain_reason(&e)
        ))
    })
}

fn stamp() -> String {
    iso(now()).chars().take(10).collect()
}

/// `None` when the user closed the dialog.
#[tauri::command]
pub async fn export_survey(
    app: AppHandle,
    node: NodeId,
    format: ExportFormat,
) -> Res<Option<Exported>> {
    heavy(move || {
        let (kind, ext, f) = match format {
            ExportFormat::Csv => ("CSV table", "csv", Format::Csv),
            ExportFormat::Json => ("JSON", "json", Format::Json),
        };
        let Some(to) = ask_where(
            &app,
            &format!("roomier-survey-{}.{ext}", stamp()),
            kind,
            ext,
        ) else {
            return Ok(None);
        };
        app.state::<AppState>().read(|s| {
            if s.tree.is_gone(node) {
                return Err(gone());
            }
            let rows = write_whole(&to, |w| export::write(&s.tree, node, f, s.at, w))?;
            Ok(Some(Exported {
                path: to.to_string_lossy().into_owned(),
                rows,
            }))
        })
    })
    .await
}

/// Settings, snapshots and the removal log in one JSON file.
#[tauri::command]
pub async fn export_my_data(app: AppHandle) -> Res<Option<Exported>> {
    heavy(move || {
        let Some(to) = ask_where(&app, &format!("roomier-data-{}.json", stamp()), "JSON", "json") else {
            return Ok(None);
        };
        let st = app.state::<AppState>();
        let snaps = st.db.lock().snapshots()?;
        let mut all = Vec::with_capacity(snaps.len());
        for s in &snaps {
            let folders: Vec<_> = st
                .db
                .lock()
                .snapshot_folders(s.id)?
                .into_iter()
                .map(|f| serde_json::json!({ "path": f.path, "bytes": f.bytes, "files": f.files }))
                .collect();
            all.push(serde_json::json!({ "root": s.root, "taken": s.taken, "bytes": s.bytes, "files": s.files, "free": s.free, "folders": folders }));
        }
        let removals = st.db.lock().removals(u32::MAX)?;
        let rows = (snaps.len() + removals.len()) as u64;
        let data = serde_json::json!({
            "app": "Roomier",
            "exported": iso(now()),
            "settings": load_settings(&st),
            "recent": recents(&st),
            "snapshots": all,
            "removals": removals,
        });
        write_whole(&to, |w| {
            serde_json::to_writer_pretty(w, &data)?;
            Ok(rows)
        })?;
        Ok(Some(Exported { path: to.to_string_lossy().into_owned(), rows }))
    })
    .await
}

/// Show an entry in the file manager.
#[tauri::command]
pub async fn show_in_explorer(app: AppHandle, node: NodeId) -> Res<()> {
    heavy(move || {
        let path = app.state::<AppState>().read(|s| {
            if s.mode == crate::state::Mode::Sample {
                return Err(AppError::new(
                    "This is the sample survey, so there is no folder to open.",
                ));
            }
            Ok(s.tree.path(node))
        })?;
        crate::os::reveal(&path)
    })
    .await
}

#[tauri::command]
pub async fn open_data_folder(app: AppHandle) -> Res<()> {
    heavy(move || crate::os::reveal(&app.state::<AppState>().data_dir.join("roomier.db"))).await
}

/// The only addresses Roomier opens that are not in the rules file.
const AUTHOR_SITE: &str = "https://fabwaseem.com/";
const SOURCE_CODE: &str = "https://github.com/fabwaseem/roomier";

#[tauri::command]
pub async fn open_author_site() -> Res<()> {
    heavy(|| crate::os::open_url(AUTHOR_SITE)).await
}

#[tauri::command]
pub async fn open_source_code() -> Res<()> {
    heavy(|| crate::os::open_url(SOURCE_CODE)).await
}

/// The licences of everything that ships with Roomier, installed beside it.
#[tauri::command]
pub async fn open_notices(app: AppHandle) -> Res<()> {
    heavy(move || {
        let file = app.path().resource_dir()?.join("THIRD-PARTY-NOTICES.txt");
        if !file.is_file() {
            return Err(AppError::new(
                "The notices are missing from Roomier's folder. Install Roomier again to get them back.",
            ));
        }
        crate::os::open_file(&file).map_err(|_| {
            AppError::new(format!(
                "No program was found to show the notices. They are in {}",
                file.display()
            ))
        })
    })
    .await
}

/// Open the source page of a rule. Only addresses from the rules file work.
#[tauri::command]
pub async fn open_source(app: AppHandle, rule: String) -> Res<()> {
    heavy(move || {
        let st = app.state::<AppState>();
        let url = st
            .rules
            .list
            .iter()
            .find(|r| r.id == rule)
            .map(|r| r.source.url.clone())
            .filter(|u| u.starts_with("https://"))
            .ok_or_else(|| AppError::new("That source is not in the rules file."))?;
        crate::os::open_url(&url)
    })
    .await
}
