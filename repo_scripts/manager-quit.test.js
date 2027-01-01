/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// The desktop window waits for the manager it owns: that has to end after a confirmed quit.
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),os=require('node:os'),path=require('node:path'),{spawn}=require('node:child_process');
for(const how of ['quit from the menu','closed input pipe'])test('a manager owned by the window ends after: '+how,async()=>{
    const folder=fs.mkdtempSync(path.join(os.tmpdir(),'genesis-quit-')),origin='http://127.0.0.94:13393';
    const child=spawn(process.execPath,[path.join(__dirname,'city-manager','manager.js')],{windowsHide:true,stdio:['pipe','pipe','inherit'],env:{...process.env,GENESIS_OWNED_BY_WINDOW:'1',GENESIS_MANAGER_HOST:'127.0.0.94',GENESIS_MANAGER_PORT:'13393',GENESIS_GAME_PORT:'13392',GENESIS_MANAGED_SAVES:folder}});
    const ended=new Promise(resolve=>child.once('exit',resolve));
    try{
        await new Promise((resolve,reject)=>{child.stdout.once('data',resolve);child.once('exit',()=>reject(Error('Manager did not start')));});
        if(how==='closed input pipe')child.stdin.end();
        else{
            const page=await(await fetch(origin+'/')).text(),token=page.match(/[a-f0-9]{64}/)[0];
            const reply=await fetch(origin+'/api/quit',{method:'POST',headers:{origin,'content-type':'application/json','x-genesis-token':token},body:'{}'});
            assert.equal((await reply.json()).closed,true);
        }
        let timer;const late=new Promise(resolve=>{timer=setTimeout(resolve,8000,'still running');});
        assert.equal(await Promise.race([ended,late]),0);clearTimeout(timer);
    }finally{child.kill();await ended;fs.rmSync(folder,{recursive:true,force:true});}
});
