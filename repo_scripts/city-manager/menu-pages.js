/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
(()=>{
 const $=id=>document.getElementById(id), schema=window.GenesisSettingsSchema;
 const CHANNEL='genesis-settings-v1', PREF_KEY='genesis-manager-preferences-v1';
 const specs=schema.getSpecs(navigator.platform); let current=null,connected=false,applied=null,graphicsCapable=false,hasSaved=false,prefs;
 const frame=()=>$('game-frame');
 // Settings saved under a previous product name are moved once to the current key.
 try{const old=Object.keys(localStorage).find(k=>k!==PREF_KEY&&k.endsWith('-manager-preferences-v1'));if(old){if(localStorage.getItem(PREF_KEY)===null)localStorage.setItem(PREF_KEY,localStorage.getItem(old));localStorage.removeItem(old);}}catch(_){}
 try{const item=localStorage.getItem(PREF_KEY);hasSaved=item!==null;prefs=schema.settings(JSON.parse(item||'null'),specs);}catch(_){prefs=schema.settings(null,specs);}
 function write(){hasSaved=true;try{localStorage.setItem(PREF_KEY,JSON.stringify(prefs));}catch(_){$('settings-status').textContent='Storage not available; preferences apply for this session only.';}}
 function gameOrigin(){try{return current?.active?.ready?new URL(current.active.gameUrl).origin:null;}catch(_){return null;}}
 function send(type){const origin=gameOrigin();if(connected&&origin)frame().contentWindow.postMessage({channel:CHANNEL,type,values:prefs},origin);}
 function status(){
   const restart=connected&&applied&&schema.keysDiffer(prefs,applied,specs);
   $('reconnect-settings').hidden=!restart;
   $('settings-status').textContent=restart?'Preferences saved. Reconnect to apply keyboard changes.':connected&&!graphicsCapable?'Saved. This older city supports render scale only; new graphics settings apply in Latest.':connected?'Saved locally • Game synchronized.':'Preferences stored locally • Applied when opening a city.';
 }
 function setPreference(aspect,name,value){prefs[aspect][name]=schema.normalize(value,specs[aspect][name],prefs[aspect][name]);write();send('update');refreshPreset();status();}
 function refreshPreset(){const el=$('graphics-preset');if(el)el.value=schema.graphicsPreset(prefs.rendering);}
 function refreshFields(){
   refreshPreset();
   for(const [aspect,group] of Object.entries(specs))for(const [name,spec]of Object.entries(group)){
     const id='setting-'+aspect+'-'+name,el=$(id),value=prefs[aspect][name];if(el)el.value=spec.default?.key!==undefined?value.key:String(value);
     if(el)el.removeAttribute('aria-invalid');const slider=$(id+'-range');if(slider)slider.value=String(value);
   }
 }
 const categoryCopy={graphics:'Graphics changes apply live and do not change the simulation.',controls:'Camera changes apply live; key bindings on reconnect. Use + between keys, or the word plus for the + key. Blank disables a binding.',gameplay:'Adjust how the construction tools interpret clicks and gestures. Changes apply live.'};
 const groupCategories={rendering:'graphics',camera:'controls',debug:'controls',planning:'gameplay'};
 function showSettingsCategory(category){
   if(!Object.prototype.hasOwnProperty.call(categoryCopy,category))return;
   const holder=$('settings-fields');
   for(const tab of document.querySelectorAll('[data-settings-category]')){const selected=tab.dataset.settingsCategory===category;tab.classList.toggle('selected',selected);tab.setAttribute('aria-pressed',String(selected));}
   for(const group of holder.querySelectorAll('.settings-group'))group.hidden=group.dataset.category!==category;
   holder.dataset.category=category;
   holder.setAttribute('aria-label',category[0].toUpperCase()+category.slice(1)+' settings');
   $('settings-description').textContent=categoryCopy[category];
 }
 let resetWindowMode=()=>{};
 // Only the native manager host may announce or change the real window mode.
 // Do not store it in the browser preferences or send it to the simulation.
 function createWindowModeRow(card){
   const row=document.createElement('div');row.className='settings-row window-mode-row';row.dataset.nativeAvailable='false';row.hidden=true;
   const label=document.createElement('label');label.htmlFor='window-mode';label.textContent='Window mode';
   const select=document.createElement('select');select.id='window-mode';select.title='Applies immediately and on the next launch. Press F11 to toggle fullscreen.';
   for(const [value,name] of [['windowed','Windowed'],['fullscreen','Fullscreen']]){const opt=document.createElement('option');opt.value=value;opt.textContent=name;select.append(opt);}
   row.append(label,select);card.append(row);
   const bridge=window.chrome?.webview;
   if(!bridge||typeof bridge.addEventListener!=='function'||typeof bridge.postMessage!=='function')return;
   let confirmed=null;
   function request(fullscreen){if(confirmed===null||typeof fullscreen!=='boolean')return;select.value=confirmed?'fullscreen':'windowed';try{bridge.postMessage({channel:'genesis-window-v1',type:'set',fullscreen});}catch(_){/* Keep last host-confirmed preference. */}}
   select.addEventListener('change',()=>request(select.value==='fullscreen'));
   try{
     bridge.addEventListener('message',event=>{const state=event.data;if(state?.channel!=='genesis-window-v1'||state.type!=='state'||typeof state.fullscreen!=='boolean')return;confirmed=state.fullscreen;select.value=confirmed?'fullscreen':'windowed';row.dataset.nativeAvailable='true';});
     bridge.postMessage({channel:'genesis-window-v1',type:'get'});
   }catch(_){/* Browser or an unsupported host: the row remains unavailable. */}
   resetWindowMode=()=>request(true);
 }
 function settingsFields(){
   const holder=$('settings-fields');
   for(const [aspect,group]of Object.entries(specs)){
     const card=document.createElement('section');card.className='settings-group';card.dataset.category=groupCategories[aspect];const h=document.createElement('h3');h.textContent=aspect==='rendering'?'Graphics & performance':aspect==='debug'?'Debugging':aspect==='planning'?'Construction tools':'Camera';card.append(h);
     if(aspect==='rendering'){
       const row=document.createElement('div');row.className='settings-row graphics-preset-row';
       const label=document.createElement('label');label.htmlFor='graphics-preset';label.textContent='Quality preset';
       const select=document.createElement('select');select.id='graphics-preset';
       for(const [value,name] of Object.entries({performance:'Performance',balanced:'Balanced',high:'High',ultra:'Ultra',custom:'Custom'})){
         const opt=document.createElement('option');opt.value=value;opt.textContent=name;opt.disabled=value==='custom';select.append(opt);
       }
       select.addEventListener('change',()=>{if(select.value==='custom')return;prefs=schema.applyGraphicsPreset(prefs,select.value,specs);write();refreshFields();send('update');status();});
       row.append(label,select);card.append(row);
       createWindowModeRow(card);
     }
     for(const [name,spec]of Object.entries(group)){
       const row=document.createElement('div');row.className='settings-row';const label=document.createElement('label'),id='setting-'+aspect+'-'+name;label.htmlFor=id;label.textContent=spec.description;row.append(label);
       let input;
       if(typeof spec.default==='number'){
         const controls=document.createElement('div');controls.className='number-control';const slider=document.createElement('input');slider.type='range';slider.id=id+'-range';slider.setAttribute('aria-label',spec.description+' slider');input=document.createElement('input');input.type='number';input.id=id;
         for(const el of [slider,input]){el.min=spec.min;el.max=spec.max;el.step=spec.step;el.value=prefs[aspect][name];}
         slider.addEventListener('input',()=>{input.value=slider.value;setPreference(aspect,name,+slider.value);});
         input.addEventListener('change',()=>{const v=input.valueAsNumber;if(Number.isFinite(v)&&v>=spec.min&&v<=spec.max)setPreference(aspect,name,v);input.value=prefs[aspect][name];slider.value=input.value;});
         controls.append(slider,input);row.append(controls);card.append(row);continue;
       }
       if(spec.choices){
         input=document.createElement('select');
         for(const [v,label] of Object.entries(spec.choices)){const opt=document.createElement('option');opt.value=v;opt.textContent=label;input.append(opt);}
         input.addEventListener('change',()=>setPreference(aspect,name,input.value));
       }else if(typeof spec.default==='boolean'){
         input=document.createElement('select');for(const v of [false,true]){const opt=document.createElement('option');opt.value=String(v);opt.textContent=v?(spec.trueDescription||'On'):(spec.falseDescription||'Off');input.append(opt);}
         input.addEventListener('change',()=>setPreference(aspect,name,input.value==='true'));
       }else{
         input=document.createElement('input');input.type='text';input.autocomplete='off';input.spellcheck=false;input.maxLength=100;
         input.addEventListener('change',()=>{const key=input.value.trim().toLowerCase();if(schema.validKey(key)){input.removeAttribute('aria-invalid');input.value=key;setPreference(aspect,name,{key});}else{input.setAttribute('aria-invalid','true');$('settings-status').textContent='Invalid key combination. The previous binding remains active.';input.value=prefs[aspect][name].key;}});
       }
       input.id=id;row.append(input);card.append(row);
     }
     holder.append(card);
   }
   document.querySelectorAll('[data-settings-category]').forEach(tab=>tab.addEventListener('click',()=>showSettingsCategory(tab.dataset.settingsCategory)));
   showSettingsCategory('graphics');refreshFields();status();
 }
 function show(section){if(!['saves','settings','tutorial','about','credits'].includes(section))return;for(const tab of document.querySelectorAll('[data-section]')){const selected=tab.dataset.section===section;tab.classList.toggle('selected',selected);tab.setAttribute('aria-pressed',String(selected));$('page-'+tab.dataset.section).hidden=!selected;}}
 document.querySelectorAll('[data-section]').forEach(tab=>tab.addEventListener('click',()=>show(tab.dataset.section)));
 $('open-settings').onclick=()=>{show('settings');};
 $('reset-settings').onclick=()=>{prefs=schema.settings(null,specs);write();refreshFields();send('update');status();resetWindowMode();};
 $('reconnect-settings').onclick=()=>{if(!connected||!gameOrigin())return;window.reconnectGenesisGame?.();};
 function resetConnection(){connected=false;applied=null;graphicsCapable=false;status();}
 window.addEventListener('message',event=>{
   const origin=gameOrigin();if(!origin||event.origin!==origin||event.source!==frame().contentWindow||event.data?.channel!==CHANNEL||event.data.type!=='hello')return;
   if(!hasSaved){prefs=schema.settings(event.data.values,specs);write();refreshFields();}
   connected=true;graphicsCapable=event.data.graphicsVersion===1;applied=schema.settings(prefs,specs);send('initialize');status();
   if(typeof event.data.version==='string'&&event.data.version.length<100)$('technical-version').textContent='Native build: '+event.data.version;
 });
 function render(next){
   const oldOrigin=gameOrigin();current=next;const nextOrigin=gameOrigin();if(oldOrigin&&!nextOrigin)resetConnection();
   const repo=typeof next.repository==='string'&&/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(next.repository)?next.repository:'VandenOstende/Genesis';
   $('github-repository').textContent=repo;$('github-repository').href='https://github.com/'+repo;
   const release=next.active?next.active.releaseVersion:next.releaseVersion;
   const version=typeof release==='string'&&/^0\.(0|[1-9]\d*)\.(0|[1-9]\d*)-alpha\.[1-9]\d*$/.test(release)?'v'+release:null;
   $('local-version').textContent=version||'Legacy development runtime';
   $('header-version').textContent=version?' · '+version:'';
   $('technical-version').textContent=next.buildVersion?'Native build: '+next.buildVersion:'Native build: checking.';
 }
 $('github-check').onclick=async()=>{
   const button=$('github-check'),result=$('github-result');button.disabled=true;button.textContent='Checking GitHub…';
   try{
     const reply=await fetch('/api/github-status',{method:'POST',headers:{'X-Genesis-Token':document.querySelector('meta[name=genesis-token]').content}});
     const info=await reply.json();if(!reply.ok)throw Error(info.error||'GitHub unavailable.');
     result.replaceChildren();const para=text=>{const p=document.createElement('p');p.textContent=text;result.append(p);};
     para('Latest published release: '+(info.release?.tag||'No published release returned'));
     if(info.milestone){para('Upcoming milestone: '+info.milestone.title);para('TODO: '+(info.milestone.todo??'Unknown')+' • DONE: '+(info.milestone.done??'Unknown'));}else para('No open milestone returned.');
   }catch(error){const p=document.createElement('p');p.textContent=error.message;result.append(p);}
   finally{button.disabled=false;button.textContent='Check GitHub status';}
 };
 settingsFields();
 show('credits');
 window.GenesisMenuPages={show,render,resetConnection};
})();
