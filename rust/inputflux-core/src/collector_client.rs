//! Standard-user collector connection. SCM identity is checked before any hello
//! or mapping is accepted; transport errors remain capture diagnostics.
use crate::{
    capture_gate::{Mirror, Window},
    collector::{pipe_name, service_name},
    collector_io::{self, MAX_REQUEST, MAX_RESPONSE, Pipe},
    collector_mapping::Mapping,
    collector_protocol::{Kind, identifier},
    collector_security::{Answer, Handle},
    ndis_native, process_native,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    mem::size_of,
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Win32::System::{Com::CoCreateGuid, Pipes::GetNamedPipeServerProcessId, Services::*},
    core::PCWSTR,
};

struct Service(SC_HANDLE);
impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: this owner closes only a handle returned by the SCM API.
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}
fn service_pid(id: &str) -> Answer<u32> {
    // SAFETY: local SCM query only; never requests installation/control rights.
    let manager = Service(
        unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) }
            .map_err(|_| "COLLECTOR_SERVICE_UNAVAILABLE")?,
    );
    let name: Vec<_> = service_name(id).encode_utf16().chain(Some(0)).collect();
    // SAFETY: valid manager and terminated name, query-status permission only.
    let service = Service(
        unsafe { OpenServiceW(manager.0, PCWSTR(name.as_ptr()), SERVICE_QUERY_STATUS) }
            .map_err(|_| "COLLECTOR_SERVICE_UNAVAILABLE")?,
    );
    let mut status = SERVICE_STATUS_PROCESS::default();
    // SAFETY: initialized aligned status is exclusively borrowed as a byte buffer.
    let bytes = unsafe {
        std::slice::from_raw_parts_mut(
            (&mut status as *mut SERVICE_STATUS_PROCESS).cast(),
            size_of::<SERVICE_STATUS_PROCESS>(),
        )
    };
    let mut needed = 0;
    // SAFETY: buffer covers precisely one writable SERVICE_STATUS_PROCESS.
    unsafe { QueryServiceStatusEx(service.0, SC_STATUS_PROCESS_INFO, Some(bytes), &mut needed) }
        .map_err(|_| "COLLECTOR_SERVICE_UNAVAILABLE")?;
    if status.dwCurrentState != SERVICE_RUNNING || status.dwProcessId == 0 {
        return Err("COLLECTOR_SERVICE_UNAVAILABLE".into());
    }
    Ok(status.dwProcessId)
}
fn verify_server(pipe: &Pipe, expected: u32) -> Answer<()> {
    let mut actual = 0;
    // SAFETY: querying an already opened local pipe; no peer-supplied PID is used.
    unsafe { GetNamedPipeServerProcessId(pipe.handle.0, &mut actual) }
        .map_err(|_| "COLLECTOR_SERVER_UNVERIFIED")?;
    if actual == 0 || actual != expected {
        return Err("COLLECTOR_SERVER_UNVERIFIED".into());
    }
    Ok(())
}
fn installation() -> Option<String> {
    let marker = std::env::current_exe()
        .ok()?
        .parent()?
        .join("installed.ini");
    if std::fs::metadata(&marker).ok()?.len() > 65536 {
        return None;
    }
    let bytes = std::fs::read(marker).ok()?;
    let text = if bytes.starts_with(&[0xff, 0xfe]) {
        String::from_utf16(
            &bytes[2..]
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .collect::<Vec<_>>(),
        )
        .ok()?
    } else {
        String::from_utf8(bytes).ok()?
    };
    let mut in_section = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_section = line.eq_ignore_ascii_case("[PulseTrace]");
        }
        if in_section
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("CollectorId")
            && identifier(value.trim())
        {
            return Some(value.trim().to_ascii_lowercase());
        }
    }
    None
}
fn exchange(pipe: &Pipe, request: &Value) -> Answer<Value> {
    let bytes = serde_json::to_vec(request).map_err(|_| "COLLECTOR_INVALID_REQUEST")?;
    pipe.write(&bytes, MAX_REQUEST, 2000)?;
    let response: Value = serde_json::from_slice(&pipe.read(MAX_RESPONSE, 5000)?)
        .map_err(|_| "COLLECTOR_INVALID_RESPONSE")?;
    match response["ok"].as_bool() {
        Some(true) if response.get("data").is_some() => Ok(response["data"].clone()),
        Some(false) => Err(response["error"]
            .as_str()
            .unwrap_or("COLLECTOR_REQUEST_FAILED")
            .into()),
        _ => Err("COLLECTOR_INVALID_RESPONSE".into()),
    }
}
struct Remote {
    id: String,
    kind: Kind,
    nonce: String,
    stop: Arc<Handle>,
    pipe: Option<Pipe>,
    mapping: Option<Arc<Mapping>>,
    window: Option<Arc<Window>>,
    enabled: bool,
    selected: String,
    generation: String,
    ack: Option<u64>,
    retry: Option<Instant>,
    error: String,
}
impl Remote {
    fn new(kind: Kind) -> Option<Self> {
        let id = installation()?;
        if crate::collector_security::current_identity().ok()?.session == 0 {
            return None;
        }
        // SAFETY: GUID generation requires no apartment; no user data is encoded.
        let nonce = format!("{:032x}", unsafe { CoCreateGuid() }.ok()?.to_u128());
        Some(Self {
            id,
            kind,
            nonce,
            stop: collector_io::event().ok()?,
            pipe: None,
            mapping: None,
            window: None,
            enabled: false,
            selected: String::new(),
            generation: String::new(),
            ack: None,
            retry: None,
            error: String::new(),
        })
    }
    fn connect(&mut self) -> Answer<()> {
        if self.pipe.is_some() {
            return Ok(());
        }
        if self
            .retry
            .is_some_and(|time| time.elapsed() < Duration::from_secs(5))
        {
            return Err(self.error.clone());
        }
        self.retry = Some(Instant::now());
        let pid = service_pid(&self.id)?;
        let pipe = Pipe::client(&pipe_name(&self.id), self.stop.clone())?;
        verify_server(&pipe, pid)?;
        // Check SCM again after opening, so a service restart cannot validate a
        // stale pipe using a PID observed before the restart.
        if service_pid(&self.id)? != pid {
            return Err("COLLECTOR_SERVER_UNVERIFIED".into());
        }
        let hello = exchange(
            &pipe,
            &json!({"operation":"hello","version":1,"kind":self.kind.name(),"client":self.nonce}),
        )?;
        if hello["version"] != 1 || hello["kind"] != self.kind.name() {
            return Err("COLLECTOR_VERSION_MISMATCH".into());
        }
        let name = hello["mapping"]
            .as_str()
            .ok_or("COLLECTOR_MAPPING_INVALID")?;
        let mapping = Mapping::open(name, self.kind.code())?;
        if let Some(window) = &self.window {
            let mirror: Arc<dyn Mirror> = mapping.clone();
            window.attach(&mirror);
        }
        exchange(
            &pipe,
            &json!({"operation":"configure","enabled":self.enabled,"selected":self.selected}),
        )?;
        if self.generation != name {
            self.ack = None;
        }
        self.generation = name.into();
        self.mapping = Some(mapping);
        self.pipe = Some(pipe);
        self.retry = None;
        Ok(())
    }
    fn request(&mut self, request: &Value) -> Answer<Value> {
        let result = self
            .connect()
            .and_then(|()| exchange(self.pipe.as_ref().ok_or("COLLECTOR_DISCONNECTED")?, request));
        if let Err(error) = &result {
            self.error = error.clone();
            self.pipe = None;
            self.mapping = None;
        } else {
            self.error.clear();
        }
        result
    }
    fn configure(&mut self, enabled: bool, selected: String) {
        self.enabled = enabled;
        self.selected = selected;
        let request = json!({"operation":"configure","enabled":enabled,"selected":self.selected});
        let _ = self.request(&request);
    }
    fn snapshot(&mut self) -> Answer<Value> {
        // connect may reset ack on a new collector generation.
        self.connect()
            .inspect_err(|error| self.error = error.clone())?;
        let mut request = json!({"operation":"snapshot"});
        if let Some(ack) = self.ack {
            request["ack"] = json!(ack);
        }
        self.request(&request)
    }
}
impl Drop for Remote {
    fn drop(&mut self) {
        // Closing the pipe makes the service close its gate and stop capture.
        // No blocking RPC is performed on the UI's destructor path.
        collector_io::signal(&self.stop);
        self.pipe = None;
    }
}

type RecordKey = (i64, String);
#[derive(Default)]
struct Records {
    generation: String,
    baseline: BTreeMap<RecordKey, Value>,
    current: BTreeMap<RecordKey, Value>,
    interrupted: bool,
}
impl Records {
    fn combined(&self) -> BTreeMap<RecordKey, Value> {
        let mut rows = self.baseline.clone();
        for (key, value) in &self.current {
            let merged = if let Some(old) = rows.get(key) {
                crate::ndis_data::merge(value.clone(), old)
            } else {
                value.clone()
            };
            rows.insert(key.clone(), merged);
        }
        rows
    }
    fn update(&mut self, generation: &str, value: &Value, minute: i64) {
        if !self.generation.is_empty() && self.generation != generation {
            self.baseline = self.combined();
            self.current.clear();
            self.interrupted = true;
        }
        self.generation = generation.into();
        for row in value["rows"].as_array().into_iter().flatten() {
            let record = &row["ip_record"];
            if let (Some(at), Some(id)) =
                (record["minute"].as_i64(), record["interface_id"].as_str())
            {
                self.current.insert((at, id.into()), record.clone());
            }
        }
        self.current.retain(|(at, _), _| *at >= minute - 119);
        self.baseline.retain(|(at, _), _| *at >= minute - 119);
    }
    fn render(&self, mut status: Value, minute: i64) -> Value {
        let mut rows = Vec::new();
        let mut bytes = [0u64; 4];
        let mut observed = false;
        let selected = status["interface_id"].as_str().unwrap_or("").to_owned();
        let metrics = [
            "ipv4_up",
            "ipv4_down",
            "ipv6_up",
            "ipv6_down",
            "accepted",
            "rejected",
            "events_lost",
            "buffers_lost",
            "quality_state",
        ];
        for ((at, id), mut record) in self.combined() {
            if at < minute - 119 {
                continue;
            }
            if self.interrupted {
                record["quality"] = json!("incomplete_observation");
            }
            if id == selected {
                observed |= record["accepted"].as_u64().unwrap_or(0) != 0;
                for (i, key) in metrics.iter().take(4).enumerate() {
                    bytes[i] = bytes[i].saturating_add(record[key].as_u64().unwrap_or(0));
                }
            }
            for metric in metrics {
                let count = if metric == "quality_state" {
                    json!(u8::from(record["quality"] == "incomplete_observation"))
                } else {
                    record[metric].clone()
                };
                rows.push(json!({"minute":at,"module":"network_ip","metric":format!("{id}/{metric}"),"value":count,"ip_record":record}));
            }
        }
        status["bytes"] = json!(bytes);
        status["available"] = json!(observed);
        if self.interrupted {
            status["quality"] = json!("incomplete_observation");
            status["rates_incomplete"] = json!(true);
        }
        status["collector"] = json!("service");
        json!({"rows":rows,"status":status})
    }
}
pub(crate) struct Ndis {
    local: ndis_native::Capture,
    remote: Option<Remote>,
    records: Records,
    status: Value,
}
impl Ndis {
    pub fn new() -> Self {
        Self {
            local: ndis_native::Capture::new(),
            remote: Remote::new(Kind::Ndis),
            records: Records::default(),
            status: json!({}),
        }
    }
    pub fn set_window(&mut self, window: Option<Arc<Window>>) {
        if let Some(remote) = &mut self.remote {
            remote.window = window.clone();
        }
        self.local.set_window(window);
    }
    pub fn set_gate(&mut self, callback: ndis_native::GateCallback, context: usize) {
        // Compatibility for old test/host callback users, which cannot mirror a
        // native callback into a separate process. Production supplies Window.
        self.remote = None;
        self.local.set_gate(callback, context);
    }
    pub fn call(&mut self, op: &str, p: &Value) -> crate::models::Answer {
        let Some(remote) = &mut self.remote else {
            return self.local.call(op, p);
        };
        match op {
            "configure" | "stop" => {
                remote.configure(
                    op == "configure" && p["enabled"] == true,
                    p["luid"].as_u64().unwrap_or(0).to_string(),
                );
                Ok(Value::Null)
            }
            "snapshot" => {
                let minute = p["minute"].as_i64().ok_or("Invalid capture minute")?;
                match remote.snapshot() {
                    Ok(value) => {
                        self.records.update(&remote.generation, &value, minute);
                        self.status = value["status"].clone();
                    }
                    Err(error) => {
                        self.records.interrupted = true;
                        self.status["running"] = json!(false);
                        self.status["error"] = json!(error);
                        self.status["rates"] = json!([null, null, null, null]);
                    }
                }
                Ok(self.records.render(self.status.clone(), minute))
            }
            _ => Err("Unknown native capture operation".into()),
        }
    }
}
pub(crate) struct Process {
    local: process_native::Capture,
    remote: Option<Remote>,
}
impl Process {
    pub fn new() -> Self {
        Self::with_window(Arc::new(Window::default()))
    }
    pub(crate) fn with_window(window: Arc<Window>) -> Self {
        let local = process_native::Capture::with_window(window);
        let mut remote = Remote::new(Kind::Process);
        if let Some(remote) = &mut remote {
            remote.window = Some(local.window());
        }
        Self { local, remote }
    }
    pub fn gate_target(&self) -> *const std::ffi::c_void {
        self.local.gate_target()
    }
    pub fn call(&mut self, op: &str, p: &Value) -> crate::models::Answer {
        let Some(remote) = &mut self.remote else {
            return self.local.call(op, p);
        };
        match op {
            "configure" => {
                remote.configure(p["enabled"] == true, String::new());
                Ok(Value::Null)
            }
            "drain" => {
                let mut value = match remote.snapshot() {
                    Ok(value) => value,
                    Err(error) => {
                        return Ok(
                            json!({"rows":[],"status":{"state":"unavailable","source":"windows_etw","collector":"service","error":error,"scope":"current_user_session","reference_validated":false,"interface_binding":false}}),
                        );
                    }
                };
                let batch = value["batch"].as_u64().ok_or("COLLECTOR_INVALID_BATCH")?;
                if remote.ack == Some(batch) {
                    value["rows"] = json!([]);
                }
                remote.ack = Some(batch);
                value["status"]["collector"] = json!("service");
                Ok(value)
            }
            _ => Err("Unknown process capture operation".into()),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample(up: u64) -> Value {
        json!({"rows":[{"ip_record":{"minute":1000,"interface_id":"7","ipv4_up":up,"ipv4_down":0,"ipv6_up":0,"ipv6_down":0,"accepted":1,"rejected":0,"unsupported":0,"events_lost":0,"buffers_lost":0,"quality":"observed_unverified_reference"}}]})
    }
    #[test]
    fn restart_preserves_absolute_counts_without_readding_snapshots() {
        let mut records = Records::default();
        let status = json!({"interface_id":"7"});
        for up in [10, 20, 20] {
            records.update("first", &sample(up), 1000);
        }
        assert_eq!(
            records.render(status.clone(), 1000)["status"]["bytes"][0],
            20
        );
        records.update("second", &sample(5), 1000);
        records.update("second", &sample(8), 1000);
        assert_eq!(
            records.render(status.clone(), 1000)["status"]["bytes"][0],
            28
        );
        records.update("third", &sample(2), 1000);
        let rendered = records.render(status.clone(), 1000);
        assert_eq!(rendered["status"]["bytes"][0], 30);
        assert_eq!(
            rendered["rows"][0]["ip_record"]["quality"],
            "incomplete_observation"
        );
        records.update("third", &json!({"rows":[]}), 1120);
        assert!(
            records.render(status, 1120)["rows"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn native_rpc_identity_ack_reconnect_and_disconnect_cutoff() {
        for kind in [Kind::Ndis, Kind::Process] {
            let identity = crate::collector_security::current_identity().unwrap();
            let stop = collector_io::event().unwrap();
            // SAFETY: current process ID requires no owned handle.
            let pid = unsafe { windows::Win32::System::Threading::GetCurrentProcessId() };
            let address = format!(
                r"\\.\pipe\PulseTrace.Collector.Rpc.Test.{pid}.{}",
                kind.name()
            );
            let server = Pipe::server(&address, &identity.sid, stop.clone(), true).unwrap();
            let (sender, receiver) = std::sync::mpsc::sync_channel(1);
            let worker_stop = stop.clone();
            let worker = std::thread::spawn(move || {
                server.accept().unwrap();
                let request = server.read(MAX_REQUEST, 2000).unwrap();
                assert!(matches!(
                    crate::collector_protocol::parse(&request).unwrap(),
                    crate::collector_protocol::Request::Hello { .. }
                ));
                assert_eq!(
                    crate::collector_security::pipe_identity(server.handle.0).unwrap(),
                    identity
                );
                let mapping = Mapping::create_local(&identity.sid, kind.code()).unwrap();
                crate::collector::session_with_mapping(
                    server,
                    receiver,
                    identity,
                    kind,
                    worker_stop,
                    mapping,
                );
            });
            let pipe = Pipe::client(&address, collector_io::event().unwrap()).unwrap();
            assert!(verify_server(&pipe, pid.wrapping_add(1)).is_err());
            verify_server(&pipe, pid).unwrap();
            let hello=exchange(&pipe,&json!({"operation":"hello","version":1,"kind":kind.name(),"client":"0123456789abcdef0123456789abcdef"})).unwrap();
            let name = hello["mapping"].as_str().unwrap();
            let mapping = Mapping::open_local(name, kind.code()).unwrap();
            let gate = Arc::new(Window::default());
            let mirror: Arc<dyn Mirror> = mapping.clone();
            gate.attach(&mirror);
            gate.store(0, ndis_native::clock());
            gate.store(1, if kind == Kind::Process { 1 } else { 0 });
            exchange(&pipe, &json!({"operation":"configure","enabled":false})).unwrap();
            let first = exchange(&pipe, &json!({"operation":"snapshot"})).unwrap();
            if kind == Kind::Process {
                let replay = exchange(&pipe, &json!({"operation":"snapshot"})).unwrap();
                assert_eq!(first["batch"], replay["batch"]);
                let next =
                    exchange(&pipe, &json!({"operation":"snapshot","ack":first["batch"]})).unwrap();
                assert_eq!(
                    next["batch"].as_u64().unwrap(),
                    first["batch"].as_u64().unwrap() + 1
                );
                assert_eq!(next["status"]["scope"], "current_user_session");
            }
            drop(pipe);
            let deadline = Instant::now() + Duration::from_secs(3);
            while mapping.load(1) == if kind == Kind::Process { 1 } else { 0 } {
                assert!(
                    Instant::now() < deadline,
                    "disconnect must close the mapped capture gate"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            // Production hands off another authenticated instance of the same
            // service pipe. A distinct test name lets an ordinary user exercise
            // worker reconnection without granting server-instance rights.
            let second = format!("{address}.reconnect");
            let server = Pipe::server(
                &second,
                &crate::collector_security::current_identity().unwrap().sid,
                stop.clone(),
                true,
            )
            .unwrap();
            let pipe = Pipe::client(&second, collector_io::event().unwrap()).unwrap();
            server.accept().unwrap();
            sender
                .try_send(server)
                .unwrap_or_else(|_| panic!("reconnection handoff"));
            let resumed: Value =
                serde_json::from_slice(&pipe.read(MAX_RESPONSE, 2000).unwrap()).unwrap();
            assert_eq!(resumed["data"]["mapping"], name);
            gate.attach(&mirror);
            assert_eq!(mapping.load(1), if kind == Kind::Process { 1 } else { 0 });
            exchange(&pipe, &json!({"operation":"close"})).unwrap();
            collector_io::signal(&stop);
            worker.join().unwrap();
        }
    }
}
