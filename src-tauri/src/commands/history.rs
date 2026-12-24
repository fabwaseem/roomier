// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::programs::Owner;
use super::{Row, gone, heavy, row};
use crate::core::history::{self, Change};
use crate::core::owners::Evidence;
use crate::core::rules::Safety;
use crate::core::sample;
use crate::core::time::{from_unix_ms, to_unix_ms};
use crate::core::tree::{NodeId, ROOT};
use crate::db::{Cleared, FolderSize, Snapshot};
use crate::error::{AppError, Res};
use crate::state::{AppState, Mode, Survey};

const DAY_MS: i64 = 86_400_000;

/// The sample's invented history. Its ids are negative, so they can never be
/// mistaken for something in the database.
pub(super) fn sample_shots(s: &Survey) -> Vec<Snapshot> {
    let now = to_unix_ms(s.at);
    sample::PAST_DAYS
        .iter()
        .enumerate()
        .map(|(i, days)| {
            let all = sample::past(&s.tree, s.at, *days);
            let top = all.iter().find(|f| f.path.is_empty());
            Snapshot {
                id: -(i as i64) - 1,
                root: sample::ROOT_PATH.into(),
                taken: now - days * DAY_MS,
                bytes: top.map_or(0, |f| f.bytes as i64),
                files: top.map_or(0, |f| i64::from(f.files)),
                free: None,
            }
        })
        .collect()
}

pub(super) fn folders_of(st: &AppState, id: i64) -> Res<Vec<FolderSize>> {
    if id >= 0 {
        return Ok(st.db.lock().snapshot_folders(id)?);
    }
    st.read(|s| {
        let days = usize::try_from(-id - 1)
            .ok()
            .and_then(|i| sample::PAST_DAYS.get(i))
            .filter(|_| s.mode == Mode::Sample)
            .ok_or_else(gone)?;
        Ok(sample::past(&s.tree, s.at, *days))
    })
}

#[tauri::command]
pub async fn snapshots(app: AppHandle) -> Res<Vec<Snapshot>> {
    heavy(move || {
        let st = app.state::<AppState>();
        let mut all = st.db.lock().snapshots()?;
        if let Some(s) = st.survey.read().as_ref()
            && s.mode == Mode::Sample
        {
            all.extend(sample_shots(s));
        }
        Ok(all)
    })
    .await
}

#[tauri::command]
pub async fn snapshot_save(app: AppHandle) -> Res<i64> {
    heavy(move || {
        let st = app.state::<AppState>();
        st.read(|s| {
            if s.mode == Mode::Sample {
                return Err(AppError::new("The sample survey cannot be kept as a snapshot. Survey a drive or folder first."));
            }
            super::survey::save_snapshot(&st, s)
        })
    })
    .await
}

#[tauri::command]
pub async fn snapshot_delete(app: AppHandle, id: i64) -> Res<()> {
    heavy(move || Ok(app.state::<AppState>().db.lock().delete_snapshot(id)?)).await
}

#[tauri::command]
pub async fn snapshot_compare(app: AppHandle, before: i64, after: i64) -> Res<Vec<Change>> {
    heavy(move || {
        let st = app.state::<AppState>();
        let (a, b) = (folders_of(&st, before)?, folders_of(&st, after)?);
        let (a, b) = history::comparable(&a, &b);
        Ok(history::compare(&a, &b, &|_| false, 500))
    })
    .await
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LiveChange {
    pub change: Change,
    /// The folder in the open survey; none if it is gone.
    pub row: Option<Row>,
    pub owner: Option<Owner>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Delta {
    pub id: NodeId,
    pub bytes: i64,
}

/// A cache that was cleared before and has been made again since.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Again {
    pub row: Row,
    pub title: String,
    pub times: u32,
    pub last: i64,
    pub cleared: u64,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WhatChanged {
    pub baseline: Snapshot,
    pub now: u64,
    pub changes: Vec<LiveChange>,
    /// Every folder that changed, for the map.
    pub deltas: Vec<Delta>,
}

/// The earlier survey to compare the open one with.
pub(super) fn earlier(s: &Survey, saved: Vec<Snapshot>, wanted: Option<i64>) -> Option<Snapshot> {
    let root = s.tree.root_path.to_string_lossy();
    let at = to_unix_ms(s.at);
    let shots = match s.mode {
        Mode::Sample => sample_shots(s),
        _ => saved.into_iter().filter(|x| x.root == root).collect(),
    };
    let taken: Vec<_> = shots.iter().map(|x| (x.id, x.taken)).collect();
    let id = wanted.or_else(|| history::baseline(&taken, at));
    shots.into_iter().find(|x| Some(x.id) == id && x.taken < at)
}

/// The open survey against an earlier one. `None` when there is no earlier one.
#[tauri::command]
pub async fn what_changed(app: AppHandle, baseline: Option<i64>) -> Res<Option<WhatChanged>> {
    heavy(move || {
        let st = app.state::<AppState>();
        let saved = st.db.lock().snapshots()?;
        let Some(base) = st.read(|s| Ok(earlier(s, saved, baseline)))? else {
            return Ok(None);
        };
        let before = folders_of(&st, base.id)?;
        st.read(|s| {
            let (before, after) = history::comparable(&before, &history::folders(&s.tree));
            let find = |p: &str| {
                if p.is_empty() {
                    return Some(ROOT);
                }
                s.locate(&s.tree.root_path.join(p))
                    .filter(|id| !s.tree.is_gone(*id))
            };
            let whole = |p: &str| {
                find(p).is_some_and(|id| {
                    // A program's own folder is one thing, whatever is in it.
                    s.owners
                        .claims
                        .get(&id)
                        .is_some_and(|c| c.evidence != Evidence::PublisherName)
                        || st
                            .rules
                            .matching(&s.tree, id)
                            .is_some_and(|r| r.safety != Safety::Check)
                })
            };
            let changes = history::compare(&before, &after, &whole, 300)
                .into_iter()
                .map(|change| {
                    let at = find(&change.path);
                    LiveChange {
                        row: at.and_then(|id| row(s, &st.rules, id)),
                        owner: at.and_then(|id| super::programs::owner(s, id)),
                        change,
                    }
                })
                .collect();
            Ok(Some(WhatChanged {
                now: s.tree.get(ROOT).map_or(0, |n| n.alloc),
                changes,
                deltas: history::deltas(&before, &after, 3000)
                    .into_iter()
                    .filter_map(|(p, bytes)| {
                        Some(Delta {
                            id: find(p)?,
                            bytes,
                        })
                    })
                    .collect(),
                baseline: base,
            }))
        })
    })
    .await
}

/// The largest files in a folder that were written since a moment.
#[tauri::command]
pub async fn written_since(app: AppHandle, node: NodeId, since: i64) -> Res<Vec<Row>> {
    heavy(move || {
        let st = app.state::<AppState>();
        st.read(|s| {
            if s.tree.is_gone(node) {
                return Err(gone());
            }
            Ok(
                history::written_since(&s.tree, node, from_unix_ms(since), 5)
                    .into_iter()
                    .filter_map(|id| row(s, &st.rules, id))
                    .collect(),
            )
        })
    })
    .await
}

/// Only folders the user removed before at this very path, and only where the
/// explanation says they can be made again. Nothing is chosen for the user:
/// adding them to the basket and the review stay the same as ever.
fn regrown(st: &AppState, s: &Survey, cleared: Vec<Cleared>) -> Vec<Again> {
    let mut merged: HashMap<NodeId, Again> = HashMap::new();
    for c in cleared {
        let Some(id) = s
            .locate(Path::new(&c.original))
            .filter(|id| *id != ROOT && !s.tree.is_gone(*id))
        else {
            continue;
        };
        let Some(rule) = st
            .rules
            .matching(&s.tree, id)
            .filter(|r| r.safety == Safety::Rebuilds)
        else {
            continue;
        };
        if super::blocked(st, s, id).is_some() {
            continue;
        }
        if let Some(row) = row(s, &st.rules, id).filter(|r| r.disk > 0) {
            merged.insert(
                id,
                Again {
                    row,
                    title: rule.title.clone(),
                    times: c.times,
                    last: c.last,
                    cleared: c.bytes,
                },
            );
        }
    }
    let mut out: Vec<Again> = merged.into_values().collect();
    out.sort_by(|a, b| b.row.disk.cmp(&a.row.disk).then(a.row.id.cmp(&b.row.id)));
    out
}

#[tauri::command]
pub async fn cleared_again(app: AppHandle) -> Res<Vec<Again>> {
    heavy(move || {
        let st = app.state::<AppState>();
        let saved = st.db.lock().cleared_folders()?;
        st.read(|s| {
            let list = if s.mode == Mode::Sample {
                let now = to_unix_ms(s.at);
                sample::CLEARED
                    .iter()
                    .map(|(path, times, days, bytes)| Cleared {
                        original: std::path::Path::new(sample::ROOT_PATH)
                            .join(sample::as_here(path))
                            .to_string_lossy()
                            .into_owned(),
                        times: *times,
                        last: now - days * DAY_MS,
                        bytes: *bytes,
                    })
                    .collect()
            } else {
                saved
            };
            Ok(regrown(&st, s, list))
        })
    })
    .await
}
