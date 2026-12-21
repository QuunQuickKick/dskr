//! 更新日時・生成日時の表示用フォーマット。

/// ローカル時刻の内訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LocalParts {
    year: i64,
    month: u32,
    day: u32,
    day_of_week: u32,
    hour: u32,
    minute: u32,
    second: u32,
}

/// エポック秒をローカル時刻の `YYYY-MM-DD HH:MM` にする。
/// ローカル時刻を取得できない環境では UTC にフォールバックする。
pub fn local_datetime(secs: i64) -> String {
    match local_parts(secs) {
        Some(parts) => local_fixed_datetime(parts, false),
        None => utc_datetime(secs),
    }
}

/// エポック秒を UTC の `YYYY-MM-DD HH:MM` にする (テスト・フォールバック用)。
pub fn utc_datetime(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        sod / 3600,
        (sod % 3600) / 60
    )
}

fn utc_datetime_seconds(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

fn local_fixed_datetime(parts: LocalParts, seconds: bool) -> String {
    if seconds {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            parts.year, parts.month, parts.day, parts.hour, parts.minute, parts.second
        )
    } else {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            parts.year, parts.month, parts.day, parts.hour, parts.minute
        )
    }
}

/// エポック秒をローカル時刻・OS の地域設定 (ロケール) の日時文字列にする。
///
/// 例: ja-JP では `2026/12/21 11:30:00`、en-US では
/// `12/21/2026 11:30:00 AM` のような短い日付・時刻形式。
/// 取得できない場合は固定形式のローカル時刻、さらに UTC にフォールバックする。
pub fn locale_datetime(secs: i64) -> String {
    match local_parts(secs) {
        Some(parts) => {
            format_locale_datetime(secs, parts).unwrap_or_else(|| local_fixed_datetime(parts, true))
        }
        None => utc_datetime_seconds(secs),
    }
}

/// エポック秒をローカル時刻の `YYYYMMDD-HHMMSS` にする (出力ファイル名用)。
pub fn local_timestamp_slug(secs: i64) -> String {
    match local_parts(secs) {
        Some(parts) => format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            parts.year, parts.month, parts.day, parts.hour, parts.minute, parts.second
        ),
        None => {
            let days = secs.div_euclid(86_400);
            let sod = secs.rem_euclid(86_400);
            let (y, m, d) = civil_from_days(days);
            format!(
                "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
                sod / 3600,
                (sod % 3600) / 60,
                sod % 60
            )
        }
    }
}

#[cfg(windows)]
fn format_locale_datetime(_secs: i64, parts: LocalParts) -> Option<String> {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::Globalization::{
        GetDateFormatW, GetTimeFormatW, GetUserDefaultLCID, DATE_SHORTDATE,
    };

    let st = SYSTEMTIME {
        wYear: u16::try_from(parts.year).ok()?,
        wMonth: u16::try_from(parts.month).ok()?,
        wDayOfWeek: u16::try_from(parts.day_of_week).ok()?,
        wDay: u16::try_from(parts.day).ok()?,
        wHour: u16::try_from(parts.hour).ok()?,
        wMinute: u16::try_from(parts.minute).ok()?,
        wSecond: u16::try_from(parts.second).ok()?,
        wMilliseconds: 0,
    };
    let lcid = unsafe { GetUserDefaultLCID() };
    let mut date = [0u16; 128];
    let date_len = unsafe {
        GetDateFormatW(
            lcid,
            DATE_SHORTDATE,
            &st,
            std::ptr::null(),
            date.as_mut_ptr(),
            date.len() as i32,
        )
    };
    if date_len <= 0 || date_len as usize > date.len() {
        return None;
    }
    let mut time = [0u16; 128];
    let time_len = unsafe {
        GetTimeFormatW(
            lcid,
            0,
            &st,
            std::ptr::null(),
            time.as_mut_ptr(),
            time.len() as i32,
        )
    };
    if time_len <= 0 || time_len as usize > time.len() {
        return None;
    }
    let date_end = (date_len as usize).saturating_sub(1).min(date.len());
    let time_end = (time_len as usize).saturating_sub(1).min(time.len());
    Some(format!(
        "{} {}",
        String::from_utf16_lossy(&date[..date_end]),
        String::from_utf16_lossy(&time[..time_end])
    ))
}

#[cfg(unix)]
fn format_locale_datetime(secs: i64, _parts: LocalParts) -> Option<String> {
    use std::ffi::CStr;

    let empty = b"\0";
    let loc = unsafe {
        libc::newlocale(
            libc::LC_TIME_MASK,
            empty.as_ptr() as *const libc::c_char,
            std::ptr::null_mut(),
        )
    };
    if loc.is_null() {
        return None;
    }
    #[allow(deprecated)]
    let t = secs as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        unsafe {
            libc::freelocale(loc);
        }
        return None;
    }
    let prev = unsafe { libc::uselocale(loc) };
    if prev.is_null() {
        unsafe {
            libc::freelocale(loc);
        }
        return None;
    }
    let fmt = b"%x %X\0";
    let mut buf = [0 as libc::c_char; 256];
    let len = unsafe {
        libc::strftime(
            buf.as_mut_ptr(),
            buf.len(),
            fmt.as_ptr() as *const libc::c_char,
            &tm,
        )
    };
    unsafe {
        libc::uselocale(prev);
        libc::freelocale(loc);
    }
    if len == 0 {
        return None;
    }
    let s = unsafe { CStr::from_ptr(buf.as_ptr()) };
    s.to_str().ok().map(str::to_owned)
}

#[cfg(not(any(unix, windows)))]
fn format_locale_datetime(_secs: i64, _parts: LocalParts) -> Option<String> {
    None
}

#[cfg(unix)]
fn local_parts(secs: i64) -> Option<LocalParts> {
    // musl ターゲットでは libc::time_t の型エイリアスが deprecated なため、
    // localtime_r の ABI に合わせる型として必要。
    #[allow(deprecated)]
    let t = secs as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let r = unsafe { libc::localtime_r(&t, &mut tm) };
    if r.is_null() {
        return None;
    }
    Some(LocalParts {
        year: tm.tm_year as i64 + 1900,
        month: (tm.tm_mon + 1) as u32,
        day: tm.tm_mday as u32,
        day_of_week: tm.tm_wday as u32,
        hour: tm.tm_hour as u32,
        minute: tm.tm_min as u32,
        second: tm.tm_sec as u32,
    })
}

#[cfg(windows)]
fn local_parts(secs: i64) -> Option<LocalParts> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

    // 1601-01-01 からの 100ns 単位。負の値は表現しない。
    if secs < 0 {
        return None;
    }
    let ticks = (secs as u128 + 11_644_473_600) * 10_000_000;
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    if unsafe { FileTimeToSystemTime(&ft, &mut utc) } == 0 {
        return None;
    }
    let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let ok = unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) } != 0;
    let st = if ok { local } else { utc };
    Some(LocalParts {
        year: st.wYear as i64,
        month: st.wMonth as u32,
        day: st.wDay as u32,
        day_of_week: st.wDayOfWeek as u32,
        hour: st.wHour as u32,
        minute: st.wMinute as u32,
        second: st.wSecond as u32,
    })
}

#[cfg(not(any(unix, windows)))]
fn local_parts(_secs: i64) -> Option<LocalParts> {
    None
}

/// 1970-01-01 からの経過日をグレゴリオ暦の年月日へ変換する。
pub(crate) fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_formatting() {
        assert_eq!(utc_datetime(0), "1970-01-01 00:00");
        assert_eq!(utc_datetime(1_704_067_200), "2024-01-01 00:00");
        assert_eq!(utc_datetime(1_704_067_200 + 3_661), "2024-01-01 01:01");
        assert_eq!(utc_datetime(-1), "1969-12-31 23:59");
        assert_eq!(utc_datetime_seconds(0), "1970-01-01 00:00:00");
        assert_eq!(utc_datetime_seconds(3_661), "1970-01-01 01:01:01");
    }

    #[test]
    fn local_format_has_expected_shape() {
        let s = local_datetime(1_704_067_200);
        assert_eq!(s.len(), 16, "{s}");
        assert_eq!(&s[4..5], "-");
        assert_eq!(&s[7..8], "-");
        assert_eq!(&s[10..11], " ");
        assert_eq!(&s[13..14], ":");
    }

    #[test]
    fn locale_datetime_is_non_empty_and_contains_digits() {
        let s = locale_datetime(1_704_067_200);
        assert!(s.chars().any(|c| c.is_ascii_digit()), "{s:?}");
        assert!(s.chars().any(|c| !c.is_ascii_digit()), "{s:?}");
    }

    #[test]
    fn local_timestamp_slug_has_expected_shape() {
        let s = local_timestamp_slug(1_704_067_200);
        assert_eq!(s.len(), 15, "{s}");
        assert_eq!(&s[8..9], "-");
    }

    #[test]
    fn fixed_datetime_formats_with_seconds() {
        let parts = LocalParts {
            year: 2026,
            month: 12,
            day: 21,
            day_of_week: 1,
            hour: 9,
            minute: 5,
            second: 7,
        };
        assert_eq!(local_fixed_datetime(parts, false), "2026-12-21 09:05");
        assert_eq!(local_fixed_datetime(parts, true), "2026-12-21 09:05:07");
    }
}
