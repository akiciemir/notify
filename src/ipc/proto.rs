//! Wire format: `{"v":1,"op":"send",...}\n` → `{"ok":true,"id":1}\n`.

use serde::{Deserialize, Serialize};

use crate::model::{Incoming, Source};

pub const VERSION: u32 = 1;
/// Longest accepted request line, newline included.
pub const MAX_LINE: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Request {
    Send {
        v: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        priority: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Open {
        v: u32,
    },
    Quit {
        v: u32,
    },
    Ping {
        v: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Response {
    pub fn ok(id: Option<i64>) -> Response {
        Response {
            ok: true,
            id,
            error: None,
        }
    }

    pub fn err(msg: &str) -> Response {
        Response {
            ok: false,
            id: None,
            error: Some(msg.to_string()),
        }
    }
}

/// One JSON line, `\n` terminated.
pub fn encode<T: Serialize>(msg: &T) -> String {
    let mut line = serde_json::to_string(msg).unwrap_or_default();
    line.push('\n');
    line
}

pub fn decode(line: &[u8]) -> Result<Request, String> {
    let text = std::str::from_utf8(line).map_err(|_| "request is not UTF-8".to_string())?;
    serde_json::from_str(text.trim()).map_err(|e| format!("bad request: {e}"))
}

/// `send` requests become unvalidated input; other requests give `None`.
pub fn to_incoming(req: Request) -> Option<Incoming> {
    let Request::Send {
        source,
        app,
        title,
        body,
        priority,
        tags,
        url,
        icon,
        ..
    } = req
    else {
        return None;
    };
    Some(Incoming {
        source: if source.as_deref() == Some("cli") {
            Source::Cli
        } else {
            Source::Pipe
        },
        app,
        title,
        body,
        priority,
        tags,
        url,
        icon,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(source: Option<&str>) -> Request {
        Request::Send {
            v: 1,
            source: source.map(String::from),
            app: Some("ci".into()),
            title: "T".into(),
            body: Some("B".into()),
            priority: Some("high".into()),
            tags: vec!["a".into()],
            url: None,
            icon: None,
        }
    }

    #[test]
    fn proto_roundtrip() {
        for req in [
            send(Some("cli")),
            Request::Open { v: 1 },
            Request::Quit { v: 1 },
            Request::Ping { v: 1 },
        ] {
            let line = encode(&req);
            assert!(line.ends_with('\n') && line.matches('\n').count() == 1);
            assert_eq!(decode(line.as_bytes()).unwrap(), req);
        }
        let minimal = decode(br#"{"v":1,"op":"send","title":"hi"}"#).unwrap();
        assert!(matches!(minimal, Request::Send { ref title, .. } if title == "hi"));
        let ok = Response::ok(Some(3));
        let text = serde_json::to_string(&ok).unwrap();
        assert_eq!(text, r#"{"ok":true,"id":3}"#);
        assert_eq!(
            serde_json::to_string(&Response::err("no")).unwrap(),
            r#"{"ok":false,"error":"no"}"#
        );
    }

    #[test]
    fn proto_rejects_garbage() {
        assert!(decode(b"not json").is_err());
        assert!(decode(br#"{"v":1,"op":"explode"}"#).is_err());
        assert!(decode(br#"{"v":1,"op":"send"}"#).is_err());
        assert!(decode(&[0xff, 0xfe]).is_err());
    }

    #[test]
    fn cli_source_mapping() {
        assert_eq!(to_incoming(send(Some("cli"))).unwrap().source, Source::Cli);
        assert_eq!(to_incoming(send(None)).unwrap().source, Source::Pipe);
        assert_eq!(
            to_incoming(send(Some("other"))).unwrap().source,
            Source::Pipe
        );
        let inc: Incoming = to_incoming(send(None)).unwrap();
        assert_eq!(inc.title, "T");
        assert_eq!(inc.tags, vec!["a".to_string()]);
        assert!(to_incoming(Request::Ping { v: 1 }).is_none());
    }
}
