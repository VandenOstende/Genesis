/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const {config,createManager}=require('./city-manager/manager');
const root=path.resolve(__dirname,'..'),fixture=fs.mkdtempSync(path.join(root,'target','focus-e2e-'));
const runtime=process.env.CITYBOUND_TEST_MANAGER_RUNTIME||path.join(root,'target',process.env.CITYBOUND_FOCUS_BASELINE==='1'?'manager-runtime-v12-genesis-alpha-1':'manager-runtime-v12-genesis-alpha-2');
const cfg=config({...process.env,CITYBOUND_MANAGER_HOST:'127.0.0.62',CITYBOUND_MANAGER_PORT:'13163',CITYBOUND_GAME_PORT:'13162',CITYBOUND_RUNTIME:runtime,CITYBOUND_SAVE_SCHEMA:'citybound-save-schema-12-mobility-grade-separated',CITYBOUND_MANAGED_SAVES:path.join(fixture,'cities')});
(async()=>{
 const manager=createManager(cfg);await new Promise((resolve,reject)=>{manager.server.once('error',reject);manager.server.listen(cfg.port,cfg.host,resolve);});
 let browser;
 try{
  browser=await chromium.launch({headless:true,executablePath:process.env.CITYBOUND_BROWSER_PATH,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  const page=await browser.newPage({viewport:{width:1500,height:900}}),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(cfg.origin+'/');await page.locator('#page-credits').waitFor();
  await page.locator('[data-section=settings]').click();await page.locator('#graphics-preset').selectOption('performance');
  await page.locator('#new-world').click();await page.locator('#city-name').fill('Focus verification');await page.locator('#new-form button[type=submit]').click();
  await page.locator('#game').waitFor({state:'visible',timeout:45000});
  const game=page.frameLocator('#game-frame');await game.locator('#roads').waitFor({timeout:30000});
  const f=page.frames().find(x=>x.url().startsWith(cfg.gameUrl));await f.waitForFunction(()=>window.cbReactApp?.state?.time?.time?.[0]>0);
  await f.evaluate(()=>document.querySelector('.window.menu .close-window')?.click());
  const state=()=>f.evaluate(()=>{let c=cbReactApp.state.camera;return {heading:c.heading,pitch:c.pitch,distance:c.distance,target:[...c.target],rotating:c.rotating,panning:c.panning,keyboard:{...c.keyboardPanning},last:c.lastMousePos};});
  const stable=async(before)=>{await page.waitForTimeout(300);const after=await state();for(const k of ['heading','pitch','distance','target'])assert.deepEqual(after[k],before[k],k+' moved');assert.equal(after.rotating,false);assert.equal(after.panning,false);assert.deepEqual(after.keyboard,{x:0,y:0});};
  // Focus the actual game frame and press Alt, then miss keyup as Windows changes app.
  await page.mouse.click(780,480);await f.evaluate(()=>window.focus());await page.keyboard.down('Alt');await f.waitForFunction(()=>cbReactApp.state.camera.rotating===true);
  await f.evaluate(()=>window.dispatchEvent(new Event('blur')));
  let after=await state();console.log('After Alt keydown then blur, no keyup:',JSON.stringify(after));
  if(process.env.CITYBOUND_FOCUS_BASELINE==='1'){assert.equal(after.rotating,true,'baseline must exhibit stuck Alt');console.log('REPRODUCED baseline sticky modifier',fixture);await page.keyboard.up('Alt');return;}
  assert.equal(after.rotating,false);
  // Release occurs outside game: return with no held keys; synthetic keyup below cleans Playwright state only.
  await page.keyboard.up('Alt');let before=await state();await page.mouse.move(840,510);await stable(before);
  await page.mouse.wheel(0,100);await page.waitForTimeout(300);after=await state();assert.equal(after.heading,before.heading);assert.equal(after.pitch,before.pitch);assert.notEqual(after.distance,before.distance);
  console.log('PASS Alt+blur: no jump, wheel zoom normal');
  // Keyboard arrow/Shift and parent message, as when focus goes to another window or launcher.
  await page.keyboard.down('ArrowUp');await f.waitForFunction(()=>cbReactApp.state.camera.keyboardPanning.y===1);
  await page.evaluate(()=>window.dispatchEvent(new Event('genesis-host-deactivated')));
  await f.waitForFunction(()=>cbReactApp.state.camera.keyboardPanning.y===0);before=await state();await stable(before);await page.keyboard.up('ArrowUp');
  await page.keyboard.down('Shift');await f.waitForFunction(()=>cbReactApp.state.camera.panning===true);await f.evaluate(()=>window.dispatchEvent(new Event('blur')));await f.waitForFunction(()=>!cbReactApp.state.camera.panning);await page.keyboard.up('Shift');before=await state();await page.mouse.move(900,510);await stable(before);
  console.log('PASS actual frame parent blur/host signal and keyboard lost-release');
  // Drag interrupted: release outside and first return motion must not rotate/pan.
  for(const button of ['right','middle']){
    await page.mouse.move(790,480);await page.mouse.down({button});await page.mouse.move(815,490);await page.waitForTimeout(100);
    await f.evaluate(()=>window.dispatchEvent(new Event('blur')));await page.mouse.up({button});before=await state();await page.mouse.move(870,530);await stable(before);
    await page.mouse.move(790,480);await page.mouse.down({button});await page.mouse.move(825,510);await page.mouse.up({button});await page.waitForTimeout(200);after=await state();assert.notDeepEqual(button==='right'?after.heading:after.target,button==='right'?before.heading:before.target);
  }
  console.log('PASS interrupted right and middle drag, next normal drag works');
  await page.screenshot({path:path.join(fixture,'genesis-focus-recovered.png')});
  await page.locator('#show-menu').click();await page.locator('#save-exit').click();await page.waitForFunction(()=>document.querySelector('.save-row small')?.textContent?.startsWith('Saved'),null,{timeout:45000});
  assert.deepEqual(errors,[]);assert.ok(manager.state().saves[0].savedAt);
  console.log('PASS real clean save after input focus tests',fixture);
 }finally{if(browser)await browser.close();await manager.stopCity();await new Promise(r=>manager.server.close(r));}
})().catch(e=>{console.error(e);process.exitCode=1;});
