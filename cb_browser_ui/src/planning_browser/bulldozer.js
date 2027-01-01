/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';

// Reconstruct the committed preview from the same authoritative gesture IDs.
// Retain the pre-tombstone gesture for visible pending outlines. Never
// reinterpret a missing gesture, plant, or a tombstone as another object.
function demolitionPlan(master, project) {
    const current = new Map(), pending = new Map();
    for (const [id, version] of Object.entries(master?.gestures || {})) {
        const g = version && version[0];
        if (g && g.intent && g.intent !== 'Bulldozed') current.set(id, g.intent);
    }
    for (const step of project?.undoable_history || []) {
        for (const [id, gesture] of Object.entries(step.gestures || {})) {
            const intent = gesture && gesture.intent;
            if (intent === 'Bulldozed') {
                const previous = current.get(id);
                if (previous && !pending.has(id)) pending.set(id, previous);
                current.delete(id);
            } else if (intent) {
                current.set(id, intent);
                pending.delete(id);
            }
        }
    }
    return { current, pending };
}
const KINDS = ['Road', 'Roundabout', 'Zone', 'Building', 'Parking', 'ActivePath'];
function candidates(current, kind, geometry) {
    if (!KINDS.includes(kind)) return [];
    return Array.from(current.entries()).filter(([, i])=>i && i[kind]).map(([id,intent])=>({id, intent, area:geometry(intent)})).filter(c=>c.area);
}
// At a crossing or ambiguous overlapping lots, do not remove a random
// gesture. The user can choose the desired portion away from the overlap.
function pick(candidates, point, contains) {
    if (!point) return {status:'empty'};
    const xy=[point[0],point[1]];
    if (!xy.every(Number.isFinite)) return {status:'empty'};
    const hits = candidates.filter(c=>contains(xy, c.area));
    if (hits.length !== 1) return {status:hits.length ? 'ambiguous' : 'empty'};
    return {status:'selected', target:hits[0]};
}
module.exports = {demolitionPlan, candidates, pick, KINDS};
