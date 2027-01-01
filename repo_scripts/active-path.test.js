/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const {test}=require('node:test'),assert=require('node:assert/strict');
const {PATH_TYPES,activePaths,activePathIntent,snapActivePoint}=require('../cb_browser_ui/src/planning_browser/activePaths');
const path=(kind)=>({ActivePath:{kind,path:{corners:[{position:[0,0]},{position:[10,0]}]}}});
test('all three distinct types call real native intent API only',()=>{let calls=[];const api={new_active_path_intent:k=>{calls.push(k);return path(k).ActivePath;}};for(const p of PATH_TYPES)assert.equal(activePathIntent(api,p.id).ActivePath.kind,p.id);assert.deepEqual(calls,['Foot','Cycle','Shared']);assert.equal(activePathIntent(api,'Road'),null);});
test('persistent paths and preview are native master/project intents; tombstone removes exactly selected path',()=>{const p=path('Foot'),q=path('Cycle'),master={gestures:{a:[{intent:p}],b:[{intent:q}],r:[{intent:{Road:{}}}]}};assert.deepEqual(activePaths(master),[['a',p.ActivePath],['b',q.ActivePath]]);assert.deepEqual(activePaths(master,{undoable_history:[{gestures:{a:{intent:'Bulldozed'},s:{intent:path('Shared')}}}],ongoing:{gestures:{}}}).map(([id])=>id),['b','s']);});
test('drawing snaps through genuine native export, only actual compatible path geometry is passed',()=>{const p=path('Foot'),master={gestures:{a:[{intent:p}],r:[{intent:{Road:{}}}]}};let call;const api={snap_active_path:(...v)=>{call=v;return [10,0]}};assert.deepEqual(snapActivePoint(api,master,p,[10,1,0],'a'),[10,0,0]);assert.deepEqual(call,[[['a',p.ActivePath]],'Foot',[10,1],'a']);});
