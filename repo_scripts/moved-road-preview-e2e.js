/* SPDX-License-Identifier: AGPL-3.0-only */
// A road that is moved after it was built must not reappear at its former
// position while drawing zones or roads, and built roads must not switch to a
// separate planning look. Runs on a disposable city, never on a player save.
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net');
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..');
const fixture=fs.mkdtempSync(path.join(root,'target','moved-road-e2e-'));
const host=process.env.GENESIS_MOVED_ROAD_HOST||'127.0.0.47',http=Number(process.env.GENESIS_MOVED_ROAD_PORT||12867),address='http://'+host+':'+http+'/';
const save=path.join(fixture,'test-city'),marker=path.join(save,'__cb_unclean');
const exe=process.env.GENESIS_SERVER_EXE||path.join(root,'target','release',process.platform==='win32'?'genesis.exe':'genesis');
const ui=process.env.GENESIS_TEST_DIST||path.join(root,'cb_browser_ui','target','modern-dist');
fs.cpSync(ui,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});
fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
const delay=ms=>new Promise(r=>setTimeout(r,ms));
const free=port=>new Promise((resolve,reject)=>{
    const s=net.createConnection({host,port});s.setTimeout(800);
    s.once('connect',()=>{s.destroy();reject(Error('Test port in use: '+port));});
    s.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));
    s.once('timeout',()=>{s.destroy();reject(Error('Unknown test port state: '+port));});
});
const problems=[];
const check=(ok,message)=>{console.log((ok?'ok   ':'FAIL ')+message);if(!ok)problems.push(message);};

async function readyTool(page){
    await page.waitForFunction(()=>{const p=window.cbReactApp.state.planning;return p.currentProject&&p.projects[p.currentProject];},null,{timeout:20000});
    await delay(900); // at least one preview round trip
}
const master=page=>page.evaluate(()=>window.cbReactApp.state.planning.master.gestures);
// Triangles of the road preview, in total and around one world position.
const preview=(page,near=null)=>page.evaluate(near=>{
    const c=window.cbReactApp.state.planning.rendering.currentPreview;
    const meshes=[...Object.values(c.surfaceGroups).flatMap(g=>[...g.values()]),...c.lanesToConstructMarkerGroups.values(),...c.lanesToConstructMarkerGapsGroups.values()];
    let total=0,close=0;
    for(const m of meshes){total+=m.indices.length;if(near)for(const i of m.indices)if(Math.hypot(m.vertices[i*3]-near[0],m.vertices[i*3+1]-near[1])<12)close++;}
    return {total,close};
},near);
async function add(page,points,kind,finish=true){
    const before=Object.keys(await master(page));
    for(const [x,y] of points){await page.mouse.click(x,y);await delay(600);}
    if(!finish)return null;
    await page.mouse.click(...points.at(-1));
    const found=await page.waitForFunction(({before,kind})=>Object.entries(window.cbReactApp.state.planning.master.gestures).find(([id,g])=>!before.includes(id)&&g[0].intent[kind])?.[0]||false,{before,kind},{timeout:20000});
    return found.jsonValue();
}
const shot=(page,name)=>page.screenshot({path:path.join(fixture,name+'.png')});

async function run(){
    await free(http);await free(9999);
    const child=spawn(exe,['--mode','local','--bind',host+':'+http,'--bind-sim',host+':9999','--managed-stdin',save],{cwd:fixture,windowsHide:true});child.stdin.on('error',()=>{});
    let out='',exit=null;child.stdout.on('data',d=>out+=d);child.stderr.on('data',d=>out+=d);
    const done=new Promise((resolve,reject)=>{child.once('error',reject);child.once('exit',code=>{exit=code;resolve(code);});});
    let browser,page;
    try{
        for(let i=0;;i++){
            if(exit!==null||i>140)throw Error('Isolated server did not start: '+out);
            if(out.includes('Simulation running.')&&fs.existsSync(marker)){try{if((await fetch(address,{signal:AbortSignal.timeout(1000)})).ok)break;}catch(_){}}
            await delay(250);
        }
        browser=await chromium.launch({headless:true,...(process.env.GENESIS_BROWSER_PATH?{executablePath:process.env.GENESIS_BROWSER_PATH}:{})});
        page=await browser.newPage({viewport:{width:1600,height:1000}});
        page.setDefaultTimeout(10000);const errors=[];page.on('pageerror',e=>errors.push(e.message));
        await page.goto(address,{waitUntil:'domcontentloaded'});
        await page.locator('#roads').waitFor({state:'visible',timeout:45000});
        await page.waitForFunction(()=>window.cbReactApp&&window.cbReactApp.state.time.time[0]>0,null,{timeout:35000});
        // Known separate issue: the interface can miss its first planning reply.
        // Reopening the page is the normal workaround; it is reported, not hidden.
        const connected=()=>page.waitForFunction(()=>window.cbReactApp?.state.planning.master.steps?.length>0,null,{timeout:8000}).then(()=>true,()=>false);
        for(let i=1;!await connected();i++){
            if(i>3)throw Error('No planning reply after reloading');
            console.log('note: first planning reply missed, page reloaded');
            await page.reload({waitUntil:'domcontentloaded'});
        }
        const menu=page.locator('.window.menu');if(await menu.isVisible())await menu.locator('.close-window').click();

        await page.locator('#roads').click();await readyTool(page);
        await add(page,[[250,240],[465,240],[680,240]],'Road');await readyTool(page);
        const moved=await add(page,[[465,240],[465,420],[465,600]],'Road');await readyTool(page);
        check((await preview(page)).total===0,'built roads leave the drawing preview');
        const oldEnd=(await master(page))[moved][0].intent.Road.path.corners.at(-1).position;

        await page.locator('#road-mode-edit').click();await delay(700);
        await page.mouse.move(465,600);await delay(200);await page.mouse.down();
        await page.mouse.move(600,590,{steps:6});await page.mouse.move(760,560,{steps:8});await delay(900);
        check((await preview(page)).total>0,'moving a road shows its new course');
        await shot(page,'1-moving');
        await page.mouse.up();
        await page.waitForFunction(({moved,oldEnd})=>{const p=window.cbReactApp.state.planning.master.gestures[moved][0].intent.Road.path.corners.at(-1).position;return Math.hypot(p[0]-oldEnd[0],p[1]-oldEnd[1])>20;},{moved,oldEnd},{timeout:20000});
        await readyTool(page);await delay(1500);await shot(page,'2-moved-edit-tool');
        let p=await preview(page,oldEnd);
        check(p.close===0,'former road position is gone in the edit tool ('+p.close+')');
        check(p.total===0,'no preview remains after the move ('+p.total+')');

        await page.locator('#zoning').click();await readyTool(page);
        await add(page,[[850,250],[1150,250],[1150,400]],'Zone',false);await page.mouse.move(850,400);await delay(900);
        await shot(page,'3-drawing-zone');
        p=await preview(page,oldEnd);check(p.close===0,'former road position is gone while drawing a zone ('+p.close+')');
        await page.mouse.click(850,400);await delay(600);await page.mouse.click(850,400);
        await page.waitForFunction(()=>Object.values(window.cbReactApp.state.planning.master.gestures).some(g=>g[0].intent.Zone),null,{timeout:20000});

        await page.locator('#roads').click();await readyTool(page);await page.locator('#road-mode-draw').click();await page.locator('#road-surface-gravel').click();
        await add(page,[[850,560],[1000,560]],'Road',false);await page.mouse.move(1150,560);await delay(900);
        await shot(page,'4-drawing-road');
        p=await preview(page,oldEnd);check(p.close===0,'former road position is gone while drawing a road ('+p.close+')');
        check(await page.evaluate(()=>window.cbReactApp.state.planning.rendering.currentPreview.surfaceGroups.Gravel.size>0),'the gravel road being drawn stays visible');
        await page.getByText('Cancel drawing',{exact:true}).click();await readyTool(page);
        check((await preview(page)).total===0,'a cancelled road leaves no preview');
        await page.locator('#inspection').click();await delay(1200);await shot(page,'5-inspection');
        assert.deepEqual(errors,[]);
    }finally{
        if(browser){if(page)await shot(page,'last').catch(()=>{});await browser.close();}
        if(exit===null){child.stdin.end('stop\n');await done;}
        fs.writeFileSync(path.join(fixture,'server.log'),out);
    }
    assert.equal(exit,0,out);assert.ok(!fs.existsSync(marker));
    console.log('Screenshots:',fixture);
    assert.deepEqual(problems,[]);
    console.log('PASS moved roads and construction preview');
}
run().catch(e=>{console.error(e);process.exitCode=1;});
