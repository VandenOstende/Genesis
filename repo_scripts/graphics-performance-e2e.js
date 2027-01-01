// SPDX-License-Identifier: AGPL-3.0-only
'use strict';
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const {config,createManager}=require('./city-manager/manager');
const {getSpecs,graphicsPresets}=require('../cb_browser_ui/src/settingsSchema');
const root=path.resolve(__dirname,'..'),fixture=fs.mkdtempSync(path.join(root,'target','graphics-e2e-'));
const runtime=path.join(root,'target','manager-runtime-v12-genesis-graphics');
const cfg=config({...process.env,CITYBOUND_MANAGER_HOST:'127.0.0.58',CITYBOUND_MANAGER_PORT:'12847',CITYBOUND_GAME_PORT:'12846',CITYBOUND_RUNTIME:runtime,CITYBOUND_SAVE_SCHEMA:'citybound-save-schema-12-mobility-grade-separated',CITYBOUND_MANAGED_SAVES:path.join(fixture,'cities')});
const srcCity=path.join(root,'target','traffic-dashboard-port','test-city'),id='city-0000000000000000000000a1',city=path.join(cfg.saveRoot,id);
assert.ok(!fs.existsSync(path.join(srcCity,'__cb_unclean')));
assert.equal(fs.readFileSync(path.join(srcCity,'__cb_version.txt'),'utf8').trim(),cfg.schema);
fs.mkdirSync(cfg.saveRoot,{recursive:true});fs.cpSync(srcCity,city,{recursive:true,errorOnExist:true,force:false});fs.mkdirSync(path.join(cfg.saveRoot,'.metadata'),{recursive:true});fs.writeFileSync(path.join(cfg.saveRoot,'.metadata',id+'.json'),JSON.stringify({name:'Graphics test city'}));
async function run(){
 const manager=createManager(cfg);await new Promise((resolve,reject)=>{manager.server.once('error',reject);manager.server.listen(cfg.port,cfg.host,resolve);});
 let browser;
 try{
  browser=await chromium.launch({headless:true,executablePath:process.env.CITYBOUND_BROWSER_PATH,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  const page=await browser.newPage({viewport:{width:1500,height:900}}),errors=[];page.on('pageerror',e=>{errors.push(e.message);console.log('PAGE ERROR',e.message);});
  const frame=()=>page.frames().find(f=>f.url().startsWith(cfg.gameUrl));
  const game=page.frameLocator('#game-frame');
  const settings=async()=>{if(!await page.locator('#main-menu').isVisible())await page.locator('#show-menu').click();await page.locator('[data-section=settings]').click();await page.locator('#graphics-preset').waitFor({state:'visible'});};
  const visibleControl=async selector=>{
     const el=page.locator(selector),panel=page.locator('#page-settings');
     for(let i=0;i<20&&!await el.isVisible();i++){
       const next=panel.locator('.fit-pager button').last();assert.ok(await next.isVisible()&&!await next.isDisabled(),'setting reachable '+selector);await next.click();await page.waitForTimeout(100);
     }
     assert.ok(await el.isVisible(),selector);return el;
  };
  const rendered=async()=>frame().evaluate(()=>{
      const a=window.cbReactApp,s=a.state, r=a.renderer.current, l=r.props.layers;
      const count=mesh=>l.flatMap(x=>x.batches||[]).filter(b=>b.mesh===mesh).reduce((n,b)=>n+(b.instances?.length||0)/8,0);
      const trees=[s.vegetation.trunkMesh,s.vegetation.smallCanopyMesh,s.vegetation.mediumCanopyMesh,s.vegetation.largeCanopyMesh];
      const nativeTrees=['trunkInstances','smallCanopyInstances','mediumCanopyInstances','largeCanopyInstances'].reduce((n,k)=>n+s.vegetation[k].length/8,0);
      const nativeFacade=Object.values(s.landUse.rendering.buildingProps).flatMap(x=>Object.values(x)).reduce((n,v)=>n+v.length/8,0);
      return {settings:s.settings.rendering,canvas:[r.canvasRef.current.width,r.canvasRef.current.height],
          css:[r.props.width,r.props.height],nativeTrees,drawnTrees:trees.reduce((n,m)=>n+(m?count(m):0),0),
          nativeFacade,drawnFacade:Object.values(s.landUse.rendering.propMeshes).reduce((n,m)=>n+count(m),0),
          nativeParked:s.transport.rendering.parkedCarInstances.length/8,drawnCars:count(s.transport.rendering.staticMeshes.car),
          moving:s.transport.rendering.carInstances.length/8,time:s.time.ticks,speed:s.time.speed,drawn:a.graphicsMetrics.drawn,fps:a.graphicsMetrics.fps};
  });
  const switchPreset=async name=>{
     await settings();await page.locator('#graphics-preset').selectOption(name);
     const desired=graphicsPresets[name];console.log('preset selected',name,await page.evaluate(()=>JSON.parse(localStorage.getItem('citybound-manager-preferences-v1')).rendering));
     await page.locator('#resume').click();await frame().waitForFunction(v=>Object.entries(v).every(([k,x])=>window.cbReactApp.state.settings.rendering[k]===x),desired,{timeout:30000});await page.waitForTimeout(700);return rendered();
  };
  await page.goto(cfg.origin+'/');await settings();
  assert.equal(await page.locator('#settings-fields .settings-row').count(),25);
  await page.locator('#graphics-preset').selectOption('balanced');
  await page.reload();await settings();assert.equal(await page.locator('#graphics-preset').inputValue(),'balanced');
  await page.locator('[data-section=saves]').click();await page.locator('#save-list').getByText('Graphics test city',{exact:true}).waitFor();await page.locator('#save-list .save-row button').first().click();
  await page.locator('#game').waitFor({state:'visible',timeout:45000});await game.locator('#roads').waitFor({timeout:30000});
  const f=frame();await f.waitForFunction(()=>window.cbReactApp?.state?.vegetation?.trunkInstances?.length>0&&window.cbReactApp?.state?.transport?.rendering?.parkedCarInstances?.length>0,null,{timeout:30000});
  await f.evaluate(()=>window.cbRustBrowser.set_sim_speed(0));await f.waitForFunction(()=>window.cbReactApp.state.time.speed===0);
  await f.evaluate(()=>window.cbReactApp.boundSetState(s=>window.update(s,{camera:{target:{$set:[-250,0,0]},distance:{$set:460},pitch:{$set:Math.PI*.4},heading:{$set:Math.PI*.5}}})));
  const balanced=await rendered();assert.equal(balanced.settings.retinaFactor,1);console.log('BALANCED',JSON.stringify(balanced));
  assert.ok(balanced.nativeTrees>0&&balanced.nativeParked>0&&balanced.nativeFacade>0);
  const ultra=await switchPreset('ultra');console.log('ULTRA',JSON.stringify(ultra));
  assert.equal(ultra.drawnTrees,ultra.nativeTrees);assert.equal(ultra.drawnFacade,ultra.nativeFacade);assert.equal(ultra.drawnCars,ultra.moving+ultra.nativeParked);
  assert.equal(ultra.canvas[0],Math.floor(ultra.css[0]*2));assert.equal(ultra.canvas[1],Math.floor(ultra.css[1]*2));
  await page.screenshot({path:path.join(fixture,'ultra-actual.png')});
  const perf=await switchPreset('performance');console.log('PERFORMANCE',JSON.stringify(perf));
  assert.equal(perf.nativeTrees,ultra.nativeTrees);assert.ok(perf.drawnTrees>0&&perf.drawnTrees<perf.nativeTrees/2);
  assert.equal(perf.nativeFacade,ultra.nativeFacade);assert.equal(perf.drawnFacade,0);assert.equal(perf.nativeParked,ultra.nativeParked);assert.equal(perf.drawnCars,perf.moving);
  assert.equal(perf.canvas[0],Math.floor(perf.css[0]*.7));assert.equal(perf.canvas[1],Math.floor(perf.css[1]*.7));
  await page.screenshot({path:path.join(fixture,'performance-actual.png')});
  // Actual renderFrame calls are counted by the application's renderer, not synthetic FPS.
  const first=await rendered(),start=Date.now();await page.waitForTimeout(2200);const final=await rendered(),actualFPS=(final.drawn-first.drawn)*1000/(Date.now()-start);
  assert.ok(actualFPS>0&&actualFPS<=31.5,'Actual capped render rate '+actualFPS);console.log('PASS actual frame cap',actualFPS,'FPS');
  const high=await switchPreset('high');assert.equal(high.drawnTrees,high.nativeTrees);assert.equal(high.canvas[0],Math.floor(high.css[0]*1.5));
  await settings();await (await visibleControl('#setting-rendering-fpsLimit')).selectOption('120');assert.equal(await page.locator('#graphics-preset').inputValue(),'custom');
  await (await visibleControl('#setting-rendering-fpsOverlay')).selectOption('true');
  await (await visibleControl('#setting-rendering-vegetationDetail')).selectOption('off');
  await page.screenshot({path:path.join(fixture,'graphics-settings.png')});
  await page.locator('#resume').click();await f.waitForFunction(()=>window.cbReactApp.state.settings.rendering.vegetationDetail==='off'&&window.cbReactApp.state.settings.rendering.fpsOverlay===true);
  await game.locator('.genesis-performance-hud').waitFor();await f.waitForFunction(()=>/\d+ FPS \| \d+ x \d+/.test(document.querySelector('.genesis-performance-hud')?.textContent||''));
  const custom=await rendered();assert.equal(custom.drawnTrees,0);assert.equal(custom.nativeTrees,ultra.nativeTrees);await page.screenshot({path:path.join(fixture,'custom-overlay.png')});
  await settings();await page.locator('#graphics-preset').selectOption('balanced');
  await page.locator('#resume').click();await f.waitForFunction(()=>window.cbReactApp.state.settings.rendering.vegetationDetail==='half');
  const again=await rendered();assert.equal(again.nativeParked,ultra.nativeParked);assert.equal(again.nativeFacade,ultra.nativeFacade);
  await settings();await page.locator('#save-exit').click();await page.waitForFunction(()=>!document.querySelector('#page-saves').hidden||document.querySelector('#game').hidden,null,{timeout:45000});
  await page.waitForFunction(()=>document.querySelector('#save-list .save-row')?.innerText.includes('Saved'),null,{timeout:45000});
  assert.ok(!fs.existsSync(path.join(city,'__cb_unclean')));assert.deepEqual(errors,[]);
  console.log('PASS graphics presets, live real canvas+layers, pause unchanged, FPS overlay, individual controls, persistence, no page errors, clean save',fixture);
 }finally{if(browser)await browser.close();await manager.stopCity();await new Promise(resolve=>manager.server.close(resolve));}
}
run().catch(e=>{console.error(e);process.exitCode=1;});