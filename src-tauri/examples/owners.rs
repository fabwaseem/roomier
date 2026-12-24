// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! How much of a real place can be put down to programs. Reads only.
//! `cargo run --release --example owners -- C:\ [names]`
use roomier_lib::core::{owners, platform, rules::Rules, scan};
use std::collections::BTreeMap;

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| r"C:\".into());
    let names = std::env::args().nth(2).is_some();
    let p = platform::native();
    let t0 = std::time::Instant::now();
    let programs = p.programs();
    println!("{} list entries in {:?}", programs.len(), t0.elapsed());
    let Ok(s) = scan::scan(
        &*p,
        path.as_ref(),
        scan::default_threads(),
        &scan::Live::default(),
    ) else {
        return println!("cannot survey {path}");
    };
    let Ok(rules) = Rules::load() else { return };
    let t1 = std::time::Instant::now();
    let o = owners::find(&s.tree, &programs, &rules);
    println!(
        "{} entries, owners found in {:?}",
        s.tree.len(),
        t1.elapsed()
    );
    let gb = |b: u64| b as f64 / f64::from(1 << 30);
    let mut by: BTreeMap<String, u64> = BTreeMap::new();
    let mut sums: BTreeMap<String, u64> = BTreeMap::new();
    let t2 = std::time::Instant::now();
    for (c, h) in o.held(&s.tree, None) {
        *by.entry(format!("{:?}", c.evidence)).or_default() += h.bytes;
        *sums.entry(o.programs[c.program].name.clone()).or_default() += h.bytes;
    }
    println!("added up in {:?}", t2.elapsed());
    let total: u64 = by.values().sum();
    println!(
        "matched {:.1} of {:.1} GB",
        gb(total),
        gb(s.tree.nodes[0].alloc)
    );
    for (k, v) in &by {
        println!("  {k}: {:.2} GB", gb(*v));
    }
    let un: u64 = o
        .unclaimed
        .iter()
        .map(|i| s.tree.nodes[*i as usize].alloc)
        .sum();
    println!(
        "unclaimed program data: {} folders, {:.2} GB",
        o.unclaimed.len(),
        gb(un)
    );
    if names {
        let mut v: Vec<_> = sums.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        for (n, b) in v.iter().take(45) {
            println!("{:8.2} {n}", gb(*b));
        }
        let mut u: Vec<_> = o
            .unclaimed
            .iter()
            .map(|i| (s.tree.nodes[*i as usize].alloc, s.tree.relative(*i)))
            .collect();
        u.sort_by_key(|x| std::cmp::Reverse(x.0));
        if let Some(who) = std::env::args().nth(3) {
            for (c, h) in o.held(&s.tree, None) {
                if o.programs[c.program].name.contains(&who) {
                    println!(
                        "  {:?} {:.2} {}",
                        c.evidence,
                        gb(h.bytes),
                        s.tree.relative(h.at)
                    );
                }
            }
        }
        println!("-- unclaimed");
        for (b, n) in u.iter().take(25) {
            println!("{:8.2} {n}", gb(*b));
        }
    }
}
