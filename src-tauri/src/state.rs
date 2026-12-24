// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! What the running app holds in memory.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use parking_lot::{Mutex, RwLock};

use crate::core::dupes;
use crate::core::owners::Owners;
use crate::core::platform::Platform;
use crate::core::policy::Policy;
use crate::core::rules::Rules;
use crate::core::scan::{Live, Unreadable};
use crate::core::tree::{NodeId, ROOT, Tree};
use crate::db::Db;
use crate::error::{AppError, Res};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Folders,
    FileTable,
    Sample,
}

pub struct Survey {
    pub id: u64,
    pub tree: Tree,
    pub mode: Mode,
    /// FILETIME of the start of the survey.
    pub at: i64,
    pub took_ms: u64,
    pub unreadable: Vec<Unreadable>,
    pub unreadable_total: u64,
    pub basket: BTreeMap<NodeId, ()>,
    /// Grows with every change to the basket or tree.
    pub revision: u64,
    /// Revision the user has reviewed, if it is still current.
    pub reviewed: Option<u64>,
    /// Copies found by the duplicate finder: entry → its group.
    pub copies: HashMap<NodeId, usize>,
    pub groups: Vec<Vec<Vec<NodeId>>>,
    pub owners: Owners,
}

impl Survey {
    pub fn touch(&mut self) {
        self.revision += 1;
        self.reviewed = None;
    }

    pub fn in_basket(&self, id: NodeId) -> bool {
        let mut cur = id;
        loop {
            if self.basket.contains_key(&cur) {
                return true;
            }
            match self.tree.get(cur) {
                Some(n) if cur != ROOT => cur = n.parent,
                _ => return false,
            }
        }
    }

    pub fn basket_bytes(&self) -> u64 {
        self.basket
            .keys()
            .filter_map(|id| self.tree.get(*id))
            .map(|n| n.alloc)
            .sum()
    }

    /// Find an entry by absolute path, removed ones included.
    pub fn locate(&self, path: &Path) -> Option<NodeId> {
        let rel = path.strip_prefix(&self.tree.root_path).ok()?;
        rel.components().try_fold(ROOT, |at, c| {
            let want = c.as_os_str();
            self.tree.child_ids(at).find(|id| {
                self.tree
                    .get(*id)
                    .is_some_and(|n| self.tree.os_name(n) == want)
            })
        })
    }
}

#[derive(Default)]
pub struct Jobs {
    pub scan: Option<Arc<Live>>,
    pub dupes: Option<Arc<dupes::Progress>>,
    pub removal: Option<Arc<AtomicBool>>,
}

pub struct AppState {
    pub platform: Arc<dyn Platform>,
    pub policy: Policy,
    pub rules: Rules,
    pub db: Mutex<Db>,
    pub data_dir: PathBuf,
    pub survey: RwLock<Option<Survey>>,
    pub jobs: Mutex<Jobs>,
    pub next_id: AtomicU64,
    /// Drive to show at once, asked for by a message from the daily look.
    pub asked: Mutex<Option<String>>,
}

impl AppState {
    pub fn new_id(&self) -> u64 {
        self.next_id.fetch_add(1, Relaxed)
    }

    pub fn read<T>(&self, f: impl FnOnce(&Survey) -> Res<T>) -> Res<T> {
        let s = self.survey.read();
        f(s.as_ref().ok_or_else(no_survey)?)
    }

    pub fn write<T>(&self, f: impl FnOnce(&mut Survey) -> Res<T>) -> Res<T> {
        let mut s = self.survey.write();
        f(s.as_mut().ok_or_else(no_survey)?)
    }
}

fn no_survey() -> AppError {
    AppError::new("There is no survey open. Choose a drive or folder first.")
}
