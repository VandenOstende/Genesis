/* SPDX-License-Identifier: AGPL-3.0-only
 * Generates the browser bridge for stdweb's existing Rust JS snippets without
 * cargo-web's obsolete Cargo metadata parser or WASM rewriting passes.
 * Runtime source is read from the pinned stdweb-internal-runtime crate
 * (MIT/Apache-2.0), not downloaded from an arbitrary URL.
 */
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { execFileSync } = require('node:child_process');

const root = path.resolve(__dirname, '../..');
const ui = path.join(root, 'cb_browser_ui');
const target = path.join(ui, 'target');
const wasmPath = path.join(target, 'wasm32-unknown-unknown', 'release', 'cb_browser_ui.wasm');
const jsPath = wasmPath.replace(/\.wasm$/, '.js');
const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';

function decodeMetadata(text) {
    let n = 0n;
    for (const ch of text) {
        const d = alphabet.indexOf(ch);
        if (d < 0) throw new Error('Invalid stdweb export metadata');
        n = n * 62n + BigInt(d);
    }
    let hex = n.toString(16);
    if (hex.length % 2) hex = '0' + hex;
    return JSON.parse(Buffer.from(hex, 'hex').toString('utf8'));
}
function runtimeDirectory() {
    if (process.env.CITYBOUND_STDWEB_RUNTIME) return path.resolve(process.env.CITYBOUND_STDWEB_RUNTIME);
    const data = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--manifest-path', path.join(ui, 'Cargo.toml'), '--locked'], {encoding:'utf8',maxBuffer:16*1024*1024}));
    const pkg = data.packages.find(p => p.name === 'stdweb-internal-runtime' && p.version === '0.1.5');
    if (!pkg) throw new Error('Pinned stdweb runtime not found');
    return path.dirname(pkg.manifest_path);
}
function getSnippet(importName) {
    const hash = crypto.createHash('sha1').update(importName).digest('hex');
    const filename = path.join(target, '.cargo-web', 'snippets', hash.slice(0,2), hash + '.json');
    if (!fs.existsSync(filename)) return null;
    const value = JSON.parse(fs.readFileSync(filename, 'utf8'));
    if (value.name !== importName || !Number.isSafeInteger(value.arg_count) || value.arg_count < 0 || value.arg_count > 100 || typeof value.code !== 'string') throw new Error('Invalid snippet ' + importName);
    return value;
}
const math = {
    sin:'Math.sin',cos:'Math.cos',exp:'Math.exp',log:'Math.log',log2:'Math.log2',log10:'Math.log10',round:'Math.round',
    sinf:'Math.sin',cosf:'Math.cos',expf:'Math.exp',logf:'Math.log',log2f:'Math.log2',log10f:'Math.log10',roundf:'Math.round',
    Math_tan:'Math.tan',Math_sinh:'Math.sinh',Math_cosh:'Math.cosh',Math_tanh:'Math.tanh',Math_asin:'Math.asin',Math_acos:'Math.acos',Math_atan:'Math.atan',Math_cbrt:'Math.cbrt',Math_log1p:'Math.log1p',
    Math_atan2:'Math.atan2',Math_hypot:'Math.hypot',pow:'Math.pow',powf:'Math.pow',
    exp2:'x=>Math.pow(2,x)',exp2f:'x=>Math.pow(2,x)',fmod:'(x,y)=>x%y',fmodf:'(x,y)=>x%y',
    fma:'(x,y,z)=>x*y+z',fmaf:'(x,y,z)=>x*y+z'
};
function conversion(type, arg) {
    if (type === 'I32' || type === 'F64') return arg;
    const fn = type && type.Custom && type.Custom.conversion_fn;
    if (typeof fn !== 'string' || !/^Module\.STDWEB_PRIVATE\.[A-Za-z0-9_]+$/.test(fn)) throw Error('Unsupported stdweb conversion '+JSON.stringify(type));
    return fn+'('+arg+')';
}
function generate() {
    const compiled = new WebAssembly.Module(fs.readFileSync(wasmPath));
    const imports = WebAssembly.Module.imports(compiled);
    const exports = WebAssembly.Module.exports(compiled);
    const env = [];
    for (const entry of imports) {
        if (entry.module !== 'env' || entry.kind !== 'function') throw Error('Unrecognized WASM import '+JSON.stringify(entry));
        const snippet = getSnippet(entry.name);
        if (snippet) {
            const args = Array.from({length:snippet.arg_count}, (_,index)=>'$'+index).join(',');
            env.push(JSON.stringify(entry.name)+':function('+args+'){refreshMemory();\n'+snippet.code+'\n}');
        } else if (math[entry.name]) {
            env.push(JSON.stringify(entry.name)+':'+math[entry.name]);
        } else if (entry.name === '__web_on_grow') {
            env.push(JSON.stringify(entry.name)+':refreshMemory');
        } else if (entry.name === '__web_abort') {
            env.push(JSON.stringify(entry.name)+':function(){throw new Error("WASM aborted")}');
        } else throw Error('No implementation for WASM import '+entry.name);
    }
    const symbols = new Set(exports.map(e=>e.name));
    for (const name of ['memory','__indirect_function_table','__web_malloc','__web_free']) {
        if (!symbols.has(name)) throw Error('Missing required WASM export '+name);
    }
    const wrappers = [];
    for (const {name} of exports.filter(e=>e.kind==='function' && e.name.startsWith('__JS_EXPORT_'))) {
        const metadata = decodeMetadata(name.slice('__JS_EXPORT_'.length));
        if (!/^[A-Za-z_$][\w$]*$/.test(metadata.name)) throw Error('Invalid export name');
        const args = metadata.args.map((_,i)=>'arg'+i);
        const call = 'instance.exports['+JSON.stringify(name)+']('+metadata.args.map((arg,i)=>conversion(arg.ty,args[i])).join(',')+')';
        const body = metadata.result===null ? call+';' : 'return '+conversion(metadata.result,call)+';';
        wrappers.push('Module.exports['+JSON.stringify(metadata.name)+']=function('+args.join(',')+'){refreshMemory();'+body+'};');
    }
    if (!wrappers.some(s=>s.includes('"start"'))) throw Error('Citybound start function missing');
    const runtime = runtimeDirectory();
    const runtimeSource = ['runtime.js','runtime_wasm.js'].map(file=>fs.readFileSync(path.join(runtime,'src',file),'utf8')).join('\n');
    const text = `/* Generated bridge. stdweb-internal-runtime 0.1.5 runtime source under MIT/Apache-2.0, used unchanged. */
'use strict';
module.exports = (async function() {
    const Module = {exports:{}};
    let instance, buffer;
    let HEAP8,HEAP16,HEAP32,HEAPU8,HEAPU16,HEAPU32,HEAPF32,HEAPF64;
    function refreshMemory(){
        if(!instance) return;
        const memory=instance.exports.memory.buffer;
        if(memory===buffer) return;
        buffer=memory;
        HEAP8=new Int8Array(buffer); HEAP16=new Int16Array(buffer); HEAP32=new Int32Array(buffer);
        HEAPU8=new Uint8Array(buffer); HEAPU16=new Uint16Array(buffer); HEAPU32=new Uint32Array(buffer);
        HEAPF32=new Float32Array(buffer); HEAPF64=new Float64Array(buffer);
    }
    Object.defineProperties(Module,{
        HEAP8:{get(){refreshMemory();return HEAP8}}, HEAP16:{get(){refreshMemory();return HEAP16}}, HEAP32:{get(){refreshMemory();return HEAP32}},
        HEAPU8:{get(){refreshMemory();return HEAPU8}}, HEAPU16:{get(){refreshMemory();return HEAPU16}}, HEAPU32:{get(){refreshMemory();return HEAPU32}},
        HEAPF32:{get(){refreshMemory();return HEAPF32}}, HEAPF64:{get(){refreshMemory();return HEAPF64}}
    });
    ${runtimeSource}
    const imports={env:{${env.join(',\n')}}};
    const response=await fetch('cb_browser_ui.wasm',{credentials:'same-origin'});
    if(!response.ok) throw Error('Cannot load Citybound WASM: '+response.status);
    const result=await WebAssembly.instantiate(await response.arrayBuffer(),imports);
    instance=result.instance;
    Module.instance=instance;
    Module.web_malloc=function(size){const ptr=instance.exports.__web_malloc(size);refreshMemory();return ptr;};
    Module.web_free=function(ptr,size){instance.exports.__web_free(ptr,size);refreshMemory();};
    Module.web_table=instance.exports.__indirect_function_table;
    refreshMemory();
    ${wrappers.join('\n')}
    ${symbols.has('main')?'instance.exports.main();':''}
    console.log("Finished loading stable-Rust Citybound wasm");
    return Module.exports;
}());
`;
    fs.writeFileSync(jsPath,text);
    console.log('Modern stdweb bridge:',imports.length,'imports,',wrappers.length,'JS exports,',symbols.size,'WASM exports');
}
if(require.main===module) generate();
module.exports={decodeMetadata,conversion};
