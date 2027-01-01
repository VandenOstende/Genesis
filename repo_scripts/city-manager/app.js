/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const $=id=>document.getElementById(id),token=document.querySelector('meta[name=genesis-token]').content;
let data=null,working=false,gameVisible=false,rendered='';
const chosenBackups={};
const status=t=>{$('status').textContent=t||'';};
function resetGameInput(){const frame=$('game-frame');const url=data?.active?.gameUrl;if(!frame||!url)return;try{frame.contentWindow?.postMessage({channel:'genesis-input-v1',type:'reset'},new URL(url).origin);}catch(_){}}
// Native form deactivation is explicit; browser blur is deferred so focus
// moving from the launcher into its own game frame is not treated as leaving.
window.addEventListener('genesis-host-deactivated',resetGameInput);
window.addEventListener('blur',()=>setTimeout(()=>{if(!document.hasFocus())resetGameInput();},0));
window.addEventListener('pagehide',resetGameInput);
document.addEventListener('visibilitychange',resetGameInput);
// A newly started simulation must get a new browsing context, even when
// its loopback URL is identical. A WebView2 same-frame back/forward restore
// can otherwise keep the old WASM client and a dead native connection.
function freshGameFrame(src){const old=$('game-frame');const frame=old.cloneNode(false);frame.src=src;frame.style.pointerEvents='';window.GenesisMenuPages?.resetConnection();old.replaceWith(frame);return frame;}
function blankGameFrame(){if($('game-frame').getAttribute('src')!=='about:blank')freshGameFrame('about:blank');}
function setGame(show,url){if(!show)resetGameInput();gameVisible=show;$('main-menu').hidden=show;$('game').hidden=!show;if(show&&url){const managedUrl=url+'#genesis-manager='+encodeURIComponent(location.origin);if($('game-frame').getAttribute('src')!==managedUrl)freshGameFrame(managedUrl);}if(show)$('game-frame').focus();}
// Reinitialize the browser client only: the running native city is not stopped.
window.reconnectGenesisGame=()=>{
 const active=data?.active;if(working||!active?.ready||active.stopping)return;
 const url=active.gameUrl+'#genesis-manager='+encodeURIComponent(location.origin);
 gameVisible=true;$('main-menu').hidden=true;$('game').hidden=false;
 freshGameFrame(url).focus();
};
function render(next){data=next;window.GenesisMenuPages?.render(next);const active=data.active;const ready=data.saves.filter(s=>s.status==='ready');$('save-count').textContent=`${data.saves.length} SAVE${data.saves.length===1?'':'S'}`;$('quit-launcher').disabled=working;$('new-world').disabled=working||!!active;$('continue-world').disabled=working||(!active&&!ready.length);$('continue-label').textContent=active?active.name:ready[0]?.name||'No saved city yet';$('active-actions').hidden=!active;$('resume').disabled=working||!active?.ready||active?.stopping;$('save-exit').disabled=working||!active||active.stopping;$('save-continue').disabled=working||!active?.ready||active?.stopping;const list=$('save-list'),key=JSON.stringify([data.saves,active?.id,working]);if(key!==rendered){rendered=key;list.replaceChildren();if(!data.saves.length){const empty=document.createElement('div');empty.className='empty';const glyph=document.createElement('span');glyph.className='city-icon';glyph.textContent='▧';const title=document.createElement('strong');title.textContent='No savegames yet';const copy=document.createElement('span');copy.textContent='Create your first city to begin.';empty.append(glyph,title,copy);list.append(empty);}
for(const city of data.saves){const row=document.createElement('article');row.className='save-row';const icon=document.createElement('span');icon.className='city-icon';icon.textContent='▥';const meta=document.createElement('div');meta.className='city-meta';const name=document.createElement('b');name.textContent=city.name;const info=document.createElement('small');const date=city.savedAt?new Date(city.savedAt).toLocaleString():city.createdAt?new Date(city.createdAt).toLocaleDateString():'No saved date';info.textContent=city.status==='ready'?`Saved • ${date}`:city.status==='running'?'Currently playing'+(city.backups?.length?` • Last automatic copy ${new Date(city.backups[0].at).toLocaleTimeString()}`:''):city.status==='unclean'?(city.backups?.length?'Not closed properly. Restore it from an automatic copy:':'Not closed properly and no copy exists. Genesis can try to open it; a copy is kept first.'):city.status==='incompatible'?'Other version: use matching build':'Incomplete save: protected';if(city.legacyRuntime&&city.schema){const compat=document.createElement('small');compat.className='compat-tag';compat.textContent='Compatible previous build • '+city.schema;meta.append(name,info,compat);}else meta.append(name,info);
 const crashed=city.status==='unclean'&&!active;let choice=null;
 if(crashed&&city.backups?.length){choice=document.createElement('select');choice.className='backup-choice';choice.setAttribute('aria-label','Copy of '+city.name);for(const b of city.backups){const o=document.createElement('option');o.value=b.file;o.textContent=new Date(b.at).toLocaleString();choice.append(o);}if(city.backups.some(b=>b.file===chosenBackups[city.id]))choice.value=chosenBackups[city.id];choice.onchange=()=>{chosenBackups[city.id]=choice.value;};meta.append(choice);}
 const load=document.createElement('button');load.textContent=city.status==='running'?'Return':crashed?(choice?'Restore':'Try to open'):'Load';load.disabled=working||(city.status!=='ready'&&city.status!=='running'&&!crashed)||(active&&active.id!==city.id);load.addEventListener('click',()=>city.status==='running'?setGame(true,active?.gameUrl):crashed?action('/api/restore',{id:city.id,backup:choice?.value},true):action('/api/load',{id:city.id},true));row.append(icon,meta,load);list.append(row);}}if(data.error)status(data.error);if(!active&&gameVisible){blankGameFrame();setGame(false);if(data.saves.some(s=>s.status==='unclean'))window.GenesisMenuPages?.show('saves');}}
async function refresh(){if(working)return;try{const r=await fetch('/api/status');render(await r.json());}catch(e){status('Cannot reach local city manager.');}}
async function action(route,payload,open){
 if(working)return;working=true;if(data)render(data);
 status(route.includes('save')?'Saving city safely.':route==='/api/restore'?'Restoring your city. This can take a moment.':'Opening city.');
 let prepared=null,preparing=false;
 try{
  const active=data?.active,saving=['/api/save-exit','/api/save-continue','/api/quit'].includes(route);
  if(saving&&active&&window.GenesisManagedSave.needsPrepare(active.schema)){
   preparing=true;
   // The game networks through requestAnimationFrame; a display:none iframe
   // cannot reliably process the native discard/implementation acknowledgement.
   setGame(true,active.gameUrl);
   const frame=$('game-frame'),button=$('show-menu');
   frame.style.pointerEvents='none';button.disabled=true;button.textContent='Preparing safe save...';button.focus();
   prepared=await window.GenesisManagedSave.prepareFrame(window,frame,active.gameUrl);
   if(data?.active?.id!==active.id)throw Error('Active city changed; retry saving.');
  }
  const r=await fetch(route,{method:'POST',headers:{'Content-Type':'application/json','X-Genesis-Token':token},body:JSON.stringify(payload||{})});
  const next=await r.json();working=false;render(next);
  if(next.closed){
   blankGameFrame();setGame(false);
   document.querySelectorAll('button').forEach(b=>b.disabled=true);
   status('City saved and launcher closed. Use Genesis - Latest to restart.');window.clearInterval(refreshTimer);return;
  }
  if(!r.ok)throw Error(next.error||'Operation failed');
  status(route.includes('save')?'City saved.':'');
  if(open&&next.active){if(route==='/api/save-continue')window.reconnectGenesisGame();else setGame(true,next.active.gameUrl);}
  else if(!next.active){blankGameFrame();setGame(false);window.GenesisMenuPages?.show('saves');}
 }catch(e){
  if(prepared)prepared.release();
  working=false;if(preparing)setGame(false);status(e.message);await refresh();
 }finally{
  if(preparing){$('game-frame').style.pointerEvents='';$('show-menu').disabled=false;$('show-menu').textContent='Main menu';}
 }
}
$('new-world').onclick=()=>{$('city-name').value='';$('new-dialog').showModal();$('city-name').focus();};$('cancel-new').onclick=()=>$('new-dialog').close();$('new-form').onsubmit=e=>{e.preventDefault();const name=$('city-name').value.trim();if(!name)return;$('new-dialog').close();action('/api/new',{name},true);};$('continue-world').onclick=()=>{if(data.active)return setGame(true,data.active.gameUrl);const recent=data.saves.find(s=>s.status==='ready');if(recent)action('/api/load',{id:recent.id},true);};$('saved-worlds').onclick=()=>{window.GenesisMenuPages?.show('saves');};$('resume').onclick=()=>setGame(true,data.active?.gameUrl);$('save-exit').onclick=()=>action('/api/save-exit',{},false);$('save-continue').onclick=()=>action('/api/save-continue',{},true);$('show-menu').onclick=()=>{setGame(false);refresh();};$("quit-launcher").onclick=()=>action("/api/quit",{},false);refresh();const refreshTimer=setInterval(refresh,2000);
