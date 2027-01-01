/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const root=path.join(__dirname,'..'),dir=path.join(root,'cb_browser_ui','src','planning_browser');
const {CATEGORIES,isPlotted,plotContext,grouped,settledPlots}=require(path.join(dir,'plots.js'));
const catalogue=JSON.parse(fs.readFileSync(path.join(root,'cb_simulation','src','land_use','buildings','plotted.json'),'utf8'));
const context={};vm.runInNewContext(fs.readFileSync(path.join(dir,'directTransaction.js'),'utf8').replace('export class DirectTransaction','globalThis.DirectTransaction=class DirectTransaction'),context);
const building=(x,y,style={Plotted:1})=>({Building:{building_style:style,lot:{original_area:{primitives:[{boundary:{points:[[x,y],[x+20,y]]}}]}}}});
const road={Road:{vertical:'Ground',path:{corners:[{position:[0,0]},{position:[100,0]}]}}};

test('the list shows every building once, in named groups',()=>{
    let shown=0;
    for(const [category] of CATEGORIES)for(const [group,list] of grouped(catalogue.buildings,category)){assert.match(group,/^[A-Z]/);shown+=list.length;}
    assert.equal(shown,catalogue.buildings.length);
    assert.equal(new Set(catalogue.buildings.map(b=>b.number)).size,catalogue.buildings.length);
});
test('every material in the simulation has a color and a layer',()=>{
    const source=fs.readFileSync(path.join(root,'cb_simulation/src/land_use/buildings/architecture/materials_and_props.rs'),'utf8');
    const names=source.split('ALL_MATERIALS')[1].split('];')[0].match(/BuildingMaterial::\w+/g).map(m=>m.slice(18));
    const colors=fs.readFileSync(path.join(root,'cb_browser_ui/src/colors.js'),'utf8'),layers=fs.readFileSync(path.join(root,'cb_browser_ui/src/land_use_browser/LandUse.js'),'utf8');
    for(const name of names){assert.ok(colors.includes('\n    '+name+': ['),name);assert.ok(layers.includes('"'+name+'"'),name);}
});
test('only what can be in the way is passed on',()=>{
    const master={road:[{intent:road}],near:[{intent:building(50,0,'FamilyHouse')}],far:[{intent:building(900,0)}],zone:[{intent:{Zone:{}}}],plant:[{intent:{Plant:{}}}],gone:[{intent:'Bulldozed'}]};
    assert.deepEqual(plotContext(master,[0,0]).map(([id])=>id),['road','near']);
    assert.deepEqual(plotContext(master).map(([id])=>id),['road','near','far']);
});
test('undo follows what is really on the map',()=>{
    const built={id:'a',before:null},removed={id:'a',before:building(0,0)};
    assert.ok(isPlotted(building(0,0))&&!isPlotted(building(0,0,'Field'))&&!isPlotted('Bulldozed'));
    assert.deepEqual(settledPlots([built],{}),[]);
    assert.deepEqual(settledPlots([built],{a:[{intent:building(0,0)}]}),[built]);
    assert.deepEqual(settledPlots([removed,built],{a:[{intent:'Bulldozed'}]}),[removed]);
});
test('construction gives the reason of the simulation',()=>{
    const api={plot_refused:(id,intent,all)=>all.length?'A road is in the way':null,plot_blocking:()=>'Town hall',road_shape_validation:()=>true,bulldozer_area:()=>({})};
    const tx=new context.DirectTransaction(api,()=>'p',()=>{},()=>{});
    tx.master={};assert.equal(tx.valid(building(0,0),'n'),true);assert.equal(tx.valid(road,'r'),true);
    tx.master={r:[{intent:road},'s']};assert.equal(tx.valid(building(0,0),'n'),false);assert.equal(tx.reason,'A road is in the way');
    tx.master={h:[{intent:building(0,0)},'s']};assert.equal(tx.valid(road,'r'),false);assert.equal(tx.reason,'This road would run through the town hall.');
    assert.equal(tx.valid('Bulldozed','h'),true);
});
