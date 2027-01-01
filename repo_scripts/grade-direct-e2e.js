'use strict';
// Normal PlanManager/actual Roads UI acceptance. No fixture bypass, no world mutation outside direct tools.
const fs=require('node:fs'),path=require('node:path'),net=require('node:net'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process'),{randomUUID}=require('node:crypto');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const project=path.resolve(__dirname,'..'),root=fs.mkdtempSync(path.join(project,'target','grade-direct-e2e-')),host=process.env.GENESIS_GRADE_HOST||'127.0.0.58',port=12944,simPort=9999,address=`http://${host}:${port}/`;
const executable=process.env.GENESIS_SERVER_EXE||path.join(project,'target','manager-native','release','genesis.exe');
fs.cpSync(process.env.GENESIS_TEST_DIST||path.join(project,'cb_browser_ui','target','schema12-final-dist'),path.join(root,'cb_browser_ui','dist'),{recursive:true});fs.cpSync(path.join(project,'modding'),path.join(root,'modding'),{recursive:true});
const batchTarget=Number(process.env.GENESIS_GRADE_BATCH_TARGET||500000);
const save=path.join(root,'normal-grade-test-city-'+randomUUID()),marker=path.join(save,'__cb_unclean');
const delay=ms=>new Promise(r=>setTimeout(r,ms));
function free(port){return new Promise((resolve,reject)=>{const s=net.createConnection({host,port});s.setTimeout(800);s.once('connect',()=>{s.destroy();reject(new Error('Busy test port '+port));});s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));s.once('timeout',()=>{s.destroy();reject(new Error('Cannot verify port '+port));});});}
// --curved draws an S over and under the same street, with both ramps partly in a bend.
const curved=process.argv.includes('--curved');
const S=[[0,-160],[0,-120],[60,0],[120,120],[120,200]];
const strokes=curved?{ground:[[-180,0],[330,0]],bridge:S,tunnel:S.map(([x,y])=>[180-x,y]),refused:[[250,200],[250,320],[290,320],[290,200]],because:/too tight/,onBridge:[120,150],onTunnel:[60,150]}
 :{ground:[[-180,0],[180,0]],bridge:[[0,-160],[0,160]],tunnel:[[-160,-160],[160,160]],refused:[[250,200],[340,200]],because:/at least 250 m/,onBridge:[0,80],onTunnel:[90,90]};
let server,browser,page,errors=[],serial=1,networkFrames=[],oversizedReopen=0;
async function startServer(){
 await free(port);await free(simPort);assert(fs.existsSync(executable));
 const env={...process.env};delete env.GENESIS_VERTICAL_FIXTURE;
 const child=spawn(executable,['--mode','local','--bind',`${host}:${port}`,'--bind-sim',`${host}:${simPort}`,'--batch-msg-bytes',String(batchTarget),'--run-for-seconds','420','--managed-stdin',save],{cwd:root,windowsHide:true,env});
 const r={child,stdout:'',stderr:'',exit:null};child.stdout.on('data',d=>r.stdout+=d.toString());child.stderr.on('data',d=>r.stderr+=d.toString());r.done=new Promise((res,rej)=>{child.once('error',rej);child.once('exit',(c,s)=>{r.exit={code:c,signal:s};res(r.exit);});});
 for(let i=0;i<100;i++){if(r.exit)throw Error('server exited '+r.stdout+r.stderr);try{if((await fetch(address,{signal:AbortSignal.timeout(1000)})).ok)return r;}catch{}await delay(200);}child.kill();throw Error('scratch server did not start HTTP');
}
async function stopServer(label){
 if(browser){await browser.close();browser=null;page=null;}
 if(server&&!server.exit){server.child.stdin.write('stop\n');for(let i=0;i<100&&!server.exit;i++)await delay(100);}
 if(server){fs.writeFileSync(path.join(root,`normal-grade-${label}.log`),server.stdout+'\n'+server.stderr);if(!server.exit)server.child.kill();assert(server.exit,'bounded scratch server failed to stop promptly');assert.equal(server.exit.code,0,server.stdout+server.stderr);assert(server.stdout.includes('City closed cleanly.'));assert(!fs.existsSync(marker));}
 server=null;
}
async function openPage(){
 browser=await chromium.launch({headless:true,executablePath:process.env.GENESIS_BROWSER_PATH,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});page=await browser.newPage({viewport:{width:1600,height:1000}});errors=[];networkFrames=[];page.on('pageerror',e=>errors.push(String(e)));page.on('websocket',ws=>ws.on('framereceived',ev=>{if(Buffer.isBuffer(ev.payload))networkFrames.push(ev.payload.length);}));
 await page.route('**/*',r=>{const u=new URL(r.request().url());return u.hostname===host||u.protocol==='data:'||u.protocol==='blob:'?r.continue():r.abort();});
 await page.goto(address,{waitUntil:'domcontentloaded'});await page.locator('#roads').waitFor({state:'visible',timeout:45000});await page.waitForFunction(()=>window.cbReactApp&&window.cbRustBrowser&&window.cbReactApp.state.time.time[0]>0,null,{timeout:90000});
 if(await page.locator('.window.menu').isVisible())await page.locator('.window.menu .close-window').click();
}
const master=()=>page.evaluate(()=>window.cbReactApp.state.planning.master.gestures);
async function camera(distance=1350,pitch=Math.PI*.49,heading=0,target=[0,0,0]){
 await page.evaluate(({distance,pitch,heading,target})=>window.cbReactApp.boundSetState(s=>window.update(s,{camera:{target:{$set:target},distance:{$set:distance},pitch:{$set:pitch},heading:{$set:heading}}})),{distance,pitch,heading,target});await delay(350);
}
async function speed(n){await page.locator('.sim-time .ant-slider-mark-text').filter({hasText:n===0?'||':`${n}x`}).click();await page.waitForFunction(n=>window.cbReactApp.state.time.speed===n,n);}
async function screen(p){
 const c=await page.evaluate(()=>({camera:window.cbReactApp.state.camera,fov:window.cbReactApp.state.settings.camera.verticalFov,w:innerWidth,h:innerHeight}));
 const {distance:d,pitch,heading,target}=c.camera;const a=[-d*Math.cos(pitch)*Math.cos(heading),-d*Math.cos(pitch)*Math.sin(heading),d*Math.sin(pitch)];const eye=target.map((x,i)=>x+a[i]);
 const forward=a.map(x=>-x/d);const right=[Math.sin(heading),-Math.cos(heading),0];const up=[right[1]*forward[2]-right[2]*forward[1],right[2]*forward[0]-right[0]*forward[2],right[0]*forward[1]-right[1]*forward[0]];
 const w=[p[0]-eye[0],p[1]-eye[1],(p[2]||0)-eye[2]];const dot=(x,y)=>x.reduce((s,v,i)=>s+v*y[i],0);const focal=c.h/(2*Math.tan(c.fov*Math.PI/2));const z=dot(w,forward);return [c.w/2+focal*dot(w,right)/z,c.h/2-focal*dot(w,up)/z];
}
async function clickWorld(p){const [x,y]=await screen(p);assert(x>60&&x<1540&&y>110&&y<665,`${p} projects outside safe canvas ${x},${y}`);await page.mouse.click(x,y);await delay(350);}
async function readyTool(){await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];},null,{timeout:45000});}
async function draw(profile,points,valid=true){
 await readyTool();await page.locator('#road-profile-'+profile.toLowerCase()).click();assert.equal(await page.locator('#road-profile-'+profile.toLowerCase()).getAttribute('aria-pressed'),'true');
 const before=Object.keys(await master());
 const project=await page.evaluate(()=>window.cbReactApp.state.planning.currentProject);
 for(let idx=0;idx<points.length;idx++){
  await clickWorld(points[idx]);
  await page.waitForFunction(({project,count})=>{const p=window.cbReactApp.state.planning.projects[project];return p?.undoable_history.length>=count&&Object.values(p.undoable_history.at(-1).gestures).some(g=>g.intent?.Road?.path?.corners?.length>=count);},{project,count:idx+1},{timeout:45000});
 }
 if(profile!=='Ground'){
  // The preview judges and shows the structure before it is built.
  const status=page.locator('[data-testid="structure-status"]');await status.waitFor({timeout:45000});await delay(800);
  assert.equal(await status.getAttribute('data-valid'),String(valid),await status.textContent());
  if(!valid)assert.match(await status.textContent(),strokes.because);
  const look=await page.evaluate(()=>window.cbReactApp.state.camera);
  await camera(330,Math.PI*.2,Math.PI*.2,[60,0,0]);await page.screenshot({path:path.join(root,`preview-${profile}-${valid?'fits':'refused'}.png`)});
  await camera(look.distance,look.pitch,look.heading,look.target);
 }
 await clickWorld(points.at(-1));
 await delay(800);
 const still=await page.evaluate(project=>{const p=window.cbReactApp.state.planning;return p.currentProject===project&&!!p.projects[project];},project);
 if(still&&valid)await clickWorld(points.at(-1));
 if(!valid){await page.getByText(/Invalid structure/).waitFor({timeout:45000});assert(!Object.entries(await master()).some(([id,g])=>!before.includes(id)&&g[0].intent.Road),"invalid road must not be added to actual master plan");await page.getByText('Cancel drawing',{exact:true}).click();await readyTool();return null;}
 const h=await page.waitForFunction(({before,profile})=>Object.entries(window.cbReactApp.state.planning.master.gestures).find(([id,g])=>!before.includes(id)&&g[0].intent.Road&&(g[0].intent.Road.vertical||'Ground')===profile)?.[0]||false,{before,profile},{timeout:45000});const id=await h.jsonValue();await h.dispose();
 const r=(await master())[id][0].intent.Road;assert.equal(r.path.corners.length,points.length,'every clicked point is built');
 for(let i=0;i<points.length;i++)assert(Math.hypot(r.path.corners[i].position[0]-points[i][0],r.path.corners[i].position[1]-points[i][1])<4,`actual road coordinate mismatch: ${JSON.stringify(r.path.corners)}`);
 console.log('Direct UI',profile,id,r.path.corners.map(c=>c.position));return id;
}
async function graph(){const request=serial++;await page.evaluate(q=>cbRustBrowser.request_transport_status(q),request);await page.waitForFunction(q=>window.cbReactApp.state.transport.diagnostics.requestId===q,request,{timeout:45000});await delay(300);return page.evaluate(()=>window.cbReactApp.state.transport.diagnostics.lanes||{});}
function bfs(g,from,to){let q=[[from]],seen=new Set();while(q.length){const p=q.shift(),id=p.at(-1);if(id===to)return p;if(seen.has(id))continue;seen.add(id);for(const n of g[id]?.next||[])if(g[n]&&!seen.has(n))q.push([...p,n]);}return null;}
function signature(g){const key=l=>[...l.start,...l.end,...(l.elevation||[0,0]),l.intersection?1:0].map(x=>Math.round(x*100)/100).join(',');return Object.values(g).map(l=>({key:key(l),next:l.next.filter(id=>g[id]).map(id=>key(g[id])).sort(),previous:l.previous.filter(id=>g[id]).map(id=>key(g[id])).sort()})).sort((a,b)=>a.key.localeCompare(b.key)||JSON.stringify(a).localeCompare(JSON.stringify(b)));}
async function stableGroundGraph(){
 let previous=null,stable=0,live;
 for(let i=0;i<100;i++){
  live=await graph();const sig=signature(live),key=JSON.stringify(sig);if(i%10===0)console.log("Ground construction wait",i,"lanes",Object.keys(live).length,"ticks",await page.evaluate(()=>window.cbReactApp.state.time.ticks));
  if(Object.keys(live).length>=40&&Object.values(live).some(l=>l.next?.length>=3)&&Object.values(live).some(l=>l.signal)){
    stable=key===previous?stable+1:0;if(stable>=2){console.log("Completed ground baseline lanes",Object.keys(live).length);return live;}
  }else stable=0;
  previous=key;await delay(400);
 }
 throw Error("Baseline actual X construction did not settle: "+Object.keys(live||{}).length);
}
function routePair(g,z,forward){const entries=Object.entries(g);const heading=l=>l.end[1]>l.start[1];const into=entries.find(([,l])=>l.elevation?.[0]===0&&l.elevation?.[1]===z&&heading(l)===forward);const out=entries.find(([,l])=>l.elevation?.[0]===z&&l.elevation?.[1]===0&&heading(l)===forward);assert(into&&out,`no native ramp endpoints ${z} ${forward}`);const from=into[1].previous[0],to=out[1].next[0];assert(g[from]&&g[to]);assert(bfs(g,from,to),`actual grade graph disconnected ${z} ${forward}`);return {from,to,z};}
async function routeTests(g,label="first"){
 const routes=[routePair(g,6,true),routePair(g,6,false),routePair(g,-6,true),routePair(g,-6,false)];
 const upper=Object.entries(g).find(([,l])=>l.elevation?.[0]===6&&l.elevation?.[1]===6&&!l.intersection)[0];
 const lowerGround=Object.entries(g).find(([,l])=>l.elevation?.every(z=>z===0)&&!l.intersection&&Math.abs(l.start[1])<5&&l.start[0]<-70)[0];
 assert(!bfs(g,upper,lowerGround));assert(!bfs(g,lowerGround,upper));
 await speed(32);
 // Wait for genuine native routing tables rather than assuming a wall-clock interval.
 let learned=null;let routeWait=0;
 for(let i=0;i<80;i++){
  const live=await graph();routeWait=i;
  if(i%10===0)console.log('Native route convergence sample',i,JSON.stringify(routes.map(r=>({z:r.z,source:live[r.from]?.location,target:live[r.to]?.location,landmark:live[r.to]?.landmark,routes:live[r.from]?.route_links?.length,timeout:live[r.from]?.routing_timeout}))));
  if(routes.every(r=>{const s=live[r.from],d=live[r.to];return s?.location&&d?.location&&s.route_links?.includes(d.location);})&&live[lowerGround]?.location){learned=live;break;}
  await delay(200);
 }
 assert(learned,'Normal native grade routing tables did not converge');console.log('Native route tables ready',routeWait);
 const ids=[];for(const r of [...routes,{from:upper,to:lowerGround,z:null}]){ids.push({id:await page.evaluate(({from,to})=>cbRustBrowser.debug_request_route_trip(from,to,window.cbReactApp.state.time.ticks),r),z:r.z});}
 let results,carMin=0,carMax=0,motionImage=false;
 const startTick=await page.evaluate(()=>window.cbReactApp.state.time.ticks);
 for(let i=0;i<600;i++){
  const sample=await page.evaluate(()=>({results:window.cbReactApp.state.transport.diagnostics.routeResults,ticks:window.cbReactApp.state.time.ticks,carZ:Array.from(window.cbReactApp.state.transport.rendering.carInstances||[]).filter((_,i)=>i%8===2)}));
  results=sample.results;carMin=Math.min(carMin,...sample.carZ);carMax=Math.max(carMax,...sample.carZ);
  if(!motionImage&&sample.carZ.some(z=>z>5.8)){await page.screenshot({path:path.join(root,`normal-grade-moving-cars-${label}.png`)});motionImage=true;}
  if(i%40===0)console.log("Native trip motion",label,"simulated ticks elapsed",sample.ticks-startTick,"observed z",carMin,carMax);
  if(ids.every(a=>results[a.id]?.fate&&results[a.id].fate!=='Pending'))break;await delay(250);
 }
 for(const r of ids){const fate=results[r.id]?.fate;assert(r.z===null?fate==='NoRoute':fate?.startsWith('Success'),JSON.stringify({r,fate}));}
 assert(carMin<=-5.8&&carMax>=5.8,`actual car z ${carMin} ${carMax}`);console.log('Native grade Trips:',JSON.stringify({ids,results,carMin,carMax}));
 return {ids,results,carMin,carMax};
}
async function groundTrip(g){
 const ent=Object.entries(g);
 const a=ent.find(([,l])=>!l.intersection&&l.elevation?.every(z=>z===0)&&l.start[0]<-150&&l.end[0]>l.start[0]&&Math.abs(l.start[1])<5);
 const b=ent.find(([,l])=>!l.intersection&&l.elevation?.every(z=>z===0)&&l.start[0]>-150&&l.start[0]<-90&&l.end[0]>150&&Math.abs(l.start[1])<5);
 assert(a&&b&&bfs(g,a[0],b[0]),"ordinary X route remains after removal");
 for(let i=0;i<100;i++){let live=await graph();if(live[a[0]]?.route_links?.includes(live[b[0]]?.location))break;await delay(200);}
 const id=await page.evaluate(({from,to})=>cbRustBrowser.debug_request_route_trip(from,to,window.cbReactApp.state.time.ticks),{from:a[0],to:b[0]});
 const h=await page.waitForFunction(id=>{const r=window.cbReactApp.state.transport.diagnostics.routeResults[id];return r?.fate&&r.fate!=="Pending"?r:false;},id,{timeout:90000});const result=await h.jsonValue();await h.dispose();assert(result.fate.startsWith("Success"),JSON.stringify(result));console.log("Ordinary ground trip after third reopen",JSON.stringify(result));
}
(async()=>{
 let baseline,bridge,tunnel,groundA,groundB,activeSig;
 try{
  server=await startServer();await openPage();await camera();await page.locator('#roads').click();
  groundA=await draw('Ground',strokes.ground);groundB=await draw('Ground',[[-120,-35],[-120,35]]);await speed(32);await delay(700);const base=await stableGroundGraph();baseline=signature(base);
  await draw('Bridge',strokes.refused,false);
  bridge=await draw('Bridge',strokes.bridge);tunnel=await draw('Tunnel',strokes.tunnel);
  await speed(32);await page.waitForFunction(()=>[...window.cbReactApp.state.transport.rendering.structureAsphaltGroups.values()].flatMap(m=>Array.from(m.vertices)).filter((_,i)=>i%3===2).some(z=>z===-6),null,{timeout:60000});await delay(1000);
  let active;for(let i=0;i<80;i++){active=await graph();if(i%10===0)console.log("Grade construction wait",i,"lanes",Object.keys(active).length);try{if(Object.keys(active).length>=76){for(const z of [6,-6])for(const forward of [true,false])routePair(active,z,forward);break;}}catch(_){}await delay(400);}assert(Object.keys(active).length>=76,"actual native grade actors construction incomplete");activeSig=signature(active);await page.locator("#inspection").click();await camera(150,Math.PI*.09,Math.PI*.13);const results=await routeTests(active);fs.writeFileSync(path.join(root,'normal-grade-route-report.json'),JSON.stringify({baseline,active,results},null,2));
  await speed(1);await camera(150,Math.PI*.09,Math.PI*.13);await page.screenshot({path:path.join(root,'normal-grade-bridge-portal.png')});
  await camera(195,Math.PI*.4,Math.PI*.25);await page.screenshot({path:path.join(root,'normal-grade-terrain-overview.png')});
  await page.locator('#roads').click();await readyTool();await page.locator('#road-tunnel-cutaway').click();assert.equal(await page.locator('#road-tunnel-cutaway').getAttribute('aria-pressed'),'true');await page.locator('#inspection').click();await delay(400);await page.screenshot({path:path.join(root,'normal-grade-cutaway.png')});
  await page.locator('#road-cutaway-close').click();assert(!await page.locator('#road-cutaway-close').count());assert.deepEqual(errors,[]);await stopServer('first');
  server=await startServer();await openPage();await page.waitForFunction(({bridge,tunnel})=>window.cbReactApp.state.planning.master.gestures[bridge]?.[0]?.intent.Road?.vertical==='Bridge'&&window.cbReactApp.state.planning.master.gestures[tunnel]?.[0]?.intent.Road?.vertical==='Tunnel',{bridge,tunnel},{timeout:60000});
  await speed(32);await delay(900);let restored;for(let i=0;i<80;i++){restored=await graph();if(JSON.stringify(signature(restored))===JSON.stringify(activeSig))break;await delay(400);}console.log("Reopen received WebSocket frame max bytes",networkFrames.reduce((a,b)=>Math.max(a,b),0),"configured target",batchTarget);oversizedReopen=networkFrames.reduce((a,b)=>Math.max(a,b),0);assert.deepEqual(signature(restored),activeSig,'normal native grade graph persisted');await camera(150,Math.PI*.09,Math.PI*.13);const reopenedTrips=await routeTests(restored,"reopened");fs.writeFileSync(path.join(root,'normal-grade-reopened-route-report.json'),JSON.stringify(reopenedTrips,null,2));await camera();await page.locator('#bulldozer').click();await readyTool();await clickWorld(strokes.onBridge);await page.waitForFunction(id=>window.cbReactApp.state.planning.master.gestures[id]?.[0]?.intent==='Bulldozed',bridge,{timeout:45000});await readyTool();await clickWorld(strokes.onTunnel);await page.waitForFunction(id=>window.cbReactApp.state.planning.master.gestures[id]?.[0]?.intent==='Bulldozed',tunnel,{timeout:45000});
  await speed(32);await delay(1000);let removed;for(let i=0;i<80;i++){removed=await graph();if(JSON.stringify(signature(removed))===JSON.stringify(baseline))break;await delay(400);}assert.deepEqual(signature(removed),baseline,'exact ordinary ground graph restored after structure demolition');assert((await master())[groundA][0].intent.Road&&(await master())[groundB][0].intent.Road);await page.screenshot({path:path.join(root,'normal-grade-demolished.png')});assert.deepEqual(errors,[]);await stopServer('reopened');
  server=await startServer();await openPage();await page.waitForFunction(({bridge,tunnel})=>window.cbReactApp.state.planning.master.gestures[bridge]?.[0]?.intent==='Bulldozed'&&window.cbReactApp.state.planning.master.gestures[tunnel]?.[0]?.intent==='Bulldozed',{bridge,tunnel},{timeout:60000});await speed(32);let final;for(let i=0;i<80;i++){final=await graph();if(JSON.stringify(signature(final))===JSON.stringify(baseline))break;await delay(400);}assert.deepEqual(signature(final),baseline,'demolition persisted and exact ground graph after third reopen');await groundTrip(final);assert.deepEqual(errors,[]);await stopServer('demolition-reopened');
  console.log('PASS: actual direct normal UI, invalid span rejection, native grade trips, real terrain/cutaway, save/reopen, demolition and exact ground graph. Scratch city',save);
  if(batchTarget<=1024)assert(oversizedReopen>batchTarget,"actual oversized normal plan sync frame observed on reopen");
 }finally{if(page&&server){try{await page.screenshot({path:path.join(root,'normal-grade-failure.png')});fs.writeFileSync(path.join(root,'normal-grade-failure-state.json'),JSON.stringify(await page.evaluate(()=>({master:window.cbReactApp?.state.planning?.master?.gestures,diagnostics:window.cbReactApp?.state.transport?.diagnostics,projects:window.cbReactApp?.state.planning?.projects,currentProject:window.cbReactApp?.state.planning?.currentProject,errors:[] })),null,2));}catch(_){}}
 if(server||browser)await stopServer('cleanup');}
})().catch(e=>{console.error(e);process.exitCode=1;});
