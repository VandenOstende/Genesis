// SPDX-License-Identifier: AGPL-3.0-only
'use strict';
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const {config,createManager}=require('./city-manager/manager');
const root=path.resolve(__dirname,'..'),fixture=fs.mkdtempSync(path.join(root,'target','alpha-version-e2e-'));
const runtime=process.env.CITYBOUND_TEST_MANAGER_RUNTIME||path.join(root,'target','manager-runtime-v12-genesis-alpha-2');
const release=JSON.parse(fs.readFileSync(path.join(runtime,'cb_browser_ui','dist','genesis-release.json'),'utf8'));
assert.deepEqual(release,JSON.parse(fs.readFileSync(path.join(root,'GENESIS_VERSION.json'),'utf8')));
const cfg=config({...process.env,CITYBOUND_MANAGER_HOST:'127.0.0.61',CITYBOUND_MANAGER_PORT:'13161',CITYBOUND_GAME_PORT:'13160',CITYBOUND_RUNTIME:runtime,CITYBOUND_SAVE_SCHEMA:'citybound-save-schema-12-mobility-grade-separated',CITYBOUND_MANAGED_SAVES:path.join(fixture,'cities')});
(async()=>{
 const manager=createManager(cfg);await new Promise((resolve,reject)=>{manager.server.once('error',reject);manager.server.listen(cfg.port,cfg.host,resolve);});
 let browser;
 try{
  browser=await chromium.launch({headless:true,executablePath:process.env.CITYBOUND_BROWSER_PATH,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  const page=await browser.newPage({viewport:{width:1500,height:900}}),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(cfg.origin+'/');await page.locator('#page-credits').waitFor();
  await page.locator('[data-section=about]').click();await page.waitForFunction(v=>document.querySelector('#local-version')?.textContent==='v'+v,release.version);
  assert.equal(manager.state().releaseVersion,release.version);assert.equal(await page.locator('#header-version').innerText(),'· v'+release.version);
  assert.match(await page.locator('#technical-version').innerText(),/Native build:/);
  await page.screenshot({path:path.join(fixture,'alpha-about.png')});
  await page.locator('[data-section=settings]').click();await page.locator('#graphics-preset').selectOption('balanced');
  await page.locator('#new-world').click();await page.locator('#city-name').fill('Alpha verification');await page.locator('#new-form button[type=submit]').click();
  await page.locator('#game').waitFor({state:'visible',timeout:45000});
  const game=page.frameLocator('#game-frame');await game.locator('#roads').waitFor({timeout:30000});
  const f=page.frames().find(x=>x.url().startsWith(cfg.gameUrl));await f.waitForFunction(()=>window.cbReactApp?.state?.time?.time?.[0]>0);
  assert.equal(await game.locator('#logo').textContent(),'GENESIS');
  assert.match(await game.locator('#alpha-build').innerText(),/ALPHA BUILD.*NOT FINAL/);
  assert.equal(await game.locator('#version').textContent(),'v'+release.version);
  assert.equal(await f.evaluate(()=>window.genesisReleaseVersion),release.version);
  assert.match(await f.evaluate(()=>window.cbversion),/^817de55/);
  for(const [w,h] of [[1500,900],[1280,720],[360,440]]){
    await page.setViewportSize({width:w,height:h});await page.waitForTimeout(300);
    const rects=await f.evaluate(()=>['logo','alpha-build','version'].map(id=>{const b=document.getElementById(id).getBoundingClientRect();return {x:b.x,y:b.y,right:b.right,bottom:b.bottom,width:b.width};}));
    assert(rects[0].bottom<=rects[1].y+1&&rects[1].bottom<=rects[2].y+1);
    for(const b of rects)assert(b.x>=0&&b.y>=0&&b.right<=w&&b.bottom<=h);
    console.log('PASS actual alpha labels and bounds',w,h);
  }
  await page.setViewportSize({width:1500,height:900});await page.waitForTimeout(500);
  await page.screenshot({path:path.join(fixture,'alpha-game.png')});
  await page.screenshot({path:path.join(fixture,'alpha-version-detail.png'),clip:{x:1250,y:0,width:250,height:100}});
  assert.equal(manager.state().active.releaseVersion,release.version);
  await page.locator('#show-menu').click();await page.locator('#save-exit').click();await page.waitForFunction(()=>document.querySelector('.save-row small')?.textContent?.startsWith('Saved'),null,{timeout:45000});
  assert.deepEqual(errors,[]);assert.ok(manager.state().saves[0].savedAt);
  console.log('PASS Alpha version identity and real native clean save',fixture);
 }finally{if(browser)await browser.close();await manager.stopCity();await new Promise(r=>manager.server.close(r));}
})().catch(e=>{console.error(e);process.exitCode=1;});