/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// Roads are divided by nodes: at ends and junctions, and every 15 m between.
// The simulation divides them; this only finds the pieces under the pointer.
const key=piece=>piece.road+':'+piece.index;
function fromApi(list){
    return list.map(([road,index,points,[left,right],config,whole,nodes])=>{
        const xs=points.map(p=>p[0]),ys=points.map(p=>p[1]),reach=Math.max(left,right);
        return {road,index,points,left,right,config,whole,nodes,
            box:[Math.min(...xs)-reach,Math.min(...ys)-reach,Math.max(...xs)+reach,Math.max(...ys)+reach]};
    });
}
// How far beside the line, or null when the point is not on this piece.
function offsetOn(piece,[x,y]){
    const [a,b,c,d]=piece.box;
    if(x<a||y<b||x>c||y>d)return null;
    let best=null;
    for(let i=0;i+1<piece.points.length;i++){
        const [px,py]=piece.points[i],[qx,qy]=piece.points[i+1],dx=qx-px,dy=qy-py,length=Math.hypot(dx,dy);
        if(length<1e-6)continue;
        const along=((x-px)*dx+(y-py)*dy)/length;
        if(along<-.3||along>length+.3)continue;
        const side=((x-px)*dy-(y-py)*dx)/length; // To the right of the drawn direction.
        if(side<=piece.right&&side>=-piece.left&&(best===null||Math.abs(side)<best))best=Math.abs(side);
    }
    return best;
}
function pieceAt(pieces,point){
    let best=null,least=Infinity;
    if(!point||!point.slice(0,2).every(Number.isFinite))return null;
    for(const piece of pieces){const offset=offsetOn(piece,point);if(offset!==null&&offset<least){best=piece;least=offset;}}
    return best;
}
// Every piece between two pointer positions, however fast the mouse went.
function piecesBetween(pieces,from,to){
    const steps=Math.max(1,Math.ceil(Math.hypot(to[0]-from[0],to[1]-from[1])/1.5)),found=new Map();
    for(let i=0;i<=steps;i++){
        const piece=pieceAt(pieces,[from[0]+(to[0]-from[0])*i/steps,from[1]+(to[1]-from[1])*i/steps]);
        if(piece)found.set(key(piece),piece);
    }
    return Array.from(found.values());
}
const same=(a,b)=>a.n_lanes_forward===b.n_lanes_forward&&a.n_lanes_backward===b.n_lanes_backward&&a.surface===b.surface;
// Choosing the type that a piece already has turns its direction around.
// Null when there is nothing to change.
function lanesFor(selected,lanes){
    if(!selected.every(piece=>same(piece.config,lanes)))return lanes;
    if(lanes.n_lanes_forward===lanes.n_lanes_backward)return null;
    return {...lanes,n_lanes_forward:lanes.n_lanes_backward,n_lanes_backward:lanes.n_lanes_forward};
}
function nodesOf(pieces){
    const nodes=new Map();
    for(const piece of pieces)for(const [x,y] of piece.nodes)nodes.set(Math.round(x)+':'+Math.round(y),[x,y]);
    return Array.from(nodes.values());
}
// What puts these changes back, as long as nothing else changed them since.
const before=(master,changed)=>changed.map(([id])=>[id,master?.[id]?.[0]?.intent||'Bulldozed']);
function undoable(change,master){
    return change.after.every(([id,intent])=>JSON.stringify(master?.[id]?.[0]?.intent)===JSON.stringify(intent));
}
module.exports={key,fromApi,pieceAt,piecesBetween,lanesFor,nodesOf,before,undoable};
