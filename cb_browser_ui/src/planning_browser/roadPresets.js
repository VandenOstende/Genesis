/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';

// Lane layouts and real visual surfaces are independent; no speed-limit classes.
// Forward follows the direction in which a road is drawn.
const MAX_LANES_PER_DIRECTION = 6;
const ROAD_PRESETS = Object.freeze([
    Object.freeze({ id: 'one-way-1', label: 'One-way', detail: '1 lane', forward: 1, backward: 0 }),
    Object.freeze({ id: 'one-way-2', label: 'One-way wide', detail: '2 lanes', forward: 2, backward: 0 }),
    Object.freeze({ id: 'two-way-2', label: 'Street', detail: '1 + 1 lanes', forward: 1, backward: 1 }),
    Object.freeze({ id: 'asymmetric-3', label: 'Asymmetric', detail: '2 + 1 lanes', forward: 2, backward: 1 }),
    Object.freeze({ id: 'two-way-4', label: 'Avenue', detail: '2 + 2 lanes', forward: 2, backward: 2 }),
    Object.freeze({ id: 'two-way-6', label: 'Wide avenue', detail: '3 + 3 lanes', forward: 3, backward: 3 })
]);
const DEFAULT_ROAD_PRESET = ROAD_PRESETS[2];
const ROAD_SURFACES = Object.freeze([
    Object.freeze({id:'Asphalt', label:'Asphalt', description:'Paved · lane markings', swatch:'#67727a'}),
    Object.freeze({id:'Gravel', label:'Gravel', description:'Unmarked · aggregate', swatch:'#bca873'}),
    Object.freeze({id:'Dirt', label:'Dirt', description:'Unmarked · earth', swatch:'#8a5f39'})
]);
function isRoadSurface(surface) { return ROAD_SURFACES.some(s => s.id === surface); }
const ROAD_VERTICAL_PROFILES=Object.freeze(['Ground','Bridge','Tunnel']);
function selectedVertical(intent) {
    const vertical=intent?.Road?.vertical;
    return ROAD_VERTICAL_PROFILES.includes(vertical)?vertical:'Ground';
}
function selectedSurface(intent) {
    const surface = intent?.Road?.lane_config?.surface;
    return isRoadSurface(surface) ? surface : 'Asphalt';
}

function normalizeRoadLanes(forward, backward, changedDirection = 'forward') {
    const clamp = value => Number.isFinite(value)
        ? Math.min(MAX_LANES_PER_DIRECTION, Math.max(0, Math.round(value)))
        : 0;
    let f = clamp(forward);
    let b = clamp(backward);
    if (f + b === 0) {
        if (changedDirection === 'backward') b = 1;
        else f = 1;
    }
    return { forward: f, backward: b };
}

function getRoadPreset(forward, backward) {
    return ROAD_PRESETS.find(preset => preset.forward === forward && preset.backward === backward);
}

function roadIntentForPreset(api, presetId, surface = 'Asphalt',vertical='Ground') {
    const preset = ROAD_PRESETS.find(candidate => candidate.id === presetId);
    // Unknown IDs must not dispatch arbitrary lane counts to the engine.
    if (!preset || !isRoadSurface(surface) || !ROAD_VERTICAL_PROFILES.includes(vertical)) return null;
    if(vertical!=='Ground'){
        if(typeof api.new_road_intent_with_profile!=='function')return null;
        return {Road:api.new_road_intent_with_profile(preset.forward,preset.backward,surface,vertical)};
    }
    if (surface === 'Asphalt') return { Road: api.new_road_intent(preset.forward, preset.backward) };
    if (typeof api.new_road_intent_with_surface !== 'function') return null;
    return { Road: api.new_road_intent_with_surface(preset.forward, preset.backward, surface) };
}

module.exports = {
    MAX_LANES_PER_DIRECTION,
    ROAD_PRESETS,
    ROAD_SURFACES,
    ROAD_VERTICAL_PROFILES,
    selectedVertical,
    selectedSurface,
    DEFAULT_ROAD_PRESET,
    normalizeRoadLanes,
    getRoadPreset,
    roadIntentForPreset
};
