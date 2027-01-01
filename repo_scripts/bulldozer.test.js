/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const {demolitionPlan,candidates,pick}=require('../cb_browser_ui/src/planning_browser/bulldozer');
const road={Road:{name:'one'}}, neighbor={Road:{name:'other'}}, zone={Zone:{}}, lot={Building:{}};
const master={gestures:{r:[{intent:road},'a'],n:[{intent:neighbor},'a'],z:[{intent:zone},'a'],b:[{intent:lot},'a'],p:[{intent:{Plant:'NaturalGrowth'}},'a'],old:[{intent:'Bulldozed'},'b']}};
const removal={gestures:{r:{intent:'Bulldozed'}}};
test('real gesture IDs: only the selected road is pending; neighbor, zone and lot remain',()=>{
    const result=demolitionPlan(master,{undoable_history:[removal]});
    assert.equal(result.current.has('r'),false);
    assert.deepEqual([...result.pending.keys()],['r']);
    assert.equal(result.current.get('n'),neighbor);
    assert.equal(result.current.get('z'),zone);
    assert.equal(result.current.get('b'),lot);
    assert.equal(result.current.has('old'),false);
});
test('undo/redo restores/removes exactly the selected source geometry',()=>{
    const before=demolitionPlan(master,{undoable_history:[]});
    const after=demolitionPlan(master,{undoable_history:[removal]});
    const undone=demolitionPlan(master,{undoable_history:[] ,redoable_history:[removal]});
    const redone=demolitionPlan(master,{undoable_history:[removal]});
    assert.deepEqual(undone,before);
    assert.deepEqual(redone,after);
});
test('categories isolate building, zone and road; crossing refuses ambiguous deletion',()=>{
    const plan=demolitionPlan(master,{undoable_history:[]});
    const roadTargets=candidates(plan.current,'Road',i=>i);
    assert.deepEqual(roadTargets.map(x=>x.id),['r','n']);
    assert.deepEqual(candidates(plan.current,'Zone',i=>i).map(x=>x.id),['z']);
    assert.deepEqual(candidates(plan.current,'Building',i=>i).map(x=>x.id),['b']);
    assert.equal(pick(roadTargets,[0,0,0],()=>true).status,'ambiguous');
    assert.equal(pick(roadTargets,[0,0,0],(_,area)=>area===road).target.id,'r');
    assert.equal(pick(roadTargets,[0,0,0],()=>false).status,'empty');
    assert.equal(pick(roadTargets,[NaN,0],()=>true).status,'empty');
});
test('master tombstones, unknown targets, plants, incomplete geometry cannot be picked',()=>{
    const plan=demolitionPlan(master,{undoable_history:[{gestures:{missing:{intent:'Bulldozed'}}}]});
    assert.equal(plan.pending.size,0);
    assert.equal(candidates(plan.current,'Plant',()=>({})).length,0);
    assert.equal(candidates(plan.current,'Road',()=>null).length,0);
});

test('Stage Float32Array coordinates become plain matrix arrays for stdweb serde',()=>{
    const result=pick([{id:'one',area:{}}],new Float32Array([3,5,0]),p=>{
        assert.ok(Array.isArray(p));
        assert.deepEqual(p,[3,5]);
        return true;
    });
    assert.equal(result.target.id,'one');
});
