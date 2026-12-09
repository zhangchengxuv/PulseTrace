use crate::models::Answer;
use serde_json::{Value, json};
fn flag(v: &Value, k: &str) -> bool {
    v[k].as_bool().unwrap_or(false)
}
fn active(v: &Value) -> bool {
    flag(v, "enabled") && !flag(v, "locked") && !flag(v, "suspended") && !flag(v, "quiescing")
}
pub fn call(op: &str, p: &Value) -> Answer {
    match op {
        "initial" => Ok(
            json!({"input_ready":false,"input_error":"","storage_error":"","network":{},"session":p["session"],"last_flush_ms":0,"mouse_clicks_session":0,"keyboard_presses_session":0,"version":p["version"],"config_version":1,"config_migration":if flag(p,"migrate"){"v0 -> v1; backup retained"}else{"current"}}),
        ),
        "status" => {
            let mut v = p["state"].clone();
            v["monitoring"] = p["flags"]["enabled"].clone();
            v["session_locked"] = p["flags"]["locked"].clone();
            v["suspended"] = p["flags"]["suspended"].clone();
            v["quiescing"] = p["flags"]["quiescing"].clone();
            v["collection_active"] = json!(active(&p["flags"]));
            v["config"] = p["config"].clone();
            Ok(v)
        }
        "zen_base" => {
            let state = &p["state"];
            let enabled = active(&p["flags"]) && !flag(&p["flags"], "worker_done");
            let rate = if enabled
                && state["network"].is_object()
                && state["network_error"].as_str().unwrap_or("").is_empty()
            {
                state["network"]["upload_bps"].as_f64().unwrap_or(0.0)
                    + state["network"]["download_bps"].as_f64().unwrap_or(0.0)
            } else {
                0.0
            };
            Ok(
                json!({"sample":{"time_ms":p["now_ms"],"input_ms":state["heartbeat_ms"].as_i64().unwrap_or(0),"session":state["session"],"active":enabled,"network_bps":rate,"keys":state["keyboard_presses_session"].as_u64().unwrap_or(0),"clicks":state["mouse_clicks_session"].as_u64().unwrap_or(0),"track":null},"music":enabled&&flag(&p["config"],"music_enabled")}),
            )
        }
        "zen_track" => {
            let mut sample = p["sample"].clone();
            for item in p["status"]["sessions"]
                .as_array()
                .ok_or("Invalid music sessions")?
            {
                if flag(item, "playing") && item["title"].as_str().is_some_and(|s| !s.is_empty()) {
                    sample["track"] = json!({"title":item["title"],"artist":item["artist"].as_str().unwrap_or("")});
                    break;
                }
            }
            Ok(sample)
        }
        "portal_context" => {
            let c = &p["config"];
            let url = c["campus_portal_url"].as_str().unwrap_or("");
            let origin = crate::campus::call("origin", &json!({"value":url}))?;
            let mut origins = Vec::new();
            if origin.as_str().is_some_and(|s| !s.is_empty()) {
                origins.push(origin.clone());
            }
            if let Some(allowed) = c["campus_allowed_origins"].as_array() {
                for value in allowed {
                    if let Ok(o) = crate::campus::call("origin", &json!({"value":value}))
                        && !origins.contains(&o)
                    {
                        origins.push(o);
                    }
                }
            }
            let mut rule =
                crate::campus::call("rule_for", &json!({"rules":p["rules"],"origin":origin}))?;
            if !rule.is_null() {
                rule["traffic_radix"] = json!(c["campus_traffic_radix"].as_i64().unwrap_or(1024));
            }
            Ok(
                json!({"enabled":flag(c,"campus_enabled"),"portal_url":url,"origin":origin,"allowed_origins":origins,"refresh_minutes":c["campus_refresh_minutes"].as_i64().unwrap_or(5),"rule":rule}),
            )
        }
        #[cfg(all(windows, feature = "sqlite"))]
        "retry_final" => Ok(crate::core_worker::retry_final(
            std::path::Path::new(p["directory"].as_str().ok_or("Invalid data directory")?),
            &p["batch"],
        )),
        _ => Err("Unknown core view operation".into()),
    }
}
