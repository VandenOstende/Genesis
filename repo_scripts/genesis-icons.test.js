/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict'),test=require('node:test');
const ui=path.resolve(__dirname,'../cb_browser_ui');
const names=['cash','categorize','city_hall','company','cottage','factory','farm','forest','menu','pencil','redo','road','shop','undo','visible'];
test('all fifteen former Icons8 controls have independent local SVG replacements',()=>{
  const css=fs.readFileSync(path.join(ui,'main.less'),'utf8');
  assert(!css.includes('assets/icons/icons8-'));
  const references=[...css.matchAll(/assets\/genesis-icons\/([a-z_]+)\.svg/g)].map(m=>m[1]).sort();
  assert.deepEqual(references,names.slice().sort());
  for(const name of names){
    const svg=fs.readFileSync(path.join(ui,'assets','genesis-icons',name+'.svg'),'utf8');
    assert(svg.startsWith('<svg ')&&svg.includes('viewBox="0 0 24 24"')&&svg.includes('stroke-width="1.9"'));
    assert(!/<script|<image|<use|href=|onload=|foreignObject/i.test(svg));
  }
  const legacy=path.join(ui,'assets','icons');
  assert(!fs.existsSync(legacy)||fs.readdirSync(legacy).every(n=>!n.startsWith('icons8-')));
});
test('Genesis icon attribution matches the new assets while preserving original authorship',()=>{
  const overlay=fs.readFileSync(path.join(ui,'src','menu.tsx'),'utf8');
  const menu=fs.readFileSync(path.join(__dirname,'city-manager','index.html'),'utf8');
  for(const html of [overlay,menu]){
    assert(html.includes('Genesis uses its own icon set.'));
    assert(html.includes('Anselm Eickhoff')&&html.includes('AGPL-3.0'));
    assert(!html.includes('Icons by icons8.com.'));
  }
});

