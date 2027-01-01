/* SPDX-License-Identifier: AGPL-3.0-only */
// Reproduce tight self-crossing preview from Kevin's screen capture, plus
// a multi-lane intersection and save/reopen, on an isolated native city.
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const project=path.resolve(__dirname,'..'),root=fs.mkdtempSync(path.join(project,'target','road-loop-e2e-'));
const host=process.env.GENESIS_ROAD_LOOP_HOST||'127.0.0.59',port=12879,simPort=9999,url='http://'+host+':'+port+'/';
const save=path.join(root,'test-city'), marker=path.join(save,'__cb_unclean');
const exe=process.env.GENESIS_SERVER_EXE,dist=process.env.GENESIS_TEST_DIST;
const baseline=process.env.GENESIS_ROAD_LOOP_BASELINE==='1';
fs.cpSync(dist,path.join(root,'cb_browser_ui','dist'),{recursive:true});fs.cpSync(path.join(project,'modding'),path.join(root,'modding'),{recursive:true});
const delay=ms=>new Promise(r=>setTimeout(r,ms));
let server,browser,page,errors=[];
async function free(p){await new Promise((resolve,reject)=>{let s=net.createConnection({host,port:p});s.setTimeout(800);s.once('connect',()=>{s.destroy();reject(Error('Port busy '+p));});s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));s.once('timeout',()=>{s.destroy();reject(Error('Cannot verify port'));});});}
async function start(){
 await free(port);await free(simPort);let child=spawn(exe,['--mode','local','--bind',host+':'+port,'--bind-sim',host+':'+simPort,'--run-for-seconds','180','--managed-stdin',save],{cwd:root,windowsHide:true,env:process.env});
 server={child,out:'',exit:null}; child.stdout.on('data',d=>server.out+=d);child.stderr.on('data',d=>server.out+=d);child.once('exit',c=>server.exit=c);
 for(let n=0;n<150;n++){if(server.exit!==null)throw Error(server.out);try{if((await fetch(url,{signal:AbortSignal.timeout(1000)})).ok&&fs.existsSync(marker))return;}catch{}await delay(200);}throw Error('Native server not ready');
}
async function stop(){
 if(browser){await browser.close();browser=null;}
 if(server&&server.exit===null){server.child.stdin.write('stop\n');for(let n=0;n<120&&server.exit===null;n++)await delay(100);}
 if(server){fs.writeFileSync(path.join(root,'server-'+Date.now()+'.log'),server.out);assert.equal(server.exit,0);assert(server.out.includes('City closed cleanly.'));assert(!fs.existsSync(marker));server=null;}
}
async function open(){
 browser=await chromium.launch({headless:true,executablePath:process.env.GENESIS_BROWSER_PATH,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
 page=await browser.newPage({viewport:{width:1600,height:1000}});errors=[];
 page.on('pageerror',e=>{errors.push(e.message);console.error('pageerror',e.message);});
 await page.route('**/*',r=>{let u=new URL(r.request().url());return u.hostname===host||u.protocol==='blob:'||u.protocol==='data:'?r.continue():r.abort()});
 await page.goto(url);await page.locator('#roads').waitFor({state:'visible',timeout:45000});
 await page.waitForFunction(()=>window.cbReactApp&&window.cbRustBrowser&&window.cbReactApp.state.time.time[0]>0,null,{timeout:35000});
 if(await page.locator('.window.menu').isVisible())await page.locator('.window.menu .close-window').click();
}
const master=()=>page.evaluate(()=>window.cbReactApp.state.planning.master.gestures);
async function readyTool(){await page.waitForFunction(()=>{let p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];},null,{timeout:15000});}
async function snapshot(){
 const v=await page.evaluate(()=>{
 let p=window.cbReactApp.state.planning.rendering.currentPreview;let r=window.cbReactApp.state.transport.rendering;
 let meshes=[...Object.values(p.surfaceGroups).flatMap(m=>[...m.values()]),...p.lanesToConstructMarkerGroups.values(),...p.lanesToConstructMarkerGapsGroups.values()];
 let bad=meshes.some(m=>m.vertices.length/3>2000||Array.from(m.indices).some(i=>i>=m.vertices.length/3));
 return {previewVertices:meshes.reduce((n,m)=>n+m.vertices.length/3,0),previewGroups:meshes.filter(m=>m.indices.length>0).length,bad,liveIndices:[...r.laneAsphaltGroups.values()].reduce((s,m)=>s+m.indices.length,0),red:!!document.querySelector('#errors.errorsHappened')};
 });
 if(errors.length||v.red)throw Error('Browser failed: '+errors.join('; '));assert.equal(v.bad,false);return v;
}
async function check(){await delay(250);const s=await snapshot();console.log(JSON.stringify(s));return s;}
async function draw(points,options={}){
 await readyTool();const before=Object.keys(await master());let proj=await page.evaluate(()=>window.cbReactApp.state.planning.currentProject);
 for(let i=0;i<points.length;i++){
  const p=points[i];await page.mouse.move(...p,{steps:10});await delay(450);await check();await page.mouse.click(...p);await delay(500);await check();
    await page.waitForFunction(({proj,n,previewOnly,baseline})=>window.cbReactApp.state.planning.projects[proj]?.undoable_history.length>=n||(!baseline&&previewOnly&&document.querySelector('.cb-direct-status')?.textContent.includes('Invalid road:')),{proj,n:i+1,previewOnly:!!options.previewOnly,baseline},{timeout:12000});
  if(!baseline&&options.previewOnly&&i===2)await page.screenshot({path:path.join(root,'normal-curved-preview.png')});
 }
 if(options.hover)for(let p of options.hover){await page.mouse.move(...p,{steps:12});await delay(450);await check();}
 if(options.previewOnly){await page.screenshot({path:path.join(root,'curved-preview.png')});if(baseline){await page.getByText('Cancel drawing',{exact:true}).click();await readyTool();}else{await page.keyboard.press('Escape');await page.waitForFunction(()=>document.querySelector('#inspection')?.getAttribute('aria-pressed')==='true'&&!window.cbReactApp.state.planning.currentProject);await page.waitForFunction(proj=>!window.cbReactApp.state.planning.projects[proj],proj);assert(!(await master())[proj]);await page.locator('#roads').click();await readyTool();}return;}
 await page.mouse.click(...points.at(-1));await delay(350);await check();
 let h=await page.waitForFunction(before=>Object.entries(window.cbReactApp.state.planning.master.gestures).find(([id,g])=>!before.includes(id)&&g[0].intent.Road)?.[0]||false,before,{timeout:30000});
 let id=await h.jsonValue();await h.dispose();await readyTool();if(!baseline){const valid=await page.evaluate(id=>{const r=window.cbReactApp.state.planning.master.gestures[id][0].intent;return cbRustBrowser.road_shape_validation(r,r.Road.path.corners.map(c=>c.position));},id);assert(valid,'real committed path must pass all authored points in order');}return id;
}
(async()=>{
 try{
 await start();await open();await page.locator('#roads').click();await readyTool();await page.locator('#road-preset-two-way-2').click();
 if(!baseline && process.env.GENESIS_CHECK_SELF_CROSS==='1'){
   const result=await page.evaluate(()=>{
     const api=window.cbRustBrowser;
     function test(pts){const intent=api.fit_ground_road({Road:api.new_road_intent(1,1)},pts);return !!intent&&api.road_shape_validation(intent,pts);}
     return {curve:test([[0,0],[100,0],[140,50]]),cross:test([[-250,0],[40,0],[80,40],[40,80],[0,40],[0,-250]]),alongside:test([[0,0],[100,0],[100,5],[0,5]])};
   });
   assert.deepEqual(result,{curve:true,cross:true,alongside:false});console.log('Smooth curve and self-crossing accepted / overlap rejected',result);
 }
 // Repeated cursor movement crossing/reapproaching the existing straight
 // segment of the same in-progress curved road. Test cancel and redraw.
 try {
  await draw([[250,330],[1050,330],[1250,560],[1120,620],[1000,330]],{hover:[[1030,331],[1050,330],[1060,335],[1070,365],[1150,480],[1300,520],[1450,620],[1450,430],[1000,350],[990,340]],previewOnly:true});
 } catch(e){if(baseline&&(String(e).includes('New meshes too big')||errors.some(e=>e.includes('New meshes too big')))){console.log('CONFIRMED ORIGINAL MESH PANIC',e.message,root);await page.screenshot({path:path.join(root,'original-crash.png')}).catch(()=>{});return;}throw e;}
 if(baseline){console.log('First replay did not reproduce, continuing with larger road layout.');}
 // Native committed curving road and six-lane crossing.
 // Every visible construction tool returns immediately to selection with Esc.
 if(!baseline){
  for(const tool of ['zoning','parking','paths','bulldozer','roads']){
    await page.locator('#'+tool).click();await readyTool();
    await page.keyboard.press('Escape');
    await page.waitForFunction(()=>document.querySelector('#inspection')?.getAttribute('aria-pressed')==='true'&&!window.cbReactApp.state.planning.currentProject);
    await page.waitForFunction(()=>Object.keys(window.cbReactApp.state.planning.projects).length===0);
    console.log('ESC selection',tool);
  }
  await page.locator('#roads').click();await readyTool();
 }
 const a=await draw([[230,240],[650,240],[850,400],[1030,510]]);
 await page.locator('#road-preset-two-way-6').click();
 const b=await draw([[350,610],[520,450],[900,445],[1320,610]]);
 const c=await draw([[1200,180],[1050,440],[850,620]]);
 await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.laneAsphaltGroups.size>0,null,{timeout:30000});
 await delay(1200);const final=await check();assert(final.liveIndices>0);
 await page.mouse.move(1500,120);await page.screenshot({path:path.join(root,'curved-and-connected.png')});
 await stop();await start();await open();
 await page.waitForFunction(ids=>ids.every(id=>window.cbReactApp.state.planning.master.gestures[id]?.[0].intent.Road),[a,b,c],{timeout:30000});
 await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.laneAsphaltGroups.size>0,null,{timeout:30000});await check();
 await page.screenshot({path:path.join(root,'curved-reopened.png')});console.log('PASS actual curved preview, native committed road, crossing, clean reopen', [a,b,c], root);
 }catch(e){if(baseline&&errors.some(e=>e.includes('New meshes too big'))){console.log('CONFIRMED ORIGINAL MESH PANIC',e.message,root);return;}if(page)await page.screenshot({path:path.join(root,'failure.png')}).catch(()=>{});throw e;}finally{await stop();}
})().catch(e=>{console.error(e);process.exitCode=1;});
