/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const dir=path.join(__dirname,'..','cb_browser_ui','src','planning_browser');
const {fromApi,pieceAt,piecesBetween,lanesFor,nodesOf,before,undoable}=require(path.join(dir,'roadPieces.js'));
const context={};vm.runInNewContext(fs.readFileSync(path.join(dir,'directTransaction.js'),'utf8').replace('export class DirectTransaction','globalThis.DirectTransaction=class DirectTransaction'),context);
const lanes=(f,b,surface='Asphalt')=>({n_lanes_forward:f,n_lanes_backward:b,surface});
// A road east with one lane west and two east, in three pieces of 15 m.
const pieces=fromApi([0,1,2].map(i=>['a',i,[[i*15,0],[i*15+15,0]],[3.4,6.5],lanes(2,1),false,[[i*15,0],[i*15+15,0]]]));

test('the pointer finds the piece below it, also beside the line',()=>{
    assert.equal(pieceAt(pieces,[20,0]).index,1);
    assert.equal(pieceAt(pieces,[20,-6]).index,1,'the wide side lies right of the drawn direction');
    assert.equal(pieceAt(pieces,[20,6]),null);
    assert.equal(pieceAt(pieces,[60,0]),null);
    assert.equal(pieceAt(pieces,[NaN,0]),null);assert.equal(pieceAt(pieces,null),null);
});
test('a fast drag skips no pieces',()=>{
    assert.deepEqual(piecesBetween(pieces,[2,-1],[44,1]).map(p=>p.index),[0,1,2]);
    assert.deepEqual(piecesBetween(pieces,[2,0],[2,0]).map(p=>p.index),[0]);
});
test('the same type again turns a piece around, but only if that changes it',()=>{
    assert.deepEqual(lanesFor(pieces,lanes(2,2)),lanes(2,2));
    assert.deepEqual(lanesFor(pieces,lanes(2,1)),lanes(1,2));
    assert.deepEqual(lanesFor(pieces,lanes(2,1,'Dirt')),lanes(2,1,'Dirt'));
    assert.equal(lanesFor([{config:lanes(1,1)}],lanes(1,1)),null);
});
test('neighbours share one node',()=>assert.equal(nodesOf(pieces).length,4));
test('undo is offered as long as nothing else changed the road',()=>{
    const old={Road:{width:1}},next={Road:{width:2}},master={a:[{intent:old},'s']};
    const changed=[['a',next],['b',next]],record={before:before(master,changed),after:changed};
    assert.deepEqual(record.before,[['a',old],['b','Bulldozed']]);
    assert.equal(undoable(record,master),false);
    assert.equal(undoable(record,{a:[{intent:next},'t'],b:[{intent:next},'t']}),true);
    assert.equal(undoable(record,{a:[{intent:next},'t'],b:[{intent:'Bulldozed'},'t']}),false);
});
test('several roads are built in one step',()=>{
    const calls=[],api={start_new_project:()=>{},start_new_gesture:(p,id)=>calls.push('new '+id),set_intent:(p,id,i,commit)=>calls.push('set '+id+' '+commit),implement_project:()=>calls.push('build')};
    const tx=new context.DirectTransaction(api,()=>'p',()=>{},()=>{}),master={a:[{intent:{Road:{}}},'s']};
    tx.open();tx.observe({p:{undoable_history:[]}},master);
    assert.equal(tx.apply('p',[]),false);
    assert.equal(tx.apply('p',[['a',{Road:{}}],['b',{Road:{}}]]),true);
    assert.equal(tx.apply('p',[['c',{Road:{}}]]),false,'one change at a time');
    const first={gestures:{a:{intent:{Road:{}}}},step_id:'1'},second={gestures:{b:{intent:{Road:{}}}},step_id:'2'};
    tx.observe({p:{undoable_history:[first]}},master);assert.deepEqual(calls,['set a true','new b'],'waits for both');
    tx.observe({p:{undoable_history:[first,second]}},master);assert.equal(calls[2],'build');
    tx.observe({},{...master,b:[{intent:{Road:{}}},'2']});assert.equal(tx.phase,'idle');assert.match(tx.status,/applied/);
});
