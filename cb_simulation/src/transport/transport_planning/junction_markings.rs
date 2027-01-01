//! Visual-only boundary markings along existing native connector lanes.
//! No road footprint, construction, lane connectivity, or signal changes.
use super::{IntersectionPrototype, IntersectionConnector, LanePrototype, RoadSurface};
use descartes::{P2,V2,LinePath,ArcLinePath,WithUniqueOrthogonal};
use dimensions::{LANE_DISTANCE,LANE_MARKER_WIDTH,LANE_CONNECTION_TOLERANCE};
use michelangelo::Mesh;
use std::collections::HashMap;
use std::f32::consts::PI;

const ALIGN:f32=0.98;
const WELD_MAX:f32=0.25;
#[derive(Copy,Clone)]
struct End<'a>{ path:&'a LinePath, incoming:bool, surface:RoadSurface, connector:Option<(P2,V2)> }
impl<'a> End<'a>{
    fn point(self)->P2 {if self.incoming {self.path.end()} else {self.path.start()}}
    fn direction(self)->V2 {if self.incoming {self.path.end_direction()} else {self.path.start_direction()}}
}
/// Index real ordinary road endpoints, not inferred plan lines or grade actors.
pub(super) struct OrdinaryEnds<'a>{ bins:HashMap<(i32,i32,bool),Vec<End<'a>>> }
fn cell(p:P2)->(i32,i32){(p.x.floor() as i32,p.y.floor() as i32)}
impl<'a> OrdinaryEnds<'a>{
    pub(super) fn new(lanes:impl Iterator<Item=&'a LanePrototype>)->Self{
        let mut bins=HashMap::new();
        for lane in lanes {for incoming in [true,false].iter().cloned(){
            let end=End{path:&lane.0,incoming,surface:lane.2,connector:None};let (x,y)=cell(end.point());
            bins.entry((x,y,incoming)).or_insert_with(Vec::new).push(end);
        }} Self{bins}
    }
    fn find(&self,c:&IntersectionConnector,incoming:bool)->Option<End<'a>>{
        let (x,y)=cell(c.position);let mut found=None;
        for i in -1..=1{for j in -1..=1{if let Some(ends)=self.bins.get(&(x+i,y+j,incoming)){
            for &end in ends {if (end.point()-c.position).norm()<=LANE_CONNECTION_TOLERANCE && end.direction().dot(&c.direction)>ALIGN {
                if found.is_some(){return None;} found=Some(End{connector:Some((c.position,c.direction)),..end});
            }}
        }}} found
    }
}
struct Approach<'a>{road:i16,outward:V2,ends:Vec<End<'a>>}
fn extreme<'a>(approach:&Approach<'a>,toward:V2)->Option<(End<'a>,f32)>{
    let mut sorted=approach.ends.clone();
    sorted.sort_by(|a,b|((b.point()-P2::origin()).dot(&toward)).partial_cmp(&((a.point()-P2::origin()).dot(&toward))).unwrap_or(std::cmp::Ordering::Equal));
    let end=*sorted.first()?;
    if sorted.get(1).map(|other|(end.point()-other.point()).dot(&toward)<0.1).unwrap_or(false){return None;}
    let side=end.direction().orthogonal_right().dot(&toward);
    if side.abs()<ALIGN {None}else{Some((end,side.signum()))}
}
fn at(p:P2,d:V2,offset:f32)->P2{p+d.orthogonal_right()*offset}
/// Weld the existing native marker band to the genuine ordinary lane marker
/// endpoint cross sections. Limit corrections to sub-quarter-metre sampling
/// differences of the actual native curve; never extend to a guessed corner.
fn cross(a:V2,b:V2)->f32{a.x*b.y-a.y*b.x}
fn poly_area(p:&[P2])->f32{
    if p.len()<3{return 0.0;} let base=p[0];p[1..].windows(2).map(|w|cross(w[0]-base,w[1]-base)).sum::<f32>().abs()/2.0
}
/// Partition polygon by each triangle half-plane. Subtracting the actual native
/// pavement triangles proves coverage, not just point sampling or proximity.
fn split(poly:&[P2],a:P2,b:P2,sign:f32)->(Vec<P2>,Vec<P2>){
    let mut inside=Vec::new();let mut outside=Vec::new(); if poly.is_empty(){return(inside,outside);}
    let mut prev=*poly.last().unwrap();let mut dprev=cross(b-a,prev-a)*sign;
    for &p in poly {let d=cross(b-a,p-a)*sign;
        if (d>=0.0)!=(dprev>=0.0){let intersection=prev+(p-prev)*(dprev/(dprev-d));inside.push(intersection);outside.push(intersection);}
        if d>=0.0{inside.push(p);}else{outside.push(p);}prev=p;dprev=d;
    }(inside,outside)
}
fn triangle_points(mesh:&Mesh)->Vec<[P2;3]>{mesh.indices.chunks(3).filter_map(|i|if i.len()!=3{None}else{
    let point=|j:u16|{let v=mesh.vertices[j as usize].position;P2::new(v[0],v[1])};let tri=[point(i[0]),point(i[1]),point(i[2])];
    if poly_area(&tri)>1e-6{Some(tri)}else{None}
}).collect()}
fn covered_by_native_pavement(marker:&Mesh,path:&LinePath,from:End,to:End)->bool{
    let mut road=triangle_points(&::transport::ui::lane_mesh(path));
    road.extend(triangle_points(&::transport::ui::lane_mesh(from.path)));
    road.extend(triangle_points(&::transport::ui::lane_mesh(to.path)));
    for tri in triangle_points(marker){let mut uncovered=vec![tri.to_vec()];
        for pavement in &road{if uncovered.is_empty(){break;}
            let sign=cross(pavement[1]-pavement[0],pavement[2]-pavement[0]).signum();
            let mut remaining=Vec::new();for mut poly in uncovered{
                for i in 0..3{let(a,b)= (pavement[i],pavement[(i+1)%3]);let(inside,outside)=split(&poly,a,b,sign);
                    if poly_area(&outside)>0.000001{remaining.push(outside);}poly=inside;if poly_area(&poly)<=0.000001{break;}
                }
            }uncovered=remaining;if uncovered.len()>64{return false;}
        }
        if uncovered.iter().map(|p|poly_area(p)).sum::<f32>()>0.00005{
            #[cfg(test)] eprintln!("native pavement uncovered area {}",uncovered.iter().map(|p|poly_area(p)).sum::<f32>());
            return false;
        }
    }true
}
fn welded_marker(path:&LinePath,from:End,to:End,side:f32)->Option<Mesh>{
    if !from.incoming || to.incoming || path.length()<0.5 ||
        (path.start()-from.point()).norm()>LANE_CONNECTION_TOLERANCE ||
        (path.end()-to.point()).norm()>LANE_CONNECTION_TOLERANCE {return None;}
    // Recover precisely the biarc used by the native planner. A different
    // coarse sample is evidence of a different path, not a render opportunity.
    let (a,ad)=from.connector?;let (b,bd)=to.connector?;
    let arc=ArcLinePath::biarc(a,ad,b,bd)?;let coarse=arc.to_line_path_with_max_angle(0.6);
    if coarse.points.len()!=path.points.len()||coarse.points.iter().zip(path.points.iter()).any(|(a,b)|(*a-*b).norm()>0.0001){return None;}
    let fine=arc.to_line_path_with_max_angle(0.08);
    if fine.start_direction().dot(&from.direction())<ALIGN||fine.end_direction().dot(&to.direction())<ALIGN{return None;}
    let (left,right)=::transport::ui::marker_mesh(&fine);
    let mut mesh=if side>0.0 {right}else{left}; if mesh.indices.is_empty(){return None;}
    let mut welds=Vec::new();
    for (p,d,end) in [(fine.start(),fine.start_direction(),from),(fine.end(),fine.end_direction(),to)].iter().cloned(){
        for offset in [(LANE_DISTANCE-LANE_MARKER_WIDTH)/2.0,(LANE_DISTANCE+LANE_MARKER_WIDTH)/2.0].iter().cloned(){
            let old=at(p,d,offset*side);let new=at(end.point(),end.direction(),offset*side);
            if (old-new).norm()>WELD_MAX{return None;} welds.push((old,new));
        }
    }
    for (old,new) in welds {let mut found=false;for v in &mut mesh.vertices{
        let xy=P2::new(v.position[0],v.position[1]);
        if (xy-old).norm()<0.003 {v.position[0]=new.x;v.position[1]=new.y;found=true;}
    } if !found{return None;}}
    if mesh.vertices.iter().any(|v|v.position.iter().any(|p|!p.is_finite()))||!covered_by_native_pavement(&mesh,path,from,to){return None;}
    Some(mesh)
}
/// Only exterior corners between adjacent physical approaches of real T/X
/// intersections. A two-ended continuation is handled by the existing logic.
pub(super) fn corner_markings(join:&IntersectionPrototype,ordinary:&OrdinaryEnds)->Vec<Mesh>{
    if !join.surface.marked(){return Vec::new();}
    let mut approaches:Vec<Approach>=Vec::new();
    for (id,group,incoming) in join.incoming.pairs().map(|(id,g)|(id,g,true)).chain(join.outgoing.pairs().map(|(id,g)|(id,g,false))){
        for connector in group.iter(){
            let end=match ordinary.find(connector,incoming){Some(end) if end.surface.marked()=>end,_=>return Vec::new()};
            let outward=if incoming {-connector.direction}else{connector.direction};
            let road=id.0.abs();
            if let Some(a)=approaches.iter_mut().find(|a|a.road==road&&a.outward.dot(&outward)>ALIGN){a.ends.push(end);}else{approaches.push(Approach{road,outward,ends:vec![end]});}
        }
    }
    if approaches.len()!=3&&approaches.len()!=4{return Vec::new();}
    approaches.sort_by(|a,b|a.outward.y.atan2(a.outward.x).partial_cmp(&b.outward.y.atan2(b.outward.x)).unwrap_or(std::cmp::Ordering::Equal));
    let mut meshes=Vec::new();
    for i in 0..approaches.len(){
        let a=&approaches[i];let b=&approaches[(i+1)%approaches.len()];
        let gap=(b.outward.y.atan2(b.outward.x)-a.outward.y.atan2(a.outward.x)+2.0*PI)%(2.0*PI);
        if gap<0.35||gap>PI+0.03{continue;}
        let (ae,asign)=match extreme(a,a.outward.orthogonal_left()){Some(e)=>e,None=>continue};
        let (be,bsign)=match extreme(b,b.outward.orthogonal_right()){Some(e)=>e,None=>continue};
        if ae.incoming==be.incoming||asign!=bsign{continue;}
        let (from,to)=if ae.incoming{(ae,be)}else{(be,ae)};
        let mut matches=join.connecting_lanes.values().flat_map(|lanes|lanes.iter()).filter(|lane|lane.2.marked()&&
            (lane.0.start()-from.point()).norm()<LANE_CONNECTION_TOLERANCE&&
            (lane.0.end()-to.point()).norm()<LANE_CONNECTION_TOLERANCE);
        if let Some(lane)=matches.next(){if matches.next().is_none(){
            if let Some(mesh)=welded_marker(&lane.0,from,to,asign){meshes.push(mesh);}
        }}
    }
    meshes
}
