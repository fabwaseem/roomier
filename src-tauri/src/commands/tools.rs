// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use super::{Row, heavy, row};
use crate::core::category::Category;
use crate::core::dupes;
use crate::core::find;
use crate::core::rules::Rule;
use crate::core::time::{now, to_unix_ms};
use crate::core::tree::ROOT;
use crate::error::{AppError, Res};
use crate::state::{AppState, Mode};

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DevCacheRow {
    pub row: Row,
    pub tool: String,
    pub rule: Rule,
    pub project: Option<String>,
    /// When something was last written into it.
    pub written: i64,
    /// When the project beside it was last changed.
    pub project_changed: i64,
}

#[tauri::command]
pub async fn dev_caches(app: AppHandle) -> Res<Vec<DevCacheRow>> {
    heavy(move || {
        let st = app.state::<AppState>();
        st.read(|s| {
            Ok(st
                .rules
                .dev_caches(&s.tree)
                .into_iter()
                .filter_map(|c| {
                    Some(DevCacheRow {
                        row: row(s, &st.rules, c.id)?,
                        tool: c.tool.to_owned(),
                        rule: c.rule.clone(),
                        project: c.project.map(|p| s.tree.name(p)),
                        written: to_unix_ms(c.written),
                        project_changed: to_unix_ms(c.project_changed),
                    })
                })
                .collect())
        })
    })
    .await
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FindRequest {
    pub text: String,
    pub min_size: u64,
    /// 0 for any age.
    pub older_than_days: u32,
    pub category: Option<Category>,
    pub folders: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub rows: Vec<Row>,
    pub total: u32,
    pub bytes: u64,
}

#[tauri::command]
pub async fn find_entries(app: AppHandle, request: FindRequest) -> Res<Found> {
    heavy(move || {
        let st = app.state::<AppState>();
        st.read(|s| {
            const DAY: i64 = 864_000_000_000;
            let hits = find::find(
                &s.tree,
                &find::Query {
                    text: request.text,
                    min_size: request.min_size,
                    before: (request.older_than_days > 0)
                        .then(|| now() - i64::from(request.older_than_days) * DAY),
                    category: request.category,
                    folders: request.folders,
                },
                1000,
            );
            Ok(Found {
                rows: hits
                    .ids
                    .iter()
                    .filter_map(|id| row(s, &st.rules, *id))
                    .collect(),
                total: hits.total as u32,
                bytes: hits.bytes,
            })
        })
    })
    .await
}

#[tauri::command]
pub async fn installers(app: AppHandle) -> Res<Vec<Row>> {
    heavy(move || {
        let st = app.state::<AppState>();
        st.read(|s| {
            Ok(
                find::installers(&s.tree, st.platform.downloads().as_deref())
                    .into_iter()
                    .filter_map(|id| row(s, &st.rules, id))
                    .collect(),
            )
        })
    })
    .await
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DupeProgress {
    pub stage: u32,
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DupeGroup {
    pub hash: String,
    pub size: u64,
    pub extra: u64,
    /// Separate copies, oldest first; each with all names of that file.
    pub copies: Vec<Vec<Row>>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DupeReport {
    pub groups: Vec<DupeGroup>,
    pub total_groups: u32,
    pub extra: u64,
    pub unread: u64,
    pub online_only: u64,
}

const SHOWN_GROUPS: usize = 1000;

/// `None` when the user stopped it.
#[tauri::command]
pub async fn find_duplicates(
    app: AppHandle,
    min_size: u64,
    on_progress: Channel<DupeProgress>,
) -> Res<Option<DupeReport>> {
    let progress = Arc::new(dupes::Progress::default());
    {
        let st = app.state::<AppState>();
        let mut jobs = st.jobs.lock();
        if jobs.scan.is_some() || jobs.dupes.is_some() || jobs.removal.is_some() {
            return Err(AppError::new(
                "Another task is still running. Wait for it to finish or stop it, then try again.",
            ));
        }
        jobs.dupes = Some(progress.clone());
    }
    let app2 = app.clone();
    let out = heavy(move || {
        let st = app2.state::<AppState>();
        let done = std::sync::atomic::AtomicBool::new(false);
        let report = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Relaxed) {
                    let _ = on_progress.send(DupeProgress {
                        stage: progress.stage.load(Relaxed) as u32,
                        done: progress.done.load(Relaxed),
                        total: progress.total.load(Relaxed),
                    });
                    std::thread::sleep(Duration::from_millis(120));
                }
            });
            let r = st.read(|s| {
                if s.mode == Mode::Sample {
                    return Err(AppError::new("The sample survey has no real files to compare. Survey a drive or folder to find duplicates."));
                }
                Ok(dupes::duplicates(&*st.platform, &s.tree, min_size, 4, &progress))
            });
            done.store(true, Relaxed);
            r
        })?;
        let Some(report) = report else { return Ok(None) };
        st.write(|s| {
            s.copies.clear();
            s.groups = report.groups.iter().map(|g| g.copies.clone()).collect();
            for (i, g) in report.groups.iter().enumerate() {
                for id in g.copies.iter().flatten() {
                    s.copies.insert(*id, i);
                }
            }
            Ok(())
        })?;
        st.read(|s| {
            Ok(Some(DupeReport {
                total_groups: report.groups.len() as u32,
                extra: report.groups.iter().map(dupes::Group::extra).sum(),
                unread: report.unread,
                online_only: report.online_only,
                groups: report
                    .groups
                    .iter()
                    .take(SHOWN_GROUPS)
                    .map(|g| DupeGroup {
                        hash: g.hash.clone(),
                        size: g.size,
                        extra: g.extra(),
                        copies: g
                            .copies
                            .iter()
                            .map(|names| names.iter().filter_map(|id| row(s, &st.rules, *id)).collect())
                            .collect(),
                    })
                    .collect(),
            }))
        })
    })
    .await;
    app.state::<AppState>().jobs.lock().dupes = None;
    out
}

#[tauri::command]
pub fn stop_duplicates(state: State<'_, AppState>) {
    if let Some(p) = &state.jobs.lock().dupes {
        p.cancel.store(true, Relaxed);
    }
}

/// Current state of some entries, to refresh lists after a change.
#[tauri::command]
pub async fn rows(app: AppHandle, nodes: Vec<u32>) -> Res<Vec<Row>> {
    heavy(move || {
        let st = app.state::<AppState>();
        st.read(|s| {
            Ok(nodes
                .into_iter()
                .filter(|id| *id == ROOT || !s.tree.is_gone(*id))
                .filter_map(|id| row(s, &st.rules, id))
                .collect())
        })
    })
    .await
}
