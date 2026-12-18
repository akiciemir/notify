//! Tray menu and internal notification texts in English and Turkish.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    Open,
    QuietHours,
    MuteHour,
    Quit,
    ConfigError,
    DbSetAside,
    HotkeyFailed,
    Quiet,
}

pub const ALL: [Text; 8] = [
    Text::Open,
    Text::QuietHours,
    Text::MuteHour,
    Text::Quit,
    Text::ConfigError,
    Text::DbSetAside,
    Text::HotkeyFailed,
    Text::Quiet,
];

/// Turkish when the Windows display language is Turkish.
pub fn turkish() -> bool {
    // LANG_TURKISH is 0x1f in the low 10 bits of the UI language id.
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    id & 0x3ff == 0x1f
}

pub fn text(tr: bool, t: Text) -> &'static str {
    match (t, tr) {
        (Text::Open, false) => "Open",
        (Text::Open, true) => "Aç",
        (Text::QuietHours, false) => "Quiet",
        (Text::QuietHours, true) => "Sessiz",
        (Text::MuteHour, false) => "Mute for 1 hour",
        (Text::MuteHour, true) => "1 saat sustur",
        (Text::Quit, false) => "Quit Notify",
        (Text::Quit, true) => "Notify'dan çık",
        (Text::ConfigError, false) => "config.json has a problem",
        (Text::ConfigError, true) => "config.json'da sorun var",
        (Text::DbSetAside, false) => {
            "The history database was damaged. It was set aside and a new one started:"
        }
        (Text::DbSetAside, true) => "Geçmiş veritabanı bozuktu. Kenara alındı, yenisi açıldı:",
        (Text::HotkeyFailed, false) => {
            "The hotkey could not be registered (invalid or taken). Open Notify from the tray:"
        }
        (Text::HotkeyFailed, true) => {
            "Kısayol kaydedilemedi (geçersiz ya da başkası kullanıyor). Notify'ı tepsiden açın:"
        }
        (Text::Quiet, false) => "quiet",
        (Text::Quiet, true) => "sessiz",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_has_both_languages() {
        for t in ALL {
            assert!(
                !text(false, t).is_empty() && !text(true, t).is_empty(),
                "{t:?}"
            );
            assert_ne!(text(false, t), text(true, t), "{t:?}");
        }
    }
}
