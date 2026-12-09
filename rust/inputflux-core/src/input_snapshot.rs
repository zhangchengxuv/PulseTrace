use crate::{keyboard, models::Answer, mouse};
use serde_json::{Value, json};
use std::collections::BTreeMap;
#[derive(Default, Clone)]
pub struct Snapshot {
    coverage: BTreeMap<i64, u64>,
    last_ms: i64,
    pending: BTreeMap<String, Value>,
}
fn row(minute: i64, module: &str, metric: impl AsRef<str>, value: u64) -> Value {
    json!({"minute":minute,"module":module,"metric":metric.as_ref(),"value":value})
}
fn clicks(v: &mouse::Counts) -> u64 {
    v.clicks.iter().fold(0u64, |a, b| a.wrapping_add(*b))
}
pub struct Input<'a> {
    pub mice: &'a [mouse::Minute],
    pub keys: &'a [keyboard::Minute],
    pub lifetime: &'a [mouse::Counts; 5],
    pub diagnostics: &'a mouse::Diagnostics,
    pub keyboard_total: u64,
    pub keyboard_capacity: u64,
    pub minute: i64,
    pub now_ms: i64,
    pub active: bool,
}
impl Snapshot {
    pub fn pause(&mut self, clear: bool) {
        self.last_ms = 0;
        if clear {
            self.coverage.clear();
            self.pending.clear();
        }
    }
    pub fn tick(&mut self, input: Input<'_>) -> Value {
        let mut out = Vec::new();
        let now = input.now_ms;
        let minute = input.minute;
        if input.active && self.last_ms > 0 && now > self.last_ms && now - self.last_ms < 5000 {
            let mut begin = self.last_ms;
            while begin < now {
                let end = now.min((begin / 60000 + 1) * 60000);
                let bin = self.coverage.entry(begin / 60000).or_insert(0);
                *bin = bin.wrapping_add((end - begin) as u64);
                begin = end;
            }
        }
        self.last_ms = now;
        self.coverage.retain(|m, _| *m >= minute - 119);
        for (m, value) in &self.coverage {
            out.push(row(*m, "coverage", "observed_ms", *value));
        }
        const SOURCES: [&str; 5] = [
            "device_reported",
            "no_device",
            "injected_reported",
            "touchpad_reported",
            "unknown",
        ];
        const BUTTONS: [&str; 5] = ["left", "right", "middle", "mouse4", "mouse5"];
        for m in input.mice {
            for (i, source) in m.sources.iter().enumerate() {
                let total = clicks(source);
                if total != 0 {
                    out.push(row(
                        m.utc_minute,
                        "mouse",
                        format!("source/{}/clicks", SOURCES[i]),
                        total,
                    ));
                }
            }
            let mut total = mouse::Counts::default();
            for source in &m.sources {
                total.add(source);
            }
            for (i, button) in BUTTONS.iter().enumerate() {
                if total.clicks[i] != 0 {
                    out.push(row(m.utc_minute, "mouse", button, total.clicks[i]));
                }
                if total.temporal_double_clicks[i] != 0 {
                    out.push(row(
                        m.utc_minute,
                        "mouse",
                        format!("double/{button}"),
                        total.temporal_double_clicks[i],
                    ));
                }
            }
            for (name, value) in [
                ("wheel_up_events", total.wheel_up_events),
                ("wheel_down_events", total.wheel_down_events),
                ("wheel_up_delta", total.wheel_up_delta),
                ("wheel_down_delta", total.wheel_down_delta),
                ("horizontal_events", total.horizontal_events),
            ] {
                if value != 0 {
                    out.push(row(m.utc_minute, "mouse", name, value));
                }
            }
            if total.horizontal_events != 0 {
                out.push(json!({"minute":m.utc_minute,"module":"mouse","metric":"horizontal_delta","value":total.horizontal_delta}));
            }
        }
        for k in input.keys {
            if k.minute >= minute - 119 {
                for i in 0..keyboard::KEY_SLOTS {
                    if k.presses[i] != 0 {
                        out.push(row(k.minute, "keyboard", i.to_string(), k.presses[i]));
                    }
                    if k.repeats[i] != 0 {
                        out.push(row(k.minute, "repeat", i.to_string(), k.repeats[i]));
                    }
                }
            }
        }
        let mut total = mouse::Counts::default();
        for s in input.lifetime {
            total.add(s);
        }
        for r in &out {
            self.pending.insert(
                json!([r["minute"], r["module"], r["metric"]]).to_string(),
                r.clone(),
            );
        }
        json!({"rows":out,"patch":{"mouse_clicks_session":clicks(&total),"keyboard_presses_session":input.keyboard_total,"keyboard_state_capacity_events":input.keyboard_capacity,"heartbeat_ms":now,"mouse_diagnostics":{"duplicate_downs":input.diagnostics.duplicate_downs,"state_capacity_events":input.diagnostics.state_capacity_events}}})
    }
    pub fn call(&mut self, op: &str, _: &Value) -> Answer {
        match op {
            "drain" => Ok(json!(
                std::mem::take(&mut self.pending)
                    .into_values()
                    .collect::<Vec<_>>()
            )),
            "reset" => {
                self.pause(true);
                Ok(Value::Null)
            }
            "pause" => {
                self.pause(false);
                Ok(Value::Null)
            }
            _ => Err("Unknown input snapshot operation".into()),
        }
    }
}
