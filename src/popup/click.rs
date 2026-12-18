//! What clicking a card opens. Local paths are only shown in Explorer, never run.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickTarget {
    Url(String),
    Reveal(PathBuf),
    Center,
}

/// `http(s)` opens in the browser, an existing local path is revealed, anything else opens the center.
pub fn target(url: Option<&str>) -> ClickTarget {
    let Some(u) = url else {
        return ClickTarget::Center;
    };
    let lower = u.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return ClickTarget::Url(u.to_string());
    }
    let path = PathBuf::from(u);
    if path.is_absolute() && path.exists() {
        ClickTarget::Reveal(path)
    } else {
        ClickTarget::Center
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_targets() {
        assert_eq!(
            target(Some("https://x")),
            ClickTarget::Url("https://x".into())
        );
        assert_eq!(
            target(Some("HTTP://x")),
            ClickTarget::Url("HTTP://x".into())
        );
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_str().unwrap();
        assert_eq!(
            target(Some(path)),
            ClickTarget::Reveal(file.path().to_path_buf())
        );
        assert_eq!(target(None), ClickTarget::Center);
        assert_eq!(target(Some(r"C:\gone\file.exe")), ClickTarget::Center);
        assert_eq!(target(Some("javascript:x")), ClickTarget::Center);
    }
}
