//! FILETIME helpers: current time, ISO 8601 (for XPath queries and XML), and the user's
//! locale formats for display.

use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};

/// 100-ns ticks per millisecond.
pub const TICKS_PER_MS: u64 = 10_000;
/// Milliseconds in a minute, an hour and a day.
pub const MS_PER_MINUTE: u64 = 60_000;
pub const MS_PER_HOUR: u64 = 60 * MS_PER_MINUTE;
pub const MS_PER_DAY: u64 = 24 * MS_PER_HOUR;

pub fn now() -> u64 {
    let mut ft = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    unsafe { windows_sys::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime(&mut ft) };
    ft.dwLowDateTime as u64 | (ft.dwHighDateTime as u64) << 32
}

fn to_systemtime(ft: u64) -> Option<SYSTEMTIME> {
    use windows_sys::Win32::System::Time::FileTimeToSystemTime;
    let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    (unsafe { FileTimeToSystemTime(&f, &mut st) } != 0).then_some(st)
}

fn from_systemtime(st: &SYSTEMTIME) -> Option<u64> {
    use windows_sys::Win32::System::Time::SystemTimeToFileTime;
    let mut f = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    (unsafe { SystemTimeToFileTime(st, &mut f) } != 0).then_some(f.dwLowDateTime as u64 | (f.dwHighDateTime as u64) << 32)
}

/// UTC FILETIME → local SYSTEMTIME.
pub fn to_local(ft: u64) -> Option<SYSTEMTIME> {
    use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
    let utc = to_systemtime(ft)?;
    let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
    (unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) } != 0).then_some(local)
}

/// Local SYSTEMTIME → UTC FILETIME.
pub fn from_local(st: &SYSTEMTIME) -> Option<u64> {
    use windows_sys::Win32::System::Time::TzSpecificLocalTimeToSystemTime;
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    if unsafe { TzSpecificLocalTimeToSystemTime(std::ptr::null(), st, &mut utc) } == 0 {
        return None;
    }
    from_systemtime(&utc)
}

/// "2026-11-11T08:15:30.1234567Z": the form event XML and XPath time comparisons use.
pub fn iso8601(ft: u64) -> String {
    match to_systemtime(ft) {
        Some(st) => format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:07}Z",
            st.wYear,
            st.wMonth,
            st.wDay,
            st.wHour,
            st.wMinute,
            st.wSecond,
            ft % 10_000_000
        ),
        None => String::new(),
    }
}

/// Parses "YYYY-MM-DDTHH:MM:SS[.fffffff]Z" (UTC).
pub fn parse_iso8601(s: &str) -> Option<u64> {
    let s = s.trim().trim_end_matches('Z');
    let (date, time) = s.split_once('T').unwrap_or((s, "00:00:00"));
    let mut d = date.split('-').map(|p| p.parse::<u16>().ok());
    let (year, month, day) = (d.next()??, d.next()??, d.next()??);
    let (hms, frac) = time.split_once('.').unwrap_or((time, ""));
    let mut t = hms.split(':').map(|p| p.parse::<u16>().ok());
    let (h, m, sec) = (t.next()??, t.next().flatten().unwrap_or(0), t.next().flatten().unwrap_or(0));
    let st = SYSTEMTIME { wYear: year, wMonth: month, wDayOfWeek: 0, wDay: day, wHour: h, wMinute: m, wSecond: sec, wMilliseconds: 0 };
    let base = from_systemtime(&st)?;
    let mut digits: String = frac.chars().take_while(|c| c.is_ascii_digit()).take(7).collect();
    while digits.len() < 7 && !digits.is_empty() {
        digits.push('0');
    }
    Some(base + digits.parse::<u64>().unwrap_or(0))
}

/// Date and time in the user's formats: short date and long time, like Event Viewer.
pub fn display_local(ft: u64, with_ms: bool) -> String {
    match to_local(ft) {
        Some(st) => format_systemtime(&st, ft, with_ms),
        None => String::new(),
    }
}

/// Same as `display_local`, but in UTC.
pub fn display_utc(ft: u64, with_ms: bool) -> String {
    match to_systemtime(ft) {
        Some(st) => format!("{} UTC", format_systemtime(&st, ft, with_ms)),
        None => String::new(),
    }
}

fn format_systemtime(st: &SYSTEMTIME, ft: u64, with_ms: bool) -> String {
    use windows_sys::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx};
    let mut d = [0u16; 80];
    let mut t = [0u16; 80];
    unsafe {
        let nd = GetDateFormatEx(std::ptr::null(), DATE_SHORTDATE, st, std::ptr::null(), d.as_mut_ptr(), 80, std::ptr::null());
        let nt = GetTimeFormatEx(std::ptr::null(), 0, st, std::ptr::null(), t.as_mut_ptr(), 80);
        if nd <= 1 || nt <= 1 {
            return String::new();
        }
        let date = String::from_utf16_lossy(&d[..nd as usize - 1]);
        let mut time = String::from_utf16_lossy(&t[..nt as usize - 1]);
        if with_ms {
            // Insert milliseconds after the seconds: "3:45:12.345 PM".
            let ms = format!(".{:03}", (ft / TICKS_PER_MS) % 1000);
            let sec = format!("{:02}", st.wSecond);
            if let Some(pos) = time.rfind(&sec) {
                time.insert_str(pos + sec.len(), &ms);
            } else {
                time.push_str(&ms);
            }
        }
        format!("{date} {time}")
    }
}

/// Parses a local date and time typed by the user: "2026-11-11 14:30", "2026-11-11",
/// "11/11/2026 2:30 PM" (the user's short date order), with optional seconds.
pub fn parse_local(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let pm = lower.contains("pm");
    let am = lower.contains("am");
    let cleaned: String = lower.replace("am", " ").replace("pm", " ").replace('t', " ");
    let mut parts = cleaned.split_whitespace();
    let date = parts.next()?;
    let time = parts.next().unwrap_or("0:00");

    let nums: Vec<u16> = date.split(['-', '/', '.']).filter_map(|p| p.parse().ok()).collect();
    if nums.len() != 3 {
        return None;
    }
    let (year, month, day) = if nums[0] > 31 {
        (nums[0], nums[1], nums[2])
    } else if day_first() {
        (nums[2], nums[1], nums[0])
    } else {
        (nums[2], nums[0], nums[1])
    };
    let t: Vec<u16> = time.split(':').filter_map(|p| p.parse().ok()).collect();
    let mut hour = *t.first().unwrap_or(&0);
    if pm && hour < 12 {
        hour += 12;
    }
    if am && hour == 12 {
        hour = 0;
    }
    let st = SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDayOfWeek: 0,
        wDay: day,
        wHour: hour,
        wMinute: *t.get(1).unwrap_or(&0),
        wSecond: *t.get(2).unwrap_or(&0),
        wMilliseconds: 0,
    };
    if !(1601..=30827).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 {
        return None;
    }
    from_local(&st)
}

/// The span of local time a typed date or time names, as (start, end) with the end exclusive:
/// "2026-11-11" is that day, "2026-11-11T14" that hour, "…T14:30" that minute and
/// "…T14:30:05" that second.
pub fn parse_local_span(text: &str) -> Option<(u64, u64)> {
    let start = parse_local(text)?;
    let time = text.trim().split_once(['T', 't', ' ']).map(|(_, t)| t).unwrap_or("");
    let parts = if time.trim().is_empty() { 0 } else { time.split(':').count() };
    let seconds: u64 = match parts {
        0 => 24 * 60 * 60,
        1 => 60 * 60,
        2 => 60,
        _ => 1,
    };
    Some((start, start + seconds * 1000 * TICKS_PER_MS))
}

/// "2026-11-11T14:30:00" in local time: `edit_local` without the space, for the search box's
/// `time:` term.
pub fn search_local(ft: u64) -> String {
    edit_local(ft).replace(' ', "T")
}

/// True when the user's short date format puts the day before the month.
fn day_first() -> bool {
    use windows_sys::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SSHORTDATE};
    let mut buf = [0u16; 80];
    let n = unsafe { GetLocaleInfoEx(std::ptr::null(), LOCALE_SSHORTDATE, buf.as_mut_ptr(), 80) };
    let f = String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize]).to_ascii_lowercase();
    match (f.find('d'), f.find('m')) {
        (Some(d), Some(m)) => d < m,
        _ => false,
    }
}

/// "2026-11-11 14:30:00" in local time: an unambiguous form for text boxes.
pub fn edit_local(ft: u64) -> String {
    match to_local(ft) {
        Some(st) => format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_time_names_a_span_as_wide_as_its_precision() {
        const SECOND: u64 = 1000 * TICKS_PER_MS;
        let span = |t: &str| parse_local_span(t).map(|(a, b)| (b - a) / SECOND);
        assert_eq!(span("2026-11-11"), Some(24 * 60 * 60));
        assert_eq!(span("2026-11-11T14"), Some(60 * 60));
        assert_eq!(span("2026-11-11T14:30"), Some(60));
        assert_eq!(span("2026-11-11 14:30:05"), Some(1));
        assert_eq!(span("yesterday"), None);
        // What the app writes into the search box reads back as the same second.
        let start = parse_local("2026-11-11 14:30:05").unwrap();
        assert_eq!(search_local(start), "2026-11-11T14:30:05");
        assert_eq!(parse_local_span(&search_local(start)), Some((start, start + SECOND)));
    }
}
