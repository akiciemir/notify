use std::io::Write;
use std::path::{Path, PathBuf};

const LIMIT: u64 = 1024 * 1024;

pub fn path() -> PathBuf {
    crate::paths::log()
}

pub fn line(msg: &str) {
    let _ = line_to(&path(), msg, LIMIT);
}

fn now() -> String {
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Appends a timestamped line; past `limit` bytes the file moves to `<name>.old` first.
pub fn line_to(path: &Path, msg: &str, limit: u64) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() > limit) {
        std::fs::rename(path, path.with_extension("log.old"))?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{} {msg}", now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_past_limit() {
        let dir = std::env::temp_dir().join(format!("notify-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("notify.log");
        line_to(&path, "first", 10).unwrap();
        line_to(&path, "second line", 10).unwrap();
        let current = std::fs::read_to_string(&path).unwrap();
        let old = std::fs::read_to_string(dir.join("notify.log.old")).unwrap();
        assert!(current.ends_with("second line\n") && !current.contains("first"));
        assert!(old.ends_with("first\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
