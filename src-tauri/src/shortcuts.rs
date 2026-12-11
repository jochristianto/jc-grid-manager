//! Global-shortcut bindings: the default key scheme and its resolution to plugin shortcuts.
//!
//! [`Bind`] is a platform-neutral description of a chord — the base modifier (Control+Option
//! on macOS / Ctrl+Alt on Windows), optional extra modifiers, and a key. [`default_bind`]
//! holds the idea.md §4 default scheme; [`default_registry`] resolves it to concrete
//! [`Shortcut`]s paired with their [`Action`]. Config persistence, rebinding, and conflict
//! validation arrive in issue 020; [`Bind`] is kept small and serialization-friendly for it.

use serde::{Deserialize, Serialize};
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

use crate::core::actions::Action;

/// A platform-neutral key binding. `base_modifier` is the app's base chord (Control+Option /
/// Ctrl+Alt); `extra` adds Shift and/or Super (⌘ on macOS, ⊞ Win on Windows), or Control / Alt
/// on their own for chords that don't use the base; `code` is the key.
///
/// Serialized (config file + IPC, issue 020) as a stable, hand-editable shape rather than the
/// plugin's internal enums: `{ "base_modifier": true, "shift": false, "super": false,
/// "code": "ArrowLeft" }` (plus optional `"ctrl"` / `"alt"`). `code` uses the W3C UI Events key-code names (`Code`'s `Display` /
/// `FromStr`), so the JSON survives plugin upgrades and a person can edit it (idea.md §9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "BindRepr", try_from = "BindRepr")]
pub struct Bind {
    pub base_modifier: bool,
    pub extra: Modifiers,
    pub code: Code,
}

/// The serialized shape of a [`Bind`] (see its docs). `extra` is split into explicit flags so
/// the JSON is self-describing and forward-compatible.
#[derive(Serialize, Deserialize)]
struct BindRepr {
    base_modifier: bool,
    #[serde(default)]
    ctrl: bool,
    #[serde(default)]
    alt: bool,
    #[serde(default)]
    shift: bool,
    #[serde(default, rename = "super")]
    super_key: bool,
    code: String,
}

impl From<Bind> for BindRepr {
    fn from(bind: Bind) -> Self {
        BindRepr {
            base_modifier: bind.base_modifier,
            ctrl: bind.extra.contains(Modifiers::CONTROL),
            alt: bind.extra.contains(Modifiers::ALT),
            shift: bind.extra.contains(Modifiers::SHIFT),
            super_key: bind.extra.contains(Modifiers::SUPER),
            code: bind.code.to_string(),
        }
    }
}

impl TryFrom<BindRepr> for Bind {
    type Error = String;

    fn try_from(repr: BindRepr) -> Result<Self, Self::Error> {
        let code = repr
            .code
            .parse::<Code>()
            .map_err(|_| format!("unrecognized key code {:?}", repr.code))?;
        let mut extra = Modifiers::empty();
        if repr.ctrl {
            extra |= Modifiers::CONTROL;
        }
        if repr.alt {
            extra |= Modifiers::ALT;
        }
        if repr.shift {
            extra |= Modifiers::SHIFT;
        }
        if repr.super_key {
            extra |= Modifiers::SUPER;
        }
        Ok(Bind {
            base_modifier: repr.base_modifier,
            extra,
            code,
        })
    }
}

impl Bind {
    /// The base modifier + `code`.
    fn base(code: Code) -> Bind {
        Bind {
            base_modifier: true,
            extra: Modifiers::empty(),
            code,
        }
    }

    /// The base modifier + `extra` modifiers + `code`.
    fn base_with(extra: Modifiers, code: Code) -> Bind {
        Bind {
            base_modifier: true,
            extra,
            code,
        }
    }

    /// Resolve to a concrete plugin [`Shortcut`] for the current OS. The base modifier is
    /// Control+Alt on every platform (Option ≡ Alt); ⌘/Win is `Super` (`extra`). The plugin
    /// normalizes `Meta → Super` and maps `Super` to Command on macOS.
    pub fn to_shortcut(self) -> Shortcut {
        let mut mods = self.extra;
        if self.base_modifier {
            mods |= Modifiers::CONTROL | Modifiers::ALT;
        }
        Shortcut::new(Some(mods), self.code)
    }

    /// A compact macOS-style symbol string for this chord (e.g. `⌃⌥←`), shown as the tray menu's
    /// discoverability hint (issue 024). Modifier order follows the macOS convention ⌃⌥⇧⌘.
    pub fn hint(self) -> String {
        let mut s = String::new();
        if self.base_modifier || self.extra.contains(Modifiers::CONTROL) {
            s.push('⌃');
        }
        if self.base_modifier || self.extra.contains(Modifiers::ALT) {
            s.push('⌥');
        }
        if self.extra.contains(Modifiers::SHIFT) {
            s.push('⇧');
        }
        if self.extra.contains(Modifiers::SUPER) {
            s.push('⌘');
        }
        s.push_str(&key_symbol(self.code));
        s
    }
}

/// The macOS glyph (arrows / return / delete) or bare letter-digit for a key `code`, for the
/// tray menu hint. Unknown codes fall back to their W3C name minus the `Key`/`Digit` prefix.
fn key_symbol(code: Code) -> String {
    match code {
        Code::ArrowLeft => "←".to_string(),
        Code::ArrowRight => "→".to_string(),
        Code::ArrowUp => "↑".to_string(),
        Code::ArrowDown => "↓".to_string(),
        Code::Enter => "↩".to_string(),
        Code::Backspace => "⌫".to_string(),
        Code::Minus => "−".to_string(),
        Code::Equal => "=".to_string(),
        Code::Space => "␣".to_string(),
        other => {
            let name = other.to_string();
            name.strip_prefix("Key")
                .or_else(|| name.strip_prefix("Digit"))
                .map(str::to_string)
                .unwrap_or(name)
        }
    }
}

/// The idea.md §4 default binding for `action`, or `None` for menu-only actions.
///
/// The scheme is shared cross-platform for muscle-memory parity (§2), with a Windows twist:
/// **every Windows default gains Shift**, so the base chord is Ctrl+Alt+Shift rather than the
/// macOS Control+Option. Bare Ctrl+Alt is AltGr on non-US layouts and is heavily squatted on
/// Windows — Intel graphics rotate the screen on Ctrl+Alt+Arrow, and third-party tools grab
/// Ctrl+Alt+<letter> (e.g. a "new desktop" bind on Ctrl+Alt+D) — so Shift keeps the defaults clear
/// of those (issue 027).
///
/// Linux uses **Ctrl+Super** instead of the base chord: GNOME already binds Ctrl+Alt+Arrow to
/// workspaces and Ctrl+Alt+D / T to desktop / terminal, and it refuses to grab a chord that is
/// taken. Ctrl+Super is free for every default key except D, which GNOME has as one of its "show
/// desktop" shortcuts; the platform shim takes that one over (Super+D keeps working).
///
/// Three actions reuse the arrow keys and were kept distinct from the Halves by an extra modifier
/// (Next/Previous Display via Super, Maximize Height via Shift). Once Shift is folded into the
/// base chord, keeping them distinct would need the Windows key on top — a five-key combo — so on
/// Windows and Linux they ship **unbound**: reachable from the tray menu and rebindable (issue 020), just
/// without a default shortcut.
///
/// [`Bind`]/[`Bind::to_shortcut`] are untouched — `base_modifier` is still Ctrl+Alt on every
/// platform and the Windows Shift rides along as an ordinary `extra` — so display, recording, and
/// conflict validation need no platform branches; only the *default data* differs here.
pub fn default_bind(action: Action) -> Option<Bind> {
    let bind = canonical_bind(action)?;
    #[cfg(target_os = "windows")]
    {
        windows_default(action, bind)
    }
    #[cfg(target_os = "linux")]
    {
        linux_default(action, bind)
    }
    #[cfg(target_os = "macos")]
    {
        Some(bind)
    }
}

/// The canonical (macOS) default scheme (§4). Windows and Linux add a modifier — see
/// [`default_bind`].
fn canonical_bind(action: Action) -> Option<Bind> {
    use Action::*;
    match action {
        // Halves — cycle ½→⅔→⅓ (state machine, issue 005)
        LeftHalf => Some(Bind::base(Code::ArrowLeft)),
        RightHalf => Some(Bind::base(Code::ArrowRight)),
        TopHalf => Some(Bind::base(Code::ArrowUp)),
        BottomHalf => Some(Bind::base(Code::ArrowDown)),
        // Corners
        TopLeft => Some(Bind::base(Code::KeyU)),
        TopRight => Some(Bind::base(Code::KeyI)),
        BottomLeft => Some(Bind::base(Code::KeyJ)),
        BottomRight => Some(Bind::base(Code::KeyK)),
        // Thirds
        FirstThird => Some(Bind::base(Code::KeyD)),
        CenterThird => Some(Bind::base(Code::KeyF)),
        LastThird => Some(Bind::base(Code::KeyG)),
        FirstTwoThirds => Some(Bind::base(Code::KeyE)),
        LastTwoThirds => Some(Bind::base(Code::KeyT)),
        // Sizing
        Maximize => Some(Bind::base(Code::Enter)),
        MaximizeHeight => Some(Bind::base_with(Modifiers::SHIFT, Code::ArrowUp)),
        Smaller => Some(Bind::base(Code::Minus)),
        Larger => Some(Bind::base(Code::Equal)),
        Center => Some(Bind::base(Code::KeyC)),
        Restore => Some(Bind::base(Code::Backspace)),
        // Displays — base + ⌘/Win
        NextDisplay => Some(Bind::base_with(Modifiers::SUPER, Code::ArrowRight)),
        PreviousDisplay => Some(Bind::base_with(Modifiers::SUPER, Code::ArrowLeft)),
        // Menu-only (no default shortcut); the user can bind these later (issue 020).
        CenterTwoThirds | CenterHalf | AlmostMaximize | MoveLeft | MoveRight | MoveUp | MoveDown | FirstFourth
        | SecondFourth | ThirdFourth | LastFourth | SixthTopLeft | SixthTopCenter
        | SixthTopRight | SixthBottomLeft | SixthBottomCenter | SixthBottomRight => None,
    }
}

/// Actions whose macOS bind reuses an arrow key with an extra modifier. They ship unbound on
/// Windows and Linux.
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn reuses_arrows(action: Action) -> bool {
    use Action::*;
    matches!(action, NextDisplay | PreviousDisplay | MaximizeHeight)
}

/// The Windows adjustment to a canonical bind (see [`default_bind`]): fold Shift into the base
/// chord so no default is a bare Ctrl+Alt combo.
#[cfg(target_os = "windows")]
fn windows_default(action: Action, bind: Bind) -> Option<Bind> {
    if reuses_arrows(action) {
        return None;
    }
    let mut extra = bind.extra;
    if bind.base_modifier {
        extra |= Modifiers::SHIFT;
    }
    Some(Bind { extra, ..bind })
}

/// The Linux adjustment to a canonical bind (see [`default_bind`]): Ctrl+Super in place of the
/// base chord.
#[cfg(target_os = "linux")]
fn linux_default(action: Action, bind: Bind) -> Option<Bind> {
    if reuses_arrows(action) {
        return None;
    }
    Some(Bind {
        base_modifier: false,
        extra: Modifiers::CONTROL | Modifiers::SUPER,
        code: bind.code,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The default scheme resolved to concrete shortcuts, each paired with its action (menu-only
    /// actions omitted). At runtime the effective registry ([`crate::config::Config::registry`])
    /// drives registration; this stays as the pinned, collision-free default scheme.
    fn default_registry() -> Vec<(Shortcut, Action)> {
        Action::ALL
            .into_iter()
            .filter_map(|action| default_bind(action).map(|bind| (bind.to_shortcut(), action)))
            .collect()
    }

    fn shortcut_of(action: Action) -> Shortcut {
        default_bind(action)
            .expect("action should have a default bind")
            .to_shortcut()
    }

    /// The default chord's modifiers for the target OS: Ctrl+Alt on macOS, plus Shift on Windows
    /// (§4 / issue 027), and Ctrl+Super on Linux. The value tests below derive their expectations from
    /// this so they hold on every platform.
    fn base_mods() -> Modifiers {
        #[cfg(target_os = "windows")]
        {
            Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT
        }
        #[cfg(target_os = "linux")]
        {
            Modifiers::CONTROL | Modifiers::SUPER
        }
        #[cfg(target_os = "macos")]
        {
            Modifiers::CONTROL | Modifiers::ALT
        }
    }

    #[test]
    fn base_modifier_matches_platform() {
        // ⌃⌥← on macOS; ⌃⌥⇧← on Windows; Ctrl+Super+← on Linux.
        assert_eq!(
            shortcut_of(Action::LeftHalf),
            Shortcut::new(Some(base_mods()), Code::ArrowLeft)
        );
    }

    #[test]
    fn maximize_is_base_enter() {
        // ⌃⌥↩ on macOS; ⌃⌥⇧↩ on Windows.
        assert_eq!(
            shortcut_of(Action::Maximize),
            Shortcut::new(Some(base_mods()), Code::Enter)
        );
    }

    #[test]
    fn maximize_height_default() {
        // macOS: Shift sets it apart from Top Half (⌃⌥⇧↑). Windows / Linux ship it unbound.
        #[cfg(target_os = "macos")]
        {
            let mh = shortcut_of(Action::MaximizeHeight);
            assert_ne!(mh, shortcut_of(Action::TopHalf));
            assert_eq!(
                mh,
                Shortcut::new(Some(base_mods() | Modifiers::SHIFT), Code::ArrowUp)
            );
        }
        #[cfg(not(target_os = "macos"))]
        assert_eq!(default_bind(Action::MaximizeHeight), None);
    }

    #[test]
    fn display_move_default() {
        // macOS: base + Super (⌃⌥⌘→). Windows / Linux: both ship unbound.
        #[cfg(target_os = "macos")]
        assert_eq!(
            shortcut_of(Action::NextDisplay),
            Shortcut::new(Some(base_mods() | Modifiers::SUPER), Code::ArrowRight)
        );
        #[cfg(not(target_os = "macos"))]
        {
            assert_eq!(default_bind(Action::NextDisplay), None);
            assert_eq!(default_bind(Action::PreviousDisplay), None);
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_defaults_use_ctrl_alt_shift() {
        use Action::*;
        // Every bound Windows default is a Ctrl+Alt+Shift chord — no bare Ctrl+Alt survives.
        for action in Action::ALL {
            if let Some(bind) = default_bind(action) {
                assert!(
                    bind.base_modifier && bind.extra.contains(Modifiers::SHIFT),
                    "{action:?} should carry Ctrl+Alt+Shift on Windows"
                );
            }
        }
        // The arrow-reuse binds ship unbound rather than as five-key combos.
        assert_eq!(default_bind(NextDisplay), None);
        assert_eq!(default_bind(PreviousDisplay), None);
        assert_eq!(default_bind(MaximizeHeight), None);
    }

    #[test]
    fn hint_renders_macos_symbols_in_order() {
        // hint() always renders the macOS glyphs regardless of OS, so construct the chords
        // directly — decoupled from the (platform-varying) default scheme.
        assert_eq!(Bind::base(Code::ArrowLeft).hint(), "⌃⌥←");
        assert_eq!(Bind::base(Code::Enter).hint(), "⌃⌥↩");
        assert_eq!(
            Bind::base_with(Modifiers::SHIFT, Code::ArrowUp).hint(),
            "⌃⌥⇧↑"
        );
        assert_eq!(
            Bind::base_with(Modifiers::SUPER, Code::ArrowRight).hint(),
            "⌃⌥⌘→"
        );
        assert_eq!(Bind::base(Code::KeyU).hint(), "⌃⌥U");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_defaults_are_three_key_ctrl_super_chords() {
        for action in Action::ALL {
            if let Some(bind) = default_bind(action) {
                assert_eq!(
                    bind.to_shortcut().mods,
                    Modifiers::CONTROL | Modifiers::SUPER,
                    "{action:?}"
                );
            }
        }
        assert_eq!(shortcut_of(Action::FirstThird).key, Code::KeyD);
    }

    #[test]
    fn ctrl_and_alt_round_trip_without_the_base() {
        let json = r#"{"base_modifier":false,"ctrl":true,"super":true,"code":"KeyS"}"#;
        let bind: Bind = serde_json::from_str(json).unwrap();
        assert_eq!(
            bind.to_shortcut(),
            Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SUPER), Code::KeyS)
        );
        assert_eq!(bind.hint(), "⌃⌘S");
        let back: Bind = serde_json::from_str(&serde_json::to_string(&bind).unwrap()).unwrap();
        assert_eq!(bind, back);
    }

    #[test]
    fn menu_only_actions_have_no_default() {
        assert_eq!(default_bind(Action::CenterHalf), None);
        assert_eq!(default_bind(Action::AlmostMaximize), None);
        assert_eq!(default_bind(Action::FirstFourth), None);
        assert_eq!(default_bind(Action::SixthTopLeft), None);
    }

    #[test]
    fn bind_serializes_to_stable_hand_editable_json() {
        let bind = Bind::base_with(Modifiers::SUPER, Code::ArrowRight); // base + Super + ArrowRight
        let json = serde_json::to_value(bind).unwrap();
        assert_eq!(json["base_modifier"], true);
        assert_eq!(json["super"], true);
        assert_eq!(json["shift"], false);
        assert_eq!(json["code"], "ArrowRight");
    }

    #[test]
    fn bind_round_trips_through_json() {
        for action in Action::ALL {
            if let Some(bind) = default_bind(action) {
                let json = serde_json::to_string(&bind).unwrap();
                let back: Bind = serde_json::from_str(&json).unwrap();
                assert_eq!(bind, back, "round-trip mismatch for {action:?}");
            }
        }
    }

    #[test]
    fn bind_deserialize_rejects_unknown_code() {
        let err = serde_json::from_str::<Bind>(r#"{"base_modifier":true,"code":"NopeKey"}"#);
        assert!(err.is_err(), "unknown code should fail to parse");
    }

    #[test]
    fn registry_covers_bound_actions_with_no_chord_collisions() {
        let registry = default_registry();
        let bound = Action::ALL
            .into_iter()
            .filter(|a| default_bind(*a).is_some())
            .count();
        assert_eq!(registry.len(), bound);
        // Two actions resolving to the same chord would make dispatch ambiguous.
        for i in 0..registry.len() {
            for j in (i + 1)..registry.len() {
                assert_ne!(
                    registry[i].0, registry[j].0,
                    "chord collision: {:?} vs {:?}",
                    registry[i].1, registry[j].1
                );
            }
        }
    }
}
