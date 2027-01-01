/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const xy=p=>Array.isArray(p)||ArrayBuffer.isView(p)?[Number(p[0]),Number(p[1])]:null;
const finite=p=>p&&p.length===2&&p.every(Number.isFinite);
function nearestSegment(corners,anchor){let best=null;for(let i=0;i<corners.length-1;i++){const a=xy(corners[i].position),b=xy(corners[i+1].position);if(!finite(a)||!finite(b))continue;const dx=b[0]-a[0],dy=b[1]-a[1],l=dx*dx+dy*dy;if(l<1e-8)continue;const t=Math.max(0,Math.min(1,((anchor[0]-a[0])*dx+(anchor[1]-a[1])*dy)/l));const distance=(anchor[0]-a[0]-t*dx)**2+(anchor[1]-a[1]-t*dy)**2;if(!best||distance<best.distance)best={index:i+1,distance};}return best;}
function insertRoadCorner(intent,anchor,position){const corners=intent?.Road?.path?.corners,a=xy(anchor),p=xy(position);if(!Array.isArray(corners)||corners.length<2||!finite(a)||!finite(p))return null;if(corners.some(c=>{const q=xy(c.position);return finite(q)&&Math.hypot(q[0]-p[0],q[1]-p[1])<.1;}))return null;const hit=nearestSegment(corners,a);if(!hit)return null;const result=corners.slice();result.splice(hit.index,0,{position:p,in_direction:null,out_direction:null});return {Road:{...intent.Road,path:{...intent.Road.path,corners:result}}};}
function snapRoadPoint(api,roads,point,excludedGesture=null,maxDistance=8){const p=xy(point);if(!finite(p)||typeof api?.point_close_to_path!=='function')return point;let best=null;for(const [id,road] of Object.entries(roads||{})){if(id===excludedGesture||!road?.centerLine||(road.vertical&&road.vertical!=="Ground"))continue;const hit=api.point_close_to_path(p,road.centerLine,maxDistance,maxDistance);if(!hit)continue;const projected=xy(hit[1]);if(!finite(projected))continue;const distance=Math.hypot(projected[0]-p[0],projected[1]-p[1]);if(distance<=maxDistance&&(!best||distance<best.distance))best={projected,distance};}return best?[...best.projected,0]:point;}
// Local tangents prevent recursive arc inference from pointing backwards.
function fitRoadDirections(intent,api){
 const road=intent?.Road,corners=road?.path?.corners;
 if(!Array.isArray(corners)||corners.length<2||road.vertical&&road.vertical!=='Ground')return intent;
 const pts=corners.map(c=>xy(c.position));
 if(pts.some(p=>!finite(p)))return intent;
 if(api && typeof api.fit_ground_road==="function")return api.fit_ground_road(intent,pts)||null;
 const unit=(a,b)=>{const x=b[0]-a[0],y=b[1]-a[1],l=Math.hypot(x,y);return l>.05?[x/l,y/l]:null;};
 const dirs=pts.slice(1).map((b,i)=>unit(pts[i],b));
 if(dirs.some(d=>!d))return null;
 // Pair tangents symmetrically around each chord so Descartes resolves
 // an actual circular arc (not a degenerate two-arc join). Preserve the
 // previous segment's tangent only when it points within 70 degrees of
 // the new chord, which bounds the turn and prevents backward loops.
 // Earlier segments do not change as you move the cursor.
 const fitted=corners.map(c=>({...c,in_direction:null,out_direction:null}));
 const angle=d=>Math.atan2(d[1],d[0]),unitAngle=a=>[Math.cos(a),Math.sin(a)];
 const normalize=a=>Math.atan2(Math.sin(a),Math.cos(a));
 const MAX=Math.PI*70/180;
 let prior=angle(dirs[0]);
 for(let i=0;i<dirs.length;i++){
    const heading=angle(dirs[i]),offset=Math.max(-MAX,Math.min(MAX,normalize(prior-heading)));
    const from=unitAngle(heading+offset),to=unitAngle(heading-offset);
    // Exact straight direction keeps existing straight lanes aligned.
    fitted[i].out_direction=Math.abs(offset)<1e-8?dirs[i]:from;
    fitted[i+1].in_direction=Math.abs(offset)<1e-8?dirs[i]:to;
    prior=heading-offset;
 }
 fitted[0].in_direction=fitted[0].out_direction;
 fitted.at(-1).out_direction=fitted.at(-1).in_direction;
 return {Road:{...road,path:{...road.path,corners:fitted}}};
}
function roadDraftValid(api,intent){
 if(!intent?.Road||intent.Road.vertical&&intent.Road.vertical!=='Ground')return true;
 const points=intent.Road.path?.corners?.map(c=>c.position)||[];
 if(points.length<2)return false;
 return typeof api.road_shape_validation==='function'&&api.road_shape_validation(intent,points)===true;
}
module.exports={insertRoadCorner,snapRoadPoint,fitRoadDirections,roadDraftValid};
