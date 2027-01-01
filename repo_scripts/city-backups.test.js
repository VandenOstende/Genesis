/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),os=require('node:os'),path=require('node:path');
const {createBackups,readCity}=require('./city-manager/backups');
const {createManager}=require('./city-manager/manager');
const id='city-'+'a'.repeat(24);
function fixture(t){
    const root=fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(),'genesis-backups-')));t.after(()=>fs.rmSync(root,{recursive:true,force:true}));
    const city=path.join(root,id);fs.mkdirSync(city);
    const big=Buffer.alloc(3*1048576+17);big.write('start');big.write('middle',1048576-3);big[big.length-1]=7;
    const files={'__cb_version.txt':Buffer.from('genesis-save-schema-14-streets-and-transit'),big,empty:Buffer.alloc(0),zero:Buffer.alloc(70000),small:Buffer.from([0,0,5])};
    for(const [name,data] of Object.entries(files))fs.writeFileSync(path.join(city,name),data);
    fs.writeFileSync(path.join(city,'__cb_lock'),'');
    return {root,city,files};
}
const same=(dir,files)=>{assert.deepEqual(fs.readdirSync(dir).filter(n=>n!=='__cb_lock').sort(),Object.keys(files).sort());for(const [n,d] of Object.entries(files))assert(fs.readFileSync(path.join(dir,n)).equals(d),n);};
const manager=root=>createManager({saveRoot:root,runtime:path.join(root,'none'),schema:'genesis-save-schema-14-streets-and-transit',host:'127.0.0.92',port:13292,gamePort:13290,autosaveSeconds:300});

test('a compact copy restores byte for byte and is small',async t=>{
    const {root,city,files}=fixture(t),store=path.join(root,'.backups');fs.mkdirSync(store);const b=createBackups(store);
    const copy=await b.write(id,'auto',readCity(city));assert(copy.bytes<5000);
    await b.extract(id,copy.file,path.join(root,'out'));same(path.join(root,'out'),files);
});
test('automatic copies rotate, copies of a crashed city do not',async t=>{
    const {root,city}=fixture(t),b=createBackups(root);
    for(let i=0;i<4;i++)for(const kind of ['auto','opened','crash'])await b.write(id,kind,readCity(city),1700000000000+i);
    const count=kind=>b.list(id).filter(x=>x.kind===kind).length;
    assert.deepEqual([count('auto'),count('opened'),count('crash')],[2,2,4]);
    assert.equal(b.list(id)[0].at,new Date(1700000000003).toISOString());
});
test('damaged copies and unsafe names are refused',async t=>{
    const {root,city}=fixture(t),b=createBackups(root),copy=await b.write(id,'auto',readCity(city)),file=path.join(root,id,copy.file);
    const bytes=fs.readFileSync(file);bytes[bytes.length>>1]^=255;fs.writeFileSync(file,bytes);
    await assert.rejects(b.extract(id,copy.file,path.join(root,'out')));assert(!fs.existsSync(path.join(root,'out')));
    await assert.rejects(b.extract(id,'../../x',path.join(root,'out')));
});
test('a restore that was cut off between its two renames is put back at the next start',t=>{
    const {root,city,files}=fixture(t);fs.renameSync(city,path.join(root,'.replaced-'+id));
    manager(root);same(city,files);
});
test('a crashed city lists its copies, never counting the crash copy',async t=>{
    const {root,city}=fixture(t);fs.writeFileSync(path.join(city,'__cb_unclean'),'');const m=manager(root);
    await m.backups.write(id,'crash',readCity(city));assert.deepEqual(m.state().saves[0].backups,[]);
    const copy=await m.backups.write(id,'auto',readCity(city));
    const save=m.state().saves[0];assert.equal(save.status,'unclean');assert.deepEqual(save.backups.map(b=>b.file),[copy.file]);
});
