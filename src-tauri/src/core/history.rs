// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! What grew and what shrank between two surveys of the same place.

use std::collections::HashMap;

use serde::Serialize;

use super::tree::{Node, NodeId, ROOT, Tree, flags};
use crate::db::FolderSize;

const MIN: u64 = 1 << 20;
const MAX_FOLDERS: usize = 20_000;

/// Which earlier survey answers "what changed?" best: the newest that is at
/// least most of a day old, or else the oldest of today.
pub fn baseline(taken: &[(i64, i64)], now: i64) -> Option<i64> {
    const FRESH: i64 = 20 * 3_600_000;
    let earlier = || taken.iter().filter(|(_, at)| *at < now);
    earlier()
        .filter(|(_, at)| now - at >= FRESH)
        .max_by_key(|(_, at)| *at)
        .or_else(|| earlier().min_by_key(|(_, at)| *at))
        .map(|(id, _)| *id)
}

/// The largest files in a folder that were written after a moment (FILETIME).
pub fn written_since(tree: &Tree, id: NodeId, since: i64, limit: usize) -> Vec<NodeId> {
    let mut hits: Vec<(u64, NodeId)> = Vec::new();
    tree.walk(id, |id, n: &Node| {
        if !n.is_dir() && !n.has(flags::LINK) && n.alloc > 0 && n.mtime > since {
            hits.push((n.alloc, id));
        }
    });
    hits.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    hits.truncate(limit);
    hits.into_iter().map(|(_, id)| id).collect()
}

/// Folders worth remembering: 1 MiB and larger, largest first.
pub fn folders(tree: &Tree) -> Vec<FolderSize> {
    let mut found: Vec<(u64, NodeId)> = Vec::new();
    tree.walk(ROOT, |id, n| {
        if n.is_dir() && !n.has(flags::LINK) && (n.alloc >= MIN || id == ROOT) {
            found.push((n.alloc, id));
        }
    });
    found.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.truncate(MAX_FOLDERS);
    found
        .into_iter()
        .map(|(bytes, id)| FolderSize {
            path: tree.relative(id),
            bytes,
            files: tree.get(id).map_or(0, |n| n.files),
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub path: String,
    pub before: u64,
    pub after: u64,
    pub is_new: bool,
    pub is_gone: bool,
    /// Only files directly in this folder, or in folders too small to keep.
    pub loose: bool,
}

impl Change {
    fn delta(&self) -> i64 {
        self.after as i64 - self.before as i64
    }
}

/// Sizes before and after, and the folders inside, of one remembered folder.
#[derive(Default)]
struct Place<'a> {
    before: Option<u64>,
    after: Option<u64>,
    inside: Vec<&'a str>,
}

impl Place<'_> {
    fn delta(&self) -> i64 {
        self.after.unwrap_or(0) as i64 - self.before.unwrap_or(0) as i64
    }
}

struct Search<'a> {
    places: HashMap<&'a str, Place<'a>>,
    /// Everything that came and went, added up.
    all: i64,
    /// Folders that are one thing to a person, such as a build cache.
    whole: &'a dyn Fn(&str) -> bool,
    out: Vec<Change>,
}

impl<'a> Search<'a> {
    fn visit(&mut self, path: &'a str) {
        let Some(place) = self.places.get(path) else {
            return;
        };
        let (before, after, net) = (place.before, place.after, place.delta());
        let mut inside: Vec<(&'a str, i64)> = place
            .inside
            .iter()
            .filter_map(|p| Some((*p, self.places.get(p)?.delta())))
            .collect();
        inside.sort_unstable_by(|a, b| b.1.abs().cmp(&a.1.abs()).then(a.0.cmp(b.0)));
        // What changed in files directly here, or in folders too small to keep.
        let loose = net - inside.iter().map(|(_, d)| d).sum::<i64>();
        let gross = loose.abs() + inside.iter().map(|(_, d)| d.abs()).sum::<i64>();
        let largest = inside.first().map_or(0, |(_, d)| d.abs());

        let is_root = path.is_empty();
        let came_or_went = before.is_none() || after.is_none();
        // Look further in when one folder explains most of it, when something
        // inside matters by itself, or when growth and loss hide each other.
        let further = largest * 10 >= gross * 6
            || largest * 10 >= self.all
            || (net.abs() * 10 < gross * 6 && largest > loose.abs());
        let stop = !is_root && (came_or_went || (self.whole)(path) || !further);
        if stop {
            self.report(path, before, after, false);
            return;
        }
        let kept = |f: fn(&Place<'_>) -> Option<u64>| -> u64 {
            inside
                .iter()
                .filter_map(|(p, _)| f(self.places.get(p)?))
                .sum()
        };
        let own_before = before.unwrap_or(0).saturating_sub(kept(|p| p.before));
        let own_after = after.unwrap_or(0).saturating_sub(kept(|p| p.after));
        self.report(path, Some(own_before), Some(own_after), true);
        for (p, _) in inside {
            self.visit(p);
        }
    }

    fn report(&mut self, path: &str, before: Option<u64>, after: Option<u64>, loose: bool) {
        let c = Change {
            path: path.into(),
            before: before.unwrap_or(0),
            after: after.unwrap_or(0),
            is_new: before.is_none(),
            is_gone: after.is_none(),
            loose,
        };
        if c.delta().unsigned_abs() >= MIN {
            self.out.push(c);
        }
    }
}

/// Where the change happened. Nothing is counted twice: each folder is named
/// once, at the level where a person would recognise it, so the list adds up.
pub fn compare(
    before: &[FolderSize],
    after: &[FolderSize],
    whole: &dyn Fn(&str) -> bool,
    limit: usize,
) -> Vec<Change> {
    let mut places: HashMap<&str, Place<'_>> = HashMap::with_capacity(after.len());
    for f in before {
        places.entry(&f.path).or_default().before = Some(f.bytes);
    }
    for f in after {
        places.entry(&f.path).or_default().after = Some(f.bytes);
    }
    let paths: Vec<&str> = places.keys().copied().filter(|p| !p.is_empty()).collect();
    places.entry("").or_default();
    let mut all = 0;
    for path in paths {
        let parent = path
            .rfind(std::path::MAIN_SEPARATOR)
            .map_or("", |i| &path[..i]);
        if parent.is_empty() {
            all += places.get(path).map_or(0, |p| p.delta().abs());
        }
        if let Some(p) = places.get_mut(parent) {
            p.inside.push(path);
        }
    }
    let mut search = Search {
        places,
        all: all.max(1),
        whole,
        out: Vec::new(),
    };
    search.visit("");
    let mut out = search.out;
    out.sort_by(|a, b| {
        b.delta()
            .abs()
            .cmp(&a.delta().abs())
            .then_with(|| a.path.cmp(&b.path))
    });
    out.truncate(limit);
    out
}

/// A full snapshot leaves out folders smaller than its last one. Such a folder
/// is unknown, not absent, so it must not look new or gone on the other side.
fn known(list: &[FolderSize], other: &[FolderSize], room: usize) -> Vec<FolderSize> {
    if other.len() < room {
        return list.to_vec();
    }
    let least = other.iter().map(|f| f.bytes).min().unwrap_or(0);
    let there: std::collections::HashSet<&str> = other.iter().map(|f| f.path.as_str()).collect();
    list.iter()
        // Twice the limit is growth beyond doubt.
        .filter(|f| f.bytes > least * 2 || there.contains(f.path.as_str()))
        .cloned()
        .collect()
}

/// Size below which a snapshot says nothing about a folder; 0 if it is complete.
pub fn least_known(list: &[FolderSize]) -> u64 {
    if list.len() < MAX_FOLDERS {
        return 0;
    }
    list.iter().map(|f| f.bytes).min().unwrap_or(0)
}

/// Both sides with only those folders that can be compared.
pub fn comparable(
    before: &[FolderSize],
    after: &[FolderSize],
) -> (Vec<FolderSize>, Vec<FolderSize>) {
    (
        known(before, after, MAX_FOLDERS),
        known(after, before, MAX_FOLDERS),
    )
}

/// Every folder whose size changed by 1 MiB or more, largest change first.
pub fn deltas<'a>(
    before: &'a [FolderSize],
    after: &'a [FolderSize],
    limit: usize,
) -> Vec<(&'a str, i64)> {
    let mut all: HashMap<&str, i64> = HashMap::with_capacity(after.len());
    for f in after {
        all.insert(&f.path, f.bytes as i64);
    }
    for f in before {
        *all.entry(&f.path).or_insert(0) -= f.bytes as i64;
    }
    let mut out: Vec<_> = all
        .into_iter()
        .filter(|(_, d)| d.unsigned_abs() >= MIN)
        .collect();
    out.sort_unstable_by(|a, b| b.1.abs().cmp(&a.1.abs()).then(a.0.cmp(b.0)));
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_look_on_the_same_day_does_not_hide_the_week() {
        let day = 86_400_000;
        let now = 100 * day;
        // Seven days ago, an hour ago and the survey itself.
        let taken = [(1, now - 7 * day), (2, now - 3_600_000), (3, now)];
        assert_eq!(baseline(&taken, now), Some(1));
        assert_eq!(baseline(&taken[1..], now), Some(2));
        assert_eq!(baseline(&taken[2..], now), None);
    }

    #[test]
    fn names_the_files_written_since() {
        let now = 133_000_000_000_000_000;
        let tree = crate::core::sample::demo(now);
        let since = now - 30 * 864_000_000_000;
        let got = written_since(&tree, ROOT, since, 5);
        assert_eq!(got.len(), 5);
        assert_eq!(tree.name(got[0]), "docker_data.vhdx");
        assert!(got.iter().all(|id| tree.get(*id).unwrap().mtime > since));
    }

    fn f(p: &str, mb: u64) -> FolderSize {
        FolderSize {
            path: crate::core::sample::as_here(p),
            bytes: mb << 20,
            files: 1,
        }
    }

    fn told(before: &[FolderSize], after: &[FolderSize], whole: &str) -> Vec<(String, i64)> {
        let got = compare(before, after, &|p| p == whole, 20);
        got.iter()
            .map(|c| (c.path.clone(), c.delta() >> 20))
            .collect()
    }

    #[test]
    fn each_cause_is_named_once_and_the_list_adds_up() {
        let before = [
            f("", 1000),
            f("me", 900),
            f(r"me\app", 500),
            f(r"me\app\docker", 400),
            f(r"me\app\npm", 50),
            f(r"me\photos", 100),
            f("old", 60),
        ];
        let after = [
            f("", 1390),
            f("me", 1350),
            f(r"me\app", 850),
            f(r"me\app\docker", 700),
            f(r"me\app\npm", 95),
            f(r"me\photos", 100),
            f(r"me\film", 80),
            f(r"me\film\take", 80),
        ];
        let got = told(&before, &after, "");
        let names: Vec<_> = got.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(
            names,
            [
                r"me\app\docker",
                r"me\film",
                "old",
                r"me\app\npm",
                "me",
                r"me\app"
            ]
        );
        // `me` and `me\app` stand only for loose files, so nothing counts twice.
        assert_eq!(got.iter().map(|(_, d)| d).sum::<i64>(), 390);
        let all = compare(&before, &after, &|_| false, 20);
        assert!(all.iter().find(|c| c.path == r"me\film").unwrap().is_new);
        assert!(all.iter().find(|c| c.path == "old").unwrap().is_gone);
        assert!(all.iter().find(|c| c.path == "me").unwrap().loose);
    }

    #[test]
    fn a_known_cache_is_not_taken_apart() {
        let before = [
            f("", 10),
            f("p", 10),
            f(r"p\target", 10),
            f(r"p\target\debug", 5),
        ];
        let after = [
            f("", 90),
            f("p", 90),
            f(r"p\target", 90),
            f(r"p\target\debug", 85),
        ];
        assert_eq!(
            told(&before, &after, r"p\target"),
            [(r"p\target".into(), 80)]
        );
        assert_eq!(told(&before, &after, ""), [(r"p\target\debug".into(), 80)]);
    }

    #[test]
    fn a_folder_left_out_of_a_full_snapshot_is_not_new() {
        let full = [f("", 100), f("a", 50), f("b", 10)];
        let now = [f("", 100), f("a", 50), f("b", 10), f("c", 9), f("big", 30)];
        let left: Vec<_> = known(&now, &full, 3).into_iter().map(|x| x.path).collect();
        assert_eq!(left, ["", "a", "b", "big"]);
        assert_eq!(known(&now, &full, 4).len(), 5);
    }

    #[test]
    fn growth_does_not_hide_a_loss() {
        let before = [f("", 100), f("a", 100), f(r"a\x", 50), f(r"a\y", 50)];
        let after = [f("", 100), f("a", 100), f(r"a\x", 90), f(r"a\y", 10)];
        assert_eq!(told(&before, &after, "").len(), 2);
    }

    #[test]
    fn small_parts_stay_together() {
        let mut before = vec![f("", 5000), f("big", 1000), f("photos", 100)];
        let mut after = vec![f("", 9090), f("big", 5000), f("photos", 190)];
        for i in 0..9 {
            before.push(f(&format!(r"photos\{i}"), 10));
            after.push(f(&format!(r"photos\{i}"), 20));
        }
        assert_eq!(
            told(&before, &after, ""),
            [("big".into(), 4000), ("photos".into(), 90)]
        );
    }
}
