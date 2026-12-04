//! The installed Windows time zone, captured once for a schedule policy.
//!
//! Core keeps [`usagi::engine::schedule::WindowsZoneRule`] as plain data and
//! denies `unsafe`. This module is the only place that calls
//! `GetDynamicTimeZoneInformation`.

use usagi::engine::schedule::{FixedZone, WindowsZoneRule, Zone, ZoneTransition};

/// `GetDynamicTimeZoneInformation` failed. The caller may use
/// [`FixedZone`] `{ offset: 0 }` and log that fallback. This is not a
/// successful OS read.
#[derive(Debug, PartialEq, Eq)]
pub enum ZoneError {
    /// The API returned `TIME_ZONE_ID_INVALID`.
    Invalid,
    /// `TimeZoneKeyName` was not valid UTF-16.
    BadKey,
}

impl std::fmt::Display for ZoneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid => write!(
                f,
                "GetDynamicTimeZoneInformation returned TIME_ZONE_ID_INVALID"
            ),
            Self::BadKey => write!(f, "TimeZoneKeyName is not valid UTF-16"),
        }
    }
}

impl std::error::Error for ZoneError {}

/// One successful Windows read. `time_zone_id` is the API result from that
/// same call (`TIME_ZONE_ID_STANDARD`, `DAYLIGHT`, or `UNKNOWN`). The rule
/// is what a later save stores; the id only says which bias was active.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoneCapture {
    pub rule: WindowsZoneRule,
    pub time_zone_id: u32,
}

/// What [`installed_zone`] captured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstalledZone {
    Windows(ZoneCapture),
    /// Non-Windows builds only. See [`installed_zone`].
    Fixed(FixedZone),
}

impl InstalledZone {
    pub fn as_zone(&self) -> &dyn Zone {
        match self {
            Self::Windows(capture) => &capture.rule,
            Self::Fixed(zone) => zone,
        }
    }
}

/// Win32 `TIME_ZONE_ID_INVALID`. Checked here so the mapper test can inject
/// the code without linking the syscall.
const TIME_ZONE_ID_INVALID: u32 = 0xFFFF_FFFF;

struct CapturedDynamic {
    return_code: u32,
    bias: i32,
    standard_bias: i32,
    daylight_bias: i32,
    standard: ZoneTransition,
    daylight: ZoneTransition,
    key_units: Vec<u16>,
    daylight_disabled: bool,
}

fn decode_key(units: &[u16]) -> Result<String, ZoneError> {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    String::from_utf16(&units[..end]).map_err(|_| ZoneError::BadKey)
}

fn map_captured(raw: CapturedDynamic) -> Result<ZoneCapture, ZoneError> {
    if raw.return_code == TIME_ZONE_ID_INVALID {
        return Err(ZoneError::Invalid);
    }
    let key_name = decode_key(&raw.key_units)?;
    Ok(ZoneCapture {
        rule: WindowsZoneRule {
            key_name,
            bias_minutes: raw.bias,
            standard_bias_minutes: raw.standard_bias,
            daylight_bias_minutes: raw.daylight_bias,
            standard: raw.standard,
            daylight: raw.daylight,
            daylight_disabled: raw.daylight_disabled,
        },
        time_zone_id: raw.return_code,
    })
}

/// Read the OS time zone.
///
/// On Windows this is one `GetDynamicTimeZoneInformation` call (not
/// `GetTimeZoneInformation`, which has no zone key). The key name is copied
/// from `TimeZoneKeyName`, cut at the first NUL. `TIME_ZONE_ID_INVALID` and
/// invalid UTF-16 are errors. Do not report a successful OS read in that case.
///
/// On non-Windows builds this returns [`InstalledZone::Fixed`] with offset 0.
/// UDM is Windows-only. That build does not resolve DST gaps or repeated
/// hours, and it does not read a tz database.
pub fn installed_zone() -> Result<InstalledZone, ZoneError> {
    #[cfg(windows)]
    {
        read_windows_zone()
    }
    #[cfg(not(windows))]
    {
        Ok(InstalledZone::Fixed(FixedZone { offset: 0 }))
    }
}

#[cfg(windows)]
fn read_windows_zone() -> Result<InstalledZone, ZoneError> {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::{
        GetDynamicTimeZoneInformation, DYNAMIC_TIME_ZONE_INFORMATION,
    };

    // The sys constant and the mapper's injected code are the same Win32 value.
    debug_assert_eq!(
        windows_sys::Win32::System::Time::TIME_ZONE_ID_INVALID,
        TIME_ZONE_ID_INVALID
    );

    let info = unsafe {
        let mut info: DYNAMIC_TIME_ZONE_INFORMATION = std::mem::zeroed();
        let rc = GetDynamicTimeZoneInformation(&mut info);
        if rc == TIME_ZONE_ID_INVALID {
            return Err(ZoneError::Invalid);
        }
        (rc, info)
    };
    let (rc, info) = info;

    fn fields(date: &SYSTEMTIME) -> ZoneTransition {
        ZoneTransition {
            month: date.wMonth,
            day_of_week: date.wDayOfWeek,
            // For a timezone transition, wDay is the occurrence (1..4 or 5 = last),
            // not the day of the month.
            occurrence: date.wDay,
            hour: date.wHour,
            minute: date.wMinute,
        }
    }

    let capture = map_captured(CapturedDynamic {
        return_code: rc,
        bias: info.Bias,
        standard_bias: info.StandardBias,
        daylight_bias: info.DaylightBias,
        standard: fields(&info.StandardDate),
        daylight: fields(&info.DaylightDate),
        key_units: info.TimeZoneKeyName.to_vec(),
        daylight_disabled: info.DynamicDaylightTimeDisabled != 0,
    })?;
    Ok(InstalledZone::Windows(capture))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank_transition() -> ZoneTransition {
        ZoneTransition {
            month: 0,
            day_of_week: 0,
            occurrence: 0,
            hour: 0,
            minute: 0,
        }
    }

    fn named(units: &mut Vec<u16>, text: &str) {
        units.clear();
        units.extend(text.encode_utf16());
        units.push(0);
    }

    #[test]
    fn an_invalid_return_code_is_not_a_successful_read() {
        let raw = CapturedDynamic {
            return_code: TIME_ZONE_ID_INVALID,
            bias: -420,
            standard_bias: 0,
            daylight_bias: 0,
            standard: blank_transition(),
            daylight: blank_transition(),
            key_units: vec![0],
            daylight_disabled: false,
        };
        assert_eq!(map_captured(raw).unwrap_err(), ZoneError::Invalid);
    }

    #[test]
    fn invalid_utf16_in_the_key_is_an_error() {
        let raw = CapturedDynamic {
            return_code: 1,
            bias: 0,
            standard_bias: 0,
            daylight_bias: 0,
            standard: blank_transition(),
            daylight: blank_transition(),
            key_units: vec![0xD800, 0],
            daylight_disabled: false,
        };
        assert_eq!(map_captured(raw).unwrap_err(), ZoneError::BadKey);
    }

    #[test]
    fn the_mapper_copies_the_key_cut_at_nul_and_the_biases() {
        let mut key_units = Vec::new();
        named(&mut key_units, "SE Asia Standard Time");
        key_units.extend_from_slice(&[b'x' as u16, b'y' as u16]);
        let raw = CapturedDynamic {
            return_code: 1,
            bias: -420,
            standard_bias: 0,
            daylight_bias: -60,
            standard: blank_transition(),
            daylight: ZoneTransition {
                month: 0,
                day_of_week: 0,
                occurrence: 0,
                hour: 0,
                minute: 0,
            },
            key_units,
            daylight_disabled: true,
        };
        let capture = map_captured(raw).unwrap();
        assert_eq!(capture.time_zone_id, 1);
        assert_eq!(capture.rule.key_name, "SE Asia Standard Time");
        assert_eq!(capture.rule.bias_minutes, -420);
        assert_eq!(capture.rule.standard_bias_minutes, 0);
        assert_eq!(capture.rule.daylight_bias_minutes, -60);
        assert!(capture.rule.daylight_disabled);
    }

    #[cfg(windows)]
    #[test]
    fn installed_zone_matches_the_active_bias_from_the_same_call() {
        // TIME_ZONE_ID_DAYLIGHT. SystemServices is not a feature of this crate.
        const TIME_ZONE_ID_DAYLIGHT: u32 = 2;
        let InstalledZone::Windows(capture) = installed_zone().expect("os zone") else {
            panic!("a Windows build must return the OS rule, not FixedZone");
        };
        assert!(!capture.rule.key_name.is_empty());
        let active = if capture.time_zone_id == TIME_ZONE_ID_DAYLIGHT {
            capture.rule.daylight_bias_minutes
        } else {
            capture.rule.standard_bias_minutes
        };
        let expect = -(capture.rule.bias_minutes + active) * 60;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after the epoch")
            .as_secs() as i64;
        assert_eq!(capture.rule.offset_at(now), expect);
    }

    #[cfg(windows)]
    #[test]
    fn real_windows_local_minute_boundary() {
        use usagi::engine::schedule::{local_minute, next_local_minute_boundary};

        fn unix_now() -> i64 {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock after the epoch")
                .as_secs() as i64
        }

        let InstalledZone::Windows(capture) = installed_zone().expect("os zone") else {
            panic!("a Windows build must return the OS rule");
        };
        let now = unix_now();
        let boundary = next_local_minute_boundary(&capture.rule, now);
        assert!(boundary > now, "boundary {boundary} is not after {now}");
        assert!(
            boundary - now <= 60,
            "a local minute boundary is at most 60s ahead, got {}",
            boundary - now
        );
        let before = local_minute(&capture.rule, now);
        assert_ne!(local_minute(&capture.rule, boundary), before);
        if boundary > now {
            assert_eq!(local_minute(&capture.rule, boundary - 1), before);
        }
        let started = std::time::Instant::now();
        let limit = std::time::Duration::from_secs((boundary - now) as u64 + 5);
        while unix_now() < boundary {
            if started.elapsed() > limit {
                panic!("the OS clock did not reach the local minute boundary");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_ne!(local_minute(&capture.rule, unix_now()), before);
    }
}
