/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs');const path=require('node:path');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const {config,createManager}=require('./city-manager/manager');
const {getSpecs,settings,keysDiffer,liveSettings,validKey}=require('../cb_browser_ui/src/settingsSchema');
const root=path.resolve(__dirname,'..'),fixture=fs.mkdtempSync(path.join(root,'target','menu-e2e-'));
const schema=getSpecs('Win32'),defaults=settings(null,schema);
assert.equal(Object.values(schema).reduce((n,g)=>n+Object.keys(g).length,0),24);
assert.equal(getSpecs('MacIntel').planning.implementProjectKey,undefined);
assert.ok(validKey('ctrl+shift+z'));assert.ok(validKey(''));assert.ok(!validKey('ctrl+weirdkey'));
const sanitized=settings({camera:{zoomSensitivity:300,mousePanKey:{key:'garbage'},scrollingPans:'true',unknown:'value'},unknown:{x:'y'}},schema);
assert.equal(sanitized.camera.zoomSensitivity,0.3);assert.equal(sanitized.camera.mousePanKey.key,'shift');
assert.equal(sanitized.camera.scrollingPans,false);assert.equal(sanitized.camera.unknown,undefined);assert.equal(sanitized.unknown,undefined);
const changed=settings({camera:{zoomSensitivity:1.5,mousePanKey:{key:'x'}}},schema,defaults);
assert.ok(keysDiffer(changed,defaults,schema));assert.equal(liveSettings(changed,defaults,schema).camera.zoomSensitivity,1.5);assert.equal(liveSettings(changed,defaults,schema).camera.mousePanKey.key,'shift');
const cfg=config({...process.env,GENESIS_MANAGER_HOST:'127.0.0.32',GENESIS_MANAGER_PORT:'1261',GENESIS_GAME_PORT:'1260',GENESIS_MANAGED_SAVES:path.join(fixture,'cities'),GENESIS_RUNTIME:process.env.GENESIS_TEST_MANAGER_RUNTIME||path.join(root,'target','manager-runtime')});
async function run(){
 const manager=createManager(cfg);await new Promise((resolve,reject)=>{manager.server.once('error',reject);manager.server.listen(cfg.port,cfg.host,resolve);});
 let browser;
 try{
  browser=await chromium.launch({headless:true,executablePath:process.env.GENESIS_BROWSER_PATH});
  const page=await browser.newPage({viewport:{width:1920,height:1080}});
  const reveal=async(section,selector)=>{
     const control=page.locator(selector),next=page.locator('#page-'+section+' .fit-pager button').last();
     for(let i=0;i<30&&!await control.isVisible()&&await next.isVisible()&&!await next.isDisabled();i++){await next.click();await page.waitForTimeout(100);}
     return control;
  };
  const getSetting=async selector=>{
     const control=page.locator(selector),pager=page.locator('#page-settings .fit-pager');
     const category=await control.evaluate(el=>el.closest('.settings-group').dataset.category);await page.locator('[data-settings-category='+category+']').click();await page.waitForTimeout(140);
     if(await control.isVisible())return control;
     for(let i=0;i<30&&await pager.isVisible()&&!await pager.locator('button').first().isDisabled();i++){await pager.locator('button').first().click();await page.waitForTimeout(100);}
     for(let i=0;i<30&&!await control.isVisible()&&await pager.isVisible()&&!await pager.locator('button').last().isDisabled();i++){await pager.locator('button').last().click();await page.waitForTimeout(100);}
     assert.ok(await control.isVisible(),'Reachable setting '+selector);return control;
  };
  const errors=[];const extras=[];page.on('pageerror',e=>{errors.push(e.message);console.log('PAGE ERROR '+e.message);});page.on('request',req=>{if(!req.url().startsWith(cfg.origin)&&!req.url().startsWith(cfg.gameUrl)&&!req.url().startsWith('data:')&&!req.url().startsWith('blob:'))extras.push(req.url());});
  await page.goto(cfg.origin+'/');await page.locator('#page-credits').waitFor({state:'visible'});assert.equal(await page.locator('[data-section=credits]').getAttribute('aria-pressed'),'true');await page.locator('[data-section=saves]').click();await page.getByText('No savegames yet',{exact:true}).waitFor();await page.screenshot({path:path.join(fixture,'01-main-menu.png')});
  await page.locator('#open-settings').click();assert.equal(await page.locator('#settings-fields .settings-row').count(),26);
  await (await getSetting('#setting-camera-zoomSensitivity')).fill('1.4');await (await getSetting('#setting-camera-zoomSensitivity')).press('Tab');
  await (await getSetting('#setting-camera-mousePanKey')).fill('x');await (await getSetting('#setting-camera-mousePanKey')).press('Tab');
  await (await getSetting('#setting-rendering-retinaFactor')).fill('1.7');await (await getSetting('#setting-rendering-retinaFactor')).press('Tab');
  await page.locator('#open-settings').focus();await page.waitForTimeout(100);await page.screenshot({path:path.join(fixture,'02-settings.png')});
  await page.reload();await page.locator('#open-settings').click();assert.equal(await (await getSetting('#setting-camera-zoomSensitivity')).inputValue(),'1.4');assert.equal(await (await getSetting('#setting-camera-mousePanKey')).inputValue(),'x');assert.equal(await (await getSetting('#setting-rendering-retinaFactor')).inputValue(),'1.7');
  for(const name of ['tutorial','about','credits']){await page.locator('[data-section='+name+']').click();await page.locator('#page-'+name).waitFor();await page.screenshot({path:path.join(fixture,'03-'+name+'.png')});}
  assert.ok(await page.getByText('Kevin Vanden Ostende',{exact:true}).isVisible());assert.ok(await page.getByText('PROJECT OWNER',{exact:true}).isVisible());assert.equal(await page.locator('#page-credits a[href*=patreon]').count(),0);assert.equal(await page.locator('#page-credits .city-chips').count(),0);
  assert.deepEqual(extras,[],'No outbound requests before opt-in');
  const denied=await fetch(cfg.origin+'/api/github-status',{method:'POST',headers:{Origin:'https://example.com','X-Genesis-Token':manager.token}});assert.equal(denied.status,403);
  await page.route('**/api/github-status',route=>route.fulfill({status:200,contentType:'application/json',body:JSON.stringify({repository:'VandenOstende/Genesis',release:{tag:'test-fixture'},milestone:{title:'Fixture milestone',todo:2,done:3}})}));
  await page.locator('[data-section=about]').click();await (await reveal('about','#github-check')).click();await page.getByText('Latest published release: test-fixture',{exact:true}).waitFor({state:'attached'});assert.equal(await page.getByText('TODO: 2 • DONE: 3',{exact:true}).count(),1);await page.unroute('**/api/github-status');
  for(const [w,h]of [[1280,720],[800,720]]){await page.setViewportSize({width:w,height:h});for(const name of ['saves','settings','tutorial','about','credits']){await page.locator('[data-section='+name+']').click();assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth),true);}}
  await page.setViewportSize({width:1920,height:1080});await page.locator('#new-world').click();await page.locator('#city-name').fill('Settings test city');await page.locator('#new-form button[type=submit]').click();
  await page.locator('#game').waitFor({state:'visible',timeout:45000});
  const game=page.frameLocator('#game-frame');await game.locator('#roads').waitFor({timeout:30000});
  const findFrame=()=>page.frames().find(f=>f.url().startsWith(cfg.gameUrl));
  let f=findFrame();assert.ok(f);
  await f.waitForFunction(()=>window.cbReactApp&&window.cbManagedMainMenu===true&&window.cbReactApp.state.time.time[0]>0);
  assert.equal(await game.locator('#menu-toolbar').count(),0);assert.equal(await game.locator('.window.menu').count(),0);
  let live=await f.evaluate(()=>window.cbReactApp.state.settings);assert.equal(live.camera.zoomSensitivity,1.4);assert.equal(live.camera.mousePanKey.key,'x');assert.equal(live.rendering.retinaFactor,1.7);
  await f.evaluate(()=>window.dispatchEvent(new MessageEvent('message',{source:window.parent,origin:'https://evil.example',data:{channel:'genesis-settings-v1',type:'update',values:{camera:{zoomSensitivity:9}}}})));
  assert.equal(await f.evaluate(()=>window.cbReactApp.state.settings.camera.zoomSensitivity),1.4);
  await page.screenshot({path:path.join(fixture,'04-managed-game-no-overlay.png')});
  await page.locator('#show-menu').click();await page.locator('#open-settings').click();
  await (await getSetting('#setting-camera-zoomSensitivity')).fill('2.5');await (await getSetting('#setting-camera-zoomSensitivity')).press('Tab');
  await page.waitForTimeout(800);console.log('live diagnostic',await page.locator('#settings-status').textContent(),await page.evaluate(()=>JSON.parse(localStorage.getItem('genesis-manager-preferences-v1')).camera.zoomSensitivity),await f.evaluate(()=>({value:window.cbReactApp?.state?.settings?.camera?.zoomSensitivity,stored:localStorage.getItem('cbsettings:camera:zoomSensitivity'),managed:window.cbManagedMainMenu})));await page.locator('#resume').click();await page.waitForTimeout(500);console.log('after resume',await f.evaluate(()=>window.cbReactApp.state.settings.camera.zoomSensitivity));await page.locator('#show-menu').click();await page.locator('#open-settings').click();await f.waitForFunction(()=>window.cbReactApp.state.settings.camera.zoomSensitivity===2.5);
  await (await getSetting('#setting-camera-mousePanKey')).fill('q');await (await getSetting('#setting-camera-mousePanKey')).press('Tab');
  await page.locator('#reconnect-settings').waitFor({state:'visible'});assert.equal(await f.evaluate(()=>window.cbReactApp.state.settings.camera.mousePanKey.key),'x');
  await page.locator('#reconnect-settings').click();await page.locator('#game').waitFor({state:'visible'});
  await game.locator('#roads').waitFor({timeout:30000});
  f=findFrame();console.log('reconnect frame',f?.url());
  await f.waitForFunction(()=>window.cbReactApp?.state?.settings?.camera?.mousePanKey?.key==='q',{},{timeout:30000});
  assert.equal(await game.locator('.window.menu').count(),0);
  const standalone=await browser.newPage({viewport:{width:1280,height:720}});await standalone.goto(cfg.gameUrl);await standalone.locator('#roads').waitFor({timeout:30000});assert.ok(await standalone.locator('#menu-toolbar').isVisible());assert.ok(await standalone.locator('.window.menu').isVisible());await standalone.close();
  await page.locator('#show-menu').click();await page.locator('#save-exit').click();await page.waitForFunction(()=>document.querySelector('.save-row small')?.textContent?.startsWith('Saved'));assert.ok(manager.state().saves[0].savedAt);assert.deepEqual(errors,[]);
  console.log('PASS 24 direct-build settings; persistent pre-game values; origin-specific live synchronization; key reconnect; no managed duplicate; standalone fallback; 3 viewport sizes; all menu pages; GitHub opt-in and simulated response; safe save close. Screenshots:',fixture);
 }finally{if(browser)await browser.close();await manager.stopCity();await new Promise(r=>manager.server.close(r));}
}
run().catch(e=>{console.error(e);process.exitCode=1;});
