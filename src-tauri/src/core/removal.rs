// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The only code that takes things off the disk.
//!
//! Order of events for each item: policy, location, full comparison with the
//! survey, the removal itself, then a second comparison of what landed in the
//! Recycle Bin. Any doubt means the item stays.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use super::platform::{BIN, BinState, Facts, Listed, Platform};
use super::policy::{Policy, Verdict};
use super::scan::plain_reason;
use super::tree::{Node, NodeId, ROOT, Tree, flags};

/// Attributes that change what removing an entry would mean.
const KIND: u16 = flags::DIR | flags::LINK | flags::ONLINE_ONLY | flags::MOUNT;
const MAX_PROBLEMS: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub path: PathBuf,
    pub what: String,
}

/// Outcome of comparing an item on disk with the survey.
#[derive(Debug, Default)]
pub struct Check {
    pub problems: Vec<Problem>,
    pub files: u64,
    pub folders: u64,
    pub links: u64,
    /// Space used by files with a single name.
    pub plain_bytes: u64,
    /// File id → (names inside the selection, names in total, bytes).
    pub shared: HashMap<u64, (u32, u32, u64)>,
    pub cloud_files: u64,
    pub git: bool,
}

impl Check {
    pub fn ok(&self) -> bool {
        self.problems.is_empty()
    }

    fn problem(&mut self, path: &Path, what: impl Into<String>) {
        if self.problems.len() < MAX_PROBLEMS {
            self.problems.push(Problem {
                path: path.to_path_buf(),
                what: what.into(),
            });
        }
    }

    /// Space that comes back. A file with other names elsewhere frees nothing.
    pub fn freed(&self) -> u64 {
        self.plain_bytes
            + self
                .shared
                .values()
                .filter(|(here, total, _)| here >= total)
                .map(|(_, _, bytes)| bytes)
                .sum::<u64>()
    }

    pub fn shared_elsewhere(&self) -> u64 {
        self.shared
            .values()
            .filter(|(here, total, _)| here < total)
            .count() as u64
    }

    pub fn merge(&mut self, other: Check) {
        self.files += other.files;
        self.folders += other.folders;
        self.links += other.links;
        self.plain_bytes += other.plain_bytes;
        self.cloud_files += other.cloud_files;
        self.git |= other.git;
        for (id, (here, total, bytes)) in other.shared {
            let e = self.shared.entry(id).or_insert((0, total, bytes));
            e.0 += here;
        }
        self.problems.extend(other.problems);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// Open every file and read its facts from the handle.
    Handles,
    /// Compare folder listings only. Used on the copy in the bin.
    Listings,
}

/// Compare `base` on disk with survey entry `id`, all the way down.
pub fn compare(
    platform: &dyn Platform,
    tree: &Tree,
    id: NodeId,
    base: &Path,
    depth: Depth,
    cancel: &AtomicBool,
) -> Check {
    let mut out = Check::default();
    let Some(node) = tree.get(id) else {
        out.problem(base, "it is not part of this survey");
        return out;
    };
    match platform.facts(base) {
        Err(e) => {
            out.problem(base, plain_reason(&e));
            return out;
        }
        Ok(f) => {
            if f.volume_serial != tree.volume_serial {
                out.problem(base, "it is on a different drive than when surveyed");
                return out;
            }
            if let Some(why) = difference(node, &f) {
                out.problem(base, why);
                return out;
            }
            if !node.is_dir() {
                count_file(&mut out, node, &f);
                return out;
            }
        }
    }
    let mut buf = Vec::new();
    let mut stack = vec![(id, base.to_path_buf())];
    while let Some((dir, path)) = stack.pop() {
        if cancel.load(Relaxed) {
            out.problem(&path, "the check was stopped");
            return out;
        }
        if out.problems.len() >= MAX_PROBLEMS {
            return out;
        }
        out.folders += 1;
        if tree.get(dir).is_some_and(|n| n.has(flags::DENIED)) {
            out.problem(&path, "the survey could not look inside");
            continue;
        }
        let mut expected: HashMap<&[u8], (NodeId, &Node)> = tree
            .children(dir)
            .map(|(c, n)| (tree.name_bytes(n), (c, n)))
            .collect();
        let mut entries: Vec<Listed> = Vec::with_capacity(expected.len());
        if let Err(e) = platform.list(&path, &mut buf, &mut |e| entries.push(e)) {
            out.problem(&path, plain_reason(&e));
            continue;
        }
        for e in entries {
            let here = path.join(&e.name);
            let Some((child, node)) = expected.remove(e.name.as_encoded_bytes()) else {
                out.problem(&here, "it was added after the survey");
                continue;
            };
            if node.flags & KIND != e.flags & KIND {
                out.problem(&here, "it is a different kind of item now");
                continue;
            }
            if node.has(flags::ONLINE_ONLY) {
                out.problem(
                    &here,
                    "it is stored online only, so removing it would delete the cloud copy",
                );
                continue;
            }
            if node.has(flags::MOUNT) {
                out.problem(&here, "another drive is mounted there");
                continue;
            }
            if node.has(flags::LINK) {
                out.links += 1;
                continue;
            }
            if node.is_dir() {
                if e.name.eq_ignore_ascii_case(".git") {
                    out.git = true;
                }
                if node.file_id != 0 && e.file_id != 0 && node.file_id != e.file_id {
                    out.problem(&here, "it was replaced after the survey");
                    continue;
                }
                stack.push((child, here));
                continue;
            }
            if depth == Depth::Listings {
                if node.file_id != 0 && e.file_id != 0 && node.file_id != e.file_id {
                    out.problem(&here, "it was replaced after the survey");
                } else {
                    out.files += 1;
                }
                continue;
            }
            match platform.facts(&here) {
                Err(e) => out.problem(&here, plain_reason(&e)),
                Ok(f) => match difference(node, &f) {
                    Some(why) => out.problem(&here, why),
                    None => count_file(&mut out, node, &f),
                },
            }
        }
        for (name, _) in expected.into_values().map(|(c, _)| (tree.name(c), ())) {
            out.problem(&path.join(name), "it is no longer there");
        }
    }
    out
}

fn count_file(out: &mut Check, node: &Node, f: &Facts) {
    out.files += 1;
    if f.flags & flags::CLOUD != 0 {
        out.cloud_files += 1;
    }
    if f.links > 1 {
        // The survey keeps the space on one name only, so use the logical
        // size when this name is one of the others.
        let bytes = if node.alloc > 0 { node.alloc } else { f.size };
        let e = out.shared.entry(f.file_id).or_insert((0, f.links, bytes));
        e.0 += 1;
        e.2 = e.2.max(node.alloc);
    } else {
        out.plain_bytes += node.alloc;
    }
}

fn difference(node: &Node, f: &Facts) -> Option<&'static str> {
    if node.flags & KIND != f.flags & KIND {
        return Some("it is a different kind of item now");
    }
    if node.file_id != 0 && node.file_id != f.file_id {
        return Some("it was replaced after the survey");
    }
    if node.is_dir() {
        return None;
    }
    if node.size != f.size {
        return Some("its size changed after the survey");
    }
    if node.mtime != f.mtime {
        return Some("it was changed after the survey");
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    RecycleBin,
    Permanent,
}

#[derive(Debug)]
pub enum Removed {
    /// Moved to the Recycle Bin and confirmed there.
    Recycled { bin_path: PathBuf, freed: u64 },
    /// Deleted for good.
    Deleted { freed: u64 },
    /// Part of a folder was deleted for good before something stopped it.
    Partly {
        gone: Vec<NodeId>,
        problems: Vec<Problem>,
    },
    /// Nothing was touched.
    Kept { problems: Vec<Problem> },
}

fn kept(path: &Path, what: impl Into<String>) -> Removed {
    Removed::Kept {
        problems: vec![Problem {
            path: path.to_path_buf(),
            what: what.into(),
        }],
    }
}

/// Everything that must hold before `id` may go. Used for the review and again
/// immediately before removal.
pub fn inspect(
    platform: &dyn Platform,
    policy: &Policy,
    tree: &Tree,
    id: NodeId,
    cancel: &AtomicBool,
) -> Check {
    let path = tree.path(id);
    let mut out = Check::default();
    let Some(node) = tree.get(id).filter(|_| id != ROOT || tree.len() > 1) else {
        out.problem(&path, "it is not part of this survey");
        return out;
    };
    if tree.is_gone(id) {
        out.problem(&path, "it was already removed");
        return out;
    }
    if let Verdict::Blocked(why) = policy.check(&path, node.flags) {
        out.problem(&path, why);
        return out;
    }
    // If a folder above was swapped for a junction, the real place differs.
    match platform.actual_location(&path) {
        Err(e) => {
            out.problem(&path, plain_reason(&e));
            return out;
        }
        Ok(real) => {
            if !same_path(&real, &path) {
                out.problem(&path, "a folder above it now leads somewhere else");
                return out;
            }
        }
    }
    let mut check = compare(platform, tree, id, &path, Depth::Handles, cancel);
    check.git |= path
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(".git"));
    check
}

/// Linux tells `a` and `A` apart, and macOS reports names exactly as stored.
#[cfg(unix)]
fn same_path(a: &Path, b: &Path) -> bool {
    a == b
}

#[cfg(windows)]
fn same_path(a: &Path, b: &Path) -> bool {
    a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
}

/// Why the Recycle Bin cannot take an item of this size, if it cannot.
pub fn bin_objection(state: BinState, bytes: u64) -> Option<String> {
    match state {
        BinState::Off => Some(format!(
            "this drive has no {BIN}, or it is turned off, so it could not be undone"
        )),
        BinState::On { capacity, .. } if bytes > capacity => {
            Some(format!("it is larger than the {BIN} on this drive allows"))
        }
        BinState::On { .. } => None,
    }
}

pub fn remove(
    platform: &dyn Platform,
    policy: &Policy,
    tree: &Tree,
    id: NodeId,
    method: Method,
    cancel: &AtomicBool,
) -> Removed {
    let path = tree.path(id);
    let check = inspect(platform, policy, tree, id, cancel);
    if !check.ok() {
        return Removed::Kept {
            problems: check.problems,
        };
    }
    match method {
        Method::RecycleBin => recycle(platform, tree, id, &path, &check),
        Method::Permanent => delete(platform, tree, id, &path, &check, cancel),
    }
}

fn recycle(
    platform: &dyn Platform,
    tree: &Tree,
    id: NodeId,
    path: &Path,
    check: &Check,
) -> Removed {
    let logical = tree.get(id).map_or(0, |n| n.size.max(n.alloc));
    if let Some(why) = bin_objection(platform.bin_state(path), logical) {
        return kept(path, why);
    }
    let bin_path = match platform.recycle(path) {
        Ok(p) => p,
        Err(e) => {
            let still = platform.facts(path).is_ok();
            let what = if still {
                plain_reason(&e)
            } else {
                format!("{}. Look for it in the {BIN}", plain_reason(&e))
            };
            return kept(path, what);
        }
    };
    // Something may have changed in the instant before the move. The copy in
    // the bin can no longer change by path, so compare that one too.
    if !platform.can_look_in_bin(&bin_path) {
        return Removed::Recycled {
            bin_path,
            freed: check.freed(),
        };
    }
    let never = AtomicBool::new(false);
    let after = compare(platform, tree, id, &bin_path, Depth::Listings, &never);
    if !after.ok() {
        let mut problems = after.problems;
        let note = match platform.restore(&bin_path, path) {
            Ok(()) => "it changed while being removed, so it was put back".to_owned(),
            Err(e) => format!(
                "it changed while being removed and is now in the {BIN} ({})",
                plain_reason(&e)
            ),
        };
        problems.insert(
            0,
            Problem {
                path: path.to_path_buf(),
                what: note,
            },
        );
        return Removed::Kept { problems };
    }
    Removed::Recycled {
        bin_path,
        freed: check.freed(),
    }
}

/// Delete for good, one open handle at a time. Each handle is compared with the
/// survey, so a file swapped in at the last moment survives.
fn delete(
    platform: &dyn Platform,
    tree: &Tree,
    id: NodeId,
    path: &Path,
    check: &Check,
    cancel: &AtomicBool,
) -> Removed {
    enum Step {
        Enter(NodeId, PathBuf),
        Leave(NodeId, PathBuf),
    }
    let mut problems: Vec<Problem> = Vec::new();
    let mut gone = Vec::new();
    let mut stack = vec![Step::Enter(id, path.to_path_buf())];
    let fits = |node: &Node, f: &Facts| {
        f.volume_serial == tree.volume_serial && difference(node, f).is_none()
    };
    while let Some(step) = stack.pop() {
        if cancel.load(Relaxed) {
            problems.push(Problem {
                path: path.to_path_buf(),
                what: "you stopped the removal".into(),
            });
            break;
        }
        let (node_id, at) = match step {
            Step::Enter(n, at) => {
                let Some(node) = tree.get(n) else { continue };
                if node.is_dir() && !node.has(flags::LINK) {
                    stack.push(Step::Leave(n, at.clone()));
                    for (c, child) in tree.children(n) {
                        stack.push(Step::Enter(c, at.join(tree.os_name(child))));
                    }
                    continue;
                }
                (n, at)
            }
            Step::Leave(n, at) => (n, at),
        };
        let Some(node) = tree.get(node_id) else {
            continue;
        };
        match platform.delete_exact(&at, &|f| fits(node, f)) {
            Ok(()) => gone.push(node_id),
            // A folder kept because of something inside is not a new problem.
            Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty && !problems.is_empty() => {}
            Err(e) => {
                if problems.len() < MAX_PROBLEMS {
                    problems.push(Problem {
                        path: at,
                        what: plain_reason(&e),
                    });
                }
            }
        }
    }
    if gone.last() == Some(&id) {
        Removed::Deleted {
            freed: check.freed(),
        }
    } else if gone.is_empty() {
        Removed::Kept { problems }
    } else {
        Removed::Partly { gone, problems }
    }
}

/// Bring one item back from the Recycle Bin.
pub fn undo(
    platform: &dyn Platform,
    bin_path: &Path,
    original: &Path,
    file_id: u64,
) -> Result<(), String> {
    let facts = platform.facts(bin_path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            format!("It is no longer in the {BIN}.")
        } else {
            format!(
                "Roomier could not open it in the {BIN}: {}.",
                plain_reason(&e)
            )
        }
    })?;
    if file_id != 0 && facts.file_id != file_id {
        return Err(format!(
            "The {BIN} now holds a different item under that name."
        ));
    }
    if platform.facts(original).is_ok() {
        return Err("Something with the same name is already at the original place. Rename it, then undo again.".into());
    }
    let parent = original
        .parent()
        .ok_or_else(|| "The original place is not known.".to_owned())?;
    if platform.facts(parent).is_err() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "The original folder could not be made again: {}.",
                plain_reason(&e)
            )
        })?;
    }
    if !platform
        .actual_location(parent)
        .is_ok_and(|real| same_path(&real, parent))
    {
        return Err("The original folder now leads somewhere else.".into());
    }
    platform
        .restore(bin_path, original)
        .map_err(|e: io::Error| format!("It could not be put back: {}.", plain_reason(&e)))
}

#[cfg(test)]
#[path = "removal_tests.rs"]
mod tests;
