// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Duplicate finder: same size, then same ends, then the same full BLAKE3.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use rayon::prelude::*;

use super::platform::Platform;
use super::tree::{NodeId, ROOT, Tree, flags};

const END: usize = 64 * 1024;
const BLOCK: usize = 1024 * 1024;

#[derive(Default)]
pub struct Progress {
    pub cancel: AtomicBool,
    /// 1 comparing sizes, 2 comparing ends, 3 comparing full content.
    pub stage: AtomicU64,
    pub done: AtomicU64,
    pub total: AtomicU64,
}

pub struct Group {
    pub size: u64,
    pub hash: String,
    /// One entry per separate copy, oldest first. Further names of the same
    /// file (hard links) follow their copy.
    pub copies: Vec<Vec<NodeId>>,
}

impl Group {
    pub fn extra(&self) -> u64 {
        self.size * (self.copies.len() as u64 - 1)
    }
}

#[derive(Default)]
pub struct Report {
    pub groups: Vec<Group>,
    pub unread: u64,
    pub online_only: u64,
}

pub fn duplicates(
    platform: &dyn Platform,
    tree: &Tree,
    min_size: u64,
    threads: usize,
    progress: &Progress,
) -> Option<Report> {
    progress.stage.store(1, Relaxed);
    let mut report = Report::default();
    // (size, file id or a unique stand-in) → names
    let mut files: HashMap<(u64, u64), Vec<NodeId>> = HashMap::new();
    tree.walk(ROOT, |id, n| {
        if n.is_dir() || n.has(flags::LINK) || n.size < min_size.max(1) {
            return;
        }
        if n.has(flags::ONLINE_ONLY) {
            report.online_only += 1;
            return;
        }
        let key = if n.file_id != 0 {
            n.file_id
        } else {
            u64::MAX - u64::from(id)
        };
        files.entry((n.size, key)).or_default().push(id);
    });
    let mut by_size: HashMap<u64, Vec<Vec<NodeId>>> = HashMap::new();
    for ((size, _), names) in files {
        by_size.entry(size).or_default().push(names);
    }
    let candidates: Vec<(u64, Vec<NodeId>)> = by_size
        .into_iter()
        .filter(|(_, v)| v.len() > 1)
        .flat_map(|(size, v)| v.into_iter().map(move |names| (size, names)))
        .collect();

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.clamp(1, 8))
        .build()
        .ok()?;
    let unread = AtomicU64::new(0);
    let hash_all = |items: Vec<(u64, Vec<NodeId>)>, full: bool| {
        progress.stage.store(if full { 3 } else { 2 }, Relaxed);
        progress.done.store(0, Relaxed);
        let cost = |s: u64| if full { s } else { s.min(2 * END as u64) };
        progress
            .total
            .store(items.iter().map(|(s, _)| cost(*s)).sum(), Relaxed);
        let hashed: Vec<_> = pool.install(|| {
            items
                .into_par_iter()
                .filter_map(|(size, names)| {
                    if progress.cancel.load(Relaxed) {
                        return None;
                    }
                    let h = hash(platform, tree, names[0], size, full, progress);
                    if h.is_none() && !progress.cancel.load(Relaxed) {
                        unread.fetch_add(1, Relaxed);
                    }
                    Some(((size, h?), names))
                })
                .collect()
        });
        let mut map: HashMap<(u64, blake3::Hash), Vec<Vec<NodeId>>> = HashMap::new();
        for (k, names) in hashed {
            map.entry(k).or_default().push(names);
        }
        map.retain(|_, v| v.len() > 1);
        map
    };

    let ends = hash_all(candidates, false);
    if progress.cancel.load(Relaxed) {
        return None;
    }
    let second: Vec<_> = ends
        .into_iter()
        .flat_map(|((size, _), v)| v.into_iter().map(move |n| (size, n)))
        .collect();
    let full = hash_all(second, true);
    if progress.cancel.load(Relaxed) {
        return None;
    }
    report.unread = unread.into_inner();
    report.groups = full
        .into_iter()
        .map(|((size, hash), mut copies)| {
            for names in &mut copies {
                names.sort_unstable();
            }
            copies.sort_by_key(|names| (tree.get(names[0]).map_or(0, |n| n.mtime), names[0]));
            Group {
                size,
                hash: hash.to_hex().to_string(),
                copies,
            }
        })
        .collect();
    report
        .groups
        .sort_by(|a, b| b.extra().cmp(&a.extra()).then_with(|| a.hash.cmp(&b.hash)));
    Some(report)
}

fn hash(
    platform: &dyn Platform,
    tree: &Tree,
    id: NodeId,
    size: u64,
    full: bool,
    progress: &Progress,
) -> Option<blake3::Hash> {
    let mut f = platform.open_local(&tree.path(id)).ok()?;
    if f.metadata().ok()?.len() != size {
        return None;
    }
    let mut h = blake3::Hasher::new();
    if full {
        let mut buf = vec![0; BLOCK];
        loop {
            if progress.cancel.load(Relaxed) {
                return None;
            }
            let n = f.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
            progress.done.fetch_add(n as u64, Relaxed);
        }
        (h.count() == size).then(|| h.finalize())
    } else {
        let mut buf = vec![0; END.min(size as usize)];
        f.read_exact(&mut buf).ok()?;
        h.update(&buf);
        if size > END as u64 {
            f.seek(SeekFrom::End(-(buf.len() as i64))).ok()?;
            f.read_exact(&mut buf).ok()?;
            h.update(&buf);
        }
        progress.done.fetch_add(size.min(2 * END as u64), Relaxed);
        Some(h.finalize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixtures::Fixture;
    use crate::core::platform::native;
    use crate::core::scan::scan;

    #[test]
    fn finds_real_copies_only() {
        let (fx, p) = (Fixture::new(), native());
        let body: Vec<u8> = (0..400_000u32).map(|i| (i % 251) as u8).collect();
        let mut middle = body.clone();
        middle[200_000] ^= 1; // same size and same ends, different content
        for (name, data) in [
            ("a/one.bin", &body),
            ("b/two.bin", &body),
            ("c/near.bin", &middle),
        ] {
            fx.dir(&name[..1]);
            std::fs::write(fx.at(name), data).unwrap();
        }
        std::fs::write(fx.at("empty1"), b"").unwrap();
        std::fs::write(fx.at("empty2"), b"").unwrap();
        std::fs::hard_link(fx.at("a/one.bin"), fx.at("a/one-link.bin")).unwrap();
        let t = scan(&*p, fx.root(), 2, &Default::default()).unwrap().tree;
        let r = duplicates(&*p, &t, 0, 2, &Progress::default()).unwrap();
        assert_eq!(r.groups.len(), 1);
        let g = &r.groups[0];
        assert_eq!((g.size, g.copies.len(), g.extra()), (400_000, 2, 400_000));
        let mut names: Vec<usize> = g.copies.iter().map(Vec::len).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [1, 2],
            "a hard link is another name, not another copy"
        );
    }

    #[test]
    fn hard_links_alone_are_not_duplicates_and_cancel_works() {
        let (fx, p) = (Fixture::new(), native());
        let a = fx.file("a.bin", 5000);
        std::fs::hard_link(&a, fx.at("b.bin")).unwrap();
        let t = scan(&*p, fx.root(), 2, &Default::default()).unwrap().tree;
        assert!(
            duplicates(&*p, &t, 0, 2, &Progress::default())
                .unwrap()
                .groups
                .is_empty()
        );
        let stop = Progress::default();
        stop.cancel.store(true, Relaxed);
        assert!(duplicates(&*p, &t, 0, 2, &stop).is_none());
    }
}
