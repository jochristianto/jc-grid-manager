// Drag-to-snap: while a window is being dragged, offer the snap bar, show where the window would
// go if dropped, and tell the app when it is dropped there. The app decides what each zone does
// (src/drag_snap.rs) and does the moving. As on Windows, dragging a snapped window away gives it
// its old size back.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {ExtensionState} from 'resource:///org/gnome/shell/misc/extensionUtils.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {SnapBar} from './snapBar.js';
import {barFor, barWanted, cellAt, EDGE, TRIGGER, zoneAt} from './zones.js';

// How often to look at the pointer during a drag.
const POLL_MS = 16;
const ANIMATION_MS = 150;
// Slack for "the window is still where we put it": terminals snap to whole character cells.
const TOLERANCE = 24;
// Ubuntu's own tiler, which also previews and tiles on drag.
const OTHER_TILERS = ['tiling-assistant@ubuntu.com', 'tiling-assistant@leleat-on-github'];

const frameOf = window => {
    const r = window.get_frame_rect();
    return [r.x, r.y, r.width, r.height];
};

const near = (a, b) => a.every((v, i) => Math.abs(v - b[i]) <= TOLERANCE);

// GNOME's own edge tiling would preview and tile over ours, so it is switched off while we are on.
// The user's value is saved to a file first, so it comes back even if the shell exits without
// giving us a chance to put it back.
function savedTilingPath() {
    return GLib.build_filenamev([GLib.get_user_state_dir(), 'jc-grid-manager', 'edge-tiling.json']);
}

function takeOverEdgeTiling() {
    const settings = new Gio.Settings({schema_id: 'org.gnome.mutter'});
    const path = savedTilingPath();
    if (!GLib.file_test(path, GLib.FileTest.EXISTS)) {
        const previous = settings.get_user_value('edge-tiling')?.get_boolean() ?? null;
        GLib.mkdir_with_parents(GLib.path_get_dirname(path), 0o700);
        GLib.file_set_contents(path, JSON.stringify(previous));
    }
    settings.set_boolean('edge-tiling', false);
}

function restoreEdgeTiling() {
    const path = savedTilingPath();
    if (!GLib.file_test(path, GLib.FileTest.EXISTS))
        return;
    const settings = new Gio.Settings({schema_id: 'org.gnome.mutter'});
    const [, contents] = GLib.file_get_contents(path);
    const previous = JSON.parse(new TextDecoder().decode(contents));
    if (previous === null)
        settings.reset('edge-tiling');
    else
        settings.set_boolean('edge-tiling', previous);
    GLib.unlink(path);
}

export class DragSnap {
    // onDrop(windowId, zoneId, monitor, frameBeforeDrag)
    constructor(onDrop) {
        this._onDrop = onDrop;
        this._config = null;
        this._signals = [];
        this._drag = null;
        // window id → frame before the drag, for drops the app hasn't moved yet
        this._dropped = new Map();
        // window id → {original, frame}: where it was before snapping, and where it is now
        this._snapped = new Map();
        // Clean up after a session that ended while we were on.
        restoreEdgeTiling();
    }

    // Returns whether another tiling extension will react to the same drags.
    configure(json) {
        const config = JSON.parse(json);
        if (!config.enabled) {
            this.disable();
            return false;
        }
        this._config = config;
        takeOverEdgeTiling();
        if (this._signals.length === 0) {
            this._signals = [
                global.display.connect('grab-op-begin', (_display, window, op) =>
                    this._begin(window, op)),
                global.display.connect('grab-op-end', (_display, window) => this._end(window)),
            ];
        }
        return OTHER_TILERS.some(uuid =>
            Main.extensionManager.lookup(uuid)?.state === ExtensionState.ACTIVE);
    }

    disable() {
        for (const id of this._signals)
            global.display.disconnect(id);
        this._signals = [];
        this._stop();
        this._dropped.clear();
        this._snapped.clear();
        this._config = null;
        restoreEdgeTiling();
    }

    // Call after moving a window for the app, to keep track of snapped windows.
    moved(id, before, after) {
        const baseline = this._dropped.get(id);
        if (baseline) {
            this._dropped.delete(id);
            this._snapped.set(id, {original: baseline, frame: after});
            return;
        }
        // A shortcut moved a snapped window on: it is still snapped, unless it went back.
        const entry = this._snapped.get(id);
        if (!entry || !near(entry.frame, before))
            return;
        if (near(entry.original, after))
            this._snapped.delete(id);
        else
            entry.frame = after;
    }

    _ignored(window) {
        const app = Shell.WindowTracker.get_default().get_window_app(window);
        const keys = [app?.get_id() ?? window.get_wm_class(), app?.get_name()];
        return this._config.ignore.some(key => keys.includes(key));
    }

    _begin(window, op) {
        this._stop();
        // Only pointer moves; newer GNOME adds a flag to some of them.
        const unconstrained = Meta.GrabOp.MOVING_UNCONSTRAINED ?? Meta.GrabOp.MOVING;
        if (!window || (op !== Meta.GrabOp.MOVING && op !== unconstrained))
            return;
        if (window.get_window_type() !== Meta.WindowType.NORMAL || this._ignored(window))
            return;

        const id = window.get_id();
        const start = frameOf(window);
        const drag = {
            window, id, start, original: start,
            hit: null, preview: null, bar: null, barArmed: false,
        };

        // Kept even while dragging: Escape puts the window back, still snapped.
        const entry = this._snapped.get(id);
        if (entry && near(entry.frame, start)) {
            drag.original = entry.original;
            this._unsnap(drag, entry.original);
        }

        drag.timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, POLL_MS, () => {
            this._update();
            return GLib.SOURCE_CONTINUE;
        });
        this._drag = drag;
    }

    // Give a snapped window its old size back, keeping the pointer at the same spot along it.
    _unsnap(drag, [, , width, height]) {
        const [x, y, oldWidth] = drag.start;
        const [pointerX] = global.get_pointer();
        const share = Math.min(Math.max((pointerX - x) / oldWidth, 0), 1);
        const newX = Math.round(pointerX - share * width);
        drag.window.move_resize_frame(true, newX, y, width, height);
        drag.start = [newX, y, width, height];
    }

    // Follow the pointer: open or close the bar, and preview whatever it is over.
    _update() {
        const drag = this._drag;
        const hit = this._hitTest(drag);
        drag.bar?.view.highlight(hit?.target.id);
        if (hit?.target.id === drag.hit?.target.id && hit?.monitor === drag.hit?.monitor)
            return;
        drag.hit = hit;
        if (hit)
            this._showPreview(drag, hit);
        else
            this._hidePreview(drag);
    }

    _hitTest(drag) {
        // Nothing until the window really moves, so a click on a title bar can't snap. A
        // maximized window can't be resized until the drag has pulled it loose.
        const [x, y] = frameOf(drag.window);
        const [pointerX, pointerY] = global.get_pointer();
        const monitor = Main.layoutManager.monitors.findIndex(m =>
            pointerX >= m.x && pointerX < m.x + m.width &&
            pointerY >= m.y && pointerY < m.y + m.height);
        if ((x === drag.start[0] && y === drag.start[1]) ||
            !drag.window.allows_resize() || monitor < 0) {
            this._closeBar(drag);
            return null;
        }

        const area = global.workspace_manager.get_active_workspace()
            .get_work_area_for_monitor(monitor);
        this._updateBar(drag, area, monitor, pointerX, pointerY);
        const cell = drag.bar ? cellAt(drag.bar, pointerX, pointerY) : undefined;
        // Over the bar only its cells count.
        if (cell !== undefined)
            return cell && {monitor, area, target: cell};
        const zone = zoneAt(pointerX, pointerY, area);
        const target = zone && this._config.zones[zone];
        return target ? {monitor, area, target} : null;
    }

    _updateBar(drag, area, monitor, x, y) {
        // A drag that starts at the top (any window already up there) must not pop the bar up:
        // it waits until the pointer has been lower, or is pushed right against the edge.
        const {scale_factor: scale} = St.ThemeContext.get_for_stage(global.stage);
        drag.barArmed ||= y >= area.y + TRIGGER * scale || y < area.y + EDGE;
        if (drag.bar && drag.bar.monitor !== monitor)
            this._closeBar(drag);

        const bar = drag.bar ?? barFor(area, this._config.layouts, scale);
        if (!drag.barArmed || !barWanted(bar, area, x, y, !!drag.bar, scale)) {
            this._closeBar(drag);
        } else if (!drag.bar) {
            drag.bar = {...bar, monitor, view: new SnapBar(bar)};
        }
    }

    _closeBar(drag) {
        drag.bar?.view.destroy();
        drag.bar = null;
    }

    _showPreview(drag, {area, target}) {
        const [fx, fy, fw, fh] = target.rect;
        const to = {
            x: Math.round(area.x + fx * area.width),
            y: Math.round(area.y + fy * area.height),
            width: Math.round(fw * area.width),
            height: Math.round(fh * area.height),
        };
        if (!drag.preview) {
            const [x, y, width, height] = frameOf(drag.window);
            drag.preview = new St.Widget({
                style_class: 'jc-snap-preview', x, y, width, height, opacity: 0,
            });
            global.window_group.add_child(drag.preview);
        }
        // Behind the window being dragged, above everything else.
        const actor = drag.window.get_compositor_private();
        if (actor?.get_parent() === global.window_group)
            global.window_group.set_child_below_sibling(drag.preview, actor);
        drag.preview.ease({
            ...to,
            opacity: 255,
            duration: ANIMATION_MS,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
        });
    }

    _hidePreview(drag) {
        drag.preview?.destroy();
        drag.preview = null;
    }

    _end(window) {
        const drag = this._drag;
        if (!drag || drag.window !== window) {
            this._stop();
            return;
        }
        // The pointer may have moved since the last poll.
        this._update();
        const {hit} = drag;
        this._stop();
        if (!hit)
            return;
        const [, , width, height] = frameOf(window);
        const baseline = [drag.original[0], drag.original[1], width, height];
        this._dropped.set(drag.id, baseline);
        this._onDrop(drag.id, hit.target.id, hit.monitor, baseline);
    }

    _stop() {
        if (!this._drag)
            return;
        GLib.source_remove(this._drag.timer);
        this._hidePreview(this._drag);
        this._closeBar(this._drag);
        this._drag = null;
    }
}
