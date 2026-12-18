//! One incoming notification: validate, apply rules and quiet hours, store, decide whether to show.

use crate::config::{Action, Config};
use crate::db::Db;
use crate::model::{Incoming, Notification, Priority};
use crate::quiet::{LocalTime, QuietState};

#[derive(Debug, Clone, Copy)]
pub struct Context {
    pub now_ms: i64,
    pub local: LocalTime,
    pub quiet: QuietState,
    /// A full-screen app or presentation is running.
    pub fullscreen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accepted {
    /// `None` when a `drop` rule matched: nothing was stored.
    pub id: Option<i64>,
    pub show: bool,
    pub notification: Option<Notification>,
}

pub fn process(
    db: &Db,
    cfg: &Config,
    inc: Incoming,
    default_app: &str,
    ctx: &Context,
) -> Result<Accepted, String> {
    let mut n = crate::model::validate(inc, default_app)?;
    let (action, pin) = crate::rules::decide(&cfg.rules, &n);
    if action == Action::Drop {
        return Ok(Accepted {
            id: None,
            show: false,
            notification: None,
        });
    }
    let quiet = ctx.quiet.active(&cfg.quiet.schedule, ctx.local, ctx.now_ms);
    let urgent_passes = n.priority == Priority::Urgent && cfg.quiet.allow_urgent;
    n.shown = action == Action::Popup && !ctx.fullscreen && (!quiet || urgent_passes);
    n.pinned = pin;
    let id = db.insert(&n, ctx.now_ms)?;
    n.id = id;
    n.time_ms = ctx.now_ms;
    Ok(Accepted {
        id: Some(id),
        show: n.shown,
        notification: Some(n),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{self, Weekday};
    use crate::model::Source;

    const NOW: i64 = 1_765_000_000_000;

    fn ctx() -> Context {
        Context {
            now_ms: NOW,
            local: LocalTime {
                weekday: Weekday::Mon,
                minute: 12 * 60,
            },
            quiet: QuietState::default(),
            fullscreen: false,
        }
    }

    fn inc(title: &str, priority: &str) -> Incoming {
        Incoming {
            source: Source::Cli,
            app: None,
            title: title.into(),
            body: None,
            priority: Some(priority.into()),
            tags: vec![],
            url: None,
            icon: None,
        }
    }

    fn cfg(text: &str) -> Config {
        config::parse(text).unwrap().0
    }

    fn db() -> (tempfile::TempDir, Db) {
        let dir = tempfile::tempdir().unwrap();
        let (db, _) = Db::open(&dir.path().join("notify.db")).unwrap();
        (dir, db)
    }

    fn quiet() -> Context {
        Context {
            quiet: QuietState {
                manual: true,
                muted_until_ms: None,
            },
            ..ctx()
        }
    }

    #[test]
    fn popup_is_stored_and_shown() {
        let (_d, db) = db();
        let a = process(&db, &cfg("{}"), inc("hi", "normal"), "cli", &ctx()).unwrap();
        assert!(a.show);
        let n = a.notification.unwrap();
        assert_eq!(Some(n.id), a.id);
        assert_eq!(n.time_ms, NOW);
        assert!(n.shown);
        assert_eq!(db.max_id().unwrap(), 1);
    }

    #[test]
    fn invalid_is_an_error() {
        let (_d, db) = db();
        assert!(process(&db, &cfg("{}"), inc(" ", "normal"), "cli", &ctx()).is_err());
        assert_eq!(db.max_id().unwrap(), 0);
    }

    #[test]
    fn drop_is_not_stored() {
        let (_d, db) = db();
        let c = cfg(r#"{"rules":[{"match":{"title":"spam"},"action":"drop"}]}"#);
        let a = process(&db, &c, inc("spam!", "normal"), "cli", &ctx()).unwrap();
        assert_eq!(a.id, None);
        assert!(!a.show);
        assert_eq!(db.max_id().unwrap(), 0);
    }

    #[test]
    fn silent_is_stored_not_shown() {
        let (_d, db) = db();
        let a = process(&db, &cfg("{}"), inc("x", "low"), "cli", &ctx()).unwrap();
        assert!(!a.show);
        assert!(a.id.is_some());
        assert!(!a.notification.unwrap().shown);
    }

    #[test]
    fn quiet_suppresses_popup_but_stores() {
        let (_d, db) = db();
        let a = process(&db, &cfg("{}"), inc("x", "high"), "cli", &quiet()).unwrap();
        assert!(!a.show);
        assert_eq!(db.max_id().unwrap(), 1);
    }

    #[test]
    fn quiet_schedule_applies() {
        let (_d, db) = db();
        let c = cfg(r#"{"quiet":{"schedule":[{"days":["mon"],"from":"11:00","to":"13:00"}]}}"#);
        assert!(
            !process(&db, &c, inc("x", "high"), "cli", &ctx())
                .unwrap()
                .show
        );
    }

    #[test]
    fn urgent_passes_quiet() {
        let (_d, db) = db();
        assert!(
            process(&db, &cfg("{}"), inc("x", "urgent"), "cli", &quiet())
                .unwrap()
                .show
        );
    }

    #[test]
    fn urgent_blocked_when_allow_urgent_false() {
        let (_d, db) = db();
        let c = cfg(r#"{"quiet":{"allow_urgent":false}}"#);
        assert!(
            !process(&db, &c, inc("x", "urgent"), "cli", &quiet())
                .unwrap()
                .show
        );
    }

    #[test]
    fn fullscreen_blocks_even_urgent() {
        let (_d, db) = db();
        let full = Context {
            fullscreen: true,
            ..ctx()
        };
        let a = process(&db, &cfg("{}"), inc("x", "urgent"), "cli", &full).unwrap();
        assert!(!a.show);
        assert!(a.id.is_some());
    }

    #[test]
    fn pin_rule_sets_pinned() {
        let (_d, db) = db();
        let c = cfg(r#"{"rules":[{"match":{"app":"ci"},"action":"popup","pin":true}]}"#);
        let a = process(&db, &c, inc("x", "normal"), "ci", &ctx()).unwrap();
        assert!(a.notification.unwrap().pinned);
        let stored = db.query(&crate::db::Filter::default(), None, 10).unwrap();
        assert!(stored[0].pinned);
    }
}
