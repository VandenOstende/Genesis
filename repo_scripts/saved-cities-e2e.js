/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// Opens, cleanly saves and reopens every city in a COPY of a save folder, each with its matching runtime.
// Usage: node repo_scripts/saved-cities-e2e.js <copied saves folder> [city id] [last octet]. Never pass the real Documents\Genesis\Saves.
const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const {config,createManager,userDataRoot}=require('./city-manager/manager');
const root=path.resolve(__dirname,'..'),saves=path.resolve(process.argv[2]||''),only=process.argv[3],octet=process.argv[4]||'71';
if(!process.argv[2]||saves.toLowerCase()===path.join(userDataRoot(),'Saves').toLowerCase())throw Error('Provide a disposable copy of the saves folder.');
const cfg=config({...process.env,GENESIS_MANAGER_HOST:'127.0.0.'+octet,GENESIS_MANAGER_PORT:'13171',GENESIS_GAME_PORT:'13170',GENESIS_MANAGED_SAVES:saves,GENESIS_RUNTIME:process.env.GENESIS_TEST_MANAGER_RUNTIME||path.join(root,'target','manager-runtime-v12-genesis-alpha-2-roadfix'),GENESIS_COMPAT_RUNTIME4:path.join(root,'target','manager-runtime'),GENESIS_COMPAT_RUNTIME8:path.join(root,'target','manager-runtime-v8-intersections')});
(async()=>{
 const manager=createManager(cfg);await new Promise((resolve,reject)=>{manager.server.once('error',reject);manager.server.listen(cfg.port,cfg.host,resolve);});
 const post=(route,body)=>fetch(cfg.origin+route,{method:'POST',headers:{Origin:cfg.origin,'Content-Type':'application/json','X-Genesis-Token':manager.token},body:JSON.stringify(body||{})});
 let browser;
 try{
  browser=await chromium.launch({headless:true,executablePath:process.env.GENESIS_BROWSER_PATH,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  for(const save of manager.state().saves.filter(s=>!only||s.id===only)){
   assert.equal(save.status,'ready',save.name+' is '+save.status);
   let first=null;
   for(const pass of ['open','reopen']){
    const reply=await post('/api/load',{id:save.id});const state=await reply.json();assert.equal(reply.status,200,save.name+': '+state.error);
    const page=await browser.newPage({viewport:{width:1500,height:900}}),errors=[];page.on('pageerror',e=>errors.push(e.message));
    // The interface sometimes misses the first planning reply (also in older builds); a page refresh asks for it again.
    let refreshes=0;await page.goto(cfg.gameUrl);
    for(;;){
     await page.waitForFunction(()=>window.cbReactApp?.state?.time?.time?.[0]>0,null,{timeout:30000});
     const shown=await page.waitForFunction(()=>Object.keys(window.cbReactApp.state.planning?.master?.gestures||{}).length>0,null,{timeout:5000}).then(()=>true,()=>false);
     if(shown||refreshes===6)break;
     refreshes++;await page.reload();
    }
    if(refreshes)console.log('NOTE',save.name,pass,'needed',refreshes,'refreshes before planning appeared');
    const seen=await page.evaluate(()=>({time:window.cbReactApp.state.time.time.join(':'),gestures:Object.keys(window.cbReactApp.state.planning?.master?.gestures||{}).length,title:document.title}));
    if(process.env.GENESIS_SHOTS)await page.screenshot({path:path.join(process.env.GENESIS_SHOTS,save.id+'-'+pass+'.png')});
    await page.close();assert.deepEqual(errors,[]);
    const started=Date.now(),closed=await post('/api/save-exit');assert.equal(closed.status,200,(await closed.json()).error);
    assert(!fs.existsSync(path.join(saves,save.id,'__cb_unclean')));
    if(first)assert.equal(seen.gestures,first.gestures);first=seen;
    console.log('PASS',pass,save.name,save.schema,JSON.stringify(seen),'closed in',Date.now()-started,'ms');
   }
  }
 }finally{if(browser)await browser.close();await manager.stopCity();await new Promise(r=>manager.server.close(r));}
})().then(()=>process.exit(process.exitCode||0),e=>{console.error(e);process.exit(1);});
