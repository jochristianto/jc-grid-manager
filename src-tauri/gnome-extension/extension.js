// JC Grid Manager Bridge — the GNOME half of the Linux platform shim.
//
// Wayland does not let an ordinary app move other apps' windows or grab global keys; only the
// compositor can. This extension runs inside GNOME Shell and exposes those operations on the
// session bus, plus the app's top-bar menu and drag-to-snap. It holds no placement logic: all
// geometry lives in the app's Rust core.
// The Rust side of this interface is src/platform/linux.rs.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {DragSnap} from './dragSnap.js';
import {TopBarMenu} from './menu.js';

const BUS_NAME = 'com.jochristianto.JcGridManager.Shell';
const OBJECT_PATH = '/com/jochristianto/JcGridManager/Shell';

const INTERFACE = `
<node>
  <interface name="${BUS_NAME}">
    <method name="GetFocusedWindow">
      <arg type="t" direction="out" name="id"/>
      <arg type="s" direction="out" name="app_id"/>
      <arg type="s" direction="out" name="app_name"/>
    </method>
    <method name="GetWindowFrame">
      <arg type="t" direction="in" name="id"/>
      <arg type="(iiii)" direction="out" name="frame"/>
    </method>
    <method name="GetWorkAreas">
      <arg type="a(iiii)" direction="out" name="work_areas"/>
    </method>
    <method name="MoveResizeWindow">
      <arg type="t" direction="in" name="id"/>
      <arg type="i" direction="in" name="x"/>
      <arg type="i" direction="in" name="y"/>
      <arg type="i" direction="in" name="width"/>
      <arg type="i" direction="in" name="height"/>
    </method>
    <method name="Beep"/>
    <method name="ActivateProcessWindow">
      <arg type="u" direction="in" name="pid"/>
    </method>
    <method name="SetMenu">
      <arg type="s" direction="in" name="description"/>
    </method>
    <method name="SetDragSnap">
      <arg type="s" direction="in" name="config"/>
      <arg type="b" direction="out" name="conflict"/>
    </method>
    <method name="GrabAccelerator">
      <arg type="s" direction="in" name="accelerator"/>
      <arg type="b" direction="out" name="granted"/>
    </method>
    <method name="UngrabAccelerator">
      <arg type="s" direction="in" name="accelerator"/>
    </method>
    <method name="UngrabAll"/>
    <signal name="AcceleratorActivated">
      <arg type="s" name="accelerator"/>
    </signal>
    <signal name="FocusChanged"/>
    <signal name="MenuActivated">
      <arg type="s" name="id"/>
    </signal>
    <signal name="WindowDropped">
      <arg type="t" name="window"/>
      <arg type="s" name="zone"/>
      <arg type="u" name="monitor"/>
      <arg type="(iiii)" name="baseline"/>
    </signal>
  </interface>
</node>`;

// How often to check whether a move has landed, how long the frame must hold still after
// changing, and when to give up (a window that refuses to move never changes at all).
const POLL_MS = 10;
const STABLE_MS = 80;
const TIMEOUT_MS = 400;
// How long a window that was just shown takes to appear.
const MAP_MS = 200;

const frameOf = window => {
    const r = window.get_frame_rect();
    return [r.x, r.y, r.width, r.height];
};

const sameFrame = (a, b) => a.every((v, i) => v === b[i]);

class Bridge {
    constructor(extensionPath) {
        this._iconPath = `${extensionPath}/icon.png`;
        // accelerator string → {action, owner}
        this._grabs = new Map();
        // bus name → watch id, so a client's grabs and menu are removed when it exits or crashes
        this._owners = new Map();
        // GLib source id → D-Bus invocation still waiting for its window to settle
        this._pending = new Map();
        // GLib source ids of window activations still to run
        this._activations = new Set();
        this._lastFocused = null;
        // The top-bar menu, present while the app that asked for it is running.
        this._menu = null;
        this._menuOwner = null;
        this._dragSnap = new DragSnap((...drop) => {
            this._dbus.emit_signal('WindowDropped', new GLib.Variant('(tsu(iiii))', drop));
        });
        this._dragSnapOwner = null;

        this._dbus = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this._dbus.export(Gio.DBus.session, OBJECT_PATH);
        this._nameId = Gio.bus_own_name_on_connection(
            Gio.DBus.session, BUS_NAME, Gio.BusNameOwnerFlags.NONE, null, null);

        this._activatedId = global.display.connect('accelerator-activated', (_display, action) => {
            for (const [accelerator, grab] of this._grabs) {
                if (grab.action === action) {
                    this._dbus.emit_signal(
                        'AcceleratorActivated', new GLib.Variant('(s)', [accelerator]));
                }
            }
        });
        this._focusId = global.display.connect('notify::focus-window', () => {
            const window = global.display.focus_window;
            if (window) {
                this._lastFocused = window.get_id();
                this._dbus.emit_signal('FocusChanged', null);
            }
        });
        this._lastFocused = global.display.focus_window?.get_id() ?? null;
    }

    destroy() {
        global.display.disconnect(this._activatedId);
        global.display.disconnect(this._focusId);
        for (const [sourceId, invocation] of this._pending) {
            GLib.source_remove(sourceId);
            invocation.return_value(null);
        }
        this._pending.clear();
        for (const sourceId of this._activations)
            GLib.source_remove(sourceId);
        this._activations.clear();
        this._removeMenu();
        this._dragSnap.disable();
        for (const accelerator of [...this._grabs.keys()])
            this._release(accelerator);
        for (const watchId of this._owners.values())
            Gio.bus_unwatch_name(watchId);
        this._owners.clear();
        Gio.bus_unown_name(this._nameId);
        this._dbus.unexport();
    }

    _window(id) {
        return global.get_window_actors()
            .map(actor => actor.meta_window)
            .find(window => window.get_id() === id) ?? null;
    }

    GetFocusedWindow() {
        // An open panel menu (our tray icon) can leave nothing focused; fall back to the window
        // that had focus just before.
        const window = global.display.focus_window ??
            (this._lastFocused === null ? null : this._window(this._lastFocused));
        const type = window?.get_window_type();
        if (!window || type === Meta.WindowType.DESKTOP || type === Meta.WindowType.DOCK)
            throw new Error('no focused window');

        const app = Shell.WindowTracker.get_default().get_window_app(window);
        return [
            window.get_id(),
            app?.get_id() ?? window.get_wm_class() ?? '',
            app?.get_name() ?? window.get_wm_class() ?? '',
        ];
    }

    GetWindowFrame(id) {
        const window = this._window(id);
        if (!window)
            throw new Error('window is gone');
        return frameOf(window);
    }

    GetWorkAreas() {
        const workspace = global.workspace_manager.get_active_workspace();
        return Array.from({length: global.display.get_n_monitors()}, (_, monitor) => {
            const r = workspace.get_work_area_for_monitor(monitor);
            return [r.x, r.y, r.width, r.height];
        });
    }

    // Replies only once the window has landed. On Wayland the client applies a new size
    // asynchronously, so replying immediately would let the app read back the old frame.
    MoveResizeWindowAsync([id, x, y, width, height], invocation) {
        const window = this._window(id);
        // A fullscreen window is left alone; the app sees an unchanged frame and beeps.
        if (!window || window.is_fullscreen()) {
            invocation.return_value(null);
            return;
        }

        const before = frameOf(window);
        const target = [x, y, width, height];

        if (window.maximized_horizontally || window.maximized_vertically) {
            // GNOME 49 dropped the flags argument from unmaximize().
            if (Meta.MaximizeFlags && window.unmaximize.length > 0)
                window.unmaximize(Meta.MaximizeFlags.BOTH);
            else
                window.unmaximize();
        }
        window.move_resize_frame(true, x, y, width, height);

        let elapsed = 0;
        let stableFor = 0;
        let retried = false;
        let last = before;
        const sourceId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, POLL_MS, () => {
            elapsed += POLL_MS;
            const current = this._window(id) ? frameOf(window) : null;
            if (current) {
                stableFor = sameFrame(current, last) ? stableFor + POLL_MS : 0;
                last = current;
            }
            const settledElsewhere = current && !sameFrame(current, target) &&
                !sameFrame(current, before) && stableFor >= STABLE_MS;
            // Un-maximizing is asynchronous and can override the position we asked for, so ask
            // once more. A window that clamps to its minimum size just settles again.
            if (settledElsewhere && !retried) {
                retried = true;
                stableFor = 0;
                window.move_resize_frame(true, x, y, width, height);
                return GLib.SOURCE_CONTINUE;
            }
            const landed = !current || sameFrame(current, target) || settledElsewhere;
            if (!landed && elapsed < TIMEOUT_MS)
                return GLib.SOURCE_CONTINUE;

            this._pending.delete(sourceId);
            if (current)
                this._dragSnap.moved(id, before, current);
            invocation.return_value(null);
            return GLib.SOURCE_REMOVE;
        });
        this._pending.set(sourceId, invocation);
    }

    Beep() {
        global.display.get_sound_player().play_from_theme('bell', 'Nothing to do', null);
    }

    // Wayland doesn't let an app raise its own window, so it asks us to.
    ActivateProcessWindow(pid) {
        const sourceId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, MAP_MS, () => {
            this._activations.delete(sourceId);
            const window = global.get_window_actors()
                .map(actor => actor.meta_window)
                .find(w => w.get_pid() === pid);
            if (window)
                Main.activateWindow(window);
            return GLib.SOURCE_REMOVE;
        });
        this._activations.add(sourceId);
    }

    SetMenuAsync([description], invocation) {
        this._menu ??= new TopBarMenu(this._iconPath, id => {
            this._dbus.emit_signal('MenuActivated', new GLib.Variant('(s)', [id]));
        });
        this._menu.update(description);
        this._menuOwner = invocation.get_sender();
        this._watch(this._menuOwner);
        invocation.return_value(null);
    }

    _removeMenu() {
        this._menu?.destroy();
        this._menu = null;
        this._menuOwner = null;
    }

    SetDragSnapAsync([config], invocation) {
        const conflict = this._dragSnap.configure(config);
        this._dragSnapOwner = invocation.get_sender();
        this._watch(this._dragSnapOwner);
        invocation.return_value(new GLib.Variant('(b)', [conflict]));
    }

    GrabAcceleratorAsync([accelerator], invocation) {
        const owner = invocation.get_sender();
        const reply = granted => invocation.return_value(new GLib.Variant('(b)', [granted]));

        const existing = this._grabs.get(accelerator);
        if (existing) {
            reply(existing.owner === owner);
            return;
        }

        // NONE means GNOME or another extension already holds this chord.
        const action = global.display.grab_accelerator(
            accelerator, Meta.KeyBindingFlags.IGNORE_AUTOREPEAT);
        if (action === Meta.KeyBindingAction.NONE) {
            reply(false);
            return;
        }
        Main.wm.allowKeybinding(
            Meta.external_binding_name_for_action(action), Shell.ActionMode.NORMAL);
        this._grabs.set(accelerator, {action, owner});
        this._watch(owner);
        reply(true);
    }

    UngrabAccelerator(accelerator) {
        this._release(accelerator);
    }

    UngrabAll() {
        for (const accelerator of [...this._grabs.keys()])
            this._release(accelerator);
    }

    _release(accelerator) {
        const grab = this._grabs.get(accelerator);
        if (!grab)
            return;
        global.display.ungrab_accelerator(grab.action);
        Main.wm.allowKeybinding(
            Meta.external_binding_name_for_action(grab.action), Shell.ActionMode.NONE);
        this._grabs.delete(accelerator);
    }

    _watch(owner) {
        if (this._owners.has(owner))
            return;
        this._owners.set(owner, Gio.bus_watch_name_on_connection(
            Gio.DBus.session, owner, Gio.BusNameWatcherFlags.NONE, null, () => {
                for (const [accelerator, grab] of this._grabs) {
                    if (grab.owner === owner)
                        this._release(accelerator);
                }
                if (this._menuOwner === owner)
                    this._removeMenu();
                if (this._dragSnapOwner === owner)
                    this._dragSnap.disable();
                Gio.bus_unwatch_name(this._owners.get(owner));
                this._owners.delete(owner);
            }));
    }
}

export default class JcGridManagerExtension extends Extension {
    enable() {
        this._bridge = new Bridge(this.path);
    }

    disable() {
        this._bridge.destroy();
        this._bridge = null;
    }
}
