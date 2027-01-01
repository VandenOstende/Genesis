/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const {meshes,buildActiveInstances}=require('../cb_browser_ui/src/transport_browser/activeMobilityMesh');
const native=(trip,mode)=>({trip,mode,owner:{household:"1_1.0@0",member:0},from_site:"2_1.0@0",to_site:"2_2.0@0",position:[12,34],direction:[0,1]});
test('no native active trips means no rendered people or bicycles',()=>{for(const instances of Object.values(buildActiveInstances([])))assert.equal(instances.length,0);});
test('one actual native trip produces one mode-specific instance per physical mesh, no duplicates',()=>{const a=native('tripA','Walk'),b=native('tripB','Bicycle'),r=buildActiveInstances([a,a,b,{...b,trip:'bad',position:[NaN,0]},{...b,trip:'same-site',to_site:b.from_site},{...b,trip:'missing-site',from_site:null}]);for(const instances of Object.values(r)){assert.equal(instances.length,8);assert.deepEqual(Array.from(instances.slice(0,5)),[12,34,0,0,1]);}});
test('all walker and cycle meshes are valid small 3D geometry with finite coordinates',()=>{for(const m of Object.values(meshes)){assert.ok(m.vertices.length>=24&&m.indices.length>=36);assert.ok(Array.from(m.vertices).every(Number.isFinite));assert.equal(m.vertices.length%3,0);assert.ok(Array.from(m.indices).every(i=>i<m.vertices.length/3));const z=Array.from(m.vertices).filter((_,i)=>i%3===2);assert.ok(Math.max(...z)>Math.min(...z));assert.ok(Math.max(...z)<2);}});
