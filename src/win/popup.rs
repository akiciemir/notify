//! A popup card: layered, never activated, always on top, hidden from the taskbar. Drawn with GDI.

use std::cell::RefCell;
use std::collections::HashMap;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateRoundRectRgn, CreateSolidBrush, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FillRect,
    HFONT, InvalidateRect, MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint, PAINTSTRUCT, SelectObject,
    SetBkMode, SetTextColor, SetWindowRgn, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_HAND, LWA_ALPHA, LoadCursorW,
    MA_NOACTIVATE, RegisterClassW, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetLayeredWindowAttributes, SetWindowPos, SystemParametersInfoW, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::queue::{Raw, push};
use super::wide;
use crate::model::Notification;
use crate::popup::layout::Rect;

const WM_MOUSELEAVE: u32 = 0x02A3;
const CLASS: &str = "NotifyPopup";

/// What a card reports to the main loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupEvent {
    Hover(i64, bool),
    Click(i64),
    Close(i64),
}

struct Card {
    id: i64,
    app: String,
    title: String,
    detail: String,
    accent: u32,
    dpi: u32,
    title_font: HFONT,
    small_font: HFONT,
    tracking: bool,
}

thread_local! {
    static CARDS: RefCell<HashMap<isize, Card>> = RefCell::new(HashMap::new());
}

const BACKGROUND: u32 = rgb(0x1a, 0x1b, 0x26);
const TEXT: u32 = rgb(0xc0, 0xca, 0xf5);
const DIM: u32 = rgb(0x78, 0x7c, 0x99);

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

/// `#rrggbb` to COLORREF; anything else gives the default accent.
pub fn parse_color(s: &str) -> u32 {
    let hex = s.trim().trim_start_matches('#');
    match (hex.len(), u32::from_str_radix(hex, 16)) {
        (6, Ok(v)) => rgb((v >> 16) as u8, (v >> 8) as u8, v as u8),
        _ => rgb(0x7a, 0xa2, 0xf7),
    }
}

fn scale(v: i32, dpi: u32) -> i32 {
    v * dpi as i32 / 96
}

fn font(px: i32, weight: i32, dpi: u32) -> HFONT {
    let face = wide("Segoe UI");
    unsafe {
        CreateFontW(
            -scale(px, dpi),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            0,
            0,
            0,
            5, // CLEARTYPE_QUALITY
            0,
            face.as_ptr(),
        )
    }
}

/// The × button, in client coordinates.
fn close_rect(w: i32, dpi: u32) -> RECT {
    let size = scale(24, dpi);
    let pad = scale(6, dpi);
    RECT {
        left: w - pad - size,
        top: pad,
        right: w - pad,
        bottom: pad + size,
    }
}

fn draw(dc: windows_sys::Win32::Graphics::Gdi::HDC, rc: RECT, card: &Card) {
    let s = |v: i32| scale(v, card.dpi);
    let text_out = |text: &str, font: HFONT, color: u32, mut r: RECT, flags: u32| {
        let mut t: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            SelectObject(dc, font);
            SetTextColor(dc, color);
            DrawTextW(dc, t.as_mut_ptr(), t.len() as i32, &mut r, flags);
        }
    };
    unsafe {
        let bg = CreateSolidBrush(BACKGROUND);
        FillRect(dc, &rc, bg);
        DeleteObject(bg);
        let accent = CreateSolidBrush(card.accent);
        let bar = RECT {
            left: 0,
            top: 0,
            right: s(4),
            bottom: rc.bottom,
        };
        FillRect(dc, &bar, accent);
        DeleteObject(accent);
        SetBkMode(dc, TRANSPARENT as i32);
    }
    let line = DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
    let left = s(16);
    let right = rc.right - s(36);
    text_out(
        &card.app,
        card.small_font,
        DIM,
        RECT {
            left,
            top: s(8),
            right,
            bottom: s(28),
        },
        line,
    );
    text_out(
        &card.title,
        card.title_font,
        TEXT,
        RECT {
            left,
            top: s(30),
            right: rc.right - s(12),
            bottom: s(54),
        },
        line,
    );
    text_out(
        &card.detail,
        card.small_font,
        DIM,
        RECT {
            left,
            top: s(56),
            right: rc.right - s(12),
            bottom: s(76),
        },
        line,
    );
    let close = close_rect(rc.right, card.dpi);
    text_out(
        "×",
        card.title_font,
        DIM,
        close,
        DT_RIGHT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    );
}

fn with_card<R>(h: HWND, f: impl FnOnce(&mut Card) -> R) -> Option<R> {
    CARDS.with(|c| c.borrow_mut().get_mut(&(h as isize)).map(f))
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
            let dc = unsafe { BeginPaint(h, &mut ps) };
            let mut client: RECT = unsafe { std::mem::zeroed() };
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(h, &mut client) };
            with_card(h, |card| draw(dc, client, card));
            unsafe { EndPaint(h, &ps) };
            return 0;
        }
        WM_MOUSEMOVE => {
            let start = with_card(h, |card| !std::mem::replace(&mut card.tracking, true));
            if let Some((true, id)) = start.zip(with_card(h, |c| c.id)) {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                unsafe { TrackMouseEvent(&mut tme) };
                push(Raw::Popup(PopupEvent::Hover(id, true)));
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            if let Some(id) = with_card(h, |card| {
                card.tracking = false;
                card.id
            }) {
                push(Raw::Popup(PopupEvent::Hover(id, false)));
            }
            return 0;
        }
        WM_LBUTTONUP => {
            let x = (lp & 0xffff) as u16 as i16 as i32;
            let y = ((lp >> 16) & 0xffff) as u16 as i16 as i32;
            let mut client: RECT = unsafe { std::mem::zeroed() };
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(h, &mut client) };
            if let Some((id, dpi)) = with_card(h, |c| (c.id, c.dpi)) {
                let close = close_rect(client.right, dpi);
                let on_close =
                    x >= close.left && x < close.right && y >= close.top && y < close.bottom;
                push(Raw::Popup(if on_close {
                    PopupEvent::Close(id)
                } else {
                    PopupEvent::Click(id)
                }));
            }
            return 0;
        }
        WM_NCDESTROY => {
            if let Some(card) = CARDS.with(|c| c.borrow_mut().remove(&(h as isize))) {
                unsafe {
                    DeleteObject(card.title_font);
                    DeleteObject(card.small_font);
                }
            }
        }
        _ => {}
    }
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}

fn register_class() {
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if DONE.get() {
        return;
    }
    let class = wide(CLASS);
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    let wc = WNDCLASSW {
        lpfnWndProc: Some(wndproc),
        hInstance: module,
        lpszClassName: class.as_ptr(),
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_HAND) },
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassW(&wc) };
    DONE.set(true);
}

/// Primary monitor work area (screen minus taskbar) and its DPI.
pub fn work_area() -> (Rect, u32) {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0) };
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let (mut dx, mut dy) = (96u32, 96u32);
    if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) } < 0 {
        dx = 96;
    }
    let rect = Rect {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
    };
    (rect, dx)
}

pub struct PopupWindow {
    hwnd: HWND,
}

impl PopupWindow {
    pub fn new(n: &Notification, accent: u32, dpi: u32) -> PopupWindow {
        register_class();
        let class = wide(CLASS);
        let title = wide("Notify popup");
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        unsafe { SetLayeredWindowAttributes(hwnd, 0, 245, LWA_ALPHA) };
        let t = super::time::local(n.time_ms);
        let first_line = n.body.lines().next().unwrap_or("").trim();
        let clock = format!("{:02}:{:02}", t.minute / 60, t.minute % 60);
        let detail = if first_line.is_empty() {
            clock
        } else {
            format!("{first_line} · {clock}")
        };
        let card = Card {
            id: n.id,
            app: n.app.clone(),
            title: n.title.clone(),
            detail,
            accent,
            dpi,
            title_font: font(15, 600, dpi),
            small_font: font(13, 400, dpi),
            tracking: false,
        };
        CARDS.with(|c| c.borrow_mut().insert(hwnd as isize, card));
        PopupWindow { hwnd }
    }

    /// Moves the card and shows it without taking focus.
    pub fn place(&self, r: Rect) {
        let radius = with_card(self.hwnd, |c| scale(12, c.dpi)).unwrap_or(12);
        unsafe {
            let rgn = CreateRoundRectRgn(0, 0, r.w + 1, r.h + 1, radius, radius);
            // The window owns the region afterwards.
            SetWindowRgn(self.hwnd, rgn, 1);
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                r.x,
                r.y,
                r.w,
                r.h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
    }
}

impl Drop for PopupWindow {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.hwnd) };
    }
}
