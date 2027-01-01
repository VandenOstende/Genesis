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
const fixture = fs.mkdtempSync(path.join(root, 'target', 'road-connection-e2e-'));
const host = '127.0.0.22';
const address = 'http://' + host + ':1268/';
const exe = process.env.CITYBOUND_SERVER_EXE || path.join(root, 'target', 'release', process.platform === 'win32' ? 'citybound.exe' : 'citybound');
const ui = process.env.CITYBOUND_TEST_DIST || path.join(root, 'cb_browser_ui', 'target', 'road-catalog-dist');
const { ROAD_PRESETS } = require('../cb_browser_ui/src/planning_browser/roadPresets');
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
    const child = spawn(exe, ['--mode','local','--bind',host+':1268','--bind-sim',host+':9999','--run-for-seconds',String(seconds),save], {cwd:fixture,windowsHide:true,env:process.env});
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
const readRoads = page => page.evaluate(() => Object.entries(window.cbReactApp.state.planning.rendering.roadInfos || {}).map(([id,r])=>({id,forward:r.nLanesForward,backward:r.nLanesBackward})));
async function waitMaster(page, expected){
    // Capture the exact validated native state in one browser evaluation: a
    // separate read would race the asynchronous plan-state refresh.
    assert.equal(expected.length, ROAD_PRESETS.length);
    const handle=await page.waitForFunction(expected=>{
        const current=window.cbReactApp.state.planning.master.gestures||{};
        const restored=expected.map(r=>{
            const v=current[r.id], cfg=v&&v[0].intent.Road&&v[0].intent.Road.lane_config;
            return cfg ? {id:r.id,forward:cfg.n_lanes_forward,backward:cfg.n_lanes_backward} : null;
        });
        return restored.every((r,i)=>r&&r.forward===expected[i].forward&&r.backward===expected[i].backward) ? restored : false;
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
    await free(1268);await free(9999);const first=runServer(90);let browser;
    try{await waitReady(first);browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});const {page,errors}=await pageReady(browser,1920,1080);
        await page.locator('#planning').click();await page.getByText('Start new project',{exact:true}).click();await page.locator('#roads').click();await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];});
        const gestures=()=>page.evaluate(()=>{const p=window.cbReactApp.state.planning;const project=p.projects[p.currentProject];const out={};for(const step of project?.undoable_history||[]){Object.assign(out,step.gestures);}return Object.fromEntries(Object.entries(out).filter(([,g])=>g.intent?.Road).map(([id,g])=>[id,g.intent.Road]));});
        async function clickRoad(points){for(const [x,y] of points){await page.mouse.click(x,y);await delay(400);}await page.waitForFunction(()=>Array.from(document.querySelectorAll('.cb-road-preset')).every(b=>!b.disabled));}
        await clickRoad([[400,420],[925,420],[1450,420],[1450,420]]);await page.waitForFunction(()=>Object.keys(window.cbReactApp.state.planning.rendering.roadInfos).length===1);const original=await gestures();const originalId=Object.keys(original)[0];assert.ok(originalId);assert.equal(original[originalId].path.corners.length,3);
        // EXACT original failure: first click on an existing planned street.
        await page.mouse.click(925,421);await page.waitForFunction(()=>Array.from(document.querySelectorAll('.cb-road-preset')).every(b=>b.disabled));await delay(500);const started=await gestures();const newId=Object.keys(started).find(id=>id!==originalId);assert.ok(newId,'New gesture must start instead of calling missing insert API');const a=original[originalId].path.corners[1].position,b=started[newId].path.corners[0].position;assert.ok(Math.hypot(a[0]-b[0],a[1]-b[1])<2,'Start must snap to existing centerline');
        await clickRoad([[925,600],[925,690],[925,690]]);await page.waitForFunction(()=>Object.keys(window.cbReactApp.state.planning.rendering.roadInfos).length>=2);
        // Actual crossing from unoccupied ground through an existing street.
        await clickRoad([[1180,200],[1180,615],[1180,615]]);await page.waitForFunction(()=>Object.keys(window.cbReactApp.state.planning.rendering.roadInfos).length>=3);const drawn=await gestures();assert.equal(Object.keys(drawn).length,3);assert.deepEqual(drawn[originalId],original[originalId]);
        await page.locator('#road-mode-edit').click();assert.equal(await page.locator('#road-mode-edit').getAttribute('aria-pressed'),'true');await delay(350);await page.mouse.click(600,420);await page.waitForFunction(id=>{const p=window.cbReactApp.state.planning;let g;for(const step of p.projects[p.currentProject].undoable_history){if(step.gestures[id])g=step.gestures[id];}return g?.intent?.Road?.path.corners.length===4;},originalId,{timeout:15000});const edited=await gestures();assert.deepEqual(edited[originalId].lane_config,original[originalId].lane_config);assert.deepEqual(edited[newId],drawn[newId]);await noErrors(page,errors);await page.mouse.move(1600,130);await page.screenshot({path:path.join(fixture,'road-connection-edit.png')});
        await page.locator('#road-mode-draw').click();await page.getByRole('button',{name:'Implement',exact:true}).click();await page.waitForFunction(ids=>ids.every(id=>window.cbReactApp.state.planning.master.gestures[id]),Object.keys(edited));await page.waitForFunction(()=>[...window.cbReactApp.state.transport.rendering.laneAsphaltGroups.values()].some(m=>m.indices.length>0));await page.screenshot({path:path.join(fixture,'road-connection-implemented.png')});await noErrors(page,errors);console.log('PASS actual snap, new T and crossing in same project, edit insert, native geometry, no missing API errors',fixture);await browser.close();browser=null;await waitClean(first);
    }finally{if(browser)await browser.close();}
}
run().catch(e=>{console.error(e);process.exitCode=1;});