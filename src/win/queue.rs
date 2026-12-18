//! Work from other threads (pipe, tray menu) queued for the main thread.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::model::Notification;

pub const WM_APP_WAKE: u32 = WM_APP + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCmd {
    Open,
    ToggleQuiet,
    MuteHour,
    Quit,
}

#[derive(Clone, Debug)]
pub enum Raw {
    Show(Notification),
    Open,
    Quit,
    Tray(TrayCmd),
    Popup(super::popup::PopupEvent),
}

static QUEUE: Mutex<VecDeque<Raw>> = Mutex::new(VecDeque::new());
/// Hidden window that drains the queue on the main thread.
pub static WAKE: AtomicIsize = AtomicIsize::new(0);

pub fn push(r: Raw) {
    let was_empty = {
        let mut q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        q.push_back(r);
        q.len() == 1
    };
    let hwnd = WAKE.load(Ordering::Relaxed);
    if was_empty && hwnd != 0 {
        unsafe { PostMessageW(hwnd as _, WM_APP_WAKE, 0, 0) };
    }
}

pub fn drain() -> VecDeque<Raw> {
    std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()))
}
