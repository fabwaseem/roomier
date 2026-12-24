// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Reads the NTFS master file table. This lists a whole drive without visiting
//! each folder, but Windows only allows it with administrator rights, so it is
//! optional and runs in a separate helper process (see `elevated.rs`).

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::sync::atomic::Ordering::Relaxed;

use super::scan::Live;
use super::tree::{NewEntry, Segment, flags};

pub trait ReadAt {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()>;
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}
fn u16_at(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2)
        .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .and_then(|s| s.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    b.get(o..o + 8)
        .and_then(|s| s.try_into().ok())
        .map_or(0, u64::from_le_bytes)
}

const RECORD_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;
const ROOT_RECORD: u64 = 5;
/// Records below this describe the file system itself.
const FIRST_USER_RECORD: u64 = 24;
const NONE: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Run {
    /// Position on the volume in bytes; `None` for a hole.
    at: Option<u64>,
    len: u64,
}

struct Geometry {
    cluster: u64,
    record: usize,
    sector: usize,
    mft_at: u64,
}

fn geometry(vol: &mut dyn ReadAt) -> io::Result<Geometry> {
    let mut b = [0u8; 512];
    vol.read_at(0, &mut b)?;
    if &b[3..11] != b"NTFS    " {
        return Err(bad("this drive does not use NTFS"));
    }
    let sector = usize::from(u16_at(&b, 11));
    let spc = match b[13] {
        v @ 1..=128 => u64::from(v),
        v @ 240..=255 => 1 << (256 - u32::from(v)),
        _ => return Err(bad("the drive layout is not valid")),
    };
    if !sector.is_power_of_two() || !(256..=4096).contains(&sector) {
        return Err(bad("the drive layout is not valid"));
    }
    let cluster = spc * sector as u64;
    let record = match b[64] as i8 {
        n if n > 0 => n as u64 * cluster,
        n if (-31..0).contains(&n) => 1u64 << -i32::from(n),
        _ => return Err(bad("the drive layout is not valid")),
    } as usize;
    if !(512..=65536).contains(&record) {
        return Err(bad("the drive layout is not valid"));
    }
    let mft_at = u64_at(&b, 48)
        .checked_mul(cluster)
        .ok_or_else(|| bad("the drive layout is not valid"))?;
    Ok(Geometry {
        cluster,
        record,
        sector,
        mft_at,
    })
}

/// Undo the torn-write protection. False means the record is damaged.
fn fix_up(rec: &mut [u8], sector: usize) -> bool {
    let (at, count) = (usize::from(u16_at(rec, 4)), usize::from(u16_at(rec, 6)));
    if count == 0 || at + count * 2 > rec.len() {
        return false;
    }
    let stamp = u16_at(rec, at);
    // Protection always works in 512-byte steps.
    let step = 512.min(sector);
    for i in 1..count {
        let end = i * step;
        if end > rec.len() || u16_at(rec, end - 2) != stamp {
            return false;
        }
        let (lo, hi) = (rec[at + i * 2], rec[at + i * 2 + 1]);
        rec[end - 2] = lo;
        rec[end - 1] = hi;
    }
    true
}

struct Attr<'a> {
    kind: u32,
    named: bool,
    name: &'a [u8],
    body: &'a [u8],
    resident: Option<&'a [u8]>,
}

fn attrs(rec: &[u8]) -> impl Iterator<Item = Attr<'_>> {
    let mut at = usize::from(u16_at(rec, 0x14));
    std::iter::from_fn(move || {
        let kind = u32_at(rec, at);
        let len = u32_at(rec, at + 4) as usize;
        if kind == 0xFFFF_FFFF || kind == 0 || len < 24 {
            return None;
        }
        let body = rec.get(at..at + len)?;
        at += len;
        let name_len = usize::from(body[9]) * 2;
        let name_at = usize::from(u16_at(body, 10));
        let resident = (body[8] == 0)
            .then(|| {
                let n = u32_at(body, 0x10) as usize;
                let o = usize::from(u16_at(body, 0x14));
                body.get(o..o.checked_add(n)?)
            })
            .flatten();
        Some(Attr {
            kind,
            named: name_len > 0,
            name: body.get(name_at..name_at + name_len).unwrap_or_default(),
            body,
            resident,
        })
    })
}

fn runs(body: &[u8], cluster: u64, out: &mut Vec<Run>) -> io::Result<()> {
    let mut at = usize::from(u16_at(body, 0x20));
    let mut lcn = 0i64;
    while let Some(&head) = body.get(at) {
        if head == 0 {
            break;
        }
        let (ln, on) = (usize::from(head & 15), usize::from(head >> 4));
        let field = |o: usize, n: usize| -> Option<i64> {
            if n > 8 {
                return None;
            }
            let b = body.get(o..o + n)?;
            let mut v = [0u8; 8];
            v[..n].copy_from_slice(b);
            Some(i64::from_le_bytes(v))
        };
        let len = field(at + 1, ln)
            .filter(|l| *l > 0)
            .ok_or_else(|| bad("the file table is damaged"))?;
        let place = if on == 0 {
            None
        } else {
            let raw = field(at + 1 + ln, on).ok_or_else(|| bad("the file table is damaged"))?;
            let shift = 64 - 8 * on as u32;
            lcn += (raw << shift) >> shift;
            Some(u64::try_from(lcn).map_err(|_| bad("the file table is damaged"))? * cluster)
        };
        out.push(Run {
            at: place,
            len: len as u64 * cluster,
        });
        at += 1 + ln + on;
    }
    Ok(())
}

#[derive(Clone, Copy, Default)]
struct Info {
    used: bool,
    dir: bool,
    seq: u16,
    attrs: u32,
    tag: u32,
    size: u64,
    alloc: u64,
    mtime: i64,
}

struct Name {
    record: u32,
    parent: u32,
    text: OsString,
}

pub struct Table {
    info: Vec<Info>,
    names: Vec<Name>,
}

pub fn read_table(vol: &mut dyn ReadAt, live: &Live) -> io::Result<Table> {
    let g = geometry(vol)?;
    let mut first = vec![0; g.record.max(g.sector)];
    vol.read_at(g.mft_at, &mut first)?;
    first.truncate(g.record);
    if &first[..4] != b"FILE" || !fix_up(&mut first, g.sector) {
        return Err(bad("the file table is damaged"));
    }
    let mut table_runs = Vec::new();
    let mut table_len = 0;
    let mut list = Vec::new();
    for a in attrs(&first) {
        match a.kind {
            0x80 if !a.named && a.resident.is_none() => {
                table_len = u64_at(a.body, 0x30);
                runs(a.body, g.cluster, &mut table_runs)?;
            }
            0x20 => match a.resident {
                Some(r) => list = r.to_vec(),
                None => {
                    let mut r = Vec::new();
                    runs(a.body, g.cluster, &mut r)?;
                    list = read_runs(vol, &r, u64_at(a.body, 0x30).min(1 << 20))?;
                }
            },
            _ => {}
        }
    }
    // A very fragmented table continues in further records.
    let mut at = 0;
    let mut more = Vec::new();
    while at + 26 <= list.len() {
        let len = usize::from(u16_at(&list, at + 4));
        if len < 26 {
            break;
        }
        let rec = u64_at(&list, at + 16) & RECORD_MASK;
        if u32_at(&list, at) == 0x80 && rec != 0 {
            more.push((u64_at(&list, at + 8), rec));
        }
        at += len;
    }
    more.sort_unstable();
    more.dedup_by_key(|m| m.1);
    for (_, rec) in more {
        let mut buf = read_at_file(vol, &table_runs, rec * g.record as u64, g.record, g.sector)?;
        if &buf[..4] != b"FILE" || !fix_up(&mut buf, g.sector) {
            return Err(bad("the file table is damaged"));
        }
        for a in attrs(&buf).filter(|a| a.kind == 0x80 && !a.named && a.resident.is_none()) {
            runs(a.body, g.cluster, &mut table_runs)?;
        }
    }

    let count = table_len / g.record as u64;
    if count == 0 || count > u64::from(u32::MAX - 1) {
        return Err(bad("the file table is damaged"));
    }
    let mut table = Table {
        info: vec![Info::default(); count as usize],
        names: Vec::new(),
    };
    let mut number = 0u64;
    let chunk = (4 << 20) / g.record * g.record;
    let mut buf = vec![0u8; chunk];
    let mut carry: Vec<u8> = Vec::new();
    for run in &table_runs {
        let Some(start) = run.at else {
            number += run.len / g.record as u64;
            continue;
        };
        let mut done = 0;
        while done < run.len && number < count {
            if live.cancel.load(Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
            }
            let n = (run.len - done).min(chunk as u64) as usize;
            vol.read_at(start + done, &mut buf[..n])?;
            done += n as u64;
            // Records larger than a cluster may continue in the next run.
            let mut data = &mut buf[..n];
            if !carry.is_empty() {
                let need = (g.record - carry.len()).min(data.len());
                let (head, tail) = data.split_at_mut(need);
                carry.extend_from_slice(head);
                data = tail;
                if carry.len() == g.record {
                    table.take(number, &mut carry, g.sector);
                    number += 1;
                    carry.clear();
                }
            }
            let mut parts = data.chunks_exact_mut(g.record);
            for rec in &mut parts {
                if number >= count {
                    break;
                }
                table.take(number, rec, g.sector);
                number += 1;
            }
            carry.extend_from_slice(parts.into_remainder());
            live.files.store(table.names.len() as u64, Relaxed);
        }
    }
    Ok(table)
}

fn read_runs(vol: &mut dyn ReadAt, runs: &[Run], len: u64) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    for r in runs {
        if out.len() as u64 >= len {
            break;
        }
        let old = out.len();
        out.resize(old + r.len.min(1 << 24) as usize, 0);
        if let Some(at) = r.at {
            vol.read_at(at, &mut out[old..])?;
        }
    }
    out.truncate(len as usize);
    Ok(out)
}

fn read_at_file(
    vol: &mut dyn ReadAt,
    runs: &[Run],
    mut pos: u64,
    len: usize,
    sector: usize,
) -> io::Result<Vec<u8>> {
    for r in runs {
        if pos < r.len {
            let at = r.at.ok_or_else(|| bad("the file table is damaged"))? + pos;
            let lead = (at % sector as u64) as usize;
            let mut buf = vec![0; (lead + len).next_multiple_of(sector)];
            vol.read_at(at - lead as u64, &mut buf)?;
            return Ok(buf[lead..lead + len].to_vec());
        }
        pos -= r.len;
    }
    Err(bad("the file table is damaged"))
}

impl Table {
    fn take(&mut self, number: u64, rec: &mut [u8], sector: usize) {
        let in_use = u16_at(rec, 0x16) & 1 != 0;
        if &rec[..4] != b"FILE" || !in_use || !fix_up(rec, sector) {
            return;
        }
        let base = u64_at(rec, 0x20) & RECORD_MASK;
        let owner = if base == 0 { number } else { base };
        let Some(info) = self.info.get_mut(owner as usize) else {
            return;
        };
        if base == 0 {
            info.used = true;
            info.dir = u16_at(rec, 0x16) & 2 != 0;
            info.seq = u16_at(rec, 0x10);
        }
        for a in attrs(rec) {
            match (a.kind, a.resident) {
                (0x10, Some(r)) => {
                    info.mtime = u64_at(r, 8) as i64;
                    info.attrs = u32_at(r, 32);
                }
                (0x30, Some(r)) => {
                    let n = usize::from(r.get(64).copied().unwrap_or(0)) * 2;
                    // 2 is the short 8.3 name of an entry listed separately.
                    if r.get(65) == Some(&2) {
                        continue;
                    }
                    let Some(name) = r.get(66..66 + n) else {
                        continue;
                    };
                    let wide: Vec<u16> = name
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_le_bytes(*c))
                        .collect();
                    self.names.push(Name {
                        record: owner as u32,
                        parent: (u64_at(r, 0) & RECORD_MASK).min(u64::from(NONE)) as u32,
                        text: from_wide(&wide),
                    });
                }
                (0x80, Some(r)) if !a.named => {
                    info.size = r.len() as u64;
                    info.alloc += (r.len() as u64).next_multiple_of(8);
                }
                // Only the first piece of a split stream carries the sizes.
                (0x80, None) if u64_at(a.body, 0x10) == 0 => {
                    let packed = u16_at(a.body, 12) & 0x8001 != 0;
                    let used = u64_at(a.body, if packed { 0x40 } else { 0x28 });
                    if !a.named {
                        info.size = u64_at(a.body, 0x30);
                        info.alloc += used;
                    } else if a.name == wof_name() {
                        info.alloc += used;
                    }
                }
                (0xC0, Some(r)) => info.tag = u32_at(r, 0),
                _ => {}
            }
        }
    }

    /// Hand every entry below the drive's root to `each`. Returns how many
    /// folder numbers were used.
    pub fn entries(
        &self,
        classify: fn(u32, u32) -> u16,
        mut each: impl FnMut(NewEntry<'_>) -> io::Result<()>,
    ) -> io::Result<u32> {
        let mut dir_no = HashMap::new();
        dir_no.insert(ROOT_RECORD as u32, 0u32);
        let mut next = 1;
        let hidden = |r: u32| u64::from(r) < FIRST_USER_RECORD;
        let kind = |i: &Info| {
            let mut f = classify(
                i.attrs & !0x10 | if i.dir { 0x10 } else { 0 } | if i.tag != 0 { 0x400 } else { 0 },
                i.tag,
            );
            if f & flags::CLOUD != 0 && !i.dir && i.alloc == 0 && i.size > 0 {
                f |= flags::ONLINE_ONLY;
            }
            f
        };
        let mut numbered = HashMap::new();
        for (at, n) in self.names.iter().enumerate() {
            let Some(i) = self.info.get(n.record as usize).filter(|i| i.used) else {
                continue;
            };
            if i.dir && !hidden(n.record) && kind(i) & (flags::LINK | flags::ONLINE_ONLY) == 0 {
                dir_no.entry(n.record).or_insert_with(|| {
                    numbered.insert(at, next);
                    next += 1;
                    next - 1
                });
            }
        }
        for (at, n) in self.names.iter().enumerate() {
            if hidden(n.record) {
                continue;
            }
            let Some(i) = self.info.get(n.record as usize).filter(|i| i.used) else {
                continue;
            };
            let Some(&parent_dir) = dir_no.get(&n.parent) else {
                continue;
            };
            let f = kind(i);
            let plain = f & (flags::DIR | flags::LINK) == 0;
            each(NewEntry {
                parent_dir,
                dir_no: numbered.get(&at).copied().unwrap_or(NONE),
                name: &n.text,
                flags: f,
                size: if plain { i.size } else { 0 },
                alloc: if plain && f & flags::ONLINE_ONLY == 0 {
                    i.alloc
                } else {
                    0
                },
                mtime: i.mtime,
                file_id: u64::from(i.seq) << 48 | u64::from(n.record),
            })?;
        }
        Ok(next)
    }
}

/// Files compressed by Windows keep their data in this side stream.
fn wof_name() -> &'static [u8] {
    b"W\0o\0f\0C\0o\0m\0p\0r\0e\0s\0s\0e\0d\0D\0a\0t\0a\0"
}

fn from_wide(w: &[u16]) -> OsString {
    use std::os::windows::ffi::OsStringExt;
    OsString::from_wide(w)
}

fn to_wide(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().collect()
}

/// What the helper sends back, one tagged record at a time.
pub mod wire {
    use super::*;
    const MAGIC: &[u8; 8] = b"ROOMIER1";
    const PROGRESS: u8 = 1;
    const ENTRY: u8 = 2;
    const DONE: u8 = 3;
    const FAILED: u8 = 4;

    pub fn begin(w: &mut impl Write) -> io::Result<()> {
        w.write_all(MAGIC)
    }
    pub fn progress(w: &mut impl Write, files: u64) -> io::Result<()> {
        w.write_all(&[PROGRESS])?;
        w.write_all(&files.to_le_bytes())
    }
    pub fn entry(w: &mut impl Write, e: &NewEntry<'_>) -> io::Result<()> {
        let name = to_wide(e.name);
        let mut b = Vec::with_capacity(48 + name.len() * 2);
        b.push(ENTRY);
        b.extend(e.parent_dir.to_le_bytes());
        b.extend(e.dir_no.to_le_bytes());
        b.extend(e.flags.to_le_bytes());
        b.extend(e.size.to_le_bytes());
        b.extend(e.alloc.to_le_bytes());
        b.extend(e.mtime.to_le_bytes());
        b.extend(e.file_id.to_le_bytes());
        b.extend((name.len() as u16).to_le_bytes());
        b.extend(name.iter().flat_map(|c| c.to_le_bytes()));
        w.write_all(&b)
    }
    pub fn done(w: &mut impl Write, dirs: u32) -> io::Result<()> {
        w.write_all(&[DONE])?;
        w.write_all(&dirs.to_le_bytes())?;
        w.flush()
    }
    pub fn failed(w: &mut impl Write, why: &str) -> io::Result<()> {
        let b = &why.as_bytes()[..why.len().min(500)];
        w.write_all(&[FAILED])?;
        w.write_all(&(b.len() as u16).to_le_bytes())?;
        w.write_all(b)?;
        w.flush()
    }

    fn take<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
        let mut b = [0; N];
        r.read_exact(&mut b)?;
        Ok(b)
    }

    /// Read the helper's answer, trusting none of the numbers in it.
    pub fn receive(r: &mut impl Read, live: &Live) -> io::Result<(Segment, u32)> {
        if &take::<8>(r)? != MAGIC {
            return Err(bad("the helper sent something unexpected"));
        }
        let mut seg = Segment::default();
        loop {
            if live.cancel.load(Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
            }
            match take::<1>(r)?[0] {
                PROGRESS => live.files.store(u64::from_le_bytes(take(r)?), Relaxed),
                ENTRY => {
                    let b: [u8; 44] = take(r)?;
                    let mut raw = vec![0; usize::from(u16_at(&b, 42)) * 2];
                    r.read_exact(&mut raw)?;
                    let wide: Vec<u16> = raw
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_le_bytes(*c))
                        .collect();
                    let name = from_wide(&wide);
                    let f = u16_at(&b, 8);
                    let (size, alloc) = (u64_at(&b, 10), u64_at(&b, 18));
                    if f & (flags::DIR | flags::LINK) == 0 {
                        live.bytes.fetch_add(alloc, Relaxed);
                    } else {
                        live.folders.fetch_add(1, Relaxed);
                    }
                    let path_like =
                        wide.iter().any(|c| matches!(*c, 0x2F | 0x5C)) || wide.is_empty();
                    if path_like || size > 1 << 60 || alloc > 1 << 60 {
                        return Err(bad("the helper sent something unexpected"));
                    }
                    seg.push(NewEntry {
                        parent_dir: u32_at(&b, 0),
                        dir_no: u32_at(&b, 4),
                        name: &name,
                        flags: f,
                        size,
                        alloc,
                        mtime: u64_at(&b, 26) as i64,
                        file_id: u64_at(&b, 34),
                    });
                }
                DONE => {
                    let dirs = u32::from_le_bytes(take(r)?);
                    let sane = seg.entries.iter().all(|e| {
                        e.parent_dir < dirs
                            && (e.dir_no == NONE || (e.dir_no < dirs && e.dir_no != 0))
                    }) && dirs as usize <= seg.entries.len() + 1;
                    return if sane {
                        Ok((seg, dirs))
                    } else {
                        Err(bad("the helper sent something unexpected"))
                    };
                }
                FAILED => {
                    let n = u16::from_le_bytes(take(r)?);
                    let mut b = vec![0; usize::from(n)];
                    r.read_exact(&mut b)?;
                    return Err(io::Error::other(String::from_utf8_lossy(&b).into_owned()));
                }
                _ => return Err(bad("the helper sent something unexpected")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::platform::win::classify;
    use crate::core::tree::{ROOT, RootInfo, Tree, assemble};

    struct Image(Vec<u8>);
    impl ReadAt for Image {
        fn read_at(&mut self, o: u64, b: &mut [u8]) -> io::Result<()> {
            let o = o as usize;
            b.copy_from_slice(
                self.0
                    .get(o..o + b.len())
                    .ok_or_else(|| bad("past the end"))?,
            );
            Ok(())
        }
    }
    fn image() -> Image {
        Image(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/ntfs.raw")).unwrap())
    }
    fn through_the_wire(t: &Table) -> io::Result<(Segment, u32)> {
        let mut pipe = Vec::new();
        wire::begin(&mut pipe)?;
        wire::progress(&mut pipe, 3)?;
        let dirs = t.entries(classify, |e| wire::entry(&mut pipe, &e))?;
        wire::done(&mut pipe, dirs)?;
        wire::receive(&mut pipe.as_slice(), &Live::default())
    }
    fn tree(t: &Table) -> Tree {
        let (seg, dirs) = through_the_wire(t).unwrap();
        let root = RootInfo {
            path: r"X:\".into(),
            volume_serial: 1,
            mtime: 0,
            file_id: 0,
            denied: false,
        };
        assemble(root, vec![seg], dirs)
    }

    #[test]
    fn reads_a_real_ntfs_image() {
        let t = tree(&read_table(&mut image(), &Live::default()).unwrap());
        let mut all: Vec<(String, u64)> = Vec::new();
        t.walk(ROOT, |id, n| all.push((t.relative(id), n.size)));
        all.sort();
        println!("{all:?}");
        let size = |p: &str| all.iter().find(|(n, _)| n == p).map(|(_, s)| *s);
        assert_eq!(size("passwords.txt"), Some(116));
        assert_eq!(size(r"a_directory\a_file"), Some(53));
        assert_eq!(size(r"a_directory\another_file"), Some(22));
        assert!(
            !all.iter().any(|(n, _)| n.starts_with('$')),
            "system records stay out"
        );
    }

    #[test]
    fn damaged_tables_fail_cleanly() {
        let whole = image().0;
        for step in (0..20_000).step_by(37) {
            let mut v = whole.clone();
            // Damage the boot sector and the start of the file table.
            let g = geometry(&mut Image(whole.clone())).unwrap();
            let at = if step < 512 {
                step
            } else {
                g.mft_at as usize + step
            };
            v[at] ^= 0xA5;
            v[at + 1] ^= 0x5A;
            if let Ok(t) = read_table(&mut Image(v), &Live::default()) {
                let _ = through_the_wire(&t);
            }
        }
        assert!(read_table(&mut Image(vec![0; 4096]), &Live::default()).is_err());
    }

    #[test]
    fn a_lying_helper_is_not_believed() {
        let entry = |parent_dir, dir_no, name: &'static str| {
            let mut p = Vec::new();
            wire::begin(&mut p).unwrap();
            wire::entry(
                &mut p,
                &NewEntry {
                    parent_dir,
                    dir_no,
                    name: name.as_ref(),
                    flags: 0,
                    size: 1,
                    alloc: 1,
                    mtime: 0,
                    file_id: 0,
                },
            )
            .unwrap();
            wire::done(&mut p, 1).unwrap();
            wire::receive(&mut p.as_slice(), &Live::default()).is_ok()
        };
        assert!(entry(0, NONE, "ok.txt"));
        assert!(!entry(7, NONE, "x"));
        assert!(!entry(0, 9, "x"));
        assert!(!entry(0, NONE, r"..\..\Windows"));
        assert!(wire::receive(&mut b"GARBAGE!".as_slice(), &Live::default()).is_err());
    }
}
