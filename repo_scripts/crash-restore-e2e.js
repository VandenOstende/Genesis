/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// Kills its own simulation while playing and restores the city through the main menu. Uses only a disposable folder.
// Usage: node repo_scripts/crash-restore-e2e.js <packaged runtime>
const assert=require('node:assert/strict'),fs=require('node:fs'),os=require('node:os'),path=require('node:path');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const {config,createManager}=require('./city-manager/manager');
const saves=fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(),'genesis-crash-')));
const cfg=config({...process.env,GENESIS_MANAGER_HOST:'127.0.0.93',GENESIS_MANAGER_PORT:'13391',GENESIS_GAME_PORT:'13390',GENESIS_MANAGED_SAVES:saves,GENESIS_RUNTIME:path.resolve(process.argv[2]),GENESIS_AUTOSAVE_SECONDS:'5'});
const delay=ms=>new Promise(r=>setTimeout(r,ms));
(async()=>{
 const manager=createManager(cfg);await new Promise((a,b)=>{manager.server.once('error',b);manager.server.listen(cfg.port,cfg.host,a);});
 const browser=await chromium.launch({headless:true,executablePath:process.env.GENESIS_BROWSER_PATH,args:['--use-angle=d3d11','--enable-gpu','--ignore-gpu-blocklist']});
 try{
  const page=await browser.newPage({viewport:{width:1500,height:900}}),errors=[];page.on('pageerror',e=>errors.push(e.message));
  const frame=()=>page.frames().find(f=>f.url().startsWith(cfg.gameUrl)),shot=n=>process.env.GENESIS_SHOTS&&page.screenshot({path:path.join(process.env.GENESIS_SHOTS,n+'.png')});
  const roads=()=>frame().evaluate(()=>Object.values(window.cbReactApp?.state?.planning?.master?.gestures||{}).filter(v=>v[0].intent?.Road).length);
  const until=async(test,label,ms=30000)=>{for(const end=Date.now()+ms;Date.now()<end;await delay(200))if(await Promise.resolve().then(test).catch(()=>false))return;throw Error('Timed out: '+label);};
  const gesture=(y,build)=>frame().evaluate(async({y,build})=>{const api=window.cbRustBrowser,id=()=>crypto.randomUUID(),p=id(),g=id(),wait=async f=>{for(let i=0;i<200&&!f();i++)await new Promise(r=>setTimeout(r,50));};
   const projects=()=>window.cbReactApp.state.planning.projects;api.start_new_project(p);await wait(()=>projects()[p]);
   let intent=api.new_road_intent_with_surface(1,1,'Asphalt');intent=intent.Road?intent:{Road:intent};for(const x of [-120,0,120])intent=api.with_control_point_added(intent,[x,y],true);
   api.start_new_gesture(p,g,intent);api.set_intent(p,g,intent,true);await wait(()=>projects()[p].undoable_history.length>0);if(build)api.implement_project(p);},{y,build});
  const id=()=>manager.state().saves[0].id,copies=()=>manager.backups.list(id()),autos=()=>copies().filter(b=>b.kind==='auto');
  const crash=async()=>{const s=manager.session();process.kill(s.child.pid,'SIGKILL');await s.done;await page.locator('#page-saves').waitFor({state:'visible'});};
  const settle=async()=>{const last=autos()[0]?.at;await until(()=>autos()[0]?.at!==last,'next automatic copy');const next=autos()[0].at;await until(()=>autos()[0].at!==next,'copy after that');};

  await page.goto(cfg.origin+'/');await page.locator('#new-world').click();await page.locator('#city-name').fill('Crash test');await page.locator('#new-form button[type=submit]').click();
  await until(()=>autos().length>0,'first copy of a new city');
  await until(()=>frame().evaluate(()=>window.cbReactApp?.state?.time?.ticks>0),'game');
  await gesture(0,true);await until(async()=>await roads()===1,'first road');await settle();
  await gesture(80,false); // an unfinished drawing must not harm the copy
  await settle();
  const held=await frame().evaluate(()=>window.cbReactApp.state.time.ticks);await until(()=>frame().evaluate(h=>window.cbReactApp.state.time.ticks>h+50,held),'simulation continues after copies');
  await crash();
  const row=page.locator('.save-row');await row.getByRole('button',{name:'Restore'}).waitFor();assert(await row.locator('select option').count()>=2);
  await page.locator('#status',{hasText:'Restore your city'}).waitFor();await shot('crash-restore');
  await row.getByRole('button',{name:'Restore'}).click();await until(async()=>await roads()===1,'road after restore');
  const back=await frame().evaluate(()=>window.cbReactApp.state.time.ticks);await until(()=>frame().evaluate(h=>window.cbReactApp.state.time.ticks>h+50,back),'restored city runs');
  assert.equal(copies().filter(b=>b.kind==='crash').length,1);console.log('PASS restored the newest copy; the crashed city was kept');
  // The restored city must still build, save and reopen normally.
  await gesture(160,true);await until(async()=>await roads()===2,'second road');
  await page.locator('#show-menu').click();await page.locator('#save-exit').click();await until(()=>!manager.session(),'clean close');assert.equal(manager.state().saves[0].status,'ready');
  await row.getByRole('button',{name:'Load'}).click();await until(async()=>await roads()===2,'both roads after reopening');console.log('PASS restored city builds, saves and reopens');
  // Without any copy the city itself is tried, after keeping a copy of it.
  await crash();for(const b of copies().filter(b=>b.kind!=='crash'))fs.rmSync(path.join(saves,'.backups',id(),b.file));
  await row.getByRole('button',{name:'Try to open'}).click();await until(async()=>await roads()===2,'city without copies');assert.equal(copies().filter(b=>b.kind==='crash').length,2);console.log('PASS opened a crashed city that had no copies');
  await page.locator('#show-menu').click();await page.locator('#save-exit').click();await until(()=>!manager.session(),'last close');
  assert.deepEqual(errors,[]);assert.deepEqual(fs.readdirSync(saves).filter(n=>/^\.(restoring|replaced)/.test(n)),[]);
  const size=copies().reduce((n,b)=>n+fs.statSync(path.join(saves,'.backups',id(),b.file)).size,0);console.log('PASS',copies().length,'copies use',(size/1e6).toFixed(1),'MB');
 }finally{await browser.close();await manager.stopCity().catch(()=>{});await new Promise(r=>manager.server.close(r));fs.rmSync(saves,{recursive:true,force:true});}
})().then(()=>process.exit(0),e=>{console.error(e);process.exit(1);});
