use crate::models::Answer;
use serde_json::{Value, json};
use std::cmp::Ordering;

#[derive(Clone)]
struct Version {
    numbers: Vec<String>,
    pre: Vec<String>,
}
fn numeric(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
fn identifiers(s: &str) -> bool {
    s.split('.')
        .all(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
}
fn number_compare(a: &str, b: &str) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}
impl Version {
    fn parse(text: &str) -> Result<Self, String> {
        if text.is_empty() || text.len() > 128 {
            return Err("Invalid semantic version".into());
        }
        let mut text = text;
        if let Some((base, build)) = text.split_once('+') {
            if !identifiers(build) {
                return Err("Invalid build metadata".into());
            }
            text = base;
        }
        let mut pre = Vec::new();
        if let Some((base, suffix)) = text.split_once('-') {
            if !identifiers(suffix)
                || suffix
                    .split('.')
                    .any(|s| numeric(s) && s.len() > 1 && s.starts_with('0'))
            {
                return Err("Invalid prerelease".into());
            }
            pre = suffix.split('.').map(str::to_owned).collect();
            text = base;
        }
        let numbers: Vec<String> = text.split('.').map(str::to_owned).collect();
        if numbers.len() != 3 {
            return Err("Version needs major.minor.patch".into());
        }
        if numbers
            .iter()
            .any(|s| !numeric(s) || (s.len() > 1 && s.starts_with('0')))
        {
            return Err("Invalid version number".into());
        }
        Ok(Self { numbers, pre })
    }
    fn from_parts(v: &Value) -> Result<Self, String> {
        let numbers = v["numbers"]
            .as_array()
            .ok_or("Invalid version parts")?
            .iter()
            .map(|n| {
                n.as_str()
                    .map(str::to_owned)
                    .ok_or("Invalid version parts".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let pre = v["pre"]
            .as_array()
            .ok_or("Invalid version parts")?
            .iter()
            .map(|n| {
                n.as_str()
                    .map(str::to_owned)
                    .ok_or("Invalid version parts".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?;
        if numbers.len() != 3 {
            return Err("Invalid version parts".into());
        }
        Ok(Self { numbers, pre })
    }
    fn compare(&self, other: &Self) -> Ordering {
        for (a, b) in self.numbers.iter().zip(&other.numbers) {
            let cmp = number_compare(a, b);
            if cmp != Ordering::Equal {
                return cmp;
            }
        }
        if self.pre.is_empty() || other.pre.is_empty() {
            return self.pre.is_empty().cmp(&other.pre.is_empty());
        }
        for (a, b) in self.pre.iter().zip(&other.pre) {
            if a == b {
                continue;
            }
            return match (numeric(a), numeric(b)) {
                (true, true) => number_compare(a, b),
                (true, false) => Ordering::Less,
                (false, true) => Ordering::Greater,
                _ => a.cmp(b),
            };
        }
        self.pre.len().cmp(&other.pre.len())
    }
}
fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key].as_str().ok_or_else(|| format!("Invalid {key}"))
}
fn version_tag(v: &Value) -> Result<&str, String> {
    let tag = text(v, "tag_name")?;
    let tag = tag.strip_prefix('v').unwrap_or(tag);
    Version::parse(tag)?;
    Ok(tag)
}
fn eligible(v: &Value, channel: &str) -> Result<bool, String> {
    let draft = match v.get("draft") {
        None => false,
        Some(v) => v.as_bool().ok_or("Invalid release draft")?,
    };
    if draft {
        return Ok(false);
    }
    let version = Version::parse(version_tag(v)?)?;
    if channel == "preview" {
        return Ok(true);
    }
    let pre = match v.get("prerelease") {
        None => false,
        Some(v) => v.as_bool().ok_or("Invalid prerelease flag")?,
    };
    Ok(!pre && version.pre.is_empty())
}
fn latest<'a>(list: &'a Value, channel: &str) -> Result<Option<&'a Value>, String> {
    if !matches!(channel, "stable" | "preview") {
        return Err("Invalid update channel".into());
    }
    let rows = list
        .as_array()
        .filter(|r| r.len() <= 100)
        .ok_or("Invalid release response")?;
    let mut best: Option<(&Value, Version)> = None;
    for row in rows {
        if eligible(row, channel) != Ok(true) {
            continue;
        }
        let Ok(version) = version_tag(row).and_then(Version::parse) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(_, prior)| version.compare(prior) == Ordering::Greater)
        {
            best = Some((row, version));
        }
    }
    Ok(best.map(|(v, _)| v))
}
pub fn trusted_url(url: &str, redirect: bool) -> bool {
    if url.len() > 4096
        || url.bytes().any(|b| matches!(b, b'\r' | b'\n' | b'\\'))
        || !url.starts_with("https://")
    {
        return false;
    }
    let Some(end) = url[8..].find('/').map(|i| i + 8) else {
        return false;
    };
    let host = &url[8..end];
    let path = &url[end..];
    if host.bytes().any(|b| matches!(b, b'@' | b':' | b'#' | b'%')) {
        return false;
    }
    match host {
        "api.github.com" => path.starts_with("/repos/zhangchengxuv/PulseTrace/releases"),
        "github.com" => {
            path == "/zhangchengxuv/PulseTrace/releases.atom"
                || path.starts_with("/zhangchengxuv/PulseTrace/releases/")
        }
        "gitee.com" => {
            path.starts_with("/api/v5/repos/zhangchenxuv/pulse-trace/releases")
                || path.starts_with("/zhangchenxuv/pulse-trace/releases/")
        }
        _ => {
            redirect
                && matches!(
                    host,
                    "release-assets.githubusercontent.com"
                        | "objects.githubusercontent.com"
                        | "gitee-release-file.oss-cn-beijing.aliyuncs.com"
                )
        }
    }
}
fn asset(release: &Value, files: &Value, source: &str) -> Answer {
    let version = version_tag(release)?;
    let list = files.as_array().ok_or("Invalid release attachments")?;
    let primary_name = format!("InputFlux-Setup-v{version}-x64.exe");
    let legacy_name = format!("PulseTrace-Setup-v{version}-x64.exe");
    let name = if list
        .iter()
        .any(|f| f.get("name").and_then(Value::as_str) == Some(primary_name.as_str()))
    {
        primary_name
    } else {
        legacy_name
    };
    let mut notes = release
        .get("body")
        .map_or(Ok(""), |v| v.as_str().ok_or("Invalid release notes"))?
        .to_owned();
    if notes.len() > 65536 {
        let mut end = 65536;
        while !notes.is_char_boundary(end) {
            end -= 1;
        }
        notes.truncate(end);
    }
    let page = format!(
        "{}/releases/tag/v{version}",
        if source == "github" {
            "https://github.com/zhangchengxuv/PulseTrace"
        } else {
            "https://gitee.com/zhangchenxuv/pulse-trace"
        }
    );
    let mut url = String::new();
    let mut checksum = String::new();
    let mut size = 0;
    for file in files.as_array().ok_or("Invalid release attachments")? {
        if !file.is_object() {
            continue;
        }
        let n = file
            .get("name")
            .map_or(Ok(""), |v| v.as_str().ok_or("Invalid attachment name"))?;
        if n == name {
            if !url.is_empty() {
                return Err("Duplicate installer attachment".into());
            }
            url = text(file, "browser_download_url")?.into();
            size = file["size"].as_u64().ok_or("Invalid attachment size")?;
        }
        if n == format!("{name}.sha256") {
            if !checksum.is_empty() {
                return Err("Duplicate checksum attachment".into());
            }
            checksum = text(file, "browser_download_url")?.into();
        }
    }
    if !(1024..=512 * 1024 * 1024).contains(&size)
        || !trusted_url(&url, false)
        || !trusted_url(&checksum, false)
    {
        return Err("Release has no valid x64 installer/checksum pair".into());
    }
    Ok(
        json!({"source":source,"version":version,"name":name,"url":url,"checksum_url":checksum,"sha256":"","notes":notes,"page":page,"size":size,"latency_ms":0}),
    )
}
pub fn call(operation: &str, p: &Value) -> Answer {
    match operation {
        "parse" => {
            let v = Version::parse(text(p, "text")?)?;
            Ok(json!({"numbers":v.numbers,"pre":v.pre}))
        }
        "compare" => {
            let a = Version::from_parts(&p["a"])?;
            let b = Version::from_parts(&p["b"])?;
            Ok(json!(match a.compare(&b) {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            }))
        }
        "trusted_url" => Ok(json!(trusted_url(
            text(p, "url")?,
            p["redirect"].as_bool().unwrap_or(false)
        ))),
        "github_release" => {
            let Some(row) = latest(&p["releases"], text(p, "channel")?)? else {
                return Ok(Value::Null);
            };
            asset(row, &row["assets"], "github")
        }
        "gitee_latest" => Ok(latest(&p["releases"], text(p, "channel")?)?
            .cloned()
            .unwrap_or(Value::Null)),
        "gitee_asset" => asset(&p["release"], &p["files"], "gitee"),
        "checksum" => {
            let input = text(p, "text")?;
            if input.len() > 4096 {
                return Err("Checksum file too large".into());
            }
            let fields: Vec<_> = input.split_ascii_whitespace().collect();
            if fields.len() != 2
                || fields[0].len() != 64
                || !fields[0].bytes().all(|b| b.is_ascii_hexdigit())
                || fields[1].strip_prefix('*').unwrap_or(fields[1]) != text(p, "filename")?
            {
                return Err("Invalid SHA-256 manifest".into());
            }
            Ok(json!(fields[0].to_ascii_lowercase()))
        }
        "choose" => {
            let installed = Version::parse(text(p, "current")?)?;
            let mut assets = Vec::new();
            for a in p["assets"].as_array().ok_or("Invalid update assets")? {
                let version = Version::parse(text(a, "version")?)?;
                if version.compare(&installed) == Ordering::Greater {
                    assets.push((a.clone(), version));
                }
            }
            assets.sort_by(|(a, av), (b, bv)| {
                bv.compare(av).then_with(|| {
                    a["latency_ms"]
                        .as_u64()
                        .unwrap_or(0)
                        .cmp(&b["latency_ms"].as_u64().unwrap_or(0))
                })
            });
            if let Some((top, _)) = assets.first().cloned() {
                assets.retain(|(a, _)| a["version"] == top["version"]);
                for (a, _) in &assets {
                    if a["sha256"].as_str().is_none_or(|s| s.len() != 64)
                        || a["sha256"] != top["sha256"]
                        || a["size"] != top["size"]
                        || a["name"] != top["name"]
                    {
                        return Err(
                            "Release sources disagree on installer size/SHA-256; update blocked"
                                .into(),
                        );
                    }
                }
            }
            Ok(Value::Array(assets.into_iter().map(|(a, _)| a).collect()))
        }
        _ => Err("Unknown update operation".into()),
    }
}
