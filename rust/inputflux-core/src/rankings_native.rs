//! Native traffic worker. Sources remain independent, and a configuration epoch
//! invalidates every in-flight sample before it can reach aggregate persistence.
use crate::{
    capture_gate::Window,
    cloud_crypto::{protect, protect_named, wipe},
    collector_client::Process,
    models::Answer,
    native_files::atomic_write,
    ndis_native::clock,
    rankings::{Accumulator, Tracker},
    settings,
};
use serde_json::{Value, json};
use std::{
    ffi::c_void,
    fs::{self, File},
    io::Read,
    mem::size_of,
    path::{Path, PathBuf},
    ptr,
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock},
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows::{
    Win32::{Networking::WinHttp::*, System::SystemInformation::GetTickCount64},
    core::{PCWSTR, w},
};
type ResultOf<T> = Result<T, String>;
struct Internet(*mut c_void);
impl Drop for Internet {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: each wrapper exclusively owns one synchronous WinHTTP handle.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn milliseconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |v| v.as_millis() as i64)
}
fn tick() -> u64 {
    // SAFETY: monotonic system clock has no prerequisites.
    unsafe { GetTickCount64() }
}
fn checked(ok: bool) -> ResultOf<()> {
    if ok {
        Ok(())
    } else {
        Err("controller_transport".into())
    }
}
fn option(handle: &Internet, key: u32, value: u32) -> ResultOf<()> {
    // SAFETY: the owned handle and exact DWORD bytes live throughout this call.
    checked(
        unsafe { WinHttpSetOption(Some(handle.0.cast_const()), key, Some(&value.to_ne_bytes())) }
            .is_ok(),
    )
}
fn depth(value: &Value, level: usize) -> ResultOf<()> {
    if level > 24 {
        return Err("controller_document".into());
    }
    match value {
        Value::Array(rows) => {
            for row in rows {
                depth(row, level + 1)?;
            }
        }
        Value::Object(rows) => {
            for row in rows.values() {
                depth(row, level + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}
fn read_connections(origin: &str, secret: &str) -> Answer {
    let endpoint = settings::endpoint(origin)?;
    // SAFETY: no proxy/PAC or implicit authentication is used for a loopback origin.
    let session = Internet(unsafe {
        WinHttpOpen(
            w!("PulseTrace/TrafficRankings"),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    });
    checked(!session.0.is_null())?;
    // SAFETY: owned session and fixed millisecond timeout values.
    checked(unsafe { WinHttpSetTimeouts(session.0, 1500, 1500, 1500, 1500) }.is_ok())?;
    let host = wide(endpoint["host"].as_str().ok_or("controller_transport")?);
    // SAFETY: terminated validated loopback host, with its explicit bounded port.
    let connection = Internet(unsafe {
        WinHttpConnect(
            session.0,
            PCWSTR(host.as_ptr()),
            endpoint["port"].as_u64().ok_or("controller_transport")? as u16,
            0,
        )
    });
    checked(!connection.0.is_null())?;
    // SAFETY: fixed verb/path and synchronous request; parent handles outlive it.
    let request = Internet(unsafe {
        WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            w!("/connections"),
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            if endpoint["tls"] == true {
                WINHTTP_FLAG_SECURE
            } else {
                WINHTTP_OPEN_REQUEST_FLAGS(0)
            },
        )
    });
    checked(!request.0.is_null())?;
    option(
        &request,
        WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    )?;
    option(
        &request,
        WINHTTP_OPTION_DISABLE_FEATURE,
        WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION,
    )?;
    let header: Vec<_> = if secret.is_empty() {
        Vec::new()
    } else {
        format!("Authorization: Bearer {secret}\r\n")
            .encode_utf16()
            .collect()
    };
    checked(
        // SAFETY: bounded length-delimited header is borrowed synchronously, no body.
        unsafe {
            WinHttpSendRequest(
                request.0,
                if header.is_empty() {
                    None
                } else {
                    Some(&header)
                },
                None,
                0,
                0,
                0,
            )
        }
        .is_ok(),
    )?;
    // SAFETY: synchronous request, no reserved data.
    checked(unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) }.is_ok())?;
    let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
    checked(
        // SAFETY: numeric status writes one initialized DWORD output.
        unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut status as *mut u32).cast()),
                &mut size,
                ptr::null_mut(),
            )
        }
        .is_ok(),
    )?;
    if matches!(status, 401 | 403) {
        return Err("controller_auth".into());
    }
    if status != 200 {
        return Err("controller_http".into());
    }
    let mut body = Vec::new();
    let mut chunk = [0u8; 16384];
    let deadline = tick().saturating_add(4000);
    loop {
        if tick() > deadline {
            return Err("controller_timeout".into());
        }
        let mut count = 0;
        checked(
            // SAFETY: owned request writes only into the supplied initialized buffer.
            unsafe {
                WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut count,
                )
            }
            .is_ok(),
        )?;
        let count = count as usize;
        if count > chunk.len() || body.len() + count > 8 * 1024 * 1024 {
            return Err("controller_capacity".into());
        }
        body.extend_from_slice(&chunk[..count]);
        if count == 0 {
            break;
        }
    }
    let encoded = body.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&body);
    let document: Value = serde_json::from_slice(encoded).map_err(|_| "controller_document")?;
    depth(&document, 0)?;
    Ok(document)
}
fn decrypt(path: &Path) -> ResultOf<String> {
    if fs::metadata(path).ok().is_some_and(|m| m.len() > 16384) {
        return Err("credential_unavailable".into());
    }
    let Ok(file) = File::open(path) else {
        return Ok(String::new());
    };
    let mut bytes = Vec::new();
    file.take(16385)
        .read_to_end(&mut bytes)
        .map_err(|_| "credential_unavailable")?;
    if bytes.len() > 16384 {
        return Err("credential_unavailable".into());
    }
    let plain = protect(&bytes, false).map_err(|_| "credential_unavailable")?;
    String::from_utf8(plain).map_err(|_| "credential_unavailable".into())
}
fn append(bins: &mut Accumulator, rows: &Value) -> ResultOf<()> {
    for row in rows.as_array().ok_or("Invalid traffic rows")? {
        bins.call("add",&json!({"minute":row["minute"],"source":row["source"],"kind":row["kind"],"identity":{"key":row["key"],"name":row["name"],"path":row["path"],"attribution":row["attribution"]},"family":row["family"],"upload":row["upload"],"download":row["download"],"quality":row["quality"]}))?;
    }
    Ok(())
}
struct State {
    quit: bool,
    active: bool,
    native: bool,
    mihomo: bool,
    domains: bool,
    generation: u32,
    applied: u32,
    controller: String,
    secret: String,
    bins: Accumulator,
    state: Value,
    speed: Value,
}
impl Default for State {
    fn default() -> Self {
        Self {
            quit: false,
            active: false,
            native: false,
            mihomo: false,
            domains: false,
            generation: 0,
            applied: u32::MAX,
            controller: String::new(),
            secret: String::new(),
            bins: Accumulator::default(),
            state: json!({}),
            speed: json!([]),
        }
    }
}
struct Shared {
    data: OnceLock<PathBuf>,
    state: Mutex<State>,
    wake: Condvar,
    gate: Arc<Window>,
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn configure(&self, p: &Value) {
        let config = &p["config"];
        let active = p["monitoring"] == true;
        let (native, mihomo, domains) = (
            config["ranking_windows_enabled"] == true,
            config["ranking_mihomo_enabled"] == true,
            config["ranking_domains_enabled"] == true,
        );
        let controller = config["mihomo_controller"].as_str().unwrap_or("");
        let mut state = self.lock();
        if state.active == active
            && state.native == native
            && state.mihomo == mihomo
            && state.domains == domains
            && state.controller == controller
        {
            return;
        }
        state.active = active;
        state.native = native;
        state.mihomo = mihomo;
        state.domains = domains;
        state.controller = controller.into();
        if active && native && self.gate.load(1) != 1 {
            self.gate.store(0, clock());
        }
        self.gate.store(1, i64::from(active && native));
        state.generation = state.generation.wrapping_add(1);
        state.speed = json!([]);
        self.wake.notify_all();
    }
}
fn run(shared: Arc<Shared>) {
    let mut capture = Process::with_window(shared.gate.clone());
    let mut tracker = Tracker::default();
    let mut seen = u32::MAX;
    let mut prior = milliseconds();
    let mut state = shared.lock();
    while !state.quit {
        let revision = state.generation;
        let running = state.active;
        let win = running && state.native;
        let mi = running && state.mihomo && !state.controller.is_empty();
        let selected = state.mihomo;
        let domains = state.domains;
        let origin = state.controller.clone();
        let secret = state.secret.clone();
        let changed = revision != seen;
        seen = revision;
        drop(state);
        let mut batch = Accumulator::default();
        let mut ws = Value::Null;
        let collected = (|| -> Answer {
            if changed {
                capture.call("configure", &json!({"enabled":false}))?;
                let value = capture.call("drain", &Value::Null)?;
                append(&mut batch, &value["rows"])?;
                tracker.call("reset", &Value::Null)?;
            }
            capture.call("configure", &json!({"enabled":win}))?;
            let value = capture.call("drain", &Value::Null)?;
            ws = value["status"].clone();
            append(&mut batch, &value["rows"])?;
            if mi {
                let document = read_connections(&origin, &secret)?;
                let value = tracker.call(
                    "consume",
                    &json!({"document":document,"time_ms":milliseconds(),"domains":domains}),
                )?;
                append(&mut batch, &value["rows"])?;
                Ok(value["status"].clone())
            } else {
                Ok(
                    json!({"state":if !running{"paused"}else if selected{"not_configured"}else{"disabled"}}),
                )
            }
        })();
        let ms = match collected {
            Ok(value) => value,
            Err(error) => {
                let _ = tracker.call("interrupt", &Value::Null);
                json!({"state":if error.starts_with("controller_"){error.as_str()}else{"controller_document"}})
            }
        };
        let now = milliseconds();
        state = shared.lock();
        if revision == state.generation {
            let mut speed = Vec::new();
            let seconds = ((now - prior) as f64 / 1000.0).max(0.001);
            if let Ok(rows) = batch.call("rows", &Value::Null) {
                let _ = append(&mut state.bins, &rows);
                for mut row in rows.as_array().cloned().unwrap_or_default() {
                    row["up_bps"] = json!(row["upload"].as_f64().unwrap_or(0.0) / seconds);
                    row["down_bps"] = json!(row["download"].as_f64().unwrap_or(0.0) / seconds);
                    row["sample_ms"] = json!(now);
                    speed.push(row);
                }
            }
            state.speed = json!(speed);
            state.state["windows_etw"] = ws;
            state.state["mihomo"] = ms;
            state.state["sample_ms"] = json!(now);
            state.applied = revision;
            shared.wake.notify_all();
        }
        prior = now;
        if !win && !mi {
            state = shared
                .wake
                .wait_while(state, |s| !s.quit && s.generation == seen)
                .unwrap_or_else(|e| e.into_inner());
        } else {
            state = shared
                .wake
                .wait_timeout_while(state, Duration::from_secs(2), |s| {
                    !s.quit && s.generation == seen
                })
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
    drop(state);
    let _ = capture.call("configure", &json!({"enabled":false}));
    if let Ok(value) = capture.call("drain", &Value::Null) {
        let _ = append(&mut shared.lock().bins, &value["rows"]);
    }
}
pub(crate) struct Capture {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}
impl Capture {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Shared {
                data: OnceLock::new(),
                state: Mutex::new(State::default()),
                wake: Condvar::new(),
                gate: Arc::new(Window::default()),
            }),
            worker: Mutex::new(None),
        }
    }
    fn stop(&self) {
        let mut state = self.shared.lock();
        state.quit = true;
        self.shared.wake.notify_all();
        drop(state);
        if let Some(worker) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = worker.join();
        }
    }
    fn set_secret(&self, secret: &str) -> ResultOf<()> {
        if secret.len() > 1024 || secret.bytes().any(|c| c < 32 || c == 127) {
            return Err("Invalid controller secret".into());
        }
        let file = self
            .shared
            .data
            .get()
            .ok_or("credential_write")?
            .join("mihomo.secret");
        if secret.is_empty() {
            match fs::remove_file(&file) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err("credential_write".into()),
            }
        } else {
            let protected = protect_named(secret.as_bytes(), true, "PulseTrace Mihomo controller")
                .map_err(|_| "credential_write")?;
            atomic_write(
                &file,
                &protected,
                "credential_write",
                "credential_write",
                "credential_write",
            )
            .map_err(|_| "credential_write")?;
        }
        let mut state = self.shared.lock();
        let old = std::mem::replace(&mut state.secret, secret.into());
        wipe(&mut old.into_bytes());
        state.generation = state.generation.wrapping_add(1);
        self.shared.wake.notify_all();
        Ok(())
    }
    pub fn call(&self, op: &str, p: &Value) -> Answer {
        if op == "initialize" {
            let data = PathBuf::from(p["path"].as_str().ok_or("Invalid traffic directory")?);
            let secret = decrypt(&data.join("mihomo.secret"));
            self.shared
                .data
                .set(data)
                .map_err(|_| "Traffic worker already initialized")?;
            match secret {
                Ok(secret) => self.shared.lock().secret = secret,
                Err(_) => {
                    self.shared.lock().state["credential_error"] = json!("credential_unavailable")
                }
            }
            let shared = self.shared.clone();
            *self.worker.lock().unwrap_or_else(|e| e.into_inner()) = Some(
                thread::Builder::new()
                    .name("pulsetrace-traffic".into())
                    .spawn(move || run(shared))
                    .map_err(|_| "Traffic worker unavailable")?,
            );
            return Ok(Value::Null);
        }
        if op == "stop" {
            self.stop();
            return Ok(Value::Null);
        }
        if self.shared.data.get().is_none() {
            return Err("Traffic worker is not initialized".into());
        }
        match op {
            "configure" => {
                self.shared.configure(p);
                Ok(Value::Null)
            }
            "quiesce" => {
                self.shared.configure(p);
                let state = self
                    .shared
                    .wake
                    .wait_timeout_while(self.shared.lock(), Duration::from_secs(5), |s| {
                        !s.quit && s.applied != s.generation
                    })
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
                Ok(json!(state.quit || state.applied == state.generation))
            }
            "set_secret" => {
                self.set_secret(p["secret"].as_str().ok_or("Invalid controller secret")?)?;
                Ok(Value::Null)
            }
            "status" => {
                let state = self.shared.lock();
                let mut value = state.state.clone();
                value["monitoring"] = json!(state.active);
                value["domains_enabled"] = json!(state.domains);
                value["has_secret"] = json!(!state.secret.is_empty());
                value["reference_validated"] = json!(false);
                value["sources_additive"] = json!(false);
                value["capacity_events"] = json!(state.bins.capacity());
                Ok(value)
            }
            "rows" => self.shared.lock().bins.call("rows", &Value::Null),
            "rates" => {
                let state = self.shared.lock();
                Ok(
                    if state.active
                        && milliseconds() - state.state["sample_ms"].as_i64().unwrap_or(0) < 6000
                    {
                        state.speed.clone()
                    } else {
                        json!([])
                    },
                )
            }
            "persisted_before" => self.shared.lock().bins.call("discard_before", p),
            "clear" => {
                let mut state = self.shared.lock();
                state.bins.call(
                    if p["domains_only"] == true {
                        "clear_domains"
                    } else {
                        "clear"
                    },
                    &Value::Null,
                )?;
                state.speed = json!([]);
                state.generation = state.generation.wrapping_add(1);
                self.shared.wake.notify_all();
                Ok(Value::Null)
            }
            _ => Err("Unknown traffic worker operation".into()),
        }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_paused_service_configuration_and_quiesce() {
        fn require_sync<T: Send + Sync>() {}
        require_sync::<Capture>();
        let capture = Arc::new(Capture::new());
        let root = std::env::temp_dir().join(format!(
            "PulseTrace-traffic-{}",
            crate::cloud_crypto::identity().unwrap()
        ));
        capture
            .call("initialize", &json!({"path":root.to_string_lossy()}))
            .unwrap();
        let callers: Vec<_> = (0..4)
            .map(|role| {
                let capture = capture.clone();
                std::thread::spawn(move || {
                    for _ in 0..50 {
                        if role == 0 {
                            capture
                                .call("configure", &json!({"config":{},"monitoring":false}))
                                .unwrap();
                            capture
                                .call("clear", &json!({"domains_only":true}))
                                .unwrap();
                        } else {
                            assert_eq!(
                                capture.call("status", &Value::Null).unwrap()["monitoring"],
                                false
                            );
                            assert!(
                                capture
                                    .call("rows", &Value::Null)
                                    .unwrap()
                                    .as_array()
                                    .unwrap()
                                    .is_empty()
                            );
                            assert!(
                                capture
                                    .call("rates", &Value::Null)
                                    .unwrap()
                                    .as_array()
                                    .unwrap()
                                    .is_empty()
                            );
                        }
                    }
                })
            })
            .collect();
        for caller in callers {
            caller.join().unwrap();
        }
        assert_eq!(
            capture
                .call("quiesce", &json!({"config":{},"monitoring":false}))
                .unwrap(),
            true
        );
        capture.call("stop", &Value::Null).unwrap();
        capture.call("stop", &Value::Null).unwrap();
        assert!(
            !root.exists(),
            "paused service must not create credential or statistics files"
        );
    }
}
