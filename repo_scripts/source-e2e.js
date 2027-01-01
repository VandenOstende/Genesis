/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const { spawn, spawnSync } = require('node:child_process');
const { chromium } = require(process.env.CITYBOUND_PLAYWRIGHT_PATH || 'playwright-core');
const root = path.resolve(__dirname, '..');
const fixture = fs.mkdtempSync(path.join(root, 'target', 'citybound-e2e-'));
const address = 'http://127.0.0.3:1248/';
const exe = process.env.CITYBOUND_SERVER_EXE || path.join(root, 'target', 'release', process.platform === 'win32' ? 'citybound.exe' : 'citybound');
const ui = process.env.CITYBOUND_TEST_DIST || path.join(root, 'cb_browser_ui', 'target', 'modern-dist');
fs.cpSync(ui, path.join(fixture,'cb_browser_ui','dist'), {recursive:true});
fs.cpSync(path.join(root,'modding'), path.join(fixture,'modding'), {recursive:true});
const save = path.join(fixture,'test-city');
const marker = path.join(save,'__cb_unclean');
const delay = ms => new Promise(resolve => setTimeout(resolve,ms));
function runServer(seconds, port = '1248') {
    const child = spawn(exe, ['--mode','local','--bind','127.0.0.3:'+port,'--bind-sim','127.0.0.3:9999','--run-for-seconds',String(seconds),save], {cwd:fixture,windowsHide:true,env:process.env});
    const result = {child, stdout:'', stderr:'', exit:null};
    child.stdout.on('data',d=>result.stdout+=d.toString());
    child.stderr.on('data',d=>result.stderr+=d.toString());
    result.done = new Promise((resolve,reject) => {
        child.once('error',reject); child.once('exit',(code,signal)=>{ result.exit=code; resolve({code,signal}); });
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
async function pageReady(browser,width,height){
    const page=await browser.newPage({viewport:{width,height}});
    const errors=[];
    page.on('pageerror',e=>{errors.push(e.message);console.error('Browser error:',e.message);});
    await page.goto(address,{waitUntil:'domcontentloaded'});
    await page.locator('#planning').waitFor({state:'visible',timeout:30000});
    await page.waitForFunction(()=>window.cbReactApp && window.cbRustBrowser && window.cbReactApp.state.time.time[0]>0,null,{timeout:25000});
    assert.equal(await page.locator('#planning .cb-tool-label').innerText(),'Plan');
    return {page,errors};
}
const state = page => page.evaluate(() => ({
    time: window.cbReactApp.state.time,
    master: Object.keys(window.cbReactApp.state.planning.master.gestures || {}).length,
    masterIntents: Object.entries(window.cbReactApp.state.planning.master.gestures || {}).map(([id,value])=>[id,Object.keys(value[0].intent||{})]),
    project: window.cbReactApp.state.planning.currentProject,
    projects: window.cbReactApp.state.planning.projects
}));
async function noErrors(page, errors){
    assert.equal(await page.locator('#errors.errorsHappened').count(),0);
    assert.deepEqual(errors,[]);
}
async function run(){
    // Collision prevention: never reuse an active service or user's save.
    try{const r=await fetch(address,{signal:AbortSignal.timeout(1000)});if(r.ok) throw new Error('Test port already in use');}catch(e){if(e.message==='Test port already in use') throw e;}
    const first=runServer(65);
    let browser;
    try{
        await waitReady(first);
        assert.ok(fs.existsSync(path.join(save,'__cb_version.txt')));
        const dupe=spawnSync(exe,['--mode','local','--bind','127.0.0.3:1249','--bind-sim','127.0.0.3:9998','--run-for-seconds','1',save],{cwd:fixture,encoding:'utf8',windowsHide:true});
        assert.equal(dupe.status,2,dupe.stdout+dupe.stderr);
        assert.match(dupe.stderr,/Cannot lock city directory/);
        console.log('Duplicate process rejected before opening city');
        browser=await chromium.launch({headless:true, ...(process.env.CITYBOUND_BROWSER_PATH ? {executablePath:process.env.CITYBOUND_BROWSER_PATH} : {})});
        const {page,errors}=await pageReady(browser,1920,1080);
        const menu=page.locator('.window.menu');
        if(await menu.isVisible()) await menu.locator('.close-window').click();
        await page.locator('#planning').click();
        await page.getByText('Start new project',{exact:true}).click();
        await page.locator('#roads').click();
        await page.waitForFunction(()=>window.cbReactApp.state.planning.currentProject && window.cbReactApp.state.planning.projects[window.cbReactApp.state.planning.currentProject]);
        for(const [x,y] of [[620,450],[910,450],[1140,560],[1140,560]]){
            await page.mouse.click(x,y); await delay(450);
        }
        await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.projects[p.currentProject].undoable_history.length>=2});
        const before=await state(page);
        const count=before.projects[before.project].undoable_history.length;
        await page.locator('#undo').click();
        await page.waitForFunction(n=>{const p=window.cbReactApp.state.planning;return p.projects[p.currentProject].undoable_history.length===n-1},count);
        await page.locator('#redo').click();
        await page.waitForFunction(n=>{const p=window.cbReactApp.state.planning;return p.projects[p.currentProject].undoable_history.length===n},count);
        console.log('Real road history',count,'->',count-1,'->',count);
        await page.locator('#zoning').click();
        for(const id of ['residential','commercial','industrial','agricultural','recreational','administrative']) assert.ok(await page.locator('#'+id).isVisible());
        await page.locator('#residential').click();
        for(const [x,y] of [[720,460],[850,470],[870,590],[720,590],[720,590]]){await page.mouse.click(x,y);await delay(400);}
        await page.getByRole('button',{name:'Implement',exact:true}).click();
        await page.waitForFunction(()=>Object.keys(window.cbReactApp.state.planning.master.gestures||{}).length>0,null,{timeout:15000});
        const implemented=await state(page);
        console.log('Implemented master gestures',implemented.master,JSON.stringify(implemented.masterIntents));
        await page.waitForFunction(()=>{const entries=Object.values(window.cbReactApp.state.planning.master.gestures||{});return entries.some(v=>v[0].intent.Road)&&entries.some(v=>v[0].intent.Zone)},null,{timeout:15000});
        const saved=await state(page);
        assert.ok(saved.masterIntents.some(([,k])=>k.includes('Road'))); assert.ok(saved.masterIntents.some(([,k])=>k.includes('Zone')));
        console.log('Road and zone intent IDs captured:',JSON.stringify(saved.masterIntents));
        await page.locator('.sim-time .ant-slider-mark-text').filter({hasText:'32x'}).click();
        await page.waitForFunction(()=>window.cbReactApp.state.time.speed===32);
        await page.waitForFunction(t=>window.cbReactApp.state.time.ticks>t,saved.time.ticks,{timeout:15000});
        await page.locator('.sim-time .ant-slider-mark-text').filter({hasText:'1x'}).click();
        await page.locator('#inspection').click();
        await page.waitForFunction(()=>window.cbReactApp.state.uiMode==='inspection');
        console.log('Clock and inspection mode PASS. Procedural building generation is independently checked in an existing test fixture.');
        await page.locator('#menu').click();
        await menu.waitFor({state:'visible'});
        assert.ok(await menu.locator('.cb-release-wip[aria-disabled=true]').isVisible());
        await page.route('https://api.github.com/repos/**',route=>route.fulfill({status:200,contentType:'application/json',headers:{'access-control-allow-origin':'*'},body:JSON.stringify(route.request().url().includes('/releases/')?{tag_name:'test-fixture-release'}:[{number:42,title:'Test fixture milestone',open_issues:2,closed_issues:3}])}));
        await menu.getByRole('button',{name:'Check GitHub status'}).click();
        await menu.getByText('test-fixture-release',{exact:true}).waitFor();
        await menu.getByText('Test fixture milestone',{exact:true}).waitFor();
        console.log('GitHub rendering fixture PASS (not live repository data)');
        await page.unroute('https://api.github.com/repos/**');
        await menu.getByRole('button',{name:'Check GitHub status'}).click();
        await page.waitForFunction(()=>!document.querySelector('.cb-action').disabled,null,{timeout:16000});
        console.log('GitHub live check UI:',await menu.locator('.cb-github-status').innerText());
        await menu.getByText('Credits',{exact:true}).click();
        assert.ok(await menu.getByText('Kevin Vanden Ostende',{exact:false}).first().isVisible());
        await menu.getByText('Settings & Controls',{exact:true}).click();
        assert.ok(await menu.getByText('Zoom sensitivity',{exact:true}).isVisible());
        for(const [width,height] of [[1280,720],[800,720]]){
            await page.setViewportSize({width,height}); await delay(300);
            const box=await menu.boundingBox(); assert.ok(box.x>=0 && box.y>=0 && box.x+box.width<=width+1 && box.y+box.height<=height+1);
            console.log('Actual UI layout',width,height,'PASS');
        }
        await page.setViewportSize({width:1920,height:1080});
        await menu.locator('.close-window').click();
        await page.screenshot({path:path.join(fixture,'live-modern-planning.png')});
        await noErrors(page,errors);
        await browser.close(); browser=null;
        await waitClean(first);
        const second=runServer(25);
        await waitReady(second);
        browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH ? {executablePath:process.env.CITYBOUND_BROWSER_PATH} : {})});
        const reopened=await pageReady(browser,1280,720);
        await reopened.page.locator('#planning').click();
        await reopened.page.waitForFunction(expected=>{const current=window.cbReactApp.state.planning.master.gestures||{};return expected.every(([id,kinds])=>current[id]&&kinds.every(kind=>Object.keys(current[id][0].intent||{}).includes(kind)))},saved.masterIntents,{timeout:15000});
        await noErrors(reopened.page,reopened.errors);
        console.log('Reopened actual city retains exact road/zone gesture IDs:',JSON.stringify((await state(reopened.page)).masterIntents));
        await reopened.page.screenshot({path:path.join(fixture,'live-reopened-city.png')});
        await browser.close();browser=null;
        await waitClean(second);
        console.log('PASS',fixture);
    } finally { if(browser) await browser.close(); }
}
run().catch(e=>{console.error(e);process.exitCode=1;});
