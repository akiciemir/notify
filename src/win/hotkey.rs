//! Global hotkey from a config string such as `win+alt+n`.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
};

/// `(modifiers, virtual key)`; needs at least one modifier and exactly one key.
/// Keys: `a`–`z`, `0`–`9`, `f1`–`f24`. `none` or anything else gives `None`.
pub fn parse(s: &str) -> Option<(u32, u32)> {
    let mut mods = 0;
    let mut key = None;
    for part in s.split('+') {
        let p = part.trim().to_ascii_lowercase();
        let m = match p.as_str() {
            "win" => MOD_WIN,
            "alt" => MOD_ALT,
            "ctrl" | "control" => MOD_CONTROL,
            "shift" => MOD_SHIFT,
            _ => 0,
        };
        if m != 0 {
            mods |= m;
            continue;
        }
        if key.is_some() {
            return None;
        }
        key = match p.as_bytes() {
            [c] if c.is_ascii_alphanumeric() => Some(u32::from(c.to_ascii_uppercase())),
            [b'f', rest @ ..] => {
                let n: u32 = std::str::from_utf8(rest).ok()?.parse().ok()?;
                if !(1..=24).contains(&n) {
                    return None;
                }
                // VK_F1 is 0x70.
                Some(0x6F + n)
            }
            _ => return None,
        };
    }
    (mods != 0).then_some((mods | MOD_NOREPEAT, key?))
}

/// Registers `s` as hotkey `id` on `hwnd`; false when the string is invalid or the key is taken.
// The window handle is passed to Windows as an id, never dereferenced here.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn register(hwnd: HWND, id: i32, s: &str) -> bool {
    parse(s).is_some_and(|(mods, vk)| unsafe { RegisterHotKey(hwnd, id, mods, vk) } != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_parse() {
        assert_eq!(
            parse("win+alt+n"),
            Some((MOD_WIN | MOD_ALT | MOD_NOREPEAT, u32::from(b'N')))
        );
        assert_eq!(
            parse("Ctrl+Shift+F12"),
            Some((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, 0x7B))
        );
        assert_eq!(
            parse("win+alt+5"),
            Some((MOD_WIN | MOD_ALT | MOD_NOREPEAT, u32::from(b'5')))
        );
        assert_eq!(parse("none"), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("win+"), None);
        assert_eq!(parse("n"), None);
        assert_eq!(parse("win+alt+nn"), None);
        assert_eq!(parse("win+hyper+n"), None);
    }
}
