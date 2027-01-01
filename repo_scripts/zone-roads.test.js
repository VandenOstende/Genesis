/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const {zonesWithoutRoad}=require('../cb_browser_ui/src/planning_browser/zoneRoads');
const box=(x0,y0,x1,y1)=>({primitives:[{boundary:{path:{points:[[x0,y0],[x1,y0],[x1,y1],[x0,y1],[x0,y0]]}}}]});
const plan=(...items)=>Object.fromEntries(items.map((intent,i)=>['g'+i,[{intent},'step']]));
const road={Road:{},area:box(-100,-6,100,6)},count=(...items)=>zonesWithoutRoad(plan(...items),i=>i.area);
test('zones over, inside or against a road are connected',()=>{
    for(const area of [box(0,3,50,40),box(0,6,50,40),box(10,-2,20,2),box(-200,-50,200,50)])assert.equal(count(road,{Zone:{},area}),0);
});
test('a zone with a gap is reported, and is solved by a road along it',()=>{
    const zone={Zone:{},area:box(0,9,50,40)};
    assert.equal(count(road,zone),1);assert.equal(count(road,zone,{Road:{},area:box(50,-50,62,50)}),0);
});
test('bridges and paths do not connect a zone, roundabouts do',()=>{
    const zone={Zone:{},area:box(0,0,50,40)};
    assert.equal(count({Road:{vertical:'Bridge'},area:box(-9,-9,90,90)},zone),1);assert.equal(count({ActivePath:{},area:box(-9,-9,90,90)},zone),1);
    assert.equal(count({Roundabout:{},area:box(-9,-9,9,9)},zone),0);
});
test('removed and unfinished drawings are ignored',()=>{assert.equal(zonesWithoutRoad({a:[{intent:'Bulldozed'},'s'],b:[{intent:{Zone:{}}},'s'],c:null},i=>i.area||null),0);});
