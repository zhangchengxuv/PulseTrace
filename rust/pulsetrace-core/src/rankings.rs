use crate::models::Answer;
use serde_json::{Value, json};
use std::collections::BTreeMap;
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}
fn uint(v: &Value, key: &str) -> u64 {
    v[key].as_u64().unwrap_or_default()
}
fn sane(s: &str, max: usize) -> bool {
    s.len() <= max && !s.bytes().any(|c| c < 32 || c == 127)
}
pub(crate) fn identity(raw: &str, reported: &str) -> Value {
    if !sane(raw, 2048) || !sane(reported, 256) {
        return json!({"key":"unknown","name":"","path":"","attribution":"unknown"});
    }
    let path = raw.replace('/', "\\");
    let p = path.as_bytes();
    if p.len() > 3 && p[0].is_ascii_alphabetic() && p[1] == b':' && p[2] == b'\\' {
        let mut components = Vec::new();
        for part in path[3..].split('\\') {
            match part {
                "" | "." => {}
                ".." => {
                    components.pop();
                }
                _ => components.push(part),
            }
        }
        let mut canonical = format!("{}\\{}", &path[..2], components.join("\\"));
        if !components.is_empty()
            && (path.ends_with('\\') || path.ends_with("\\.") || path.ends_with("\\.."))
        {
            canonical.push('\\');
        }
        let leaf = canonical.rsplit('\\').next().unwrap_or_default();
        return json!({"key":format!("exe:{}",canonical.to_ascii_lowercase()),"name":leaf,"path":canonical,
            "attribution":if leaf.eq_ignore_ascii_case("svchost.exe"){"shared_service_process"}else{"executable_path"}});
    }
    if !reported.is_empty() {
        json!({"key":format!("name:{}",reported.to_ascii_lowercase()),"name":reported,"path":"","attribution":"reported_name_only"})
    } else {
        json!({"key":"unknown","name":"","path":"","attribution":"unknown"})
    }
}
fn domain(raw: &str) -> String {
    if raw.is_empty() || !sane(raw, 1024) || raw.bytes().any(|b| b"/@:?#[\\] ".contains(&b)) {
        return String::new();
    }
    let host = raw.strip_suffix('.').unwrap_or(raw);
    if host.parse::<std::net::IpAddr>().is_ok() {
        return String::new();
    }
    let Some(host) = idn(host) else {
        return String::new();
    };
    let host = host.to_ascii_lowercase();
    if host.len() > 253
        || host.trim_end_matches('.').split('.').any(|s| {
            s.is_empty()
                || s.len() > 63
                || s.starts_with('-')
                || s.ends_with('-')
                || !s
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
    {
        return String::new();
    }
    host
}
#[cfg(windows)]
fn idn(host: &str) -> Option<String> {
    type Idn = unsafe extern "system" fn(u32, *const u16, i32, *mut u16, i32) -> i32;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(
            name: *const u16,
            file: *mut std::ffi::c_void,
            flags: u32,
        ) -> *mut std::ffi::c_void;
        fn GetProcAddress(
            module: *mut std::ffi::c_void,
            name: *const u8,
        ) -> *const std::ffi::c_void;
    }
    static IDN: std::sync::OnceLock<Option<Idn>> = std::sync::OnceLock::new();
    let function = IDN.get_or_init(|| {
        let dll: Vec<u16> = "normaliz.dll\0".encode_utf16().collect();
        // SAFETY: system-only DLL and a fixed export with the documented IdnToAscii
        // signature. The module remains loaded while the cached pointer lives.
        unsafe {
            let module = LoadLibraryExW(dll.as_ptr(), std::ptr::null_mut(), 0x800);
            if module.is_null() {
                return None;
            }
            let p = GetProcAddress(module, c"IdnToAscii".as_ptr().cast());
            if p.is_null() {
                None
            } else {
                Some(std::mem::transmute::<*const std::ffi::c_void, Idn>(p))
            }
        }
    });
    let f = (*function)?;
    let wide: Vec<u16> = host.encode_utf16().collect();
    let mut ascii = [0u16; 254];
    // SAFETY: UTF-16 source and destination lengths match their valid buffers.
    let length = unsafe { f(2, wide.as_ptr(), wide.len() as i32, ascii.as_mut_ptr(), 254) };
    if !(1..=253).contains(&length) || ascii[..length as usize].iter().any(|c| *c > 127) {
        return None;
    }
    Some(
        ascii[..length as usize]
            .iter()
            .map(|c| *c as u8 as char)
            .collect(),
    )
}
#[cfg(not(windows))]
fn idn(host: &str) -> Option<String> {
    host.is_ascii().then(|| host.to_owned())
}

fn started(s: &str) -> i64 {
    let bytes = s.as_bytes();
    if bytes.len() < 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return -1;
    }
    let field = |at: usize, len: usize| -> Option<i64> {
        let p = bytes.get(at..at + len)?;
        if p.iter().any(|b| !b.is_ascii_digit()) {
            return None;
        }
        Some(p.iter().fold(0, |n, b| n * 10 + i64::from(b - b'0')))
    };
    let Some((y, m, d, h, min, sec)) = (|| {
        Some((
            field(0, 4)?,
            field(5, 2)?,
            field(8, 2)?,
            field(11, 2)?,
            field(14, 2)?,
            field(17, 2)?,
        ))
    })() else {
        return -1;
    };
    if y < 1970
        || !(1..=12).contains(&m)
        || !(1..=31).contains(&d)
        || h > 23
        || min > 59
        || sec > 59
    {
        return -1;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if d > days[(m - 1) as usize] {
        return -1;
    }
    let mut at = 19;
    let mut ms = 0;
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        let mut digits = 0;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            if digits < 3 {
                ms = ms * 10 + i64::from(bytes[at] - b'0');
            }
            digits += 1;
            at += 1;
        }
        if digits == 0 || digits > 9 {
            return -1;
        }
        for _ in digits..3 {
            ms *= 10;
        }
    }
    let offset = if at + 1 == bytes.len() && bytes[at] == b'Z' {
        0
    } else if at + 6 == bytes.len() && matches!(bytes[at], b'+' | b'-') && bytes[at + 3] == b':' {
        let (Some(hour), Some(minute)) = (field(at + 1, 2), field(at + 4, 2)) else {
            return -1;
        };
        if hour > 23 || minute > 59 {
            return -1;
        }
        (hour * 60 + minute) * if bytes[at] == b'+' { 1 } else { -1 }
    } else {
        return -1;
    };
    let mut total_days = 0;
    for year in 1970..y {
        total_days += if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
            366
        } else {
            365
        };
    }
    total_days += days[..(m - 1) as usize].iter().sum::<i64>() + d - 1;
    ((total_days * 24 + h) * 60 + min) * 60000 + sec * 1000 + ms - offset * 60000
}

#[derive(Clone, Default)]
pub struct Accumulator {
    bins: BTreeMap<String, Value>,
    capacity: u64,
}
impl Accumulator {
    pub fn capacity(&self) -> u64 {
        self.capacity
    }
    fn add(&mut self, p: &Value) {
        let minute = p["minute"].as_i64().unwrap_or(-1);
        let family = p["family"].as_i64().unwrap_or(-1);
        let (up, down) = (uint(p, "upload"), uint(p, "download"));
        if minute < 0 || !matches!(family, 0 | 4 | 6) || (up == 0 && down == 0) {
            return;
        }
        let (source, kind) = (text(p, "source"), text(p, "kind"));
        let mut id = p["identity"].clone();
        let mut quality = uint(p, "quality");
        let mut key = format!("{minute}/{source}/{kind}/{family}/{}", text(&id, "key"));
        if !self.bins.contains_key(&key) && self.bins.len() >= 32768 {
            self.capacity = self.capacity.wrapping_add(1);
            id = json!({"key":"overflow","name":"","path":"","attribution":"capacity_overflow"});
            quality |= 32;
            key = format!("{minute}/{source}/{kind}/{family}/overflow");
            if !self.bins.contains_key(&key) && self.bins.len() >= 32800 {
                return;
            }
        }
        let row = self.bins.entry(key).or_insert_with(|| {
            json!({"minute":minute,"source":source,"kind":kind,
            "key":id["key"],"name":id["name"],"path":id["path"],"attribution":id["attribution"],
            "family":family,"upload":0u64,"download":0u64,"quality":0u64})
        });
        for (field, value) in [("upload", up), ("download", down)] {
            let prior = uint(row, field);
            let limit = i64::MAX as u64;
            if value > limit - prior {
                row[field] = json!(limit);
                quality |= 32;
            } else {
                row[field] = json!(prior + value);
            }
        }
        row["quality"] = json!(uint(row, "quality") | quality);
    }
    pub fn call(&mut self, op: &str, p: &Value) -> Answer {
        match op {
            "add" => {
                self.add(p);
                Ok(Value::Null)
            }
            "rows" => Ok(Value::Array(self.bins.values().cloned().collect())),
            "clear" => {
                self.bins.clear();
                self.capacity = 0;
                Ok(Value::Null)
            }
            "clear_domains" => {
                self.bins.retain(|_, v| text(v, "kind") != "domain");
                Ok(Value::Null)
            }
            "discard_before" => {
                let minute = p["minute"].as_i64().unwrap_or(0);
                self.bins
                    .retain(|_, v| v["minute"].as_i64().unwrap_or(-1) >= minute);
                Ok(Value::Null)
            }
            "identity" => Ok(identity(text(p, "path"), text(p, "name"))),
            #[cfg(all(windows, feature = "native-windows"))]
            "icon" => Ok(json!(crate::icons_native::application_icon(text(
                p, "path"
            )))),
            "domain" => Ok(json!(domain(text(p, "host")))),
            _ => Err("Unknown ranking operation".into()),
        }
    }
}
#[derive(Clone)]
struct Connection {
    up: u64,
    down: u64,
    fingerprint: String,
}
#[derive(Clone, Default)]
pub struct Tracker {
    previous: BTreeMap<String, Connection>,
    last: i64,
    upload: u64,
    download: u64,
    gap: bool,
}
fn counter(v: &Value, key: &str) -> Result<u64, String> {
    v[key]
        .as_u64()
        .filter(|n| *n <= 9007199254740991)
        .ok_or("Invalid connection byte counter".into())
}
impl Tracker {
    fn consume(&mut self, doc: &Value, time: i64, domains: bool) -> Answer {
        let empty = Vec::new();
        let connections = if doc.get("connections") == Some(&Value::Null) {
            &empty
        } else {
            doc["connections"]
                .as_array()
                .ok_or("Connection snapshot exceeds capacity")?
        };
        if connections.len() > 16384 {
            return Err("Connection snapshot exceeds capacity".into());
        }
        let (upload, download) = (counter(doc, "uploadTotal")?, counter(doc, "downloadTotal")?);
        let restart = self.last != 0 && (upload < self.upload || download < self.download);
        let first = self.last == 0;
        let gap = self.gap || (!first && (time <= self.last || time - self.last > 10000));
        let (mut resets, mut baseline, mut unknown) = (0, 0, 0);
        let mut next = BTreeMap::new();
        let mut pending = Accumulator::default();
        for connection in connections {
            let id = connection["id"]
                .as_str()
                .ok_or("Invalid or duplicate connection ID")?;
            if id.is_empty() || !sane(id, 256) || next.contains_key(id) {
                return Err("Invalid or duplicate connection ID".into());
            }
            let (up, down) = (
                counter(connection, "upload")?,
                counter(connection, "download")?,
            );
            let meta = &connection["metadata"];
            if !meta.is_object() {
                return Err("Invalid connection metadata".into());
            }
            let process = identity(text(meta, "processPath"), text(meta, "process"));
            let host = domain(text(meta, "host"));
            let destination = text(meta, "destinationIP");
            let network = text(meta, "network");
            if !sane(destination, 128) || !sane(network, 32) {
                return Err("Invalid connection metadata".into());
            }
            let family = match destination.parse::<std::net::IpAddr>() {
                Ok(std::net::IpAddr::V4(_)) => 4,
                Ok(std::net::IpAddr::V6(_)) => 6,
                _ => 0,
            };
            let start = text(connection, "start");
            if !sane(start, 128) {
                return Err("Invalid connection start".into());
            }
            let fingerprint = format!(
                "{start}|{}|{host}|{destination}|{network}",
                text(&process, "key")
            );
            let old = self.previous.get(id);
            let fresh = old.is_none();
            let started = started(start);
            let new_during_observation =
                !first && !restart && fresh && started > self.last && started <= time;
            next.insert(
                id.to_owned(),
                Connection {
                    up,
                    down,
                    fingerprint: fingerprint.clone(),
                },
            );
            if first
                || restart
                || start.is_empty()
                || (!new_during_observation
                    && (fresh || old.is_some_and(|o| o.fingerprint != fingerprint)))
            {
                baseline += 1;
                continue;
            }
            let reset = old.is_some_and(|old| up < old.up || down < old.down);
            if reset {
                resets += 1;
            }
            let du = old.map_or(up, |o| up.saturating_sub(o.up));
            let dd = old.map_or(down, |o| down.saturating_sub(o.down));
            let quality = 1
                | if gap || restart { 2 } else { 0 }
                | if reset { 4 } else { 0 }
                | if matches!(
                    text(&process, "attribution"),
                    "unknown" | "reported_name_only"
                ) {
                    8
                } else {
                    0
                };
            pending.add(&json!({"minute":time/60000,"source":"mihomo","kind":"app","identity":process,"family":family,"upload":du,"download":dd,"quality":quality}));
            if domains {
                if host.is_empty() {
                    unknown += 1;
                }
                let id = json!({"key":if host.is_empty(){"unknown"}else{&host},"name":host,"path":"","attribution":if host.is_empty(){"unknown"}else{"mihomo_metadata_host"}});
                pending.add(&json!({"minute":time/60000,"source":"mihomo","kind":"domain","identity":id,"family":family,"upload":du,"download":dd,"quality":quality|if host.is_empty(){8}else{0}}));
            }
        }
        let vanished = self
            .previous
            .keys()
            .filter(|id| !next.contains_key(*id))
            .count();
        let mut rows: Vec<_> = pending.bins.into_values().collect();
        if vanished > 0 {
            for row in &mut rows {
                row["quality"] = json!(uint(row, "quality") | 2);
            }
        }
        self.previous = next;
        self.last = time;
        self.upload = upload;
        self.download = download;
        self.gap = false;
        Ok(
            json!({"rows":rows,"status":{"state":"observing","quality":"sampled_incomplete","connections":self.previous.len(),
            "baseline_connections":baseline,"vanished_connections":vanished,"counter_resets":resets,"gap":gap,"core_restart":restart,
            "unknown_domains":unknown,"last_sample_ms":time,"closed_tail_observed":false}}),
        )
    }
    pub fn call(&mut self, op: &str, p: &Value) -> Answer {
        match op {
            "consume" => self.consume(
                &p["document"],
                p["time_ms"].as_i64().ok_or("Invalid sample time")?,
                p["domains"].as_bool().unwrap_or(false),
            ),
            "reset" => {
                *self = Self {
                    gap: true,
                    ..Self::default()
                };
                Ok(Value::Null)
            }
            "interrupt" => {
                self.gap = true;
                Ok(Value::Null)
            }
            _ => Err("Unknown connection tracker operation".into()),
        }
    }
}
