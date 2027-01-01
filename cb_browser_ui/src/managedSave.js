/* SPDX-License-Identifier: AGPL-3.0-only */
(function(root,factory){
 const api=factory();
 if(typeof module==='object'&&module.exports)module.exports=api;
 else root.CityboundManagedSave=api;
})(typeof globalThis!=='undefined'?globalThis:this,function(){
 'use strict';
 const CHANNEL='citybound-prepare-save-v1';
 const requestIdOk=value=>typeof value==='string'&&/^[a-f0-9-]{32,64}$/.test(value);
 function needsPrepare(schema){
  const match=typeof schema==='string'&&schema.match(/^citybound-save-schema-(\d+)-/);
  return !!match&&Number(match[1])>=8;
 }
 function prepareFrame(win,frame,gameUrl,timeout=15000,retryMs=250){
  let origin;try{origin=new URL(gameUrl).origin;}catch(_){return Promise.reject(Error('Game origin unavailable. Retry saving.'));}
  const child=frame.contentWindow;
  if(!child||frame.getAttribute('src')!==gameUrl+'#citybound-manager='+encodeURIComponent(win.location.origin))
   return Promise.reject(Error('Game not ready for a safe save. Return to your city and retry.'));
  const requestId=Array.from(win.crypto.getRandomValues(new Uint8Array(16)),b=>b.toString(16).padStart(2,'0')).join('');
  const send=type=>child.postMessage({channel:CHANNEL,type,requestId},origin);
  const release=()=>send('release');
  return new Promise((resolve,reject)=>{
   function cleanup(){win.removeEventListener('message',onMessage);clearTimeout(timer);clearInterval(retry);}
   function onMessage(event){
    if(event.source!==child||event.origin!==origin||event.data?.channel!==CHANNEL||event.data?.requestId!==requestId)return;
    if(event.data.type==='prepared'){
     cleanup();resolve({release});
    }else if(event.data.type==='failed'){
     cleanup();release();reject(Error('Game could not prepare a safe save. Return to your city and retry.'));
    }
   }
   const timer=setTimeout(()=>{cleanup();release();reject(Error('Game is still preparing construction. Nothing was stopped. Return to your city and retry saving.'));},timeout);
   win.addEventListener('message',onMessage);
   const retry=setInterval(()=>send('prepare'),retryMs);
   send('prepare');
  });
 }
 function attachChild(win,origin,prepare,resume){
  if(!origin)return()=>{};
  let active=null,result=null;
  function onMessage(event){
   const msg=event.data;
   if(event.origin!==origin||event.source!==win.parent||msg?.channel!==CHANNEL||!requestIdOk(msg.requestId))return;
   if(msg.type==='release'&&active===msg.requestId){active=null;result=null;resume();return;}
   if(msg.type!=='prepare')return;
   if(active&&active!==msg.requestId)return;
   if(active===msg.requestId){if(result)win.parent.postMessage({channel:CHANNEL,type:result,requestId:active},origin);return;}
   active=msg.requestId;result=null;
   Promise.resolve().then(prepare).then(()=>{
    if(active===msg.requestId){result='prepared';win.parent.postMessage({channel:CHANNEL,type:result,requestId:active},origin);}
   },()=>{
    if(active===msg.requestId){result='failed';win.parent.postMessage({channel:CHANNEL,type:result,requestId:active},origin);}
   });
  }
  win.addEventListener('message',onMessage);
  return()=>{win.removeEventListener('message',onMessage);if(active)resume();};
 }
 return {CHANNEL,needsPrepare,prepareFrame,attachChild};
});
