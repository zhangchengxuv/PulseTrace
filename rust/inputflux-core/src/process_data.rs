//! Synthetic and native process-traffic event aggregation. PID attribution is
//! resolved later, outside the event callback, using verified process lifetimes.
use std::collections::BTreeMap;
pub const EPOCH: i64 = 116444736000000000;
pub type Key = (i64, u32, i32, bool);
#[derive(Clone)]
pub struct Pending {
    pub bytes: u64,
    pub first: u64,
    pub last: u64,
}
impl Default for Pending {
    fn default() -> Self {
        Self {
            bytes: 0,
            first: u64::MAX,
            last: 0,
        }
    }
}
#[derive(Clone, Default)]
pub struct Data {
    pub pending: BTreeMap<Key, Pending>,
    pub rejected: u64,
    pub overflow: u64,
}
pub struct Event<'a> {
    pub accepting: bool,
    pub gate: bool,
    pub gate_start: i64,
    pub provider: bool,
    pub id: u16,
    pub version: u8,
    pub time: i64,
    pub bytes: &'a [u8],
    pub schema: bool,
}
pub fn recognized(id: u16) -> bool {
    matches!(id, 10 | 11 | 26 | 27 | 42 | 43 | 58 | 59)
}
impl Data {
    pub fn event(&mut self, e: Event<'_>) {
        if !e.accepting || !e.gate || e.time < e.gate_start || !e.provider || !recognized(e.id) {
            return;
        }
        if e.version != 0 || e.bytes.len() < 8 || !e.schema {
            self.rejected = self.rejected.wrapping_add(1);
            return;
        }
        if e.time < EPOCH {
            return;
        }
        let pid = u32::from_le_bytes(e.bytes[..4].try_into().unwrap_or_default());
        let bytes = u32::from_le_bytes(e.bytes[4..8].try_into().unwrap_or_default());
        let key = (
            (e.time - EPOCH) / 600000000,
            pid,
            if matches!(e.id, 26 | 27 | 58 | 59) {
                6
            } else {
                4
            },
            matches!(e.id, 10 | 26 | 42 | 58),
        );
        if !self.pending.contains_key(&key) && self.pending.len() >= 32768 {
            self.overflow = self.overflow.wrapping_add(1);
            return;
        }
        let row = self.pending.entry(key).or_default();
        row.bytes = row.bytes.wrapping_add(u64::from(bytes));
        row.first = row.first.min(e.time as u64);
        row.last = row.last.max(e.time as u64);
    }
}
