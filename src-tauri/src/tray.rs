//! System-tray menu (idea.md §4 / §5.5) — built in Rust, not the frontend.
//!
//! The full §4 command set is reachable here without a shortcut, including the menu-only actions.
//! Every row carries its [`Action::id`] and dispatches through the shared [`crate::dispatch`] —
//! the same path as the global shortcuts — so nothing reimplements placement logic.
//!
//! This module says what goes in the menu, following Rectangle's layout. Drawing it is per OS:
//! `native` (macOS / Windows) or `gnome` (Linux, via our GNOME extension).

use std::sync::Mutex;

use tauri::{AppHandle, Manager};

use crate::config::{self, ConfigState};
use crate::core::actions::Action;

#[cfg(target_os = "linux")]
mod gnome;
#[cfg(not(target_os = "linux"))]
mod native;

#[cfg(target_os = "linux")]
pub use gnome::setup;
#[cfg(not(target_os = "linux"))]
pub use native::setup;

/// Menu id of the dynamic "Ignore [App]" item; action rows use [`Action::id`].
const IGNORE_ID: &str = "ignore-current-app";
/// Menu id of the master switch for global shortcuts.
const SHORTCUTS_ID: &str = "shortcuts-enabled";
const SHORTCUTS_LABEL: &str = "Keyboard Shortcuts";
const SETTINGS_ID: &str = "settings";
const QUIT_ID: &str = "quit";

/// Actions listed directly in the menu, one group between each pair of separator lines.
const SECTIONS: [&[Action]; 4] = {
    use Action::*;
    [
        &[LeftHalf, RightHalf, CenterHalf, TopHalf, BottomHalf],
        &[TopLeft, TopRight, BottomLeft, BottomRight],
        &[
            FirstThird,
            CenterThird,
            LastThird,
            FirstTwoThirds,
            CenterTwoThirds,
            LastTwoThirds,
        ],
        &[
            Maximize,
            AlmostMaximize,
            MaximizeHeight,
            Larger,
            Smaller,
            Center,
            Restore,
        ],
    ]
};

/// An extra section that only means something with a second monitor.
const DISPLAY_SECTION: &[Action] = &[Action::NextDisplay, Action::PreviousDisplay];

/// The less common actions, tucked into submenus.
const SUBMENUS: [(&str, &[Action]); 3] = {
    use Action::*;
    [
        ("Move to Edge", &[MoveLeft, MoveRight, MoveUp, MoveDown]),
        (
            "Fourths",
            &[FirstFourth, SecondFourth, ThirdFourth, LastFourth],
        ),
        (
            "Sixths",
            &[
                SixthTopLeft,
                SixthTopCenter,
                SixthTopRight,
                SixthBottomLeft,
                SixthBottomCenter,
                SixthBottomRight,
            ],
        ),
    ]
};

/// The top-level sections to show.
fn sections(multiple_displays: bool) -> impl Iterator<Item = &'static [Action]> {
    SECTIONS
        .into_iter()
        .chain(multiple_displays.then_some(DISPLAY_SECTION))
}

/// Label and checkmark for the Ignore row, from the frontmost app (022). Generic and unchecked if
/// there's no focused window or window control isn't available yet.
fn ignore_status(app: &AppHandle) -> (String, bool) {
    match config::get_frontmost_app(app.state()) {
        Ok(status) => (format!("Ignore \"{}\"", status.name), status.ignored),
        Err(_) => ("Ignore Current App".to_string(), false),
    }
}

fn shortcuts_enabled(app: &AppHandle) -> bool {
    let state = app.state::<Mutex<ConfigState>>();
    let enabled = state.lock().unwrap().config.shortcuts_enabled;
    enabled
}

/// Flip the master switch from the menu.
fn toggle_shortcuts(app: &AppHandle) {
    let enabled = !shortcuts_enabled(app);
    if let Err(e) = config::set_shortcuts_enabled(app.clone(), app.state(), enabled) {
        eprintln!("[jc-grid-manager] toggle shortcuts — {}", e.message);
    }
}

/// Show + focus the main window. Pre-028 stand-in for opening the Settings window.
fn open_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_lists_every_action_exactly_once() {
        let listed: Vec<Action> = sections(true)
            .chain(SUBMENUS.iter().map(|&(_, actions)| actions))
            .flatten()
            .copied()
            .collect();
        assert_eq!(listed.len(), Action::ALL.len());
        for action in Action::ALL {
            assert!(listed.contains(&action), "{action:?} is not in the menu");
        }
    }

    #[test]
    fn display_moves_need_a_second_monitor() {
        assert!(sections(false).all(|s| !s.contains(&Action::NextDisplay)));
        assert!(sections(true).any(|s| s.contains(&Action::NextDisplay)));
    }
}
