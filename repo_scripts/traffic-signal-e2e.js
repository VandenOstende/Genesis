/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process'),{randomUUID}=require('node:crypto');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..'),fixture=fs.mkdtempSync(path.join(root,'target','signal-route-e2e-'));
const host=process.env.CITYBOUND_SIGNAL_TEST_HOST||'127.0.0.13',port=Number(process.env.CITYBOUND_SIGNAL_TEST_PORT||1260),simPort=9999,address=`http://${host}:${port}/`;
const exe=process.env.CITYBOUND_SERVER_EXE||path.join(root,'target','release',process.platform==='win32'?'citybound.exe':'citybound');
const ui=process.env.CITYBOUND_TEST_DIST||path.join(root,'cb_browser_ui','target','modern-dist');
fs.cpSync(ui,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const save=path.join(fixture,'test-city'), marker=path.join(save,'__cb_unclean'),delay=ms=>new Promise(r=>setTimeout(r,ms));
function free(port){return new Promise((resolve,reject)=>{const s=net.createConnection({host,port});s.setTimeout(800);s.once('connect',()=>{s.destroy();reject(new Error('Busy test port '+port));});s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));s.once('timeout',()=>{s.destroy();reject(new Error('Cannot verify port '+port));});});}
function runServer(seconds){const child=spawn(exe,['--mode','local','--bind',`${host}:${port}`,'--bind-sim',`${host}:${simPort}`,'--run-for-seconds',String(seconds),save],{cwd:fixture,windowsHide:true,env:process.env});const r={child,stdout:'',stderr:'',exit:null};child.stdout.on('data',d=>r.stdout+=d.toString());child.stderr.on('data',d=>r.stderr+=d.toString());r.done=new Promise((res,rej)=>{child.once('error',rej);child.once('exit',(code,signal)=>{r.exit=code;res({code,signal});});});return r;}
async function waitReady(s){for(let i=0;i<120;i++){if(s.exit!==null)throw new Error('Server exited: '+s.stdout+s.stderr);if(s.stdout.includes('Simulation running.')&&fs.existsSync(marker)){try{if((await fetch(address,{signal:AbortSignal.timeout(1000)})).ok)return;}catch{}}await delay(250);}throw new Error('Server did not start');}
async function speed(page,n){await page.locator('.sim-time .ant-slider-mark-text').filter({hasText:`${n}x`}).click();await page.waitForFunction(n=>window.cbReactApp.state.time.speed===n,n);}
async function camera(page,target,distance){await page.evaluate(({target,distance})=>window.cbReactApp.boundSetState(s=>window.update(s,{camera:{target:{$set:target},distance:{$set:distance},pitch:{$set:Math.PI*0.32},heading:{$set:Math.PI*0.25}}})),{target,distance});await delay(400);}
async function pageReady(browser){const page=await browser.newPage({viewport:{width:1920,height:1080}}),errors=[];page.on('pageerror',e=>{errors.push(e.message);console.error('Browser error:',e.message);});await page.goto(address,{waitUntil:'domcontentloaded'});await page.locator('#planning').waitFor({state:'visible',timeout:30000});await page.waitForFunction(()=>window.cbReactApp&&window.cbRustBrowser&&window.cbReactApp.state.time.time[0]>0,null,{timeout:25000});if(await page.locator('.window.menu').isVisible())await page.locator('.window.menu .close-window').click();return {page,errors};}
async function newProject(page){await page.getByText('Start new project',{exact:true}).click();await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];});}
async function plan(page,roads){await page.evaluate(roads=>{const api=window.cbRustBrowser,p=window.cbReactApp.state.planning.currentProject;for(const road of roads){let intent={Road:api.new_road_intent(1,1)};for(const corner of road.corners)intent=api.with_control_point_added(intent,corner,true);api.start_new_gesture(p,road.id,intent);}},roads);await page.waitForFunction(n=>{const p=window.cbReactApp.state.planning;return p.projects[p.currentProject]?.undoable_history.length>=n;},roads.length,{timeout:20000});await page.getByRole('button',{name:'Implement',exact:true}).click();await page.waitForFunction(ids=>ids.every(id=>window.cbReactApp.state.planning.master.gestures?.[id]?.[0].intent.Road),roads.map(r=>r.id),{timeout:20000});}
let requestId=0;
async function lanes(page,min=3){
 const id=++requestId;await page.evaluate(id=>window.cbRustBrowser.request_transport_status(id),id);
 await page.waitForFunction(({id,min})=>{const d=window.cbReactApp.state.transport.diagnostics;return d.requestId===id&&Object.keys(d.lanes).length>=min;},{id,min},{timeout:20000});
 let previous=-1,unchanged=0,graph;
 for(let i=0;i<8;i++){graph=await page.evaluate(()=>window.cbReactApp.state.transport.diagnostics.lanes);const n=Object.keys(graph).length;if(n===previous)unchanged++;else unchanged=0;previous=n;if(unchanged>=2)break;await delay(180);}
 return graph;
}
function pathTo(graph,source,target){const queue=[[source]],visited=new Set([source]);while(queue.length){const path=queue.shift(),id=path.at(-1);if(id===target)return path;for(const next of graph[id]?.next||[]){if(!visited.has(next)&&graph[next]){visited.add(next);queue.push([...path,next]);}}}return null;}
function isNear(a,b,epsilon=5){return Math.abs(a-b)<epsilon;}
function chooseTPath(graph){
 // The new branch points north into the existing east/west road at (0,0).
 const entries=Object.entries(graph);
 const sources=entries.filter(([,l])=>!l.intersection&&isNear(l.start[0],0)&&isNear(l.end[0],0)&&l.start[1]<-20&&l.end[1]>-25&&l.end[1]<0&&l.end[1]>l.start[1]);
 const targets=entries.filter(([,l])=>!l.intersection&&isNear(l.start[1],0)&&isNear(l.end[1],0)&&l.start[0]>0&&l.start[0]<25&&l.end[0]>40);
 for(const [from] of sources)for(const [to] of targets){const route=pathTo(graph,from,to);if(route&&route.length<=4&&route.slice(1,-1).some(id=>graph[id].intersection&&Math.hypot(...graph[id].start)<25))return {from,to,route};}
 return null;
}
async function waitClean(server){const r=await server.done;fs.writeFileSync(path.join(fixture,'server.log'),server.stdout+'\n'+server.stderr);console.log(server.stdout.trim().split('\n').slice(-5).join('\n'));assert.equal(r.code,0,server.stderr);assert.ok(server.stdout.includes('City closed cleanly.'));assert.ok(!fs.existsSync(marker));}
async function run(){
 await free(port);await free(simPort);const server=runServer(145);let browser;
 const existing={id:randomUUID(),corners:[[-180,0],[180,0]]};
 const added=[{id:randomUUID(),corners:[[0,-180],[0,0]]},{id:randomUUID(),corners:[[100,-180],[100,180]]}];
 try{
  await waitReady(server);browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});const {page,errors}=await pageReady(browser);
  await page.locator('#planning').click();await newProject(page);await plan(page,[existing]);
  await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.laneAsphaltGroups.size>0);
  const baseGraph=await lanes(page,2);console.log('First committed street native lanes',Object.keys(baseGraph).length);
  // Existing street is committed before the endpoint of the second project is joined.
  await newProject(page);await plan(page,added);await page.locator('#inspection').click();await speed(page,32);
  console.log('Second committed project contains new T and crossing',added.map(r=>r.id));
  await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.signalStates.length>3,null,{timeout:30000});
  await delay(800);await speed(page,4);
  let graph,connection;
  for(let i=0;i<18;i++){
   graph=await lanes(page,18);connection=chooseTPath(graph);
   console.log('Native graph sample',Object.keys(graph).length,'variable signals',Object.values(graph).filter(l=>l.signal).length,'T route',!!connection);
   if(connection&&Object.values(graph).filter(l=>l.signal).length>3)break;await delay(500);
  }
  fs.writeFileSync(path.join(fixture,'native-lane-graph.json'),JSON.stringify(graph,null,2));
  assert.ok(connection,'Native directed lane graph has no route from new branch into existing street');
  console.log('Verified actual directed T-junction links:',JSON.stringify(connection),JSON.stringify(connection.route.map(id=>({id,start:graph[id].start,end:graph[id].end,intersection:graph[id].intersection}))));
  await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.signalStates.length>3,null,{timeout:30000});
  const signalA=await page.evaluate(()=>window.cbReactApp.state.transport.rendering.signalStates);
  assert.ok(signalA.every(([,s])=>Math.hypot(s.entry[0]+180,s.entry[1])>20&&Math.hypot(s.entry[0]-180,s.entry[1])>20&&Math.hypot(s.entry[0],s.entry[1]+180)>20),'No dead-end cap signals at isolated ends');
  console.log('Actual connector signal count',signalA.length);
  assert.ok(signalA.some(([,s])=>s.green)&&signalA.some(([,s])=>!s.green));
  await camera(page,[0,0,0],45);await speed(page,1);await page.screenshot({path:path.join(fixture,'traffic-signal-t-junction.png')});
  await camera(page,[100,0,0],42);await page.screenshot({path:path.join(fixture,'traffic-signal-phase-a.png')});
  const stateA=await page.evaluate(()=>window.cbReactApp.state.transport.rendering.signalStates);
  await speed(page,32);
  const changes=await page.waitForFunction(before=>{const current=window.cbReactApp.state.transport.rendering.signalStates;const byId=Object.fromEntries(before);const changed=current.filter(([id,s])=>byId[id]&&byId[id].green!==s.green);return changed.length?changed:false;},stateA,{timeout:30000});
  console.log('Same actual signal IDs change according to native phase:',JSON.stringify((await changes.jsonValue()).slice(0,6)));await changes.dispose();
  await speed(page,1);await page.screenshot({path:path.join(fixture,'traffic-signal-phase-b.png')});
  // Explicit native Trip diagnostic, separate from natural-demand test. Route
  // listener records actual success/failure; car IDs in snapshot are native.
  await speed(page,32);
  const trip=await page.evaluate(({from,to})=>window.cbRustBrowser.debug_request_route_trip(from,to,window.cbReactApp.state.time.ticks),connection);
  console.log('Explicit simulated T route test trip',trip);
  const tripObservations=[];let result;
  for(let i=0;i<45;i++){
   const snapshot=await lanes(page,10);
   for(const [laneId,l] of Object.entries(snapshot))for(const car of l.cars||[])if(car.trip===trip){tripObservations.push({laneId,position:car.position,intersection:l.intersection});}
   result=await page.evaluate(trip=>window.cbReactApp.state.transport.diagnostics.routeResults[trip],trip);
   if(result?.fate&&result.fate!=='Pending')break;
   await delay(200);
  }
  fs.writeFileSync(path.join(fixture,'native-route-trip.json'),JSON.stringify({trip,connection,observations:tripObservations,result},null,2));
  console.log('Actual routed trip outcome:',JSON.stringify(result),'observations',JSON.stringify(tripObservations));
  assert.ok(result?.fate?.startsWith('Success'),'Native test route must complete, not merely have adjacent meshes');
  assert.ok(tripObservations.some(c=>c.intersection)||connection.route.length>=3,'Expected real intersection connector in verified route');
  assert.deepEqual(errors,[]);
  await browser.close();browser=null;await waitClean(server);
  const reopen=runServer(28);await waitReady(reopen);browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});const restored=await pageReady(browser);
  await restored.page.locator('#planning').click();await restored.page.waitForFunction(ids=>ids.every(id=>window.cbReactApp.state.planning.master.gestures?.[id]?.[0].intent.Road),[existing.id,...added.map(r=>r.id)],{timeout:15000});
  await restored.page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.signalStates.length>3,null,{timeout:15000});
  const restoredGraph=await lanes(restored.page,10);assert.ok(chooseTPath(restoredGraph),'T graph survives clean reopen');
  await restored.page.locator('#inspection').click();await camera(restored.page,[100,0,0],42);await restored.page.screenshot({path:path.join(fixture,'traffic-signal-reopened.png')});
  assert.deepEqual(restored.errors,[]);await browser.close();browser=null;await waitClean(reopen);
  console.log('Signal, real T-route and reopen PASS',fixture);
 }catch(error){
  console.error('Signal route failure',error);
  if(browser){try{const pages=browser.contexts().flatMap(c=>c.pages());if(pages.length){const latest=pages.at(-1);await latest.screenshot({path:path.join(fixture,'signal-route-failure.png')});const debug=await latest.evaluate(()=>({diagnostics:window.cbReactApp?.state.transport?.diagnostics,signals:window.cbReactApp?.state.transport?.rendering?.signalStates,planning:window.cbReactApp?.state.planning?.master?.gestures}));fs.writeFileSync(path.join(fixture,'signal-route-failure.json'),JSON.stringify(debug,null,2));}}catch(e){console.error('Diagnostic screenshot failed',e.message);}}
  throw error;
 }finally{if(browser)await browser.close();if(server.exit===null)await waitClean(server);}
}
run().catch(e=>{console.error(e);process.exitCode=1;});
