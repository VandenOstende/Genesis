// SPDX-License-Identifier: AGPL-3.0-only
'use strict';
// This is a render-only budget. Simulation/network ticks, input, and native
// vehicle/vegetation ownership are deliberately untouched.
function effectiveScale(requested,width,height){
    const scale=Number.isFinite(requested)?Math.max(.5,Math.min(4,requested)):2;
    if(!(width>0&&height>0))return scale;
    // Keep very large monitors and supersampling from allocating implausibly
    // large buffers. The optional overlay reports the actual render size.
    return Math.min(scale,8192/width,8192/height,Math.sqrt(16_000_000/(width*height)));
}
class FramePacer {
    constructor(){this.limit=null;this.deadline=0;}
    allow(now,limit){
        const rate=Number(limit);
        if(this.limit!==limit){this.limit=limit;this.deadline=now;}
        if(![30,60,120].includes(rate))return true;
        const interval=1000/rate;
        if(now+.5<this.deadline)return false;
        this.deadline+=interval;
        if(this.deadline<=now)this.deadline=now+interval;
        return true;
    }
}
// Same stable coordinate hash for trunk and canopy even if native arrays
// are in a different order. Preserve complete 8-float instance records.
function thinInstances(instances,density){
    if(density==='full'||!instances?.length)return instances||new Float32Array();
    if(density==='off')return new Float32Array();
    const divisor=density==='quarter'?4:2;
    const out=[];
    for(let i=0;i+7<instances.length;i+=8){
        const x=Math.round(instances[i]*32)|0,y=Math.round(instances[i+1]*32)|0;
        let h=Math.imul(x^0x9e3779b9,0x85ebca6b)^Math.imul(y,0xc2b2ae35);
        h^=h>>>16;
        if((h>>>0)%divisor===0)for(let k=0;k<8;k++)out.push(instances[i+k]);
    }
    return Float32Array.from(out);
}
module.exports={effectiveScale,FramePacer,thinInstances};