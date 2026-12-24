// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, Response};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use super::programs::Owner;
use super::{Row, blocked, gone, heavy, row};
use crate::core::category::Category;
use crate::core::platform::{BinState, Volume, VolumeKind};
use crate::core::rules::Rule;
use crate::core::scan::{self, Live, Scan};
use crate::core::time::{now, to_unix_ms};
use crate::core::tree::{NodeId, ROOT, flags};
use crate::core::{history, layout, owners, sample};
use crate::error::{AppError, Res};
use crate::state::{AppState, Mode, Survey};

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct VolumeInfo {
    pub root: String,
    pub label: String,
    pub file_system: String,
    pub total: u64,
    pub free: u64,
    pub removable: bool,
    pub network: bool,
    pub has_bin: bool,
    /// When this drive was last surveyed, if a snapshot of it was kept.
    pub surveyed: Option<i64>,
    /// Free space at that time.
    pub free_then: Option<i64>,
}

#[tauri::command]
pub async fn list_volumes(app: AppHandle) -> Res<Vec<VolumeInfo>> {
    heavy(move || {
        let st = app.state::<AppState>();
        // Lets screenshots and demos avoid showing a real PC. Debug builds only.
        #[cfg(debug_assertions)]
        if std::env::var_os("ROOMIER_DEMO_DRIVES").is_some() {
            let v =
                |root: &str, label: &str, total: u64, free: u64, then: Option<i64>| VolumeInfo {
                    root: root.into(),
                    label: label.into(),
                    file_system: "NTFS".into(),
                    total: total << 30,
                    free: free << 30,
                    removable: false,
                    network: false,
                    has_bin: true,
                    surveyed: then.map(|_| to_unix_ms(now()) - 23 * 86_400_000),
                    free_then: then.map(|g| g << 30),
                };
            return Ok(vec![
                v("C:\\", "System", 476, 38, Some(61)),
                v("D:\\", "Work", 1863, 212, None),
            ]);
        }
        let volumes = st.platform.volumes();
        let shots = {
            let db = st.db.lock();
            for v in volumes.iter().filter(|v| v.kind == VolumeKind::Fixed) {
                db.add_reading(
                    &v.root.to_string_lossy(),
                    to_unix_ms(now()),
                    v.total,
                    v.free,
                )?;
            }
            db.snapshots()?
        };
        // Newest first, so the first hit is the last survey.
        let last = |root: &str| shots.iter().find(|s| s.root == root);
        Ok(volumes
            .into_iter()
            .map(|v| VolumeInfo {
                surveyed: last(&v.root.to_string_lossy()).map(|s| s.taken),
                free_then: last(&v.root.to_string_lossy()).and_then(|s| s.free),
                root: v.root.to_string_lossy().into_owned(),
                label: v.label,
                file_system: v.file_system,
                total: v.total,
                free: v.free,
                removable: matches!(v.kind, VolumeKind::Removable | VolumeKind::Optical),
                network: v.kind == VolumeKind::Network,
                has_bin: st.platform.bin_state(&v.root) != BinState::Off,
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn choose_folder(app: AppHandle) -> Res<Option<String>> {
    heavy(move || {
        // Debug builds can be driven without the system dialog.
        #[cfg(debug_assertions)]
        if let Ok(dir) = std::env::var("ROOMIER_TEST_FOLDER") {
            return Ok(Some(dir));
        }
        let mut d = app.dialog().file().set_title("Choose a folder to survey");
        if let Some(w) = app.get_webview_window("main") {
            d = d.set_parent(&w);
        }
        Ok(d.blocking_pick_folder()
            .and_then(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned()))
    })
    .await
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum SurveyMode {
    Folders,
    FileTable,
    Sample,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Unread {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SurveyInfo {
    pub id: u64,
    pub root: String,
    pub name: String,
    pub mode: SurveyMode,
    pub at: i64,
    pub took_ms: u64,
    pub entries: u32,
    pub files: u32,
    pub size: u64,
    pub disk: u64,
    pub unreadable: Vec<Unread>,
    pub unreadable_total: u64,
    pub volume_used: Option<u64>,
    pub basket_count: u32,
    pub basket_bytes: u64,
}

/// The drive itself, when the survey covers all of it.
fn whole_drive(st: &AppState, s: &Survey) -> Option<Volume> {
    if s.tree.root_path.parent().is_some() || s.mode == Mode::Sample {
        return None;
    }
    let all = st.platform.volumes();
    all.into_iter().find(|v| v.root == s.tree.root_path)
}

fn info(st: &AppState, s: &Survey) -> SurveyInfo {
    let root = s.tree.get(ROOT);
    SurveyInfo {
        id: s.id,
        root: s.tree.root_path.to_string_lossy().into_owned(),
        name: s.tree.name(ROOT),
        mode: match s.mode {
            Mode::Folders => SurveyMode::Folders,
            Mode::FileTable => SurveyMode::FileTable,
            Mode::Sample => SurveyMode::Sample,
        },
        at: to_unix_ms(s.at),
        took_ms: s.took_ms,
        entries: s.tree.len() as u32,
        files: root.map_or(0, |n| n.files),
        size: root.map_or(0, |n| n.size),
        disk: root.map_or(0, |n| n.alloc),
        unreadable: s
            .unreadable
            .iter()
            .take(200)
            .map(|u| Unread {
                path: u.path.to_string_lossy().into_owned(),
                reason: u.reason.clone(),
            })
            .collect(),
        unreadable_total: s.unreadable_total,
        volume_used: whole_drive(st, s).map(|v| v.total - v.free),
        basket_count: s.basket.len() as u32,
        basket_bytes: s.basket_bytes(),
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TopFolder {
    pub name: String,
    pub bytes: u64,
    pub finished: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SurveyProgress {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    pub unreadable: u64,
    pub current: String,
    /// Largest first, at most 40.
    pub top: Vec<TopFolder>,
    /// All folders visited; the map is being drawn up.
    pub finishing: bool,
}

fn progress(live: &Live, finishing: bool) -> SurveyProgress {
    let mut top: Vec<TopFolder> = live
        .top
        .read()
        .iter()
        .map(|t| TopFolder {
            name: t.name.clone(),
            bytes: t.bytes.load(Relaxed),
            finished: t.open.load(Relaxed) == 0,
        })
        .collect();
    top.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    top.truncate(40);
    SurveyProgress {
        files: live.files.load(Relaxed),
        folders: live.folders.load(Relaxed),
        bytes: live.bytes.load(Relaxed),
        unreadable: live.denied.load(Relaxed),
        current: live.current.lock().to_string_lossy().into_owned(),
        top,
        finishing,
    }
}

#[tauri::command]
pub async fn start_survey(
    app: AppHandle,
    path: String,
    mode: SurveyMode,
    on_progress: Channel<SurveyProgress>,
) -> Res<SurveyInfo> {
    let live = Arc::new(Live::default());
    {
        let st = app.state::<AppState>();
        let mut jobs = st.jobs.lock();
        if jobs.scan.is_some() {
            return Err(AppError::new(
                "A survey is already running. Stop it before starting another.",
            ));
        }
        if jobs.removal.is_some() || jobs.dupes.is_some() {
            return Err(AppError::new(
                "Another task is still running. Wait for it to finish, then survey again.",
            ));
        }
        jobs.scan = Some(live.clone());
    }
    let app2 = app.clone();
    let out = heavy(move || run_survey(&app2, &path, mode, &live, &on_progress)).await;
    app.state::<AppState>().jobs.lock().scan = None;
    out
}

fn run_survey(
    app: &AppHandle,
    path: &str,
    mode: SurveyMode,
    live: &Arc<Live>,
    ch: &Channel<SurveyProgress>,
) -> Res<SurveyInfo> {
    let st = app.state::<AppState>();
    let started = now();
    let clock = Instant::now();
    let done = std::sync::atomic::AtomicBool::new(false);
    let settings = super::app::load_settings(&st);
    let found = std::thread::scope(|s| {
        s.spawn(|| {
            while !done.load(Relaxed) {
                let _ = ch.send(progress(live, false));
                std::thread::sleep(Duration::from_millis(120));
            }
        });
        let r = match mode {
            SurveyMode::Sample => Ok(Scan {
                tree: sample::demo(started),
                unreadable: Vec::new(),
            }),
            SurveyMode::Folders => {
                let threads = match settings.threads {
                    0 => scan::default_threads(),
                    n => (n as usize).clamp(1, 32),
                };
                scan::scan(&*st.platform, &PathBuf::from(path), threads, live)
            }
            #[cfg(windows)]
            SurveyMode::FileTable => {
                crate::elevated::scan(&*st.platform, &PathBuf::from(path), live)
            }
            #[cfg(unix)]
            SurveyMode::FileTable => Err(scan::ScanError::WindowsOnly),
        };
        done.store(true, Relaxed);
        r
    })?;
    let _ = ch.send(progress(live, true));

    let programs = match mode {
        SurveyMode::Sample => sample::installed(),
        _ => st.platform.programs(),
    };
    // Which program a folder belongs to is worked out from Windows' own list.
    let owners = if cfg!(windows) {
        owners::find(&found.tree, &programs, &st.rules)
    } else {
        Default::default()
    };
    let mut survey = Survey {
        id: st.new_id(),
        tree: found.tree,
        mode: match mode {
            SurveyMode::Folders => Mode::Folders,
            SurveyMode::FileTable => Mode::FileTable,
            SurveyMode::Sample => Mode::Sample,
        },
        at: started,
        took_ms: clock.elapsed().as_millis() as u64,
        unreadable_total: live.denied.load(Relaxed),
        unreadable: found.unreadable,
        basket: Default::default(),
        revision: 0,
        reviewed: None,
        copies: Default::default(),
        groups: Vec::new(),
        owners,
    };
    for u in &survey.unreadable {
        if let Some(id) = survey.locate(&u.path)
            && let Some(n) = survey.tree.nodes.get_mut(id as usize)
        {
            n.flags |= flags::DENIED;
        }
    }
    if mode != SurveyMode::Sample && settings.auto_snapshot {
        save_snapshot(&st, &survey)?;
    }
    if mode != SurveyMode::Sample {
        super::app::remember_recent(&st, &survey.tree.root_path.to_string_lossy());
    }
    // Keep what the user had marked if it is the same place.
    let mut slot = st.survey.write();
    if let Some(old) = slot.take()
        && old.tree.root_path == survey.tree.root_path
        && old.mode != Mode::Sample
    {
        for id in old.basket.keys().filter(|id| !old.tree.is_gone(**id)) {
            if let Some(new) = survey.locate(&old.tree.path(*id)) {
                survey.basket.insert(new, ());
            }
        }
    }
    let out = info(&st, &survey);
    *slot = Some(survey);
    Ok(out)
}

pub fn save_snapshot(st: &AppState, s: &Survey) -> Res<i64> {
    let folders = history::folders(&s.tree);
    let (bytes, files) = s.tree.get(ROOT).map_or((0, 0), |n| (n.alloc, n.files));
    let free = whole_drive(st, s).map(|v| v.free);
    Ok(st.db.lock().save_snapshot(
        &s.tree.root_path.to_string_lossy(),
        to_unix_ms(s.at),
        bytes,
        files,
        free,
        &folders,
    )?)
}

#[tauri::command]
pub fn stop_survey(state: State<'_, AppState>) {
    if let Some(live) = &state.jobs.lock().scan {
        live.cancel.store(true, Relaxed);
    }
}

#[tauri::command]
pub async fn current_survey(app: AppHandle) -> Res<Option<SurveyInfo>> {
    heavy(move || {
        let st = app.state::<AppState>();
        let s = st.survey.read();
        Ok(s.as_ref().map(|s| info(&st, s)))
    })
    .await
}

#[tauri::command]
pub fn close_survey(state: State<'_, AppState>) {
    let old = state.survey.write().take();
    std::thread::spawn(move || drop(old));
}

#[derive(Debug, Clone, Copy, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum MapKind {
    Map,
    Rings,
}

/// Cells to draw, as raw bytes (see `core::layout::encode`).
#[tauri::command]
pub async fn map_cells(
    app: AppHandle,
    node: NodeId,
    kind: MapKind,
    width: f64,
    height: f64,
    on_disk: bool,
) -> Result<Response, AppError> {
    if !(width.is_finite() && height.is_finite()) || width > 16_000.0 || height > 16_000.0 {
        return Err(AppError::new(
            "The window is too large to draw the map. Make it smaller.",
        ));
    }
    heavy(move || {
        app.state::<AppState>().read(|s| {
            if s.tree.is_gone(node) {
                return Err(gone());
            }
            Ok(Response::new(match kind {
                MapKind::Map => {
                    let cells = layout::treemap(&s.tree, node, width, height, 3.0, on_disk);
                    layout::encode(&s.tree, &cells, on_disk, |c| {
                        c.marks & 8 != 0
                            || (c.kind == layout::Kind::File && c.r[2] > 52.0 && c.r[3] > 17.0)
                    })
                }
                MapKind::Rings => {
                    // Skip slices thinner than about a pixel on the outer edge.
                    let around = std::f64::consts::PI * width.min(height).max(1.0);
                    let cells = layout::rings(&s.tree, node, 6, 1.2 / around, on_disk);
                    layout::encode(&s.tree, &cells, on_disk, |c| {
                        f64::from(c.r[1] - c.r[0]) * around > 14.0
                    })
                }
            }))
        })
    })
    .await
}

#[derive(Debug, Clone, Copy, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum SortBy {
    Name,
    Disk,
    Size,
    Files,
    Changed,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub rows: Vec<Row>,
    pub total: u32,
}

#[tauri::command]
pub async fn list_children(
    app: AppHandle,
    node: NodeId,
    sort: SortBy,
    descending: bool,
    offset: u32,
    limit: u32,
) -> Res<Page> {
    heavy(move || {
        let st = app.state::<AppState>();
        st.read(|s| {
            if s.tree.is_gone(node) {
                return Err(gone());
            }
            let t = &s.tree;
            let mut ids: Vec<NodeId> = t.children(node).map(|(id, _)| id).collect();
            let key = |id: &NodeId| t.get(*id);
            match sort {
                SortBy::Name => ids.sort_by_cached_key(|id| natural(&t.name(*id))),
                SortBy::Disk => ids.sort_by_key(|id| key(id).map_or(0, |n| n.alloc)),
                SortBy::Size => ids.sort_by_key(|id| key(id).map_or(0, |n| n.size)),
                SortBy::Files => ids.sort_by_key(|id| key(id).map_or(0, |n| n.files)),
                SortBy::Changed => ids.sort_by_key(|id| key(id).map_or(0, |n| n.newest)),
            }
            if descending {
                ids.reverse();
            }
            Ok(Page {
                total: ids.len() as u32,
                rows: ids
                    .into_iter()
                    .skip(offset as usize)
                    .take(limit.min(500) as usize)
                    .filter_map(|id| row(s, &st.rules, id))
                    .collect(),
            })
        })
    })
    .await
}

/// Sort key that puts "file 9" before "file 10".
fn natural(name: &str) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut num: Option<u64> = None;
    for c in name.to_lowercase().chars() {
        if let Some(d) = c.to_digit(10) {
            if num.is_none() {
                out.push((0, std::mem::take(&mut text)));
            }
            num = Some(
                num.unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(u64::from(d)),
            );
        } else {
            if let Some(n) = num.take() {
                out.push((n + 1, String::new()));
            }
            text.push(c);
        }
    }
    out.push((num.map_or(0, |n| n + 1), text));
    out
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Crumb {
    pub id: NodeId,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub row: Row,
    pub path: String,
    pub trail: Vec<Crumb>,
    pub rule: Option<Rule>,
    /// The program it belongs to.
    pub owner: Option<Owner>,
    /// Why it cannot be put in the basket.
    pub blocked: Option<String>,
    /// The largest files inside a folder.
    pub largest: Vec<Row>,
}

#[tauri::command]
pub async fn node_details(app: AppHandle, node: NodeId) -> Res<Details> {
    heavy(move || {
        let st = app.state::<AppState>();
        st.read(|s| {
            if s.tree.is_gone(node) {
                return Err(gone());
            }
            let crumb = |id: NodeId| Crumb {
                id,
                name: s.tree.name(id),
            };
            Ok(Details {
                row: row(s, &st.rules, node).ok_or_else(gone)?,
                path: s.tree.path(node).to_string_lossy().into_owned(),
                trail: s.tree.ancestors(node).into_iter().map(crumb).collect(),
                rule: st.rules.matching(&s.tree, node).cloned(),
                owner: super::programs::owner(s, node),
                blocked: blocked(&st, s, node),
                largest: if s.tree.get(node).is_some_and(|n| n.is_dir()) {
                    crate::core::find::largest(&s.tree, node, 3)
                        .into_iter()
                        .filter_map(|id| row(s, &st.rules, id))
                        .collect()
                } else {
                    Vec::new()
                },
            })
        })
    })
    .await
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LegendEntry {
    pub category: Category,
    pub bytes: u64,
    pub files: u32,
}

#[tauri::command]
pub async fn legend(app: AppHandle, node: NodeId, on_disk: bool) -> Res<Vec<LegendEntry>> {
    heavy(move || {
        app.state::<AppState>().read(|s| {
            let mut sums = [(0u64, 0u32); Category::COUNT];
            s.tree.walk(node, |_, n| {
                if !n.is_dir() && !n.has(flags::LINK) {
                    let e = &mut sums[n.category as usize];
                    e.0 += n.metric(on_disk);
                    e.1 += 1;
                }
            });
            let mut out: Vec<LegendEntry> = Category::ALL
                .iter()
                .zip(sums)
                .filter(|(_, (_, files))| *files > 0)
                .map(|(c, (bytes, files))| LegendEntry {
                    category: *c,
                    bytes,
                    files,
                })
                .collect();
            out.sort_by_key(|a| std::cmp::Reverse(a.bytes));
            Ok(out)
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    #[test]
    fn natural_order() {
        let mut v = ["file 10", "File 9", "alpha", "file"];
        v.sort_by_cached_key(|s| super::natural(s));
        assert_eq!(v, ["alpha", "file", "File 9", "file 10"]);
    }
}
