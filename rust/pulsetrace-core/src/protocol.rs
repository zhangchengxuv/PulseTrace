use crate::models::Answer;
use serde::de::{DeserializeSeed, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value, json};
use std::fmt;
const PNG_LIMIT: usize = 1024 * 1024;

struct Bounded(usize);
impl<'de> DeserializeSeed<'de> for Bounded {
    type Value = Value;
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        if self.0 > 16 {
            return Err(D::Error::custom("JSON nesting too deep"));
        }
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for Bounded {
    type Value = Value;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("bounded JSON")
    }
    fn visit_bool<E: Error>(self, v: bool) -> Result<Value, E> {
        Ok(json!(v))
    }
    fn visit_i64<E: Error>(self, v: i64) -> Result<Value, E> {
        Ok(json!(v))
    }
    fn visit_u64<E: Error>(self, v: u64) -> Result<Value, E> {
        Ok(json!(v))
    }
    fn visit_f64<E: Error>(self, v: f64) -> Result<Value, E> {
        Number::from_f64(v)
            .map(Value::Number)
            .ok_or(E::custom("Invalid JSON number"))
    }
    fn visit_str<E: Error>(self, v: &str) -> Result<Value, E> {
        Ok(json!(v))
    }
    fn visit_string<E: Error>(self, v: String) -> Result<Value, E> {
        Ok(Value::String(v))
    }
    fn visit_unit<E: Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Value, A::Error> {
        let mut out = Vec::new();
        while let Some(v) = a.next_element_seed(Bounded(self.0 + 1))? {
            out.push(v);
        }
        Ok(Value::Array(out))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Value, A::Error> {
        let mut out = Map::new();
        while let Some(key) = a.next_key::<String>()? {
            if self.0 + 1 > 16 {
                return Err(A::Error::custom("JSON nesting too deep"));
            }
            if out.contains_key(&key) {
                return Err(A::Error::custom("Duplicate JSON field"));
            }
            out.insert(key, a.next_value_seed(Bounded(self.0 + 1))?);
        }
        Ok(Value::Object(out))
    }
}
fn string<'a>(p: &'a Value, k: &str) -> &'a str {
    p[k].as_str().unwrap_or_default()
}
fn boolean(p: &Value, k: &str) -> bool {
    p[k].is_boolean()
}
fn integer(p: &Value, k: &str) -> Option<i64> {
    p[k].as_i64()
}
fn range(p: &Value, max: i64, all: bool) -> bool {
    let (Some(from), Some(to)) = (integer(p, "from"), integer(p, "to")) else {
        return false;
    };
    from >= 0 && to > from && to <= 4223371680 && ((all && from == 0) || to - from <= max)
}
fn bucket(p: &Value) -> bool {
    matches!(integer(p, "bucket"), Some(1 | 60 | 1440))
}
fn zone(p: &Value) -> bool {
    matches!(string(p, "time_zone"), "UTC" | "local")
}
fn short_string(p: &Value, key: &str, max: usize) -> bool {
    p[key].as_str().is_some_and(|s| s.len() <= max)
}
fn require(ok: bool, message: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(message.into()) }
}
pub fn envelope(v: &Value) -> bool {
    v.as_object().is_some_and(|o| {
        o.len() == 3
            && o.contains_key("type")
            && o.contains_key("request_id")
            && o.contains_key("params")
    }) && v["type"].is_string()
        && v["params"].is_object()
        && v["request_id"]
            .as_u64()
            .is_some_and(|id| id <= 9007199254740991)
}
const CAMPUS_FIELDS: &[&str] = &[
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
    "billing_cycle",
];
pub fn validate(v: &Value) -> Result<(), String> {
    require(envelope(v), "Invalid request envelope")?;
    let p = &v["params"];
    let kind = string(v, "type");
    let mut allowed: Vec<&str> = Vec::new();
    match kind {
        "retry_persistence"
        | "ping"
        | "get_status"
        | "get_autostart"
        | "get_history_bounds"
        | "exit"
        | "hide"
        | "open_monthly_folder"
        | "backup_database"
        | "open_data_folder"
        | "get_update_status"
        | "check_updates"
        | "download_update"
        | "cancel_update"
        | "open_update_folder"
        | "open_release_page"
        | "install_update"
        | "get_campus_status"
        | "open_campus_portal"
        | "campus_rescan"
        | "delete_campus_rule"
        | "get_zen_day"
        | "get_ranking_status"
        | "cloud_status"
        | "cloud_test"
        | "cloud_backup"
        | "cloud_list"
        | "cloud_cancel"
        | "cloud_cancel_restore"
        | "cloud_snapshot" => {}
        "set_zen_stream" | "set_zen_fullscreen" => {
            allowed = vec!["enabled"];
            require(boolean(p, "enabled"), "Invalid pulse mode state")?;
        }
        "selftest_zen" => {
            allowed = vec!["action"];
            require(
                matches!(string(p, "action"), "125" | "150" | "reset" | "minimize"),
                "Invalid pulse mode self-test",
            )?;
        }
        "save_summary_png" => {
            allowed = vec!["png"];
            require(
                p["png"].as_str().is_some_and(|s| {
                    s.len() >= 44
                        && s.len() <= PNG_LIMIT
                        && s.len() % 4 == 0
                        && s.starts_with("iVBORw0KGgo")
                }),
                "Invalid summary image",
            )?;
        }
        "campus_pick_field" => {
            allowed = vec!["field"];
            require(
                CAMPUS_FIELDS.contains(&string(p, "field")),
                "Invalid campus field",
            )?;
        }
        "save_campus_mapping" => {
            allowed = vec!["fields"];
            let fields = p["fields"]
                .as_object()
                .filter(|o| o.len() <= 11)
                .ok_or("Invalid campus fields")?;
            let keys = [
                "mode",
                "selector",
                "kind",
                "unit",
                "confidence",
                "value",
                "formula",
                "cycle",
                "reset_on_cycle",
                "accounting_confirmed",
                "confirmed_month",
                "traffic_radix",
                "scope",
                "period",
                "start_date",
            ];
            for (field, value) in fields {
                require(
                    CAMPUS_FIELDS.contains(&field.as_str())
                        && value.is_object()
                        && value.as_object().is_some_and(|o| o.len() <= keys.len()),
                    "Invalid campus mapping",
                )?;
                for (key, v) in value.as_object().ok_or("Invalid campus mapping")? {
                    require(keys.contains(&key.as_str()), "Invalid campus mapping key")?;
                    let s = v.as_str();
                    match key.as_str() {
                        "mode" => require(
                            s.is_some_and(|s| {
                                matches!(s, "auto" | "selector" | "manual" | "formula" | "disabled")
                            }),
                            "Invalid campus mode",
                        )?,
                        "selector" => require(
                            s.is_some_and(|s| !s.is_empty() && s.len() <= 2048),
                            "Invalid campus selector",
                        )?,
                        "kind" => require(
                            s.is_some_and(|s| matches!(s, "bytes" | "currency" | "text")),
                            "Invalid campus kind",
                        )?,
                        "unit" => require(s.is_some_and(|s| s.len() <= 16), "Invalid campus unit")?,
                        "confidence" => require(
                            v.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n)),
                            "Invalid campus confidence",
                        )?,
                        "value" => require(
                            v.as_f64().is_some_and(|n| n >= 0.0)
                                || s.is_some_and(|s| !s.is_empty() && s.len() <= 128),
                            "Invalid manual campus value",
                        )?,
                        "formula" => require(
                            s.is_some_and(|s| !s.is_empty() && s.len() <= 512),
                            "Invalid campus formula",
                        )?,
                        "cycle" => {
                            require(s.is_some_and(|s| s.len() <= 128), "Invalid campus cycle")?
                        }
                        "reset_on_cycle" => require(v.is_boolean(), "Invalid campus cycle flag")?,
                        _ => {}
                    }
                }
            }
            let mut mapping = p["fields"].clone();
            crate::campus::normalize(&mut mapping);
            crate::campus::validate(&mapping)?;
        }
        "selftest_failure" => {
            allowed = vec!["message"];
            require(short_string(p, "message", 512), "Invalid selftest failure")?;
        }
        "selftest_snapshot" => {
            allowed = vec!["phase", "metrics"];
            require(
                [
                    "top",
                    "scrolled",
                    "opaque",
                    "calendar-en",
                    "calendar-zh",
                    "navigation",
                    "campus-empty",
                    "campus-partial",
                    "campus-full",
                    "settings-general",
                    "settings-taskbar",
                    "settings-campus",
                    "settings-cloud",
                ]
                .contains(&string(p, "phase")),
                "Invalid selftest phase",
            )?;
            if let Some(metrics) = p.get("metrics") {
                let keys = [
                    "frames",
                    "mean_ms",
                    "p95_ms",
                    "fps",
                    "scroll_px",
                    "toolbar_top",
                    "blur_enabled",
                    "opacity_fallback",
                    "navigation_count",
                    "cached_count",
                    "empty_frames",
                    "dom_mean_ms",
                    "dom_p95_ms",
                ];
                let metrics = metrics
                    .as_object()
                    .filter(|m| m.len() <= keys.len())
                    .ok_or("Invalid selftest metrics")?;
                for (key, value) in metrics {
                    require(
                        keys.contains(&key.as_str())
                            && value
                                .as_f64()
                                .is_some_and(|n| n.is_finite() && (-10000.0..=1e9).contains(&n)),
                        "Invalid selftest metric",
                    )?;
                }
            }
        }
        "get_monthly_traffic" | "get_network_calendar" => {
            allowed = vec!["month"];
            if let Some(v) = p.get("month") {
                let m = v.as_str().ok_or("month must be YYYY-MM or all")?;
                require(
                    kind != "get_network_calendar" || m != "all",
                    "Daily calendar requires one month",
                )?;
                if !m.is_empty() && m != "all" {
                    let b = m.as_bytes();
                    require(
                        b.len() == 7
                            && b[4] == b'-'
                            && b[..4].iter().all(u8::is_ascii_digit)
                            && b[5..].iter().all(u8::is_ascii_digit)
                            && &b[..4] >= b"1970"
                            && &b[5..] >= b"01"
                            && &b[5..] <= b"12",
                        "Invalid calendar month",
                    )?;
                }
            }
        }
        "get_rankings" => {
            allowed = vec!["from", "to", "source", "kind", "family"];
            require(range(p, 527040, true), "Invalid ranking range")?;
            require(
                matches!(string(p, "source"), "windows_etw" | "mihomo")
                    && matches!(string(p, "kind"), "app" | "domain")
                    && matches!(integer(p, "family"), Some(0 | 4 | 6)),
                "Invalid ranking source or filter",
            )?;
        }
        "get_ranking_icon" => {
            allowed = vec!["source", "key"];
            require(
                matches!(string(p, "source"), "windows_etw" | "mihomo")
                    && short_string(p, "key", 2304),
                "Invalid application icon identity",
            )?;
        }
        "set_mihomo_secret" => {
            allowed = vec!["secret"];
            require(
                short_string(p, "secret", 1024),
                "Invalid controller credential",
            )?;
        }
        "clear_ranking_domains" => {
            allowed = vec!["confirmation"];
            require(
                string(p, "confirmation") == "DELETE",
                "Confirmation required",
            )?;
        }
        "set_monitoring" | "set_autostart" => {
            allowed = vec!["enabled"];
            require(boolean(p, "enabled"), "enabled must be boolean")?;
            if kind == "set_autostart" {
                allowed.push("method");
                if p.get("method").is_some() {
                    require(
                        matches!(string(p, "method"), "run" | "task"),
                        "Invalid startup method",
                    )?;
                }
            }
        }
        "get_music_insights" => {
            allowed = vec![
                "from",
                "to",
                "time_zone",
                "bucket",
                "player",
                "group",
                "merge",
            ];
            require(range(p, 527040, true), "Invalid music insight range")?;
            require(zone(p) && bucket(p), "Invalid music insight bucketing")?;
            require(
                matches!(string(p, "player"), "all" | "qq" | "netease")
                    && matches!(string(p, "group"), "songs" | "artists")
                    && boolean(p, "merge"),
                "Invalid music insight filters",
            )?;
        }
        "get_activity" => {
            allowed = vec!["from", "to", "time_zone", "view", "metric"];
            require(range(p, 367 * 1440, false), "Invalid activity range")?;
            require(zone(p), "Invalid activity time zone")?;
            if string(p, "view") == "year" {
                require(
                    matches!(
                        string(p, "metric"),
                        "keyboard" | "mouse" | "active" | "network" | "music"
                    ),
                    "Invalid activity metric",
                )?;
            } else {
                require(
                    matches!(string(p, "view"), "rhythm" | "summary") && p.get("metric").is_none(),
                    "Invalid activity view",
                )?;
            }
        }
        "get_statistics"
        | "export_csv"
        | "get_app_usage"
        | "get_active_duration"
        | "export_app_usage"
        | "get_usage_icon"
        | "get_music"
        | "export_music" => {
            allowed = vec!["from", "to", "bucket"];
            if kind == "get_active_duration" {
                allowed.pop();
            }
            if matches!(kind, "get_statistics" | "get_app_usage") {
                allowed.push("time_zone");
                if p.get("time_zone").is_some() {
                    require(zone(p), "Invalid statistics time zone")?;
                }
            }
            if kind == "get_usage_icon" {
                allowed.push("key");
                require(short_string(p, "key", 2048), "Invalid usage icon key")?;
            }
            require(
                integer(p, "from").is_some() && integer(p, "to").is_some(),
                "Range needs integer UTC minutes",
            )?;
            require(
                range(p, 527040, true),
                "Custom range must be 1 minute..366 days; from=0 selects all saved data",
            )?;
            if p.get("bucket").is_some() {
                require(bucket(p), "Invalid aggregation bucket")?;
            }
        }
        "cloud_configure" => {
            allowed = vec![
                "enabled",
                "server",
                "directory",
                "automatic",
                "interval_minutes",
                "account",
                "app_password",
                "encryption_password",
            ];
            for key in [
                "server",
                "directory",
                "account",
                "app_password",
                "encryption_password",
            ] {
                if p.get(key).is_some() {
                    require(short_string(p, key, 2048), "Invalid cloud settings")?;
                }
            }
        }
        "cloud_prepare_restore" => {
            allowed = vec!["name"];
            require(short_string(p, "name", 160), "Invalid backup name")?;
        }
        "cloud_confirm_restore" => {
            allowed = vec!["token", "confirmation"];
            require(
                p["token"].as_str().is_some_and(|s| s.len() == 32)
                    && string(p, "confirmation") == "RESTORE",
                "Explicit restore confirmation required",
            )?;
        }
        "set_config" => {
            allowed="theme retention_days flush_seconds network_interface close_to_tray capture_on_launch update_channel update_source check_updates_on_start taskbar_font taskbar_font_size taskbar_unit taskbar_precision taskbar_upload_color taskbar_download_color taskbar_offset_x taskbar_offset_y taskbar_mode taskbar_monitor taskbar_background language ranking_windows_enabled ranking_mihomo_enabled ranking_domains_enabled ranking_retention_days mihomo_controller music_enabled music_qq music_netease music_threshold_seconds usage_enabled usage_idle_seconds usage_exclusions usage_icons usage_retention_days campus_enabled campus_portal_url campus_allowed_origins campus_refresh_minutes campus_unit_price campus_price_unit campus_traffic_radix campus_price_basis campus_linear_tariff campus_alerts".split_whitespace().collect();
        }
        "clear_data" => {
            allowed = vec!["confirmation"];
        }
        _ => return Err("Unknown request type".into()),
    }
    for key in p.as_object().ok_or("Invalid request envelope")?.keys() {
        require(
            allowed.contains(&key.as_str()),
            "Unexpected request parameter",
        )?;
    }
    Ok(())
}
fn parse(text: &str) -> Value {
    let mut id = Value::Null;
    let result = (|| -> Answer {
        require(text.len() <= PNG_LIMIT + 1024, "Desktop message too large")?;
        require(
            text.len() <= 65536 || text.contains("\"save_summary_png\""),
            "Message exceeds 64 KiB",
        )?;
        let mut de = serde_json::Deserializer::from_str(text);
        let request = Bounded(0).deserialize(&mut de).map_err(|e| e.to_string())?;
        de.end().map_err(|e| e.to_string())?;
        if envelope(&request) {
            id = request["request_id"].clone();
        }
        require(
            text.len() <= 65536
                || (envelope(&request) && string(&request, "type") == "save_summary_png"),
            "Message exceeds 64 KiB",
        )?;
        validate(&request)?;
        Ok(request)
    })();
    match result {
        Ok(request) => json!({"request_id":id,"request":request,"error":null}),
        Err(error) => json!({"request_id":id,"request":null,"error":error}),
    }
}
pub fn call(op: &str, p: &Value) -> Answer {
    match op {
        "parse" => Ok(parse(p["text"].as_str().ok_or("Invalid message text")?)),
        "validate" => {
            validate(p)?;
            Ok(Value::Null)
        }
        _ => Err("Unknown protocol operation".into()),
    }
}
