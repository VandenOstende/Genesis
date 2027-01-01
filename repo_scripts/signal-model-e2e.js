/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process'),{chromium}=require(process.env.CITYBOUND_PLAYWRIGHT_PATH||'playwright-core');
const {buildSignalInstances,PALETTE}=require('../cb_browser_ui/src/transport_browser/signalMesh');
const repo=path.resolve(process.env.CITYBOUND_SIGNAL_REPO||path.join(__dirname,'..')),target=fs.realpathSync(path.join(repo,'target'));
const fixture=fs.realpathSync(process.env.CITYBOUND_SIGNAL_FIXTURE),save=path.join(fixture,'test-city'),marker=path.join(save,'__cb_unclean');
assert(fixture.startsWith(target+path.sep),'Only isolated disposable target fixtures');
assert.ok(fs.existsSync(save)&&!fs.existsSync(marker)&&fs.readFileSync(path.join(save,'__cb_version.txt'),'utf8').trim()==='citybound-save-schema-12-mobility-grade-separated');
const exe=process.env.CITYBOUND_SERVER_EXE||path.join(repo,'target','manager-runtime-v12-traffic-dashboard','citybound.exe');
const dist=path.resolve(process.env.CITYBOUND_SIGNAL_DIST),dst=path.join(fixture,'cb_browser_ui','dist'); if(dist!==dst)fs.cpSync(dist,dst,{recursive:true});
fs.cpSync(path.join(repo,'modding'),path.join(fixture,'modding'),{recursive:true});
const host='127.0.0.66',port=12964,simPort=9999,url='http://'+host+':'+port+'/',delay=ms=>new Promise(r=>setTimeout(r,ms));
function free(p){return new Promise((resolve,reject)=>{const s=net.createConnection({host,port:p});s.setTimeout(800);s.once('connect',()=>{s.destroy();reject(Error('Busy port '+p));});s.once('error',e=>{s.destroy();e.code==='ECONNREFUSED'?resolve():reject(e);});s.once('timeout',()=>{s.destroy();reject(Error('Cannot verify port '+p));});});}
const rec=buffer=>Array.from({length:buffer.length/8},(_,i)=>buffer.slice(i*8,(i+1)*8));
const color=(r,c)=>r.slice(5).every((x,i)=>Math.abs(x-c[i])<1e-5);
const batchNames=['mast','gantryMast','mastExtension','crossarm','backplate','head','hoods','red','amber','green','panelRow','directionCell','left','straight','right','uTurn','stopLine','structureStopLine'];
let child,browser,page,serverLog='',serverExit=null,errors=[];
let req=4000;
async function speed(n){await page.evaluate(n=>window.cbRustBrowser.set_sim_speed(n),n);await page.waitForFunction(n=>window.cbReactApp.state.time.speed===n,n,{timeout:30000});}
async function graph(){
    for(let k=0;k<15;k++){const q=++req;await page.evaluate(q=>cbRustBrowser.request_transport_status(q),q);await delay(400);const s=await page.evaluate(()=>cbReactApp.state.transport.diagnostics);
        if(s.requestId===q&&Object.keys(s.lanes).length>=50)return Object.fromEntries(Object.entries(s.lanes).sort().map(([id,l])=>[id,{start:l.start,end:l.end,intersection:l.intersection,previous:(l.previous||[]).slice().sort(),next:(l.next||[]).slice().sort(),elevation:l.elevation}]));
    }
    throw Error('native graph missing');
}
async function snapshot(){
    return page.evaluate(names=>{
        const app=window.cbReactApp,transport=app.state.transport.rendering,m=transport.staticMeshes;
        const known={mast:m.signalMast,gantryMast:m.signalGantryMast,mastExtension:m.signalMastExtension,
            crossarm:m.signalCrossarm,backplate:m.signalBackplate,head:m.signalHead,hoods:m.signalHoods,
            red:m.signalRedLens,amber:m.signalAmberLens,green:m.signalGreenLens,panelRow:m.signalPanelRow,directionCell:m.signalDirectionCell,...m.signalArrows};
        const layers=app.renderer.current.props.layers;
        const actual={};
        for(const [name,mesh] of Object.entries(known)){
            if(!mesh)throw Error('Missing installed mesh '+name);
            const matches=layers.flatMap(l=>l.batches||[]).filter(b=>b.mesh===mesh);
            if(matches.length!==1)throw Error('Unexpected mesh batch '+name+' count '+matches.length);
            actual[name]=Array.from(matches[0].instances);
        }
        // Ground and elevated stop-bar layers deliberately share one mesh.
        const stops=layers.flatMap(l=>l.batches||[]).filter(b=>b.mesh===m.signalStopLine);
        if(stops.length!==2)throw Error('Missing stop bar render layers');
        actual.stopLine=Array.from(stops[0].instances);actual.structureStopLine=Array.from(stops[1].instances);
        return {tick:app.state.time.ticks,signals:transport.signalStates,approaches:transport.signalApproaches,batches:actual};
    },batchNames);
}
function verify(s){
    const expected=Object.fromEntries(Object.entries(buildSignalInstances(s.signals,s.approaches)).map(([k,v])=>[k,Array.from(v)]));
    for(const n of batchNames)assert.deepEqual(s.batches[n],expected[n],'Actual WebGL layer instances diverged: '+n);
    // Independent check, not just reproduction of the installed renderer:
    // these native fixtures map each connector to precisely one inbound lane.
    const native=new Map(s.signals),nativePhases=new Map(s.signals.map(([id,x])=>[id,x.green]));
    const greens=[...nativePhases.values()].filter(x=>x===true).length,reds=[...nativePhases.values()].filter(x=>x===false).length;
    assert.ok(greens&&reds);
    const lanes=s.approaches.filter(([,a])=>a.signal_ids.length).map(([id,a])=>({id,items:[...new Set(a.signal_ids)].map(id=>[id,native.get(id)]),pose:a.pose}));
    assert.ok(lanes.every(l=>l.items.every(([,x])=>x&&typeof x.green==='boolean')),'Need complete native phase snapshot');
    assert.equal(lanes.flatMap(l=>l.items).length,native.size,'Each observed native connector belongs to one physical lane in this fixture');
    assert.equal(new Set(lanes.flatMap(l=>l.items.map(([id])=>id))).size,native.size);
    let commonGreen=0,commonRed=0,mixed=0,panelRows=0;
    const glyphs={left:{red:0,green:0,label:0},straight:{red:0,green:0,label:0},right:{red:0,green:0,label:0},uTurn:{red:0,green:0,label:0}};
    for(const l of lanes){
        const allGreen=l.items.every(([,x])=>x.green),allRed=l.items.every(([,x])=>!x.green);
        if(allGreen)commonGreen++;else if(allRed)commonRed++;else mixed++;
        if(l.items.length>1){
            panelRows+=Math.ceil(l.items.length/2);
            for(const [,x] of l.items){
                const k=x.movement===-1?'left':x.movement===0?'straight':x.movement===1?'right':'uTurn';
                glyphs[k][allGreen||allRed?'label':x.green?'green':'red']++;
            }
        }
    }
    const head=rec(s.batches.head),red=rec(s.batches.red),green=rec(s.batches.green);
    assert.equal(head.length,lanes.length,'Exactly one full signal casing per confirmed native incoming lane');
    assert.equal(red.length,head.length);assert.equal(green.length,head.length);
    assert.equal(green.filter(r=>color(r,PALETTE.green)).length,commonGreen);
    assert.equal(red.filter(r=>color(r,PALETTE.red)).length,commonRed);
    assert.equal(red.filter((r,i)=>color(r,PALETTE.inactive)&&color(green[i],PALETTE.inactive)).length,mixed);
    assert.ok(red.every((r,i)=>!(color(r,PALETTE.red)&&color(green[i],PALETTE.green))),'No conflicting broad display within one casing');
    assert.equal(rec(s.batches.amber).length,lanes.length);assert.ok(rec(s.batches.amber).every(r=>color(r,PALETTE.amberInactive)));
    assert.equal(rec(s.batches.panelRow).length,panelRows);assert.equal(rec(s.batches.directionCell).length,2*panelRows);
    for(const [k,n] of Object.entries(glyphs)){
        const records=rec(s.batches[k]);
        assert.equal(records.length,n.red+n.green+n.label);
        assert.equal(records.filter(r=>color(r,PALETTE.red)).length,n.red);
        assert.equal(records.filter(r=>color(r,PALETTE.green)).length,n.green);
        assert.equal(records.filter(r=>color(r,PALETTE.directionLabel)).length,n.label);
    }
    const realBars=new Set(s.approaches.filter(([,a])=>a.pose.marked&&a.signal_ids.length).map(([id])=>id));
    assert.equal(rec(s.batches.stopLine).length+rec(s.batches.structureStopLine).length,realBars.size);
    assert.ok(rec(s.batches.mast).length+rec(s.batches.gantryMast).length<=lanes.length);
    const summary={tick:s.tick,nativeGreen:greens,nativeRed:reds,nativeMovements:nativePhases.size,physicalHeads:head.length,commonGreen,commonRed,mixed,glyphs,bars:realBars.size,roadsideMasts:rec(s.batches.mast).length,gantries:rec(s.batches.gantryMast).length};
    console.log('Verified actual rendered batches',JSON.stringify(summary));return summary;
}
async function camera(target,distance,pitch,heading){
    await page.evaluate(({target,distance,pitch,heading})=>cbReactApp.boundSetState(s=>update(s,{camera:{target:{$set:target},distance:{$set:distance},pitch:{$set:pitch},heading:{$set:heading}}})),{target,distance,pitch,heading});await delay(800);
}
async function shot(name,args){await camera(...args);await page.screenshot({path:path.join(fixture,name+'.png')});}
const id=i=>'9c000000-0000-4000-8000-'+String(i).padStart(12,'0');
async function road(pts,n,lanes){const p=id(100+n),r=id(n);await page.evaluate(p=>cbRustBrowser.start_new_project(p),p);await page.waitForFunction(p=>!!cbReactApp.state.planning.projects[p],p);
    await page.evaluate(({p,r,pts,lanes})=>{let i={Road:cbRustBrowser.new_road_intent(lanes,lanes)};for(const pt of pts)i=cbRustBrowser.with_control_point_added(i,pt,true);cbRustBrowser.start_new_gesture(p,r,i);},{p,r,pts,lanes});
    await page.waitForFunction(p=>cbReactApp.state.planning.projects[p]?.undoable_history.length===1,p);
    await page.evaluate(p=>cbRustBrowser.implement_project(p),p);await page.waitForFunction(r=>!!cbReactApp.state.planning.master.gestures[r]?.[0].intent.Road,r);
}
async function start(){
    await free(port);await free(simPort);child=spawn(exe,['--mode','local','--bind',host+':'+port,'--bind-sim',host+':'+simPort,'--run-for-seconds','300','--managed-stdin',save],{cwd:fixture,windowsHide:true});
    child.stdout.on('data',d=>serverLog+=d);child.stderr.on('data',d=>serverLog+=d);child.on('exit',c=>serverExit=c);
    for(let i=0;i<160;i++){assert(serverExit===null);if(serverLog.includes('Simulation running.'))try{if((await fetch(url,{signal:AbortSignal.timeout(1000)})).ok)return;}catch{}await delay(200);}throw Error('server startup');
}
async function open(){
    browser=await chromium.launch({headless:true,executablePath:process.env.CITYBOUND_BROWSER_PATH,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    page=await browser.newPage({viewport:{width:1920,height:1080}});page.on('pageerror',e=>errors.push(String(e)));
    await page.route('**/*',r=>{let u=new URL(r.request().url());return u.hostname===host||u.protocol==='data:'||u.protocol==='blob:'?r.continue():r.abort();});
    await page.goto(url,{waitUntil:'domcontentloaded'});await page.locator('#roads').waitFor({state:'visible',timeout:45000});
    await page.waitForFunction(()=>window.cbReactApp?.state.transport.rendering.signalStates.length>10&&cbReactApp.renderer.current.props.layers.length>7,null,{timeout:45000});
    if(await page.locator('.window.menu').isVisible())await page.locator('.window.menu .close-window').click();await speed(0);await delay(800);
}
async function stop(){
    if(browser){await browser.close();browser=null;}
    if(child&&serverExit===null){child.stdin.end();for(let i=0;i<180&&serverExit===null;i++)await delay(100);}
    if(child){fs.writeFileSync(path.join(fixture,'signal-model-native.log'),serverLog);assert.equal(serverExit,0);assert(serverLog.includes('City closed cleanly.'));assert(!fs.existsSync(marker));}
}
const proof={schema:'citybound-save-schema-12-mobility-grade-separated',browser:'1920x1080',nativeRuntime:exe,checks:[]};
(async()=>{
 try{
    await start();await open();if(process.env.CITYBOUND_EXPECT_BRAND){assert.equal(await page.title(),process.env.CITYBOUND_EXPECT_BRAND);assert.equal(await page.locator('#logo').textContent(),process.env.CITYBOUND_EXPECT_BRAND.toUpperCase());}const before=await graph();
    assert.deepEqual(before,JSON.parse(fs.readFileSync(process.env.CITYBOUND_SIGNAL_BASE_GRAPH,'utf8')));
    proof.initialGraph=Object.keys(before).length;console.log('Exact initial native lane graph',proof.initialGraph);
    let initial=await snapshot();proof.initial=verify(initial);
    assert.ok(proof.initial.mixed>0&&proof.initial.commonRed+proof.initial.commonGreen>0);
    const singleX=rec(initial.batches.head).filter(r=>Math.hypot(r[0]-150,r[1])<35);
    assert.equal(singleX.length,4,'Single inbound lane on four arms means exactly four full lights');
    const allHead=rec(initial.batches.head),redHead=rec(initial.batches.red),greenHead=rec(initial.batches.green);
    const closeIndex=allHead.findIndex((r,i)=>Math.hypot(r[0]-150,r[1])<35&&color(redHead[i],PALETTE.inactive)&&color(greenHead[i],PALETTE.inactive));
    assert.ok(closeIndex>=0,'A genuine mixed native phase on the original single-lane X');
    const closeHead=allHead[closeIndex];
    const uniformIndex=allHead.findIndex((r,i)=>Math.hypot(r[0]-150,r[1])<35&&(color(redHead[i],PALETTE.red)||color(greenHead[i],PALETTE.green)));
    assert.ok(uniformIndex>=0);
    const uniformHead=allHead[uniformIndex];
    const closeX=[[150,0,0],32,Math.PI*.245,Math.PI*.25];
    await shot('signal-model-X-phase-a',closeX);
    await shot('signal-model-compact-mixed-close',[[closeHead[0],closeHead[1],3.05],10.5,Math.PI*.12,Math.atan2(closeHead[4],closeHead[3])+.23]);
    await shot('signal-model-compact-uniform-close',[[uniformHead[0],uniformHead[1],3.05],10.5,Math.PI*.12,Math.atan2(uniformHead[4],uniformHead[3])+.23]);
    await shot('signal-model-X-driver-view',[[150,0,0],26,Math.PI*.135,Math.PI*.25]);
    await shot('signal-model-X-overview',[[150,0,0],72,Math.PI*.36,Math.PI*.25]);
    await shot('signal-model-T',[[ -150,0,0],44,Math.PI*.27,Math.PI*.25]);
    await camera(...closeX);
    const phases=Object.fromEntries(initial.signals.map(([id,x])=>[id,x.green]));
    await speed(32);
    await page.waitForFunction(old=>cbReactApp.state.transport.rendering.signalStates.some(([id,x])=>Object.prototype.hasOwnProperty.call(old,id)&&old[id]!==x.green),phases,{timeout:40000});
    await speed(0);await delay(800);
    let changed=await snapshot();
    let switches=changed.signals.filter(([id,x])=>Object.prototype.hasOwnProperty.call(phases,id)&&phases[id]!==x.green);
    // Pause/network updates can run through another cycle; reattempt if needed.
    for(let i=0;!switches.length&&i<3;i++){await speed(32);await delay(400);await speed(0);await delay(500);changed=await snapshot();switches=changed.signals.filter(([id,x])=>Object.prototype.hasOwnProperty.call(phases,id)&&phases[id]!==x.green);}
    assert.ok(switches.length);proof.phaseB=verify(changed);assert.deepEqual(changed.batches.head,initial.batches.head,'Physical housings remain identical across native phase changes');proof.changedIds=switches.map(([id])=>id);await shot('signal-model-X-phase-b',closeX);
    assert.deepEqual(await graph(),before);proof.checks.push('Actual native phase changes: one casing per lane remains stable, unanimous general versus mixed exact directional phases, amber remains inactive, exact 67-lane graph before/after');
    // Separate actual multilane intersection on this same disposable copy.
    await speed(32);await road([[400,0],[600,0]],1,2);await road([[500,-100],[500,100]],2,2);
    await page.waitForFunction(()=>cbReactApp.state.transport.rendering.signalApproaches.filter(([,a])=>Math.hypot(a.pose.entry[0]-500,a.pose.entry[1])<35).length>=8,null,{timeout:40000});
    await speed(0);await delay(800);const multi=await snapshot();proof.multilane=verify(multi);
    const realGantries=rec(multi.batches.gantryMast).filter(r=>Math.hypot(r[0]-500,r[1])<40);assert.ok(realGantries.length>=4,'Real elevated multi-lane banks on four actual approaches');
    const heads=rec(multi.batches.head).filter(r=>Math.hypot(r[0]-500,r[1])<40);assert.equal(heads.length,8,'Precisely one housing for each actual lane on the 2+2 native X');assert.ok(heads.every(r=>r[2]>=2.59),'No low side-mounted mast on the real multilane approaches');
    proof.nativeGantries=realGantries.length;proof.nativeMultiHeads=heads.length;proof.checks.push('Actual native 2+2 X-junction four overhead supports with eight compact lane-specific housings');
    await shot('signal-model-multilane',[[500,0,0],52,Math.PI*.26,Math.PI*.25]);
    await shot('signal-model-multilane-top',[[500,0,0],72,Math.PI*.45,Math.PI*.25]);
    assert.deepEqual(errors,[]);await stop();proof.clean=true;fs.writeFileSync(path.join(fixture,'signal-model-proof.json'),JSON.stringify(proof,null,2));console.log('PASS actual renderer / native signals / exact lane graph / clean stop',fixture);
 }catch(e){if(page)try{await page.screenshot({path:path.join(fixture,'signal-model-failure.png')});fs.writeFileSync(path.join(fixture,'signal-model-failed-snapshot.json'),JSON.stringify(await snapshot(),null,2));}catch(inner){console.log('Diagnostic capture:',inner.message);}
    fs.writeFileSync(path.join(fixture,'signal-model-failed-proof.json'),JSON.stringify(proof,null,2));throw e;
 }finally{if(child&&serverExit===null){await stop();}}
})().catch(e=>{console.error(e);process.exitCode=1;});



