// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Decides when a drive that is filling up is worth a message.

use crate::db::Reading;

const GB: u64 = 1 << 30;
const DAY: i64 = 86_400_000;
/// How far back a loss of space is measured.
pub const WINDOW: i64 = 7 * DAY;
/// The same drive is not mentioned again before this has passed.
pub const QUIET: i64 = 3 * DAY;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Say so when less than this is free.
    pub low_gb: u32,
    /// Say so when this much went within a week.
    pub lost_gb: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub title: String,
    pub text: String,
}

fn gb(bytes: u64) -> String {
    let v = bytes as f64 / GB as f64;
    if v < 10.0 {
        format!("{v:.1} GB")
    } else {
        format!("{v:.0} GB")
    }
}

/// `readings` are those of the last week, without the present one.
pub fn decide(
    root: &str,
    total: u64,
    free: u64,
    readings: &[Reading],
    now: i64,
    last_alert: Option<i64>,
    limits: Limits,
) -> Option<Alert> {
    if last_alert.is_some_and(|at| now - at < QUIET) {
        return None;
    }
    let drive = root.trim_end_matches('\\');
    // The most that was free this week, so that a clean-up in between counts.
    let most = readings
        .iter()
        .filter(|r| now - r.at <= WINDOW)
        .max_by_key(|r| r.free);
    let lost = most.map_or(0, |r| r.free.saturating_sub(free));
    let since = most.map_or(0, |r| ((now - r.at) as f64 / DAY as f64).round() as i64);
    let when = match since {
        0 => "since earlier today".to_owned(),
        1 => "since yesterday".to_owned(),
        n => format!("in the last {n} days"),
    };
    // A small drive is not "low" for being small.
    let low = free < u64::from(limits.low_gb) * GB && free < total / 4;
    let fast = lost >= u64::from(limits.lost_gb) * GB;
    if !low && !fast {
        return None;
    }
    let title = if fast {
        format!("{drive} lost {} {when}", gb(lost))
    } else {
        format!("{drive} has only {} left", gb(free))
    };
    let text = match (low, fast) {
        (true, true) => format!("Only {} is free now. See what grew.", gb(free)),
        (false, _) => format!("{} is still free. See what grew.", gb(free)),
        (true, false) => "See what takes the space.".to_owned(),
    };
    Some(Alert { title, text })
}

/// The daily task as Windows Task Scheduler wants it: this user only, no
/// administrator rights, and nothing left running in between.
pub fn task_xml(program: &str, switch: &str) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Reads the free space of your drives once a day and tells you when one fills up. Turn it off in Roomier.</Description></RegistrationInfo>
  <Triggers><CalendarTrigger><StartBoundary>2026-01-01T12:00:00</StartBoundary><Enabled>true</Enabled><ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay></CalendarTrigger></Triggers>
  <Principals><Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT3H</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>"{}"</Command><Arguments>{}</Arguments></Exec></Actions>
</Task>"#,
        esc(program),
        esc(switch)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        low_gb: 20,
        lost_gb: 10,
    };
    const NOW: i64 = 100 * DAY;

    fn ask(free: u64, readings: &[(i64, u64)], last: Option<i64>) -> Option<Alert> {
        let r: Vec<_> = readings
            .iter()
            .map(|(days, free)| Reading {
                at: NOW - days * DAY,
                free: free * GB,
            })
            .collect();
        decide(r"C:\", 500 * GB, free * GB, &r, NOW, last, LIMITS)
    }

    #[test]
    fn speaks_only_when_it_matters() {
        assert_eq!(ask(200, &[(1, 205), (6, 208)], None), None);
        assert_eq!(ask(200, &[], None), None);
        let fast = ask(180, &[(1, 182), (6, 208)], None).unwrap();
        assert_eq!(fast.title, "C: lost 28 GB in the last 6 days");
        assert_eq!(fast.text, "180 GB is still free. See what grew.");
        let low = ask(8, &[(1, 9)], None).unwrap();
        assert_eq!(low.title, "C: has only 8.0 GB left");
        // Older than a week does not count as a sudden loss.
        assert_eq!(ask(180, &[(9, 300)], None), None);
    }

    #[test]
    fn does_not_nag() {
        assert_eq!(ask(8, &[], Some(NOW - DAY)), None);
        assert!(ask(8, &[], Some(NOW - 4 * DAY)).is_some());
    }

    #[test]
    fn a_small_drive_with_room_is_not_low() {
        let free = 12 * GB;
        assert_eq!(decide(r"E:\", 16 * GB, free, &[], NOW, None, LIMITS), None);
    }

    #[test]
    fn odd_folder_names_stay_inside_the_task() {
        let x = task_xml(r"C:\R&D <1>\roomier.exe", "--watch");
        assert!(x.contains(r#"<Command>"C:\R&amp;D &lt;1&gt;\roomier.exe"</Command>"#));
    }
}
