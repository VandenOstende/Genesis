/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const dir=path.join(__dirname,'..','cb_browser_ui','src','planning_browser');
const {radiusAt,leastRadius,entries,settled,snapToRoundabout}=require(path.join(dir,'roundabouts.js'));
const {pick,candidates}=require(path.join(dir,'bulldozer.js'));
const context={};vm.runInNewContext(fs.readFileSync(path.join(dir,'directTransaction.js'),'utf8').replace('export class DirectTransaction','globalThis.DirectTransaction=class DirectTransaction'),context);
const ring=(x=0,y=0,radius=24)=>({Roundabout:{center:[x,y],radius}});
const road={Road:{vertical:'Ground',path:{corners:[{position:[0,0]},{position:[100,0]}]}}};

test('the ring follows the pointer in whole metres within the limits',()=>{
    assert.equal(radiusAt([10,0],[10,24.4],[16,40]),24);
    assert.equal(radiusAt([10,0],[11,0],[16,40]),16);
    assert.equal(radiusAt([10,0],[11,0],[20,40]),20);
    assert.equal(radiusAt([10,0],[500,0],[16,40]),40);
});
test('a new ring starts at the smallest size that fits',()=>{
    assert.equal(leastRadius(()=>true,[16,40]),16);
    assert.equal(leastRadius(r=>r>=27,[16,40]),28);
    assert.equal(leastRadius(()=>false,[16,40]),16);
});
test('only existing gestures are passed to the site check',()=>{
    assert.deepEqual(entries({a:[{intent:ring()},'s'],b:[{intent:'Bulldozed'},'s'],c:null}).map(([id])=>id),['a']);
});
test('undo follows what is really on the map',()=>{
    const built={id:'a',before:null},removed={id:'a',before:ring()};
    assert.deepEqual(settled([built],{}),[]);
    assert.deepEqual(settled([built],{a:[{intent:ring()},'s']}),[built]);
    assert.deepEqual(settled([removed,built],{a:[{intent:'Bulldozed'},'s']}),[removed]);
    assert.deepEqual(settled([removed,built],{a:[{intent:ring()},'s']}),[built]);
});
test('roads drawn onto a roundabout run to its centre',()=>{
    const master={a:[{intent:ring(10,20)},'s']};
    assert.deepEqual(snapToRoundabout(master,[30,30,0]),[10,20,0]);
    assert.equal(snapToRoundabout(master,[60,20,0]),null);
    assert.equal(snapToRoundabout({a:[{intent:ring(0,0,8)},'s']},[16,0,0]),null,'a small ring has a small surround');
    assert.equal(snapToRoundabout({a:[{intent:'Bulldozed'},'s']},[10,20,0]),null);
});
test('the bulldozer offers roundabouts as their own category',()=>{
    const all=candidates(new Map([['a',ring()],['b',road]]),'Roundabout',()=>({}));
    assert.deepEqual(all.map(c=>c.id),['a']);
    assert.equal(pick(all,[0,0],()=>true).target.id,'a');
});
test('construction gives the reason of the simulation',()=>{
    const master={a:[{intent:ring()},'s']},messages=[];
    const api={roundabout_visual:(id,intent,context)=>context.length===1&&id==='new'&&intent.Roundabout.radius<30?{valid:true}:{valid:false,reason:'Too close'},
        roundabout_broken_by:(id,intent,context)=>context.length===1?'Roads must point towards the centre':null,
        road_shape_validation:()=>true,bulldozer_area:()=>({})};
    const tx=new context.DirectTransaction(api,()=>'p',()=>{},m=>messages.push(m));tx.master=master;
    assert.equal(tx.valid(ring(200,0),'new'),true);
    assert.equal(tx.valid(ring(200,0,32),'new'),false);assert.equal(tx.reason,'Too close');
    assert.equal(tx.valid(road,'r'),false);assert.match(tx.reason,/break a roundabout: roads must point/);
    assert.equal(tx.valid('Bulldozed','a'),true);
    tx.master={};assert.equal(tx.valid(road,'r'),true);assert.equal(tx.reason,null);
});
