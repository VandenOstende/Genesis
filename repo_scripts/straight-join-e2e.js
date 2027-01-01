/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process'),{randomUUID}=require('node:crypto');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..'),fixture=fs.mkdtempSync(path.join(root,'target','straight-join-e2e-'));
const host=process.env.CITYBOUND_JOIN_TEST_HOST||'127.0.0.39',port=Number(process.env.CITYBOUND_JOIN_TEST_PORT||12859),simPort=9999,address=`http://${host}:${port}/`;
const exe=process.env.CITYBOUND_SERVER_EXE||path.join(root,'target','release',process.platform==='win32'?'citybound.exe':'citybound');
const ui=process.env.CITYBOUND_TEST_DIST||path.join(root,'cb_browser_ui','target','modern-dist');
fs.cpSync(ui,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const save=path.join(fixture,'test-city'), marker=path.join(save,'__cb_unclean'),delay=ms=>new Promise(r=>setTimeout(r,ms));
function free(port){return new Promise((resolve,reject)=>{const s=net.createConnection({host,port});s.setTimeout(800);s.once('connect',()=>{s.destroy();reject(new Error('Busy test port '+port));});s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));s.once('timeout',()=>{s.destroy();reject(new Error('Cannot verify port '+port));});});}
function runServer(seconds){const child=spawn(exe,['--mode','local','--bind',`${host}:${port}`,'--bind-sim',`${host}:${simPort}`,'--run-for-seconds',String(seconds),save],{cwd:fixture,windowsHide:true,env:process.env});const r={child,stdout:'',stderr:'',exit:null};child.stdout.on('data',d=>r.stdout+=d.toString());child.stderr.on('data',d=>r.stderr+=d.toString());r.done=new Promise((res,rej)=>{child.once('error',rej);child.once('exit',(code,signal)=>{r.exit=code;res({code,signal});});});return r;}
async function waitReady(s){for(let i=0;i<120;i++){if(s.exit!==null)throw new Error('Server exited: '+s.stdout+s.stderr);if(s.stdout.includes('Simulation running.')&&fs.existsSync(marker)){try{if((await fetch(address,{signal:AbortSignal.timeout(1000)})).ok)return;}catch{}}await delay(250);}throw new Error('Server did not start');}
async function speed(page,n){await page.locator('.sim-time .ant-slider-mark-text').filter({hasText:`${n}x`}).click();await page.waitForFunction(n=>window.cbReactApp.state.time.speed===n,n);}
async function camera(page,target,distance){await page.evaluate(({target,distance})=>window.cbReactApp.boundSetState(s=>window.update(s,{camera:{target:{$set:target},distance:{$set:distance},pitch:{$set:Math.PI*0.32},heading:{$set:Math.PI*0.25}}})),{target,distance});await delay(400);}

async function pageReady(browser){
 const page=await browser.newPage({viewport:{width:1600,height:1000}}),errors=[];
 page.on('pageerror',e=>{errors.push(e.message);console.error('Browser error:',e.message);});
 await page.goto(address,{waitUntil:'domcontentloaded'});
 await page.locator('#roads').waitFor({state:'visible',timeout:45000});
 await page.waitForFunction(()=>window.cbReactApp&&window.cbRustBrowser&&window.cbReactApp.state.time.time[0]>0,null,{timeout:35000});
 if(await page.locator('.window.menu').isVisible())await page.locator('.window.menu .close-window').click();
 return {page,errors};
}
async function addRoad(page,corners){
 const project=randomUUID(),id=randomUUID();
 await page.evaluate(project=>cbRustBrowser.start_new_project(project),project);
 await page.waitForFunction(p=>!!window.cbReactApp.state.planning.projects[p],project,{timeout:15000});
 await page.evaluate(({project,id,corners})=>{let i={Road:cbRustBrowser.new_road_intent(1,1)};for(const p of corners)i=cbRustBrowser.with_control_point_added(i,p,true);cbRustBrowser.start_new_gesture(project,id,i);},{project,id,corners});
 await page.waitForFunction(p=>window.cbReactApp.state.planning.projects[p]?.undoable_history.length===1,project,{timeout:15000});
 await page.evaluate(p=>cbRustBrowser.implement_project(p),project);
 await page.waitForFunction(id=>!!window.cbReactApp.state.planning.master.gestures[id]?.[0].intent.Road,id,{timeout:15000});
 return id;
}
const count=page=>page.evaluate(()=>window.cbReactApp.state.transport.rendering.joinMarkerMeshes.length);
async function waitCount(page,n){await page.waitForFunction(n=>window.cbReactApp.state.transport.rendering.joinMarkerMeshes.length===n,n,{timeout:15000});}
async function closeCamera(page){
 await page.evaluate(()=>window.cbReactApp.boundSetState(s=>window.update(s,{camera:{target:{$set:[0,0,0]},distance:{$set:45},pitch:{$set:Math.PI*0.46},heading:{$set:Math.PI*0.5}}})));
 await delay(500);
}
let requestId=1000;
async function lanes(page,min=3){
 // This API is a snapshot, not a subscription. During real construction a
 // request can precede actor creation. Ask again, rather than waiting forever
 // for the original incomplete native snapshot to gain newly-created actors.
 for(let attempt=0;attempt<14;attempt++){
  const id=++requestId;
  await page.evaluate(id=>window.cbRustBrowser.request_transport_status(id),id);
  await delay(600);
  const snapshot=await page.evaluate(()=>window.cbReactApp.state.transport.diagnostics);
  if(snapshot.requestId===id&&Object.keys(snapshot.lanes).length>=min)return snapshot.lanes;
  await delay(200);
 }
 throw Error('Native actor snapshot did not become ready');
}
function pathTo(graph,source,target){const queue=[[source]],visited=new Set([source]);while(queue.length){const path=queue.shift(),id=path.at(-1);if(id===target)return path;for(const next of graph[id]?.next||[]){if(!visited.has(next)&&graph[next]){visited.add(next);queue.push([...path,next]);}}}return null;}
async function waitClean(server){const r=await server.done;fs.writeFileSync(path.join(fixture,'server.log'),server.stdout+'\n'+server.stderr);console.log(server.stdout.trim().split('\n').slice(-5).join('\n'));assert.equal(r.code,0,server.stderr);assert.ok(server.stdout.includes('City closed cleanly.'));assert.ok(!fs.existsSync(marker));}

function eastRoute(graph){
 const entry=Object.entries(graph);
 const starts=entry.filter(([,l])=>!l.intersection&&l.start[0]<-50&&l.end[0]<0&&l.end[0]>-30&&Math.abs(l.start[1])<6);
 const ends=entry.filter(([,l])=>!l.intersection&&l.start[0]>0&&l.start[0]<30&&l.end[0]>50&&Math.abs(l.end[1])<6);
 for(const [a] of starts)for(const [b] of ends){const route=pathTo(graph,a,b);if(route&&route.some(id=>graph[id].intersection))return route;}
 return null;
}
function geometry(graph){return Object.fromEntries(Object.entries(graph).sort().map(([id,l])=>[id,{start:l.start,end:l.end,intersection:l.intersection,previous:(l.previous||[]).slice().sort(),next:(l.next||[]).slice().sort()}]));}
async function run(){
 await free(port);await free(simPort);const server=runServer(120);let browser,page;
 try{
  await waitReady(server);browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});
  const c=await pageReady(browser);page=c.page;
  await addRoad(page,[[-120,0],[0,0]]);await waitCount(page,0);console.log("First road, no cap marks");
  await addRoad(page,[[0,0],[120,0]]);await waitCount(page,1);console.log("Second road, exactly one join marker mesh");
  let graph,route;
  for(let i=0;i<8;i++){graph=await lanes(page,14);route=eastRoute(graph);console.log("Native graph",Object.keys(graph).length,"route",route);if(route)break;await delay(400);}
  assert.ok(route,'Actual directed lanes cross the straight join');
  await closeCamera(page);
  // Capture before/after of exactly the same actual native lanes. Only the
  // new browser overlay is temporarily suppressed for the baseline screenshot.
  await page.evaluate(()=>{window.originalJoinMarkers=window.cbReactApp.state.transport.rendering.joinMarkerMeshes;window.cbReactApp.boundSetState(s=>window.update(s,{transport:{rendering:{joinMarkerMeshes:{$set:[]}}}}));});
  await delay(350);await page.screenshot({path:path.join(fixture,'straight-join-before.png')});
  await page.evaluate(()=>window.cbReactApp.boundSetState(s=>window.update(s,{transport:{rendering:{joinMarkerMeshes:{$set:window.originalJoinMarkers}}}})));
  await delay(350);await page.screenshot({path:path.join(fixture,'straight-join-after.png')});
  const after=await lanes(page,14);assert.deepEqual(geometry(after),geometry(graph),'Rendering-only change preserves lane graph exactly');assert.ok(eastRoute(after));
  console.log('Straight road actual lanes unchanged; marker meshes',await count(page),'route',route);
  await addRoad(page,[[0,-120],[0,0]]);await waitCount(page,0);
  await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.signalStates.length>=3,null,{timeout:25000});await closeCamera(page);
  await page.screenshot({path:path.join(fixture,'straight-join-t-junction.png')});
  assert.ok(eastRoute(await lanes(page,10)),'T-junction east route remains');
  await addRoad(page,[[0,0],[0,120]]);await waitCount(page,0);await delay(1800);await closeCamera(page);
  await page.screenshot({path:path.join(fixture,'straight-join-x-junction.png')});
  assert.ok(eastRoute(await lanes(page,10)),'X-junction east route remains');
  assert.deepEqual(c.errors,[]);await browser.close();browser=null;page=null;await waitClean(server);
  console.log('PASS actual straight markings, unchanged native connectivity, T and X preserve gaps',fixture);
 }catch(e){console.error("E2E failure",e);throw e;}finally{
  if(browser){if(page)await page.screenshot({path:path.join(fixture,'failure.png')}).catch(()=>{});await browser.close();}
  if(server.exit===null)await server.done;
  fs.writeFileSync(path.join(fixture,'server.log'),server.stdout+'\n'+server.stderr);
 }
}
run().catch(e=>{console.error(e);process.exitCode=1;});
