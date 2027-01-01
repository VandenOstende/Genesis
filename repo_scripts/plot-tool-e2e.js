/* SPDX-License-Identifier: AGPL-3.0-only */
// Placing Civic buildings and parks in the real game: preview, refusal, turn,
// cancel, undo, demolition, roads around them, save and reopen. Disposable city only.
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process'),{randomUUID}=require('node:crypto');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const {vec4,mat4}=require('./modern-build/node_modules/gl-matrix');
const root=path.resolve(__dirname,'..');fs.mkdirSync(path.join(root,'target'),{recursive:true});
const fixture=fs.mkdtempSync(path.join(root,'target','plot-e2e-'));
const host=process.env.GENESIS_PLOT_TEST_HOST||'127.0.0.71',http=Number(process.env.GENESIS_PLOT_TEST_PORT||12971),address='http://'+host+':'+http+'/';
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
    await page.goto(address,{waitUntil:'domcontentloaded'});await page.locator('#buildings').waitFor({state:'visible',timeout:45000});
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
const status=page=>page.locator('[data-testid=plot-status]');
const says=async(page,text)=>page.waitForFunction(text=>document.querySelector('[data-testid=plot-status]')?.textContent.includes(text),text,{timeout:10000}).catch(async()=>{throw Error('Expected "'+text+'", got "'+await status(page).textContent()+'"');});
const shot=(page,name)=>page.screenshot({path:path.join(fixture,name+'.png')});
// Set-up only: many gestures in one plan, through the normal planning API.
async function construct(page,intents){
    const plan=randomUUID(),ids=intents.map(()=>randomUUID());
    await page.evaluate(({plan,ids,intents})=>{const api=window.cbRustBrowser;api.start_new_project(plan);intents.forEach((x,i)=>{let intent=x.road?{Road:api.new_road_intent(1,1)}:x.zone?{Zone:api.new_zone_intent(x.zone)}:x;for(const p of x.points||[])intent=api.with_control_point_added(intent,p,true);if(x.road)intent=api.fit_ground_road(intent,x.points);api.start_new_gesture(plan,ids[i],intent);});api.implement_project(plan);},{plan,ids,intents});
    await page.waitForFunction(ids=>ids.every(id=>window.cbReactApp.state.planning.master.gestures[id]),ids);return ids;
}
const speed=(page,n)=>page.evaluate(n=>window.cbRustBrowser.set_sim_speed(n),n);
(async()=>{let server,browser;const launch=()=>chromium.launch({headless:true,...(process.env.GENESIS_BROWSER_PATH?{executablePath:process.env.GENESIS_BROWSER_PATH}:{})});
try{
    await free(http);await free(9999);server=start();await ready(server);browser=await launch();let {page,errors}=await client(browser);
    const zone=(kind,a,b)=>({zone:kind,points:[[a[0],a[1]],[b[0],a[1]],[b[0],b[1]],[a[0],b[1]]]});
    const standing=()=>page.evaluate(()=>{const l=window.cbReactApp.state.landUse.rendering.buildingMeshes;return Object.keys(l.PaintWhite).length+'/'+Object.keys(l.Glass).length;});
    const plots=async()=>Object.entries(await master(page)).filter(([,g])=>g[0].intent.Building?.building_style?.Plotted!==undefined).map(([id])=>id);
    const placed=async n=>{await page.waitForFunction(n=>Object.values(window.cbReactApp.state.planning.master.gestures).filter(g=>g[0].intent.Building?.building_style?.Plotted!==undefined).length===n,n);await readyTool(page);await delay(500);};
    const pick=async n=>{await page.locator(n<100?'#plot-civic':'#plot-parks').click();await page.locator('#plot-'+n).click();await page.waitForFunction(()=>!document.querySelector('.cb-plot-list'));};
    // A city with an old Civic and Parks zone, as could be drawn before.
    await construct(page,[{road:true,points:[[-300,0],[300,0]]},{road:true,points:[[0,-250],[0,250]]}]);
    await construct(page,[zone('Administrative',[150,8],[200,60]),zone('Recreational',[-200,-60],[-150,-8]),zone('Residential',[-200,0],[-178,35]),zone('Residential',[-172,0],[-150,35])]);
    await speed(page,4);

    await page.locator('#zoning').click();await readyTool(page);
    assert.equal(await page.locator('#administrative').count()+await page.locator('#recreational').count(),0);
    assert.equal(await page.locator('#zoning-toolbar button').count(),4);await delay(700);await shot(page,'01-zones');ok('Civic and Parks are no longer zones to draw');

    await page.locator('#buildings').click();await readyTool(page);await says(page,'Choose a building');
    assert.equal(await page.locator('.cb-plot-list button').count(),18);await shot(page,'02-civic-list');
    for(const [width,height] of [[1366,768],[1024,600],[1600,1000]]){
        await page.setViewportSize({width,height});await delay(600);
        assert.deepEqual(await page.evaluate(()=>[...document.querySelectorAll('#plot-tools button')].filter(e=>{const r=e.getBoundingClientRect();return r.x<0||r.right>innerWidth+1||r.bottom>innerHeight+1;}).map(e=>e.id)),[]);
        await shot(page,'02-civic-list-'+width);
    }
   
    await page.locator('#plot-parks').click();assert.equal(await page.locator('.cb-plot-list button').count(),6);await shot(page,'03-parks-list');
    await page.locator('#plot-civic').click();ok('18 civic buildings and 6 parks to choose from');

    await camera(page,[40,0],230);await pick(1);
    await move(page,[70,35]);await says(page,'Click to place the town hall');await shot(page,'04-preview');ok('the preview lies along the road');
    await page.keyboard.press('r');await delay(400);await shot(page,'05-turned');await page.keyboard.press('r');await page.keyboard.press('r');await page.keyboard.press('r');
    const began=Date.now();for(let i=0;i<40;i++)await page.mouse.move(...await screen(page,[50+i,35]));console.log('40 pointer moves in',Date.now()-began,'ms');
    await click(page,[20,30]);await says(page,'A road is in the way');await shot(page,'06-refused-road');assert.equal((await plots()).length,0);ok('refused on a road');
    await move(page,[90,100]);await says(page,'beside a road');ok('refused away from a road');
    await page.locator('#plot-cancel').click();await says(page,'Choose a building');await click(page,[70,35]);assert.equal((await plots()).length,0);ok('cancel places nothing');

    await pick(1);await click(page,[70,35]);await placed(1);const [hall]=await plots();await move(page,[70,-120]);await shot(page,'07-town-hall');ok('placed: '+await standing());
    await click(page,[80,30]);await says(page,'Another building is in the way');assert.equal((await plots()).length,1);ok('refused on a building');
    await page.locator('#plot-undo').click();await page.waitForFunction(id=>window.cbReactApp.state.planning.master.gestures[id][0].intent==='Bulldozed',hall);await placed(0);ok('undo removes it');
    await click(page,[70,35]);await placed(1);
    await pick(3);await click(page,[60,-35]);await placed(2);
    await pick(2);await page.locator('#plot-turn').click();await click(page,[125,-35]);await placed(3);
    await pick(5);await click(page,[170,20]);await placed(4);ok('placed on an old Civic zone');
    await pick(102);await click(page,[-50,-35]);await placed(5);
    await pick(101);await click(page,[-40,35]);await placed(6);await page.locator('#plot-cancel').click();await move(page,[0,-150]);await camera(page,[40,0],330);await shot(page,'08-all');ok('parks are placed in the same way');

    await camera(page,[40,0],260);await page.locator('#roads').click();await readyTool(page);
    const roads=async()=>Object.values(await master(page)).filter(g=>g[0].intent.Road).length,before=await roads();
    for(const p of [[70,0],[70,90]])await click(page,p);await click(page,[70,90]);await delay(1200);
    const note=await page.locator('.cb-direct-status').first().textContent();assert.equal(await roads(),before);assert.match(note,/through the town hall/);await shot(page,'09-road-refused');ok('a road through it is refused: '+note.slice(0,70));
    await page.getByText('Cancel drawing',{exact:true}).click().catch(()=>{});await delay(800);

    await page.locator('#inspection').click();await delay(500);await move(page,[60,20]);await click(page,[70,30]);await page.locator('.window.building.pinned').waitFor();await delay(700);await shot(page,'10-inspect');
    const text=await page.locator('.window.building').textContent();assert.match(text,/Town hall/);assert.match(text,/No staff or visitors yet/);ok('inspection names the building');
    await page.locator('.window.building .close-window').click({force:true});await page.locator('.window.building.pinned').waitFor({state:'detached'});

    await page.locator('#bulldozer').click();await readyTool(page);await page.locator('#bulldoze-building').click();await click(page,[70,30]);
    await page.waitForFunction(()=>Object.values(window.cbReactApp.state.planning.master.gestures).filter(g=>g[0].intent.Building?.building_style?.Plotted!==undefined).length===5);await readyTool(page);await delay(700);await shot(page,'11-demolished');ok('the bulldozer removes it');
    await page.locator('#buildings').click();await readyTool(page);assert.equal(await page.locator('#plot-undo').textContent(),'Undo removal');await page.locator('#plot-undo').click();await placed(6);ok('undo brings it back');
    await page.locator('#bulldozer').click();await readyTool(page);await page.locator('#bulldoze-zone').click();await camera(page,[-120,0],260);await click(page,[-175,-20]);
    await page.waitForFunction(()=>!Object.values(window.cbReactApp.state.planning.master.gestures).some(g=>g[0].intent.Zone?.config.land_use==='Recreational'));await readyTool(page);ok('an old Parks zone can be removed');
    await speed(page,16);await page.waitForFunction(()=>Object.values(window.cbReactApp.state.planning.master.gestures).some(g=>g[0].intent.Building?.building_style==='FamilyHouse'),null,{timeout:120000});ok('homes still develop in their zone');
    await page.locator('#inspection').click();await delay(800);const look=await standing();
    assert.deepEqual(errors,[]);const saved=(await plots()).sort();await browser.close();browser=null;await stop(server);server=null;ok('saved and closed');

    server=start();await ready(server);browser=await launch();({page,errors}=await client(browser));
    assert.deepEqual((await plots()).sort(),saved);await page.waitForFunction(()=>Object.keys(window.cbReactApp.state.landUse.rendering.buildingMeshes.PaintWhite).length>0);await delay(2500);console.log('visible before and after reopening',look,await standing());
    await camera(page,[40,0],330);await shot(page,'12-reopened');ok('reopened with all buildings');
    assert.deepEqual(errors,[]);console.log('PASS. Screenshots:',fixture);
}catch(e){console.error(e);process.exitCode=1;if(browser){const p=browser.contexts()[0]?.pages()[0];if(p)await shot(p,'last').catch(()=>{});}console.log('Fixture:',fixture);}
finally{if(browser)await browser.close();if(server)await stop(server).catch(e=>{console.error(e);process.exitCode=1;});}})();
