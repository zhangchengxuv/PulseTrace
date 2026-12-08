use crate::models::Answer;
use serde_json::{Value, json};
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub millis: u16,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DynamicZone {
    bias: i32,
    standard_name: [u16; 32],
    standard_date: SystemTime,
    standard_bias: i32,
    daylight_name: [u16; 32],
    daylight_date: SystemTime,
    daylight_bias: i32,
    pub key: [u16; 128],
    disabled: u8,
}
impl Default for DynamicZone {
    fn default() -> Self {
        Self {
            bias: 0,
            standard_name: [0; 32],
            standard_date: SystemTime::default(),
            standard_bias: 0,
            daylight_name: [0; 32],
            daylight_date: SystemTime::default(),
            daylight_bias: 0,
            key: [0; 128],
            disabled: 0,
        }
    }
}
#[repr(C)]
struct FixedZone {
    bias: i32,
    standard_name: [u16; 32],
    standard_date: SystemTime,
    standard_bias: i32,
    daylight_name: [u16; 32],
    daylight_date: SystemTime,
    daylight_bias: i32,
}
#[repr(C)]
struct FileTime {
    low: u32,
    high: u32,
}
#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDynamicTimeZoneInformation(zone: *mut DynamicZone) -> u32;
    fn EnumDynamicTimeZoneInformation(index: u32, zone: *mut DynamicZone) -> u32;
    fn FileTimeToSystemTime(file: *const FileTime, system: *mut SystemTime) -> i32;
    fn SystemTimeToFileTime(system: *const SystemTime, file: *mut FileTime) -> i32;
    fn SystemTimeToTzSpecificLocalTimeEx(
        zone: *const DynamicZone,
        utc: *const SystemTime,
        local: *mut SystemTime,
    ) -> i32;
    fn SystemTimeToTzSpecificLocalTime(
        zone: *const FixedZone,
        utc: *const SystemTime,
        local: *mut SystemTime,
    ) -> i32;
    fn TzSpecificLocalTimeToSystemTimeEx(
        zone: *const DynamicZone,
        local: *const SystemTime,
        utc: *mut SystemTime,
    ) -> i32;
}
const _: () = assert!(std::mem::size_of::<DynamicZone>() == 432);
pub fn current_civil_ms(ms: i64) -> Result<SystemTime, String> {
    #[cfg(windows)]
    {
        let ticks = (ms.wrapping_add(11644473600000) as u64).wrapping_mul(10000);
        let file = FileTime {
            low: ticks as u32,
            high: (ticks >> 32) as u32,
        };
        let (mut utc, mut local) = (SystemTime::default(), SystemTime::default());
        // SAFETY: initialized exact Win32 layouts. A null zone reads the active
        // system timezone without modifying it; both output buffers remain live.
        unsafe {
            if FileTimeToSystemTime(&file, &mut utc) == 0
                || SystemTimeToTzSpecificLocalTimeEx(std::ptr::null(), &utc, &mut local) == 0
            {
                return Err("Cannot determine campus alert date".into());
            }
        }
        Ok(local)
    }
    #[cfg(not(windows))]
    {
        let _ = ms;
        Err("Campus local dates require Windows".into())
    }
}
impl DynamicZone {
    pub fn current() -> Result<Self, String> {
        #[cfg(windows)]
        {
            let mut zone = Self::default();
            // SAFETY: exact DYNAMIC_TIME_ZONE_INFORMATION layout, writable for
            // the entire call. No system timezone settings are changed.
            if unsafe { GetDynamicTimeZoneInformation(&mut zone) } == u32::MAX {
                return Err("Cannot determine statistics timezone".into());
            }
            Ok(zone)
        }
        #[cfg(not(windows))]
        {
            Ok(Self::default())
        }
    }
    pub fn named(name: &str) -> Result<Self, String> {
        #[cfg(windows)]
        {
            for index in 0..u32::MAX {
                let mut zone = Self::default();
                // SAFETY: Windows fills the initialized fixed-layout zone.
                match unsafe { EnumDynamicTimeZoneInformation(index, &mut zone) } {
                    259 => break,
                    0 => {
                        if zone.name() == name {
                            return Ok(zone);
                        }
                    }
                    _ => return Err("Cannot enumerate calendar timezone".into()),
                }
            }
            Err("Saved monthly calendar timezone is unavailable; archive preserved".into())
        }
        #[cfg(not(windows))]
        {
            let _ = name;
            Err("Named calendar timezones require Windows".into())
        }
    }
    pub fn name(&self) -> String {
        let length = self
            .key
            .iter()
            .position(|v| *v == 0)
            .unwrap_or(self.key.len());
        String::from_utf16_lossy(&self.key[..length])
    }
    pub fn from_json(v: &Value) -> Result<Self, String> {
        fn date(v: &Value) -> Result<SystemTime, String> {
            let values = v
                .as_array()
                .filter(|v| v.len() == 8)
                .ok_or("Invalid timezone transition")?;
            let mut a = [0u16; 8];
            for (i, v) in values.iter().enumerate() {
                a[i] = v
                    .as_u64()
                    .filter(|v| *v <= 65535)
                    .ok_or("Invalid timezone transition")? as u16;
            }
            Ok(SystemTime {
                year: a[0],
                month: a[1],
                week: a[2],
                day: a[3],
                hour: a[4],
                minute: a[5],
                second: a[6],
                millis: a[7],
            })
        }
        let mut zone = Self {
            bias: v["bias"].as_i64().ok_or("Invalid timezone bias")? as i32,
            standard_bias: v["standard_bias"].as_i64().ok_or("Invalid timezone bias")? as i32,
            daylight_bias: v["daylight_bias"].as_i64().ok_or("Invalid timezone bias")? as i32,
            standard_date: date(&v["standard_date"])?,
            daylight_date: date(&v["daylight_date"])?,
            disabled: u8::from(v["disabled"].as_bool().unwrap_or(false)),
            ..Self::default()
        };
        let key = v["key"]
            .as_array()
            .filter(|a| a.len() <= 128)
            .ok_or("Invalid timezone name")?;
        for (i, v) in key.iter().enumerate() {
            zone.key[i] = v
                .as_u64()
                .filter(|v| *v <= 65535)
                .ok_or("Invalid timezone name")? as u16;
        }
        Ok(zone)
    }
    pub fn civil(&self, minute: i64) -> Result<SystemTime, String> {
        #[cfg(windows)]
        {
            let ticks =
                (minute.wrapping_mul(60).wrapping_add(11644473600) as u64).wrapping_mul(10000000);
            let file = FileTime {
                low: ticks as u32,
                high: (ticks >> 32) as u32,
            };
            let (mut utc, mut local) = (SystemTime::default(), SystemTime::default());
            let fixed = FixedZone {
                bias: self.bias,
                standard_name: [0; 32],
                standard_date: self.standard_date,
                standard_bias: self.standard_bias,
                daylight_name: [0; 32],
                daylight_date: self.daylight_date,
                daylight_bias: self.daylight_bias,
            };
            // SAFETY: fixed Win32 layouts and initialized outputs. All timezone
            // conversion routines only read the borrowed zone/date arguments.
            unsafe {
                if FileTimeToSystemTime(&file, &mut utc) == 0
                    || (if self.key[0] != 0 {
                        SystemTimeToTzSpecificLocalTimeEx(self, &utc, &mut local)
                    } else {
                        SystemTimeToTzSpecificLocalTime(&fixed, &utc, &mut local)
                    }) == 0
                {
                    return Err("Cannot convert statistics timezone".into());
                }
            }
            Ok(local)
        }
        #[cfg(not(windows))]
        {
            let _ = minute;
            Err("Civil timezone conversion requires Windows".into())
        }
    }
    pub fn utc_minute(&self, local: SystemTime) -> Result<i64, String> {
        #[cfg(windows)]
        {
            let mut utc = SystemTime::default();
            let mut file = FileTime { low: 0, high: 0 };
            // SAFETY: initialized fixed-layout input/output buffers; conversions
            // use the preserved named timezone without changing system state.
            unsafe {
                if TzSpecificLocalTimeToSystemTimeEx(self, &local, &mut utc) == 0
                    || SystemTimeToFileTime(&utc, &mut file) == 0
                {
                    return Err("Cannot convert daily archive boundary".into());
                }
            }
            let ticks = (u64::from(file.high) << 32) | u64::from(file.low);
            Ok((ticks / 10000000).wrapping_sub(11644473600) as i64 / 60)
        }
        #[cfg(not(windows))]
        {
            let _ = local;
            Err("Civil timezone conversion requires Windows".into())
        }
    }
}
#[derive(Clone)]
pub struct Buckets {
    width: i64,
    local: bool,
    zone: DynamicZone,
    first: i64,
    end: i64,
}
impl Default for Buckets {
    fn default() -> Self {
        Self {
            width: 1,
            local: false,
            zone: DynamicZone::default(),
            first: 1,
            end: 0,
        }
    }
}
impl Buckets {
    pub fn new(width: i64, local: bool, zone: Option<DynamicZone>) -> Result<Self, String> {
        if width <= 0 {
            return Err("Invalid statistics bucket width".into());
        }
        let local = local && width > 1;
        let zone = if let Some(zone) = zone {
            zone
        } else if local {
            DynamicZone::current()?
        } else {
            DynamicZone::default()
        };
        Ok(Self {
            width,
            local,
            zone,
            first: 1,
            end: 0,
        })
    }
    pub fn start(&mut self, minute: i64) -> Result<i64, String> {
        if !self.local {
            return Ok(minute / self.width * self.width);
        }
        if minute >= self.first && minute < self.end {
            return Ok(self.first);
        }
        let now = self.zone.civil(minute)?;
        let nominal = minute - i64::from(now.minute);
        let same = |value: i64| -> Result<bool, String> {
            let other = self.zone.civil(value)?;
            Ok(other.year == now.year
                && other.month == now.month
                && other.day == now.day
                && (self.width == 1440
                    || (other.hour == now.hour && value - i64::from(other.minute) == nominal)))
        };
        let boundary = |mut low: i64, mut high: i64, entering: bool| -> Result<i64, String> {
            while low < high {
                let middle = low + (high - low) / 2;
                if same(middle)? == entering {
                    high = middle;
                } else {
                    low = middle + 1;
                }
            }
            Ok(low)
        };
        let window = if self.width == 1440 { 2880 } else { 60 };
        self.first = boundary(minute - window, minute, true)?;
        self.end = boundary(minute + 1, minute + window, false)?;
        Ok(self.first)
    }
    pub fn call(&mut self, op: &str, p: &Value) -> Answer {
        match op {
            "init" => {
                let zone = p.get("zone").map(DynamicZone::from_json).transpose()?;
                *self = Self::new(
                    p["width"].as_i64().ok_or("Invalid statistics width")?,
                    p["local"].as_bool().unwrap_or(false),
                    zone,
                )?;
                Ok(Value::Null)
            }
            "start" => Ok(json!(
                self.start(p["minute"].as_i64().ok_or("Invalid statistics minute")?)?
            )),
            _ => Err("Unknown statistics operation".into()),
        }
    }
}
