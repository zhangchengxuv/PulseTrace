//! Owned business state behind opaque handles while the native host migrates.
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub type Answer = Result<Value, String>;
fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}
fn uint(v: &Value, key: &str) -> u64 {
    v[key].as_u64().unwrap_or_default()
}
fn int(v: &Value, key: &str) -> i64 {
    v[key].as_i64().unwrap_or_default()
}

#[derive(Clone, Default)]
struct UsageObservation {
    tick: u64,
    last_input: u64,
    utc_ms: i64,
    identity: String,
    name: String,
    path: String,
    valid: bool,
}
impl UsageObservation {
    fn from(v: &Value) -> Self {
        Self {
            tick: uint(v, "tick"),
            last_input: uint(v, "last_input"),
            utc_ms: int(v, "utc_ms"),
            identity: text(v, "identity"),
            name: text(v, "name"),
            path: text(v, "path"),
            valid: v["valid"].as_bool().unwrap_or(false),
        }
    }
}

#[derive(Clone)]
pub struct Usage {
    previous: Option<UsageObservation>,
    gaps: u64,
    anchor_tick: u64,
    anchor_utc: i64,
    last_credited_utc: i64,
    buckets: BTreeMap<(i64, String), Value>,
}
impl Default for Usage {
    fn default() -> Self {
        Self {
            previous: None,
            gaps: 0,
            anchor_tick: 0,
            anchor_utc: 0,
            last_credited_utc: i64::MIN,
            buckets: BTreeMap::new(),
        }
    }
}
impl Usage {
    fn observe(&mut self, s: UsageObservation, idle: u64) {
        if self.previous.is_none() {
            self.anchor_tick = s.tick;
            self.anchor_utc = s.utc_ms;
        }
        if let Some(p) = self.previous.as_ref().filter(|p| s.tick > p.tick) {
            let elapsed = s.tick - p.tick;
            let wall = s.utc_ms.wrapping_sub(p.utc_ms);
            let mapped = self
                .anchor_utc
                .wrapping_add(s.tick.wrapping_sub(self.anchor_tick) as i64);
            if elapsed > 2500
                || wall.wrapping_sub(elapsed as i64).unsigned_abs() > 1500
                || s.utc_ms.wrapping_sub(mapped).unsigned_abs() > 1500
            {
                self.gaps = self.gaps.wrapping_add(1);
                self.anchor_tick = s.tick;
                self.anchor_utc = s.utc_ms;
            } else if p.valid && !p.identity.is_empty() {
                let (a, b) = (p.tick, s.tick);
                let threshold = idle.wrapping_mul(1000);
                let old_end = p.last_input.wrapping_add(threshold).clamp(a, b);
                let new_input = s.last_input > p.last_input && s.last_input <= b;
                let new_begin = if new_input {
                    s.last_input.clamp(a, b)
                } else {
                    b
                };
                let new_end = if new_input {
                    s.last_input.wrapping_add(threshold).clamp(new_begin, b)
                } else {
                    b
                };
                let overlap =
                    |x: u64, y: u64, lo: u64, hi: u64| y.min(hi).saturating_sub(x.max(lo));
                let mut begin = a;
                while begin < b {
                    let utc = self
                        .anchor_utc
                        .wrapping_add(begin.wrapping_sub(self.anchor_tick) as i64);
                    if utc < 0 {
                        self.gaps = self.gaps.wrapping_add(1);
                        break;
                    }
                    if utc < self.last_credited_utc {
                        self.gaps = self.gaps.wrapping_add(1);
                        begin += (b - begin).min((self.last_credited_utc - utc) as u64);
                        continue;
                    }
                    let end = b.min(begin + (60000 - utc % 60000) as u64);
                    let active = if s.last_input < p.last_input {
                        0
                    } else {
                        overlap(begin, end, a, old_end) + overlap(begin, end, new_begin, new_end)
                            - overlap(begin, end, new_begin, old_end.min(new_end))
                    };
                    let key = (utc / 60000, p.identity.clone());
                    if !self.buckets.contains_key(&key) && self.buckets.len() >= 20000 {
                        self.gaps = self.gaps.wrapping_add(1);
                        break;
                    }
                    let row=self.buckets.entry(key).or_insert_with(||json!({"minute":utc/60000,
                        "key":p.identity,"name":p.name,"path":p.path,"foreground_ms":0u64,"active_ms":0u64}));
                    row["foreground_ms"] =
                        json!(uint(row, "foreground_ms").wrapping_add(end - begin));
                    row["active_ms"] =
                        json!(uint(row, "active_ms").wrapping_add(active.min(end - begin)));
                    self.last_credited_utc = utc + (end - begin) as i64;
                    begin = end;
                }
            }
        }
        self.previous = Some(s);
    }
    pub fn call(&mut self, operation: &str, p: &Value) -> Answer {
        match operation {
            "observe" => {
                self.observe(
                    UsageObservation::from(&p["sample"]),
                    uint(p, "idle_seconds"),
                );
                Ok(Value::Null)
            }
            "reset" => {
                self.previous = None;
                Ok(Value::Null)
            }
            "clear" => {
                self.previous = None;
                self.buckets.clear();
                self.last_credited_utc = i64::MIN;
                Ok(Value::Null)
            }
            "rows" => Ok(Value::Array(self.buckets.values().cloned().collect())),
            "gaps" => Ok(json!(self.gaps)),
            "persisted_before" => {
                let minute = int(p, "minute");
                self.buckets.retain(|(m, _), _| *m >= minute);
                Ok(Value::Null)
            }
            _ => Err("Unknown usage operation".into()),
        }
    }
}

#[derive(Clone, Default)]
struct Song {
    session: String,
    player: String,
    title: String,
    artist: String,
    album: String,
    track: i64,
    position_ms: i64,
    duration_ms: i64,
    playing: bool,
}
impl Song {
    fn from(v: &Value) -> Self {
        Self {
            session: text(v, "session"),
            player: text(v, "player"),
            title: text(v, "title"),
            artist: text(v, "artist"),
            album: text(v, "album"),
            track: int(v, "track"),
            position_ms: v["position_ms"].as_i64().unwrap_or(-1),
            duration_ms: v["duration_ms"].as_i64().unwrap_or(-1),
            playing: v["playing"].as_bool().unwrap_or(false),
        }
    }
    fn identity(&self) -> String {
        json!([
            normalize(&self.title),
            normalize(&self.artist),
            normalize(&self.album),
            self.track,
            self.duration_ms,
            if self.artist.is_empty() || self.album.is_empty() || self.duration_ms <= 0 {
                &self.session
            } else {
                ""
            }
        ])
        .to_string()
    }
}

#[cfg(windows)]
fn normalize(text: &str) -> String {
    type Normalize = unsafe extern "system" fn(i32, *const u16, i32, *mut u16, i32) -> i32;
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
    static NORMALIZE: std::sync::OnceLock<Option<Normalize>> = std::sync::OnceLock::new();
    let normalize = NORMALIZE.get_or_init(|| {
        let name: Vec<u16> = "normaliz.dll\0".encode_utf16().collect();
        // SAFETY: load only from System32. The constant export has the documented
        // NormalizeString signature; keep the DLL loaded while its pointer lives.
        unsafe {
            let module = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), 0x800);
            if module.is_null() {
                return None;
            }
            let address = GetProcAddress(module, c"NormalizeString".as_ptr().cast());
            if address.is_null() {
                None
            } else {
                Some(std::mem::transmute::<*const std::ffi::c_void, Normalize>(
                    address,
                ))
            }
        }
    });
    unsafe extern "C" {
        fn iswspace(c: u16) -> i32;
        fn towlower(c: u16) -> u16;
    }
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return String::new();
    }
    // SAFETY: lengths match the initialized UTF-16 buffers. Windows writes no
    // more than the supplied destination capacity; no pointers escape the call.
    unsafe {
        let count = normalize.map_or(0, |f| {
            f(5, wide.as_ptr(), wide.len() as i32, std::ptr::null_mut(), 0)
        });
        if count > 0 {
            let mut normalized = vec![0u16; count as usize];
            let size = normalize.map_or(0, |f| {
                f(
                    5,
                    wide.as_ptr(),
                    wide.len() as i32,
                    normalized.as_mut_ptr(),
                    count,
                )
            });
            if size > 0 {
                normalized.truncate(size as usize);
                wide = normalized;
            }
        }
        let mut clean = Vec::with_capacity(wide.len());
        let mut space = false;
        for c in wide {
            if iswspace(c) != 0 {
                space = !clean.is_empty();
                continue;
            }
            if space {
                clean.push(32);
            }
            space = false;
            clean.push(towlower(c));
        }
        String::from_utf16_lossy(&clean)
    }
}
#[cfg(not(windows))]
fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[derive(Clone)]
struct Session {
    song: Song,
    key: String,
    tick: u64,
    continuous: u64,
    utc: i64,
    counted: bool,
}
#[derive(Clone, Default)]
pub struct Music {
    sessions: BTreeMap<String, Session>,
    buckets: BTreeMap<String, Value>,
}
impl Music {
    fn observe(&mut self, values: Vec<Song>, tick: u64, utc: i64, threshold: u64) {
        let mut seen = BTreeSet::new();
        for s in values {
            if s.session.is_empty()
                || s.title.is_empty()
                || !matches!(s.player.as_str(), "qq" | "netease")
                || !seen.insert(s.session.clone())
            {
                continue;
            }
            let key = s.identity();
            let Some(p) = self
                .sessions
                .get_mut(&s.session)
                .filter(|p| p.key == key && p.song.player == s.player)
            else {
                self.sessions.insert(
                    s.session.clone(),
                    Session {
                        song: s,
                        key,
                        tick,
                        continuous: 0,
                        utc,
                        counted: false,
                    },
                );
                continue;
            };
            let dt = tick.saturating_sub(p.tick);
            let wall = utc.wrapping_sub(p.utc);
            if dt == 0 && wall == 0 {
                if !s.playing || !p.song.playing {
                    p.continuous = 0;
                }
                p.song = s;
                continue;
            }
            let bounded = dt > 0
                && dt <= 7500
                && wall >= 0
                && wall.wrapping_sub(dt as i64).unsigned_abs() <= 1500;
            let (mut looped, mut seek) = (false, false);
            if s.position_ms >= 0 && p.song.position_ms >= 0 && bounded {
                let delta = s.position_ms.wrapping_sub(p.song.position_ms);
                looped = s.duration_ms > 0
                    && p.song.position_ms >= s.duration_ms - 7500
                    && s.position_ms <= 7500
                    && delta < -10000;
                seek = delta < -1000 || delta > dt as i64 + 2500;
            }
            if looped {
                p.continuous = 0;
                p.counted = false;
            }
            if !bounded || !s.playing || !p.song.playing || seek {
                p.continuous = 0;
            } else {
                let before = p.continuous;
                p.continuous = p.continuous.wrapping_add(dt);
                let mut start = utc.wrapping_sub(dt as i64);
                let mut remaining = dt;
                let threshold = threshold.wrapping_mul(1000);
                let qualifies = !p.counted && p.continuous >= threshold;
                let qualifies_at = start.wrapping_add((threshold - before.min(threshold)) as i64);
                while remaining > 0 {
                    let minute = start / 60000;
                    let part = remaining.min((60000 - start % 60000) as u64);
                    let id = json!([minute, s.player, key]).to_string();
                    let row = self.buckets.entry(id).or_insert_with(|| {
                        json!({"minute":minute,"player":s.player,
                        "key":key,"title":s.title,"artist":s.artist,"album":s.album,
                        "duration_ms":s.duration_ms,"played_ms":0,"plays":0})
                    });
                    row["played_ms"] = json!(int(row, "played_ms").wrapping_add(part as i64));
                    if qualifies && !p.counted && qualifies_at <= start.wrapping_add(part as i64) {
                        row["plays"] = json!(int(row, "plays").wrapping_add(1));
                        p.counted = true;
                    }
                    start = start.wrapping_add(part as i64);
                    remaining -= part;
                }
            }
            p.song = s;
            p.tick = tick;
            p.utc = utc;
        }
        self.sessions.retain(|id, _| seen.contains(id));
    }
    pub fn call(&mut self, operation: &str, p: &Value) -> Answer {
        match operation {
            "observe" => {
                let rows = p["values"].as_array().ok_or("Invalid music observations")?;
                self.observe(
                    rows.iter().map(Song::from).collect(),
                    uint(p, "tick"),
                    int(p, "utc_ms"),
                    uint(p, "threshold"),
                );
                Ok(Value::Null)
            }
            "reset" => {
                for s in self.sessions.values_mut() {
                    s.tick = 0;
                    s.continuous = 0;
                    s.song.playing = false;
                }
                Ok(Value::Null)
            }
            "clear" => {
                self.sessions.clear();
                self.buckets.clear();
                Ok(Value::Null)
            }
            "rows" => Ok(Value::Array(self.buckets.values().cloned().collect())),
            "persisted_before" => {
                let minute = int(p, "minute");
                self.buckets.retain(|_, v| int(v, "minute") >= minute);
                Ok(Value::Null)
            }
            "identity" => Ok(json!(Song::from(p).identity())),
            "player" => {
                let source = text(p, "source").to_ascii_lowercase();
                Ok(json!(if source == "qqmusic.exe"
                    || source == "qqmusic"
                    || source.starts_with("tencent.qqmusic_")
                    || source.starts_with("tencenttechnology(shenzhen)co.ltd.qqmusic_")
                {
                    "qq"
                } else if source == "cloudmusic.exe"
                    || source == "cloudmusic"
                    || source.starts_with("netease.cloudmusic_")
                {
                    "netease"
                } else {
                    ""
                }))
            }
            _ => Err("Unknown music operation".into()),
        }
    }
}

pub enum Model {
    #[cfg(all(windows, feature = "native-windows"))]
    MusicNative(Box<crate::music_native::Capture>),
    #[cfg(all(windows, feature = "sqlite"))]
    Traffic(Box<crate::rankings_native::Capture>),
    #[cfg(all(windows, feature = "native-windows"))]
    UsageNative(Box<crate::usage_native::Capture>),
    ProcessData(crate::process_data::Data),
    #[cfg(all(windows, feature = "native-windows"))]
    Process(Box<crate::collector_client::Process>),
    NdisData(Box<crate::ndis_data::Data>),
    #[cfg(all(windows, feature = "native-windows"))]
    Ndis(Box<crate::collector_client::Ndis>),
    Network(crate::network_model::Network),
    CoreView,
    Input(crate::input_snapshot::Snapshot),
    Usage(Usage),
    Music(Music),
    Update,
    Rankings(crate::rankings::Accumulator),
    Tracker(crate::rankings::Tracker),
    Protocol,
    Pending,
    Campus,
    Settings,
    Buckets(Box<crate::statistics::Buckets>),
    #[cfg(feature = "sqlite")]
    Database(crate::database::Database),
    #[cfg(feature = "sqlite")]
    Monthly(Box<crate::monthly::Monthly>),
}
impl Model {
    pub fn new(kind: u32) -> Option<Self> {
        match kind {
            #[cfg(all(windows, feature = "native-windows"))]
            22 => Some(Self::MusicNative(Box::new(
                crate::music_native::Capture::new(),
            ))),
            #[cfg(all(windows, feature = "sqlite"))]
            21 => Some(Self::Traffic(Box::new(
                crate::rankings_native::Capture::new(),
            ))),
            #[cfg(all(windows, feature = "native-windows"))]
            20 => Some(Self::UsageNative(Box::new(
                crate::usage_native::Capture::new(),
            ))),
            18 => Some(Self::ProcessData(crate::process_data::Data::default())),
            #[cfg(all(windows, feature = "native-windows"))]
            19 => Some(Self::Process(Box::new(
                crate::collector_client::Process::new(),
            ))),
            16 => Some(Self::NdisData(Box::default())),
            #[cfg(all(windows, feature = "native-windows"))]
            17 => Some(Self::Ndis(Box::new(crate::collector_client::Ndis::new()))),
            15 => Some(Self::Network(crate::network_model::Network::default())),
            14 => Some(Self::CoreView),
            13 => Some(Self::Input(crate::input_snapshot::Snapshot::default())),
            1 => Some(Self::Usage(Usage::default())),
            2 => Some(Self::Music(Music::default())),
            3 => Some(Self::Update),
            4 => Some(Self::Rankings(crate::rankings::Accumulator::default())),
            5 => Some(Self::Tracker(crate::rankings::Tracker::default())),
            6 => Some(Self::Protocol),
            7 => Some(Self::Pending),
            8 => Some(Self::Campus),
            9 => Some(Self::Settings),
            11 => Some(Self::Buckets(Box::default())),
            #[cfg(feature = "sqlite")]
            10 => Some(Self::Database(crate::database::Database::default())),
            #[cfg(feature = "sqlite")]
            12 => Some(Self::Monthly(Box::default())),
            _ => None,
        }
    }
    pub fn call(&mut self, operation: &str, p: &Value) -> Answer {
        match self {
            #[cfg(all(windows, feature = "native-windows"))]
            Self::MusicNative(v) => v.call(operation, p),
            #[cfg(all(windows, feature = "sqlite"))]
            Self::Traffic(v) => v.call(operation, p),
            #[cfg(all(windows, feature = "native-windows"))]
            Self::UsageNative(v) => v.call(operation, p),
            Self::ProcessData(v) => v.call(operation, p),
            #[cfg(all(windows, feature = "native-windows"))]
            Self::Process(v) => v.call(operation, p),
            Self::NdisData(v) => v.call(operation, p),
            #[cfg(all(windows, feature = "native-windows"))]
            Self::Ndis(v) => v.call(operation, p),
            Self::Network(v) => v.call(operation, p),
            Self::CoreView => crate::core_view::call(operation, p),
            Self::Input(v) => v.call(operation, p),
            Self::Usage(v) => v.call(operation, p),
            Self::Music(v) => v.call(operation, p),
            Self::Update => crate::update::call(operation, p),
            Self::Rankings(v) => v.call(operation, p),
            Self::Tracker(v) => v.call(operation, p),
            Self::Protocol => crate::protocol::call(operation, p),
            Self::Pending => crate::pending::call(operation, p),
            Self::Campus => crate::campus::call(operation, p),
            Self::Settings => crate::settings::call(operation, p),
            Self::Buckets(v) => v.call(operation, p),
            #[cfg(feature = "sqlite")]
            Self::Database(v) => v.call(operation, p),
            #[cfg(feature = "sqlite")]
            Self::Monthly(v) => v.call(operation, p),
        }
    }
    pub fn counter(&self) -> u64 {
        match self {
            Self::Usage(v) => v.gaps,
            Self::Rankings(v) => v.capacity(),
            _ => 0,
        }
    }
    pub fn duplicate(&self) -> Option<Self> {
        Some(match self {
            #[cfg(all(windows, feature = "native-windows"))]
            Self::MusicNative(_) => return None,
            #[cfg(all(windows, feature = "sqlite"))]
            Self::Traffic(_) => return None,
            #[cfg(all(windows, feature = "native-windows"))]
            Self::UsageNative(_) => return None,
            Self::ProcessData(v) => Self::ProcessData(v.clone()),
            #[cfg(all(windows, feature = "native-windows"))]
            Self::Process(_) => return None,
            Self::NdisData(v) => Self::NdisData(v.clone()),
            #[cfg(all(windows, feature = "native-windows"))]
            Self::Ndis(_) => return None,
            Self::Network(v) => Self::Network(v.clone()),
            Self::CoreView => Self::CoreView,
            Self::Input(v) => Self::Input(v.clone()),
            Self::Usage(v) => Self::Usage(v.clone()),
            Self::Music(v) => Self::Music(v.clone()),
            Self::Rankings(v) => Self::Rankings(v.clone()),
            Self::Tracker(v) => Self::Tracker(v.clone()),
            Self::Buckets(v) => Self::Buckets(v.clone()),
            Self::Update => Self::Update,
            Self::Protocol => Self::Protocol,
            Self::Pending => Self::Pending,
            Self::Campus => Self::Campus,
            Self::Settings => Self::Settings,
            #[cfg(feature = "sqlite")]
            Self::Database(_) => return None,
            #[cfg(feature = "sqlite")]
            Self::Monthly(_) => return None,
        })
    }
}
