use crate::{
    cloud_archive::{
        self as archive, credentials, discard, json_read, json_write, now, token, write,
    },
    cloud_crypto::{crypt, identity, protect, sha256, wipe},
    models::Answer,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
    ptr,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
pub type Reply = unsafe extern "C" fn(bool, u32, *const u8, usize, *mut c_void);
pub type Callback =
    unsafe extern "C" fn(*const u8, usize, *const u8, usize, *mut c_void, Reply, *mut c_void);
#[derive(Clone, Copy)]
pub struct Foreign {
    pub context: usize,
    pub callback: Callback,
}
unsafe extern "C" fn receive(
    ok: bool,
    status: u32,
    bytes: *const u8,
    len: usize,
    context: *mut c_void,
) {
    // SAFETY: foreign callback returns exactly once synchronously to a live
    // Result slot. It lends len readable bytes only for this callback.
    let out = unsafe { &mut *context.cast::<Result<(u32, Vec<u8>), String>>() };
    let bytes = if len == 0 {
        &[]
    } else {
        // SAFETY: nonempty foreign reply has len readable bytes.
        unsafe { std::slice::from_raw_parts(bytes, len) }
    };
    *out = if ok {
        Ok((status, bytes.to_vec()))
    } else {
        Err(String::from_utf8_lossy(bytes).into_owned())
    };
}
impl Foreign {
    pub(crate) fn call(self, p: Value, data: &[u8]) -> Result<(u32, Vec<u8>), String> {
        let request = p.to_string();
        let mut out: Result<(u32, Vec<u8>), String> = Err("CLOUD_OPERATION_FAILED".into());
        // SAFETY: the owner retains context until stop has joined the worker. The
        // noexcept adapter consumes borrowed spans and invokes receive synchronously.
        unsafe {
            (self.callback)(
                request.as_ptr(),
                request.len(),
                data.as_ptr(),
                data.len(),
                self.context as *mut c_void,
                receive,
                (&mut out as *mut Result<(u32, Vec<u8>), String>).cast(),
            )
        };
        out
    }
}
fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str, String> {
    v[k].as_str().ok_or_else(|| format!("Invalid {k}"))
}
fn saved(root: &Path, v: &Value) -> Result<(), String> {
    write(
        root,
        &protect(&serde_json::to_vec(v).map_err(|e| e.to_string())?, true)?,
        true,
    )
}
#[repr(C)]
struct Url {
    size: u32,
    scheme: *mut u16,
    scheme_len: u32,
    scheme_id: i32,
    host: *mut u16,
    host_len: u32,
    port: u16,
    user: *mut u16,
    user_len: u32,
    password: *mut u16,
    password_len: u32,
    path: *mut u16,
    path_len: u32,
    extra: *mut u16,
    extra_len: u32,
}
#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpCrackUrl(url: *const u16, len: u32, flags: u32, out: *mut Url) -> i32;
}
fn validate(cfg: &Value) -> Result<(), String> {
    let s = text(cfg, "server")?;
    let d = text(cfg, "directory")?;
    let wide: Vec<u16> = s.encode_utf16().chain(Some(0)).collect();
    let mut url = Url {
        size: std::mem::size_of::<Url>() as u32,
        scheme: ptr::null_mut(),
        scheme_len: 0,
        scheme_id: 0,
        host: ptr::null_mut(),
        host_len: u32::MAX,
        port: 0,
        user: ptr::null_mut(),
        user_len: u32::MAX,
        password: ptr::null_mut(),
        password_len: u32::MAX,
        path: ptr::null_mut(),
        path_len: u32::MAX,
        extra: ptr::null_mut(),
        extra_len: u32::MAX,
    };
    if s.len() > 2048
        || !s.ends_with('/')
        || s.contains('\\')
        || s.bytes().any(|c| c < 32 || c == 127)
        || {
            // SAFETY: exact URL_COMPONENTS layout; Windows only borrows the live URL.
            (unsafe { WinHttpCrackUrl(wide.as_ptr(), (wide.len() - 1) as u32, 0, &mut url) }) == 0
        }
        || url.scheme_id != 2
        || url.extra_len != 0
        || url.user_len != 0
        || url.password_len != 0
        || url.host_len == 0
    {
        return Err("CLOUD_HTTPS_REQUIRED".into());
    }
    if d.is_empty()
        || d.len() > 512
        || d.starts_with('/')
        || d.ends_with('/')
        || d.contains(['\\', ':', '%'])
        || d.bytes().any(|c| c < 32 || c == 127)
    {
        return Err("CLOUD_DIRECTORY_INVALID".into());
    }
    let parts: Vec<_> = d.split('/').collect();
    if parts.len() > 8
        || parts
            .iter()
            .any(|p| p.is_empty() || *p == "." || *p == "..")
    {
        return Err("CLOUD_DIRECTORY_INVALID".into());
    }
    if !cfg["enabled"].is_boolean()
        || !cfg["automatic"].is_boolean()
        || !cfg["interval_minutes"]
            .as_i64()
            .is_some_and(|v| (60..=43200).contains(&v))
    {
        return Err("CLOUD_INTERVAL_INVALID".into());
    }
    Ok(())
}
fn directory(cfg: &Value) -> Result<String, String> {
    let mut result = text(cfg, "server")?.to_owned();
    for c in text(cfg, "directory")?.bytes() {
        if c.is_ascii_alphanumeric() || b"/-_.".contains(&c) {
            result.push(c as char)
        } else {
            result.push_str(&format!("%{c:02X}"))
        }
    }
    result.push('/');
    Ok(result)
}
fn backup_name(s: &str) -> bool {
    let Some(s) = s
        .strip_prefix("PulseTrace-")
        .and_then(|s| s.strip_suffix(".ptb"))
    else {
        return false;
    };
    if s.len() < 13 + 1 + 32 + 2 + 1
        || !s.is_char_boundary(13)
        || !s.is_char_boundary(14)
        || !s.is_char_boundary(46)
        || !s.is_char_boundary(48)
    {
        return false;
    }
    s.as_bytes()[13] == b'-'
        && s[..13].bytes().all(|b| b.is_ascii_digit())
        && token(&s[14..46])
        && s[46..].starts_with("-v")
        && (1..=40).contains(&s[48..].len())
        && s[48..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}
fn http(status: u32, accepted: &[u32]) -> Result<(), String> {
    if accepted.contains(&status) {
        return Ok(());
    }
    Err(match status {
        401 | 403 => "CLOUD_AUTH_FAILED",
        429 => "CLOUD_RATE_LIMITED",
        507 => "CLOUD_STORAGE_FULL",
        300..=399 => "CLOUD_REDIRECT_REFUSED",
        _ => "CLOUD_HTTP_FAILED",
    }
    .into())
}
struct State {
    config: Value,
    view: Value,
    stopping: bool,
    busy: bool,
    job: Option<(String, Value)>,
    last_attempt: i64,
    last_manual: i64,
    prepared: Value,
    quota: Value,
}
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    cancel: AtomicBool,
    root: PathBuf,
    version: String,
    foreign: Foreign,
    native_transport: bool,
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn set_cancel(&self, value: bool) {
        self.cancel.store(value, Ordering::SeqCst);
        let _ = self
            .foreign
            .call(json!({"operation":"cancel","value":value}), &[]);
    }
    fn cancelled(&self) -> Result<(), String> {
        if self.cancel.load(Ordering::SeqCst) {
            Err("CLOUD_CANCELLED".into())
        } else {
            Ok(())
        }
    }
    fn record(&self, operation: &str, name: &str, result: &str) {
        let mut s = self.lock();
        let work = (|| -> Result<(), String> {
            if !s.view["history"].is_array() {
                s.view["history"] = json!([])
            }
            let history = s.view["history"]
                .as_array_mut()
                .ok_or("CLOUD_HISTORY_INVALID")?;
            history
                .push(json!({"operation":operation,"name":name,"result":result,"time_ms":now()}));
            while history.len() > 100 {
                history.remove(0);
            }
            json_write(&self.root.join("history.json"), &s.view["history"])?;
            Ok(())
        })();
        if work.is_err() {
            s.view["error"] = json!("CLOUD_HISTORY_WRITE_FAILED");
        }
    }
    fn request(
        &self,
        c: &Value,
        method: &str,
        url: &str,
        body: &[u8],
        create: bool,
        depth: u32,
    ) -> Result<(u32, Vec<u8>), String> {
        self.cancelled()?;
        {
            let mut s = self.lock();
            if s.quota.is_null() {
                s.quota = if self.root.join("quota.json").exists() {
                    json_read(&self.root.join("quota.json"))?
                } else {
                    json!({"window_ms":now(),"requests":0})
                }
            }
            let window = s.quota["window_ms"].as_i64().ok_or("CLOUD_RATE_LIMITED")?;
            if now() - window >= 1800000 {
                s.quota = json!({"window_ms":now(),"requests":0});
            }
            let count = s.quota["requests"].as_i64().ok_or("CLOUD_RATE_LIMITED")?;
            if !(0..=498).contains(&count) {
                return Err("CLOUD_RATE_LIMITED".into());
            }
            s.quota["requests"] = json!(count + 2);
            json_write(&self.root.join("quota.json"), &s.quota)?;
        }
        let params = json!({"operation":"transport","method":method,"url":url,"account":c["account"].as_str().unwrap_or(""),"password":c["app_password"].as_str().unwrap_or(""),"create_only":create,"depth":depth});
        let result = if self.native_transport {
            crate::cloud_http::request(&params, body, || !self.cancel.load(Ordering::SeqCst))
        } else {
            self.foreign.call(params, body)
        }?;
        self.cancelled()?;
        Ok(result)
    }
    fn perform(&self, operation: &str, p: &Value, cfg: &Value) -> Result<(), String> {
        if cfg["enabled"] != true {
            return Err("CLOUD_DISABLED".into());
        }
        let c = credentials(&self.root.join("credentials.bin"))?;
        if c["server"] != cfg["server"]
            || c["account"].as_str().unwrap_or("").is_empty()
            || c["app_password"].as_str().unwrap_or("").is_empty()
            || c["encryption_password"].as_str().unwrap_or("").len() < 12
        {
            return Err("CLOUD_CREDENTIALS_REQUIRED".into());
        }
        let remote = directory(cfg)?;
        match operation {
            "cloud_test" => http(
                self.request(&c, "PROPFIND", text(cfg, "server")?, &[], false, 0)?
                    .0,
                &[207],
            ),
            "cloud_list" => {
                let (status, bytes) = self.request(&c, "PROPFIND", &remote, &[], false, 1)?;
                http(status, &[207])?;
                let xml = String::from_utf8_lossy(&bytes);
                let mut names = BTreeSet::new();
                // DAV href text is intentionally treated as text, matching the
                // previous listing parser. Only canonical backup names survive.
                for chunk in xml.split('<').skip(1) {
                    let Some((tag, body)) = chunk.split_once('>') else {
                        continue;
                    };
                    let tag = tag.trim_end_matches(char::is_whitespace);
                    let local = tag.rsplit(':').next().unwrap_or(tag);
                    if local != "href" {
                        continue;
                    }
                    let name = body.trim().rsplit('/').next().unwrap_or("");
                    if backup_name(name) {
                        names.insert(name.to_owned());
                        if names.len() > 200 {
                            names.pop_first();
                        }
                    }
                }
                self.lock().view["files"] = json!(names.into_iter().rev().collect::<Vec<_>>());
                Ok(())
            }
            "cloud_backup" => {
                let (_, bytes) = self.foreign.call(json!({"operation":"capture"}), &[])?;
                let snapshot =
                    PathBuf::from(String::from_utf8(bytes).map_err(|_| "CLOUD_INVALID_TEXT")?);
                struct Cleanup {
                    snapshot: PathBuf,
                    root: PathBuf,
                }
                impl Drop for Cleanup {
                    fn drop(&mut self) {
                        if let (Ok(p), Ok(root)) = (
                            fs::canonicalize(&self.snapshot),
                            fs::canonicalize(&self.root),
                        ) {
                            let name = p.file_name().unwrap_or_default().to_string_lossy();
                            let valid = name.strip_prefix("snapshot-").is_some_and(|s| {
                                let Some((a, b)) = s.split_once('-') else {
                                    return false;
                                };
                                !a.is_empty()
                                    && !b.is_empty()
                                    && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit())
                            });
                            if valid && p.parent() == Some(root.join("snapshots").as_path()) {
                                let _ = fs::remove_dir_all(p);
                            }
                        }
                    }
                }
                let _cleanup = Cleanup {
                    snapshot: snapshot.clone(),
                    root: self.root.clone(),
                };
                self.cancelled()?;
                let mut plain = archive::pack(&snapshot, &self.version)?;
                let encrypted = crypt(&plain, text(&c, "encryption_password")?, true);
                wipe(&mut plain);
                drop(plain);
                let encrypted = encrypted?;
                let name = format!("PulseTrace-{}-{}-v{}.ptb", now(), identity()?, self.version);
                write(&self.root.join("archives").join(&name), &encrypted, false)?;
                let expected = sha256(&encrypted)?;
                let base = text(cfg, "server")?;
                let encoded = &remote[base.len()..];
                for (at, ch) in encoded.char_indices() {
                    if ch == '/' {
                        http(
                            self.request(
                                &c,
                                "MKCOL",
                                &format!("{base}{}", &encoded[..at + 1]),
                                &[],
                                false,
                                0,
                            )?
                            .0,
                            &[201, 405],
                        )?;
                    }
                }
                http(
                    self.request(&c, "PUT", &format!("{remote}{name}"), &encrypted, true, 0)?
                        .0,
                    &[201, 204],
                )?;
                drop(encrypted);
                let (status, verified) =
                    self.request(&c, "GET", &format!("{remote}{name}"), &[], false, 0)?;
                http(status, &[200])?;
                if sha256(&verified)? != expected {
                    return Err("CLOUD_UPLOAD_VERIFICATION_FAILED".into());
                }
                self.record(operation, &name, "verified");
                let mut s = self.lock();
                s.view["last_backup_ms"] = json!(now());
                s.view["last_backup_name"] = json!(name);
                Ok(())
            }
            "cloud_prepare_restore" => {
                let name = text(p, "name")?;
                if !backup_name(name) {
                    return Err("CLOUD_BACKUP_NAME_INVALID".into());
                }
                let (status, bytes) =
                    self.request(&c, "GET", &format!("{remote}{name}"), &[], false, 0)?;
                http(status, &[200])?;
                let mut plain = crypt(&bytes, text(&c, "encryption_password")?, false)?;
                let t = identity()?;
                let manifest = archive::unpack(&plain, &self.root.join(format!("restore-{t}")));
                wipe(&mut plain);
                let manifest = match manifest {
                    Ok(v) => v,
                    Err(e) => {
                        discard(&self.root, &json!({"token":t}));
                        return Err(e);
                    }
                };
                let mut s = self.lock();
                discard(&self.root, &s.prepared);
                s.prepared = json!({"token":t,"manifest":manifest,"name":name});
                s.view["restore_token"] = json!(t);
                s.view["restore_version"] = manifest["version"].clone();
                s.view["restore_created_ms"] = manifest["created_ms"].clone();
                s.view["phase"] = json!("restore_ready");
                Ok(())
            }
            "cloud_confirm_restore" => {
                let intent = {
                    let s = self.lock();
                    if s.prepared.as_object().is_none_or(|o| o.is_empty())
                        || p["token"] != s.prepared["token"]
                        || p["confirmation"] != "RESTORE"
                    {
                        return Err("CLOUD_RESTORE_CONFIRM_REQUIRED".into());
                    }
                    s.prepared.clone()
                };
                saved(&self.root.join("pending.bin"), &intent)?;
                self.record(
                    operation,
                    intent["name"].as_str().unwrap_or(""),
                    "restart_required",
                );
                let mut s = self.lock();
                s.view["phase"] = json!("restart_required");
                s.view
                    .as_object_mut()
                    .ok_or("CLOUD_OPERATION_FAILED")?
                    .remove("restore_token");
                s.prepared = Value::Null;
                Ok(())
            }
            _ => Err("CLOUD_UNKNOWN_OPERATION".into()),
        }
    }
    fn run(self: Arc<Self>) {
        loop {
            let (operation, p, cfg) = {
                let s = self.lock();
                let (mut s, _) = self
                    .wake
                    .wait_timeout_while(s, Duration::from_secs(30), |s| {
                        !s.stopping && s.job.is_none()
                    })
                    .unwrap_or_else(|e| e.into_inner());
                if s.stopping {
                    return;
                }
                let pending = self.root.join("pending.bin").try_exists();
                if s.job.is_none()
                    && s.prepared.as_object().is_none_or(|v| v.is_empty())
                    && s.config["enabled"] == true
                    && s.config["automatic"] == true
                    && pending.is_ok_and(|v| !v)
                    && now() - s.last_attempt
                        >= s.config["interval_minutes"].as_i64().unwrap_or(1440) * 60000
                {
                    s.job = Some(("cloud_backup".into(), json!({})));
                }
                let Some((operation, p)) = s.job.take() else {
                    continue;
                };
                let cfg = s.config.clone();
                s.busy = true;
                self.set_cancel(false);
                if operation == "cloud_backup" {
                    s.last_attempt = now();
                }
                s.view["phase"] = json!("working");
                s.view["operation"] = json!(operation);
                s.view["error"] = json!("");
                (operation, p, cfg)
            };
            let result = (|| {
                if operation == "cloud_backup" {
                    json_write(
                        &self.root.join("last-attempt.json"),
                        &json!({"time_ms":now()}),
                    )?
                }
                self.perform(&operation, &p, &cfg)
            })();
            match result {
                Ok(()) => {
                    let mut s = self.lock();
                    if s.view["phase"] == "working" {
                        s.view["phase"] = json!("success");
                    }
                }
                Err(e) => {
                    let code = if e.starts_with("CLOUD_") {
                        e
                    } else {
                        "CLOUD_OPERATION_FAILED".into()
                    };
                    self.record(&operation, "", &code);
                    let mut s = self.lock();
                    s.view["phase"] = json!(if self.cancel.load(Ordering::SeqCst) {
                        "cancelled"
                    } else {
                        "error"
                    });
                    s.view["error"] = json!(code);
                }
            }
            self.lock().busy = false;
            self.wake.notify_all();
        }
    }
}
pub struct Service {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}
impl Service {
    pub fn new(
        data: PathBuf,
        version: String,
        foreign: Foreign,
        start: bool,
        native_transport: bool,
    ) -> Self {
        let root = data.join("cloud");
        let mut s = State {
            config: json!({"enabled":false,"server":"https://dav.jianguoyun.com/dav/","directory":"PulseTrace/Backups","automatic":false,"interval_minutes":1440}),
            view: json!({"phase":"idle","error":"","files":[],"history":[],"encrypted":true}),
            stopping: false,
            busy: false,
            job: None,
            last_attempt: 0,
            last_manual: 0,
            prepared: Value::Null,
            quota: Value::Null,
        };
        let load = (|| -> Result<(), String> {
            fs::create_dir_all(&root).map_err(|e| e.to_string())?;
            if root.join("settings.json").exists() {
                let stored = json_read(&root.join("settings.json"))?;
                for (k, v) in s.config.as_object_mut().ok_or("CLOUD_CONFIG_INVALID")? {
                    if let Some(val) = stored.get(k) {
                        *v = val.clone();
                    }
                }
                validate(&s.config)?;
            }
            if root.join("history.json").exists() {
                let h = json_read(&root.join("history.json"))?;
                if !h.is_array() {
                    return Err("CLOUD_HISTORY_INVALID".into());
                }
                s.view["history"] = h;
            }
            if root.join("restore-result.json").exists() {
                s.view["restore_result"] = json_read(&root.join("restore-result.json"))?;
            }
            Ok(())
        })();
        if load.is_err() {
            s.config["enabled"] = json!(false);
            s.config["automatic"] = json!(false);
            s.view["error"] = json!("CLOUD_CONFIG_OR_HISTORY_INVALID");
        }
        let load = (|| -> Result<(), String> {
            if root.join("last-attempt.json").exists() {
                s.last_attempt = json_read(&root.join("last-attempt.json"))?["time_ms"]
                    .as_i64()
                    .unwrap_or(0)
                    .clamp(0, now());
                s.last_manual = s.last_attempt;
            }
            let history = s.view["history"].as_array().cloned().unwrap_or_default();
            for item in history {
                if item.is_object()
                    && item["operation"] == "cloud_backup"
                    && item["result"] == "verified"
                {
                    s.view["last_backup_ms"] = item["time_ms"].clone();
                    s.view["last_backup_name"] = item["name"].clone();
                }
            }
            Ok(())
        })();
        if load.is_err() {
            s.view["error"] = json!("CLOUD_HISTORY_READ_FAILED");
        }
        let shared = Arc::new(Shared {
            state: Mutex::new(s),
            wake: Condvar::new(),
            cancel: AtomicBool::new(false),
            root,
            version,
            foreign,
            native_transport,
        });
        let worker = if start {
            let shared = shared.clone();
            Some(thread::spawn(move || shared.run()))
        } else {
            None
        };
        Self {
            shared,
            worker: Mutex::new(worker),
        }
    }
    pub fn stop(&self) {
        let shared = &self.shared;
        {
            let mut s = shared.lock();
            s.stopping = true;
            shared.set_cancel(true);
        }
        shared.wake.notify_all();
        if let Some(worker) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = worker.join();
        }
        let s = shared.lock();
        if shared
            .root
            .join("pending.bin")
            .try_exists()
            .is_ok_and(|v| !v)
        {
            discard(&shared.root, &s.prepared);
        }
    }
    fn status(&self) -> Answer {
        let shared = &self.shared;
        let s = shared.lock();
        let mut out = s.view.clone();
        out["config"] = s.config.clone();
        out["busy"] = json!(s.busy || s.job.is_some());
        out["pending_restore"] = json!(
            shared
                .root
                .join("pending.bin")
                .try_exists()
                .unwrap_or(false)
        );
        match credentials(&shared.root.join("credentials.bin")) {
            Ok(c) => {
                out["account"] = json!(c["account"].as_str().unwrap_or(""));
                out["credentials_saved"] = json!(c.get("app_password").is_some());
                out["encryption_password_saved"] = json!(c.get("encryption_password").is_some());
            }
            Err(_) => {
                out["credentials_saved"] = json!(false);
                out["encryption_password_saved"] = json!(false);
            }
        }
        Ok(out)
    }
    pub fn command(&self, kind: &str, p: &Value) -> Answer {
        if kind == "cloud_status" {
            return self.status();
        }
        let shared = &self.shared;
        let root = &shared.root;
        let mut s = shared.lock();
        if kind == "cloud_cancel" {
            shared.set_cancel(true);
            if let Some((job, _)) = s.job.take() {
                if job == "cloud_backup" {
                    s.last_attempt = now();
                    let _ = json_write(
                        &root.join("last-attempt.json"),
                        &json!({"time_ms":s.last_attempt}),
                    );
                }
                s.view["phase"] = json!("cancelled");
            }
            return Ok(json!({"cancelled":true}));
        }
        if s.busy || s.job.is_some() {
            return Err("CLOUD_BUSY".into());
        }
        if s.stopping {
            return Err("CLOUD_STOPPED".into());
        }
        if kind == "cloud_cancel_restore" {
            if let Ok(intent) = credentials(&root.join("pending.bin")) {
                discard(root, &intent)
            }
            if root.join("pending.bin").exists() {
                fs::remove_file(root.join("pending.bin")).map_err(|e| e.to_string())?;
            }
            discard(root, &s.prepared);
            s.prepared = Value::Null;
            s.view
                .as_object_mut()
                .ok_or("CLOUD_OPERATION_FAILED")?
                .remove("restore_token");
            s.view["phase"] = json!("idle");
            return Ok(json!({"cancelled":true}));
        }
        if kind == "cloud_configure" {
            let mut cfg = s.config.clone();
            for k in [
                "enabled",
                "server",
                "directory",
                "automatic",
                "interval_minutes",
            ] {
                if let Some(v) = p.get(k) {
                    cfg[k] = v.clone();
                }
            }
            validate(&cfg)?;
            let mut c = credentials(&root.join("credentials.bin"))?;
            let account = p
                .get("account")
                .or_else(|| c.get("account"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if account.len() > 320 || account.bytes().any(|c| c < 32 || c == 127) {
                return Err("CLOUD_ACCOUNT_INVALID".into());
            }
            if (cfg["server"] != s.config["server"]
                || account != c["account"].as_str().unwrap_or(""))
                && p["app_password"].as_str().unwrap_or("").is_empty()
            {
                c.as_object_mut()
                    .ok_or("CLOUD_CREDENTIALS_REQUIRED")?
                    .remove("app_password");
            }
            c["account"] = json!(account);
            c["server"] = cfg["server"].clone();
            for k in ["app_password", "encryption_password"] {
                if let Some(v) = p.get(k) {
                    let v = v.as_str().ok_or("CLOUD_ENCRYPTION_PASSWORD_REQUIRED")?;
                    if !v.is_empty() {
                        if v.len() > 1024
                            || v.contains('\0')
                            || (k == "encryption_password" && v.encode_utf16().count() < 12)
                        {
                            return Err("CLOUD_ENCRYPTION_PASSWORD_REQUIRED".into());
                        }
                        c[k] = json!(v);
                    }
                }
            }
            if cfg["enabled"] == true
                && (account.is_empty()
                    || c["app_password"].as_str().unwrap_or("").is_empty()
                    || c["encryption_password"].as_str().unwrap_or("").len() < 12)
            {
                return Err("CLOUD_CREDENTIALS_REQUIRED".into());
            }
            saved(&root.join("credentials.bin"), &c)?;
            json_write(&root.join("settings.json"), &cfg)?;
            s.config = cfg;
            if !root.join("pending.bin").exists() {
                discard(root, &s.prepared)
            }
            s.prepared = Value::Null;
            s.view
                .as_object_mut()
                .ok_or("CLOUD_OPERATION_FAILED")?
                .remove("restore_token");
            s.view["phase"] = json!(if root.join("pending.bin").exists() {
                "restart_required"
            } else {
                "idle"
            });
            s.view["error"] = json!("");
            shared.wake.notify_all();
            return Ok(json!({"saved":true}));
        }
        if self
            .worker
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_none()
        {
            return Err("CLOUD_TEST_MODE_DISABLED".into());
        }
        if ![
            "cloud_test",
            "cloud_backup",
            "cloud_list",
            "cloud_prepare_restore",
            "cloud_confirm_restore",
        ]
        .contains(&kind)
        {
            return Err("CLOUD_UNKNOWN_OPERATION".into());
        }
        if root.join("pending.bin").exists() {
            return Err("CLOUD_RESTART_REQUIRED".into());
        }
        if kind == "cloud_backup" && s.last_manual != 0 && now() - s.last_manual < 60000 {
            return Err("CLOUD_RATE_LIMITED".into());
        }
        if kind == "cloud_backup" {
            s.last_manual = now();
        }
        s.job = Some((kind.into(), p.clone()));
        shared.set_cancel(false);
        shared.wake.notify_all();
        Ok(json!({"queued":true}))
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        self.stop()
    }
}
