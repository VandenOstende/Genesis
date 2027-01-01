/* SPDX-License-Identifier: AGPL-3.0-only */
const assert=require('node:assert/strict');
const {test}=require('node:test');
const {decodeMetadata,conversion}=require('./modern-wasm/generate.js');
const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';
function encode(value){
 let n=BigInt('0x'+Buffer.from(JSON.stringify(value)).toString('hex'));
 let result='';
 while(n>0n){result=alphabet[Number(n%62n)]+result;n/=62n;}
 return result;
}
test('stdweb base62 export metadata round-trips exactly',()=>{
 const data={name:'start_new_project',args:[{name:'project_id',ty:{Custom:{name:null,conversion_fn:'Module.STDWEB_PRIVATE.prepare_any_arg'}}}],result:null};
 assert.deepEqual(decodeMetadata(encode(data)),data);
 assert.throws(()=>decodeMetadata('[]'),/Invalid stdweb/);
});
test('primitive and known stdweb conversions; rejects arbitrary expressions',()=>{
 assert.equal(conversion('I32','arg0'),'arg0');
 assert.equal(conversion({Custom:{conversion_fn:'Module.STDWEB_PRIVATE.prepare_any_arg'}},'arg0'),'Module.STDWEB_PRIVATE.prepare_any_arg(arg0)');
 assert.throws(()=>conversion({Custom:{conversion_fn:'evil()'}},'arg0'),/Unsupported/);
});
