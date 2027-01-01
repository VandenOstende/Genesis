/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {ROAD_SURFACES, ROAD_PRESETS, roadIntentForPreset, selectedSurface}=require('../cb_browser_ui/src/planning_browser/roadPresets');
test('all material and lane combinations call the intended engine API',()=>{
    const calls=[];
    const api={new_road_intent:(f,b)=>{calls.push([f,b,'Asphalt']);return {lane_config:{n_lanes_forward:f,n_lanes_backward:b,surface:'Asphalt'}}},
        new_road_intent_with_surface:(f,b,surface)=>{calls.push([f,b,surface]);return {lane_config:{n_lanes_forward:f,n_lanes_backward:b,surface}}}};
    for (const surface of ROAD_SURFACES) for (const p of ROAD_PRESETS) {
        const intent=roadIntentForPreset(api,p.id,surface.id);
        assert.equal(selectedSurface(intent),surface.id);assert.deepEqual(calls.at(-1),[p.forward,p.backward,surface.id]);
    }
    assert.equal(calls.length,18);
    assert.equal(roadIntentForPreset(api,'two-way-2','unknown'),null);
    assert.equal(roadIntentForPreset({},'two-way-2','Gravel'),null);
    assert.equal(selectedSurface(null),'Asphalt');
});
