/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// A flat ribbon that connects the stops in order; not the route on the road.
function ribbon(points,closed,width=.8){
    const all=closed&&points.length>2?[...points,points[0]]:points,vertices=[],indices=[];
    for(let i=0;i+1<all.length;i++){
        const [a,b]=[all[i],all[i+1]],dx=b[0]-a[0],dy=b[1]-a[1],length=Math.hypot(dx,dy);
        if(!(length>.01))continue;
        const x=-dy/length*width/2,y=dx/length*width/2,n=vertices.length/3;
        vertices.push(a[0]+x,a[1]+y,0,a[0]-x,a[1]-y,0,b[0]-x,b[1]-y,0,b[0]+x,b[1]+y,0);
        indices.push(n,n+1,n+2,n,n+2,n+3);
    }
    return indices.length?{vertices:new Float32Array(vertices),indices:new Uint16Array(indices)}:null;
}
const lineName=i=>'Line '+(i+1);
function lineStatus(line){
    const off=line.stops.findIndex(s=>!s.on_road);
    if(off>=0)return `Stop ${off+1} is no longer beside a road.`;
    const stuck=line.stops.findIndex(s=>!s.reaches_next);
    if(stuck>=0)return `No route yet from stop ${stuck+1} to stop ${(stuck+1)%line.stops.length+1}. New roads take a moment and must connect to a junction.`;
    const waiting=line.stops.reduce((sum,s)=>sum+s.waiting,0);
    return `${line.buses} of ${line.buses_wanted} buses · ${waiting} waiting · ${line.riding} on board · ${line.carried} carried`;
}
// The whole city at a glance: how many buses drive, and which line stands still.
function busSummary(transit){
    const lines=(transit&&transit.lines)||[],sum=of=>lines.reduce((n,l)=>n+of(l),0);
    return{lines:lines.length,buses:sum(l=>l.buses),wanted:sum(l=>l.buses_wanted),riding:sum(l=>l.riding),
        waiting:sum(l=>l.stops.reduce((n,s)=>n+s.waiting,0)),
        stopped:lines.map((l,i)=>({line:l.line,operating:l.operating,text:lineName(i)+': '+lineStatus(l)})).filter(l=>!l.operating)};
}
module.exports={ribbon,lineName,lineStatus,busSummary};
