/* SPDX-License-Identifier: AGPL-3.0-only */
// Run against an isolated native build and matching browser bundle.
// No live saves or executables are touched. Usage: node repo_scripts/bulldozer-e2e.js
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net');
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..');
const fixture=fs.mkdtempSync(path.join(root,'target','active-path-e2e-'));
const host=process.env.CITYBOUND_ACTIVE_PATH_HOST||'127.0.0.45', http=Number(process.env.CITYBOUND_ACTIVE_PATH_PORT||12858), address='http://'+host+':'+http+'/';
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
async function draw(page,points,kind,pathKind=null){
 const before=Object.keys(await master(page));
 for(const [x,y] of points){await page.mouse.click(x,y);await delay(600);}
 const [x,y]=points.at(-1);await page.mouse.click(x,y);
 const confirmed=await page.waitForFunction(({before,kind,pathKind})=>Object.entries(window.cbReactApp.state.planning.master.gestures).find(([id,g])=>!before.includes(id)&&g[0].intent[kind]&&(!pathKind||g[0].intent.ActivePath?.kind===pathKind))?.[0]||false,{before,kind,pathKind},{timeout:20000});
 const id=await confirmed.jsonValue();await confirmed.dispose();return id;
}
let request=0;
async function laneGraph(page){let prev=null,stable=0;for(let i=0;i<12;i++){const id=++request;await page.evaluate(id=>window.cbRustBrowser.request_transport_status(id),id);await page.waitForFunction(id=>window.cbReactApp.state.transport.diagnostics.requestId===id&&Object.keys(window.cbReactApp.state.transport.diagnostics.lanes).length>0,id,{timeout:15000});await delay(400);const g=await page.evaluate(()=>Object.fromEntries(Object.entries(window.cbReactApp.state.transport.diagnostics.lanes).sort(([a],[b])=>a.localeCompare(b)).map(([id,l])=>[id,{start:l.start,end:l.end,previous:[...l.previous].sort(),next:[...l.next].sort(),intersection:l.intersection}])));if(prev&&JSON.stringify(prev)===JSON.stringify(g)){if(++stable>=2)return g;}else{stable=0;prev=g;}}throw Error('Native car graph did not stabilize');}
async function activeGraph(page){return page.evaluate(()=>{const entries=Object.entries(window.cbReactApp.state.planning.master.gestures).filter(([,v])=>v?.[0]?.intent?.ActivePath).map(([id,v])=>[id,v[0].intent.ActivePath]);const paths=window.cbRustBrowser.active_path_network(entries);return {entries,paths};});}
async function assertRoute(page,from,to,mode,expected){const actual=await page.evaluate(({from,to,mode})=>{const entries=Object.entries(window.cbReactApp.state.planning.master.gestures).filter(([,v])=>v?.[0]?.intent?.ActivePath).map(([id,v])=>[id,v[0].intent.ActivePath]);return window.cbRustBrowser.active_path_route(entries,from,to,mode);},{from,to,mode});assert.deepEqual(actual,expected);}
async function run(){await free(http);await free(9999);const first=runServer(135);let browser,page;let foot,shared,cycle,road,before;
 try{await ready(first);browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});const c=await client(browser);page=c.page;
  await page.locator('#roads').click();await readyTool(page);road=await draw(page,[[250,545],[465,545],[800,545]],'Road');await readyTool(page);await page.waitForFunction(()=>Array.from(window.cbReactApp.state.transport.rendering.laneAsphaltGroups.values()).some(m=>m.indices.length>0),null,{timeout:30000});await delay(1000);before=await laneGraph(page);
  await page.locator('#paths').click();await readyTool(page);await page.locator('#path-foot').waitFor({state:'visible'});foot=await draw(page,[[250,270],[450,270],[650,270]],'ActivePath','Foot');await readyTool(page);
  await page.locator('#path-shared').click();await page.waitForFunction(()=>document.querySelector('#path-shared')?.getAttribute('aria-pressed')==='true');shared=await draw(page,[[450,185],[450,430],[450,650]],'ActivePath','Shared');await readyTool(page);
  await page.locator('#path-cycle').click();await page.waitForFunction(()=>document.querySelector('#path-cycle')?.getAttribute('aria-pressed')==='true');cycle=await draw(page,[[450,650],[650,650],[820,650]],'ActivePath','Cycle');await readyTool(page);await page.waitForFunction(()=>document.querySelector('#active-path-tools .cb-bulldozer-status')?.textContent.includes('3 built paths'));
  const graph=await activeGraph(page);assert.equal(graph.paths.length,3);assert.ok(graph.paths.every(p=>p.path.points.length>1&&p.area.primitives.length>0));assert.equal(graph.entries.find(([id])=>id===foot)[1].kind,'Foot');assert.equal(graph.entries.find(([id])=>id===shared)[1].kind,'Shared');assert.equal(graph.entries.find(([id])=>id===cycle)[1].kind,'Cycle');
  await assertRoute(page,foot,shared,'Walk',[foot,shared]);await assertRoute(page,shared,cycle,'Bicycle',[shared,cycle]);await assertRoute(page,foot,cycle,'Walk',null);await assertRoute(page,foot,cycle,'Bicycle',null);
  const after=await laneGraph(page);assert.deepEqual(after,before,'Pedestrian/cycle paths crossing or near road must not create/change normal vehicle lanes or links');
  fs.writeFileSync(path.join(fixture,'active-path-native-graph.json'),JSON.stringify({road,foot,shared,cycle,before,after,graph},null,2));console.log('Native foot and bicycle connectivity, road topology unchanged:',JSON.stringify({foot,shared,cycle,lanes:Object.keys(before).length,links:graph.paths.map(p=>({id:p.gesture,kind:p.kind,links:p.links}))}));
  await page.screenshot({path:path.join(fixture,'active-paths-built.png')});
  await page.locator('#bulldozer').click();await page.locator('#bulldoze-activepath').click();await readyTool(page);await page.mouse.move(720,650);await page.waitForFunction(()=>document.querySelector('.cb-bulldozer-status')?.textContent.includes('Click the outlined path'),null,{timeout:15000});await page.screenshot({path:path.join(fixture,'active-paths-demolition.png')});await page.mouse.click(720,650);
  await page.waitForFunction(id=>window.cbReactApp.state.planning.master.gestures[id]?.[0].intent==='Bulldozed',cycle,{timeout:15000});await readyTool(page);
  assert.equal((await activeGraph(page)).paths.length,2);await assertRoute(page,foot,shared,'Walk',[foot,shared]);assert.deepEqual(await laneGraph(page),before);
  await page.locator('#inspection').click();await page.waitForFunction(()=>!window.cbReactApp.state.planning.currentProject);await page.screenshot({path:path.join(fixture,'active-paths-after-demolition.png')});assert.deepEqual(c.errors,[]);
  await browser.close();browser=null;page=null;await clean(first);const second=runServer(45);
  try{await ready(second);browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});const c2=await client(browser);page=c2.page;
   await page.waitForFunction(({foot,shared,cycle,road})=>{const m=window.cbReactApp.state.planning.master.gestures;return m[foot]?.[0]?.intent.ActivePath&&m[shared]?.[0]?.intent.ActivePath&&m[cycle]?.[0]?.intent==='Bulldozed'&&m[road]?.[0]?.intent.Road;},{foot,shared,cycle,road},{timeout:20000});
   assert.equal((await activeGraph(page)).paths.length,2);await assertRoute(page,foot,shared,'Walk',[foot,shared]);assert.deepEqual(await laneGraph(page),before);await page.screenshot({path:path.join(fixture,'active-paths-reopened.png')});assert.deepEqual(c2.errors,[]);await browser.close();browser=null;page=null;await clean(second);
  }finally{if(browser)await browser.close();if(second.exit===null)await clean(second);}
  console.log('ACTIVE PATH DIRECT BUILD, NATIVE GRAPH, CAR ISOLATION, DEMOLITION AND REOPEN PASS',fixture);
 }catch(e){console.error(e);if(page)try{await page.screenshot({path:path.join(fixture,'active-path-failure.png')});}catch{}throw e;}finally{if(browser)await browser.close();if(first.exit===null)await clean(first);}
}
run().catch(e=>{console.error(e);process.exitCode=1;});
