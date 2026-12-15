//! Linux (GNOME) window control, through the bundled GNOME Shell extension.
//!
//! Wayland gives an ordinary app no way to move other apps' windows or to grab global keys, so
//! unlike macOS and Windows the I/O can't happen in-process. The extension in `gnome-extension/`
//! runs inside GNOME Shell and exposes those operations on the session bus; this module is the
//! client. It implements the same [`Platform`] shim — raw I/O only, no placement logic.
//!
//! GNOME reports frames and work areas in logical pixels with a top-left origin, which is already
//! the shared space of [`crate::core::geometry::Rect`].

use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};
use zbus::blocking::Connection;

use super::{Platform, WindowIdentity};
use crate::core::geometry::{display_for, Rect};

const EXTENSION_UUID: &str = "jc-grid-manager@jochristianto.com";

/// The extension's files, embedded so any build (dev, `.deb`) can install them.
const EXTENSION_FILES: [(&str, &[u8]); 8] = [
    (
        "metadata.json",
        include_bytes!("../../gnome-extension/metadata.json"),
    ),
    (
        "extension.js",
        include_bytes!("../../gnome-extension/extension.js"),
    ),
    ("menu.js", include_bytes!("../../gnome-extension/menu.js")),
    (
        "dragSnap.js",
        include_bytes!("../../gnome-extension/dragSnap.js"),
    ),
    ("zones.js", include_bytes!("../../gnome-extension/zones.js")),
    (
        "snapBar.js",
        include_bytes!("../../gnome-extension/snapBar.js"),
    ),
    (
        "stylesheet.css",
        include_bytes!("../../gnome-extension/stylesheet.css"),
    ),
    // The app's own icon, for the top-bar button.
    ("icon.png", include_bytes!("../../icons/128x128.png")),
];

#[zbus::proxy(
    interface = "com.jochristianto.JcGridManager.Shell",
    default_service = "com.jochristianto.JcGridManager.Shell",
    default_path = "/com/jochristianto/JcGridManager/Shell"
)]
trait Bridge {
    fn get_focused_window(&self) -> zbus::Result<(u64, String, String)>;
    fn get_window_frame(&self, id: u64) -> zbus::Result<(i32, i32, i32, i32)>;
    fn get_work_areas(&self) -> zbus::Result<Vec<(i32, i32, i32, i32)>>;
    fn move_resize_window(
        &self,
        id: u64,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> zbus::Result<()>;
    fn beep(&self) -> zbus::Result<()>;
    fn set_menu(&self, description: &str) -> zbus::Result<()>;
    fn set_drag_snap(&self, config: &str) -> zbus::Result<bool>;
    fn activate_process_window(&self, pid: u32) -> zbus::Result<()>;
    fn grab_accelerator(&self, accelerator: &str) -> zbus::Result<bool>;
    fn ungrab_accelerator(&self, accelerator: &str) -> zbus::Result<()>;
    fn ungrab_all(&self) -> zbus::Result<()>;

    #[zbus(signal)]
    fn accelerator_activated(&self, accelerator: String) -> zbus::Result<()>;
    #[zbus(signal)]
    fn focus_changed(&self) -> zbus::Result<()>;
    #[zbus(signal)]
    fn menu_activated(&self, id: String) -> zbus::Result<()>;
    #[zbus(signal)]
    fn window_dropped(
        &self,
        window: u64,
        zone: String,
        monitor: u32,
        baseline: (i32, i32, i32, i32),
    ) -> zbus::Result<()>;
}

/// The shared session-bus proxy. Built once; it stays valid across extension restarts because it
/// addresses the well-known name, not a particular owner.
fn bridge() -> Result<&'static BridgeProxyBlocking<'static>, String> {
    static PROXY: OnceLock<Result<BridgeProxyBlocking<'static>, String>> = OnceLock::new();
    PROXY
        .get_or_init(|| {
            let connection = Connection::session().map_err(|e| e.to_string())?;
            BridgeProxyBlocking::builder(&connection)
                .cache_properties(zbus::proxy::CacheProperties::No)
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Whether the extension is loaded and answering on the bus.
pub fn is_available() -> bool {
    bridge().is_ok_and(|b| b.get_work_areas().is_ok())
}

fn call_error(e: zbus::Error) -> String {
    format!("GNOME extension call failed (is it enabled?): {e}")
}

pub fn beep() {
    if let Ok(b) = bridge() {
        let _ = b.beep();
    }
}

/// Have the extension draw the top-bar menu described by `description` (JSON).
pub fn set_menu(description: &str) -> Result<(), String> {
    bridge()?.set_menu(description).map_err(call_error)
}

/// The drag-to-snap settings last asked for, re-sent whenever the extension (re)appears.
static DRAG_SNAP: Mutex<Option<String>> = Mutex::new(None);

/// Send the drag-to-snap settings (JSON, see [`crate::drag_snap`]) to the extension. `Ok(true)`
/// means another tiling extension is running and will also react to drags.
pub fn set_drag_snap(config: &str) -> Result<bool, String> {
    *DRAG_SNAP.lock().unwrap() = Some(config.to_string());
    bridge()?.set_drag_snap(config).map_err(call_error)
}

fn resend_drag_snap() {
    let config = DRAG_SNAP.lock().unwrap().clone();
    if let (Some(config), Ok(b)) = (config, bridge()) {
        if let Err(e) = b.set_drag_snap(&config) {
            eprintln!("[jc-grid-manager] drag to snap unavailable: {e}");
        }
    }
}

/// A window the user dropped on a snap zone.
pub struct Drop {
    pub window: u64,
    /// The zone or snap-bar cell, for [`crate::drag_snap::target`].
    pub zone: String,
    /// Index of the display it was dropped on, as in [`Platform::displays`].
    pub monitor: usize,
    /// The window's frame before the drag.
    pub baseline: Rect,
}

/// Call `handler` on a background thread for each window dropped on a snap zone.
pub fn on_drop(handler: impl Fn(Drop) + Send + 'static) {
    let Ok(signals) = bridge().and_then(|b| b.receive_window_dropped().map_err(call_error)) else {
        return;
    };
    std::thread::spawn(move || {
        for signal in signals {
            if let Ok(args) = signal.args() {
                handler(Drop {
                    window: args.window,
                    zone: args.zone,
                    monitor: args.monitor as usize,
                    baseline: rect_from(args.baseline),
                });
            }
        }
    });
}

/// Bring this app's window to the front. Wayland doesn't let the app do that itself.
pub fn raise_own_window() {
    if let Ok(b) = bridge() {
        let _ = b.activate_process_window(std::process::id());
    }
}

/// Call `handler` on a background thread with the id of each menu row the user picks.
pub fn on_menu_activated(handler: impl Fn(String) + Send + 'static) {
    let Ok(signals) = bridge().and_then(|b| b.receive_menu_activated().map_err(call_error)) else {
        return;
    };
    std::thread::spawn(move || {
        for signal in signals {
            if let Ok(args) = signal.args() {
                handler(args.id);
            }
        }
    });
}

/// Call `handler` on a background thread whenever the extension appears or disappears.
pub fn on_extension_changed(handler: impl Fn() + Send + 'static) {
    let Ok(owners) = bridge().and_then(|b| {
        b.inner()
            .receive_owner_changed()
            .map_err(call_error)
    }) else {
        return;
    };
    std::thread::spawn(move || {
        for _ in owners {
            handler();
        }
    });
}

/// A window as the extension identifies it, with the owning app captured at lookup time.
pub struct LinuxWindow {
    id: u64,
    app_id: String,
    app_name: String,
}

impl LinuxWindow {
    /// A window known only by id, for moving one that may not have focus.
    pub fn from_id(id: u64) -> Self {
        LinuxWindow {
            id,
            app_id: String::new(),
            app_name: String::new(),
        }
    }
}

pub struct LinuxPlatform;

impl Platform for LinuxPlatform {
    type Window = LinuxWindow;

    fn focused_window(&self) -> Result<Self::Window, String> {
        let (id, app_id, app_name) = bridge()?.get_focused_window().map_err(call_error)?;
        Ok(LinuxWindow {
            id,
            app_id,
            app_name,
        })
    }

    fn frame(&self, win: &Self::Window) -> Rect {
        bridge()
            .ok()
            .and_then(|b| b.get_window_frame(win.id).ok())
            .map_or(Rect::ZERO, rect_from)
    }

    fn set_frame(&self, win: &Self::Window, rect: Rect) -> Result<(), String> {
        // Round the edges rather than the size, so adjacent snaps (thirds, sixths) share an edge
        // with no 1px gap or overlap.
        let (x, y) = (rect.x.round(), rect.y.round());
        let w = (rect.x + rect.w).round() - x;
        let h = (rect.y + rect.h).round() - y;
        bridge()?
            .move_resize_window(win.id, x as i32, y as i32, w as i32, h as i32)
            .map_err(call_error)
    }

    fn work_area(&self, win: &Self::Window) -> Rect {
        display_for(self.frame(win), &self.displays())
    }

    fn displays(&self) -> Vec<Rect> {
        bridge()
            .ok()
            .and_then(|b| b.get_work_areas().ok())
            .map(|areas| areas.into_iter().map(rect_from).collect())
            .unwrap_or_default()
    }

    fn identity(&self, win: &Self::Window) -> WindowIdentity {
        let non_empty = |s: &str| (!s.is_empty()).then(|| s.to_string());
        WindowIdentity {
            bundle_id: non_empty(&win.app_id),
            name: non_empty(&win.app_name),
        }
    }

    fn is_own(&self, win: &Self::Window) -> bool {
        // The extension reports an app rather than a process id.
        is_own_app(&win.app_id) || is_own_app(&win.app_name)
    }
}

/// Whether GNOME's id or name for an app means this one. It is named after the desktop entry
/// ("JC Grid Manager.desktop") when installed, and after the window class (the binary name) when
/// there is no entry, as in a dev build.
fn is_own_app(app: &str) -> bool {
    app.trim_end_matches(".desktop")
        .replace(' ', "-")
        .eq_ignore_ascii_case(env!("CARGO_PKG_NAME"))
}

fn rect_from((x, y, w, h): (i32, i32, i32, i32)) -> Rect {
    Rect::new(x.into(), y.into(), w.into(), h.into())
}

// ----- Global shortcuts ----------------------------------------------------------------------

/// Every shortcut the app wants held. Kept here so they can be re-grabbed whenever the extension
/// (re)appears — GNOME unloads extensions on the lock screen, for example.
static WANTED: Mutex<Vec<Shortcut>> = Mutex::new(Vec::new());

/// Grab `shortcut`. Fails if GNOME refuses it (already taken). If the extension isn't running yet
/// the shortcut is remembered and grabbed when it appears.
pub fn register(shortcut: Shortcut) -> Result<(), String> {
    let accelerator =
        accelerator(&shortcut).ok_or_else(|| "that key isn't supported on Linux".to_string())?;
    if is_available() && !grab(bridge()?, &accelerator).map_err(call_error)? {
        return Err(format!(
            "{accelerator} is already used by GNOME or an extension"
        ));
    }
    let mut wanted = WANTED.lock().unwrap();
    if !wanted.contains(&shortcut) {
        wanted.push(shortcut);
    }
    Ok(())
}

/// GNOME binds this as one of its "show desktop" shortcuts. The app takes it for First Third;
/// Super+D still shows the desktop.
const CTRL_SUPER_D: &str = "<Control><Super>d";

/// Ask the extension for `accelerator`. `Ok(false)` means something else holds it.
fn grab(b: &BridgeProxyBlocking, accelerator: &str) -> zbus::Result<bool> {
    if b.grab_accelerator(accelerator)? {
        return Ok(true);
    }
    if accelerator != CTRL_SUPER_D {
        return Ok(false);
    }
    match release_ctrl_super_d() {
        Ok(true) => {}
        Ok(false) => return Ok(false),
        Err(e) => {
            eprintln!("[jc-grid-manager] could not free {CTRL_SUPER_D}: {e}");
            return Ok(false);
        }
    }
    // GNOME picks up the setting change a moment later.
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(50));
        if b.grab_accelerator(accelerator)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Remove Ctrl+Super+D from GNOME's "show desktop" shortcuts. `Ok(false)` if it wasn't there.
fn release_ctrl_super_d() -> Result<bool, String> {
    const SCHEMA: &str = "org.gnome.desktop.wm.keybindings";
    let current = gsettings(&["get", SCHEMA, "show-desktop"])?;
    let Some(updated) = without_ctrl_super_d(&current) else {
        return Ok(false);
    };
    gsettings(&["set", SCHEMA, "show-desktop", &updated])?;
    println!("[jc-grid-manager] took Ctrl+Super+D from GNOME's show-desktop shortcuts");
    Ok(true)
}

/// A `gsettings get` list of accelerators minus any spelling of Ctrl+Super+D, or `None` if there
/// was none to remove.
fn without_ctrl_super_d(list: &str) -> Option<String> {
    let is_ctrl_super_d = |item: &str| {
        let item = item
            .trim_matches('\'')
            .to_ascii_lowercase()
            .replace("<primary>", "<control>")
            .replace("<ctrl>", "<control>");
        item == "<control><super>d" || item == "<super><control>d"
    };
    let items: Vec<&str> = list_items(list).collect();
    let kept: Vec<&str> = items
        .iter()
        .copied()
        .filter(|item| !is_ctrl_super_d(item))
        .collect();
    if kept.len() == items.len() {
        None
    } else if kept.is_empty() {
        Some("@as []".to_string())
    } else {
        Some(format!("[{}]", kept.join(", ")))
    }
}

/// The quoted entries of a GVariant string array as printed by `gsettings get`.
fn list_items(list: &str) -> impl Iterator<Item = &str> {
    list.trim()
        .trim_start_matches("@as")
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
}

pub fn unregister(shortcut: Shortcut) {
    WANTED.lock().unwrap().retain(|s| *s != shortcut);
    if let (Ok(b), Some(accelerator)) = (bridge(), accelerator(&shortcut)) {
        let _ = b.ungrab_accelerator(&accelerator);
    }
}

pub fn unregister_all() {
    WANTED.lock().unwrap().clear();
    if let Ok(b) = bridge() {
        let _ = b.ungrab_all();
    }
}

fn grab_wanted() {
    let wanted = WANTED.lock().unwrap().clone();
    let Ok(b) = bridge() else { return };
    for accelerator in wanted.iter().filter_map(accelerator) {
        match grab(b, &accelerator) {
            Ok(true) => {}
            Ok(false) => eprintln!(
                "[jc-grid-manager] {accelerator} is already used by GNOME or an extension"
            ),
            Err(e) => eprintln!("[jc-grid-manager] could not grab {accelerator}: {e}"),
        }
    }
}

/// Subscribe to the extension's signals on background threads: `on_shortcut` for each grabbed
/// shortcut that fires, and re-grab everything whenever the extension comes back.
pub fn listen(on_shortcut: impl Fn(Shortcut) + Send + 'static) -> Result<(), String> {
    let b = bridge()?;
    let activations = b.receive_accelerator_activated().map_err(call_error)?;
    std::thread::spawn(move || {
        for signal in activations {
            let Ok(args) = signal.args() else { continue };
            let shortcut = WANTED
                .lock()
                .unwrap()
                .iter()
                .copied()
                .find(|s| accelerator(s).as_deref() == Some(args.accelerator.as_str()));
            if let Some(shortcut) = shortcut {
                on_shortcut(shortcut);
            }
        }
    });

    let owners = b.inner().receive_owner_changed().map_err(call_error)?;
    std::thread::spawn(move || {
        for owner in owners {
            if owner.is_some() {
                grab_wanted();
                resend_drag_snap();
            }
        }
    });
    // Covers the extension having appeared between registration and the subscription above.
    if is_available() {
        grab_wanted();
    }
    Ok(())
}

/// Call `handler` on a background thread each time a different window gains focus.
pub fn on_focus_changed(handler: impl Fn() + Send + 'static) {
    let Ok(signals) = bridge().and_then(|b| b.receive_focus_changed().map_err(call_error)) else {
        return;
    };
    std::thread::spawn(move || {
        for _ in signals {
            handler();
        }
    });
}

/// The GTK accelerator string for `shortcut` (e.g. `<Control><Super>Left`), or `None` for a
/// key with no known keysym name.
fn accelerator(shortcut: &Shortcut) -> Option<String> {
    let mut out = String::new();
    for (modifier, name) in [
        (Modifiers::CONTROL, "<Control>"),
        (Modifiers::ALT, "<Alt>"),
        (Modifiers::SHIFT, "<Shift>"),
        (Modifiers::SUPER, "<Super>"),
    ] {
        if shortcut.mods.contains(modifier) {
            out.push_str(name);
        }
    }
    out.push_str(&keysym(shortcut.key)?);
    Some(out)
}

/// The X keysym name GTK uses for a W3C key code.
fn keysym(code: Code) -> Option<String> {
    let name = code.to_string();
    if let Some(letter) = name.strip_prefix("Key") {
        return Some(letter.to_ascii_lowercase());
    }
    if let Some(digit) = name.strip_prefix("Digit") {
        return Some(digit.to_string());
    }
    if let Some(digit) = name.strip_prefix("Numpad") {
        if digit.len() == 1 {
            return Some(format!("KP_{digit}"));
        }
    }
    // F1–F24 share their names.
    if name
        .strip_prefix('F')
        .is_some_and(|n| n.parse::<u8>().is_ok())
    {
        return Some(name);
    }
    let keysym = match code {
        Code::ArrowLeft => "Left",
        Code::ArrowRight => "Right",
        Code::ArrowUp => "Up",
        Code::ArrowDown => "Down",
        Code::Enter => "Return",
        Code::Backspace => "BackSpace",
        Code::Delete => "Delete",
        Code::Insert => "Insert",
        Code::Escape => "Escape",
        Code::Tab => "Tab",
        Code::Space => "space",
        Code::Home => "Home",
        Code::End => "End",
        Code::PageUp => "Page_Up",
        Code::PageDown => "Page_Down",
        Code::Minus => "minus",
        Code::Equal => "equal",
        Code::BracketLeft => "bracketleft",
        Code::BracketRight => "bracketright",
        Code::Backslash => "backslash",
        Code::Semicolon => "semicolon",
        Code::Quote => "apostrophe",
        Code::Backquote => "grave",
        Code::Comma => "comma",
        Code::Period => "period",
        Code::Slash => "slash",
        Code::NumpadAdd => "KP_Add",
        Code::NumpadSubtract => "KP_Subtract",
        Code::NumpadMultiply => "KP_Multiply",
        Code::NumpadDivide => "KP_Divide",
        Code::NumpadDecimal => "KP_Decimal",
        Code::NumpadEnter => "KP_Enter",
        _ => return None,
    };
    Some(keysym.to_string())
}

// ----- Extension install ---------------------------------------------------------------------

fn extension_dir() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(data.join("gnome-shell/extensions").join(EXTENSION_UUID))
}

fn write_extension() -> io::Result<()> {
    let dir = extension_dir().ok_or_else(|| io::Error::other("no home directory"))?;
    std::fs::create_dir_all(&dir)?;
    for (name, contents) in EXTENSION_FILES {
        std::fs::write(dir.join(name), contents)?;
    }
    Ok(())
}

/// Bring an already-installed extension up to date after an app upgrade. GNOME picks the new
/// code up at the next login.
pub fn update_installed_extension() {
    if extension_dir().is_some_and(|d| d.exists()) {
        if let Err(e) = write_extension() {
            eprintln!("[jc-grid-manager] could not update the GNOME extension: {e}");
        }
    }
}

/// Copy the extension into the user's extensions directory and mark it enabled. GNOME only
/// discovers new extensions at login, so the user has to log out and back in afterwards.
pub fn install_extension() -> Result<(), String> {
    write_extension().map_err(|e| e.to_string())?;

    // Edit the setting directly: `gnome-extensions enable` rejects an extension the running
    // shell hasn't discovered yet.
    let current = gsettings(&["get", "org.gnome.shell", "enabled-extensions"])?;
    if let Some(updated) = with_extension_enabled(&current, EXTENSION_UUID) {
        gsettings(&["set", "org.gnome.shell", "enabled-extensions", &updated])?;
    }
    Ok(())
}

/// Run `gsettings`, returning its trimmed output.
fn gsettings(args: &[&str]) -> Result<String, String> {
    let out = Command::new("gsettings")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Append `uuid` to a GVariant string array as printed by `gsettings get`. `None` if it's
/// already listed.
fn with_extension_enabled(current: &str, uuid: &str) -> Option<String> {
    let quoted = format!("'{uuid}'");
    if current.contains(&quoted) {
        return None;
    }
    let items = current
        .trim()
        .trim_start_matches("@as")
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim();
    Some(if items.is_empty() {
        format!("[{quoted}]")
    } else {
        format!("[{items}, {quoted}]")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::actions::Action;
    use crate::shortcuts::default_bind;

    #[test]
    fn recognizes_its_own_app() {
        assert!(is_own_app("JC Grid Manager.desktop"));
        assert!(is_own_app("JC Grid Manager"));
        assert!(is_own_app("jc-grid-manager"));
        assert!(!is_own_app("dev.warp.Warp.desktop"));
        assert!(!is_own_app("window:3"));
        assert!(!is_own_app(""));
    }

    #[test]
    fn accelerator_uses_gtk_syntax() {
        let shortcut = Shortcut::new(
            Some(Modifiers::CONTROL | Modifiers::SUPER),
            Code::ArrowLeft,
        );
        assert_eq!(
            accelerator(&shortcut).as_deref(),
            Some("<Control><Super>Left")
        );
    }

    #[test]
    fn keysym_covers_the_key_families() {
        for (code, expected) in [
            (Code::KeyU, "u"),
            (Code::Digit7, "7"),
            (Code::Numpad7, "KP_7"),
            (Code::F12, "F12"),
            (Code::Enter, "Return"),
            (Code::Backspace, "BackSpace"),
            (Code::Equal, "equal"),
        ] {
            assert_eq!(keysym(code).as_deref(), Some(expected), "{code:?}");
        }
        assert_eq!(keysym(Code::Fn), None);
    }

    #[test]
    fn every_default_bind_has_an_accelerator() {
        for action in Action::ALL {
            if let Some(bind) = default_bind(action) {
                assert!(accelerator(&bind.to_shortcut()).is_some(), "{action:?}");
            }
        }
    }

    #[test]
    fn only_ctrl_super_d_is_taken_from_show_desktop() {
        assert_eq!(
            without_ctrl_super_d("['<Primary><Super>d', '<Primary><Alt>d', '<Super>d']").as_deref(),
            Some("['<Primary><Alt>d', '<Super>d']")
        );
        assert_eq!(
            without_ctrl_super_d("['<Super><Control>D']").as_deref(),
            Some("@as []")
        );
        assert_eq!(without_ctrl_super_d("['<Super>d']"), None);
        assert_eq!(without_ctrl_super_d("@as []"), None);
    }

    #[test]
    fn enabling_appends_once() {
        assert_eq!(
            with_extension_enabled("@as []", "a@b").as_deref(),
            Some("['a@b']")
        );
        assert_eq!(
            with_extension_enabled("['x@y']", "a@b").as_deref(),
            Some("['x@y', 'a@b']")
        );
        assert_eq!(with_extension_enabled("['x@y', 'a@b']", "a@b"), None);
    }
}
