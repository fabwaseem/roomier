// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The optional administrator mode. A second copy of Roomier, started through
//! the Windows permission prompt, reads one drive's file table and sends plain
//! entries back over a pipe. It has no window, writes nothing and exits.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::{GetProcessId, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::{PCWSTR, w};

use crate::core::mft::{self, ReadAt, wire};
use crate::core::platform::Platform;
use crate::core::platform::win::classify;
use crate::core::scan::{Live, Scan, ScanError};
use crate::core::tree::{RootInfo, assemble};

pub const SWITCH: &str = "--read-file-table";
const PIPE_PREFIX: &str = r"\\.\pipe\roomier-table-";

struct Volume(File);
impl ReadAt for Volume {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.0.seek(SeekFrom::Start(offset))?;
        self.0.read_exact(buf)
    }
}

/// Entry point of the helper process. Returns true when the arguments were
/// meant for it.
pub fn run_if_helper() -> bool {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some(SWITCH) {
        return false;
    }
    if let (Some(letter), Some(pipe)) = (args.get(2), args.get(3)) {
        let letter_ok = letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphabetic();
        let pipe_ok = pipe.strip_prefix(PIPE_PREFIX).is_some_and(|r| {
            !r.is_empty() && r.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
        });
        if letter_ok && pipe_ok {
            let _ = help(letter, pipe);
        }
    }
    true
}

fn help(letter: &str, pipe: &str) -> io::Result<()> {
    let mut out = BufWriter::with_capacity(1 << 20, File::options().write(true).open(pipe)?);
    wire::begin(&mut out)?;
    let read = || -> io::Result<mft::Table> {
        let vol = File::open(format!(r"\\.\{letter}:"))?;
        mft::read_table(&mut Volume(vol), &Live::default())
    };
    match read() {
        Ok(table) => {
            let mut n = 0u64;
            let dirs = table.entries(classify, |e| {
                n += 1;
                if n.is_multiple_of(20_000) {
                    wire::progress(&mut out, n)?;
                }
                wire::entry(&mut out, &e)
            })?;
            wire::done(&mut out, dirs)
        }
        Err(e) => wire::failed(&mut out, &crate::core::scan::plain_reason(&e)),
    }
}

/// Survey a whole NTFS drive through the helper.
pub fn scan(platform: &dyn Platform, root: &Path, live: &Live) -> Result<Scan, ScanError> {
    let fail = |source: io::Error| {
        if live.cancel.load(Relaxed) {
            ScanError::Cancelled
        } else {
            ScanError::Root {
                path: root.to_path_buf(),
                source,
            }
        }
    };
    let text = root.to_string_lossy();
    let letter = match text.as_bytes() {
        [l, b':', b'\\'] if l.is_ascii_alphabetic() => char::from(*l),
        _ => {
            return Err(fail(io::Error::other(
                "the administrator survey works on whole drives only",
            )));
        }
    };
    let facts = platform.facts(root).map_err(fail)?;
    let (mut reader, _process) = connect(letter, live).map_err(fail)?;
    let (seg, dirs) = wire::receive(&mut reader, live).map_err(fail)?;
    let tree = assemble(
        RootInfo {
            path: root.to_path_buf(),
            volume_serial: facts.volume_serial,
            mtime: facts.mtime,
            file_id: facts.file_id,
            denied: false,
        },
        vec![seg],
        dirs,
    );
    Ok(Scan {
        tree,
        unreadable: Vec::new(),
    })
}

fn os(e: windows::core::Error) -> io::Error {
    if e.code() == ERROR_CANCELLED.to_hresult() {
        io::Error::other("permission was not given. The normal survey works without it")
    } else {
        io::Error::other(e.message())
    }
}

fn connect(letter: char, live: &Live) -> io::Result<(BufReader<File>, OwnedHandle)> {
    let unique = blake3::hash(
        format!(
            "{:?}{:?}{}",
            std::time::SystemTime::now(),
            std::time::Instant::now(),
            std::process::id()
        )
        .as_bytes(),
    );
    let name = format!(
        "{PIPE_PREFIX}{}-{}",
        std::process::id(),
        &unique.to_hex()[..24]
    );
    let name16: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let pipe = unsafe {
        CreateNamedPipeW(
            PCWSTR(name16.as_ptr()),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            1 << 20,
            0,
            None,
        )
    };
    if pipe.is_invalid() {
        return Err(io::Error::last_os_error());
    }
    let pipe = unsafe { File::from_raw_handle(pipe.0) };
    let handle = HANDLE(pipe.as_raw_handle());

    let exe: Vec<u16> = {
        use std::os::windows::ffi::OsStrExt;
        std::env::current_exe()?
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect()
    };
    let args: Vec<u16> = format!("{SWITCH} {letter} {name}")
        .encode_utf16()
        .chain([0])
        .collect();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: 0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(os)?;
    let process = unsafe { OwnedHandle::from_raw_handle(info.hProcess.0) };
    let child = HANDLE(process.as_raw_handle());

    loop {
        let e = match unsafe { ConnectNamedPipe(handle, None) } {
            Ok(()) => io::Error::from_raw_os_error(0),
            Err(_) => io::Error::last_os_error(),
        };
        if e.raw_os_error() == Some(ERROR_PIPE_CONNECTED.0 as i32) {
            break;
        }
        if live.cancel.load(Relaxed) {
            return Err(io::Error::other("stopped"));
        }
        if unsafe { WaitForSingleObject(child, 0) }.0 == 0 {
            return Err(io::Error::other("the helper closed early"));
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let mut client = 0;
    unsafe { GetNamedPipeClientProcessId(handle, &mut client) }.map_err(os)?;
    if client != unsafe { GetProcessId(child) } {
        return Err(io::Error::other(
            "another program answered instead of the helper",
        ));
    }
    let mode = PIPE_READMODE_BYTE | PIPE_WAIT;
    unsafe { SetNamedPipeHandleState(handle, Some(&mode), None, None) }.map_err(os)?;
    Ok((BufReader::with_capacity(1 << 20, pipe), process))
}
