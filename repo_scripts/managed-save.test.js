/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const {needsPrepare,prepareFrame,attachChild,CHANNEL}=require('../cb_browser_ui/src/managedSave');
function fakeWindow(origin){
 const listeners=new Set();
 return {location:{origin},crypto:require('node:crypto').webcrypto,addEventListener:(_,fn)=>listeners.add(fn),removeEventListener:(_,fn)=>listeners.delete(fn),emit:event=>Array.from(listeners).forEach(fn=>fn(event)),listeners};
}
const manager='http://127.0.0.33:1201',game='http://127.0.0.33:1202',url=game+'/';
test('legacy saves bypass direct prepare protocol; schema8 and future direct versions require it',()=>{
 assert.equal(needsPrepare('citybound-save-schema-4-modern-rust-materials'),false);
 assert.equal(needsPrepare('citybound-save-schema-8-direct-construction'),true);
 assert.equal(needsPrepare('citybound-save-schema-10-next'),true);
 assert.equal(needsPrepare(null),false);
});
test('parent rejects wrong origin, wrong frame, and wrong nonce; acknowledges only current child',async()=>{
 const win=fakeWindow(manager),sent=[],child={postMessage:(msg,origin)=>sent.push({msg,origin})};
 const frame={contentWindow:child,getAttribute:()=>url+'#citybound-manager='+encodeURIComponent(manager)};
 let resolved=false;
 const p=prepareFrame(win,frame,url,100).then(v=>{resolved=true;return v;});
 const req=sent[0].msg;assert.equal(sent[0].origin,game);assert.equal(req.type,'prepare');
 const good={origin:game,source:child,data:{...req,type:'prepared'}};
 win.emit({...good,origin:'https://example.com'});win.emit({...good,source:{}});win.emit({...good,data:{...good.data,requestId:'f'.repeat(32)}});
 await Promise.resolve();assert.equal(resolved,false);
 win.emit(good);const lease=await p;assert.equal(resolved,true);assert.equal(win.listeners.size,0);
 lease.release();assert.deepEqual(sent.at(-1),{origin:game,msg:{...req,type:'release'}});
});
test('parent times out without an acknowledgement, releases request and never falsely reports ready',async()=>{
 const win=fakeWindow(manager),sent=[],child={postMessage:msg=>sent.push(msg)};
 const frame={contentWindow:child,getAttribute:()=>url+'#citybound-manager='+encodeURIComponent(manager)};
 await assert.rejects(prepareFrame(win,frame,url,15),/Nothing was stopped/);
 assert.equal(sent.at(-1).type,'release');assert.equal(win.listeners.size,0);
});
test('child accepts only verified parent and acknowledges only after asynchronous preparation',async()=>{
 const win=fakeWindow(game),sent=[];win.parent={postMessage:(msg,origin)=>sent.push({msg,origin})};
 let count=0,released=0,done;
 const detach=attachChild(win,manager,()=>{count++;return new Promise(r=>done=r);},()=>released++);
 const good={origin:manager,source:win.parent,data:{channel:CHANNEL,type:'prepare',requestId:'a'.repeat(32)}};
 win.emit({...good,origin:'http://127.0.0.33:5555'});win.emit({...good,source:{}});win.emit(good);
 await Promise.resolve();assert.equal(count,1);assert.equal(sent.length,0);
 win.emit({...good,data:{...good.data,requestId:'b'.repeat(32)}});assert.equal(count,1);
 done();await new Promise(r=>setImmediate(r));assert.equal(sent.length,1);assert.deepEqual(sent[0],{origin:manager,msg:{...good.data,type:'prepared'}});
 win.emit({...good,data:{...good.data,type:'release'}});assert.equal(released,1);detach();
});
test('actual launcher save actions await prepare acknowledgement before POST; legacy and timeout behavior',async()=>{
 const vm=require('node:vm'),fs=require('node:fs'),path=require('node:path');
 const app=fs.readFileSync(path.join(__dirname,'city-manager','app.js'),'utf8');
 function fixture(schema,route){
  const calls=[],nodes=new Map();let acknowledge,rejectPrepare;
  const active={id:'fixture',name:'Test',ready:true,stopping:false,gameUrl:url,schema};
  function el(id){return {style:{},hidden:false,disabled:false,src:'about:blank',focus(){},replaceChildren(){},append(){},addEventListener(){},getAttribute(name){return this[name];},cloneNode(){return {...el(id),src:this.src};},replaceWith(other){if(id)nodes.set(id,other);}};}
  const document={getElementById(id){if(!nodes.has(id))nodes.set(id,el(id));return nodes.get(id);},querySelector:()=>({content:'token'}),querySelectorAll:()=>[],createElement:el,addEventListener(){},hasFocus:()=>true};
  const window={CityboundManagedSave:{needsPrepare,prepareFrame:()=>{calls.push('prepare');return new Promise((ok,no)=>{acknowledge=()=>ok({release:()=>calls.push('release')});rejectPrepare=()=>no(Error('Nothing was stopped. Retry saving.'));});}},clearInterval(){},addEventListener(){}};
  const location={origin:manager};
  const context=vm.createContext({document,window,location,encodeURIComponent,setInterval:()=>1,setTimeout,innerWidth:1920,fetch:async endpoint=>{
   calls.push(endpoint);
   return {ok:true,json:async()=>({active:endpoint==='/api/status'||endpoint==='/api/save-continue'?active:null,saves:[],closed:endpoint==='/api/quit'})};
  }});
  vm.runInContext(app,context);
  return {calls,nodes,context,run:()=>vm.runInContext('action('+JSON.stringify(route)+',{},'+(route==='/api/save-continue')+')',context),ack:()=>acknowledge(),fail:()=>rejectPrepare()};
 }
 for(const route of ['/api/save-exit','/api/save-continue','/api/quit']){
  const f=fixture('citybound-save-schema-8-direct-construction',route);
  await new Promise(r=>setImmediate(r));const done=f.run();await Promise.resolve();
  assert.ok(f.calls.includes('prepare'),route);assert.ok(!f.calls.includes(route),route+' cannot POST before prepare');
  f.ack();await done;assert.ok(f.calls.indexOf('prepare')<f.calls.indexOf(route),route);
 }
 const legacy=fixture('citybound-save-schema-4-modern-rust-materials','/api/save-exit');
 await new Promise(r=>setImmediate(r));await legacy.run();assert.ok(legacy.calls.includes('/api/save-exit'));assert.ok(!legacy.calls.includes('prepare'));
 const failure=fixture('citybound-save-schema-8-direct-construction','/api/save-exit');
 await new Promise(r=>setImmediate(r));const failed=failure.run();failure.fail();await failed;
 assert.ok(!failure.calls.includes('/api/save-exit'));assert.match(failure.nodes.get('status').textContent,/Retry saving/);assert.equal(failure.nodes.get('main-menu').hidden,false);
});

test('parent repeats the same request when the new child listener is not mounted yet',async()=>{
 const win=fakeWindow(manager),sent=[],child={postMessage:msg=>sent.push(msg)};
 const frame={contentWindow:child,getAttribute:()=>url+'#citybound-manager='+encodeURIComponent(manager)};
 const pending=prepareFrame(win,frame,url,1000,10);
 await new Promise(r=>setTimeout(r,40));assert.ok(sent.length>=2);
 const req=sent[0];assert.ok(sent.every(m=>m.type==='prepare'&&m.requestId===req.requestId));
 win.emit({origin:game,source:child,data:{...req,type:'prepared'}});const lease=await pending;
 const count=sent.length;await new Promise(r=>setTimeout(r,40));assert.equal(sent.length,count);lease.release();assert.equal(sent.at(-1).type,'release');
});
test('child repeats completed acknowledgement without preparing twice, including after delayed attachment',async()=>{
 const win=fakeWindow(game),sent=[];win.parent={postMessage:msg=>sent.push(msg)};let count=0,released=0,done;
 const detach=attachChild(win,manager,()=>{count++;return new Promise(r=>done=r);},()=>released++);
 const msg={channel:CHANNEL,type:'prepare',requestId:'c'.repeat(32)},good={origin:manager,source:win.parent,data:msg};
 win.emit(good);await Promise.resolve();win.emit(good);assert.equal(count,1);assert.equal(sent.length,0);
 done();await new Promise(r=>setImmediate(r));assert.equal(sent.length,1);win.emit(good);assert.equal(sent.length,2);assert.equal(sent[1].type,'prepared');assert.equal(count,1);
 win.emit({...good,data:{...msg,type:'release'}});assert.equal(released,1);detach();
});