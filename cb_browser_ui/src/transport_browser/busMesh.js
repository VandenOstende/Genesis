/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// Metre-scale buses and stops. A bus has the front of a car at 2.25 m and is
// 10 m long, as in the simulation.
const COLORS=[[.78,.10,.08],[.05,.30,.72],[.06,.48,.20],[.90,.48,.02],[.42,.12,.60],[.02,.50,.55],[.80,.12,.42],[.45,.38,.05]];
const CSS=['#d9534c','#4f8fe0','#4fb56d','#f2a73b','#a36bd0','#3fb9c0','#e0609f','#b5a63c'];
function builder(){
    const vertices=[],indices=[];
    const box=(x0,x1,y0,y1,z0,z1)=>{
        const i=vertices.length/3;
        vertices.push(x0,y0,z0,x1,y0,z0,x1,y1,z0,x0,y1,z0,x0,y0,z1,x1,y0,z1,x1,y1,z1,x0,y1,z1);
        indices.push(...[0,2,1,0,3,2,4,5,6,4,6,7,0,1,5,0,5,4,1,2,6,1,6,5,2,3,7,2,7,6,3,0,4,3,4,7].map(n=>n+i));
    };
    return {box,mesh:()=>({vertices:new Float32Array(vertices),indices:new Uint16Array(indices)})};
}
const body=builder();body.box(-7.75,2.25,-1.15,1.15,.35,1.35);body.box(-7.75,2.25,-1.15,1.15,2.35,2.75);
const dark=builder();dark.box(-7.70,2.20,-1.10,1.10,1.35,2.35);
for(const x of [-5.6,.6])for(const y of [-1.18,.90])dark.box(x-.48,x+.48,y,y+.28,0,.95);
const roof=builder();roof.box(-6.6,1.2,-.85,.85,2.75,2.90);
// The sign stands behind the people who wait, who stand on the kerb line.
const pole=builder();pole.box(-.05,.05,-1.05,-.95,0,2.6);
const sign=builder();sign.box(-.3,.3,-1.3,-.7,2.05,2.75);
const meshes=Object.freeze({body:body.mesh(),dark:dark.mesh(),roof:roof.mesh(),pole:pole.mesh(),sign:sign.mesh()});
const colorOf=line=>COLORS[Math.abs(Math.round(line)||0)%COLORS.length];
const cssOf=line=>CSS[Math.abs(Math.round(line)||0)%CSS.length];
// Native instances are position(3), direction(2), line number, 0, 0.
function buildBusInstances(buffer){
    const out={body:[],dark:[],roof:[]};
    for(let i=0;buffer&&i+8<=buffer.length;i+=8){
        const pose=Array.from(buffer.slice(i,i+5));
        if(!pose.every(Number.isFinite))continue;
        out.body.push(...pose,...colorOf(buffer[i+5]));out.dark.push(...pose,.03,.05,.07);out.roof.push(...pose,.85,.87,.88);
    }
    return Object.fromEntries(Object.entries(out).map(([k,v])=>[k,new Float32Array(v)]));
}
function buildStopInstances(stops){
    const out={pole:[],sign:[]};
    for(const s of stops||[]){
        if(![...s.position,...s.direction].every(Number.isFinite))continue;
        const pose=[s.position[0],s.position[1],0,...s.direction];
        out.pole.push(...pose,.25,.28,.30);out.sign.push(...pose,...(s.bad?[.9,.05,.02]:colorOf(s.color)));
    }
    return Object.fromEntries(Object.entries(out).map(([k,v])=>[k,new Float32Array(v)]));
}
const lineStops=transit=>((transit&&transit.lines)||[]).flatMap(l=>l.stops.map(s=>({...s,color:l.color,bad:!s.on_road||s.reaches_next===false})));
module.exports={meshes,buildBusInstances,buildStopInstances,lineStops,colorOf,cssOf};
