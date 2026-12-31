//! Small pure helpers shared by the scanners: the
//! whole-segment path test, the text-to-known-or-
//! unknown conversion, and the registry size and date
//! spellings.

use std::time::{Duration, SystemTime};
use upkeepme_core::app::{KnownOrUnknown, SizeSource, SizeValue};

/// Whether `path` is `prefix` itself or below it,
/// comparing whole segments case-insensitively, so
/// `C:\Windows2` is not below `C:\Windows`.
pub fn path_is_at_or_below(path: &str, prefix: &str) -> bool {
    fn segments(value: &str) -> Vec<&str> {
        value
            .trim_matches(['\\', '/', '"', ' '])
            .split(['\\', '/'])
            .filter(|segment| !segment.is_empty())
            .collect()
    }
    let path = segments(path);
    let prefix = segments(prefix);
    !prefix.is_empty()
        && prefix.len() <= path.len()
        && prefix
            .iter()
            .zip(&path)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// A plain text value: trimmed, and `Unknown` with a
/// reason when absent or blank.
pub(crate) fn text(value: Option<String>) -> KnownOrUnknown<String> {
    match value {
        Some(value) if !value.trim().is_empty() => KnownOrUnknown::known(value.trim().to_owned()),
        _ => KnownOrUnknown::unknown("value is missing or blank"),
    }
}

/// The registry `EstimatedSize`, in kilobytes: a number
/// as a string is accepted, as BCU accepts it. A value
/// above the signed DWORD range reads back negative (in
/// the references, a signed `int` or a text spelling of
/// one), so a negative number in the signed range wraps
/// by 2^32, as Mole's `Get-EstimatedSizeKB` does. A
/// non-number, a more negative value or an overflow is
/// `Unknown`, never zero.
pub(crate) fn size_from_registry(raw: Option<String>) -> KnownOrUnknown<SizeValue> {
    let Some(raw) = raw else {
        return KnownOrUnknown::unknown("EstimatedSize value is missing");
    };
    let Ok(signed) = raw.trim().parse::<i64>() else {
        return KnownOrUnknown::unknown(format!("EstimatedSize value {raw:?} is not a number"));
    };
    let kilobytes = if signed >= 0 {
        signed as u64
    } else if signed >= i32::MIN as i64 {
        (signed as i32 as u32) as u64
    } else {
        return KnownOrUnknown::unknown(format!(
            "EstimatedSize value {raw:?} is negative and does not fit a DWORD"
        ));
    };
    if kilobytes == 0 {
        return KnownOrUnknown::unknown(format!(
            "EstimatedSize value {raw:?} is 0, which is not a measured size"
        ));
    }
    match kilobytes.checked_mul(1024) {
        Some(bytes) => KnownOrUnknown::known(SizeValue {
            bytes,
            source: SizeSource::Registry,
        }),
        None => KnownOrUnknown::unknown(format!(
            "EstimatedSize value {raw:?} is too large to convert from kilobytes"
        )),
    }
}

/// The registry `InstallDate`: eight digits, `YYYYMMDD`,
/// with BCU's fallback to `YYYYDDMM` when the first
/// reading is not a real date. Anything else is
/// `Unknown`, never the epoch.
pub(crate) fn date_from_registry(raw: Option<String>) -> KnownOrUnknown<SystemTime> {
    let Some(raw) = raw else {
        return KnownOrUnknown::unknown("InstallDate value is missing");
    };
    let bytes = raw.as_bytes();
    if raw.len() != 8 || !bytes.iter().all(|byte| byte.is_ascii_digit()) {
        return KnownOrUnknown::unknown(format!(
            "InstallDate value {raw:?} is not an eight-digit date"
        ));
    }
    let digits = |start: usize| raw[start..start + 2].parse::<u32>().unwrap_or(0);
    let year = raw[..4].parse::<i64>().unwrap_or(0);
    let first = digits(4);
    let second = digits(6);
    for (month, day) in [(first, second), (second, first)] {
        if valid_date(year, month, day) {
            let seconds = days_from_civil(year, month, day) * 86_400;
            let when = if seconds >= 0 {
                SystemTime::UNIX_EPOCH + Duration::from_secs(seconds as u64)
            } else {
                SystemTime::UNIX_EPOCH - Duration::from_secs((-seconds) as u64)
            };
            return KnownOrUnknown::known(when);
        }
    }
    KnownOrUnknown::unknown(format!("InstallDate value {raw:?} is not a YYYYMMDD date"))
}

pub(crate) fn valid_date(year: i64, month: u32, day: u32) -> bool {
    (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month)
}

pub(crate) fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Days from 1970-01-01 to a civil date, using the
/// Howard Hinnant `days_from_civil` algorithm.
pub(crate) fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let adjusted_year = if month <= 2 { year - 1 } else { year };
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let year_of_era = adjusted_year - era * 400;
    let month_prime = ((month + 9) % 12) as i64;
    let day_of_year = (153 * month_prime + 2) / 5 + day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}
