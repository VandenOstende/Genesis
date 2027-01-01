// SPDX-License-Identifier: AGPL-3.0-only
'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const schema=require('../cb_browser_ui/src/settingsSchema');
const {readSetting}=require('../cb_browser_ui/src/settingsStorage');
const {effectiveScale,FramePacer,thinInstances}=require('../cb_browser_ui/src/graphicsPerformance');
const specs=schema.getSpecs('Win32'),defaults=schema.settings(null,specs);
test('all four presets alter actual settings, preserve unrelated preferences and overlay',()=>{
  let original=schema.settings({camera:{mousePanKey:{key:'q'}},rendering:{fpsOverlay:true}},specs);
  for(const name of Object.keys(schema.graphicsPresets)){
    const v=schema.applyGraphicsPreset(original,name,specs);
    assert.equal(schema.graphicsPreset(v.rendering),name);
    assert.equal(v.camera.mousePanKey.key,'q');assert.equal(v.rendering.fpsOverlay,true);
  }
  assert.equal(schema.graphicsPreset({...defaults.rendering,retinaFactor:.9}),'custom');
  assert.equal(schema.graphicsPreset(defaults.rendering),'ultra');
});
test('unknown graphics values rejected and older preferences preserved',()=>{
  const v=schema.settings({rendering:{retinaFactor:1.7,fpsLimit:'999',vegetationDetail:'broken'}},specs);
  assert.equal(v.rendering.retinaFactor,1.7);assert.equal(v.rendering.fpsLimit,'unlimited');assert.equal(v.rendering.vegetationDetail,'full');
  assert.equal(readSetting({getItem:()=>'"bad"'},'x',specs.rendering.fpsLimit),'unlimited');
  assert.equal(schema.liveSettings({rendering:{fpsLimit:'30'}},defaults,specs).rendering.fpsLimit,'30');
});
test('render resolution changes actual pixel budget with a safety cap',()=>{
  assert.equal(effectiveScale(.7,1920,1080),.7);
  assert.equal(effectiveScale(2,1920,1080),2);
  assert.ok(effectiveScale(4,3840,2160)*3840*effectiveScale(4,3840,2160)*2160<=16000001);
  assert.ok(effectiveScale(4,10000,300)<1);
});
test('render frame pacer really limits draws, independent of input tick calls',()=>{
  for(const hz of [60,144]){
    for(const limit of ['30','60','120','unlimited']){
      const p=new FramePacer();let frames=0,ticks=0;
      for(let i=0;i<hz*10;i++){ticks++;if(p.allow(i*1000/hz,limit))frames++;}
      assert.equal(ticks,hz*10);
      const target=limit==='unlimited'?hz:Math.min(hz,+limit);
      assert.ok(Math.abs(frames-target*10)<=2,JSON.stringify({hz,limit,frames,target}));
    }
  }
});
test('vegetation density is stable by position, complete records, matching trunk/canopy',()=>{
 const make=(offset)=>Float32Array.from(Array.from({length:1024},(_,i)=>[i*1.1,(i%31)*3.1,offset,1,0,.2,.3,.4]).flat());
 const a=make(0),b=make(2);
 for(const d of ['half','quarter']){
   const x=thinInstances(a,d),y=thinInstances(b,d);assert.equal(x.length,y.length);assert.equal(x.length%8,0);
   assert.ok(x.length>0&&x.length<a.length);
   for(let i=0;i<x.length;i+=8){assert.equal(x[i],y[i]);assert.equal(x[i+1],y[i+1]);}
 }
 assert.equal(thinInstances(a,'full'),a);assert.equal(thinInstances(a,'off').length,0);
});