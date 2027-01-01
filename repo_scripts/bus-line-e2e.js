/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// Draws a bus line in the real interface, waits until residents use it by
// themselves, reopens the city halfway and removes the line again.
// Disposable city and its own address only.
const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),{spawn}=require('node:child_process');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..'),host=process.env.GENESIS_BUS_HOST||'127.0.0.93',port=12993,address=`http://${host}:${port}/`;
const exe=process.env.GENESIS_SERVER_EXE||path.join(root,'target','release','genesis.exe'),dist=process.env.GENESIS_TEST_DIST||path.join(root,'cb_browser_ui','target','modern-dist');
fs.mkdirSync(path.join(root,'target'),{recursive:true});
const fixture=fs.mkdtempSync(path.join(root,'target','bus-line-e2e-')),save=path.join(fixture,'test-city'),marker=path.join(save,'__cb_unclean'),delay=ms=>new Promise(r=>setTimeout(r,ms));
fs.cpSync(dist,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const uid=i=>`93000000-0000-4000-8000-${String(i).padStart(12,'0')}`;
let server,browser,page,errors=[];
async function start(){
    const child=spawn(exe,['--mode','local','--bind',`${host}:${port}`,'--bind-sim',`${host}:9999`,'--run-for-seconds','1500','--managed-stdin',save],{cwd:fixture,windowsHide:true});
    server={child,out:'',exit:null};child.stdout.on('data',d=>server.out+=d);child.stderr.on('data',d=>server.out+=d);child.once('exit',code=>server.exit=code);
    for(let i=0;;i++){assert(server.exit===null&&i<240,'server did not start: '+server.out.slice(-2000));if(server.out.includes('Simulation running.')&&fs.existsSync(marker))break;await delay(250);}
    browser=await chromium.launch({headless:true,executablePath:process.env.GENESIS_BROWSER_PATH});
    page=await browser.newPage({viewport:{width:1600,height:1000}});page.on('pageerror',e=>errors.push(String(e)));
    await page.goto(address,{waitUntil:'domcontentloaded'});await page.locator('#buses').waitFor({state:'visible',timeout:60000});
    await page.waitForFunction(()=>window.cbReactApp?.state.time.time[0]>0,null,{timeout:60000});
    if(await page.locator('.window.menu').isVisible())await page.locator('.window.menu .close-window').click();
}
async function stop(label){
    if(browser){await browser.close();browser=null;}
    if(!server)return;
    if(server.exit===null){server.child.stdin.write('stop\n');for(let i=0;i<200&&server.exit===null;i++)await delay(100);}
    fs.writeFileSync(path.join(fixture,label+'.log'),server.out);
    if(server.exit===null)server.child.kill();
    const done=server;server=null;assert.equal(done.exit,0,done.out.slice(-2000));assert(!fs.existsSync(marker));
}
async function plan(items,project){
    await page.evaluate(id=>window.cbRustBrowser.start_new_project(id),project);await page.waitForFunction(id=>!!window.cbReactApp.state.planning.projects[id],project);
    await page.evaluate(({items,project})=>{const api=window.cbRustBrowser;for(const i of items){let intent=i.kind?{Zone:api.new_zone_intent(i.kind)}:{Road:api.new_road_intent(1,1)};for(const c of i.corners)intent=api.with_control_point_added(intent,c,true);api.start_new_gesture(project,i.id,intent);}},{items,project});
    await page.waitForFunction(({project,n})=>window.cbReactApp.state.planning.projects[project]?.undoable_history.length>=n,{project,n:items.length});
    await page.evaluate(id=>window.cbRustBrowser.implement_project(id),project);await page.waitForFunction(items=>items.every(i=>window.cbReactApp.state.planning.master.gestures?.[i.id]),items,{timeout:60000});
}
const speed=async n=>{await page.evaluate(n=>window.cbRustBrowser.set_sim_speed(n),n);await page.waitForFunction(n=>window.cbReactApp.state.time.speed===n,n,{timeout:60000});};
async function camera(target,distance,pitch=Math.PI*.42){await page.evaluate(c=>window.cbReactApp.boundSetState(s=>window.update(s,{camera:{target:{$set:c.target},distance:{$set:c.distance},pitch:{$set:c.pitch},heading:{$set:Math.PI/2}}})),{target,distance,pitch});await delay(600);}
async function screen(p){
    const c=await page.evaluate(()=>({camera:window.cbReactApp.state.camera,fov:window.cbReactApp.state.settings.camera.verticalFov,w:innerWidth,h:innerHeight}));
    const {distance:d,pitch,heading,target}=c.camera,a=[-d*Math.cos(pitch)*Math.cos(heading),-d*Math.cos(pitch)*Math.sin(heading),d*Math.sin(pitch)],eye=target.map((x,i)=>x+a[i]);
    const f=a.map(x=>-x/d),r=[Math.sin(heading),-Math.cos(heading),0],u=[r[1]*f[2]-r[2]*f[1],r[2]*f[0]-r[0]*f[2],r[0]*f[1]-r[1]*f[0]],w=[p[0]-eye[0],p[1]-eye[1],-eye[2]],dot=(x,y)=>x.reduce((s,v,i)=>s+v*y[i],0),focal=c.h/(2*Math.tan(c.fov*Math.PI/2)),z=dot(w,f);
    return [c.w/2+focal*dot(w,r)/z,c.h/2-focal*dot(w,u)/z];
}
async function click(p){const [x,y]=await screen(p);assert(x>40&&x<1560&&y>100&&y<680,`${p} is at ${x},${y}`);await page.mouse.move(x,y);await delay(200);await page.mouse.click(x,y);await delay(500);}
const transit=()=>page.evaluate(()=>{const r=window.cbReactApp.state.transport.rendering;return {lines:r.transit.lines,people:r.transit.people,buses:Array.from(r.busInstances||[]),ticks:window.cbReactApp.state.time.ticks};});
const shot=name=>page.screenshot({path:path.join(fixture,name+'.png')});
const openTool=async()=>{await page.locator('#buses').click();await page.locator('#bus-tools').waitFor({state:'visible'});await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];},null,{timeout:60000});};
async function wait(what,test,seconds){let nextLog=Date.now()+20000;for(const end=Date.now()+seconds*1000;;){const t=await transit();if(test(t))return t;assert(server.exit===null,server.out.slice(-2000));if(Date.now()>nextLog){nextLog+=20000;console.log(what,t.ticks,JSON.stringify(t.lines.map(l=>({...l,stops:undefined}))));}assert(Date.now()<end,'not in time: '+what+' '+JSON.stringify(t).slice(0,1500));await delay(200);}}
async function run(){
    await start();await speed(0);
    await plan([{id:uid(1),corners:[[-400,0],[400,0]]},{id:uid(2),corners:[[0,0],[0,250]]}],uid(900));await speed(1);
    await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.laneAsphaltGroups.size>0,null,{timeout:60000});
    const zone=(kind,x,y,i)=>({kind,id:uid(100+i),corners:[[x,y],[x+28,y],[x+28,y+39],[x,y+39]]});
    await plan([-330,-300,-270,-240,-210,-180].flatMap((x,i)=>[zone('Residential',x,0,i),zone('Residential',x,-39,20+i)]).concat([180,210,240,270].flatMap((x,i)=>[zone('Commercial',x,0,40+i),zone('Commercial',x,-39,60+i)])),uid(901));

    await camera([0,-60,0],760);await openTool();
    assert.equal(await page.locator('#bus-build').isDisabled(),true);
    await click([0,-60]);assert.equal(await page.locator('[data-testid=bus-stops]').textContent(),'0','no stop away from a road');
    // Out along the south side and back along the north side.
    const wanted=[[-230,-5],[230,-5],[230,5],[-230,5]];
    for(const p of wanted)await click(p);
    assert.equal(await page.locator('[data-testid=bus-stops]').textContent(),'4');
    assert.match(await page.locator('[data-testid=bus-status]').textContent(),/Ready to build/);
    await click([-225,5]);assert.equal(await page.locator('#bus-build').isDisabled(),true,'too close together');
    await page.locator('#bus-undo-stop').click();
    for(let i=0;i<2;i++)await page.locator('#bus-more').click();
    await shot('1-drawing');await page.locator('#bus-build').click();
    await page.waitForFunction(()=>window.cbReactApp.state.transport.rendering.transit.lines.length===1,null,{timeout:60000});
    await speed(4);let t=await wait('four buses',t=>t.lines[0].operating&&t.lines[0].buses===4&&t.buses.length>=8*3,180);
    assert.equal(t.lines[0].stops.length,4);
    t.lines[0].stops.forEach((s,i)=>{assert(Math.abs(s.position[0]-wanted[i][0])<4,'stop is where it was clicked');assert.equal(Math.sign(s.direction[0]),i<2?1:-1);});
    await shot('2-running');await speed(0);await delay(500);t=await transit();await camera([t.buses[0],t.buses[1],0],45,Math.PI*.2);await shot('3-bus');
    await camera([0,-60,0],760);await page.locator('#inspection').click();
    // Residents decide for themselves.
    await speed(32);await wait('someone carried',t=>t.lines[0].carried>0,500);
    await speed(8);await wait('someone at a stop',t=>t.lines[0].stops.some(s=>s.waiting>0),500);
    await speed(0);await delay(800);const before=await transit();
    const at=before.lines[0].stops.find(s=>s.waiting>0)||before.lines[0].stops[0];await camera([...at.position,0],30,Math.PI*.2);await shot('4-stop');
    await stop('first');await start();
    const same=await wait('the same city',t=>t.lines.length===1&&t.ticks===before.ticks&&t.buses.length===before.buses.length,60);
    assert.deepEqual(same.lines,before.lines);assert.deepEqual(same.people,before.people);
    await speed(8);const carried=before.lines[0].carried;await wait('more passengers after reopening',t=>t.lines[0].carried>carried,500);
    await camera([0,-60,0],760);await openTool();await shot('5-reopened');
    await page.setViewportSize({width:1280,height:720});await delay(500);
    for(const id of ['#inspection','#bulldozer','#bus-tools']){const b=await page.locator(id).boundingBox();assert(b.x>=0&&b.y>=0&&b.x+b.width<=1280&&b.y+b.height<=720,id+' fits a small window');}
    await shot('5-small');
    await page.locator('[data-testid=bus-line] button').click();
    await wait('line removed',t=>t.lines.length===0&&t.buses.length===0,60);await shot('6-removed');
    assert.deepEqual(errors,[]);await stop('second');console.log('PASS bus line drawn, used, reopened and removed',fixture);
}
run().catch(async e=>{console.error(e);if(page)await shot('failure').catch(()=>{});await stop('failure').catch(()=>{});console.error(errors,fixture);process.exitCode=1;});
