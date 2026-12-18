//! Win32 pieces.

pub mod fullscreen;
pub mod hotkey;
pub mod launch;
pub mod popup;
pub mod queue;
pub mod sid;
pub mod time;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
