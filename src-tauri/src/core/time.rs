// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Windows FILETIME helpers. Times are kept in 100 ns steps since 1601.

const UNIX_OFFSET: i64 = 116_444_736_000_000_000;

pub fn to_unix_ms(ft: i64) -> i64 {
    if ft <= 0 {
        0
    } else {
        (ft - UNIX_OFFSET) / 10_000
    }
}

pub fn from_unix_ms(ms: i64) -> i64 {
    ms * 10_000 + UNIX_OFFSET
}

/// From seconds and nanoseconds since 1970.
pub fn from_unix(secs: i64, nanos: i64) -> i64 {
    secs.saturating_mul(10_000_000)
        .saturating_add(nanos / 100)
        .saturating_add(UNIX_OFFSET)
}

pub fn now() -> i64 {
    let d = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    from_unix_ms(d.as_millis() as i64)
}

/// `2026-12-24T09:30:00Z`, or empty when unknown.
pub fn iso(ft: i64) -> String {
    if ft <= 0 {
        return String::new();
    }
    let secs = to_unix_ms(ft).div_euclid(1000);
    let (days, s) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from day count (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        use super::*;
        assert_eq!(iso(from_unix_ms(0)), "1970-01-01T00:00:00Z");
        assert_eq!(iso(from_unix_ms(1_709_210_096_000)), "2024-02-29T12:34:56Z");
        assert_eq!(iso(0), "");
    }
}
