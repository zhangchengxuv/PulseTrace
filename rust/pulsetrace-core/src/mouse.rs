pub const SOURCE_COUNT: usize = 5;
const DOWN: [u16; 5] = [1, 4, 16, 64, 256];
const UP: [u16; 5] = [2, 8, 32, 128, 512];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub clicks: [u64; 5],
    pub temporal_double_clicks: [u64; 5],
    pub wheel_up_events: u64,
    pub wheel_down_events: u64,
    pub wheel_up_delta: u64,
    pub wheel_down_delta: u64,
    pub horizontal_events: u64,
    pub horizontal_delta: i64,
}

impl Counts {
    pub fn add(&mut self, other: &Self) {
        for i in 0..5 {
            self.clicks[i] = self.clicks[i].wrapping_add(other.clicks[i]);
            self.temporal_double_clicks[i] =
                self.temporal_double_clicks[i].wrapping_add(other.temporal_double_clicks[i]);
        }
        self.wheel_up_events = self.wheel_up_events.wrapping_add(other.wheel_up_events);
        self.wheel_down_events = self.wheel_down_events.wrapping_add(other.wheel_down_events);
        self.wheel_up_delta = self.wheel_up_delta.wrapping_add(other.wheel_up_delta);
        self.wheel_down_delta = self.wheel_down_delta.wrapping_add(other.wheel_down_delta);
        self.horizontal_events = self.horizontal_events.wrapping_add(other.horizontal_events);
        self.horizontal_delta = self.horizontal_delta.wrapping_add(other.horizontal_delta);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Minute {
    pub utc_minute: i64,
    pub sources: [Counts; SOURCE_COUNT],
}

impl Default for Minute {
    fn default() -> Self {
        Self {
            utc_minute: -1,
            sources: [Counts::default(); SOURCE_COUNT],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ButtonState {
    pub down: u8,
    pub candidate: u8,
    pub released: u8,
    pub first_down_ms: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DeviceState {
    pub used: u8,
    pub device: usize,
    pub source: usize,
    pub buttons: [ButtonState; 5],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Diagnostics {
    pub samples: u64,
    pub state_capacity_events: u64,
    pub duplicate_downs: u64,
    pub expired_bucket_events: u64,
    pub invalid_samples: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Sample {
    pub device: usize,
    pub monotonic_ms: u64,
    pub utc_minute: i64,
    pub flags: u16,
    pub wheel_delta: i16,
    // Integer rather than enum: invalid source values must be rejected safely.
    pub source: usize,
}

/// A single-owner view. consume() does not allocate, lock, queue or perform I/O.
pub struct Monitor<'a> {
    pub devices: &'a mut [DeviceState],
    pub minutes: &'a mut [Minute],
    pub lifetime: &'a mut [Counts; SOURCE_COUNT],
    pub diagnostics: &'a mut Diagnostics,
    pub latest_minute: &'a mut i64,
    pub double_click_ms: u32,
}

impl Monitor<'_> {
    pub fn consume(&mut self, sample: &Sample) {
        let d = &mut self.diagnostics;
        d.samples = d.samples.wrapping_add(1);
        if sample.utc_minute < 0 || sample.source >= SOURCE_COUNT {
            d.invalid_samples = d.invalid_samples.wrapping_add(1);
            return;
        }
        if sample.flags == 0 {
            return;
        }
        *self.latest_minute = (*self.latest_minute).max(sample.utc_minute);
        let bucket = if *self.latest_minute - sample.utc_minute < self.minutes.len() as i64 {
            let index = sample.utc_minute as usize % self.minutes.len();
            let row = &mut self.minutes[index];
            if row.utc_minute != sample.utc_minute {
                *row = Minute {
                    utc_minute: sample.utc_minute,
                    ..Minute::default()
                };
            }
            Some(row)
        } else {
            d.expired_bucket_events = d.expired_bucket_events.wrapping_add(1);
            None
        };
        let state = if sample.flags & 0x03ff != 0 && sample.device != 0 {
            let matched = self.devices.iter().position(|s| {
                s.used != 0 && s.device == sample.device && s.source == sample.source
            });
            let index = matched.or_else(|| self.devices.iter().position(|s| s.used == 0));
            if let Some(index) = index {
                let state = &mut self.devices[index];
                if state.used == 0 {
                    *state = DeviceState {
                        used: 1,
                        device: sample.device,
                        source: sample.source,
                        ..DeviceState::default()
                    };
                }
                Some(state)
            } else {
                d.state_capacity_events = d.state_capacity_events.wrapping_add(1);
                None
            }
        } else {
            None
        };
        let mut buttons = state.map(|s| &mut s.buttons);
        let mut delta = Counts::default();
        for i in 0..5 {
            if sample.flags & DOWN[i] != 0 {
                if let Some(states) = buttons.as_deref_mut() {
                    let button = &mut states[i];
                    if button.down != 0 {
                        d.duplicate_downs = d.duplicate_downs.wrapping_add(1);
                    } else {
                        delta.clicks[i] += 1;
                        if button.candidate != 0
                            && button.released != 0
                            && sample.monotonic_ms >= button.first_down_ms
                            && sample.monotonic_ms - button.first_down_ms
                                <= u64::from(self.double_click_ms)
                        {
                            delta.temporal_double_clicks[i] += 1;
                            button.candidate = 0;
                        } else {
                            button.candidate = 1;
                            button.first_down_ms = sample.monotonic_ms;
                        }
                        button.down = 1;
                        button.released = 0;
                    }
                } else {
                    delta.clicks[i] += 1;
                }
            }
            if sample.flags & UP[i] != 0
                && let Some(states) = buttons.as_deref_mut()
            {
                states[i].down = 0;
                states[i].released = 1;
            }
        }
        let wheel = i32::from(sample.wheel_delta);
        if sample.flags & 0x0400 != 0 {
            if wheel > 0 {
                delta.wheel_up_events = 1;
                delta.wheel_up_delta = wheel as u64;
            }
            if wheel < 0 {
                delta.wheel_down_events = 1;
                delta.wheel_down_delta = (-wheel) as u64;
            }
        }
        if sample.flags & 0x0800 != 0 && wheel != 0 {
            delta.horizontal_events = 1;
            delta.horizontal_delta = i64::from(wheel);
        }
        self.lifetime[sample.source].add(&delta);
        if let Some(bucket) = bucket {
            bucket.sources[sample.source].add(&delta);
        }
    }
}

/// Writes sorted, half-open UTC rollups to a caller-owned buffer. Invalid ranges
/// are checked by the adapter; this function also rejects them defensively.
pub fn query(
    minutes: &[Minute],
    latest: i64,
    from: i64,
    to: i64,
    width: i64,
    output: &mut [Minute],
) -> usize {
    if from < 0 || to <= from || ![1, 60, 1440].contains(&width) {
        return 0;
    }
    let mut count = 0;
    for bucket in minutes {
        if bucket.utc_minute >= from
            && bucket.utc_minute < to
            && latest - bucket.utc_minute < minutes.len() as i64
        {
            let Some(slot) = output.get_mut(count) else {
                return 0;
            };
            *slot = *bucket;
            count += 1;
        }
    }
    output[..count].sort_unstable_by_key(|row| row.utc_minute);
    let mut written = 0;
    for index in 0..count {
        let bucket = output[index];
        let group = bucket.utc_minute / width * width;
        if written == 0 || output[written - 1].utc_minute != group {
            output[written] = Minute {
                utc_minute: group,
                ..Minute::default()
            };
            written += 1;
        }
        for source in 0..SOURCE_COUNT {
            output[written - 1].sources[source].add(&bucket.sources[source]);
        }
    }
    written
}

pub fn query_capacity(minutes: &[Minute], latest: i64, from: i64, to: i64) -> usize {
    minutes
        .iter()
        .filter(|row| {
            row.utc_minute >= from
                && row.utc_minute < to
                && latest - row.utc_minute < minutes.len() as i64
        })
        .count()
}
