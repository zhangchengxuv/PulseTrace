//! Privilege-separated collector service. Its only externally reachable
//! operations select a real interface, control scoped observation and read counts.
use crate::{
    capture_gate::Window,
    collector_io::{self, MAX_REQUEST, MAX_RESPONSE, Pipe},
    collector_mapping::Mapping,
    collector_protocol::{self as protocol, Kind, Request},
    collector_security::{Answer, Handle, Identity, pipe_identity, valid_sid},
    ndis_native, process_native,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::WAIT_OBJECT_0,
        System::{Pipes::GetNamedPipeClientProcessId, Services::*, Threading::WaitForSingleObject},
    },
    core::{PCWSTR, PWSTR},
};
const CAPACITY: usize = 8;
/// Installation-only entry point. Not reachable through collector IPC.
pub fn manage(operation: &str, id: &str, owner_sid: &str) -> Result<(), String> {
    crate::collector_install::manage(operation, id, owner_sid)
}
struct Config {
    id: String,
    owner: String,
    name: String,
}
static CONFIG: OnceLock<Config> = OnceLock::new();
static STATE: OnceLock<ServiceState> = OnceLock::new();
struct ServiceState {
    stop: Arc<Handle>,
    handle: AtomicUsize,
    status: Mutex<SERVICE_STATUS>,
}
impl ServiceState {
    fn report(&self, current: SERVICE_STATUS_CURRENT_STATE, error: u32) {
        let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        status.dwCurrentState = current;
        status.dwWin32ExitCode = error;
        status.dwServiceSpecificExitCode = u32::from(error == 1066);
        status.dwControlsAccepted = if current == SERVICE_RUNNING {
            SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN
        } else {
            0
        };
        status.dwWaitHint = if current == SERVICE_STOP_PENDING {
            10000
        } else {
            0
        };
        status.dwCheckPoint = if current == SERVICE_STOP_PENDING {
            status.dwCheckPoint.wrapping_add(1)
        } else {
            0
        };
        let handle = self.handle.load(Ordering::SeqCst);
        if handle != 0 {
            // SAFETY: SCM status handle stays registered until service_main reports stop.
            unsafe {
                let _ = SetServiceStatus(SERVICE_STATUS_HANDLE(handle as *mut c_void), &*status);
            }
        }
    }
}
unsafe extern "system" fn control(
    code: u32,
    _event: u32,
    _data: *mut c_void,
    _context: *mut c_void,
) -> u32 {
    if let Some(state) = STATE.get() {
        match code {
            SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
                state.report(SERVICE_STOP_PENDING, 0);
                collector_io::signal(&state.stop);
            }
            SERVICE_CONTROL_INTERROGATE => {}
            _ => return 120,
        }
    }
    0
}
unsafe extern "system" fn service_main(_count: u32, _arguments: *mut PWSTR) {
    let Some(config) = CONFIG.get() else { return };
    let Ok(stop) = collector_io::event() else {
        return;
    };
    if STATE
        .set(ServiceState {
            stop: stop.clone(),
            handle: AtomicUsize::new(0),
            status: Mutex::new(SERVICE_STATUS {
                dwServiceType: SERVICE_WIN32_OWN_PROCESS,
                dwCurrentState: SERVICE_START_PENDING,
                dwWaitHint: 10000,
                ..Default::default()
            }),
        })
        .is_err()
    {
        return;
    }
    let wide: Vec<_> = config.name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: static service state outlives every SCM callback and the dispatcher.
    let Ok(handle) =
        (unsafe { RegisterServiceCtrlHandlerExW(PCWSTR(wide.as_ptr()), Some(control), None) })
    else {
        return;
    };
    let Some(state) = STATE.get() else { return };
    state.handle.store(handle.0 as usize, Ordering::SeqCst);
    state.report(SERVICE_START_PENDING, 0);
    let result = serve(&config.id, &config.owner, stop, || {
        state.report(SERVICE_RUNNING, 0)
    });
    state.report(SERVICE_STOPPED, if result.is_ok() { 0 } else { 1066 });
}
/// Called only by the standalone collector executable through Windows SCM.
/// Starting the executable normally does not start a privileged pipe server.
pub fn run_service(id: &str, owner_sid: &str) -> Result<(), String> {
    if !protocol::identifier(id) || !valid_sid(owner_sid) {
        return Err("COLLECTOR_INVALID_INSTALLATION".into());
    }
    let name = service_name(id);
    CONFIG
        .set(Config {
            id: id.to_ascii_lowercase(),
            owner: owner_sid.into(),
            name: name.clone(),
        })
        .map_err(|_| "COLLECTOR_ALREADY_STARTED")?;
    let mut wide: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: PWSTR(wide.as_mut_ptr()),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    // SAFETY: terminated service table/name remain live for the entire dispatcher.
    unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) }
        .map_err(|e| format!("COLLECTOR_SERVICE_DISPATCH: {}", e.code().0 as u32 & 0xffff))
}
pub(crate) fn service_name(id: &str) -> String {
    format!("InputFluxCollector-{}", id.to_ascii_lowercase())
}
pub(crate) fn legacy_service_name(id: &str) -> String {
    format!("PulseTraceCollector-{}", id.to_ascii_lowercase())
}
pub(crate) fn pipe_name(id: &str) -> String {
    format!(
        "\\\\.\\pipe\\InputFlux.Collector.v1.{}",
        id.to_ascii_lowercase()
    )
}
fn stopped(stop: &Handle) -> bool {
    // SAFETY: nonblocking query of a retained stop event.
    (unsafe { WaitForSingleObject(stop.0, 0) }) == WAIT_OBJECT_0
}
struct Registration {
    sender: mpsc::SyncSender<Pipe>,
    alive: Arc<AtomicBool>,
}
struct WorkerLife(Arc<AtomicBool>);
impl Drop for WorkerLife {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
type Key = (u32, Kind, String);
fn reply(pipe: &Pipe, result: Answer<Value>) -> Answer<()> {
    let response = match result {
        Ok(value) => json!({"ok":true,"data":value}),
        Err(error) => json!({"ok":false,"error":error}),
    };
    let bytes = serde_json::to_vec(&response).map_err(|_| "COLLECTOR_RESPONSE_FAILED")?;
    pipe.write(&bytes, MAX_RESPONSE, 5000)
}
fn serve(id: &str, owner: &str, stop: Arc<Handle>, ready: impl FnOnce()) -> Answer<()> {
    let name = pipe_name(id);
    let mut listener = Pipe::server(&name, owner, stop.clone(), true)?;
    let mut registry: BTreeMap<Key, Registration> = BTreeMap::new();
    let mut workers: Vec<JoinHandle<()>> = Vec::new();
    ready();
    let result = (|| -> Answer<()> {
        while !stopped(&stop) {
            match listener.accept() {
                Ok(()) => {}
                Err(_) if stopped(&stop) => break,
                Err(error) => return Err(error),
            }
            let next = Pipe::server(&name, owner, stop.clone(), false)?;
            let pipe = std::mem::replace(&mut listener, next);
            let handshake = (|| -> Answer<(Identity, Kind, String)> {
                let bytes = pipe.read(MAX_REQUEST, 2000)?;
                let Request::Hello { kind, client } = protocol::parse(&bytes)? else {
                    return Err("COLLECTOR_HELLO_REQUIRED".into());
                };
                let peer = pipe_identity(pipe.handle.0)?;
                if peer.sid != owner {
                    return Err("COLLECTOR_CLIENT_UNVERIFIED".into());
                }
                let mut pid = 0;
                // SAFETY: inspect only the peer process ID of our already authenticated pipe.
                unsafe { GetNamedPipeClientProcessId(pipe.handle.0, &mut pid) }
                    .map_err(|_| "COLLECTOR_CLIENT_UNVERIFIED")?;
                if pid == 0 {
                    return Err("COLLECTOR_CLIENT_UNVERIFIED".into());
                }
                Ok((peer, kind, format!("{pid}:{client}")))
            })();
            let (peer, kind, client) = match handshake {
                Ok(v) => v,
                Err(error) => {
                    let _ = reply(&pipe, Err(error));
                    continue;
                }
            };
            registry.retain(|_, value| value.alive.load(Ordering::SeqCst));
            let key = (peer.session, kind, client);
            if let Some(existing) = registry.get(&key) {
                match existing.sender.try_send(pipe) {
                    Ok(()) => continue,
                    Err(mpsc::TrySendError::Full(unsent)) => {
                        let _ = reply(&unsent, Err("COLLECTOR_SESSION_BUSY".into()));
                        continue;
                    }
                    Err(mpsc::TrySendError::Disconnected(unsent)) => {
                        let _ = reply(&unsent, Err("COLLECTOR_SESSION_EXPIRED".into()));
                        continue;
                    }
                }
            }
            if registry.len() >= CAPACITY {
                let _ = reply(&pipe, Err("COLLECTOR_SESSION_CAPACITY".into()));
                continue;
            }
            let (sender, receiver) = mpsc::sync_channel(1);
            let alive = Arc::new(AtomicBool::new(true));
            let life = WorkerLife(alive.clone());
            let worker_stop = stop.clone();
            let worker = thread::Builder::new()
                .name("pulsetrace-collector-client".into())
                .spawn(move || {
                    let _life = life;
                    session_worker(pipe, receiver, peer, kind, worker_stop);
                })
                .map_err(|_| "COLLECTOR_THREAD_UNAVAILABLE")?;
            registry.insert(key, Registration { sender, alive });
            workers.push(worker);
            let mut active = Vec::with_capacity(workers.len());
            for worker in workers.drain(..) {
                if worker.is_finished() {
                    let _ = worker.join();
                } else {
                    active.push(worker);
                }
            }
            workers = active;
        }
        Ok(())
    })();
    collector_io::signal(&stop);
    drop(registry);
    drop(listener);
    for worker in workers {
        let _ = worker.join();
    }
    result
}
enum Backend {
    Ndis(Box<ndis_native::Capture>),
    Process(Box<process_native::Capture>),
}
impl Backend {
    fn new(kind: Kind, peer: Identity, window: Arc<Window>) -> Self {
        match kind {
            Kind::Ndis => {
                let mut capture = ndis_native::Capture::new();
                capture.set_window(Some(window));
                Self::Ndis(Box::new(capture))
            }
            Kind::Process => Self::Process(Box::new(process_native::Capture::for_identity(
                peer, window,
            ))),
        }
    }
    fn configure(&mut self, enabled: bool, selected: &str) -> Answer<Value> {
        match self {
            Self::Ndis(capture) => {
                let mut params = json!({"enabled":false,"index":0,"luid":0,"mac":[0,0,0,0,0,0]});
                if enabled {
                    let observed = crate::network_native::observe(false)?;
                    if let Some(interface) = observed["interfaces"].as_array().and_then(|rows| {
                        rows.iter().find(|r| {
                            r["id"] == selected
                                && r["up"] == true
                                && r["physical"] == true
                                && matches!(r["type"].as_u64(), Some(6 | 71))
                                && r["mac"].as_array().is_some_and(|a| a.len() == 6)
                        })
                    }) {
                        params = json!({"enabled":true,"index":interface["index"],"luid":interface["luid"],"mac":interface["mac"]});
                    }
                }
                capture.call("configure", &params)
            }
            Self::Process(capture) => capture.call("configure", &json!({"enabled":enabled})),
        }
    }
    fn snapshot(&mut self) -> Answer<Value> {
        match self {
            Self::Ndis(c) => {
                let minute = (ndis_native::clock() - 116444736000000000) / 600000000;
                c.call("snapshot", &json!({"minute":minute}))
            }
            Self::Process(c) => c.call("drain", &Value::Null),
        }
    }
    fn status(&mut self) -> Answer<Value> {
        match self {
            Self::Process(c) => c.call("status", &Value::Null),
            Self::Ndis(_) => Ok(Value::Null),
        }
    }
}
fn session_worker(
    pipe: Pipe,
    receiver: mpsc::Receiver<Pipe>,
    peer: Identity,
    kind: Kind,
    stop: Arc<Handle>,
) {
    let mapping = match Mapping::create(&peer.sid, kind.code()) {
        Ok(map) => map,
        Err(error) => {
            let _ = reply(&pipe, Err(error));
            return;
        }
    };
    session_with_mapping(pipe, receiver, peer, kind, stop, mapping);
}
pub(crate) fn session_with_mapping(
    mut pipe: Pipe,
    receiver: mpsc::Receiver<Pipe>,
    peer: Identity,
    kind: Kind,
    stop: Arc<Handle>,
    mapping: Arc<Mapping>,
) {
    let window = mapping.window();
    let mut backend = Backend::new(kind, peer, window.clone());
    let mut pending: Option<Value> = None;
    let mut batch = 0u64;
    loop {
        if reply(
            &pipe,
            Ok(json!({"version":1,"kind":kind.name(),"mapping":mapping.name})),
        )
        .is_err()
        {
            break;
        }
        let mut finished = false;
        loop {
            let request = pipe
                .read(MAX_REQUEST, 10000)
                .and_then(|bytes| protocol::parse(&bytes));
            let mut close = false;
            let result = match request {
                Ok(Request::Configure { enabled, selected }) => {
                    backend.configure(enabled, &selected)
                }
                Ok(Request::Snapshot { ack }) => {
                    if kind == Kind::Process {
                        if ack == Some(batch) {
                            pending = None;
                        }
                        if pending.is_none() {
                            match backend.snapshot() {
                                Ok(mut value) => {
                                    batch = batch.wrapping_add(1);
                                    value["batch"] = json!(batch);
                                    pending = Some(value);
                                }
                                Err(error) => {
                                    let _ = reply(&pipe, Err(error));
                                    break;
                                }
                            }
                        }
                        let mut value = pending.clone().unwrap_or(Value::Null);
                        if let Ok(status) = backend.status() {
                            value["status"] = status;
                        }
                        Ok(value)
                    } else {
                        backend.snapshot()
                    }
                }
                Ok(Request::Close) => {
                    close = true;
                    finished = true;
                    Ok(Value::Null)
                }
                Ok(Request::Hello { .. }) => Err("COLLECTOR_ALREADY_CONNECTED".into()),
                Err(_) => break,
            };
            if reply(&pipe, result).is_err() || close {
                break;
            }
        }
        if kind == Kind::Ndis {
            let mut expected = 0;
            window.compare(1, &mut expected, ndis_native::clock());
        } else {
            window.store(1, 0);
        }
        let _ = backend.configure(false, "");
        drop(pipe);
        if finished {
            break;
        }
        let deadline = Instant::now() + Duration::from_secs(60);
        let next = loop {
            if stopped(&stop) || Instant::now() >= deadline {
                break None;
            }
            match receiver.recv_timeout(Duration::from_millis(250)) {
                Ok(pipe) => break Some(pipe),
                Err(mpsc::RecvTimeoutError::Disconnected) => break None,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        };
        let Some(next) = next else { break };
        pipe = next;
    }
}
