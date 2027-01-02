/* SPDX-License-Identifier: AGPL-3.0-only */
// Changing and removing roads piece by piece in the real game: nodes, widen,
// narrow, turn around, drag, undo, demolition, traffic, save and reopen. Disposable city only.
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process'),{randomUUID}=require('node:crypto');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const {vec4,mat4}=require('./modern-build/node_modules/gl-matrix');
const root=path.resolve(__dirname,'..');fs.mkdirSync(path.join(root,'target'),{recursive:true});
const fixture=fs.mkdtempSync(path.join(root,'target','road-pieces-e2e-'));
const host=process.env.GENESIS_PIECES_TEST_HOST||'127.0.0.57',http=Number(process.env.GENESIS_PIECES_TEST_PORT||12891),address='http://'+host+':'+http+'/';
const save=path.join(fixture,'test-city'),marker=path.join(save,'__cb_unclean');
const exe=process.env.GENESIS_SERVER_EXE||path.join(root,'target','release','genesis.exe');
const ui=process.env.GENESIS_TEST_DIST||path.join(root,'cb_browser_ui','target','modern-dist');
fs.cpSync(ui,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const delay=ms=>new Promise(r=>setTimeout(r,ms));
const free=port=>new Promise((resolve,reject)=>{const s=net.createConnection({host,port});s.setTimeout(800);s.once('connect',()=>{s.destroy();reject(Error('Port in use'));});s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));s.once('timeout',()=>{s.destroy();reject(Error('Port state unknown'));});});
const ok=message=>console.log('ok   '+message);
function start(){const child=spawn(exe,['--mode','local','--bind',host+':'+http,'--bind-sim',host+':9999','--managed-stdin',save],{cwd:fixture,windowsHide:true,env:{...process.env,GENESIS_TRAFFIC_DEMAND_TRACE:'1'}});child.stdin.on('error',()=>{});const s={child,out:'',exit:null};child.stdout.on('data',d=>s.out+=d);child.stderr.on('data',d=>s.out+=d);s.done=new Promise((res,rej)=>{child.once('error',rej);child.once('exit',code=>{s.exit=code;res(code);});});return s;}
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
const status=page=>page.locator('[data-testid=road-piece-status]');
const says=async(page,text)=>page.waitForFunction(text=>document.querySelector('[data-testid=road-piece-status]')?.textContent.includes(text),text,{timeout:10000}).catch(async()=>{throw Error('Expected "'+text+'", got "'+await status(page).textContent()+'"');});
const shot=(page,name)=>page.screenshot({path:path.join(fixture,name+'.png')});
// Set-up only: many gestures in one plan, through the normal planning API.
async function construct(page,intents){
    const plan=randomUUID(),ids=intents.map(()=>randomUUID());
    await page.evaluate(({plan,ids,intents})=>{const api=window.cbRustBrowser;api.start_new_project(plan);intents.forEach((x,i)=>{let intent=x.road?{Road:api.new_road_intent(1,1)}:x.zone?{Zone:api.new_zone_intent(x.zone)}:x;for(const p of x.points||[])intent=api.with_control_point_added(intent,p,true);if(x.road)intent=api.fit_ground_road(intent,x.points);api.start_new_gesture(plan,ids[i],intent);});api.implement_project(plan);},{plan,ids,intents});
    await page.waitForFunction(ids=>ids.every(id=>window.cbReactApp.state.planning.master.gestures[id]),ids);return ids;
}
const speed=(page,n)=>page.evaluate(n=>window.cbRustBrowser.set_sim_speed(n),n);
const roadsOf=async page=>Object.entries(await master(page)).filter(([,g])=>g[0].intent.Road).map(([id,g])=>({id,...g[0].intent.Road,line:g[0].intent.Road.path.corners.map(c=>c.position)}));
// Lanes of the east-west road at x: [east, west], or null where there is no road.
const lanesAt=async(page,x)=>{for(const r of await roadsOf(page)){const a=r.line[0],b=r.line[r.line.length-1];if(Math.abs(a[1])>1||Math.abs(b[1])>1||Math.min(a[0],b[0])>x||Math.max(a[0],b[0])<x)continue;const c=r.lane_config,l=[c.n_lanes_forward,c.n_lanes_backward];return b[0]>a[0]?l:l.reverse();}return null;};
const until=async(what,test)=>{for(let i=0;i<120;i++){if(await test())return;await delay(150);}throw Error('Timed out: '+what);};
const lanesBecome=(page,x,lanes)=>until('lanes '+lanes+' at '+x,async()=>JSON.stringify(await lanesAt(page,x))===JSON.stringify(lanes));
const cars=page=>page.evaluate(()=>{const c=window.cbReactApp.state.transport.rendering.carInstances||[],r=[];for(let i=0;i+7<c.length;i+=8)r.push([c[i],c[i+1]]);return r;});
const buildings=page=>page.evaluate(()=>Object.keys(window.cbReactApp.state.households.buildingPositions||{}).length);
// Cars that drive over the changed pieces.
async function traffic(page,seconds,name,[from,to]){
    await speed(page,32);const end=Date.now()+seconds*1000;let seen=0,shots=0,most=0;
    while(Date.now()<end&&(seen<15||shots<2)){
        const all=await cars(page),on=all.filter(c=>Math.abs(c[1])<12&&c[0]>from&&c[0]<to);most=Math.max(most,all.length);
        if(on.length){seen++;await speed(page,4);if(shots<2&&seen%4===1){await speed(page,0);await shot(page,name+'-'+ ++shots);await speed(page,4);}}
        await delay(100);
    }
    return {seen,most};
}

(async()=>{let server,browser;const launch=()=>chromium.launch({headless:true,...(process.env.GENESIS_BROWSER_PATH?{executablePath:process.env.GENESIS_BROWSER_PATH}:{})});
try{
    await free(http);await free(9999);server=start();await ready(server);browser=await launch();let {page,errors}=await client(browser);
    const zone=(kind,a,b)=>({zone:kind,points:[[a[0],a[1]],[b[0],a[1]],[b[0],b[1]],[a[0],b[1]]]});
    await construct(page,[{road:true,points:[[-250,0],[250,0]]},{road:true,points:[[0,-250],[0,250]]}]);
    await construct(page,[
        ...[-190,-165,-140,-115,-90].flatMap(x=>[zone('Residential',[x,0],[x+22,40]),zone('Residential',[x,-40],[x+22,0])]),
        ...[60,90].flatMap(x=>[zone('Commercial',[x,0],[x+24,38])]),zone('Industrial',[125,0],[150,40]),zone('Industrial',[155,0],[180,40])]);
    await speed(page,32);await until('the town has buildings',async()=>await buildings(page)>6);await delay(3000);await speed(page,1);
    console.log('buildings',await buildings(page));

    await page.locator('#roads').click();await readyTool(page);await page.locator('#road-mode-pieces').click();await page.locator('#road-preset-two-way-4').click();
    assert.equal(await page.locator('#road-mode-pieces').getAttribute('aria-pressed'),'true');
    await says(page,'Point at a road piece');const count=Number(await page.locator('[data-testid=road-pieces]').textContent());assert.ok(count>60&&count<80,String(count));
    await camera(page,[40,0],120);await move(page,[40,0]);await says(page,'Piece of 15 m, 1 + 1 lanes');await shot(page,'01-nodes');ok(count+' pieces of at most 15 m, and the one below the mouse lights up');
    const before=(await roadsOf(page)).length;
    await click(page,[40,0]);await lanesBecome(page,40,[2,2]);
    assert.deepEqual(await lanesAt(page,15),[1,1]);assert.deepEqual(await lanesAt(page,70),[1,1]);assert.equal((await roadsOf(page)).length,before+2);
    await readyTool(page);await move(page,[40,60]);await delay(1500);await shot(page,'02-one-piece-wider');ok('one click widens one piece');

    await camera(page,[-60,0],200);await move(page,[-42,0]);await page.mouse.down();await page.mouse.move(...await screen(page,[-60,1]),{steps:2});await page.mouse.move(...await screen(page,[-100,-1]),{steps:2});
    await says(page,'pieces, ');await shot(page,'03-dragging');const count0=await buildings(page);await page.mouse.up();await lanesBecome(page,-78,[2,2]);
    for(const x of [-45,-95])assert.deepEqual(await lanesAt(page,x),[2,2]);assert.deepEqual(await lanesAt(page,-130),[1,1]);
    assert.equal((await roadsOf(page)).length,before+4);await readyTool(page);await move(page,[-60,70]);await delay(1500);await shot(page,'04-several-wider');
    ok('dragging widens several pieces as one stretch; buildings '+count0+' -> '+await buildings(page));

    await page.locator('#road-preset-two-way-2').click();await click(page,[-78,0]);await lanesBecome(page,-78,[1,1]);assert.deepEqual(await lanesAt(page,-45),[2,2]);assert.deepEqual(await lanesAt(page,-95),[2,2]);
    await readyTool(page);await move(page,[-60,70]);await delay(1200);await shot(page,'05-narrower');ok('a piece in between becomes narrower');
    await click(page,[-78,0]);await says(page,'already is this type');ok('the same type changes nothing');
    await page.locator('#road-piece-undo').click();await lanesBecome(page,-78,[2,2]);await readyTool(page);ok('undo makes it wide again');

    await page.locator('#road-preset-asymmetric-3').click();await click(page,[70,0]);await lanesBecome(page,70,[2,1]);await readyTool(page);
    await click(page,[70,0]);await lanesBecome(page,70,[1,2]);await readyTool(page);ok('a second click turns a one-sided piece around');

    await page.locator('#inspection').click();await camera(page,[0,0],300);let t=await traffic(page,100,'06-traffic',[-110,55]);console.log('traffic',t);assert.ok(t.seen>3,'cars use the changed road');ok('cars drive over wide and narrow pieces');

    await speed(page,1);await page.locator('#bulldozer').click();await readyTool(page);assert.equal(await page.locator('#bulldoze-piece').getAttribute('aria-pressed'),'true');
    await move(page,[215,0]);await says(page,'Click to remove it');await shot(page,'07-remove');
    await click(page,[215,0]);await until('gap',async()=>await lanesAt(page,215)===null);assert.deepEqual(await lanesAt(page,190),[1,1]);assert.deepEqual(await lanesAt(page,240),[1,1]);
    await readyTool(page);await move(page,[215,60]);await delay(1200);await shot(page,'08-gap');ok('the bulldozer removes one piece and leaves the rest');
    await page.locator('#road-piece-undo').click();await until('no gap',async()=>JSON.stringify(await lanesAt(page,215))==='[1,1]');await readyTool(page);ok('undo puts it back');
    await click(page,[215,0]);await until('gap',async()=>await lanesAt(page,215)===null);await readyTool(page);
    await page.locator('#bulldoze-road').click();await page.locator('#road-piece-tools').waitFor({state:'detached'});ok('whole roads can still be removed');
    await page.locator('#inspection').click();await delay(800);

    assert.deepEqual(errors,[]);const saved=await roadsOf(page);await browser.close();browser=null;await stop(server);server=null;ok('saved and closed');
    server=start();await ready(server);browser=await launch();({page,errors}=await client(browser));
    assert.deepEqual(await roadsOf(page),saved);t=await traffic(page,100,'09-reopened',[-110,55]);console.log('after reopening',t);assert.ok(t.seen>3);ok('reopened with the same pieces and traffic');
    assert.deepEqual(errors,[]);console.log('PASS. Screenshots:',fixture);
}catch(e){console.error(e);process.exitCode=1;if(browser){const p=browser.contexts()[0]?.pages()[0];if(p)await shot(p,'last').catch(()=>{});}console.log('Fixture:',fixture);}
finally{if(browser)await browser.close();if(server)await stop(server).catch(e=>{console.error(e);process.exitCode=1;});}})();
