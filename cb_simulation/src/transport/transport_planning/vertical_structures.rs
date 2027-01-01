//! Real visual structural geometry from accepted native road sections.
//! Genesis is a flat world; terrain slab/cutouts hide underground roads
//! except the explicitly modelled open approaches. No collision actors are
//! invented: pier footprints are checked against actual ground road area.
use super::*;
use descartes::PrimitiveArea;
use michelangelo::{Mesh,Vertex};
use dimensions::LANE_WIDTH;

const DECK_DEPTH:N=0.55;
const TERRAIN_Z:N=-0.04;
const PIER_HALF:N=0.9;
const MAX_SUPPORT_GAP:N=55.0;

#[derive(Clone,Debug)]
pub(super) struct BridgeSupport { gesture:GestureID, pub area:Area, point:P2, forward:V2, top:N }

/// Bridges and portals in several meshes, because one mesh has at most 65536 vertices.
pub struct VerticalVisualMeshes { pub terrain:Mesh, pub bridge:Vec<Mesh>, pub portals:Vec<Mesh> }

fn rectangle(center:P2,forward:V2,left:N,right:N,back:N,front:N)->ClosedLinePath {
    let side=forward.orthogonal_right();
    let a=center-forward*back-side*left;let b=center+forward*front-side*left;
    let c=center+forward*front+side*right;let d=center-forward*back+side*right;
    ClosedLinePath::new(LinePath::new(vec![a,b,c,d,a].into()).expect("valid structural rectangle")).expect("closed structural rectangle").to_clockwise()
}
fn height(s:&Section,station:N)->N {s.start.height()+(s.end.height()-s.start.height())*(station/s.path.length()).max(0.0).min(1.0)}
fn bridge(s:&Section)->bool {s.start==RoadLevel::Bridge||s.end==RoadLevel::Bridge}
fn tunnel(s:&Section)->bool {s.start==RoadLevel::Tunnel||s.end==RoadLevel::Tunnel}
fn widths(s:&Section)->(N,N) {
    let half=LANE_WIDTH/2.0;let center=CENTER_LANE_DISTANCE/2.0;
    let side=|n:u8| if n>0 {center+f32::from(n-1)*LANE_DISTANCE+half+0.35}else {(half-center).max(0.0)+0.35};
    (side(s.config.n_lanes_backward),side(s.config.n_lanes_forward))
}
pub(super) fn plan_supports(plan:&GradeSeparatedRoadPlan)->Result<Vec<BridgeSupport>,AreaError>{
    let ground:Vec<_>=plan.level(RoadLevel::Ground).prototypes.values().filter_map(|p|match p.kind{
        CBPrototypeKind::Road(RoadPrototype::PavedArea(ref a))=>Some(a),_=>None
    }).chain(plan.tunnel_approach_areas.iter()).chain(plan.tunnel_span_areas.iter()).collect();
    let mut supports=Vec::<BridgeSupport>::new();
    for s in plan.sections.iter().filter(|s|bridge(s)){
        let length=s.path.length(); let count=(length/24.0).ceil() as usize;
        let mut last=0.0;
        for i in 0..count.max(1){
            let station=length*(i as N+0.5)/count.max(1) as N;
            let top=height(s,station)-DECK_DEPTH;
            if top<0.7 {continue;}
            let point=s.path.along(station);let forward=s.path.direction_along(station);
            let area=Area::new_simple(rectangle(point,forward,PIER_HALF,PIER_HALF,PIER_HALF,PIER_HALF));
            let mut blocked=false;
            for reserve in &ground {if ::parking::overlaps(&area,reserve)?{blocked=true;break;}}
            if blocked {continue;}
            // On intersecting elevated decks, reuse existing nearby support if
            // physically coincident instead of duplicate columns.
            let mut already=false;
            for other in &supports {if ::parking::overlaps(&area,&other.area)?{already=true;break;}}
            if !already{supports.push(BridgeSupport{gesture:s.key.gesture,area,point,forward,top});}
            if station-last>MAX_SUPPORT_GAP {return Err(invalid("Bridge has no safe support positions clear of ground roads/tunnels"));}
            last=station;
        }
        if length-last>MAX_SUPPORT_GAP {return Err(invalid("Bridge span exceeds unsupported clearance"));}
    }
    Ok(supports)
}
fn prism(a:P2,b:P2,forward:V2,left:N,right:N,at:N,ab:N,bt:N,bb:N)->Mesh {
    let side=forward.orthogonal_right();
    let p=[a-side*left,a+side*right,b+side*right,b-side*left];
    let h=[ab,ab,bb,bb,at,at,bt,bt];
    let mut vertices=Vec::new();
    for i in 0..8{let q=p[i%4];vertices.push(Vertex{position:[q.x,q.y,h[i]]});}
    Mesh::new(vertices,vec![0,2,1,0,3,2,4,5,6,4,6,7,0,1,5,0,5,4,1,2,6,1,6,5,2,3,7,2,7,6,3,0,4,3,4,7])
}
/// A solid along a road section: `across` lists the offsets of the top edges from
/// left to right, `top` and `bottom` give the heights at a centreline station.
fn sweep(path:&LinePath,across:&[N],top:&dyn Fn(N)->N,bottom:&dyn Fn(N)->N)->Mesh{
    let k=across.len();let row=k+2;
    let mut vertices=Vec::new();let mut indices=Vec::new();
    for ((p,v),&station) in path.points.iter().zip(path.shift_orthogonally_vectors()).zip(path.distances.iter()){
        let mut add=|offset:N,z:N|{let q=*p+offset*v.0;vertices.push(Vertex{position:[q.x,q.y,z]});};
        add(across[0],bottom(station));add(across[k-1],bottom(station));
        for &offset in across {add(offset,top(station));}
    }
    let rows=path.points.len();
    {
        let mut quad=|a:usize,b:usize,c:usize,d:usize|for &i in &[a,b,c,a,c,d]{indices.push(i as u16);};
        for i in 0..rows-1{
            let (a,b)=(i*row,(i+1)*row);
            for j in 2..row-1 {quad(a+j,a+j+1,b+j+1,b+j);}
            quad(a+1,a,b,b+1);
            quad(a+1,b+1,b+row-1,a+row-1);
            quad(b,a,a+2,b+2);
        }
    }
    let z=(rows-1)*row;
    for j in 1..row-1 {
        // Close both ends; the first triangle of each fan holds the bottom edge.
        let (p,q)=if j==1 {(1,row-1)}else{(j+1,j)};
        for &i in &[0,p,q,z,z+q,z+p]{indices.push(i as u16);}
    }
    Mesh::new(vertices,indices)
}
fn deck(s:&Section)->Mesh{
    let (l,r)=widths(s);
    // Narrow strips keep the sloping deck of a bend level with its lanes.
    let strips=if s.is_ramp() {((l+r)/4.0).ceil().max(1.0) as usize}else{1};
    let across:Vec<N>=(0..=strips).map(|i|-l+(l+r)*i as N/strips as N).collect();
    sweep(&s.path,&across,&|t|height(s,t)-0.03,&|t|height(s,t)-DECK_DEPTH)
}
fn support_mesh(p:&BridgeSupport)->Mesh{
    prism(p.point-p.forward*PIER_HALF,p.point+p.forward*PIER_HALF,p.forward,PIER_HALF,PIER_HALF,p.top,0.0,p.top,0.0)
}
fn portal_walls(s:&Section)->Mesh{
    let (l,r)=widths(s);
    let wall=0.48;
    let mut mesh=sweep(&s.path,&[-l-wall,-l],&|_|0.02,&|t|height(s,t)-0.2);
    mesh+=sweep(&s.path,&[r,r+wall],&|_|0.02,&|t|height(s,t)-0.2);
    // Actual portal opening at the deep ramp end. The lintel never crosses
    // vehicle clearance: road -6m, opening top -0.5m.
    let (deep,forward)=if s.start==RoadLevel::Tunnel {(s.path.start(),s.path.start_direction())}else{(s.path.end(),s.path.end_direction())};
    let outward=if s.start==RoadLevel::Tunnel {-forward}else{forward};
    let x=deep-outward*0.25;let y=deep+outward*0.25;
    mesh+=prism(x,y,forward,l+0.5,r+0.5,0.1,-0.5,0.1,-0.5);
    mesh
}
fn terrain(plan:&GradeSeparatedRoadPlan)->Mesh{
    if plan.tunnel_approach_areas.is_empty(){return Mesh::empty();}
    let mut min=P2::new(f32::INFINITY,f32::INFINITY);let mut max=P2::new(f32::NEG_INFINITY,f32::NEG_INFINITY);
    for a in plan.tunnel_approach_areas.iter().chain(plan.tunnel_span_areas.iter()){
        for q in a.primitives.iter().flat_map(|p|p.boundary.path().points.iter()){
            min.x=min.x.min(q.x);min.y=min.y.min(q.y);max.x=max.x.max(q.x);max.y=max.y.max(q.y);
        }
    }
    let center=P2::new((min.x+max.x)/2.0,(min.y+max.y)/2.0);
    let halfx=(max.x-min.x)/2.0+30.0;let halfy=(max.y-min.y)/2.0+30.0;
    let outer=rectangle(center,V2::new(1.0,0.0),halfy,halfy,halfx,halfx);
    let mut primitives=vec![PrimitiveArea::new(outer)];
    // Ramp holes are non-overlapping by authoritative approach rejection.
    for hole in &plan.tunnel_approach_areas {for p in &hole.primitives {
        let clockwise=p.boundary.clone().to_clockwise();
        let boundary=ClosedLinePath::new(clockwise.path().reverse()).expect("tunnel approach is closed");
        primitives.push(PrimitiveArea::new(boundary));
    }}
    let area=Area::new(primitives.into());let mut mesh=Mesh::from_area(&area);
    for v in &mut mesh.vertices{v.position[2]=TERRAIN_Z;}
    mesh
}
pub(super) fn visual_meshes(plan:&GradeSeparatedRoadPlan)->VerticalVisualMeshes{
    VerticalVisualMeshes{terrain:terrain(plan),..structure_meshes(plan,&|_|true)}
}
pub(super) fn structure_meshes(plan:&GradeSeparatedRoadPlan,shown:&dyn Fn(GestureID)->bool)->VerticalVisualMeshes{
    let bridge=plan.sections.iter().filter(|s|bridge(s)&&shown(s.key.gesture)).map(deck)
        .chain(plan.supports.iter().filter(|p|shown(p.gesture)).collect::<Vec<_>>().chunks(4000).map(|group|group.iter().map(|p|support_mesh(p)).sum())).collect();
    let portals=plan.sections.iter().filter(|s|tunnel(s)&&s.is_ramp()&&shown(s.key.gesture)).map(portal_walls).collect();
    VerticalVisualMeshes{terrain:Mesh::empty(),bridge,portals}
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::tests::{road,history};
    fn covered(mesh:&Mesh,point:P2)->bool{
        mesh.indices.chunks(3).any(|t|{
            if t.len()!=3{return false;}
            let q:Vec<_>=t.iter().map(|&i|{let v=mesh.vertices[i as usize];P2::new(v.position[0],v.position[1])}).collect();
            let cross=|a:V2,b:V2|a.x*b.y-a.y*b.x;
            let c=[cross(q[1]-q[0],point-q[0]),cross(q[2]-q[1],point-q[1]),cross(q[0]-q[2],point-q[2])];
            c.iter().all(|v|*v>=-0.01)||c.iter().all(|v|*v<=0.01)
        })
    }
    #[test]fn bridge_supports_clear_ground_and_tunnel_and_terrain_has_real_approach_holes(){
        let h=history(vec![road((-180.0,0.0),(180.0,0.0),RoadVerticalProfile::Ground,1),road((0.0,-160.0),(0.0,160.0),RoadVerticalProfile::Bridge,1),road((-160.0,-160.0),(160.0,160.0),RoadVerticalProfile::Tunnel,1)]);
        let p=calculate_grade_separated_plan(&h).unwrap();assert!(p.supports.len()>3);
        for support in &p.supports{
            for ground in p.level(RoadLevel::Ground).prototypes.values().filter_map(|x|match x.kind{CBPrototypeKind::Road(RoadPrototype::PavedArea(ref a))=>Some(a),_=>None}).chain(p.tunnel_span_areas.iter()).chain(p.tunnel_approach_areas.iter()){
                assert!(!::parking::overlaps(&support.area,ground).unwrap());
            }
        }
        let v=p.visual_meshes();assert!(!v.bridge.is_empty()&&!v.portals.is_empty()&&!v.terrain.vertices.is_empty());
        assert!(v.bridge.iter().flat_map(|m|m.vertices.iter()).any(|x|x.position[2]<0.1));assert!(v.bridge.iter().flat_map(|m|m.vertices.iter()).any(|x|x.position[2]>5.4));
        assert!(v.portals.iter().flat_map(|m|m.vertices.iter()).any(|x|x.position[2]< -5.8));assert!(v.portals.iter().flat_map(|m|m.vertices.iter()).any(|x|x.position[2]>0.0));
        assert!(covered(&v.terrain,P2::new(0.0,0.0)),"actual tunnel plateau is occluded by flat terrain");
        for s in p.sections.iter().filter(|s|tunnel(s)&&s.is_ramp()){
            let middle=s.path.along(s.path.length()/2.0);assert!(!covered(&v.terrain,middle),"actual portal approach has geometry hole");
        }
    }
}
