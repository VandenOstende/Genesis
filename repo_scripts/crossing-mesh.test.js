'use strict';
const test = require('node:test'), assert = require('node:assert/strict');
const {crossingMesh, crossingStatus} = require('../cb_browser_ui/src/transport_browser/crossingMesh');

test('zebra stripes stay inside the crossing and face up', () => {
    const {vertices, indices} = crossingMesh([{points: [[0, -7], [0, 7]], stripes: [3, 11], width: 3.5}]);
    assert.ok(vertices.length / 12 >= 5);
    for (let i = 0; i < vertices.length; i += 3) {
        assert.ok(Math.abs(vertices[i]) <= 1.7501 && Math.abs(vertices[i + 1]) < 4 && vertices[i + 2] === 0);
    }
    for (let i = 0; i < indices.length; i += 3) {
        const [a, b, c] = [0, 1, 2].map(k => [vertices[indices[i + k] * 3], vertices[indices[i + k] * 3 + 1]]);
        assert.ok((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0);
    }
});
test('nothing is drawn without a reported crossing', () => {
    assert.equal(crossingMesh([]).vertices.length, 0);
    assert.equal(crossingMesh(undefined).indices.length, 0);
    assert.equal(crossingMesh([{points: [[0, 0]], width: 2}]).indices.length, 0);
});
test('status names crossings and places without one', () => {
    assert.equal(crossingStatus([{}], 0), '1 road crossing');
    assert.match(crossingStatus([], 2), /^0 road crossings · 2 places/);
});
