//! Update jobs own their state and workers in Rust. The optional foreign
//! transport is only the existing synchronous test seam; production reads use
//! the native Rust WinHTTP stream without copying an installer into memory.
use crate::{
    models::Answer, native_files::publish_file, update, update_native, update_security,
    update_transport,
};
use serde_json::{Value, json};
use std::{
    ffi::c_void,
    fs::{self, File},
    io::Write,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    Win32::{Storage::FileSystem::GetDiskFreeSpaceExW, System::SystemInformation::GetTickCount64},
    core::PCWSTR,
};
type ResultOf<T> = Result<T, String>;
pub(crate) type Chunk = unsafe extern "C" fn(*const u8, usize, *mut c_void) -> bool;
pub(crate) type Reply = unsafe extern "C" fn(bool, *const u8, usize, *mut c_void);
pub(crate) type Callback =
    unsafe extern "C" fn(*const u8, usize, *mut c_void, Chunk, *mut c_void, Reply, *mut c_void);
#[derive(Clone, Copy)]
// The owner must support concurrent source callbacks and retain context until
// stop joins every worker. Callback arguments/replies are borrowed synchronously.
pub(crate) struct Foreign {
    pub context: usize,
    pub callback: Callback,
}
struct Call<'a> {
    sink: &'a mut dyn FnMut(&[u8]) -> ResultOf<()>,
    result: ResultOf<()>,
    failure: Option<String>,
}
unsafe extern "C" fn chunk(bytes: *const u8, len: usize, context: *mut c_void) -> bool {
    // SAFETY: foreign adapter borrows this frame and readable chunk only for a
    // synchronous call; it never stores either pointer or unwinds into Rust.
    let call = unsafe { &mut *context.cast::<Call<'_>>() };
    // SAFETY: a nonempty chunk has len readable bytes for this invocation.
    let bytes = if len == 0 {
        &[]
    } else {
        // SAFETY: this nonempty adapter chunk has len readable borrowed bytes.
        unsafe { std::slice::from_raw_parts(bytes, len) }
    };
    match (call.sink)(bytes) {
        Ok(()) => true,
        Err(error) => {
            call.failure = Some(error);
            false
        }
    }
}
unsafe extern "C" fn reply(ok: bool, bytes: *const u8, len: usize, context: *mut c_void) {
    // SAFETY: adapter returns status exactly once to the live synchronous frame.
    let call = unsafe { &mut *context.cast::<Call<'_>>() };
    // SAFETY: error bytes are borrowed only until this synchronous return.
    let bytes = if len == 0 {
        &[]
    } else {
        // SAFETY: nonempty status text stays readable through this reply.
        unsafe { std::slice::from_raw_parts(bytes, len) }
    };
    call.result = if ok {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(bytes).into_owned())
    };
}
impl Foreign {
    fn call(self, request: Value, mut sink: impl FnMut(&[u8]) -> ResultOf<()>) -> ResultOf<()> {
        let request = request.to_string();
        let mut call = Call {
            sink: &mut sink,
            result: Err("Update transport unavailable".into()),
            failure: None,
        };
        let pointer = (&mut call as *mut Call<'_>).cast();
        // SAFETY: owner retains the callback context until all Rust workers join.
        // This synchronous adapter may deliver chunks then one final reply.
        unsafe {
            (self.callback)(
                request.as_ptr(),
                request.len(),
                self.context as *mut c_void,
                chunk,
                pointer,
                reply,
                pointer,
            )
        };
        if let Some(error) = call.failure {
            Err(error)
        } else {
            call.result
        }
    }
}
fn tick() -> u64 {
    // SAFETY: system monotonic clock has no prerequisites.
    unsafe { GetTickCount64() }
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |v| v.as_millis() as i64)
}
fn text<'a>(value: &'a Value, key: &str) -> ResultOf<&'a str> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("Invalid update {key}"))
}
fn compare(a: &str, b: &str) -> ResultOf<i64> {
    let a = update::call("parse", &json!({"text":a}))?;
    let b = update::call("parse", &json!({"text":b}))?;
    update::call("compare", &json!({"a":a,"b":b}))?
        .as_i64()
        .ok_or("Invalid update version".into())
}
fn document(bytes: &[u8]) -> Answer {
    serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
        .map_err(|error| error.to_string())
}
fn available(path: &Path) -> ResultOf<u64> {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut bytes = 0;
    // SAFETY: live terminated directory and one initialized available-byte output.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(name.as_ptr()), Some(&mut bytes), None, None) }
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn installer_version_from_name(name: &str) -> Option<(&str, bool)> {
    let lower = name.to_ascii_lowercase();
    let is_part = lower.ends_with("-x64.exe.part");
    let suffix_len = if is_part {
        "-x64.exe.part".len()
    } else if lower.ends_with("-x64.exe") {
        "-x64.exe".len()
    } else {
        return None;
    };
    const PREFIXES: [&str; 2] = ["inputflux-setup-v", "pulsetrace-setup-v"];
    let prefix = PREFIXES.iter().find(|p| lower.starts_with(*p))?;
    if name.len() <= prefix.len() + suffix_len {
        return None;
    }
    Some((&name[prefix.len()..name.len() - suffix_len], is_part))
}

fn prune_old_installers(root: &Path, current_version: &str, keep_name: Option<&str>) {
    let updates_dir = root.join("updates");
    let Ok(entries) = fs::read_dir(&updates_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if keep_name.is_some_and(|keep| keep.eq_ignore_ascii_case(name)) {
            continue;
        }
        let Some((file_ver, is_part)) = installer_version_from_name(name) else {
            continue;
        };
        let should_remove = if is_part {
            true
        } else if let Some(keep) = keep_name
            && let Some((keep_ver, _)) = installer_version_from_name(keep)
        {
            compare(file_ver, keep_ver).is_ok_and(|c| c <= 0)
                || compare(file_ver, current_version).is_ok_and(|c| c <= 0)
        } else {
            compare(file_ver, current_version).is_ok_and(|c| c <= 0)
        };
        if should_remove {
            let _ = fs::remove_file(&path);
        }
    }
}
struct State {
    status: Value,
    candidates: Vec<Value>,
    installer: Option<String>,
}
struct Shared {
    root: PathBuf,
    version: String,
    pin: Vec<u8>,
    foreign: Option<Foreign>,
    native: bool,
    cancelled: AtomicBool,
    state: Mutex<State>,
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn patch(&self, values: Value) {
        if let Some(values) = values.as_object() {
            let mut state = self.lock();
            for (key, value) in values {
                state.status[key] = value.clone();
            }
        }
    }
    fn ready(&self) -> ResultOf<()> {
        if self.cancelled.load(Ordering::SeqCst) {
            Err("Update cancelled".into())
        } else {
            Ok(())
        }
    }
    fn read(
        &self,
        url: &str,
        limit: u64,
        mut sink: impl FnMut(&[u8]) -> ResultOf<()>,
    ) -> ResultOf<()> {
        if !update::trusted_url(url, false) {
            return Err("Untrusted repository URL".into());
        }
        let mut received = 0u64;
        let mut bounded = |bytes: &[u8]| {
            self.ready()?;
            received = received
                .checked_add(bytes.len() as u64)
                .ok_or("Response exceeds expected size")?;
            if received > limit {
                return Err("Response exceeds expected size".into());
            }
            sink(bytes)
        };
        if self.native {
            update_transport::receive(
                url.into(),
                &self.version,
                limit,
                || self.ready().is_ok(),
                &mut bounded,
            )
        } else {
            self.foreign
                .ok_or("Update transport unavailable")?
                .call(json!({"operation":"read","url":url,"limit":limit}), bounded)
        }
    }
    fn fetch(&self, url: &str, limit: u64) -> ResultOf<Vec<u8>> {
        let mut body = Vec::new();
        self.read(url, limit, |bytes| {
            body.extend_from_slice(bytes);
            Ok(())
        })?;
        Ok(body)
    }
    fn query(&self, provider: &str, channel: &str) -> (Value, Value) {
        let begin = tick();
        let mut report = json!({"source":provider});
        let result = (|| -> Answer {
            let mut asset = if provider == "github" {
                let releases = document(&self.fetch(
                    "https://api.github.com/repos/zhangchengxuv/PulseTrace/releases?per_page=100",
                    2 * 1024 * 1024,
                )?)?;
                update::call(
                    "github_release",
                    &json!({"releases":releases,"channel":channel}),
                )?
            } else {
                let releases = document(&self.fetch(
                    "https://gitee.com/api/v5/repos/zhangchenxuv/pulse-trace/releases?per_page=100",
                    2 * 1024 * 1024,
                )?)?;
                let release = update::call(
                    "gitee_latest",
                    &json!({"releases":releases,"channel":channel}),
                )?;
                if release.is_null() {
                    Value::Null
                } else {
                    let id = release["id"]
                        .as_i64()
                        .filter(|id| *id > 0)
                        .ok_or("Invalid Gitee release ID")?;
                    let files=document(&self.fetch(&format!("https://gitee.com/api/v5/repos/zhangchenxuv/pulse-trace/releases/{id}/attach_files?per_page=100"),2*1024*1024)?)?;
                    update::call("gitee_asset", &json!({"release":release,"files":files}))?
                }
            };
            report["version"] = if asset.is_null() {
                json!("")
            } else {
                asset["version"].clone()
            };
            if !asset.is_null() && compare(text(&asset, "version")?, &self.version)? <= 0 {
                asset = Value::Null;
            }
            if !asset.is_null() {
                let checksum = self.fetch(text(&asset, "checksum_url")?, 4096)?;
                let checksum =
                    std::str::from_utf8(&checksum).map_err(|_| "Invalid checksum file")?;
                asset["sha256"] = update::call(
                    "checksum",
                    &json!({"text":checksum,"filename":asset["name"]}),
                )?;
            }
            Ok(asset)
        })();
        let mut asset = match result {
            Ok(asset) => {
                report["ok"] = json!(true);
                asset
            }
            Err(error) => {
                report["ok"] = json!(false);
                report["error"] = json!(error);
                report["error_code"] = json!(if error.starts_with("UPDATE_RATE_LIMITED:") {
                    "rate_limited"
                } else if error.contains("HTTP 403") {
                    "access_denied"
                } else if error.contains("Network") {
                    "network"
                } else {
                    "source"
                });
                if provider == "github"
                    && report["error_code"] == "rate_limited"
                    && self.ready().is_ok()
                {
                    match self
                        .fetch(
                            "https://github.com/zhangchengxuv/PulseTrace/releases.atom",
                            2 * 1024 * 1024,
                        )
                        .and_then(|xml| update_native::github_feed_version(&xml, channel))
                    {
                        Ok(version) => {
                            report["version"] = json!(version);
                            report["metadata_only"] = json!(true);
                            report["ok"] = json!(true);
                        }
                        Err(error) => report["fallback_error"] = json!(error),
                    }
                }
                Value::Null
            }
        };
        let elapsed = tick() - begin;
        report["elapsed_ms"] = json!(elapsed);
        if !asset.is_null() {
            asset["latency_ms"] = json!(elapsed);
        }
        (asset, report)
    }
    fn check(&self, channel: &str, source: &str) -> ResultOf<()> {
        self.patch(json!({"phase":"checking","latest":"","notes":"","size":0,"received":0,"partial_sources":false,"metadata_only":false,"release_page":if source=="gitee"{"https://gitee.com/zhangchenxuv/pulse-trace/releases"}else{"https://github.com/zhangchengxuv/PulseTrace/releases"},"downloaded":false,"can_install":false,"providers":[]}));
        {
            let mut state = self.lock();
            state.candidates.clear();
            state.installer = None;
        }
        let results = thread::scope(|scope| {
            let mut workers = Vec::new();
            if source != "gitee" {
                workers.push(scope.spawn(|| self.query("github", channel)));
            }
            if source != "github" {
                workers.push(scope.spawn(|| self.query("gitee", channel)));
            }
            workers
                .into_iter()
                .map(|worker| {
                    worker
                        .join()
                        .map_err(|_| "Update source worker unavailable".to_string())
                })
                .collect::<Result<Vec<_>, _>>()
        })?;
        let count = results.len();
        let (mut providers, mut assets, mut success) = (Vec::new(), Vec::new(), 0);
        for (asset, report) in results {
            if !asset.is_null() {
                assets.push(asset);
            }
            if report["ok"] == true {
                success += 1;
            }
            providers.push(report);
        }
        self.patch(json!({"providers":providers}));
        self.ready()?;
        if success == 0 {
            return Err("All selected release sources failed; see source diagnostics".into());
        }
        let selected = update::call("choose", &json!({"assets":assets,"current":self.version}))?;
        let selected = selected
            .as_array()
            .ok_or("Invalid update candidates")?
            .clone();
        let timestamp = now();
        self.patch(json!({"last_check_ms":timestamp,"partial_sources":success<count}));
        fs::create_dir_all(self.root.join("updates")).map_err(|e| e.to_string())?;
        // Preserve the original best-effort last-check marker; failure to write
        // the timestamp must not turn a valid source check into a false failure.
        let _ = fs::write(
            self.root.join("updates/last-check.json"),
            json!({"last_check_ms":timestamp}).to_string(),
        );
        prune_old_installers(&self.root, &self.version, None);
        let authoritative = providers
            .iter()
            .any(|p| p["ok"] == true && p["metadata_only"] != true);
        for report in &providers {
            if report["metadata_only"] != true {
                continue;
            }
            let version = text(report, "version")?;
            let known = selected.first().map_or(self.version.as_str(), |a| {
                a["version"].as_str().unwrap_or("")
            });
            let newer = compare(version, known)? > 0;
            if !newer && (authoritative || !selected.is_empty()) {
                continue;
            }
            self.patch(json!({"phase":if channel=="stable"||newer{"manual_check"}else{"up_to_date"},"metadata_only":true,"latest":version,"release_page":format!("https://github.com/zhangchengxuv/PulseTrace/releases/tag/v{version}")}));
            return Ok(());
        }
        let Some(first) = selected.first().cloned() else {
            self.patch(json!({"phase":"up_to_date"}));
            return Ok(());
        };
        self.lock().candidates = selected;
        self.patch(json!({"phase":"available","latest":first["version"],"notes":first["notes"],"size":first["size"],"sha256":first["sha256"],"source":first["source"]}));
        Ok(())
    }
    fn download(&self, selected: Vec<Value>) -> ResultOf<()> {
        self.patch(
            json!({"phase":"downloading","received":0,"downloaded":false,"can_install":false}),
        );
        let directory = self.root.join("updates");
        fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let mut errors = String::new();
        for asset in selected {
            self.ready()?;
            let name = text(&asset, "name")?;
            let size = asset["size"].as_u64().ok_or("Invalid update size")?;
            let partial = directory.join(format!("{name}.part"));
            let attempt = (|| -> ResultOf<()> {
                if available(&directory)? < size + 16 * 1024 * 1024 {
                    return Err("Insufficient disk space".into());
                }
                let mut out = File::create(&partial).map_err(|_| "Cannot create download file")?;
                let (mut received, mut last) = (0u64, 0u64);
                self.read(text(&asset, "url")?, size, |bytes| {
                    out.write_all(bytes).map_err(|_| "Download write failed")?;
                    received += bytes.len() as u64;
                    if tick() - last > 200 {
                        self.patch(
                            json!({"received":received,"size":size,"source":asset["source"]}),
                        );
                        last = tick();
                    }
                    Ok(())
                })?;
                out.flush()
                    .map_err(|_| "Installer size/hash/PE64 validation failed")?;
                drop(out);
                if received != size
                    || update_security::sha256_file(&partial)? != text(&asset, "sha256")?
                    || !update_security::pe64(&partial)
                {
                    return Err("Installer size/hash/PE64 validation failed".into());
                }
                let final_path = directory.join(name);
                publish_file(&partial, &final_path, true)
                    .map_err(|_| "Cannot finalize installer download")?;
                prune_old_installers(&self.root, &self.version, Some(name));
                let trusted = update_security::trusted_installer(&final_path, &self.pin);
                self.lock().installer = Some(name.into());
                self.patch(json!({"phase":if trusted{"ready"}else{"manual_install"},"received":received,"downloaded":true,"can_install":trusted,"identity":if trusted{"pinned_authenticode"}else{"publisher_not_verified"}}));
                Ok(())
            })();
            match attempt {
                Ok(()) => return Ok(()),
                Err(error) => {
                    let _ = fs::remove_file(&partial);
                    errors.push_str(&format!("{}: {error}; ", text(&asset, "source")?));
                    if self.ready().is_err() {
                        break;
                    }
                }
            }
        }
        Err(if errors.is_empty() {
            "No matching download source".into()
        } else {
            errors
        })
    }
}
enum Work {
    Check(String, String),
    Download(Vec<Value>),
}
pub(crate) struct Service {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}
impl Service {
    pub(crate) fn new(
        root: PathBuf,
        version: String,
        pin: Vec<u8>,
        native: bool,
        foreign: Option<Foreign>,
    ) -> Self {
        prune_old_installers(&root, &version, None);
        let timestamp = fs::read(root.join("updates/last-check.json"))
            .ok()
            .and_then(|b| document(&b).ok())
            .and_then(|v| v["last_check_ms"].as_i64())
            .unwrap_or(0);
        let status = json!({"phase":"idle","busy":false,"current":version,"last_check_ms":timestamp,"publisher_pinned":pin.len()==64});
        Self {
            shared: Arc::new(Shared {
                root,
                version,
                pin,
                foreign,
                native,
                cancelled: AtomicBool::new(false),
                state: Mutex::new(State {
                    status,
                    candidates: Vec::new(),
                    installer: None,
                }),
            }),
            worker: Mutex::new(None),
        }
    }
    fn start(&self, work: Work) -> ResultOf<()> {
        {
            let mut state = self.shared.lock();
            if state.status["busy"] == true {
                return Err("Update operation already running".into());
            }
            state.status["busy"] = json!(true);
            state.status["error"] = json!("");
        }
        let mut worker = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(old) = worker.take() {
            let _ = old.join();
        }
        self.shared.cancelled.store(false, Ordering::SeqCst);
        if let Some(foreign) = self.shared.foreign
            && let Err(error) = foreign.call(json!({"operation":"begin"}), |_| Ok(()))
        {
            self.shared.patch(json!({"busy":false}));
            return Err(error);
        }
        let shared = self.shared.clone();
        match thread::Builder::new().name("inputflux-update".into()).spawn(move||{
            let result=match work{Work::Check(channel,source)=>shared.check(&channel,&source),Work::Download(selected)=>shared.download(selected)};
            if let Err(error)=result{shared.patch(json!({"phase":if shared.ready().is_err(){"cancelled"}else{"error"},"error":error}));}shared.patch(json!({"busy":false}));
        }){
            Ok(thread)=>{*worker=Some(thread);Ok(())},
            Err(_)=>{self.shared.patch(json!({"busy":false}));Err("Update worker unavailable".into())},
        }
    }
    fn cancel(&self) {
        self.shared.cancelled.store(true, Ordering::SeqCst);
        if let Some(foreign) = self.shared.foreign {
            let _ = foreign.call(json!({"operation":"cancel"}), |_| Ok(()));
        }
    }
    pub(crate) fn stop(&self) {
        self.cancel();
        if let Some(worker) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = worker.join();
        }
    }
    pub(crate) fn command(&self, operation: &str, p: &Value) -> Answer {
        match operation {
            "status" => Ok(self.shared.lock().status.clone()),
            "cancel" => {
                self.cancel();
                Ok(Value::Null)
            }
            "check" => {
                let channel = text(p, "channel")?;
                let source = text(p, "source")?;
                if !matches!(channel, "stable" | "preview")
                    || !matches!(source, "auto" | "github" | "gitee")
                {
                    return Err("Invalid update source/channel".into());
                }
                self.start(Work::Check(channel.into(), source.into()))?;
                Ok(Value::Null)
            }
            "download" => {
                let selected = self.shared.lock().candidates.clone();
                if selected.is_empty() {
                    return Err("Check updates first".into());
                }
                self.start(Work::Download(selected))?;
                Ok(Value::Null)
            }
            "release_page" => {
                let state = self.shared.lock();
                Ok(state.candidates.first().map_or_else(
                    || {
                        state.status.get("release_page").cloned().unwrap_or(json!(
                            "https://github.com/zhangchengxuv/PulseTrace/releases"
                        ))
                    },
                    |a| a["page"].clone(),
                ))
            }
            "verified_installer" => {
                let (name, digest) = {
                    let state = self.shared.lock();
                    if state.status["can_install"] != true
                        || state.status["busy"] == true
                        || state.candidates.is_empty()
                    {
                        return Err(
                            "Publisher identity is not verified; manual installation required"
                                .into(),
                        );
                    }
                    (
                        state
                            .installer
                            .clone()
                            .ok_or("Installer changed or publisher verification failed")?,
                        text(&state.candidates[0], "sha256")?.to_owned(),
                    )
                };
                let file = self.shared.root.join("updates").join(&name);
                if update_security::sha256_file(&file)? != digest
                    || !update_security::trusted_installer(&file, &self.shared.pin)
                {
                    return Err("Installer changed or publisher verification failed".into());
                }
                Ok(json!(name))
            }
            _ => Err("Invalid update service operation".into()),
        }
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prune_old_installers_removes_stale_and_keeps_newer() {
        let dir =
            std::env::temp_dir().join(format!("pulsetrace-prune-test-{}", std::process::id()));
        let updates = dir.join("updates");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&updates).unwrap();
        for name in [
            "last-check.json",
            "PulseTrace-Setup-v0.8.0-x64.exe",
            "PulseTrace-Setup-v0.9.1-x64.exe",
            "PulseTrace-Setup-v1.0.0-x64.exe",
            "PulseTrace-Setup-v1.0.1-x64.exe",
            "PulseTrace-Setup-v1.0.1-x64.exe.part",
            "notes.txt",
        ] {
            fs::write(updates.join(name), b"stub").unwrap();
        }

        prune_old_installers(&dir, "1.0.0", None);

        assert!(updates.join("last-check.json").exists());
        assert!(updates.join("notes.txt").exists());
        assert!(updates.join("PulseTrace-Setup-v1.0.1-x64.exe").exists());
        assert!(!updates.join("PulseTrace-Setup-v0.8.0-x64.exe").exists());
        assert!(!updates.join("PulseTrace-Setup-v0.9.1-x64.exe").exists());
        assert!(!updates.join("PulseTrace-Setup-v1.0.0-x64.exe").exists());
        assert!(
            !updates
                .join("PulseTrace-Setup-v1.0.1-x64.exe.part")
                .exists()
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
