//! Calendar helpers for the Rule 144 unlock date (PPM §3.3).

/// Parse a strict `YYYY-MM-DD` calendar date.
pub fn parse_iso_date(value: &str) -> Option<(i32, u32, u32)> {
    if value.len() != 10 || value.as_bytes()[4] != b'-' || value.as_bytes()[7] != b'-' {
        return None;
    }
    let year: i32 = value[0..4].parse().ok()?;
    let month: u32 = value[5..7].parse().ok()?;
    let day: u32 = value[8..10].parse().ok()?;
    if year < 2000 || year > 2100 || !(1..=12).contains(&month) {
        return None;
    }
    let dim = days_in_month(year, month);
    if day < 1 || day > dim {
        return None;
    }
    Some((year, month, day))
}

pub fn format_iso_date(year: i32, month: u32, day: u32) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

pub fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// `closing_date + 12 calendar months`, clamping to the last day of the target month.
pub fn unlock_date_from_closing(closing_date: &str) -> Option<String> {
    let (year, month, day) = parse_iso_date(closing_date)?;
    let target_year = year + 1;
    let dim = days_in_month(target_year, month);
    let target_day = day.min(dim);
    Some(format_iso_date(target_year, month, target_day))
}

/// Weekday: 0 = Sunday .. 6 = Saturday. Sakamoto's method.
pub fn weekday(year: i32, month: u32, day: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut y = year;
    if month < 3 {
        y -= 1;
    }
    ((y + y / 4 - y / 100 + y / 400 + T[(month - 1) as usize] + day as i32).rem_euclid(7)) as u32
}

fn nth_weekday_of_month(year: i32, month: u32, weekday_wanted: u32, n: u32) -> u32 {
    let mut count = 0;
    for day in 1..=days_in_month(year, month) {
        if weekday(year, month, day) == weekday_wanted {
            count += 1;
            if count == n {
                return day;
            }
        }
    }
    1
}

/// America/Chicago is UTC-5 during DST, otherwise UTC-6.
/// DST starts second Sunday in March, ends first Sunday in November.
pub fn chicago_is_dst(year: i32, month: u32, day: u32) -> bool {
    let start = nth_weekday_of_month(year, 3, 0, 2);
    let end = nth_weekday_of_month(year, 11, 0, 1);
    if month > 3 && month < 11 {
        return true;
    }
    if month < 3 || month > 11 {
        return false;
    }
    if month == 3 {
        return day >= start;
    }
    day < end
}

/// UTC instant of 00:00:00 America/Chicago on `unlock_date`.
pub fn unlock_at_utc(unlock_date: &str) -> Option<String> {
    let (year, month, day) = parse_iso_date(unlock_date)?;
    let offset_hours = if chicago_is_dst(year, month, day) { 5 } else { 6 };
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{offset_hours:02}:00:00Z"
    ))
}

pub fn unlock_at_ct(unlock_date: &str) -> Option<String> {
    let (year, month, day) = parse_iso_date(unlock_date)?;
    let offset = if chicago_is_dst(year, month, day) {
        "-05:00"
    } else {
        "-06:00"
    };
    Some(format!("{year:04}-{month:02}-{day:02}T00:00:00{offset}"))
}

/// Parse `YYYY-MM-DDTHH:MM:SSZ` (seconds optional fraction ignored if present after Z).
pub fn parse_iso_utc(value: &str) -> Option<(i32, u32, u32, u32, u32, u32)> {
    if value.len() < 20 || !value.ends_with('Z') {
        return None;
    }
    let (date, time) = value.split_once('T')?;
    let (year, month, day) = parse_iso_date(date)?;
    let time = time.trim_end_matches('Z');
    let parts: Vec<&str> = time.split(':').collect();
    if parts.len() < 2 {
        return None;
    }
    let hour: u32 = parts[0].parse().ok()?;
    let minute: u32 = parts[1].parse().ok()?;
    let second: u32 = if parts.len() > 2 {
        parts[2].split('.').next()?.parse().ok()?
    } else {
        0
    };
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some((year, month, day, hour, minute, second))
}

pub fn minutes_between(start: &str, end: &str) -> Option<i64> {
    Some(unix_seconds(end)? - unix_seconds(start)?).map(|s| s / 60)
}

pub fn unix_seconds(iso: &str) -> Option<i64> {
    let (y, m, d, hh, mm, ss) = parse_iso_utc(iso)?;
    Some(days_from_civil(y, m, d) * 86400 + (hh as i64) * 3600 + (mm as i64) * 60 + ss as i64)
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let mut y = year as i64;
    let m = month as i64;
    let d = day as i64;
    y -= if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Convert a UTC timestamp to America/Chicago civil time.
pub fn utc_to_chicago(iso: &str) -> Option<(i32, u32, u32, u32, u32, u32)> {
    let secs = unix_seconds(iso)?;
    // Probe both offsets; pick the one whose Chicago civil time maps back.
    for offset in [5_i64, 6] {
        let local = secs - offset * 3600;
        let (y, m, d, hh, mm, ss) = civil_from_unix(local);
        if chicago_is_dst(y, m, d) == (offset == 5) {
            // Around the 2am transition this can be ambiguous; either stamp is acceptable for hour checks.
            return Some((y, m, d, hh, mm, ss));
        }
    }
    let local = secs - 6 * 3600;
    Some(civil_from_unix(local))
}

fn civil_from_unix(local_secs: i64) -> (i32, u32, u32, u32, u32, u32) {
    let days = local_secs.div_euclid(86400);
    let tod = local_secs.rem_euclid(86400) as u32;
    let hh = tod / 3600;
    let mm = (tod % 3600) / 60;
    let ss = tod % 60;
    let (y, m, d) = civil_from_days(days);
    (y, m, d, hh, mm, ss)
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y as i32, m as u32, d as u32)
}

pub fn add_days(year: i32, month: u32, day: u32, delta: i32) -> (i32, u32, u32) {
    let days = days_from_civil(year, month, day) + delta as i64;
    civil_from_days(days)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlock_plus_twelve_calendar_months() {
        assert_eq!(
            unlock_date_from_closing("2027-03-15").as_deref(),
            Some("2028-03-15")
        );
        assert_eq!(
            unlock_date_from_closing("2028-02-29").as_deref(),
            Some("2029-02-28")
        );
    }

    #[test]
    fn rejects_impossible_dates() {
        assert!(parse_iso_date("2027-02-29").is_none());
        assert!(parse_iso_date("2027-13-01").is_none());
        assert!(parse_iso_date("03-15-2027").is_none());
    }

    #[test]
    fn chicago_midnight_winter_and_summer() {
        assert_eq!(
            unlock_at_utc("2028-03-15").as_deref(),
            Some("2028-03-15T05:00:00Z")
        );
        assert_eq!(
            unlock_at_utc("2028-01-15").as_deref(),
            Some("2028-01-15T06:00:00Z")
        );
    }
}
