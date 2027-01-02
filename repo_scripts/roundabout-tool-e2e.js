/* SPDX-License-Identifier: AGPL-3.0-only */
// The roundabout tool in the real game: preview, validity, cancel, build, undo,
// traffic, parking, demolition, save and reopen. Disposable city only.
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process'),{randomUUID}=require('node:crypto');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const {vec4,mat4}=require('./modern-build/node_modules/gl-matrix');
const root=path.resolve(__dirname,'..');fs.mkdirSync(path.join(root,'target'),{recursive:true});
const fixture=fs.mkdtempSync(path.join(root,'target','roundabout-e2e-'));
const host=process.env.GENESIS_ROUNDABOUT_TEST_HOST||'127.0.0.49',http=Number(process.env.GENESIS_ROUNDABOUT_TEST_PORT||12877),address='http://'+host+':'+http+'/';
const save=path.join(fixture,'test-city'),marker=path.join(save,'__cb_unclean');
const exe=process.env.GENESIS_SERVER_EXE||path.join(root,'target','release','genesis.exe');
const ui=process.env.GENESIS_TEST_DIST||path.join(root,'cb_browser_ui','target','modern-dist');
fs.cpSync(ui,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const delay=ms=>new Promise(r=>setTimeout(r,ms));
const free=port=>new Promise((resolve,reject)=>{const s=net.createConnection({host,port});s.setTimeout(800);s.once('connect',()=>{s.destroy();reject(Error('Port in use'));});s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));s.once('timeout',()=>{s.destroy();reject(Error('Port state unknown'));});});
const ok=message=>console.log('ok   '+message);
// Optionally the city starts in an older build, to check that it still opens.
function start(program=exe){const child=spawn(program,['--mode','local','--bind',host+':'+http,'--bind-sim',host+':9999','--managed-stdin',save],{cwd:fixture,windowsHide:true,env:{...process.env,GENESIS_TRAFFIC_DEMAND_TRACE:'1'}});child.stdin.on('error',()=>{});const s={child,out:'',exit:null};child.stdout.on('data',d=>s.out+=d);child.stderr.on('data',d=>s.out+=d);s.done=new Promise((res,rej)=>{child.once('error',rej);child.once('exit',code=>{s.exit=code;res(code);});});return s;}
async function ready(s){for(let i=0;i<140;i++){if(s.exit!==null)throw Error(s.out);if(s.out.includes('Simulation running.')&&fs.existsSync(marker)){try{if((await fetch(address,{signal:AbortSignal.timeout(1000)})).ok)return;}catch(_){}}await delay(250);}throw Error('Server not ready');}
async function stop(s){if(s.exit===null)s.child.stdin.end('stop\n');const code=await s.done;fs.appendFileSync(path.join(fixture,'server.log'),s.out+'\n---- END RUN ----\n');assert.equal(code,0,s.out.slice(-3000));assert.ok(s.out.includes('City closed cleanly.'));assert.ok(!fs.existsSync(marker));}
async function camera(page,target,distance,pitch=.48){await page.evaluate(c=>window.cbReactApp.boundSetState(s=>window.update(s,{camera:{target:{$set:c.target},distance:{$set:c.distance},pitch:{$set:Math.PI*c.pitch},heading:{$set:Math.PI*.5}}})),{target:[...target,0],distance,pitch});await delay(400);}
async function client(browser){
    const page=await browser.newPage({viewport:{width:1600,height:1000},deviceScaleFactor:2}),errors=[];page.setDefaultTimeout(20000);page.on('pageerror',e=>errors.push(e.message));
    await page.goto(address,{waitUntil:'domcontentloaded'});await page.locator('#roundabout').waitFor({state:'visible',timeout:45000});
    await page.waitForFunction(()=>window.cbReactApp?.state.time.time[0]>0&&window.cbReactApp.state.planning.master.steps?.length>0,null,{timeout:35000});
    const menu=page.locator('.window.menu');if(await menu.isVisible())await menu.locator('.close-window').click();
    await camera(page,[0,0],300);return {page,errors};
}
const master=page=>page.evaluate(()=>window.cbReactApp.state.planning.master.gestures);
const intentOf=(page,id)=>page.evaluate(id=>window.cbReactApp.state.planning.master.gestures[id]?.[0].intent,id);
async function readyTool(page){await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];});}
async function screen(page,p){const c=await page.evaluate(()=>({camera:window.cbReactApp.state.camera,fov:window.cbReactApp.state.settings.camera.verticalFov,w:innerWidth,h:innerHeight}));const {target,heading,pitch,distance}=c.camera;const eye=[target[0]-distance*Math.cos(heading)*Math.cos(pitch),target[1]-distance*Math.sin(heading)*Math.cos(pitch),target[2]+distance*Math.sin(pitch)];const a=vec4.transformMat4(vec4.create(),[...p,0,1],mat4.lookAt(mat4.create(),eye,target,[0,0,1])),b=vec4.transformMat4(vec4.create(),a,mat4.perspective(mat4.create(),c.fov*Math.PI,c.w/c.h,.1,50000));return [c.w*(.5+b[0]/b[3]*.5),c.h*(.5-b[1]/b[3]*.5)];}
const move=async(page,p)=>{await page.mouse.move(...await screen(page,p),{steps:3});await delay(300);};
const click=async(page,p)=>{await move(page,p);await page.mouse.click(...await screen(page,p));await delay(300);};
const status=page=>page.locator('[data-testid=roundabout-status]');
const says=async(page,text)=>page.waitForFunction(text=>document.querySelector('[data-testid=roundabout-status]')?.textContent.includes(text),text,{timeout:10000}).catch(async()=>{throw Error('Expected "'+text+'", got "'+await status(page).textContent()+'"');});
const shot=(page,name)=>page.screenshot({path:path.join(fixture,name+'.png')});
// Set-up only: many gestures in one plan, through the normal planning API.
async function construct(page,intents){
    const plan=randomUUID(),ids=intents.map(()=>randomUUID());
    await page.evaluate(({plan,ids,intents})=>{const api=window.cbRustBrowser;api.start_new_project(plan);intents.forEach((x,i)=>{let intent=x.road?{Road:api.new_road_intent(1,1)}:x.zone?{Zone:api.new_zone_intent(x.zone)}:x;for(const p of x.points||[])intent=api.with_control_point_added(intent,p,true);if(x.road)intent=api.fit_ground_road(intent,x.points);api.start_new_gesture(plan,ids[i],intent);});api.implement_project(plan);},{plan,ids,intents});
    await page.waitForFunction(ids=>ids.every(id=>window.cbReactApp.state.planning.master.gestures[id]),ids);return ids;
}
const builtRing=(page,known)=>page.waitForFunction(known=>Object.entries(window.cbReactApp.state.planning.master.gestures).find(([id,g])=>!known.includes(id)&&g[0].intent.Roundabout)?.[0]||false,known).then(h=>h.jsonValue());
const speed=(page,n)=>page.evaluate(n=>window.cbRustBrowser.set_sim_speed(n),n);
// Sample inside the page; a screenshot takes longer than a car needs for the ring.
async function ringTraffic(page,seconds,name){
    await page.evaluate(()=>{const w=window.__ring={samples:0,near:0,most:0,total:0,car:0};w.timer=setInterval(()=>{const c=window.cbReactApp.state.transport.rendering.carInstances||[];w.samples++;let near=0;for(let i=0;i+7<c.length;i+=8){const d=Math.hypot(c[i],c[i+1]);if(d>21&&d<27&&Math.abs(c[i])>6&&Math.abs(c[i+1])>6)near++;}w.total=Math.max(w.total,c.length/8);if(c.length)w.car=Date.now();if(near){w.near++;if(near>w.most)w.most=near;w.hot=Date.now();}},40);});
    const read=()=>page.evaluate(()=>({...window.__ring,timer:undefined,clock:window.cbReactApp.state.time.time.join(':'),now:Date.now(),parked:(window.cbReactApp.state.transport.rendering.parkedCarInstances||[]).length/8}));
    // Fast while the roads are empty, slow as soon as somebody drives.
    const until=Date.now()+seconds*1000;let r=await read(),shots=0,slow=false;await speed(page,32);
    while(Date.now()<until&&(r.near<12||shots<3)){
        if(!slow&&r.now-r.car<300){slow=true;await speed(page,4);}else if(slow&&r.now-r.car>4000){slow=false;await speed(page,32);}
        if(r.hot&&r.now-r.hot<200&&shots<3){await speed(page,0);await shot(page,name+'-'+ ++shots);await speed(page,4);await delay(1000);}
        await delay(50);r=await read();
    }
    await page.evaluate(()=>clearInterval(window.__ring.timer));return {...r,seen:r.near};
}

(async()=>{let server,browser;const launch=()=>chromium.launch({headless:true,...(process.env.GENESIS_BROWSER_PATH?{executablePath:process.env.GENESIS_BROWSER_PATH}:{})});
try{
    await free(http);await free(9999);server=start(process.env.GENESIS_FIRST_SERVER_EXE||exe);await ready(server);browser=await launch();let {page,errors}=await client(browser);
    const block=(a,b)=>({zone:null,points:[[a[0],a[1]],[b[0],a[1]],[b[0],b[1]],[a[0],b[1]]]}),zone=(kind,a,b)=>({...block(a,b),zone:kind});
    const [ew]=await construct(page,[{road:true,points:[[-250,0],[250,0]]},{road:true,points:[[0,-250],[0,250]]}]);
    await construct(page,[
        ...[-190,-165,-140,-115,-90].flatMap(x=>[zone('Residential',[x,0],[x+22,40]),zone('Residential',[x,-40],[x+22,0])]),
        ...[60,90].flatMap(x=>[zone('Commercial',[x,0],[x+24,38])]),zone('Industrial',[125,0],[150,40]),zone('Industrial',[155,0],[180,40]),
        zone('Agricultural',[0,70],[80,120]),zone('Agricultural',[0,130],[80,180]),
        {Parking:{corners:[[60,-7.6],[80,-7.6],[80,-37.6],[60,-37.6]]}}]);
    await speed(page,1);

    await page.locator('#roundabout').click();await readyTool(page);
    await move(page,[-60,60]);await says(page,'Connect at least one road');await shot(page,'01-not-here');ok('open ground is refused with a reason');
    await move(page,[6,5]);await says(page,'Click to place the centre');assert.ok(await page.locator('#roundabout-cancel').isDisabled());ok('the pointer snaps to the crossing');
    const none=async()=>assert.ok(!Object.values(await master(page)).some(g=>g[0].intent.Roundabout));
    await click(page,[6,5]);await says(page,'16 m across');await shot(page,'02-placed');
    await move(page,[25,25]);await says(page,'70 m across');await shot(page,'02-larger');
    await move(page,[90,60]);await says(page,'80 m across');await move(page,[17,17]);await says(page,'48 m across');await says(page,'click to build');
    await none();ok('the first click places it, then the mouse sets the size');
    // How long the game needs to follow the mouse.
    const pace=await page.evaluate(()=>new Promise(r=>{const t=[];let last=performance.now();const f=()=>{const n=performance.now();t.push(n-last);last=n;t.length<90?requestAnimationFrame(f):r(t.sort((a,b)=>a-b));};requestAnimationFrame(f);window.__pace=t;}).then(t=>({median:t[45],worst:t[89]})));console.log('idle frame ms',pace);
    const corners=await Promise.all([[14,14],[28,28]].map(p=>screen(page,p)));
    const follow=page.evaluate(()=>new Promise(r=>{const t=[];let last=performance.now();const f=()=>{const n=performance.now();t.push(n-last);last=n;t.length<60?requestAnimationFrame(f):r(t.sort((a,b)=>a-b));};requestAnimationFrame(f);}).then(t=>({median:t[30],worst:t[59]})));
    for(let i=0;i<40;i++){const k=i%20/20;await page.mouse.move(corners[0][0]+(corners[1][0]-corners[0][0])*k,corners[0][1]+(corners[1][1]-corners[0][1])*k);}console.log('sizing frame ms',await follow);
    await page.locator('#roundabout-cancel').click();assert.ok(await page.locator('#roundabout-cancel').isDisabled());await none();ok('cancel builds nothing');
    await click(page,[6,5]);await click(page,[17,17]);
    const first=await builtRing(page,[]);let r=(await intentOf(page,first)).Roundabout;
    assert.ok(Math.hypot(...r.center)<.5,JSON.stringify(r));assert.equal(r.radius,24);ok('the second click builds that size on the crossing');
    await readyTool(page);await delay(1500);await move(page,[90,60]);await shot(page,'03-built');
    await page.waitForFunction(()=>document.querySelector('[data-testid=roundabouts-built]')?.textContent==='1');
    await move(page,[20,40]);

    await page.locator('#roundabout-undo').click();
    await page.waitForFunction(id=>window.cbReactApp.state.planning.master.gestures[id][0].intent==='Bulldozed',first);ok('undo removes it again');
    await readyTool(page);await delay(800);await shot(page,'04-undone');
    // Out in the open nothing can be built; a click further away starts over.
    await click(page,[-60,70]);await click(page,[-60,95]);await says(page,'50 m across');await says(page,'Connect at least one road');
    await click(page,[-3,4]);await says(page,'16 m across');ok('a size that does not fit is not built and can be moved');
    await page.locator('#roundabout-cancel').click();
    // In one movement: press, pull and let go.
    await move(page,[-3,4]);await page.mouse.down();await page.mouse.move(...await screen(page,[-12,12]),{steps:4});await page.mouse.move(...await screen(page,[-17,17]),{steps:4});await says(page,'48 m across');await page.mouse.up();
    const ring=await builtRing(page,[first]);assert.equal((await intentOf(page,ring)).Roundabout.radius,24);await readyTool(page);ok('pulling with the button held and letting go builds it too');

    await page.locator('#roads').click();await readyTool(page);
    const roads=async()=>Object.values(await master(page)).filter(g=>g[0].intent.Road).length,before=await roads();
    for(const p of [[-45,17],[45,17]])await click(page,p);await click(page,[45,17]);await delay(1200);
    const note=await page.locator('.cb-direct-status').first().textContent();
    assert.equal(await roads(),before,'a road through the ring is not built');assert.match(note,/Invalid/);await shot(page,'05-breaking-road');ok('a road that would break it is refused: '+note.slice(0,90));
    await page.getByText('Cancel drawing',{exact:true}).click().catch(()=>{});await page.locator('#inspection').click().catch(()=>{});await delay(500);

    await camera(page,[0,0],150,.4);await speed(page,8);
    let t=await ringTraffic(page,150,'06-traffic');console.log('ring traffic',t);assert.ok(t.seen>3,'cars use the roundabout');ok('cars drive on the ring');
    const trips=await page.evaluate(()=>window.cbReactApp.state.transport.rendering.parkingOccupancy||null);console.log('parking',JSON.stringify(trips)?.slice(0,300));

    await camera(page,[0,0],300);await page.locator('#bulldozer').click();await readyTool(page);await page.locator('#bulldoze-roundabout').click();
    await move(page,[18,18]);await page.waitForFunction(()=>document.querySelector('#bulldozer-tools .cb-bulldozer-status')?.textContent.includes('outlined roundabout'));await shot(page,'07-demolish');
    await click(page,[18,18]);await page.waitForFunction(id=>window.cbReactApp.state.planning.master.gestures[id][0].intent==='Bulldozed',ring);ok('the bulldozer removes it');
    await readyTool(page);await page.locator('#roundabout').click();await readyTool(page);assert.equal(await page.locator('#roundabout-undo').textContent(),'Undo removal');
    await page.locator('#roundabout-undo').click();await page.waitForFunction(id=>window.cbReactApp.state.planning.master.gestures[id][0].intent.Roundabout,ring);ok('undo brings it back');
    await readyTool(page);await page.locator('#inspection').click();await delay(800);
    assert.deepEqual(errors,[]);const saved=await master(page);await browser.close();browser=null;await stop(server);server=null;ok('saved and closed');

    server=start();await ready(server);browser=await launch();({page,errors}=await client(browser));
    assert.deepEqual((await master(page))[ring][0],saved[ring][0]);assert.ok((await intentOf(page,ew)).Road);
    await camera(page,[0,0],150,.4);t=await ringTraffic(page,100,'08-reopened-traffic');console.log('after reopening',t);assert.ok(t.seen>3,'traffic continues after reopening');ok('reopened with traffic');
    assert.deepEqual(errors,[]);console.log('PASS. Screenshots:',fixture);
}catch(e){console.error(e);process.exitCode=1;if(browser){const p=browser.contexts()[0]?.pages()[0];if(p)await shot(p,'last').catch(()=>{});}console.log('Fixture:',fixture);}
finally{if(browser)await browser.close();if(server)await stop(server).catch(e=>{console.error(e);process.exitCode=1;});}})();
