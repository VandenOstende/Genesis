/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs=require('node:fs');
const path=require('node:path');
const net=require('node:net');
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {randomUUID}=require('node:crypto');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH || 'playwright-core');
const root=path.resolve(__dirname,'..');
const fixture=fs.mkdtempSync(path.join(root,'target','natural-traffic-e2e-'));
const host=process.env.CITYBOUND_TRAFFIC_TEST_HOST||'127.0.0.13', port=Number(process.env.CITYBOUND_TRAFFIC_TEST_PORT||1260), simPort=9999;
const address=`http://${host}:${port}/`;
const exe=process.env.CITYBOUND_SERVER_EXE||path.join(root,'target','release',process.platform==='win32'?'citybound.exe':'citybound');
const ui=process.env.CITYBOUND_TEST_DIST||path.join(root,'cb_browser_ui','target','modern-dist');
fs.cpSync(ui,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});
fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const save=path.join(fixture,'test-city'), marker=path.join(save,'__cb_unclean');
const delay=ms=>new Promise(r=>setTimeout(r,ms));
function free(port){return new Promise((resolve,reject)=>{
 const s=net.createConnection({host,port});s.setTimeout(800);
 s.once('connect',()=>{s.destroy();reject(new Error('Busy test port '+port));});
 s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));
 s.once('timeout',()=>{s.destroy();reject(new Error('Cannot verify port '+port));});
});}
function runServer(seconds){
 const child=spawn(exe,['--mode','local','--bind',`${host}:${port}`,'--bind-sim',`${host}:${simPort}`,'--run-for-seconds',String(seconds),save],{cwd:fixture,windowsHide:true,env:process.env});
 const r={child,stdout:'',stderr:'',exit:null};
 child.stdout.on('data',d=>r.stdout+=d.toString());child.stderr.on('data',d=>r.stderr+=d.toString());
 r.done=new Promise((res,rej)=>{child.once('error',rej);child.once('exit',(code,signal)=>{r.exit=code;res({code,signal});});});
 return r;
}
async function waitReady(s){
 for(let i=0;i<120;i++){
  if(s.exit!==null)throw new Error('Server exited: '+s.stdout+s.stderr);
  if(s.stdout.includes('Simulation running.')&&fs.existsSync(marker)){
   try{if((await fetch(address,{signal:AbortSignal.timeout(1000)})).ok)return;}catch{}
  }
  await delay(250);
 }
 throw new Error('Server did not start');
}
async function speed(page,n){await page.locator('.sim-time .ant-slider-mark-text').filter({hasText:`${n}x`}).click();await page.waitForFunction(n=>window.cbReactApp.state.time.speed===n,n);}
async function telemetry(page){return page.evaluate(()=>{
 const s=window.cbReactApp.state,r=s.transport.rendering,cars=Array.from(r.carInstances||[]),positions=[];
 for(let i=0;i+7<cars.length;i+=8)positions.push(cars.slice(i,i+8));
 return {time:s.time.time,ticks:s.time.ticks,speed:s.time.speed,buildings:Object.keys(s.households.buildingPositions||{}).length,
 roadGroups:r.laneAsphaltGroups.size, buildingPositions:s.households.buildingPositions, carCount:positions.length,positions,carMeshVertices:r.staticMeshes.car.vertices.length,carMeshIndices:r.staticMeshes.car.indices.length};
});}
async function camera(page,target,distance){await page.evaluate(({target,distance})=>window.cbReactApp.boundSetState(s=>window.update(s,{camera:{target:{$set:target},distance:{$set:distance},pitch:{$set:Math.PI*0.36},heading:{$set:Math.PI*0.25}}})),{target,distance});await delay(400);}
async function run(){
 await free(port);await free(simPort);const server=runServer(165);let browser;
 const snapshots=[];const zones=[
  ['Residential',[-160,-35],[-138,0]],['Residential',[-132,-35],[-110,0]],['Residential',[-104,-35],[-82,0]],
  ['Residential',[-76,-35],[-54,0]],['Residential',[-160,0],[-138,35]],['Residential',[-132,0],[-110,35]],
  ['Commercial',[30,-25],[50,0]],['Commercial',[56,-25],[76,0]],['Commercial',[30,0],[50,25]],
  ['Industrial',[100,-35],[125,0]],['Industrial',[130,-35],[155,0]],
  ['Agricultural',[180,50],[285,105]],['Agricultural',[180,110],[285,165]]
 ].map(([kind,a,b])=>({id:randomUUID(),kind,corners:[[a[0],a[1]],[b[0],a[1]],[b[0],b[1]],[a[0],b[1]]]}));
 const existingRoad={id:randomUUID(),corners:[[-360,0],[360,0]]};
 const roads=[{id:randomUUID(),corners:[[0,-360],[0,0]]}, {id:randomUUID(),corners:[[180,-360],[180,360]]},
  {id:randomUUID(),corners:[[0,-180],[180,-180]]}, {id:randomUUID(),corners:[[180,180],[360,180]]}];
 try{
  await waitReady(server);
  browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});
  const page=await browser.newPage({viewport:{width:1920,height:1080}}),errors=[];
  page.on('pageerror',e=>{errors.push(e.message);console.error('Browser error:',e.message);});
  await page.goto(address,{waitUntil:'domcontentloaded'});
  await page.locator('#planning').waitFor({state:'visible',timeout:30000});
  await page.waitForFunction(()=>window.cbReactApp&&window.cbRustBrowser&&window.cbReactApp.state.time.time[0]>0,null,{timeout:25000});
  if(await page.locator('.window.menu').isVisible())await page.locator('.window.menu .close-window').click();
  await page.locator('#planning').click();await page.getByText('Start new project',{exact:true}).click();
  await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];});
  // First build one street, then join a new T and crossing in a distinct later
  // project. Actual native planning APIs, no fixture state injection.
  await page.evaluate(road=>{
   const api=window.cbRustBrowser,p=window.cbReactApp.state.planning.currentProject;
   let intent={Road:api.new_road_intent(1,1)};
   for(const corner of road.corners)intent=api.with_control_point_added(intent,corner,true);
   api.start_new_gesture(p,road.id,intent);
  },existingRoad);
  await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.projects[p.currentProject]?.undoable_history.length>=1;});
  await camera(page,[0,0,0],500);
  await page.getByRole('button',{name:'Implement',exact:true}).click();
  await page.waitForFunction(id=>window.cbReactApp.state.planning.master.gestures?.[id]?.[0].intent.Road,existingRoad.id);
  await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.laneAsphaltGroups.size>0);
  console.log('First committed street:',existingRoad.id);
  await page.getByText('Start new project',{exact:true}).click();
  await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];});
  await page.evaluate(({roads,zones})=>{
   const api=window.cbRustBrowser,p=window.cbReactApp.state.planning.currentProject;
   for(const road of roads){let intent={Road:api.new_road_intent(1,1)};for(const corner of road.corners)intent=api.with_control_point_added(intent,corner,true);api.start_new_gesture(p,road.id,intent);}
   for(const zone of zones){let intent={Zone:api.new_zone_intent(zone.kind)};for(const corner of zone.corners)intent=api.with_control_point_added(intent,corner,true);api.start_new_gesture(p,zone.id,intent);}
  },{roads,zones});
  await page.waitForFunction(n=>{const p=window.cbReactApp.state.planning;return p.projects[p.currentProject]?.undoable_history.length>=n;},roads.length+zones.length,{timeout:30000});
  await page.getByRole('button',{name:'Implement',exact:true}).click();
  const masterHandle=await page.waitForFunction(({ids,zones})=>{const p=window.cbReactApp.state.planning.master.gestures||{};return ids.every(id=>p[id]?.[0].intent.Road)&&zones.every(z=>p[z.id]?.[0].intent.Zone.config.land_use===z.kind)?{roads:ids,zones:zones.length}:false;},{ids:[existingRoad.id,...roads.map(r=>r.id)],zones},{timeout:30000});
  console.log('Native first street preserved, new T/crossings and small frontage zones implemented:',await masterHandle.jsonValue());await masterHandle.dispose();
  await page.locator('#inspection').click();await speed(page,32);
  let firstCars=null;
  for(let i=0;i<100;i++){
   const t=await telemetry(page);snapshots.push(t);
   if(i%5===0||t.carCount>0)console.log('Traffic telemetry',JSON.stringify({time:t.time,ticks:t.ticks,buildings:t.buildings,roadGroups:t.roadGroups,carCount:t.carCount,carMeshVertices:t.carMeshVertices,carMeshIndices:t.carMeshIndices}));
   if(t.carCount>0&&t.buildings>0){firstCars=t;break;}
   await delay(750);
  }
  fs.writeFileSync(path.join(fixture,'natural-traffic-telemetry.json'),JSON.stringify(snapshots,null,2));
  // Read actual building styles and occupancy through native inspection API,
  // which differentiates neighboring-town portals from real residential shops.
  await speed(page,1);
  const buildingIds=Object.keys((await telemetry(page)).buildingPositions);
  const occupancy=[];
  for(const id of buildingIds.slice(0,40)){
   await page.evaluate(id=>{window.cbReactApp.boundSetState(s=>window.update(s,{households:{inspectedBuildingState:{$set:null}}}));window.cbRustBrowser.get_building_info(id);},id);
   try{const info=await page.waitForFunction(()=>window.cbReactApp.state.households.inspectedBuildingState||false,null,{timeout:2000});const record=await info.jsonValue();await info.dispose();occupancy.push({id,...record});}catch{}
  }
  console.log('Native building occupancy:',JSON.stringify(occupancy.map(b=>({style:b.style,households:b.households.length}))));
  fs.writeFileSync(path.join(fixture,'native-building-occupancy.json'),JSON.stringify(occupancy,null,2));
  if(!firstCars){await page.screenshot({path:path.join(fixture,'natural-traffic-no-cars.png')});console.error('Natural-demand observation found no carInstances; not claiming rendering failed.');throw new Error('No naturally generated carInstances during bounded observation');}
  assert.ok(firstCars.carMeshVertices>0&&firstCars.carMeshIndices>0);
  assert.ok(firstCars.positions.every(p=>p.every(Number.isFinite)&&Math.hypot(p[3],p[4])>0.5));
  await speed(page,1);
  let t1=await telemetry(page);if(!t1.positions.length)t1=firstCars;
  const focus=t1.positions[Math.floor(t1.positions.length/2)];
  await camera(page,[focus[0],focus[1],0],75);
  await page.screenshot({path:path.join(fixture,'natural-traffic-car-frame-a.png')});
  await delay(2200);
  const t2=await telemetry(page);snapshots.push(t1,t2);
  console.log('Observed real car buffer before/after:',JSON.stringify({before:t1.positions.slice(0,6),after:t2.positions.slice(0,6)}));
  assert.ok(t2.carCount>0,'Need actual car instances in subsequent frame');
  assert.notDeepEqual(t1.positions,t2.positions,'Natural car position buffer must change over time');
  await page.screenshot({path:path.join(fixture,'natural-traffic-car-frame-b.png')});
  fs.writeFileSync(path.join(fixture,'natural-traffic-telemetry.json'),JSON.stringify(snapshots,null,2));
  assert.deepEqual(errors,[]);
  await browser.close();browser=null;
 } finally {
  if(browser)await browser.close();
  const status=await server.done;fs.writeFileSync(path.join(fixture,'server.log'),server.stdout+'\n'+server.stderr);
  console.log(server.stdout.trim().split('\n').slice(-5).join('\n'));
  assert.equal(status.code,0,server.stderr);assert.ok(server.stdout.includes('City closed cleanly.'));assert.ok(!fs.existsSync(marker));
 }
 console.log('Natural traffic E2E PASS',fixture);
}
run().catch(e=>{console.error(e);process.exitCode=1;});
