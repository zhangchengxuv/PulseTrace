use crate::{
    database::Database,
    models::Answer,
    native_files::atomic_write,
    statistics::{DynamicZone, SystemTime},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::{SystemTime as Clock, UNIX_EPOCH},
};
fn now() -> i64 {
    Clock::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn io(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn read(p: &Path) -> Answer {
    serde_json::from_slice(&fs::read(p).map_err(io)?).map_err(io)
}
fn write(p: &Path, v: &Value) -> Result<(), String> {
    let mut bytes = serde_json::to_vec_pretty(v).map_err(io)?;
    bytes.push(b'\n');
    atomic_write(
        p,
        &bytes,
        "Cannot stage monthly traffic file",
        "Cannot flush monthly traffic file",
        "Cannot publish monthly traffic file",
    )
}
fn valid(s: &str) -> bool {
    s.len() == 7
        && s.as_bytes()[4] == b'-'
        && s.bytes()
            .enumerate()
            .all(|(i, c)| i == 4 || c.is_ascii_digit())
        && &s[..4] >= "1970"
        && &s[..4] <= "9999"
        && &s[5..] >= "01"
        && &s[5..] <= "12"
}
fn database(p: &Path) -> Result<Database, String> {
    let mut db = Database::default();
    db.call("open", &json!({"file":p.to_string_lossy()}))?;
    Ok(db)
}
#[derive(Default)]
pub struct Monthly {
    directory: PathBuf,
    zone: DynamicZone,
    recovery: Option<(String, Database)>,
}
impl Monthly {
    fn open(&mut self, path: &str) -> Result<(), String> {
        self.directory = std::path::absolute(path).map_err(io)?;
        fs::create_dir_all(&self.directory).map_err(io)?;
        let current = DynamicZone::current().map_err(|_| "Cannot determine calendar timezone")?;
        let p = self.directory.join("calendar.json");
        self.zone = if let Ok(bytes) = fs::read(&p) {
            let cfg: Value = serde_json::from_slice(&bytes).map_err(io)?;
            DynamicZone::named(
                cfg["windows_timezone"]
                    .as_str()
                    .ok_or("Invalid archive timezone")?,
            )?
        } else {
            if current.name().is_empty() {
                return Err("No named Windows timezone for monthly archive".into());
            }
            write(
                &p,
                &json!({"format_version":1,"windows_timezone":current.name()}),
            )?;
            current
        };
        Ok(())
    }
    fn month(&self, minute: i64) -> Result<String, String> {
        if !(0..=253402300799 / 60).contains(&minute) {
            return Err("Invalid archive UTC minute".into());
        }
        let d = self
            .zone
            .civil(minute)
            .map_err(|_| "Cannot convert monthly calendar boundary")?;
        Ok(format!("{:04}-{:02}", d.year, d.month))
    }
    fn batches(&self, rows: &Value) -> Result<BTreeMap<String, Value>, String> {
        let mut batches = BTreeMap::new();
        for r in rows.as_array().ok_or("Invalid archive rows")? {
            let metric = r["metric"].as_str().unwrap_or("");
            if r.get("ip_record").is_none()
                && !(r["module"] == "network"
                    && (metric == "interface_upload_bytes"
                        || metric == "interface_download_bytes"
                        || metric.starts_with("bytes/")))
            {
                continue;
            }
            let month = self.month(r["minute"].as_i64().ok_or("Invalid archive minute")?)?;
            batches
                .entry(month)
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .ok_or("Invalid archive batch")?
                .push(r.clone());
        }
        Ok(batches)
    }
    fn months(&self) -> Result<BTreeSet<String>, String> {
        let mut months = BTreeSet::new();
        for entry in fs::read_dir(&self.directory).map_err(io)? {
            let p = entry.map_err(io)?.path();
            let stem = p.file_stem().unwrap_or_default().to_string_lossy();
            if p.extension().is_some_and(|v| v == "sqlite3") && valid(&stem) {
                months.insert(stem.into_owned());
            }
        }
        Ok(months)
    }
    fn publish(&self, month: &str) -> Result<(), String> {
        let mut db = database(&self.directory.join(format!("{month}.sqlite3")))?;
        let mut v = db.call("traffic_summary", &json!({"from":0,"to":i64::MAX}))?;
        v["month"] = json!(month);
        v["windows_timezone"] = json!(self.zone.name());
        v["format_version"] = json!(2);
        v["updated_ms"] = json!(now());
        v["database_file"] = json!(
            self.directory
                .join(format!("{month}.sqlite3"))
                .to_string_lossy()
        );
        v["summary_file"] = json!(
            self.directory
                .join(format!("{month}.json"))
                .to_string_lossy()
        );
        v["scope"] = json!(
            "Monitoring-enabled intervals on the selected interface; totals are interface octets, family values are incomplete/unverified IP observations; not campus billing."
        );
        write(&self.directory.join(format!("{month}.json")), &v)
    }
    fn save(&mut self, session: &str, rows: &Value, recover: bool) -> Result<(), String> {
        for (key, batch) in self.batches(rows)? {
            if recover {
                if self.recovery.as_ref().is_none_or(|v| v.0 != key) {
                    self.recovery = None;
                    self.recovery = Some((
                        key.clone(),
                        database(&self.directory.join(format!("{key}.sqlite3")))?,
                    ));
                }
                self.recovery
                    .as_mut()
                    .ok_or("Archive writer unavailable")?
                    .1
                    .call("save", &json!({"session":session,"rows":batch,"events":[]}))?;
            } else {
                {
                    let mut db = database(&self.directory.join(format!("{key}.sqlite3")))?;
                    db.call("save", &json!({"session":session,"rows":batch,"events":[]}))?;
                }
                self.publish(&key)?;
            }
        }
        Ok(())
    }
    fn requested(&self, p: &Value, all: bool) -> Result<String, String> {
        let month = p["month"].as_str().unwrap_or("");
        let month = if month.is_empty() {
            self.month(now() / 60000)?
        } else {
            month.into()
        };
        if !(valid(&month) || all && month == "all") {
            return Err("Invalid calendar month".into());
        }
        Ok(month)
    }
    fn query(&self, p: &Value) -> Answer {
        let month = self.requested(p, true)?;
        let months = self.months()?;
        let mut totals = json!({"upload_bytes":0,"download_bytes":0,"ipv4_up":0,"ipv4_down":0,"ipv6_up":0,"ipv6_down":0,"accepted":0,"rejected":0,"unsupported":0,"events_lost":0,"buffers_lost":0,"has_totals":false,"has_ip":false,"quality":"no_data","reference_validated":false});
        let mut identities = BTreeSet::new();
        let mut incompatible = false;
        for key in &months {
            if month != "all" && *key != month {
                continue;
            }
            let path = self.directory.join(format!("{key}.json"));
            if !path.exists() {
                self.publish(key)?
            }
            let mut t = read(&path)?;
            if t["format_version"].as_i64().unwrap_or(0) < 2 {
                self.publish(key)?;
                t = read(&path)?;
            }
            for k in [
                "upload_bytes",
                "download_bytes",
                "accepted",
                "rejected",
                "unsupported",
            ] {
                totals[k] = json!(
                    totals[k]
                        .as_i64()
                        .ok_or("Invalid monthly total")?
                        .wrapping_add(t[k].as_i64().ok_or("Invalid monthly total")?)
                );
            }
            if t["has_ip"].as_bool().ok_or("Invalid monthly quality")? {
                identities.insert((
                    t["source"]
                        .as_str()
                        .ok_or("Invalid archive source")?
                        .to_owned(),
                    t["basis"]
                        .as_str()
                        .ok_or("Invalid archive basis")?
                        .to_owned(),
                ));
                for k in ["ipv4_up", "ipv4_down", "ipv6_up", "ipv6_down"] {
                    totals[k] = json!(
                        totals[k]
                            .as_i64()
                            .ok_or("Invalid monthly bytes")?
                            .wrapping_add(t[k].as_i64().ok_or("Invalid monthly bytes")?)
                    );
                }
            } else if t["accepted"].as_i64().ok_or("Invalid monthly count")? > 0 {
                incompatible = true
            }
            for k in ["events_lost", "buffers_lost"] {
                totals[k] = json!(
                    totals[k]
                        .as_i64()
                        .ok_or("Invalid monthly loss")?
                        .max(t[k].as_i64().ok_or("Invalid monthly loss")?)
                );
            }
            for k in ["has_totals", "has_ip"] {
                totals[k] = json!(
                    totals[k].as_bool().ok_or("Invalid monthly flag")?
                        || t[k].as_bool().ok_or("Invalid monthly flag")?
                );
            }
            if t["quality"] == "incomplete_observation" {
                totals["quality"] = json!("incomplete_observation");
            }
        }
        if totals["quality"] != "incomplete_observation" && totals["has_ip"] == true {
            totals["quality"] = json!("observed_unverified_reference");
        }
        if incompatible || identities.len() > 1 {
            totals["has_ip"] = json!(false);
            totals["quality"] = json!("incomparable_bases");
            for k in ["ipv4_up", "ipv4_down", "ipv6_up", "ipv6_down"] {
                totals[k] = Value::Null;
            }
        }
        Ok(
            json!({"month":month,"months":months,"directory":self.directory.to_string_lossy(),"windows_timezone":self.zone.name(),"persisted_only":true,"totals":totals,"database_file":if month=="all"{self.directory.clone()}else{self.directory.join(format!("{month}.sqlite3"))}.to_string_lossy(),"summary_file":if month=="all"{self.directory.clone()}else{self.directory.join(format!("{month}.json"))}.to_string_lossy()}),
        )
    }
    fn daily(&self, p: &Value) -> Answer {
        let month = self.requested(p, false)?;
        let y = month[..4].parse::<u16>().map_err(io)?;
        let m = month[5..].parse::<u16>().map_err(io)?;
        let count = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m as usize - 1]
            + i32::from(
                m == 2 && y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400)),
            );
        let boundary = |day: i32| {
            let (year, mon, day) = if day > count {
                if m == 12 {
                    (y + 1, 1, 1)
                } else {
                    (y, m + 1, 1)
                }
            } else {
                (y, m, day as u16)
            };
            self.zone
                .utc_minute(SystemTime {
                    year,
                    month: mon,
                    day,
                    ..SystemTime::default()
                })
                .map_err(|_| "Cannot convert daily archive boundary".to_owned())
        };
        let file = self.directory.join(format!("{month}.sqlite3"));
        let mut db = if file.exists() {
            Some(database(&file)?)
        } else {
            None
        };
        let mut days = Vec::new();
        for day in 1..=count {
            let from = boundary(day)?;
            let to = boundary(day + 1)?;
            let mut v = if let Some(db) = db.as_mut() {
                db.call("traffic_summary", &json!({"from":from,"to":to}))?
            } else {
                json!({"has_totals":false,"has_ip":false,"quality":"no_data"})
            };
            v["date"] = json!(format!("{month}-{day:02}"));
            v["from"] = json!(from);
            v["to"] = json!(to);
            v["expected_minutes"] = json!(to - from);
            days.push(v);
        }
        Ok(
            json!({"month":month,"days":days,"windows_timezone":self.zone.name(),"persisted_only":true,"sources_additive":false,"reference_validated":false}),
        )
    }
    pub fn call(&mut self, op: &str, p: &Value) -> Answer {
        match op {
            "open" => {
                self.open(p["directory"].as_str().ok_or("Invalid archive directory")?)?;
                Ok(Value::Null)
            }
            "month" => Ok(json!(
                self.month(p["minute"].as_i64().ok_or("Invalid archive minute")?)?
            )),
            "save" | "recover_feed" => {
                self.save(
                    p["session"].as_str().ok_or("Invalid archive session")?,
                    &p["rows"],
                    op == "recover_feed",
                )?;
                Ok(Value::Null)
            }
            "recover_begin" => {
                self.recovery = None;
                Ok(Value::Null)
            }
            "recover_end" => {
                self.recovery = None;
                for key in self.months()? {
                    self.publish(&key)?
                }
                Ok(Value::Null)
            }
            "recover_abort" => {
                self.recovery = None;
                Ok(Value::Null)
            }
            "query" => self.query(p),
            "daily" => self.daily(p),
            "clear" => {
                self.recovery = None;
                for e in fs::read_dir(&self.directory).map_err(io)? {
                    let p = e.map_err(io)?.path();
                    let name = p.file_name().unwrap_or_default().to_string_lossy();
                    if name.len() >= 7
                        && name.is_char_boundary(7)
                        && valid(&name[..7])
                        && [
                            ".sqlite3",
                            ".sqlite3-wal",
                            ".sqlite3-shm",
                            ".json",
                            ".json.tmp",
                        ]
                        .contains(&&name[7..])
                    {
                        fs::remove_file(p).map_err(io)?;
                    }
                }
                Ok(Value::Null)
            }
            _ => Err("Unknown monthly archive operation".into()),
        }
    }
}
