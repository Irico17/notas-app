//! System tray icon and its menu.

use dioxus::desktop::trayicon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use dioxus::desktop::trayicon::{Icon, TrayIcon, TrayIconBuilder};
use notas_core::Lang;

use crate::bus::{self, AppEvent};
use crate::i18n::tr;

pub struct Tray {
    _icon: TrayIcon,
    menu: Menu,
    update: MenuItem,
    update_shown: std::cell::Cell<bool>,
    new: MenuItem,
    notes: MenuItem,
    dictate: MenuItem,
    sync: MenuItem,
    quit: MenuItem,
}

const ID_NEW: &str = "notas-new";
const ID_NOTES: &str = "notas-notes";
const ID_DICTATE: &str = "notas-dictate";
const ID_SYNC: &str = "notas-sync";
const ID_QUIT: &str = "notas-quit";
const ID_UPDATE: &str = "notas-update";

pub fn init(lang: Lang) -> Option<Tray> {
    let new = MenuItem::with_id(ID_NEW, tr(lang, "tray_new"), true, None);
    let notes = MenuItem::with_id(ID_NOTES, tr(lang, "tray_notes"), true, None);
    let dictate = MenuItem::with_id(ID_DICTATE, tr(lang, "tray_dictate"), true, None);
    let sync = MenuItem::with_id(ID_SYNC, tr(lang, "tray_sync"), true, None);
    let quit = MenuItem::with_id(ID_QUIT, tr(lang, "tray_quit"), true, None);
    let update = MenuItem::with_id(ID_UPDATE, tr(lang, "tray_update"), true, None);
    let menu = Menu::new();
    if let Err(e) = menu.append_items(&[
        &new,
        &notes,
        &dictate,
        &sync,
        &PredefinedMenuItem::separator(),
        &quit,
    ]) {
        log::error!("tray menu: {e}");
    }
    let icon = dioxus::desktop::icon_from_memory::<Icon>(crate::ICON_32).ok();
    let mut b = TrayIconBuilder::new()
        .with_menu(Box::new(menu.clone()))
        .with_menu_on_left_click(false)
        .with_tooltip("Notas");
    if let Some(i) = icon {
        b = b.with_icon(i);
    }
    match b.build() {
        Ok(icon) => Some(Tray {
            _icon: icon,
            menu,
            update,
            update_shown: std::cell::Cell::new(false),
            new,
            notes,
            dictate,
            sync,
            quit,
        }),
        Err(e) => {
            log::error!("tray icon: {e}");
            None
        }
    }
}

impl Tray {
    /// Shows "Hay una actualización" at the top of the menu while `version` is `Some`.
    pub fn set_update(&self, lang: Lang, version: Option<&str>) {
        match version {
            Some(v) => {
                self.update.set_text(crate::update::tray_label(lang, v));
                if !self.update_shown.replace(true) {
                    if let Err(e) = self.menu.insert(&self.update, 0) {
                        log::error!("tray update item: {e}");
                    }
                }
            }
            None => {
                if self.update_shown.replace(false) {
                    let _ = self.menu.remove(&self.update);
                }
            }
        }
    }

    pub fn relabel(&self, lang: Lang) {
        self.new.set_text(tr(lang, "tray_new"));
        self.notes.set_text(tr(lang, "tray_notes"));
        self.dictate.set_text(tr(lang, "tray_dictate"));
        self.sync.set_text(tr(lang, "tray_sync"));
        self.quit.set_text(tr(lang, "tray_quit"));
    }
}

/// Maps a tray menu click to a bus event.
pub fn on_menu(ev: &MenuEvent) {
    let e = match ev.id().0.as_str() {
        ID_NEW => AppEvent::TrayNew,
        ID_NOTES => AppEvent::TrayNotes,
        ID_DICTATE => AppEvent::TrayDictate,
        ID_SYNC => AppEvent::TraySync,
        ID_QUIT => AppEvent::Quit,
        ID_UPDATE => AppEvent::Update(crate::update::UpdateEvent::Tray),
        _ => return,
    };
    bus::send(e);
}
