//! Manifest-validated ETW process traffic. Process handles are resolved only
//! when draining; creation/exit times constrain attribution across PID reuse.
use crate::{
    capture_gate::Window,
    collector_security::{Identity, process_identity},
    models::Answer,
    ndis_native::clock,
    process_data::{self, Data, Event, Pending},
    rankings::Accumulator,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ffi::c_void,
    mem::{offset_of, size_of},
    ptr, slice,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME, GetLastError, HANDLE},
        System::{
            Com::CoCreateGuid,
            Diagnostics::Etw::*,
            SystemInformation::GetTickCount64,
            Threading::{
                GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_NAME_FORMAT,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
            },
        },
    },
    core::{GUID, PCWSTR, PWSTR},
};
const PROVIDER: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
const INVALID: PROCESSTRACE_HANDLE = PROCESSTRACE_HANDLE { Value: u64::MAX };
#[repr(C)]
#[derive(Clone, Copy)]
struct Buffer {
    p: EVENT_TRACE_PROPERTIES,
    name: [u16; 128],
}
impl Default for Buffer {
    fn default() -> Self {
        Self {
            p: EVENT_TRACE_PROPERTIES::default(),
            name: [0; 128],
        }
    }
}
struct Shared {
    data: Mutex<Data>,
    schemas: Mutex<BTreeMap<u32, bool>>,
    accepting: AtomicBool,
    window: Arc<Window>,
    process_code: AtomicU32,
}
impl Shared {
    fn data(&self) -> MutexGuard<'_, Data> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn schema(&self, record: &EVENT_RECORD) -> bool {
        let key = (u32::from(record.EventHeader.EventDescriptor.Id) << 8)
            | u32::from(record.EventHeader.EventDescriptor.Version);
        let mut schemas = self.schemas.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(valid) = schemas.get(&key) {
            return *valid;
        }
        let valid = read_schema(record);
        schemas.insert(key, valid);
        valid
    }
}
fn read_schema(record: &EVENT_RECORD) -> bool {
    let mut length = 0;
    // SAFETY: ETW lends a valid record; this first call requests only buffer size.
    unsafe {
        TdhGetEventInformation(record, None, None, &mut length);
    }
    if length < size_of::<TRACE_EVENT_INFO>() as u32 || length > 65536 {
        return false;
    }
    let capacity = length as usize;
    let mut buffer = vec![0usize; capacity.div_ceil(size_of::<usize>())];
    let info = buffer.as_mut_ptr().cast::<TRACE_EVENT_INFO>();
    // SAFETY: aligned backing allocation covers the requested byte capacity.
    if unsafe { TdhGetEventInformation(record, None, Some(info), &mut length) } != 0
        || length as usize > capacity
    {
        return false;
    }
    // SAFETY: the successful TDH call returned at most the allocated capacity.
    let raw = unsafe { slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), length as usize) };
    valid_schema(raw)
}
fn valid_schema(raw: &[u8]) -> bool {
    if raw.len()
        < offset_of!(TRACE_EVENT_INFO, EventPropertyInfoArray)
            + 2 * size_of::<EVENT_PROPERTY_INFO>()
    {
        return false;
    }
    // SAFETY: bounds cover the fixed header and two properties. Copies use
    // unaligned reads so synthetic or system byte buffers need no alignment.
    unsafe {
        let info = ptr::read_unaligned(raw.as_ptr().cast::<TRACE_EVENT_INFO>());
        if info.TopLevelPropertyCount < 2 {
            return false;
        }
        let properties = raw
            .as_ptr()
            .add(offset_of!(TRACE_EVENT_INFO, EventPropertyInfoArray))
            .cast::<EVENT_PROPERTY_INFO>();
        for (i, name) in ["PID", "size"].iter().enumerate() {
            let p = properties.add(i).read_unaligned();
            let at = p.NameOffset as usize;
            if p.Flags.0 != 0
                || p.Anonymous2.count != 1
                || p.Anonymous1.nonStructType.InType != 8
                || at >= raw.len()
            {
                return false;
            }
            let expected: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            if at + expected.len() * 2 > raw.len() {
                return false;
            }
            for (j, c) in expected.iter().enumerate() {
                if u16::from_le_bytes([raw[at + j * 2], raw[at + j * 2 + 1]]) != *c {
                    return false;
                }
            }
        }
    }
    true
}
unsafe extern "system" fn callback(record: *mut EVENT_RECORD) {
    // SAFETY: ETW provides an initialized record and the retained Shared pointer.
    let Some(record) = (unsafe { record.as_ref() }) else {
        return;
    };
    // SAFETY: OpenTrace context comes from Arc::as_ptr, retained until thread join.
    let Some(shared) = (unsafe { (record.UserContext as *const Shared).as_ref() }) else {
        return;
    };
    let accepting = shared.accepting.load(Ordering::SeqCst);
    let gate = shared.window.load(1) == 1;
    let gate_start = shared.window.load(0);
    if !accepting
        || !gate
        || record.EventHeader.TimeStamp < gate_start
        || record.EventHeader.ProviderId != PROVIDER
        || !process_data::recognized(record.EventHeader.EventDescriptor.Id)
    {
        return;
    }
    let bytes = if record.UserDataLength == 0 || record.UserData.is_null() {
        &[]
    } else {
        // SAFETY: payload is borrowed only for this callback and covers UserDataLength.
        unsafe {
            slice::from_raw_parts(
                record.UserData.cast::<u8>(),
                usize::from(record.UserDataLength),
            )
        }
    };
    let schema = record.EventHeader.EventDescriptor.Version == 0
        && bytes.len() >= 8
        && shared.schema(record);
    shared.data().event(Event {
        accepting,
        gate,
        gate_start,
        provider: true,
        id: record.EventHeader.EventDescriptor.Id,
        version: record.EventHeader.EventDescriptor.Version,
        time: record.EventHeader.TimeStamp,
        bytes,
        schema,
    });
}
struct Process {
    handle: HANDLE,
    birth: u64,
    id: Value,
    owner: Option<Identity>,
}
impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: this cached process exclusively owns the handle returned by OpenProcess.
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}
fn stamp(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}
fn times(handle: HANDLE) -> Option<(u64, u64)> {
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: handle stays owned by caller; four initialized output slots are distinct.
    unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) }.ok()?;
    Some((stamp(created), stamp(exited)))
}
fn unknown() -> Value {
    json!({"key":"unknown","name":"","path":"","attribution":"unknown"})
}
pub struct Capture {
    shared: Arc<Shared>,
    buffer: Box<Buffer>,
    session: CONTROLTRACE_HANDLE,
    consumer: PROCESSTRACE_HANDLE,
    thread: Option<JoinHandle<()>>,
    processes: BTreeMap<u32, Vec<Process>>,
    start_code: u32,
    enable_code: u32,
    lost: u32,
    buffers_lost: u32,
    requested: bool,
    policy: Option<Identity>,
}
impl Capture {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Shared {
                data: Mutex::new(Data::default()),
                schemas: Mutex::new(BTreeMap::new()),
                accepting: AtomicBool::new(false),
                window: Arc::new(Window::default()),
                process_code: AtomicU32::new(0),
            }),
            buffer: Box::default(),
            session: CONTROLTRACE_HANDLE::default(),
            consumer: INVALID,
            thread: None,
            processes: BTreeMap::new(),
            start_code: 21,
            enable_code: 21,
            lost: 0,
            buffers_lost: 0,
            requested: false,
            policy: None,
        }
    }
    pub fn gate_target(&self) -> *const c_void {
        Arc::as_ptr(&self.shared).cast()
    }
    pub(crate) fn for_identity(identity: Identity, window: Arc<Window>) -> Self {
        let mut capture = Self::with_window(window);
        capture.policy = Some(identity);
        capture
    }
    pub(crate) fn with_window(window: Arc<Window>) -> Self {
        let mut capture = Self::new();
        if let Some(shared) = Arc::get_mut(&mut capture.shared) {
            shared.window = window;
        }
        capture
    }
    pub(crate) fn window(&self) -> Arc<Window> {
        self.shared.window.clone()
    }
    fn stop(&mut self) {
        self.shared.accepting.store(false, Ordering::SeqCst);
        if self.session.Value != 0 {
            // SAFETY: stable session properties/name belong to this controller. No data
            // lock is held while the system drains callback events.
            unsafe {
                let _ = ControlTraceW(
                    self.session,
                    PCWSTR(self.buffer.name.as_ptr()),
                    &mut self.buffer.p,
                    EVENT_TRACE_CONTROL_STOP,
                );
            }
            self.lost = self.buffer.p.EventsLost;
            self.buffers_lost = self.buffer.p.RealTimeBuffersLost;
            self.session = CONTROLTRACE_HANDLE::default();
        }
        if self.consumer != INVALID {
            // SAFETY: this controller owns the consumer; close releases ProcessTrace.
            unsafe {
                let _ = CloseTrace(self.consumer);
            }
            self.consumer = INVALID;
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
    fn start(&mut self) {
        *self.buffer = Buffer::default();
        let p = &mut self.buffer.p;
        p.Wnode.BufferSize = size_of::<Buffer>() as u32;
        p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        p.Wnode.ClientContext = 2;
        // SAFETY: GUID generation requires no COM apartment or borrowed interface.
        p.Wnode.Guid = unsafe { CoCreateGuid() }.unwrap_or_default();
        p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING;
        p.BufferSize = 64;
        p.MinimumBuffers = 2;
        p.MaximumBuffers = 16;
        p.FlushTimer = 1;
        p.LoggerNameOffset = offset_of!(Buffer, name) as u32;
        // SAFETY: process ID and monotonic clock need no handles.
        let (pid, tick) = unsafe { (GetCurrentProcessId(), GetTickCount64()) };
        let name = format!("PulseTrace.ProcessTraffic.{pid}.{tick}");
        for (slot, c) in self.buffer.name.iter_mut().zip(name.encode_utf16()) {
            *slot = c;
        }
        // SAFETY: full stable buffer covers its NUL-terminated inline name offset.
        self.start_code = unsafe {
            StartTraceW(
                &mut self.session,
                PCWSTR(self.buffer.name.as_ptr()),
                &mut self.buffer.p,
            )
        }
        .0;
        if self.start_code != 0 {
            self.session = CONTROLTRACE_HANDLE::default();
            return;
        }
        let mut log = EVENT_TRACE_LOGFILEW {
            LoggerName: PWSTR(self.buffer.name.as_mut_ptr()),
            Context: Arc::as_ptr(&self.shared) as *mut c_void,
            ..Default::default()
        };
        log.Anonymous1.ProcessTraceMode =
            PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        log.Anonymous2.EventRecordCallback = Some(callback);
        // SAFETY: callback context/name remain alive through close and thread join.
        self.consumer = unsafe { OpenTraceW(&mut log) };
        if self.consumer == INVALID {
            // SAFETY: immediately capture the failing API's last error.
            self.enable_code = unsafe { GetLastError() }.0;
            self.stop();
            return;
        }
        let shared = self.shared.clone();
        let consumer = self.consumer;
        match thread::Builder::new()
            .name("pulsetrace-process-traffic".into())
            .spawn(move || {
                // SAFETY: only this thread processes the controller-owned consumer; Shared
                // and all callback state remain retained until the controller joins it.
                let code = unsafe { ProcessTrace(&[consumer], None, None) }.0;
                shared.process_code.store(code, Ordering::SeqCst);
            }) {
            Ok(thread) => self.thread = Some(thread),
            Err(_) => {
                self.enable_code = 8;
                self.stop();
                return;
            }
        }
        // SAFETY: valid owned session/provider; no optional enable parameters supplied.
        self.enable_code = unsafe {
            EnableTraceEx2(
                self.session,
                &PROVIDER,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                TRACE_LEVEL_VERBOSE as u8,
                0x30,
                0,
                1000,
                None,
            )
        }
        .0;
        if self.enable_code != 0 {
            self.stop();
            return;
        }
        self.shared.accepting.store(true, Ordering::SeqCst);
    }
    fn resolve(&mut self, pid: u32, event: &Pending) -> Option<Value> {
        if self.processes.len() > 4096 {
            self.processes.clear();
        }
        let versions = self.processes.entry(pid).or_default();
        // SAFETY: query/synchronize rights only; inaccessible processes stay unresolved.
        if let Ok(handle) = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                false,
                pid,
            )
        } {
            let mut owned = Process {
                handle,
                birth: 0,
                id: unknown(),
                owner: None,
            };
            if let Some((birth, _)) = times(handle)
                && !versions.iter().any(|p| p.birth == birth)
            {
                owned.birth = birth;
                if self.policy.is_some() {
                    owned.owner = process_identity(handle).ok();
                }
                let mut path = vec![0u16; 32768];
                let mut length = path.len() as u32;
                // SAFETY: owned process stays open and output buffer matches given capacity.
                if unsafe {
                    QueryFullProcessImageNameW(
                        handle,
                        PROCESS_NAME_FORMAT(0),
                        PWSTR(path.as_mut_ptr()),
                        &mut length,
                    )
                }
                .is_ok()
                    && (length as usize) <= path.len()
                {
                    owned.id = Accumulator::default()
                        .call(
                            "identity",
                            &json!({"path":String::from_utf16_lossy(&path[..length as usize])}),
                        )
                        .unwrap_or_else(|_| unknown());
                }
                versions.push(owned);
                if versions.len() > 4 {
                    versions.remove(0);
                }
            }
        }
        for process in versions {
            if let Some((_, exit)) = times(process.handle)
                && process.birth != 0
                && event.first <= event.last
                && process.birth <= event.first
                && (exit == 0 || exit >= event.last)
            {
                if self
                    .policy
                    .as_ref()
                    .is_some_and(|policy| process.owner.as_ref() != Some(policy))
                {
                    return None;
                }
                return Some(process.id.clone());
            }
        }
        self.policy.is_none().then(unknown)
    }
    fn drain(&mut self) -> Value {
        if self.session.Value != 0 {
            let mut buffer = *self.buffer;
            // SAFETY: local full-size copy retains valid name offsets; query cannot alias
            // the live callback counter state.
            let code = unsafe {
                ControlTraceW(
                    self.session,
                    PCWSTR(self.buffer.name.as_ptr()),
                    &mut buffer.p,
                    EVENT_TRACE_CONTROL_QUERY,
                )
            }
            .0;
            if code == 0 {
                self.lost = buffer.p.EventsLost;
                self.buffers_lost = buffer.p.RealTimeBuffersLost;
            }
        }
        let (pending, rejected, overflow) = {
            let mut d = self.shared.data();
            (std::mem::take(&mut d.pending), d.rejected, d.overflow)
        };
        // Preserve pending PID/bucket order. The caller's existing accumulator
        // may be near capacity, so pre-merging or sorting identities here would
        // change which observations receive the overflow bucket.
        let mut rows = Vec::with_capacity(pending.len());
        for ((minute, pid, family, up), value) in pending {
            let Some(id) = self.resolve(pid, &value) else {
                continue;
            };
            let quality =
                if self.lost != 0 || self.buffers_lost != 0 || rejected != 0 || overflow != 0 {
                    16
                } else {
                    0
                } | if id["key"] == "unknown" { 8 } else { 0 };
            rows.push(json!({"minute":minute,"source":"windows_etw","kind":"app","key":id["key"],"name":id["name"],"path":id["path"],"attribution":id["attribution"],"family":family,"upload":if up{value.bytes}else{0},"download":if up{0}else{value.bytes},"quality":quality}));
        }
        let status = self.view_status(rejected, overflow);
        json!({"status":status,"rows":rows})
    }
    fn view_status(&self, rejected: u64, overflow: u64) -> Value {
        let mut status = json!({"state":if self.shared.accepting.load(Ordering::SeqCst){"observing"}else if !self.requested{"disabled"}else if self.start_code==5||self.enable_code==5{"permission_denied"}else{"unavailable"},"source":"windows_etw","basis":"etw_reported_size","start_status":self.start_code,"enable_status":self.enable_code,"process_status":self.shared.process_code.load(Ordering::SeqCst),"events_lost":self.lost,"buffers_lost":self.buffers_lost,"rejected_events":rejected,"queue_overflow":overflow,"reference_validated":false,"interface_binding":false});
        if self.policy.is_some() {
            status["scope"] = json!("current_user_session");
        }
        status
    }
    pub fn call(&mut self, op: &str, p: &Value) -> Answer {
        match op {
            "status" => {
                let data = self.shared.data();
                Ok(self.view_status(data.rejected, data.overflow))
            }
            "configure" => {
                let enabled = p["enabled"].as_bool().unwrap_or(false);
                if enabled != self.requested {
                    self.requested = enabled;
                    if enabled {
                        self.start();
                    } else {
                        self.stop();
                    }
                }
                Ok(Value::Null)
            }
            "drain" => Ok(self.drain()),
            _ => Err("Unknown process capture operation".into()),
        }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}
pub unsafe fn gate(target: *const c_void, enabled: bool) {
    // SAFETY: the adapter obtained this separate Arc allocation before starting
    // its worker and retains the capture until all callers/consumer have stopped.
    let Some(shared) = (unsafe { (target as *const Shared).as_ref() }) else {
        return;
    };
    if enabled && shared.window.load(1) != 1 {
        shared.window.store(0, clock());
    }
    shared.window.store(1, i64::from(enabled));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifest_bounds_and_native_fields() {
        let base = offset_of!(TRACE_EVENT_INFO, EventPropertyInfoArray);
        let names = base + 2 * size_of::<EVENT_PROPERTY_INFO>();
        let mut raw = vec![0u8; names + 18];
        let header = TRACE_EVENT_INFO {
            TopLevelPropertyCount: 2,
            PropertyCount: 2,
            ..Default::default()
        };
        // SAFETY: fixture covers a header, two properties and both terminated names.
        unsafe {
            raw.as_mut_ptr()
                .cast::<TRACE_EVENT_INFO>()
                .write_unaligned(header);
            for (i, at) in [names, names + 8].iter().enumerate() {
                let mut property = EVENT_PROPERTY_INFO {
                    NameOffset: *at as u32,
                    ..Default::default()
                };
                property.Anonymous1.nonStructType.InType = 8;
                property.Anonymous2.count = 1;
                raw.as_mut_ptr()
                    .add(base + i * size_of::<EVENT_PROPERTY_INFO>())
                    .cast::<EVENT_PROPERTY_INFO>()
                    .write_unaligned(property);
            }
        }
        for (at, name) in [(names, "PID"), (names + 8, "size")] {
            for (i, c) in name.encode_utf16().chain(Some(0)).enumerate() {
                raw[at + i * 2..at + i * 2 + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        assert!(valid_schema(&raw));
        for end in 0..raw.len() {
            assert!(!valid_schema(&raw[..end]));
        }
        for field in [
            offset_of!(EVENT_PROPERTY_INFO, Flags),
            offset_of!(EVENT_PROPERTY_INFO, NameOffset),
            offset_of!(EVENT_PROPERTY_INFO, Anonymous1),
            offset_of!(EVENT_PROPERTY_INFO, Anonymous2),
        ] {
            let mut bad = raw.clone();
            bad[base + field..base + field + 2].copy_from_slice(&u16::MAX.to_le_bytes());
            assert!(!valid_schema(&bad));
        }
        let mut bad = raw.clone();
        bad[names] = b'p';
        assert!(!valid_schema(&bad));
        let mut unaligned = vec![0u8];
        unaligned.extend_from_slice(&raw);
        assert!(valid_schema(&unaligned[1..]));
    }
    #[test]
    fn callback_gate_and_process_lifetime() {
        let mut capture = Capture::new();
        let target = capture.gate_target();
        capture.shared.accepting.store(true, Ordering::SeqCst);
        capture.shared.schemas.lock().unwrap().insert(10 << 8, true);
        // SAFETY: process ID does not require a handle.
        let pid = unsafe { GetCurrentProcessId() };
        let mut bytes = [0u8; 8];
        bytes[..4].copy_from_slice(&pid.to_le_bytes());
        bytes[4..].copy_from_slice(&29u32.to_le_bytes());
        let mut record = EVENT_RECORD {
            UserContext: Arc::as_ptr(&capture.shared) as *mut c_void,
            UserData: bytes.as_mut_ptr().cast(),
            UserDataLength: 8,
            ..Default::default()
        };
        record.EventHeader.ProviderId = PROVIDER;
        record.EventHeader.EventDescriptor.Id = 10;
        // SAFETY: fixture context and payload remain owned for all callback calls.
        unsafe {
            gate(target, true);
            record.EventHeader.TimeStamp = clock();
            callback(&mut record);
            gate(target, false);
            callback(&mut record);
        }
        assert_eq!(capture.shared.data().pending.len(), 1);
        bytes[..4].fill(0);
        // SAFETY: the same live fixture now supplies an unresolved PID. Its
        // earlier PID sort order must survive draining into an existing caller.
        unsafe {
            gate(target, true);
            record.EventHeader.TimeStamp = clock();
            callback(&mut record);
            gate(target, false);
        }
        let drained = capture.drain();
        assert_eq!(drained["rows"].as_array().unwrap().len(), 2);
        assert_eq!(drained["rows"][0]["key"], "unknown");
        assert_eq!(drained["rows"][0]["quality"], 8);
        let row = &drained["rows"][1];
        assert_eq!(row["upload"], 29);
        assert_eq!(row["quality"], 0);
        assert!(row["key"].as_str().unwrap().starts_with("exe:"));
        assert_eq!(
            capture.resolve(
                pid,
                &Pending {
                    bytes: 1,
                    first: 1,
                    last: 2
                }
            ),
            Some(unknown())
        );
        assert!(capture.drain()["rows"].as_array().unwrap().is_empty());
    }
    #[test]
    fn collector_identity_scope_uses_verified_process_handle() {
        let identity = crate::collector_security::current_identity().unwrap();
        // SAFETY: read our PID without opening another user's process.
        let pid = unsafe { GetCurrentProcessId() };
        let time = clock() as u64;
        let event = Pending {
            bytes: 1,
            first: time,
            last: time,
        };
        let mut own = Capture::for_identity(identity.clone(), Arc::new(Window::default()));
        assert!(
            own.resolve(pid, &event).unwrap()["key"]
                .as_str()
                .unwrap()
                .starts_with("exe:")
        );
        let mut other_session = identity.clone();
        other_session.session = identity.session.wrapping_add(1);
        let mut denied = Capture::for_identity(other_session, Arc::new(Window::default()));
        assert!(denied.resolve(pid, &event).is_none());
        let mut other_sid = identity;
        other_sid.sid = "S-1-0-0".into();
        let mut denied = Capture::for_identity(other_sid, Arc::new(Window::default()));
        assert!(denied.resolve(pid, &event).is_none());
        assert!(
            own.resolve(0, &event).is_none(),
            "unverified process ownership cannot cross collector boundary"
        );
    }
}
