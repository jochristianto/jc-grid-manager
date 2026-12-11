// The top-bar menu. The app describes it (SetMenu) and this draws it; clicks are reported back by
// id. We draw it ourselves because an ordinary tray icon leaves the layout to GNOME: no icons on
// the left, no right-aligned shortcuts, and no scrolling when the list is long.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

// A little screen with filled rectangles showing where the window will go. The coordinates come
// from the app: a 28×20 screen, drawn here inside a 2px outline.
function layoutIcon(shapes) {
    const area = new St.DrawingArea({
        style_class: 'jc-icon',
        y_align: Clutter.ActorAlign.CENTER,
    });
    area.connect('repaint', () => {
        const cr = area.get_context();
        const [width, height] = area.get_surface_size();
        // Follow the menu's text color, so it works with light and dark themes.
        const {red, green, blue} = area.get_theme_node().get_foreground_color();
        const paint = alpha => cr.setSourceRGBA(red / 255, green / 255, blue / 255, alpha);

        cr.scale(width / 32, height / 24);
        paint(0.3);
        cr.rectangle(0, 0, 32, 24);
        cr.fill();
        paint(0.6);
        cr.setLineWidth(2);
        cr.rectangle(1, 1, 30, 22);
        cr.stroke();
        paint(1);
        for (const [x, y, w, h] of shapes)
            cr.rectangle(x + 2, y + 2, w, h);
        cr.fill();
        cr.$dispose();
    });
    return area;
}

export class TopBarMenu {
    constructor(iconPath, onActivate) {
        this._onActivate = onActivate;
        this._description = null;

        this._button = new PanelMenu.Button(0.5, 'JC Grid Manager');
        this._button.add_child(new St.Icon({
            gicon: Gio.icon_new_for_string(iconPath),
            style_class: 'system-status-icon',
        }));
        this._button.menu.box.add_style_class_name('jc-menu');

        // Everything lives in a scroll view so the menu stays usable on a short screen.
        this._items = new PopupMenu.PopupMenuSection();
        this._items._setParent(this._button.menu);
        const scroller = new PopupMenu.PopupMenuSection();
        scroller.actor.add_child(new St.ScrollView({
            overlay_scrollbars: true,
            child: this._items.actor,
        }));
        this._button.menu.addMenuItem(scroller);

        Main.panel.addToStatusArea('jc-grid-manager', this._button);
    }

    // `description` is the JSON array built in src/tray/gnome.rs.
    update(description) {
        // Rebuilding collapses open submenus, so skip it when nothing changed.
        if (description === this._description)
            return;
        this._description = description;
        this._items.removeAll();
        for (const entry of JSON.parse(description))
            this._items.addMenuItem(this._build(entry));
    }

    destroy() {
        this._button.destroy();
    }

    _build(entry) {
        if (entry.kind === 'separator')
            return new PopupMenu.PopupSeparatorMenuItem();

        if (entry.kind === 'submenu') {
            const submenu = new PopupMenu.PopupSubMenuMenuItem(entry.label);
            submenu.add_style_class_name('jc-item');
            for (const child of entry.items)
                submenu.menu.addMenuItem(this._build(child));
            return submenu;
        }

        const item = new PopupMenu.PopupBaseMenuItem({style_class: 'jc-item'});
        if (entry.icon)
            item.add_child(layoutIcon(entry.icon));
        item.add_child(new St.Label({
            text: entry.label,
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        }));
        if (entry.hint) {
            item.add_child(new St.Label({
                text: entry.hint,
                style_class: 'jc-hint',
                opacity: 140,
                y_align: Clutter.ActorAlign.CENTER,
            }));
        }
        if (entry.checked)
            item.setOrnament(PopupMenu.Ornament.CHECK);
        item.connect('activate', () => {
            // Close first, so focus is back on the user's window when the app acts on it.
            this._button.menu.close();
            this._onActivate(entry.id);
        });
        return item;
    }
}
