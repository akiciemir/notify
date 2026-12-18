//! The center window: search, filters, day groups, pin/delete/read, paged list.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::view::{self, DayLabel};
use crate::db::{Db, Filter};
use crate::model::{Notification, Priority};
use crate::popup::click::{self, ClickTarget};
use crate::win::{launch, time};

const PAGE: u32 = 50;
const POLL: Duration = Duration::from_secs(1);
const DEBOUNCE: Duration = Duration::from_millis(200);

fn t(tr: bool, en: &'static str, turkish: &'static str) -> &'static str {
    if tr { turkish } else { en }
}

fn clock(ms: i64) -> String {
    let l = time::local(ms);
    format!("{:02}:{:02}", l.minute / 60, l.minute % 60)
}

pub struct Center {
    db: Db,
    tr: bool,
    accent: egui::Color32,
    search: String,
    search_changed: Option<Instant>,
    filter: Filter,
    apps: Vec<String>,
    items: Vec<Notification>,
    /// Last unpinned id loaded; the next page starts below it.
    before: Option<i64>,
    exhausted: bool,
    expanded: HashSet<i64>,
    max_id: i64,
    last_poll: Instant,
    error: Option<String>,
    /// Row to bring into view on the next frame.
    scroll_to: Option<i64>,
}

fn accent(hex: &str) -> egui::Color32 {
    let c = crate::win::popup::parse_color(hex);
    egui::Color32::from_rgb(c as u8, (c >> 8) as u8, (c >> 16) as u8)
}

impl Center {
    /// `focus`: a notification to open, expanded and in view (a popup without a link was clicked).
    pub fn new(db: Db, accent_hex: &str, focus: Option<i64>) -> Center {
        let mut c = Center {
            db,
            tr: crate::i18n::turkish(),
            accent: accent(accent_hex),
            search: String::new(),
            search_changed: None,
            filter: Filter::default(),
            apps: Vec::new(),
            items: Vec::new(),
            before: None,
            exhausted: false,
            expanded: HashSet::new(),
            max_id: 0,
            last_poll: Instant::now(),
            scroll_to: None,
            error: None,
        };
        c.reload();
        if let Some(id) = focus {
            c.focus(id);
        }
        c
    }

    /// Loads pages until `id` is in the list (bounded), opens it and marks it read.
    fn focus(&mut self, id: i64) {
        if self.db.set_read(id, true).is_ok() {
            self.reload();
        }
        for _ in 0..40 {
            if self.items.iter().any(|n| n.id == id) || self.exhausted {
                break;
            }
            self.load_more();
        }
        self.expanded.insert(id);
        self.scroll_to = Some(id);
    }

    fn note_page(&mut self, page: Vec<Notification>) {
        let unpinned: Vec<i64> = page.iter().filter(|n| !n.pinned).map(|n| n.id).collect();
        self.exhausted = unpinned.len() < PAGE as usize;
        if let Some(last) = unpinned.last() {
            self.before = Some(*last);
        }
        self.items.extend(page);
    }

    /// First page again (after a filter change, an edit or new notifications).
    fn reload(&mut self) {
        self.items.clear();
        self.before = None;
        match self.db.query(&self.filter, None, PAGE) {
            Ok(page) => {
                self.note_page(page);
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
        self.apps = self.db.apps().unwrap_or_default();
        self.max_id = self.db.max_id().unwrap_or(self.max_id);
    }

    fn load_more(&mut self) {
        if self.exhausted || self.before.is_none() {
            return;
        }
        match self.db.query(&self.filter, self.before, PAGE) {
            Ok(page) => self.note_page(page.into_iter().filter(|n| !n.pinned).collect()),
            Err(e) => self.error = Some(e),
        }
    }

    fn act(&mut self, r: Result<(), String>) {
        if let Err(e) = r {
            self.error = Some(e);
        }
        self.reload();
    }

    fn open(&self, n: &Notification) {
        match click::target(n.url.as_deref()) {
            ClickTarget::Url(u) => launch::url(&u),
            ClickTarget::Reveal(p) => launch::reveal(&p),
            ClickTarget::Center => {}
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let tr = self.tr;
        ui.horizontal(|ui| {
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text(t(tr, "Search…", "Ara…"))
                    .desired_width(180.0),
            );
            if search.changed() {
                self.search_changed = Some(Instant::now());
            }
            let mut changed = false;
            let app_label = self
                .filter
                .app
                .clone()
                .unwrap_or_else(|| t(tr, "All apps", "Tüm uygulamalar").into());
            egui::ComboBox::from_id_salt("app")
                .selected_text(app_label)
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(
                            &mut self.filter.app,
                            None,
                            t(tr, "All apps", "Tüm uygulamalar"),
                        )
                        .changed();
                    for a in self.apps.clone() {
                        changed |= ui
                            .selectable_value(&mut self.filter.app, Some(a.clone()), a)
                            .changed();
                    }
                });
            let prio_name = |p: Option<Priority>| match p {
                None => t(tr, "Any priority", "Her öncelik"),
                Some(Priority::Low) => "low+",
                Some(Priority::Normal) => "normal+",
                Some(Priority::High) => "high+",
                Some(Priority::Urgent) => "urgent",
            };
            egui::ComboBox::from_id_salt("priority")
                .selected_text(prio_name(self.filter.min_priority))
                .show_ui(ui, |ui| {
                    for p in [
                        None,
                        Some(Priority::Low),
                        Some(Priority::Normal),
                        Some(Priority::High),
                        Some(Priority::Urgent),
                    ] {
                        changed |= ui
                            .selectable_value(&mut self.filter.min_priority, p, prio_name(p))
                            .changed();
                    }
                });
            changed |= ui
                .toggle_value(&mut self.filter.unread_only, t(tr, "Unread", "Okunmamış"))
                .changed();
            if changed {
                self.reload();
            }
        });
        ui.horizontal(|ui| {
            if ui
                .button(t(tr, "Mark all read", "Hepsini okundu yap"))
                .clicked()
            {
                let r = self.db.mark_all_read();
                self.act(r);
            }
            if let Some(e) = &self.error {
                ui.colored_label(egui::Color32::LIGHT_RED, e);
            }
        });
    }

    fn row(&mut self, ui: &mut egui::Ui, n: &Notification) {
        let tr = self.tr;
        let open = self.expanded.contains(&n.id);
        let marker = if n.pinned {
            "📌"
        } else if !n.read {
            "•"
        } else {
            " "
        };
        let mut text = egui::text::LayoutJob::default();
        let strong = egui::TextFormat {
            color: ui.visuals().strong_text_color(),
            ..Default::default()
        };
        let weak = egui::TextFormat {
            color: ui.visuals().weak_text_color(),
            ..Default::default()
        };
        let mark = egui::TextFormat {
            color: self.accent,
            ..Default::default()
        };
        text.append(marker, 0.0, mark);
        text.append(&format!("{} · ", n.app), 6.0, weak.clone());
        text.append(&n.title, 0.0, strong);
        text.append(&format!("   {}", clock(n.time_ms)), 0.0, weak);
        let resp =
            ui.add(egui::Button::selectable(open, text).wrap_mode(egui::TextWrapMode::Truncate));
        if self.scroll_to == Some(n.id) {
            self.scroll_to = None;
            resp.scroll_to_me(Some(egui::Align::Center));
        }
        if resp.clicked() {
            if open {
                self.expanded.remove(&n.id);
            } else {
                self.expanded.insert(n.id);
                if !n.read {
                    let r = self.db.set_read(n.id, true);
                    self.act(r);
                }
            }
        }
        resp.context_menu(|ui| {
            let pin = if n.pinned {
                t(tr, "Unpin", "Sabitlemeyi kaldır")
            } else {
                t(tr, "Pin", "Sabitle")
            };
            if ui.button(pin).clicked() {
                let r = self.db.set_pinned(n.id, !n.pinned);
                self.act(r);
            }
            let read = if n.read {
                t(tr, "Mark unread", "Okunmadı yap")
            } else {
                t(tr, "Mark read", "Okundu yap")
            };
            if ui.button(read).clicked() {
                let r = self.db.set_read(n.id, !n.read);
                self.act(r);
            }
            if n.url.is_some() && ui.button(t(tr, "Open link", "Bağlantıyı aç")).clicked() {
                self.open(n);
            }
            if ui.button(t(tr, "Delete", "Sil")).clicked() {
                let r = self.db.delete(n.id);
                self.act(r);
            }
        });
        if open {
            ui.indent(n.id, |ui| {
                if !n.body.is_empty() {
                    ui.label(&n.body);
                }
                if let Some(u) = &n.url
                    && ui.link(u).clicked()
                {
                    self.open(n);
                }
                if n.truncated {
                    ui.weak(t(
                        tr,
                        "(cut to fit the limits)",
                        "(sınırlara sığması için kesildi)",
                    ));
                }
            });
        }
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        let tr = self.tr;
        if self.items.is_empty() {
            ui.weak(t(tr, "No notifications", "Bildirim yok"));
            return;
        }
        let today = {
            let l = time::local(time::now_ms());
            (l.year, l.month, l.day)
        };
        let groups = view::group(self.items.clone(), today, |ms| {
            let l = time::local(ms);
            (l.year, l.month, l.day)
        });
        let mut near_end = false;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for g in &groups {
                    let label = match g.label {
                        DayLabel::Pinned => t(tr, "Pinned", "Sabitli").to_string(),
                        DayLabel::Today => t(tr, "Today", "Bugün").to_string(),
                        DayLabel::Yesterday => t(tr, "Yesterday", "Dün").to_string(),
                        DayLabel::Date(y, m, d) => format!("{d:02}.{m:02}.{y}"),
                    };
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(label).color(self.accent).small());
                    ui.separator();
                    for n in &g.items {
                        self.row(ui, n);
                    }
                }
                // The end marker coming into view loads the next page.
                let end = ui.label("");
                near_end = ui.is_rect_visible(end.rect);
            });
        if near_end {
            self.load_more();
        }
    }
}

impl eframe::App for Center {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        if self.search_changed.is_some_and(|at| now - at >= DEBOUNCE) {
            self.search_changed = None;
            self.filter.text = self.search.clone();
            self.reload();
        }
        if now - self.last_poll >= POLL {
            self.last_poll = now;
            if self.db.max_id().is_ok_and(|m| m > self.max_id) {
                self.reload();
            }
        }
        egui::CentralPanel::default().show(ui, |ui| {
            self.toolbar(ui);
            ui.separator();
            self.list(ui);
        });
        let wait = if self.search_changed.is_some() {
            DEBOUNCE
        } else {
            POLL
        };
        ui.ctx().request_repaint_after(wait);
    }
}
