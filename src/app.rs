//! The daemon: pipe server, rules, history, tray, hotkey. Runs on the main thread's message loop.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use std::time::SystemTime;

use windows_sys::Win32::Foundation::HWND;

use crate::config::Store;
use crate::db::Db;
use crate::i18n::{Text, text};
use crate::ipc::proto::{self, Request, Response};
use crate::ipc::{client, server};
use crate::model::{Incoming, Source};
use crate::pipeline::{self, Context};
use crate::popup::click::{self, ClickTarget};
use crate::popup::layout::{self, Corner};
use crate::popup::queue::PopupQueue;
use crate::quiet::QuietState;
use crate::tray::Tray;
use crate::win::popup::{PopupEvent, PopupWindow, parse_color, work_area};
use crate::win::queue::{Raw, TrayCmd, push};
use crate::win::{fullscreen, hotkey, launch, time};
use crate::{instance, log, paths};

pub const HOTKEY_ID: i32 = 1;
/// 50 ms timer that runs only while a popup can time out.
pub const POPUP_TIMER: usize = 2;
const HOUR_MS: i64 = 3_600_000;

/// Config and quiet switches shared with the pipe thread.
#[derive(Clone)]
struct Shared {
    store: Arc<RwLock<Store>>,
    quiet: Arc<RwLock<QuietState>>,
}

impl Shared {
    fn context(&self) -> Context {
        let now_ms = time::now_ms();
        Context {
            now_ms,
            local: time::local(now_ms).time(),
            quiet: *self.quiet.read().unwrap_or_else(|e| e.into_inner()),
            fullscreen: fullscreen::busy(),
        }
    }

    /// Runs one notification through the pipeline and queues a popup when it should show.
    fn accept(&self, db: &Db, inc: Incoming, default_app: &str) -> Result<Option<i64>, String> {
        let ctx = self.context();
        let accepted = {
            let store = self.store.read().unwrap_or_else(|e| e.into_inner());
            pipeline::process(db, &store.current, inc, default_app, &ctx)?
        };
        if accepted.show
            && let Some(n) = accepted.notification
        {
            push(Raw::Show(n));
        }
        Ok(accepted.id)
    }
}

pub struct App {
    shared: Shared,
    db: Db,
    tray: Tray,
    tr: bool,
    config_mtime: Option<SystemTime>,
    last_prune_ms: i64,
    hwnd: HWND,
    popups: PopupQueue,
    windows: HashMap<i64, PopupWindow>,
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The config text: a missing file means defaults (`{}`); any other read error (the file is
/// mid-save or locked) gives `None` so the current config stays and the read is retried.
fn read_config(path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some("{}".into()),
        Err(_) => None,
    }
}

/// A notification from Notify itself (config errors, a damaged database, ...).
fn internal_incoming(title: &str, body: &str) -> Incoming {
    Incoming {
        source: Source::Pipe,
        app: Some("notify".into()),
        title: title.into(),
        body: Some(body.into()),
        priority: Some("high".into()),
        tags: vec![],
        url: None,
        icon: None,
    }
}

impl App {
    /// `None` when this process should exit: another daemon runs (asked to open its
    /// center unless started in the background) or start-up failed.
    pub fn start(background: bool, hwnd: HWND) -> Option<App> {
        if !instance::claim("aea-notify-daemon") {
            if !background {
                let _ = client::request(
                    &crate::win::sid::pipe_name(),
                    &Request::Open { v: proto::VERSION },
                    2000,
                );
            }
            return None;
        }
        let _ = std::fs::create_dir_all(paths::data_dir());
        let tr = crate::i18n::turkish();
        let mut notes: Vec<(String, String)> = Vec::new();
        let (db, aside) = match Db::open(&paths::db()) {
            Ok(v) => v,
            Err(e) => {
                log::line(&format!("database: {e}"));
                return None;
            }
        };
        if let Some(path) = aside {
            log::line(&format!("damaged database set aside: {}", path.display()));
            notes.push((
                "Notify".into(),
                format!("{} {}", text(tr, Text::DbSetAside), path.display()),
            ));
        }
        let config_path = paths::config();
        let mut store = Store::default();
        let config_mtime = mtime(&config_path);
        if let Ok(textual) = std::fs::read_to_string(&config_path) {
            let warnings = store.reload(&textual);
            if !warnings.is_empty() {
                log::line(&format!("config: {}", warnings.join("; ")));
                notes.push((text(tr, Text::ConfigError).into(), warnings.join("\n")));
            }
        }
        let hotkey_str = store.current.hotkey.clone();
        let popups = PopupQueue::new(
            store.current.popup.max_visible,
            store.current.popup.timeout_ms,
        );
        let shared = Shared {
            store: Arc::new(RwLock::new(store)),
            quiet: Arc::new(RwLock::new(QuietState::default())),
        };

        if let Err(e) = Self::start_pipe(&shared) {
            // Another daemon owns the pipe, or the pipe cannot be made: nothing to serve.
            log::line(&format!("pipe: {e}"));
            return None;
        }
        let tray = match Tray::build(tr) {
            Ok(t) => t,
            Err(e) => {
                log::line(&format!("tray: {e}"));
                return None;
            }
        };
        if !hotkey::register(hwnd, HOTKEY_ID, &hotkey_str) {
            log::line(&format!("hotkey not registered: {hotkey_str}"));
            notes.push((
                "Notify".into(),
                format!("{} {hotkey_str}", text(tr, Text::HotkeyFailed)),
            ));
        }
        let mut app = App {
            shared,
            db,
            tray,
            tr,
            config_mtime,
            last_prune_ms: 0,
            hwnd,
            popups,
            windows: HashMap::new(),
        };
        for (title, body) in notes {
            app.internal(&title, &body);
        }
        app.tick();
        Some(app)
    }

    fn start_pipe(shared: &Shared) -> std::io::Result<()> {
        let (db, _) = Db::open(&paths::db()).map_err(std::io::Error::other)?;
        let db = Mutex::new(db);
        let shared = shared.clone();
        let handler: server::Handler = Arc::new(move |req, exe| match req {
            Request::Ping { .. } => Response::ok(None),
            Request::Open { .. } => {
                push(Raw::Open);
                Response::ok(None)
            }
            Request::Quit { .. } => {
                push(Raw::Quit);
                Response::ok(None)
            }
            send @ Request::Send { .. } => {
                let Some(inc) = proto::to_incoming(send) else {
                    return Response::err("not a send request");
                };
                let default_app = match inc.source {
                    Source::Cli => "cli".to_string(),
                    Source::Pipe => exe.unwrap_or_else(|| "pipe".into()),
                };
                let db = db.lock().unwrap_or_else(|e| e.into_inner());
                match shared.accept(&db, inc, &default_app) {
                    Ok(id) => Response::ok(id),
                    Err(e) => Response::err(&e),
                }
            }
        });
        server::serve(&crate::win::sid::pipe_name(), handler).map(|_| ())
    }

    pub fn internal(&mut self, title: &str, body: &str) {
        if let Err(e) = self
            .shared
            .accept(&self.db, internal_incoming(title, body), "notify")
        {
            log::line(&format!("internal notification: {e}"));
        }
    }

    /// Once a second: reload a changed config, update the tray, prune hourly.
    pub fn tick(&mut self) {
        let path = paths::config();
        let m = mtime(&path);
        if m != self.config_mtime
            && let Some(textual) = read_config(&path)
        {
            self.config_mtime = m;
            let warnings = self
                .shared
                .store
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .reload(&textual);
            let p = self
                .shared
                .store
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .current
                .popup
                .clone();
            self.popups.set_limits(p.max_visible, p.timeout_ms);
            if !warnings.is_empty() {
                log::line(&format!("config: {}", warnings.join("; ")));
                let title = text(self.tr, Text::ConfigError).to_string();
                self.internal(&title, &warnings.join("\n"));
            }
        }
        let now = time::now_ms();
        if now - self.last_prune_ms >= HOUR_MS {
            self.last_prune_ms = now;
            let r = self
                .shared
                .store
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .current
                .retention
                .clone();
            match self.db.prune(now, r.days, r.max_entries) {
                Ok(n) if n > 0 => log::line(&format!("pruned {n} notifications")),
                Ok(_) => {}
                Err(e) => log::line(&format!("prune: {e}")),
            }
        }
        if let Ok(n) = self.db.unread_count() {
            self.tray.set_unread(n > 0);
        }
        let quiet = {
            let q = *self.shared.quiet.read().unwrap_or_else(|e| e.into_inner());
            let store = self.shared.store.read().unwrap_or_else(|e| e.into_inner());
            q.active(&store.current.quiet.schedule, time::local(now).time(), now)
        };
        self.tray.set_quiet(quiet);
    }

    /// Matches the card windows to the queue and lays them out; starts the popup timer.
    fn sync_popups(&mut self) {
        let visible: Vec<i64> = self.popups.visible().iter().map(|it| it.n.id).collect();
        self.windows.retain(|id, _| visible.contains(id));
        if visible.is_empty() {
            return;
        }
        let (corner, accent) = {
            let store = self.shared.store.read().unwrap_or_else(|e| e.into_inner());
            (
                Corner::parse(&store.current.popup.corner),
                parse_color(&store.current.theme.accent),
            )
        };
        let (work, dpi) = work_area();
        for it in self.popups.visible() {
            self.windows
                .entry(it.n.id)
                .or_insert_with(|| PopupWindow::new(&it.n, accent, dpi));
        }
        let rects = layout::rects(work, corner, dpi, visible.len());
        for (id, r) in visible.iter().zip(rects) {
            if let Some(w) = self.windows.get(id) {
                w.place(r);
            }
        }
        if self.popups.needs_tick() {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(
                    self.hwnd,
                    POPUP_TIMER,
                    50,
                    None,
                )
            };
        }
    }

    fn popup_event(&mut self, event: PopupEvent) {
        let now = time::now_ms();
        match event {
            PopupEvent::Hover(id, on) => self.popups.hover(id, on, now),
            PopupEvent::Close(id) | PopupEvent::Click(id) => {
                let url = self
                    .popups
                    .visible()
                    .iter()
                    .find(|it| it.n.id == id)
                    .map(|it| it.n.url.clone());
                if let (PopupEvent::Click(_), Some(url)) = (event, url) {
                    match click::target(url.as_deref()) {
                        ClickTarget::Url(u) => launch::url(&u),
                        ClickTarget::Reveal(p) => launch::reveal(&p),
                        ClickTarget::Center => launch::center(Some(id)),
                    }
                }
                if let Err(e) = self.db.set_read(id, true) {
                    log::line(&format!("mark read: {e}"));
                }
                self.popups.dismiss(id, now);
            }
        }
        self.sync_popups();
    }

    /// Every 50 ms while popups can time out; false stops the timer.
    pub fn popup_tick(&mut self) -> bool {
        if !self.popups.tick(time::now_ms()).is_empty() {
            self.sync_popups();
        }
        self.popups.needs_tick()
    }

    /// Returns true when the daemon should exit.
    pub fn handle(&mut self, raw: Raw) -> bool {
        match raw {
            Raw::Show(n) => {
                self.popups.push(n, time::now_ms());
                self.sync_popups();
            }
            Raw::Popup(event) => self.popup_event(event),
            Raw::Open | Raw::Tray(TrayCmd::Open) => launch::center(None),
            Raw::Tray(TrayCmd::ToggleQuiet) => {
                let mut q = self.shared.quiet.write().unwrap_or_else(|e| e.into_inner());
                q.manual = !q.manual;
                if !q.manual {
                    q.muted_until_ms = None;
                }
            }
            Raw::Tray(TrayCmd::MuteHour) => {
                self.shared
                    .quiet
                    .write()
                    .unwrap_or_else(|e| e.into_inner())
                    .muted_until_ms = Some(time::now_ms() + HOUR_MS);
            }
            Raw::Quit | Raw::Tray(TrayCmd::Quit) => return true,
        }
        self.tick();
        false
    }
}

mod event_loop {
    use std::cell::RefCell;
    use std::sync::atomic::Ordering;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::Console::FreeConsole;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, KillTimer, MSG,
        PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, TranslateMessage, WM_CLOSE,
        WM_ENDSESSION, WM_HOTKEY, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
    };

    use super::App;
    use crate::log;
    use crate::win::queue::{self, Raw, WM_APP_WAKE};
    use crate::win::wide;

    const TICK_TIMER: usize = 1;

    thread_local! {
        static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    }

    fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
        APP.with(|cell| {
            let mut guard = cell.try_borrow_mut().ok()?;
            guard.as_mut().map(f)
        })
    }

    fn quit() {
        // Dropping the app removes the tray icon.
        APP.with(|cell| cell.borrow_mut().take());
        unsafe { PostQuitMessage(0) };
    }

    fn dispatch(raw: Raw) {
        if with_app(|app| app.handle(raw)) == Some(true) {
            quit();
        }
    }

    unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        let watched = matches!(msg, WM_APP_WAKE | WM_TIMER | WM_HOTKEY | WM_CLOSE)
            || (msg == WM_ENDSESSION && wp != 0);
        if !watched {
            return unsafe { DefWindowProcW(h, msg, wp, lp) };
        }
        // A call made during an update can deliver messages here; retry them afterwards.
        if APP.with(|c| c.try_borrow_mut().is_err()) {
            if msg != WM_TIMER {
                unsafe { PostMessageW(h, msg, wp, lp) };
            }
            return 0;
        }
        match msg {
            WM_APP_WAKE => {
                for raw in queue::drain() {
                    dispatch(raw);
                }
            }
            WM_TIMER if wp == super::POPUP_TIMER => {
                if with_app(App::popup_tick) != Some(true) {
                    unsafe { KillTimer(h, super::POPUP_TIMER) };
                }
            }
            WM_TIMER => {
                with_app(App::tick);
            }
            WM_HOTKEY => dispatch(Raw::Open),
            _ => quit(),
        }
        0
    }

    fn hidden_window() -> HWND {
        let class = wide("NotifyHidden");
        let module = unsafe { GetModuleHandleW(std::ptr::null()) };
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: module,
            lpszClassName: class.as_ptr(),
            ..unsafe { std::mem::zeroed() }
        };
        unsafe { RegisterClassW(&wc) };
        let title = wide("Notify daemon");
        // A real top-level window: message-only windows miss the end-session broadcast.
        unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                module,
                std::ptr::null(),
            )
        }
    }

    pub fn run(background: bool) {
        // The exe is a console program for `notify send`; the daemon needs no console.
        unsafe { FreeConsole() };
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            log::line(&format!("panic: {info}"));
            default_hook(info);
        }));
        let hwnd = hidden_window();
        queue::WAKE.store(hwnd as isize, Ordering::Relaxed);
        let Some(app) = App::start(background, hwnd) else {
            return;
        };
        APP.set(Some(app));
        unsafe { SetTimer(hwnd, TICK_TIMER, 1000, None) };
        // Work queued while starting.
        for raw in queue::drain() {
            dispatch(raw);
        }
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

pub use event_loop::run;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_read_errors_keep_the_current_config() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.json");
        assert_eq!(read_config(&file).as_deref(), Some("{}"));
        std::fs::write(&file, "{\"hotkey\":\"win+alt+k\"}").unwrap();
        assert_eq!(
            read_config(&file).as_deref(),
            Some("{\"hotkey\":\"win+alt+k\"}")
        );
        // Reading a folder fails with an error other than "not found".
        assert_eq!(read_config(dir.path()), None);
    }
}
