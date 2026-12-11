# JC Grid Manager

![JC Grid Manager Shortcuts settings](docs/images/preview.png)

A personal, native **menu-bar / system-tray** window manager for **macOS, Windows, and Ubuntu**
that snaps, resizes, and repositions windows with global keyboard shortcuts.

It brings [Rectangle](https://rectangleapp.com/)'s _stateless directional snapping_ — press **Left**
for the left half, press again to cycle to two-thirds, then one-third — to Windows, with the same
keys and the same muscle memory on both machines. This is deliberately a **Rectangle-parity tool**,
not a drag-into-zones tool like PowerToys FancyZones.

> "Grid" here means **directional** snapping (halves, thirds, quarters, corners), **not** draggable
> zones. See [`docs/idea.md`](docs/idea.md) for the full design document and the reasoning behind
> each decision.

## Highlights

- One codebase, one feature set — behaves identically on macOS, Windows, and Ubuntu (GNOME).
- Full Rectangle menu: halves, thirds, quarters, fourths, sixths, sizing (maximize / grow / shrink /
  center / restore), move-to-edge, and multi-display moves.
- **Cycling shortcuts** — repeating a directional key cycles its sizes (½ → ⅔ → ⅓).
- Lives in the menu bar / tray with **no dock or taskbar icon**; optional launch at login.
- Every shortcut is **rebindable**, with conflict/OS-reserved validation.
- Lightweight: fast startup, low idle memory/CPU — no bundled Chromium (Tauri, not Electron).

## Default shortcuts

Global shortcuts mirror each other across platforms, with two Windows differences: the base
modifier is **Ctrl + Alt + Shift** rather than macOS's **Control + Option** (Shift dodges Windows'
AltGr and Intel screen-rotation hotkeys), and the arrow-reusing binds — Displays and Maximize
Height — ship **unbound** on Windows to avoid five-key combos (run them from the tray, or bind your
own). `⌘` (Command) maps to the **Windows key** (**Super** on Linux).

**Ubuntu** uses **Ctrl + Alt + Super** as the base, because GNOME already takes Ctrl+Alt+arrows for
workspaces. Substitute it for `Ctrl+Alt+Shift` in the Windows column; the same actions ship unbound.

| Action | macOS | Windows |
| --- | --- | --- |
| Left / Right / Top / Bottom Half | `⌃⌥` + arrow | `Ctrl+Alt+Shift` + arrow |
| Corners (quarters) | `⌃⌥` U / I / J / K | `Ctrl+Alt+Shift` U / I / J / K |
| Thirds | `⌃⌥` D / F / G (+ E / T) | `Ctrl+Alt+Shift` D / F / G (+ E / T) |
| Maximize | `⌃⌥↩` | `Ctrl+Alt+Shift+Enter` |
| Center / Restore | `⌃⌥C` / `⌃⌥⌫` | `Ctrl+Alt+Shift+C` / `Ctrl+Alt+Shift+Backspace` |
| Next / Previous Display | `⌃⌥⌘←/→` | _unbound — bind your own_ |

The full table (including fourths, sixths, move-to-edge, and sizing tunables) lives in
[`docs/idea.md` §4](docs/idea.md). Rebind anything from the **Shortcuts** tab in Settings.

## Tech stack

| Layer | Technology |
| --- | --- |
| Framework | [Tauri v2](https://tauri.app/) |
| UI | React + TypeScript (Vite) |
| Core logic | Rust — a shared, pure, unit-testable core (geometry + snap state machine) over a thin per-OS I/O shim |
| macOS window control | Accessibility API (`AXUIElement`) via `accessibility-sys` / `cocoa` / `core-graphics` |
| Windows window control | Win32 via `windows-rs` (per-monitor-DPI-v2 aware) |
| Linux window control | A bundled GNOME Shell extension, called over D-Bus via `zbus` |
| Global shortcuts | `tauri-plugin-global-shortcut` (macOS / Windows), the GNOME extension (Linux) |
| Packaging | Tauri bundler → `.dmg` (macOS), `.msi` / WiX (Windows), `.deb` (Ubuntu) — **unsigned in v1** |

## Project structure

```text
src/                       # React + TypeScript frontend (settings, shortcut editor, first-run)
  components/              # SettingsWindow, ShortcutEditor, GeneralSection, FirstRun
  lib/                     # typed invoke() wrappers + formatting helpers
src-tauri/
  src/
    core/                  # shared, platform-agnostic logic (geometry, state machine, actions)
    platform/              # thin per-OS I/O shim (macos.rs / windows.rs / linux.rs, cfg-gated)
    hotkeys.rs             # global-shortcut registration per OS
    shortcuts.rs           # registration + modifier resolution + conflict checks
    config.rs              # local per-machine config
    tray.rs                # tray / menu-bar icon + menu
  gnome-extension/         # GNOME Shell extension (the in-compositor half of the Linux shim)
  tauri.conf.json          # bundle + window config
docs/                      # idea.md (design), install.md, dev-signing.md, issues/
```

## Prerequisites

- **[Node.js](https://nodejs.org/)** 18+ and **[pnpm](https://pnpm.io/)** (`corepack enable` gives
  you pnpm) — the repo uses `pnpm` and ships a `pnpm-lock.yaml`.
- **[Rust](https://www.rust-lang.org/tools/install)** (stable) via `rustup`.
- **Tauri v2 system dependencies** for your OS — see
  [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/):
  - **macOS:** Xcode Command Line Tools (`xcode-select --install`).
  - **Windows:** Microsoft C++ Build Tools + the WebView2 runtime (preinstalled on Windows 11).
  - **Ubuntu** (24.04 or newer, GNOME):

    ```sh
    sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev \
      libayatana-appindicator3-dev librsvg2-dev
    ```

Install JavaScript dependencies once:

```sh
pnpm install
```

## Run the dev app

Launches Vite for the UI and the Rust core together, with hot-reload on the frontend:

```sh
pnpm tauri dev
```

The window opens for development; in normal use the app is tray-only (see below). On **macOS** you'll
be prompted for **Accessibility permission** on first run — grant it under **System Settings →
Privacy & Security → Accessibility** so the app can move other apps' windows.

> **macOS dev signing (recommended).** Because the app is unsigned, macOS otherwise forgets the
> Accessibility grant on every rebuild. Sign local builds with a stable **self-signed** identity so
> the grant survives. One-time setup and the caveats are in
> [`docs/dev-signing.md`](docs/dev-signing.md); it reads `APPLE_SIGNING_IDENTITY` from a local `.env`
> (copy [`.env.example`](.env.example)).

On **Ubuntu** the first run asks to install the companion GNOME extension; **log out and back in**
once afterwards so GNOME loads it. The same applies after editing anything in
`src-tauri/gnome-extension/` (restart the app, then log out and in).

### Frontend only

To iterate on the UI in a browser without the Rust core, run Vite directly:

```sh
pnpm dev            # http://localhost:1420
```

## Build the app

Produces optimized installers via the Tauri bundler. The `targets` array in
[`tauri.conf.json`](src-tauri/tauri.conf.json) is `["app", "dmg", "msi", "deb"]`; Tauri applies it
on every platform but skips targets that don't fit the host, so you get a **`.dmg` on macOS**, an
**`.msi` on Windows**, and a **`.deb` on Ubuntu** from the same config:

```sh
pnpm tauri build
```

Artifacts land under `src-tauri/target/release/bundle/`:

- **macOS:** `dmg/JC Grid Manager_<version>_<arch>.dmg` (and the `.app` under `macos/`).
- **Windows:** `msi/JC Grid Manager_<version>_<arch>_<lang>.msi`.
- **Ubuntu:** `deb/JC Grid Manager_<version>_<arch>.deb`.

Build for a single platform by running the command on that OS (there is no cross-compilation here).
The Windows `.msi` uses the [WiX Toolset](https://wixtoolset.org/), which the Tauri CLI downloads
automatically on first build. On macOS, set `APPLE_SIGNING_IDENTITY` (see above) to sign the build
with your dev certificate.

> v1 ships **unsigned** — no paid Apple Developer ID / notarization and no Windows Authenticode. Both
> OSes show a one-time "unknown developer" warning on first launch; there is no auto-updater.

## Troubleshooting

### Windows: `linking with link.exe failed`

If `pnpm tauri dev` (or `pnpm tauri build`) fails while linking the Rust core, with errors like:

```text
error: linking with `link.exe` failed: exit code: 1
  = note: link: extra operand '...rcgu.o'
          Try 'link --help' for more information.
```

Rust is invoking the **wrong `link.exe`**. The `msvc` toolchain links with Microsoft's `link.exe`,
but a `link.exe` from **Git for Windows** (`C:\Program Files\Git\usr\bin\link.exe` — actually the GNU
coreutils hard-link tool) is on `PATH` ahead of it. The tell-tale `link: extra operand … Try 'link
--help'` message comes from that tool, not the MSVC linker.

This happens when the shell has no MSVC environment loaded and Rust can't auto-locate the linker —
often because the Visual Studio Build Tools install metadata is broken, so `vswhere` reports no
installation. Fix it either way:

**Quick (per session)** — run from the **x64 Native Tools Command Prompt for VS 2022**, or load the
MSVC environment into your current shell first:

```powershell
cmd /k '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && pnpm tauri dev'
```

**Permanent (recommended)** — open the **Visual Studio Installer → Build Tools 2022 → Repair**,
keeping the **Desktop development with C++** workload checked. This regenerates the install metadata
so Rust auto-detects `link.exe` in any terminal. Verify with:

```powershell
& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -property installationPath
```

It should print the install path instead of nothing.

## Releasing (manual)

There's no CI — releases are cut by hand. The automated GitHub Actions build was removed because
signing needs a paid developer account this project doesn't use yet, so a release is just a local
build you publish yourself:

1. **Bump the version** in lockstep across [`package.json`](package.json),
   [`src-tauri/tauri.conf.json`](src-tauri/tauri.conf.json), and
   [`src-tauri/Cargo.toml`](src-tauri/Cargo.toml), and summarize the changes in
   [`CHANGELOG.md`](CHANGELOG.md). (`src-tauri/Cargo.lock` isn't touched by the bump; `cargo` refreshes
   its version field on the next build.)
2. **Build the installers** on each OS with `pnpm tauri build` (see [Build the app](#build-the-app)):
   a `.dmg` on macOS, an `.msi` on Windows, and a `.deb` on Ubuntu.
3. **Publish** by creating a GitHub Release + `vX.Y.Z` tag and attaching those artifacts yourself.

## Install & first run

End-user install steps (getting past Gatekeeper / SmartScreen, granting Accessibility, the
unsigned-app re-grant caveat, and Windows shortcut conflicts) are in
[`docs/install.md`](docs/install.md).

## Documentation

- [`docs/idea.md`](docs/idea.md) — full design document (goals, features, architecture, state machine).
- [`docs/install.md`](docs/install.md) — install & first-run guide for end users.
- [`docs/dev-signing.md`](docs/dev-signing.md) — stable self-signed dev certificate for macOS.
- [`docs/issues/`](docs/issues/) — fine-grained implementation issues.

## Recommended IDE setup

[VS Code](https://code.visualstudio.com/), the
[Tauri extension](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode), and
[rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer).
