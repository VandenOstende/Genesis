/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process'),{randomUUID}=require('node:crypto');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..'),fixture=fs.mkdtempSync(path.join(root,'target','construction-queue-save-e2e-'));
const host=process.env.CITYBOUND_POLISH_TEST_HOST||'127.0.0.36',port=Number(process.env.CITYBOUND_POLISH_TEST_PORT||12862),simPort=9999,address=`http://${host}:${port}/`;
const exe=process.env.CITYBOUND_SERVER_EXE||path.join(root,'target','release',process.platform==='win32'?'citybound.exe':'citybound');
const ui=process.env.CITYBOUND_TEST_DIST||path.join(root,'cb_browser_ui','target','modern-dist');
fs.cpSync(ui,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const save=path.join(fixture,'test-city'), marker=path.join(save,'__cb_unclean'),delay=ms=>new Promise(r=>setTimeout(r,ms));
function free(port){return new Promise((resolve,reject)=>{const s=net.createConnection({host,port});s.setTimeout(800);s.once('connect',()=>{s.destroy();reject(new Error('Busy test port '+port));});s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));s.once('timeout',()=>{s.destroy();reject(new Error('Cannot verify port '+port));});});}
function runServer(seconds){const child=spawn(exe,['--mode','local','--bind',`${host}:${port}`,'--bind-sim',`${host}:${simPort}`,'--run-for-seconds',String(seconds),'--managed-stdin',save],{cwd:fixture,windowsHide:true,env:process.env});const r={child,stdout:'',stderr:'',exit:null};child.stdout.on('data',d=>r.stdout+=d.toString());child.stderr.on('data',d=>r.stderr+=d.toString());r.done=new Promise((res,rej)=>{child.once('error',rej);child.once('exit',(code,signal)=>{r.exit=code;res({code,signal});});});return r;}
async function waitReady(s){for(let i=0;i<120;i++){if(s.exit!==null)throw new Error('Server exited: '+s.stdout+s.stderr);if(s.stdout.includes('Simulation running.')&&fs.existsSync(marker)){try{if((await fetch(address,{signal:AbortSignal.timeout(1000)})).ok)return;}catch{}}await delay(250);}throw new Error('Server did not start');}
async function speed(page,n){await page.locator('.sim-time .ant-slider-mark-text').filter({hasText:n===0?'||':`${n}x`}).click();await page.waitForFunction(n=>window.cbReactApp.state.time.speed===n,n);}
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
const nativeCornerMarkings=process.env.CITYBOUND_JUNCTION_MARKINGS==='1';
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

const {buildSignalInstances,PALETTE}=require('../cb_browser_ui/src/transport_browser/signalMesh');
function sameColor(a,b){return a.every((v,i)=>Math.abs(v-b[i])<1e-5);}
function records(buffer){return Array.from({length:buffer.length/8},(_,i)=>Array.from(buffer.slice(i*8,(i+1)*8)));}
async function verifyApproaches(page,expectedCount,label){
 await page.waitForFunction(count=>{
  const r=window.cbReactApp.state.transport.rendering;
  return r.signalApproaches?.length===count&&r.signalStates.length>=count;
 },expectedCount,{timeout:25000});
 let graph,render;
 for(let i=0;i<8;i++){
  graph=await lanes(page,12);render=await page.evaluate(()=>{const r=window.cbReactApp.state.transport.rendering;return {signals:r.signalStates,approaches:r.signalApproaches};});
  const expected=new Set(render.signals.flatMap(([id])=>(graph[id]?.previous||[])).filter(id=>graph[id]&&!graph[id].intersection));
  if(expected.size===expectedCount&&render.approaches.every(([id])=>expected.has(id)))break;
  await delay(350);
 }
 assert.equal(render.approaches.length,expectedCount);
 const expected=new Set(render.signals.flatMap(([id])=>(graph[id]?.previous||[])).filter(id=>graph[id]&&!graph[id].intersection));
 assert.equal(expected.size,expectedCount,label+' real incoming lane count');
 assert.deepEqual(render.approaches.map(([id])=>id).sort(),[...expected].sort(),label+' exact native predecessor IDs');
 for(const [id,a] of render.approaches){
  const lane=graph[id];assert.equal(lane.intersection,false);
  assert.ok(Math.hypot(a.pose.entry[0]-lane.end[0],a.pose.entry[1]-lane.end[1])<.001,'actual lane end');
  const dx=lane.end[0]-lane.start[0],dy=lane.end[1]-lane.start[1],len=Math.hypot(dx,dy);
  assert.ok((dx*a.pose.direction[0]+dy*a.pose.direction[1])/len>.999,'actual straight lane tangent');
  assert.ok(a.signal_ids.every(sid=>graph[sid]?.previous?.includes(id)),'no invented connections');
 }
 const batches=buildSignalInstances(render.signals,render.approaches);
 assert.equal(records(batches.stopLine).length,expectedCount,'one bar per native physical lane');
 assert.equal(records(batches.pole).length,render.signals.length,'preserve every actual movement head');
 const activeRed=records(batches.red).filter(r=>sameColor(r.slice(5),PALETTE.red)).length;
 const activeGreen=records(batches.green).filter(r=>sameColor(r.slice(5),PALETTE.green)).length;
 assert.equal(activeRed,render.signals.filter(([,s])=>!s.green).length);
 assert.equal(activeGreen,render.signals.filter(([,s])=>s.green).length);
 assert.ok(eastRoute(graph),'native path still reaches east via connector');
 // Stop lines have transverse tangent on each unique approach, never varying
 // orientation with turning connectors. Native graph snapshots remain exact.
 await closeCamera(page);
 await page.screenshot({path:path.join(fixture,'polished-'+label+'.png')});
 const after=await lanes(page,12);
 assert.deepEqual(geometry(after),geometry(graph),'drawing/phase render does not mutate connectivity');
 fs.writeFileSync(path.join(fixture,label+'-native-proof.json'),JSON.stringify({graph:geometry(graph),signals:render.signals,approaches:render.approaches,stopbars:records(batches.stopLine),poles:records(batches.pole),route:eastRoute(graph)},null,2));
 console.log(label,expectedCount,'physical bars',render.signals.length,'movement heads',activeRed,'red',activeGreen,'green',Object.keys(graph).length,'native lanes unchanged');
 return render;
}
async function run(){
 await free(port);await free(simPort);let server=runServer(120);let browser,page;
 try{
  await waitReady(server);browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});
  let c=await pageReady(browser);page=c.page;
  await addRoad(page,[[-120,0],[0,0]]);await waitCount(page,0);
  await addRoad(page,[[0,0],[120,0]]);await waitCount(page,1);
  // Same actual geometry and camera as the earlier straight-join T and X proof.
  await addRoad(page,[[0,-120],[0,0]]);await waitCount(page,nativeCornerMarkings?1:0);
  const t=await verifyApproaches(page,3,'t-junction');
  let north=await addRoad(page,[[0,0],[0,120]]);await waitCount(page,nativeCornerMarkings?1:0);
  const x=await verifyApproaches(page,4,'x-junction');
  await speed(page,32);
  await page.waitForFunction(before=>{
    const current=window.cbReactApp.state.transport.rendering.signalStates;
    const past=Object.fromEntries(before);
    return current.some(([id,s])=>past[id]&&past[id].green!==s.green);
  },x.signals,{timeout:30000});
  await speed(page,1);
  await verifyApproaches(page,4,'x-phase-changed');
  // Force successive native construction batches to queue before ANY temporal
  // action can drain them. Deleting a branch restores deterministic T-junction
  // prototype targets, then creating a new branch restores the X geometry.
  await speed(page,0);
  await delay(500);
  const pausedTick=await page.evaluate(()=>window.cbReactApp.state.time.ticks);
  const initial=await lanes(page,12);
  const removed=[];
  for(let i=0;i<3;i++){
   const project=randomUUID(),id=north;
   await page.evaluate(project=>cbRustBrowser.start_new_project(project),project);
   await page.waitForFunction(p=>!!window.cbReactApp.state.planning.projects[p],project,{timeout:15000});
   await page.evaluate(({project,id})=>cbRustBrowser.set_intent(project,id,'Bulldozed',true),{project,id});
   await page.waitForFunction(p=>window.cbReactApp.state.planning.projects[p]?.undoable_history.length===1,project,{timeout:15000});
   await page.evaluate(p=>cbRustBrowser.implement_project(p),project);
   await page.waitForFunction(id=>window.cbReactApp.state.planning.master.gestures[id]?.[0].intent==='Bulldozed',id,{timeout:15000});
   removed.push(id);
   north=await addRoad(page,[[0,0],[0,120]]);
  }
  assert.equal(await page.evaluate(()=>window.cbReactApp.state.time.ticks),pausedTick,'all six native plan batches queued without a simulation tick');
  assert.deepEqual(geometry(await lanes(page,12)),geometry(initial),'construction actors have not changed during paused queue');
  assert.deepEqual(c.errors,[]);
  await browser.close();browser=null;page=null;
  server.child.stdin.write('stop\n');
  await waitClean(server);
  fs.copyFileSync(path.join(fixture,'server.log'),path.join(fixture,'pending-queue-before-reopen.log'));
  console.log('PASS clean save while six native construction batches still pending');
  await free(port);await free(simPort);server=runServer(100);
  await waitReady(server);browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});
  c=await pageReady(browser);page=c.page;
  await page.waitForFunction(t=>window.cbReactApp.state.time.speed===0&&window.cbReactApp.state.time.ticks===t,pausedTick,{timeout:15000});
  assert.deepEqual(geometry(await lanes(page,12)),geometry(initial),'pending queue retained, exact pre-drain lane actors reopened');
  await page.waitForFunction(({removed,north})=>removed.every(id=>window.cbReactApp.state.planning.master.gestures[id]?.[0].intent==='Bulldozed')&&!!window.cbReactApp.state.planning.master.gestures[north]?.[0].intent.Road,{removed,north},{timeout:15000});
  console.log('PASS exact pending plan state reopened at native tick',pausedTick);

  await speed(page,32);
  // Wait on actual final geometry and all exact native approach predicates;
  // not just master plan acknowledgement or a fixed sleep.
  await page.waitForFunction(t=>window.cbReactApp.state.time.ticks>=t+320,pausedTick,{timeout:30000});
  let settled,previous=null,stable=0;
  for(let i=0;i<20;i++){
   const g=await lanes(page,12);
   const a=await page.evaluate(()=>window.cbReactApp.state.transport.rendering.signalApproaches);
   if(a?.length===4&&eastRoute(g)&&Object.keys(g).length===Object.keys(initial).length){const now=JSON.stringify(geometry(g));stable=now===previous?stable+1:1;previous=now;if(stable>=3){settled=g;break;}}else{stable=0;previous=null;}
   await delay(400);
  }
  assert.ok(settled,'native queue drained into a connected X junction');
  assert.ok(Object.keys(settled).some(id=>!initial[id]),'actual new native lane actors, not a stale pre-queue snapshot');
  assert.ok(Object.keys(initial).some(id=>!settled[id]),'actual old native lane actors removed');
  await speed(page,1);
  await verifyApproaches(page,4,'paused-road-demolition-rebuild');
  const master=await page.evaluate(({removed,north})=>({removed:removed.every(id=>window.cbReactApp.state.planning.master.gestures[id]?.[0].intent==='Bulldozed'),north:!!window.cbReactApp.state.planning.master.gestures[north]?.[0].intent.Road}),{removed,north});
  assert.deepEqual(master,{removed:true,north:true});
  fs.writeFileSync(path.join(fixture,'queue-proof.json'),JSON.stringify({pausedTick,removed,north,initial:geometry(initial),final:geometry(settled),route:eastRoute(settled)},null,2));
  console.log('PASS six native queued road/demolition batches at unchanged tick',pausedTick,'and final connected X junction');
  assert.deepEqual(c.errors,[]);await browser.close();browser=null;page=null;server.child.stdin.write('stop\n');await waitClean(server);
  console.log('PASS actual T/X physical stop bars, grouped movement heads, phase transitions and unchanged directed graph',fixture);
 }catch(e){console.error('E2E failure',e);throw e;}finally{
  if(browser){if(page)await page.screenshot({path:path.join(fixture,'failure.png')}).catch(()=>{});await browser.close();}
  if(server.exit===null){server.child.stdin.write('stop\n');await server.done;}
  fs.writeFileSync(path.join(fixture,'server.log'),server.stdout+'\n'+server.stderr);
 }
}
run().catch(e=>{console.error(e);process.exitCode=1;});
