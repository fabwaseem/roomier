// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Thin layer between the window and `core`.

pub mod app;
pub mod basket;
pub mod history;
pub mod programs;
pub mod survey;
pub mod tools;

use serde::Serialize;

use crate::core::category::Category;
use crate::core::policy::Verdict;
use crate::core::rules::{Rules, Safety};
use crate::core::time::to_unix_ms;
use crate::core::tree::{NodeId, ROOT, flags};
use crate::error::{AppError, Res};
use crate::state::{AppState, Mode, Survey};

#[derive(Debug, Clone, Copy, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    File,
    Folder,
    Link,
}

/// One entry as shown in lists.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: NodeId,
    pub name: String,
    /// Folder it is in, below the surveyed place.
    pub folder: String,
    pub kind: EntryKind,
    pub size: u64,
    pub disk: u64,
    pub files: u32,
    /// Newest change in it, Unix milliseconds, 0 when unknown.
    pub changed: i64,
    pub category: Category,
    pub online_only: bool,
    pub cloud: bool,
    pub denied: bool,
    pub shared: bool,
    pub hidden: bool,
    pub in_basket: bool,
    pub rule_title: Option<String>,
    pub safety: Option<Safety>,
}

pub fn row(s: &Survey, rules: &Rules, id: NodeId) -> Option<Row> {
    let n = s.tree.get(id)?;
    let rule = if n.is_dir() || n.alloc > 64 << 20 {
        rules.matching(&s.tree, id)
    } else {
        None
    };
    Some(Row {
        id,
        name: s.tree.name(id),
        folder: if id == ROOT {
            String::new()
        } else {
            s.tree.relative(n.parent)
        },
        kind: if n.has(flags::LINK) {
            EntryKind::Link
        } else if n.is_dir() {
            EntryKind::Folder
        } else {
            EntryKind::File
        },
        size: n.size,
        disk: n.alloc,
        files: n.files,
        changed: to_unix_ms(n.newest),
        category: n.category,
        online_only: n.has(flags::ONLINE_ONLY),
        cloud: n.has(flags::CLOUD),
        denied: n.has(flags::DENIED),
        shared: n.has(flags::HARDLINK),
        hidden: n.has(flags::HIDDEN),
        in_basket: s.in_basket(id),
        rule_title: rule.map(|r| r.title.clone()),
        safety: rule.map(|r| r.safety),
    })
}

/// Why an entry can never go into the basket, if that is so.
pub fn blocked(state: &AppState, s: &Survey, id: NodeId) -> Option<String> {
    let node = s.tree.get(id)?;
    if s.mode == Mode::Sample {
        // The sample has no real paths; only its own rules apply.
        if id == ROOT {
            return Some("This is a whole drive.".into());
        }
    } else if let Verdict::Blocked(why) = state.policy.check(&s.tree.path(id), node.flags) {
        return Some(why);
    }
    if node.has(flags::ONLINE_ONLY) {
        return Some("This is stored online only. Removing it frees nothing here and would delete the cloud copy.".into());
    }
    let (at, rule) = state.rules.must_keep_inside(&s.tree, id)?;
    Some(if at == id {
        format!("{} {}", rule.what, rule.cost)
    } else {
        format!(
            "It contains {} ({}), which must stay.",
            s.tree.name(at),
            rule.title
        )
    })
}

/// Run slow work away from the window's own threads.
pub async fn heavy<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| {
        tracing::error!("task failed: {e}");
        AppError::new("The task stopped unexpectedly. Try again.")
    })?
}

pub fn gone() -> AppError {
    AppError::new(
        "That entry is no longer part of this survey. Survey again to see the current state.",
    )
}
