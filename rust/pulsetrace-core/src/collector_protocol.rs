//! Restricted collector commands. No executable, filesystem path, SQL, filter
//! expression, account name or process handle can be supplied by a pipe client.
use crate::collector_security::Answer;
use serde_json::Value;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Ndis,
    Process,
}
impl Kind {
    pub fn code(self) -> u32 {
        match self {
            Self::Ndis => 1,
            Self::Process => 2,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Ndis => "ndis",
            Self::Process => "process",
        }
    }
}
#[derive(Debug, PartialEq)]
pub(crate) enum Request {
    Hello { kind: Kind, client: String },
    Configure { enabled: bool, selected: String },
    Snapshot { ack: Option<u64> },
    Close,
}
pub(crate) fn identifier(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit())
}
pub(crate) fn parse(bytes: &[u8]) -> Answer<Request> {
    if bytes.is_empty() || bytes.len() > crate::collector_io::MAX_REQUEST {
        return Err("COLLECTOR_MESSAGE_CAPACITY".into());
    }
    let p: Value = serde_json::from_slice(bytes).map_err(|_| "COLLECTOR_INVALID_REQUEST")?;
    let object = p.as_object().ok_or("COLLECTOR_INVALID_REQUEST")?;
    let text = |key: &str| p[key].as_str().ok_or("COLLECTOR_INVALID_REQUEST");
    let (request, allowed) = match text("operation")? {
        "hello" => {
            if p["version"].as_u64() != Some(1) {
                return Err("COLLECTOR_VERSION_MISMATCH".into());
            }
            let kind = match text("kind")? {
                "ndis" => Kind::Ndis,
                "process" => Kind::Process,
                _ => return Err("COLLECTOR_INVALID_REQUEST".into()),
            };
            let client = text("client")?;
            if !identifier(client) {
                return Err("COLLECTOR_INVALID_REQUEST".into());
            }
            (
                Request::Hello {
                    kind,
                    client: client.to_ascii_lowercase(),
                },
                &["operation", "version", "kind", "client"][..],
            )
        }
        "configure" => {
            let enabled = p["enabled"].as_bool().ok_or("COLLECTOR_INVALID_REQUEST")?;
            let selected = if object.contains_key("selected") {
                text("selected")?
            } else {
                ""
            };
            if selected.len() > 20 || !selected.bytes().all(|c| c.is_ascii_digit()) {
                return Err("COLLECTOR_INVALID_REQUEST".into());
            }
            if !selected.is_empty() && selected.parse::<u64>().is_err() {
                return Err("COLLECTOR_INVALID_REQUEST".into());
            }
            (
                Request::Configure {
                    enabled,
                    selected: selected.into(),
                },
                &["operation", "enabled", "selected"][..],
            )
        }
        "snapshot" => {
            let ack = if object.contains_key("ack") {
                Some(p["ack"].as_u64().ok_or("COLLECTOR_INVALID_REQUEST")?)
            } else {
                None
            };
            (Request::Snapshot { ack }, &["operation", "ack"][..])
        }
        "close" => (Request::Close, &["operation"][..]),
        _ => return Err("COLLECTOR_INVALID_REQUEST".into()),
    };
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err("COLLECTOR_INVALID_REQUEST".into());
    }
    Ok(request)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_commands_and_bounded_identifiers() {
        assert_eq!(
            parse(br#"{"operation":"configure","enabled":true,"selected":"42"}"#).unwrap(),
            Request::Configure {
                enabled: true,
                selected: "42".into()
            }
        );
        assert_eq!(
            parse(br#"{"operation":"snapshot","ack":7}"#).unwrap(),
            Request::Snapshot { ack: Some(7) }
        );
        for invalid in [br#"{"operation":"hello","version":2,"kind":"process","client":"0123456789abcdef0123456789abcdef"}"#.as_slice(),br#"{"operation":"hello","version":1,"kind":"shell","client":"0123456789abcdef0123456789abcdef"}"#,br#"{"operation":"configure","enabled":1}"#,br#"{"operation":"configure","enabled":true,"selected":"../file"}"#,br#"{"operation":"configure","enabled":true,"selected":"18446744073709551616"}"#,br#"{"operation":"snapshot","ack":-1}"#,br#"{"operation":"close","path":"other"}"#,b"[]",b"null"]{assert!(parse(invalid).is_err());}
        for kind in ["ndis", "process"] {
            let message = format!(
                r#"{{"operation":"hello","version":1,"kind":"{kind}","client":"0123456789ABCDEF0123456789abcdef"}}"#
            );
            assert!(matches!(
                parse(message.as_bytes()),
                Ok(Request::Hello { .. })
            ));
        }
    }
}
