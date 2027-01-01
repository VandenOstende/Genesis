/* SPDX-License-Identifier: AGPL-3.0-only */
// Adaptive menu paging. All real controls remain in the DOM and can be
// reached with Previous/Next at any viewport size, with no scrollbar.
'use strict';
(()=>{
 const main=document.getElementById('main-menu'), panes=[...main.querySelectorAll('.detail-scroll,.save-list')];
 let queued=false, busy=false;
 const states=new Map();
 function request(){if(!queued){queued=true;queueMicrotask(()=>{queued=false;fit();});}}
 function allItems(holder){return holder.classList.contains('settings-fields')?[...holder.querySelectorAll('.settings-row')]:[...holder.children];}
 function itemsFor(holder){if(!holder.classList.contains('settings-fields'))return allItems(holder);const category=holder.dataset.category;return allItems(holder).filter(row=>row.dataset.nativeAvailable!=='false'&&(!category||row.closest('.settings-group')?.dataset.category===category));}
 function setVisible(holder,items,visible){
   const keep=new Set(visible);
   for(const node of allItems(holder))node.hidden=!keep.has(node);
   if(holder.classList.contains('settings-fields')){
     for(const g of holder.querySelectorAll('.settings-group'))g.hidden=![...g.querySelectorAll('.settings-row')].some(row=>!row.hidden);
   }
 }
 function update(holder,state,reflow=false){
   if(holder.classList.contains('settings-fields')&&state.category!==holder.dataset.category){state.page=0;state.category=holder.dataset.category;}
   const items=itemsFor(holder);
   if(!items.length){setVisible(holder,items,[]);state.nav.hidden=true;return;}
   // Calculate capacity with the pager reserved. Keeping it reserved while
   // measuring avoids an oscillation between one and two pages after resize.
   state.nav.hidden=false;
   for(const child of allItems(holder))child.style.zoom='';for(const group of holder.querySelectorAll('.settings-group'))group.style.zoom='';
   setVisible(holder,items,[]);
   if(holder.clientHeight<1)return;
   let pages=[], batch=[];
   for(const item of items){
     setVisible(holder,items,[...batch,item]);
     if(batch.length&&holder.scrollHeight>holder.clientHeight+1){
       pages.push(batch);batch=[item];
     }else batch.push(item);
   }
   if(batch.length)pages.push(batch);
   state.page=Math.max(0,Math.min(state.page,pages.length-1));
   state.pages=pages;
   setVisible(holder,items,pages[state.page]||[]);
   state.nav.hidden=pages.length<=1;
   state.prev.disabled=state.page===0;
   state.next.disabled=state.page>=pages.length-1;
   const start=pages.slice(0,state.page).reduce((n,p)=>n+p.length,0)+1;
   state.label.textContent=pages.length>1?`${state.page+1} / ${pages.length} · ${start}–${start+pages[state.page].length-1} of ${items.length}`:'';
   // An individual card may be taller than a particularly tiny window.
   // Fit the whole card, not a cropped or scrolling portion of it.
   if(holder.scrollHeight>holder.clientHeight+1&&pages[state.page]?.length===1){
     let item=pages[state.page][0];if(holder.classList.contains('settings-fields'))item=item.closest('.settings-group')||item;let factor=Math.max(.35,Math.min(1,(holder.clientHeight-2)/holder.scrollHeight));
     item.style.zoom=String(factor);
   }
 }
 function fit(){
   if(busy||main.hidden)return;busy=true;
   try{
     const scale=Math.min(1,innerWidth/420,innerHeight/520);
     main.style.zoom=String(scale);
     main.style.width=(innerWidth/scale)+'px';main.style.height=(innerHeight/scale)+'px';
     for(const [holder,state] of states){
       if(!holder.closest('section')?.hidden&&holder.getClientRects().length)update(holder,state);
     }
   }finally{busy=false;}
 }
 for(const holder of panes){
   const nav=document.createElement('nav');nav.className='fit-pager';nav.setAttribute('aria-label','Content pages');
   const prev=document.createElement('button'),next=document.createElement('button'),label=document.createElement('output');
   prev.type=next.type='button';prev.textContent='‹ Previous';next.textContent='Next ›';label.setAttribute('aria-live','polite');
   nav.append(prev,label,next);holder.insertAdjacentElement('afterend',nav);
   let state={nav,prev,next,label,page:0,pages:[]};states.set(holder,state);
   prev.onclick=()=>{state.page--;request();};next.onclick=()=>{state.page++;request();};
   nav.hidden=true;
   new MutationObserver(request).observe(holder,{childList:true,subtree:true,attributes:true,attributeFilter:['data-category','data-native-available']});
 }
 // Section switches, live save list updates, actual app-window resizes, font
 // loading, and opening/closing the simulation all trigger a fresh fit.
 for(const section of main.querySelectorAll('.panel>section'))new MutationObserver(request).observe(section,{attributes:true,attributeFilter:['hidden']});
 new MutationObserver(request).observe(main,{attributes:true,attributeFilter:['hidden']});
 new MutationObserver(request).observe(document.getElementById('active-actions'),{attributes:true,attributeFilter:['hidden']});
 window.addEventListener('resize',request);document.fonts?.ready.then(request);
 request();
})();
