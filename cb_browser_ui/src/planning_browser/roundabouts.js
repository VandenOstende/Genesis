/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// The ring runs through the pointer, in whole metres within these limits.
function radiusAt(center,point,[least,most]){
    const distance=Math.round(Math.hypot(point[0]-center[0],point[1]-center[1]));
    return Math.min(most,Math.max(least,distance));
}
// Wide or crowded roads need a larger ring: the smallest size that fits here,
// or the smallest of all, so that its reason can be shown.
function leastRadius(fits,[min,max],step=4){
    for(let radius=min;radius<=max;radius+=step)if(fits(radius))return radius;
    return min;
}
function entries(master){
    return Object.entries(master||{}).map(([id,v])=>[id,v?.[0]?.intent]).filter(([,intent])=>intent&&intent!=='Bulldozed');
}
// Keep changes that still can be undone: a built roundabout that is still
// there, or a removed one that has not been rebuilt. IDs that the simulation
// does not know yet are still being built.
function settled(changes,master){
    return changes.filter(({id,before})=>{
        const intent=master?.[id]?.[0]?.intent;
        if(!intent)return false;
        return before?intent==='Bulldozed':!!intent.Roundabout;
    });
}
// A road drawn onto a roundabout has to point at its centre to join it.
function snapToRoundabout(master,point){
    for(const [,intent] of entries(master)){
        const r=intent.Roundabout;
        if(r&&point&&Math.hypot(point[0]-r.center[0],point[1]-r.center[1])<r.radius+Math.min(9,5+r.radius/4))return [r.center[0],r.center[1],0];
    }
    return null;
}
module.exports={radiusAt,leastRadius,snapToRoundabout,entries,settled};
