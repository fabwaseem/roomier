// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use super::{Row, blocked, heavy, row};
use crate::core::platform::BinState;
use crate::core::removal::{self, Check, Method, Problem, Removed};
use crate::core::time::{now, to_unix_ms};
use crate::core::tree::NodeId;
use crate::db::{NewRemoval, Removal, RemovalState};
use crate::error::{AppError, Res};
use crate::state::{AppState, Mode, Survey};

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Basket {
    pub items: Vec<Row>,
    pub bytes: u64,
    /// Entries that were not added, with the reason.
    pub refused: Vec<Refusal>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    pub name: String,
    pub reason: String,
}

fn basket(st: &AppState, s: &Survey, refused: Vec<Refusal>) -> Basket {
    let mut items: Vec<Row> = s
        .basket
        .keys()
        .filter_map(|id| row(s, &st.rules, *id))
        .collect();
    items.sort_by_key(|a| std::cmp::Reverse(a.disk));
    Basket {
        items,
        bytes: s.basket_bytes(),
        refused,
    }
}

#[tauri::command]
pub async fn basket_get(app: AppHandle) -> Res<Basket> {
    heavy(move || {
        let st = app.state::<AppState>();
        st.read(|s| Ok(basket(&st, s, Vec::new())))
    })
    .await
}

#[tauri::command]
pub async fn basket_add(app: AppHandle, nodes: Vec<NodeId>) -> Res<Basket> {
    heavy(move || {
        let st = app.state::<AppState>();
        st.write(|s| {
            let mut refused = Vec::new();
            for id in nodes {
                if s.tree.is_gone(id) || s.in_basket(id) {
                    continue;
                }
                if let Some(reason) = blocked(&st, s, id) {
                    refused.push(Refusal {
                        name: s.tree.name(id),
                        reason,
                    });
                    continue;
                }
                // A folder covers anything inside it that was added before.
                let inside: Vec<NodeId> = s
                    .basket
                    .keys()
                    .copied()
                    .filter(|b| s.tree.is_inside(*b, id))
                    .collect();
                for b in inside {
                    s.basket.remove(&b);
                }
                s.basket.insert(id, ());
            }
            s.touch();
            Ok(basket(&st, s, refused))
        })
    })
    .await
}

#[tauri::command]
pub async fn basket_remove(app: AppHandle, nodes: Vec<NodeId>) -> Res<Basket> {
    heavy(move || {
        let st = app.state::<AppState>();
        st.write(|s| {
            for id in nodes {
                s.basket.remove(&id);
            }
            s.touch();
            Ok(basket(&st, s, Vec::new()))
        })
    })
    .await
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub path: String,
    pub what: String,
}

fn findings(list: &[Problem]) -> Vec<Finding> {
    list.iter()
        .map(|p| Finding {
            path: p.path.to_string_lossy().into_owned(),
            what: p.what.clone(),
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewItem {
    pub id: NodeId,
    pub path: String,
    pub name: String,
    pub is_folder: bool,
    pub files: u64,
    pub folders: u64,
    pub disk: u64,
    /// Not empty: this item will be left alone.
    pub problems: Vec<Finding>,
    /// Things worth knowing that do not stop it.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    /// Must be handed back to remove anything.
    pub token: u64,
    pub items: Vec<ReviewItem>,
    pub ready: u32,
    pub files: u64,
    pub freed: u64,
    pub sample: bool,
    /// Room left in the Recycle Bin; `None` when there is no bin.
    pub bin_room: Option<u64>,
    pub bin_capacity: Option<u64>,
}

/// At least one copy of every duplicate must stay.
fn last_copy(s: &Survey, st: &AppState, id: NodeId) -> Option<String> {
    let group = s.groups.get(*s.copies.get(&id)?)?;
    let kept = group.iter().flatten().any(|c| {
        !s.in_basket(*c)
            && !s.tree.is_gone(*c)
            && s.tree.get(*c).is_some_and(|n| {
                st.platform
                    .facts(&s.tree.path(*c))
                    .is_ok_and(|f| f.size == n.size && f.mtime == n.mtime)
            })
    });
    (!kept).then(|| "this would remove every copy, so none would be left".into())
}

fn duplicates_inside(s: &Survey, st: &AppState, id: NodeId) -> Vec<Problem> {
    s.copies
        .keys()
        .filter(|c| s.tree.is_inside(**c, id))
        .filter_map(|c| {
            Some(Problem {
                path: s.tree.path(*c),
                what: last_copy(s, st, *c)?,
            })
        })
        // A folder full of duplicates may be the only place left for them,
        // which matters only for copies the user marked as such.
        .filter(|_| s.copies.contains_key(&id))
        .take(1)
        .collect()
}

#[tauri::command]
pub async fn basket_review(app: AppHandle) -> Res<Review> {
    let stop = begin(&app)?;
    let app2 = app.clone();
    let out = heavy(move || {
        let st = app2.state::<AppState>();
        let review = st.read(|s| {
            let sample = s.mode == Mode::Sample;
            let mut items = Vec::new();
            let mut sum = Check::default();
            let mut ready = 0;
            for &id in s.basket.keys() {
                let Some(n) = s.tree.get(id) else { continue };
                let mut check = if sample {
                    Check { files: u64::from(n.files), plain_bytes: n.alloc, ..Check::default() }
                } else {
                    removal::inspect(&*st.platform, &st.policy, &s.tree, id, &stop)
                };
                if !sample {
                    check.problems.extend(duplicates_inside(s, &st, id));
                }
                if let Some(reason) = blocked(&st, s, id)
                    && check.ok()
                {
                    check.problems.push(Problem { path: s.tree.path(id), what: reason });
                }
                let mut notes = Vec::new();
                if check.git {
                    notes.push("Contains a Git history. Commits that were never pushed would go with it.".to_owned());
                }
                if check.cloud_files > 0 {
                    notes.push("Synced with a cloud service, so it is removed there and on your other devices too.".to_owned());
                }
                match check.shared_elsewhere() {
                    0 => {}
                    1 => notes.push("One file is also used under another name, so it frees no space by itself.".to_owned()),
                    n => notes.push(format!("{n} files are also used under other names, so they free no space by themselves.")),
                }
                if check.links > 0 {
                    notes.push("Contains links to other places. Only the links go, not what they lead to.".to_owned());
                }
                items.push(ReviewItem {
                    id,
                    path: s.tree.path(id).to_string_lossy().into_owned(),
                    name: s.tree.name(id),
                    is_folder: n.is_dir(),
                    files: check.files,
                    folders: check.folders,
                    disk: n.alloc,
                    problems: findings(&check.problems),
                    notes,
                });
                if check.ok() {
                    ready += 1;
                    sum.merge(check);
                }
            }
            items.sort_by_key(|a| std::cmp::Reverse(a.disk));
            let bin = if sample { BinState::Off } else { st.platform.bin_state(&s.tree.root_path) };
            let (bin_room, bin_capacity) = match bin {
                BinState::On { capacity, used } => (Some(capacity.saturating_sub(used)), Some(capacity)),
                BinState::Off => (None, None),
            };
            Ok(Review { token: s.revision, ready, files: sum.files, freed: sum.freed(), items, sample, bin_room, bin_capacity })
        })?;
        st.write(|s| {
            if s.revision == review.token {
                s.reviewed = Some(review.token);
            }
            Ok(())
        })?;
        Ok(review)
    })
    .await;
    app.state::<AppState>().jobs.lock().removal = None;
    out
}

fn begin(app: &AppHandle) -> Res<Arc<AtomicBool>> {
    let st = app.state::<AppState>();
    let mut jobs = st.jobs.lock();
    if jobs.scan.is_some() || jobs.dupes.is_some() || jobs.removal.is_some() {
        return Err(AppError::new(
            "Another task is still running. Wait for it to finish or stop it, then try again.",
        ));
    }
    let stop = Arc::new(AtomicBool::new(false));
    jobs.removal = Some(stop.clone());
    Ok(stop)
}

#[tauri::command]
pub fn stop_removal(state: State<'_, AppState>) {
    if let Some(stop) = &state.jobs.lock().removal {
        stop.store(true, Relaxed);
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum RemoveHow {
    RecycleBin,
    Permanent,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RemoveProgress {
    pub done: u32,
    pub total: u32,
    pub current: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct KeptItem {
    pub path: String,
    pub partly: bool,
    pub problems: Vec<Finding>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RemoveResult {
    pub batch: i64,
    pub removed: u32,
    pub freed: u64,
    pub permanent: bool,
    pub kept: Vec<KeptItem>,
}

#[tauri::command]
pub async fn basket_empty(
    app: AppHandle,
    token: u64,
    how: RemoveHow,
    on_progress: Channel<RemoveProgress>,
) -> Res<RemoveResult> {
    let stop = begin(&app)?;
    let app2 = app.clone();
    let out = heavy(move || empty(&app2, token, how, &stop, &on_progress)).await;
    app.state::<AppState>().jobs.lock().removal = None;
    out
}

fn empty(
    app: &AppHandle,
    token: u64,
    how: RemoveHow,
    stop: &AtomicBool,
    ch: &Channel<RemoveProgress>,
) -> Res<RemoveResult> {
    let st = app.state::<AppState>();
    let ids: Vec<NodeId> = st.write(|s| {
        if s.mode == Mode::Sample {
            return Err(AppError::new("This is the sample survey. Nothing in it exists on your PC, so there is nothing to remove."));
        }
        if s.reviewed != Some(token) || s.revision != token {
            return Err(AppError::new("The basket changed after you reviewed it. Review it once more."));
        }
        // One review, one removal.
        s.reviewed = None;
        Ok(s.basket.keys().copied().collect())
    })?;
    let batch = st.db.lock().next_batch()?;
    let permanent = how == RemoveHow::Permanent;
    let total = ids.len() as u32;
    let mut out = RemoveResult {
        batch,
        removed: 0,
        freed: 0,
        permanent,
        kept: Vec::new(),
    };
    for (i, id) in ids.into_iter().enumerate() {
        if stop.load(Relaxed) {
            break;
        }
        let (path, result, log) = st.read(|s| {
            let path = s.tree.path(id);
            let _ = ch.send(RemoveProgress {
                done: i as u32,
                total,
                current: path.to_string_lossy().into_owned(),
            });
            let objection = duplicates_inside(s, &st, id)
                .into_iter()
                .chain(blocked(&st, s, id).map(|what| Problem {
                    path: path.clone(),
                    what,
                }))
                .collect::<Vec<_>>();
            if !objection.is_empty() {
                return Ok((
                    path,
                    Removed::Kept {
                        problems: objection,
                    },
                    None,
                ));
            }
            let n = s.tree.get(id).ok_or_else(super::gone)?;
            // Written first, so a crash midway still leaves a trace.
            let log = st.db.lock().begin_removal(&NewRemoval {
                batch,
                at: to_unix_ms(now()),
                original: &path.to_string_lossy(),
                file_id: n.file_id,
                bytes: n.alloc,
                files: u64::from(n.files),
                is_folder: n.is_dir(),
                permanent,
            })?;
            let method = if permanent {
                Method::Permanent
            } else {
                Method::RecycleBin
            };
            let r = removal::remove(&*st.platform, &st.policy, &s.tree, id, method, stop);
            Ok((path, r, Some(log)))
        })?;
        let shown = path.to_string_lossy().into_owned();
        // The path is worth repeating only when it is something inside the item.
        let first = |p: &[Problem]| {
            p.first().map(|p| {
                if p.path == path {
                    let mut c = p.what.chars();
                    c.next()
                        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
                } else {
                    format!("{}: {}", p.path.display(), p.what)
                }
            })
        };
        let (state, bin, note, gone): (_, Option<PathBuf>, _, Vec<NodeId>) = match result {
            Removed::Recycled { bin_path, freed } => {
                out.removed += 1;
                out.freed += freed;
                (RemovalState::Recycled, Some(bin_path), None, vec![id])
            }
            Removed::Deleted { freed } => {
                out.removed += 1;
                out.freed += freed;
                (RemovalState::Deleted, None, None, vec![id])
            }
            Removed::Partly { gone, problems } => {
                let note = first(&problems);
                out.kept.push(KeptItem {
                    path: shown,
                    partly: true,
                    problems: findings(&problems),
                });
                (RemovalState::Partly, None, note, gone)
            }
            Removed::Kept { problems } => {
                let note = first(&problems);
                out.kept.push(KeptItem {
                    path: shown,
                    partly: false,
                    problems: findings(&problems),
                });
                (RemovalState::Kept, None, note, Vec::new())
            }
        };
        if let Some(log) = log {
            let bin = bin.map(|b| b.to_string_lossy().into_owned());
            st.db
                .lock()
                .finish_removal(log, state, bin.as_deref(), note.as_deref())?;
        }
        if !gone.is_empty() {
            st.write(|s| {
                for g in gone {
                    s.tree.mark_removed(g);
                }
                if s.tree.is_gone(id) {
                    s.basket.remove(&id);
                }
                s.touch();
                Ok(())
            })?;
        }
    }
    let _ = ch.send(RemoveProgress {
        done: total,
        total,
        current: String::new(),
    });
    Ok(out)
}

#[tauri::command]
pub async fn removal_log(app: AppHandle) -> Res<Vec<Removal>> {
    heavy(move || Ok(app.state::<AppState>().db.lock().removals(2000)?)).await
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UndoResult {
    pub restored: u32,
    pub failed: Vec<Refusal>,
}

/// Bring back entries from the Recycle Bin by log number.
#[tauri::command]
pub async fn undo_removals(app: AppHandle, ids: Vec<i64>) -> Res<UndoResult> {
    begin(&app)?;
    let app2 = app.clone();
    let out = heavy(move || {
        let st = app2.state::<AppState>();
        let want: HashSet<i64> = ids.into_iter().collect();
        let log = st.db.lock().removals(100_000)?;
        let mut out = UndoResult {
            restored: 0,
            failed: Vec::new(),
        };
        for r in log
            .iter()
            .filter(|r| want.contains(&r.id) && r.state == RemovalState::Recycled)
        {
            let Some(bin) = &r.bin_path else { continue };
            let original = Path::new(&r.original);
            match removal::undo(&*st.platform, Path::new(bin), original, r.file_id) {
                Ok(()) => {
                    out.restored += 1;
                    st.db
                        .lock()
                        .finish_removal(r.id, RemovalState::Restored, None, None)?;
                    // If the open survey knew it, put it back on the map.
                    let mut slot = st.survey.write();
                    if let Some(s) = slot.as_mut()
                        && s.mode != Mode::Sample
                        && let Some(id) = s.locate(original)
                    {
                        s.tree.mark_restored(id);
                        s.touch();
                    }
                }
                Err(reason) => out.failed.push(Refusal {
                    name: r.original.clone(),
                    reason,
                }),
            }
        }
        Ok(out)
    })
    .await;
    app.state::<AppState>().jobs.lock().removal = None;
    out
}
