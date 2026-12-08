use crate::{
    models::Answer,
    packet::{self, Result as PacketResult},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
const FIELDS: [&str; 4] = ["ipv4_up", "ipv4_down", "ipv6_up", "ipv6_down"];
#[derive(Clone, Copy)]
struct Bin {
    minute: i64,
    bytes: [u64; 4],
    accepted: u64,
    rejected: u64,
    unsupported: u64,
    non_ip: u64,
}
impl Default for Bin {
    fn default() -> Self {
        Self {
            minute: -1,
            bytes: [0; 4],
            accepted: 0,
            rejected: 0,
            unsupported: 0,
            non_ip: 0,
        }
    }
}
pub struct Event<'a> {
    pub provider: bool,
    pub id: u16,
    pub version: u8,
    pub keyword: u64,
    pub time: i64,
    pub bytes: &'a [u8],
    pub start: i64,
    pub stop: i64,
    pub cutoff: i64,
}
pub struct Status {
    pub minute: i64,
    pub tick: u64,
    pub running: bool,
    pub start: u32,
    pub enable: u32,
    pub processing: u32,
}
#[derive(Clone)]
pub struct Data {
    pub index: u32,
    pub luid: u64,
    pub mac: [u8; 6],
    pub lost: u32,
    pub buffers_lost: u32,
    pub error: String,
    bins: [Bin; 120],
    archived: BTreeMap<(i64, u64), Value>,
    cumulative: [u64; 4],
    reasons: [u64; 9],
    previous: [u64; 4],
    last_tick: u64,
    previous_lost: u32,
    previous_buffers_lost: u32,
}
impl Default for Data {
    fn default() -> Self {
        Self {
            index: 0,
            luid: 0,
            mac: [0; 6],
            lost: 0,
            buffers_lost: 0,
            error: String::new(),
            bins: [Bin::default(); 120],
            archived: BTreeMap::new(),
            cumulative: [0; 4],
            reasons: [0; 9],
            previous: [0; 4],
            last_tick: 0,
            previous_lost: 0,
            previous_buffers_lost: 0,
        }
    }
}
pub fn owner(name: &str) -> u32 {
    let Some(rest) = name.strip_prefix("PulseTrace.Ndis.") else {
        return 0;
    };
    let Some((pid, generation)) = rest.split_once('.') else {
        return 0;
    };
    if pid.is_empty()
        || generation.is_empty()
        || !pid
            .bytes()
            .chain(generation.bytes())
            .all(|c| c.is_ascii_digit())
    {
        return 0;
    }
    pid.parse::<u32>().unwrap_or(0)
}
pub(crate) fn merge(mut record: Value, old: &Value) -> Value {
    for k in ["events_lost", "buffers_lost"] {
        record[k] = json!(
            record[k]
                .as_u64()
                .unwrap_or(0)
                .max(old[k].as_u64().unwrap_or(0))
        );
    }
    for k in [
        "ipv4_up",
        "ipv4_down",
        "ipv6_up",
        "ipv6_down",
        "accepted",
        "rejected",
        "unsupported",
    ] {
        record[k] = json!(
            record[k]
                .as_u64()
                .unwrap_or(0)
                .wrapping_add(old[k].as_u64().unwrap_or(0))
        );
    }
    if old["quality"] == "incomplete_observation" {
        record["quality"] = json!("incomplete_observation");
    }
    record
}
impl Data {
    pub fn event(&mut self, e: Event<'_>) {
        if !e.provider || e.id != 1001 || e.bytes.len() < 12 {
            return;
        }
        if (e.cutoff != 0 && e.time >= e.cutoff)
            || (e.start != 0 && e.time < e.start)
            || (e.stop != 0 && e.time >= e.stop)
        {
            return;
        }
        let index = u32::from_le_bytes(e.bytes[..4].try_into().unwrap_or_default());
        if index != self.index {
            return;
        }
        let size = u32::from_le_bytes(e.bytes[8..12].try_into().unwrap_or_default());
        let minute = e.time.wrapping_sub(116444736000000000) / 600000000;
        if minute < 0 {
            return;
        }
        let b = &mut self.bins[minute as usize % 120];
        if b.minute != minute {
            *b = Bin {
                minute,
                ..Bin::default()
            };
        }
        let flags = e.keyword;
        if e.version != 0
            || flags & 0xc0000000 != 0xc0000000
            || flags & 0x2000000 != 0
            || size as usize > e.bytes.len() - 12
            || flags & (1 | 0x10000) == 0
        {
            b.rejected = b.rejected.wrapping_add(1);
            self.reasons[8] = self.reasons[8].wrapping_add(1);
            return;
        }
        let packet = packet::account(
            &e.bytes[12..12 + (size as usize).min(128)],
            size,
            &self.mac,
            if flags & 0x10000 != 0 { 105 } else { 1 },
        );
        if packet.result == PacketResult::NonIp {
            b.non_ip = b.non_ip.wrapping_add(1);
            return;
        }
        let direction = flags & 0x300000000;
        if packet.result != PacketResult::Accepted
            || !matches!(direction, 0x100000000 | 0x200000000)
            || (packet.upload != 0) != (direction == 0x100000000)
        {
            b.rejected = b.rejected.wrapping_add(1);
            let reason = if packet.result == PacketResult::Accepted {
                4
            } else {
                packet.result as usize
            };
            self.reasons[reason] = self.reasons[reason].wrapping_add(1);
            if matches!(
                packet.result,
                PacketResult::UnsupportedJumbogram | PacketResult::UnsupportedLink
            ) {
                b.unsupported = b.unsupported.wrapping_add(1);
            }
            return;
        }
        b.accepted = b.accepted.wrapping_add(1);
        let slot = (if packet.family == 4 { 0 } else { 2 }) + usize::from(packet.upload == 0);
        b.bytes[slot] = b.bytes[slot].wrapping_add(u64::from(packet.ip_bytes));
        self.cumulative[slot] = self.cumulative[slot].wrapping_add(u64::from(packet.ip_bytes));
    }
    fn record(&self, b: &Bin) -> Value {
        json!({"minute":b.minute,"interface_id":self.luid.to_string(),"ipv4_up":b.bytes[0],"ipv4_down":b.bytes[1],"ipv6_up":b.bytes[2],"ipv6_down":b.bytes[3],"source":"etw_ndis","basis":"ip_total_length","quality":if self.lost!=0||self.buffers_lost!=0||b.rejected!=0||!self.error.is_empty(){"incomplete_observation"}else{"observed_unverified_reference"},"accepted":b.accepted,"rejected":b.rejected,"unsupported":b.unsupported,"events_lost":self.lost,"buffers_lost":self.buffers_lost})
    }
    pub fn archive(&mut self) {
        for b in &self.bins {
            if b.minute >= 0 {
                let key = (b.minute, self.luid);
                let mut record = self.record(b);
                if let Some(old) = self.archived.get(&key) {
                    record = merge(record, old);
                }
                self.archived.insert(key, record);
            }
        }
        self.bins = [Bin::default(); 120];
        self.previous = [0; 4];
        self.last_tick = 0;
    }
    pub fn start_reset(&mut self) {
        self.cumulative = [0; 4];
        self.previous = [0; 4];
        self.last_tick = 0;
        self.reasons = [0; 9];
        self.error.clear();
        self.lost = 0;
        self.buffers_lost = 0;
        self.previous_lost = 0;
        self.previous_buffers_lost = 0;
    }
    pub fn snapshot(&mut self, s: Status) -> Value {
        let mut records = self.archived.clone();
        for b in &self.bins {
            if b.minute >= s.minute - 119 {
                let key = (b.minute, self.luid);
                let mut record = self.record(b);
                if let Some(old) = records.get(&key) {
                    record = merge(record, old);
                }
                records.insert(key, record);
            }
        }
        self.archived.retain(|(m, _), _| *m >= s.minute - 119);
        let mut rows = Vec::new();
        let mut sums = [0u64; 4];
        let (mut observed, mut incomplete) = (false, false);
        for ((minute, luid), r) in &records {
            if *minute < s.minute - 119 {
                continue;
            }
            for metric in [
                "ipv4_up",
                "ipv4_down",
                "ipv6_up",
                "ipv6_down",
                "accepted",
                "rejected",
                "events_lost",
                "buffers_lost",
            ] {
                rows.push(json!({"minute":r["minute"],"module":"network_ip","metric":format!("{}/{metric}",r["interface_id"].as_str().unwrap_or("")),"value":r[metric],"ip_record":r}));
            }
            rows.push(json!({"minute":r["minute"],"module":"network_ip","metric":format!("{}/quality_state",r["interface_id"].as_str().unwrap_or("")),"value":i32::from(r["quality"]=="incomplete_observation"),"ip_record":r}));
            if *luid == self.luid {
                for i in 0..4 {
                    sums[i] = sums[i].wrapping_add(r[FIELDS[i]].as_u64().unwrap_or(0));
                }
                observed |= r["accepted"].as_u64().unwrap_or(0) > 0;
                incomplete |= r["quality"] == "incomplete_observation";
            }
        }
        let sampled = s.running && self.error.is_empty() && self.last_tick != 0;
        let has_data = self.cumulative.iter().any(|v| *v != 0);
        let loss = sampled
            && (self.lost > self.previous_lost || self.buffers_lost > self.previous_buffers_lost);
        let mut rates = Vec::new();
        for i in 0..4 {
            rates.push(
                if sampled
                    && has_data
                    && self.cumulative[i] >= self.previous[i]
                    && (!loss || self.cumulative[i] > self.previous[i])
                {
                    json!(
                        (self.cumulative[i] - self.previous[i]) as f64 * 1000.0
                            / s.tick.wrapping_sub(self.last_tick).max(1) as f64
                    )
                } else {
                    Value::Null
                },
            );
            self.previous[i] = self.cumulative[i];
        }
        self.last_tick = s.tick;
        self.previous_lost = self.lost;
        self.previous_buffers_lost = self.buffers_lost;
        let status = json!({"rejection_reasons":self.reasons,"available":observed,"running":s.running,"reference_validated":false,"interface_id":self.luid.to_string(),"source":"ETW NDIS-PacketCapture","basis":"IP 层长度；IPv4 Total Length / IPv6 40 + Payload Length","quality":if incomplete{"incomplete_observation"}else{"observed_unverified_reference"},"rates":rates,"rates_incomplete":loss,"bytes":sums,"error":self.error,"start_status":s.start,"enable_status":s.enable,"process_status":s.processing,"events_lost":self.lost,"buffers_lost":self.buffers_lost,"note":"真实接口观测值，尚待独立抓包对照；不等于校园网账单。丢包/分片捕获/卸载/加密/WDS/jumbogram 会报告不完整，不估算补齐。"});
        json!({"status":status,"rows":rows})
    }
    pub fn call(&mut self, op: &str, p: &Value) -> Answer {
        match op {
            "owner" => Ok(json!(owner(
                p["name"].as_str().ok_or("Invalid trace name")?
            ))),
            "configure" => {
                self.index = p["index"].as_u64().ok_or("Invalid interface index")? as u32;
                self.luid = p["luid"].as_u64().ok_or("Invalid interface identifier")?;
                self.mac = serde_json::from_value(p["mac"].clone()).map_err(|e| e.to_string())?;
                Ok(Value::Null)
            }
            "start_reset" => {
                self.start_reset();
                Ok(Value::Null)
            }
            "archive" => {
                self.archive();
                Ok(Value::Null)
            }
            "meta" => {
                self.lost = p["lost"].as_u64().unwrap_or(0) as u32;
                self.buffers_lost = p["buffers_lost"].as_u64().unwrap_or(0) as u32;
                self.error = p["error"].as_str().unwrap_or("").into();
                Ok(Value::Null)
            }
            "event" => {
                let raw = p["bytes"]
                    .as_array()
                    .filter(|v| v.len() <= 65535)
                    .ok_or("Invalid event size")?;
                let mut bytes = Vec::with_capacity(raw.len());
                for v in raw {
                    bytes.push(
                        v.as_u64()
                            .filter(|v| *v <= 255)
                            .ok_or("Invalid event byte")? as u8,
                    );
                }
                self.event(Event {
                    provider: p["provider"].as_bool().unwrap_or(true),
                    id: p["id"].as_u64().unwrap_or(1001) as u16,
                    version: p["version"].as_u64().unwrap_or(0) as u8,
                    keyword: p["keyword"].as_u64().unwrap_or(0),
                    time: p["time"].as_i64().unwrap_or(0),
                    bytes: &bytes,
                    start: p["start"].as_i64().unwrap_or(0),
                    stop: p["stop"].as_i64().unwrap_or(0),
                    cutoff: p["cutoff"].as_i64().unwrap_or(0),
                });
                Ok(Value::Null)
            }
            "snapshot" => Ok(self.snapshot(Status {
                minute: p["minute"].as_i64().ok_or("Invalid protocol minute")?,
                tick: p["tick"].as_u64().ok_or("Invalid protocol tick")?,
                running: p["running"].as_bool().unwrap_or(false),
                start: p["start_status"].as_u64().unwrap_or(21) as u32,
                enable: p["enable_status"].as_u64().unwrap_or(21) as u32,
                processing: p["process_status"].as_u64().unwrap_or(0) as u32,
            })),
            _ => Err("Unknown protocol capture operation".into()),
        }
    }
}
