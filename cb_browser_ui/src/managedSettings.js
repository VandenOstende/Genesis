/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const schema=require('./settingsSchema');
const CHANNEL='citybound-settings-v1';
function managerOrigin(win) {
    try {
        if(win.parent===win) return null;
        const match=win.location.hash.match(/^#citybound-manager=(.+)$/);
        if(!match) return null;
        const manager=new URL(decodeURIComponent(match[1])), game=new URL(win.location.href);
        const referrer=new URL(win.document.referrer);
        if(manager.protocol!=='http:' || manager.hostname!==game.hostname || !/^127\.0\.0\.[1-9][0-9]{0,2}$/.test(manager.hostname) ||
           +manager.hostname.split('.').pop()>254 || manager.origin!==referrer.origin || manager.origin===game.origin ||
           manager.username||manager.password||manager.pathname!=='/'||manager.search||manager.hash) return null;
        return manager.origin;
    } catch (_) { return null; }
}
function persist(win,values,specs){
    try {
        for(const [aspect,group] of Object.entries(specs)) for(const name of Object.keys(group))
            win.localStorage.setItem('cbsettings:'+aspect+':'+name,JSON.stringify(values[aspect][name]));
    } catch (_) {}
}
function initManagedSettings(win,specs,local,timeout=1400){
    const origin=managerOrigin(win);
    const safeLocal=schema.settings(local,specs);
    if(!origin) return Promise.resolve({managed:false,values:safeLocal,subscribe:()=>{}});
    return new Promise(resolve=>{
        let initialized=false,done=false,notify=null;
        const listener=event=>{
            if(event.origin!==origin||event.source!==win.parent||event.data?.channel!==CHANNEL) return;
            if(event.data.type==='initialize'&&!done){
                done=true;initialized=true;clearTimeout(timer);
                const values=schema.settings(event.data.values,specs,safeLocal);
                persist(win,values,specs);
                resolve({managed:true,values,subscribe:fn=>{notify=fn;}});
            } else if(initialized&&event.data.type==='update'){
                const values=schema.settings(event.data.values,specs,safeLocal);
                persist(win,values,specs);
                if(notify)notify(values);
            }
        };
        win.addEventListener('message',listener);
        const timer=setTimeout(()=>{if(!done){done=true;win.removeEventListener('message',listener);resolve({managed:false,values:safeLocal,subscribe:()=>{}});}},timeout);
        win.parent.postMessage({channel:CHANNEL,type:'hello',values:safeLocal,version:win.cbversion||null,graphicsVersion:1},origin);
    });
}
module.exports={managerOrigin,initManagedSettings,CHANNEL};
