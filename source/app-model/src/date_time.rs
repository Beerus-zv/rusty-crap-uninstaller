//! Minimal `System.DateTime` port: 100 ns ticks since 0001-01-01.
//!
//! Registry install dates are Unspecified-kind, whole-second values. The
//! struct keeps the full tick count so arithmetic and XML/JSON rendering
//! match the C# model without pulling a date crate.

/// C# `DateTimeKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DateTimeKind {
    #[default]
    Unspecified,
    Local,
    Utc,
}

/// C# `DateTime` stored as ticks since 0001-01-01T00:00:00 plus the kind and
/// (for Local values) the UTC offset in minutes at that instant. Default is
/// `DateTime.MinValue` (0 ticks, Unspecified).
#[derive(Debug, Clone, Copy)]
pub struct DateTimeValue {
    ticks: i64,
    kind: DateTimeKind,
    offset_minutes: i16,
}

// C# DateTime equality and ordering compare wall-clock ticks, ignoring Kind.
impl PartialEq for DateTimeValue {
    fn eq(&self, other: &Self) -> bool {
        self.ticks == other.ticks
    }
}
impl Eq for DateTimeValue {}
impl PartialOrd for DateTimeValue {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for DateTimeValue {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.ticks.cmp(&other.ticks)
    }
}
impl std::hash::Hash for DateTimeValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.ticks.hash(state);
    }
}
impl Default for DateTimeValue {
    fn default() -> Self {
        Self::MIN_VALUE
    }
}

const TICKS_PER_SECOND: i64 = 10_000_000;
const TICKS_PER_MINUTE: i64 = 60 * TICKS_PER_SECOND;
const TICKS_PER_HOUR: i64 = 60 * TICKS_PER_MINUTE;
const TICKS_PER_DAY: i64 = 24 * TICKS_PER_HOUR;
/// Days from 0001-01-01 to 1970-01-01 (Unix epoch).
const DAYS_BEFORE_EPOCH: i64 = 719_162;
const EPOCH_DIFF: i64 = 504_911_232_000_000_000;

impl DateTimeValue {
    pub const MIN_VALUE: DateTimeValue = DateTimeValue {
        ticks: 0,
        kind: DateTimeKind::Unspecified,
        offset_minutes: 0,
    };

    pub fn from_ticks(ticks: i64) -> Self {
        DateTimeValue {
            ticks,
            kind: DateTimeKind::Unspecified,
            offset_minutes: 0,
        }
    }

    pub fn ticks(self) -> i64 {
        self.ticks
    }

    pub fn kind(self) -> DateTimeKind {
        self.kind
    }

    /// Convert a Win32 FILETIME (100 ns intervals since 1601-01-01 UTC) as
    /// returned by `System.IO.File.GetCreationTimeUtc` / `GetLastWriteTimeUtc`.
    pub fn from_filetime(ticks_since_1601: u64) -> Self {
        DateTimeValue {
            ticks: ticks_since_1601 as i64 + EPOCH_DIFF,
            kind: DateTimeKind::Utc,
            offset_minutes: 0,
        }
    }

    /// `File.GetCreationTime` / `Directory.GetCreationTime`: takes a FILETIME
    /// (UTC, as stored in `std::fs::Metadata`) and applies the current time
    /// zone's DST rules for that instant. The full 100 ns resolution is kept
    /// by adding the minute offset to the UTC ticks rather than rebuilding
    /// from SYSTEMTIME fields.
    pub fn from_local_filetime(ticks_since_1601: u64) -> Self {
        use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows::Win32::System::Time::{
            FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime,
        };
        let utc = FILETIME {
            dwLowDateTime: (ticks_since_1601 & 0xFFFF_FFFF) as u32,
            dwHighDateTime: (ticks_since_1601 >> 32) as u32,
        };
        let mut st = SYSTEMTIME::default();
        // SAFETY: valid FILETIME pointer and zeroed SYSTEMTIME out-param.
        if unsafe { FileTimeToSystemTime(&utc, &mut st) }.is_ok() {
            let mut local = SYSTEMTIME::default();
            // SAFETY: None selects the current time zone; both structs are valid.
            if unsafe { SystemTimeToTzSpecificLocalTime(None, &st, &mut local) }.is_ok() {
                let utc_minutes = systemtime_minutes(
                    st.wYear as i64,
                    st.wMonth as i64,
                    st.wDay as i64,
                    st.wHour as i64,
                    st.wMinute as i64,
                );
                let local_minutes = systemtime_minutes(
                    local.wYear as i64,
                    local.wMonth as i64,
                    local.wDay as i64,
                    local.wHour as i64,
                    local.wMinute as i64,
                );
                let offset = (local_minutes - utc_minutes) as i16;
                let utc_ticks = ticks_since_1601 as i64 + EPOCH_DIFF;
                return DateTimeValue {
                    ticks: utc_ticks + offset as i64 * TICKS_PER_MINUTE,
                    kind: DateTimeKind::Local,
                    offset_minutes: offset,
                };
            }
        }
        DateTimeValue {
            ticks: ticks_since_1601 as i64 + EPOCH_DIFF,
            kind: DateTimeKind::Local,
            offset_minutes: 0,
        }
    }

    /// Marks an existing wall-clock value as Local, deriving the UTC offset
    /// for that local time from the current time zone's DST rules.
    pub fn mark_local(self) -> Self {
        use windows::Win32::Foundation::SYSTEMTIME;
        use windows::Win32::System::Time::TzSpecificLocalTimeToSystemTime;
        let (y, m, d, hh, mm, ss, fraction) = self.civil();
        let local = SYSTEMTIME {
            wYear: y as u16,
            wMonth: m as u16,
            wDayOfWeek: 0,
            wDay: d as u16,
            wHour: hh as u16,
            wMinute: mm as u16,
            wSecond: ss as u16,
            wMilliseconds: (fraction / 10_000) as u16,
        };
        let mut utc = SYSTEMTIME::default();
        // SAFETY: None selects the current time zone; both structs are valid.
        let offset = if unsafe { TzSpecificLocalTimeToSystemTime(None, &local, &mut utc) }.is_ok() {
            let local_minutes = systemtime_minutes(y as i64, m as i64, d as i64, hh as i64, mm as i64);
            let utc_minutes = systemtime_minutes(
                utc.wYear as i64,
                utc.wMonth as i64,
                utc.wDay as i64,
                utc.wHour as i64,
                utc.wMinute as i64,
            );
            (local_minutes - utc_minutes) as i16
        } else {
            0
        };
        DateTimeValue {
            ticks: self.ticks,
            kind: DateTimeKind::Local,
            offset_minutes: offset,
        }
    }

    /// `new DateTime(year, month, day, hour, minute, second)`.
    pub fn new(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> Self {
        let days = days_from_civil(year as i64, month as i64, day as i64) + DAYS_BEFORE_EPOCH;
        let ticks = days * TICKS_PER_DAY
            + hour as i64 * TICKS_PER_HOUR
            + minute as i64 * TICKS_PER_MINUTE
            + second as i64 * TICKS_PER_SECOND;
        DateTimeValue {
            ticks,
            kind: DateTimeKind::Unspecified,
            offset_minutes: 0,
        }
    }

    /// `DateTime.Date` at midnight.
    pub fn date(self) -> Self {
        DateTimeValue {
            ticks: self.ticks - self.ticks.rem_euclid(TICKS_PER_DAY),
            kind: self.kind,
            offset_minutes: self.offset_minutes,
        }
    }

    pub fn is_min_value(self) -> bool {
        self.ticks == 0
    }

    /// Total seconds since midnight (`TimeOfDay.TotalSeconds`).
    pub fn time_of_day_total_seconds(self) -> f64 {
        (self.ticks.rem_euclid(TICKS_PER_DAY)) as f64 / TICKS_PER_SECOND as f64
    }

    /// `(a - b).TotalHours` in C# semantics.
    pub fn total_hours_since(self, other: DateTimeValue) -> f64 {
        (self.ticks - other.ticks) as f64 / TICKS_PER_HOUR as f64
    }

    fn civil(self) -> (i32, u32, u32, u32, u32, u32, i64) {
        let days = self.ticks.div_euclid(TICKS_PER_DAY) - DAYS_BEFORE_EPOCH;
        let (year, month, day) = civil_from_days(days);
        let rem = self.ticks.rem_euclid(TICKS_PER_DAY);
        let hour = (rem / TICKS_PER_HOUR) as u32;
        let minute = ((rem % TICKS_PER_HOUR) / TICKS_PER_MINUTE) as u32;
        let second = ((rem % TICKS_PER_MINUTE) / TICKS_PER_SECOND) as u32;
        let fraction = rem % TICKS_PER_SECOND;
        (year as i32, month as u32, day as u32, hour, minute, second, fraction)
    }

    /// `yyyy-MM-dd` (invariant), used by the JSON serializer.
    pub fn format_iso_date(self) -> String {
        let (y, m, d, ..) = self.civil();
        format!("{y:04}-{m:02}-{d:02}")
    }

    /// `XmlConvert.ToString(DateTime)` as emitted by `XmlSerializer`:
    /// `yyyy-MM-ddTHH:mm:ss` with an optional trimmed fractional part and,
    /// for Local-kind values, a `±HH:MM` offset. Unspecified/Utc emit none.
    pub fn format_xml(self) -> String {
        let (y, m, d, hh, mm, ss, fraction) = self.civil();
        let mut out = format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}");
        if fraction != 0 {
            let frac = format!("{fraction:07}");
            let trimmed = frac.trim_end_matches('0');
            out.push('.');
            out.push_str(trimmed);
        }
        if self.kind == DateTimeKind::Local {
            let sign = if self.offset_minutes < 0 { '-' } else { '+' };
            let abs = self.offset_minutes.unsigned_abs();
            out.push(sign);
            out.push_str(&format!("{:02}:{:02}", abs / 60, abs % 60));
        }
        out
    }

    /// C# `ToShortDateString()`: formats with the current culture's
    /// `LOCALE_SSHORTDATE` pattern (date separator from `LOCALE_SDATE`).
    pub fn to_short_date_string(self) -> String {
        let pattern = kloc_tools::tools::windows_tools::get_short_date_pattern();
        self.format_short_date(&pattern)
    }

    /// Formats with a Windows short-date pattern (`d`, `dd`, `M`, `MM`,
    /// `yy`, `yyyy`; `'...'` literals; `/` expands to the locale separator).
    pub fn format_short_date(self, pattern: &str) -> String {
        let (y, m, d, ..) = self.civil();
        let date_sep = kloc_tools::tools::windows_tools::get_date_separator();
        let chars: Vec<char> = pattern.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        let mut in_quote = false;
        while i < chars.len() {
            let c = chars[i];
            if c == '\'' {
                in_quote = !in_quote;
                i += 1;
                continue;
            }
            if !in_quote && (c == 'd' || c == 'M' || c == 'y') {
                let start = i;
                while i < chars.len() && chars[i] == c {
                    i += 1;
                }
                let count = i - start;
                match c {
                    'd' => {
                        if count >= 2 {
                            out.push_str(&format!("{d:02}"));
                        } else {
                            out.push_str(&format!("{d}"));
                        }
                    }
                    'M' => {
                        if count >= 2 {
                            out.push_str(&format!("{m:02}"));
                        } else {
                            out.push_str(&format!("{m}"));
                        }
                    }
                    'y' => {
                        if count == 2 {
                            out.push_str(&format!("{:02}", y % 100));
                        } else {
                            out.push_str(&format!("{y:04}"));
                        }
                    }
                    _ => {}
                }
                continue;
            }
            if !in_quote && c == '/' {
                out.push_str(&date_sep);
            } else {
                out.push(c);
            }
            i += 1;
        }
        out
    }

    /// Parses registry-style date strings accepted by `DateTime.TryParse`:
    /// `yyyy-MM-dd`, `yyyy-MM-dd HH:mm:ss`, `yyyy-MM-ddTHH:mm:ss`,
    /// `yyyy/MM/dd`, optionally with a trailing time/fraction.
    pub fn parse(input: &str) -> Option<DateTimeValue> {
        let s = input.trim();
        if s.is_empty() {
            return None;
        }
        let (date_part, time_part) = split_date_time(s)?;
        let (y, m, d) = parse_date(date_part)?;
        let (hh, mm, ss, frac) = match time_part {
            Some(t) => parse_time(t)?,
            None => (0, 0, 0, 0),
        };
        let base = DateTimeValue::new(y, m, d, hh, mm, ss);
        Some(DateTimeValue {
            ticks: base.ticks + frac,
            kind: DateTimeKind::Unspecified,
            offset_minutes: 0,
        })
    }
}

/// Minutes since 0001-01-01 for a UTC wall-clock reading.
fn systemtime_minutes(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> i64 {
    (days_from_civil(year, month, day) + DAYS_BEFORE_EPOCH) * 24 * 60 + hour * 60 + minute
}

fn split_date_time(s: &str) -> Option<(&str, Option<&str>)> {
    if let Some(idx) = s.find(['T', ' ']) {
        let (d, t) = s.split_at(idx);
        Some((d, Some(&t[1..])))
    } else {
        Some((s, None))
    }
}

fn parse_date(s: &str) -> Option<(i32, u32, u32)> {
    let sep = if s.contains('-') {
        '-'
    } else if s.contains('/') {
        '/'
    } else if s.contains('.') {
        '.'
    } else {
        return None;
    };
    let parts: Vec<&str> = s.split(sep).collect();
    if parts.len() != 3 {
        return None;
    }
    let a: i32 = parts[0].parse().ok()?;
    let b: u32 = parts[1].parse().ok()?;
    let c: u32 = parts[2].parse().ok()?;
    if parts[0].len() == 4 {
        Some((a, b, c))
    } else {
        // M/d/yyyy (US fallback culture)
        Some((c as i32, a as u32, b))
    }
}

fn parse_time(s: &str) -> Option<(u32, u32, u32, i64)> {
    let (hms, frac) = match s.find('.') {
        Some(idx) => (&s[..idx], Some(&s[idx + 1..])),
        None => (s, None),
    };
    let parts: Vec<&str> = hms.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let hh: u32 = parts[0].parse().ok()?;
    let mm: u32 = parts[1].parse().ok()?;
    let ss: u32 = if parts.len() == 3 {
        parts[2].parse().ok()?
    } else {
        0
    };
    let frac_ticks = match frac {
        Some(f) => {
            let digits: String = f.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                0
            } else {
                let padded = format!("{digits:0<7}");
                padded[..7].parse::<i64>().ok()?
            }
        }
        None => 0,
    };
    Some((hh, mm, ss, frac_ticks))
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_civil() {
        let dt = DateTimeValue::new(2024, 5, 6, 7, 8, 9);
        assert_eq!(dt.format_iso_date(), "2024-05-06");
        assert_eq!(dt.format_xml(), "2024-05-06T07:08:09");
        assert_eq!(dt.time_of_day_total_seconds(), 7.0 * 3600.0 + 8.0 * 60.0 + 9.0);
        let parsed = DateTimeValue::parse("2024-05-06 07:08:09").unwrap();
        assert_eq!(parsed, dt);
        let parsed2 = DateTimeValue::parse("2024-05-06").unwrap();
        assert_eq!(parsed2, DateTimeValue::new(2024, 5, 6, 0, 0, 0));
    }

    #[test]
    fn min_value_formats() {
        let min = DateTimeValue::default();
        assert!(min.is_min_value());
        assert_eq!(min.format_xml(), "0001-01-01T00:00:00");
        assert_eq!(min.format_iso_date(), "0001-01-01");
    }

    #[test]
    fn short_date_pattern_matches_culture_layout() {
        let dt = DateTimeValue::new(2024, 5, 6, 7, 8, 9);
        assert_eq!(dt.format_short_date("d/MM/yyyy"), format!("6{sep}05{sep}2024", sep = kloc_tools::tools::windows_tools::get_date_separator()));
        assert_eq!(dt.format_short_date("MM/dd/yy"), format!("05{sep}06{sep}24", sep = kloc_tools::tools::windows_tools::get_date_separator()));
        assert_eq!(dt.format_short_date("yyyy-MM-dd"), "2024-05-06");
    }

    #[test]
    fn fractional_seconds() {
        let dt = DateTimeValue::from_ticks(DateTimeValue::new(2024, 1, 2, 3, 4, 5).ticks() + 1_230_000);
        assert_eq!(dt.format_xml(), "2024-01-02T03:04:05.123");
        assert_eq!(DateTimeValue::parse("2024-01-02T03:04:05.123").unwrap(), dt);
    }
}
