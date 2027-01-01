/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { ROAD_PRESETS, DEFAULT_ROAD_PRESET, MAX_LANES_PER_DIRECTION,
    normalizeRoadLanes, getRoadPreset, roadIntentForPreset } =
    require('../cb_browser_ui/src/planning_browser/roadPresets');

test('catalog offers distinct real lane patterns and defaults to the existing 1+1 road', () => {
    assert.equal(ROAD_PRESETS.length, 6);
    assert.deepEqual(ROAD_PRESETS.map(p => [p.forward, p.backward]), [[1,0],[2,0],[1,1],[2,1],[2,2],[3,3]]);
    assert.equal(DEFAULT_ROAD_PRESET.id, 'two-way-2');
    assert.equal(new Set(ROAD_PRESETS.map(p => p.id)).size, ROAD_PRESETS.length);
    for (const p of ROAD_PRESETS) {
        assert.equal(getRoadPreset(p.forward, p.backward), p);
        assert.ok(p.forward <= MAX_LANES_PER_DIRECTION && p.backward <= MAX_LANES_PER_DIRECTION);
    }
    assert.equal(getRoadPreset(4,3), undefined);
});

test('each preset calls the genuine WASM intent API with its own lane counts', () => {
    const calls = [];
    const engine = {new_road_intent: (forward, backward) => {
        calls.push([forward, backward]);
        return {lane_config: {n_lanes_forward: forward, n_lanes_backward: backward}, path: {}};
    }};
    for (const p of ROAD_PRESETS) {
        const intent = roadIntentForPreset(engine, p.id);
        assert.deepEqual(intent.Road.lane_config, {n_lanes_forward:p.forward,n_lanes_backward:p.backward});
    }
    assert.deepEqual(calls, ROAD_PRESETS.map(p => [p.forward,p.backward]));
    assert.equal(roadIntentForPreset(engine, 'invalid'), null);
    assert.equal(calls.length, 6);
});

test('lane handle input is bounded, integer-valued, and cannot erase both directions', () => {
    assert.deepEqual(normalizeRoadLanes(999, -7), {forward:MAX_LANES_PER_DIRECTION,backward:0});
    assert.deepEqual(normalizeRoadLanes(1.7, 3.2), {forward:2,backward:3});
    assert.deepEqual(normalizeRoadLanes(0,0,'forward'), {forward:1,backward:0});
    assert.deepEqual(normalizeRoadLanes(0,0,'backward'), {forward:0,backward:1});
    assert.deepEqual(normalizeRoadLanes(NaN,Infinity,'backward'), {forward:0,backward:1});
});
