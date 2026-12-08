//! Shared capture cutoff state. Mirror writes are serialized with mutations so
//! an out-of-process collector can observe the same pause boundary immediately.
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicI64, Ordering},
};
pub(crate) trait Mirror: Send + Sync {
    fn store(&self, index: usize, value: i64);
}
pub struct Window {
    values: [AtomicI64; 2],
    mirrors: Mutex<Vec<Weak<dyn Mirror>>>,
}
impl Default for Window {
    fn default() -> Self {
        Self {
            values: [AtomicI64::new(0), AtomicI64::new(0)],
            mirrors: Mutex::new(Vec::new()),
        }
    }
}
impl Window {
    pub fn load(&self, index: usize) -> i64 {
        self.values
            .get(index)
            .map_or(0, |v| v.load(Ordering::SeqCst))
    }
    pub fn store(&self, index: usize, value: i64) {
        let Some(slot) = self.values.get(index) else {
            return;
        };
        let mut mirrors = self.mirrors.lock().unwrap_or_else(|e| e.into_inner());
        slot.store(value, Ordering::SeqCst);
        mirrors.retain(|mirror| {
            if let Some(mirror) = mirror.upgrade() {
                mirror.store(index, value);
                true
            } else {
                false
            }
        });
    }
    pub fn compare(&self, index: usize, expected: &mut i64, value: i64) -> bool {
        let Some(slot) = self.values.get(index) else {
            return false;
        };
        let mut mirrors = self.mirrors.lock().unwrap_or_else(|e| e.into_inner());
        match slot.compare_exchange(*expected, value, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => {
                mirrors.retain(|mirror| {
                    if let Some(mirror) = mirror.upgrade() {
                        mirror.store(index, value);
                        true
                    } else {
                        false
                    }
                });
                true
            }
            Err(actual) => {
                *expected = actual;
                false
            }
        }
    }
    // A mirror is installed only after an authenticated collector connection. Its
    // initialization and every subsequent mutation share this same ordering lock.
    #[allow(dead_code)] // Connected when the collector mapping is added next.
    pub(crate) fn attach(&self, mirror: &Arc<dyn Mirror>) {
        let mut mirrors = self.mirrors.lock().unwrap_or_else(|e| e.into_inner());
        mirrors.retain(|m| m.strong_count() != 0);
        for i in 0..2 {
            mirror.store(i, self.load(i));
        }
        mirrors.push(Arc::downgrade(mirror));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Copy([AtomicI64; 2]);
    impl Mirror for Copy {
        fn store(&self, index: usize, value: i64) {
            self.0[index].store(value, Ordering::SeqCst);
        }
    }
    #[test]
    fn cutoff_compare_and_concurrent_mirror_order() {
        let gate = Arc::new(Window::default());
        gate.store(0, 23);
        let mirror = Arc::new(Copy([AtomicI64::new(0), AtomicI64::new(0)]));
        let erased: Arc<dyn Mirror> = mirror.clone();
        gate.attach(&erased);
        assert_eq!(mirror.0[0].load(Ordering::SeqCst), 23);
        let workers: Vec<_> = (1..=8)
            .map(|id| {
                let gate = gate.clone();
                std::thread::spawn(move || {
                    let mut expected = 0;
                    let won = gate.compare(1, &mut expected, id);
                    if !won {
                        assert_ne!(expected, 0);
                    }
                    for n in 0..1000 {
                        gate.store(0, id * 1000 + n);
                    }
                    won
                })
            })
            .collect();
        let winners = workers
            .into_iter()
            .map(|w| usize::from(w.join().unwrap()))
            .sum::<usize>();
        assert_eq!(winners, 1);
        for i in 0..2 {
            assert_eq!(mirror.0[i].load(Ordering::SeqCst), gate.load(i));
        }
        let mut expected = -1;
        assert!(!gate.compare(1, &mut expected, 0));
        assert_eq!(expected, gate.load(1));
    }
}
