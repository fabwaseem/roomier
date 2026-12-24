// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! An invented drive, always labelled as a sample. It lets people try the map
//! before surveying anything, and nothing in it exists on disk.

use std::ffi::OsStr;
use std::path::PathBuf;

use super::owners::Installed;
use super::tree::{NewEntry, ROOT, RootInfo, Segment, Tree, assemble, flags};
use crate::db::FolderSize;

const KB: u64 = 1024;
const MB: u64 = 1024 * KB;
const DAY: i64 = 864_000_000_000;

pub const ROOT_PATH: &str = if cfg!(windows) { r"S:\" } else { "/Sample" };

struct Maker {
    seg: Segment,
    dirs: u32,
    now: i64,
    seed: u64,
}

impl Maker {
    fn new(now: i64) -> Self {
        Self {
            seg: Segment::default(),
            dirs: 1,
            now,
            seed: 0x9E37_79B9_7F4A_7C15,
        }
    }
    fn rand(&mut self, n: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed % n.max(1)
    }
    fn dir(&mut self, parent: u32, name: &str, days: i64) -> u32 {
        let no = self.dirs;
        self.dirs += 1;
        self.add(parent, no, name, flags::DIR, 0, days);
        no
    }
    fn file(&mut self, parent: u32, name: &str, size: u64, days: i64) {
        self.add(parent, u32::MAX, name, 0, size, days);
    }
    fn add(&mut self, parent_dir: u32, dir_no: u32, name: &str, f: u16, size: u64, days: i64) {
        let online = f & flags::ONLINE_ONLY != 0;
        self.seg.push(NewEntry {
            parent_dir,
            dir_no,
            name: OsStr::new(name),
            flags: f,
            size,
            alloc: if online {
                0
            } else {
                size.div_ceil(4096) * 4096
            },
            mtime: self.now - days * DAY,
            file_id: 0,
        });
    }
    /// `count` files with sizes spread around `avg`.
    fn many(&mut self, parent: u32, stem: &str, ext: &str, count: u64, avg: u64, days: i64) {
        for i in 1..=count {
            let size = avg / 4 + self.rand(avg * 3 / 2);
            let age = days + self.rand(40) as i64;
            self.file(parent, &format!("{stem}{i:04}.{ext}"), size, age);
        }
    }
    fn finish(self) -> Tree {
        assemble(
            RootInfo {
                path: PathBuf::from(ROOT_PATH),
                volume_serial: 0,
                mtime: self.now,
                file_id: 0,
                denied: false,
            },
            vec![self.seg],
            self.dirs,
        )
    }
}

pub fn demo(now: i64) -> Tree {
    let mut m = Maker::new(now);

    let games = m.dir(0, "Games", 6);
    for (name, paks, avg, days) in [
        ("Hollow Tides", 34, 1300 * MB, 210),
        ("Rail Baron 4", 18, 900 * MB, 12),
        ("Saltmarsh", 9, 700 * MB, 430),
    ] {
        let g = m.dir(games, name, days);
        let content = m.dir(g, "Content", days);
        let paks_dir = m.dir(content, "Paks", days);
        m.many(paks_dir, "pakchunk", "pak", paks, avg, days);
        let movies = m.dir(content, "Movies", days);
        m.many(movies, "cutscene_", "webm", 14, 60 * MB, days);
        let bin = m.dir(g, "Binaries", days);
        m.many(bin, "engine_", "dll", 26, 9 * MB, days);
        m.file(bin, "game.exe", 96 * MB, days);
    }

    let video = m.dir(0, "Video projects", 3);
    for (name, clips, days) in [
        ("Harbour film", 46, 24),
        ("Wedding edit", 60, 380),
        ("Course recordings", 22, 95),
    ] {
        let p = m.dir(video, name, days);
        let footage = m.dir(p, "Footage", days);
        m.many(footage, "A001_C", "mov", clips, 620 * MB, days);
        let cache = m.dir(p, "Render cache", days);
        m.many(cache, "cache_", "mov", 40, 70 * MB, days);
        let exports = m.dir(p, "Exports", days);
        m.many(exports, "export_v", "mp4", 6, 800 * MB, days);
        let sound = m.dir(p, "Sound", days);
        m.many(sound, "take_", "wav", 30, 44 * MB, days);
    }

    let code = m.dir(0, "Code", 1);
    for (name, days, kind) in [
        ("atlas-web", 2, 'n'),
        ("ledger-api", 190, 'n'),
        ("tide-engine", 5, 'r'),
        ("parcel-cli", 260, 'r'),
        ("old-portfolio", 700, 'n'),
        ("field-notes", 40, 'p'),
        ("orchard-android", 330, 'g'),
    ] {
        let p = m.dir(code, name, days);
        let src = m.dir(p, "src", days);
        m.many(src, "module_", "ts", 80, 9 * KB, days);
        let git = m.dir(p, ".git", days);
        m.many(git, "pack-", "pack", 3, 40 * MB, days);
        match kind {
            'n' => {
                m.file(p, "package.json", 2 * KB, days);
                let nm = m.dir(p, "node_modules", days);
                for i in 0..160 {
                    let pkg = m.dir(nm, &format!("package-{i:03}"), days);
                    let avg = 8 * KB + m.rand(60 * KB);
                    m.many(pkg, "index_", "js", 14, avg, days);
                }
                let esb = m.dir(nm, "bundler-win32-x64", days);
                m.file(esb, "bundler.exe", 118 * MB, days);
                let next = m.dir(p, ".next", days);
                m.many(next, "chunk_", "js", 220, 700 * KB, days);
            }
            'r' => {
                m.file(p, "Cargo.toml", KB, days);
                let t = m.dir(p, "target", days);
                for profile in ["debug", "release"] {
                    let d = m.dir(t, profile, days);
                    let deps = m.dir(d, "deps", days);
                    m.many(deps, "lib_", "rlib", 260, 9 * MB, days);
                    let inc = m.dir(d, "incremental", days);
                    m.many(inc, "unit_", "o", 300, 5 * MB, days);
                }
            }
            'p' => {
                m.file(p, "pyproject.toml", KB, days);
                let v = m.dir(p, ".venv", days);
                m.file(v, "pyvenv.cfg", KB, days);
                let lib = m.dir(v, "Lib", days);
                m.many(lib, "wheel_", "pyc", 900, 600 * KB, days);
            }
            _ => {
                m.file(p, "build.gradle", KB, days);
                let g = m.dir(p, ".gradle", days);
                m.many(g, "cache_", "bin", 60, 9 * MB, days);
                let b = m.dir(p, "build", days);
                m.many(b, "classes_", "jar", 90, 6 * MB, days);
            }
        }
    }

    let users = m.dir(0, "Users", 1);
    let ada = m.dir(users, "sample", 1);
    let appdata = m.dir(ada, "AppData", 1);
    let local = m.dir(appdata, "Local", 1);
    let npm = m.dir(local, "npm-cache", 14);
    let cacache = m.dir(npm, "_cacache", 14);
    m.many(cacache, "content_", "tgz", 700, 4 * MB, 14);
    let pip = m.dir(local, "pip", 120);
    let pipc = m.dir(pip, "cache", 120);
    m.many(pipc, "http_", "whl", 130, 21 * MB, 120);
    let pnpm = m.dir(local, "pnpm", 4);
    let store = m.dir(pnpm, "store", 4);
    m.many(store, "blob_", "bin", 900, 3 * MB, 4);
    let docker = m.dir(local, "Docker", 9);
    let wsl = m.dir(docker, "wsl", 9);
    let disk = m.dir(wsl, "disk", 9);
    m.file(disk, "docker_data.vhdx", 31_000 * MB, 9);
    let gradle = m.dir(ada, ".gradle", 330);
    let gc = m.dir(gradle, "caches", 330);
    m.many(gc, "modules_", "jar", 420, 8 * MB, 330);
    let cargo = m.dir(ada, ".cargo", 5);
    let reg = m.dir(cargo, "registry", 5);
    m.many(reg, "crate_", "crate", 800, 900 * KB, 5);

    let roaming = m.dir(appdata, "Roaming", 1);
    // Data of a program that is no longer installed.
    let quill = m.dir(roaming, "Quillpad", 610);
    m.many(quill, "library_", "db", 40, 34 * MB, 610);
    let pf = m.dir(0, "Program Files", 20);
    let vendor = m.dir(pf, "Docker", 200);
    let app = m.dir(vendor, "Docker", 200);
    m.many(app, "component_", "dll", 60, 48 * MB, 200);

    let dl = m.dir(ada, "Downloads", 1);
    for (name, size, days) in [
        ("GraphicsDriver-581.42-setup.exe", 780 * MB, 160),
        ("office-suite-installer.exe", 340 * MB, 520),
        ("linux-desktop-26.04-amd64.iso", 5900 * MB, 88),
        ("editor-setup-x64.msi", 110 * MB, 300),
        ("game-launcher-install.exe", 95 * MB, 640),
        ("conference-talks.zip", 2300 * MB, 210),
        ("scan-2024.pdf", 18 * MB, 700),
    ] {
        m.file(dl, name, size, days);
    }

    let photos = m.dir(0, "Photos", 8);
    for year in 2019..=2026 {
        let y = m.dir(photos, &year.to_string(), (2026 - year) * 365);
        for (month, count) in [("Spring", 90), ("Summer", 160), ("Winter", 60)] {
            let d = m.dir(y, month, (2026 - year) * 365);
            m.many(d, "DSC_", "nef", count, 27 * MB, (2026 - year) * 365);
            m.many(d, "DSC_", "jpg", count, 7 * MB, (2026 - year) * 365);
        }
    }

    let music = m.dir(0, "Music", 60);
    for i in 1..=24 {
        let a = m.dir(music, &format!("Album {i:02}"), 60 + i * 20);
        m.many(a, "Track ", "flac", 11, 34 * MB, 60 + i * 20);
    }

    let models = m.dir(0, "Models", 33);
    for (name, size) in [
        ("llm-13b-q5.gguf", 9200),
        ("vision-large.safetensors", 6100),
        ("speech-medium.onnx", 1500),
    ] {
        m.file(models, name, size * MB, 33);
    }

    let docs = m.dir(0, "Documents", 2);
    m.many(docs, "Report ", "pdf", 120, 5 * MB, 90);
    m.many(docs, "Sheet ", "xlsx", 60, MB, 40);
    let cloud = m.dir(docs, "Shared archive", 500);
    for i in 1..=40 {
        m.add(
            cloud,
            u32::MAX,
            &format!("Archive {i:02}.pst"),
            flags::ONLINE_ONLY | flags::CLOUD,
            400 * MB,
            500,
        );
    }
    m.finish()
}

/// A path written the Windows way, as this system writes it.
pub fn as_here(path: &str) -> String {
    path.replace('\\', std::path::MAIN_SEPARATOR_STR)
}

/// The programs the sample drive pretends to have installed.
pub fn installed() -> Vec<Installed> {
    let p = |name: &str, publisher: &str, folder: &str, mb: u64| Installed {
        name: name.into(),
        publisher: publisher.into(),
        folder: Some(PathBuf::from(ROOT_PATH).join(as_here(folder))),
        listed: Some(mb * MB),
        ..Installed::default()
    };
    vec![
        p(
            "Docker Desktop",
            "Docker Inc.",
            r"Program Files\Docker\Docker",
            2870,
        ),
        p(
            "Hollow Tides",
            "Lanternfish Games",
            r"Games\Hollow Tides",
            38_400,
        ),
        p(
            "Rail Baron 4",
            "Northbound Studio",
            r"Games\Rail Baron 4",
            6100,
        ),
        p("Saltmarsh", "Lanternfish Games", r"Games\Saltmarsh", 6900),
    ]
}

/// How long ago the invented earlier surveys were made, newest first.
pub const PAST_DAYS: [i64; 5] = [31, 62, 95, 128, 170];

/// The sample drive as an earlier survey found it: without the files written
/// since, and with a folder that has gone by now.
pub fn past(tree: &Tree, now: i64, days: i64) -> Vec<FolderSize> {
    let then = now - days * DAY;
    let mut sums: Vec<(u64, u32)> = vec![(0, 0); tree.len()];
    tree.walk(ROOT, |id, n| {
        if n.is_dir() {
            return;
        }
        // A virtual disk grows in place, so it was there before, only smaller.
        let bytes = if tree.name(id).ends_with(".vhdx") {
            n.alloc / 100 * (62 - days as u64 / 5)
        } else if n.mtime > then {
            return;
        } else {
            n.alloc
        };
        for at in tree.ancestors(id) {
            if let Some(s) = sums.get_mut(at as usize) {
                s.0 += bytes;
                s.1 += 1;
            }
        }
    });
    let gone = 14_200 * MB;
    let mut out: Vec<FolderSize> = sums
        .into_iter()
        .enumerate()
        .filter(|(_, (bytes, _))| *bytes >= MB)
        .map(|(id, (bytes, files))| FolderSize {
            path: tree.relative(id as u32),
            bytes: if id == 0 { bytes + gone } else { bytes },
            files,
        })
        .collect();
    out.push(FolderSize {
        path: "Old phone backup".into(),
        bytes: gone,
        files: 3100,
    });
    out
}

/// Caches the sample pretends were cleared before: path, times, days ago, bytes.
pub const CLEARED: [(&str, u32, i64, u64); 2] = [
    (r"Code\tide-engine\target", 3, 47, 21_400 * MB),
    (r"Code\atlas-web\node_modules", 2, 47, 1_350 * MB),
];

/// Files of the given sizes directly in the root, on-disk size as given.
#[cfg(test)]
pub fn flat(sizes: &[u64]) -> Tree {
    let mut m = Maker::new(0);
    for (i, s) in sizes.iter().enumerate() {
        m.file(0, &format!("f{i}"), *s, 0);
    }
    for (e, s) in m.seg.entries.iter_mut().zip(sizes) {
        e.alloc = *s;
    }
    m.finish()
}

/// A tree with at least `files` files, for speed checks.
pub fn large(files: u64) -> Tree {
    let mut m = Maker::new(133_000_000_000_000_000);
    let mut made = 0;
    let exts = [
        "js", "png", "mp4", "dll", "pak", "pdf", "zip", "db", "wav", "tmp",
    ];
    let mut i = 0;
    while made < files {
        let a = m.dir(0, &format!("area-{i:03}"), 1);
        i += 1;
        for j in 0..40 {
            let b = m.dir(a, &format!("folder-{j:02}"), 1);
            for k in 0..12 {
                let c = m.dir(b, &format!("part-{k:02}"), 1);
                let ext = exts[m.rand(10) as usize];
                let avg = 1 << (10 + m.rand(14));
                m.many(c, "file-", ext, 40, avg, 5);
                made += 40;
            }
        }
    }
    m.finish()
}
