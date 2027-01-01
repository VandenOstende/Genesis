/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const {trafficScale,scaledMesh,nearPlane}=require('../cb_browser_ui/src/transport_browser/trafficScale');
const pixels=(size,d)=>size*1000/(2*d*Math.tan(.3*Math.PI/2));
test('people, bicycles and cars keep their real size when zoomed in',()=>{
    for(const kind of ['walk','bicycle','car'])assert.equal(trafficScale(kind,40,1000,.3),1);
    assert.equal(trafficScale('car',212,1000,.3),1);
});
test('people stay visible at the default zoom and growth is bounded and monotonic',()=>{
    assert.ok(pixels(.64,212)*trafficScale('walk',212,1000,.3)>=7);
    for(const [kind,max] of [['walk',4],['bicycle',3],['car',2]]){
        let last=1;for(let d=10;d<8000;d*=1.2){const s=trafficScale(kind,d,1000,.3);assert.ok(s>=last&&s<=max);last=s;}
        assert.equal(last,max);
    }
    for(const d of [0,NaN,Infinity])assert.ok(Number.isFinite(trafficScale('walk',d,1000,.3)));
});
test('scaled meshes are reused and leave the original untouched',()=>{
    const mesh={vertices:new Float32Array([1,2,3]),indices:new Uint16Array([0,0,0])};
    assert.equal(scaledMesh(mesh,1),mesh);
    const big=scaledMesh(mesh,2);assert.deepEqual([...big.vertices],[2,4,6]);
    assert.equal(scaledMesh(mesh,2),big);assert.deepEqual([...mesh.vertices],[1,2,3]);
});
test('near plane follows the zoom level',()=>{assert.equal(nearPlane(2),.1);assert.ok(nearPlane(1000)>=20);assert.equal(nearPlane(1e6),50);});
