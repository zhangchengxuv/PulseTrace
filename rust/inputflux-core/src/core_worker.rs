//! Persistence/recovery scheduling and RPC queue execution on the core worker.
use crate::{
    core_logic::{self, Backend},
    database::Database,
    models::Answer,
    monthly::Monthly,
    pending,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
pub(crate) trait WorkerHost {
    fn call(&mut self, operation: &str, params: &Value) -> Answer;
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn rows(v: &Value) -> Result<&Vec<Value>, String> {
    v.as_array().ok_or_else(|| "Invalid worker rows".into())
}
fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str, String> {
    v[k].as_str().ok_or_else(|| format!("Invalid worker {k}"))
}
fn minute(v: &Value) -> Result<i64, String> {
    v["minute"]
        .as_i64()
        .ok_or_else(|| "Invalid worker minute".into())
}
fn key(r: &Value) -> Result<String, String> {
    let mut key = vec![
        r.get("minute").ok_or("Missing minute")?.clone(),
        r.get("module").ok_or("Missing module")?.clone(),
        r.get("metric").ok_or("Missing metric")?.clone(),
    ];
    if let Some(ip) = r.get("ip_record") {
        key.push(ip["source"].clone());
        key.push(ip["basis"].clone());
    }
    Ok(json!(key).to_string())
}
struct Worker<H> {
    host: H,
    directory: PathBuf,
    db: Option<Database>,
    monthly: Option<Monthly>,
    network_rows: Value,
    events: Value,
    saved: BTreeMap<String, String>,
    retry: BTreeMap<String, Value>,
    usage: Value,
    rankings: Value,
    music: Value,
    session: String,
    revision: u64,
    last_flush: Instant,
    next_attempt: Instant,
    last_network: Instant,
    last_prune: Instant,
    failures: u32,
    archive_recover: bool,
    retry_blocked: bool,
}
impl<H: WorkerHost> Backend for Worker<H> {
    fn db(&mut self, op: &str, p: &Value) -> Answer {
        self.db
            .as_mut()
            .ok_or("SQLite database unavailable; recovery is pending")?
            .call(op, p)
    }
    fn monthly(&mut self, op: &str, p: &Value) -> Answer {
        if op == "clear_if_open" {
            if let Some(m) = self.monthly.as_mut() {
                m.call("clear", p)?;
            }
            return Ok(Value::Null);
        }
        self.monthly
            .as_mut()
            .ok_or("Monthly archive unavailable")?
            .call(op, p)
    }
    fn host(&mut self, op: &str, p: &Value) -> Answer {
        self.host.call(op, p)
    }
}
impl<H: WorkerHost> Worker<H> {
    fn publish(&mut self, patch: Value, unsaved: Value) -> Result<(), String> {
        self.host("worker_publish", &json!({"patch":patch,"unsaved":unsaved}))?;
        Ok(())
    }
    fn journal(&self, op: &str, mut p: Value) -> Answer {
        p["directory"] = json!(self.directory.join("pending").to_string_lossy());
        pending::call(op, &p)
    }
    fn record_error(&mut self, error: &str) {
        let mut detail =
            json!({"path":self.directory.join("monitor.db").to_string_lossy(),"message":error});
        if let Some(s) = error.strip_prefix("SQLite ")
            && let Ok(v) = serde_json::from_str::<Value>(s)
        {
            detail = v;
        }
        detail["time_ms"] = json!(now());
        let _ = (|| -> Result<(), String> {
            let logs = self.directory.join("logs");
            fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
            let file = logs.join("storage.log");
            if fs::metadata(&file).is_ok_and(|m| m.len() > 1024 * 1024) {
                let _ = fs::remove_file(logs.join("storage.log.1"));
                let _ = fs::rename(&file, logs.join("storage.log.1"));
            }
            let mut f = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(file)
                .map_err(|e| e.to_string())?;
            writeln!(f, "{detail}").map_err(|e| e.to_string())
        })();
        let _ = self.publish(
            json!({"storage_error":error,"storage_diagnostic":detail,"storage_state":"retrying"}),
            Value::Null,
        );
    }
    fn network(&mut self, cfg: &Value) {
        let work = (|| -> Result<(), String> {
            let sample = self.host("worker_network", cfg)?;
            self.network_rows = sample["rows"].clone();
            for event in rows(&sample["events"])? {
                self.events
                    .as_array_mut()
                    .ok_or("Invalid network events")?
                    .push(event.clone());
            }
            self.publish(
                json!({"network":sample["status"],"network_error":""}),
                Value::Null,
            )
        })();
        if let Err(e) = work {
            let _ = self.publish(json!({"network_error":e}), Value::Null);
        }
        self.last_network = Instant::now();
    }
    fn archive(&mut self, changed: &Value, has_data: bool) -> Result<(), String> {
        if self.monthly.is_none() {
            let mut m = Monthly::default();
            m.call(
                "open",
                &json!({"directory":self.directory.join("network-months").to_string_lossy()}),
            )?;
            self.monthly = Some(m);
        }
        let month = self.monthly.as_mut().ok_or("Monthly archive unavailable")?;
        if self.archive_recover {
            month.call("recover_begin", &json!({}))?;
            let result = self
                .db
                .as_ref()
                .ok_or("Database unavailable")?
                .visit_traffic(|session, rows| {
                    month.call("recover_feed", &json!({"session":session,"rows":rows}))?;
                    Ok(())
                });
            if let Err(e) = result {
                let _ = month.call("recover_abort", &json!({}));
                return Err(e);
            }
            month.call("recover_end", &json!({}))?;
            self.archive_recover = false;
        } else if has_data {
            month.call("save", &json!({"session":self.session,"rows":changed}))?;
        }
        Ok(())
    }
    fn flush(
        &mut self,
        cfg: &Value,
        done: bool,
        requested: u64,
        tick: Instant,
    ) -> Result<(), String> {
        let changed = json!(self.retry.values().collect::<Vec<_>>());
        let usage = self.host("rows", &json!({"kind":"usage"}))?;
        let rankings = self.host("rows", &json!({"kind":"rankings"}))?;
        let music = self.host("rows", &json!({"kind":"music"}))?;
        self.revision = self.revision.wrapping_add(1);
        let batch = json!({"format":1,"session":self.session,"revision":self.revision,"created_ms":now(),"rows":changed,"events":self.events,"music":if music==self.music{json!([])}else{music.clone()},"usage":if usage==self.usage{json!([])}else{usage.clone()},"rankings":if rankings==self.rankings{json!([])}else{rankings.clone()}});
        let mut has_data = false;
        for k in ["rows", "events", "usage", "rankings", "music"] {
            has_data |= !rows(&batch[k])?.is_empty();
        }
        let mut journal_error = String::new();
        if has_data && let Err(e) = self.journal("stage", json!({"batch":batch})) {
            journal_error = e;
        }
        let result = (|| -> Result<(), String> {
            if self.db.is_none() {
                let mut db = Database::default();
                db.call(
                    "open",
                    &json!({"file":self.directory.join("monitor.db").to_string_lossy()}),
                )?;
                let migration = db.call("migration", &json!({}))?;
                self.db = Some(db);
                self.archive_recover = true;
                self.publish(json!({"database_schema":9,"database_migration":migration,"database_path":self.directory.join("monitor.db").to_string_lossy()}),Value::Null)?;
            }
            let files = match self.journal("files", json!({})) {
                Ok(v) => v,
                Err(e) => {
                    journal_error = e;
                    json!([])
                }
            };
            self.publish(json!({"recovery_error":""}), Value::Null)?;
            for file in rows(&files)? {
                let path = Path::new(file.as_str().ok_or("Invalid pending file")?);
                if path.file_stem().unwrap_or_default() == self.session.as_str() {
                    continue;
                }
                let recovered = match self.journal("read", json!({"file":file})) {
                    Ok(v) => v,
                    Err(e) => {
                        self.publish(json!({"recovery_error":e}), Value::Null)?;
                        continue;
                    }
                };
                if self.db("save_batch", &recovered)? == true {
                    self.archive_recover = true;
                }
                if let Err(e) = self.journal("acknowledge", json!({"session":recovered["session"]}))
                {
                    journal_error = e;
                }
            }
            if has_data {
                self.db("save_batch", &batch)?;
            }
            for (key, r) in &self.retry {
                self.saved.insert(key.clone(), r.to_string());
            }
            self.retry.clear();
            self.events = json!([]);
            let floor = now() / 60000 - 119;
            self.host("worker_persisted", &json!({"floor":floor}))?;
            let retained = |v: &Value| -> Answer {
                let mut out = Vec::new();
                for row in rows(v)? {
                    if minute(row)? >= floor {
                        out.push(row.clone());
                    }
                }
                Ok(json!(out))
            };
            self.music = retained(&music)?;
            self.usage = retained(&usage)?;
            self.rankings = retained(&rankings)?;
            if has_data && let Err(e) = self.journal("acknowledge", json!({"session":self.session}))
            {
                journal_error = e;
            }
            self.failures = 0;
            self.retry_blocked = false;
            self.last_flush = tick;
            self.next_attempt = tick;
            self.publish(json!({"last_flush_ms":now(),"storage_error":"","storage_diagnostic":null,"storage_state":"healthy","journal_error":journal_error,"pending_retry_rows":0}),json!({"batch":{},"rows":[],"events":[],"usage":[],"rankings":[]}))?;
            match self.archive(&changed, has_data) {
                Ok(()) => self.publish(
                    json!({"archive_error":"","archive_flush_ms":now()}),
                    Value::Null,
                )?,
                Err(e) => {
                    self.archive_recover = true;
                    self.publish(json!({"archive_error":e}), Value::Null)?;
                }
            }
            if !done
                && !self.archive_recover
                && tick.duration_since(self.last_prune) > Duration::from_secs(3600)
            {
                let prune = (|| -> Result<(), String> {
                    for (op, k) in [
                        ("prune", "retention_days"),
                        ("prune_usage", "usage_retention_days"),
                        ("prune_rankings", "ranking_retention_days"),
                    ] {
                        self.db(
                            op,
                            &json!({"cutoff":now()/60000-cfg[k].as_i64().unwrap_or(30)*1440}),
                        )?;
                    }
                    Ok(())
                })();
                match prune {
                    Ok(()) => {
                        self.last_prune = tick;
                        self.publish(json!({"retention_error":""}), Value::Null)?
                    }
                    Err(e) => self.publish(json!({"retention_error":e}), Value::Null)?,
                }
            }
            let cutoff = now() / 60000 - 120;
            self.saved.retain(|key, _| {
                serde_json::from_str::<Value>(key)
                    .ok()
                    .and_then(|k| k[0].as_i64())
                    .is_none_or(|m| m >= cutoff)
            });
            Ok(())
        })();
        if let Err(e) = result {
            self.record_error(&e);
            self.failures = self.failures.saturating_add(1);
            let detail = e
                .strip_prefix("SQLite ")
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            let code = detail
                .as_ref()
                .and_then(|v| v["code"].as_i64())
                .unwrap_or(-1);
            let transient = matches!(code, 5 | 6 | 10 | 14 | 15);
            self.retry_blocked = !(transient || matches!(code, 8 | 13));
            let retry = transient && self.failures <= 5;
            self.next_attempt = tick
                + Duration::from_secs(if retry {
                    (1u64 << self.failures.min(5)).min(30)
                } else {
                    60
                });
            self.db = None;
            let count = rows(&changed)?.len()
                + rows(&batch["usage"])?.len()
                + rows(&batch["rankings"])?.len();
            self.publish(json!({"pending_retry_rows":count,"journal_error":journal_error,"storage_state":if retry{"retrying"}else{"blocked"}}),json!({"batch":batch,"rows":changed,"events":self.events,"usage":usage,"rankings":rankings}))?;
        }
        self.host("worker_flushed", &json!({"requested":requested}))?;
        Ok(())
    }
    fn loop_run(&mut self) -> Result<(), String> {
        loop {
            let work = self.host("worker_wait", &json!({}))?;
            let cfg = &work["config"];
            self.session = text(&work, "session")?.into();
            let done = work["done"] == true;
            self.host("worker_configure", &json!({"config":cfg,"done":done}))?;
            let tick = Instant::now();
            let requested = work["requested"].as_u64().unwrap_or(0);
            let forced = requested > work["completed"].as_u64().unwrap_or(0);
            if done || tick.duration_since(self.last_network) >= Duration::from_secs(1) || forced {
                self.network(cfg);
            }
            for source in [&work["rows"], &self.network_rows] {
                for r in rows(source)? {
                    let key = key(r)?;
                    let fingerprint = r.to_string();
                    if self.saved.get(&key) != Some(&fingerprint) {
                        self.retry.insert(key, r.clone());
                    }
                }
            }
            if done
                || forced
                || (!self.retry_blocked
                    && tick >= self.next_attempt
                    && (self.db.is_none()
                        || tick.duration_since(self.last_flush)
                            >= Duration::from_secs(cfg["flush_seconds"].as_u64().unwrap_or(30))))
            {
                self.flush(cfg, done, requested, tick)?;
            }
            for (index, request) in rows(&work["requests"])?.iter().enumerate() {
                let mut response = json!({"type":"response","request_id":request["request_id"],"ok":true,"error":null});
                let transition = request["type"] == "set_monitoring";
                let result = (|| -> Answer {
                    if transition
                        && request["params"]["enabled"] == true
                        && self.host("status", &json!({"kind":"core"}))?["monitoring"] != true
                    {
                        let config =
                            self.host("status", &json!({"kind":"core"}))?["config"].clone();
                        self.network(&config);
                    }
                    let mut env = self.host(
                        "worker_env",
                        &json!({"database_available":self.db.is_some()}),
                    )?;
                    env["network_rows"] = self.network_rows.clone();
                    env["network_events"] = self.events.clone();
                    let result = core_logic::execute(&env, request, self)?;
                    if transition {
                        let config =
                            self.host("status", &json!({"kind":"core"}))?["config"].clone();
                        self.network(&config);
                        return self.host("status", &json!({"kind":"core"}));
                    }
                    Ok(result)
                })();
                match result {
                    Ok(v) => response["data"] = v,
                    Err(e) => {
                        let kind = request["type"].as_str().unwrap_or("");
                        let sqlite = e.starts_with("SQLite ");
                        let save = kind.starts_with("save_")
                            || kind == "set_config"
                            || kind == "clear_data"
                            || kind.starts_with("clear_");
                        response["ok"] = json!(false);
                        response["error"] = json!({"code":if sqlite&&save{"DATABASE_SAVE_FAILED"}else if kind.starts_with("get_")||sqlite{"DATABASE_QUERY_FAILED"}else{"REQUEST_FAILED"},"message":e});
                    }
                }
                let _ = self.host("worker_reply", &json!({"index":index,"response":response}));
            }
            if self.host("worker_clear", &json!({}))? == true {
                self.network_rows = json!([]);
                self.events = json!([]);
                self.saved.clear();
                self.retry.clear();
                self.usage = json!([]);
                self.rankings = json!([]);
                self.music = json!([]);
                self.revision = 0;
            }
            if done {
                break;
            }
        }
        Ok(())
    }
}
pub(crate) fn run<H: WorkerHost>(directory: PathBuf, host: H) {
    let time = Instant::now();
    let before = time.checked_sub(Duration::from_secs(3600)).unwrap_or(time);
    let mut worker = Worker {
        host,
        directory,
        db: None,
        monthly: None,
        network_rows: json!([]),
        events: json!([]),
        saved: BTreeMap::new(),
        retry: BTreeMap::new(),
        usage: json!([]),
        rankings: json!([]),
        music: json!([]),
        session: String::new(),
        revision: 0,
        last_flush: before,
        next_attempt: before,
        last_network: before,
        last_prune: time,
        failures: 0,
        archive_recover: true,
        retry_blocked: false,
    };
    if let Err(e) = worker.loop_run() {
        worker.record_error(&e);
    }
    let message = worker
        .host("status", &json!({"kind":"core"}))
        .ok()
        .and_then(|v| v["storage_error"].as_str().map(str::to_owned))
        .unwrap_or_default();
    let _=worker.host("worker_done",&json!({"response":{"type":"response","request_id":null,"ok":false,"error":{"code":"DATABASE_UNAVAILABLE","message":message}}}));
}
pub fn retry_final(directory: &Path, batch: &Value) -> Value {
    let mut patch = json!({});
    let mut cleared = false;
    let work = (|| -> Result<(), String> {
        let journal = |op: &str, mut p: Value| -> Answer {
            p["directory"] = json!(directory.join("pending").to_string_lossy());
            pending::call(op, &p)
        };
        if let Err(e) = journal("stage", json!({"batch":batch})) {
            patch["journal_error"] = json!(e);
        }
        let mut db = Database::default();
        db.call(
            "open",
            &json!({"file":directory.join("monitor.db").to_string_lossy()}),
        )?;
        db.call("save_batch", batch)?;
        if let Err(e) = journal("acknowledge", json!({"session":batch["session"]})) {
            patch["journal_error"] = json!(e);
        }
        cleared = true;
        patch["storage_error"] = json!("");
        patch["pending_retry_rows"] = json!(0);
        patch["last_flush_ms"] = json!(now());
        let archive = (|| -> Result<(), String> {
            let mut month = Monthly::default();
            month.call(
                "open",
                &json!({"directory":directory.join("network-months").to_string_lossy()}),
            )?;
            month.call("recover_begin", &json!({}))?;
            db.visit_traffic(|session, rows| {
                month.call("recover_feed", &json!({"session":session,"rows":rows}))?;
                Ok(())
            })?;
            month.call("recover_end", &json!({}))?;
            Ok(())
        })();
        match archive {
            Ok(()) => {
                patch["archive_error"] = json!("");
                patch["archive_flush_ms"] = json!(now());
            }
            Err(e) => patch["archive_error"] = json!(e),
        }
        Ok(())
    })();
    if let Err(e) = work {
        patch["storage_error"] = json!(e);
    }
    json!({"patch":patch,"cleared":cleared})
}
