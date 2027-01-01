/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// People and vehicles are drawn at their real size when zoomed in. Zoomed out
// they would shrink to one or two pixels and disappear, so their mesh (never
// their position, route or number) is enlarged to keep a minimum screen size.
const LIMITS=Object.freeze({
    walk:{size:0.64,minPixels:7,max:4},
    bicycle:{size:1.5,minPixels:9,max:3},
    car:{size:4.5,minPixels:12,max:2},
    bus:{size:10,minPixels:20,max:2},
    busStop:{size:0.7,minPixels:7,max:5}
});
const STEP=1.1;
function pixelsPerMetre(distance,viewportHeight,verticalFov){
    return viewportHeight/(2*distance*Math.tan(verticalFov*Math.PI/2));
}
// Rounded to fixed steps, so zooming reuses a handful of meshes.
function trafficScale(kind,distance,viewportHeight,verticalFov){
    const {size,minPixels,max}=LIMITS[kind],ppm=pixelsPerMetre(distance,viewportHeight,verticalFov);
    if(!(ppm>0)||!Number.isFinite(ppm))return 1;
    const wanted=minPixels/(size*ppm);
    return wanted<=1?1:Math.min(max,Math.pow(STEP,Math.ceil(Math.log(wanted)/Math.log(STEP)-1e-9)));
}
const cache=new WeakMap();
function scaledMesh(mesh,scale){
    if(!mesh||scale===1)return mesh;
    let sizes=cache.get(mesh);if(!sizes)cache.set(mesh,sizes=new Map());
    const key=scale.toFixed(4);
    if(!sizes.has(key))sizes.set(key,{vertices:mesh.vertices.map(v=>v*scale),indices:mesh.indices});
    return sizes.get(key);
}
// A fixed 0.1 m near plane leaves metres of depth error when zoomed out, which
// hides cars and people behind the ground of cities with bridges or tunnels.
function nearPlane(distance){return Math.max(0.1,Math.min(50,distance*0.02));}
module.exports={trafficScale,scaledMesh,nearPlane};
