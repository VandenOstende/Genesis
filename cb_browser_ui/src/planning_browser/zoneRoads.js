/* SPDX-License-Identifier: AGPL-3.0-only */
// Lots need a boundary on paved ground (see zone_planning in the simulation).
// Zones that touch no ground road or roundabout therefore stay empty for ever.
const REACH=0.1;
const ring=area=>((area&&area.primitives)||[]).map(p=>{const path=p.boundary.path||p.boundary;return path.points.map(q=>Array.isArray(q)?q:[q.x,q.y]);}).filter(r=>r.length>2);
function inside(p,r){
    let hit=false;
    for(let i=0,j=r.length-1;i<r.length;j=i++)if((r[i][1]>p[1])!==(r[j][1]>p[1])&&p[0]<(r[j][0]-r[i][0])*(p[1]-r[i][1])/(r[j][1]-r[i][1])+r[i][0])hit=!hit;
    return hit;
}
function distance(p,a,b){
    const dx=b[0]-a[0],dy=b[1]-a[1],l=dx*dx+dy*dy,t=l?Math.max(0,Math.min(1,((p[0]-a[0])*dx+(p[1]-a[1])*dy)/l)):0;
    return Math.hypot(p[0]-a[0]-t*dx,p[1]-a[1]-t*dy);
}
const side=(a,b,c)=>(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0]);
const crosses=(a,b,c,d)=>side(a,b,c)*side(a,b,d)<0&&side(c,d,a)*side(c,d,b)<0;
function touches(a,b){
    const box=r=>r.reduce((m,p)=>[Math.min(m[0],p[0]),Math.min(m[1],p[1]),Math.max(m[2],p[0]),Math.max(m[3],p[1])],[Infinity,Infinity,-Infinity,-Infinity]);
    const A=box(a),B=box(b);
    if(A[0]>B[2]+REACH||B[0]>A[2]+REACH||A[1]>B[3]+REACH||B[1]>A[3]+REACH)return false;
    if(inside(a[0],b)||inside(b[0],a))return true;
    for(let i=0;i<a.length;i++)for(let j=0;j<b.length;j++){
        const p=a[i],q=a[(i+1)%a.length],r=b[j],s=b[(j+1)%b.length];
        if(crosses(p,q,r,s)||distance(p,r,s)<REACH||distance(q,r,s)<REACH||distance(r,p,q)<REACH||distance(s,p,q)<REACH)return true;
    }
    return false;
}
function zonesWithoutRoad(gestures,areaOf){
    const intents=Object.values(gestures||{}).map(v=>v&&v[0]&&v[0].intent).filter(Boolean);
    const areas=pick=>intents.filter(pick).map(i=>{try{return ring(areaOf(i));}catch(_){return [];}}).filter(r=>r.length);
    const paved=areas(i=>i.Roundabout||(i.Road&&(!i.Road.vertical||i.Road.vertical==='Ground')));
    return areas(i=>i.Zone).filter(zone=>!zone.some(z=>paved.some(road=>road.some(r=>touches(z,r))))).length;
}
module.exports={zonesWithoutRoad};
