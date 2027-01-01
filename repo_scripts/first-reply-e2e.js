/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// A slow server answers the interface's startup requests in its very first network packet.
// Those replies are requested only once, so dropping that packet leaves a city without roads,
// people or parked cars. This joins the first packets, as a slow server turn does, and checks
// that the plan still arrives. Uses a disposable city only.
const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),{spawn}=require('node:child_process');
const {chromium}=require(process.env.GENESIS_PLAYWRIGHT_PATH||'playwright-core');
const root=path.resolve(__dirname,'..'),host=process.env.GENESIS_FIRST_REPLY_HOST||'127.0.0.98',port=12998;
const exe=process.env.GENESIS_SERVER_EXE||path.join(root,'target','release','genesis.exe'),dist=process.env.GENESIS_TEST_DIST||path.join(root,'cb_browser_ui','target','modern-dist');
const fixture=fs.mkdtempSync(path.join(root,'target','first-reply-e2e-')),delay=ms=>new Promise(r=>setTimeout(r,ms));
fs.cpSync(dist,path.join(fixture,'cb_browser_ui','dist'),{recursive:true});fs.cpSync(path.join(root,'modding'),path.join(fixture,'modding'),{recursive:true});
function joinFirstPackets(){
    const Native=window.WebSocket;
    window.WebSocket=class extends Native{
        addEventListener(type,listener,options){
            if(type!=='message')return super.addEventListener(type,listener,options);
            const fire=data=>{const e=new MessageEvent('message',{data});listener.handleEvent?listener.handleEvent(e):listener(e);};
            let queue=[];
            super.addEventListener('message',e=>{
                if(!queue)return fire(e.data);
                queue.push(new Uint8Array(e.data));
                if(queue.length===1)setTimeout(()=>{
                    const joined=new Uint8Array(queue.reduce((n,p)=>n+p.length,0));let at=0;
                    for(const p of queue){joined.set(p,at);at+=p.length;}
                    window.__joinedPackets=queue.length;queue=null;fire(joined.buffer);
                },400);
            });
        }
    };
}
(async()=>{
    const server=spawn(exe,['--mode','local','--bind',`${host}:${port}`,'--bind-sim',`${host}:9999`,'--run-for-seconds','120','--managed-stdin',path.join(fixture,'city')],{cwd:fixture,windowsHide:true});
    let out='',browser;server.stdout.on('data',d=>out+=d);server.stderr.on('data',d=>out+=d);const done=new Promise(r=>server.once('exit',r));
    try{
        for(let i=0;!out.includes('Simulation running.');i++){assert(i<150&&server.exitCode===null,'server did not start: '+out.slice(-800));await delay(200);}
        await delay(800);
        browser=await chromium.launch({headless:true,...(process.env.GENESIS_BROWSER_PATH?{executablePath:process.env.GENESIS_BROWSER_PATH}:{})});
        for(const joined of [true,true,true,false]){
            const page=await browser.newPage();if(joined)await page.addInitScript(joinFirstPackets);
            await page.goto(`http://${host}:${port}/`);
            const arrived=await page.waitForFunction(()=>window.cbReactApp?.state.planning.master.steps?.length>0,null,{timeout:12000}).then(()=>true,()=>false);
            const packets=await page.evaluate(()=>window.__joinedPackets);
            assert(arrived,`startup replies were lost (${joined?packets+' joined packets':'normal start'})`);
            if(joined)assert(packets>1,'the slow start was not reproduced');
            console.log('ok   plan arrives,',joined?packets+' packets joined':'normal start');await page.close();
        }
        console.log('PASS startup replies survive a slow server');
    }finally{if(browser)await browser.close();server.stdin.end('stop\n');assert.equal(await done,0);}
    fs.rmSync(fixture,{recursive:true,force:true});
})().catch(e=>{console.error(e);process.exitCode=1;});
