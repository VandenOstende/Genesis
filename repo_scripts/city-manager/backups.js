/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// Compact city backups. A city folder is mostly reserved, empty space: only 4 KiB blocks
// that hold data are kept, gzipped, in one verified file (hundreds of MB become a few MB).
// Automatic copies rotate. Copies of a crashed city ("crash") are never removed automatically.
const fs=require('node:fs'),path=require('node:path'),zlib=require('node:zlib');
const {promisify}=require('node:util');
const {createHash,randomBytes}=require('node:crypto');
const gzip=promisify(zlib.gzip),gunzip=promisify(zlib.gunzip);
const MAGIC='genesis-backup-1',BLOCK=4096,WINDOW=1<<20,ZERO=Buffer.alloc(WINDOW);
const LOCK='__cb_lock',DIRTY='__cb_unclean',VERSION='__cb_version.txt';
const KEEP={auto:2,opened:2},FREE_MARGIN=1<<30;
const NAME=/^(auto|opened|crash)-(\d{13})\.genesis-backup$/;
const isEmpty=b=>ZERO.compare(b,0,b.length,0,b.length)===0;

// Synchronous on purpose: a running simulation is held while this reads.
function readCity(dir){
    const files=[],parts=[],window=Buffer.allocUnsafe(WINDOW);
    for(const entry of fs.readdirSync(dir,{withFileTypes:true})){
        if(entry.name===LOCK||entry.name===DIRTY)continue;
        if(!entry.isFile())throw Error('Unexpected item in city folder: '+entry.name);
        const fd=fs.openSync(path.join(dir,entry.name),'r'),runs=[];let offset=0;
        try{
            for(let n;(n=fs.readSync(fd,window,0,WINDOW,offset))>0;offset+=n){
                if(isEmpty(window.subarray(0,n)))continue;
                for(let at=0;at<n;){
                    while(at<n&&isEmpty(window.subarray(at,Math.min(at+BLOCK,n))))at+=BLOCK;
                    const start=at;
                    while(at<n&&!isEmpty(window.subarray(at,Math.min(at+BLOCK,n))))at+=BLOCK;
                    const end=Math.min(at,n);
                    if(end>start){runs.push([offset+start,end-start]);parts.push(Buffer.from(window.subarray(start,end)));}
                }
            }
        }finally{fs.closeSync(fd);}
        files.push({name:entry.name,size:offset,runs});
    }
    return {files,parts};
}
function digest(files,parts){const h=createHash('sha256').update(JSON.stringify(files));for(const p of parts)h.update(p);return h.digest('hex');}
async function decode(file){
    const raw=await gunzip(fs.readFileSync(file));
    const split=raw.indexOf(10),header=JSON.parse(raw.subarray(0,split).toString('utf8'));
    if(header.magic!==MAGIC||!Array.isArray(header.files))throw Error('Not a Genesis backup.');
    const data=raw.subarray(split+1);let used=0;
    for(const f of header.files){
        if(typeof f.name!=='string'||!f.name||path.basename(f.name)!==f.name||/[\\/:]|^\.\.?$/.test(f.name))throw Error('Invalid file name in backup.');
        for(const [offset,length] of f.runs){if(!(offset>=0&&length>0&&offset+length<=f.size))throw Error('Invalid block in backup.');used+=length;}
    }
    if(used!==data.length||digest(header.files,[data])!==header.sha256)throw Error('Backup is damaged.');
    return {header,data};
}
function createBackups(folderRoot){
    const folder=id=>path.join(folderRoot,id);
    function list(id){
        let names;try{names=fs.readdirSync(folder(id));}catch(_){return [];}
        return names.map(n=>n.match(NAME)).filter(Boolean).map(m=>({file:m[0],kind:m[1],at:new Date(Number(m[2])).toISOString()})).sort((a,b)=>b.at.localeCompare(a.at));
    }
    function requireSpace(bytes){
        const s=fs.statfsSync(folderRoot);
        if(s.bavail*s.bsize<bytes+FREE_MARGIN)throw Error('Not enough free disk space for a city backup.');
    }
    async function write(id,kind,content,at=Date.now()){
        const dir=folder(id);fs.mkdirSync(dir,{recursive:true});
        const sha256=digest(content.files,content.parts),version=content.files.find(f=>f.name===VERSION);
        if(!version)throw Error('City has no version marker yet.');
        const header=Buffer.from(JSON.stringify({magic:MAGIC,sha256,files:content.files})+'\n');
        const packed=await gzip(Buffer.concat([header,...content.parts]),{level:1});
        requireSpace(packed.length);
        while(fs.existsSync(path.join(dir,`${kind}-${at}.genesis-backup`)))at++;
        const file=`${kind}-${at}.genesis-backup`,tmp=path.join(dir,'.'+randomBytes(6).toString('hex')+'.tmp');
        try{
            const fd=fs.openSync(tmp,'wx');try{fs.writeFileSync(fd,packed);fs.fsyncSync(fd);}finally{fs.closeSync(fd);}
            await decode(tmp); // never rotate a good copy away for an unreadable one
            fs.renameSync(tmp,path.join(dir,file));
        }catch(e){fs.rmSync(tmp,{force:true});throw e;}
        if(KEEP[kind])for(const old of list(id).filter(b=>b.kind===kind).slice(KEEP[kind]))fs.rmSync(path.join(dir,old.file),{force:true});
        return {file,kind,at:new Date(at).toISOString(),bytes:packed.length};
    }
    async function extract(id,file,target){
        if(!NAME.test(file))throw Error('Invalid backup.');
        const {header,data}=await decode(path.join(folder(id),file));
        requireSpace(header.files.reduce((n,f)=>n+f.size,0));
        fs.mkdirSync(target);let used=0;
        for(const f of header.files){
            const fd=fs.openSync(path.join(target,f.name),'wx');
            try{fs.ftruncateSync(fd,f.size);for(const [offset,length] of f.runs){fs.writeSync(fd,data,used,length,offset);used+=length;}fs.fsyncSync(fd);}finally{fs.closeSync(fd);}
        }
    }
    return {list,write,extract};
}
module.exports={createBackups,readCity,LOCK,DIRTY,VERSION};
