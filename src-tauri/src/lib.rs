mod config;
mod core;
mod drag_snap;
mod hotkeys;
mod platform;
mod shortcuts;
mod tray;

use std::sync::{LazyLock, Mutex};

use crate::config::ConfigState;
use crate::core::actions::Action;
use crate::core::state::SnapState;
use tauri::Manager;
use tauri_plugin_autostart::ManagerExt;
#[cfg(not(target_os = "linux"))]
use tauri_plugin_global_shortcut::ShortcutState;
use tauri_plugin_global_shortcut::Shortcut;

/// The one snap state machine (idea.md §7). It is global + mutable because a repeated shortcut
/// must see the previous snap. Guarded by a `Mutex`; today it is only ever touched from the
/// main thread (snaps run there), so contention is nil.
static SNAP_STATE: LazyLock<Mutex<SnapState>> = LazyLock::new(|| Mutex::new(SnapState::new()));

/// Passed by the login item only, so a launch at login stays in the tray.
const AUTOSTART_ARG: &str = "--autostart";

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

/// Resolve a fired shortcut against the live effective registry (rebinding may have changed it)
/// and dispatch its action.
fn handle_shortcut(app: &tauri::AppHandle, shortcut: &Shortcut) {
    let action = {
        let state = app.state::<Mutex<ConfigState>>();
        let guard = state.lock().unwrap();
        guard
            .registry
            .iter()
            .find(|(s, _)| s == shortcut)
            .map(|(_, action)| *action)
    };
    if let Some(action) = action {
        dispatch(app, action);
    }
}

/// Snap a window the user just dropped on an edge, a corner or a snap-bar cell (see [`drag_snap`]).
/// The extension already skips ignored apps and windows that can't be resized.
#[cfg(target_os = "linux")]
fn handle_drop(app: &tauri::AppHandle, drop: platform::linux::Drop) {
    let Some((action, fraction)) = drag_snap::target(&drop.zone) else {
        return;
    };
    let _ = app.run_on_main_thread(move || {
        let mut state = SNAP_STATE.lock().unwrap();
        match platform::snap_dropped(&drop, action, fraction, &mut state) {
            Ok(true) => {}
            Ok(false) => platform::notify_no_op(),
            Err(e) => eprintln!("[jc-grid-manager] drag to {} — {e}", drop.zone),
        }
    });
}

/// Route a fired action through the §7 state machine. Restore returns to the pre-snap baseline;
/// every other action runs through the geometry table with the live user tunables. Shared by the
/// global-shortcut handler and the tray menu (issue 024).
pub(crate) fn dispatch(app: &tauri::AppHandle, action: Action) {
    // Snapshot the live config the action needs — sizing tunables (may have changed via
    // `set_tunable`) and the ignore list (§4) — so we don't hold the config lock across window I/O.
    let (tunables, ignore_apps) = {
        let state = app.state::<Mutex<ConfigState>>();
        let guard = state.lock().unwrap();
        (guard.config.tunables, guard.config.ignore_apps.clone())
    };
    // AppKit / Accessibility calls must run on the main thread.
    let _ = app.run_on_main_thread(move || {
        // The settings window never moves or resizes.
        if platform::focused_window_is_own() {
            return;
        }

        // Ignore-app list (§4): if the frontmost app is ignored, skip silently (the user opted
        // in). Only resolve identity when something is actually ignored — that avoids an extra
        // Accessibility round-trip on every keypress in the common (empty-list) case.
        if !ignore_apps.is_empty() {
            if let Ok(identity) = platform::focused_app_identity() {
                if identity.is_ignored(&ignore_apps) {
                    println!(
                        "[jc-grid-manager] {} — {} is ignored, skipping",
                        action.label(),
                        identity.display_label()
                    );
                    return;
                }
            }
        }

        let mut state = SNAP_STATE.lock().unwrap();
        if action == Action::Restore {
            match platform::restore(&mut state) {
                Ok(true) => {}
                Ok(false) => {
                    println!("[jc-grid-manager] nothing to restore");
                    platform::notify_no_op();
                }
                Err(e) => eprintln!("[jc-grid-manager] restore — {e}"),
            }
            return;
        }
        match platform::perform(action, &mut state, tunables) {
            Ok(true) => {}
            Ok(false) => {
                println!("[jc-grid-manager] {} — nothing to do", action.label());
                platform::notify_no_op();
            }
            Err(e) => eprintln!("[jc-grid-manager] {} — {e}", action.label()),
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Declare per-monitor-DPI-v2 awareness before any window/monitor query (issue 026) so the
    // Windows shim reports true physical pixels on mixed-DPI setups. No-op off Windows.
    platform::ensure_dpi_awareness();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        // Launch at login (idea.md §8) — off by default; toggled via get/set_autostart. The OS
        // login item is the source of truth; config (020) mirrors it for the settings UI.
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ));

    // Linux grabs its shortcuts through the GNOME extension instead (see `hotkeys`).
    #[cfg(not(target_os = "linux"))]
    let builder = builder.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, shortcut, event| {
                if matches!(event.state(), ShortcutState::Pressed) {
                    handle_shortcut(app, shortcut);
                }
            })
            .build(),
    );

    builder
        .invoke_handler(tauri::generate_handler![
            greet,
            config::get_config,
            config::get_bindings,
            config::set_binding,
            config::reset_binding,
            config::reset_all_bindings,
            config::set_tunable,
            config::set_shortcuts_enabled,
            config::set_drag_snap,
            config::get_drag_snap_state,
            config::get_autostart,
            config::set_autostart,
            config::get_frontmost_app,
            config::toggle_ignore_current_app,
            config::get_accessibility_state,
            config::prompt_accessibility,
            config::open_accessibility_settings,
            config::get_platform_notices
        ])
        .setup(|app| {
            // Load the persisted per-machine config (or defaults on first run) and register the
            // effective shortcuts — user overrides layered over the §4 defaults (issue 020). A
            // bind the OS refuses is logged, not fatal.
            let state = ConfigState::new(config::load(app.handle()));
            config::apply_hotkeys(app.handle(), &state.config);
            let config = state.config.clone();
            app.manage(Mutex::new(state));

            #[cfg(target_os = "linux")]
            {
                platform::linux::update_installed_extension();
                let handle = app.handle().clone();
                if let Err(e) = platform::linux::listen(move |shortcut| {
                    handle_shortcut(&handle, &shortcut)
                }) {
                    eprintln!("[jc-grid-manager] global shortcuts unavailable: {e}");
                }
                let handle = app.handle().clone();
                platform::linux::on_drop(move |drop| handle_drop(&handle, drop));
            }

            drag_snap::apply(&config);

            // Menu-bar / system-tray icon with the full §4 menu (issue 024).
            tray::setup(app.handle())?;

            // Tray-only utility (issue 031): hide the macOS dock icon (the Windows taskbar button
            // is skipped via tauri.conf `skipTaskbar`), and make closing the settings window hide
            // it so the app keeps running in the tray instead of quitting.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // Login items written by older versions lack `AUTOSTART_ARG`; rewrite ours. Release
            // builds only, so `tauri dev` never points the login item at a debug binary.
            if !cfg!(debug_assertions) {
                let autolaunch = app.autolaunch();
                if autolaunch.is_enabled().unwrap_or(false) {
                    if let Err(e) = autolaunch.enable() {
                        eprintln!("[jc-grid-manager] could not update the login item: {e}");
                    }
                }
            }

            if let Some(window) = app.get_webview_window("main") {
                // The window starts hidden (tauri.conf `visible`). Show it when the user opened
                // the app, or when it still needs window-control access and must onboard them.
                let at_login = std::env::args().any(|arg| arg == AUTOSTART_ARG);
                if !at_login || !platform::accessibility_trusted() {
                    let _ = window.show();
                }

                let win = window.clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = win.hide();
                    }
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
