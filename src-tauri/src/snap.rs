// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Keeps the Windows 11 snap layout menu with a drawn title bar. Windows shows
//! that menu only over an area that reports itself as the maximise button, so a
//! nearly invisible child window sits exactly there and does so.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};

use tauri::{Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// Size in logical pixels; must match the title bar in the page.
const BUTTON_W: f64 = 44.0;
const BUTTON_H: f64 = 36.0;

static OVERLAY: AtomicIsize = AtomicIsize::new(0);
static HOVER: AtomicBool = AtomicBool::new(false);
static APP: std::sync::OnceLock<WebviewWindow> = std::sync::OnceLock::new();

pub fn install(window: &WebviewWindow) {
    let Ok(parent) = window.hwnd() else { return };
    let _ = APP.set(window.clone());
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return;
        };
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: HINSTANCE(module.0),
            lpszClassName: w!("RoomierMaximise"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let made = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOPARENTNOTIFY,
            w!("RoomierMaximise"),
            None,
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            1,
            1,
            Some(HWND(parent.0)),
            None,
            Some(HINSTANCE(module.0)),
            None,
        );
        let Ok(overlay) = made else { return };
        // One step above fully transparent, or Windows would skip it.
        let _ = SetLayeredWindowAttributes(overlay, COLORREF(0), 1, LWA_ALPHA);
        OVERLAY.store(overlay.0 as isize, Relaxed);
    }
    place(window);
    let w = window.clone();
    window.on_window_event(move |e| {
        if matches!(
            e,
            tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. }
        ) {
            place(&w);
        }
    });
}

fn place(window: &WebviewWindow) {
    let overlay = OVERLAY.load(Relaxed);
    let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) else {
        return;
    };
    if overlay == 0 {
        return;
    }
    let (w, h) = (
        (BUTTON_W * scale).round() as i32,
        (BUTTON_H * scale).round() as i32,
    );
    unsafe {
        let _ = SetWindowPos(
            HWND(overlay as _),
            Some(HWND_TOP),
            size.width as i32 - 2 * w,
            0,
            w,
            h,
            SWP_NOACTIVATE,
        );
    }
}

fn hover(on: bool) {
    if HOVER.swap(on, Relaxed) != on
        && let Some(w) = APP.get()
    {
        let _ = w.emit_to(w.label(), "maximise-hover", on);
    }
}

extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => return LRESULT(HTMAXBUTTON as isize),
        WM_NCMOUSEMOVE => {
            if !HOVER.load(Relaxed) {
                hover(true);
                unsafe { SetTimer(Some(h), 1, 60, None) };
            }
        }
        // Leaving a child's non-client area sends nothing reliable; look.
        WM_TIMER => unsafe {
            let (mut p, mut r) = (POINT::default(), RECT::default());
            let inside = GetCursorPos(&mut p).is_ok()
                && GetWindowRect(h, &mut r).is_ok()
                && (r.left..r.right).contains(&p.x)
                && (r.top..r.bottom).contains(&p.y);
            if !inside {
                let _ = KillTimer(Some(h), 1);
                hover(false);
            }
            return LRESULT(0);
        },
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => return LRESULT(0),
        WM_NCLBUTTONUP => {
            if let Some(w) = APP.get() {
                let _ = if w.is_maximized().unwrap_or(false) {
                    w.unmaximize()
                } else {
                    w.maximize()
                };
                let _ = w.app_handle();
            }
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}
