// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    if roomier_lib::elevated::run_if_helper() || roomier_lib::watch::run_if_watch() {
        return;
    }
    roomier_lib::run();
}
