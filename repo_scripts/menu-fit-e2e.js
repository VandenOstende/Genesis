/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const {config,createManager}=require('./city-manager/manager');
const root=path.resolve(__dirname,'..'),fixture=fs.mkdtempSync(path.join(root,'target','menu-fit-e2e-'));
const cfg=config({...process.env,CITYBOUND_MANAGER_HOST:'127.0.0.57',CITYBOUND_MANAGER_PORT:'12847',CITYBOUND_GAME_PORT:'12846',CITYBOUND_MANAGED_SAVES:path.join(fixture,'cities'),CITYBOUND_SAVE_SCHEMA:'citybound-save-schema-12-mobility-grade-separated',CITYBOUND_RUNTIME:process.env.CITYBOUND_TEST_MANAGER_RUNTIME||path.join(root,'target','manager-runtime-v12-genesis-alpha-2')});
const categories=[['graphics',7],['controls',16],['gameplay',2]];
const sizes=[[1920,1080],[1500,900],[1280,720],[1024,600],[800,720],[600,700],[379,1079],[640,480],[420,520],[360,440]];
(async()=>{
 const manager=createManager(cfg);await new Promise((resolve,reject)=>{manager.server.once('error',reject);manager.server.listen(cfg.port,cfg.host,resolve);});
 let browser;
 try{
  browser=await chromium.launch({headless:true,executablePath:process.env.CITYBOUND_BROWSER_PATH,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  const page=await browser.newPage({viewport:{width:1920,height:1080}}),errors=[];
  page.on('pageerror',e=>errors.push(e.message));
  // Real launcher HTML/CSS/JS with an isolated, synthetic large save list
  // solely to exercise pagination. No actual player saves are read or written.
  const real=manager.state();
  const placeholderSaves=Array.from({length:18},(_,i)=>({id:'city-'+String(i+1).padStart(24,'0'),name:'Test city '+(i+1),status:'ready',createdAt:'2027-01-01T00:00:00Z',savedAt:'2027-01-01T00:01:00Z'}));
    let active=false;
  await page.route('**/api/status',r=>r.fulfill({status:200,contentType:'application/json',body:JSON.stringify({...real,saves:placeholderSaves,active:active?{id:placeholderSaves[0].id,name:'Active test city',ready:true,stopping:false,schema:cfg.schema,gameUrl:cfg.gameUrl}:null})}));
  await page.goto(cfg.origin+'/');await page.locator('#page-credits').waitFor();
  await page.waitForFunction(()=>document.querySelectorAll('#save-list .save-row').length===18);
  const measure=()=>page.evaluate(()=>{
   const root=document.documentElement,body=document.body,viewport={w:innerWidth,h:innerHeight};
   const visible=e=>e&&e.getClientRects().length>0&&!e.closest('[hidden]');
   const rect=e=>{let b=e.getBoundingClientRect();return {x:b.x,y:b.y,right:b.right,bottom:b.bottom,width:b.width,height:b.height};};
   const all=[...document.querySelectorAll('#main-menu header,#main-menu footer,.hero .actions button,.hero .quit-button,.hero .active-actions button,#save-panel,.section-nav button,.settings-tabs button,.fit-pager:not([hidden]) button')].filter(visible);
   const bodies=[...document.querySelectorAll('.detail-scroll,.save-list')].filter(visible);
   return {w:viewport.w,h:viewport.h,ds:[root.scrollWidth,root.scrollHeight,body.scrollWidth,body.scrollHeight],menu:rect(document.getElementById('main-menu')),
      outside:all.filter(e=>{let b=rect(e);return b.x<-.8||b.y<-.8||b.right>innerWidth+.8||b.bottom>innerHeight+.8;}).map(e=>[e.id||e.className,rect(e)]),
      content:bodies.map(e=>({id:e.id||e.closest('section')?.id,client:[e.clientWidth,e.clientHeight],scroll:[e.scrollWidth,e.scrollHeight],pager:!e.nextElementSibling.hidden}))};
  });
  async function check(section,w,h){
    const m=await measure();assert(m.ds[0]<=w+1&&m.ds[1]<=h+1&&m.ds[2]<=w+1&&m.ds[3]<=h+1,JSON.stringify({section,m}));
    assert.equal(m.outside.length,0,JSON.stringify({section,m}));
    for(const c of m.content)assert(c.client[1]>0&&c.scroll[1]<=c.client[1]+2&&c.scroll[0]<=c.client[0]+2,JSON.stringify({section,m}));
    assert.equal(await page.evaluate(()=>window.scrollY),0);
    return m;
  }
  async function selectCategory(category,w,h){await page.locator('[data-settings-category='+category+']').click();await page.waitForTimeout(140);await check('settings '+category,w,h);assert.equal(await page.locator('#settings-fields').getAttribute('data-category'),category);assert.equal(await page.locator('[data-settings-category='+category+']').getAttribute('aria-pressed'),'true');assert.equal(await page.locator('[data-settings-category][aria-pressed=true]').count(),1);assert.equal(await page.locator('.settings-group:not([data-category='+category+']):visible').count(),0);}
  for(const [w,h] of sizes){
   await page.setViewportSize({width:w,height:h});
   for(const section of ['credits','tutorial','about','settings','saves']){
    await page.locator('[data-section='+section+']').click();await page.waitForTimeout(140);await check(section,w,h);
    if((w===379&&h===1079)||(w===1280&&h===720&&section==='credits'))await page.screenshot({path:path.join(fixture,`menu-${w}x${h}-${section}.png`)});
    if(section==='settings')for(const [category] of categories){await selectCategory(category,w,h);if(w===1500||w===360)await page.screenshot({path:path.join(fixture,`settings-${w}x${h}-${category}.png`)});}
   }
   console.log('PASS viewport',w,h);
  }
  // With the user's screenshot-like width, visit every page of actual
  // controls and all 18 synthetic save cards, not just the first screen.
  await page.setViewportSize({width:379,height:1079});
  for(const [section,itemSel,expected,category] of [...categories.map(([c,n])=>['settings','.settings-row',n,c]),['saves','.save-row',18,null]]){
    await page.locator('[data-section='+section+']').click();await page.waitForTimeout(200);
    if(category)await selectCategory(category,379,1079);
    const panel=page.locator('#page-'+section),seen=new Set();let rounds=0;
    for(;;){
      await check(section,379,1079);
      const labels=await panel.locator(itemSel+':visible').allTextContents();labels.forEach(t=>seen.add(t));
      const next=panel.locator('.fit-pager button').last();if(!await next.isVisible()||await next.isDisabled())break;
      assert(++rounds<40);await next.click();await page.waitForTimeout(180);
    }
    assert.equal(seen.size,expected,section+' every item reachable: '+JSON.stringify([...seen]));
    console.log('PASS every',section,category||'',seen.size);
  }
  active=true;await page.waitForTimeout(2100);await page.locator('#active-actions').waitFor();
  for(const [w,h] of sizes){
    await page.setViewportSize({width:w,height:h});
    await page.locator('[data-section=credits]').click();await page.waitForTimeout(150);await check('active credits',w,h);
    await page.locator('[data-section=settings]').click();await page.waitForTimeout(150);await check('active settings',w,h);
    for(const [category] of categories)await selectCategory(category,w,h);
    console.log('PASS active city menu',w,h);
  }
  await page.setViewportSize({width:1500,height:900});await selectCategory('gameplay',1500,900);const finish=page.locator('#setting-planning-finishGestureDistance');await finish.fill('4.5');await finish.press('Tab');await selectCategory('graphics',1500,900);await page.locator('#graphics-preset').selectOption('balanced');await selectCategory('controls',1500,900);const prefs=await page.evaluate(()=>JSON.parse(localStorage.getItem('citybound-manager-preferences-v1')));assert.equal(prefs.planning.finishGestureDistance,4.5);assert.equal(prefs.rendering.retinaFactor,1);await selectCategory('gameplay',1500,900);assert.equal(await finish.inputValue(),'4.5');await page.locator('#reset-settings').click();assert.equal(await finish.inputValue(),'3');await selectCategory('graphics',1500,900);assert.equal(await page.locator('#graphics-preset').inputValue(),'ultra');console.log('PASS category changes and all-settings reset preserve shared preferences');

  // A browser build must not display or mutate host-only startup preferences.
  await selectCategory('graphics',1500,900);
  assert(!await page.locator('#window-mode').isVisible());
  assert.equal(await page.locator('.window-mode-row').getAttribute('data-native-available'),'false');
  await page.evaluate(()=>window.postMessage({channel:'genesis-window-v1',type:'state',fullscreen:true},location.origin));
  await page.waitForTimeout(100);
  assert(!await page.locator('#window-mode').isVisible());
  console.log('PASS browser fallback keeps native display option unavailable');

  // Mock only the native manager bridge, never the game or actual settings.
  // Explicit host state is required: spoofed window messages and malformed
  // host responses must not reveal a working-looking preference.
  await page.addInitScript(()=>{
    if(window.top!==window)return;
    const listeners=[],messages=[];
    const bridge={postMessage(message){messages.push(message);},addEventListener(type,listener){if(type==='message')listeners.push(listener);}};
    Object.defineProperty(window.chrome,'webview',{value:bridge,configurable:true});
    window.hostMock={messages,send(data){for(const handler of listeners)handler({data});}};
  });
  await page.reload();await page.locator('#page-credits').waitFor();
  await page.locator('[data-section=settings]').click();await selectCategory('graphics',1500,900);
  const windowMode=page.locator('#window-mode');
  assert(!await windowMode.isVisible());assert.deepEqual(await page.evaluate(()=>hostMock.messages),[{channel:'genesis-window-v1',type:'get'}]);
  await page.evaluate(()=>{hostMock.send({channel:'incorrect',type:'state',fullscreen:true});hostMock.send({channel:'genesis-window-v1',type:'state',fullscreen:'true'});window.postMessage({channel:'genesis-window-v1',type:'state',fullscreen:true},location.origin);});
  await page.waitForTimeout(150);assert(!await windowMode.isVisible());
  await page.evaluate(()=>hostMock.send({channel:'genesis-window-v1',type:'state',fullscreen:true}));
  await windowMode.waitFor();assert.equal(await windowMode.inputValue(),'fullscreen');
  for(const [w,h] of sizes){await page.setViewportSize({width:w,height:h});await selectCategory('graphics',w,h);await selectCategory('controls',w,h);assert(!await windowMode.isVisible());await selectCategory('gameplay',w,h);assert(!await windowMode.isVisible());}
  // At screenshot-like narrow width all eight actual graphics rows reachable.
  await page.setViewportSize({width:379,height:1079});await selectCategory('graphics',379,1079);
  const nativeRows=new Set();for(let n=0;n<40;n++){await check('native graphics',379,1079);for(const label of await page.locator('#settings-fields .settings-row:visible label').allTextContents())nativeRows.add(label);const next=page.locator('#page-settings .fit-pager button').last();if(!await next.isVisible()||await next.isDisabled())break;await next.click();await page.waitForTimeout(180);}
  assert.equal(nativeRows.size,8);assert(nativeRows.has('Window mode'));
  await page.setViewportSize({width:1500,height:900});await selectCategory('controls',1500,900);await selectCategory('graphics',1500,900);await windowMode.selectOption('windowed');
  assert.deepEqual(await page.evaluate(()=>hostMock.messages.at(-1)),{channel:'genesis-window-v1',type:'set',fullscreen:false});
  assert.equal(await windowMode.inputValue(),'fullscreen'); // Not optimistic: wait for actual host state.
  await page.evaluate(()=>hostMock.send({channel:'genesis-window-v1',type:'state',fullscreen:false}));assert.equal(await windowMode.inputValue(),'windowed');
  await page.evaluate(()=>hostMock.send({channel:'genesis-window-v1',type:'state',fullscreen:true}));assert.equal(await windowMode.inputValue(),'fullscreen'); // F11 or other native change.
  await page.screenshot({path:path.join(fixture,'settings-native-fullscreen.png')});
  await page.locator('#reset-settings').click();assert.deepEqual(await page.evaluate(()=>hostMock.messages.at(-1)),{channel:'genesis-window-v1',type:'set',fullscreen:true});
  assert(!JSON.stringify(await page.evaluate(()=>JSON.parse(localStorage.getItem('citybound-manager-preferences-v1')))).includes('fullscreen'));
  console.log('PASS confirmed native startup mode, immediate set/host/F11 response, reset and eight paged graphics controls at all ten sizes');
  assert.deepEqual(errors,[]);console.log('PASS all menu fit tests',fixture);
 }finally{if(browser)await browser.close();await manager.stopCity();await new Promise(r=>manager.server.close(r));}
})().catch(e=>{console.error(e);process.exitCode=1;});
