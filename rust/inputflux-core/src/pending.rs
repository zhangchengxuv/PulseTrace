use crate::{models::Answer, native_files::atomic_write};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
const LIMIT: u64 = 128 * 1024 * 1024;
fn path(directory: &Path, session: &str) -> Result<PathBuf, String> {
    if session.is_empty()
        || session.len() > 100
        || !session.bytes().all(|c| c.is_ascii_digit() || c == b'-')
    {
        return Err("Invalid pending session identity".into());
    }
    Ok(directory.join(format!("{session}.pending")))
}
fn text<'a>(p: &'a Value, key: &str) -> Result<&'a str, String> {
    p[key]
        .as_str()
        .ok_or_else(|| format!("Invalid pending {key}"))
}
pub fn call(operation: &str, p: &Value) -> Answer {
    let directory = Path::new(text(p, "directory")?);
    match operation {
        "stage" => {
            let batch = &p["batch"];
            let file = path(directory, text(batch, "session")?)?;
            fs::create_dir_all(directory).map_err(|e| e.to_string())?;
            let bytes = serde_json::to_vec(batch).map_err(|e| e.to_string())?;
            if bytes.len() as u64 > LIMIT {
                return Err(
                    "Pending aggregates exceed recovery limit; previous snapshot preserved".into(),
                );
            }
            atomic_write(
                &file,
                &bytes,
                "Cannot stage pending aggregates",
                "Cannot flush pending aggregates",
                "Cannot publish pending aggregates",
            )?;
            Ok(Value::Null)
        }
        "files" => {
            if !directory.exists() {
                return Ok(json!([]));
            }
            let mut files = Vec::new();
            for entry in fs::read_dir(directory).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let file = entry.path();
                if file.is_file() && file.extension().is_some_and(|v| v == "pending") {
                    files.push(file);
                }
            }
            files.sort();
            Ok(json!(
                files
                    .iter()
                    .map(|p| p.to_string_lossy())
                    .collect::<Vec<_>>()
            ))
        }
        "read" => {
            let file = Path::new(text(p, "file")?);
            if fs::metadata(file).map_err(|e| e.to_string())?.len() > LIMIT {
                return Err("Pending aggregate file exceeds recovery limit; preserved".into());
            }
            let bytes = fs::read(file).map_err(|e| e.to_string())?;
            let batch: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            let revision = batch["revision"]
                .as_i64()
                .or_else(|| batch["revision"].as_f64().map(|v| v as i64))
                .ok_or("Invalid pending aggregate revision")?;
            if batch["format"].as_f64() != Some(1.0)
                || revision < 1
                || path(directory, text(&batch, "session")?)? != file
            {
                return Err("Invalid pending aggregate identity; file preserved".into());
            }
            for key in ["rows", "events", "usage", "rankings"] {
                if !batch[key].is_array() {
                    return Err("Invalid pending aggregates; file preserved".into());
                }
            }
            if batch.get("music").is_some_and(|v| !v.is_array()) {
                return Err("Invalid pending music aggregates; file preserved".into());
            }
            Ok(batch)
        }
        "acknowledge" => {
            let file = path(directory, text(p, "session")?)?;
            if let Err(e) = fs::remove_file(file) {
                #[cfg(windows)]
                let missing = e.raw_os_error() == Some(2);
                #[cfg(not(windows))]
                let missing = e.kind() == std::io::ErrorKind::NotFound;
                if !missing {
                    return Err(format!(
                        "Cannot acknowledge committed pending aggregates; Win32={}",
                        e.raw_os_error().unwrap_or(0)
                    ));
                }
            }
            Ok(Value::Null)
        }
        _ => Err("Unknown pending store operation".into()),
    }
}
