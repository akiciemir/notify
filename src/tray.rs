//! Tray icon: open, quiet toggle, mute for an hour, quit. A dot shows unread notifications.

use std::error::Error;

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::i18n::{Text, text};
use crate::win::queue::{Raw, TrayCmd, push};

/// Resource ids of the icons build.rs embeds (assets/notify.rc).
const ICON: u16 = 1;
const ICON_UNREAD: u16 = 2;

pub struct Tray {
    icon: TrayIcon,
    quiet: CheckMenuItem,
    tr: bool,
    unread: bool,
    is_quiet: bool,
}

fn load(id: u16) -> Result<Icon, Box<dyn Error>> {
    Ok(Icon::from_resource(id, Some((32, 32)))
        .or_else(|_| Icon::from_rgba([0x7a, 0xa2, 0xf7, 0xff].repeat(16 * 16), 16, 16))?)
}

impl Tray {
    pub fn build(tr: bool) -> Result<Tray, Box<dyn Error>> {
        let item = |t: Text| MenuItem::new(text(tr, t), true, None);
        let menu = Menu::new();
        let open = item(Text::Open);
        let quiet = CheckMenuItem::new(text(tr, Text::QuietHours), true, false, None);
        let mute = item(Text::MuteHour);
        let quit = item(Text::Quit);
        menu.append(&open)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&quiet)?;
        menu.append(&mute)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&quit)?;
        let ids = [
            (open.id().clone(), TrayCmd::Open),
            (quiet.id().clone(), TrayCmd::ToggleQuiet),
            (mute.id().clone(), TrayCmd::MuteHour),
            (quit.id().clone(), TrayCmd::Quit),
        ];
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            if let Some((_, cmd)) = ids.iter().find(|(id, _)| *id == e.id) {
                push(Raw::Tray(*cmd));
            }
        })));
        // Left click opens the center; the menu is on right click.
        TrayIconEvent::set_event_handler(Some(|e: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            } = e
            {
                push(Raw::Tray(TrayCmd::Open));
            }
        }));
        let icon = TrayIconBuilder::new()
            .with_tooltip("Notify")
            .with_icon(load(ICON)?)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;
        Ok(Tray {
            icon,
            quiet,
            tr,
            unread: false,
            is_quiet: false,
        })
    }

    pub fn set_unread(&mut self, unread: bool) {
        if unread != self.unread {
            self.unread = unread;
            if let Ok(icon) = load(if unread { ICON_UNREAD } else { ICON }) {
                let _ = self.icon.set_icon(Some(icon));
            }
        }
    }

    pub fn set_quiet(&mut self, quiet: bool) {
        // A click flips the check mark itself; always put back the real state.
        self.quiet.set_checked(quiet);
        if quiet != self.is_quiet {
            self.is_quiet = quiet;
            let tip = if quiet {
                format!("Notify — {}", text(self.tr, Text::Quiet))
            } else {
                "Notify".into()
            };
            let _ = self.icon.set_tooltip(Some(tip));
        }
    }
}
