// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The survey tree: every file and folder found by a scan, held as flat arrays
//! so that two million entries stay compact and quick to walk.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::category::{self, Category};

pub type NodeId = u32;
pub const ROOT: NodeId = 0;
pub const NO_PARENT: u32 = u32::MAX;

/// Bit flags kept per entry.
pub mod flags {
    pub const DIR: u16 = 1;
    /// Junction, symbolic link or mount point. Never entered.
    pub const LINK: u16 = 1 << 1;
    /// Contents live in the cloud only. Never opened for reading.
    pub const ONLINE_ONLY: u16 = 1 << 2;
    /// Managed by a sync provider such as OneDrive.
    pub const CLOUD: u16 = 1 << 3;
    /// The system refused to list this folder.
    pub const DENIED: u16 = 1 << 4;
    /// The same file is reachable under more than one name in this survey.
    pub const HARDLINK: u16 = 1 << 5;
    /// A further name of a file already counted elsewhere.
    pub const HARDLINK_EXTRA: u16 = 1 << 6;
    pub const HIDDEN: u16 = 1 << 7;
    pub const SYSTEM: u16 = 1 << 8;
    /// Removed through Roomier after the survey.
    pub const REMOVED: u16 = 1 << 9;
    /// Another drive or folder is mounted here (Linux and macOS). Comes with
    /// `LINK`, and nothing that holds one may be removed.
    pub const MOUNT: u16 = 1 << 10;
}

#[derive(Clone, Debug)]
pub struct Node {
    name_off: u32,
    name_len: u16,
    pub flags: u16,
    pub parent: u32,
    pub child_start: u32,
    pub child_count: u32,
    /// Files below this folder (1 for a file, links count as 0).
    pub files: u32,
    pub category: Category,
    /// Logical size; for a folder the sum of its contents.
    pub size: u64,
    /// Space used on disk; for a folder the sum of its contents.
    pub alloc: u64,
    /// Last write time as a Windows FILETIME.
    pub mtime: i64,
    /// Newest write time anywhere below (same as `mtime` for a file).
    pub newest: i64,
    pub file_id: u64,
}

impl Node {
    pub fn is_dir(&self) -> bool {
        self.flags & flags::DIR != 0
    }
    pub fn has(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }
    pub fn metric(&self, on_disk: bool) -> u64 {
        if on_disk { self.alloc } else { self.size }
    }
}

pub struct Tree {
    pub nodes: Vec<Node>,
    names: Vec<u8>,
    /// Absolute, resolved path of the surveyed folder.
    pub root_path: PathBuf,
    pub volume_serial: u32,
    /// Set once sizes changed after the initial sort.
    pub resort: bool,
}

impl Tree {
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id as usize)
    }

    pub fn name_bytes(&self, node: &Node) -> &[u8] {
        let start = node.name_off as usize;
        self.names
            .get(start..start + node.name_len as usize)
            .unwrap_or_default()
    }

    pub fn os_name(&self, node: &Node) -> &OsStr {
        // SAFETY: every name was pushed whole from `OsStr::as_encoded_bytes`
        // in this process and is only ever sliced at those same boundaries.
        unsafe { OsStr::from_encoded_bytes_unchecked(self.name_bytes(node)) }
    }

    pub fn name(&self, id: NodeId) -> String {
        match self.get(id) {
            Some(node) => self.os_name(node).to_string_lossy().into_owned(),
            None => String::new(),
        }
    }

    pub fn path(&self, id: NodeId) -> PathBuf {
        let mut parts = Vec::new();
        let mut cur = id;
        while cur != ROOT {
            let Some(node) = self.get(cur) else { break };
            parts.push(self.os_name(node));
            cur = node.parent;
        }
        let mut path = self.root_path.clone();
        for part in parts.into_iter().rev() {
            path.push(part);
        }
        path
    }

    /// Path below the surveyed folder, for display.
    pub fn relative(&self, id: NodeId) -> String {
        self.path(id)
            .strip_prefix(&self.root_path)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// All ids directly inside a folder, including removed ones.
    pub fn child_ids(&self, id: NodeId) -> std::ops::Range<u32> {
        match self.get(id) {
            Some(n) => n.child_start..n.child_start + n.child_count,
            None => 0..0,
        }
    }

    /// Entries still present in a folder.
    pub fn children(&self, id: NodeId) -> impl Iterator<Item = (NodeId, &Node)> {
        self.child_ids(id)
            .filter_map(|c| self.get(c).map(|n| (c, n)))
            .filter(|(_, n)| !n.has(flags::REMOVED))
    }

    pub fn child_named(&self, id: NodeId, name: &str) -> Option<NodeId> {
        self.children(id)
            .find(|(_, n)| self.name_bytes(n).eq_ignore_ascii_case(name.as_bytes()))
            .map(|(c, _)| c)
    }

    pub fn ancestors(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut cur = id;
        while cur != ROOT {
            let Some(node) = self.get(cur) else { break };
            cur = node.parent;
            out.push(cur);
        }
        out.reverse();
        out
    }

    pub fn is_inside(&self, id: NodeId, ancestor: NodeId) -> bool {
        let mut cur = id;
        loop {
            if cur == ancestor {
                return true;
            }
            match self.get(cur) {
                Some(n) if cur != ROOT => cur = n.parent,
                _ => return false,
            }
        }
    }

    /// True when the entry, or a folder above it, was removed.
    pub fn is_gone(&self, id: NodeId) -> bool {
        let mut cur = id;
        loop {
            match self.get(cur) {
                None => return true,
                Some(n) if n.has(flags::REMOVED) => return true,
                Some(_) if cur == ROOT => return false,
                Some(n) => cur = n.parent,
            }
        }
    }

    /// Visit an entry and everything below it that is still present.
    pub fn walk(&self, id: NodeId, mut visit: impl FnMut(NodeId, &Node)) {
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            let Some(node) = self.get(cur) else { continue };
            if node.has(flags::REMOVED) {
                continue;
            }
            visit(cur, node);
            stack.extend(self.child_ids(cur));
        }
    }

    /// Take an entry out of the totals after it left the disk.
    pub fn mark_removed(&mut self, id: NodeId) {
        self.shift(id, true);
    }

    /// Put an entry back into the totals after an undo.
    pub fn mark_restored(&mut self, id: NodeId) {
        self.shift(id, false);
    }

    fn shift(&mut self, id: NodeId, removing: bool) {
        if id == ROOT {
            return;
        }
        let Some(node) = self.nodes.get_mut(id as usize) else {
            return;
        };
        if node.has(flags::REMOVED) == removing {
            return;
        }
        node.flags ^= flags::REMOVED;
        let (size, alloc, files, mut cur) = (node.size, node.alloc, node.files, node.parent);
        while cur != NO_PARENT {
            let Some(parent) = self.nodes.get_mut(cur as usize) else {
                break;
            };
            if removing {
                parent.size = parent.size.saturating_sub(size);
                parent.alloc = parent.alloc.saturating_sub(alloc);
                parent.files = parent.files.saturating_sub(files);
            } else {
                parent.size += size;
                parent.alloc += alloc;
                parent.files += files;
            }
            cur = parent.parent;
        }
        self.resort = true;
    }
}

/// One entry as reported by a scanner, before the tree is assembled.
pub struct RawEntry {
    /// Number of the folder that contains it.
    pub parent_dir: u32,
    /// Its own folder number, or `u32::MAX` for a file or link.
    pub dir_no: u32,
    pub name_off: u32,
    pub name_len: u16,
    pub flags: u16,
    pub size: u64,
    pub alloc: u64,
    pub mtime: i64,
    pub file_id: u64,
}

/// Entries gathered by one scanner thread.
#[derive(Default)]
pub struct Segment {
    pub entries: Vec<RawEntry>,
    pub names: Vec<u8>,
}

pub struct NewEntry<'a> {
    pub parent_dir: u32,
    pub dir_no: u32,
    pub name: &'a OsStr,
    pub flags: u16,
    pub size: u64,
    pub alloc: u64,
    pub mtime: i64,
    pub file_id: u64,
}

impl Segment {
    pub fn push(&mut self, e: NewEntry<'_>) {
        let bytes = e.name.as_encoded_bytes();
        let name_off = self.names.len() as u32;
        self.names.extend_from_slice(bytes);
        self.entries.push(RawEntry {
            parent_dir: e.parent_dir,
            dir_no: e.dir_no,
            name_off,
            name_len: bytes.len().min(u16::MAX as usize) as u16,
            flags: e.flags,
            size: e.size,
            alloc: e.alloc,
            mtime: e.mtime,
            file_id: e.file_id,
        });
    }
}

pub struct RootInfo {
    pub path: PathBuf,
    pub volume_serial: u32,
    pub mtime: i64,
    pub file_id: u64,
    pub denied: bool,
}

/// Assemble scanner output. `dir_count` is the number of folder numbers handed
/// out; the surveyed folder is number 0. A folder number may be larger or
/// smaller than its parent's.
pub fn assemble(root: RootInfo, segments: Vec<Segment>, dir_count: u32) -> Tree {
    let total: usize = segments.iter().map(|s| s.entries.len()).sum();
    let mut raw: Vec<RawEntry> = Vec::with_capacity(total);
    let mut names = root_name(&root.path);
    let root_len = names.len() as u16;
    for mut seg in segments {
        let base = names.len() as u32;
        names.append(&mut seg.names);
        raw.extend(seg.entries.into_iter().map(|mut e| {
            e.name_off += base;
            e
        }));
    }

    count_hard_links_once(&mut raw);

    let dirs = dir_count.max(1) as usize;
    // Children per folder number, as offsets into one shared index.
    let mut start = vec![0u32; dirs + 1];
    for e in &raw {
        start[e.parent_dir as usize + 1] += 1;
    }
    for i in 0..dirs {
        start[i + 1] += start[i];
    }
    let mut fill = start.clone();
    let mut index = vec![0u32; raw.len()];
    for (i, e) in raw.iter().enumerate() {
        let slot = &mut fill[e.parent_dir as usize];
        index[*slot as usize] = i as u32;
        *slot += 1;
    }
    drop(fill);

    #[derive(Clone, Copy, Default)]
    struct Sum {
        size: u64,
        alloc: u64,
        files: u32,
        newest: i64,
        by_cat: [u64; Category::COUNT],
    }

    // Folder numbers in top-down order, so totals can be rolled up in reverse.
    let mut order: Vec<u32> = Vec::with_capacity(dirs);
    order.push(0);
    let mut parent_of = vec![u32::MAX; dirs];
    let mut at = 0;
    while at < order.len() {
        let d = order[at] as usize;
        at += 1;
        for &r in &index[start[d] as usize..start[d + 1] as usize] {
            let no = raw[r as usize].dir_no;
            if no != u32::MAX && parent_of[no as usize] == u32::MAX && no != 0 {
                parent_of[no as usize] = d as u32;
                order.push(no);
            }
        }
    }

    let mut sums = vec![Sum::default(); dirs];
    let mut cats = vec![Category::Other; raw.len()];
    for &d in order.iter().rev() {
        let mut sum = sums[d as usize];
        for &r in &index[start[d as usize] as usize..start[d as usize + 1] as usize] {
            let e = &raw[r as usize];
            if e.dir_no != u32::MAX {
                continue;
            }
            let cat = category::of_name(&names[e.name_off as usize..][..e.name_len as usize]);
            cats[r as usize] = cat;
            sum.size += e.size;
            sum.alloc += e.alloc;
            sum.newest = sum.newest.max(e.mtime);
            sum.by_cat[cat as usize] += e.alloc.max(1);
            if e.flags & flags::LINK == 0 {
                sum.files += 1;
            }
        }
        sums[d as usize] = sum;
        let p = parent_of[d as usize];
        if p != u32::MAX {
            let up = &mut sums[p as usize];
            up.size += sum.size;
            up.alloc += sum.alloc;
            up.files += sum.files;
            up.newest = up.newest.max(sum.newest);
            for (a, b) in up.by_cat.iter_mut().zip(sum.by_cat) {
                *a += b;
            }
        }
    }

    let main_cat = |s: &Sum| -> Category {
        s.by_cat
            .iter()
            .enumerate()
            .max_by_key(|(i, v)| (**v, usize::MAX - i))
            .filter(|(_, v)| **v > 0)
            .and_then(|(i, _)| Category::from_index(i))
            .unwrap_or(Category::Other)
    };

    let mut nodes: Vec<Node> = Vec::with_capacity(raw.len() + 1);
    let top = sums[0];
    nodes.push(Node {
        name_off: 0,
        name_len: root_len,
        flags: flags::DIR | if root.denied { flags::DENIED } else { 0 },
        parent: NO_PARENT,
        child_start: 1,
        child_count: 0,
        files: top.files,
        category: main_cat(&top),
        size: top.size,
        alloc: top.alloc,
        mtime: root.mtime,
        newest: top.newest,
        file_id: root.file_id,
    });
    // Breadth first, so the contents of each folder sit side by side.
    let mut queue: std::collections::VecDeque<(u32, u32)> = [(0u32, 0u32)].into();
    let mut kids: Vec<(u64, u32)> = Vec::new();
    while let Some((node_id, dir_no)) = queue.pop_front() {
        let d = dir_no as usize;
        let slice = &index[start[d] as usize..start[d + 1] as usize];
        kids.clear();
        kids.extend(slice.iter().map(|&r| {
            let e = &raw[r as usize];
            let alloc = if e.dir_no == u32::MAX {
                e.alloc
            } else {
                sums[e.dir_no as usize].alloc
            };
            (alloc, r)
        }));
        kids.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let first = nodes.len() as u32;
        for &(_, r) in &kids {
            let e = &raw[r as usize];
            let id = nodes.len() as u32;
            let mut node = Node {
                name_off: e.name_off,
                name_len: e.name_len,
                flags: e.flags,
                parent: node_id,
                child_start: 0,
                child_count: 0,
                files: u32::from(e.flags & (flags::LINK | flags::DIR) == 0),
                category: cats[r as usize],
                size: e.size,
                alloc: e.alloc,
                mtime: e.mtime,
                newest: e.mtime,
                file_id: e.file_id,
            };
            if e.dir_no != u32::MAX && parent_of[e.dir_no as usize] == dir_no {
                let s = &sums[e.dir_no as usize];
                node.size = s.size;
                node.alloc = s.alloc;
                node.files = s.files;
                node.newest = if s.newest == 0 { e.mtime } else { s.newest };
                node.category = main_cat(s);
                queue.push_back((id, e.dir_no));
            }
            nodes.push(node);
        }
        let owner = &mut nodes[node_id as usize];
        owner.child_start = first;
        owner.child_count = kids.len() as u32;
    }

    Tree {
        nodes,
        names,
        root_path: root.path,
        volume_serial: root.volume_serial,
        resort: false,
    }
}

fn root_name(path: &Path) -> Vec<u8> {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.as_encoded_bytes().to_vec()
}

/// A file with several names uses its space once. Keep the size on one name
/// (the lowest folder number, then name) and zero the others.
fn count_hard_links_once(raw: &mut [RawEntry]) {
    let mut ids: Vec<(u64, u32)> = raw
        .iter()
        .enumerate()
        .filter(|(_, e)| e.file_id != 0 && e.flags & (flags::DIR | flags::LINK) == 0)
        .map(|(i, e)| (e.file_id, i as u32))
        .collect();
    ids.sort_unstable();
    let mut i = 0;
    while i < ids.len() {
        let mut j = i + 1;
        while j < ids.len() && ids[j].0 == ids[i].0 {
            j += 1;
        }
        if j - i > 1 {
            for &(_, r) in &ids[i..j] {
                raw[r as usize].flags |= flags::HARDLINK;
            }
            let keep = ids[i..j]
                .iter()
                .map(|&(_, r)| r)
                .min_by_key(|&r| (raw[r as usize].parent_dir, r))
                .unwrap_or(ids[i].1);
            for &(_, r) in &ids[i..j] {
                if r != keep {
                    raw[r as usize].flags |= flags::HARDLINK_EXTRA;
                    raw[r as usize].alloc = 0;
                }
            }
        }
        i = j;
    }
}
