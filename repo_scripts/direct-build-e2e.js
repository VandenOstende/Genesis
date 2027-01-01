/* SPDX-License-Identifier: AGPL-3.0-only */
// Run against an isolated native build and matching browser bundle.
// No live saves or executables are touched. Usage: node repo_scripts/bulldozer-e2e.js
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net');
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..');
const fixture=fs.mkdtempSync(path.join(root,'target','direct-build-e2e-'));
const host=process.env.CITYBOUND_BULLDOZER_HOST||'127.0.0.43', http=Number(process.env.CITYBOUND_BULLDOZER_PORT||12856), address='http://'+host+':'+http+'/';
const save=path.join(fixture,'test-city'), marker=path.join(save,'__cb_unclean');
const exe=process.env.CITYBOUND_SERVER_EXE||path.join(root,'target','release',process.platform==='win32'?'citybound.exe':'citybound');
const ui=process.env.CITYBOUND_TEST_DIST||path.join(root,'cb_browser_ui','target','modern-dist');
fs.cpSync(ui,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});
fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const delay=ms=>new Promise(r=>setTimeout(r,ms));
function free(port){return new Promise((resolve,reject)=>{
    const s=net.createConnection({host,port});s.setTimeout(800);
    s.once('connect',()=>{s.destroy();reject(new Error('Test port in use: '+port));});
    s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));
    s.once('timeout',()=>{s.destroy();reject(new Error('Unknown test port state: '+port));});
});}
function runServer(seconds){
    const child=spawn(exe,['--mode','local','--bind',host+':'+http,'--bind-sim',host+':9999','--run-for-seconds',String(seconds),save],
        {cwd:fixture,windowsHide:true,env:process.env});
    const result={child,stdout:'',stderr:'',exit:null};
    child.stdout.on('data',d=>result.stdout+=d.toString());child.stderr.on('data',d=>result.stderr+=d.toString());
    result.done=new Promise((resolve,reject)=>{
        child.once('error',reject);child.once('exit',(code,signal)=>{result.exit=code;resolve({code,signal});});
    });
    return result;
}
async function ready(server) {
    for(let i=0;i<140;i++){
        if(server.exit!==null) throw Error('Server exited ('+server.exit+'): '+server.stdout+server.stderr);
        if(server.stdout.includes('Simulation running.')&&fs.existsSync(marker)){
            try{if((await fetch(address,{signal:AbortSignal.timeout(1000)})).ok)return;}catch(_){}
        }
        await delay(250);
    }throw Error('Isolated server did not start');
}
async function clean(server){
    const x=await server.done; assert.equal(x.code,0,server.stderr);
    assert.ok(server.stdout.includes('City closed cleanly.'));
    assert.ok(!fs.existsSync(marker));
}

async function client(browser){
 const page=await browser.newPage({viewport:{width:1600,height:1000}});
 const errors=[];page.on('pageerror',err=>{errors.push(err.message);console.error(err.message);});
 await page.goto(address,{waitUntil:'domcontentloaded'});
 await page.locator('#roads').waitFor({state:'visible',timeout:45000});
 await page.waitForFunction(()=>window.cbReactApp&&window.cbRustBrowser&&window.cbReactApp.state.time.time[0]>0,null,{timeout:35000});
 const menu=page.locator('.window.menu');if(await menu.isVisible())await menu.locator('.close-window').click();
 assert.equal(await page.locator('#planning').count(),0);
 assert.equal(await page.getByText('Start new project',{exact:true}).count(),0);
 assert.equal(await page.getByRole('button',{name:'Implement',exact:true}).count(),0);
 return {page,errors};
}
async function readyTool(page){
 await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];},null,{timeout:15000});
}
const master=page=>page.evaluate(()=>window.cbReactApp.state.planning.master.gestures);
const meshCount=page=>page.evaluate(()=>Array.from(window.cbReactApp.state.transport.rendering.laneAsphaltGroups.values()).reduce((n,m)=>n+m.indices.length,0));
async function draw(page,points,kind){
 const before=Object.keys(await master(page));
 for(const [x,y] of points){await page.mouse.click(x,y);await delay(600);}
 const [x,y]=points.at(-1);await page.mouse.click(x,y);
 const confirmed=await page.waitForFunction(({before,kind})=>Object.entries(window.cbReactApp.state.planning.master.gestures).find(([id,g])=>!before.includes(id)&&g[0].intent[kind])?.[0]||false,{before,kind},{timeout:20000});
 const id=await confirmed.jsonValue();await confirmed.dispose();return id;
}
async function run(){
 await free(http);await free(9999);
 const first=runServer(120);let browser,page;
 try{
  await ready(first);browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});
  const c=await client(browser);page=c.page;
  // A prior unimplemented user plan must never be selected or implemented.
  const legacy='11111111-1111-4111-8111-111111111111',gesture='22222222-2222-4222-8222-222222222222';
  await page.evaluate(({legacy,gesture})=>{const a=cbRustBrowser;a.start_new_project(legacy);let i={Road:a.new_road_intent(1,1)};i=a.with_control_point_added(i,[20,20],true);i=a.with_control_point_added(i,[80,80],true);a.start_new_gesture(legacy,gesture,i);},{legacy,gesture});
  await page.waitForFunction(id=>window.cbReactApp.state.planning.projects[id]?.undoable_history.length===1,legacy);
  await page.locator('#roads').click();await readyTool(page);
  const abandoned=await page.evaluate(()=>window.cbReactApp.state.planning.currentProject);
  await page.mouse.click(120,180);
  await page.waitForFunction(id=>window.cbReactApp.state.planning.projects[id]?.undoable_history.length===1,abandoned);
  await page.getByText('Cancel drawing',{exact:true}).click();
  await page.waitForFunction(id=>!window.cbReactApp.state.planning.projects[id],abandoned);
  await readyTool(page);
  const empty=await page.evaluate(()=>window.cbReactApp.state.planning.currentProject);
  await page.locator('#inspection').click();
  await page.waitForFunction(({empty,legacy})=>{const p=window.cbReactApp.state.planning;return !p.currentProject&&!p.projects[empty]&&Object.keys(p.projects).length===1&&p.projects[legacy]?.undoable_history.length===1;},{empty,legacy});
  await page.locator('#roads').click();await readyTool(page);
  await page.mouse.click(100,300,{button:'right'});await delay(500);
  assert.equal(await page.evaluate(()=>{const p=window.cbReactApp.state.planning;return p.projects[p.currentProject].undoable_history.length;}),0);
  const pose=await page.evaluate(()=>{const c=window.cbReactApp.state.camera;return {heading:c.heading,pitch:c.pitch,distance:c.distance,target:c.target};});
  await page.mouse.move(100,300);await page.mouse.down({button:'right'});await page.mouse.move(165,330,{steps:6});await page.mouse.up({button:'right'});await delay(400);
  const rotated=await page.evaluate(()=>window.cbReactApp.state.camera.heading);assert.ok(Math.abs(rotated-pose.heading)>.1,'Actual right drag must rotate before construction');
  assert.equal(await page.evaluate(()=>{const p=window.cbReactApp.state.planning;return p.projects[p.currentProject].undoable_history.length;}),0,'Right drag must not create a hidden construction gesture');
  await page.evaluate(p=>window.cbReactApp.boundSetState(s=>window.update(s,{camera:{heading:{$set:p.heading},pitch:{$set:p.pitch},distance:{$set:p.distance},target:{$set:p.target}}})),pose);await delay(400);
  const target=await draw(page,[[250,240],[465,240],[680,240]],'Road');
  await readyTool(page);const neighbor=await draw(page,[[250,435],[465,435],[680,435]],'Road');
  await readyTool(page);
  await page.waitForFunction(()=>Array.from(window.cbReactApp.state.transport.rendering.laneAsphaltGroups.values()).reduce((n,m)=>n+m.indices.length,0)>0,null,{timeout:25000});await delay(1600);
  const before=await meshCount(page);console.log('Two roads automatically constructed',target,neighbor,'live indices',before);
  assert.ok(!(await master(page))[gesture]);
  assert.equal(await page.evaluate(id=>window.cbReactApp.state.planning.projects[id].undoable_history.length,legacy),1);
  await page.screenshot({path:path.join(fixture,'direct-roads.png')});
  await page.locator('#zoning').click();await readyTool(page);
  const zone=await draw(page,[[850,250],[1150,250],[1150,400],[850,400]],'Zone');await readyTool(page);
  console.log('Direct zone committed',zone);await page.screenshot({path:path.join(fixture,'direct-zones.png')});
  await page.locator('#bulldozer').click();await page.locator('#bulldoze-road').waitFor({state:'visible'});
  await page.mouse.move(465,240);
  await page.waitForFunction(()=>document.querySelector('.cb-bulldozer-status')?.textContent.includes('Click the outlined road'),null,{timeout:15000});
  await page.screenshot({path:path.join(fixture,'direct-bulldoze-hover.png')});
  await page.mouse.click(465,240,{button:'right'});await delay(400);assert.ok((await master(page))[target][0].intent.Road);
  await page.mouse.click(465,240);
  await page.waitForFunction(id=>window.cbReactApp.state.planning.master.gestures[id]?.[0].intent==='Bulldozed',target,{timeout:15000});
  await page.waitForFunction(n=>{const i=Array.from(window.cbReactApp.state.transport.rendering.laneAsphaltGroups.values()).reduce((sum,m)=>sum+m.indices.length,0);return i>0&&i<n;},before,{timeout:25000});
  const after=await meshCount(page);assert.ok((await master(page))[neighbor][0].intent.Road);
  console.log('Real direct demolition',before,'->',after);await page.screenshot({path:path.join(fixture,'direct-demolished.png')});
  await page.locator('#roads').click();await readyTool(page);
  const branch=await draw(page,[[465,435],[465,560],[465,650]],'Road');await readyTool(page);
  await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.signalStates.length>2,null,{timeout:30000});
  console.log('Direct T junction has real native signal states',branch,await page.evaluate(()=>window.cbReactApp.state.transport.rendering.signalStates.length));
  await page.screenshot({path:path.join(fixture,'direct-signal-junction.png')});
  await readyTool(page);await page.locator('#inspection').click();
  await page.waitForFunction(id=>{const p=window.cbReactApp.state.planning;return !p.currentProject&&Object.keys(p.projects).length===1&&p.projects[id]?.undoable_history.length===1;},legacy);
  console.log('Cancelled draft and abandoned empty transaction discarded; only legacy project remains.');
  assert.deepEqual(c.errors,[]);await browser.close();browser=null;page=null;await clean(first);
  const second=runServer(45);
  try{
   await ready(second);browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});
   const c2=await client(browser);page=c2.page;
   await page.waitForFunction(({target,neighbor,zone,gesture,legacy,branch})=>{const p=window.cbReactApp.state.planning,m=p.master.gestures;return m[branch]?.[0]?.intent.Road&&m[target]?.[0]?.intent==='Bulldozed'&&m[neighbor]?.[0]?.intent.Road&&m[zone]?.[0]?.intent.Zone&&!m[gesture]&&p.projects[legacy]?.undoable_history.length===1&&Object.keys(p.projects).length===1;},{target,neighbor,zone,gesture,legacy,branch},{timeout:25000});
   assert.deepEqual(c2.errors,[]);await browser.close();browser=null;page=null;await clean(second);
  }finally{if(second.exit===null)await second.done;}
  console.log('PASS direct construction, zone, demolition, save and reopen. Screenshots:',fixture);
 }finally{
  if(browser){if(page)await page.screenshot({path:path.join(fixture,'direct-failure.png')}).catch(()=>{});await browser.close();}
  if(first.exit===null)await first.done;
  fs.writeFileSync(path.join(fixture,'server.log'),first.stdout+'\n'+first.stderr);
 }
}
run().catch(e=>{console.error(e);process.exitCode=1;});
