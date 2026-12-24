// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Survey, checks and layouts. No Tauri types in here.

pub mod category;
pub mod dupes;
pub mod export;
pub mod find;
#[cfg(test)]
pub mod fixtures;
pub mod history;
pub mod layout;
#[cfg(windows)]
pub mod mft;
pub mod owners;
pub mod platform;
pub mod policy;
pub mod removal;
pub mod rules;
pub mod sample;
pub mod scan;
pub mod time;
pub mod tree;
pub mod watch;
