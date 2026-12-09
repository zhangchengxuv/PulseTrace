use crate::{models::Answer, native_files::atomic_write};
use serde_json::{Value, json};
use std::{fs, path::Path};
fn require(ok: bool, message: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(message.into()) }
}
fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str, String> {
    v[k].as_str().ok_or_else(|| format!("Invalid {k}"))
}
fn bounded(v: &Value, k: &str, lo: i64, hi: i64) -> bool {
    v[k].as_i64().is_some_and(|n| (lo..=hi).contains(&n))
}
pub fn endpoint(url: &str) -> Answer {
    require(
        url.len() <= 128,
        "Controller must be a loopback HTTP(S) origin with an explicit port",
    )?;
    let (rest, tls) = if let Some(s) = url.strip_prefix("http://") {
        (s, false)
    } else if let Some(s) = url.strip_prefix("https://") {
        (s, true)
    } else {
        return Err("Controller requires HTTP or HTTPS".into());
    };
    let (host, port) = rest
        .rsplit_once(':')
        .ok_or("Controller requires an explicit port")?;
    require(
        matches!(host, "127.0.0.1" | "[::1]" | "localhost"),
        "Only explicit loopback controllers are supported",
    )?;
    require(
        !port.is_empty() && port.len() <= 5 && port.bytes().all(|b| b.is_ascii_digit()),
        "Invalid controller port",
    )?;
    let port = port.parse::<u32>().map_err(|_| "Invalid controller port")?;
    require((1..=65535).contains(&port), "Invalid controller port")?;
    Ok(json!({"host":if host=="[::1]"{"::1"}else{"127.0.0.1"},"port":port,"tls":tls}))
}
fn defaults() -> Value {
    json!({"theme":"system","retention_days":30,"flush_seconds":30,"network_interface":"","close_to_tray":true,"capture_on_launch":false,
        "config_version":1,"update_channel":"stable","update_source":"auto","check_updates_on_start":false,
        "taskbar_font":"Segoe UI Variable Text","taskbar_font_size":10,"taskbar_unit":"auto","taskbar_precision":1,"taskbar_upload_color":"#3498db","taskbar_download_color":"#8bc4ea","taskbar_offset_x":0,"taskbar_offset_y":0,"taskbar_mode":"embedded","taskbar_monitor":0,"taskbar_background":"transparent","language":"system",
        "ranking_windows_enabled":false,"ranking_mihomo_enabled":false,"ranking_domains_enabled":false,"ranking_retention_days":30,"mihomo_controller":"",
        "usage_enabled":true,"usage_idle_seconds":120,"usage_exclusions":[],"usage_icons":true,"usage_retention_days":30,
        "music_enabled":false,"music_qq":true,"music_netease":true,"music_threshold_seconds":30,
        "campus_enabled":false,"campus_portal_url":"","campus_allowed_origins":[],"campus_refresh_minutes":5,"campus_unit_price":0.0,"campus_price_unit":"GB","campus_traffic_radix":1024,"campus_price_basis":"school","campus_linear_tariff":false,
        "campus_alerts":{"free_enabled":false,"balance_enabled":false,"free_gb":5.0,"balance_cny":10.0}})
}
fn validate(c: &Value) -> Result<(), String> {
    for k in ["music_enabled", "music_qq", "music_netease"] {
        require(c[k].is_boolean(), "Expected boolean music setting")?;
    }
    require(
        bounded(c, "music_threshold_seconds", 1, 3600),
        "Invalid music threshold",
    )?;
    for k in ["usage_enabled", "usage_icons"] {
        require(c[k].is_boolean(), "Expected boolean usage setting")?;
    }
    for (k, lo, hi) in [
        ("usage_idle_seconds", 15, 3600),
        ("usage_retention_days", 1, 365),
    ] {
        require(bounded(c, k, lo, hi), "Invalid usage setting")?;
    }
    let exclusions = c["usage_exclusions"]
        .as_array()
        .filter(|a| a.len() <= 128)
        .ok_or("Invalid usage exclusions")?;
    for v in exclusions {
        require(
            v.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 2048),
            "Invalid usage exclusion",
        )?;
    }
    for k in [
        "ranking_windows_enabled",
        "ranking_mihomo_enabled",
        "ranking_domains_enabled",
    ] {
        require(c[k].is_boolean(), "Expected boolean ranking setting")?;
    }
    require(
        bounded(c, "ranking_retention_days", 1, 365),
        "Invalid ranking retention",
    )?;
    let url = text(c, "mihomo_controller")?;
    if !url.is_empty() {
        endpoint(url)?;
    }
    require(
        matches!(text(c, "language")?, "system" | "zh-CN" | "en-US"),
        "Invalid interface language",
    )?;
    require(
        c["config_version"].as_i64() == Some(1),
        "Unsupported configuration version; original file preserved",
    )?;
    require(
        matches!(text(c, "update_channel")?, "stable" | "preview"),
        "Invalid update channel",
    )?;
    require(
        matches!(text(c, "update_source")?, "auto" | "github" | "gitee"),
        "Invalid update source",
    )?;
    for (k, lo, hi) in [
        ("taskbar_font_size", 8, 12),
        ("taskbar_precision", 0, 3),
        ("taskbar_offset_x", -200, 200),
        ("taskbar_offset_y", -200, 200),
    ] {
        require(bounded(c, k, lo, hi), "Invalid taskbar style number")?;
    }
    require(
        matches!(
            text(c, "taskbar_font")?,
            "Segoe UI Variable Text" | "Segoe UI" | "Microsoft YaHei UI" | "Consolas"
        ),
        "Unsupported taskbar font",
    )?;
    require(
        matches!(text(c, "taskbar_unit")?, "auto" | "bytes" | "kib" | "mib"),
        "Invalid taskbar unit",
    )?;
    for k in ["taskbar_upload_color", "taskbar_download_color"] {
        let s = text(c, k)?;
        require(
            s.len() == 7
                && s.starts_with('#')
                && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit),
            "Invalid taskbar color",
        )?;
    }
    require(
        matches!(text(c, "taskbar_mode")?, "embedded" | "floating" | "tray"),
        "Invalid taskbar mode",
    )?;
    require(
        matches!(text(c, "taskbar_background")?, "transparent" | "subtle"),
        "Invalid taskbar background",
    )?;
    require(
        bounded(c, "taskbar_monitor", 0, 32),
        "Invalid taskbar monitor",
    )?;
    for k in [
        "close_to_tray",
        "capture_on_launch",
        "check_updates_on_start",
    ] {
        require(c[k].is_boolean(), "Expected boolean setting")?;
    }
    require(
        c["campus_enabled"].is_boolean(),
        "Expected boolean campus setting",
    )?;
    crate::campus::call("validate_alerts", &c["campus_alerts"])?;
    require(
        matches!(c["campus_traffic_radix"].as_i64(), Some(1000 | 1024)),
        "Invalid campus traffic radix",
    )?;
    require(
        c["campus_linear_tariff"].is_boolean(),
        "Invalid campus tariff confirmation",
    )?;
    require(
        matches!(
            c["campus_price_basis"].as_str(),
            Some("school" | "legacy_bytes")
        ),
        "Invalid campus price basis",
    )?;
    crate::campus::call("portal", &json!({"value":text(c,"campus_portal_url")?}))?;
    let origins = c["campus_allowed_origins"]
        .as_array()
        .filter(|a| a.len() <= 8)
        .ok_or("Invalid campus allowed origins")?;
    for origin in origins {
        let s = origin
            .as_str()
            .ok_or("Campus allowed origin must be text")?;
        crate::campus::call("origin", &json!({"value":s}))?;
    }
    require(
        bounded(c, "campus_refresh_minutes", 5, 1440),
        "Campus refresh interval must be 5..1440 minutes",
    )?;
    require(
        c["campus_unit_price"]
            .as_f64()
            .is_some_and(|n| n.is_finite() && (0.0..=1000.0).contains(&n)),
        "Invalid campus unit price",
    )?;
    require(
        matches!(
            if c.get("campus_price_unit").is_some() {
                text(c, "campus_price_unit")?
            } else {
                "GiB"
            },
            "GB" | "GiB"
        ),
        "Invalid campus price unit",
    )?;
    require(
        matches!(
            text(c, "theme")?,
            "light" | "dark" | "system" | "glass" | "glass-light"
        ),
        "Invalid theme",
    )?;
    require(
        bounded(c, "retention_days", 1, 365) && bounded(c, "flush_seconds", 5, 300),
        "Settings outside supported range",
    )?;
    let interface = text(c, "network_interface")?;
    require(
        interface.len() <= 32 && interface.bytes().all(|b| b.is_ascii_digit()),
        "Invalid interface identifier",
    )?;
    Ok(())
}
fn save(directory: &Path, config: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
    atomic_write(
        &directory.join("config.json"),
        &bytes,
        "Cannot save configuration",
        "Cannot save configuration",
        "Cannot replace configuration",
    )
    .map_err(|e| e.split("; Win32=").next().unwrap_or(&e).to_owned())
}
pub fn call(op: &str, p: &Value) -> Answer {
    match op {
        "defaults" => Ok(defaults()),
        "validate" => {
            validate(p)?;
            Ok(Value::Null)
        }
        "endpoint" => endpoint(text(p, "url")?),
        "validate_controller" => {
            let url = text(p, "url")?;
            if !url.is_empty() {
                endpoint(url)?;
            }
            Ok(Value::Null)
        }
        "load" => {
            let directory = Path::new(text(p, "directory")?);
            let mut c = defaults();
            let mut migrate = false;
            if let Ok(bytes) = fs::read(directory.join("config.json")) {
                let mut read: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                require(read.is_object(), "Configuration must be an object")?;
                if read.get("config_version").is_some() {
                    require(
                        bounded(&read, "config_version", 0, 1),
                        "Configuration from a newer version; original preserved",
                    )?;
                }
                migrate = read["config_version"].as_i64().unwrap_or(0) == 0;
                read["config_version"] = json!(1);
                if read.get("campus_price_basis").is_none() {
                    read["campus_price_basis"] = json!("legacy_bytes");
                    if read.get("campus_price_unit").is_none() {
                        read["campus_price_unit"] = json!("GiB");
                    }
                    migrate = true;
                }
                for (k, v) in c.as_object().ok_or("Invalid default configuration")? {
                    if read.get(k).is_none() {
                        read[k] = v.clone();
                    }
                }
                c = read;
            }
            validate(&c)?;
            Ok(json!({"config":c,"migrate":migrate}))
        }
        "save" => {
            save(Path::new(text(p, "directory")?), &p["config"])?;
            Ok(Value::Null)
        }
        "migrate" => {
            let directory = Path::new(text(p, "directory")?);
            let backups = directory.join("backups");
            fs::create_dir_all(&backups).map_err(|e| e.to_string())?;
            let destination = backups.join(format!(
                "config.pre-v0-{}.json",
                p["now_ms"].as_i64().ok_or("Invalid migration timestamp")?
            ));
            let source = directory.join("config.json");
            let bytes = fs::read(&source).map_err(|e| e.to_string())?;
            use std::io::Write;
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(destination)
                .and_then(|mut f| f.write_all(&bytes))
                .map_err(|e| e.to_string())?;
            save(directory, &p["config"])?;
            Ok(Value::Null)
        }
        _ => Err("Unknown settings operation".into()),
    }
}
