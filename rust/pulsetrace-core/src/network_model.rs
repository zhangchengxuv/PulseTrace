use crate::models::Answer;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str, String> {
    v[k].as_str()
        .ok_or_else(|| format!("Invalid interface {k}"))
}
fn uint(v: &Value, k: &str) -> Result<u64, String> {
    v[k].as_u64()
        .ok_or_else(|| format!("Invalid interface {k}"))
}
fn flag(v: &Value, k: &str) -> bool {
    v[k].as_bool().unwrap_or(false)
}
pub fn select(candidates: &[Value], selected: &str, previous: &str) -> Result<String, String> {
    if !selected.is_empty() {
        return Ok(selected.into());
    }
    let mut best: Option<&Value> = None;
    for c in candidates {
        if !flag(c, "up") || !flag(c, "physical") {
            continue;
        }
        if let Some(old) = best {
            let cost = uint(c, "default_cost")?;
            let old_cost = uint(old, "default_cost")?;
            if cost > old_cost || (cost == old_cost && text(c, "id")? != previous) {
                continue;
            }
        }
        best = Some(c);
    }
    best.map(|c| text(c, "id").map(str::to_owned))
        .unwrap_or_else(|| Ok(String::new()))
}
#[derive(Clone)]
struct Previous {
    input: u64,
    output: u64,
    up: bool,
    name: String,
}
#[derive(Default, Clone)]
pub struct Network {
    previous: BTreeMap<String, Previous>,
    totals: BTreeMap<(i64, String), u64>,
    last_selected: String,
    last_tick: u64,
    was_enabled: bool,
    sequence: u64,
}
impl Network {
    fn total(&mut self, minute: i64, metric: String, value: u64) {
        let bin = self.totals.entry((minute, metric)).or_insert(0);
        *bin = bin.wrapping_add(value);
    }
    fn event(&mut self, events: &mut Vec<Value>, kind: &str, id: &str, name: &str, observed: i64) {
        self.sequence = self.sequence.wrapping_add(1);
        events.push(json!({"sequence":self.sequence,"kind":kind,"interface_id":id,"name":name,"observed_ms":observed}));
    }
    fn consume(&mut self, p: &Value) -> Answer {
        let now = uint(p, "tick")?;
        let elapsed = if self.last_tick != 0 {
            now.wrapping_sub(self.last_tick) as f64 / 1000.0
        } else {
            0.0
        };
        self.last_tick = now;
        let minute = p["minute"].as_i64().ok_or("Invalid network minute")?;
        let enabled = flag(p, "enabled");
        let observed = p["observed_ms"].as_i64().ok_or("Invalid network time")?;
        let candidates = p["interfaces"]
            .as_array()
            .ok_or("Invalid network interfaces")?;
        let chosen = select(candidates, text(p, "selected")?, &self.last_selected)?;
        let mut seen = BTreeSet::new();
        let mut interfaces = Vec::new();
        let mut events = Vec::new();
        let (mut in_rate, mut out_rate) = (0.0, 0.0);
        let mut ready = false;
        let mut capture =
            json!({"enabled":false,"physical":false,"index":0,"luid":0,"mac":[0,0,0,0,0,0]});
        for r in candidates {
            let id = text(r, "id")?;
            let up = flag(r, "up");
            let physical = flag(r, "physical");
            let kind = uint(r, "type")?;
            let name = text(r, "name")?;
            seen.insert(id.to_owned());
            if id == chosen
                && physical
                && up
                && r["mac"].as_array().is_some_and(|a| a.len() == 6)
                && matches!(kind, 6 | 71)
            {
                capture = json!({"enabled":enabled,"physical":true,"index":r["index"],"luid":r["luid"],"mac":r["mac"]});
            }
            interfaces.push(json!({"id":id,"name":name,"description":r["description"],"up":up,"physical":physical,"type":match kind{71=>"Wi-Fi",6=>"Ethernet",23|131=>"VPN/Tunnel",_=>"Virtual/Other"},"ipv4_configured":flag(r,"ipv4_configured"),"ipv6_configured":flag(r,"ipv6_configured")}));
            let old = self.previous.get(id).cloned();
            if enabled && (!self.was_enabled || old.as_ref().is_none_or(|v| v.up != up)) {
                self.total(
                    minute,
                    format!("link/{id}/{}", if up { "up" } else { "down" }),
                    1,
                );
                let event = if !self.was_enabled || old.is_none() {
                    "observed"
                } else if up {
                    "connected"
                } else {
                    "disconnected"
                };
                self.event(&mut events, event, id, name, observed);
            }
            let input = uint(r, "in_octets")?;
            let output = uint(r, "out_octets")?;
            if id == chosen
                && up
                && enabled
                && id == self.last_selected
                && elapsed > 0.0
                && let Some(old) = old.filter(|v| v.up)
            {
                ready = true;
                let input = input.saturating_sub(old.input);
                let output = output.saturating_sub(old.output);
                in_rate = input as f64 / elapsed;
                out_rate = output as f64 / elapsed;
                for (metric, value) in [
                    ("interface_download_bytes".to_owned(), input),
                    ("interface_upload_bytes".to_owned(), output),
                    (format!("bytes/{id}/download"), input),
                    (format!("bytes/{id}/upload"), output),
                ] {
                    self.total(minute, metric, value);
                }
            }
            self.previous.insert(
                id.into(),
                Previous {
                    input,
                    output,
                    up,
                    name: name.into(),
                },
            );
        }
        let removed: Vec<_> = self
            .previous
            .iter()
            .filter(|(id, _)| !seen.contains(*id))
            .map(|(id, v)| (id.clone(), v.clone()))
            .collect();
        for (id, previous) in removed {
            if enabled && previous.up {
                self.event(&mut events, "removed", &id, &previous.name, observed);
            }
            self.previous.remove(&id);
        }
        if enabled && !self.last_selected.is_empty() && self.last_selected != chosen {
            self.total(minute, format!("selection/{chosen}"), 1);
            self.event(&mut events, "selection_changed", &chosen, "", observed);
        }
        self.last_selected = chosen.clone();
        self.was_enabled = enabled;
        self.totals.retain(|(m, _), _| *m >= minute - 120);
        let rows:Vec<_>=self.totals.iter().map(|((minute,metric),value)|json!({"minute":minute,"module":"network","metric":metric,"value":value})).collect();
        let status = json!({"interfaces":interfaces,"selected":chosen,"download_bps":in_rate,"upload_bps":out_rate,"interface_rates_ready":ready,"protocol_split_supported":false,"protocol_split_reason":"当前普通权限后端仅提供所选接口总 octet。IPv4/IPv6 分项未知；不以总量推算。不等于应用净荷或校园网计费。","connectivity_reason":"地址族标志表示已配置地址，不证明互联网可达。物理接口与 TUN 分开，绝不相加。","ipv4_internet":p["ipv4_internet"],"ipv6_internet":p["ipv6_internet"],"internet_hint_source":"Windows Network List Manager 系统级连通性提示；不是所选接口端到端探测，不产生本程序主动探测流量。"});
        Ok(json!({"status":status,"rows":rows,"events":events,"capture":capture}))
    }
    pub fn call(&mut self, op: &str, p: &Value) -> Answer {
        match op {
            "select" => Ok(json!(select(
                p["candidates"]
                    .as_array()
                    .ok_or("Invalid network candidates")?,
                text(p, "selected")?,
                text(p, "previous")?
            )?)),
            "consume" => self.consume(p),
            #[cfg(all(windows, feature = "native-windows"))]
            "sample" => {
                let mut observed = crate::network_native::observe(text(p, "selected")?.is_empty())?;
                for k in ["minute", "enabled", "selected"] {
                    observed[k] = p[k].clone();
                }
                self.consume(&observed)
            }
            "reset" => {
                self.previous.clear();
                self.last_tick = 0;
                self.was_enabled = false;
                Ok(Value::Null)
            }
            "finish" => {
                let mut sample = p["sample"].clone();
                sample["status"]["protocol_capture"] = p["protocol_capture"].clone();
                sample["status"]["protocol_split_available"] =
                    p["protocol_capture"]["available"].clone();
                sample["status"]["protocol_split_reason"] = json!(
                    "已接入 ETW NDIS 物理接口 IP 分族观测；显示真实观测值与数据质量，尚待独立抓包对照验收。"
                );
                if !flag(&sample["capture"], "physical") {
                    sample["status"]["protocol_capture"]["available"] = json!(false);
                    sample["status"]["protocol_split_available"] = json!(false);
                    sample["status"]["protocol_capture"]["error"] = json!(
                        "请选择已连接的物理 WLAN / Ethernet 接口；TUN、VPN 和回环不会与物理接口相加。"
                    );
                }
                Ok(sample)
            }
            _ => Err("Unknown network monitor operation".into()),
        }
    }
}
