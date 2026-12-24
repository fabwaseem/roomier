// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Which program a folder belongs to, and how that is known.
//!
//! Windows does not record which program wrote a file. What it does keep is
//! where programs are installed, their Store data folders, their icons and
//! publishers. Every claim made here names the evidence it rests on, and a
//! folder without evidence stays unclaimed.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf, Prefix};

use serde::{Deserialize, Serialize};

use super::rules::Rules;
use super::tree::{NodeId, ROOT, Tree, flags};
use crate::db::FolderSize;

const KNOWN: &str = include_str!("../../rules/programs.json");

/// One entry of Windows' own list of programs.
#[derive(Debug, Clone, Default)]
pub struct Installed {
    pub name: String,
    pub publisher: String,
    /// Install folder, if the program registered one.
    pub folder: Option<PathBuf>,
    /// Folder of the icon it registered.
    pub icon_folder: Option<PathBuf>,
    /// Size as the installer reported it.
    pub listed: Option<u64>,
    /// Name of the data folder of a Store app.
    pub family: Option<String>,
}

/// Strongest first: when two claims meet, the earlier kind wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Evidence {
    InstallFolder,
    IconFolder,
    StoreData,
    KnownFolder,
    ProjectOutput,
    ProgramName,
    PublisherName,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub publisher: String,
    pub listed: Option<u64>,
    /// It is in Windows' list of programs.
    pub installed: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Claim {
    pub program: usize,
    pub evidence: Evidence,
}

#[derive(Default)]
pub struct Owners {
    pub programs: Vec<Program>,
    pub claims: BTreeMap<NodeId, Claim>,
    /// Program folders that nothing claims.
    pub unclaimed: Vec<NodeId>,
}

#[derive(Deserialize)]
struct KnownFile {
    programs: Vec<Known>,
}

#[derive(Deserialize)]
struct Known {
    name: String,
    installed: Vec<String>,
    paths: Vec<String>,
}

/// `Python 3.13.1 (64-bit)` → `Python`; `Rail Baron 4` stays as it is.
pub fn clean_name(raw: &str) -> String {
    let mut depth = 0;
    let flat: String = raw
        .chars()
        .filter(|c| match c {
            '(' | '[' => {
                depth += 1;
                false
            }
            ')' | ']' => {
                depth = (depth - 1).max(0);
                false
            }
            _ => depth == 0,
        })
        .collect();
    let is_version = |w: &str| {
        let w = w.trim_start_matches(['v', 'V']);
        w.contains('.') && w.chars().all(|c| c.is_ascii_digit() || c == '.')
    };
    let noise = |w: &str| {
        matches!(
            w.to_ascii_lowercase().as_str(),
            "x64" | "x86" | "64-bit" | "32-bit" | "version" | "en-us" | "en-gb" | "-"
        ) || is_version(w)
    };
    let mut words: Vec<&str> = flat.split_whitespace().collect();
    while words.len() > 1 && words.last().is_some_and(|w| noise(w)) {
        words.pop();
    }
    // A version may also stand in the middle.
    let first = words.first().copied();
    words.retain(|w| Some(*w) == first || !is_version(w));
    if words.is_empty() {
        raw.trim().to_owned()
    } else {
        words.join(" ")
    }
}

fn key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Names a data folder may stand for: `com.vendor.quill` → `quill`,
/// `quill-updater` → `quill`.
fn aliases(folder: &str) -> Vec<String> {
    let mut out = vec![key(&clean_name(folder))];
    let mut base = folder.trim_start_matches(['.', '@']);
    for end in ["-updater", ".update", "-update", ".desktop", ".dev"] {
        base = base.strip_suffix(end).unwrap_or(base);
    }
    let parts: Vec<&str> = base.split('.').collect();
    // Only `a.b.c`, so that `node.js` is not taken for `js`.
    let last = if parts.len() > 2 {
        parts.last()
    } else {
        Some(&base)
    };
    out.extend(last.map(|l| key(l)));
    out.dedup();
    out
}

/// The company without its legal form: `Docker Inc.` → `docker`.
fn company(publisher: &str) -> String {
    const FORMS: [&str; 16] = [
        "inc",
        "llc",
        "ltd",
        "gmbh",
        "corp",
        "corporation",
        "co",
        "sro",
        "ab",
        "sa",
        "bv",
        "ag",
        "limited",
        "incorporated",
        "company",
        "srl",
    ];
    publisher
        .split([' ', ','])
        .map(key)
        .filter(|w| !w.is_empty() && !FORMS.contains(&w.as_str()))
        .collect()
}

struct Builder<'a> {
    tree: &'a Tree,
    programs: Vec<Program>,
    by_key: HashMap<String, usize>,
    claims: BTreeMap<NodeId, Claim>,
    /// Folders that hold many programs' files and belong to none.
    shared: HashSet<NodeId>,
}

impl Builder<'_> {
    fn program(
        &mut self,
        name: &str,
        publisher: &str,
        listed: Option<u64>,
        installed: bool,
    ) -> usize {
        let k = key(name);
        if let Some(&i) = self.by_key.get(&k) {
            let p = &mut self.programs[i];
            p.installed |= installed;
            p.listed = p.listed.max(listed);
            if p.publisher.is_empty() {
                p.publisher = publisher.into();
            }
            return i;
        }
        let i = self.programs.len();
        self.programs.push(Program {
            name: name.into(),
            publisher: publisher.into(),
            listed,
            installed,
        });
        self.by_key.insert(k, i);
        i
    }

    fn claim(&mut self, at: NodeId, program: usize, evidence: Evidence) {
        if self.shared.contains(&at) {
            return;
        }
        let new = Claim { program, evidence };
        self.claims
            .entry(at)
            .and_modify(|c| {
                if evidence < c.evidence {
                    *c = new;
                }
            })
            .or_insert(new);
    }

    fn folders(&self, at: NodeId) -> Vec<(NodeId, String)> {
        self.tree
            .children(at)
            .filter(|(_, n)| n.is_dir() && !n.has(flags::LINK))
            .map(|(id, _)| (id, self.tree.name(id)))
            .collect()
    }

    fn claimed_at_or_above(&self, id: NodeId) -> bool {
        self.claims.contains_key(&id)
            || self
                .tree
                .ancestors(id)
                .iter()
                .any(|a| self.claims.contains_key(a))
    }
}

/// Find an entry by absolute path, whatever the case of its letters.
fn locate(tree: &Tree, path: &Path) -> Option<NodeId> {
    let mut want = path.components();
    for have in tree.root_path.components() {
        let w = want.next()?;
        let same = match (have, w) {
            (Component::Prefix(a), Component::Prefix(b)) => letter(a.kind()) == letter(b.kind()),
            (a, b) => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
        };
        if !same {
            return None;
        }
    }
    want.try_fold(ROOT, |at, c| tree.child_named(at, c.as_os_str().to_str()?))
}

fn letter(p: Prefix<'_>) -> Option<u8> {
    match p {
        Prefix::Disk(l) | Prefix::VerbatimDisk(l) => Some(l.to_ascii_uppercase()),
        _ => None,
    }
}

/// The user folders of the drive, even if the survey covers only a part.
fn homes(tree: &Tree, drive: &Path) -> Vec<PathBuf> {
    let users = drive.join("Users");
    if let Some(at) = locate(tree, &users) {
        return tree
            .children(at)
            .filter(|(_, n)| n.is_dir() && !n.has(flags::LINK))
            .map(|(id, _)| users.join(tree.name(id)))
            .collect();
    }
    let depth = users.components().count();
    let parts: Vec<_> = tree.root_path.components().collect();
    let inside = parts.len() > depth
        && parts
            .iter()
            .take(depth)
            .skip(depth - 1)
            .all(|c| c.as_os_str().eq_ignore_ascii_case("Users"));
    if inside {
        vec![parts.iter().take(depth + 1).collect()]
    } else {
        Vec::new()
    }
}

pub fn find(tree: &Tree, installed: &[Installed], rules: &Rules) -> Owners {
    let Some(drive) = tree.root_path.ancestors().last().map(Path::to_path_buf) else {
        return Owners::default();
    };
    let homes = homes(tree, &drive);
    let mut b = Builder {
        tree,
        programs: Vec::new(),
        by_key: HashMap::new(),
        claims: BTreeMap::new(),
        shared: HashSet::new(),
    };

    // Places that hold the files of many programs.
    let program_files = [
        drive.join("Program Files"),
        drive.join("Program Files (x86)"),
    ];
    let mut data: Vec<PathBuf> = vec![drive.join("ProgramData")];
    for h in &homes {
        for sub in ["Local", "Roaming", "LocalLow"] {
            data.push(h.join("AppData").join(sub));
        }
        data.push(h.join(r"AppData\Local\Programs"));
    }
    let bases: Vec<PathBuf> = program_files.iter().chain(&data).cloned().collect();
    for base in &bases {
        // A folder above a shared one is shared as well.
        for up in base.ancestors() {
            if let Some(id) = locate(tree, up) {
                b.shared.insert(id);
            }
        }
    }
    for sub in [
        r"Program Files\Common Files",
        r"Program Files (x86)\Common Files",
        r"Program Files\WindowsApps",
    ] {
        if let Some(id) = locate(tree, &drive.join(sub)) {
            b.shared.insert(id);
        }
    }
    for h in &homes {
        for sub in [
            "Desktop",
            "Documents",
            "Downloads",
            "Pictures",
            "Music",
            "Videos",
            r"AppData\Local\Packages",
        ] {
            if let Some(id) = locate(tree, &h.join(sub)) {
                b.shared.insert(id);
            }
        }
    }
    b.shared.insert(ROOT);

    // 1. What Windows itself knows.
    let mut makers: HashMap<String, Vec<usize>> = HashMap::new();
    // Many installers show an icon out of a Windows folder.
    let windows = locate(tree, &drive.join("Windows"));
    for p in installed {
        let i = b.program(&clean_name(&p.name), &p.publisher, p.listed, true);
        let maker = company(&p.publisher);
        if maker.len() > 2 {
            let list = makers.entry(maker).or_default();
            if !list.contains(&i) {
                list.push(i);
            }
        }
        for (folder, evidence) in [
            (&p.folder, Evidence::InstallFolder),
            (&p.icon_folder, Evidence::IconFolder),
        ] {
            if let Some(f) = folder
                && !f
                    .components()
                    .any(|c| c.as_os_str().eq_ignore_ascii_case("Package Cache"))
                && let Some(id) = locate(tree, f)
                && !windows.is_some_and(|w| w == id || tree.ancestors(id).contains(&w))
            {
                b.claim(id, i, evidence);
            }
        }
        if let Some(family) = &p.family {
            for h in &homes {
                let at = h.join(r"AppData\Local\Packages").join(family);
                if let Some(id) = locate(tree, &at) {
                    b.claim(id, i, Evidence::StoreData);
                }
            }
        }
    }

    // 2. Folders that well-known programs are known to use.
    let known =
        serde_json::from_str::<KnownFile>(KNOWN).map_or_else(|_| Vec::new(), |f| f.programs);
    for k in &known {
        let mut at = Vec::new();
        for p in &k.paths {
            let Some((place, rest)) = p.split_once('/') else {
                continue;
            };
            let rest = rest.replace('/', "\\");
            match place {
                "drive" => at.push(drive.join(&rest)),
                "programdata" => at.push(drive.join("ProgramData").join(&rest)),
                _ => at.extend(homes.iter().map(|h| match place {
                    "local" => h.join(r"AppData\Local").join(&rest),
                    "roaming" => h.join(r"AppData\Roaming").join(&rest),
                    "locallow" => h.join(r"AppData\LocalLow").join(&rest),
                    _ => h.join(&rest),
                })),
            }
        }
        let found: Vec<NodeId> = at.iter().filter_map(|p| locate(tree, p)).collect();
        if found.is_empty() {
            continue;
        }
        let i = k
            .installed
            .iter()
            .find_map(|n| b.by_key.get(&key(n)).copied())
            .unwrap_or_else(|| b.program(&k.name, "", None, false));
        for id in found {
            b.claim(id, i, Evidence::KnownFolder);
        }
    }

    // 3. Folders named after a program or its publisher.
    let mut unclaimed = Vec::new();
    for base in &bases {
        let Some(at) = locate(tree, base) else {
            continue;
        };
        for (id, name) in b.folders(at) {
            if b.claims.contains_key(&id) || b.shared.contains(&id) {
                continue;
            }
            let exact = |b: &Builder<'_>, k: &str| {
                (k.len() > 2)
                    .then(|| b.by_key.get(k).copied())
                    .flatten()
                    .filter(|i| b.programs[*i].installed)
            };
            let hit = aliases(&name).iter().find_map(|a| exact(&b, a));
            if let Some(i) = hit {
                b.claim(id, i, Evidence::ProgramName);
                continue;
            }
            let maker = company(&name);
            let theirs = makers.get(&maker).cloned().unwrap_or_default();
            // `Google\Chrome` for a program called `Google Chrome`.
            for (sub, sub_name) in b.folders(id) {
                let s = key(&clean_name(&sub_name));
                let hit = exact(&b, &s).filter(|_| s.len() > 3).or_else(|| {
                    theirs
                        .iter()
                        .copied()
                        .find(|i| key(&b.programs[*i].name) == format!("{maker}{s}"))
                });
                if let Some(i) = hit {
                    b.claim(sub, i, Evidence::ProgramName);
                }
            }
            match theirs.as_slice() {
                [] => unclaimed.push(id),
                [only] => b.claim(id, *only, Evidence::PublisherName),
                _ => {
                    let i = b.program(&format!("{name}, several programs"), "", None, true);
                    b.claim(id, i, Evidence::PublisherName);
                }
            }
        }
    }

    // 4. Build output of projects, unless it is part of a program above it.
    for c in rules.dev_caches(tree) {
        if b.claimed_at_or_above(c.id) {
            continue;
        }
        let name = if c.project.is_some() {
            format!("{} projects", c.tool)
        } else {
            c.tool.to_owned()
        };
        let i = b.program(&name, "", None, false);
        b.claim(c.id, i, Evidence::ProjectOutput);
    }

    // A folder with a claim anywhere inside is not a riddle.
    let holds: HashSet<NodeId> = b.claims.keys().flat_map(|id| tree.ancestors(*id)).collect();
    unclaimed.retain(|id| !holds.contains(id));

    Owners {
        programs: b.programs,
        claims: b.claims,
        unclaimed,
    }
}

/// Space one claim takes, without what other programs hold inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    pub at: NodeId,
    pub bytes: u64,
    pub before: Option<u64>,
}

impl Owners {
    /// The program an entry belongs to: the nearest claim at or above it.
    pub fn of(&self, tree: &Tree, id: NodeId) -> Option<(NodeId, Claim)> {
        let mut cur = id;
        loop {
            if let Some(c) = self.claims.get(&cur) {
                return Some((cur, *c));
            }
            match tree.get(cur) {
                Some(n) if cur != ROOT => cur = n.parent,
                _ => return None,
            }
        }
    }

    /// Bytes per claim now and, given an earlier survey, back then.
    pub fn held(&self, tree: &Tree, earlier: Option<&[FolderSize]>) -> Vec<(Claim, Held)> {
        let old: Option<HashMap<String, u64>> = earlier.map(|list| {
            list.iter()
                .map(|f| (f.path.to_lowercase(), f.bytes))
                .collect()
        });
        // Missing from a full snapshot means small, not nothing.
        let least = earlier.map_or(0, super::history::least_known);
        let then = |id: NodeId, now: u64| {
            old.as_ref().map(|m| {
                m.get(&tree.relative(id).to_lowercase())
                    .copied()
                    .unwrap_or(least.min(now))
            })
        };
        let mut sums: BTreeMap<NodeId, (i64, Option<i64>)> = BTreeMap::new();
        for id in self.claims.keys().filter(|id| !tree.is_gone(**id)) {
            let now = tree.get(*id).map_or(0, |n| n.alloc) as i64;
            let was = then(*id, now as u64).map(|v| v as i64);
            let e = sums.entry(*id).or_insert((0, was.map(|_| 0)));
            e.0 += now;
            e.1 = e.1.zip(was).map(|(a, b)| a + b);
            let above = tree
                .get(*id)
                .filter(|_| *id != ROOT)
                .and_then(|n| self.of(tree, n.parent));
            if let Some((up, _)) = above {
                let e = sums.entry(up).or_insert((0, was.map(|_| 0)));
                e.0 -= now;
                e.1 = e.1.zip(was).map(|(a, b)| a - b);
            }
        }
        sums.into_iter()
            .filter_map(|(at, (now, was))| {
                Some((
                    *self.claims.get(&at)?,
                    Held {
                        at,
                        bytes: now.max(0) as u64,
                        before: was.map(|w| w.max(0) as u64),
                    },
                ))
            })
            .collect()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::core::sample;

    const NOW: i64 = 133_000_000_000_000_000;

    fn owners() -> (Tree, Owners) {
        let tree = sample::demo(NOW);
        let rules = Rules::load().unwrap();
        let o = find(&tree, &sample::installed(), &rules);
        (tree, o)
    }

    fn who(tree: &Tree, o: &Owners, path: &str) -> Option<(String, Evidence)> {
        let id = locate(tree, &Path::new(sample::ROOT_PATH).join(path)).unwrap();
        o.of(tree, id)
            .map(|(_, c)| (o.programs[c.program].name.clone(), c.evidence))
    }

    #[test]
    fn names_lose_versions_but_not_numbers_that_belong() {
        for (raw, want) in [
            ("Python 3.13.1 (64-bit)", "Python"),
            ("7-Zip 24.08 (x64)", "7-Zip"),
            ("Rail Baron 4", "Rail Baron 4"),
            ("Mozilla Firefox (x64 en-US)", "Mozilla Firefox"),
            ("Git version 2.51.0", "Git"),
            ("(odd)", "(odd)"),
        ] {
            assert_eq!(clean_name(raw), want);
        }
        assert_eq!(company("Docker Inc."), "docker");
        assert_eq!(company("JetBrains s.r.o."), "jetbrains");
    }

    #[test]
    fn each_kind_of_evidence_finds_its_program() {
        let (t, o) = owners();
        let is = |p: &str, name: &str, e: Evidence| {
            assert_eq!(who(&t, &o, p), Some((name.into(), e)), "{p}");
        };
        is(
            r"Games\Rail Baron 4\Content\Paks",
            "Rail Baron 4",
            Evidence::InstallFolder,
        );
        is(
            r"Users\sample\AppData\Local\Docker\wsl",
            "Docker Desktop",
            Evidence::KnownFolder,
        );
        is(
            r"Program Files\Docker",
            "Docker Desktop",
            Evidence::PublisherName,
        );
        is(
            r"Program Files\Docker\Docker",
            "Docker Desktop",
            Evidence::InstallFolder,
        );
        is(
            r"Code\tide-engine\target\debug",
            "Rust projects",
            Evidence::ProjectOutput,
        );
        // Your own files belong to nobody.
        assert_eq!(who(&t, &o, r"Photos\2026"), None);
        assert_eq!(who(&t, &o, r"Users\sample\Downloads"), None);
        assert_eq!(who(&t, &o, r"Users\sample\AppData\Local"), None);
    }

    #[test]
    fn folder_names_lead_to_program_names() {
        assert!(aliases("com.vendor.quill").contains(&"quill".into()));
        assert!(aliases("quill-updater").contains(&"quill".into()));
        assert!(aliases("com.vendor.quill.desktop").contains(&"quill".into()));
        assert!(!aliases("node.js").contains(&"js".into()));
    }

    #[test]
    fn an_icon_out_of_windows_claims_no_part_of_windows() {
        let tree = sample::demo(NOW);
        let games = |f: &str| Installed {
            name: "Runtime".into(),
            icon_folder: Some(f.into()),
            ..Installed::default()
        };
        let rules = Rules::load().unwrap();
        // The letters differ in case from those on the drive.
        let o = find(&tree, &[games(r"S:\GAMES\SALTMARSH")], &rules);
        assert!(
            o.claims
                .values()
                .any(|c| c.evidence == Evidence::IconFolder)
        );
        let o = find(&tree, &[games(r"S:\WINDOWS\system32")], &rules);
        assert!(
            !o.claims
                .values()
                .any(|c| c.evidence == Evidence::IconFolder)
        );
    }

    #[test]
    fn a_folder_nobody_claims_is_said_to_be_so() {
        let (t, o) = owners();
        let names: Vec<_> = o.unclaimed.iter().map(|id| t.name(*id)).collect();
        assert_eq!(names, ["Quillpad"]);
    }

    #[test]
    fn nothing_is_counted_for_two_programs() {
        let (t, o) = owners();
        let held = o.held(&t, None);
        let sum: u64 = held.iter().map(|(_, h)| h.bytes).sum();
        // Claims with no claim above them hold everything between them.
        let tops: u64 = o
            .claims
            .keys()
            .filter(|id| o.of(&t, t.get(**id).unwrap().parent).is_none())
            .map(|id| t.get(*id).unwrap().alloc)
            .sum();
        assert_eq!(sum, tops);
        assert!(sum < t.get(ROOT).unwrap().alloc);
    }

    #[test]
    fn growth_is_put_down_to_the_program() {
        let (t, o) = owners();
        let past = sample::past(&t, NOW, 31);
        let docker: i64 = o
            .held(&t, Some(&past))
            .iter()
            .filter(|(c, _)| o.programs[c.program].name == "Docker Desktop")
            .map(|(_, h)| h.bytes as i64 - h.before.unwrap() as i64)
            .sum();
        assert!(docker > 10 << 30, "{docker}");
    }

    #[test]
    fn a_careless_install_folder_claims_nothing() {
        let tree = sample::demo(NOW);
        let rules = Rules::load().unwrap();
        let bad: Vec<_> = [
            r"S:\",
            r"S:\Users",
            r"S:\Users\sample",
            r"S:\Program Files",
            r"S:\Users\sample\AppData\Local",
            r"C:\Elsewhere",
            r"S:\..\x",
        ]
        .iter()
        .map(|p| Installed {
            name: "Careless".into(),
            folder: Some(p.into()),
            ..Installed::default()
        })
        .collect();
        let o = find(&tree, &bad, &rules);
        assert!(
            !o.claims
                .values()
                .any(|c| o.programs[c.program].name == "Careless")
        );
    }

    #[test]
    fn a_survey_of_one_folder_still_knows_its_place() {
        assert_eq!(
            homes(&small(r"C:\Users\ada\AppData\Local"), Path::new(r"C:\")),
            [PathBuf::from(r"C:\Users\ada")]
        );
        assert!(homes(&small(r"D:\Work"), Path::new(r"D:\")).is_empty());
    }

    fn small(root: &str) -> Tree {
        super::super::tree::assemble(
            super::super::tree::RootInfo {
                path: root.into(),
                volume_serial: 0,
                mtime: 0,
                file_id: 0,
                denied: false,
            },
            Vec::new(),
            1,
        )
    }
}
