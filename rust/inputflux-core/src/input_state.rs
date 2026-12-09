//! Owned input storage. Mutation stays on the input thread; foreign read views
//! are borrowed only until its next mutation. Hot-path operations never allocate.
use crate::{keyboard, mouse};
#[derive(Clone)]
pub(crate) struct Mouse {
    pub minutes: Vec<mouse::Minute>,
    pub devices: [mouse::DeviceState; 64],
    pub lifetime: [mouse::Counts; 5],
    pub diagnostics: mouse::Diagnostics,
    pub latest: i64,
    pub timeout: u32,
}
impl Mouse {
    fn new(capacity: usize, timeout: u32) -> Self {
        Self {
            minutes: vec![mouse::Minute::default(); capacity],
            devices: [mouse::DeviceState::default(); 64],
            lifetime: [mouse::Counts::default(); 5],
            diagnostics: mouse::Diagnostics::default(),
            latest: -1,
            timeout,
        }
    }
    pub(crate) fn consume(&mut self, sample: &mouse::Sample) {
        mouse::Monitor {
            devices: &mut self.devices,
            minutes: &mut self.minutes,
            lifetime: &mut self.lifetime,
            diagnostics: &mut self.diagnostics,
            latest_minute: &mut self.latest,
            double_click_ms: self.timeout,
        }
        .consume(sample);
    }
    fn command(&mut self, operation: u32, value: u64) {
        match operation {
            0 => self.devices.fill(mouse::DeviceState::default()),
            1 => {
                self.timeout = value as u32;
                self.devices.fill(mouse::DeviceState::default());
            }
            2 => {
                for device in &mut self.devices {
                    if device.used != 0 && device.device == value as usize {
                        *device = mouse::DeviceState::default();
                    }
                }
            }
            3 => {
                self.minutes.fill(mouse::Minute::default());
                self.devices.fill(mouse::DeviceState::default());
                self.lifetime.fill(mouse::Counts::default());
                self.diagnostics = mouse::Diagnostics::default();
                self.latest = -1;
                self.timeout = value as u32;
            }
            _ => {}
        }
    }
}
#[derive(Clone)]
pub(crate) struct Keyboard {
    pub minutes: Vec<keyboard::Minute>,
    pub devices: [keyboard::DeviceState; 64],
    pub total: u64,
    pub capacity_events: u64,
}
impl Keyboard {
    fn new() -> Self {
        Self {
            minutes: vec![keyboard::Minute::default(); 120],
            devices: [keyboard::DeviceState::default(); 64],
            total: 0,
            capacity_events: 0,
        }
    }
    pub(crate) fn consume(&mut self, device: usize, scan: u16, flags: u16, vk: u16, minute: i64) {
        keyboard::Monitor {
            devices: &mut self.devices,
            minutes: &mut self.minutes,
            total: &mut self.total,
            state_capacity_events: &mut self.capacity_events,
        }
        .consume(device, scan, flags, vk, minute);
    }
    fn command(&mut self, operation: u32, value: u64) {
        match operation {
            0 => self.devices.fill(keyboard::DeviceState::default()),
            2 => {
                for device in &mut self.devices {
                    if device.used != 0 && device.id == value as usize {
                        *device = keyboard::DeviceState::default();
                    }
                }
            }
            3 => {
                self.minutes.fill(keyboard::Minute::default());
                self.devices.fill(keyboard::DeviceState::default());
                self.total = 0;
                self.capacity_events = 0;
            }
            _ => {}
        }
    }
}
#[derive(Clone)]
pub(crate) enum State {
    Mouse(Box<Mouse>),
    Keyboard(Box<Keyboard>),
}
impl State {
    pub fn new(kind: u32, capacity: usize, timeout: u32) -> Option<Self> {
        match kind {
            0 if (1..=10080).contains(&capacity) => {
                Some(Self::Mouse(Box::new(Mouse::new(capacity, timeout))))
            }
            1 => Some(Self::Keyboard(Box::new(Keyboard::new()))),
            _ => None,
        }
    }
    pub fn command(&mut self, operation: u32, value: u64) {
        match self {
            Self::Mouse(state) => state.command(operation, value),
            Self::Keyboard(state) => state.command(operation, value),
        }
    }
}
#[repr(C)]
pub(crate) struct MouseView {
    pub minutes: *const mouse::Minute,
    pub capacity: usize,
    pub lifetime: *const [mouse::Counts; 5],
    pub diagnostics: *const mouse::Diagnostics,
    pub latest: i64,
}
#[repr(C)]
pub(crate) struct KeyboardView {
    pub minutes: *const keyboard::Minute,
    pub capacity: usize,
    pub total: u64,
    pub capacity_events: u64,
}
