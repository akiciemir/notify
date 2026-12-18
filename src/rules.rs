//! Rule matching: the first rule whose every set field matches decides.

use crate::config::{Action, Rule};
use crate::model::Notification;

/// `*` matches any run, `?` one character; case-insensitive, whole string.
pub fn glob(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0, 0);
    // Last `*` position in the pattern and the text index it is matched up to.
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

fn matches(rule: &Rule, n: &Notification) -> bool {
    let m = &rule.matcher;
    m.app.as_deref().is_none_or(|g| glob(g, &n.app))
        && m.title.as_ref().is_none_or(|r| r.is_match(&n.title))
        && m.body.as_ref().is_none_or(|r| r.is_match(&n.body))
        && m.priority.is_none_or(|p| p == n.priority)
        && m.source.is_none_or(|s| s == n.source)
        && m.tag
            .as_deref()
            .is_none_or(|tag| n.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)))
}

/// The first matching rule's action and pin flag; with no match, `low` is silent and the rest pop up.
pub fn decide(rules: &[Rule], n: &Notification) -> (Action, bool) {
    if let Some(r) = rules.iter().find(|r| matches(r, n)) {
        return (r.action, r.pin);
    }
    let action = if n.priority == crate::model::Priority::Low {
        Action::Silent
    } else {
        Action::Popup
    };
    (action, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Match;
    use crate::model::{Priority, Source};

    fn note(app: &str, title: &str, priority: Priority) -> Notification {
        Notification {
            id: 0,
            time_ms: 0,
            source: Source::Cli,
            app: app.into(),
            title: title.into(),
            body: "body text".into(),
            priority,
            tags: vec!["deploy".into()],
            url: None,
            icon: None,
            pinned: false,
            read: false,
            shown: false,
            truncated: false,
        }
    }

    fn rule(matcher: Match, action: Action, pin: bool) -> Rule {
        Rule {
            matcher,
            action,
            pin,
        }
    }

    #[test]
    fn glob_basic() {
        assert!(glob("ci*", "CI-main"));
        assert!(glob("?b", "ab"));
        assert!(!glob("ci", "cid"));
        assert!(glob("*", ""));
        assert!(glob("a*c", "abbbc"));
        assert!(!glob("a*c", "abbb"));
    }

    #[test]
    fn first_match_wins() {
        let rules = vec![
            rule(
                Match {
                    app: Some("ci".into()),
                    ..Match::default()
                },
                Action::Drop,
                false,
            ),
            rule(Match::default(), Action::Silent, true),
        ];
        assert_eq!(
            decide(&rules, &note("ci", "x", Priority::Normal)),
            (Action::Drop, false)
        );
        assert_eq!(
            decide(&rules, &note("mail", "x", Priority::Normal)),
            (Action::Silent, true)
        );
    }

    #[test]
    fn fallback_low_silent() {
        assert_eq!(
            decide(&[], &note("a", "x", Priority::Low)),
            (Action::Silent, false)
        );
        assert_eq!(
            decide(&[], &note("a", "x", Priority::Normal)),
            (Action::Popup, false)
        );
        let only_ci = vec![rule(
            Match {
                app: Some("ci".into()),
                ..Match::default()
            },
            Action::Drop,
            false,
        )];
        assert_eq!(
            decide(&only_ci, &note("a", "x", Priority::Low)),
            (Action::Silent, false)
        );
    }

    #[test]
    fn match_all_fields() {
        let m = Match {
            title: Some(regex::Regex::new("(?i)failed").unwrap()),
            body: Some(regex::Regex::new("text").unwrap()),
            priority: Some(Priority::High),
            source: Some(Source::Cli),
            tag: Some("deploy".into()),
            ..Match::default()
        };
        let rules = vec![rule(m, Action::Popup, true)];
        assert_eq!(
            decide(&rules, &note("a", "Build FAILED", Priority::High)),
            (Action::Popup, true)
        );
        // One field off falls through to the fallback.
        assert_eq!(
            decide(&rules, &note("a", "Build ok", Priority::High)),
            (Action::Popup, false)
        );
        assert_eq!(
            decide(&rules, &note("a", "failed", Priority::Low)),
            (Action::Silent, false)
        );
        let mut piped = note("a", "failed", Priority::High);
        piped.source = Source::Pipe;
        assert_eq!(decide(&rules, &piped), (Action::Popup, false));
        let mut untagged = note("a", "failed", Priority::High);
        untagged.tags.clear();
        assert_eq!(decide(&rules, &untagged), (Action::Popup, false));
    }
}
