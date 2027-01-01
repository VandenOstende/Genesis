/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const net = require('node:net');
const os = require('node:os');
const {spawn,execFile,execFileSync} = require('node:child_process');
const {randomBytes,timingSafeEqual} = require('node:crypto');
const project = path.resolve(__dirname,'../..');
const {createBackups,readCity,LOCK,DIRTY,VERSION}=require('./backups');
const {DEFAULT_REPOSITORY,repoName,loadGithubStatus}=require('../../cb_browser_ui/src/githubStatus');
const validId = id => typeof id === 'string' && /^city-[a-f0-9]{24}$/.test(id);
const validName = name => typeof name === 'string' && name.trim().length > 0 && name.trim().length <= 60 && !/[\x00-\x1f\x7f]/.test(name);
const delay = ms => new Promise(resolve=>setTimeout(resolve,ms));
function isFree(host,port) {return new Promise((resolve,reject)=>{
    const socket=net.createConnection({host,port});socket.setTimeout(800);
    socket.once('connect',()=>{socket.destroy();reject(new Error('Game port already in use; no existing server was changed.'));});
    socket.once('timeout',()=>{socket.destroy();reject(new Error('Cannot verify game port.'));});
    socket.once('error',e=>e.code==='ECONNREFUSED'?resolve():reject(e));
});}
// Savegames belong to the player, not the checkout. Documents may be redirected (for example to OneDrive).
function userDataRoot() {
    let documents='';
    if(process.platform==='win32')try{documents=execFileSync('powershell.exe',['-NoProfile','-NonInteractive','-Command',"[Console]::OutputEncoding=[Text.Encoding]::UTF8;[Environment]::GetFolderPath('MyDocuments')"],{encoding:'utf8',windowsHide:true,timeout:15000}).replace(/^\uFEFF/,'').trim();}catch(_){}
    return path.join(documents||path.join(os.homedir(),'Documents'),'Genesis');
}
function config(env=process.env) {
    const host=env.GENESIS_MANAGER_HOST||'127.0.0.18';
    if(!/^127\.0\.0\.[1-9][0-9]{0,2}$/.test(host)||Number(host.split('.').pop())>254) throw Error('Manager is local-only.');
    const port=Number(env.GENESIS_MANAGER_PORT||1261), gamePort=Number(env.GENESIS_GAME_PORT||1260);
    if(![port,gamePort].every(v=>Number.isInteger(v)&&v>1024&&v<65536)||port===gamePort||[port,gamePort].includes(9999)) throw Error('Invalid local ports');
    const schema=env.GENESIS_SAVE_SCHEMA||'genesis-save-schema-14-streets-and-transit';
    const compatibility=JSON.parse(env.GENESIS_COMPAT_RUNTIMES||'{}');
    if(!compatibility||Array.isArray(compatibility)||typeof compatibility!=='object')throw Error('Compatibility runtimes must be an explicit schema map.');
    const runtimes=Object.fromEntries(Object.entries(compatibility).map(([key,value])=>{if(!/^genesis-save-schema-[a-zA-Z0-9-]+$/.test(key)||typeof value!=='string')throw Error('Invalid compatibility runtime');return [key,path.resolve(value)];}));
    if(env.GENESIS_COMPAT_RUNTIME4) runtimes['genesis-save-schema-4-modern-rust-materials']=path.resolve(env.GENESIS_COMPAT_RUNTIME4);
    if(env.GENESIS_COMPAT_RUNTIME8) runtimes['genesis-save-schema-8-direct-construction']=path.resolve(env.GENESIS_COMPAT_RUNTIME8);
    if(env.GENESIS_COMPAT_RUNTIME10) runtimes['genesis-save-schema-10-parking-active-paths-queuefix']=path.resolve(env.GENESIS_COMPAT_RUNTIME10);
    if(env.GENESIS_COMPAT_RUNTIME12) runtimes['genesis-save-schema-12-mobility-grade-separated']=path.resolve(env.GENESIS_COMPAT_RUNTIME12);
    if(env.GENESIS_COMPAT_RUNTIME13) runtimes['genesis-save-schema-13-roundabouts']=path.resolve(env.GENESIS_COMPAT_RUNTIME13);
    if(env.GENESIS_COMPAT_RUNTIME11) runtimes['genesis-save-schema-11-mobility-guarded']=path.resolve(env.GENESIS_COMPAT_RUNTIME11);
    const autosaveSeconds=Number(env.GENESIS_AUTOSAVE_SECONDS||300);
    if(!Number.isFinite(autosaveSeconds)||autosaveSeconds<5)throw Error('Invalid autosave interval');
    return {autosaveSeconds,runtimes,repository:repoName(env.GENESIS_GITHUB_REPOSITORY||DEFAULT_REPOSITORY),host,port,gamePort,gameUrl:`http://${host}:${gamePort}/`,origin:`http://${host}:${port}`,schema,runtime:path.resolve(env.GENESIS_RUNTIME||path.join(project,'target','manager-runtime-v14-genesis-alpha-4')),saveRoot:path.resolve(env.GENESIS_MANAGED_SAVES||path.join(userDataRoot(),'Saves'))};
}
function releaseVersion(runtime){
    try{
       const release=JSON.parse(fs.readFileSync(path.join(runtime,'cb_browser_ui','dist','genesis-release.json'),'utf8'));
       return release.stage==='alpha'&&/^0\.(0|[1-9]\d*)\.(0|[1-9]\d*)-alpha\.[1-9]\d*$/.test(release.version)?release.version:null;
    }catch(_){return null;}
}
function createManager(cfg) {
    fs.mkdirSync(cfg.saveRoot,{recursive:true});
    const root=fs.realpathSync(cfg.saveRoot);
    const meta=path.join(root,'.metadata');fs.mkdirSync(meta,{recursive:true});
    if(fs.realpathSync(meta)!==meta) throw Error('Metadata directory must not be a link.');
    const backupRoot=path.join(root,'.backups');fs.mkdirSync(backupRoot,{recursive:true});
    if(fs.realpathSync(backupRoot)!==backupRoot) throw Error('Backup directory must not be a link.');
    const backups=createBackups(backupRoot);
    // Only reachable when the computer stopped between the two renames of a restore: put the city back.
    for(const e of fs.readdirSync(root)){const m=e.match(/^\.replaced-(city-[a-f0-9]{24})$/);if(m&&!fs.existsSync(path.join(root,m[1])))fs.renameSync(path.join(root,e),path.join(root,m[1]));}
    const token=randomBytes(32).toString('hex');
    let active=null,busy=false,lastError=null,buildVersion=null;const latestRelease=releaseVersion(cfg.runtime);
    const binary=path.join(cfg.runtime,process.platform==='win32'?'genesis.exe':'genesis');
    if(fs.existsSync(binary))execFile(binary,['--version'],{cwd:cfg.runtime,windowsHide:true,timeout:3000,maxBuffer:4096},(error,stdout)=>{if(!error){const m=stdout.trim().match(/^genesis\s+([^\r\n]+)$/i);if(m)buildVersion=m[1];}});
    function cityPath(id,existing=false){
        if(!validId(id)) throw Error('Invalid city ID.');
        const p=path.join(root,id);
        if(existing){if(!fs.lstatSync(p).isDirectory()||fs.realpathSync(p)!==p)throw Error('Invalid save directory.');}
        else if(fs.existsSync(p))throw Error('City ID already exists.');
        return p;
    }
    function getMeta(id){try{return JSON.parse(fs.readFileSync(path.join(meta,id+'.json'),'utf8'));}catch(_){return {};}}
    function putMeta(id,value){const f=path.join(meta,id+'.json'),tmp=f+'.'+randomBytes(6).toString('hex')+'.tmp';fs.writeFileSync(tmp,JSON.stringify(value),{flag:'wx'});fs.renameSync(tmp,f);}
    function runtimeFor(schema){
        const candidate=schema===cfg.schema?cfg.runtime:cfg.runtimes?.[schema];
        if(!candidate)return null;
        const exe=path.join(candidate,process.platform==='win32'?'genesis.exe':'genesis');
        return fs.existsSync(exe)&&fs.existsSync(path.join(candidate,'cb_browser_ui','dist','index.html'))?candidate:null;
    }
    function saves(){return fs.readdirSync(root,{withFileTypes:true}).filter(e=>e.isDirectory()&&!e.isSymbolicLink()&&validId(e.name)).flatMap(e=>{
        try{const p=cityPath(e.name,true),m=getMeta(e.name),schema=fs.existsSync(path.join(p,'__cb_version.txt'))?fs.readFileSync(path.join(p,'__cb_version.txt'),'utf8').trim():null;
            const dirty=fs.existsSync(path.join(p,DIRTY)), running=active?.id===e.name, copies=backups.list(e.name).filter(b=>b.kind!=='crash');
            return [{id:e.name,name:validName(m.name)?m.name:(e.name==="city-000000000000000000000001"?"My first city":e.name),savedAt:m.savedAt||null,createdAt:m.createdAt||(schema?fs.statSync(path.join(p,"__cb_version.txt")).birthtime.toISOString():null),schema,legacyRuntime:!!schema&&schema!==cfg.schema&&!!runtimeFor(schema),backups:copies.map(b=>({file:b.file,at:b.at})),status:running?'running':dirty?'unclean':runtimeFor(schema)?'ready':schema?'incompatible':'incomplete'}];
        }catch(_){return [];}
    }).sort((a,b)=>(b.savedAt||b.createdAt||'').localeCompare(a.savedAt||a.createdAt||''));}
    function state(){return {saves:saves(),active:active?{id:active.id,name:active.name,ready:active.ready,stopping:active.stopping,gameUrl:cfg.gameUrl,schema:active.schema,releaseVersion:active.releaseVersion}:null,busy,error:lastError,schema:cfg.schema,managerRevision:"menu-v3",runtimeLabel:path.basename(cfg.runtime),releaseVersion:latestRelease,buildVersion,repository:cfg.repository||DEFAULT_REPOSITORY};}
    // Ask the simulation to finish its turn and wait, read the city, and let it continue before compressing.
    async function autosave(s){
        if(active!==s||!s.ready||s.stopping||s.backup||s.schema!==cfg.schema)return;
        s.backup=(async()=>{
            const answer=async(text,ms)=>{for(const until=Date.now()+ms;Date.now()<until&&s.exit===null&&!s.stopping;await delay(10))if(s.signals.includes(text))return true;return false;};
            s.signals='';s.child.stdin.write('hold\n');let content;
            try{
                if(!await answer('Simulation held.',10000))throw Error('simulation did not answer');
                content=readCity(path.join(root,s.id));
            }finally{if(!s.stopping&&s.exit===null)s.child.stdin.write('resume\n');}
            // An expired hold means the simulation may have moved on while we were reading.
            if(!await answer('Hold released.',10000))throw Error('city changed while copying');
            await backups.write(s.id,'auto',content);
        })();
        try{await s.backup;}catch(e){if(!s.stopping&&s.exit===null)console.error('Autosave skipped: '+e.message);}finally{s.backup=null;}
    }
    async function renameSafely(from,to){for(let i=0;;i++)try{fs.renameSync(from,to);return;}catch(e){if(i>=20||!['EPERM','EBUSY','EACCES'].includes(e.code))throw e;await delay(250);}}
    // A city that was not closed cleanly is first kept as a verified "crash" copy; only then is it replaced.
    async function restoreCity(id,file){
        const dir=cityPath(id,true),s=saves().find(v=>v.id===id);
        if(active||s?.status!=='unclean')throw Error('Only a closed city that was not saved properly can be restored.');
        try{fs.closeSync(fs.openSync(path.join(dir,LOCK),'r+'));}catch(e){if(e.code!=='ENOENT')throw Error('This city is still open in another Genesis.');}
        const choices=file?s.backups.filter(b=>b.file===file):s.backups;
        if(file&&!choices.length)throw Error('This backup no longer exists.');
        if(!choices.length){
            await backups.write(id,'crash',readCity(dir));
            fs.unlinkSync(path.join(dir,DIRTY));return;
        }
        const temporary=path.join(root,'.restoring-'+id),replaced=path.join(root,'.replaced-'+id);
        let problem;
        for(const choice of choices){
            fs.rmSync(temporary,{recursive:true,force:true});
            try{await backups.extract(id,choice.file,temporary);problem=null;break;}catch(e){problem=e;}
        }
        if(problem){fs.rmSync(temporary,{recursive:true,force:true});throw Error('The backup could not be read: '+problem.message);}
        let kept=false;
        try{await backups.write(id,'crash',readCity(dir));kept=true;}catch(e){if(!/version marker/.test(e.message)){fs.rmSync(temporary,{recursive:true,force:true});throw e;}}
        await renameSafely(dir,replaced);
        try{await renameSafely(temporary,dir);}catch(e){await renameSafely(replaced,dir);throw e;}
        if(kept)fs.rmSync(replaced,{recursive:true,force:true});else await renameSafely(replaced,path.join(backupRoot,id,'incomplete-'+Date.now()));
    }
    async function startCity(id,name,isNew){
        if(active)throw Error('Save and close the current city before opening another.');
        const dir=cityPath(id,!isNew);let schema=cfg.schema;
        if(!isNew){const s=saves().find(v=>v.id===id);if(!s||s.status!=='ready')throw Error('Save is not safe to open with this build.');name=s.name;schema=s.schema;}
        if(!validName(name))throw Error('Enter a city name (1–60 characters).');
        await isFree(cfg.host,cfg.gamePort);await isFree(cfg.host,9999);
        const runtime=runtimeFor(schema);if(!runtime)throw Error('Matching verified runtime is missing.');const exe=path.join(runtime,process.platform==='win32'?'genesis.exe':'genesis');
        if(!fs.existsSync(exe)||!fs.existsSync(path.join(runtime,'cb_browser_ui','dist','index.html')))throw Error('The tested game runtime is missing. Build it first.');
        if(!isNew)try{await backups.write(id,'opened',readCity(dir));}catch(e){console.error('Backup before opening skipped: '+e.message);}
        const previous=getMeta(id);putMeta(id,{...previous,name:name.trim(),createdAt:previous.createdAt||new Date().toISOString()});
        const child=spawn(exe,['--mode','local','--bind',`${cfg.host}:${cfg.gamePort}`,'--bind-sim',`${cfg.host}:9999`,'--managed-stdin',dir],{cwd:runtime,windowsHide:true,stdio:['pipe','pipe','pipe']});
        const s={id,name:name.trim(),schema,releaseVersion:releaseVersion(runtime),child,ready:false,stopping:false,output:'',signals:'',backup:null,done:null,exit:null};active=s;
        const append=d=>{const text=d.toString();s.output=(s.output+text).slice(-32000);s.signals=(s.signals+text).slice(-4000);};child.stdout.on('data',append);child.stderr.on('data',append);child.stdin.on('error',()=>{});
        s.done=new Promise(resolve=>{let settled=false;function finish(code,error){if(settled)return;settled=true;s.exit=code;clearInterval(s.timer);
                const clean=code===0&&s.output.includes('City closed cleanly.')&&!fs.existsSync(path.join(dir,'__cb_unclean'));
                if(clean){try{const m=getMeta(id);putMeta(id,{...m,savedAt:new Date().toISOString()});}catch(e){lastError="City saved, but metadata update failed: "+e.message;}}else lastError=error?.message||'The game stopped unexpectedly. Restore your city under Savegames.';
                if(active===s)active=null;resolve({clean,code});}
            child.once('error',e=>finish(-1,e));child.once('exit',code=>finish(code));});
        for(let i=0;i<120;i++){
            if(s.exit!==null)throw Error('Could not open city. Existing data was not overwritten. '+(s.output.split(/\r?\n/).filter(Boolean).slice(-1)[0]||''));
            if(s.output.includes('Simulation running.')&&fs.existsSync(path.join(dir,'__cb_version.txt'))){
                try{const reply=await fetch(cfg.gameUrl,{signal:AbortSignal.timeout(800)});if(reply.ok){const html=await reply.text();if(html.includes('genesis-modern.js')){const v=html.match(/(?:window\.)?cbversion\s*=\s*"([^"]+)"/);if(v)buildVersion=v[1];s.ready=true;s.timer=setInterval(()=>autosave(s),cfg.autosaveSeconds*1000);s.timer.unref();if(isNew)autosave(s);return state();}}}catch(_){}
            }
            await delay(250);
        }
        s.stopping=true;child.stdin.end('stop\n');throw Error('City startup timed out; clean shutdown requested.');
    }
    async function stopCity(){
        if(!active)return {clean:true};
        const s=active;if(!s.stopping){s.stopping=true;s.child.stdin.end('stop\n');}
        let timer;const timeout=new Promise(resolve=>{timer=setTimeout(resolve,25000,null);});
        // A pending timer would keep this process, and so the desktop window, open after a finished save.
        const result=await Promise.race([s.done,timeout]).finally(()=>clearTimeout(timer));
        if(!result)throw Error('Save is still closing. Do not force-close the process.');
        if(s.backup)await s.backup.catch(()=>{});
        if(!result.clean)throw Error('City did not close cleanly. You can restore it under Savegames.');
        return result;
    }
    function equalToken(value){if(typeof value!=='string'||value.length!==token.length)return false;return timingSafeEqual(Buffer.from(value),Buffer.from(token));}
    const assets={ '/nacre/comfortaa.woff2':[path.join(project,'cb_browser_ui','assets','nacre','comfortaa.woff2'),'font/woff2'], '/nacre/inter.woff2':[path.join(project,'cb_browser_ui','assets','nacre','inter.woff2'),'font/woff2'], '/nacre/kvo-monogram.svg':[path.join(project,'cb_browser_ui','assets','nacre','kvo-monogram-dark.svg'),'image/svg+xml'], '/managed-save.js':[path.join(project,'cb_browser_ui','src','managedSave.js'),'application/javascript; charset=utf-8'], '/settings-schema.js':[path.join(project,'cb_browser_ui','src','settingsSchema.js'),'application/javascript; charset=utf-8'], '/genesis-icon.png':[path.join(project,'cb_browser_ui','assets','branding','genesis-icon.png'),'image/png'], '/genesis-banner.png':[path.join(project,'cb_browser_ui','assets','branding','genesis-banner.png'),'image/png'], '/menu-pages.js':['menu-pages.js','application/javascript; charset=utf-8'], '/fit-menu.js':['fit-menu.js','application/javascript; charset=utf-8'], '/style.css':['style.css','text/css; charset=utf-8'], '/app.js':['app.js','application/javascript; charset=utf-8'], '/background.png':[path.join(project,'docs','screenshots','modern-rust-render.png'),'image/png']};
    const server=http.createServer(async(req,res)=>{
        const send=(code,type,data)=>{res.writeHead(code,{'Content-Type':type,'Cache-Control':'no-store','X-Content-Type-Options':'nosniff','X-Frame-Options':'DENY','Content-Security-Policy':`default-src 'self'; frame-src ${cfg.gameUrl}; connect-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; frame-ancestors 'none'`});res.end(data);};
        const json=(code,value)=>send(code,'application/json; charset=utf-8',JSON.stringify(value));
        if(req.headers.host!==`${cfg.host}:${cfg.port}`)return json(403,{error:'Local origin required.'});
        if(req.method==='GET'&&req.url==='/')return send(200,'text/html; charset=utf-8',fs.readFileSync(path.join(__dirname,'index.html'),'utf8').replace('__TOKEN__',token));
        if(req.method==='GET'&&Object.hasOwn(assets,req.url)){const [f,mime]=assets[req.url];try{return send(200,mime,fs.readFileSync(path.resolve(__dirname,f)));}catch(_){return json(404,{error:'Asset missing'});}}
        if(req.method==='GET'&&req.url==='/api/status')return json(200,state());
        if(req.method==='POST'&&req.url==='/api/github-status'){
            if(req.headers.origin!==cfg.origin||!equalToken(req.headers['x-genesis-token']))return json(403,{error:'Invalid local request.'});
            try{return json(200,await loadGithubStatus(fetch,cfg.repository||DEFAULT_REPOSITORY,AbortSignal.timeout(8000)));}
            catch(_){return json(503,{error:'GitHub unavailable. No release information has been assumed.'});}
        }
        if(req.method!=='POST'||!['/api/new','/api/load','/api/restore','/api/save-exit','/api/save-continue','/api/quit'].includes(req.url))return json(404,{error:'Not found'});
        if(req.headers.origin!==cfg.origin||!equalToken(req.headers['x-genesis-token'])||!String(req.headers['content-type']).startsWith('application/json'))return json(403,{error:'Invalid local request.'});
        if(busy)return json(409,{error:'City operation in progress.'});busy=true;lastError=null;
        try{let input='';for await(const chunk of req){input+=chunk;if(input.length>4096)throw Error('Request too large');}const data=JSON.parse(input||'{}');
            if(req.url==='/api/new'){if(!validName(data.name))throw Error('Enter a city name (1–60 characters).');await startCity('city-'+randomBytes(12).toString('hex'),data.name,true);}
            else if(req.url==='/api/load'){await startCity(data.id,null,false);}
            else if(req.url==='/api/restore'){await restoreCity(data.id,data.backup);await startCity(data.id,null,false);}
            else if(req.url==='/api/save-exit'){await stopCity();}
            else if(req.url==='/api/quit'){await stopCity();json(200,{...state(),busy:false,closed:true});setTimeout(()=>server.close(),200);return;}
            else{if(!active)throw Error('No open city.');const id=active.id;await stopCity();await startCity(id,null,false);}
            return json(200,{...state(),busy:false});
        }catch(e){lastError=e.message;return json(409,{...state(),busy:false,error:e.message});}finally{busy=false;}
    });
    return {server,state,stopCity,token,backups,session:()=>active};
}
if(require.main===module){const cfg=config(), manager=createManager(cfg);manager.server.listen(cfg.port,cfg.host,()=>console.log('Genesis main menu: '+cfg.origin+'/'));let stopping=false;async function shutdown(){if(stopping)return;stopping=true;try{await manager.stopCity();manager.server.close(()=>process.exit(0));manager.server.closeAllConnections();}catch(e){console.error(e.message);stopping=false;}}process.on('SIGINT',shutdown);process.on('SIGTERM',shutdown);
    // After a confirmed quit the input pipe below would keep this process, and so the window, open.
    manager.server.once('close',()=>process.exit(0));
    // Started by the desktop window: when that disappears, save the city and close instead of staying behind unseen.
    if(process.env.GENESIS_OWNED_BY_WINDOW==='1'){const leave=async()=>{for(;;){await shutdown();await delay(1000);}};process.stdin.once('end',leave).on('error',()=>{}).resume();}}
module.exports={config,userDataRoot,createManager,validId,validName};
