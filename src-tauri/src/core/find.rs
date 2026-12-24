// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Search across the survey: by name, size, age and type.

use super::category::Category;
use super::tree::{NodeId, ROOT, Tree, flags};

#[derive(Default, Clone)]
pub struct Query {
    pub text: String,
    pub min_size: u64,
    /// Only entries last changed before this FILETIME.
    pub before: Option<i64>,
    pub category: Option<Category>,
    pub folders: bool,
}

pub struct Hits {
    pub ids: Vec<NodeId>,
    pub total: usize,
    pub bytes: u64,
}

/// Largest matches first. `total` and `bytes` cover all matches, not only the
/// ones returned.
pub fn find(tree: &Tree, q: &Query, limit: usize) -> Hits {
    let needle = q.text.trim().to_lowercase();
    let ascii = needle.is_ascii();
    let mut hits: Vec<(u64, NodeId)> = Vec::new();
    let mut bytes = 0;
    tree.walk(ROOT, |id, n| {
        if id == ROOT || n.has(flags::LINK) || (n.is_dir() && !q.folders) {
            return;
        }
        let size = if n.has(flags::ONLINE_ONLY) {
            0
        } else {
            n.alloc
        };
        if size < q.min_size
            || q.before.is_some_and(|t| n.newest >= t || n.newest <= 0)
            || q.category.is_some_and(|c| c != n.category)
        {
            return;
        }
        if !needle.is_empty() {
            let name = tree.name_bytes(n);
            let hit = if ascii {
                name.len() >= needle.len()
                    && name
                        .windows(needle.len())
                        .any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
            } else {
                String::from_utf8_lossy(name)
                    .to_lowercase()
                    .contains(&needle)
            };
            if !hit {
                return;
            }
        }
        if !n.is_dir() {
            bytes += size;
        }
        hits.push((size, id));
    });
    let total = hits.len();
    let by_size = |a: &(u64, u32), b: &(u64, u32)| b.0.cmp(&a.0).then(a.1.cmp(&b.1));
    if total > limit && limit > 0 {
        hits.select_nth_unstable_by(limit - 1, by_size);
        hits.truncate(limit);
    }
    hits.sort_unstable_by(by_size);
    Hits {
        ids: hits.into_iter().map(|h| h.1).collect(),
        total,
        bytes,
    }
}

/// The few largest files anywhere below a folder.
pub fn largest(tree: &Tree, node: NodeId, limit: usize) -> Vec<NodeId> {
    let mut top: Vec<(u64, NodeId)> = Vec::with_capacity(limit + 1);
    tree.walk(node, |id, n| {
        let floor = if top.len() < limit {
            0
        } else {
            top.last().map_or(0, |t| t.0)
        };
        if n.is_dir() || n.has(flags::LINK) || n.alloc <= floor {
            return;
        }
        let at = top.partition_point(|t| t.0 >= n.alloc);
        top.insert(at, (n.alloc, id));
        top.truncate(limit);
    });
    top.into_iter().map(|t| t.1).collect()
}

/// Installers and disk images left in Downloads folders.
pub fn installers(tree: &Tree, downloads: Option<&std::path::Path>) -> Vec<NodeId> {
    let mut folders = Vec::new();
    tree.walk(ROOT, |id, n| {
        if n.is_dir()
            && !n.has(flags::LINK)
            && tree.name_bytes(n).eq_ignore_ascii_case(b"Downloads")
        {
            folders.push(id);
        }
    });
    if let Some(d) = downloads {
        if tree.root_path == d {
            folders.push(ROOT);
        } else if let Ok(rel) = d.strip_prefix(&tree.root_path) {
            // Downloads may have been moved or renamed.
            let hit = rel.components().try_fold(ROOT, |at, c| {
                tree.child_named(at, &c.as_os_str().to_string_lossy())
            });
            folders.extend(hit);
        }
    }
    folders.sort_unstable();
    folders.dedup();
    let mut out = Vec::new();
    for f in folders {
        tree.walk(f, |id, n| {
            if !n.is_dir()
                && !n.has(flags::LINK | flags::ONLINE_ONLY)
                && is_installer(&tree.name(id))
            {
                out.push(id);
            }
        });
    }
    out.sort_unstable();
    out.dedup();
    out.sort_by_key(|id| std::cmp::Reverse(tree.get(*id).map_or(0, |n| n.alloc)));
    out
}

fn is_installer(name: &str) -> bool {
    let name = name.to_lowercase();
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    match ext {
        "dmg" | "pkg" | "deb" | "rpm" | "msi" | "msix" | "msixbundle" | "appx" | "appxbundle"
        | "iso" | "img" => true,
        "exe" | "zip" => [
            "setup", "install", "driver", "x64", "x86", "win64", "win32", "amd64", "redist",
            "update",
        ]
        .iter()
        .any(|w| stem.contains(w)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sample;

    #[test]
    fn filters_and_totals() {
        let now = 133_000_000_000_000_000;
        let t = sample::demo(now);
        let all = find(
            &t,
            &Query {
                min_size: 500 << 20,
                ..Default::default()
            },
            5,
        );
        assert_eq!(all.ids.len(), 5);
        assert!(all.total > 5);
        let sizes: Vec<u64> = all.ids.iter().map(|i| t.get(*i).unwrap().alloc).collect();
        assert!(sizes.is_sorted_by(|a, b| a >= b));
        assert!(all.bytes > sizes.iter().sum::<u64>());

        let year = 365 * 864_000_000_000;
        let old = find(
            &t,
            &Query {
                before: Some(now - year),
                ..Default::default()
            },
            1000,
        );
        assert!(
            old.ids
                .iter()
                .all(|i| t.get(*i).unwrap().mtime < now - year)
        );
        let named = find(
            &t,
            &Query {
                text: "DOCKER_data".into(),
                ..Default::default()
            },
            10,
        );
        assert_eq!(named.total, 1);
        let none = find(
            &t,
            &Query {
                text: "nothing-like-this".into(),
                ..Default::default()
            },
            10,
        );
        assert_eq!((none.total, none.bytes), (0, 0));
    }

    #[test]
    fn largest_files_are_the_same_as_in_a_full_search() {
        let t = sample::demo(0);
        let all = find(&t, &Query::default(), 5);
        let size = |i: &NodeId| t.get(*i).unwrap().alloc;
        let top = largest(&t, ROOT, 5);
        assert_eq!(
            top.iter().map(size).collect::<Vec<_>>(),
            all.ids.iter().map(size).collect::<Vec<_>>()
        );
        assert!(largest(&t, top[0], 5).len() <= 1);
    }

    #[test]
    fn installers_come_from_downloads_only() {
        let t = sample::demo(0);
        let names: Vec<String> = installers(&t, None).iter().map(|i| t.name(*i)).collect();
        assert_eq!(names.len(), 5, "{names:?}");
        assert!(
            !names
                .iter()
                .any(|n| n.ends_with(".pdf") || n == "conference-talks.zip" || n == "game.exe")
        );
    }
}
