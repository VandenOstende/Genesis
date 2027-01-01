/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';const {test}=require('node:test');const assert=require('node:assert/strict');const {insertRoadCorner,snapRoadPoint}=require('../cb_browser_ui/src/planning_browser/roadInteraction');
test('insert selects closest raw segment and preserves lane material and original intent',()=>{const intent={Road:{lane_config:{n_lanes_forward:2,n_lanes_backward:1,surface:'Gravel'},path:{corners:[{position:[0,0],out_direction:[1,0]},{position:[20,0]},{position:[20,20]}],closedness:'AlwaysOpen'}}};const next=insertRoadCorner(intent,[20,10],[22,10]);assert.deepEqual(next.Road.path.corners.map(c=>c.position),[[0,0],[20,0],[22,10],[20,20]]);assert.deepEqual(next.Road.lane_config,intent.Road.lane_config);assert.equal(intent.Road.path.corners.length,3);assert.equal(insertRoadCorner(intent,[0,0],[0,0]),null);});
test('snap picks the nearest real path projection, ignores the gesture being drawn, and never modifies a far point',()=>{const api={point_close_to_path:(p,line)=>line?['distance',line,[1,0]]:null};const roads={self:{centerLine:[0,1]},a:{centerLine:[0,2]},b:{centerLine:[0,5]},bad:{centerLine:[0,80]}};assert.deepEqual(snapRoadPoint(api,roads,[0,1,0],'self'),[0,2,0]);assert.deepEqual(snapRoadPoint(api,roads,[99,99,0]),[99,99,0]);});

const {fitRoadDirections}=require('../cb_browser_ui/src/planning_browser/roadInteraction');
test('curves keep the previous straight and use symmetric, forward arc tangents',()=>{
 const intent={Road:{lane_config:{n_lanes_forward:1,n_lanes_backward:1,surface:'Asphalt'},path:{corners:[[0,0],[100,0],[100,50]].map(position=>({position,in_direction:null,out_direction:null}))}}};
 const a=fitRoadDirections(intent).Road.path.corners;
 assert.deepEqual(a.map(c=>c.position),[[0,0],[100,0],[100,50]]);
 assert.deepEqual(a[0].out_direction,[1,0]);assert(a[2].in_direction[1]>0);
 assert.deepEqual(a[1].in_direction,[1,0]); assert(a[1].out_direction[0]>0); assert(a[1].out_direction[1]>0);
 assert(Math.abs(a[1].out_direction[0]+a[2].in_direction[0])<1e-10);
 assert.equal(intent.Road.path.corners[1].in_direction,null);
});
test('reversal and duplicate endpoint do not induce arbitrary huge loops',()=>{
 const make=arr=>({Road:{lane_config:{surface:'Asphalt'},path:{corners:arr.map(position=>({position}))}}});
 let c=fitRoadDirections(make([[0,0],[100,0],[1,1]])).Road.path.corners;
 assert.deepEqual(c[1].in_direction,[1,0]);assert(c[1].out_direction[0]<0);
 assert.equal(fitRoadDirections(make([[0,0],[100,0],[100,0]])),null);
});