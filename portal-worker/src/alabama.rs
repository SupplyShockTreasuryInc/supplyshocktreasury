//! Alabama child-labor checks for a 16-year-old worker (Ala. Code § 25-8-36).
//! Enrolled 16- and 17-year-olds may not work between 10:00 p.m. and 5:00 a.m.
//! on a night preceding a school day. Daily and weekly totals are tracked.

use crate::dates::{add_days, utc_to_chicago, weekday};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComplianceReport {
    pub status: &'static str,
    pub flags: Vec<String>,
    pub daily_minutes: i64,
    pub weekly_minutes: i64,
}

pub fn evaluate_shift(
    login_at: &str,
    logout_at: Option<&str>,
    worker_age: i64,
    school_in_session: bool,
    prior_week_minutes: i64,
) -> ComplianceReport {
    let mut flags = Vec::new();
    if worker_age < 16 {
        flags.push("worker_under_16".to_string());
    }
    let Some((y, m, d, hh, mm, _ss)) = utc_to_chicago(login_at) else {
        flags.push("invalid_login_timestamp".to_string());
        return report(flags, 0, prior_week_minutes);
    };

    let next = add_days(y, m, d, 1);
    let next_is_school = school_in_session && is_weekday(next.0, next.1, next.2);
    let login_minutes = (hh * 60 + mm) as i64;

    if worker_age >= 16 && worker_age <= 18 && school_in_session {
        // Night preceding a school day: 22:00–05:00.
        if next_is_school && login_minutes >= 22 * 60 {
            flags.push("night_before_school_day_after_10pm".to_string());
        }
        if is_weekday(y, m, d) && login_minutes < 5 * 60 {
            flags.push("before_5am_on_school_day".to_string());
        }
    }

    let mut duration = 0;
    if let Some(out) = logout_at {
        if let Some((oy, om, od, oh, omins, _)) = utc_to_chicago(out) {
            duration = crate::dates::minutes_between(login_at, out).unwrap_or(0).max(0);
            if worker_age >= 16 && worker_age <= 18 && school_in_session {
                let logout_minutes = (oh * 60 + omins) as i64;
                let logout_next = add_days(oy, om, od, 1);
                let logout_next_school =
                    school_in_session && is_weekday(logout_next.0, logout_next.1, logout_next.2);
                if logout_next_school && logout_minutes > 22 * 60 {
                    flags.push("logout_after_10pm_before_school_day".to_string());
                }
                if logout_minutes < 5 * 60 && is_weekday(oy, om, od) {
                    flags.push("logout_before_5am_on_school_day".to_string());
                }
            }
        } else {
            flags.push("invalid_logout_timestamp".to_string());
        }
    }

    report(flags, duration, prior_week_minutes + duration)
}

fn is_weekday(year: i32, month: u32, day: u32) -> bool {
    let wd = weekday(year, month, day);
    (1..=5).contains(&wd)
}

fn report(flags: Vec<String>, daily_minutes: i64, weekly_minutes: i64) -> ComplianceReport {
    ComplianceReport {
        status: if flags.is_empty() { "ok" } else { "review" },
        flags,
        daily_minutes,
        weekly_minutes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_16yo_after_10pm_before_school_day() {
        // 2026-12-24 is Thursday. 22:30 CT = 04:30 UTC next day in winter (UTC-6).
        let report = evaluate_shift(
            "2026-12-25T04:30:00Z",
            Some("2026-12-25T05:00:00Z"),
            16,
            true,
            0,
        );
        assert_eq!(report.status, "review");
        assert!(report
            .flags
            .iter()
            .any(|f| f.contains("10pm") || f.contains("after_10pm")));
    }

    #[test]
    fn allows_afternoon_school_day_shift() {
        // 2026-12-23 Wednesday 15:00-17:00 CT = 21:00-23:00 UTC.
        let report = evaluate_shift(
            "2026-12-23T21:00:00Z",
            Some("2026-12-23T23:00:00Z"),
            16,
            true,
            0,
        );
        assert_eq!(report.status, "ok");
        assert_eq!(report.daily_minutes, 120);
    }

    #[test]
    fn tracks_weekly_totals() {
        let report = evaluate_shift(
            "2026-12-23T21:00:00Z",
            Some("2026-12-23T23:00:00Z"),
            16,
            true,
            300,
        );
        assert_eq!(report.weekly_minutes, 420);
    }
}
