/* SPDX-License-Identifier: AGPL-3.0-only */
// Run against an isolated native build and matching browser bundle.
// No live saves or executables are touched. Usage: node repo_scripts/bulldozer-e2e.js
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net');
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..');
const fixture=fs.mkdtempSync(path.join(root,'target','bulldozer-landuse-e2e-'));
const host=process.env.CITYBOUND_BULLDOZER_LAND_HOST||'127.0.0.46', http=Number(process.env.CITYBOUND_BULLDOZER_LAND_PORT||12852), address='http://'+host+':'+http+'/';
const save=path.join(fixture,'test-city'), marker=path.join(save,'__cb_unclean');
const exe=process.env.CITYBOUND_SERVER_EXE||path.join(root,'target','release',process.platform==='win32'?'citybound.exe':'citybound');
const ui=process.env.CITYBOUND_TEST_DIST||path.join(root,'cb_browser_ui','target','modern-dist');
fs.cpSync(ui,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});
fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const delay=ms=>new Promise(r=>setTimeout(r,ms));
function free(port){return new Promise((resolve,reject)=>{
    const s=net.createConnection({host,port});s.setTimeout(800);
    s.once('connect',()=>{s.destroy();reject(new Error('Test port in use: '+port));});
    s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));
    s.once('timeout',()=>{s.destroy();reject(new Error('Unknown test port state: '+port));});
});}
function runServer(seconds){
    const child=spawn(exe,['--mode','local','--bind',host+':'+http,'--bind-sim',host+':9999','--run-for-seconds',String(seconds),save],
        {cwd:fixture,windowsHide:true,env:process.env});
    const result={child,stdout:'',stderr:'',exit:null};
    child.stdout.on('data',d=>result.stdout+=d.toString());child.stderr.on('data',d=>result.stderr+=d.toString());
    result.done=new Promise((resolve,reject)=>{
        child.once('error',reject);child.once('exit',(code,signal)=>{result.exit=code;resolve({code,signal});});
    });
    return result;
}
async function ready(server) {
    for(let i=0;i<140;i++){
        if(server.exit!==null) throw Error('Server exited ('+server.exit+'): '+server.stdout+server.stderr);
        if(server.stdout.includes('Simulation running.')&&fs.existsSync(marker)){
            try{if((await fetch(address,{signal:AbortSignal.timeout(1000)})).ok)return;}catch(_){}
        }
        await delay(250);
    }throw Error('Isolated server did not start');
}
async function clean(server){
    const x=await server.done; assert.equal(x.code,0,server.stderr);
    assert.ok(server.stdout.includes('City closed cleanly.'));
    assert.ok(!fs.existsSync(marker));
}
async function client(browser){
    const page=await browser.newPage({viewport:{width:1600,height:1000}});
    const errors=[];page.on('pageerror',err=>{errors.push(err.message);console.error(err.message);});
    await page.goto(address,{waitUntil:'domcontentloaded'});
    await page.locator('#planning').waitFor({state:'visible', timeout:40000});
    await page.waitForFunction(()=>window.cbReactApp&&window.cbRustBrowser&&window.cbReactApp.state.time.time[0]>0,null,{timeout:35000});
    const menu=page.locator('.window.menu');if(await menu.isVisible())await menu.locator('.close-window').click();
    await page.locator('#planning').click();
    return {page,errors};
}
async function newProject(page){
    await page.getByText('Start new project',{exact:true}).click();
    await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];});
}
async function draw(page,y,before){
    await page.mouse.click(320,y);await delay(400);
    await page.mouse.click(565,y);await delay(400);
    await page.mouse.click(810,y);await delay(400);
    await page.mouse.click(810,y);
    await page.waitForFunction(ids=>Object.keys(window.cbReactApp.state.planning.rendering.roadInfos).some(id=>!ids.includes(id)),before,{timeout:20000});
    return await page.evaluate(ids=>Object.keys(window.cbReactApp.state.planning.rendering.roadInfos).find(id=>!ids.includes(id)),before);
}
async function masterIs(page,ids,deleted){
    await page.waitForFunction(({ids,deleted})=>{
        const master=window.cbReactApp.state.planning.master.gestures;
        return ids.every(id=>id===deleted?master[id]?.[0]?.intent==='Bulldozed':!!master[id]?.[0]?.intent?.Road);
    },{ids,deleted},{timeout:20000});
}
const meshCount=page=>page.evaluate(()=>Array.from(window.cbReactApp.state.transport.rendering.laneAsphaltGroups.values()).reduce((n,m)=>n+m.indices.length,0));
async function noErrors(page,errors){
    assert.equal(await page.locator('#errors.errorsHappened').count(),0);
    assert.deepEqual(errors,[]);
}
async function run(){
    await free(http);await free(9999);
    const first=runServer(145);let browser,page;
    const {randomUUID}=require('node:crypto');
    const road={id:randomUUID(),corners:[[-165,0],[165,0]]};
    const zones=[{id:randomUUID(),corners:[[-70,-35],[-38,-35],[-38,0],[-70,0]]},
        {id:randomUUID(),corners:[[25,-35],[57,-35],[57,0],[25,0]]}];
    const centerCamera=async(pos)=>{await page.evaluate(pos=>window.cbReactApp.boundSetState(s=>window.update(s,{camera:{target:{$set:[pos[0],pos[1],0]},distance:{$set:105},pitch:{$set:Math.PI*.36},heading:{$set:Math.PI*.25}}})),pos);await delay(400);};
    try{
        await ready(first);
        browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});
        const client1=await client(browser); page=client1.page;
        await newProject(page);
        // Fixture uses the real browser-to-Rust planning APIs; never mutate
        // renderer, actor state or save contents to fake a building.
        await page.evaluate(({road,zones})=>{
            const api=window.cbRustBrowser,p=window.cbReactApp.state.planning.currentProject;
            let intent={Road:api.new_road_intent(1,1)};
            for(const c of road.corners)intent=api.with_control_point_added(intent,c,true);
            api.start_new_gesture(p,road.id,intent);
            for(const z of zones){
                let zi={Zone:api.new_zone_intent('Residential')};
                for(const c of z.corners)zi=api.with_control_point_added(zi,c,true);
                api.start_new_gesture(p,z.id,zi);
            }
        },{road,zones});
        await page.waitForFunction(()=>{const s=window.cbReactApp.state.planning;return s.projects[s.currentProject]?.undoable_history.length>=3;},null,{timeout:15000});
        await page.getByRole('button',{name:'Implement',exact:true}).click();
        await page.waitForFunction(({road,zones})=>{
            const m=window.cbReactApp.state.planning.master.gestures;
            return m[road.id]?.[0]?.intent.Road&&zones.every(z=>m[z.id]?.[0]?.intent.Zone);
        },{road,zones},{timeout:20000});
        // Let normal immigration/development create a real building actor
        // on one of our two small road-facing zones.
        await page.locator('.sim-time .ant-slider-mark-text').filter({hasText:'32x'}).click();
        const matchHandle=await page.waitForFunction(zones=>{
            const s=window.cbReactApp.state;
            const m=s.planning.master.gestures, api=window.cbRustBrowser;
            for(const [id,version] of Object.entries(m)){
                const intent=version[0]?.intent;
                if(!intent||!intent.Building)continue;
                const shape=api.bulldozer_area(intent);
                if(!shape)continue;
                for(const [actor,p] of Object.entries(s.households.buildingPositions||{})){
                    if(!api.point_in_area(p,shape))continue;
                    const z=zones.find(z=>m[z.id]?.[0]?.intent.Zone&&api.point_in_area(p,api.bulldozer_area(m[z.id][0].intent)));
                    if(z)return {id,actor,p,zone:z.id};
                }
            }return false;
        },zones,{timeout:65000});
        const building=await matchHandle.jsonValue();await matchHandle.dispose();
        console.log('Native-developed actual building',building);
        await page.locator('.sim-time .ant-slider-mark-text').filter({hasText:'1x'}).click();
        await centerCamera(building.p);
        await page.waitForFunction(()=>Object.keys(window.cbReactApp.state.planning.projects).length===0);
        await newProject(page);await page.locator('#bulldozer').click();await page.locator('#bulldoze-building').click();
        await page.mouse.move(800,500);
        await page.waitForFunction(()=>document.querySelector('.cb-bulldozer-status')?.textContent.includes('Click the outlined building'),null,{timeout:10000});
        await page.mouse.click(800,500);
        await page.waitForFunction(id=>{const p=window.cbReactApp.state.planning;return p.projects[p.currentProject]?.undoable_history.some(s=>s.gestures[id]?.intent==='Bulldozed');},building.id,{timeout:15000});
        assert.ok(await page.evaluate(a=>!!window.cbReactApp.state.households.buildingPositions[a],building.actor),'Actual building actor must exist before Implement');
        await page.mouse.move(1400,130);await delay(250);
        await page.screenshot({path:path.join(fixture,'bulldozer-building-preview.png')});
        await page.getByRole('button',{name:'Implement',exact:true}).click();
        await page.waitForFunction(b=>window.cbReactApp.state.planning.master.gestures[b.id]?.[0]?.intent==='Bulldozed',building,{timeout:20000});
        await page.waitForFunction(a=>!window.cbReactApp.state.households.buildingPositions[a],building.actor,{timeout:30000});
        assert.ok(await page.evaluate(z=>!!window.cbReactApp.state.planning.master.gestures[z]?.[0]?.intent.Zone,building.zone),'Zoning preserved: site may redevelop');
        console.log('Building actual actor gone, original zoning preserved:',building.actor,building.zone);
        await page.screenshot({path:path.join(fixture,'bulldozer-building-implemented.png')});
        // Separately queue the original zoning designation, not another road
        // or building actor, and verify the unrelated zone remains.
        await page.waitForFunction(()=>Object.keys(window.cbReactApp.state.planning.projects).length===0);
        await newProject(page);await page.locator('#bulldozing,#bulldozer').first().click();await page.locator('#bulldoze-zone').click();
        await page.mouse.move(800,500);
        await page.waitForFunction(()=>document.querySelector('.cb-bulldozer-status')?.textContent.includes('Click the outlined zone'),null,{timeout:10000});
        await page.mouse.click(800,500);
        await page.waitForFunction(z=>{const p=window.cbReactApp.state.planning;return p.projects[p.currentProject]?.undoable_history.some(s=>s.gestures[z]?.intent==='Bulldozed');},building.zone,{timeout:15000});
        await page.waitForFunction(()=>document.querySelector('[data-testid=bulldozer-pending]')?.textContent==='1');
        await page.mouse.move(1400,130);await delay(250);
        await page.screenshot({path:path.join(fixture,'bulldozer-zone-preview.png')});
        await page.getByRole('button',{name:'Implement',exact:true}).click();
        await page.waitForFunction(({road,zones,building})=>{
            const m=window.cbReactApp.state.planning.master.gestures;
            return m[road.id]?.[0]?.intent.Road&&zones.every(z=>z.id===building.zone?m[z.id]?.[0]?.intent==='Bulldozed':!!m[z.id]?.[0]?.intent.Zone);
        },{road,zones,building},{timeout:20000});
        console.log('Selected zoning lot removed via actual native history; other zoning and road unchanged');
        await noErrors(page,client1.errors);
        await browser.close();browser=null;page=null;
        await clean(first);
        console.log('PASS isolated land-use E2E, screenshots',fixture);
    }finally{
        if(browser){if(page)await page.screenshot({path:path.join(fixture,'bulldozer-landuse-failure.png')}).catch(()=>{});await browser.close();}
        if(first.exit===null)await first.done;
        fs.writeFileSync(path.join(fixture,'server.log'),first.stdout+'\n'+first.stderr);
    }
}
run().catch(e=>{console.error(e);process.exitCode=1;});
