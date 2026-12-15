# Installing JC Grid Manager

JC Grid Manager is a **menu-bar / system-tray** window manager for macOS, Windows, and Ubuntu.
After launch it lives in the menu bar (macOS), the system tray (Windows), or the top bar
(Ubuntu), and every action is reachable from that icon's menu or via keyboard shortcuts.

These are **unsigned personal builds** (v1), so macOS and Windows show a one-time "unknown
developer" warning on first launch. The steps below get past it. There is **no auto-update** — to
upgrade, get the newer build and reinstall.

## Download

Grab the installer for your OS from the release you were given or from the latest
[automatic build](../README.md#automatic-builds), or [build it yourself](../README.md#build-the-app):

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

Needs Ubuntu 24.04 or newer with the default GNOME desktop (developed and tested on 26.04). Other
desktops (KDE, Xfce, …) aren't supported. To build the `.deb` from source, follow the
[Ubuntu quick start](../README.md#quick-start-on-ubuntu).

### Install

1. Install the package, from the folder that holds it:

   ```sh
   sudo apt install "./JC Grid Manager_<version>_amd64.deb"
   ```

   apt may print *"Download is performed unsandboxed as root"*. That's harmless.

2. Open **JC Grid Manager** from the app grid and click **Install GNOME Extension**. GNOME only
   lets its own extensions move other apps' windows, so the app ships a small one. No password is
   needed.
3. **Log out and back in.** GNOME only picks up new extensions at login.
4. Open the app again. Its icon appears in the top bar.

### Use

- Focus a window and press a shortcut, e.g. **Ctrl+Super+←** for the left half. Press it again to
  cycle to two-thirds, then one-third.
- Or drag a window to the top of the screen: a row of layouts drops down, and you drop the window on
  the part you want. A vertical monitor offers rows and two-column grids instead.
- Dragging to a screen edge works too: left or right for half the screen, a corner for a quarter,
  the very top to maximize. A preview shows where the window will go; drag it away again to get its
  old size back.
  Turn this off with **Settings → General → Snap windows by dragging**. While it is on, the app
  switches off GNOME's own edge tiling, and puts it back when you turn it off or quit.
- To stop all shortcuts, untick **Keyboard Shortcuts** in the menu (or **Enable keyboard shortcuts**
  in Settings). Your combos are kept.
- Or click the top-bar icon and pick a layout. **Ignore "[App]"** in the same menu stops the app
  from touching that program's windows.
- **Settings…** in the menu is where you rebind shortcuts and change sizes. The settings window has
  a fixed size, and shortcuts leave it alone.
- To start it automatically, turn on **Settings → General → Launch at login**. At login the app
  starts in the top bar without opening its window.

The app removes Ctrl+Super+D from GNOME's "show desktop" shortcuts to use it for First Third;
Super+D still shows the desktop.

### Update

Choose **Quit** from the top-bar menu, install the new `.deb`, and open the app again. If the new
version changed the GNOME extension (new menu items or a new icon, for example), **log out and back
in** after opening it once.

To reinstall a build with the same version number, add `--reinstall`:

```sh
sudo apt install --reinstall "./JC Grid Manager_<version>_amd64.deb"
```

### Uninstall

Turn off **Launch at login**, choose **Quit** from the menu, then:

```sh
sudo apt remove jc-grid-manager
gnome-extensions uninstall jc-grid-manager@jochristianto.com
# Give Ctrl+Super+D back to GNOME (resets "show desktop" to its default shortcuts)
gsettings reset org.gnome.desktop.wm.keybindings show-desktop
```

Your settings stay in `~/.config/com.jochristianto.jcgridmanager/`; delete that folder to remove
them too.

### Troubleshooting

**Nothing happens when you press a shortcut.** Check that the app is running (its icon is in the top
bar) and that the extension is active:

```sh
gnome-extensions info jc-grid-manager@jochristianto.com
```

If it isn't listed, log out and back in. If it's listed but not enabled:

```sh
gnome-extensions enable jc-grid-manager@jochristianto.com
```

**Dragging shows two previews, or snaps somewhere unexpected.** Ubuntu's Tiling Assistant also reacts
to drags. Turn it off in the **Extensions** app.

**GNOME's own edge tiling stays off after removing the app.** Turn it back on:

```sh
gsettings reset org.gnome.mutter edge-tiling
```

**One shortcut doesn't work.** Another extension (such as a tiling extension) or a GNOME setting
already holds it. Disable that, or rebind the action in the **Shortcuts** tab, then restart the app.

**The menu only says "Log out and back in for the full menu".** The extension isn't loaded yet. Log
out and back in.

**The top-bar icon or menu looks outdated after an update.** Open the app once, then log out and
back in.

**The mouse pointer is oversized over some apps.** This happens with some X11 apps (Warp is one) on
high-resolution screens, and you may notice it when a shortcut moves such a window under the
pointer. Fix the size for them, then log out and back in:

```sh
mkdir -p ~/.config/environment.d
echo "XCURSOR_SIZE=24" > ~/.config/environment.d/90-cursor-size.conf
```

**Reading the logs.**

```sh
journalctl --user -b | grep -i jc-grid-manager
```

## Notes

- **Stays running.** Closing the settings window doesn't quit the app — it keeps running in the
  menu bar / tray / top bar. Quit from that menu's **Quit** item.
- **Local config, no sync.** Settings (shortcut rebinds, sizing tunables, ignore list, launch-at-
  login) are stored per machine in the OS app-config directory and are hand-editable as a fallback.
- **No auto-update / telemetry.** v1 ships no updater and no "Check for Updates…". Download and
  reinstall to upgrade.
