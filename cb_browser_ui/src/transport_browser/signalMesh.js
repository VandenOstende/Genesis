/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';

// Metre-scale 3D roadside signal furniture. The local +X axis points in the
// direction of travel, so all actual lens faces look along -X (towards drivers).
const HEAD_Z = Object.freeze({red:4.38,amber:3.94,green:3.50});
const HEAD_PITCH=.66, PANEL_STEP=.30, PANEL_CELL_X=.138, GANTRY_LIFT=2.60;
const MAST_X=.35, MAST_TOP=4.25;
function meshBuilder(){
    const vertices=[],indices=[];
    function patch(points,triangles){
        const i=vertices.length/3;
        vertices.push(...points.flat());indices.push(...triangles.map(n=>n+i));
    }
    function box(x0,x1,y0,y1,z0,z1){
        patch([[x0,y0,z0],[x1,y0,z0],[x1,y1,z0],[x0,y1,z0],
            [x0,y0,z1],[x1,y0,z1],[x1,y1,z1],[x0,y1,z1]],
            [0,2,1,0,3,2,4,5,6,4,6,7,0,1,5,0,5,4,1,2,6,1,6,5,
             2,3,7,2,7,6,3,0,4,3,4,7]);
    }
    function extrusion(x0,x1,outline){
        const n=outline.length,points=[...outline.map(([y,z])=>[x0,y,z]),...outline.map(([y,z])=>[x1,y,z])],tr=[];
        for(let i=1;i<n-1;i++)tr.push(0,i+1,i,n,n+i,n+i+1);
        for(let i=0;i<n;i++){const j=(i+1)%n;tr.push(i,j,n+j,i,n+j,n+i);}
        patch(points,tr);
    }
    function bevel(x0,x1,y0,y1,z0,z1,b){
        extrusion(x0,x1,[[y0+b,z0],[y1-b,z0],[y1,z0+b],[y1,z1-b],
            [y1-b,z1],[y0+b,z1],[y0,z1-b],[y0,z0+b]]);
    }
    function cylinder(z0,z1,r,cx=MAST_X){
        const n=12,points=[],tr=[];
        for(const z of [z0,z1])for(let i=0;i<n;i++){const a=i*2*Math.PI/n;points.push([cx+r*Math.cos(a),r*Math.sin(a),z]);}
        for(let i=1;i<n-1;i++)tr.push(0,i+1,i,n,n+i,n+i+1);
        for(let i=0;i<n;i++){const j=(i+1)%n;tr.push(i,j,n+j,i,n+j,n+i);}
        patch(points,tr);
    }
    function circle(x0,x1,z,r){
        extrusion(x0,x1,Array.from({length:20},(_,i)=>{
            const a=i*2*Math.PI/20;return [r*Math.cos(a),z+r*Math.sin(a)];
        }));
    }
    function visor(z){
        // Tapered open-bottom hood over a recessed round lens. The top
        // projects forwards, the sides shorten towards the bottom.
        const n=12,points=[],tr=[];
        for(let i=0;i<=n;i++){
            const angle=-Math.PI*.13+i*Math.PI*1.26/n;
            const y=Math.cos(angle),h=Math.sin(angle);
            const nose=-.205-.09*Math.max(0,h);
            points.push([-.158,.196*y,z+.196*h],[nose,.196*y,z+.196*h],
                [nose,.178*y,z+.178*h],[-.158,.178*y,z+.178*h]);
        }
        for(let i=0;i<n;i++){const a=i*4,b=a+4;for(let j=0;j<4;j++){const k=(j+1)%4;tr.push(a+j,b+j,b+k,a+j,b+k,a+k);}}
        tr.push(0,1,2,0,2,3,n*4,n*4+2,n*4+1,n*4,n*4+3,n*4+2);
        patch(points,tr);
    }
    function dome(z){
        const n=20,points=[[-.265,0,z]],tr=[];
        for(let i=0;i<n;i++){const a=i*2*Math.PI/n;points.push([-.223,.160*Math.cos(a),z+.160*Math.sin(a)]);}
        for(let i=0;i<n;i++)tr.push(0,(i+1)%n+1,i+1);
        patch(points,tr);
    }
    return {box,bevel,cylinder,circle,visor,dome,patch,mesh:()=>({vertices:new Float32Array(vertices),indices:new Uint16Array(indices)})};
}
function mastMesh(height,wide=false){
    const b=meshBuilder(),r=wide?.135:.09;b.cylinder(0,.10,r*2);b.cylinder(.1,.30,r*1.45);
    b.cylinder(.30,height-.09,r);b.cylinder(height-.09,height,r*1.17);
    return b.mesh();
}
const mast=mastMesh(MAST_TOP),gantryMast=mastMesh(MAST_TOP+GANTRY_LIFT,true);
const extensionBuilder=meshBuilder();extensionBuilder.cylinder(MAST_TOP-.06,MAST_TOP+PANEL_STEP,.105);
const mastExtension=extensionBuilder.mesh();
const armBuilder=meshBuilder();armBuilder.box(MAST_X-.065,MAST_X+.065,-HEAD_PITCH/2,HEAD_PITCH/2,3.825,3.955);
const crossarm=armBuilder.mesh();
const backplateBuilder=meshBuilder();backplateBuilder.bevel(-.162,-.124,-.328,.328,3.285,4.635,.045);
const backplate=backplateBuilder.mesh();
const headBuilder=meshBuilder();
headBuilder.bevel(-.165,.205,-.282,.282,3.30,4.585,.035);
headBuilder.box(.19,MAST_X+.06,-.075,.075,3.80,3.98);
const head=headBuilder.mesh();
// One continuous vertical casing: optional small lower matrix of directional
// LED indications, never another three-aspect signal. Additional rows extend
// the same body only if the physical lane has many real native connectors.
const panelBuilder=meshBuilder();
panelBuilder.box(-.165,.205,-.282,.282,3.00,3.315);
panelBuilder.box(-.177,-.165,-.268,.268,3.014,3.294);
const panelRow=panelBuilder.mesh();
const cellBuilder=meshBuilder();cellBuilder.bevel(-.212,-.178,-.125,.125,3.03,3.27,.018);
const directionCell=cellBuilder.mesh();
const hoodBuilder=meshBuilder();
for(const z of Object.values(HEAD_Z)){hoodBuilder.circle(-.181,-.161,z,.186);hoodBuilder.visor(z);}
const hoods=hoodBuilder.mesh();
function lensMesh(z){const b=meshBuilder();b.dome(z);return b.mesh();}
const redLens=lensMesh(HEAD_Z.red),amberLens=lensMesh(HEAD_Z.amber),greenLens=lensMesh(HEAD_Z.green);

function arrowMesh(movement){
    // Directional LED glyph in a single lane's compact panel.
    // Looking +X, local +Y is the driver's left; +Z means straight ahead.
    const b=meshBuilder(),z=3.15,scale=.77;
    const point=(y,h)=>[-.242,y*scale,z+h*scale];
    if(movement===2){
        // U-turn: vertical stem, curved top and downward arrow on the left.
        const line=[[ -.11,-.085],[-.11,.035],[-.09,.075],[-.05,.095],
            [.05,.095],[.09,.075],[.11,.035],[.11,-.025]];
        for(let i=1;i<line.length;i++){
            const [y0,h0]=line[i-1],[y1,h1]=line[i],dy=y1-y0,dh=h1-h0,l=Math.hypot(dy,dh),ny=-dh/l*.015,nh=dy/l*.015;
            b.patch([point(y0+ny,h0+nh),point(y1+ny,h1+nh),
                point(y1-ny,h1-nh),point(y0-ny,h0-nh)],[0,1,2,0,2,3]);
        }
        b.patch([point(.066,-.015),point(.154,-.015),point(.110,-.082)],[0,1,2]);
    }else{
        let pts=[[-.025,-.090],[.025,-.090],[.025,.018],[.082,.018],
            [0,.101],[-.082,.018],[-.025,.018]];
        if(movement===-1)pts=pts.map(([y,h])=>[h,-y]);
        if(movement===1)pts=pts.map(([y,h])=>[-h,y]);
        b.patch(pts.map(([y,h])=>point(y,h)),[0,1,2,0,2,6,3,4,5]);
    }
    return b.mesh();
}
const arrows={left:arrowMesh(-1),straight:arrowMesh(0),right:arrowMesh(1),uTurn:arrowMesh(2)};
const stopBuilder=meshBuilder();stopBuilder.box(-.65,-.32,-1.53,1.53,.12,.14);
const stopLine=stopBuilder.mesh();
const PALETTE=Object.freeze({
    mast:[.16,.19,.20],backplate:[.024,.028,.030],head:[.065,.077,.081],
    hoods:[.034,.039,.043],red:[.93,.012,.014],green:[.025,.91,.095],
    inactive:[.024,.027,.028],amberInactive:[.032,.026,.014],
    panelRow:[.055,.065,.069],directionCell:[.020,.024,.027],directionLabel:[.34,.38,.40],stopLine:[.98,.98,.98],
});

function buildSignalInstances(signals,approaches=[]){
    const batches={mast:[],gantryMast:[],mastExtension:[],crossarm:[],backplate:[],head:[],hoods:[],
        red:[],amber:[],green:[],panelRow:[],directionCell:[],left:[],straight:[],right:[],uTurn:[],stopLine:[],structureStopLine:[]};
    const anchors=new Map(),expectedByLane=new Map(),seenLanes=new Set(),seenSignals=new Set(),nodes=new Map();
    const validPose=p=>p&&Array.isArray(p.entry)&&p.entry.length===2&&Array.isArray(p.direction)&&p.direction.length===2&&
        [...p.entry,...p.direction].every(Number.isFinite)&&Math.hypot(...p.direction)>.5;
    const elevation=p=>Number.isFinite(p.elevation)?p.elevation:0;
    const normal=direction=>{const m=Math.hypot(...direction);return direction.map(x=>x/m);};
    const emit=(key,pose,color)=>batches[key].push(...pose,...color);
    // Keep actual asphalt stop bars tied to native incoming lane identities.
    for(const [laneId,approach] of approaches||[]){
        const p=approach?.pose;
        if(!validPose(p)||seenLanes.has(laneId)||!Array.isArray(approach.signal_ids)||!approach.signal_ids.length)continue;
        seenLanes.add(laneId);expectedByLane.set(laneId,new Set(approach.signal_ids));
        const pose={entry:p.entry,direction:normal(p.direction),elevation:elevation(p),marked:p.marked};
        if(p.marked===true)emit(pose.elevation===0?'stopLine':'structureStopLine',[...p.entry,pose.elevation,...pose.direction],PALETTE.stopLine);
        for(const id of approach.signal_ids){
            if(!anchors.has(id))anchors.set(id,[]);
            anchors.get(id).push({laneId,pose});
        }
    }
    for(const [id,s] of signals||[]){
        if(seenSignals.has(id)||!validPose(s)||typeof s.green!=='boolean'||![-1,0,1,2].includes(s.movement))continue;
        seenSignals.add(id);
        const dir=normal(s.direction),alignment=p=>p.direction[0]*dir[0]+p.direction[1]*dir[1];
        const candidates=(anchors.get(id)||[]).filter(a=>Math.abs(a.pose.elevation-elevation(s))<=.01)
            .sort((a,b)=>alignment(b.pose)-alignment(a.pose)||String(a.laneId).localeCompare(String(b.laneId)));
        const chosen=candidates[0],pose=chosen?.pose||{entry:s.entry,direction:dir,elevation:elevation(s)};
        // A connector may have more than one coincident incoming lane. Assign
        // each native connector exactly once. Fallback heads without a confirmed
        // physical lane are not used to invent a stop line or a gantry.
        const key=chosen?'lane:'+chosen.laneId:'unbound:'+JSON.stringify([pose.entry,pose.direction,pose.elevation]);
        if(!nodes.has(key))nodes.set(key,{...pose,key,confirmed:!!chosen,expected:chosen?expectedByLane.get(chosen.laneId):new Set(),movements:[]});
        nodes.get(key).movements.push({id,s});
    }

    // Group true adjacent inbound lanes only; using nearby physical lane poses
    // (not projected global coordinates or turn-connector tangents) prevents
    // parallel distant junctions or different levels becoming one structure.
    const groups=[...nodes.values()].sort((a,b)=>a.key.localeCompare(b.key));
    const parents=groups.map((_,i)=>i),cells=new Map();
    function find(i){while(parents[i]!==i){parents[i]=parents[parents[i]];i=parents[i];}return i;}
    for(let i=0;i<groups.length;i++){
        const a=groups[i];if(!a.confirmed)continue;
        const [cx,cy]=a.entry.map(v=>Math.floor(v/5));
        for(let x=cx-1;x<=cx+1;x++)for(let y=cy-1;y<=cy+1;y++)for(const j of cells.get(x+':'+y)||[]){
            const b=groups[j],dx=b.entry[0]-a.entry[0],dy=b.entry[1]-a.entry[1],d=a.direction;
            if(Math.abs(a.elevation-b.elevation)>.01||d[0]*b.direction[0]+d[1]*b.direction[1]<.996||
                Math.abs(dx*d[0]+dy*d[1])>.55||Math.hypot(dx,dy)>4.5)continue;
            parents[find(i)]=find(j);
        }
        const key=cx+':'+cy;if(!cells.has(key))cells.set(key,[]);cells.get(key).push(i);
    }
    const structures=new Map();
    groups.forEach((g,i)=>{const a=find(i);if(!structures.has(a))structures.set(a,[]);structures.get(a).push(g);});

    const sortMovements=arr=>[...arr].sort((a,b)=>a.s.movement-b.s.movement||String(a.id).localeCompare(String(b.id)));
    function presentation(lane){
        const items=sortMovements(lane.movements),known=new Set(items.map(x=>x.id));
        // A broad green or red must describe *all* native planned movements,
        // not an incomplete subset whose phase updates happen to have arrived.
        const complete=lane.confirmed&&lane.expected.size>0&&[...lane.expected].every(id=>known.has(id));
        const first=items[0]?.s.green;
        const general=complete&&items.every(item=>item.s.green===first)?first:null;
        // A complete single-movement lane needs no additional panel. When
        // mixed or not yet known, only actual directional states illuminate.
        const count=general!==null&&items.length===1?0:Math.max(items.length,lane.expected.size);
        return {items,general,count,rows:Math.ceil(count/2)};
    }
    function emitHead(view,pose,lat,lift){
        const p=pose(lat,lift);
        for(const k of ['backplate','head','hoods'])emit(k,p,PALETTE[k]);
        // A real amber native phase is not exposed by SignalRenderInfo. Keep
        // that physical lens dark, and never aggregate mixed states.
        emit('red',p,view.general===false?PALETTE.red:PALETTE.inactive);
        emit('amber',p,PALETTE.amberInactive);
        emit('green',p,view.general===true?PALETTE.green:PALETTE.inactive);
        for(let row=0;row<view.rows;row++){
            emit('panelRow',pose(lat,lift-row*PANEL_STEP),PALETTE.panelRow);
            // Two compact cells in one row. The centre column pitch fits the
            // common casing width. A missing phase stays dark/blank.
            for(let col=0;col<2;col++){
                const index=row*2+col,cellPose=pose(lat+(col===0?-PANEL_CELL_X:PANEL_CELL_X),lift-row*PANEL_STEP);
                emit('directionCell',cellPose,PALETTE.directionCell);
                const item=view.items[index];if(!item)continue;
                const shape=item.s.movement===-1?'left':item.s.movement===0?'straight':item.s.movement===1?'right':'uTurn';
                emit(shape,cellPose,view.general===null?(item.s.green?PALETTE.green:PALETTE.red):PALETTE.directionLabel);
            }
        }
    }
    structures.forEach(cluster=>{
        const origin=cluster[0],d=origin.direction,right=[d[1],-d[0]],
            lateral=p=>(p[0]-origin.entry[0])*right[0]+(p[1]-origin.entry[1])*right[1];
        cluster.sort((a,b)=>lateral(a.entry)-lateral(b.entry));
        // Coincident lane endpoints represent one physical signal position.
        // Every assigned native connector retains an independent indication
        // when needed, but no connector creates a separate full casing.
        const lanes=[];
        for(const g of cluster){
            const lat=lateral(g.entry),last=lanes[lanes.length-1];
            if(last&&Math.abs(last.lat-lat)<.12){
                last.movements.push(...g.movements);g.expected.forEach(id=>last.expected.add(id));last.confirmed=last.confirmed&&g.confirmed;
            }else lanes.push({lat,movements:[...g.movements],expected:new Set(g.expected),confirmed:g.confirmed});
        }
        const outer=lanes[lanes.length-1].lat;
        const pose=(lat,z=0)=>[origin.entry[0]-.80*d[0]+right[0]*lat,
            origin.entry[1]-.80*d[1]+right[1]*lat,origin.elevation+z,...d];
        function beam(from,to,z){
            if(to-from<.01)return;
            const n=Math.ceil((to-from)/HEAD_PITCH-1e-8);
            for(let j=0;j<n;j++)emit('crossarm',pose(from+(to-from)*(j+.5)/n,z),PALETTE.mast);
        }
        const views=lanes.map(presentation);
        // Keep the bottom of every direction panel clear of the sidewalk and
        // leave >=5.3 metres under any overhead signal, even with many turns.
        const extensionRows=Math.max(0,Math.max(...views.map(v=>v.rows))-2);
        const baseLift=lanes.length===1?0:GANTRY_LIFT,lift=baseLift+extensionRows*PANEL_STEP;
        const support=outer+2.5;
        emit(lanes.length===1?'mast':'gantryMast',pose(support),PALETTE.mast);
        for(let i=0;i<extensionRows;i++)emit('mastExtension',pose(support,baseLift+i*PANEL_STEP),PALETTE.mast);
        if(lanes.length===1)emitHead(views[0],pose,support,lift);
        else{
            // The one shared gantry carries precisely one compact casing per
            // real physical lane, aligned to that lane's own incoming pose.
            beam(lanes[0].lat,support,lift);
            lanes.forEach((lane,i)=>emitHead(views[i],pose,lane.lat,lift));
        }
    });
    return Object.fromEntries(Object.entries(batches).map(([name,data])=>[name,new Float32Array(data)]));
}
module.exports={mast,gantryMast,mastExtension,crossarm,backplate,head,hoods,redLens,amberLens,greenLens,panelRow,directionCell,arrows,stopLine,buildSignalInstances,PALETTE};



