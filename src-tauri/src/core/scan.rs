// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Parallel folder survey. Several threads share one list of folders to visit;
//! each keeps what it finds to itself until the end.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use parking_lot::{Condvar, Mutex, RwLock};

use super::platform::Platform;
use super::tree::{NewEntry, RootInfo, Segment, Tree, assemble, flags};

#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error("The survey was stopped.")]
    Cancelled,
    #[error("Roomier could not open {path}: {source}")]
    Root {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{0} is a file. Choose a folder or a drive.")]
    NotAFolder(PathBuf),
    #[error("Reading the file table works on Windows only.")]
    WindowsOnly,
    #[error("The survey stopped unexpectedly. Try again.")]
    Crashed,
}

/// Running totals, readable while a survey is under way.
#[derive(Default)]
pub struct Live {
    pub files: AtomicU64,
    pub folders: AtomicU64,
    pub bytes: AtomicU64,
    pub denied: AtomicU64,
    pub cancel: AtomicBool,
    /// Folders directly inside the chosen one, with bytes found so far.
    pub top: RwLock<Vec<TopFolder>>,
    pub current: Mutex<PathBuf>,
}

pub struct TopFolder {
    pub name: String,
    pub bytes: AtomicU64,
    pub open: AtomicUsize,
}

pub struct Unreadable {
    pub path: PathBuf,
    pub reason: String,
}

pub struct Scan {
    pub tree: Tree,
    pub unreadable: Vec<Unreadable>,
}

struct Task {
    path: PathBuf,
    dir_no: u32,
    top: u32,
}

struct Queue {
    tasks: Mutex<(Vec<Task>, usize)>,
    wake: Condvar,
}

const KEEP_UNREADABLE: usize = 2000;

pub fn default_threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 8))
}

pub fn scan(
    platform: &dyn Platform,
    chosen: &Path,
    threads: usize,
    live: &Live,
) -> Result<Scan, ScanError> {
    let fail = |source| ScanError::Root {
        path: chosen.to_path_buf(),
        source,
    };
    let root = platform.resolve(chosen).map_err(fail)?;
    let facts = platform.facts(&root).map_err(fail)?;
    if facts.flags & flags::DIR == 0 {
        return Err(ScanError::NotAFolder(root));
    }

    let next_dir = AtomicU32::new(1);
    let queue = Queue {
        // (waiting folders, folders not finished yet)
        tasks: Mutex::new((
            vec![Task {
                path: root.clone(),
                dir_no: 0,
                top: u32::MAX,
            }],
            1,
        )),
        wake: Condvar::new(),
    };
    let unreadable = Mutex::new(Vec::new());
    let root_denied = AtomicBool::new(false);

    let segments = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads.max(1))
            .map(|_| {
                s.spawn(|| worker(platform, live, &queue, &next_dir, &unreadable, &root_denied))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join())
            .collect::<Result<Vec<Segment>, _>>()
    })
    .map_err(|_| ScanError::Crashed)?;

    if live.cancel.load(Relaxed) {
        return Err(ScanError::Cancelled);
    }
    let unreadable: Vec<Unreadable> = unreadable.into_inner();
    if root_denied.load(Relaxed)
        && let Some(u) = unreadable.first()
    {
        return Err(ScanError::Root {
            path: root,
            source: std::io::Error::other(u.reason.clone()),
        });
    }
    let tree = assemble(
        RootInfo {
            path: root,
            volume_serial: facts.volume_serial,
            mtime: facts.mtime,
            file_id: facts.file_id,
            denied: false,
        },
        segments,
        next_dir.load(Relaxed),
    );
    Ok(Scan { tree, unreadable })
}

/// Lowers the count of unfinished folders even if a worker panics, so the
/// others never wait for ever.
struct Finish<'a>(&'a Queue);
impl Drop for Finish<'_> {
    fn drop(&mut self) {
        let mut q = self.0.tasks.lock();
        q.1 = q.1.saturating_sub(1);
        if q.1 == 0 {
            self.0.wake.notify_all();
        }
    }
}

fn worker(
    platform: &dyn Platform,
    live: &Live,
    queue: &Queue,
    next_dir: &AtomicU32,
    unreadable: &Mutex<Vec<Unreadable>>,
    root_denied: &AtomicBool,
) -> Segment {
    let mut seg = Segment::default();
    let mut buf = Vec::new();
    let mut found: Vec<Task> = Vec::new();
    loop {
        let task = {
            let mut q = queue.tasks.lock();
            loop {
                if live.cancel.load(Relaxed) || q.1 == 0 {
                    queue.wake.notify_all();
                    return seg;
                }
                if let Some(t) = q.0.pop() {
                    break t;
                }
                queue.wake.wait_for(&mut q, Duration::from_millis(50));
            }
        };
        let _finish = Finish(queue);
        let is_root = task.dir_no == 0;
        let (mut files, mut bytes) = (0u64, 0u64);
        let mut tops = Vec::new();
        let result = platform.list(&task.path, &mut buf, &mut |e| {
            let is_dir = e.flags & flags::DIR != 0;
            // Links are recorded but never entered. Folders whose listing is
            // online only are not opened, as that would fetch it.
            let enter = is_dir && e.flags & (flags::LINK | flags::ONLINE_ONLY) == 0;
            let dir_no = if enter {
                next_dir.fetch_add(1, Relaxed)
            } else {
                u32::MAX
            };
            let is_link = e.flags & flags::LINK != 0;
            let (size, alloc) = if is_dir || is_link {
                (0, 0)
            } else if e.flags & flags::ONLINE_ONLY != 0 {
                (e.size, 0)
            } else {
                (e.size, e.alloc)
            };
            if !is_dir && !is_link {
                files += 1;
                bytes += alloc;
            }
            seg.push(NewEntry {
                parent_dir: task.dir_no,
                dir_no,
                name: &e.name,
                flags: e.flags,
                size,
                alloc,
                mtime: e.mtime,
                file_id: e.file_id,
            });
            if enter {
                let top = if is_root {
                    tops.push(TopFolder {
                        name: e.name.to_string_lossy().into_owned(),
                        bytes: AtomicU64::new(0),
                        open: AtomicUsize::new(1),
                    });
                    tops.len() as u32 - 1
                } else {
                    task.top
                };
                found.push(Task {
                    path: task.path.join(&e.name),
                    dir_no,
                    top,
                });
            }
        });
        if is_root {
            *live.top.write() = tops;
        }
        if let Err(e) = result {
            live.denied.fetch_add(1, Relaxed);
            if is_root {
                root_denied.store(true, Relaxed);
            }
            let mut list = unreadable.lock();
            if list.len() < KEEP_UNREADABLE {
                list.push(Unreadable {
                    path: task.path.clone(),
                    reason: plain_reason(&e),
                });
            }
        }
        live.files.fetch_add(files, Relaxed);
        live.bytes.fetch_add(bytes, Relaxed);
        live.folders.fetch_add(1, Relaxed);
        if let Some(top) = live.top.read().get(task.top as usize) {
            top.bytes.fetch_add(bytes, Relaxed);
            top.open.fetch_add(found.len(), Relaxed);
            top.open.fetch_sub(1, Relaxed);
        }
        if let Some(mut cur) = live.current.try_lock() {
            cur.clone_from(&task.path);
        }
        if !found.is_empty() {
            let mut q = queue.tasks.lock();
            q.1 += found.len();
            q.0.append(&mut found);
            drop(q);
            queue.wake.notify_all();
        }
    }
}

/// Common errors in plain words.
#[cfg(unix)]
pub fn plain_reason(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        _ if e.raw_os_error().is_none() => e.to_string(),
        NotFound => "it is no longer there".into(),
        PermissionDenied => "your account is not allowed to do that".into(),
        ResourceBusy => "it is in use".into(),
        AlreadyExists => "something with that name already exists there".into(),
        DirectoryNotEmpty => "the folder is not empty".into(),
        ReadOnlyFilesystem => "the drive can only be read".into(),
        CrossesDevices => "the Trash is on another drive".into(),
        _ => e.to_string(),
    }
}

/// Common errors in plain words.
#[cfg(windows)]
pub fn plain_reason(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(2 | 3) => "it is no longer there".into(),
        Some(5) => "Windows does not allow your account to open it".into(),
        Some(32 | 33) => "another program is using it".into(),
        Some(80 | 183) => "something with that name already exists there".into(),
        Some(145) => "the folder is not empty".into(),
        Some(362 | 389 | 390 | 395) => "the sync provider is not running".into(),
        _ => e.to_string(),
    }
}
