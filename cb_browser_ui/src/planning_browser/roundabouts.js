/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// Radius of the driving line in metres; the simulation accepts 16 to 40.
const SIZES=[{id:'small',label:'Small',radius:18},{id:'medium',label:'Medium',radius:24},{id:'large',label:'Large',radius:32},{id:'huge',label:'Extra large',radius:40}];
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
        if(r&&point&&Math.hypot(point[0]-r.center[0],point[1]-r.center[1])<r.radius+9)return [r.center[0],r.center[1],0];
    }
    return null;
}
module.exports={SIZES,snapToRoundabout,entries,settled};
