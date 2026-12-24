// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

pub mod commands;
pub mod core;
pub mod db;
#[cfg(windows)]
pub mod elevated;
pub mod error;
#[cfg_attr(unix, path = "os_unix.rs")]
mod os;
#[cfg(windows)]
mod snap;
pub mod state;
pub mod updates;
#[cfg_attr(unix, path = "watch_unix.rs")]
pub mod watch;

use std::path::PathBuf;
use std::sync::atomic::AtomicU64;

use tauri::{Emitter, Manager};
use tauri_plugin_window_state::StateFlags;
use tauri_specta::{Builder, collect_commands};

fn ipc() -> Builder<tauri::Wry> {
    use commands::*;
    Builder::<tauri::Wry>::new()
        .dangerously_cast_bigints_to_number()
        .commands(collect_commands![
            survey::list_volumes,
            survey::choose_folder,
            survey::start_survey,
            survey::stop_survey,
            survey::current_survey,
            survey::close_survey,
            survey::map_cells,
            survey::list_children,
            survey::node_details,
            survey::legend,
            basket::basket_get,
            basket::basket_add,
            basket::basket_remove,
            basket::basket_review,
            basket::basket_empty,
            basket::stop_removal,
            basket::removal_log,
            basket::undo_removals,
            tools::dev_caches,
            tools::find_entries,
            tools::installers,
            tools::find_duplicates,
            tools::stop_duplicates,
            tools::rows,
            history::snapshots,
            history::snapshot_save,
            history::snapshot_delete,
            history::snapshot_compare,
            history::what_changed,
            history::written_since,
            history::cleared_again,
            programs::programs,
            programs::open_installed_apps,
            app::set_watch,
            app::take_asked,
            app::app_info,
            app::save_settings,
            app::clear_recent,
            app::all_rules,
            app::export_survey,
            app::export_my_data,
            app::show_in_explorer,
            app::open_data_folder,
            app::open_source,
            app::open_author_site,
            app::open_source_code,
            app::open_notices,
            updates::check_for_update,
            updates::install_update,
        ])
}

fn data_dir(app: &tauri::App) -> Result<PathBuf, Box<dyn std::error::Error>> {
    // Tests point this at a folder of their own.
    let dir = match std::env::var_os("ROOMIER_DATA_DIR") {
        Some(d) => PathBuf::from(d),
        None => app.path().app_local_data_dir()?,
    };
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = data_dir(app)?;
    let platform = core::platform::native();
    let policy = core::policy::Policy::new(
        &*platform,
        &[(data_dir.clone(), "Roomier keeps its own records here.")],
    );
    app.manage(state::AppState {
        db: parking_lot::Mutex::new(db::Db::open(&data_dir.join("roomier.db"))?),
        rules: core::rules::Rules::load()?,
        policy,
        platform,
        data_dir,
        survey: Default::default(),
        jobs: Default::default(),
        next_id: AtomicU64::new(1),
        asked: parking_lot::Mutex::new(watch::asked(&std::env::args().collect::<Vec<_>>())),
    });
    if let Some(w) = app.get_webview_window("main") {
        #[cfg(windows)]
        snap::install(&w);
        // The page shows the window once it has drawn. If it never does, show
        // the window anyway rather than running unseen.
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(4));
            let _ = w.show();
        });
    }
    Ok(())
}

pub(crate) fn log_to_console() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()),
        )
        .init();
}

pub fn run() {
    log_to_console();
    let ipc = ipc();
    let mut app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if let Some(root) = watch::asked(&args) {
                *app.state::<state::AppState>().asked.lock() = Some(root);
                let _ = app.emit("asked", ());
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(
            // The page shows the window once it has drawn, so do not restore that.
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::all() - StateFlags::VISIBLE)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init());
    if updates::enabled() {
        app = app.plugin(updates::plugin());
    }
    let ran = app
        .invoke_handler(ipc.invoke_handler())
        .setup(|app| {
            if let Err(e) = setup(app) {
                tell(&format!(
                    "Roomier could not start: {e}.\n\nCheck that your drive has free space and that you can write to your own folders, then start it again."
                ));
                return Err(e);
            }
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(e) = ran {
        tracing::error!("stopped: {e}");
    }
}

/// Without a window the terminal and the system log are what is left.
#[cfg(unix)]
fn tell(text: &str) {
    eprintln!("{text}");
}

/// A plain message box, for the one moment when there is no window yet.
#[cfg(windows)]
fn tell(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::{HSTRING, w};
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            w!("Roomier"),
            MB_OK | MB_ICONERROR,
        )
    };
}

#[cfg(test)]
mod tests {
    /// Keeps `src/lib/bindings.ts` in step with the commands.
    #[test]
    fn export_bindings() {
        super::ipc()
            .export(
                specta_typescript::Typescript::default()
                    .header("// Generated by `cargo test export_bindings`. Do not edit.\n"),
                "../src/lib/bindings.ts",
            )
            .unwrap();
    }
}
