//! Linux: the menu is drawn by our GNOME extension, from a description sent over D-Bus.
//!
//! An ordinary tray icon (what Tauri offers) leaves the layout to GNOME: icons land on the right,
//! shortcuts can't be aligned, and a long menu can't scroll. It is still created here, as a small
//! fallback for when the extension can't draw the real menu (not loaded yet, or an older version
//! that is waiting for the user to log in again).

use std::sync::Mutex;

use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Listener, Manager};

use super::{
    ignore_status, open_main_window, sections, toggle_shortcuts, IGNORE_ID, QUIT_ID, SETTINGS_ID,
    SHORTCUTS_ID, SHORTCUTS_LABEL, SUBMENUS,
};
use crate::config::{self, Config, ConfigState};
use crate::core::actions::Action;
use crate::core::preview;
use crate::platform::{linux, Platform};

const TRAY_ID: &str = "main";
const ABOUT_ID: &str = "about";

/// One row of the menu, as `gnome-extension/menu.js` reads it.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Entry {
    Item {
        id: &'static str,
        label: String,
        hint: Option<String>,
        icon: Option<Vec<preview::Shape>>,
        checked: bool,
    },
    Submenu {
        label: &'static str,
        items: Vec<Entry>,
    },
    Separator,
}

fn plain(id: &'static str, label: impl Into<String>, checked: bool) -> Entry {
    Entry::Item {
        id,
        label: label.into(),
        hint: None,
        icon: None,
        checked,
    }
}

fn action_entry(action: Action, config: &Config) -> Entry {
    Entry::Item {
        id: action.id(),
        label: action.label().to_string(),
        // The shared hint draws Super as ⌘, which means nothing on a PC keyboard.
        hint: config
            .effective_bind(action)
            .filter(|_| config.shortcuts_enabled)
            .map(|bind| bind.hint().replace('⌘', " Super ")),
        icon: Some(preview::shapes(action)),
        checked: false,
    }
}

fn description(config: &Config, multiple_displays: bool, ignore: (String, bool)) -> Vec<Entry> {
    let mut entries = Vec::new();
    for section in sections(multiple_displays) {
        entries.extend(section.iter().map(|&a| action_entry(a, config)));
        entries.push(Entry::Separator);
    }
    entries.extend(SUBMENUS.iter().map(|&(label, actions)| Entry::Submenu {
        label,
        items: actions.iter().map(|&a| action_entry(a, config)).collect(),
    }));
    entries.extend([
        Entry::Separator,
        plain(SHORTCUTS_ID, SHORTCUTS_LABEL, config.shortcuts_enabled),
        plain(IGNORE_ID, ignore.0, ignore.1),
        Entry::Separator,
        plain(SETTINGS_ID, "Settings…", false),
        plain(ABOUT_ID, "About", false),
        plain(QUIT_ID, "Quit JC Grid Manager", false),
    ]);
    entries
}

/// Send the current menu to the extension, and show the fallback tray icon only if that fails.
fn publish(app: &AppHandle) {
    let config = app.state::<Mutex<ConfigState>>().lock().unwrap().config.clone();
    let multiple_displays = linux::LinuxPlatform.displays().len() > 1;
    let entries = description(&config, multiple_displays, ignore_status(app));
    let sent = serde_json::to_string(&entries)
        .map_err(|e| e.to_string())
        .and_then(|json| linux::set_menu(&json));
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_visible(sent.is_err());
    }
}

fn publish_on_main_thread(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || publish(&handle));
}

fn show_settings(app: &AppHandle) {
    open_main_window(app);
    linux::raise_own_window();
}

fn handle_click(app: &AppHandle, id: &str) {
    match id {
        QUIT_ID => app.exit(0),
        SETTINGS_ID => show_settings(app),
        ABOUT_ID => {
            show_settings(app);
            let _ = app.emit("show-about", ());
        }
        // Republished by the `bindings-changed` listener.
        SHORTCUTS_ID => toggle_shortcuts(app),
        IGNORE_ID => {
            if let Err(e) = config::toggle_ignore_current_app(app.clone(), app.state()) {
                eprintln!("[jc-grid-manager] toggle ignore — {}", e.message);
            }
            publish(app);
        }
        other => {
            if let Some(action) = Action::from_id(other) {
                crate::dispatch(app, action);
            }
        }
    }
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let relogin = MenuItem::new(app, "Log out and back in for the full menu", false, None::<&str>)?;
    let settings = MenuItem::with_id(app, SETTINGS_ID, "Settings…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT_ID, "Quit JC Grid Manager", true, None::<&str>)?;
    let fallback = Menu::with_items(app, &[&relogin, &settings, &quit])?;
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("JC Grid Manager")
        .menu(&fallback)
        .on_menu_event(|app, event| handle_click(app, event.id.as_ref()))
        .build(app)?;

    let handle = app.clone();
    linux::on_menu_activated(move |id| {
        let app = handle.clone();
        let _ = handle.run_on_main_thread(move || handle_click(&app, &id));
    });
    // Keep the menu current: the Ignore row follows focus, shortcut hints follow rebinding, and
    // the whole thing is re-sent whenever the extension comes back (e.g. after the lock screen).
    let handle = app.clone();
    linux::on_focus_changed(move || publish_on_main_thread(&handle));
    let handle = app.clone();
    linux::on_extension_changed(move || publish_on_main_thread(&handle));
    let handle = app.clone();
    app.listen_any("bindings-changed", move |_| publish_on_main_thread(&handle));

    publish(app);
    Ok(())
}
