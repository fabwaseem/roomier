// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The optional daily look at free space. Windows Task Scheduler starts
//! `roomier.exe --watch`, which reads the free space of the fixed drives,
//! shows at most one message and ends. It never looks at files.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BSTR, PCWSTR, w};

use crate::commands::app::Settings;
use crate::core::platform::{self, VolumeKind};
use crate::core::time::{now, to_unix_ms};
use crate::core::watch::{self, Alert, Limits};
use crate::db::Db;

const SWITCH: &str = "--watch";
/// Opens the window on what changed on one drive.
pub const SHOW: &str = "--changes";
const TASK: &str = "Roomier free space";
const LAST: &str = "watch_alerts";

/// Entry point of the daily run. True when the arguments were meant for it.
pub fn run_if_watch() -> bool {
    if std::env::args().nth(1).as_deref() != Some(SWITCH) {
        return false;
    }
    crate::log_to_console();
    if let Err(e) = look() {
        tracing::warn!("watch: {e}");
    }
    true
}

fn data_dir() -> Option<PathBuf> {
    match std::env::var_os("ROOMIER_DATA_DIR") {
        Some(d) => Some(d.into()),
        None => {
            std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("app.roomier.desktop"))
        }
    }
}

fn look() -> Result<(), Box<dyn std::error::Error>> {
    let file = data_dir()
        .map(|d| d.join("roomier.db"))
        .filter(|f| f.is_file())
        .ok_or("no records yet")?;
    let db = Db::open(&file)?;
    let settings: Settings = db
        .setting("settings")?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut last: HashMap<String, i64> = db
        .setting(LAST)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let at = to_unix_ms(now());
    let limits = Limits {
        low_gb: settings.watch_low_gb,
        lost_gb: settings.watch_lost_gb,
    };
    let mut worst: Option<(u64, String, Alert)> = None;
    for v in platform::native().volumes() {
        if v.kind != VolumeKind::Fixed {
            continue;
        }
        let root = v.root.to_string_lossy().into_owned();
        let week = db.readings(&root, at - watch::WINDOW)?;
        db.add_reading(&root, at, v.total, v.free)?;
        let said = last.get(&root).copied();
        if let Some(a) = watch::decide(&root, v.total, v.free, &week, at, said, limits)
            && worst.as_ref().is_none_or(|(free, _, _)| v.free < *free)
        {
            worst = Some((v.free, root, a));
        }
    }
    let Some((_, root, alert)) = worst else {
        return Ok(());
    };
    last.insert(root.clone(), at);
    db.set_setting(LAST, &serde_json::to_string(&last)?)?;
    drop(db);
    tracing::info!("{} / {}", alert.title, alert.text);
    // A test must not alarm whoever sits at this PC.
    #[cfg(debug_assertions)]
    let alert = Alert {
        title: "Roomier test, please ignore".into(),
        text: "Nothing is wrong with your drives.".into(),
    };
    if notify(&alert)? {
        std::process::Command::new(std::env::current_exe()?)
            .args([SHOW, &root])
            .spawn()?;
    }
    Ok(())
}

static CLICKED: AtomicBool = AtomicBool::new(false);
/// How long the icon waits for someone. Shorter than the limit in the task.
const WAIT_MS: u32 = 2 * 60 * 60 * 1000;
const FROM_ICON: u32 = WM_APP + 1;

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let end = match m {
        FROM_ICON => match lp.0 as u32 {
            NIN_BALLOONUSERCLICK | WM_LBUTTONUP => {
                CLICKED.store(true, Relaxed);
                true
            }
            NIN_BALLOONSHOW => {
                tracing::info!("the message is on screen");
                false
            }
            // The pop-up fades after a few seconds, but whoever was away should
            // still find it. The small icon stays; a right click sends it off.
            WM_RBUTTONUP => true,
            _ => false,
        },
        WM_TIMER | WM_CLOSE => true,
        _ => return unsafe { DefWindowProcW(h, m, wp, lp) },
    };
    if end {
        unsafe { PostQuitMessage(0) };
    }
    LRESULT(0)
}

fn put(to: &mut [u16], text: &str) {
    let room = to.len() - 1;
    for (slot, c) in to.iter_mut().zip(text.encode_utf16().take(room)) {
        *slot = c;
    }
}

/// Show one Windows message and wait until it is pressed or gone.
fn notify(a: &Alert) -> windows::core::Result<bool> {
    unsafe {
        let module = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = w!("RoomierWatch");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: module,
            lpszClassName: class,
            ..Default::default()
        });
        let window = CreateWindowExW(
            Default::default(),
            class,
            w!("Roomier"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module),
            None,
        )?;
        // The app icon that the build puts into the program.
        let icon = LoadIconW(Some(module), PCWSTR(32512 as *const u16)).unwrap_or_default();
        let mut n = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_INFO | NIF_MESSAGE,
            uCallbackMessage: FROM_ICON,
            hIcon: icon,
            hBalloonIcon: icon,
            dwInfoFlags: NIIF_USER | NIIF_LARGE_ICON | NIIF_RESPECT_QUIET_TIME,
            ..Default::default()
        };
        // A second test run needs the icon only, not another pop-up.
        if only_check() {
            n.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        }
        put(
            &mut n.szTip,
            &format!("{}. Click to see what grew.", a.title),
        );
        put(&mut n.szInfoTitle, &a.title);
        put(&mut n.szInfo, &a.text);
        Shell_NotifyIconW(NIM_ADD, &n).ok()?;
        SetTimer(Some(window), 1, WAIT_MS, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        let _ = Shell_NotifyIconW(NIM_DELETE, &n);
        let _ = DestroyWindow(window);
    }
    Ok(CLICKED.load(Relaxed))
}

/// Tests must not leave tasks behind: with this set, Windows only checks the
/// task. Debug builds only.
fn only_check() -> bool {
    cfg!(debug_assertions) && std::env::var_os("ROOMIER_TEST_TASKS").is_some()
}

fn with_tasks<T>(
    f: impl FnOnce(&ITaskFolder) -> windows::core::Result<T>,
) -> windows::core::Result<T> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let run = || {
            let service: ITaskService =
                CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            let none = VARIANT::default();
            service.Connect(&none, &none, &none, &none)?;
            f(&service.GetFolder(&BSTR::from("\\"))?)
        };
        let out = run();
        CoUninitialize();
        out
    }
}

fn register(folder: &ITaskFolder, program: &str, flags: i32) -> windows::core::Result<()> {
    let none = VARIANT::default();
    let xml = watch::task_xml(program, SWITCH);
    let r = unsafe {
        folder.RegisterTask(
            &BSTR::from(TASK),
            &BSTR::from(xml),
            flags,
            &none,
            &none,
            TASK_LOGON_INTERACTIVE_TOKEN,
            &none,
        )
    };
    match r {
        // A mere check succeeds without handing back a task.
        Err(e) if e.code().is_ok() => Ok(()),
        other => other.map(|_| ()),
    }
}

pub fn turn(on: bool) -> Result<(), String> {
    let program = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .to_string_lossy()
        .into_owned();
    with_tasks(|folder| {
        if only_check() {
            return register(folder, &program, TASK_VALIDATE_ONLY.0);
        }
        if on {
            return register(folder, &program, TASK_CREATE_OR_UPDATE.0);
        }
        match unsafe { folder.DeleteTask(&BSTR::from(TASK), 0) } {
            Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
            other => other,
        }
    })
    .map_err(|e| {
        tracing::warn!("task: {e}");
        e.message()
            .trim_end_matches(['.', ' ', '\r', '\n'])
            .to_owned()
    })
}

/// Whether the task is really there, whatever the settings say.
pub fn is_on(saved: bool) -> bool {
    if !saved || only_check() {
        return saved;
    }
    with_tasks(|f| unsafe { f.GetTask(&BSTR::from(TASK))?.Enabled() }).is_ok_and(|on| on.as_bool())
}

/// The drive named on the command line, if it is one.
pub fn asked(args: &[String]) -> Option<String> {
    let i = args.iter().position(|a| a == SHOW)?;
    let root = args.get(i + 1)?;
    let b = root.as_bytes();
    (b.len() == 3 && b[0].is_ascii_alphabetic() && &b[1..] == b":\\").then(|| root.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_accepts_the_task() {
        // Nothing is registered: Windows only checks the definition.
        with_tasks(|f| register(f, r"C:\Some & place\roomier.exe", TASK_VALIDATE_ONLY.0)).unwrap();
        assert!(with_tasks(|f| register_raw(f, "<Task/>")).is_err());
    }

    fn register_raw(f: &ITaskFolder, xml: &str) -> windows::core::Result<()> {
        let none = VARIANT::default();
        unsafe {
            f.RegisterTask(
                &BSTR::from(TASK),
                &BSTR::from(xml),
                TASK_VALIDATE_ONLY.0,
                &none,
                &none,
                TASK_LOGON_INTERACTIVE_TOKEN,
                &none,
            )
        }
        .map(|_| ())
    }

    #[test]
    fn only_a_drive_can_be_asked_for() {
        let a = |s: &str| asked(&["roomier.exe".into(), SHOW.into(), s.into()]);
        assert_eq!(a(r"C:\").as_deref(), Some(r"C:\"));
        assert_eq!(a(r"C:\Windows"), None);
        assert_eq!(a(r"\\server\share"), None);
        assert_eq!(asked(&["roomier.exe".into(), SHOW.into()]), None);
    }
}
