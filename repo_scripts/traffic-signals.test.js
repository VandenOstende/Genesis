/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const meshes=require('../cb_browser_ui/src/transport_browser/signalMesh');
const {mast,gantryMast,mastExtension,crossarm,backplate,head,hoods,redLens,amberLens,greenLens,panelRow,directionCell,arrows,stopLine,buildSignalInstances,PALETTE}=meshes;
function signal(id,green,movement,entry=[0,0],direction=[1,0],elevation=0){return [id,{entry,direction,movement,green,marked:true,elevation}];}
function approach(laneId,signalIds,entry=[0,0],direction=[1,0],marked=true,elevation=0){return [laneId,{pose:{entry,direction,marked,elevation},signal_ids:signalIds}];}
function records(buffer){return Array.from({length:buffer.length/8},(_,i)=>Array.from(buffer.slice(i*8,(i+1)*8)));}
const colorEq=(a,b)=>a.every((x,i)=>Math.abs(x-b[i])<1e-5);
const hasColor=(record,color)=>colorEq(record.slice(5),color);
const one=(b,name,color)=>{assert.equal(b[name].length,8,name);assert.ok(hasColor(records(b[name])[0],color),name);};
const glyphs=b=>['left','straight','right','uTurn'].flatMap(k=>records(b[k]).map(r=>[k,r]));
const coords=(m,axis)=>Array.from(m.vertices).filter((_,i)=>i%3===axis);
const ranges=(m,axis)=>[Math.min(...coords(m,axis)),Math.max(...coords(m,axis))];
test('real metre-scale 3D meshes, round recessed lenses, stacked aspects and compact connected direction panel',()=>{
    for(const m of [mast,gantryMast,mastExtension,crossarm,backplate,head,hoods,redLens,amberLens,greenLens,panelRow,directionCell,stopLine,...Object.values(arrows)]){
        assert.ok(m.vertices.length>=9&&m.indices.length>=3&&m.vertices.every(Number.isFinite));
        assert.equal(m.vertices.length%3,0);assert.equal(m.indices.length%3,0);
        assert.ok(m.indices.every(i=>i<m.vertices.length/3));
    }
    assert.equal(ranges(mast,2)[0],0);assert.ok(ranges(mast,2)[1]>4);
    assert.ok(ranges(gantryMast,2)[1]>6);
    assert.ok(ranges(redLens,2)[0]>ranges(amberLens,2)[1]&&ranges(amberLens,2)[0]>ranges(greenLens,2)[1]);
    assert.ok([redLens,amberLens,greenLens].every(m=>m.vertices.length>30&&ranges(m,0)[1]<0));
    assert.ok(ranges(hoods,0)[0]<ranges(redLens,0)[0]);
    assert.ok(ranges(head,1)[1]<.3&&ranges(panelRow,1)[1]===ranges(head,1)[1],'panel extends the one housing with the same width');
    assert.ok(ranges(panelRow,2)[1]>ranges(head,2)[0],'one contiguous body, not a row of heads');
});
test('four independent movement phases in one compact housing; no aggregate green or red when mixed',()=>{
    const s=[signal('left',true,-1),signal('straight',false,0),signal('right',true,1),signal('u',false,2)];
    const b=buildSignalInstances(s,[approach('lane',['left','straight','right','u'])]);
    assert.equal(b.mast.length,8);assert.equal(b.gantryMast.length,0);assert.equal(b.head.length,8);
    one(b,'red',PALETTE.inactive);one(b,'green',PALETTE.inactive);one(b,'amber',PALETTE.amberInactive);
    assert.equal(b.stopLine.length,8);assert.equal(b.crossarm.length,0);assert.equal(b.panelRow.length,16);assert.equal(b.directionCell.length,32);
    one(b,'left',PALETTE.green);one(b,'straight',PALETTE.red);one(b,'right',PALETTE.green);one(b,'uTurn',PALETTE.red);
    const center=records(b.head)[0],cells=records(b.directionCell);
    assert.ok(cells.every(c=>Math.abs(c[1]-center[1])<.15&&c[0]===center[0]));
    assert.equal(new Set(cells.map(c=>c[2])).size,2);
});
test('unanimous phases use the same one conventional signal, and neutral direction labels',()=>{
    const a=approach('lane',['left','straight','right','u']);
    const s=[signal('left',true,-1),signal('straight',true,0),signal('right',true,1),signal('u',true,2)];
    const green=buildSignalInstances(s,[a]),red=buildSignalInstances(s.map(([id,x])=>[id,{...x,green:false}]),[a]);
    one(green,'green',PALETTE.green);one(green,'red',PALETTE.inactive);
    one(red,'red',PALETTE.red);one(red,'green',PALETTE.inactive);
    for(const b of [green,red]){
        one(b,'amber',PALETTE.amberInactive);assert.equal(b.head.length,8);assert.equal(glyphs(b).length,4);
        assert.ok(glyphs(b).every(([,r])=>hasColor(r,PALETTE.directionLabel)));
    }
    assert.deepEqual(green.head,red.head);assert.deepEqual(green.panelRow,red.panelRow);
    const mixed=buildSignalInstances(s.map(([id,x],i)=>[id,{...x,green:i%2===0}]),[a]);
    assert.deepEqual(mixed.head,green.head);assert.deepEqual(mixed.panelRow,green.panelRow);
    assert.equal(records(mixed.green).filter(r=>hasColor(r,PALETTE.green)).length,0);
    assert.equal(records(mixed.red).filter(r=>hasColor(r,PALETTE.red)).length,0);
});
test('single known movement gets a conventional one-head signal without an extra matrix',()=>{
    const b=buildSignalInstances([signal('only',true,0)],[approach('lane',['only'])]);
    assert.equal(b.head.length,8);assert.equal(b.mast.length,8);one(b,'green',PALETTE.green);
    one(b,'red',PALETTE.inactive);one(b,'amber',PALETTE.amberInactive);
    assert.equal(b.panelRow.length,0);assert.equal(glyphs(b).length,0);
});
test('an incomplete known lane never reports a common green/red or invents the missing direction',()=>{
    const b=buildSignalInstances([signal('left',true,-1),signal('right',true,1)],[approach('lane',['left','straight','right','u'])]);
    assert.equal(b.head.length,8);one(b,'green',PALETTE.inactive);one(b,'red',PALETTE.inactive);
    assert.equal(b.directionCell.length/8,4);assert.equal(glyphs(b).length,2);
    assert.ok(glyphs(b).every(([,r])=>hasColor(r,PALETTE.green)));
    assert.equal(b.straight.length,0);assert.equal(b.uTurn.length,0);
});
test('distant fallback positions, invalid states and duplicate native IDs remain separate and safe',()=>{
    const oneSignal=signal('one',true,0,[0,0]);
    const b=buildSignalInstances([oneSignal,oneSignal,signal('two',false,0,[0,100]),['invalid',{entry:[0,0],direction:[1,0],movement:0,green:null}]]);
    assert.equal(b.mast.length,16);assert.equal(b.head.length,16);
    assert.ok(Math.abs(records(b.mast)[0][1]-records(b.mast)[1][1])>95);
    assert.equal(b.stopLine.length,0);
    assert.ok(records(b.green).every(r=>hasColor(r,PALETTE.inactive)));
    assert.ok(records(b.red).every(r=>hasColor(r,PALETTE.inactive)));
    assert.equal(glyphs(b).length,2);
});
test('stop bars remain distinct per marked physical lane and are never painted on gravel',()=>{
    const gravel=signal('gravel',true,0);gravel[1].marked=false;
    assert.equal(buildSignalInstances([gravel],[approach('gravel-lane',['gravel'],[0,0],[1,0],false)]).stopLine.length,0);
    const b=buildSignalInstances([signal('a',true,0,[10,20]),signal('b',false,1,[10,23])],[approach('lane-a',['a'],[10,20]),approach('lane-b',['b'],[10,23])]);
    assert.equal(b.stopLine.length,16);assert.deepEqual(records(b.stopLine)[0].slice(0,5),[10,20,0,1,0]);
    const xs=coords(stopLine,0),ys=coords(stopLine,1);
    assert.ok(xs.every(x=>x<0));assert.ok(Math.max(...xs)-Math.min(...xs)<.4);
    assert.ok(Math.max(...ys)-Math.min(...ys)>2.8&&Math.max(...ys)-Math.min(...ys)<3.12);
});
test('skewed per-turn native tangents align the one housing towards the physical incoming lane',()=>{
    const s=[signal('left',true,-1,[0,0],[.85,.53]),signal('straight',false,0),signal('right',true,1,[0,0],[.86,-.51])];
    const a=approach('physical-lane',['left','straight','right'],[0,0],[1,0]);
    const b=buildSignalInstances(s,[a,a]);
    assert.deepEqual(records(b.stopLine).map(r=>r.slice(0,5)),[[0,0,0,1,0]]);
    assert.equal(b.mast.length,8);assert.equal(b.head.length,8);
    assert.ok(records(b.head).every(p=>Math.abs(p[0]+.8)<1e-5&&p[3]===1&&p[4]===0));
    one(b,'left',PALETTE.green);one(b,'straight',PALETTE.red);one(b,'right',PALETTE.green);
    assert.equal(buildSignalInstances(s,[]).stopLine.length,0);
});
test('adjacent real lanes have a shared gantry but exactly one compact housing per native lane',()=>{
    const a=signal('first',true,0,[0,0]),b=signal('second',false,0,[0,-3.12],[.8,-.6]);
    const batch=buildSignalInstances([a,b],[approach('lane-one',['first'],[0,0]),approach('lane-two',['second'],[0,-3.12])]);
    assert.equal(batch.stopLine.length,16);assert.equal(batch.mast.length,0);assert.equal(batch.gantryMast.length,8);
    assert.ok(records(batch.gantryMast).every(r=>r[1]<-5.5));
    const heads=records(batch.head);assert.equal(heads.length,2);
    assert.ok(heads.every(r=>r[3]===1&&r[4]===0&&Math.abs(r[2]-2.60)<1e-5));
    assert.ok(heads.some(r=>Math.abs(r[1])<1e-5));assert.ok(heads.some(r=>Math.abs(r[1]+3.12)<1e-5));
    assert.equal(records(batch.green).filter(r=>hasColor(r,PALETTE.green)).length,1);
    assert.equal(records(batch.red).filter(r=>hasColor(r,PALETTE.red)).length,1);
});
test('grade levels never share a support and each native elevation is preserved',()=>{
    const pos=[10000,10000],second=[10000,9996.88];
    const s=[signal('low',true,0,pos,[1,0],0),signal('top',false,0,pos,[1,0],6),signal('next',true,1,second,[1,0],6)];
    const ap=[approach('one',['low'],pos,[1,0],true,0),approach('two',['top'],pos,[1,0],true,6),approach('three',['next'],second,[1,0],true,6)];
    const b=buildSignalInstances(s,ap);
    assert.equal(b.stopLine.length,8);assert.equal(b.structureStopLine.length,16);
    assert.equal(b.mast.length,8);assert.equal(b.gantryMast.length,8);
    assert.equal(records(b.mast)[0][2],0);assert.equal(records(b.gantryMast)[0][2],6);
    assert.ok(records(b.head).some(r=>r[2]===0));assert.ok(records(b.head).some(r=>Math.abs(r[2]-8.60)<1e-5));
});
test('more than four connector states extend the same casing and leave real overhead clearance',()=>{
    const s=Array.from({length:7},(_,i)=>signal('a'+i,i%2===0,i%4-1));
    s.push(signal('b',false,0,[0,-3.12]));
    const ap=[approach('a',s.slice(0,7).map(x=>x[0])),approach('b',['b'],[0,-3.12])];
    const b=buildSignalInstances(s,ap);
    assert.equal(b.gantryMast.length,8);assert.equal(b.mastExtension.length,16);
    assert.equal(b.head.length,16);assert.equal(b.panelRow.length/8,4);
    assert.equal(glyphs(b).filter(([,r])=>hasColor(r,PALETTE.green)).length,4);
    assert.equal(glyphs(b).filter(([,r])=>hasColor(r,PALETTE.red)).length,3);
    assert.equal(records(b.red).filter(r=>hasColor(r,PALETTE.red)).length,1);
    const low=Math.min(...records(b.panelRow).map(r=>r[2]+ranges(panelRow,2)[0]));
    assert.ok(low>=5.299,'actual overhead clearance: '+low);
});

