pub const KEY_SLOTS: usize = 768;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Minute {
    pub minute: i64,
    pub presses: [u64; KEY_SLOTS],
    pub repeats: [u64; KEY_SLOTS],
}

impl Default for Minute {
    fn default() -> Self {
        Self {
            minute: -1,
            presses: [0; KEY_SLOTS],
            repeats: [0; KEY_SLOTS],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DeviceState {
    pub id: usize,
    pub used: u8,
    pub held: [u8; KEY_SLOTS],
}

impl Default for DeviceState {
    fn default() -> Self {
        Self {
            id: 0,
            used: 0,
            held: [0; KEY_SLOTS],
        }
    }
}

pub struct Monitor<'a> {
    pub devices: &'a mut [DeviceState],
    pub minutes: &'a mut [Minute],
    pub total: &'a mut u64,
    pub state_capacity_events: &'a mut u64,
}

impl Monitor<'_> {
    pub fn consume(&mut self, device: usize, scan: u16, flags: u16, vk: u16, minute: i64) {
        if scan == 0
            || scan > 255
            || vk == 255
            || minute < 0
            || (flags & 2 != 0 && (scan == 42 || scan == 54))
        {
            return;
        }
        let key = usize::from(scan)
            + if flags & 2 != 0 {
                256
            } else if flags & 4 != 0 {
                512
            } else {
                0
            };
        let matched = self
            .devices
            .iter()
            .position(|d| d.used != 0 && d.id == device);
        let index = matched.or_else(|| self.devices.iter().position(|d| d.used == 0));
        let state = index.map(|i| {
            let state = &mut self.devices[i];
            if state.used == 0 {
                state.used = 1;
                state.id = device;
            }
            state
        });
        if state.is_none() {
            *self.state_capacity_events = self.state_capacity_events.wrapping_add(1);
        }
        if flags & 1 != 0 {
            if let Some(state) = state {
                state.held[key] = 0;
            }
            return;
        }
        let index = minute as usize % self.minutes.len();
        let bucket = &mut self.minutes[index];
        if bucket.minute != minute {
            *bucket = Minute {
                minute,
                ..Minute::default()
            };
        }
        if state.as_ref().is_some_and(|s| s.held[key] != 0) && vk != 0x13 {
            bucket.repeats[key] = bucket.repeats[key].wrapping_add(1);
        } else {
            bucket.presses[key] = bucket.presses[key].wrapping_add(1);
            *self.total = self.total.wrapping_add(1);
        }
        if let Some(state) = state {
            state.held[key] = u8::from(vk != 0x13);
        }
    }
}
