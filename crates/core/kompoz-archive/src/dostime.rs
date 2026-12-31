//! (feature `zip`) zip's MS-DOS dates and times, and the machine's local time they are kept in.
//!
//! An entry's header keeps its time as MS-DOS's date and time (APPNOTE 4.4.6): a calendar date and a time of day to
//! two seconds, in the local time of the machine that made the zip, its zone not written. Python's `zipfile` and most
//! zips made on Windows have nothing else; Info-ZIP, 7-Zip and bsdtar add a UTC time in an extra field (the extended
//! timestamp `UT`, NTFS's, Info-ZIP's older Unix field), which the reader takes first. Without one, the DOS time is
//! read in the local time of the machine reading it, as `unzip`, 7-Zip, Windows' Explorer and Python's `zipfile` read
//! it (they are the same machine's zone where the zip is made and unpacked on one machine, the usual case): its
//! offset from UTC the one of that date, summer time included (the C library's zone on Linux, Android and macOS,
//! `TZ` or the system's; Windows' own zone with its yearly rules; UTC where the platform has no zone of its own, the
//! web).
//!
//! A local time is ambiguous twice a year where clocks change: the hour clocks go back happens twice, and the one they
//! skip never happens. As `java.time`'s `ZonedDateTime.of` (and kotlinx-datetime's) resolve them, a time that happens
//! twice is the earlier instant (the offset before the change), and one that never happens is moved later by the
//! gap's length (the offset before the change applied to it: 03:30 in a gap from 03:00 to 04:00 is 04:30).
//!
//! The writer of archives (`create`) writes the DOS time in local time and the extended timestamp with the
//! UTC time, as Info-ZIP and 7-Zip do: a reader that knows `UT` gets the exact time, one that doesn't the local time
//! the files had.

/// The seconds of civil time (a date and a time of day, no zone) of MS-DOS's `time` and `date`: as seconds since
/// 1970-01-01 00:00 of that calendar; none where `date` isn't a date (a zero month or day).
pub(crate) fn civil_of_dos(time: u16, date: u16) -> Option<i64> {
    let (year, month, day) = (i64::from(date >> 9) + 1980, i64::from((date >> 5) & 15), i64::from(date & 31));
    if !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let seconds = i64::from(time >> 11) * 3600 + i64::from((time >> 5) & 63) * 60 + i64::from(time & 31) * 2;
    Some(days_from_civil(year, month, day) * 86_400 + seconds)
}

/// MS-DOS's (time, date) of `civil` seconds of civil time (as [`civil_of_dos`] gives them), held to the range DOS
/// keeps: 1980-01-01 00:00:00 to 2107-12-31 23:59:58, its seconds rounded down to two.
#[cfg(feature = "write")]
pub(crate) fn dos_of_civil(civil: i64) -> (u16, u16) {
    let civil = civil.clamp(315_532_800, 4_354_819_199);
    let (days, rest) = (civil.div_euclid(86_400), civil.rem_euclid(86_400));
    let (y, m, d) = civil_from_days(days);
    let time = ((rest / 3600) << 11) as u16 | (((rest % 3600) / 60) << 5) as u16 | ((rest % 60) / 2) as u16;
    let date = (((y - 1980) as u16) << 9) | ((m as u16) << 5) | d as u16;
    (time, date)
}

/// Info-ZIP's extended timestamp (`UT`, extra field 0x5455) of the modification time `mtime` (seconds since 1970,
/// UTC, held to its signed 32 bits): the local header's and the central directory's the same, as only the
/// modification time is written.
#[cfg(feature = "write")]
pub(crate) fn ut_field(mtime: i64) -> Vec<u8> {
    let mut f = 0x5455u16.to_le_bytes().to_vec();
    f.extend_from_slice(&5u16.to_le_bytes());
    f.push(1);
    f.extend_from_slice(&(mtime.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32).to_le_bytes());
    f
}

/// The days from 1970-01-01 to a civil date (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date (year, month, day) of a day count since 1970-01-01 (Howard Hinnant's `civil_from_days`).
#[cfg(any(feature = "write", windows))]
pub(crate) fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The machine's time zone as it is now: read once for an archive (a zone the user changed since the program started
/// is the one taken), then asked for each entry's offset.
pub(crate) struct LocalZone {
    #[cfg(windows)]
    info: Option<windows::Win32::System::Time::DYNAMIC_TIME_ZONE_INFORMATION>,
}

impl LocalZone {
    /// The zone the system is in now (`TZ` or the system's on Unix, the system's on Windows).
    pub(crate) fn current() -> LocalZone {
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn tzset();
            }
            // SAFETY: tzset takes no arguments and only rereads the zone (`TZ`, the system's zone file) into the C
            // library's own state, which localtime_r reads.
            unsafe { tzset() };
            LocalZone {}
        }
        #[cfg(windows)]
        {
            use windows::Win32::System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, GetDynamicTimeZoneInformation};
            let mut info = DYNAMIC_TIME_ZONE_INFORMATION::default();
            // SAFETY: `info` is plain data of ours, written by the call (TIME_ZONE_ID_INVALID, u32::MAX, on failure).
            let id = unsafe { GetDynamicTimeZoneInformation(&mut info) };
            LocalZone { info: (id != u32::MAX).then_some(info) }
        }
        #[cfg(not(any(unix, windows)))]
        LocalZone {}
    }

    /// The zone's offset from UTC (seconds east) at the instant `utc` (seconds since 1970, UTC); 0 where it can't be
    /// known.
    #[cfg_attr(unix, allow(clippy::useless_conversion, reason = "tm_gmtoff's c_long is i32 on 32-bit targets"))]
    pub(crate) fn offset_at(&self, utc: i64) -> i64 {
        #[cfg(unix)]
        {
            // (time_t and the offset's c_long are 32 bits on 32-bit Android: an instant past them held to their range)
            let t: libc::time_t =
                libc::time_t::try_from(utc).unwrap_or(if utc < 0 { libc::time_t::MIN } else { libc::time_t::MAX });
            // SAFETY: `tm` is plain data, filled by localtime_r from `t` (both ours, alive across the call).
            let tm = unsafe {
                let mut tm: libc::tm = std::mem::zeroed();
                if libc::localtime_r(&t, &mut tm).is_null() {
                    return 0;
                }
                tm
            };
            i64::from(tm.tm_gmtoff)
        }
        #[cfg(windows)]
        {
            use windows::Win32::Foundation::SYSTEMTIME;
            use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTimeEx;
            let Some(info) = &self.info else { return 0 };
            // (SYSTEMTIME's years start at 1601; 9999 the last a zone's rules are asked for)
            let utc = utc.clamp(-11_644_473_600, 253_402_300_799);
            let (days, rest) = (utc.div_euclid(86_400), utc.rem_euclid(86_400));
            let (y, m, d) = civil_from_days(days);
            let st = SYSTEMTIME {
                wYear: y as u16,
                wMonth: m as u16,
                wDayOfWeek: 0,
                wDay: d as u16,
                wHour: (rest / 3600) as u16,
                wMinute: (rest % 3600 / 60) as u16,
                wSecond: (rest % 60) as u16,
                wMilliseconds: 0,
            };
            let mut local = SYSTEMTIME::default();
            // SAFETY: `info`, `st` and `local` are plain data of ours, alive across the call.
            if unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(info as *const _), &st, &mut local) }.is_err() {
                return 0;
            }
            let local_secs = days_from_civil(i64::from(local.wYear), i64::from(local.wMonth), i64::from(local.wDay))
                * 86_400
                + i64::from(local.wHour) * 3600
                + i64::from(local.wMinute) * 60
                + i64::from(local.wSecond);
            local_secs - utc
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = utc;
            0
        }
    }

    /// The civil time (as [`civil_of_dos`] gives it) the zone's clocks showed at the instant `utc`.
    #[cfg(feature = "write")]
    pub(crate) fn local_of(&self, utc: i64) -> i64 {
        utc + self.offset_at(utc)
    }

    /// The instant (seconds since 1970, UTC) the zone's clocks showed `civil` (the module's rule where they showed
    /// it twice or never).
    pub(crate) fn utc_of(&self, civil: i64) -> i64 {
        utc_of_civil(civil, |utc| self.offset_at(utc))
    }
}

/// The instant at which a zone whose offset (seconds east) at an instant is `offset` showed the civil time `civil`:
/// where it showed it twice (clocks going back), the earlier; where it never did (clocks skipping), the instant the
/// gap's length later (the offset before the change applied). The offsets around `civil` are the ones a day before
/// and after it (a zone changes its offset at most once in two days).
pub(crate) fn utc_of_civil(civil: i64, offset: impl Fn(i64) -> i64) -> i64 {
    let (before, after) = (offset(civil - 86_400), offset(civil + 86_400));
    let shows = |o: i64| offset(civil - o) == o;
    match (shows(before), shows(after)) {
        // (both, the hour that happens twice: the earlier instant is the larger offset's)
        (true, true) => civil - before.max(after),
        (true, false) => civil - before,
        (false, true) => civil - after,
        // (the hour skipped: the offset before the change)
        (false, false) => civil - before,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Istanbul's offset in 2015: +2 h, then +3 h from 2015-03-29 01:00 UTC (03:00 local becomes 04:00), +2 h again
    /// from 2015-10-25 01:00 UTC (04:00 local becomes 03:00); a fixed rule of the test's own.
    fn istanbul_2015(utc: i64) -> i64 {
        let (spring, autumn) = (1_427_590_800, 1_445_734_800);
        if (spring..autumn).contains(&utc) { 3 * 3600 } else { 2 * 3600 }
    }

    fn civil(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> i64 {
        days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60
    }

    #[test]
    fn dos_dates_and_times_are_civil_seconds() {
        // (2025-12-01 13:45:30)
        let date = ((2025 - 1980) << 9) | (12 << 5) | 1;
        let time = (13 << 11) | (45 << 5) | 15;
        assert_eq!(civil_of_dos(time, date), Some(1_764_596_730));
        assert_eq!(civil_of_dos(0, (1 << 5) | 1), Some(315_532_800));
        assert_eq!(civil_of_dos(0, 0), None);
    }

    #[cfg(feature = "write")]
    #[test]
    fn civil_seconds_are_dos_dates_held_to_their_range() {
        assert_eq!(dos_of_civil(0), (0, (1 << 5) | 1));
        assert_eq!(dos_of_civil(1_764_596_730), ((13 << 11) | (45 << 5) | 15, ((2025 - 1980) << 9) | (12 << 5) | 1));
        assert_eq!(dos_of_civil(i64::MAX), ((23 << 11) | (59 << 5) | 29, (127 << 9) | (12 << 5) | 31));
        for civil in [315_532_800, 951_782_400, 1_764_596_730, 4_354_819_198] {
            let (time, date) = dos_of_civil(civil);
            assert_eq!(civil_of_dos(time, date), Some(civil));
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_423), (2025, 12, 1));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }

    #[test]
    fn local_times_are_their_instants() {
        // (winter, summer: one instant each)
        assert_eq!(utc_of_civil(civil(2015, 1, 10, 12, 0), istanbul_2015), civil(2015, 1, 10, 10, 0));
        assert_eq!(utc_of_civil(civil(2015, 7, 10, 15, 18), istanbul_2015), civil(2015, 7, 10, 12, 18));
        // (the gap: 03:30 never happened; it is 04:30's instant, 01:30 UTC)
        assert_eq!(utc_of_civil(civil(2015, 3, 29, 3, 30), istanbul_2015), civil(2015, 3, 29, 1, 30));
        assert_eq!(utc_of_civil(civil(2015, 3, 29, 2, 59), istanbul_2015), civil(2015, 3, 29, 0, 59));
        assert_eq!(utc_of_civil(civil(2015, 3, 29, 4, 0), istanbul_2015), civil(2015, 3, 29, 1, 0));
        // (the overlap: 03:30 happened at 00:30 UTC (+3) and 01:30 UTC (+2); the earlier)
        assert_eq!(utc_of_civil(civil(2015, 10, 25, 3, 30), istanbul_2015), civil(2015, 10, 25, 0, 30));
        assert_eq!(utc_of_civil(civil(2015, 10, 25, 4, 0), istanbul_2015), civil(2015, 10, 25, 2, 0));
        // (a zone west of UTC, a fixed one)
        assert_eq!(utc_of_civil(civil(2020, 6, 1, 8, 0), |_| -5 * 3600), civil(2020, 6, 1, 13, 0));
    }
}
