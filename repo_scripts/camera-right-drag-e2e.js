/* SPDX-License-Identifier: AGPL-3.0-only */
// Real game browser/engine test. Use a disposable save and separate numeric loopback.
'use strict';
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..'),dist=process.env.CITYBOUND_TEST_DIST||path.join(root,'dist');
const exe=process.env.CITYBOUND_SERVER_EXE;
const host='127.0.0.31',url='http://'+host+':1273/';
const fixture=fs.mkdtempSync(path.join(root,'target','camera-e2e-')),save=path.join(fixture,'test-city');
fs.cpSync(dist,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});
fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const delay=ms=>new Promise(r=>setTimeout(r,ms));
(async()=>{
 let browser,server,done,output='';
 try {
  await new Promise((resolve,reject)=>{const s=require('node:net').createConnection({host,port:1273});s.once('connect',()=>{s.destroy();reject(new Error('Test port in use'));});s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));});
  server=spawn(exe,['--mode','local','--bind',host+':1273','--bind-sim',host+':9999','--run-for-seconds','65',save],{cwd:fixture,windowsHide:true});
  server.stdout.on('data',d=>output+=d.toString());server.stderr.on('data',d=>output+=d.toString());done=new Promise(r=>server.once('exit',r));
  for(let i=0;i<120;i++){try{if((await fetch(url,{signal:AbortSignal.timeout(900)})).ok)break;}catch(_){}if(i===119)throw Error('server not ready');await delay(200);}
  browser=await chromium.launch({headless:true,executablePath:process.env.CITYBOUND_BROWSER_PATH});
  const page=await browser.newPage({viewport:{width:1600,height:900}}),errors=[];
  page.on('pageerror',e=>{errors.push(e.message);console.error(e.message);});
  await page.goto(url,{waitUntil:'domcontentloaded'});
  await page.locator('#planning').waitFor({state:'visible',timeout:30000});
  await page.waitForFunction(()=>window.cbReactApp?.state.time.time[0]>0,null,{timeout:25000});
  const menu=page.locator('.window.menu');if(await menu.isVisible())await menu.locator('.close-window').click();
  await page.locator('#planning').click();await page.getByText('Start new project',{exact:true}).click();
  await page.locator('#roads').click();await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];});
  const camera=()=>page.evaluate(()=>{const c=window.cbReactApp.state.camera;return {heading:c.heading,pitch:c.pitch,distance:c.distance,target:Array.from(c.target),rotating:c.rotating};});
  const plan=()=>page.evaluate(()=>{const p=window.cbReactApp.state.planning;return JSON.stringify(p.projects[p.currentProject]?.undoable_history||[]);});
  const near=(a,b)=>assert.ok(Math.abs(a-b)<0.00001,`Actual ${a} vs expected ${b}`);
  const original=await camera(),empty=await plan();
  await page.screenshot({path:path.join(fixture,'01-before-right-drag.png')});
  await page.mouse.move(700,400);await page.mouse.down({button:'right'});await page.mouse.move(780,430,{steps:8});await page.mouse.up({button:'right'});
  await delay(400);const rotated=await camera(); console.log('Camera debug',original,rotated); near(rotated.heading,original.heading-0.8);near(rotated.pitch,original.pitch+0.3);near(rotated.distance,original.distance);assert.deepEqual(rotated.target,original.target);assert.equal(rotated.rotating,false);assert.equal(await plan(),empty);
  await page.screenshot({path:path.join(fixture,'02-after-right-drag.png')});
  await page.mouse.move(850,460);await page.mouse.click(850,460,{button:'right'});await delay(200);near((await camera()).heading,rotated.heading);assert.equal(await plan(),empty);
  await page.mouse.wheel(0,-120);await delay(350);assert.ok((await camera()).distance<rotated.distance);near((await camera()).heading,rotated.heading);
  // Real left click sequence still creates precisely one planned road.
  const preRoad=await plan();
  for(const [x,y] of [[420,480],[760,480],[1150,480],[1150,480]]){await page.mouse.click(x,y);await delay(240);}
  await page.waitForFunction(()=>Object.keys(window.cbReactApp.state.planning.rendering.roadInfos).length===1,null,{timeout:12000});
  assert.notEqual(await plan(),preRoad);
  const roadPlan=await plan();
  // Right drag over the already-planned road must not edit or create another.
  await page.mouse.move(760,480);await page.mouse.down({button:'right'});await page.mouse.move(795,460,{steps:7});await page.mouse.up({button:'right'});
  await delay(300);assert.equal(await plan(),roadPlan);
  // Chord/cancel/blur can never cause a later unpressed mouse motion to rotate.
  await page.mouse.move(700,400);await page.mouse.down({button:'right'});await page.mouse.move(730,400);await page.evaluate(()=>window.dispatchEvent(new Event('blur')));const blur=await camera();await page.mouse.move(800,450);await page.mouse.up({button:'right'});await delay(200);near((await camera()).heading,blur.heading);
  assert.equal(await plan(),roadPlan);assert.deepEqual(errors,[]);
  console.log('PASS actual heading/pitch, exact single pointer delta, stationary right click, left road construction, right drag over planned road, release and blur, independent scroll zoom, no browser errors. Screenshots:',fixture);
 }catch(e){console.error('Immediate:',e);throw e;}finally{
  if(browser)await browser.close();
  if(server){const code=await done;assert.equal(code,0,output);assert.ok(output.includes('City closed cleanly.'),output);assert.ok(!fs.existsSync(path.join(save,'__cb_unclean')));}
 }
})().catch(err=>{console.error(err);process.exitCode=1;});
