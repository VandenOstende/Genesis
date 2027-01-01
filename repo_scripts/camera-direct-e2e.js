/* SPDX-License-Identifier: AGPL-3.0-only */
// Real game browser + matching native engine. Dedicated test city and port.
'use strict';
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..'),dist=process.env.CITYBOUND_TEST_DIST||path.join(root,'dist');
const exe=process.env.CITYBOUND_SERVER_EXE;
const host='127.0.0.33',url='http://'+host+':1277/';
const fixture=fs.mkdtempSync(path.join(root,'target','camera-direct-e2e-')),save=path.join(fixture,'test-city');
fs.cpSync(dist,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});
fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const delay=ms=>new Promise(r=>setTimeout(r,ms));
(async()=>{
 let browser,server,done,output='';
 try {
  await new Promise((resolve,reject)=>{const s=require('node:net').createConnection({host,port:1277});s.once('connect',()=>{s.destroy();reject(new Error('Test port in use'));});s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));});
  server=spawn(exe,['--mode','local','--bind',host+':1277','--bind-sim',host+':9999','--run-for-seconds','65',save],{cwd:fixture,windowsHide:true});
  server.stdout.on('data',d=>output+=d.toString());server.stderr.on('data',d=>output+=d.toString());done=new Promise(r=>server.once('exit',r));
  for(let i=0;i<120;i++){try{if((await fetch(url,{signal:AbortSignal.timeout(900)})).ok)break;}catch(_){}if(i===119)throw Error('server not ready');await delay(200);}
  // Verify that the native server really serves the freshly built JS.
  const source=await(await fetch(url+'citybound-modern.js')).text();assert.ok(source.includes('onCameraPan'));
  const hash=s=>require('node:crypto').createHash('sha256').update(s).digest('hex');
  assert.equal(hash(source),hash(fs.readFileSync(path.join(dist,'citybound-modern.js'),'utf8')));
  browser=await chromium.launch({headless:true,executablePath:process.env.CITYBOUND_BROWSER_PATH});
  const page=await browser.newPage({viewport:{width:1600,height:900}}),errors=[];
  page.on('pageerror',e=>{errors.push(e.message);console.error(e.message);});
  await page.goto(url,{waitUntil:'domcontentloaded'});
  await page.locator('#roads').waitFor({state:'visible',timeout:30000});
  await page.waitForFunction(()=>window.cbReactApp?.state.time.time[0]>0,null,{timeout:25000});
  const menu=page.locator('.window.menu');if(await menu.isVisible())await menu.locator('.close-window').click();
  assert.equal(await page.locator('#planning').count(),0);
  await page.locator('#roads').click();await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];});
  const camera=()=>page.evaluate(()=>{const c=window.cbReactApp.state.camera;return {heading:c.heading,pitch:c.pitch,distance:c.distance,target:Array.from(c.target),rotating:c.rotating,panning:c.panning};});
  const plan=()=>page.evaluate(()=>{const p=window.cbReactApp.state.planning;return JSON.stringify({master:Object.fromEntries(Object.entries(p.master.gestures).filter(([id,g])=>g[0].intent.Plant!=='NaturalGrowth')),pending:p.projects[p.currentProject]?.undoable_history||[]});});
  const near=(a,b)=>assert.ok(Math.abs(a-b)<0.0002,`Actual ${a} vs expected ${b}`);
  const original=await camera(),empty=await plan();
  const expected=(c,dx,dy)=>[c.target[0]+(Math.cos(c.heading)*dy-Math.sin(c.heading)*dx)*c.distance/200,c.target[1]+(Math.sin(c.heading)*dy+Math.cos(c.heading)*dx)*c.distance/200,c.target[2]];
  const checkTarget=(actual,target)=>actual.target.forEach((v,i)=>near(v,target[i]));
  await page.screenshot({path:path.join(fixture,'01-before-middle-drag.png')});
  await page.mouse.move(700,400);await page.mouse.down({button:'middle'});await page.mouse.move(780,430,{steps:8});await page.mouse.up({button:'middle'});
  await delay(400);const panned=await camera();console.log({original,panned});
  checkTarget(panned,expected(original,80,30));near(panned.heading,original.heading);near(panned.pitch,original.pitch);near(panned.distance,original.distance);assert.equal(panned.panning,false);assert.equal(await plan(),empty);
  await page.screenshot({path:path.join(fixture,'02-after-middle-drag.png')});
  await page.mouse.move(850,460);await page.mouse.click(850,460,{button:'middle'});await delay(250);checkTarget(await camera(),panned.target);assert.equal(await plan(),empty);
  await page.mouse.wheel(0,-120);await delay(350);assert.ok((await camera()).distance<panned.distance);checkTarget(await camera(),panned.target);
  const beforeRight=await camera();await page.mouse.move(700,400);await page.mouse.down({button:'right'});await page.mouse.move(760,420,{steps:6});await page.mouse.up({button:'right'});await delay(250);
  const afterRight=await camera();near(afterRight.heading,beforeRight.heading-0.6);near(afterRight.pitch,beforeRight.pitch+0.2);checkTarget(afterRight,beforeRight.target);assert.equal(await plan(),empty);
  // Real left click sequence still creates precisely one planned road.
  const preRoad=await plan();
  for(const [x,y] of [[420,480],[760,480],[1150,480],[1150,480]]){await page.mouse.click(x,y);await delay(240);}
  await page.waitForFunction(()=>Object.values(window.cbReactApp.state.planning.master.gestures).filter(g=>g[0].intent.Road).length===1,null,{timeout:12000});
  assert.notEqual(await plan(),preRoad);const roadPlan=await plan();
  await page.mouse.move(760,480);await page.mouse.down({button:'middle'});await page.mouse.move(795,460,{steps:7});await page.mouse.up({button:'middle'});await delay(300);assert.equal(await plan(),roadPlan);
  await page.mouse.move(700,400);await page.mouse.down({button:'middle'});await page.mouse.move(730,400);await page.evaluate(()=>window.dispatchEvent(new Event('blur')));const blur=await camera();await page.mouse.move(800,450);await page.mouse.up({button:'middle'});await delay(200);checkTarget(await camera(),blur.target);
  assert.equal(await plan(),roadPlan);assert.deepEqual(errors,[]);
  console.log('PASS actual middle-drag pan math, unchanged pitch/heading/distance, no stationary middle action, release and blur, unchanged constructed road, left construction, right rotation and wheel zoom. Screenshots:',fixture);
 }catch(e){console.error(e);throw e;}finally{
  if(browser)await browser.close();
  if(server){const code=await done;assert.equal(code,0,output);assert.ok(output.includes('City closed cleanly.'),output);assert.ok(!fs.existsSync(path.join(save,'__cb_unclean')));}
 }
})().catch(err=>{console.error(err);process.exitCode=1;});
