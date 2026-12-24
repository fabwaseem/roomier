// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use std::collections::BTreeMap;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::history::{earlier, folders_of};
use super::{Row, heavy, row};
use crate::core::owners::Evidence;
use crate::core::tree::{NodeId, ROOT};
use crate::db::Snapshot;
use crate::error::{AppError, Res};
use crate::state::{AppState, Survey};

/// Whose folder this is, and the evidence for it.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Owner {
    pub name: String,
    pub evidence: Evidence,
    /// The folder the evidence is about, below the surveyed place.
    pub folder: String,
}

pub fn owner(s: &Survey, id: NodeId) -> Option<Owner> {
    let (at, claim) = s.owners.of(&s.tree, id)?;
    Some(Owner {
        name: s.owners.programs.get(claim.program)?.name.clone(),
        evidence: claim.evidence,
        folder: s.tree.relative(at),
    })
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProgramPlace {
    pub row: Row,
    pub evidence: Evidence,
    /// Without what other programs keep inside it.
    pub bytes: u64,
    pub change: Option<i64>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProgramRow {
    pub name: String,
    pub publisher: String,
    pub installed: bool,
    pub bytes: u64,
    pub change: Option<i64>,
    /// The size Windows shows for it.
    pub listed: Option<u64>,
    /// Largest first.
    pub places: Vec<ProgramPlace>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Programs {
    pub baseline: Option<Snapshot>,
    pub list: Vec<ProgramRow>,
    /// Folders in the usual places for program data that fit no program.
    pub unmatched: Vec<Row>,
    pub matched: u64,
    pub total: u64,
}

/// What each program takes up in all its places, and how much that grew.
#[tauri::command]
pub async fn programs(app: AppHandle) -> Res<Programs> {
    heavy(move || {
        let st = app.state::<AppState>();
        let saved = st.db.lock().snapshots()?;
        let baseline = st.read(|s| Ok(earlier(s, saved, None)))?;
        let before = match &baseline {
            Some(b) => Some(folders_of(&st, b.id)?),
            None => None,
        };
        st.read(|s| {
            let mut by_program: BTreeMap<usize, Vec<ProgramPlace>> = BTreeMap::new();
            for (claim, held) in s.owners.held(&s.tree, before.as_deref()) {
                let Some(row) = row(s, &st.rules, held.at) else {
                    continue;
                };
                by_program
                    .entry(claim.program)
                    .or_default()
                    .push(ProgramPlace {
                        row,
                        evidence: claim.evidence,
                        bytes: held.bytes,
                        change: held.before.map(|b| held.bytes as i64 - b as i64),
                    });
            }
            let mut list: Vec<ProgramRow> = by_program
                .into_iter()
                .filter_map(|(i, mut places)| {
                    let p = s.owners.programs.get(i)?;
                    places.sort_by_key(|x| std::cmp::Reverse(x.bytes));
                    Some(ProgramRow {
                        name: p.name.clone(),
                        publisher: p.publisher.clone(),
                        installed: p.installed,
                        bytes: places.iter().map(|x| x.bytes).sum(),
                        change: places.iter().map(|x| x.change).sum(),
                        listed: p.listed,
                        places,
                    })
                })
                .filter(|p| p.bytes > 0 || p.change.is_some_and(|c| c != 0))
                .collect();
            list.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
            let mut unmatched: Vec<Row> = s
                .owners
                .unclaimed
                .iter()
                .filter(|id| !s.tree.is_gone(**id))
                .filter_map(|id| row(s, &st.rules, *id))
                .filter(|r| r.disk >= 1 << 20)
                .collect();
            unmatched.sort_by_key(|r| std::cmp::Reverse(r.disk));
            unmatched.truncate(200);
            Ok(Programs {
                matched: list.iter().map(|p| p.bytes).sum(),
                total: s.tree.get(ROOT).map_or(0, |n| n.alloc),
                baseline,
                list,
                unmatched,
            })
        })
    })
    .await
}

/// Windows' own page for uninstalling. Roomier never uninstalls anything.
#[tauri::command]
pub async fn open_installed_apps() -> Res<()> {
    heavy(|| {
        crate::os::open_url("ms-settings:appsfeatures").map_err(|_| {
            AppError::new(
                "Windows Settings could not be opened. Open Settings, then Apps, then Installed apps yourself.",
            )
        })
    })
    .await
}
