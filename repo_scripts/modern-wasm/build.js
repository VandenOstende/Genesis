/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const root = path.resolve(__dirname,'../..');
const ui = path.join(root,'cb_browser_ui');
const target = path.join(ui,'target');
const toolchain = process.env.CITYBOUND_RUST_TOOLCHAIN || (process.platform === 'win32' ? 'stable-x86_64-pc-windows-gnu' : 'stable');
function run(program,args,env,cwd){
    const result=spawnSync(program,args,{cwd,env,stdio:'inherit',windowsHide:true});
    if(result.error) throw result.error;
    if(result.status!==0) throw new Error(program+' failed with status '+result.status);
}
const env={...process.env,RUSTUP_TOOLCHAIN:toolchain,COMPILING_UNDER_CARGO_WEB:'1',CARGO_WEB_TARGET_DIR:target,CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS:'--cfg cargo_web -C link-arg=--export-table'};
fs.mkdirSync(target,{recursive:true});
run('cargo',['rustc','--locked','--target','wasm32-unknown-unknown','--release','--','-C','link-arg=--allow-undefined'],env,ui);
run(process.execPath,[path.join(__dirname,'generate.js')],env,root);
console.log('Modern stable Rust WASM and validated JavaScript bridge built.');
