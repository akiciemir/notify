//! `config.json`: parsed into checked values; a bad rule is skipped, bad JSON keeps the last good config.

use regex::Regex;

use crate::model::{Priority, Source};

#[derive(Debug, Clone)]
pub struct Config {
    pub hotkey: String,
    pub popup: Popup,
    pub quiet: Quiet,
    pub retention: Retention,
    pub rules: Vec<Rule>,
    pub theme: Theme,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Popup {
    pub max_visible: usize,
    pub timeout_ms: u32,
    /// `bottom-right`, `bottom-left`, `top-right` or `top-left`.
    pub corner: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quiet {
    pub allow_urgent: bool,
    pub schedule: Vec<QuietRange>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retention {
    pub days: u32,
    pub max_entries: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub accent: String,
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub matcher: Match,
    pub action: Action,
    pub pin: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Match {
    /// Glob (`*`, `?`), case-insensitive.
    pub app: Option<String>,
    pub title: Option<Regex>,
    pub body: Option<Regex>,
    pub priority: Option<Priority>,
    pub source: Option<Source>,
    pub tag: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Popup,
    Silent,
    Drop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

/// `from` and `to` are minutes after midnight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuietRange {
    pub days: Vec<Weekday>,
    pub from: u16,
    pub to: u16,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hotkey: "win+alt+n".into(),
            popup: Popup {
                max_visible: 3,
                timeout_ms: 6000,
                corner: "bottom-right".into(),
            },
            quiet: Quiet {
                allow_urgent: true,
                schedule: vec![],
            },
            retention: Retention {
                days: 180,
                max_entries: 50000,
            },
            rules: vec![],
            theme: Theme {
                accent: "#7aa2f7".into(),
            },
        }
    }
}

impl Weekday {
    pub const ALL: [Weekday; 7] = [
        Weekday::Mon,
        Weekday::Tue,
        Weekday::Wed,
        Weekday::Thu,
        Weekday::Fri,
        Weekday::Sat,
        Weekday::Sun,
    ];

    pub fn parse(s: &str) -> Option<Weekday> {
        let names = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
        let i = names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(s.trim()))?;
        Some(Weekday::ALL[i])
    }
}

mod raw {
    use serde::Deserialize;
    use serde_json::Value;

    #[derive(Deserialize, Default)]
    #[serde(default)]
    pub struct Config {
        pub hotkey: Option<String>,
        pub popup: Popup,
        pub quiet: Quiet,
        pub retention: Retention,
        pub rules: Vec<Value>,
        pub theme: Theme,
    }

    #[derive(Deserialize, Default)]
    #[serde(default)]
    pub struct Popup {
        pub max_visible: Option<usize>,
        pub timeout_ms: Option<u32>,
        pub corner: Option<String>,
    }

    #[derive(Deserialize, Default)]
    #[serde(default)]
    pub struct Quiet {
        pub allow_urgent: Option<bool>,
        pub schedule: Vec<Value>,
    }

    #[derive(Deserialize, Default)]
    #[serde(default)]
    pub struct Retention {
        pub days: Option<u32>,
        pub max_entries: Option<u32>,
    }

    #[derive(Deserialize, Default)]
    #[serde(default)]
    pub struct Theme {
        pub accent: Option<String>,
    }

    #[derive(Deserialize)]
    pub struct Rule {
        #[serde(rename = "match", default)]
        pub matcher: Match,
        pub action: String,
        #[serde(default)]
        pub pin: bool,
    }

    #[derive(Deserialize, Default)]
    #[serde(deny_unknown_fields)]
    pub struct Match {
        pub app: Option<String>,
        pub title: Option<String>,
        pub body: Option<String>,
        pub priority: Option<String>,
        pub source: Option<String>,
        pub tag: Option<String>,
    }

    #[derive(Deserialize)]
    pub struct Range {
        pub days: Vec<String>,
        pub from: String,
        pub to: String,
    }
}

/// `HH:MM` → minutes after midnight.
fn minutes(s: &str) -> Option<u16> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 && s.trim().len() == 5).then_some(h * 60 + m)
}

fn regex(field: &str, pattern: Option<String>) -> Result<Option<Regex>, String> {
    pattern
        .map(|p| Regex::new(&p).map_err(|e| format!("{field}: {e}")))
        .transpose()
}

fn rule(value: serde_json::Value) -> Result<Rule, String> {
    let r: raw::Rule = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let action = match r.action.as_str() {
        "popup" => Action::Popup,
        "silent" => Action::Silent,
        "drop" => Action::Drop,
        other => return Err(format!("unknown action: {other}")),
    };
    let m = r.matcher;
    let priority = m
        .priority
        .map(|p| Priority::parse(&p).ok_or_else(|| format!("unknown priority: {p}")))
        .transpose()?;
    let source = m
        .source
        .map(|s| Source::parse(&s).ok_or_else(|| format!("unknown source: {s}")))
        .transpose()?;
    Ok(Rule {
        matcher: Match {
            app: m.app,
            title: regex("title", m.title)?,
            body: regex("body", m.body)?,
            priority,
            source,
            tag: m.tag,
        },
        action,
        pin: r.pin,
    })
}

fn range(value: serde_json::Value) -> Result<QuietRange, String> {
    let r: raw::Range = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let days = r
        .days
        .iter()
        .map(|d| Weekday::parse(d).ok_or_else(|| format!("unknown day: {d}")))
        .collect::<Result<Vec<_>, _>>()?;
    let from = minutes(&r.from).ok_or_else(|| format!("bad time: {}", r.from))?;
    let to = minutes(&r.to).ok_or_else(|| format!("bad time: {}", r.to))?;
    Ok(QuietRange { days, from, to })
}

/// Bad JSON is an error; a bad rule or quiet range is skipped and named in the warnings.
pub fn parse(text: &str) -> Result<(Config, Vec<String>), String> {
    let r: raw::Config = serde_json::from_str(text).map_err(|e| format!("config.json: {e}"))?;
    let d = Config::default();
    let mut warnings = Vec::new();
    let mut rules = Vec::new();
    for (i, v) in r.rules.into_iter().enumerate() {
        match rule(v) {
            Ok(rule) => rules.push(rule),
            Err(e) => warnings.push(format!("rule {}: {e}", i + 1)),
        }
    }
    let mut schedule = Vec::new();
    for (i, v) in r.quiet.schedule.into_iter().enumerate() {
        match range(v) {
            Ok(q) => schedule.push(q),
            Err(e) => warnings.push(format!("quiet range {}: {e}", i + 1)),
        }
    }
    let config = Config {
        hotkey: r.hotkey.unwrap_or(d.hotkey),
        popup: Popup {
            max_visible: r.popup.max_visible.unwrap_or(d.popup.max_visible),
            timeout_ms: r.popup.timeout_ms.unwrap_or(d.popup.timeout_ms),
            corner: r.popup.corner.unwrap_or(d.popup.corner),
        },
        quiet: Quiet {
            allow_urgent: r.quiet.allow_urgent.unwrap_or(d.quiet.allow_urgent),
            schedule,
        },
        retention: Retention {
            days: r.retention.days.unwrap_or(d.retention.days),
            max_entries: r.retention.max_entries.unwrap_or(d.retention.max_entries),
        },
        rules,
        theme: Theme {
            accent: r.theme.accent.unwrap_or(d.theme.accent),
        },
    };
    Ok((config, warnings))
}

/// Live config: a failed reload keeps the current one.
#[derive(Debug, Clone, Default)]
pub struct Store {
    pub current: Config,
}

impl Store {
    pub fn reload(&mut self, text: &str) -> Vec<String> {
        match parse(text) {
            Ok((config, warnings)) => {
                self.current = config;
                warnings
            }
            Err(e) => vec![e],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_empty() {
        let (c, warnings) = parse("{}").unwrap();
        assert!(warnings.is_empty());
        assert_eq!(c.retention.days, 180);
        assert_eq!(c.retention.max_entries, 50000);
        assert_eq!(c.popup.max_visible, 3);
        assert_eq!(c.popup.timeout_ms, 6000);
        assert_eq!(c.popup.corner, "bottom-right");
        assert_eq!(c.hotkey, "win+alt+n");
        assert!(c.quiet.allow_urgent);
        assert!(c.rules.is_empty());
    }

    #[test]
    fn bad_json_keeps_last_good() {
        let (c, _) = parse(r#"{"hotkey":"win+alt+k"}"#).unwrap();
        let mut store = Store { current: c };
        let warnings = store.reload("{");
        assert_eq!(warnings.len(), 1);
        assert_eq!(store.current.hotkey, "win+alt+k");
        let warnings = store.reload(r#"{"hotkey":"win+alt+j"}"#);
        assert!(warnings.is_empty());
        assert_eq!(store.current.hotkey, "win+alt+j");
    }

    #[test]
    fn bad_rule_is_skipped() {
        let text = r#"{"rules":[
            {"match":{"title":"("},"action":"popup"},
            {"match":{"app":"ci","title":"(?i)failed","priority":"high","source":"cli","tag":"x"},"action":"silent","pin":true}
        ]}"#;
        let (c, warnings) = parse(text).unwrap();
        assert_eq!(c.rules.len(), 1);
        assert_eq!(warnings.len(), 1);
        let r = &c.rules[0];
        assert_eq!(r.action, Action::Silent);
        assert!(r.pin);
        assert_eq!(r.matcher.app.as_deref(), Some("ci"));
        assert!(r.matcher.title.as_ref().unwrap().is_match("Build FAILED"));
        assert_eq!(r.matcher.priority, Some(Priority::High));
        assert_eq!(r.matcher.source, Some(Source::Cli));
        assert_eq!(r.matcher.tag.as_deref(), Some("x"));
    }

    #[test]
    fn bad_action_and_bad_priority_are_skipped() {
        let text = r#"{"rules":[
            {"match":{},"action":"explode"},
            {"match":{"priority":"loud"},"action":"drop"},
            {"match":{},"action":"drop"}
        ]}"#;
        let (c, warnings) = parse(text).unwrap();
        assert_eq!(c.rules.len(), 1);
        assert_eq!(c.rules[0].action, Action::Drop);
        assert_eq!(warnings.len(), 2);
    }

    #[test]
    fn quiet_range_parsed() {
        let text = r#"{"quiet":{"schedule":[
            {"days":["mon"],"from":"23:00","to":"08:00"},
            {"days":["mon"],"from":"25:00","to":"08:00"},
            {"days":["moon"],"from":"23:00","to":"08:00"}
        ]}}"#;
        let (c, warnings) = parse(text).unwrap();
        assert_eq!(
            c.quiet.schedule,
            vec![QuietRange {
                days: vec![Weekday::Mon],
                from: 1380,
                to: 480
            }]
        );
        assert_eq!(warnings.len(), 2);
    }
}
