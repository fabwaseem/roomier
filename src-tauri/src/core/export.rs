// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! CSV and JSON export of a survey, written as a stream.

use std::io::{self, Write};

use super::time::iso;
use super::tree::{NodeId, Tree, flags};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Csv,
    Json,
}

fn csv_field(s: &str, out: &mut impl Write) -> io::Result<()> {
    if s.contains(['"', ',', '\n', '\r']) {
        write!(out, "\"{}\"", s.replace('"', "\"\""))
    } else {
        out.write_all(s.as_bytes())
    }
}

/// Everything at and below `id`. Paths are absolute, so no cell can start with
/// a character that a spreadsheet would run as a formula.
pub fn write(
    tree: &Tree,
    id: NodeId,
    format: Format,
    surveyed: i64,
    out: &mut impl Write,
) -> io::Result<u64> {
    let mut rows = 0;
    let mut failed = Ok(());
    match format {
        // The mark at the start makes Excel read the file as UTF-8.
        Format::Csv => out.write_all(
            "\u{feff}path,kind,size_bytes,on_disk_bytes,files,last_changed\r\n".as_bytes(),
        )?,
        Format::Json => {
            write!(
                out,
                "{{\"root\":{},\"surveyed\":\"{}\",\"entries\":[",
                serde_json::to_string(&tree.path(id).to_string_lossy())?,
                iso(surveyed)
            )?;
        }
    }
    tree.walk(id, |n, node| {
        if failed.is_err() {
            return;
        }
        let kind = match node.flags {
            f if f & flags::LINK != 0 => "link",
            f if f & flags::DIR != 0 => "folder",
            f if f & flags::ONLINE_ONLY != 0 => "online-only file",
            _ => "file",
        };
        let path = tree.path(n);
        let path = path.to_string_lossy();
        failed = match format {
            Format::Csv => csv_field(&path, out).and_then(|()| {
                write!(out, ",{kind},{},{},{},{}\r\n", node.size, node.alloc, node.files, iso(node.mtime))
            }),
            Format::Json => serde_json::to_string(&path).map_err(io::Error::from).and_then(|p| {
                write!(
                    out,
                    "{}\n{{\"path\":{p},\"kind\":\"{kind}\",\"size\":{},\"onDisk\":{},\"files\":{},\"lastChanged\":\"{}\"}}",
                    if rows == 0 { "" } else { "," },
                    node.size,
                    node.alloc,
                    node.files,
                    iso(node.mtime)
                )
            }),
        };
        rows += 1;
    });
    failed?;
    if format == Format::Json {
        out.write_all(b"\n]}\n")?;
    }
    out.flush()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{sample, tree::ROOT};

    #[test]
    fn both_formats_hold_every_entry() {
        let t = sample::demo(133_000_000_000_000_000);
        let mut csv = Vec::new();
        let rows = write(&t, ROOT, Format::Csv, 0, &mut csv).unwrap();
        assert_eq!(rows as usize, t.len());
        assert_eq!(String::from_utf8(csv).unwrap().lines().count(), t.len() + 1);
        let mut json = Vec::new();
        write(&t, ROOT, Format::Json, 0, &mut json).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&json).unwrap();
        assert_eq!(v["entries"].as_array().unwrap().len(), t.len());
    }

    #[test]
    fn quotes_are_escaped() {
        let mut out = Vec::new();
        csv_field("a \"b\", c", &mut out).unwrap();
        assert_eq!(out, b"\"a \"\"b\"\", c\"");
    }
}
