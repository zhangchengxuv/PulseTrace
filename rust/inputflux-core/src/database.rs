use crate::{
    models::Answer,
    sqlite::{self, Connection, Statement},
    statistics::Buckets,
};
use serde_json::{Value, json};
use std::{
    ffi::c_void,
    fs,
    io::Write,
    path::Path,
    rc::Rc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
const SCHEMA: i64 = 9;
const IP_FIELDS: &str =
    "ipv4_up ipv4_down ipv6_up ipv6_down accepted rejected unsupported events_lost buffers_lost";
const IP_TEXT: &str = "interface_id source basis quality";
fn integer(v: &Value, key: &str) -> Result<i64, String> {
    v[key]
        .as_i64()
        .or_else(|| v[key].as_u64().map(|v| v as i64))
        .or_else(|| v[key].as_f64().map(|v| v as i64))
        .ok_or_else(|| format!("Invalid {key}"))
}
fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key].as_str().ok_or_else(|| format!("Invalid {key}"))
}
fn value(v: &Value, key: &str) -> Result<Value, String> {
    v.get(key).cloned().ok_or_else(|| format!("Missing {key}"))
}
fn strings(fields: &str, v: &Value) -> Result<Vec<Value>, String> {
    fields
        .split_whitespace()
        .map(|k| text(v, k).map(|s| json!(s)))
        .collect()
}
fn numbers(fields: &str, v: &Value) -> Result<Vec<Value>, String> {
    fields
        .split_whitespace()
        .map(|k| integer(v, k).map(|n| json!(n)))
        .collect()
}
fn object(fields: &str, row: &[Value]) -> Value {
    Value::Object(
        fields
            .split_whitespace()
            .zip(row)
            .map(|(k, v)| (k.into(), v.clone()))
            .collect(),
    )
}
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
unsafe extern "C" fn destroy_buckets(pointer: *mut c_void) {
    // SAFETY: SQLite returns the unique Box installed as auxiliary data exactly once.
    drop(unsafe { Box::from_raw(pointer.cast::<Buckets>()) });
}
unsafe extern "C" fn local_bucket(
    context: *mut sqlite::Context,
    argc: i32,
    values: *mut *mut sqlite::SqlValue,
) {
    let result = (|| -> Result<i64, String> {
        if argc != 2 {
            return Err("Invalid statistics bucket arguments".into());
        }
        // SAFETY: SQLite calls this function with argc valid value pointers and
        // keeps context and its optional auxiliary data alive during the call.
        unsafe {
            let args = std::slice::from_raw_parts(values, 2);
            let minute = sqlite::sqlite3_value_int64(args[0]);
            let cached = sqlite::sqlite3_get_auxdata(context, 1).cast::<Buckets>();
            if !cached.is_null() {
                return (&mut *cached).start(minute);
            }
            let mut fresh = Box::new(Buckets::new(
                i64::from(sqlite::sqlite3_value_int(args[1])),
                true,
                None,
            )?);
            let answer = fresh.start(minute)?;
            sqlite::sqlite3_set_auxdata(
                context,
                1,
                Box::into_raw(fresh).cast(),
                Some(destroy_buckets),
            );
            Ok(answer)
        }
    })();
    // SAFETY: SQLite owns context and copies the explicit-length error text
    // before return; no borrowed Rust memory is retained by a result function.
    unsafe {
        match result {
            Ok(v) => sqlite::sqlite3_result_int64(context, v),
            Err(e) => sqlite::sqlite3_result_error(context, e.as_ptr().cast(), e.len() as i32),
        }
    }
}
#[derive(Default)]
pub struct Database {
    connection: Option<Rc<Connection>>,
    migration: Value,
    batch: bool,
}
impl Database {
    pub fn snapshot(&self) -> Self {
        Self {
            connection: self.connection.clone(),
            migration: self.migration.clone(),
            batch: false,
        }
    }
    pub fn visit_traffic<F>(&self, mut visitor: F) -> Result<(), String>
    where
        F: FnMut(&str, &Value) -> Result<(), String>,
    {
        let s=self.prepare("SELECT session,minute,module,metric,value FROM counts WHERE (module='network' AND (metric IN ('interface_upload_bytes','interface_download_bytes') OR metric LIKE 'bytes/%')) ORDER BY session,minute",&[])?;
        let mut rows = Vec::new();
        let mut session = String::new();
        while s.step()? {
            let row = s.row()?;
            let next = row[0].as_str().ok_or("Invalid traffic session")?;
            if !rows.is_empty() && (next != session || rows.len() >= 4096) {
                visitor(&session, &Value::Array(std::mem::take(&mut rows)))?;
            }
            session = next.into();
            rows.push(object("minute module metric value", &row[1..]));
        }
        if !rows.is_empty() {
            visitor(&session, &Value::Array(std::mem::take(&mut rows)))?;
        }
        let s=self.prepare("SELECT session,minute,interface_id,source,basis,quality,ipv4_up,ipv4_down,ipv6_up,ipv6_down,accepted,rejected,unsupported,events_lost,buffers_lost FROM protocol_samples ORDER BY session,minute",&[])?;
        session.clear();
        while s.step()? {
            let row = s.row()?;
            let next = row[0].as_str().ok_or("Invalid traffic session")?;
            if !rows.is_empty() && (next != session || rows.len() >= 1024) {
                visitor(&session, &Value::Array(std::mem::take(&mut rows)))?;
            }
            session = next.into();
            let record = object(
                "minute interface_id source basis quality ipv4_up ipv4_down ipv6_up ipv6_down accepted rejected unsupported events_lost buffers_lost",
                &row[1..],
            );
            rows.push(json!({"minute":record["minute"],"module":"network_ip","metric":format!("{}/quality_state",text(&record,"interface_id")?),"value":record["rejected"],"ip_record":record}));
        }
        if !rows.is_empty() {
            visitor(&session, &Value::Array(rows))?;
        }
        Ok(())
    }
    fn db(&self) -> Result<&Rc<Connection>, String> {
        self.connection
            .as_ref()
            .ok_or("SQLite database unavailable".into())
    }
    fn exec(&self, sql: &str) -> Result<(), String> {
        self.db()?.exec(sql)
    }
    fn prepare(&self, sql: &str, params: &[Value]) -> Result<Statement, String> {
        let s = self.db()?.prepare(sql)?;
        s.bind_all(params)?;
        Ok(s)
    }
    fn rows(&self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, String> {
        self.prepare(sql, params)?
            .rows(1000000, "SQLite result capacity exceeded")
    }
    fn execute(&self, sql: &str, params: &[Value]) -> Result<(), String> {
        let s = self.prepare(sql, params)?;
        if s.step()? {
            return Err("Unexpected SQLite row".into());
        }
        Ok(())
    }
    fn open(&mut self, file: &str) -> Result<(), String> {
        let connection = Connection::open(file, 2 | 4 | 0x10000)?;
        self.connection = Some(connection);
        let result = (|| -> Result<(), String> {
            let raw = self.db()?.raw;
            // SAFETY: connection is live. The callback follows SQLite's scalar
            // function ABI; auxiliary state is allocated/freed by Rust callbacks.
            unsafe {
                if sqlite::sqlite3_create_function_v2(
                    raw,
                    c"stats_local_bucket".as_ptr(),
                    2,
                    1 | 0x80000,
                    std::ptr::null_mut(),
                    Some(local_bucket),
                    None,
                    None,
                    None,
                ) != 0
                {
                    return Err(sqlite::error(raw, "register statistics bucket", "", ""));
                }
            }
            let version = self.rows("PRAGMA user_version", &[])?;
            let from = version
                .first()
                .and_then(|r| r[0].as_i64())
                .ok_or("Cannot read database schema")?;
            if !(0..=SCHEMA).contains(&from) {
                return Err("Database schema is newer than supported; update PulseTrace or restore a compatible backup. Original database preserved.".into());
            }
            self.migration = json!({"from":from,"to":SCHEMA,"status":if from==SCHEMA{"current"}else{"created"},"backup":""});
            let path = Path::new(file);
            if from < SCHEMA {
                let populated = self
                    .rows("SELECT count(*) FROM sqlite_schema WHERE type='table'", &[])?[0][0]
                    .as_i64()
                    .unwrap_or(0)
                    > 0;
                if populated {
                    let dest =
                        path.parent()
                            .unwrap_or(Path::new(""))
                            .join("backups")
                            .join(format!(
                                "{}.pre-v{from}-{}.sqlite3",
                                path.file_name().unwrap_or_default().to_string_lossy(),
                                now_ms()
                            ));
                    self.backup(&dest)?;
                    self.migration["backup"] = json!(dest.to_string_lossy().replace('\\', "/"));
                    self.migration["status"] = json!("migrated");
                }
                self.exec("BEGIN IMMEDIATE")?;
                let migration = (|| -> Result<(), String> {
                    const MIGRATIONS: [&str; 9] = [
                        include_str!("../sql/migrations/1.sql"),
                        include_str!("../sql/migrations/2.sql"),
                        include_str!("../sql/migrations/3.sql"),
                        include_str!("../sql/migrations/4.sql"),
                        include_str!("../sql/migrations/5.sql"),
                        include_str!("../sql/migrations/6.sql"),
                        include_str!("../sql/migrations/7.sql"),
                        include_str!("../sql/migrations/8.sql"),
                        include_str!("../sql/migrations/9.sql"),
                    ];
                    for (version, sql) in MIGRATIONS.iter().enumerate() {
                        if from < (version + 1) as i64 {
                            self.exec(sql)?;
                        }
                        if version == 1 {
                            self.exec("CREATE TABLE IF NOT EXISTS network_events(session TEXT NOT NULL,sequence INTEGER NOT NULL,observed_ms INTEGER NOT NULL,kind TEXT NOT NULL,interface_id TEXT NOT NULL,name TEXT NOT NULL,PRIMARY KEY(session,sequence)) WITHOUT ROWID;CREATE INDEX IF NOT EXISTS network_events_range ON network_events(observed_ms);")?;
                        }
                    }
                    for sql in [
                        "SELECT identity,played_ms,plays FROM music_minutes LIMIT 0",
                        "SELECT session,minute,module,metric,value FROM counts LIMIT 0",
                        "SELECT session,sequence,observed_ms,kind,interface_id,name FROM network_events LIMIT 0",
                        "SELECT session,minute,interface_id,source,basis,quality,ipv4_up,ipv4_down,ipv6_up,ipv6_down,accepted,rejected,unsupported,events_lost,buffers_lost FROM protocol_samples LIMIT 0",
                        "SELECT identity,upload,download,quality FROM traffic_rankings LIMIT 0",
                        "SELECT identity,foreground_ms,active_ms FROM app_usage LIMIT 0",
                        "SELECT session,revision FROM persistence_receipts LIMIT 0",
                        "SELECT observed_ms,portal_origin,portal_url,quality,confidence,measurement_json FROM campus_snapshots LIMIT 0",
                    ] {
                        self.prepare(sql, &[])?;
                    }
                    if self.rows("PRAGMA quick_check", &[])?[0][0] != "ok" {
                        return Err("Migration integrity check failed".into());
                    }
                    self.exec("COMMIT")?;
                    let _ = fs::write(
                        format!("{file}.migration.json"),
                        serde_json::to_vec_pretty(&self.migration).map_err(|e| e.to_string())?,
                    );
                    Ok(())
                })();
                if let Err(error) = migration {
                    let _ = self.exec("ROLLBACK");
                    if let Ok(mut log) = fs::OpenOptions::new().append(true).create(true).open(
                        path.parent()
                            .unwrap_or(Path::new(""))
                            .join("migration-errors.log"),
                    ) {
                        let _ = writeln!(
                            log,
                            "Schema migration rolled back from v{from}; compatible backup retained"
                        );
                    }
                    return Err(error);
                }
            } else if let Ok(bytes) = fs::read(format!("{file}.migration.json"))
                && let Ok(previous) = serde_json::from_slice::<Value>(&bytes)
            {
                self.migration["previous"] = previous;
            }
            self.exec(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA wal_autocheckpoint=256;",
            )?;
            if self.rows("PRAGMA quick_check", &[])?[0][0] != "ok" {
                return Err("Database integrity check failed; original file preserved".into());
            }
            Ok(())
        })();
        if result.is_err() {
            self.connection = None;
        }
        result
    }
    fn backup_connection(source: &Rc<Connection>, destination: &Path) -> Result<(), String> {
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(destination)
            .map_err(|_| "Backup destination exists or is not writable")?;
        let result = (|| -> Result<(), String> {
            let target = Connection::open(&destination.to_string_lossy(), 2)
                .map_err(|_| "Cannot open backup destination")?;
            // SAFETY: both connections remain alive throughout backup. SQLite's
            // backup handle is finished exactly once, including interrupted copies.
            unsafe {
                let backup = sqlite::sqlite3_backup_init(
                    target.raw,
                    c"main".as_ptr(),
                    source.raw,
                    c"main".as_ptr(),
                );
                if backup.is_null() {
                    return Err("Cannot begin SQLite online backup".into());
                }
                let start = Instant::now();
                let mut rc;
                loop {
                    rc = sqlite::sqlite3_backup_step(backup, 256);
                    if matches!(rc, 5 | 6) {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    if !matches!(rc, 0 | 5 | 6) || start.elapsed() >= Duration::from_secs(10) {
                        break;
                    }
                }
                let finish = sqlite::sqlite3_backup_finish(backup);
                if rc != 101 || finish != 0 {
                    return Err("SQLite backup interrupted or storage unavailable".into());
                }
            }
            if target
                .prepare("PRAGMA quick_check")?
                .rows(1, "Backup integrity check failed")?
                .first()
                .is_none_or(|r| r[0] != "ok")
            {
                return Err("Backup integrity check failed".into());
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(destination);
        }
        result
    }
    fn backup(&self, destination: &Path) -> Result<(), String> {
        Self::backup_connection(self.db()?, destination)
    }
    fn write_rows(&self, session: &str, rows: &Value, events: &Value) -> Result<(), String> {
        let counts=self.prepare("INSERT INTO counts VALUES(?,?,?,?,?) ON CONFLICT(session,minute,module,metric) DO UPDATE SET value=excluded.value",&[])?;
        let ip=self.prepare("INSERT INTO protocol_samples VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(session,minute,interface_id,source,basis) DO UPDATE SET quality=excluded.quality,ipv4_up=excluded.ipv4_up,ipv4_down=excluded.ipv4_down,ipv6_up=excluded.ipv6_up,ipv6_down=excluded.ipv6_down,accepted=excluded.accepted,rejected=excluded.rejected,unsupported=excluded.unsupported,events_lost=excluded.events_lost,buffers_lost=excluded.buffers_lost",&[])?;
        for row in rows.as_array().ok_or("Invalid count rows")? {
            counts.bind_all(&[
                json!(session),
                json!(integer(row, "minute")?),
                json!(text(row, "module")?),
                json!(text(row, "metric")?),
                json!(integer(row, "value")?),
            ])?;
            counts.step()?;
            counts.reset();
            if let Some(record) = row.get("ip_record") {
                let mut params = vec![json!(session), json!(integer(record, "minute")?)];
                params.extend(strings(IP_TEXT, record)?);
                params.extend(numbers(IP_FIELDS, record)?);
                ip.bind_all(&params)?;
                ip.step()?;
                ip.reset();
            }
        }
        let statement = self.prepare(
            "INSERT OR IGNORE INTO network_events VALUES(?,?,?,?,?,?)",
            &[],
        )?;
        for row in events.as_array().ok_or("Invalid network events")? {
            let mut params = vec![
                json!(session),
                json!(integer(row, "sequence")?),
                json!(integer(row, "observed_ms")?),
            ];
            params.extend(strings("kind interface_id name", row)?);
            statement.bind_all(&params)?;
            statement.step()?;
            statement.reset();
        }
        Ok(())
    }
    fn write_usage(&self, session: &str, rows: &Value) -> Result<(), String> {
        let rows = rows.as_array().ok_or("Invalid usage rows")?;
        if rows.is_empty() {
            return Ok(());
        }
        let statement=self.prepare("INSERT INTO app_usage VALUES(?,?,?,?,?,?,?) ON CONFLICT(session,minute,identity) DO UPDATE SET name=excluded.name,path=excluded.path,foreground_ms=excluded.foreground_ms,active_ms=excluded.active_ms",&[])?;
        for row in rows {
            let (foreground, active) = (integer(row, "foreground_ms")?, integer(row, "active_ms")?);
            if foreground < 0 || active < 0 || active > foreground || foreground > 60000 {
                return Err("Invalid application duration".into());
            }
            let mut params = vec![json!(session), json!(integer(row, "minute")?)];
            params.extend(strings("key name path", row)?);
            params.extend([json!(foreground), json!(active)]);
            statement.bind_all(&params)?;
            statement.step()?;
            statement.reset();
        }
        Ok(())
    }
    fn write_music(&self, session: &str, rows: &Value) -> Result<(), String> {
        let rows = rows.as_array().ok_or("Invalid music rows")?;
        if rows.is_empty() {
            return Ok(());
        }
        let statement=self.prepare("INSERT INTO music_minutes VALUES(?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(session,minute,player,identity) DO UPDATE SET played_ms=excluded.played_ms,plays=excluded.plays",&[])?;
        for row in rows {
            let (minute, ms, plays) = (
                integer(row, "minute")?,
                integer(row, "played_ms")?,
                integer(row, "plays")?,
            );
            if minute < 0
                || !(0..=960000).contains(&ms)
                || !(0..=960).contains(&plays)
                || text(row, "key")?.len() > 16384
                || !matches!(text(row, "player")?, "qq" | "netease")
            {
                return Err("Invalid music aggregate".into());
            }
            for field in ["title", "artist", "album"] {
                if text(row, field)?.len() > 1024 {
                    return Err("Invalid music metadata".into());
                }
            }
            let mut params = vec![json!(session), json!(minute)];
            params.extend(strings("player key title artist album", row)?);
            params.extend([
                json!(integer(row, "duration_ms")?),
                json!(ms),
                json!(plays),
                json!(1),
            ]);
            statement.bind_all(&params)?;
            statement.step()?;
            statement.reset();
        }
        Ok(())
    }
    fn write_rankings(&self, session: &str, rows: &Value) -> Result<(), String> {
        let rows = rows.as_array().ok_or("Invalid ranking rows")?;
        if rows.is_empty() {
            return Ok(());
        }
        let statement=self.prepare("INSERT INTO traffic_rankings VALUES(?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(session,minute,source,kind,identity,family) DO UPDATE SET upload=excluded.upload,download=excluded.download,quality=excluded.quality,name=excluded.name,path=excluded.path,attribution=excluded.attribution",&[])?;
        for row in rows {
            let mut params = vec![json!(session), json!(integer(row, "minute")?)];
            params.extend(strings("source kind key", row)?);
            params.push(json!(integer(row, "family")?));
            params.extend(strings("name path attribution", row)?);
            params.extend(numbers("upload download quality", row)?);
            statement.bind_all(&params)?;
            statement.step()?;
            statement.reset();
        }
        Ok(())
    }
    fn transaction<F, T>(&self, work: F) -> Result<T, String>
    where
        F: FnOnce() -> Result<T, String>,
    {
        if !self.batch {
            self.exec("BEGIN IMMEDIATE")?;
        }
        let result = work().and_then(|answer| {
            if !self.batch {
                self.exec("COMMIT")?;
            }
            Ok(answer)
        });
        if result.is_err() && !self.batch {
            let _ = self.exec("ROLLBACK");
        }
        result
    }
    fn save_batch(&mut self, batch: &Value) -> Result<bool, String> {
        let session = text(batch, "session")?;
        let revision = integer(batch, "revision")?;
        if revision < 1 {
            return Err("Invalid persistence revision".into());
        }
        self.exec("BEGIN IMMEDIATE")?;
        self.batch = true;
        let result = (|| -> Result<bool, String> {
            let prior = self.rows(
                "SELECT revision FROM persistence_receipts WHERE session=?",
                &[json!(session)],
            )?;
            if prior
                .first()
                .is_some_and(|r| r[0].as_i64().unwrap_or(0) >= revision)
            {
                self.exec("COMMIT")?;
                return Ok(false);
            }
            self.write_rows(session, &batch["rows"], &batch["events"])?;
            self.write_usage(session, &batch["usage"])?;
            self.write_rankings(session, &batch["rankings"])?;
            if batch.get("music").is_some() {
                self.write_music(session, &batch["music"])?;
            }
            self.execute("INSERT INTO persistence_receipts VALUES(?,?) ON CONFLICT(session) DO UPDATE SET revision=excluded.revision",&[json!(session),json!(revision)])?;
            self.exec("COMMIT")?;
            Ok(true)
        })();
        self.batch = false;
        if result.is_err() {
            let _ = self.exec("ROLLBACK");
        }
        result
    }
    fn range(p: &Value) -> Result<(i64, i64), String> {
        let (from, to) = (integer(p, "from")?, integer(p, "to")?);
        if from < 0 || to <= from || to > 4223371680 || (from != 0 && to - from > 527040) {
            return Err("Invalid minute range (maximum 366 days) or bucket".into());
        }
        Ok((from, to))
    }
    fn bucket_params(p: &Value) -> Result<Vec<Value>, String> {
        let bucket = integer(p, "bucket")?;
        Ok(vec![
            json!(bucket),
            json!(p["local"].as_bool().unwrap_or(false) && bucket > 1),
            value(p, "from")?,
            value(p, "to")?,
            value(p, "exclude")?,
            value(p, "floor")?,
        ])
    }
    fn mapped(
        &self,
        sql: &str,
        params: &[Value],
        fields: &str,
        limit: usize,
        error: &str,
    ) -> Answer {
        Ok(Value::Array(
            self.prepare(sql, params)?
                .rows(limit, error)?
                .iter()
                .map(|r| object(fields, r))
                .collect(),
        ))
    }
    fn traffic_summary(&self, from: i64, to: i64) -> Answer {
        let mut out = json!({"upload_bytes":0,"download_bytes":0,"has_totals":false,"ipv4_up":0,"ipv4_down":0,"ipv6_up":0,"ipv6_down":0,"accepted":0,"rejected":0,"unsupported":0,"events_lost":0,"buffers_lost":0,"has_ip":false,"quality":"no_data","reference_validated":false,"total_basis":"selected_interface_octets","ip_basis":"validated_ip_packet_lengths","observed_minutes":0});
        for r in self.rows("SELECT metric,SUM(value),COUNT(DISTINCT minute) FROM counts WHERE minute>=? AND minute<? AND module='network' AND metric IN ('interface_upload_bytes','interface_download_bytes') GROUP BY metric",&[json!(from),json!(to)])?{
            out[if r[0]=="interface_upload_bytes"{"upload_bytes"}else{"download_bytes"}]=r[1].clone();out["has_totals"]=json!(true);
            out["observed_minutes"]=json!(out["observed_minutes"].as_i64().unwrap_or(0).max(r[2].as_i64().unwrap_or(0)));
        }
        let rows=self.rows("SELECT COALESCE(SUM(ipv4_up),0),COALESCE(SUM(ipv4_down),0),COALESCE(SUM(ipv6_up),0),COALESCE(SUM(ipv6_down),0),COALESCE(SUM(accepted),0),COALESCE(SUM(rejected),0),COALESCE(SUM(unsupported),0),COALESCE(MAX(events_lost),0),COALESCE(MAX(buffers_lost),0),COALESCE(MAX(quality='incomplete_observation'),0),COUNT(DISTINCT minute),COUNT(DISTINCT CASE WHEN accepted>0 THEN source||char(31)||basis END),MAX(CASE WHEN accepted>0 THEN source END),MAX(CASE WHEN accepted>0 THEN basis END) FROM protocol_samples WHERE minute>=? AND minute<?",&[json!(from),json!(to)])?;
        let row = &rows[0];
        for (i, key) in IP_FIELDS.split_whitespace().enumerate() {
            out[key] = row[i].clone();
        }
        let has_ip = out["accepted"].as_i64().unwrap_or(0) > 0;
        out["has_ip"] = json!(has_ip);
        out["quality"] = json!(if row[9].as_i64().unwrap_or(0) != 0 {
            "incomplete_observation"
        } else if has_ip {
            "observed_unverified_reference"
        } else {
            "no_data"
        });
        out["ip_minutes"] = row[10].clone();
        out["basis_count"] = row[11].clone();
        out["source"] = row[12].as_str().map_or(json!(""), |s| json!(s));
        out["basis"] = row[13].as_str().map_or(json!(""), |s| json!(s));
        if has_ip
            && (out["basis_count"].as_i64() != Some(1) || out["source"] == "" || out["basis"] == "")
        {
            out["has_ip"] = json!(false);
            out["quality"] = json!("incomparable_bases");
            for key in ["ipv4_up", "ipv4_down", "ipv6_up", "ipv6_down"] {
                out[key] = Value::Null;
            }
        }
        Ok(out)
    }
    fn music_insights(&self, options: &Value, live: &Value) -> Answer {
        let s = self.prepare(include_str!("../sql/music-insights.sql"), &[])?;
        for key in ["from", "to"] {
            s.named(&format!(":{key}"), &value(options, key)?)?;
        }
        for key in ["input_floor", "music_floor", "usage_floor"] {
            s.named(&format!(":{key}"), &value(live, key)?)?;
        }
        s.named(":merge", &value(options, "merge")?)?;
        s.named(":artists", &json!(options["group"] == "artists"))?;
        s.named(":session", &value(live, "session")?)?;
        s.named(":player", &value(options, "player")?)?;
        for (name, key) in [
            (":live_music", "music"),
            (":live_input", "input"),
            (":live_usage", "usage"),
        ] {
            s.named(name, &json!(live[key].to_string()))?;
        }
        let mut out = json!({"leaderboard":[],"soundtracks":[]});
        while s.step()? {
            let row = s.row()?;
            let mut item = object("player title artist played_ms", &row[1..5]);
            item["played_ms"] = json!(
                row[4]
                    .as_i64()
                    .or_else(|| row[4].as_f64().map(|v| v as i64))
                    .unwrap_or(0)
            );
            if row[0] == "kpm" {
                item["observed_ms"] = json!(
                    row[5]
                        .as_i64()
                        .or_else(|| row[5].as_f64().map(|v| v as i64))
                        .unwrap_or(0)
                );
                item["kpm"] = json!(row[6].as_f64().unwrap_or(0.0));
                out["leaderboard"]
                    .as_array_mut()
                    .ok_or("Invalid leaderboard")?
                    .push(item);
            } else {
                item["apps"] =
                    serde_json::from_str(row[7].as_str().ok_or("Invalid soundtrack applications")?)
                        .map_err(|e| e.to_string())?;
                out["soundtracks"]
                    .as_array_mut()
                    .ok_or("Invalid soundtracks")?
                    .push(item);
            }
        }
        Ok(out)
    }
    pub fn call(&mut self, op: &str, p: &Value) -> Answer {
        match op{
        "traffic_summary"=>self.traffic_summary(integer(p,"from")?,integer(p,"to")?),
        "music_insights"=>self.music_insights(&p["options"],&p["live"]),
        "activity_counts"=>{
            let bucket=integer(p,"bucket")?;if !matches!(bucket,0|1|60|1440){return Err("Invalid activity bucket".into());}
            let mut sql="SELECT CASE WHEN ?1=0 THEN 0 WHEN ?2 THEN stats_local_bucket(minute,?1) ELSE (minute/?1)*?1 END,SUM(CASE WHEN module='keyboard' THEN value END),SUM(CASE WHEN module='mouse' AND metric IN ('left','right','middle','mouse4','mouse5') THEN value END),SUM(CASE WHEN module='mouse' AND metric IN ('wheel_up_events','wheel_down_events') THEN value END),SUM(CASE WHEN module='coverage' AND metric='observed_ms' THEN value END),SUM(CASE WHEN module='network' AND metric IN ('interface_upload_bytes','interface_download_bytes') THEN value END) FROM counts WHERE minute>=?3 AND minute<?4 AND NOT(session=?5 AND minute>=?6) AND module IN ('keyboard','mouse','coverage','network')".to_owned();
            if bucket!=0{sql.push_str(" GROUP BY 1");}self.mapped(&sql,&Self::bucket_params(p)?,"minute keyboard mouse wheel coverage network",1000000,"Activity result capacity")
        },
        "activity_duration"=>{
            let sql=if p["music"].as_bool().unwrap_or(false){"SELECT CASE WHEN ?1 THEN stats_local_bucket(minute,1440) ELSE (minute/1440)*1440 END,SUM(played_ms) FROM music_minutes WHERE minute>=?2 AND minute<?3 AND NOT(session=?4 AND minute>=?5) GROUP BY 1"}else{"SELECT CASE WHEN ?1 THEN stats_local_bucket(minute,1440) ELSE (minute/1440)*1440 END,SUM(active_ms) FROM app_usage WHERE minute>=?2 AND minute<?3 AND NOT(session=?4 AND minute>=?5) GROUP BY 1"};
            self.mapped(sql,&[value(p,"local")?,value(p,"from")?,value(p,"to")?,value(p,"exclude")?,value(p,"floor")?],"minute value",1000000,"Activity result capacity")
        },
        "save_campus_snapshot"=>{
            let s=self.prepare("INSERT INTO campus_snapshots(observed_ms,portal_origin,portal_url,balance,used_bytes,remaining_bytes,quota_bytes,fee,cycle_text,quality,confidence,details_json,measurement_json) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(observed_ms) DO NOTHING",&[])?;
            let mut params=vec![json!(integer(p,"observed_ms")?)];params.extend(strings("portal_origin portal_url",p)?);
            for key in ["balance","used_bytes","remaining_bytes","quota_bytes","fee"]{params.push(value(p,key)?);}
            params.extend([json!(p.get("cycle_text").and_then(Value::as_str).unwrap_or("")),value(p,"quality")?,json!(p["confidence"].as_f64().ok_or("Invalid campus confidence")?),json!(p.get("details").cloned().unwrap_or(json!({})).to_string()),json!(p.get("measurement").cloned().unwrap_or(json!({})).to_string())]);
            s.bind_all(&params)?;s.step()?;Ok(Value::Null)
        },
        "campus_latest"=>{
            let origin=text(p,"origin")?;let mut sql="SELECT observed_ms,portal_origin,portal_url,balance,used_bytes,remaining_bytes,quota_bytes,fee,cycle_text,quality,confidence,details_json,measurement_json FROM campus_snapshots".to_owned();let params=if origin.is_empty(){vec![]}else{sql.push_str(" WHERE portal_origin=?");vec![json!(origin)]};sql.push_str(" ORDER BY observed_ms DESC LIMIT 1");
            let rows=self.rows(&sql,&params)?;let Some(row)=rows.first()else{return Ok(Value::Null);};
            let mut snapshot=object("observed_ms portal_origin portal_url balance used_bytes remaining_bytes quota_bytes fee cycle_text quality confidence",&row[..11]);
            snapshot["confidence"]=json!(row[10].as_f64().unwrap_or(0.0));
            snapshot["details"]=serde_json::from_str(row[11].as_str().ok_or("Invalid campus details")?).map_err(|e|e.to_string())?;
            snapshot["measurement"]=serde_json::from_str(row[12].as_str().ok_or("Invalid campus measurement")?).map_err(|e|e.to_string())?;
            snapshot["measurement"]=crate::campus::call("measurement",&snapshot)?;Ok(snapshot)
        },
        "export_csv"=>{
            let mut options=p.clone();options["bucket"]=json!(1);options["local"]=json!(false);options["exclude"]=json!("");options["floor"]=json!(0);
            let rows=self.call("query",&options)?;let mut file=fs::File::create(text(p,"file")?).map_err(|_|"Cannot write export")?;
            file.write_all(b"utc_minute,module,metric,value\r\n").map_err(|_|"Export write failed")?;
            for row in rows.as_array().ok_or("Invalid export rows")?{write!(file,"{},{},{},{}\r\n",integer(row,"minute")?,text(row,"module")?,text(row,"metric")?,integer(row,"value")?).map_err(|_|"Export write failed")?;}file.flush().map_err(|_|"Export write failed")?;Ok(Value::Null)
        },
        "open"=>{self.open(text(p,"file")?)?;Ok(Value::Null)},"migration"=>Ok(self.migration.clone()),
        "backup"=>{self.backup(Path::new(text(p,"destination")?))?;Ok(Value::Null)},
        "backup_file"=>{let source=Connection::open(text(p,"source")?,1).map_err(|_|"Cannot open backup source read-only")?;Self::backup_connection(&source,Path::new(text(p,"destination")?))?;Ok(Value::Null)},
        "save_batch"=>Ok(json!(self.save_batch(p)?)),
        "save"=>{self.transaction(||self.write_rows(text(p,"session")?,&p["rows"],&p["events"]))?;Ok(Value::Null)},
        "save_usage"|"save_music"|"save_rankings"=>{
            if p["rows"].as_array().is_some_and(|r|r.is_empty()){return Ok(Value::Null);}
            self.transaction(||match op{"save_usage"=>self.write_usage(text(p,"session")?,&p["rows"]),"save_music"=>self.write_music(text(p,"session")?,&p["rows"]),_=>self.write_rankings(text(p,"session")?,&p["rows"])})?;Ok(Value::Null)
        },
        "history_bounds"=>Ok(json!({"first_minute":self.rows("SELECT MIN(m) FROM (SELECT MIN(minute) m FROM counts UNION ALL SELECT MIN(minute) FROM protocol_samples UNION ALL SELECT MIN(minute) FROM app_usage UNION ALL SELECT MIN(minute) FROM traffic_rankings UNION ALL SELECT MIN(minute) FROM music_minutes)",&[])?[0][0]})),
        "query"=>{
            Self::range(p)?;if !matches!(integer(p,"bucket")?,1|60|1440){return Err("Invalid minute range (maximum 366 days) or bucket".into());}
            self.mapped("SELECT CASE WHEN ?2 THEN stats_local_bucket(minute,?1) ELSE (minute/?1)*?1 END,module,metric,SUM(value) FROM counts WHERE minute>=? AND minute<? AND NOT(session=? AND minute>=?) GROUP BY 1,module,metric ORDER BY 1,module,metric",&Self::bucket_params(p)?,"minute module metric value",100000,"Result too large; choose hour/day aggregation")
        },
        "usage"=>{
            if !matches!(integer(p,"bucket")?,1|60|1440){return Err("Invalid usage bucket".into());}
            self.mapped("SELECT CASE WHEN ?2 THEN stats_local_bucket(minute,?1) ELSE (minute/?1)*?1 END,identity,MAX(name),MAX(path),SUM(foreground_ms),SUM(active_ms) FROM app_usage WHERE minute>=? AND minute<? AND NOT(session=? AND minute>=?) GROUP BY 1,identity ORDER BY 1,identity",&Self::bucket_params(p)?,"minute key name path foreground_ms active_ms",100000,"Usage query too large; narrow the range")
        },
        "active_duration"=>Ok(self.rows("SELECT SUM(active_ms) FROM app_usage WHERE minute>=? AND minute<? AND NOT(session=? AND minute>=?)",&[value(p,"from")?,value(p,"to")?,value(p,"exclude")?,value(p,"floor")?])?[0][0].clone()),
        "music"=>self.mapped("SELECT minute,player,identity,MAX(title),MAX(artist),MAX(album),MAX(duration_ms),SUM(played_ms),SUM(plays) FROM music_minutes WHERE minute>=? AND minute<? AND NOT(session=? AND minute>=?) GROUP BY minute,player,identity ORDER BY minute,player,identity",&[value(p,"from")?,value(p,"to")?,value(p,"exclude")?,value(p,"floor")?],"minute player key title artist album duration_ms played_ms plays",200000,"Music range too large; narrow the range"),
        "rankings"=>{
            Self::range(p).map_err(|_|"Invalid ranking range")?;
            let mut rows=self.mapped("SELECT identity,family,MAX(name),MAX(path),MAX(attribution),SUM(upload),SUM(download),MAX(quality&1)+MAX(quality&2)+MAX(quality&4)+MAX(quality&8)+MAX(quality&16)+MAX(quality&32) FROM traffic_rankings WHERE minute>=? AND minute<? AND source=? AND kind=? AND NOT(session=? AND minute>=?) GROUP BY identity,family ORDER BY identity,family",&[value(p,"from")?,value(p,"to")?,value(p,"source")?,value(p,"kind")?,value(p,"exclude")?,value(p,"floor")?],"key family name path attribution upload download quality",65536,"ranking_result_capacity")?;
            for row in rows.as_array_mut().ok_or("Invalid ranking rows")?{row["source"]=value(p,"source")?;row["kind"]=value(p,"kind")?;}Ok(rows)
        },
        "network_events"=>self.mapped("SELECT observed_ms,kind,interface_id,name FROM network_events WHERE observed_ms>=? AND observed_ms<? ORDER BY observed_ms DESC LIMIT 500",&[json!(integer(p,"from")?*60000),json!(integer(p,"to")?*60000)],"observed_ms kind interface_id name",500,"Event result capacity"),
        "protocol_samples"=>{
            Self::range(p).map_err(|_|"Invalid protocol range")?;if !matches!(integer(p,"bucket")?,1|60|1440){return Err("Invalid protocol range".into());}
            self.mapped("SELECT CASE WHEN ?2 THEN stats_local_bucket(minute,?1) ELSE (minute/?1)*?1 END,interface_id,source,basis,CASE WHEN MAX(quality='incomplete_observation') THEN 'incomplete_observation' ELSE 'observed_unverified_reference' END,SUM(ipv4_up),SUM(ipv4_down),SUM(ipv6_up),SUM(ipv6_down),SUM(accepted),SUM(rejected),SUM(unsupported),MAX(events_lost),MAX(buffers_lost) FROM protocol_samples WHERE minute>=? AND minute<? AND NOT(session=? AND minute>=?) GROUP BY 1,interface_id,source,basis ORDER BY 1,interface_id",&Self::bucket_params(p)?,"minute interface_id source basis quality ipv4_up ipv4_down ipv6_up ipv6_down accepted rejected unsupported events_lost buffers_lost",100000,"Protocol result too large; use hour/day aggregation")
        },
        "usage_icon_path"|"ranking_icon_path"=>{
            let rows=if op=="usage_icon_path"{self.rows("SELECT path FROM app_usage WHERE identity=? ORDER BY minute DESC LIMIT 1",&[value(p,"identity")?])?}else{self.rows("SELECT path FROM traffic_rankings WHERE source=? AND kind='app' AND identity=? ORDER BY minute DESC LIMIT 1",&[value(p,"source")?,value(p,"identity")?])?};Ok(rows.first().map_or(json!(""),|r|r[0].clone()))
        },
        "prune_usage"|"prune_rankings"=>{self.execute(if op=="prune_usage"{"DELETE FROM app_usage WHERE minute<?"}else{"DELETE FROM traffic_rankings WHERE minute<?"},&[value(p,"cutoff")?])?;Ok(Value::Null)},
        "prune"=>{let cutoff=integer(p,"cutoff")?;self.execute("DELETE FROM protocol_samples WHERE minute<?",&[json!(cutoff)])?;self.execute("DELETE FROM counts WHERE minute<?",&[json!(cutoff)])?;self.execute("DELETE FROM network_events WHERE observed_ms<?",&[json!(cutoff*60000)])?;self.execute("DELETE FROM campus_snapshots WHERE observed_ms<?",&[json!(cutoff*60000)])?;Ok(Value::Null)},
        "clear_rankings"=>{self.exec(if p["domains_only"].as_bool().unwrap_or(false){"DELETE FROM traffic_rankings WHERE kind='domain'"}else{"DELETE FROM traffic_rankings"})?;Ok(Value::Null)},
        "clear"=>{
            self.transaction(||{for session in p["sessions"].as_array().ok_or("Invalid pending sessions")?{self.execute("INSERT INTO persistence_receipts VALUES(?,9223372036854775807) ON CONFLICT(session) DO UPDATE SET revision=excluded.revision",std::slice::from_ref(session))?;}self.exec("DELETE FROM music_minutes;DELETE FROM counts;DELETE FROM app_usage;DELETE FROM network_events;DELETE FROM protocol_samples;DELETE FROM traffic_rankings;DELETE FROM campus_snapshots;")})?;Ok(Value::Null)
        },
        _=>Err("Unknown database operation".into()),
    }
    }
}
