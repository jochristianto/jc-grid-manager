# JC Grid Manager

![JC Grid Manager Shortcuts settings](docs/images/preview.png)

A personal, native **menu-bar / system-tray** window manager for **macOS, Windows, and Ubuntu**
that snaps, resizes, and repositions windows with global keyboard shortcuts, or by dragging them to a
screen edge.

It brings [Rectangle](https://rectangleapp.com/)'s _stateless directional snapping_ — press **Left**
for the left half, press again to cycle to two-thirds, then one-third — to Windows and Ubuntu, with
the same keys and the same muscle memory on every machine. This is deliberately a **Rectangle-parity
tool**, not a custom-zones tool like PowerToys FancyZones.

> "Grid" here means **directional** snapping (halves, thirds, quarters, corners), **not** user-drawn
> zones. See [`docs/idea.md`](docs/idea.md) for the full design document and the reasoning behind
> each decision.

## Highlights

- One codebase, one feature set — behaves identically on macOS, Windows, and Ubuntu (GNOME).
- Full Rectangle menu: halves, thirds, quarters, fourths, sixths, sizing (maximize / grow / shrink /
  center / restore), move-to-edge, and multi-display moves.
- **Cycling shortcuts** — repeating a half cycles its sizes (½ → ⅔ → ⅓); repeating First or Last
  Third walks across the three thirds.
- Thirds follow the screen: columns on a landscape display, rows on a portrait one.
- **Drag to snap** on Ubuntu, as on Windows: drag to the top for a row of layouts to drop onto
  (vertical monitors get their own, up to three rows by two columns), or to an edge or corner for a
  half or quarter, with a preview. Dragging a snapped window away restores its size. (Windows and
  macOS 15+ have their own drag snapping built in.)
- All shortcuts can be switched off at once, from Settings or the menu; your combos are kept.
- A Rectangle-style menu with a little layout preview next to every action.
- Lives in the menu bar / tray / top bar; optional launch at login.
- Every shortcut is **rebindable**, with conflict/OS-reserved validation.
- Lightweight: fast startup, low idle memory/CPU — no bundled Chromium (Tauri, not Electron).

## Quick start on Ubuntu

Builds the app from source and installs it. Needs **Ubuntu 24.04 or newer** with the default GNOME
desktop (developed and tested on 26.04).

1. Install the system packages and Rust:

   ```sh
   sudo apt update
   sudo apt install git curl wget file build-essential rustup libwebkit2gtk-4.1-dev libxdo-dev \
     libssl-dev libayatana-appindicator3-dev librsvg2-dev
   rustup default stable
   ```

2. Get the code, then install Node.js and pnpm. The project's Node version is in
   [`.nvmrc`](.nvmrc), so with [nvm](https://github.com/nvm-sh/nvm), `nvm install` picks it up:

   ```sh
   git clone https://github.com/jochristianto/jc-grid-manager.git
   cd jc-grid-manager
   nvm install
   npm install -g pnpm
   ```

   Without nvm, install [Node.js](https://nodejs.org/en/download) **20.19 or newer** yourself and
   skip `nvm install`. If Node came from `apt`, `npm install -g pnpm` needs `sudo`.

3. Build the package and install it:

   ```sh
   pnpm install
   pnpm tauri build --bundles deb
   sudo apt install ./src-tauri/target/release/bundle/deb/*.deb
   ```

4. Open **JC Grid Manager** from the app grid and click **Install GNOME Extension**.
5. **Log out and back in.** GNOME only loads new extensions at login.
6. Open the app again, focus any window, and press **Ctrl + Super + ←**, or drag the window to the
   left edge of the screen.

To have it start by itself, turn on **Settings → General → Launch at login**. Updating, removing,
and fixing problems are covered in [`docs/install.md`](docs/install.md#ubuntu).

To work on the code instead of installing it, do steps 1–2, run `pnpm install`, and then see
[Run the dev app](#run-the-dev-app).

## Default shortcuts

The keys are the same everywhere; the modifier differs:

- **macOS:** `⌃⌥` (Control + Option).
- **Windows:** `Ctrl+Alt+Shift`. Shift dodges Windows' AltGr and Intel screen-rotation hotkeys.
- **Ubuntu:** `Ctrl+Super`, because GNOME already uses Ctrl+Alt+arrows for workspaces. GNOME
  normally uses `Ctrl+Super+D` to show the desktop, so the app takes that one over for First Third
  (`Super+D` still shows the desktop).

| Action | macOS | Windows | Ubuntu |
| --- | --- | --- | --- |
| Left / Right / Top / Bottom Half | `⌃⌥` + arrow | `Ctrl+Alt+Shift` + arrow | `Ctrl+Super` + arrow |
| Corners (quarters) | `⌃⌥` U / I / J / K | `Ctrl+Alt+Shift` U / I / J / K | `Ctrl+Super` U / I / J / K |
| First / Center / Last Third | `⌃⌥` D / F / G | `Ctrl+Alt+Shift` D / F / G | `Ctrl+Super` D / F / G |
| First / Last Two Thirds | `⌃⌥` E / T | `Ctrl+Alt+Shift` E / T | `Ctrl+Super` E / T |
| Maximize | `⌃⌥↩` | `Ctrl+Alt+Shift+Enter` | `Ctrl+Super+Enter` |
| Larger / Smaller | `⌃⌥=` / `⌃⌥-` | `Ctrl+Alt+Shift` = / - | `Ctrl+Super` = / - |
| Center / Restore | `⌃⌥C` / `⌃⌥⌫` | `Ctrl+Alt+Shift` C / Backspace | `Ctrl+Super` C / Backspace |
| Maximize Height | `⌃⌥⇧↑` | _unbound_ | _unbound_ |
| Next / Previous Display | `⌃⌥⌘←/→` | _unbound_ | _unbound_ |

Unbound actions can be run from the menu or given a shortcut of your own. The full list (including
fourths, sixths, move-to-edge, and sizing tunables) is in [`docs/idea.md` §4](docs/idea.md). Rebind
anything from the **Shortcuts** tab in Settings.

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
  components/              # SettingsWindow, ShortcutEditor, GeneralSection, FirstRun, LinuxSetup
  lib/                     # typed invoke() wrappers + formatting helpers
src-tauri/
  src/
    core/                  # shared, platform-agnostic logic (geometry, state machine, actions)
    platform/              # thin per-OS I/O shim (macos.rs / windows.rs / linux.rs, cfg-gated)
    hotkeys.rs             # global-shortcut registration per OS
    shortcuts.rs           # registration + modifier resolution + conflict checks
    config.rs              # local per-machine config
    drag_snap.rs           # what each drag-to-snap zone does (Linux)
    tray.rs, tray/         # menu layout; native.rs (macOS / Windows), gnome.rs (Ubuntu)
  gnome-extension/         # GNOME Shell extension (the in-compositor half of the Linux shim)
  tauri.conf.json          # bundle + window config
docs/                      # idea.md (design), install.md, dev-signing.md, issues/
```

## Prerequisites

- **[Node.js](https://nodejs.org/)** — the version in [`.nvmrc`](.nvmrc) (run `nvm install` if you
  use [nvm](https://github.com/nvm-sh/nvm)); 20.19+ or 22.12+ also work.
- **[pnpm](https://pnpm.io/)** (`npm install -g pnpm`) — the repo uses `pnpm` and ships a
  `pnpm-lock.yaml`.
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

The settings window opens on start; in normal use the app sits in the menu bar / tray. On **macOS**
you'll be prompted for **Accessibility permission** on first run — grant it under **System Settings →
Privacy & Security → Accessibility** so the app can move other apps' windows.

> **macOS dev signing (recommended).** Because the app is unsigned, macOS otherwise forgets the
> Accessibility grant on every rebuild. Sign local builds with a stable **self-signed** identity so
> the grant survives. One-time setup and the caveats are in
> [`docs/dev-signing.md`](docs/dev-signing.md); it reads `APPLE_SIGNING_IDENTITY` from a local `.env`
> (copy [`.env.example`](.env.example)).

On **Ubuntu**:

- Quit an installed copy first (top-bar menu → **Quit**); two copies would compete for the same
  shortcuts.
- The first run asks to install the companion GNOME extension. **Log out and back in** once
  afterwards so GNOME loads it.
- After editing anything in `src-tauri/gnome-extension/`, restart the app (it rewrites the installed
  extension), then log out and in.

Run the tests with:

```sh
cd src-tauri && cargo test
node --test src-tauri/gnome-extension/zones.test.js   # from the repo root
```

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

> v1 ships **unsigned** — no paid Apple Developer ID / notarization and no Windows Authenticode.
> macOS and Windows show a one-time "unknown developer" warning on first launch. There is no
> auto-updater.

## Troubleshooting

### Ubuntu

Shortcuts not working, the menu missing, or an old icon in the top bar: see
[Ubuntu troubleshooting](docs/install.md#troubleshooting).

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

## Automatic builds

Every merge into `main` builds the `.deb`, `.msi` and `.dmg` on GitHub
([`build.yml`](.github/workflows/build.yml)). Download them from the run's **Artifacts** section
under the repository's **Actions** tab (you need to be signed in to GitHub; they are kept for 90
days). Pull requests are built the same way. The installers are unsigned, and carry the version
number in the repository, so merges between two version bumps share a file name.

## Releasing (manual)

Releases are still cut by hand, because signing needs a paid developer account this project doesn't
use yet:

1. **Bump the version** in lockstep across [`package.json`](package.json),
   [`src-tauri/tauri.conf.json`](src-tauri/tauri.conf.json), and
   [`src-tauri/Cargo.toml`](src-tauri/Cargo.toml), and summarize the changes in
   [`CHANGELOG.md`](CHANGELOG.md). (`src-tauri/Cargo.lock` isn't touched by the bump; `cargo` refreshes
   its version field on the next build.)
2. **Get the installers**: merge the bump into `main` and download them from that build (see
   [Automatic builds](#automatic-builds)), or run `pnpm tauri build` on each OS (see
   [Build the app](#build-the-app)).
3. **Publish** by creating a GitHub Release + `vX.Y.Z` tag and attaching those artifacts yourself.

## Install & first run

End-user install steps for all three systems (getting past Gatekeeper / SmartScreen, granting
Accessibility, the GNOME extension, and shortcut conflicts) are in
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
