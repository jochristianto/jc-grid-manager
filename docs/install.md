# Installing JC Grid Manager

JC Grid Manager is a **menu-bar / system-tray** window manager for macOS, Windows, and Ubuntu.
After launch it lives in the menu bar (macOS), the system tray (Windows), or the top bar
(Ubuntu), and every action is reachable from that icon's menu or via keyboard shortcuts.

These are **unsigned personal builds** (v1), so both OSes show a one-time "unknown developer"
warning on first launch. The steps below get past it. There is **no auto-update** — to upgrade,
download the newer build and reinstall.

## Download

Grab the artifact for your OS from the release you were given:

- **macOS:** `JC Grid Manager_<version>_<arch>.dmg`
- **Windows:** `JC Grid Manager_<version>_<arch>_<lang>.msi` (WiX installer)
- **Ubuntu:** `JC Grid Manager_<version>_<arch>.deb`

## macOS

1. Open the `.dmg` and drag **JC Grid Manager** into **Applications**.
2. **First launch (Gatekeeper).** Double-clicking shows *"JC Grid Manager can't be opened because
   it is from an unidentified developer."* This is expected for an unsigned app. Instead:
   **right-click (or Control-click) the app → Open → Open.** You only need to do this once.
3. **Grant Accessibility.** The app needs Accessibility permission to move other apps' windows.
   On first run it opens an onboarding screen and prompts you; approve **JC Grid Manager** under
   **System Settings → Privacy & Security → Accessibility**. The onboarding screen closes itself
   once permission is granted.
4. **After an update or reinstall (unsigned-app caveat).** Because the build is unsigned, macOS can
   keep a **stale** Accessibility entry that looks enabled but no longer works (see
   [issue 002](issues/002-self-signed-dev-cert.md) for the dev-time mitigation). If snapping stops
   working after an update, either remove **JC Grid Manager** from the Accessibility list and add
   it back, or reset the grant from Terminal and relaunch:

   ```sh
   tccutil reset Accessibility com.jochristianto.jcgridmanager
   ```

## Windows

1. Run the `.msi` installer.
2. **SmartScreen.** Windows shows *"Windows protected your PC."* This is expected for an unsigned
   installer. Click **More info → Run anyway**, then follow the installer.
3. No special permission is required to manage normal windows. **Admin/elevated windows** can't be
   moved by a non-elevated app — acting on one plays a soft beep instead of doing nothing.
4. **Shortcut conflicts.** Some `Ctrl+Alt` combos collide with Windows/Intel-graphics behavior
   (screen rotation, AltGr). The **Shortcuts** tab shows the specifics and lets you rebind any
   action. See [issue 027](issues/027-windows-specifics-conflicts.md).

## Ubuntu

Needs Ubuntu 24.04 or newer with the default GNOME desktop. Other desktops (KDE, Xfce, …) aren't
supported.

1. Install the package:

   ```sh
   sudo apt install "./JC Grid Manager_<version>_amd64.deb"
   ```

2. Launch **JC Grid Manager** and click **Install GNOME Extension**. GNOME only lets its own
   extensions move other apps' windows, so the app ships a small one.
3. **Log out and back in.** GNOME only picks up new extensions at login.
4. **Shortcuts** use **Ctrl+Alt+Super** as the base (e.g. Ctrl+Alt+Super+← for the left half).
   If another tiling extension already holds a combo, disable that extension or rebind the action
   in the **Shortcuts** tab, then restart the app.

## Notes

- **Tray-only.** Closing the settings window doesn't quit the app — it keeps running in the
  menu-bar/tray. Quit from the tray menu's **Quit** item.
- **Local config, no sync.** Settings (shortcut rebinds, sizing tunables, ignore list, launch-at-
  login) are stored per machine in the OS app-config directory and are hand-editable as a fallback.
- **No auto-update / telemetry.** v1 ships no updater and no "Check for Updates…". Download and
  reinstall to upgrade.
