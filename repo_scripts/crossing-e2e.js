/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// A disposable city in a real browser: plan a path over a road through the browser's
// own interface to the city, then watch a car stop for somebody who crosses and drive on afterwards.
const fs=require('node:fs'),path=require('node:path'),net=require('node:net'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process'),{chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..'),base=process.env.GENESIS_TEST_ROOT||path.join(root,'target');fs.mkdirSync(base,{recursive:true});
const fixture=fs.mkdtempSync(path.join(base,'crossing-e2e-'));
const host=process.env.GENESIS_TEST_HOST||'127.0.0.93',port=13293,simPort=9999,address=`http://${host}:${port}/`,runSeconds=Number(process.env.GENESIS_CROSSING_SECONDS||900);
const exe=process.env.GENESIS_SERVER_EXE,ui=process.env.GENESIS_TEST_DIST;
fs.cpSync(ui,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const save=path.join(fixture,'test-city'),marker=path.join(save,'__cb_unclean'),delay=ms=>new Promise(r=>setTimeout(r,ms));
const uid=i=>`93000000-0000-4000-8000-${String(i).padStart(12,'0')}`;
const roads=[{id:uid(1),corners:[[-300,0],[300,0]]},{id:uid(2),corners:[[-250,-160],[-250,0]]}];
// Who lives between the crossings walks to the shops over there; the others drive.
const XS=[-80,0,80];const paths=[{active:'Shared',id:uid(50),corners:[[-110,35],[110,35]]},{active:'Shared',id:uid(51),corners:[[-110,-35],[110,-35]]}];
const zone=(kind,x,y,w,d,i)=>({kind,id:uid(100+i),corners:[[x,y],[x+w,y],[x+w,y+d],[x,y+d]]});
const zones=[];for(let x=-225;x<=195;x+=30)if(XS.every(c=>x>c+2||x+24<c-2)){zones.push(zone('Residential',x,0,24,39,zones.length));zones.push(zone([-45,15].includes(x)?'Commercial':[-165,135].includes(x)?'Industrial':'Residential',x,-39,24,39,zones.length));}
for(const x of [-225,-80,70,200])zones.push(zone('Agricultural',x,-240,60,110,zones.length));
function free(){return new Promise((resolve,reject)=>{const s=net.createConnection({host,port});s.once('connect',()=>{s.destroy();reject(new Error('Busy test port'));});s.once('error',()=>resolve());});}
function run(){const child=spawn(exe,['--mode','local','--bind',`${host}:${port}`,'--bind-sim',`${host}:${simPort}`,'--run-for-seconds',String(runSeconds),'--managed-stdin',save],{cwd:fixture,windowsHide:true});const r={child,out:'',exit:null};child.stdout.on('data',d=>r.out+=d);child.stderr.on('data',d=>r.out+=d);r.done=new Promise((ok,no)=>{child.once('error',no);child.once('exit',code=>{r.exit=code;ok(code);});});return r;}
async function ready(s){for(let i=0;i<120;i++){if(s.exit!==null)throw new Error(s.out);if(s.out.includes('Simulation running.')&&fs.existsSync(marker))try{if((await fetch(address)).ok)return;}catch{}await delay(250);}throw new Error('Server did not start');}
async function stop(s){if(s.exit===null)s.child.stdin.write('stop\n');const code=await s.done;fs.writeFileSync(path.join(fixture,'server.log'),s.out);assert.equal(code,0);assert.ok(!fs.existsSync(marker));}
async function open(browser){const page=await browser.newPage({viewport:{width:1600,height:1000}}),errors=[];page.on('pageerror',e=>errors.push(e.message));await page.goto(address,{waitUntil:'domcontentloaded'});await page.waitForFunction(()=>window.cbReactApp&&window.cbRustBrowser&&window.cbReactApp.state.time.time[0]>0,null,{timeout:30000});if(await page.locator('.window.menu').isVisible())await page.locator('.window.menu .close-window').click();return{page,errors};}
async function speed(page,n){await page.evaluate(n=>window.cbRustBrowser.set_sim_speed(n),n);await page.waitForFunction(n=>window.cbReactApp.state.time.speed===n,n,{timeout:120000});}
async function plan(page,items,project){await page.evaluate(id=>window.cbRustBrowser.start_new_project(id),project);await page.waitForFunction(id=>!!window.cbReactApp.state.planning.projects[id],project);await page.evaluate(({items,project})=>{const api=window.cbRustBrowser;for(const i of items){let intent=i.active?{ActivePath:api.new_active_path_intent(i.active)}:i.kind?{Zone:api.new_zone_intent(i.kind)}:{Road:api.new_road_intent(1,1)};for(const c of i.corners)intent=api.with_control_point_added(intent,c,true);api.start_new_gesture(project,i.id,intent);}},{items,project});await page.waitForFunction(({project,n})=>window.cbReactApp.state.planning.projects[project]?.undoable_history.length>=n,{project,n:items.length},{timeout:30000});await page.evaluate(id=>window.cbRustBrowser.implement_project(id),project);await page.waitForFunction(items=>items.every(i=>window.cbReactApp.state.planning.master.gestures?.[i.id]),items,{timeout:40000});}
const look=page=>page.evaluate(()=>{const s=window.cbReactApp.state,r=s.transport.rendering,c=Array.from(r.carInstances||[]),cars=[];for(let i=0;i<c.length;i+=8)cars.push([c[i],c[i+1],c[i+3],c[i+4]]);return{ticks:s.time.ticks,agents:r.activeMobility,crossings:r.crossings,unusable:r.unusableCrossings,cars};});
async function camera(page,target,distance){await page.evaluate(({target,distance})=>window.cbReactApp.boundSetState(s=>window.update(s,{camera:{target:{$set:target},distance:{$set:distance},pitch:{$set:Math.PI*.32},heading:{$set:Math.PI*.5}}})),{target,distance});await delay(400);}
(async()=>{await free();let server=run(),browser,client;try{
 await ready(server);browser=await chromium.launch({headless:true,executablePath:process.env.GENESIS_BROWSER_PATH});client=await open(browser);let {page}=client;
 await speed(page,0);await plan(page,[...roads,...paths],uid(900));await speed(page,1);await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.laneAsphaltGroups.size>0,null,{timeout:30000});
 await plan(page,[...XS.map((x,i)=>({active:'Shared',id:uid(60+i),corners:[[x,-35],[x,35]]})),...zones],uid(901));
 await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.crossings.length===3,null,{timeout:30000});
 await camera(page,[0,0,0],60);await page.screenshot({path:path.join(fixture,'crossing-empty.png')});console.log('PASS a path over a road becomes a crossing');
 // Inside the page, so that nothing is missed: fast while nobody walks, slow
 // near the crossing, and paused once a car waits for somebody on the road.
 await page.evaluate(XS=>{const near=(x,y)=>XS.some(c=>Math.abs(x-c)<12)&&Math.abs(y)<30;let last=null,wait=0;window.__watch={crossed:0,hit:null,bad:null,after:null,on:new Set(),done:false};
  const set=n=>{if(n!==last||wait++>120){last=n;wait=0;window.cbRustBrowser.set_sim_speed(n);}};
  const step=()=>{const w=window.__watch;if(w.done)return;requestAnimationFrame(step);const s=window.cbReactApp.state,r=s.transport.rendering,c=r.carInstances||[],cars=[];for(let i=0;i<c.length;i+=8)cars.push([c[i],c[i+1],c[i+3],c[i+4]]);
   const people=r.activeMobility.filter(a=>Math.abs(a.position[1])<3.2&&XS.some(c=>Math.abs(a.position[0]-c)<3));
   for(const p of people){if(!w.on.has(p.trip)){w.on.add(p.trip);w.crossed++;}for(const k of cars)if(Math.abs(k[1])<4&&Math.abs(k[0]-p.position[0])<2.2)w.bad={p,k};}
   if(!w.hit)for(const p of people){const x=XS.find(c=>Math.abs(p.position[0]-c)<3),k=cars.find(k=>{const d=(x-k[0])*Math.sign(k[2]);return Math.abs(k[1])<4&&d>3&&d<9;});if(k){w.hit={x,car:k,person:p,tick:s.time.ticks};break;}}
   if(w.hit&&!w.resume){set(0);return;}
   // Follow this very car: the nearest one in its lane, small steps only.
   if(w.hit&&!w.after){const d=Math.sign(w.hit.car[2]),last=w.track||w.hit.car,k=cars.filter(k=>Math.abs(k[1]-last[1])<1&&Math.abs(k[0]-last[0])<8).sort((a,b)=>Math.abs(a[0]-last[0])-Math.abs(b[0]-last[0]))[0];
    if(!k)w.lost=true;else{if(k[0]!==last[0])(w.trail=w.trail||[]).push([s.time.ticks,Math.round((k[0]-w.hit.x)*d*10)/10]);w.track=k;if((k[0]-w.hit.x)*d>6)w.after={car:k,tick:s.time.ticks};}}
   if(w.after){set(0);return;}
   set(w.hit||r.activeMobility.some(a=>near(...a.position))?1:r.activeMobility.length?4:16);};step();},XS);
 const progress=setInterval(()=>page.evaluate(()=>{const s=window.cbReactApp.state,r=s.transport.rendering;return{tick:s.time.ticks,cars:(r.carInstances||[]).length/8,people:r.activeMobility.length,crossed:window.__watch.crossed};}).then(x=>console.log('PROGRESS',JSON.stringify(x))).catch(()=>{}),30000);
 try{await page.waitForFunction(()=>window.__watch.hit||window.__watch.bad,null,{timeout:(runSeconds-120)*1000,polling:500});}finally{clearInterval(progress);}
 await delay(800);const x=await page.evaluate(()=>(window.__watch.hit||{x:0}).x);await camera(page,[x,0,0],45);await page.screenshot({path:path.join(fixture,'car-waits.png')});
 await page.evaluate(()=>{window.__watch.resume=true;});
 await page.waitForFunction(()=>window.__watch.after||window.__watch.bad||window.__watch.lost,null,{timeout:60000});await page.screenshot({path:path.join(fixture,'car-drives-on.png')});
 const proof=await page.evaluate(()=>{const w=window.__watch;w.done=true;return{crossed:w.crossed,hit:w.hit,after:w.after,trail:w.trail,bad:w.bad};});
 assert.equal(proof.bad,null,'a car on an occupied crossing');assert.ok(proof.after,'lost sight of the car');console.log('PASS a car waits for somebody who crosses and drives on',JSON.stringify(proof));
 // Close and reopen the city: the crossing is still there.
 const before=await look(page);assert.deepEqual(client.errors,[]);await browser.close();browser=null;await stop(server);server=run();await ready(server);browser=await chromium.launch({headless:true,executablePath:process.env.GENESIS_BROWSER_PATH});client=await open(browser);page=client.page;
 await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.crossings.length===3,null,{timeout:30000});assert.deepEqual((await look(page)).crossings[0].points,before.crossings[0].points);assert.deepEqual(client.errors,[]);console.log('PASS crossing after reopening');
 console.log('FIXTURE',fixture);
}catch(e){if(browser&&client)await client.page.screenshot({path:path.join(fixture,'failure.png')}).catch(()=>{});console.log('FIXTURE',fixture);throw e;}finally{if(browser)await browser.close();if(server.exit===null)await stop(server);}})().catch(e=>{console.error(e);process.exitCode=1;});
