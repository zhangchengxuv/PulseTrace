//! Two integer cutoff slots shared with one authenticated local collector peer.
//! All mapped fields are atomic integers; no pointer, length or Rust reference
//! supplied by a client is ever interpreted in the privileged process.
use crate::{
    capture_gate::{Mirror, Window},
    collector_security::{Answer, Handle, map_security},
};
use std::{
    mem::size_of,
    ptr::NonNull,
    sync::{
        Arc,
        atomic::{AtomicI64, AtomicU64, Ordering},
    },
};
use windows::{
    Win32::{
        Foundation::{GetLastError, INVALID_HANDLE_VALUE},
        System::{Com::CoCreateGuid, Memory::*},
    },
    core::PCWSTR,
};
const MAGIC: u64 = 0x5054434741544531;
#[repr(C, align(8))]
struct Slots {
    magic: AtomicU64,
    version_kind: AtomicU64,
    values: [AtomicI64; 2],
}
pub(crate) struct Mapping {
    view: NonNull<Slots>,
    _handle: Handle,
    pub name: String,
}
// SAFETY: the view owns a stable page-backed mapping. Every mutable field is an
// aligned atomic integer, and the final Arc owner unmaps only after all users.
unsafe impl Send for Mapping {}
// SAFETY: shared access reads/writes only atomics in the live owned mapping.
unsafe impl Sync for Mapping {}
impl Mapping {
    #[cfg(test)]
    pub(crate) fn create_local(sid: &str, kind: u32) -> Answer<Arc<Self>> {
        Self::create_in(sid, kind, false)
    }
    #[cfg(test)]
    pub(crate) fn open_local(name: &str, kind: u32) -> Answer<Arc<Self>> {
        Self::open_in(name, kind, false)
    }
    pub fn create(sid: &str, kind: u32) -> Answer<Arc<Self>> {
        Self::create_in(sid, kind, true)
    }
    fn create_in(sid: &str, kind: u32, global: bool) -> Answer<Arc<Self>> {
        let security = map_security(sid)?;
        let attributes = security.attributes();
        // SAFETY: GUID generation requires no COM apartment.
        let token = unsafe { CoCreateGuid() }.map_err(|_| "COLLECTOR_MAPPING_UNAVAILABLE")?;
        let namespace = if global { "Global" } else { "Local" };
        let name = format!(
            "{namespace}\\PulseTrace.Collector.v1.{:032x}",
            token.to_u128()
        );
        let wide: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: page-backed mapping has a fixed size, scoped DACL, no inherited
        // handles and a fresh unpredictable name. No filesystem path is accepted.
        let handle = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                Some(&attributes),
                PAGE_READWRITE,
                0,
                size_of::<Slots>() as u32,
                PCWSTR(wide.as_ptr()),
            )
        }
        .map_err(|_| "COLLECTOR_MAPPING_UNAVAILABLE")?;
        // SAFETY: capture immediately after CreateFileMapping to detect name collision.
        let exists = unsafe { GetLastError() }.0 == 183;
        let handle = Handle(handle);
        if exists {
            return Err("COLLECTOR_MAPPING_UNAVAILABLE".into());
        }
        let mapping = Self::map(handle, name)?;
        // SAFETY: new mapping is exclusively initialized before its name is sent to a
        // client. Exact fixed layout contains only aligned atomics with valid values.
        unsafe {
            mapping.view.as_ptr().write(Slots {
                magic: AtomicU64::new(MAGIC),
                version_kind: AtomicU64::new((u64::from(kind) << 32) | 1),
                values: [AtomicI64::new(0), AtomicI64::new(0)],
            });
        }
        Ok(Arc::new(mapping))
    }
    pub fn open(name: &str, kind: u32) -> Answer<Arc<Self>> {
        Self::open_in(name, kind, true)
    }
    fn open_in(name: &str, kind: u32, global: bool) -> Answer<Arc<Self>> {
        let prefix = if global {
            "Global\\PulseTrace.Collector.v1."
        } else {
            "Local\\PulseTrace.Collector.v1."
        };
        let Some(token) = name.strip_prefix(prefix) else {
            return Err("COLLECTOR_MAPPING_INVALID".into());
        };
        if token.len() != 32 || !token.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("COLLECTOR_MAPPING_INVALID".into());
        }
        let wide: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: fixed mapping namespace and data-only read/write access. The caller
        // verified the pipe server's SCM process identity before accepting this name.
        let handle = unsafe {
            OpenFileMappingW(
                (FILE_MAP_READ | FILE_MAP_WRITE).0,
                false,
                PCWSTR(wide.as_ptr()),
            )
        }
        .map_err(|_| "COLLECTOR_MAPPING_UNAVAILABLE")?;
        let mapping = Self::map(Handle(handle), name.into())?;
        let expected_version = (u64::from(kind) << 32) | 1;
        if mapping.slots().magic.load(Ordering::SeqCst) != MAGIC
            || mapping.slots().version_kind.load(Ordering::SeqCst) != expected_version
        {
            return Err("COLLECTOR_MAPPING_INVALID".into());
        }
        Ok(Arc::new(mapping))
    }
    fn map(handle: Handle, name: String) -> Answer<Self> {
        // SAFETY: view covers exactly the owned fixed-size mapping, with no executable
        // permission. A failed view leaves the handle owned for automatic cleanup.
        let view = unsafe {
            MapViewOfFile(
                handle.0,
                FILE_MAP_READ | FILE_MAP_WRITE,
                0,
                0,
                size_of::<Slots>(),
            )
        };
        let view =
            NonNull::new(view.Value.cast::<Slots>()).ok_or("COLLECTOR_MAPPING_UNAVAILABLE")?;
        Ok(Self {
            view,
            _handle: handle,
            name,
        })
    }
    fn slots(&self) -> &Slots {
        // SAFETY: this owner retains the mapped handle and initialized atomic view;
        // Arc lifetime prevents unmapping while an ETW callback or client reads it.
        unsafe { self.view.as_ref() }
    }
    pub fn window(self: &Arc<Self>) -> Arc<Window> {
        let mirror: Arc<dyn Mirror> = self.clone();
        Arc::new(Window::mapped(mirror))
    }
}
impl Mirror for Mapping {
    fn load(&self, index: usize) -> i64 {
        self.slots()
            .values
            .get(index)
            .map_or(0, |v| v.load(Ordering::SeqCst))
    }
    fn store(&self, index: usize, value: i64) {
        if let Some(slot) = self.slots().values.get(index) {
            slot.store(value, Ordering::SeqCst);
        }
    }
    fn compare(&self, index: usize, expected: i64, value: i64) -> Result<i64, i64> {
        self.slots().values.get(index).ok_or(0)?.compare_exchange(
            expected,
            value,
            Ordering::SeqCst,
            Ordering::SeqCst,
        )
    }
}
impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: final owner releases its exact view before the owned handle closes.
        unsafe {
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.view.as_ptr().cast(),
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mapping_scope_and_atomic_cutoffs() {
        let identity = crate::collector_security::current_identity().unwrap();
        // Same section/view operations in a local namespace require no global
        // creation privilege. Production entry points accept only Global names.
        let created = Mapping::create_in(&identity.sid, 1, false).unwrap();
        let opened = Mapping::open_in(&created.name, 1, false).unwrap();
        assert!(Mapping::open_in(&created.name, 2, false).is_err());
        assert!(Mapping::open(&created.name, 1).is_err());
        let gate = Window::default();
        let mirror: Arc<dyn Mirror> = opened;
        gate.attach(&mirror);
        let server = created.window();
        gate.store(0, 35);
        gate.store(1, 47);
        assert_eq!(server.load(0), 35);
        assert_eq!(server.load(1), 47);
        let mut expected = 47;
        assert!(server.compare(1, &mut expected, 52));
        assert_eq!(mirror.load(1), 52);
        for bad in [
            "",
            "Local\\other",
            "Global\\PulseTrace.Collector.v1.not-a-token",
        ] {
            assert!(Mapping::open(bad, 1).is_err());
        }
    }
}
