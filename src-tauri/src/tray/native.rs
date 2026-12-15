//! The native tray / menu-bar menu on macOS and Windows.
//!
//! The dynamic **Ignore "[App]"** item (issue 022) refreshes its label + checkmark to the
//! frontmost app when the cursor enters the tray icon (there is no cross-platform "menu about to
//! open" event; hover precedes the click that opens the menu). Shortcuts shown are the effective
//! binds at build time (idea.md §4).

use std::sync::Mutex;

use tauri::image::Image;
use tauri::menu::{
    AboutMetadata, CheckMenuItem, IconMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem,
    Submenu,
};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Listener, Manager, Wry};

use super::{
    ignore_status, open_main_window, sections, shortcuts_enabled, toggle_shortcuts, IGNORE_ID,
    QUIT_ID, SETTINGS_ID, SHORTCUTS_ID, SHORTCUTS_LABEL, SUBMENUS,
};
use crate::config::{self, Config, ConfigState};
use crate::core::actions::Action;
use crate::core::preview;

/// Build the full §4 tray menu and install it, wiring menu clicks and the hover refresh of the
/// Ignore item. Reads the current config for shortcut hints, so it runs after the config state is
/// managed.
pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let config = {
        let state = app.state::<Mutex<ConfigState>>();
        let guard = state.lock().unwrap();
        guard.config.clone()
    };
    let multiple_displays = app.available_monitors().is_ok_and(|m| m.len() > 1);

    let menu = Menu::new(app)?;
    for section in sections(multiple_displays) {
        for &action in section {
            menu.append(&action_item(app, action, &config)?)?;
        }
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    for (title, actions) in SUBMENUS {
        menu.append(&group(app, title, actions, &config)?)?;
    }

    // Dynamic "Ignore [App]" (022): generic until the first hover fills in the frontmost app.
    let ignore =
        CheckMenuItem::with_id(app, IGNORE_ID, "Ignore Current App", true, false, None::<&str>)?;
    let shortcuts = CheckMenuItem::with_id(
        app,
        SHORTCUTS_ID,
        SHORTCUTS_LABEL,
        true,
        config.shortcuts_enabled,
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(app, SETTINGS_ID, "Settings…", true, None::<&str>)?;
    // Native About panel (name + version from the bundle), no frontend needed. No "Check for
    // Updates…" item — out of scope for v1 (§4/§9).
    let pkg = app.package_info();
    let about = PredefinedMenuItem::about(
        app,
        Some("About"),
        Some(AboutMetadata {
            name: Some(pkg.name.clone()),
            version: Some(pkg.version.to_string()),
            ..Default::default()
        }),
    )?;
    let quit = MenuItem::with_id(app, QUIT_ID, "Quit JC Grid Manager", true, None::<&str>)?;
    menu.append_items(&[
        &PredefinedMenuItem::separator(app)?,
        &shortcuts,
        &ignore,
        &PredefinedMenuItem::separator(app)?,
        &settings,
        &about,
        &quit,
    ])?;

    let ignore_for_menu = ignore.clone();
    let ignore_for_hover = ignore.clone();
    let app_for_hover = app.clone();

    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("JC Grid Manager")
        .menu(&menu)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            QUIT_ID => app.exit(0),
            SETTINGS_ID => open_main_window(app),
            SHORTCUTS_ID => toggle_shortcuts(app),
            IGNORE_ID => match config::toggle_ignore_current_app(app.clone(), app.state()) {
                Ok(_) => refresh_ignore_item(app, &ignore_for_menu),
                Err(e) => eprintln!("[jc-grid-manager] toggle ignore — {}", e.message),
            },
            // Every other id is an action leaf → same dispatch path as the shortcuts.
            other => {
                if let Some(action) = Action::from_id(other) {
                    crate::dispatch(app, action);
                }
            }
        })
        .on_tray_icon_event(move |_tray, event| {
            // Refresh the Ignore label just before the menu opens (Enter precedes the click).
            if let TrayIconEvent::Enter { .. } = event {
                refresh_ignore_item(&app_for_hover, &ignore_for_hover);
            }
        })
        .build(app)?;

    // The switch can also be flipped from the settings window.
    let app_for_sync = app.clone();
    app.listen_any("bindings-changed", move |_| {
        let app = app_for_sync.clone();
        let item = shortcuts.clone();
        let _ = app_for_sync.run_on_main_thread(move || {
            let _ = item.set_checked(shortcuts_enabled(&app));
        });
    });

    Ok(())
}

/// One action leaf: the menu id is the action's stable id (so `on_menu_event` can dispatch it),
/// the icon previews where the window will go, and the effective shortcut shows on the right.
fn action_item(
    app: &AppHandle,
    action: Action,
    config: &Config,
) -> tauri::Result<IconMenuItem<Wry>> {
    let icon = || {
        let pixels = preview::render(action);
        Some(Image::new_owned(pixels, preview::ICON_SIZE, preview::ICON_SIZE))
    };
    let item = |label: &str, accelerator: Option<&str>| {
        IconMenuItem::with_id(app, action.id(), label, true, icon(), accelerator)
    };
    let Some(bind) = config.effective_bind(action) else {
        return item(action.label(), None);
    };
    // A key the menu library can't name falls back to a hint inside the label.
    item(action.label(), Some(&bind.to_shortcut().to_string()))
        .or_else(|_| item(&format!("{}   {}", action.label(), bind.hint()), None))
}

/// A titled submenu of action leaves.
fn group(
    app: &AppHandle,
    title: &str,
    actions: &[Action],
    config: &Config,
) -> tauri::Result<Submenu<Wry>> {
    let items = actions
        .iter()
        .map(|&a| action_item(app, a, config))
        .collect::<tauri::Result<Vec<_>>>()?;
    let refs: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(|i| i as &dyn IsMenuItem<Wry>).collect();
    Submenu::with_items(app, title, true, &refs)
}

/// Set the Ignore item's label and checkmark from the current frontmost app (022).
fn refresh_ignore_item(app: &AppHandle, item: &CheckMenuItem<Wry>) {
    let (label, ignored) = ignore_status(app);
    let _ = item.set_text(label);
    let _ = item.set_checked(ignored);
}
