/* SPDX-License-Identifier: AGPL-3.0-only */
// Real game smoke test: its own copied browser bundle, loopback and disposable save.
// Never open a live player save or modify its deployed browser assets.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const net = require('node:net');
const { spawn } = require('node:child_process');
const { chromium } = require(process.env.CITYBOUND_PLAYWRIGHT_PATH || 'playwright-core');
const root = path.resolve(__dirname, '..');
const fixture = fs.mkdtempSync(path.join(root, 'target', 'road-material-e2e-'));
const host = '127.0.0.11';
const address = 'http://' + host + ':1257/';
const exe = process.env.CITYBOUND_SERVER_EXE || path.join(root, 'target', 'release', process.platform === 'win32' ? 'citybound.exe' : 'citybound');
const ui = process.env.CITYBOUND_TEST_DIST || path.join(root, 'cb_browser_ui', 'target', 'road-material-dist');
const { ROAD_PRESETS, ROAD_SURFACES } = require('../cb_browser_ui/src/planning_browser/roadPresets');
fs.cpSync(ui, path.join(fixture,'cb_browser_ui','dist'), {recursive:true});
fs.cpSync(path.join(root,'modding'), path.join(fixture,'modding'), {recursive:true});
const save = path.join(fixture, 'test-city');
const marker = path.join(save, '__cb_unclean');
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
function free(port) {
    return new Promise((resolve,reject) => {
        const socket = net.createConnection({host,port});
        socket.setTimeout(800);
        socket.once('connect',() => { socket.destroy(); reject(new Error('Test port already in use: '+port)); });
        socket.once('error', e => e.code === 'ECONNREFUSED' ? resolve() : reject(e));
        socket.once('timeout',() => {socket.destroy();reject(new Error('Cannot verify test port '+port));});
    });
}
function runServer(seconds) {
    const child = spawn(exe, ['--mode','local','--bind',host+':1257','--bind-sim',host+':9999','--run-for-seconds',String(seconds),save], {cwd:fixture,windowsHide:true,env:process.env});
    const result = {child, stdout:'', stderr:'', exit:null};
    child.stdout.on('data',d=>result.stdout+=d.toString());
    child.stderr.on('data',d=>result.stderr+=d.toString());
    result.done = new Promise((resolve,reject) => {
        child.once('error',reject);child.once('exit',(code,signal)=>{result.exit=code;resolve({code,signal});});
    });
    return result;
}
async function waitReady(server) {
    for(let i=0;i<120;i++){
        if(server.exit!==null) throw new Error('Server exited: '+server.stdout+server.stderr);
        if(server.stdout.includes('Simulation running.') && fs.existsSync(marker)){
            try{const r=await fetch(address,{signal:AbortSignal.timeout(1000)});if(r.ok) return;}catch(_){}
        }
        await delay(250);
    }
    throw new Error('Test server did not start');
}
async function waitClean(server){
    const status=await server.done;
    console.log(server.stdout.trim().split('\n').slice(-5).join('\n'));
    assert.equal(status.code,0,server.stderr);
    assert.ok(server.stdout.includes('City closed cleanly.'));
    assert.ok(!fs.existsSync(marker));
}
const readRoads = page => page.evaluate(() => Object.entries(window.cbReactApp.state.planning.rendering.roadInfos || {}).map(([id,r])=>({id,forward:r.nLanesForward,backward:r.nLanesBackward,surface:r.surface})));
async function waitMaster(page, expected){
    // Capture the exact validated native state in one browser evaluation: a
    // separate read would race the asynchronous plan-state refresh.
    assert.equal(expected.length, ROAD_SURFACES.length);
    const handle=await page.waitForFunction(expected=>{
        const current=window.cbReactApp.state.planning.master.gestures||{};
        const restored=expected.map(r=>{
            const v=current[r.id], cfg=v&&v[0].intent.Road&&v[0].intent.Road.lane_config;
            return cfg ? {id:r.id,forward:cfg.n_lanes_forward,backward:cfg.n_lanes_backward,surface:cfg.surface} : null;
        });
        return restored.every((r,i)=>r&&r.forward===expected[i].forward&&r.backward===expected[i].backward&&r.surface===expected[i].surface) ? restored : false;
    },expected,{timeout:20000});
    const snapshot=await handle.jsonValue();
    await handle.dispose();
    assert.deepEqual(snapshot,expected);
    return snapshot;
}
async function pageReady(browser,width,height){
    const page=await browser.newPage({viewport:{width,height}});
    const errors=[];
    page.on('pageerror',e=>{errors.push(e.message);console.error('Browser error:',e.message);});
    await page.goto(address,{waitUntil:'domcontentloaded'});
    await page.locator('#planning').waitFor({state:'visible', timeout:30000});
    await page.waitForFunction(()=>window.cbReactApp && window.cbRustBrowser && window.cbReactApp.state.time.time[0]>0,null,{timeout:25000});
    const menu=page.locator('.window.menu');
    if(await menu.isVisible()) await menu.locator('.close-window').click();
    return {page,errors};
}
async function noErrors(page,errors){
    assert.equal(await page.locator('#errors.errorsHappened').count(),0);
    assert.deepEqual(errors,[]);
}
async function run(){
    await free(1257); await free(9999);
    const first=runServer(70);
    let browser;
    try{
        await waitReady(first);
        browser=await chromium.launch({headless:true, ...(process.env.CITYBOUND_BROWSER_PATH ? {executablePath:process.env.CITYBOUND_BROWSER_PATH} : {})});
        const {page,errors}=await pageReady(browser,1920,1080);
        const bounds=await page.evaluate(()=>[
            window.cbRustBrowser.new_road_intent_with_surface(100,0,'Dirt').lane_config,
            window.cbRustBrowser.new_road_intent_with_surface(0,0,'Gravel').lane_config
        ]);
        assert.deepEqual(bounds,[{n_lanes_forward:6,n_lanes_backward:0,surface:'Dirt'},{n_lanes_forward:1,n_lanes_backward:0,surface:'Gravel'}]);
        await page.locator('#planning').click();
        await page.getByText('Start new project',{exact:true}).click();
        await page.locator('#roads').click();
        await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];});
        assert.equal(await page.locator('#road-preset-two-way-2').getAttribute('aria-pressed'),'true');
        assert.equal(await page.locator('.cb-road-preset').count(),6);
        const expected = [];
        assert.equal(await page.locator('.cb-road-surfaces button').count(),3);
        const rows = [260,450,640];
        const [x1,x2]=[300,790];
        let pavedMarkerIndices=0;
        for(let i=0;i<ROAD_SURFACES.length;i++){
            const surface=ROAD_SURFACES[i].id;
            const p=ROAD_PRESETS[[2,4,0][i]], y=rows[i];
            await page.locator('#road-surface-'+surface.toLowerCase()).click();
            assert.equal(await page.locator('#road-surface-'+surface.toLowerCase()).getAttribute('aria-pressed'),'true');
            const before=await readRoads(page), ids=before.map(r=>r.id);
            const button=page.locator('#road-preset-'+p.id);
            await button.click();
            assert.equal(await button.getAttribute('aria-pressed'),'true');
            await page.mouse.click(x1,y);
            await page.waitForFunction(()=>Array.from(document.querySelectorAll('.cb-road-preset')).every(b=>b.disabled));
            // Deliberately do not sleep between clicking a preset and starting a
            // road. Assert the real first gesture, even before geometry exists.
            const startedHandle=await page.waitForFunction(ids=>{
                const p=window.cbReactApp.state.planning;
                const project=p.projects[p.currentProject];
                const steps=project?.undoable_history||[];
                for(let i=steps.length-1;i>=0;i--) for(const [id,g] of Object.entries(steps[i].gestures)){
                    const cfg=g.intent?.Road?.lane_config;
                    if(!ids.includes(id)&&cfg) return cfg;
                }
                return false;
            },ids,{timeout:15000});
            const started=await startedHandle.jsonValue();await startedHandle.dispose();
            assert.deepEqual(started,{n_lanes_forward:p.forward,n_lanes_backward:p.backward,surface},'Rapid preset-to-draw must use the current actual intent');
            await delay(450);
            await page.mouse.click((x1+x2)/2,y);
            await delay(450);
            await page.mouse.click(x2,y);
            await delay(450);
            await page.mouse.click(x2,y);
            await page.waitForFunction(()=>Array.from(document.querySelectorAll('.cb-road-preset')).every(b=>!b.disabled));
            try {
                await page.waitForFunction(({ids,f,b,surface})=>Object.entries(window.cbReactApp.state.planning.rendering.roadInfos||{}).some(([id,r])=>!ids.includes(id)&&r.nLanesForward===f&&r.nLanesBackward===b&&r.surface===surface),{ids,f:p.forward,b:p.backward,surface},{timeout:20000});
            } catch (error) {
                console.error('Preview failure',surface,await readRoads(page),await page.evaluate(()=>({project:window.cbReactApp.state.planning.projects[window.cbReactApp.state.planning.currentProject],errors:window.cbReactApp.state.errors})));
                await page.screenshot({path:path.join(fixture,'road-material-failure.png')});
                throw error;
            }
            const after=await readRoads(page);
            const road=after.find(r=>!ids.includes(r.id)&&r.forward===p.forward&&r.backward===p.backward&&r.surface===surface);
            assert.ok(road, 'No actual lane preview for '+p.id);
            expected.push(road);
            const markerCount=await page.evaluate(()=>[...window.cbReactApp.state.planning.rendering.currentPreview.lanesToConstructMarkerGroups.values()].reduce((sum,mesh)=>sum+mesh.indices.length,0));
            if(i===0){assert.ok(markerCount>0);pavedMarkerIndices=markerCount;}
            else assert.equal(markerCount,pavedMarkerIndices,'Unpaved roads must not add painted lane markers');
            console.log('Road drawn and native preview confirmed:',surface,p.id,road.id,road.forward+' + '+road.backward);
        }
        await page.waitForFunction(()=>['Asphalt','Gravel','Dirt'].every(surface=>[...window.cbReactApp.state.planning.rendering.currentPreview.surfaceGroups[surface].values()].some(mesh=>mesh.indices.length>0&&mesh.vertices.length>0)));
        await page.locator('#road-mode-edit').click();
        // Independent control point IDs and real drag callbacks must remain
        // functional after the registry fix. Drag two different middle points;
        // assert only the selected gesture changed and material/lane data stays.
        const committedRoads=()=>page.evaluate(()=>{
            const p=window.cbReactApp.state.planning;
            const history=p.projects[p.currentProject].undoable_history;
            return Object.assign({},...history.map(step=>step.gestures));
        });
        for (const [roadIndex,startY,endY] of [[0,260,300],[1,450,485]]){
            const selected=expected[roadIndex];
            const before=await committedRoads();
            const oldPosition=before[selected.id].intent.Road.path.corners[1].position;
            await page.mouse.move(545,startY);
            await page.mouse.down();
            await page.mouse.move(545,endY,{steps:5});
            await page.mouse.up();
            await page.waitForFunction(({id,oldPosition})=>{
                const p=window.cbReactApp.state.planning;
                const history=p.projects[p.currentProject].undoable_history;
                const latest=Object.assign({},...history.map(step=>step.gestures));
                const position=latest[id]?.intent?.Road?.path?.corners?.[1]?.position;
                return position && Math.hypot(position[0]-oldPosition[0],position[1]-oldPosition[1])>1;
            },{id:selected.id,oldPosition},{timeout:20000});
            const after=await committedRoads();
            for (const r of expected){
                const config=after[r.id].intent.Road.lane_config;
                assert.deepEqual(config,{n_lanes_forward:r.forward,n_lanes_backward:r.backward,surface:r.surface});
                if(r.id!==selected.id) assert.deepEqual(after[r.id].intent.Road.path,before[r.id].intent.Road.path);
            }
            console.log('Distinct control-point drag and material preservation PASS:',selected.surface,selected.id);
        }
        // Capture the real scene with all three material roads and the catalog.
        await page.mouse.move(1650,120);
        await page.waitForTimeout(500);
        await page.screenshot({path:path.join(fixture,'road-material-preview.png')});
        for (const [width,height] of [[1280,720],[800,720]]){
            await page.setViewportSize({width,height});
            await delay(250);
            const box=await page.locator('#road-preset-catalog').boundingBox();
            assert.ok(box && box.x>=0 && box.x+box.width<=width+1 && box.y+box.height<=height+1,'Road catalog outside viewport');
            assert.ok(await page.locator('#road-preset-two-way-6').isVisible());
            console.log('Road catalog viewport',width+'×'+height,'PASS');
        }
        await page.setViewportSize({width:1920,height:1080});
        await page.getByRole('button',{name:'Implement',exact:true}).click();
        const implemented=await waitMaster(page,expected);
        console.log('All three actual road gestures implemented:',JSON.stringify(implemented));
        await page.waitForFunction(()=>['Asphalt','Gravel','Dirt'].every(surface=>[...window.cbReactApp.state.transport.rendering['lane'+surface+'Groups'].values()].some(mesh=>mesh.indices.length>0&&mesh.vertices.length>0)));
        await page.mouse.move(1650,120);
        await page.waitForTimeout(500);
        await page.screenshot({path:path.join(fixture,'road-material-implemented.png')});
        await noErrors(page,errors);
        await browser.close();browser=null;
        await waitClean(first);
        const second=runServer(25);
        await waitReady(second);
        browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});
        const reopened=await pageReady(browser,1920,1080);
        await reopened.page.locator('#planning').click();
        const restored=await waitMaster(reopened.page,expected);
        await reopened.page.waitForFunction(()=>['Asphalt','Gravel','Dirt'].every(surface=>[...window.cbReactApp.state.transport.rendering['lane'+surface+'Groups'].values()].some(mesh=>mesh.indices.length>0&&mesh.vertices.length>0)));
        await noErrors(reopened.page,reopened.errors);
        console.log('All three exact road IDs, lane layouts and materials retained after clean restart:',JSON.stringify(restored));
        await reopened.page.screenshot({path:path.join(fixture,'road-material-reopened.png')});
        await browser.close();browser=null;
        await waitClean(second);
        console.log('PASS',fixture);
    } finally { if(browser) await browser.close(); }
}
run().catch(e=>{console.error(e);process.exitCode=1;});
