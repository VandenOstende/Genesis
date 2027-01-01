// SPDX-License-Identifier: AGPL-3.0-only
'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {readSetting}=require('../cb_browser_ui/src/settingsStorage');
const storage=value=>({getItem:()=>value});
test('settings preserve valid values, including false and zero',()=>{
    assert.equal(readSetting(storage('false'),'x',{default:true}),false);
    assert.equal(readSetting(storage('0'),'x',{default:1,min:0,max:10}),0);
    assert.deepEqual(readSetting(storage('{"key":"ctrl+a"}'),'x',{default:{key:'space'}}),{key:'ctrl+a'});
});
test('invalid or inaccessible saved settings revert to upstream defaults',()=>{
    assert.equal(readSetting(storage('invalidJSON'),'x',{default:2}),2);
    assert.equal(readSetting(storage('100'),'x',{default:2,min:0,max:10}),2);
    assert.deepEqual(readSetting(storage('{"other":true}'),'x',{default:{key:'space'}}),{key:'space'});
    assert.equal(readSetting({getItem:()=>{throw Error('disabled')}},'x',{default:false}),false);
});
