/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const {structureDraft}=require('../cb_browser_ui/src/planning_browser/structures');
const {fitRoadDirections}=require('../cb_browser_ui/src/planning_browser/roadInteraction');
const road=(vertical,n)=>({intent:{Road:{vertical,path:{corners:Array.from({length:n},(_,i)=>({position:[i*100,i*i*20]}))}}}});
test('the newest structure of a project is previewed, including the point under the cursor',()=>{
 const project={undoable_history:[{gestures:{a:road('Bridge',1)}},{gestures:{a:road('Bridge',2)}}],ongoing:{gestures:{a:road('Bridge',3)}}};
 const draft=structureDraft(project);assert.equal(draft.id,'a');assert.equal(draft.intent.Road.path.corners.length,3);
 assert.equal(structureDraft({...project,ongoing:{gestures:{}}}).intent.Road.path.corners.length,2);
});
test('surface roads, single points and empty projects have no structure preview',()=>{
 assert.equal(structureDraft(undefined),null);assert.equal(structureDraft({undoable_history:[],ongoing:null}),null);
 assert.equal(structureDraft({undoable_history:[{gestures:{a:road('Ground',3)}}]}),null);
 assert.equal(structureDraft({undoable_history:[{gestures:{a:road('Tunnel',1)}}]}),null);
});
test('bridges and tunnels are fitted with smooth bends like surface roads',()=>{
 const calls=[];const api={fit_ground_road:(intent,points)=>{calls.push(points);return intent;}};
 for(const vertical of ['Ground','Bridge','Tunnel'])assert(fitRoadDirections(road(vertical,3).intent,api));
 assert.equal(calls.length,3);
});
