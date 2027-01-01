/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs=require('node:fs'),path=require('node:path');
const assert=require('node:assert/strict');
const {test}=require('node:test');
const source=fs.readFileSync(path.join(__dirname,'../cb_browser_ui/src/planning_browser/directTransaction.js'),'utf8');
const load=()=>import('data:text/javascript;base64,'+Buffer.from(source).toString('base64'));
const road=(points)=>({Road:{path:{corners:points.map(position=>({position}))}}});
const zone=(points)=>({Zone:{boundary:{corners:points.map(position=>({position}))}}});
async function fixture(){
 const {DirectTransaction}=await load();const calls=[],messages=[],selected=[];
 const api={start_new_project:id=>calls.push(['new',id]),discard_project:id=>calls.push(['discard',id]),start_new_gesture:(...a)=>calls.push(['gesture',...a]),set_intent:(...a)=>calls.push(['set',...a]),implement_project:id=>calls.push(['implement',id]),bulldozer_area:()=>({})};
 let seq=0; const tx=new DirectTransaction(api,()=>String(++seq),id=>selected.push(id),msg=>messages.push(msg));
 return {tx,calls,messages,selected};
}
const step=(id,intent,step_id)=>({gestures:{[id]:{intent}},step_id});
const project=(...undoable_history)=>({undoable_history});
test('does not open existing projects or accept unacknowledged edits',async()=>{
 const {tx,calls,selected}=await fixture();
 tx.observe({old:project(step('legacy',road([[0,0],[1,1]]),'legacy'))});
 tx.open();tx.open();assert.deepEqual(calls,[['new','1']]);assert.equal(tx.start('old','g',road([[0,0]])),false);
 tx.observe({old:project(),1:project()});assert.deepEqual(selected,['1']);assert.equal(tx.start('1','g',road([[0,0]])),true);
 assert.equal(tx.set('1','g',road([[0,0],[10,10]]),true),false);
 tx.observe({old:project(),1:project(step('g',road([[0,0]]),'a'))});
 assert.equal(tx.set('1','g',road([[0,0],[10,10]]),true),true);
 assert.equal(tx.finish('1','g'),true);
 assert.equal(calls.filter(x=>x[0]==='implement').length,0);
 tx.observe({old:project(),1:project(step('g',road([[0,0]]),'a'),step('g',road([[0,0],[10,10]]),'b'))});
 assert.deepEqual(calls.at(-1),['implement','1']);assert.equal(selected.at(-1),null);
 tx.observe({old:project()},{g:[{intent:road([[0,0],[10,10]])},'b']});assert.equal(tx.phase,'idle');
});
test('rejects incomplete or zero area geometry and abandoned transactions',async()=>{
 const {tx,calls}=await fixture();tx.open();tx.observe({1:project()});
 assert.equal(tx.valid(road([[1,1],[1,1]])),false);assert.equal(tx.valid(zone([[0,0],[2,2],[4,4]])),false);
 assert.equal(tx.start('1','g',road([[0,0]])),true);tx.observe({1:project(step('g',road([[0,0]]),'a'))});
 assert.equal(tx.finish('1','g'),false);assert.equal(tx.abandon(),true);assert.deepEqual(calls.at(-1),['discard','1']);
 tx.observe({});tx.open();tx.observe({2:project()});
 assert.equal(tx.finish('1','g'),false);assert.equal(calls.some(x=>x[0]==='implement'),false);
});
test('commits exactly one real demolition once; rejected native result is not success',async()=>{
 const {tx,calls,messages}=await fixture();tx.open();tx.observe({1:project()},{x:[{intent:road([[0,0],[5,5]])},'before']});
 assert.equal(tx.set('1','x','Bulldozed',true,true),true);assert.equal(tx.set('1','y','Bulldozed',true,true),false);
 tx.observe({1:project(step('x','Bulldozed','after'))});
 assert.equal(calls.filter(x=>x[0]==='implement').length,1);tx.observe({});
 assert.match(messages.at(-1),/not accepted/);
});

test('cancel before start acknowledgement discards only the private UUID, once',async()=>{
 const {tx,calls,selected}=await fixture();tx.observe({old:project()});
 tx.open();assert.equal(tx.abandon(),true);assert.equal(tx.phase,'discarding');
 tx.open();tx.observe({old:project()});assert.deepEqual(calls,[['new','1']]);
 tx.observe({old:project(),1:project()});assert.deepEqual(calls.at(-1),['discard','1']);
 tx.observe({old:project(),1:project()});assert.equal(calls.filter(c=>c[0]==='discard').length,1);
 tx.observe({old:project()});assert.equal(tx.phase,'idle');assert.equal(tx.id,null);
 assert.ok(!selected.includes('old'));assert.ok(!calls.some(c=>c[1]==='old'));
 tx.open();assert.deepEqual(calls.at(-1),['new','2']);
});
test('prepare save waits for the private unfinished transaction to be removed and prevents new construction',async()=>{
 const {tx,calls}=await fixture();tx.open();tx.observe({1:project(),old:project()});
 assert.equal(tx.start('1','g',road([[0,0]])),true);tx.observe({1:project(step('g',road([[0,0]]),'a')),old:project()});
 let ready=false;const safe=tx.prepareSave().then(()=>{ready=true;});
 assert.deepEqual(calls.at(-1),['discard','1']);tx.open();assert.equal(tx.start('1','other',road([[0,0]])),false);
 await Promise.resolve();assert.equal(ready,false);
 tx.observe({old:project()});await safe;assert.ok(ready);tx.open();assert.deepEqual(calls.at(-1),['discard','1']);
 tx.resumeAfterSave();tx.open();assert.deepEqual(calls.at(-1),['new','2']);
});
test('prepare save waits for an already-finished transaction rather than discarding it',async()=>{
 const {tx,calls}=await fixture();tx.open();tx.observe({1:project()});
 tx.set('1','target','Bulldozed',true,true);let ready=false;
 const safe=tx.prepareSave().then(()=>{ready=true;});
 assert.equal(calls.some(c=>c[0]==='discard'),false);assert.equal(ready,false);
 tx.observe({1:project(step('target','Bulldozed','after'))});
 assert.deepEqual(calls.at(-1),['implement','1']);await Promise.resolve();assert.equal(ready,false);
 tx.observe({},{target:[{intent:'Bulldozed'},'after']});await safe;assert.equal(ready,true);
});
