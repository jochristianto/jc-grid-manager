//! Global-shortcut registration, behind one interface for every OS.
//!
//! macOS and Windows use `tauri-plugin-global-shortcut`. That plugin grabs keys through X11 on
//! Linux, which never fires for native Wayland windows, so Linux asks the GNOME extension to grab
//! them instead (see `platform/linux.rs`). The plugin's [`Shortcut`] type is the shared currency
//! on all three.

use tauri::AppHandle;
use tauri_plugin_global_shortcut::Shortcut;

#[cfg(not(target_os = "linux"))]
mod imp {
    use super::*;
    use tauri_plugin_global_shortcut::GlobalShortcutExt;

    pub fn register(app: &AppHandle, shortcut: Shortcut) -> Result<(), String> {
        app.global_shortcut()
            .register(shortcut)
            .map_err(|e| e.to_string())
    }

    pub fn unregister(app: &AppHandle, shortcut: Shortcut) {
        let _ = app.global_shortcut().unregister(shortcut);
    }

    pub fn unregister_all(app: &AppHandle) {
        let _ = app.global_shortcut().unregister_all();
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::platform::linux;

    pub fn register(_app: &AppHandle, shortcut: Shortcut) -> Result<(), String> {
        linux::register(shortcut)
    }

    pub fn unregister(_app: &AppHandle, shortcut: Shortcut) {
        linux::unregister(shortcut);
    }

    pub fn unregister_all(_app: &AppHandle) {
        linux::unregister_all();
    }
}

pub use imp::{register, unregister, unregister_all};
