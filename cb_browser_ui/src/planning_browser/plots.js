/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// Buildings that the player places himself. The list, their shapes and where
// they fit come from the simulation.
const CATEGORIES=[['civic','Civic'],['parks','Parks']];
const GROUPS={bestuur:'Government',onderwijs:'Education',veiligheid:'Safety',zorg:'Health and care',cultuur:'Culture',parks:'Green'};
const isPlotted=intent=>intent?.Building?.building_style?.Plotted!==undefined;
// Zones and plants make way for a building, and houses far away do not matter:
// leave them out, because this is passed on for every pointer movement.
function plotContext(master,point,reach=200){
    return Object.entries(master||{}).map(([id,v])=>[id,v?.[0]?.intent]).filter(([,intent])=>{
        if(!intent||intent==='Bulldozed'||intent.Zone||intent.Plant)return false;
        const corner=intent.Building&&point&&firstPoint(intent);
        return !corner||Math.hypot(corner[0]-point[0],corner[1]-point[1])<reach;
    });
}
// The first number pair in the lot, whatever the nesting of its outline.
function firstPoint(intent){
    const find=value=>{
        if(!value||typeof value!=='object')return null;
        if(Array.isArray(value)&&value.length===2&&value.every(Number.isFinite))return value;
        for(const inner of Object.values(value)){const found=find(inner);if(found)return found;}
        return null;
    };
    return find(intent.Building.lot.original_area);
}
// Groups in the order of the list: [['Government',[design,…]],…].
function grouped(designs,category){
    const groups=new Map();
    for(const d of designs)if(d.category===category){
        const name=GROUPS[d.group]||d.group;
        if(!groups.has(name))groups.set(name,[]);
        groups.get(name).push(d);
    }
    return [...groups.entries()];
}
// Changes that still can be undone, latest first.
function settledPlots(changes,master){
    return changes.filter(({id,before})=>{
        const intent=master?.[id]?.[0]?.intent;
        return before?intent==='Bulldozed':isPlotted(intent);
    });
}
module.exports={CATEGORIES,isPlotted,plotContext,firstPoint,grouped,settledPlots};
