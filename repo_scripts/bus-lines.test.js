/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const ui=path.join(__dirname,'..','cb_browser_ui','src');
const {ribbon,lineStatus,busSummary}=require(path.join(ui,'planning_browser','busLines.js'));
const {meshes,buildBusInstances,buildStopInstances,lineStops}=require(path.join(ui,'transport_browser','busMesh.js'));
const context={};vm.runInNewContext(fs.readFileSync(path.join(ui,'planning_browser','directTransaction.js'),'utf8').replace('export class DirectTransaction','globalThis.DirectTransaction=class DirectTransaction'),context);

test('a line is only built when its stops fit',()=>{
    const api={snap_bus_stop:([x,y])=>Math.abs(y)<5?[[x,y<0?-4:4],[y<0?1:-1,0]]:null};
    const tx=new context.DirectTransaction(api,()=>'p',()=>{},()=>{});
    const at=stops=>stops.map(([x,y])=>[x,y||4]);
    const valid=stops=>tx.valid({BusLine:{stops:at(stops),buses:2}},'a');
    assert.equal(valid([[0,0],[100,0]]),true);
    assert.equal(valid([[0,0]]),false);assert.match(tx.reason,/two stops/);
    assert.equal(valid([[0,0],[10,0]]),false);assert.match(tx.reason,/30 m/);
    assert.equal(valid([[0,-4],[100,-4],[100,4],[0,4]]),true,'opposite sides');
    assert.equal(valid([[0,0],[100,40]]),false);assert.match(tx.reason,/beside a road/);
    assert.equal(valid(Array.from({length:25},(_,i)=>[i*40,0])),false);
    assert.equal(tx.valid('Bulldozed','a'),true);
});
test('buses and stops get one valid instance per part',()=>{
    for(const mesh of Object.values(meshes)){assert.ok(Array.from(mesh.vertices).every(Number.isFinite));assert.ok(Array.from(mesh.indices).every(i=>i<mesh.vertices.length/3));}
    const xs=Array.from(meshes.body.vertices).filter((_,i)=>i%3===0);
    assert.equal(Math.max(...xs)-Math.min(...xs),10);
    const buses=buildBusInstances(new Float32Array([1,2,0,1,0,3,0,0, 5,6,0,0,1,4,0,0]));
    for(const part of Object.values(buses))assert.equal(part.length,16);
    assert.equal(buildBusInstances([]).body.length,0);
    const stop={position:[1,2],direction:[1,0],waiting:0,on_road:true,reaches_next:true};
    const stops=lineStops({lines:[{color:1,stops:[stop,{...stop,on_road:false}]}]});
    assert.deepEqual(stops.map(s=>s.bad),[false,true]);
    assert.equal(buildStopInstances(stops).sign.length,16);
    assert.deepEqual(lineStops({lines:[{color:1,stops:[{...stop,reaches_next:false}]}]}).map(s=>s.bad),[true],'a stop without a way on is marked');
    assert.equal(lineStops(undefined).length,0);
});
test('the summary counts buses and names every line that stands still',()=>{
    const stop={waiting:2,on_road:true,reaches_next:true},line={line:'a',operating:true,stops:[stop,stop],buses:1,buses_wanted:2,riding:3,carried:9};
    const all=busSummary({lines:[line,{...line,line:'b',operating:false,buses:0,stops:[{...stop,on_road:false},stop]}]});
    assert.deepEqual([all.lines,all.buses,all.wanted,all.riding,all.waiting],[2,1,4,6,8]);
    assert.deepEqual(all.stopped.map(l=>l.text),['Line 2: Stop 1 is no longer beside a road.']);
    assert.equal(busSummary(undefined).lines,0);
});
test('the status names the first thing that stops a line',()=>{
    const stop={waiting:2,on_road:true,reaches_next:true},line={stops:[stop,stop],buses:1,buses_wanted:2,riding:3,carried:9};
    assert.equal(lineStatus(line),'1 of 2 buses · 4 waiting · 3 on board · 9 carried');
    assert.match(lineStatus({...line,stops:[stop,{...stop,reaches_next:false}]}),/from stop 2 to stop 1/);
    assert.match(lineStatus({...line,stops:[stop,{...stop,on_road:false,reaches_next:false}]}),/Stop 2 is no longer/);
});
test('the ribbon closes only for finished lines',()=>{
    const points=[[0,0],[10,0],[10,10]];
    assert.equal(ribbon(points,false).indices.length,12);assert.equal(ribbon(points,true).indices.length,18);
    assert.equal(ribbon([[0,0]],false),null);
});
