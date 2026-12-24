// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Map and ring layouts. Only what is large enough to see is produced, so the
//! cost depends on the window and not on the number of files.

use super::tree::{NodeId, Tree, flags};

/// 24 bytes, little endian: four f32, the entry id, then four small fields.
pub const CELL_BYTES: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    File = 0,
    Folder = 1,
    /// Several entries too small to draw one by one; `id` is their folder.
    Rest = 2,
}

#[derive(Clone, Copy, Debug)]
pub struct Cell {
    /// x, y, w, h in pixels; for rings start turn, end turn, ring, 0.
    pub r: [f32; 4],
    pub id: NodeId,
    pub category: u8,
    pub depth: u8,
    pub kind: Kind,
    /// 1 = link, 2 = online only, 4 = could not be opened, 8 = has a name strip
    pub marks: u8,
}

/// Count (padded to 8 bytes), the cells, then `[id, name, size]` as JSON for
/// each cell large enough to carry a label.
pub fn encode(
    tree: &Tree,
    cells: &[Cell],
    on_disk: bool,
    labelled: impl Fn(&Cell) -> bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + cells.len() * CELL_BYTES);
    out.extend_from_slice(&(cells.len() as u64).to_le_bytes());
    for c in cells {
        for v in c.r {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&c.id.to_le_bytes());
        out.extend_from_slice(&[c.category, c.depth, c.kind as u8, c.marks]);
    }
    let labels: Vec<(NodeId, String, u64)> = cells
        .iter()
        .filter(|c| c.kind != Kind::Rest && labelled(c))
        .filter_map(|c| Some((c.id, tree.name(c.id), tree.get(c.id)?.metric(on_disk))))
        .collect();
    out.extend(serde_json::to_vec(&labels).unwrap_or_default());
    out
}

pub const STRIP: f64 = 17.0;
const PAD: f64 = 2.0;
const MAX_CELLS: usize = 60_000;
const MAX_DEPTH: u8 = 60;

fn sorted_children(tree: &Tree, id: NodeId, on_disk: bool) -> Vec<(NodeId, f64)> {
    let mut kids: Vec<(NodeId, f64)> = tree
        .children(id)
        .map(|(c, n)| (c, n.metric(on_disk) as f64))
        .filter(|(_, v)| *v > 0.0)
        .collect();
    // Scans leave folders sorted by space on disk already.
    if tree.resort || !on_disk {
        kids.sort_by(|a, b| b.1.total_cmp(&a.1));
    }
    kids
}

fn marks(f: u16) -> u8 {
    u8::from(f & flags::LINK != 0)
        | u8::from(f & flags::ONLINE_ONLY != 0) << 1
        | u8::from(f & flags::DENIED != 0) << 2
}

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// Squarified treemap of everything below `root`.
pub fn treemap(tree: &Tree, root: NodeId, w: f64, h: f64, min_px: f64, on_disk: bool) -> Vec<Cell> {
    let mut out = Vec::new();
    if !(w > 0.0 && h > 0.0) || tree.get(root).is_none() {
        return out;
    }
    // Breadth first: if the limit is ever reached, detail is lost at the
    // bottom rather than on one side.
    let mut queue = std::collections::VecDeque::from([(
        root,
        Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
        },
        0u8,
    )]);
    let mut row_out = Vec::new();
    while let Some((id, area, depth)) = queue.pop_front() {
        let kids = sorted_children(tree, id, on_disk);
        row_out.clear();
        let rest = squarify(&kids, area, min_px, &mut row_out);
        for &(child, r) in &row_out {
            let Some(n) = tree.get(child) else { continue };
            let is_dir = n.is_dir();
            let roomy = is_dir && r.w > 44.0 && r.h > STRIP * 2.0;
            out.push(Cell {
                r: [r.x as f32, r.y as f32, r.w as f32, r.h as f32],
                id: child,
                category: n.category as u8,
                depth,
                kind: if is_dir { Kind::Folder } else { Kind::File },
                marks: marks(n.flags) | if roomy { 8 } else { 0 },
            });
            if !is_dir || depth >= MAX_DEPTH || out.len() + queue.len() > MAX_CELLS {
                continue;
            }
            let (pad, top) = if roomy {
                (PAD, STRIP)
            } else if r.w > 12.0 && r.h > 12.0 {
                (PAD, PAD)
            } else {
                (0.0, 0.0)
            };
            let inner = Rect {
                x: r.x + pad,
                y: r.y + top,
                w: r.w - 2.0 * pad,
                h: r.h - top - pad,
            };
            if inner.w >= min_px * 2.0 && inner.h >= min_px * 2.0 {
                queue.push_back((child, inner, depth + 1));
            }
        }
        if let Some(r) = rest {
            out.push(Cell {
                r: [r.x as f32, r.y as f32, r.w as f32, r.h as f32],
                id,
                category: tree.get(id).map_or(9, |n| n.category as u8),
                depth,
                kind: Kind::Rest,
                marks: 0,
            });
        }
    }
    out
}

/// Returns the area left for entries too small to draw.
fn squarify(
    kids: &[(NodeId, f64)],
    area: Rect,
    min_px: f64,
    out: &mut Vec<(NodeId, Rect)>,
) -> Option<Rect> {
    let total: f64 = kids.iter().map(|k| k.1).sum();
    if total <= 0.0 || area.w <= 0.0 || area.h <= 0.0 {
        return None;
    }
    let scale = area.w * area.h / total;
    let mut free = area;
    let mut i = 0;
    while i < kids.len() {
        let side = free.w.min(free.h);
        if side < min_px {
            return Some(free);
        }
        let first = kids[i].1 * scale;
        if first < min_px * min_px {
            return Some(free);
        }
        // Grow the row while its worst shape improves.
        let worst = |sum: f64, big: f64, small: f64| {
            let s2 = sum * sum;
            (side * side * big / s2).max(s2 / (side * side * small))
        };
        let (mut sum, mut j) = (first, i + 1);
        let mut best = worst(sum, first, first);
        while j < kids.len() {
            let a = kids[j].1 * scale;
            let next = worst(sum + a, first, a);
            if next > best {
                break;
            }
            best = next;
            sum += a;
            j += 1;
        }
        let thick = (sum / side).min(free.w.max(free.h));
        let mut at = 0.0;
        for k in &kids[i..j] {
            let len = k.1 * scale / thick;
            let r = if free.w >= free.h {
                Rect {
                    x: free.x,
                    y: free.y + at,
                    w: thick,
                    h: len,
                }
            } else {
                Rect {
                    x: free.x + at,
                    y: free.y,
                    w: len,
                    h: thick,
                }
            };
            out.push((k.0, r));
            at += len;
        }
        if free.w >= free.h {
            free.x += thick;
            free.w -= thick;
        } else {
            free.y += thick;
            free.h -= thick;
        }
        i = j;
    }
    None
}

/// Rings around `root`. Angles are fractions of a full turn.
pub fn rings(tree: &Tree, root: NodeId, depth: u8, min_turn: f64, on_disk: bool) -> Vec<Cell> {
    let mut out = Vec::new();
    let mut queue = std::collections::VecDeque::from([(root, 0.0f64, 1.0f64, 0u8)]);
    while let Some((id, from, to, ring)) = queue.pop_front() {
        let kids = sorted_children(tree, id, on_disk);
        let total: f64 = kids.iter().map(|k| k.1).sum();
        if total <= 0.0 {
            continue;
        }
        let mut at = from;
        for (child, v) in kids {
            let span = (to - from) * v / total;
            let Some(n) = tree.get(child) else { continue };
            if span < min_turn || out.len() >= MAX_CELLS {
                out.push(Cell {
                    r: [at as f32, to as f32, f32::from(ring), 0.0],
                    id,
                    category: n.category as u8,
                    depth: ring,
                    kind: Kind::Rest,
                    marks: 0,
                });
                break;
            }
            out.push(Cell {
                r: [at as f32, (at + span) as f32, f32::from(ring), 0.0],
                id: child,
                category: n.category as u8,
                depth: ring,
                kind: if n.is_dir() { Kind::Folder } else { Kind::File },
                marks: marks(n.flags),
            });
            if n.is_dir() && ring + 1 < depth {
                queue.push_back((child, at, at + span, ring + 1));
            }
            at += span;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sample;
    use crate::core::tree::ROOT;

    #[test]
    fn area_follows_size_and_cells_do_not_overlap() {
        let t = sample::flat(&[600, 300, 100]);
        let c = treemap(&t, ROOT, 100.0, 100.0, 2.0, true);
        assert_eq!(c.len(), 3);
        let area = |c: &Cell| f64::from(c.r[2]) * f64::from(c.r[3]);
        for (cell, want) in c.iter().zip([6000.0, 3000.0, 1000.0]) {
            assert!((area(cell) - want).abs() < 1.0, "{cell:?}");
        }
        for (i, a) in c.iter().enumerate() {
            for b in &c[i + 1..] {
                let apart = a.r[0] + a.r[2] <= b.r[0] + 0.01
                    || b.r[0] + b.r[2] <= a.r[0] + 0.01
                    || a.r[1] + a.r[3] <= b.r[1] + 0.01
                    || b.r[1] + b.r[3] <= a.r[1] + 0.01;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn small_entries_are_gathered() {
        let mut sizes = vec![1_000_000u64];
        sizes.extend(std::iter::repeat_n(1, 5000));
        let t = sample::flat(&sizes);
        let c = treemap(&t, ROOT, 400.0, 300.0, 3.0, true);
        assert!(c.len() < 10);
        let r = rings(&t, ROOT, 5, 0.002, true);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].kind, Kind::Rest);
    }

    #[test]
    fn empty_and_zero_sizes_are_safe() {
        assert!(treemap(&sample::flat(&[]), ROOT, 100.0, 100.0, 3.0, true).is_empty());
        assert!(treemap(&sample::flat(&[0, 0]), ROOT, 100.0, 100.0, 3.0, true).is_empty());
        assert!(treemap(&sample::flat(&[5]), ROOT, 0.0, 100.0, 3.0, true).is_empty());
        assert!(rings(&sample::flat(&[0]), ROOT, 5, 0.01, true).is_empty());
    }

    #[test]
    fn two_million_files_stay_quick() {
        let t = sample::large(2_000_000);
        assert!(t.len() > 2_000_000);
        let start = std::time::Instant::now();
        let c = treemap(&t, ROOT, 2560.0, 1440.0, 3.0, true);
        let took = start.elapsed();
        println!(
            "2M files: {} cells in {took:?}, {} B/node",
            c.len(),
            size_of::<crate::core::tree::Node>()
        );
        assert!(c.len() <= MAX_CELLS * 2);
        assert!(took.as_millis() < 1500, "{took:?}");
    }
}
