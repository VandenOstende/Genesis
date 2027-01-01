/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs=require('node:fs'),path=require('node:path'),cp=require('node:child_process'),assert=require('node:assert/strict');
const root=path.resolve(__dirname,'..');
const source=process.argv[2] && fs.realpathSync(process.argv[2]);
const relative=source && path.relative(fs.realpathSync(path.join(root,'target')),source);
if(!source || !relative || path.isAbsolute(relative) || relative.startsWith('..') || !fs.existsSync(path.join(source,'__cb_version.txt')) || fs.existsSync(path.join(source,'__cb_unclean'))) throw new Error('Provide a clean disposable test city under target');
const {mat4,vec3,vec4}=require('./modern-build/node_modules/gl-matrix');
const {chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH || 'playwright-core');
const work=fs.mkdtempSync(path.join(root,'target','inspection-e2e-'));
fs.cpSync(source,path.join(work,'test-city'),{recursive:true});
fs.cpSync(path.join(root,'cb_browser_ui','target','modern-dist'),path.join(work,'cb_browser_ui','dist'),{recursive:true});
fs.cpSync(path.join(root,'modding'),path.join(work,'modding'),{recursive:true});
const child=cp.spawn(path.join(root,'target/release',process.platform==='win32'?'citybound.exe':'citybound'),['--mode','local','--bind','127.0.0.4:1250','--bind-sim','127.0.0.4:9999','--run-for-seconds','35','test-city'],{cwd:work,windowsHide:true});
child.stdout.on('data',x=>console.log(x.toString().trim()));child.stderr.on('data',x=>console.error(x.toString().trim()));
const done=new Promise((res,rej)=>{child.on('error',rej);child.on('exit',res)});
async function main(){
 let browser;
 try {
    let ready=false;for(let i=0;i<30;i++){try{let r=await fetch('http://127.0.0.4:1250/',{signal:AbortSignal.timeout(1000)});if(r.ok){ready=true;break;}}catch{}await new Promise(r=>setTimeout(r,500));}
    assert.ok(ready);
    browser=await chromium.launch({headless:true,...(process.env.CITYBOUND_BROWSER_PATH?{executablePath:process.env.CITYBOUND_BROWSER_PATH}:{})});
    const page=await browser.newPage({viewport:{width:1920,height:1080}}),errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    await page.goto('http://127.0.0.4:1250/');
    await page.locator('#inspection').waitFor();
    if(await page.locator('.window.menu').isVisible()) await page.locator('.window.menu .close-window').click();
    await page.locator('#inspection').click();
    await page.waitForFunction(()=>Object.keys(window.cbReactApp.state.households.buildingPositions||{}).length>0,null,{timeout:15000});
    const data=await page.evaluate(()=>({positions:window.cbReactApp.state.households.buildingPositions,camera:window.cbReactApp.state.camera,fov:window.cbReactApp.state.settings.camera.verticalFov,w:innerWidth,h:innerHeight}));
    const {target,heading,pitch,distance}=data.camera;
    const eye=vec3.add(vec3.create(),target,[-distance*Math.cos(heading)*Math.cos(pitch),-distance*Math.sin(heading)*Math.cos(pitch),distance*Math.sin(pitch)]);
    const view=mat4.lookAt(mat4.create(),eye,target,[0,0,1]),projection=mat4.perspective(mat4.create(),data.fov*Math.PI,data.w/data.h,0.1,50000);
    let inspected=false;
    for(const [id,p] of Object.entries(data.positions)){
        const v=vec4.transformMat4(vec4.create(),[p[0],p[1],0,1],view),s=vec4.transformMat4(vec4.create(),v,projection);
        const x=data.w*(0.5+s[0]/s[3]*0.5),y=data.h*(0.5-s[1]/s[3]*0.5);
        if(x<100||x>data.w-100||y<130||y>data.h-130)continue;
        await page.mouse.move(x,y); await page.waitForTimeout(500);
        if(await page.locator('.window.building').isVisible()){
          await page.mouse.click(x,y);
          await page.locator('.window.building.pinned').waitFor({state:'visible',timeout:3000});
          await page.waitForTimeout(500);
          console.log('INSPECTED',id,(await page.locator('.window.building').innerText()).slice(0,200));
          await page.screenshot({path:path.join(work,'inspected-building.png')});
          await page.locator('.window.building .close-window').click(); inspected=true;break;
        }
    }
    assert.ok(inspected,'No visible inspectable building');
    assert.deepEqual(errors,[]);
    console.log('Building inspect and pin/close PASS',work);
 }finally{if(browser)await browser.close();}
 const code=await done; assert.equal(code,0); assert.ok(!fs.existsSync(path.join(work,'test-city','__cb_unclean')));
}
main().catch(e=>{console.error(e);process.exitCode=1;});
