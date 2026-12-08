//! RPC business operations; platform effects are supplied by the native adapter.
use crate::{models::Answer, statistics::Buckets};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io::Write, path::Path};
pub trait Backend {
    fn db(&mut self, operation: &str, p: &Value) -> Answer;
    fn monthly(&mut self, operation: &str, p: &Value) -> Answer;
    fn host(&mut self, operation: &str, p: &Value) -> Answer;
}
fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str, String> {
    v[k].as_str().ok_or_else(|| format!("Invalid {k}"))
}
fn int(v: &Value, k: &str) -> Result<i64, String> {
    v[k].as_i64()
        .or_else(|| v[k].as_u64().map(|n| n as i64))
        .ok_or_else(|| format!("Invalid {k}"))
}
fn uint(v: &Value, k: &str) -> Result<u64, String> {
    v[k].as_u64()
        .or_else(|| v[k].as_i64().map(|n| n as u64))
        .ok_or_else(|| format!("Invalid {k}"))
}
fn rows(v: &Value) -> Result<&Vec<Value>, String> {
    v.as_array().ok_or_else(|| "Invalid rows".into())
}
fn fields(v: &mut Value) -> Result<&mut serde_json::Map<String, Value>, String> {
    v.as_object_mut().ok_or_else(|| "Invalid object".into())
}
fn activity() -> Value {
    json!({"keyboard":null,"mouse":null,"wheel":null,"coverage":null,"network":null})
}
fn add(bin: &mut Value, module: &str, metric: &str, value: i64) {
    let k = match (module, metric) {
        ("keyboard", _) => "keyboard",
        ("coverage", "observed_ms") => "coverage",
        ("network", "interface_upload_bytes" | "interface_download_bytes") => "network",
        ("mouse", "left" | "right" | "middle" | "mouse4" | "mouse5") => "mouse",
        ("mouse", "wheel_up_events" | "wheel_down_events") => "wheel",
        _ => return,
    };
    bin[k] = json!(bin[k].as_i64().unwrap_or(0).wrapping_add(value));
}
fn csv(s: &str, formula: bool, newline: bool) -> String {
    let mut out = "\"".to_owned();
    if formula
        && s.bytes()
            .next()
            .is_some_and(|b| b"=+-@\t\r".contains(&b) || (newline && b == b'\n'))
    {
        out.push('\'');
    }
    out.push_str(&s.replace('"', "\"\""));
    out.push('"');
    out
}
fn export(data: &Path, name: &str, bytes: &[u8], error: &str) -> Result<(), String> {
    let mut f = fs::File::create(data.join(name)).map_err(|_| error)?;
    f.write_all(bytes)
        .and_then(|_| f.flush())
        .map_err(|_| error.into())
}
struct Command<'a, B> {
    env: &'a Value,
    backend: &'a mut B,
}
impl<B: Backend> Command<'_, B> {
    fn campus(&mut self, kind: &str, p: &Value) -> Answer {
        use crate::campus::call;
        let config = &self.env["config"];
        let url = config["campus_portal_url"].as_str().unwrap_or("");
        let origin = call("origin", &json!({"value":url}))?;
        let mut rules = self.env["rules"].clone();
        let directory = text(self.env, "directory")?;
        if kind == "get_campus_status" {
            let latest = if self.env["database_available"] == true
                && origin.as_str().is_some_and(|s| !s.is_empty())
            {
                self.db("campus_latest", json!({"origin":origin}))?
            } else {
                Value::Null
            };
            let rule = call("rule_for", &json!({"rules":rules,"origin":origin}))?;
            let thresholds = call(
                "thresholds",
                &json!({"config":config,"rule":rule,"snapshot":latest,"now_ms":self.now()?}),
            )?;
            return Ok(
                json!({"enabled":config["campus_enabled"],"configured":!url.is_empty(),"portal_url":url,"origin":origin,"refresh_minutes":config["campus_refresh_minutes"],"unit_price":config["campus_unit_price"],"rule":rule,"latest":latest,"alerts":{"low_free":thresholds["low_free"],"low_balance":thresholds["low_balance"]},"quality_basis":"portal-confirmed mapping; values are not inferred from interface totals","rule_error":self.env["state"]["campus_rule_error"].as_str().unwrap_or("")}),
            );
        }
        if kind == "save_campus_mapping" || kind == "delete_campus_rule" {
            let mut portals = Vec::new();
            let mut rule = Value::Null;
            for old in rows(&rules["portals"])? {
                if old["origin"] == origin {
                    rule = old.clone()
                } else {
                    portals.push(old.clone())
                }
            }
            if kind == "save_campus_mapping" {
                let mapped = call("normalize_mapping", &p["fields"])?;
                call("validate_mapping", &mapped)?;
                if origin.as_str().is_none_or(|s| s.is_empty()) {
                    return Err("Configure and save a campus portal URL first".into());
                }
                if rule.is_null() {
                    rule = json!({"origin":origin,"portal_url":url,"format":1})
                }
                for (k, v) in [
                    ("origin", origin.clone()),
                    ("portal_url", json!(url)),
                    ("fields", mapped),
                    ("updated_ms", json!(self.now()?)),
                    ("adapter", json!("generic_dom")),
                    ("allowed_origins", config["campus_allowed_origins"].clone()),
                    ("refresh_minutes", config["campus_refresh_minutes"].clone()),
                    ("unit_price", config["campus_unit_price"].clone()),
                    ("price_unit", config["campus_price_unit"].clone()),
                    ("last_status", json!("confirmed")),
                ] {
                    rule[k] = v;
                }
                portals.push(rule.clone());
            }
            rules["portals"] = json!(portals);
            call("save_rules", &json!({"directory":directory,"rules":rules}))?;
            self.host(
                "rules",
                json!({"rules":rules,"clear_error":kind=="save_campus_mapping"}),
            )?;
            return Ok(if kind == "save_campus_mapping" {
                json!({"saved":true,"rule":rule})
            } else {
                json!({"deleted":true})
            });
        }
        let normalized = call("portal", &json!({"value":p["portal_url"]}))?;
        let captured_origin = call("origin", &json!({"value":normalized}))?;
        if captured_origin.as_str().is_none_or(|s| s.is_empty())
            || origin.as_str().is_none_or(|s| s.is_empty())
            || captured_origin != origin
        {
            return Err("Snapshot origin is not the configured campus portal".into());
        }
        const VALUES: [&str; 10] = [
            "balance",
            "free_quota_bytes",
            "free_remaining_bytes",
            "used_free_bytes",
            "spendable_balance",
            "paid_used_bytes",
            "used_bytes",
            "remaining_bytes",
            "quota_bytes",
            "fee",
        ];
        let mut web_values = json!({});
        for k in VALUES {
            if let Some(v) = p.get(k).filter(|v| !v.is_null()) {
                if !v.as_f64().is_some_and(|n| n.is_finite() && n >= 0.0) {
                    return Err("Invalid campus snapshot value".into());
                }
                web_values[k] = v.clone();
            }
        }
        let quality = p["quality"].as_str().unwrap_or("");
        if !["confirmed", "auto_recognized", "low_confidence", "unknown"].contains(&quality) {
            return Err("Invalid campus snapshot quality".into());
        }
        let confidence = p
            .get("confidence")
            .map_or(Some(0.0), Value::as_f64)
            .ok_or("Invalid campus confidence")?;
        if !confidence.is_finite() || !(0.0..=1.0).contains(&confidence) {
            return Err("Invalid campus confidence".into());
        }
        let cycle = p
            .get("cycle_text")
            .map_or(Some(""), Value::as_str)
            .ok_or("Invalid billing cycle")?;
        if cycle.len() > 128 {
            return Err("Billing cycle is too long".into());
        }
        let mut mapped = Vec::new();
        if let Some(v) = p.get("mapped_fields") {
            let a = v
                .as_array()
                .filter(|a| a.len() <= 11)
                .ok_or("Invalid mapped field summary")?;
            for v in a {
                if v.as_str().is_some_and(|s| s.len() <= 32) {
                    mapped.push(v.clone());
                }
            }
        }
        let mut units = json!({});
        if let Some(v) = p.get("source_units") {
            let v = v
                .as_object()
                .filter(|v| v.len() <= 7)
                .ok_or("Invalid campus source units")?;
            for k in [
                "free_quota_bytes",
                "free_remaining_bytes",
                "used_free_bytes",
                "paid_used_bytes",
                "used_bytes",
                "remaining_bytes",
                "quota_bytes",
            ] {
                if let Some(unit) = v.get(k).filter(|_| web_values.get(k).is_some()) {
                    if !unit.as_str().is_some_and(|u| {
                        ["B", "KB", "MB", "GB", "TB", "KiB", "MiB", "GiB", "TiB"].contains(&u)
                    }) {
                        return Err("Invalid campus source unit".into());
                    }
                    units[k] = unit.clone();
                }
            }
        }
        let mut snapshot = json!({"observed_ms":self.now()?,"portal_origin":origin,"portal_url":normalized,"balance":p["balance"],"used_bytes":p["used_bytes"],"remaining_bytes":p["remaining_bytes"],"quota_bytes":p["quota_bytes"],"fee":p["fee"],"cycle_text":cycle,"quality":quality,"confidence":confidence,"details":{"mapped_fields":mapped,"adapter":"generic_dom","web_values":web_values,"web_units":units}});
        if let Some(raw) = p.get("raw_readings") {
            let radix = int(p, "traffic_radix")?;
            let readings = raw
                .as_object()
                .filter(|a| a.len() <= 7)
                .filter(|_| radix == 1000 || radix == 1024)
                .ok_or("Invalid campus raw measurements")?;
            let mut captured = json!({});
            for (field, reading) in readings {
                if units.get(field).is_none()
                    || !reading.is_object()
                    || !reading["value"].is_number()
                    || reading.get("unit").is_none()
                    || reading["unit"] != units[field]
                {
                    return Err("Invalid campus raw measurement".into());
                }
                let value = reading["value"]
                    .as_f64()
                    .ok_or("Invalid campus raw value")?;
                let factor = call(
                    "unit_factor",
                    &json!({"unit":reading["unit"],"radix":radix}),
                )?
                .as_f64()
                .ok_or("Invalid campus raw value")?;
                let normalized = value * factor;
                if !value.is_finite() || value < 0.0 || !normalized.is_finite() {
                    return Err("Invalid campus raw value".into());
                }
                snapshot["details"]["web_values"][field] = json!(normalized);
                if snapshot.get(field).is_some() {
                    snapshot[field] = json!(normalized);
                }
                captured[field] = json!({"value":reading["value"],"unit":reading["unit"]});
            }
            snapshot["measurement"] = json!({"raw_readings":captured,"capture_radix":radix,"status":"captured","basis":"portal_convention"});
        } else {
            snapshot["measurement"] = call("measurement", &snapshot)?;
        }
        self.db("save_campus_snapshot", snapshot.clone())?;
        let mut thresholds = json!({"low_free":false,"low_balance":false});
        let mut notice = json!({});
        let update = (|| -> Result<(), String> {
            let mut found = false;
            for rule in rules["portals"]
                .as_array_mut()
                .ok_or("Invalid campus rules")?
            {
                if rule["origin"] == origin {
                    rule["last_status"] = json!(quality);
                    rule["last_sync_ms"] = snapshot["observed_ms"].clone();
                    thresholds = call(
                        "thresholds",
                        &json!({"config":config,"rule":rule,"snapshot":snapshot,"now_ms":self.now()?}),
                    )?;
                    if thresholds["low_free"] == true || thresholds["low_balance"] == true {
                        let due = call(
                            "due_alerts",
                            &json!({"thresholds":thresholds,"receipts":rule["alert_receipts"],"now_ms":self.now()?}),
                        )?;
                        notice = due["due"].clone();
                        rule["alert_receipts"] = due["receipts"].clone();
                    }
                    found = true;
                    break;
                }
            }
            if found {
                call("save_rules", &json!({"directory":directory,"rules":rules}))?;
                self.host("rules", json!({"rules":rules,"clear_error":false}))?;
            }
            Ok(())
        })();
        if let Err(e) = update {
            notice = json!({});
            self.host("rule_error", json!({"error":e}))?;
        }
        Ok(
            json!({"saved":true,"snapshot":snapshot,"alerts":{"low_free":thresholds["low_free"],"low_balance":thresholds["low_balance"]},"notice":notice}),
        )
    }
    fn run(&mut self, request: &Value) -> Answer {
        let kind = text(request, "type")?;
        let p = request.get("params").cloned().unwrap_or(json!({}));
        match kind {
            "ping" => Ok(json!({"pong":true})),
            "get_status" => self.status("core"),
            "retry_persistence" => {
                self.host("flush", json!({}))?;
                Ok(json!({"retry_requested":true}))
            }
            "get_campus_status"
            | "save_campus_mapping"
            | "delete_campus_rule"
            | "save_campus_snapshot" => self.campus(kind, &p),
            "get_history_bounds" => self.db("history_bounds", json!({})),
            "get_music_insights" => self.music_insights(&p),
            "get_music" | "export_music" => self.music(kind, &p),
            "get_active_duration" | "get_app_usage" | "export_app_usage" => self.usage(kind, &p),
            "get_activity" => self.activity(&p),
            "get_statistics" => self.statistics(&p),
            "get_rankings" => self.rankings(&p),
            "get_ranking_status" => self.status("rankings"),
            "get_zen_day" => {
                let now = self.now()? / 60000;
                let floor = self.floor()?;
                let day = Buckets::new(1440, true, None)?.start(now)?;
                let options = json!({"from":day,"to":now+1});
                let totals = self.db("activity_counts", self.range(&options, 0, floor, false))?;
                let mut total = rows(&totals)?.first().cloned().unwrap_or_else(activity);
                for r in rows(&self.env["input"])? {
                    let m = int(r, "minute")?;
                    if m >= floor && m >= day && m <= now {
                        add(
                            &mut total,
                            text(r, "module")?,
                            text(r, "metric")?,
                            int(r, "value")?,
                        );
                    }
                }
                Ok(
                    json!({"day":day,"session":self.env["state"]["session"],"keys":self.env["state"]["keyboard_presses_session"].as_u64().unwrap_or(0),"clicks":self.env["state"]["mouse_clicks_session"].as_u64().unwrap_or(0),"day_keys":total["keyboard"].as_i64().unwrap_or(0),"day_clicks":total["mouse"].as_i64().unwrap_or(0)}),
                )
            }
            "get_usage_icon" => {
                let key = text(&p, "key")?;
                let mut path = String::new();
                for r in rows(&self.live("usage")?)? {
                    if r["key"] == key {
                        path = text(r, "path")?.into();
                        break;
                    }
                }
                if path.is_empty() {
                    path = self
                        .db("usage_icon_path", json!({"identity":key}))?
                        .as_str()
                        .ok_or("Invalid icon path")?
                        .into();
                }
                let icon = if self.env["config"]["usage_icons"].as_bool().unwrap_or(true) {
                    self.host("icon", json!({"path":path}))?
                } else {
                    json!("")
                };
                Ok(json!({"icon":icon}))
            }
            "get_ranking_icon" => {
                let source = text(&p, "source")?;
                let key = text(&p, "key")?;
                let cache = format!("{source}/{key}");
                let mut icon = self.host("cached_icon", json!({"cache":cache}))?;
                if icon.is_null() {
                    let mut path =
                        self.db("ranking_icon_path", json!({"source":source,"identity":key}))?;
                    for r in rows(&self.live("rankings")?)? {
                        if r["source"] == source && r["kind"] == "app" && r["key"] == key {
                            path = r["path"].clone();
                            break;
                        }
                    }
                    icon = self.host("icon", json!({"path":path,"cache":cache}))?;
                }
                Ok(json!({"icon":icon}))
            }
            "set_mihomo_secret" => {
                self.host("secret", p)?;
                Ok(json!({"saved":true}))
            }
            "clear_ranking_domains" => {
                if self.env["enabled"] == true {
                    return Err("ranking_pause_required".into());
                }
                self.db("clear_rankings", json!({"domains_only":true}))?;
                let retained: Vec<_> = rows(&self.env["unsaved_rankings"])?
                    .iter()
                    .filter(|r| r["kind"] != "domain")
                    .cloned()
                    .collect();
                self.host("clear_domains", json!({"retained":retained}))?;
                Ok(json!({"cleared":true}))
            }
            "get_network_calendar" | "get_monthly_traffic" => {
                let mut result = self.backend.monthly(
                    if kind == "get_network_calendar" {
                        "daily"
                    } else {
                        "query"
                    },
                    &p,
                )?;
                result["last_flush_ms"] = self.env["state"]["archive_flush_ms"]
                    .as_i64()
                    .unwrap_or(0)
                    .into();
                Ok(result)
            }
            "set_monitoring" => {
                let active = p["enabled"].as_bool().ok_or("Invalid monitoring state")?;
                if active && (self.env["quiescing"] == true || self.env["stopping"] == true) {
                    return Err("Exit is pending; cancel it before resuming monitoring".into());
                }
                if active
                    && self.env["state"]["input_error"]
                        .as_str()
                        .is_some_and(|s| !s.is_empty())
                {
                    return Err("Resolve input registration error before enabling capture".into());
                }
                self.host("monitor", json!({"active":active}))
            }
            "set_config" => {
                let mut next = self.env["config"].clone();
                for (k, v) in p.as_object().ok_or("Unknown setting or wrong value type")? {
                    let old = next.get(k).ok_or("Unknown setting or wrong value type")?;
                    let same = match (v, old) {
                        (Value::Null, Value::Null)
                        | (Value::Bool(_), Value::Bool(_))
                        | (Value::String(_), Value::String(_))
                        | (Value::Array(_), Value::Array(_))
                        | (Value::Object(_), Value::Object(_)) => true,
                        (Value::Number(a), Value::Number(b)) => a.is_f64() == b.is_f64(),
                        _ => false,
                    };
                    if !same {
                        return Err("Unknown setting or wrong value type".into());
                    }
                    next[k] = v.clone();
                }
                crate::settings::call("validate", &next)?;
                crate::settings::call(
                    "save",
                    &json!({"directory":self.env["directory"],"config":next}),
                )?;
                self.host("configure", json!({"config":next}))?;
                Ok(next)
            }
            "backup_database" | "cloud_snapshot" => self.backup(kind == "cloud_snapshot"),
            "export_csv" => self.export_csv(&p),
            "clear_data" => {
                if p["confirmation"] != "DELETE" {
                    return Err("Explicit DELETE confirmation required".into());
                }
                if self.env["enabled"] == true {
                    return Err("Pause monitoring before clearing data".into());
                }
                self.host("reset_input", json!({}))?;
                let directory = Path::new(text(self.env, "directory")?).join("pending");
                let mut sessions = vec![self.env["session"].clone()];
                for file in rows(&crate::pending::call(
                    "files",
                    &json!({"directory":directory.to_string_lossy()}),
                )?)? {
                    sessions.push(json!(
                        Path::new(file.as_str().ok_or("Invalid pending path")?)
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                    ));
                }
                self.db("clear", json!({"sessions":sessions}))?;
                self.backend.monthly("clear_if_open", &json!({}))?;
                for session in &sessions {
                    let _ = crate::pending::call(
                        "acknowledge",
                        &json!({"directory":directory.to_string_lossy(),"session":session}),
                    );
                }
                let session = format!(
                    "{}-{}-{}",
                    self.now()?,
                    int(self.env, "pid")?,
                    int(self.env, "generation")?
                );
                self.host("clear", json!({"session":session}))?;
                Ok(json!({"cleared":true}))
            }
            _ => Err("Unsupported message type".into()),
        }
    }
    fn backup(&mut self, temporary: bool) -> Answer {
        let data = Path::new(text(self.env, "directory")?);
        let base = if temporary {
            data.join("cloud/snapshots")
        } else {
            data.join("backups")
        };
        let folder = base.join(format!(
            "{}{}-{}",
            if temporary { "snapshot-" } else { "manual-" },
            self.now()?,
            uint(self.env, "tick")?
        ));
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let work = (|| -> Answer {
            self.db(
                "backup",
                json!({"destination":folder.join("monitor.db").to_string_lossy()}),
            )?;
            if data.join("network-months").exists() {
                for e in fs::read_dir(data.join("network-months")).map_err(|e| e.to_string())? {
                    let e = e.map_err(|e| e.to_string())?;
                    if !e.path().is_file() {
                        continue;
                    }
                    fs::create_dir_all(folder.join("network-months")).map_err(|e| e.to_string())?;
                    let destination = folder.join("network-months").join(e.file_name());
                    if e.path().extension().is_some_and(|e| e == "sqlite3") {
                        crate::database::Database::default().call("backup_file",&json!({"source":e.path().to_string_lossy(),"destination":destination.to_string_lossy()}))?;
                    } else if e.path().extension().is_some_and(|e| e == "json") {
                        fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(&destination)
                            .map_err(|e| e.to_string())?;
                        fs::copy(e.path(), destination).map_err(|e| e.to_string())?;
                    }
                }
            }
            let bytes =
                serde_json::to_vec_pretty(&self.env["config"]).map_err(|e| e.to_string())?;
            export(
                &folder,
                "config.json",
                &bytes,
                "Cannot backup configuration",
            )?;
            Ok(json!({"directory":folder.to_string_lossy(),"basis":"committed SQLite snapshots"}))
        })();
        if work.is_err()
            && temporary
            && let (Ok(folder), Ok(root)) = (
                fs::canonicalize(&folder),
                fs::canonicalize(data.join("cloud")),
            )
            && folder.parent() == Some(root.join("snapshots").as_path())
        {
            let _ = fs::remove_dir_all(folder);
        }
        work
    }
    fn export_csv(&mut self, p: &Value) -> Answer {
        let name = format!("pulsetrace-export-{}.csv", self.now()?);
        let report = self.statistics(&json!({"from":p["from"],"to":p["to"],"bucket":1}))?;
        let data = Path::new(text(self.env, "directory")?);
        let mut out = b"utc_minute,module,metric,value\r\n".to_vec();
        for r in rows(&report["rows"])? {
            out.extend_from_slice(
                format!(
                    "{},{},{},{}\r\n",
                    int(r, "minute")?,
                    text(r, "module")?,
                    text(r, "metric")?,
                    int(r, "value")?
                )
                .as_bytes(),
            );
        }
        export(data, &name, &out, "Export write failed")?;
        let protocol_name = format!("pulsetrace-ip-observation-{}.csv", self.now()?);
        let mut out=b"utc_minute,interface_id,ipv4_up_observed,ipv4_down_observed,ipv6_up_observed,ipv6_down_observed,source,basis,quality,accepted,rejected,events_lost,buffers_lost,reference_validated\r\n".to_vec();
        for r in rows(&report["protocol_samples"])? {
            let mut line = format!(
                "{},{}",
                int(r, "minute")?,
                csv(text(r, "interface_id")?, false, false)
            );
            for k in ["ipv4_up", "ipv4_down", "ipv6_up", "ipv6_down"] {
                line.push_str(&format!(",{}", int(r, k)?));
            }
            for k in ["source", "basis", "quality"] {
                line.push(',');
                line.push_str(&csv(text(r, k)?, false, false));
            }
            for k in ["accepted", "rejected", "events_lost", "buffers_lost"] {
                line.push_str(&format!(",{}", int(r, k)?));
            }
            line.push_str(",false\r\n");
            out.extend_from_slice(line.as_bytes());
        }
        export(
            data,
            &protocol_name,
            &out,
            "Protocol quality export write failed",
        )?;
        Ok(json!({"file":name,"protocol_file":protocol_name}))
    }
    fn host(&mut self, op: &str, p: Value) -> Answer {
        self.backend.host(op, &p)
    }
    fn db(&mut self, op: &str, p: Value) -> Answer {
        self.backend.db(op, &p)
    }
    fn now(&self) -> Result<i64, String> {
        int(self.env, "now_ms")
    }
    fn floor(&self) -> Result<i64, String> {
        Ok(self.now()? / 60000 - 119)
    }
    fn range(&self, p: &Value, bucket: i64, floor: i64, local: bool) -> Value {
        json!({"from":p["from"],"to":p["to"],"bucket":bucket,"floor":floor,"exclude":self.env["session"],"local":local})
    }
    fn live(&mut self, kind: &str) -> Answer {
        self.host("rows", json!({"kind":kind}))
    }
    fn status(&mut self, kind: &str) -> Answer {
        self.host("status", json!({"kind":kind}))
    }
    fn tail(&self, live: &Value) -> Result<i64, String> {
        let mut floor = self.floor()?;
        for row in rows(live)? {
            floor = floor.min(int(row, "minute")?)
        }
        Ok(floor)
    }
    fn activity(&mut self, p: &Value) -> Answer {
        let (from, to) = (int(p, "from")?, int(p, "to")?);
        let view = text(p, "view")?;
        let metric = p["metric"].as_str().unwrap_or("");
        let local = p["time_zone"] == "local";
        let width = match view {
            "year" => 1440,
            "rhythm" => 60,
            _ => 0,
        };
        let mut buckets = Buckets::new(width.max(1), local, None)?;
        if metric == "active" || metric == "music" {
            let music = metric == "music";
            if music && self.env["config"]["music_enabled"] != true {
                return Ok(json!({"rows":[]}));
            }
            let live = self.live(if music { "music" } else { "usage" })?;
            let floor = self.tail(&live)?;
            let mut range = self.range(p, 1440, floor, local);
            range["music"] = json!(music);
            let mut days = BTreeMap::new();
            for row in rows(&self.db("activity_duration", range)?)? {
                days.insert(int(row, "minute")?, int(row, "value")?);
            }
            for r in rows(&live)? {
                let m = int(r, "minute")?;
                if m >= from && m < to {
                    let bin = days.entry(buckets.start(m)?).or_insert(0i64);
                    *bin = bin.wrapping_add(int(r, if music { "played_ms" } else { "active_ms" })?);
                }
            }
            return Ok(
                json!({"rows":days.into_iter().map(|(minute,value)|json!({"minute":minute,"value":value})).collect::<Vec<_>>()}),
            );
        }
        let floor = self.floor()?;
        let mut totals = BTreeMap::new();
        for row in rows(&self.db("activity_counts", self.range(p, width, floor, local))?)? {
            let mut row = row.clone();
            let m = int(&row, "minute")?;
            fields(&mut row)?.remove("minute");
            totals.insert(m, row);
        }
        for live in [&self.env["input"], &self.env["network_rows"]] {
            for r in rows(live)? {
                let minute = int(r, "minute")?;
                if minute >= floor && minute >= from && minute < to {
                    let key = if width == 0 {
                        0
                    } else {
                        buckets.start(minute)?
                    };
                    add(
                        totals.entry(key).or_insert_with(activity),
                        text(r, "module")?,
                        text(r, "metric")?,
                        int(r, "value")?,
                    );
                }
            }
        }
        if view == "summary" {
            return Ok(json!({"totals":totals.entry(0).or_insert_with(activity)}));
        }
        let mut result = Vec::new();
        for (minute, bin) in totals {
            let value = if view == "rhythm" {
                if !bin["keyboard"].is_null()
                    || !bin["mouse"].is_null()
                    || bin["coverage"].as_i64().unwrap_or(0) > 0
                {
                    Some(
                        bin["keyboard"]
                            .as_i64()
                            .unwrap_or(0)
                            .wrapping_add(bin["mouse"].as_i64().unwrap_or(0)),
                    )
                } else {
                    None
                }
            } else if metric == "network" {
                bin["network"].as_i64()
            } else {
                bin[if metric == "keyboard" {
                    "keyboard"
                } else {
                    "mouse"
                }]
                .as_i64()
                .or_else(|| {
                    if bin["coverage"].as_i64().unwrap_or(0) > 0 {
                        Some(0)
                    } else {
                        None
                    }
                })
            };
            if let Some(value) = value {
                result.push(json!({"minute":minute,"value":value}));
            }
        }
        Ok(json!({"rows":result}))
    }
    fn statistics(&mut self, p: &Value) -> Answer {
        let (from, to, floor) = (int(p, "from")?, int(p, "to")?, self.floor()?);
        let width = p["bucket"].as_i64().unwrap_or(1);
        let local = p["time_zone"] == "local";
        let mut buckets = Buckets::new(width, local, None)?;
        let historical = self.db("query", self.range(p, width, floor, local))?;
        let mut values = BTreeMap::new();
        for r in rows(&historical)? {
            let k = (
                int(r, "minute")?,
                text(r, "module")?.to_owned(),
                text(r, "metric")?.to_owned(),
            );
            let value = values.entry(k).or_insert(0i64);
            *value = value.wrapping_add(int(r, "value")?);
        }
        for live in [&self.env["input"], &self.env["network_rows"]] {
            for r in rows(live)? {
                let m = int(r, "minute")?;
                if m >= floor && m >= from && m < to {
                    let k = (
                        buckets.start(m)?,
                        text(r, "module")?.to_owned(),
                        text(r, "metric")?.to_owned(),
                    );
                    let value = values.entry(k).or_insert(0i64);
                    *value = value.wrapping_add(int(r, "value")?);
                }
            }
        }
        let values:Vec<_>=values.into_iter().map(|((minute,module,metric),value)|json!({"minute":minute,"module":module,"metric":metric,"value":value})).collect();
        let mut events = self.db("network_events", json!({"from":from,"to":to}))?;
        for e in rows(&self.env["network_events"])? {
            let ms = int(e, "observed_ms")?;
            if ms >= from * 60000 && ms < to * 60000 {
                events
                    .as_array_mut()
                    .ok_or("Invalid events")?
                    .push(e.clone());
            }
        }
        let historical = self.db("protocol_samples", self.range(p, width, floor, local))?;
        let key = |r: &Value| -> Result<(i64, String, String, String), String> {
            Ok((
                int(r, "minute")?,
                text(r, "interface_id")?.into(),
                text(r, "source")?.into(),
                text(r, "basis")?.into(),
            ))
        };
        let mut live = BTreeMap::new();
        for r in rows(&self.env["network_rows"])? {
            if let Some(p) = r.get("ip_record") {
                let m = int(p, "minute")?;
                if m >= floor && m >= from && m < to {
                    live.insert(key(p)?, p.clone());
                }
            }
        }
        let mut grouped: BTreeMap<_, Value> = BTreeMap::new();
        let mut merge = |r: Value| -> Result<(), String> {
            let k = key(&r)?;
            if let Some(old) = grouped.get_mut(&k) {
                for k in [
                    "ipv4_up",
                    "ipv4_down",
                    "ipv6_up",
                    "ipv6_down",
                    "accepted",
                    "rejected",
                    "unsupported",
                ] {
                    old[k] = json!(uint(old, k)?.wrapping_add(uint(&r, k)?));
                }
                for k in ["events_lost", "buffers_lost"] {
                    old[k] = json!(uint(old, k)?.max(uint(&r, k)?));
                }
                if r["quality"] == "incomplete_observation" {
                    old["quality"] = json!("incomplete_observation");
                }
            } else {
                grouped.insert(k, r);
            }
            Ok(())
        };
        for r in rows(&historical)? {
            merge(r.clone())?
        }
        for (_, mut r) in live {
            r["minute"] = json!(buckets.start(int(&r, "minute")?)?);
            merge(r)?;
        }
        Ok(
            json!({"rows":values,"network_events":events,"protocol_samples":grouped.into_values().collect::<Vec<_>>(),"legacy_protocol_split":"unknown","from":from,"to":to,"time_zone":if local{"local"}else{"UTC"},"freshness":"实时聚合快照 + SQLite 历史；快照约 1 秒更新"}),
        )
    }
    fn music_insights(&mut self, p: &Value) -> Answer {
        if self.env["config"]["music_enabled"] != true {
            return Ok(json!({"leaderboard":[],"soundtracks":[],"trend":[]}));
        }
        let (from, to, floor) = (int(p, "from")?, int(p, "to")?, self.floor()?);
        let music = self.live("music")?;
        let usage = self.live("usage")?;
        let mut input = BTreeMap::new();
        for r in rows(&self.env["input"])? {
            let m = int(r, "minute")?;
            if m >= floor
                && m >= from
                && m < to
                && (r["module"] == "keyboard" || r["module"] == "coverage")
            {
                add(
                    input.entry(m).or_insert_with(activity),
                    text(r, "module")?,
                    text(r, "metric")?,
                    int(r, "value")?,
                );
            }
        }
        let mut music_rows = Vec::new();
        for r in rows(&music)? {
            let m = int(r, "minute")?;
            if m >= from && m < to {
                music_rows.push(r.clone());
            }
        }
        let mut usage_rows = Vec::new();
        for r in rows(&usage)? {
            let m = int(r, "minute")?;
            if m >= from && m < to {
                usage_rows.push(json!({"minute":m,"key":r["key"],"name":r["name"],"foreground_ms":r["foreground_ms"]}));
            }
        }
        let live = json!({"session":self.env["session"],"input_floor":floor,"music_floor":self.tail(&music)?,"usage_floor":self.tail(&usage)?,"music":music_rows,"usage":usage_rows,"input":input.iter().map(|(m,b)|json!([m,b["keyboard"].as_i64().unwrap_or(0),b["coverage"].as_i64().unwrap_or(0).clamp(0,60000)])).collect::<Vec<_>>()});
        let mut result = self.db("music_insights", json!({"options":p,"live":live}))?;
        result["trend"] = json!([]);
        let width = int(p, "bucket")?;
        let local = p["time_zone"] == "local";
        if from > 0
            && width < 1440
            && to - from <= 26 * 60
            && (!rows(&result["leaderboard"])?.is_empty()
                || !rows(&result["soundtracks"])?.is_empty())
        {
            let mut days = Buckets::new(1440, local, None)?;
            let mut buckets = Buckets::new(width, local, None)?;
            if days.start(from)? == days.start(to - 1)? {
                let mut samples = BTreeMap::new();
                for r in rows(&self.db("activity_counts", self.range(p, width, floor, local))?)? {
                    samples.insert(int(r, "minute")?, r.clone());
                }
                for (minute, sample) in input {
                    let bin = samples
                        .entry(buckets.start(minute)?)
                        .or_insert_with(activity);
                    if let Some(n) = sample["keyboard"].as_i64() {
                        add(bin, "keyboard", "", n)
                    }
                    if let Some(n) = sample["coverage"].as_i64() {
                        add(bin, "coverage", "observed_ms", n)
                    }
                }
                result["trend"]=json!(samples.into_iter().filter_map(|(minute,bin)|if !bin["keyboard"].is_null()||bin["coverage"].as_i64().unwrap_or(0)>0{Some(json!({"minute":minute,"presses":bin["keyboard"].as_i64().unwrap_or(0)}))}else{None}).collect::<Vec<_>>());
            }
        }
        Ok(result)
    }
    fn music(&mut self, kind: &str, p: &Value) -> Answer {
        let (from, to) = (int(p, "from")?, int(p, "to")?);
        let live = self.live("music")?;
        let mut values = self.db("music", self.range(p, 1, self.tail(&live)?, false))?;
        for r in rows(&live)? {
            let m = int(r, "minute")?;
            if m >= from && m < to {
                values
                    .as_array_mut()
                    .ok_or("Invalid music rows")?
                    .push(r.clone());
            }
        }
        if kind == "export_music" {
            let name = format!("pulsetrace-music-{}.csv", self.now()?);
            let mut bytes=b"\xef\xbb\xbfutc_minute,player,title,artist,album,duration_ms,detected_played_ms,qualified_plays\r\n".to_vec();
            for r in rows(&values)? {
                bytes.extend_from_slice(
                    format!(
                        "{},{},{},{},{},{},{},{}\r\n",
                        int(r, "minute")?,
                        csv(text(r, "player")?, true, true),
                        csv(text(r, "title")?, true, true),
                        csv(text(r, "artist")?, true, true),
                        csv(text(r, "album")?, true, true),
                        int(r, "duration_ms")?,
                        int(r, "played_ms")?,
                        int(r, "plays")?
                    )
                    .as_bytes(),
                );
            }
            export(
                Path::new(text(self.env, "directory")?),
                &name,
                &bytes,
                "Music export failed",
            )?;
            return Ok(json!({"file":name}));
        }
        Ok(json!({"rows":values,"status":self.status("music")?,"precision":"minute"}))
    }
    fn usage(&mut self, kind: &str, p: &Value) -> Answer {
        let (from, to) = (int(p, "from")?, int(p, "to")?);
        let live = self.live("usage")?;
        let floor = self.tail(&live)?;
        if kind == "get_active_duration" {
            let mut duration = self.db("active_duration", self.range(p, 1, floor, false))?;
            for r in rows(&live)? {
                let m = int(r, "minute")?;
                if m >= from && m < to {
                    duration = json!(
                        duration
                            .as_i64()
                            .unwrap_or(0)
                            .wrapping_add(int(r, "active_ms")?)
                    );
                }
            }
            return Ok(json!({"active_ms":duration}));
        }
        let width = if kind == "export_app_usage" {
            1
        } else {
            p["bucket"].as_i64().unwrap_or(1)
        };
        let local = kind == "get_app_usage" && p["time_zone"] == "local";
        let mut buckets = Buckets::new(width, local, None)?;
        let mut values = self.db("usage", self.range(p, width, floor, local))?;
        for r in rows(&live)? {
            let m = int(r, "minute")?;
            if m >= from && m < to {
                let mut r = r.clone();
                r["minute"] = json!(buckets.start(m)?);
                values.as_array_mut().ok_or("Invalid usage rows")?.push(r);
            }
        }
        if kind == "export_app_usage" {
            let name = format!("pulsetrace-app-usage-{}.csv", self.now()?);
            let mut bytes = b"utc_minute,application,name,foreground_ms,active_ms\r\n".to_vec();
            for r in rows(&values)? {
                bytes.extend_from_slice(
                    format!(
                        "{},{},{},{},{}\r\n",
                        int(r, "minute")?,
                        csv(text(r, "key")?, true, false),
                        csv(text(r, "name")?, true, false),
                        int(r, "foreground_ms")?,
                        int(r, "active_ms")?
                    )
                    .as_bytes(),
                );
            }
            export(
                Path::new(text(self.env, "directory")?),
                &name,
                &bytes,
                "Usage export failed",
            )?;
            return Ok(json!({"file":name}));
        }
        let mut grouped: BTreeMap<_, Value> = BTreeMap::new();
        for r in rows(&values)? {
            let key = (int(r, "minute")?, text(r, "key")?.to_owned());
            if let Some(bin) = grouped.get_mut(&key) {
                for k in ["foreground_ms", "active_ms"] {
                    bin[k] = json!(uint(bin, k)?.wrapping_add(uint(r, k)?));
                }
            } else {
                grouped.insert(key, r.clone());
            }
        }
        Ok(
            json!({"rows":grouped.into_values().collect::<Vec<_>>(),"status":self.status("usage")?,"precision":"minute"}),
        )
    }
    fn rankings(&mut self, p: &Value) -> Answer {
        let (from, to, family) = (int(p, "from")?, int(p, "to")?, int(p, "family")?);
        let source = text(p, "source")?;
        let kind = text(p, "kind")?;
        let live = self.live("rankings")?;
        let mut range = self.range(p, 1, self.tail(&live)?, false);
        range["source"] = json!(source);
        range["kind"] = json!(kind);
        let mut values = self.db("rankings", range)?;
        for r in rows(&live)? {
            let m = int(r, "minute")?;
            if r["source"] == source && r["kind"] == kind && m >= from && m < to {
                values
                    .as_array_mut()
                    .ok_or("Invalid ranking rows")?
                    .push(r.clone());
            }
        }
        let mut grouped: BTreeMap<String, Value> = BTreeMap::new();
        let mut flags = 0u64;
        for r in rows(&values)? {
            if family != 0 && int(r, "family")? != family {
                continue;
            }
            let key = text(r, "key")?.to_owned();
            let bin = grouped.entry(key).or_insert_with(|| {
                let mut bin = r.clone();
                if let Some(o) = bin.as_object_mut() {
                    o.remove("minute");
                }
                for k in [
                    "upload",
                    "download",
                    "quality",
                    "ipv4_up",
                    "ipv4_down",
                    "ipv6_up",
                    "ipv6_down",
                    "unknown_family_bytes",
                ] {
                    bin[k] = json!(0u64);
                }
                bin["up_bps"] = Value::Null;
                bin["down_bps"] = Value::Null;
                bin
            });
            for k in ["upload", "download"] {
                bin[k] = json!(uint(bin, k)?.wrapping_add(uint(r, k)?));
            }
            let prefix = match int(r, "family")? {
                4 => "ipv4_",
                6 => "ipv6_",
                _ => "",
            };
            if prefix.is_empty() {
                bin["unknown_family_bytes"] = json!(
                    uint(bin, "unknown_family_bytes")?
                        .wrapping_add(uint(r, "upload")?)
                        .wrapping_add(uint(r, "download")?)
                );
            } else {
                for (direction, field) in [("up", "upload"), ("down", "download")] {
                    let key = format!("{prefix}{direction}");
                    bin[&key] = json!(uint(bin, &key)?.wrapping_add(uint(r, field)?));
                }
            }
            let quality = uint(r, "quality")?;
            bin["quality"] = json!(uint(bin, "quality")? | quality);
            flags |= quality;
        }
        for rate in rows(&self.host("rates", json!({}))?)? {
            if rate["source"] == source
                && rate["kind"] == kind
                && (family == 0 || int(rate, "family")? == family)
                && let Some(bin) = grouped.get_mut(text(rate, "key")?)
            {
                for k in ["up_bps", "down_bps"] {
                    bin[k] = json!(
                        bin[k].as_f64().unwrap_or(0.0)
                            + rate[k].as_f64().ok_or("Invalid ranking rate")?
                    );
                }
            }
        }
        let mut result = Vec::new();
        for (_, mut r) in grouped {
            r["family"] = json!(family);
            r["total"] = json!(uint(&r, "upload")?.wrapping_add(uint(&r, "download")?));
            result.push(r);
        }
        Ok(
            json!({"rows":result,"status":self.status("rankings")?,"source":source,"basis":if source=="mihomo"{"connection_payload_counters"}else{"etw_reported_size"},"quality_flags":flags,"reference_validated":false,"sources_additive":false,"time_basis":if source=="mihomo"{"sample_end_minute"}else{"event_minute"}}),
        )
    }
}
pub fn execute<B: Backend>(env: &Value, request: &Value, backend: &mut B) -> Answer {
    Command { env, backend }.run(request)
}
