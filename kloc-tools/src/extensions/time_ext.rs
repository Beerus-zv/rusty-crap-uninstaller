//! Port of `Klocman.Extensions.TimeExtensions` (C# `TimeExtensions.cs`).

use std::time::{SystemTime, UNIX_EPOCH};

use crate::properties::*;

/// Get fuzzy time string as spoken at `now` when referring to `past`.
/// For example "6 years ago", "3 months ago", "Just now".
///
/// Mirrors `DateTime.Subtract`: negative differences (past in the future)
/// produce negative `Days`/`Hours`/`Minutes`, which all comparisons reject,
/// yielding "Just now".
pub fn to_fuzzy_time_since_string(past: SystemTime, now: SystemTime) -> String {
    let (secs, subsec_nanos): (i128, u32) = match now.duration_since(past) {
        Ok(d) => (d.as_secs() as i128, d.subsec_nanos()),
        Err(e) => {
            let d = e.duration();
            let mut secs = -(d.as_secs() as i128);
            let mut nanos = d.subsec_nanos();
            if nanos > 0 {
                secs -= 1;
                nanos = 1_000_000_000 - nanos;
            }
            (secs, nanos)
        }
    };
    let _ = subsec_nanos;
    // DateTime subtraction: whole days, then remaining hours/minutes as in .NET.
    let total_minutes = secs / 60;
    let total_hours = secs / 3600;
    let days = (secs / 86400) as i64;

    let years = days / 365;
    if years > 0 {
        if years == 1 {
            return TO_FUZZY_YEARS_SINGLE.to_string();
        }
        return TO_FUZZY_YEARS_SINCE.replace("{0}", &years.to_string());
    }

    let months = ((days % 365) / 30) as i64;
    if months > 0 {
        if months == 1 {
            return TO_FUZZY_MONTHS_SINGLE.to_string();
        }
        return TO_FUZZY_MONTHS_SINCE.replace("{0}", &months.to_string());
    }

    if days > 0 {
        if days == 1 {
            return TO_FUZZY_DAYS_SINGLE.to_string();
        }
        return TO_FUZZY_DAYS_SINCE.replace("{0}", &days.to_string());
    }

    // .NET TimeSpan.Hours: signed component of the remainder, -23..=23.
    let hours = total_hours % 24;
    if hours > 0 {
        if hours == 1 {
            return TO_FUZZY_HOURS_SINGLE.to_string();
        }
        return TO_FUZZY_HOURS_SINCE.replace("{0}", &hours.to_string());
    }

    // .NET TimeSpan.Minutes: signed component of the remainder, -59..=59.
    let minutes = total_minutes % 60;
    if minutes > 0 {
        if minutes == 1 {
            return TO_FUZZY_MINUTES_SINGLE.to_string();
        }
        return TO_FUZZY_MINUTES_SINCE.replace("{0}", &minutes.to_string());
    }

    TO_FUZZY_JUST_NOW.to_string()
}

/// `DateTime.Now` equivalent as `SystemTime`.
pub fn now() -> SystemTime {
    SystemTime::now()
}

/// Helper: build a `SystemTime` from unix seconds.
pub fn from_unix_secs(secs: u64) -> SystemTime {
    UNIX_EPOCH + std::time::Duration::from_secs(secs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn fuzzy_strings() {
        let now = from_unix_secs(1_700_000_000);
        assert_eq!(
            to_fuzzy_time_since_string(now - Duration::from_secs(10), now),
            "Just now"
        );
        assert_eq!(
            to_fuzzy_time_since_string(now - Duration::from_secs(60), now),
            "One minute ago"
        );
        assert_eq!(
            to_fuzzy_time_since_string(now - Duration::from_secs(120), now),
            "2 minutes ago"
        );
        assert_eq!(
            to_fuzzy_time_since_string(now - Duration::from_secs(3600), now),
            "One hour ago"
        );
        assert_eq!(
            to_fuzzy_time_since_string(now - Duration::from_secs(86400), now),
            "Yesterday"
        );
        assert_eq!(
            to_fuzzy_time_since_string(now - Duration::from_secs(3 * 86400), now),
            "3 days ago"
        );
        assert_eq!(
            to_fuzzy_time_since_string(now - Duration::from_secs(31 * 86400), now),
            "One month ago"
        );
        assert_eq!(
            to_fuzzy_time_since_string(now - Duration::from_secs(365 * 86400), now),
            "One year ago"
        );
        assert_eq!(
            to_fuzzy_time_since_string(now - Duration::from_secs(3 * 365 * 86400), now),
            "3 years ago"
        );
        // Future timestamp -> Just now (mirrors C# behaviour).
        assert_eq!(
            to_fuzzy_time_since_string(now + Duration::from_secs(600), now),
            "Just now"
        );
    }
}
