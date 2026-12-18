//! UTC milliseconds to local calendar time.

use crate::config::Weekday;
use crate::quiet::LocalTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDateTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub weekday: Weekday,
    /// Minutes after local midnight.
    pub minute: u16,
}

impl LocalDateTime {
    pub fn time(&self) -> LocalTime {
        LocalTime {
            weekday: self.weekday,
            minute: self.minute,
        }
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Converts with the current Windows time zone rules (daylight saving included).
pub fn local(unix_ms: i64) -> LocalDateTime {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    // FILETIME counts 100 ns steps from 1601-01-01.
    let ticks = (unix_ms.max(0) as u64) * 10_000 + 116_444_736_000_000_000;
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut t) == 0
        {
            t = utc;
        }
    }
    // wDayOfWeek: 0 is Sunday.
    let weekday = Weekday::ALL[(usize::from(t.wDayOfWeek) + 6) % 7];
    LocalDateTime {
        year: i32::from(t.wYear),
        month: t.wMonth as u8,
        day: t.wDay as u8,
        weekday,
        minute: t.wHour * 60 + t.wMinute,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_time_weekday() {
        // 2026-12-16 12:00 UTC: Wednesday in every time zone from UTC-11 to UTC+11.
        let t = local(1_797_422_400_000);
        assert_eq!(t.weekday, Weekday::Wed);
        assert_eq!((t.year, t.month, t.day), (2026, 12, 16));
        assert_eq!(t.time().weekday, Weekday::Wed);
        assert_eq!(t.time().minute, t.minute);
    }

    #[test]
    fn now_is_sane() {
        assert!(now_ms() > 1_797_422_400_000 - 400 * 86_400_000);
    }
}
