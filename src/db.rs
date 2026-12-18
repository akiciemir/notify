//! SQLite history (WAL) with FTS5 search.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::model::{Notification, Priority, Source};

pub struct Db {
    conn: Connection,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub text: String,
    pub app: Option<String>,
    pub source: Option<Source>,
    pub min_priority: Option<Priority>,
    pub unread_only: bool,
}

const SCHEMA_V1: &str = "
CREATE TABLE notifications (
    id INTEGER PRIMARY KEY,
    time_ms INTEGER NOT NULL,
    source TEXT NOT NULL,
    app TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    priority INTEGER NOT NULL,
    tags TEXT NOT NULL,
    url TEXT,
    icon TEXT,
    pinned INTEGER NOT NULL DEFAULT 0,
    read INTEGER NOT NULL DEFAULT 0,
    shown INTEGER NOT NULL DEFAULT 0,
    truncated INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX notifications_time ON notifications(time_ms);
CREATE INDEX notifications_read ON notifications(read);
CREATE INDEX notifications_pinned ON notifications(pinned);
CREATE INDEX notifications_app ON notifications(app);
CREATE VIRTUAL TABLE notifications_fts USING fts5(
    title, body, app,
    content='notifications', content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER notifications_ai AFTER INSERT ON notifications BEGIN
    INSERT INTO notifications_fts(rowid, title, body, app) VALUES (new.id, new.title, new.body, new.app);
END;
CREATE TRIGGER notifications_ad AFTER DELETE ON notifications BEGIN
    INSERT INTO notifications_fts(notifications_fts, rowid, title, body, app)
    VALUES ('delete', old.id, old.title, old.body, old.app);
END;
CREATE TRIGGER notifications_au AFTER UPDATE OF title, body, app ON notifications BEGIN
    INSERT INTO notifications_fts(notifications_fts, rowid, title, body, app)
    VALUES ('delete', old.id, old.title, old.body, old.app);
    INSERT INTO notifications_fts(rowid, title, body, app) VALUES (new.id, new.title, new.body, new.app);
END;
PRAGMA user_version = 1;
";

const COLUMNS: &str = "id, time_ms, source, app, title, body, priority, tags, url, icon, pinned, read, shown, truncated";

fn err(e: rusqlite::Error) -> String {
    e.to_string()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Each whitespace-separated term is quoted. A plain word is a prefix term (`fail` → `"fail"*`);
/// a term with punctuation is an exact phrase (`c++` → `"c++"`), since its tokens (`c`) as
/// prefixes would match far too much. Terms without a letter or digit match nothing and are left out.
pub fn fts_query(text: &str) -> Option<String> {
    let terms: Vec<String> = text
        .split_whitespace()
        .filter(|t| t.chars().any(char::is_alphanumeric))
        .map(|t| {
            let star = if t.chars().all(char::is_alphanumeric) {
                "*"
            } else {
                ""
            };
            format!("\"{}\"{star}", t.replace('"', "\"\""))
        })
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Notification> {
    let source: String = r.get(2)?;
    let priority: i64 = r.get(6)?;
    let tags: String = r.get(7)?;
    Ok(Notification {
        id: r.get(0)?,
        time_ms: r.get(1)?,
        source: Source::parse(&source).unwrap_or(Source::Pipe),
        app: r.get(3)?,
        title: r.get(4)?,
        body: r.get(5)?,
        priority: Priority::from_i64(priority).unwrap_or(Priority::Normal),
        tags: serde_json::from_str(&tags).unwrap_or_default(),
        url: r.get(8)?,
        icon: r.get(9)?,
        pinned: r.get(10)?,
        read: r.get(11)?,
        shown: r.get(12)?,
        truncated: r.get(13)?,
    })
}

fn is_corrupt(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt)
    )
}

/// Moves `path` and its `-wal`/`-shm` files to `<name>.corrupt-<unix_ms>`.
fn set_aside(path: &Path) -> Result<PathBuf, String> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("notify.db");
    let aside = path.with_file_name(format!("{name}.corrupt-{}", now_ms()));
    std::fs::rename(path, &aside).map_err(|e| format!("set aside {}: {e}", path.display()))?;
    for ext in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{ext}", path.display()));
        if side.exists() {
            let _ = std::fs::rename(&side, format!("{}{ext}", aside.display()));
        }
    }
    Ok(aside)
}

impl Db {
    fn open_checked(path: &Path) -> rusqlite::Result<Db> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_millis(2000))?;
        let check: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if check != "ok" {
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                Some(check),
            ));
        }
        let _: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 1 {
            // One transaction: a crash or a second process opening at the same time never
            // leaves a half-made schema. The version is checked again under the write lock.
            conn.execute_batch("BEGIN IMMEDIATE")?;
            let created = conn
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .and_then(|v| {
                    if v < 1 {
                        conn.execute_batch(SCHEMA_V1)
                    } else {
                        Ok(())
                    }
                });
            match created {
                Ok(()) => conn.execute_batch("COMMIT")?,
                Err(e) => {
                    let _ = conn.execute_batch("ROLLBACK");
                    return Err(e);
                }
            }
        }
        Ok(Db { conn })
    }

    /// Opens (creating if needed). A file that fails to open or check is set aside and
    /// a new one is made; the set-aside path is returned so the caller can say so.
    pub fn open(path: &Path) -> Result<(Db, Option<PathBuf>), String> {
        // SQLite skips the busy timeout when a lock upgrade could deadlock (two first opens
        // switching to WAL at once), so a busy open is retried here.
        let mut first = Db::open_checked(path);
        for _ in 0..40 {
            if !matches!(&first, Err(e) if e.sqlite_error_code() == Some(rusqlite::ErrorCode::DatabaseBusy))
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            first = Db::open_checked(path);
        }
        match first {
            Ok(db) => Ok((db, None)),
            // Only a damaged file is set aside; a busy or unreadable one is an error.
            Err(first) if is_corrupt(&first) && path.exists() => {
                let aside = set_aside(path).map_err(|e| format!("{first}; {e}"))?;
                let db = Db::open_checked(path).map_err(err)?;
                Ok((db, Some(aside)))
            }
            Err(e) => Err(err(e)),
        }
    }

    pub fn insert(&self, n: &Notification, time_ms: i64) -> Result<i64, String> {
        let tags = serde_json::to_string(&n.tags).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT INTO notifications (time_ms, source, app, title, body, priority, tags, url, icon, pinned, read, shown, truncated)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                rusqlite::params![
                    time_ms,
                    n.source.as_str(),
                    n.app,
                    n.title,
                    n.body,
                    n.priority.as_i64(),
                    tags,
                    n.url,
                    n.icon,
                    n.pinned,
                    n.read,
                    n.shown,
                    n.truncated
                ],
            )
            .map_err(err)?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Pinned first (first page only), then newest first. Pass the last unpinned id
    /// of a page as `before_id` for the next page.
    pub fn query(
        &self,
        f: &Filter,
        before_id: Option<i64>,
        limit: u32,
    ) -> Result<Vec<Notification>, String> {
        use rusqlite::types::Value;
        let mut wh = Vec::new();
        let mut args: Vec<Value> = Vec::new();
        if let Some(q) = fts_query(&f.text) {
            wh.push(
                "id IN (SELECT rowid FROM notifications_fts WHERE notifications_fts MATCH ?)"
                    .to_string(),
            );
            args.push(Value::Text(q));
        } else if !f.text.trim().is_empty() {
            // Only punctuation: plain substring search.
            let like = f
                .text
                .trim()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            wh.push("(title LIKE ? ESCAPE '\\' OR body LIKE ? ESCAPE '\\')".into());
            args.push(Value::Text(format!("%{like}%")));
            args.push(Value::Text(format!("%{like}%")));
        }
        if let Some(app) = &f.app {
            wh.push("app = ?".into());
            args.push(Value::Text(app.clone()));
        }
        if let Some(s) = f.source {
            wh.push("source = ?".into());
            args.push(Value::Text(s.as_str().into()));
        }
        if let Some(p) = f.min_priority {
            wh.push("priority >= ?".into());
            args.push(Value::Integer(p.as_i64()));
        }
        if f.unread_only {
            wh.push("read = 0".into());
        }
        let base = if wh.is_empty() {
            "1".to_string()
        } else {
            wh.join(" AND ")
        };
        let mut out = Vec::new();
        if before_id.is_none() {
            let sql = format!(
                "SELECT {COLUMNS} FROM notifications WHERE {base} AND pinned = 1 ORDER BY id DESC"
            );
            let mut stmt = self.conn.prepare(&sql).map_err(err)?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(args.iter()), row)
                .map_err(err)?;
            for r in rows {
                out.push(r.map_err(err)?);
            }
        }
        let mut page_args = args.clone();
        let mut sql = format!("SELECT {COLUMNS} FROM notifications WHERE {base} AND pinned = 0");
        if let Some(b) = before_id {
            sql.push_str(" AND id < ?");
            page_args.push(Value::Integer(b));
        }
        sql.push_str(" ORDER BY id DESC LIMIT ?");
        page_args.push(Value::Integer(i64::from(limit)));
        let mut stmt = self.conn.prepare(&sql).map_err(err)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(page_args.iter()), row)
            .map_err(err)?;
        for r in rows {
            out.push(r.map_err(err)?);
        }
        Ok(out)
    }

    pub fn apps(&self) -> Result<Vec<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT app FROM notifications ORDER BY app")
            .map_err(err)?;
        let rows = stmt.query_map([], |r| r.get(0)).map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<String>>>().map_err(err)
    }

    pub fn max_id(&self) -> Result<i64, String> {
        self.conn
            .query_row("SELECT COALESCE(MAX(id), 0) FROM notifications", [], |r| {
                r.get(0)
            })
            .map_err(err)
    }

    pub fn unread_count(&self) -> Result<u64, String> {
        let n: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM notifications WHERE read = 0",
                [],
                |r| r.get(0),
            )
            .map_err(err)?;
        Ok(n as u64)
    }

    fn exec(&self, sql: &str, params: impl rusqlite::Params) -> Result<(), String> {
        self.conn.execute(sql, params).map(|_| ()).map_err(err)
    }

    pub fn set_pinned(&self, id: i64, on: bool) -> Result<(), String> {
        self.exec(
            "UPDATE notifications SET pinned = ?1 WHERE id = ?2",
            (on, id),
        )
    }

    pub fn set_read(&self, id: i64, on: bool) -> Result<(), String> {
        self.exec("UPDATE notifications SET read = ?1 WHERE id = ?2", (on, id))
    }

    pub fn mark_all_read(&self) -> Result<(), String> {
        self.exec("UPDATE notifications SET read = 1 WHERE read = 0", [])
    }

    pub fn delete(&self, id: i64) -> Result<(), String> {
        self.exec("DELETE FROM notifications WHERE id = ?1", [id])
    }

    /// Deletes unpinned entries older than `days` and the oldest unpinned past `max_entries`.
    pub fn prune(&self, now_ms: i64, days: u32, max_entries: u32) -> Result<u64, String> {
        let cutoff = now_ms - i64::from(days) * 86_400_000;
        let old = self
            .conn
            .execute(
                "DELETE FROM notifications WHERE pinned = 0 AND time_ms < ?1",
                [cutoff],
            )
            .map_err(err)?;
        let extra = self
            .conn
            .execute(
                "DELETE FROM notifications WHERE pinned = 0 AND id NOT IN
                 (SELECT id FROM notifications WHERE pinned = 0 ORDER BY id DESC LIMIT ?1)",
                [i64::from(max_entries)],
            )
            .map_err(err)?;
        Ok((old + extra) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000;

    fn note(app: &str, title: &str, body: &str, priority: Priority) -> Notification {
        Notification {
            id: 0,
            time_ms: 0,
            source: Source::Cli,
            app: app.into(),
            title: title.into(),
            body: body.into(),
            priority,
            tags: vec!["t1".into()],
            url: None,
            icon: None,
            pinned: false,
            read: false,
            shown: true,
            truncated: false,
        }
    }

    fn fresh() -> (tempfile::TempDir, Db) {
        let dir = tempfile::tempdir().unwrap();
        let (db, aside) = Db::open(&dir.path().join("notify.db")).unwrap();
        assert!(aside.is_none());
        (dir, db)
    }

    fn ids(list: &[Notification]) -> Vec<i64> {
        list.iter().map(|n| n.id).collect()
    }

    #[test]
    fn insert_and_query_newest_first() {
        let (_d, db) = fresh();
        let a = db
            .insert(&note("ci", "a", "", Priority::Normal), 1000)
            .unwrap();
        let b = db
            .insert(&note("ci", "b", "", Priority::Normal), 2000)
            .unwrap();
        let got = db.query(&Filter::default(), None, 50).unwrap();
        assert_eq!(ids(&got), vec![b, a]);
        assert_eq!(got[0].time_ms, 2000);
        assert_eq!(got[0].tags, vec!["t1".to_string()]);
        assert!(got[0].shown);
    }

    #[test]
    fn pinned_first_then_newest() {
        let (_d, db) = fresh();
        let a = db
            .insert(&note("ci", "a", "", Priority::Normal), 1)
            .unwrap();
        let b = db
            .insert(&note("ci", "b", "", Priority::Normal), 2)
            .unwrap();
        let c = db
            .insert(&note("ci", "c", "", Priority::Normal), 3)
            .unwrap();
        db.set_pinned(a, true).unwrap();
        let got = db.query(&Filter::default(), None, 50).unwrap();
        assert_eq!(ids(&got), vec![a, c, b]);
        assert!(got[0].pinned);
    }

    #[test]
    fn search_matches_title_and_body() {
        let (_d, db) = fresh();
        let a = db
            .insert(&note("ci", "Build failed", "", Priority::Normal), 1)
            .unwrap();
        let b = db
            .insert(
                &note("ci", "Deploy", "the job failed twice", Priority::Normal),
                2,
            )
            .unwrap();
        db.insert(&note("ci", "All good", "", Priority::Normal), 3)
            .unwrap();
        let f = Filter {
            text: "fail".into(),
            ..Filter::default()
        };
        assert_eq!(ids(&db.query(&f, None, 50).unwrap()), vec![b, a]);
    }

    #[test]
    fn search_escapes_fts_syntax() {
        let (_d, db) = fresh();
        let c = db
            .insert(&note("ci", "c++ build", "", Priority::Normal), 1)
            .unwrap();
        db.insert(&note("ci", "rust build", "", Priority::Normal), 2)
            .unwrap();
        for text in [
            "c++", "\"", "foo:bar", "-x", "(", "*", "a AND", "NEAR(", "\"c",
        ] {
            let f = Filter {
                text: text.into(),
                ..Filter::default()
            };
            db.query(&f, None, 50)
                .unwrap_or_else(|e| panic!("{text}: {e}"));
        }
        let f = Filter {
            text: "c++".into(),
            ..Filter::default()
        };
        assert_eq!(ids(&db.query(&f, None, 50).unwrap()), vec![c]);
    }

    #[test]
    fn fts_query_quotes_terms() {
        assert_eq!(fts_query("fail").as_deref(), Some("\"fail\"*"));
        assert_eq!(fts_query("c++").as_deref(), Some("\"c++\""));
        assert_eq!(fts_query("a \"b").as_deref(), Some("\"a\"* \"\"\"b\""));
        assert_eq!(fts_query("   "), None);
    }

    #[test]
    fn filters_combine() {
        let (_d, db) = fresh();
        let hit = db
            .insert(&note("ci", "x", "", Priority::Urgent), 1)
            .unwrap();
        let read = db.insert(&note("ci", "x", "", Priority::High), 2).unwrap();
        db.set_read(read, true).unwrap();
        db.insert(&note("ci", "x", "", Priority::Normal), 3)
            .unwrap();
        db.insert(&note("mail", "x", "", Priority::Urgent), 4)
            .unwrap();
        let f = Filter {
            app: Some("ci".into()),
            min_priority: Some(Priority::High),
            unread_only: true,
            ..Filter::default()
        };
        assert_eq!(ids(&db.query(&f, None, 50).unwrap()), vec![hit]);
        let f = Filter {
            source: Some(Source::Pipe),
            ..Filter::default()
        };
        assert!(db.query(&f, None, 50).unwrap().is_empty());
    }

    #[test]
    fn paging_with_before_id() {
        let (_d, db) = fresh();
        for i in 0..25 {
            db.insert(&note("ci", "x", "", Priority::Normal), i)
                .unwrap();
        }
        let mut seen = Vec::new();
        let mut before = None;
        let mut sizes = Vec::new();
        loop {
            let page = db.query(&Filter::default(), before, 10).unwrap();
            if page.is_empty() {
                break;
            }
            sizes.push(page.len());
            before = page.last().map(|n| n.id);
            seen.extend(ids(&page));
        }
        assert_eq!(sizes, vec![10, 10, 5]);
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 25);
    }

    #[test]
    fn prune_keeps_pinned() {
        let (_d, db) = fresh();
        let now = 1_000 * DAY;
        let mut pinned = note("ci", "old pinned", "", Priority::Normal);
        pinned.pinned = true;
        let p = db.insert(&pinned, now - 181 * DAY).unwrap();
        db.insert(&note("ci", "old", "", Priority::Normal), now - 181 * DAY)
            .unwrap();
        let fresh_id = db
            .insert(&note("ci", "new", "", Priority::Normal), now - DAY)
            .unwrap();
        assert_eq!(db.prune(now, 180, 50_000).unwrap(), 1);
        assert_eq!(
            ids(&db.query(&Filter::default(), None, 50).unwrap()),
            vec![p, fresh_id]
        );

        let (_d2, db) = fresh();
        let all: Vec<i64> = (0..8)
            .map(|i| {
                db.insert(&note("ci", "x", "", Priority::Normal), now - i)
                    .unwrap()
            })
            .collect();
        assert_eq!(db.prune(now, 180, 5).unwrap(), 3);
        let mut left = ids(&db.query(&Filter::default(), None, 50).unwrap());
        left.sort();
        assert_eq!(left, all[3..].to_vec());
    }

    #[test]
    fn unread_count_and_mark_all_read() {
        let (_d, db) = fresh();
        let a = db
            .insert(&note("ci", "a", "", Priority::Normal), 1)
            .unwrap();
        db.insert(&note("mail", "b", "", Priority::Normal), 2)
            .unwrap();
        assert_eq!(db.unread_count().unwrap(), 2);
        db.set_read(a, true).unwrap();
        assert_eq!(db.unread_count().unwrap(), 1);
        db.mark_all_read().unwrap();
        assert_eq!(db.unread_count().unwrap(), 0);
        assert_eq!(
            db.apps().unwrap(),
            vec!["ci".to_string(), "mail".to_string()]
        );
        assert_eq!(db.max_id().unwrap(), 2);
        db.delete(a).unwrap();
        assert_eq!(db.query(&Filter::default(), None, 50).unwrap().len(), 1);
        let f = Filter {
            text: "a".into(),
            ..Filter::default()
        };
        assert!(db.query(&f, None, 50).unwrap().is_empty());
    }

    #[test]
    fn corrupt_file_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notify.db");
        std::fs::write(&path, b"this is not a sqlite database, just bytes........").unwrap();
        let (db, aside) = Db::open(&path).unwrap();
        let aside = aside.expect("set aside");
        let name = aside.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("notify.db.corrupt-"), "{name}");
        assert!(aside.exists());
        assert_eq!(db.max_id().unwrap(), 0);
    }

    #[test]
    fn concurrent_first_open() {
        for _ in 0..25 {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("notify.db");
            let opens: Vec<_> = (0..8)
                .map(|_| {
                    let path = path.clone();
                    std::thread::spawn(move || {
                        Db::open(&path).map(|(db, aside)| (db.max_id(), aside))
                    })
                })
                .collect();
            for t in opens {
                let (max, aside) = t.join().unwrap().unwrap();
                assert_eq!(max, Ok(0));
                assert!(aside.is_none());
            }
        }
    }

    #[test]
    fn reopen_keeps_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notify.db");
        {
            let (db, _) = Db::open(&path).unwrap();
            db.insert(&note("ci", "kept", "", Priority::Normal), 1)
                .unwrap();
        }
        let (db, aside) = Db::open(&path).unwrap();
        assert!(aside.is_none());
        assert_eq!(db.max_id().unwrap(), 1);
    }
}
