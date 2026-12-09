//! Owned ETW session and consumer. Callback storage outlives ProcessTrace; stop
//! never holds the counter lock while asking Windows to drain the consumer.
use crate::{
    models::Answer,
    ndis_data::{self, Data, Event, Status},
};
use serde_json::{Value, json};
use std::{
    ffi::c_void,
    mem::{offset_of, size_of},
    slice,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, GetLastError, WAIT_OBJECT_0},
        System::{
            Com::CoCreateGuid,
            Diagnostics::Etw::*,
            SystemInformation::{GetSystemTimeAsFileTime, GetTickCount64},
            Threading::{
                GetCurrentProcessId, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
            },
        },
    },
    core::{GUID, PCWSTR, PWSTR},
};

const PROVIDER: GUID = GUID::from_u128(0x2ed6006e_4729_4609_b423_3ee7bcd678ef);
const INVALID: PROCESSTRACE_HANDLE = PROCESSTRACE_HANDLE { Value: u64::MAX };
pub type GateCallback = unsafe extern "C" fn(*mut c_void, *mut i64, *mut i64);
#[derive(Clone, Copy, Default)]
struct Gate {
    callback: Option<GateCallback>,
    context: usize,
}
struct Shared {
    data: Mutex<Data>,
    gate: Gate,
    window: Option<Arc<crate::capture_gate::Window>>,
    cutoff: AtomicI64,
    processing: AtomicU32,
    done: AtomicBool,
}
impl Shared {
    fn data(&self) -> MutexGuard<'_, Data> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Buffer {
    properties: EVENT_TRACE_PROPERTIES,
    name: [u16; 128],
}
impl Default for Buffer {
    fn default() -> Self {
        Self {
            properties: EVENT_TRACE_PROPERTIES::default(),
            name: [0; 128],
        }
    }
}
#[repr(C)]
struct Details {
    properties: EVENT_TRACE_PROPERTIES,
    name: [u16; 1025],
    file: [u16; 1025],
}

pub fn clock() -> i64 {
    // SAFETY: this Windows clock has no pointer or initialization prerequisites.
    let time = unsafe { GetSystemTimeAsFileTime() };
    ((u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)) as i64
}
fn tick() -> u64 {
    // SAFETY: GetTickCount64 has no pointer or initialization prerequisites.
    unsafe { GetTickCount64() }
}
fn stop_orphans() {
    let mut details: Vec<Details> = (0..256)
        .map(|_| Details {
            properties: EVENT_TRACE_PROPERTIES::default(),
            name: [0; 1025],
            file: [0; 1025],
        })
        .collect();
    let mut pointers: Vec<_> = details
        .iter_mut()
        .map(|d| {
            d.properties.Wnode.BufferSize = size_of::<Details>() as u32;
            d.properties.LoggerNameOffset = offset_of!(Details, name) as u32;
            d.properties.LogFileNameOffset = offset_of!(Details, file) as u32;
            &mut d.properties as *mut EVENT_TRACE_PROPERTIES
        })
        .collect();
    let mut count = 0;
    // SAFETY: all pointers refer to distinct initialized Details allocations,
    // whose inline names/files are covered by the supplied BufferSize/offsets.
    let status = unsafe { QueryAllTracesW(&mut pointers, &mut count) }.0;
    if status != 0 && status != 234 {
        return;
    }
    // SAFETY: process ID reads do not require a handle.
    let current = unsafe { GetCurrentProcessId() };
    for d in details.iter_mut().take((count as usize).min(256)) {
        if d.properties.LogFileMode & EVENT_TRACE_REAL_TIME_MODE == 0 || d.file[0] != 0 {
            continue;
        }
        let len = d.name.iter().position(|c| *c == 0).unwrap_or(d.name.len());
        let owner = ndis_data::owner(&String::from_utf16_lossy(&d.name[..len]));
        if owner == 0 || owner == current || len == d.name.len() {
            continue;
        }
        // SAFETY: request synchronization access only; never terminate a process.
        let exited = unsafe {
            match OpenProcess(PROCESS_SYNCHRONIZE, false, owner) {
                Ok(handle) => {
                    let exited = WaitForSingleObject(handle, 0) == WAIT_OBJECT_0;
                    let _ = CloseHandle(handle);
                    exited
                }
                Err(error) => error.code().0 as u32 == 0x80070057,
            }
        };
        if exited {
            // SAFETY: strict PulseTrace name is terminated and owner is confirmed
            // exited. Inaccessible/live owners and unrelated sessions are kept.
            unsafe {
                let _ = ControlTraceW(
                    CONTROLTRACE_HANDLE::default(),
                    PCWSTR(d.name.as_ptr()),
                    &mut d.properties,
                    EVENT_TRACE_CONTROL_STOP,
                );
            }
        }
    }
}
unsafe extern "system" fn callback(record: *mut EVENT_RECORD) {
    // SAFETY: ETW lends an initialized event and our stable Shared context only
    // until this callback returns; OpenTrace registered this exact pointer.
    let Some(record) = (unsafe { record.as_ref() }) else {
        return;
    };
    // SAFETY: context was Arc::as_ptr and remains retained through consumer join.
    let Some(shared) = (unsafe { (record.UserContext as *const Shared).as_ref() }) else {
        return;
    };
    if record.EventHeader.ProviderId != PROVIDER
        || record.EventHeader.EventDescriptor.Id != 1001
        || record.UserDataLength < 12
        || record.UserData.is_null()
    {
        return;
    }
    let (mut start, mut stop) = (0, 0);
    if let Some(window) = &shared.window {
        start = window.load(0);
        stop = window.load(1);
    } else if let Some(gate) = shared.gate.callback {
        // SAFETY: native owner retains its noexcept gate and context until stop
        // joins this consumer. The two output slots are disjoint initialized i64s.
        unsafe { gate(shared.gate.context as *mut c_void, &mut start, &mut stop) };
    }
    // SAFETY: ETW guarantees UserDataLength readable bytes during this callback.
    let bytes = unsafe {
        slice::from_raw_parts(
            record.UserData.cast::<u8>(),
            usize::from(record.UserDataLength),
        )
    };
    shared.data().event(Event {
        provider: true,
        id: 1001,
        version: record.EventHeader.EventDescriptor.Version,
        keyword: record.EventHeader.EventDescriptor.Keyword,
        time: record.EventHeader.TimeStamp,
        bytes,
        start,
        stop,
        cutoff: shared.cutoff.load(Ordering::SeqCst),
    });
}
pub struct Capture {
    shared: Arc<Shared>,
    buffer: Box<Buffer>,
    session: CONTROLTRACE_HANDLE,
    consumer: PROCESSTRACE_HANDLE,
    thread: Option<JoinHandle<()>>,
    generation: u64,
    last_attempt: u64,
    start_status: u32,
    enable_status: u32,
    active: bool,
    checked_orphans: bool,
}
impl Capture {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Shared {
                data: Mutex::new(Data::default()),
                gate: Gate::default(),
                window: None,
                cutoff: AtomicI64::new(0),
                processing: AtomicU32::new(0),
                done: AtomicBool::new(false),
            }),
            buffer: Box::default(),
            session: CONTROLTRACE_HANDLE::default(),
            consumer: INVALID,
            thread: None,
            generation: 0,
            last_attempt: 0,
            start_status: 21,
            enable_status: 21,
            active: false,
            checked_orphans: false,
        }
    }
    pub fn set_gate(&mut self, callback: GateCallback, context: usize) {
        // The C++ adapter calls this once, before the first configure/start.
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.gate = Gate {
                callback: Some(callback),
                context,
            };
        }
    }
    pub fn set_window(&mut self, window: Option<Arc<crate::capture_gate::Window>>) {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.window = window;
        }
    }
    fn stopped_error(&self) {
        if self.active && self.shared.done.load(Ordering::SeqCst) {
            self.shared.data().error = format!(
                "ETW consumer stopped: {}",
                self.shared.processing.load(Ordering::SeqCst)
            );
        }
    }
    fn stop(&mut self) {
        if self.session.Value == 0 {
            return;
        }
        self.shared.cutoff.store(clock(), Ordering::SeqCst);
        // SAFETY: session and stable inline name/properties belong to this owner.
        let code = unsafe {
            ControlTraceW(
                self.session,
                PCWSTR(self.buffer.name.as_ptr()),
                &mut self.buffer.properties,
                EVENT_TRACE_CONTROL_STOP,
            )
        }
        .0;
        {
            let mut data = self.shared.data();
            data.lost = self.buffer.properties.EventsLost;
            data.buffers_lost = self.buffer.properties.RealTimeBuffersLost;
            if code != 0 {
                data.error = format!("ETW stop failed: {code}");
            }
        }
        if code != 0 && self.consumer != INVALID {
            // SAFETY: closing a failed-stop consumer unblocks ProcessTrace.
            unsafe {
                let _ = CloseTrace(self.consumer);
            }
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if code == 0 && self.consumer != INVALID {
            // SAFETY: successful stop drained ProcessTrace; close its owned handle.
            unsafe {
                let _ = CloseTrace(self.consumer);
            }
        }
        self.consumer = INVALID;
        self.session = CONTROLTRACE_HANDLE::default();
        self.active = false;
        self.shared.data().archive();
    }
    fn start(&mut self) {
        if !self.checked_orphans {
            stop_orphans();
            self.checked_orphans = true;
        }
        self.last_attempt = tick();
        *self.buffer = Buffer::default();
        let p = &mut self.buffer.properties;
        p.Wnode.BufferSize = size_of::<Buffer>() as u32;
        p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        p.Wnode.ClientContext = 2;
        // SAFETY: CoCreateGuid allocates no interface and needs no COM apartment.
        p.Wnode.Guid = unsafe { CoCreateGuid() }.unwrap_or_default();
        p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE
            | EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING
            | EVENT_TRACE_INDEPENDENT_SESSION_MODE
            | EVENT_TRACE_STOP_ON_HYBRID_SHUTDOWN;
        p.BufferSize = 64;
        p.MinimumBuffers = 2;
        p.MaximumBuffers = 16;
        p.FlushTimer = 1;
        p.LoggerNameOffset = offset_of!(Buffer, name) as u32;
        self.generation = self.generation.wrapping_add(1);
        // SAFETY: no handle needed to read our process ID.
        let process = unsafe { GetCurrentProcessId() };
        let name = format!("PulseTrace.Ndis.{process}.{}", self.generation);
        for (slot, c) in self.buffer.name.iter_mut().zip(name.encode_utf16()) {
            *slot = c;
        }
        self.shared.cutoff.store(0, Ordering::SeqCst);
        self.shared.processing.store(0, Ordering::SeqCst);
        self.shared.done.store(false, Ordering::SeqCst);
        self.shared.data().start_reset();
        self.enable_status = 21;
        // SAFETY: buffer covers its name offset, is stable and NUL terminated.
        self.start_status = unsafe {
            StartTraceW(
                &mut self.session,
                PCWSTR(self.buffer.name.as_ptr()),
                &mut self.buffer.properties,
            )
        }
        .0;
        if self.start_status != 0 {
            self.session = CONTROLTRACE_HANDLE::default();
            self.shared.data().error = format!("StartTraceW: {}", self.start_status);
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
        // SAFETY: log is initialized; callback context and logger name outlive the
        // returned consumer, retained until stop drains and joins its thread.
        self.consumer = unsafe { OpenTraceW(&mut log) };
        if self.consumer == INVALID {
            // SAFETY: read immediately after the failing OpenTraceW call.
            self.shared.data().error = format!("OpenTraceW: {}", unsafe { GetLastError() }.0);
            self.stop();
            return;
        }
        let shared = self.shared.clone();
        let consumer = self.consumer;
        match thread::Builder::new()
            .name("pulsetrace-ndis".into())
            .spawn(move || {
                // SAFETY: this thread exclusively processes the owned consumer. The
                // controller keeps Shared and the callback gate alive until join.
                let result = unsafe { ProcessTrace(&[consumer], None, None) }.0;
                shared.processing.store(result, Ordering::SeqCst);
                shared.done.store(true, Ordering::SeqCst);
            }) {
            Ok(thread) => self.thread = Some(thread),
            Err(error) => {
                self.shared.data().error = format!("ETW consumer thread: {error}");
                self.stop();
                return;
            }
        }
        // SAFETY: session/provider are valid; no enable-parameter pointer is used.
        self.enable_status = unsafe {
            EnableTraceEx2(
                self.session,
                &PROVIDER,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                TRACE_LEVEL_VERBOSE as u8,
                u64::MAX,
                0,
                1000,
                None,
            )
        }
        .0;
        if self.enable_status != 0 {
            self.shared.data().error = format!("EnableTraceEx2: {}", self.enable_status);
            self.stop();
            return;
        }
        self.active = true;
    }
    fn configure(&mut self, enabled: bool, index: u32, luid: u64, mac: [u8; 6]) {
        self.stopped_error();
        if self.active && self.shared.done.load(Ordering::SeqCst) {
            self.stop();
        }
        let changed = {
            let d = self.shared.data();
            !enabled || d.index != index || d.luid != luid || d.mac != mac
        };
        if self.active && changed {
            self.stop();
        }
        if !enabled || index == 0 {
            self.shared.data().index = 0;
            self.last_attempt = 0;
            return;
        }
        if self.active {
            return;
        }
        {
            let mut d = self.shared.data();
            if d.index == index
                && d.luid == luid
                && self.last_attempt != 0
                && tick().wrapping_sub(self.last_attempt) < 30000
            {
                return;
            }
            d.index = index;
            d.luid = luid;
            d.mac = mac;
        }
        self.start();
    }
    fn snapshot(&mut self, minute: i64) -> Value {
        self.stopped_error();
        if self.session.Value != 0 {
            let mut buffer = *self.buffer;
            // SAFETY: query writes into a local full-sized Buffer with preserved
            // inline offsets; it does not borrow or alias the callback counter lock.
            let code = unsafe {
                ControlTraceW(
                    self.session,
                    PCWSTR(self.buffer.name.as_ptr()),
                    &mut buffer.properties,
                    EVENT_TRACE_CONTROL_QUERY,
                )
            }
            .0;
            let mut d = self.shared.data();
            if code == 0 {
                d.lost = buffer.properties.EventsLost;
                d.buffers_lost = buffer.properties.RealTimeBuffersLost;
            } else {
                d.error = format!("ETW quality query failed: {code}");
            }
        }
        self.shared.data().snapshot(Status {
            minute,
            tick: tick(),
            running: self.active && !self.shared.done.load(Ordering::SeqCst),
            start: self.start_status,
            enable: self.enable_status,
            processing: self.shared.processing.load(Ordering::SeqCst),
        })
    }
    pub fn call(&mut self, op: &str, p: &Value) -> Answer {
        match op {
            "configure" => {
                let index = p["index"]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or("Invalid interface index")?;
                let luid = p["luid"].as_u64().ok_or("Invalid interface identifier")?;
                let mac = serde_json::from_value(p["mac"].clone()).map_err(|e| e.to_string())?;
                self.configure(p["enabled"].as_bool().unwrap_or(false), index, luid, mac);
                Ok(Value::Null)
            }
            "snapshot" => Ok(self.snapshot(p["minute"].as_i64().ok_or("Invalid capture minute")?)),
            "stop" => {
                self.stop();
                Ok(json!(null))
            }
            _ => Err("Unknown native capture operation".into()),
        }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}
