// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Windows implementation.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Arc;

use parking_lot::Mutex;

use windows::Wdk::Storage::FileSystem::RtlSetProcessPlaceholderCompatibilityMode;
use windows::Win32::Foundation::{E_ABORT, HANDLE, S_OK};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::core::{GUID, HRESULT, PCWSTR, Ref, implement};

use super::*;
use crate::core::tree::flags;

const FILE_READ_DATA_: u32 = 0x1;
const FILE_READ_ATTRIBUTES_: u32 = 0x80;
const DELETE_: u32 = 0x0001_0000;
const SYNCHRONIZE_: u32 = 0x0010_0000;
const ATTR_RECALL_ON_OPEN: u32 = 0x0004_0000;
const ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
const ATTR_OFFLINE: u32 = 0x1000;
const ATTR_REPARSE: u32 = 0x400;
const ATTR_DIRECTORY: u32 = 0x10;
const ATTR_HIDDEN: u32 = 0x2;
const ATTR_SYSTEM: u32 = 0x4;
const TAG_NAME_SURROGATE: u32 = 0x2000_0000;
const TAG_CLOUD: u32 = 0x9000_001A;
const TAG_CLOUD_MASK: u32 = 0xFFFF_0FFF;
const NO_RECALL: u32 = 0x0010_0000;

pub struct WindowsPlatform;

impl WindowsPlatform {
    pub fn new() -> Self {
        // Without this Windows hides from ordinary programs that a file is a
        // sync placeholder, and we could not tell what is online only.
        const PHCM_EXPOSE_PLACEHOLDERS: i8 = 2;
        unsafe { RtlSetProcessPlaceholderCompatibilityMode(PHCM_EXPOSE_PLACEHOLDERS) };
        Self
    }
}

impl Default for WindowsPlatform {
    fn default() -> Self {
        Self::new()
    }
}

/// Null-terminated UTF-16 in `\\?\` form, so long paths and odd names work and
/// Windows does no rewriting of dots or spaces.
pub fn verbatim(path: &Path) -> Vec<u16> {
    let mut raw: Vec<u16> = path.as_os_str().encode_wide().collect();
    if !raw.starts_with(&[0x5C, 0x5C, 0x3F]) {
        // The \\?\ form does not accept forward slashes.
        raw.iter_mut()
            .filter(|c| **c == 0x2F)
            .for_each(|c| *c = 0x5C);
    }
    let starts =
        |s: &str| raw.len() >= s.len() && s.encode_utf16().eq(raw[..s.len()].iter().copied());
    let mut out: Vec<u16> = Vec::with_capacity(raw.len() + 8);
    if starts(r"\\?\") || starts(r"\\.\") {
        out.extend(&raw);
    } else if starts(r"\\") {
        out.extend(r"\\?\UNC\".encode_utf16());
        out.extend(&raw[2..]);
    } else {
        out.extend(r"\\?\".encode_utf16());
        out.extend(&raw);
    }
    out.push(0);
    out
}

pub fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn unverbatim(wide: &[u16]) -> PathBuf {
    let s = OsString::from_wide(wide);
    let text = s.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if text.starts_with(r"\\?\") {
        PathBuf::from(OsString::from_wide(&wide[4..]))
    } else {
        PathBuf::from(s)
    }
}

fn to_io(e: windows::core::Error) -> io::Error {
    let code = e.code().0 as u32;
    if code & 0xFFFF_0000 == 0x8007_0000 {
        io::Error::from_raw_os_error((code & 0xFFFF) as i32)
    } else {
        io::Error::other(e.message())
    }
}

struct Handle(OwnedHandle);

impl Handle {
    fn raw(&self) -> HANDLE {
        use std::os::windows::io::AsRawHandle;
        HANDLE(self.0.as_raw_handle())
    }
}

fn open(path: &Path, access: u32, flags_: u32) -> io::Result<Handle> {
    let name = verbatim(path);
    let h = unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAGS_AND_ATTRIBUTES(flags_),
            None,
        )
    }
    .map_err(to_io)?;
    Ok(Handle(unsafe { OwnedHandle::from_raw_handle(h.0) }))
}

fn open_in_place(path: &Path, access: u32) -> io::Result<Handle> {
    open(path, access, FILE_FLAG_OPEN_REPARSE_POINT.0 | NO_RECALL)
}

/// Translate attributes and reparse tag to survey flags.
pub fn classify(attrs: u32, tag: u32) -> u16 {
    let mut f = 0;
    let reparse = attrs & ATTR_REPARSE != 0;
    let cloud = reparse && tag & TAG_CLOUD_MASK == TAG_CLOUD;
    let recall = attrs & (ATTR_RECALL_ON_OPEN | ATTR_RECALL_ON_DATA_ACCESS | ATTR_OFFLINE) != 0;
    if attrs & ATTR_DIRECTORY != 0 {
        f |= flags::DIR;
        // A folder with a tag we do not know may lead anywhere: treat as link.
        if reparse && !cloud {
            f |= flags::LINK;
        }
    } else if reparse && tag & TAG_NAME_SURROGATE != 0 {
        f |= flags::LINK;
    }
    if cloud {
        f |= flags::CLOUD;
    }
    if recall {
        f |= flags::ONLINE_ONLY | flags::CLOUD;
    }
    if attrs & ATTR_HIDDEN != 0 {
        f |= flags::HIDDEN;
    }
    if attrs & ATTR_SYSTEM != 0 {
        f |= flags::SYSTEM;
    }
    f
}

fn facts_of(h: &Handle) -> io::Result<Facts> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(h.raw(), &mut info) }.map_err(to_io)?;
    let mut tag = 0;
    if info.dwFileAttributes & ATTR_REPARSE != 0 {
        let mut t = FILE_ATTRIBUTE_TAG_INFO::default();
        unsafe {
            GetFileInformationByHandleEx(
                h.raw(),
                FileAttributeTagInfo,
                (&raw mut t).cast(),
                size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
            )
        }
        .map_err(to_io)?;
        tag = t.ReparseTag;
    }
    let join = |hi: u32, lo: u32| (u64::from(hi) << 32) | u64::from(lo);
    Ok(Facts {
        flags: classify(info.dwFileAttributes, tag),
        size: join(info.nFileSizeHigh, info.nFileSizeLow),
        mtime: join(
            info.ftLastWriteTime.dwHighDateTime,
            info.ftLastWriteTime.dwLowDateTime,
        ) as i64,
        file_id: join(info.nFileIndexHigh, info.nFileIndexLow),
        volume_serial: info.dwVolumeSerialNumber,
        links: info.nNumberOfLinks,
    })
}

fn final_path(h: &Handle) -> io::Result<PathBuf> {
    let mut buf = vec![0u16; 1024];
    loop {
        let n = unsafe {
            GetFinalPathNameByHandleW(h.raw(), &mut buf, GETFINALPATHNAMEBYHANDLE_FLAGS(0))
        } as usize;
        if n == 0 {
            return Err(io::Error::last_os_error());
        }
        if n < buf.len() {
            return Ok(unverbatim(&buf[..n]));
        }
        buf.resize(n + 1, 0);
    }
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

const LIST_BYTES: usize = 256 * 1024;

impl Platform for WindowsPlatform {
    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        final_path(&open(path, FILE_READ_ATTRIBUTES_, 0)?)
    }

    fn actual_location(&self, path: &Path) -> io::Result<PathBuf> {
        final_path(&open_in_place(path, FILE_READ_ATTRIBUTES_)?)
    }

    fn list(
        &self,
        path: &Path,
        buf: &mut Vec<u64>,
        each: &mut dyn FnMut(Listed),
    ) -> io::Result<()> {
        let h = open_in_place(path, FILE_READ_DATA_ | SYNCHRONIZE_)?;
        buf.resize(LIST_BYTES / 8, 0);
        // (class for the first call, class for the rest, offset of the name)
        let with_id = (FileIdBothDirectoryRestartInfo, FileIdBothDirectoryInfo, 104);
        let plain = (FileFullDirectoryRestartInfo, FileFullDirectoryInfo, 68);
        let mut mode = with_id;
        let mut first = true;
        loop {
            let class = if first { mode.0 } else { mode.1 };
            let got = unsafe {
                GetFileInformationByHandleEx(
                    h.raw(),
                    class,
                    buf.as_mut_ptr().cast(),
                    LIST_BYTES as u32,
                )
            }
            .map_err(to_io);
            if let Err(e) = got {
                match e.raw_os_error() {
                    // No more files; an empty root reports "file not found".
                    Some(18) => return Ok(()),
                    Some(2) if first => return Ok(()),
                    // Not supported here: this file system has no file ids.
                    Some(1 | 50 | 87 | 124) if first && mode.2 == with_id.2 => {
                        mode = plain;
                        continue;
                    }
                    _ => return Err(e),
                }
            }
            first = false;
            // SAFETY: the buffer is initialised and outlives the slice.
            let bytes: &[u8] =
                unsafe { std::slice::from_raw_parts(buf.as_ptr().cast(), LIST_BYTES) };
            let mut at = 0usize;
            loop {
                let rec = bytes.get(at..).unwrap_or_default();
                let name_len = u32_at(rec, 60) as usize;
                let name_bytes = rec.get(mode.2..mode.2 + name_len).unwrap_or_default();
                let name16: Vec<u16> = name_bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                let dot = name16 == [46] || name16 == [46, 46];
                if !dot && !name16.is_empty() {
                    each(Listed {
                        name: OsString::from_wide(&name16),
                        // The "EaSize" field carries the tag for reparse points.
                        flags: classify(u32_at(rec, 56), u32_at(rec, 64)),
                        size: u64_at(rec, 40),
                        alloc: u64_at(rec, 48),
                        mtime: u64_at(rec, 24) as i64,
                        file_id: if mode.2 == with_id.2 {
                            u64_at(rec, 96)
                        } else {
                            0
                        },
                    });
                }
                match u32_at(rec, 0) as usize {
                    0 => break,
                    next => at += next,
                }
            }
        }
    }

    fn facts(&self, path: &Path) -> io::Result<Facts> {
        facts_of(&open_in_place(path, FILE_READ_ATTRIBUTES_)?)
    }

    fn open_local(&self, path: &Path) -> io::Result<std::fs::File> {
        let h = open(
            path,
            FILE_READ_DATA_ | FILE_READ_ATTRIBUTES_ | SYNCHRONIZE_,
            FILE_FLAG_OPEN_REPARSE_POINT.0 | NO_RECALL | FILE_FLAG_SEQUENTIAL_SCAN.0,
        )?;
        let facts = facts_of(&h)?;
        if facts.flags & (flags::ONLINE_ONLY | flags::LINK | flags::DIR) != 0 {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the content is not stored on this PC",
            ));
        }
        Ok(std::fs::File::from(h.0))
    }

    fn volumes(&self) -> Vec<Volume> {
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .filter_map(|i| {
                let root = PathBuf::from(format!("{}:\\", (b'A' + i) as char));
                let w = wide(&root);
                let kind = match unsafe { GetDriveTypeW(PCWSTR(w.as_ptr())) } {
                    3 => VolumeKind::Fixed,
                    2 => VolumeKind::Removable,
                    4 => VolumeKind::Network,
                    5 => VolumeKind::Optical,
                    _ => VolumeKind::Other,
                };
                let (mut total, mut free) = (0, 0);
                unsafe {
                    GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), None, Some(&mut total), Some(&mut free))
                }
                .ok()?;
                let (mut label, mut fs) = ([0u16; 261], [0u16; 64]);
                unsafe {
                    GetVolumeInformationW(
                        PCWSTR(w.as_ptr()),
                        Some(&mut label),
                        None,
                        None,
                        None,
                        Some(&mut fs),
                    )
                }
                .ok()?;
                Some(Volume {
                    root,
                    label: until_nul(&label),
                    file_system: until_nul(&fs),
                    total,
                    free,
                    kind,
                })
            })
            .collect()
    }

    fn bin_state(&self, path: &Path) -> BinState {
        let Some(Component::Prefix(p)) = path.components().next() else {
            return BinState::Off;
        };
        let letter = match p.kind() {
            Prefix::Disk(l) | Prefix::VerbatimDisk(l) => l as char,
            _ => return BinState::Off,
        };
        let root = wide(Path::new(&format!("{letter}:\\")));
        if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != 3 {
            return BinState::Off;
        }
        let mut guid = [0u16; 64];
        if unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(root.as_ptr()), &mut guid) }.is_err() {
            return BinState::Off;
        }
        let name = until_nul(&guid);
        let id = name
            .trim_start_matches(r"\\?\Volume")
            .trim_end_matches('\\');
        let base = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket";
        let key = format!(r"{base}\Volume\{id}");
        let policy = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
        if reg_u32(policy, "NoRecycleFiles") == Some(1) || reg_u32(&key, "NukeOnDelete") == Some(1)
        {
            return BinState::Off;
        }
        let mut total = 0;
        let _ = unsafe { GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), None, Some(&mut total), None) };
        // Windows writes the limit on first use; before that assume its default
        // of about 5 percent, which errs on the small side.
        let capacity = reg_u32(&key, "MaxCapacity")
            .map(|mb| u64::from(mb) * 1024 * 1024)
            .unwrap_or(total / 20);
        let mut q = SHQUERYRBINFO {
            cbSize: size_of::<SHQUERYRBINFO>() as u32,
            ..Default::default()
        };
        let used = unsafe { SHQueryRecycleBinW(PCWSTR(root.as_ptr()), &mut q) }
            .map(|_| q.i64Size.max(0) as u64)
            .unwrap_or(0);
        BinState::On { capacity, used }
    }

    fn protected(&self) -> Vec<Protected> {
        let mut out = Vec::new();
        let mut add = |id: &GUID, whole_tree: bool, reason: &'static str| {
            if let Some(path) = known_folder(id) {
                out.push(Protected {
                    path,
                    whole_tree,
                    reason,
                });
            }
        };
        const WIN: &str = "Windows needs this folder to run.";
        const APPS: &str =
            "Installed programs live here. Uninstall them in Windows Settings instead.";
        const SHARED: &str = "Programs keep shared data here that they cannot rebuild.";
        const PERSONAL: &str = "This is one of your main folders. Remove items inside it instead.";
        const PROFILE: &str = "This folder holds a whole user account.";
        add(&FOLDERID_Windows, true, WIN);
        add(&FOLDERID_System, true, WIN);
        add(&FOLDERID_ProgramFiles, true, APPS);
        add(&FOLDERID_ProgramFilesX86, true, APPS);
        add(&FOLDERID_ProgramFilesX64, true, APPS);
        add(&FOLDERID_ProgramData, true, SHARED);
        add(&FOLDERID_UserProfiles, false, PROFILE);
        add(&FOLDERID_Profile, false, PROFILE);
        add(&FOLDERID_Public, false, PROFILE);
        for id in [
            FOLDERID_Desktop,
            FOLDERID_Documents,
            FOLDERID_Downloads,
            FOLDERID_Pictures,
            FOLDERID_Music,
            FOLDERID_Videos,
            FOLDERID_LocalAppData,
            FOLDERID_RoamingAppData,
            FOLDERID_LocalAppDataLow,
            FOLDERID_SkyDrive,
            FOLDERID_SavedGames,
            FOLDERID_Favorites,
            FOLDERID_Contacts,
            FOLDERID_Links,
        ] {
            add(&id, false, PERSONAL);
        }
        if let Some(local) = known_folder(&FOLDERID_LocalAppData) {
            for sub in [r"Microsoft\Windows", r"Microsoft\WindowsApps", "Packages"] {
                out.push(Protected {
                    path: local.join(sub),
                    whole_tree: true,
                    reason: WIN,
                });
            }
        }
        if let Some(roaming) = known_folder(&FOLDERID_RoamingAppData) {
            for sub in [
                r"Microsoft\Windows",
                r"Microsoft\Crypto",
                r"Microsoft\Protect",
                r"Microsoft\Credentials",
            ] {
                out.push(Protected {
                    path: roaming.join(sub),
                    whole_tree: true,
                    reason: WIN,
                });
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            out.push(Protected {
                path: exe,
                whole_tree: true,
                reason: "Roomier is running from here.",
            });
        }
        out
    }

    fn programs(&self) -> Vec<super::Installed> {
        super::programs::list()
    }

    fn downloads(&self) -> Option<PathBuf> {
        known_folder(&FOLDERID_Downloads)
    }

    fn recycle(&self, path: &Path) -> io::Result<PathBuf> {
        let path = path.to_path_buf();
        // The shell wants a thread of its own in single-threaded mode.
        std::thread::Builder::new()
            .name("recycle".into())
            .spawn(move || recycle_on_this_thread(&path))?
            .join()
            .map_err(|_| io::Error::other("The Windows shell stopped unexpectedly."))?
    }

    fn restore(&self, bin_path: &Path, original: &Path) -> io::Result<()> {
        let (from, to) = (verbatim(bin_path), verbatim(original));
        // No replace flag: an existing entry at the old place makes this fail.
        unsafe {
            MoveFileExW(
                PCWSTR(from.as_ptr()),
                PCWSTR(to.as_ptr()),
                MOVE_FILE_FLAGS(0),
            )
        }
        .map_err(to_io)?;
        if let Some(info) = bin_record(bin_path) {
            let _ = std::fs::remove_file(info);
        }
        let shown = wide(original);
        unsafe {
            SHChangeNotify(SHCNE_CREATE, SHCNF_PATHW, Some(shown.as_ptr().cast()), None);
        }
        Ok(())
    }

    fn delete_exact(&self, path: &Path, check: &dyn Fn(&Facts) -> bool) -> io::Result<()> {
        let h = open_in_place(path, DELETE_ | FILE_READ_ATTRIBUTES_ | SYNCHRONIZE_)?;
        if !check(&facts_of(&h)?) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "it changed since the survey",
            ));
        }
        // delete | posix semantics | ignore read-only
        let how = FILE_DISPOSITION_INFO_EX {
            Flags: FILE_DISPOSITION_INFO_EX_FLAGS(0x1 | 0x2 | 0x10),
        };
        let done = unsafe {
            SetFileInformationByHandle(
                h.raw(),
                FileDispositionInfoEx,
                (&raw const how).cast(),
                size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
            )
        }
        .map_err(to_io);
        match done {
            // Older or non-NTFS volumes: the classic form of the same request.
            Err(e) if matches!(e.raw_os_error(), Some(1 | 50 | 87)) => {
                let how = FILE_DISPOSITION_INFO { DeleteFile: 1 };
                unsafe {
                    SetFileInformationByHandle(
                        h.raw(),
                        FileDispositionInfo,
                        (&raw const how).cast(),
                        size_of::<FILE_DISPOSITION_INFO>() as u32,
                    )
                }
                .map_err(to_io)
            }
            other => other,
        }
    }
}

fn until_nul(w: &[u16]) -> String {
    let end = w.iter().position(|c| *c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end])
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None).ok()?;
        let path = PathBuf::from(OsString::from_wide(p.as_wide()));
        CoTaskMemFree(Some(p.0.cast()));
        Some(path)
    }
}

fn reg_u32(key: &str, value: &str) -> Option<u32> {
    let key: Vec<u16> = key.encode_utf16().chain([0]).collect();
    let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let (mut data, mut len) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast()),
            Some(&mut len),
        )
    };
    r.is_ok().then_some(data)
}

/// `$RABC.txt` is described by a sibling `$IABC.txt`.
fn bin_record(bin_path: &Path) -> Option<PathBuf> {
    let name = bin_path.file_name()?.to_str()?;
    let rest = name.strip_prefix("$R")?;
    let in_bin = bin_path
        .components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"));
    in_bin.then(|| bin_path.with_file_name(format!("$I{rest}")))
}

#[derive(Default)]
struct Outcome {
    refused: bool,
    result: Option<HRESULT>,
    location: Option<PathBuf>,
}

/// Watches one delete and vetoes it if Windows would not use the bin.
#[implement(IFileOperationProgressSink)]
struct Watch(Arc<Mutex<Outcome>>);

impl IFileOperationProgressSink_Impl for Watch_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> windows::core::Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            self.0.lock().refused = true;
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        hr: HRESULT,
        created: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        let mut out = self.0.lock();
        out.result = Some(hr);
        if let Some(item) = created.as_ref() {
            unsafe {
                if let Ok(p) = item.GetDisplayName(SIGDN_FILESYSPATH) {
                    out.location = Some(PathBuf::from(OsString::from_wide(p.as_wide())));
                    CoTaskMemFree(Some(p.0.cast()));
                }
            }
        }
        Ok(())
    }
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}

fn recycle_on_this_thread(path: &Path) -> io::Result<PathBuf> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
        .ok()
        .map_err(to_io)?;
    let out = Arc::new(Mutex::new(Outcome::default()));
    let run = || -> windows::core::Result<()> {
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(
                FOFX_RECYCLEONDELETE
                    | FOF_ALLOWUNDO
                    | FOF_NOCONFIRMATION
                    | FOF_SILENT
                    | FOF_NOERRORUI
                    | FOF_WANTNUKEWARNING
                    | FOF_NO_CONNECTED_ELEMENTS
                    | FOFX_EARLYFAILURE,
            )?;
            let name = wide(path);
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None)?;
            let sink: IFileOperationProgressSink = Watch(out.clone()).into();
            op.DeleteItem(&item, &sink)?;
            op.PerformOperations()
        }
    };
    let ran = run();
    unsafe { CoUninitialize() };
    let out = std::mem::take(&mut *out.lock());
    if out.refused {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows would not keep it in the Recycle Bin",
        ));
    }
    if let Some(hr) = out.result
        && hr.is_err()
    {
        return Err(to_io(hr.into()));
    }
    ran.map_err(to_io)?;
    match (out.result, out.location) {
        (Some(hr), Some(place)) if hr == S_OK || hr.is_ok() => Ok(place),
        _ => Err(io::Error::other(
            "Windows did not confirm where the item went",
        )),
    }
}
