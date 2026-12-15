// Run with: node --test src-tauri/gnome-extension/
import assert from 'node:assert/strict';
import {test} from 'node:test';

import {barFor, barWanted, cellAt, EDGE, zoneAt} from './zones.js';

// A 1920×1080 display with a 32px panel.
const area = {x: 0, y: 32, width: 1920, height: 1048};

test('sides give halves and the top maximizes', () => {
    assert.equal(zoneAt(0, 500, area), 'left');
    assert.equal(zoneAt(1919, 500, area), 'right');
    assert.equal(zoneAt(960, 33, area), 'top');
    // Over the panel counts as the top edge.
    assert.equal(zoneAt(960, 0, area), 'top');
});

test('corners are reachable from either edge', () => {
    assert.equal(zoneAt(0, 60, area), 'top-left');
    assert.equal(zoneAt(60, 32, area), 'top-left');
    assert.equal(zoneAt(1919, 40, area), 'top-right');
    assert.equal(zoneAt(0, 1079, area), 'bottom-left');
    assert.equal(zoneAt(1850, 1079, area), 'bottom-right');
});

test('the middle of the screen and of the bottom edge do nothing', () => {
    assert.equal(zoneAt(960, 500, area), null);
    assert.equal(zoneAt(20, 500, area), null);
    assert.equal(zoneAt(960, 1079, area), null);
});

test('a dock beside the work area counts as that edge', () => {
    assert.equal(zoneAt(10, 500, {x: 70, y: 32, width: 1850, height: 1048}), 'left');
});

test('corners shrink on a tiny display', () => {
    const small = {x: 0, y: 0, width: 200, height: 200};
    assert.equal(zoneAt(0, 100, small), 'left');
});

const halves = (a, b) => [{id: a, rect: [0, 0, 0.5, 1]}, {id: b, rect: [0.5, 0, 0.5, 1]}];
const layouts = {
    landscape: Array.from({length: 6}, (_, i) => halves(`l${i}a`, `l${i}b`)),
    portrait: Array.from({length: 6}, (_, i) => halves(`p${i}a`, `p${i}b`)),
};
// The developer's own monitor: a 4K screen turned on its side.
const vertical = {x: 0, y: 32, width: 2160, height: 3808};

test('the bar matches the orientation of the display', () => {
    assert.equal(barFor(area, layouts).cells[0].id, 'l0a');
    const bar = barFor(vertical, layouts);
    assert.equal(bar.cells[0].id, 'p0a');
    const [first] = bar.cells;
    assert.ok(first.height > first.width, 'thumbnails are tall on a vertical display');
});

test('the bar is centred, fits, and leaves the top edge free for maximize', () => {
    for (const work of [area, vertical, {x: 0, y: 0, width: 480, height: 854}]) {
        const bar = barFor(work, layouts);
        assert.ok(bar.x >= work.x && bar.x + bar.width <= work.x + work.width);
        assert.ok(Math.abs(bar.x - work.x - (work.x + work.width - bar.x - bar.width)) <= 1);
        assert.ok(bar.y >= work.y + EDGE);
        assert.equal(bar.cells.length, 12);
    }
});

test('the bar opens near the top and stays open while the pointer is on it', () => {
    const bar = barFor(vertical, layouts);
    assert.ok(barWanted(bar, vertical, 1080, 50, false));
    assert.ok(!barWanted(bar, vertical, 1080, 300, false));
    assert.ok(!barWanted(bar, vertical, 5, 50, false), 'the corner stays a corner');
    const low = bar.y + bar.height - 2;
    assert.ok(barWanted(bar, vertical, 1080, low, true));
    assert.ok(!barWanted(bar, vertical, 1080, low + 200, true));
});

test('finding the cell under the pointer', () => {
    const bar = barFor(vertical, layouts);
    const cell = bar.cells[3];
    assert.equal(cellAt(bar, cell.x + 2, cell.y + 2).id, cell.id);
    assert.equal(cellAt(bar, bar.x + 1, bar.y + 1), null);
    assert.equal(cellAt(bar, bar.x - 1, bar.y + 1), undefined);
});
