/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// Zebra stripes for the crossings that the simulation reports, drawn along the
// exact line that people walk over the road.
const STRIPE = 0.5, GAP = 0.6;

function crossingMesh(crossings) {
    const vertices = [], indices = [];
    for (const crossing of crossings || []) {
        const points = crossing?.points;
        if (!Array.isArray(points) || points.length < 2 || !(crossing.width > 0)) continue;
        const lengths = points.slice(1).map((p, i) => Math.hypot(p[0] - points[i][0], p[1] - points[i][1]));
        const total = lengths.reduce((a, b) => a + b, 0);
        const at = offset => {
            let i = 0;
            while (i < lengths.length - 1 && offset > lengths[i]) offset -= lengths[i++];
            const d = [(points[i + 1][0] - points[i][0]) / lengths[i], (points[i + 1][1] - points[i][1]) / lengths[i]];
            return {p: [points[i][0] + d[0] * offset, points[i][1] + d[1] * offset], d};
        };
        const [from, to] = crossing.stripes || [0, total], room = Math.min(to, total) - Math.max(from, 0), count = Math.floor((room + GAP) / (STRIPE + GAP));
        if (!Number.isFinite(total) || count < 1 || vertices.length / 3 + count * 4 > 65535) continue;
        const first = Math.max(from, 0) + (room - count * STRIPE - (count - 1) * GAP) / 2 + STRIPE / 2;
        for (let s = 0; s < count; s++) {
            const {p, d} = at(first + s * (STRIPE + GAP)), start = vertices.length / 3, side = crossing.width / 2;
            for (const [along, across] of [[-1, -1], [1, -1], [1, 1], [-1, 1]]) {
                const a = along * STRIPE / 2, c = across * side;
                vertices.push(p[0] + d[0] * a - d[1] * c, p[1] + d[1] * a + d[0] * c, 0);
            }
            indices.push(start, start + 1, start + 2, start, start + 2, start + 3);
        }
    }
    return {vertices: new Float32Array(vertices), indices: new Uint16Array(indices)};
}

function crossingStatus(crossings, unusable) {
    const count = (crossings || []).length;
    const parts = [`${count} road crossing${count === 1 ? '' : 's'}`];
    if (unusable > 0) parts.push(`${unusable} place${unusable === 1 ? '' : 's'} where a path meets a road without a crossing`);
    return parts.join(' · ');
}

module.exports = {crossingMesh, crossingStatus};
