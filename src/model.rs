//! A notification as stored and shown, and validation of incoming ones.

use serde::{Deserialize, Serialize};

pub const MAX_TITLE_CHARS: usize = 256;
pub const MAX_BODY_BYTES: usize = 8192;
pub const MAX_TAGS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    Normal,
    High,
    Urgent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Cli,
    Pipe,
}

/// Unvalidated input from the command line or the pipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incoming {
    pub source: Source,
    pub app: Option<String>,
    pub title: String,
    pub body: Option<String>,
    pub priority: Option<String>,
    pub tags: Vec<String>,
    pub url: Option<String>,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub id: i64,
    pub time_ms: i64,
    pub source: Source,
    pub app: String,
    pub title: String,
    pub body: String,
    pub priority: Priority,
    pub tags: Vec<String>,
    pub url: Option<String>,
    pub icon: Option<String>,
    pub pinned: bool,
    pub read: bool,
    pub shown: bool,
    pub truncated: bool,
}

impl Priority {
    pub fn parse(s: &str) -> Option<Priority> {
        match s.trim().to_ascii_lowercase().as_str() {
            "low" => Some(Priority::Low),
            "normal" => Some(Priority::Normal),
            "high" => Some(Priority::High),
            "urgent" => Some(Priority::Urgent),
            _ => None,
        }
    }

    pub fn as_i64(self) -> i64 {
        self as i64
    }

    pub fn from_i64(v: i64) -> Option<Priority> {
        [
            Priority::Low,
            Priority::Normal,
            Priority::High,
            Priority::Urgent,
        ]
        .get(usize::try_from(v).ok()?)
        .copied()
    }
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Cli => "cli",
            Source::Pipe => "pipe",
        }
    }

    pub fn parse(s: &str) -> Option<Source> {
        match s {
            "cli" => Some(Source::Cli),
            "pipe" => Some(Source::Pipe),
            _ => None,
        }
    }
}

/// Longest prefix of `s` that is at most `max` bytes and ends on a char boundary.
fn cut_bytes(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn is_web_url(u: &str) -> bool {
    let lower = u.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// Checks and clamps an incoming notification. `id` and `time_ms` stay 0: the database sets them.
pub fn validate(inc: Incoming, default_app: &str) -> Result<Notification, String> {
    let title = inc.title.trim();
    if title.is_empty() {
        return Err("title is empty".into());
    }
    let priority = match inc.priority.as_deref() {
        None => Priority::Normal,
        Some(p) => Priority::parse(p).ok_or_else(|| format!("unknown priority: {p}"))?,
    };
    if let Some(u) = inc.url.as_deref()
        && !is_web_url(u)
        && !std::path::Path::new(u).exists()
    {
        return Err(format!("url must be http(s) or an existing path: {u}"));
    }
    let icon = inc.icon.filter(|p| {
        let path = std::path::Path::new(p);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        matches!(ext.as_deref(), Some("png" | "ico")) && path.is_file()
    });
    let mut truncated = false;
    let title: String = if title.chars().count() > MAX_TITLE_CHARS {
        truncated = true;
        title.chars().take(MAX_TITLE_CHARS).collect()
    } else {
        title.to_string()
    };
    let body = inc.body.unwrap_or_default();
    let body = if body.len() > MAX_BODY_BYTES {
        truncated = true;
        cut_bytes(&body, MAX_BODY_BYTES).to_string()
    } else {
        body
    };
    let mut tags = inc.tags;
    if tags.len() > MAX_TAGS {
        truncated = true;
        tags.truncate(MAX_TAGS);
    }
    let app = inc
        .app
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| default_app.to_string());
    Ok(Notification {
        id: 0,
        time_ms: 0,
        source: inc.source,
        app,
        title,
        body,
        priority,
        tags,
        url: inc.url,
        icon,
        pinned: false,
        read: false,
        shown: false,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inc(title: &str) -> Incoming {
        Incoming {
            source: Source::Cli,
            app: None,
            title: title.into(),
            body: None,
            priority: None,
            tags: vec![],
            url: None,
            icon: None,
        }
    }

    #[test]
    fn blank_title_rejected() {
        assert!(validate(inc("   "), "cli").is_err());
        assert!(validate(inc(""), "cli").is_err());
    }

    #[test]
    fn valid_minimal() {
        let n = validate(inc("hi"), "cli").unwrap();
        assert_eq!(n.title, "hi");
        assert_eq!(n.body, "");
        assert_eq!(n.priority, Priority::Normal);
        assert!(!n.truncated);
    }

    #[test]
    fn truncates_on_char_boundary() {
        let mut i = inc("t");
        i.body = Some(format!("{}ğ", "a".repeat(8191)));
        let n = validate(i, "cli").unwrap();
        assert_eq!(n.body.len(), 8191);
        assert!(n.truncated);

        let n = validate(inc(&"x".repeat(300)), "cli").unwrap();
        assert_eq!(n.title.chars().count(), 256);
        assert!(n.truncated);
    }

    #[test]
    fn seventeen_tags_cut_to_sixteen() {
        let mut i = inc("t");
        i.tags = (0..17).map(|k| k.to_string()).collect();
        let n = validate(i, "cli").unwrap();
        assert_eq!(n.tags.len(), 16);
        assert!(n.truncated);
    }

    #[test]
    fn url_scheme_checked() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let ok = |u: &str| {
            let mut i = inc("t");
            i.url = Some(u.into());
            validate(i, "cli").is_ok()
        };
        assert!(ok("https://x"));
        assert!(ok("http://x"));
        assert!(!ok("javascript:x"));
        assert!(!ok("C:\\yok\\olan"));
        assert!(ok(file.path().to_str().unwrap()));
    }

    #[test]
    fn unknown_priority_rejected() {
        let mut i = inc("t");
        i.priority = Some("loud".into());
        assert!(validate(i, "cli").is_err());
        let mut i = inc("t");
        i.priority = Some("urgent".into());
        assert_eq!(validate(i, "cli").unwrap().priority, Priority::Urgent);
    }

    #[test]
    fn missing_icon_ignored() {
        let mut i = inc("t");
        i.icon = Some("C:\\yok\\icon.png".into());
        assert_eq!(validate(i, "cli").unwrap().icon, None);
    }

    #[test]
    fn default_app_used() {
        assert_eq!(validate(inc("t"), "ci").unwrap().app, "ci");
        let mut i = inc("t");
        i.app = Some("build".into());
        assert_eq!(validate(i, "ci").unwrap().app, "build");
    }

    #[test]
    fn priority_order_and_codes() {
        assert!(Priority::Low < Priority::Urgent);
        assert_eq!(Priority::parse("high"), Some(Priority::High));
        assert_eq!(
            Priority::from_i64(Priority::High.as_i64()),
            Some(Priority::High)
        );
        assert_eq!(Source::parse(Source::Pipe.as_str()), Some(Source::Pipe));
    }
}
