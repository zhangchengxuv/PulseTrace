use crate::{models::Answer, native_files::atomic_write};
use serde_json::{Value, json};
use std::{fs, path::Path};
const FIELDS: &[&str] = &[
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
fn require(ok: bool, message: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(message.into()) }
}
fn text<'a>(v: &'a Value, key: &str, default: &'a str) -> Result<&'a str, String> {
    match v.get(key) {
        None => Ok(default),
        Some(v) => v.as_str().ok_or_else(|| format!("Invalid campus {key}")),
    }
}
fn flag(v: &Value, key: &str) -> bool {
    v[key].as_bool().unwrap_or(false)
}
fn int(v: &Value, key: &str) -> i64 {
    v[key].as_i64().unwrap_or_default()
}
fn empty(v: &Value) -> bool {
    v.is_null()
        || v.as_object().is_some_and(|v| v.is_empty())
        || v.as_array().is_some_and(|v| v.is_empty())
        || v.as_str() == Some("")
}
fn factor(unit: &str, radix: i64) -> Result<f64, String> {
    require(matches!(radix, 1000 | 1024), "Invalid campus traffic radix")?;
    for (i, school) in ["B", "KB", "MB", "GB", "TB"].iter().enumerate() {
        if unit == *school {
            return Ok((radix as f64).powi(i as i32));
        }
        if unit == ["B", "KiB", "MiB", "GiB", "TiB"][i] {
            return Ok(1024f64.powi(i as i32));
        }
    }
    Err("Invalid campus source unit".into())
}
fn portal(value: &str) -> Result<String, String> {
    if value.is_empty() {
        return Ok(String::new());
    }
    let prefix: Vec<u8> = value
        .bytes()
        .take(8)
        .map(|b| b.to_ascii_lowercase())
        .collect();
    require(
        value.len() <= 2048
            && (prefix.starts_with(b"http://") || prefix.starts_with(b"https://"))
            && !value.bytes().any(|b| b"@?#".contains(&b)),
        "Portal URL must be an http(s) page URL without credentials, query or fragment",
    )?;
    require(
        !value.bytes().any(|b| b" \t\r\n\\".contains(&b)),
        "Portal URL contains invalid characters",
    )?;
    let authority = value.find("://").map_or(2, |i| i + 3);
    let end = value[authority..]
        .find('/')
        .map_or(value.len(), |i| i + authority);
    require(
        authority < value.len() && end != authority,
        "Portal URL needs a host",
    )?;
    Ok(value.into())
}
fn origin(value: &str) -> Result<String, String> {
    let clean = portal(value)?;
    if clean.is_empty() {
        return Ok(clean);
    }
    let start = clean.find("://").map_or(2, |i| i + 3);
    let end = clean[start..].find('/').map_or(clean.len(), |i| i + start);
    Ok(clean[..end].to_ascii_lowercase())
}
pub fn normalize(fields: &mut Value) {
    let normalize = |m: &mut Value| {
        if let Some(m) = m.as_object_mut()
            && !m.contains_key("mode")
        {
            m.insert(
                "mode".into(),
                json!(if m.contains_key("selector") {
                    "auto"
                } else {
                    "disabled"
                }),
            );
        }
    };
    match fields {
        Value::Object(v) => v.values_mut().for_each(normalize),
        Value::Array(v) => v.iter_mut().for_each(normalize),
        _ => {}
    }
}
fn date(value: &str) -> Option<(i32, u32, u32)> {
    let b = value.as_bytes();
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || b.iter()
            .enumerate()
            .any(|(i, c)| i != 4 && i != 7 && !c.is_ascii_digit())
    {
        return None;
    }
    let y = value[..4].parse().ok()?;
    let m = value[5..7].parse().ok()?;
    let d = value[8..].parse().ok()?;
    if y < 100 || !(1..=12).contains(&m) || d == 0 || d > month_days(y, m) {
        None
    } else {
        Some((y, m, d))
    }
}
fn month_days(y: i32, m: u32) -> u32 {
    match m {
        2 => {
            if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
pub fn validate(fields: &Value) -> Result<(), String> {
    let fields = fields
        .as_object()
        .ok_or("Campus mapping must be an object")?;
    for (field, m) in fields {
        require(
            FIELDS.contains(&field.as_str()) && m.is_object(),
            "Unknown campus field mapping",
        )?;
        if m.get("traffic_radix").is_some() {
            require(
                matches!(m["traffic_radix"].as_i64(), Some(1000 | 1024)),
                "Invalid campus traffic radix",
            )?;
        }
        if m.get("accounting_confirmed").is_some() {
            require(
                m["accounting_confirmed"].is_boolean(),
                "Invalid campus accounting confirmation",
            )?;
        }
        for key in ["cycle", "confirmed_month"] {
            if let Some(v) = m.get(key) {
                require(
                    v.as_str().is_some_and(|s| s.len() <= 128),
                    "Invalid campus accounting period",
                )?;
            }
        }
        let mode = text(m, "mode", "auto")?;
        if let Some(v) = m.get("scope") {
            require(
                field == "used_bytes" && v == "ipv4",
                "Invalid campus traffic scope",
            )?;
        }
        if m.get("period").is_some() || m.get("start_date").is_some() {
            require(
                field == "billing_cycle"
                    && mode == "manual"
                    && text(m, "kind", "")? == "text"
                    && matches!(text(m, "period", "")?, "monthly" | "yearly")
                    && m["start_date"].is_string(),
                "Invalid campus billing period",
            )?;
            require(
                date(text(m, "start_date", "")?).is_some(),
                "Invalid campus billing start date",
            )?;
        }
        require(
            matches!(
                mode,
                "auto" | "selector" | "manual" | "formula" | "disabled"
            ),
            "Invalid campus mapping mode",
        )?;
        if matches!(mode, "auto" | "selector") {
            require(
                m["selector"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty() && s.len() <= 2048),
                "Invalid campus selector",
            )?;
            require(
                matches!(m["kind"].as_str(), Some("bytes" | "currency" | "text")),
                "Invalid campus field kind",
            )?;
            require(
                m["unit"].as_str().is_some_and(|s| s.len() <= 16),
                "Invalid campus unit",
            )?;
            require(
                m["confidence"]
                    .as_f64()
                    .is_some_and(|n| (0.0..=1.0).contains(&n)),
                "Invalid campus confidence",
            )?;
        } else if mode == "manual" {
            require(
                m["unit"].as_str().is_some_and(|s| s.len() <= 16),
                "Invalid campus unit",
            )?;
            if text(m, "kind", "bytes")? == "text" {
                require(
                    m["value"]
                        .as_str()
                        .is_some_and(|s| !s.is_empty() && s.len() <= 128),
                    "Invalid manual campus text",
                )?;
            } else {
                require(
                    m["value"]
                        .as_f64()
                        .is_some_and(|n| n.is_finite() && n >= 0.0),
                    "Invalid manual campus value",
                )?;
            }
            if let Some(v) = m.get("cycle") {
                require(
                    v.as_str().is_some_and(|s| s.len() <= 128),
                    "Invalid campus cycle",
                )?;
            }
            if let Some(v) = m.get("reset_on_cycle") {
                require(v.is_boolean(), "Invalid campus cycle reset flag")?;
            }
        } else if mode == "formula" {
            require(
                m["formula"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty() && s.len() <= 512),
                "Invalid campus formula",
            )?;
            require(
                matches!(m["kind"].as_str(), Some("bytes" | "currency")),
                "Invalid campus formula kind",
            )?;
        }
    }
    Ok(())
}
fn measurement(snapshot: &Value) -> Answer {
    if let Some(v) = snapshot.get("measurement").filter(|v| !empty(v)) {
        return Ok(v.clone());
    }
    let mut raw = json!({});
    let details = &snapshot["details"];
    let units = &details["web_units"];
    let values = &details["web_values"];
    if let Some(units) = units.as_object() {
        for (field, unit) in units {
            let Some(unit) = unit.as_str() else {
                continue;
            };
            let value = values.get(field).unwrap_or(&snapshot[field]);
            if let (Some(value), Ok(factor)) = (value.as_f64(), factor(unit, 1000)) {
                raw[field] = json!({"value":value/factor,"unit":unit});
            }
        }
    }
    Ok(
        json!({"raw_readings":raw,"capture_radix":1000,"status":if empty(&raw){"needs_confirmation"}else{"recovered_source_units"},"basis":"portal_convention"}),
    )
}
fn alert_settings(settings: &Value) -> Result<(), String> {
    require(
        settings.as_object().is_some_and(|o| o.len() == 4),
        "Invalid campus alert settings",
    )?;
    for key in ["free_enabled", "balance_enabled"] {
        require(settings[key].is_boolean(), "Invalid campus alert switch")?;
    }
    for key in ["free_gb", "balance_cny"] {
        require(
            settings[key]
                .as_f64()
                .is_some_and(|n| n.is_finite() && (0.0..=1e6).contains(&n)),
            "Invalid campus alert threshold",
        )?;
    }
    Ok(())
}
fn local_day(ms: i64) -> Result<(i32, u32, u32), String> {
    let day = crate::statistics::current_civil_ms(ms)?;
    Ok((
        i32::from(day.year),
        u32::from(day.month),
        u32::from(day.day),
    ))
}
fn day_key((y, m, d): (i32, u32, u32)) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}
fn period(billing: &Value, today: (i32, u32, u32)) -> Result<String, String> {
    let p = text(billing, "period", "")?;
    if !matches!(p, "monthly" | "yearly") {
        return Ok(String::new());
    }
    let begin =
        date(text(billing, "start_date", "")?).ok_or("Invalid campus billing start date")?;
    if today < begin {
        return Ok(String::new());
    }
    let (mut year, mut month) = (today.0, if p == "monthly" { today.1 } else { begin.1 });
    let boundary = |y, m| (y, m, begin.2.min(month_days(y, m)));
    if today < boundary(year, month) {
        if p == "yearly" {
            year -= 1;
        } else if month == 1 {
            year -= 1;
            month = 12;
        } else {
            month -= 1;
        }
    }
    Ok(format!("{}/{p}", day_key(boundary(year, month))))
}
fn number(v: &Value, multiplier: f64) -> Option<f64> {
    v.as_f64()
        .map(|n| n * multiplier)
        .filter(|n| n.is_finite() && *n >= 0.0)
}
fn thresholds(config: &Value, rule: &Value, snapshot: &Value, now: i64) -> Answer {
    let mut result = json!({"low_free":false,"low_balance":false,"cycle":""});
    if !flag(config, "campus_enabled")
        || !rule.is_object()
        || !snapshot.is_object()
        || text(snapshot, "quality", "")? != "confirmed"
        || int(snapshot, "observed_ms") < int(rule, "updated_ms")
    {
        return Ok(result);
    }
    let settings = &config["campus_alerts"];
    let (free_enabled, balance_enabled) = (
        flag(settings, "free_enabled"),
        flag(settings, "balance_enabled"),
    );
    if !free_enabled && !balance_enabled {
        return Ok(result);
    }
    let fields = &rule["fields"];
    let billing = &fields["billing_cycle"];
    let today = local_day(now)?;
    let observed = local_day(int(snapshot, "observed_ms"))?;
    let month = format!("{:04}-{:02}", today.0, today.1);
    let portal_cycle = text(snapshot, "cycle_text", "")?;
    let has_period = billing.get("period").is_some();
    let cycle = if has_period {
        period(billing, today)?
    } else if text(billing, "mode", "")? == "manual" {
        text(billing, "value", "")?.into()
    } else {
        portal_cycle.into()
    };
    let same_month = today.0 == observed.0 && today.1 == observed.1;
    let valid = !cycle.is_empty()
        && if has_period {
            cycle == period(billing, observed)?
        } else {
            same_month
                && (portal_cycle.is_empty() || cycle == portal_cycle)
                && (cycle == month
                    || (cycle == portal_cycle
                        && today == observed
                        && (cycle.len() != 7 || cycle.as_bytes()[4] != b'-')))
        };
    if valid && (has_period || cycle == month) {
        result["cycle"] = json!(cycle);
    }
    let radix = config["campus_traffic_radix"].as_i64().unwrap_or(1024);
    let measurement = measurement(snapshot)?;
    let raw = &measurement["raw_readings"];
    let traffic = |v: &Value, unit: &str| factor(unit, radix).ok().and_then(|f| number(v, f));
    let value = |name: &str, bytes: bool| -> Result<Option<f64>, String> {
        let mapping = &fields[name];
        let mode = text(mapping, "mode", "disabled")?;
        if mode == "manual" {
            if flag(mapping, "reset_on_cycle") && (!valid || text(mapping, "cycle", "")? != cycle) {
                return Ok(None);
            }
            return Ok(if bytes {
                traffic(&mapping["value"], text(mapping, "unit", "B")?)
            } else {
                number(&mapping["value"], 1.0)
            });
        }
        if !matches!(mode, "auto" | "selector") {
            return Ok(None);
        }
        if !bytes {
            return Ok(number(&snapshot[name], 1.0));
        }
        let Some(reading) = raw.get(name) else {
            return Ok(None);
        };
        Ok(traffic(&reading["value"], text(reading, "unit", "")?))
    };
    if balance_enabled {
        result["low_balance"] = json!(
            value("balance", false)?
                .is_some_and(|n| n < settings["balance_cny"].as_f64().unwrap_or(0.0))
        );
    }
    if free_enabled {
        let mut free = value("free_remaining_bytes", true)?;
        if free.is_none() && valid {
            let quota = value("free_quota_bytes", true)?;
            let mut used = value("used_free_bytes", true)?;
            let mapping = &fields["used_free_bytes"];
            let formula: String = text(mapping, "formula", "")?
                .chars()
                .filter(|c| !c.is_ascii_whitespace())
                .collect();
            if used.is_none()
                && text(mapping, "mode", "")? == "formula"
                && formula == "min(used_bytes,free_quota_bytes)"
                && flag(mapping, "accounting_confirmed")
                && text(mapping, "cycle", "")? == cycle
                && (has_period || text(mapping, "confirmed_month", "")? == month)
            {
                used = value("used_bytes", true)?;
            }
            if let (Some(quota), Some(used)) = (quota, used) {
                free = Some((quota - used).max(0.0));
            }
        }
        let limit = settings["free_gb"].as_f64().unwrap_or(0.0) * factor("GB", radix)?;
        result["low_free"] = json!(free.is_some_and(|n| n < limit));
    }
    Ok(result)
}
pub fn call(operation: &str, p: &Value) -> Answer {
    match operation {
        "unit_factor" => Ok(json!(factor(text(p, "unit", "")?, int(p, "radix"))?)),
        "portal" => Ok(json!(portal(text(p, "value", "")?)?)),
        "origin" => Ok(json!(origin(text(p, "value", "")?)?)),
        "normalize_mapping" => {
            let mut v = p.clone();
            normalize(&mut v);
            Ok(v)
        }
        "validate_mapping" => {
            validate(p)?;
            Ok(Value::Null)
        }
        "measurement" => measurement(p),
        "validate_alerts" => {
            alert_settings(p)?;
            Ok(Value::Null)
        }
        "thresholds" => thresholds(&p["config"], &p["rule"], &p["snapshot"], int(p, "now_ms")),
        "rule_for" => {
            let origin = text(p, "origin", "")?;
            if origin.is_empty() {
                return Ok(Value::Null);
            }
            if let Some(rows) = p["rules"]["portals"].as_array() {
                for row in rows {
                    if text(row, "origin", "")?.eq_ignore_ascii_case(origin) {
                        return Ok(row.clone());
                    }
                }
            }
            Ok(Value::Null)
        }
        "load_rules" => {
            let file = Path::new(text(p, "directory", "")?).join("campus/rules.json");
            if !file.exists() {
                return Ok(json!({"format":1,"portals":[]}));
            }
            let mut rules: Value =
                serde_json::from_slice(&fs::read(&file).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            require(
                rules.is_object()
                    && rules["format"].as_f64() == Some(1.0)
                    && rules["portals"].as_array().is_some_and(|a| a.len() <= 256),
                "Campus mapping rules are invalid; original file preserved",
            )?;
            for rule in rules["portals"]
                .as_array_mut()
                .ok_or("Invalid campus rule document")?
            {
                require(
                    rule.is_object() && rule["origin"].is_string() && rule["fields"].is_object(),
                    "Campus mapping rule is invalid; original file preserved",
                )?;
                normalize(&mut rule["fields"]);
                validate(&rule["fields"])?;
            }
            Ok(rules)
        }
        "save_rules" => {
            let rules = &p["rules"];
            require(
                rules.is_object()
                    && rules["format"].as_f64() == Some(1.0)
                    && rules["portals"].is_array(),
                "Invalid campus rule document",
            )?;
            let directory = Path::new(text(p, "directory", "")?).join("campus");
            fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
            let bytes = serde_json::to_vec_pretty(rules).map_err(|e| e.to_string())?;
            atomic_write(
                &directory.join("rules.json"),
                &bytes,
                "Cannot write campus mapping rules",
                "Cannot write campus mapping rules",
                "Cannot publish campus mapping rules",
            )?;
            Ok(Value::Null)
        }
        "due_alerts" => {
            let thresholds = &p["thresholds"];
            let mut receipts = if p["receipts"].is_object() {
                p["receipts"].clone()
            } else {
                json!({})
            };
            let mut due = json!({});
            let now = int(p, "now_ms");
            for key in ["low_free", "low_balance"] {
                if !flag(thresholds, key) {
                    continue;
                }
                let previous = &receipts[key];
                let cycle = text(previous, "cycle", "")?;
                let current = text(thresholds, "cycle", "")?;
                let last = int(previous, "notified_ms");
                let repeated = if !cycle.is_empty() && !current.is_empty() {
                    cycle == current
                } else {
                    last > 0 && now.wrapping_sub(last) < 86400000
                };
                if !repeated {
                    receipts[key] = json!({"cycle":current,"notified_ms":now});
                    due[key] = json!(true);
                }
            }
            Ok(json!({"receipts":receipts,"due":due}))
        }
        _ => Err("Unknown campus operation".into()),
    }
}
