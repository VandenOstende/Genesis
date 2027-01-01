/* SPDX-License-Identifier: AGPL-3.0-only */
// Draw a road that crosses itself and roads that meet at a sharp angle with the
// mouse, then save and reopen. Runs on a disposable city, never on a player save.
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net');
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..');
const fixture=fs.mkdtempSync(path.join(root,'target','junction-e2e-'));
const host=process.env.GENESIS_JUNCTION_HOST||'127.0.0.101',http=Number(process.env.GENESIS_JUNCTION_PORT||12901),address='http://'+host+':'+http+'/';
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
async function add(page,points,kind,finish=true){
    const before=Object.keys(await master(page));
    for(const [x,y] of points){await page.mouse.click(x,y);await delay(600);}
    if(!finish)return null;
    await page.mouse.click(...points.at(-1));
    const found=await page.waitForFunction(({before,kind})=>Object.entries(window.cbReactApp.state.planning.master.gestures).find(([id,g])=>!before.includes(id)&&g[0].intent[kind])?.[0]||false,{before,kind},{timeout:20000});
    return found.jsonValue();
}
const shot=(page,name)=>page.screenshot({path:path.join(fixture,name+'.png')});

const laneTriangles=page=>page.evaluate(()=>[...window.cbReactApp.state.transport.rendering.laneAsphaltGroups.values()].reduce((n,m)=>n+m.indices.length,0));

async function visit(use){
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

        await use(page);
        assert.deepEqual(errors,[]);
    }finally{
        if(browser){if(page)await shot(page,'last').catch(()=>{});await browser.close();}
        if(exit===null){child.stdin.end('stop\n');await done;}
        fs.writeFileSync(path.join(fixture,'server.log'),out);
    }
    assert.equal(exit,0,out);assert.ok(!fs.existsSync(marker));
}
async function run(){
    let built,triangles;
    await visit(async page=>{
        const shapes=await page.evaluate(()=>{
            const api=window.cbRustBrowser;
            const test=(lanes,points)=>{const intent=api.fit_ground_road({Road:api.new_road_intent(lanes,lanes)},points);return !!intent&&api.road_shape_validation(intent,points);};
            const loop=[[-250,0],[40,0],[80,40],[40,80],[0,40],[0,-250]];
            return {loop:test(1,loop),wideLoop:test(3,loop),endsOnItself:test(1,[...loop.slice(0,-1),[0,0]]),
                throughOwnPoint:test(1,[[-250,0],[0,0],[40,0],[80,40],[40,80],[0,40],[0,-250]]),
                alongside:test(1,[[0,0],[100,0],[100,5],[0,5]]),tinyLoop:test(1,[[-100,0],[4,0],[8,4],[4,8],[0,4],[0,-100]])};
        });
        assert.deepEqual(shapes,{loop:true,wideLoop:true,endsOnItself:true,throughOwnPoint:true,alongside:false,tinyLoop:false});
        await page.locator('#roads').click();await readyTool(page);
        const loop=await add(page,[[250,480],[650,480],[800,330],[650,180],[500,330],[610,630]],'Road');await readyTool(page);
        const base=await add(page,[[950,580],[1250,580],[1550,580]],'Road');await readyTool(page);
        const sharp=await add(page,[[1000,580],[1250,490],[1500,400]],'Road');await readyTool(page);
        built=[loop,base,sharp];
        await page.locator('#inspection').click();await delay(2500);
        triangles=await laneTriangles(page);check(triangles>0,'lanes are built ('+triangles+')');
        await shot(page,'1-built');
    });
    await visit(async page=>{
        await page.waitForFunction(ids=>ids.every(id=>window.cbReactApp.state.planning.master.gestures[id]),built,{timeout:20000});
        await page.waitForFunction(n=>[...window.cbReactApp.state.transport.rendering.laneAsphaltGroups.values()].reduce((s,m)=>s+m.indices.length,0)===n,triangles,{timeout:20000});
        check(true,'the same lanes return after saving and reopening');
        await shot(page,'2-reopened');
    });
    console.log('Screenshots:',fixture);
    assert.deepEqual(problems,[]);
    console.log('PASS self-crossing and sharp junctions');
}
run().catch(e=>{console.error(e);process.exitCode=1;});
