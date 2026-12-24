// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use super::*;
use crate::core::fixtures::Fixture;
use crate::core::platform::{Volume, native};
use crate::core::scan::{Live, scan};
use std::sync::Arc;

fn survey(p: &dyn Platform, root: &Path) -> Tree {
    scan(p, root, 4, &Live::default()).unwrap().tree
}
fn find(t: &Tree, rel: &str) -> NodeId {
    rel.split('/').fold(ROOT, |at, part| {
        t.child_named(at, part).unwrap_or_else(|| panic!("{rel}"))
    })
}
fn go(p: &dyn Platform, t: &Tree, id: NodeId, m: Method) -> Removed {
    remove(p, &Policy::new(p, &[]), t, id, m, &AtomicBool::new(false))
}
fn why(r: &Removed) -> String {
    match r {
        Removed::Kept { problems } | Removed::Partly { problems, .. } => problems
            .iter()
            .map(|p| p.what.clone())
            .collect::<Vec<_>>()
            .join("; "),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// The note the system keeps beside a recycled item.
#[cfg(windows)]
fn bin_record(bin_path: &Path) -> Option<PathBuf> {
    let text = bin_path.to_string_lossy().to_lowercase();
    assert!(text.contains("$recycle.bin"), "{bin_path:?}");
    let name = bin_path.file_name()?.to_string_lossy();
    Some(bin_path.with_file_name(name.replacen("$R", "$I", 1)))
}
#[cfg(target_os = "linux")]
fn bin_record(bin_path: &Path) -> Option<PathBuf> {
    let text = bin_path.to_string_lossy();
    assert!(text.contains("Trash"), "{bin_path:?}");
    crate::core::platform::linux::record_of(bin_path)
}
#[cfg(target_os = "macos")]
fn bin_record(bin_path: &Path) -> Option<PathBuf> {
    let text = bin_path.to_string_lossy();
    assert!(text.contains(".Trash"), "{bin_path:?}");
    None
}

#[test]
fn recycles_a_folder_and_undoes_it() {
    let (fx, p) = (Fixture::new(), native());
    fx.file("app/node_modules/a/index.js", 9000);
    fx.file("app/node_modules/b/index.js", 12);
    fx.file("app/src/main.js", 50);
    let t = survey(&*p, fx.root());
    let id = find(&t, "app/node_modules");
    let Removed::Recycled { bin_path, .. } = go(&*p, &t, id, Method::RecycleBin) else {
        panic!()
    };
    assert!(!fx.at("app/node_modules").exists());
    assert!(fx.at("app/src/main.js").exists());
    let info = bin_record(&bin_path);
    if let Some(i) = &info {
        assert!(i.exists(), "the bin must know where it came from");
    }

    undo(
        &*p,
        &bin_path,
        &fx.at("app/node_modules"),
        t.get(id).unwrap().file_id,
    )
    .unwrap();
    assert_eq!(
        std::fs::read(fx.at("app/node_modules/a/index.js"))
            .unwrap()
            .len(),
        9000
    );
    if let Some(i) = info {
        assert!(!i.exists(), "the bin must not keep a ghost entry");
    }
    assert!(undo(&*p, &bin_path, &fx.at("app/node_modules"), 0).is_err());
}

#[test]
fn undo_never_overwrites_and_never_restores_a_stranger() {
    let (fx, p) = (Fixture::new(), native());
    fx.file("a.bin", 100);
    let t = survey(&*p, fx.root());
    let id = find(&t, "a.bin");
    let fid = t.get(id).unwrap().file_id;
    let Removed::Recycled { bin_path, .. } = go(&*p, &t, id, Method::RecycleBin) else {
        panic!()
    };
    std::fs::write(fx.at("a.bin"), b"new work").unwrap();
    assert!(
        undo(&*p, &bin_path, &fx.at("a.bin"), fid)
            .unwrap_err()
            .contains("same name")
    );
    assert_eq!(std::fs::read(fx.at("a.bin")).unwrap(), b"new work");
    std::fs::remove_file(fx.at("a.bin")).unwrap();
    assert!(
        undo(&*p, &bin_path, &fx.at("a.bin"), fid ^ 1)
            .unwrap_err()
            .contains("different item")
    );
    undo(&*p, &bin_path, &fx.at("a.bin"), fid).unwrap();
}

#[test]
fn junctions_are_not_followed_by_survey_or_removal() {
    let (fx, p) = (Fixture::new(), native());
    fx.file("precious/keep.txt", 5000);
    fx.file("junk/inside.txt", 10);
    fx.junction("junk/link", &fx.at("precious"));
    let t = survey(&*p, &fx.at("junk"));
    let link = find(&t, "link");
    assert!(t.get(link).unwrap().has(flags::LINK));
    assert_eq!(t.child_ids(link).len(), 0);
    assert_eq!(t.get(ROOT).unwrap().size, 10);

    // The link itself is refused.
    let t = survey(&*p, fx.root());
    assert!(why(&go(&*p, &t, find(&t, "junk/link"), Method::RecycleBin)).contains("link"));
    // Permanent removal of the folder drops the link, never its target.
    let r = go(&*p, &t, find(&t, "junk"), Method::Permanent);
    assert!(matches!(r, Removed::Deleted { .. }), "{r:?}");
    assert!(!fx.at("junk").exists());
    assert_eq!(
        std::fs::read(fx.at("precious/keep.txt")).unwrap().len(),
        5000
    );
}

#[test]
fn recycling_a_folder_with_a_junction_keeps_the_target() {
    let (fx, p) = (Fixture::new(), native());
    fx.file("precious/keep.txt", 5000);
    fx.file("junk/inside.txt", 10);
    fx.junction("junk/link", &fx.at("precious"));
    let t = survey(&*p, fx.root());
    let id = find(&t, "junk");
    let Removed::Recycled { bin_path, .. } = go(&*p, &t, id, Method::RecycleBin) else {
        panic!()
    };
    assert!(fx.at("precious/keep.txt").exists());
    undo(&*p, &bin_path, &fx.at("junk"), t.get(id).unwrap().file_id).unwrap();
}

#[test]
fn a_parent_swapped_for_a_junction_is_caught() {
    let (fx, p) = (Fixture::new(), native());
    fx.file("work/cache/x.bin", 100);
    fx.file("other/cache/x.bin", 100);
    let t = survey(&*p, fx.root());
    std::fs::rename(fx.at("work"), fx.at("moved")).unwrap();
    fx.junction("work", &fx.at("other"));
    for m in [Method::RecycleBin, Method::Permanent] {
        assert!(why(&go(&*p, &t, find(&t, "work/cache"), m)).contains("somewhere else"));
    }
    assert!(fx.at("other/cache/x.bin").exists() && fx.at("moved/cache/x.bin").exists());
}

#[test]
fn a_folder_swapped_for_a_junction_is_caught() {
    let (fx, p) = (Fixture::new(), native());
    fx.file("work/cache/x.bin", 100);
    fx.file("other/x.bin", 100);
    let t = survey(&*p, fx.root());
    std::fs::rename(fx.at("work/cache"), fx.at("moved")).unwrap();
    fx.junction("work/cache", &fx.at("other"));
    assert!(why(&go(&*p, &t, find(&t, "work"), Method::Permanent)).contains("different kind"));
    assert!(
        why(&go(&*p, &t, find(&t, "work/cache"), Method::Permanent)).contains("different kind")
    );
    assert!(fx.at("other/x.bin").exists());
}

#[test]
fn anything_that_changed_since_the_survey_stays() {
    type Change = fn(&Fixture);
    let cases: [(&str, Change); 6] = [
        ("added", |f| {
            f.file("d/new.txt", 3);
        }),
        ("size changed", |f| {
            std::fs::write(f.at("d/a.txt"), b"longer than before").unwrap()
        }),
        ("changed after", |f| {
            let h = std::fs::File::options()
                .write(true)
                .open(f.at("d/a.txt"))
                .unwrap();
            h.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(9))
                .unwrap();
        }),
        ("replaced", |f| {
            let old = std::fs::metadata(f.at("d/a.txt"))
                .unwrap()
                .modified()
                .unwrap();
            let bytes = std::fs::read(f.at("d/a.txt")).unwrap();
            std::fs::write(f.at("d/tmp"), bytes).unwrap();
            std::fs::File::options()
                .write(true)
                .open(f.at("d/tmp"))
                .unwrap()
                .set_modified(old)
                .unwrap();
            std::fs::remove_file(f.at("d/a.txt")).unwrap();
            std::fs::rename(f.at("d/tmp"), f.at("d/a.txt")).unwrap();
        }),
        ("no longer there", |f| {
            std::fs::remove_file(f.at("d/sub/b.txt")).unwrap()
        }),
        ("added", |f| {
            f.file("d/sub/deep/new.txt", 3);
        }),
    ];
    let p = native();
    for (expect, change) in cases {
        for m in [Method::RecycleBin, Method::Permanent] {
            let fx = Fixture::new();
            fx.file("d/a.txt", 10);
            fx.file("d/sub/b.txt", 20);
            let t = survey(&*p, fx.root());
            change(&fx);
            let got = why(&go(&*p, &t, find(&t, "d"), m));
            assert!(got.contains(expect), "wanted {expect:?}, got {got:?}");
            assert!(fx.at("d").exists());
        }
    }
}

#[test]
fn hard_links_count_once_and_free_space_only_with_the_last_name() {
    let (fx, p) = (Fixture::new(), native());
    let a = fx.file("store/big.bin", 200_000);
    fx.dir("app");
    std::fs::hard_link(&a, fx.at("app/big.bin")).unwrap();
    let t = survey(&*p, fx.root());
    let root = t.get(ROOT).unwrap();
    assert!((200_000..300_000).contains(&root.alloc), "{}", root.alloc);
    assert_eq!(root.files, 2);
    let policy = Policy::new(&*p, &[]);
    let no = AtomicBool::new(false);
    let one = inspect(&*p, &policy, &t, find(&t, "app"), &no);
    assert_eq!(
        (one.ok(), one.freed(), one.shared_elsewhere()),
        (true, 0, 1)
    );
    let mut both = one;
    both.merge(inspect(&*p, &policy, &t, find(&t, "store"), &no));
    assert!(both.freed() >= 200_000);

    // A link outside the surveyed folder still counts.
    let t = survey(&*p, &fx.at("app"));
    let c = inspect(&*p, &policy, &t, find(&t, "big.bin"), &no);
    assert_eq!((c.ok(), c.freed()), (true, 0));
    let r = go(&*p, &t, find(&t, "big.bin"), Method::Permanent);
    assert!(matches!(r, Removed::Deleted { freed: 0 }), "{r:?}");
    assert_eq!(std::fs::read(a).unwrap().len(), 200_000);
}

#[cfg(windows)]
#[test]
fn a_file_in_use_stays_and_is_reported() {
    use std::os::windows::fs::OpenOptionsExt;
    let (fx, p) = (Fixture::new(), native());
    fx.file("d/open.db", 10);
    fx.file("d/other.txt", 10);
    let t = survey(&*p, fx.root());
    let lock = std::fs::File::options()
        .read(true)
        .share_mode(0)
        .open(fx.at("d/open.db"))
        .unwrap();
    let r = go(&*p, &t, find(&t, "d"), Method::RecycleBin);
    assert!(matches!(r, Removed::Kept { .. }), "{r:?}");
    assert!(
        fx.at("d/open.db").exists() && fx.at("d/other.txt").exists(),
        "nothing may move"
    );
    let r = go(&*p, &t, find(&t, "d/open.db"), Method::Permanent);
    assert!(why(&r).contains("another program"));
    drop(lock);
    assert!(fx.at("d/open.db").exists());
}

#[cfg(windows)]
#[test]
fn read_only_and_long_and_odd_names_can_be_deleted() {
    let (fx, p) = (Fixture::new(), native());
    let ro = fx.file("d/ro.txt", 10);
    let mut perm = std::fs::metadata(&ro).unwrap().permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(&ro, perm).unwrap();
    let deep = format!(
        "d/{}/{}/{}/ünï — 文件.txt",
        "x".repeat(100),
        "y".repeat(100),
        "z".repeat(100)
    );
    let full = PathBuf::from(format!(
        r"\\?\{}",
        fx.at(&deep.replace('/', "\\")).display()
    ));
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(&full, b"deep").unwrap();
    let dotted = PathBuf::from(format!(r"\\?\{}\d\trailing.", fx.root().display()));
    std::fs::write(&dotted, b"dot").unwrap();
    let t = survey(&*p, fx.root());
    assert_eq!(t.get(ROOT).unwrap().files, 3);
    let r = go(&*p, &t, find(&t, "d"), Method::Permanent);
    assert!(matches!(r, Removed::Deleted { .. }), "{r:?}");
    assert!(!fx.at("d").exists());
}

#[test]
fn stops_when_cancelled() {
    let (fx, p) = (Fixture::new(), native());
    fx.file("d/a.txt", 10);
    let t = survey(&*p, fx.root());
    let r = remove(
        &*p,
        &Policy::new(&*p, &[]),
        &t,
        find(&t, "d"),
        Method::Permanent,
        &AtomicBool::new(true),
    );
    assert!(why(&r).contains("stopped"));
    assert!(fx.at("d/a.txt").exists());
}

/// Real sync placeholders, made with the Windows Cloud Files API inside the
/// fixture. No provider is connected, so any attempt to read them would fail
/// and any hydration would show up in the attributes.
#[cfg(windows)]
mod cloud {
    use super::*;
    use crate::core::platform::win::wide;
    use windows::Win32::Storage::CloudFilters::*;
    use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_BASIC_INFO};
    use windows::core::{GUID, PCWSTR, w};

    struct SyncRoot(Vec<u16>);
    impl SyncRoot {
        fn new(path: &Path) -> Self {
            let path16 = wide(path);
            let reg = CF_SYNC_REGISTRATION {
                StructSize: size_of::<CF_SYNC_REGISTRATION>() as u32,
                ProviderName: w!("RoomierTest"),
                ProviderVersion: w!("1"),
                ProviderId: GUID::from_u128(0x6f1d_2f0a_1111_4222_8333_0123_4567_89ab),
                ..Default::default()
            };
            let mut pol = CF_SYNC_POLICIES {
                StructSize: size_of::<CF_SYNC_POLICIES>() as u32,
                ..Default::default()
            };
            pol.Hydration.Primary = CF_HYDRATION_POLICY_FULL;
            pol.Population.Primary = CF_POPULATION_POLICY_ALWAYS_FULL;
            unsafe {
                CfRegisterSyncRoot(PCWSTR(path16.as_ptr()), &reg, &pol, CF_REGISTER_FLAG_NONE)
            }
            .unwrap();
            Self(path16)
        }
        fn placeholder(&self, name: &str, size: i64) {
            let name16: Vec<u16> = name.encode_utf16().chain([0]).collect();
            let id = *b"id";
            let mut info = [CF_PLACEHOLDER_CREATE_INFO {
                RelativeFileName: PCWSTR(name16.as_ptr()),
                FsMetadata: CF_FS_METADATA {
                    BasicInfo: FILE_BASIC_INFO {
                        FileAttributes: FILE_ATTRIBUTE_NORMAL.0,
                        ..Default::default()
                    },
                    FileSize: size,
                },
                FileIdentity: id.as_ptr().cast(),
                FileIdentityLength: 2,
                Flags: CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC,
                ..Default::default()
            }];
            unsafe {
                CfCreatePlaceholders(
                    PCWSTR(self.0.as_ptr()),
                    &mut info,
                    CF_CREATE_FLAG_NONE,
                    None,
                )
            }
            .unwrap();
            info[0].Result.ok().unwrap();
        }
    }
    impl Drop for SyncRoot {
        fn drop(&mut self) {
            let _ = unsafe { CfUnregisterSyncRoot(PCWSTR(self.0.as_ptr())) };
        }
    }

    #[test]
    fn placeholders_are_counted_as_online_and_never_fetched_or_removed() {
        let (fx, p) = (Fixture::new(), native());
        fx.file("cloud/local.txt", 4000);
        let sync = SyncRoot::new(&fx.at("cloud"));
        sync.placeholder("movie.mp4", 50_000_000);

        let t = survey(&*p, fx.root());
        let id = find(&t, "cloud/movie.mp4");
        let n = t.get(id).unwrap();
        assert!(
            n.has(flags::ONLINE_ONLY) && n.has(flags::CLOUD),
            "{:b}",
            n.flags
        );
        assert_eq!((n.size, n.alloc), (50_000_000, 0));
        assert!(p.open_local(&fx.at("cloud/movie.mp4")).is_err());

        for m in [Method::RecycleBin, Method::Permanent] {
            assert!(why(&go(&*p, &t, id, m)).contains("online"));
            assert!(why(&go(&*p, &t, find(&t, "cloud"), m)).contains("online"));
        }
        let after = p.facts(&fx.at("cloud/movie.mp4")).unwrap();
        assert!(
            after.flags & flags::ONLINE_ONLY != 0,
            "must still be online only"
        );
        drop(sync);
    }
}

/// Wraps the real platform to interfere at the worst moment.
struct Meddler {
    real: Arc<dyn Platform>,
    before_recycle: Box<dyn Fn() + Send + Sync>,
    bin: Option<BinState>,
}
impl Platform for Meddler {
    fn resolve(&self, p: &Path) -> io::Result<PathBuf> {
        self.real.resolve(p)
    }
    fn actual_location(&self, p: &Path) -> io::Result<PathBuf> {
        self.real.actual_location(p)
    }
    fn list(&self, p: &Path, b: &mut Vec<u64>, e: &mut dyn FnMut(Listed)) -> io::Result<()> {
        self.real.list(p, b, e)
    }
    fn facts(&self, p: &Path) -> io::Result<Facts> {
        self.real.facts(p)
    }
    fn open_local(&self, p: &Path) -> io::Result<std::fs::File> {
        self.real.open_local(p)
    }
    fn volumes(&self) -> Vec<Volume> {
        self.real.volumes()
    }
    fn bin_state(&self, p: &Path) -> BinState {
        self.bin.unwrap_or_else(|| self.real.bin_state(p))
    }
    fn protected(&self) -> Vec<crate::core::platform::Protected> {
        self.real.protected()
    }
    fn downloads(&self) -> Option<PathBuf> {
        self.real.downloads()
    }
    fn can_look_in_bin(&self, p: &Path) -> bool {
        self.real.can_look_in_bin(p)
    }
    fn recycle(&self, p: &Path) -> io::Result<PathBuf> {
        (self.before_recycle)();
        self.real.recycle(p)
    }
    fn restore(&self, a: &Path, b: &Path) -> io::Result<()> {
        self.real.restore(a, b)
    }
    fn delete_exact(&self, p: &Path, c: &dyn Fn(&Facts) -> bool) -> io::Result<()> {
        self.real.delete_exact(p, c)
    }
}

#[test]
fn a_file_saved_in_the_last_instant_is_put_back() {
    let fx = Fixture::new();
    fx.file("d/a.txt", 10);
    let t = survey(&*native(), fx.root());
    let late = fx.at("d/just-saved.txt");
    let p = Meddler {
        real: native(),
        before_recycle: Box::new(move || std::fs::write(&late, b"important").unwrap()),
        bin: None,
    };
    let r = go(&p, &t, find(&t, "d"), Method::RecycleBin);
    assert!(why(&r).contains("put back"), "{r:?}");
    assert_eq!(
        std::fs::read(fx.at("d/just-saved.txt")).unwrap(),
        b"important"
    );
}

#[test]
fn refuses_when_the_bin_cannot_keep_it() {
    let fx = Fixture::new();
    fx.file("d/a.bin", 5000);
    let t = survey(&*native(), fx.root());
    for (bin, expect) in [
        (BinState::Off, "this drive has no"),
        (
            BinState::On {
                capacity: 4096,
                used: 0,
            },
            "larger",
        ),
    ] {
        let p = Meddler {
            real: native(),
            before_recycle: Box::new(|| panic!("must not get this far")),
            bin: Some(bin),
        };
        assert!(why(&go(&p, &t, find(&t, "d"), Method::RecycleBin)).contains(expect));
    }
    assert!(fx.at("d/a.bin").exists());
}

#[test]
fn unreadable_folders_are_never_removed() {
    let (fx, p) = (Fixture::new(), native());
    fx.file("d/secret/a.txt", 10);
    let mut t = survey(&*p, fx.root());
    let id = find(&t, "d/secret");
    t.nodes[id as usize].flags |= flags::DENIED;
    assert!(why(&go(&*p, &t, find(&t, "d"), Method::RecycleBin)).contains("could not look inside"));
}

#[test]
fn the_real_bin_reports_its_state() {
    let fx = Fixture::new();
    match native().bin_state(fx.root()) {
        BinState::On { capacity, .. } => assert!(capacity > 0),
        BinState::Off => panic!("tests need a bin on this drive"),
    }
}

/// Cases that only Linux and macOS have.
#[cfg(unix)]
mod unix {
    use super::*;
    use crate::core::platform::unix::move_new;
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn odd_names_and_read_only_files_go_and_come_back() {
        let (fx, p) = (Fixture::new(), native());
        fx.dir("d");
        // macOS accepts only names that are valid text.
        let raw: &[u8] = if cfg!(target_os = "linux") {
            b"d/bad-\xFF\nname."
        } else {
            b"d/odd\nname."
        };
        let odd = fx.root().join(OsStr::from_bytes(raw));
        std::fs::write(&odd, b"odd").unwrap();
        let ro = fx.file("d/back\\slash % 1.txt", 10);
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o400)).unwrap();
        let t = survey(&*p, fx.root());
        let id = find(&t, "d");
        let Removed::Recycled { bin_path, .. } = go(&*p, &t, id, Method::RecycleBin) else {
            panic!()
        };
        undo(&*p, &bin_path, &fx.at("d"), t.get(id).unwrap().file_id).unwrap();
        assert!(odd.exists() && ro.exists());
        let r = go(&*p, &t, id, Method::Permanent);
        assert!(matches!(r, Removed::Deleted { .. }), "{r:?}");
        assert!(!fx.at("d").exists());
    }

    #[test]
    fn names_that_differ_in_case_are_different() {
        let (fx, p) = (Fixture::new(), native());
        fx.file("a/keep.txt", 10);
        if fx.at("A").exists() {
            return; // This drive ignores case.
        }
        fx.file("A/go.txt", 10);
        let t = survey(&*p, fx.root());
        let id = t.children(ROOT).find(|(i, _)| t.name(*i) == "A").unwrap().0;
        let r = go(&*p, &t, id, Method::Permanent);
        assert!(matches!(r, Removed::Deleted { .. }), "{r:?}");
        assert!(fx.at("a/keep.txt").exists() && !fx.at("A").exists());
    }

    #[test]
    fn moving_never_overwrites() {
        let fx = Fixture::new();
        let (a, b) = (fx.file("a", 10), fx.file("b", 20));
        assert!(move_new(&a, &b).is_err());
        assert_eq!(std::fs::read(&b).unwrap().len(), 20);
        assert!(a.exists());
    }

    /// Something saves the file again between the check and the removal.
    #[test]
    fn a_file_replaced_at_the_last_moment_survives() {
        let (fx, p) = (Fixture::new(), native());
        let a = fx.file("a.txt", 10);
        let facts = p.facts(&a).unwrap();
        let calls = std::cell::Cell::new(0);
        let r = p.delete_exact(&a, &|f| {
            calls.set(calls.get() + 1);
            if calls.get() == 1 {
                std::fs::write(fx.at("new"), b"important").unwrap();
                std::fs::rename(fx.at("new"), &a).unwrap();
                return true;
            }
            f.file_id == facts.file_id
        });
        assert!(r.is_err());
        assert_eq!(std::fs::read(&a).unwrap(), b"important");
        assert_eq!(std::fs::read_dir(fx.root()).unwrap().count(), 1);
    }

    #[test]
    fn a_folder_with_a_mounted_drive_inside_stays() {
        let (fx, p) = (Fixture::new(), native());
        fx.file("d/disk/film.mkv", 10);
        fx.file("d/a.txt", 10);
        let mut t = survey(&*p, fx.root());
        let id = find(&t, "d/disk");
        t.nodes[id as usize].flags |= flags::LINK | flags::MOUNT;
        assert!(why(&go(&*p, &t, id, Method::RecycleBin)).contains("mounted"));
        for m in [Method::RecycleBin, Method::Permanent] {
            assert!(!why(&go(&*p, &t, find(&t, "d"), m)).is_empty());
        }
        assert!(fx.at("d/disk/film.mkv").exists() && fx.at("d/a.txt").exists());
    }

    /// The top of the drive has other drives mounted right below it.
    #[test]
    fn other_drives_are_seen_but_never_entered() {
        let p = native();
        let mut found = Vec::new();
        p.list(Path::new("/"), &mut Vec::new(), &mut |e| found.push(e))
            .unwrap();
        let dev = found.iter().find(|e| e.name == "dev").unwrap();
        assert!(dev.flags & flags::MOUNT != 0 && dev.flags & flags::LINK != 0);
        assert!(p.facts(Path::new("/dev")).unwrap().flags & flags::MOUNT != 0);
        assert!(p.volumes().iter().any(|v| v.root == Path::new("/")));
    }

    #[test]
    fn a_pipe_is_never_opened() {
        let (fx, p) = (Fixture::new(), native());
        let pipe = fx.at("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        assert!(p.open_local(&pipe).is_err());
        let t = survey(&*p, fx.root());
        assert!(matches!(
            go(&*p, &t, find(&t, "pipe"), Method::RecycleBin),
            Removed::Kept { .. }
        ));
    }
}
