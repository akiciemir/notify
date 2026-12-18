//! The center window: a separate egui process over the same database.

pub mod ui;
pub mod view;

use windows_sys::Win32::System::Console::FreeConsole;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
};

pub const TITLE: &str = "Notify";

/// Brings an open center to the front.
fn raise_existing() {
    let title = crate::win::wide(TITLE);
    // Only the center's window has this exact title; popups and the daemon use other titles.
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    if hwnd.is_null() {
        return;
    }
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
}

/// Opens the center, or raises the one already open. Returns when the window closes.
/// shortcut: when a center is already open, `focus` is not passed to it; it is only raised.
pub fn run(focus: Option<i64>) -> Result<(), String> {
    // The exe is a console program for `notify send`; the window needs no console.
    unsafe { FreeConsole() };
    if !crate::instance::claim("aea-notify-center") {
        raise_existing();
        return Ok(());
    }
    let (db, _) = crate::db::Db::open(&crate::paths::db())?;
    let accent = std::fs::read_to_string(crate::paths::config())
        .ok()
        .and_then(|t| crate::config::parse(&t).ok())
        .map_or_else(
            || crate::config::Config::default().theme.accent,
            |(c, _)| c.theme.accent,
        );
    let viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([520.0, 640.0])
        .with_min_inner_size([360.0, 240.0]);
    eframe::run_native(
        TITLE,
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(ui::Center::new(db, &accent, focus)))
        }),
    )
    .map_err(|e| e.to_string())
}
