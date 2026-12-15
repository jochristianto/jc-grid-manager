// Draws the snap bar that zones.js lays out. Nothing in it reacts to the mouse: during a drag the
// pointer belongs to the window, so dragSnap.js does the hit testing.

import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

export class SnapBar {
    constructor({x, y, width, height, cells}) {
        this._cells = new Map();
        this._actor = new St.Widget({style_class: 'jc-snap-bar', x, y, width, height});
        for (const cell of cells) {
            // A pixel off each side keeps neighbouring cells apart.
            const widget = new St.Widget({
                style_class: 'jc-snap-cell',
                x: cell.x - x + 1,
                y: cell.y - y + 1,
                width: cell.width - 2,
                height: cell.height - 2,
            });
            this._actor.add_child(widget);
            this._cells.set(cell.id, widget);
        }
        // Above the windows, including the one being dragged.
        Main.layoutManager.uiGroup.add_child(this._actor);
    }

    highlight(id) {
        for (const [cellId, widget] of this._cells) {
            if (cellId === id)
                widget.add_style_pseudo_class('active');
            else
                widget.remove_style_pseudo_class('active');
        }
    }

    destroy() {
        this._actor.destroy();
    }
}
