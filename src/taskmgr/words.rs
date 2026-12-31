// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Numbers as people read them.

const KIB: f64 = 1024.0;
const MIB: f64 = KIB * 1024.0;
const GIB: f64 = MIB * 1024.0;
const TIB: f64 = GIB * 1024.0;

/// "84 MB", "1.2 GB".
pub fn size(bytes: u64) -> String {
    let b = bytes as f64;
    match (b / MIB).round() {
        _ if bytes == 0 => "0 MB".into(),
        m if m < 1.0 => format!("{:.1} MB", (b / MIB).max(0.1)),
        m if m < 1024.0 => format!("{m:.0} MB"),
        _ if b / GIB < 1000.0 => format!("{:.1} GB", b / GIB),
        _ => format!("{:.1} TB", b / TIB),
    }
}

/// A round size above this one, for the top of a graph: nothing touches it.
pub fn ceiling(bytes: u64) -> u64 {
    const STEPS: [u64; 10] = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1024];
    let least = bytes.saturating_add(bytes / 10).max(1);
    let mut unit = 1u64 << 10;
    while unit * 1024 < least && unit < 1 << 50 {
        unit *= 1024;
    }
    STEPS.iter().map(|s| s * unit).find(|t| *t >= least).unwrap_or(least)
}

/// "0 KB/s", "3.0 MB/s".
pub fn rate(bytes_a_second: u64) -> String {
    let b = bytes_a_second as f64;
    if (b / KIB).round() < 1024.0 {
        return format!("{:.0} KB/s", (b / KIB).ceil());
    }
    if (b / MIB).round() >= 1024.0 {
        return format!("{:.1} GB/s", b / GIB);
    }
    let digits = usize::from(b / MIB < 9.95);
    format!("{:.digits$} MB/s", b / MIB)
}

/// "840", "340,000", "1.2 million".
pub fn many(n: usize) -> String {
    match n {
        0..1000 => n.to_string(),
        1000..1_000_000 => format!("{},{:03}", n / 1000, n % 1000),
        _ => format!("{:.1} million", n as f64 / 1e6),
    }
}

/// "0%", "0.4%", "12%": one digit more where it is small.
pub fn percent(v: f32) -> String {
    if (0.05..9.95).contains(&v) { format!("{v:.1}%") } else { format!("{v:.0}%") }
}

/// "4 min", "3 h 12 min", "2 d 4 h".
pub fn duration(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86400, seconds / 3600 % 24, seconds / 60 % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes} min"),
        (0, _) => format!("{hours} h {minutes} min"),
        _ => format!("{days} d {hours} h"),
    }
}

/// Processor time: "0 s", "42 s", "12 min", "3 h 12 min".
pub fn spent(ms: u64) -> String {
    let s = ms.div_ceil(1000);
    match (s / 3600, s / 60 % 60) {
        (0, 0) => format!("{s} s"),
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m} min"),
    }
}

pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// A processor's speed: "3.42 GHz".
pub fn ghz(mhz: f32) -> String {
    format!("{:.2} GHz", mhz / 1000.0)
}

/// A small, exact amount: "672 KB", "7 MB", "12.5 MB".
pub fn cache(bytes: u64) -> String {
    let kb = bytes as f64 / KIB;
    if kb < 1024.0 { format!("{kb:.0} KB") } else { format!("{:.1} MB", kb / 1024.0).replace(".0 ", " ") }
}

/// A network's speed, as it is sold: "390 Mbps", "2.5 Gbps".
pub fn bits(a_second: u64) -> String {
    match a_second {
        u64::MAX | 0 => "Not known".into(),
        0..1_000_000 => format!("{} Kbps", a_second / 1000),
        1_000_000..1_000_000_000 => format!("{} Mbps", a_second / 1_000_000),
        _ => format!("{:.1} Gbps", a_second as f64 / 1e9).replace(".0 ", " "),
    }
}

/// A day since 1970 as "26 Dec".
pub fn date(day: i64) -> String {
    let leap = |y: i64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let (mut year, mut left) = (1970, day.max(0));
    while left >= 365 + i64::from(leap(year)) {
        left -= 365 + i64::from(leap(year));
        year += 1;
    }
    for (name, days) in MONTHS.iter().zip([31, 28 + i64::from(leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]) {
        if left < days {
            return format!("{} {name}", left + 1);
        }
        left -= days;
    }
    String::new()
}

/// A file's time in minutes since 1970, by the wall clock.
fn minutes_of(file_time: i64) -> i64 {
    minutes_with(file_time, super::counter::offset_ms())
}

fn minutes_with(file_time: i64, offset_ms: i64) -> i64 {
    const TO_1970: i64 = 116_444_736_000_000_000;
    ((file_time - TO_1970) / 10_000 + offset_ms).div_euclid(60_000)
}

/// The day of a file's time, since 1970. How far the clock on the wall is ahead
/// is asked once for many.
pub fn day_with(file_time: i64, offset_ms: i64) -> i64 {
    minutes_with(file_time, offset_ms).div_euclid(1440)
}

/// A file's time (100 ns since 1601) as "29 Dec 2026 10:12", by the wall clock.
pub fn when(file_time: i64) -> String {
    if file_time <= 0 {
        return String::new();
    }
    at(minutes_of(file_time))
}

/// Minutes since 1970, by the wall clock, in the same words.
pub fn at(minutes: i64) -> String {
    let day = minutes.div_euclid(1440);
    format!("{} {} {:02}:{:02}", date(day), year(day), minutes.rem_euclid(1440) / 60, minutes.rem_euclid(60))
}

fn year(day: i64) -> i64 {
    // 400 years always have the same number of days.
    let mut year = 1970 + day.div_euclid(146_097) * 400;
    let mut left = day.rem_euclid(146_097);
    let days = |y: i64| 365 + i64::from(y % 4 == 0 && (y % 100 != 0 || y % 400 == 0));
    while left >= days(year) {
        left -= days(year);
        year += 1;
    }
    year
}

/// "1 process", "24 processes".
pub fn count(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_is_measured_as_it_is_sold() {
        assert_eq!((ghz(3424.0), cache(688_128), cache(7 << 20), cache(12_582_912 + (1 << 19))), ("3.42 GHz".into(), "672 KB".into(), "7 MB".into(), "12.5 MB".into()));
        assert_eq!((bits(390_000_000), bits(1_000_000_000), bits(2_500_000_000), bits(54_000), bits(0)), ("390 Mbps".into(), "1 Gbps".into(), "2.5 Gbps".into(), "54 Kbps".into(), "Not known".into()));
    }

    #[test]
    fn a_large_count_is_easy_to_read() {
        assert_eq!((many(840), many(12_045), many(2_442_188)), ("840".into(), "12,045".into(), "2.4 million".into()));
    }

    #[test]
    fn the_top_of_a_graph_is_a_round_size_above_what_is_in_it() {
        let (mib, gib) = (1u64 << 20, 1u64 << 30);
        assert_eq!([13 * gib, 19 * gib, 20 * gib, 1434 * gib, 300 * mib].map(ceiling), [20 * gib, 50 * gib, 50 * gib, 2048 * gib, 500 * mib]);
        for n in [0, 1, 900, 1023, 1024, 5000, 1000 * gib, u64::MAX] {
            assert!(ceiling(n) >= n.saturating_add(n / 10), "{n}");
        }
    }

    #[test]
    fn sizes_read_like_task_managers() {
        assert_eq!(size(84 * 1024 * 1024), "84 MB");
        assert_eq!(size(300 * 1024), "0.3 MB");
        assert_eq!(size(0), "0 MB");
        assert_eq!(size(1_288_490_189), "1.2 GB");
        assert_eq!(size(1023 * 1024 * 1024 + 900 * 1024), "1.0 GB", "never 1024 MB");
        assert_eq!(size(32 * 1024 * 1024 * 1024), "32.0 GB");
        assert_eq!(size(1536 * 1024 * 1024 * 1024), "1.5 TB");
    }

    #[test]
    fn rates_pick_a_unit() {
        assert_eq!(rate(0), "0 KB/s");
        assert_eq!(rate(700), "1 KB/s", "a little is not nothing");
        assert_eq!(rate(512 * 1024), "512 KB/s");
        assert_eq!(rate(3 * 1024 * 1024), "3.0 MB/s");
        assert_eq!(rate(120 * 1024 * 1024), "120 MB/s");
        assert_eq!(rate(1024 * 1024 - 1), "1.0 MB/s", "never 1024 KB/s");
        assert_eq!(rate(2 * 1024 * 1024 * 1024), "2.0 GB/s");
    }

    #[test]
    fn small_percentages_keep_a_digit() {
        assert_eq!(percent(0.0), "0%");
        assert_eq!(percent(0.04), "0%");
        assert_eq!(percent(0.42), "0.4%");
        assert_eq!(percent(9.96), "10%");
        assert_eq!(percent(12.4), "12%");
        assert_eq!(percent(100.0), "100%");
    }

    #[test]
    fn a_time_names_its_two_largest_parts() {
        assert_eq!(duration(30), "0 min");
        assert_eq!(duration(4 * 60 + 59), "4 min");
        assert_eq!(duration(3 * 3600 + 12 * 60), "3 h 12 min");
        assert_eq!(duration(2 * 86400 + 4 * 3600 + 59 * 60), "2 d 4 h");
    }

    #[test]
    fn processor_time_is_short() {
        assert_eq!((spent(0), spent(400), spent(42_000)), ("0 s".into(), "1 s".into(), "42 s".into()));
        assert_eq!((spent(12 * 60_000 + 5000), spent(192 * 60_000)), ("12 min".into(), "3 h 12 min".into()));
    }

    #[test]
    fn days_have_their_date() {
        assert_eq!((date(0), date(20_800), date(20_818)), ("1 Jan".into(), "13 Dec".into(), "31 Dec".into()));
        assert_eq!((date(19_782), date(19_783)), ("29 Feb".into(), "1 Mar".into()), "2024 had one more");
    }

    #[test]
    fn a_files_time_has_its_year() {
        assert_eq!((year(0), year(364), year(365), year(20_818), year(20_819), year(-1)), (1970, 1970, 1971, 2026, 2027, 1969));
        assert!(when(134_100_000_000_000_000).contains(" 20") && when(0).is_empty());
    }

    #[test]
    fn one_is_not_many() {
        assert_eq!(count(1, "process", "processes"), "1 process");
        assert_eq!(count(24, "process", "processes"), "24 processes");
    }
}
