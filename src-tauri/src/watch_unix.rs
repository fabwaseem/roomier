// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The daily look at free space uses Windows Task Scheduler and Windows'
//! messages. Elsewhere it does not exist yet, and the window does not offer it.

pub fn turn(_: bool) -> Result<(), String> {
    Err("it works on Windows only so far".into())
}

pub fn is_on(_: bool) -> bool {
    false
}

pub fn asked(_: &[String]) -> Option<String> {
    None
}
