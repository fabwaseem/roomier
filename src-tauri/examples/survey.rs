// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Time a read-only survey: `cargo run --release --example survey -- <folder>`
use roomier_lib::core::{layout, platform, scan, tree::ROOT};
fn main() {
    let Some(path) = std::env::args_os().nth(1) else {
        return eprintln!("give a folder");
    };
    let p = platform::native();
    let t = std::time::Instant::now();
    match scan::scan(
        &*p,
        path.as_ref(),
        scan::default_threads(),
        &scan::Live::default(),
    ) {
        Ok(s) => {
            let took = t.elapsed();
            let Some(r) = s.tree.get(ROOT) else { return };
            println!(
                "{} entries, {} files, {} bytes on disk, {} logical, {} unreadable, {took:?}",
                s.tree.len(),
                r.files,
                r.alloc,
                r.size,
                s.unreadable.len()
            );
            let t = std::time::Instant::now();
            let c = layout::treemap(&s.tree, ROOT, 1200.0, 800.0, 3.0, true);
            println!("{} cells in {:?}", c.len(), t.elapsed());
        }
        Err(e) => eprintln!("{e}"),
    }
}
