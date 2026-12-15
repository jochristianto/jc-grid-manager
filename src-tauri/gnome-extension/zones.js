// Where the pointer has to be for a dragged window to snap, and where the snap bar's cells are.
// Kept free of GNOME imports so it can be tested with plain Node (zones.test.js).

// How close to the edge of the work area counts as touching it, in pixels.
export const EDGE = 8;
// How far along an edge from a corner still counts as that corner.
export const CORNER = 100;

// The zone at (x, y) on a display whose work area is `area`, or null. The pointer may be outside
// the work area (over the panel or dock), which counts as touching that edge.
export function zoneAt(x, y, area) {
    const right = area.x + area.width;
    const bottom = area.y + area.height;
    const atLeft = x < area.x + EDGE;
    const atRight = x >= right - EDGE;
    const atTop = y < area.y + EDGE;
    const atBottom = y >= bottom - EDGE;
    const cornerWidth = Math.min(CORNER, area.width / 4);
    const cornerHeight = Math.min(CORNER, area.height / 4);

    if (atLeft || atRight) {
        const side = atLeft ? 'left' : 'right';
        if (y < area.y + cornerHeight)
            return `top-${side}`;
        if (y >= bottom - cornerHeight)
            return `bottom-${side}`;
        return side;
    }
    if (atTop || atBottom) {
        const edge = atTop ? 'top' : 'bottom';
        if (x < area.x + cornerWidth)
            return `${edge}-left`;
        if (x >= right - cornerWidth)
            return `${edge}-right`;
        // The middle of the bottom edge does nothing.
        return atTop ? 'top' : null;
    }
    return null;
}

// How close to the top of the work area a drag has to come to open the snap bar.
export const TRIGGER = 40;
// Space between the top of the work area and the bar. More than EDGE, so maximize stays
// reachable above it.
const BAR_TOP = 12;
// How far the pointer may stray from an open bar before it closes.
const BAR_MARGIN = 24;

// Lay out the snap bar across the top of the work area `area`. `layouts` has a list of layouts for
// each orientation, each a list of cells {id, rect: [x, y, width, height] as fractions}. A
// thumbnail has the shape of the screen, so a vertical display gets tall ones.
export function barFor(area, layouts, scale = 1) {
    const portrait = area.height > area.width;
    const list = portrait ? layouts.portrait : layouts.landscape;
    let height = (portrait ? 132 : 72) * scale;
    let width = Math.min(height * area.width / area.height, 128 * scale);
    let gap = 12 * scale;
    // Shrink to fit a narrow display.
    const fit = Math.min(1, (area.width - 2 * BAR_MARGIN) /
        (list.length * width + (list.length + 1) * gap));
    width *= fit;
    height *= fit;
    gap *= fit;

    const barWidth = Math.round(list.length * width + (list.length + 1) * gap);
    const bar = {
        x: Math.round(area.x + (area.width - barWidth) / 2),
        y: area.y + BAR_TOP * scale,
        width: barWidth,
        height: Math.round(height + 2 * gap),
        cells: [],
    };
    list.forEach((cells, i) => {
        const left = bar.x + gap + i * (width + gap);
        for (const {id, rect} of cells) {
            const [fx, fy, fw, fh] = rect;
            const x = Math.round(left + fx * width);
            const y = Math.round(bar.y + gap + fy * height);
            bar.cells.push({
                id, rect, x, y,
                width: Math.round(left + (fx + fw) * width) - x,
                height: Math.round(bar.y + gap + (fy + fh) * height) - y,
            });
        }
    });
    return bar;
}

const within = (r, x, y, margin = 0) =>
    x >= r.x - margin && x < r.x + r.width + margin &&
    y >= r.y - margin && y < r.y + r.height + margin;

// Whether the pointer at (x, y) should open the bar, or, once it is open, keep it open.
export function barWanted(bar, area, x, y, open, scale = 1) {
    const alongIt = x >= bar.x - BAR_MARGIN && x < bar.x + bar.width + BAR_MARGIN;
    if (!open)
        return alongIt && y < area.y + TRIGGER * scale;
    return within(bar, x, y, BAR_MARGIN) || (alongIt && y < bar.y);
}

// The cell under the pointer, null between cells, or undefined when not over the bar at all.
export function cellAt(bar, x, y) {
    if (!within(bar, x, y))
        return undefined;
    return bar.cells.find(cell => within(cell, x, y)) ?? null;
}
