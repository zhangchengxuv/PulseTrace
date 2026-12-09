use crate::{
    cloud_crypto::{self, identity, protect, sha256, wipe},
    database::Database,
    models::Answer,
    native_files::publish_file,
    sqlite::Connection,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub const LIMIT: usize = 128 * 1024 * 1024;
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn read(p: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let mut file = fs::File::open(p).map_err(|_| "CLOUD_FILE_SIZE_OR_READ_FAILED")?;
    let size = file
        .metadata()
        .map_err(|_| "CLOUD_FILE_SIZE_OR_READ_FAILED")?
        .len();
    if size > limit as u64 {
        return Err("CLOUD_FILE_SIZE_OR_READ_FAILED".into());
    }
    let mut out = Vec::with_capacity(size as usize);
    Read::by_ref(&mut file)
        .take(limit as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|_| "CLOUD_FILE_READ_FAILED")?;
    if out.len() != size as usize {
        return Err("CLOUD_FILE_READ_FAILED".into());
    }
    Ok(out)
}
pub fn write(p: &Path, bytes: &[u8], replace: bool) -> Result<(), String> {
    fs::create_dir_all(p.parent().ok_or("CLOUD_FILE_WRITE_FAILED")?).map_err(err)?;
    let mut temp = p.as_os_str().to_owned();
    temp.push(format!(".tmp-{}", identity()?));
    let temp = PathBuf::from(temp);
    let work = (|| {
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        publish_file(&temp, p, replace)
    })();
    if work.is_err() {
        let _ = fs::remove_file(temp);
        return Err("CLOUD_FILE_WRITE_FAILED".into());
    }
    Ok(())
}
pub fn json_read(p: &Path) -> Answer {
    serde_json::from_slice(&read(p, 2 * 1024 * 1024)?).map_err(err)
}
pub fn json_write(p: &Path, v: &Value) -> Result<(), String> {
    write(p, &serde_json::to_vec_pretty(v).map_err(err)?, true)
}
pub fn credentials(p: &Path) -> Answer {
    if !p.exists() {
        return Ok(json!({}));
    }
    let mut bytes = protect(&read(p, 16384)?, false)?;
    let result = serde_json::from_slice(&bytes).map_err(err);
    wipe(&mut bytes);
    result
}
pub fn token(s: &str) -> bool {
    s.len() == 32
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub fn safe_file(s: &str) -> bool {
    if ["monitor.db", "config.json", "network-months/calendar.json"].contains(&s) {
        return true;
    }
    let Some(s) = s.strip_prefix("network-months/") else {
        return false;
    };
    let Some(s) = s
        .strip_suffix(".sqlite3")
        .or_else(|| s.strip_suffix(".json"))
    else {
        return false;
    };
    s.len() == 7
        && s.as_bytes()[4] == b'-'
        && s.bytes()
            .enumerate()
            .all(|(i, c)| i == 4 || c.is_ascii_digit())
}
pub fn validate_database(p: &Path, main: bool) -> Result<(), String> {
    (|| -> Result<(), String> {
        let db = Connection::open(&p.to_string_lossy(), 1).map_err(|_| "CLOUD_DATABASE_INVALID")?;
        let _ = db.exec("PRAGMA trusted_schema=OFF");
        let scalar = |sql: &str| -> Result<String, String> {
            let s = db.prepare(sql).map_err(|_| "CLOUD_DATABASE_INVALID")?;
            if s.step().map_err(|_| "CLOUD_DATABASE_INVALID")? {
                let row = s.row()?;
                Ok(if let Some(text) = row[0].as_str() {
                    text.into()
                } else {
                    row[0].to_string()
                })
            } else {
                Ok(String::new())
            }
        };
        if scalar("PRAGMA quick_check")? != "ok" {
            return Err("CLOUD_DATABASE_INVALID".into());
        }
        let version = scalar("PRAGMA user_version")?
            .parse::<i64>()
            .map_err(|_| "CLOUD_DATABASE_INVALID")?;
        if version < 0 || version > if main { 9 } else { 1 } {
            return Err("CLOUD_DATABASE_NEWER_VERSION".into());
        }
        if main
            && scalar("SELECT count(*) FROM sqlite_master WHERE type='table' AND name='counts'")?
                != "1"
        {
            return Err("CLOUD_DATABASE_INVALID".into());
        }
        Ok(())
    })()
}
pub fn clean_config(cfg: &Value) -> Answer {
    if !cfg.is_object() {
        return Err("CLOUD_CONFIG_INVALID".into());
    }
    let mut v = json!({"config_version":1});
    for k in "theme language retention_days flush_seconds close_to_tray capture_on_launch taskbar_font taskbar_font_size taskbar_unit taskbar_precision taskbar_upload_color taskbar_download_color taskbar_offset_x taskbar_offset_y taskbar_mode taskbar_monitor taskbar_background music_enabled music_qq music_netease music_threshold_seconds usage_enabled usage_idle_seconds usage_icons usage_retention_days update_channel update_source check_updates_on_start campus_traffic_radix campus_unit_price campus_price_unit campus_price_basis campus_linear_tariff".split_whitespace(){if let Some(val)=cfg.get(k){v[k]=val.clone();}}
    Ok(v)
}
fn manifest(bytes: &[u8]) -> Result<(Value, usize), String> {
    if bytes.len() < 4 || bytes.len() > LIMIT {
        return Err("CLOUD_ARCHIVE_FORMAT".into());
    }
    let len = u32::from_le_bytes(bytes[..4].try_into().map_err(err)?) as usize;
    if len > 2 * 1024 * 1024 || len > bytes.len() - 4 {
        return Err("CLOUD_ARCHIVE_FORMAT".into());
    }
    // Match the original bounded archive parser before recursively inspecting values.
    let m: Value = serde_json::from_slice(&bytes[4..len + 4]).map_err(err)?;
    fn depth(v: &Value, n: u32) -> bool {
        n <= 16
            && match v {
                Value::Array(a) => a.iter().all(|v| depth(v, n + 1)),
                Value::Object(o) => o.values().all(|v| depth(v, n + 1)),
                _ => true,
            }
    }
    if !depth(&m, 0)
        || m["format"] != 1
        || m["schema"].as_i64().unwrap_or(999) > 9
        || m["files"]
            .as_array()
            .is_none_or(|a| a.is_empty() || a.len() > 512)
    {
        return Err("CLOUD_ARCHIVE_FORMAT".into());
    }
    Ok((m, len + 4))
}
pub fn pack(snapshot: &Path, version: &str) -> Result<Vec<u8>, String> {
    let mut m = json!({"format":1,"version":version,"schema":9,"created_ms":now(),"files":[]});
    let mut content = Vec::new();
    let mut paths = vec![snapshot.to_owned()];
    while let Some(dir) = paths.pop() {
        for e in fs::read_dir(dir).map_err(err)? {
            let e = e.map_err(err)?;
            let kind = e.file_type().map_err(err)?;
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                paths.push(e.path());
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let p = e.path();
            let name = p
                .strip_prefix(snapshot)
                .map_err(err)?
                .to_string_lossy()
                .replace('\\', "/");
            if !safe_file(&name) {
                continue;
            }
            let bytes = if name == "config.json" {
                serde_json::to_vec(&clean_config(&json_read(&p)?)?).map_err(err)?
            } else {
                read(&p, LIMIT)?
            };
            let files = m["files"].as_array_mut().ok_or("CLOUD_ARCHIVE_FORMAT")?;
            if bytes.len() > LIMIT - content.len() || files.len() >= 512 {
                return Err("CLOUD_BACKUP_TOO_LARGE".into());
            }
            files.push(json!({"name":name,"size":bytes.len(),"sha256":sha256(&bytes)?}));
            content.extend_from_slice(&bytes);
        }
    }
    if !snapshot.join("monitor.db").exists() || !snapshot.join("config.json").exists() {
        return Err("CLOUD_SNAPSHOT_INCOMPLETE".into());
    }
    let head = serde_json::to_vec(&m).map_err(err)?;
    if head.len() + 4 + content.len() > LIMIT {
        return Err("CLOUD_BACKUP_TOO_LARGE".into());
    }
    let mut out = Vec::with_capacity(head.len() + 4 + content.len());
    out.extend_from_slice(&(head.len() as u32).to_le_bytes());
    out.extend_from_slice(&head);
    out.extend_from_slice(&content);
    Ok(out)
}
pub fn unpack(bytes: &[u8], destination: &Path) -> Answer {
    let (m, mut offset) = manifest(bytes)?;
    let start = offset;
    let mut names = BTreeSet::new();
    let files = m["files"].as_array().ok_or("CLOUD_ARCHIVE_FORMAT")?;
    for file in files {
        let name = file["name"].as_str().ok_or("CLOUD_ARCHIVE_FORMAT")?;
        let n = file["size"].as_u64().ok_or("CLOUD_ARCHIVE_FORMAT")?;
        if !safe_file(name)
            || !names.insert(name)
            || n > (bytes.len() - offset) as u64
            || sha256(&bytes[offset..offset + n as usize])?
                != file["sha256"].as_str().ok_or("CLOUD_ARCHIVE_FORMAT")?
        {
            return Err("CLOUD_ARCHIVE_INTEGRITY_FAILED".into());
        }
        offset += n as usize;
    }
    if offset != bytes.len()
        || !names.contains("monitor.db")
        || !names.contains("config.json")
        || destination.exists()
    {
        return Err("CLOUD_ARCHIVE_FORMAT".into());
    }
    fs::create_dir_all(destination).map_err(err)?;
    offset = start;
    for file in files {
        let name = file["name"].as_str().ok_or("CLOUD_ARCHIVE_FORMAT")?;
        let n = file["size"].as_u64().ok_or("CLOUD_ARCHIVE_FORMAT")? as usize;
        let path = destination.join(name);
        write(&path, &bytes[offset..offset + n], false)?;
        offset += n;
        if name.ends_with(".db") || name.ends_with(".sqlite3") {
            validate_database(&path, name == "monitor.db")?
        }
    }
    let cfg = json_read(&destination.join("config.json"))?;
    if clean_config(&cfg)? != cfg {
        return Err("CLOUD_CONFIG_INVALID".into());
    }
    Ok(m)
}
pub fn discard(root: &Path, intent: &Value) {
    let Some(t) = intent["token"].as_str().filter(|s| token(s)) else {
        return;
    };
    let path = root.join(format!("restore-{t}"));
    if let (Ok(actual), Ok(parent)) = (fs::canonicalize(&path), fs::canonicalize(root))
        && actual.parent() == Some(parent.as_path())
    {
        let _ = fs::remove_dir_all(actual);
    }
}
fn remove(p: &Path) -> Result<(), String> {
    if p.exists() {
        fs::remove_file(p).map_err(err)?
    }
    Ok(())
}
fn backup(source: &Path, destination: &Path) -> Result<(), String> {
    Database::default().call(
        "backup_file",
        &json!({"source":source.to_string_lossy(),"destination":destination.to_string_lossy()}),
    )?;
    Ok(())
}
pub fn apply<F: FnMut() -> Result<(), String>>(data: &Path, mut installed: F) -> Answer {
    let root = data.join("cloud");
    let pending = root.join("pending.bin");
    let transaction = root.join("restore-transaction.bin");
    let restore_names = [
        "monitor.db",
        "monitor.db-wal",
        "monitor.db-shm",
        "network-months",
        "config.json",
    ];
    if transaction.exists() {
        let work = (|| -> Answer {
            let journal = credentials(&transaction)?;
            let name = journal["safety"].as_str().ok_or("CLOUD_RESTORE_INVALID")?;
            if !name.strip_prefix("pre-cloud-restore-").is_some_and(token) {
                return Err("CLOUD_RESTORE_INVALID".into());
            }
            let committed = journal["committed"].as_bool().unwrap_or(false);
            if !committed {
                let safety = data.join("backups").join(name);
                let rejected = data
                    .join("backups")
                    .join(format!("interrupted-cloud-restore-{}", identity()?));
                fs::create_dir_all(&rejected).map_err(err)?;
                for file in restore_names {
                    let original = journal["original"][file]
                        .as_bool()
                        .ok_or("CLOUD_RESTORE_INVALID")?;
                    if safety.join(file).exists() {
                        if data.join(file).exists() {
                            fs::rename(data.join(file), rejected.join(file)).map_err(err)?
                        }
                        fs::rename(safety.join(file), data.join(file)).map_err(err)?;
                    } else if !original && data.join(file).exists() {
                        fs::rename(data.join(file), rejected.join(file)).map_err(err)?;
                    }
                }
            }
            remove(&pending)?;
            remove(&transaction)?;
            discard(&root, &journal);
            let result = json!({"phase":if committed{"restored"}else{"restore_rolled_back"}});
            let _ = json_write(&root.join("restore-result.json"), &result);
            Ok(result)
        })();
        return work.map_err(|_| "CLOUD_RESTORE_ROLLBACK_FAILED".into());
    }
    if !pending.exists() {
        return Ok(json!({"phase":"none"}));
    }
    let work = (|| -> Answer {
        let mut plaintext = protect(&read(&pending, 2 * 1024 * 1024)?, false)?;
        let parsed = serde_json::from_slice::<Value>(&plaintext).map_err(err);
        wipe(&mut plaintext);
        let intent = parsed?;
        let t = intent["token"]
            .as_str()
            .filter(|s| token(s))
            .ok_or("CLOUD_RESTORE_INVALID")?;
        let stage = root.join(format!("restore-{t}"));
        let m = &intent["manifest"];
        let files = m["files"].as_array().ok_or("CLOUD_RESTORE_INVALID")?;
        for f in files {
            let name = f["name"].as_str().ok_or("CLOUD_RESTORE_INVALID")?;
            if !safe_file(name)
                || sha256(&read(&stage.join(name), LIMIT)?)?
                    != f["sha256"].as_str().ok_or("CLOUD_RESTORE_INVALID")?
            {
                return Err("CLOUD_RESTORE_CHANGED".into());
            }
            if name.ends_with(".db") || name.ends_with(".sqlite3") {
                validate_database(&stage.join(name), name == "monitor.db")?
            }
        }
        if data.join("pending").exists() {
            for e in fs::read_dir(data.join("pending")).map_err(err)? {
                if e.map_err(err)?
                    .path()
                    .extension()
                    .is_some_and(|e| e == "pending")
                {
                    return Err("CLOUD_RECOVER_PENDING_FIRST".into());
                }
            }
        }
        let mut config = if data.join("config.json").exists() {
            json_read(&data.join("config.json"))?
        } else {
            json!({})
        };
        let clean = clean_config(&json_read(&stage.join("config.json"))?)?;
        config
            .as_object_mut()
            .ok_or("CLOUD_CONFIG_INVALID")?
            .extend(clean.as_object().ok_or("CLOUD_CONFIG_INVALID")?.clone());
        config["capture_on_launch"] = json!(false);
        let check = stage.join("config-check");
        fs::create_dir_all(&check).map_err(err)?;
        json_write(&check.join("config.json"), &config)?;
        crate::settings::call("load", &json!({"directory":check.to_string_lossy()}))?;
        let safety = data
            .join("backups")
            .join(format!("pre-cloud-restore-{}", identity()?));
        fs::create_dir_all(&safety).map_err(err)?;
        if data.join("monitor.db").exists() {
            backup(
                &data.join("monitor.db"),
                &safety.join("monitor.db.snapshot"),
            )?
        }
        let mut journal = json!({"token":t,"safety":safety.file_name().unwrap_or_default().to_string_lossy(),"original":{},"committed":false});
        for n in restore_names {
            journal["original"][n] = json!(data.join(n).exists());
        }
        let persist = |v: &Value| -> Result<(), String> {
            write(
                &transaction,
                &protect(&serde_json::to_vec(v).map_err(err)?, true)?,
                true,
            )
        };
        persist(&journal)?;
        let mut moved = Vec::new();
        let install = (|| -> Result<(), String> {
            for n in restore_names {
                if data.join(n).exists() {
                    fs::rename(data.join(n), safety.join(n)).map_err(err)?;
                    moved.push(n);
                }
            }
            backup(&stage.join("monitor.db"), &data.join("monitor.db"))?;
            installed()?;
            fs::create_dir_all(data.join("network-months")).map_err(err)?;
            for f in files {
                let name = f["name"].as_str().ok_or("CLOUD_RESTORE_INVALID")?;
                if name.starts_with("network-months/") {
                    let destination = data.join(name);
                    fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&destination)
                        .map_err(err)?;
                    fs::copy(stage.join(name), destination).map_err(err)?;
                }
            }
            json_write(&data.join("config.json"), &config)?;
            journal["committed"] = json!(true);
            persist(&journal)?;
            Ok(())
        })();
        if install.is_err() {
            let rejected = root.join(format!("rollback-{}", identity()?));
            fs::create_dir_all(&rejected).map_err(err)?;
            let rollback = (|| -> Result<(), String> {
                for n in restore_names {
                    if data.join(n).exists()
                        && (safety.join(n).exists() || journal["original"][n] == false)
                    {
                        fs::rename(data.join(n), rejected.join(n)).map_err(err)?
                    }
                }
                for n in moved.iter().rev() {
                    fs::rename(safety.join(n), data.join(n)).map_err(err)?
                }
                Ok(())
            })();
            if rollback.is_err() {
                return Err("CLOUD_RESTORE_ROLLBACK_FAILED".into());
            }
            remove(&transaction)?;
            return Err("CLOUD_RESTORE_FAILED_ORIGINAL_RETAINED".into());
        }
        let result = json!({"phase":"restored","time_ms":now(),"safety_backup":safety.file_name().unwrap_or_default().to_string_lossy()});
        if remove(&pending).is_ok() {
            let _ = remove(&transaction);
        }
        discard(&root, &intent);
        Ok(result)
    })();
    let result = match work {
        Ok(v) => v,
        Err(e) if e == "CLOUD_RESTORE_ROLLBACK_FAILED" => return Err(e),
        Err(_) => {
            json!({"phase":"restore_error","error":"CLOUD_RESTORE_VALIDATION_OR_STORAGE_FAILED"})
        }
    };
    let _ = json_write(&root.join("restore-result.json"), &result);
    Ok(result)
}
pub fn binary(op: &str, p: &Value, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let path = || {
        p["path"]
            .as_str()
            .map(Path::new)
            .ok_or_else(|| "CLOUD_FILE_SIZE_OR_READ_FAILED".to_owned())
    };
    match op {
        "encrypt" | "decrypt" => cloud_crypto::crypt(
            bytes,
            p["password"]
                .as_str()
                .ok_or("CLOUD_ENCRYPTION_PASSWORD_REQUIRED")?,
            op == "encrypt",
        ),
        "sha256" => Ok(sha256(bytes)?.into_bytes()),
        "identity" => Ok(identity()?.into_bytes()),
        "protect" | "unprotect" => protect(bytes, op == "protect"),
        "pack" => pack(
            path()?,
            p["version"].as_str().ok_or("CLOUD_ARCHIVE_FORMAT")?,
        ),
        "unpack" => serde_json::to_vec(&unpack(bytes, path()?)?).map_err(err),
        "safe_file" => Ok(if safe_file(p["name"].as_str().unwrap_or("")) {
            b"true".to_vec()
        } else {
            b"false".to_vec()
        }),
        "validate_database" => {
            validate_database(path()?, p["main"].as_bool().unwrap_or(false))?;
            Ok(Vec::new())
        }
        _ => Err("CLOUD_UNKNOWN_OPERATION".into()),
    }
}
