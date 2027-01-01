//! Weighted, physical active-travel routing. Never inserts motor-lane edges.
use compact::CVec;
use descartes::{Area, LinePath, P2, PointContainer};
use ordered_float::OrderedFloat;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use super::active_path::{ActivePathPrototype, ActiveTravel};
use super::crossings::Crossing;
use cb_planning::GestureID;

const EPS: f32=0.0001;
pub(super) const ROAD_CLEARANCE: f32=0.35;
const JOIN_EPS: f32=0.15;

#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub struct ActiveRoute {
    pub points: CVec<P2>,
    pub distance: f32,
    pub mode: ActiveTravel,
    pub from_site:Option<::land_use::buildings::BuildingID>,
    pub to_site:Option<::land_use::buildings::BuildingID>,
}
impl ActiveRoute {
    /// A zero-duration quote is not a movement route and must never render.
    pub fn stationary()->Self{Self{points:CVec::new(),distance:0.0,mode:ActiveTravel::Walk,from_site:None,to_site:None}}
    pub fn speed(&self)->f32 { match self.mode { ActiveTravel::Walk=>1.4, ActiveTravel::Bicycle=>4.2 } }
    pub fn seconds(&self)->f32 { self.distance/self.speed() }
    pub fn pose(&self, distance:f32)->Option<(P2,[f32;2])> {
        let mut d=distance.max(0.0).min(self.distance);
        for p in self.points.windows(2) { let delta=p[1]-p[0];let len=norm(delta.x,delta.y);if len<EPS{continue;}
            if d<=len {return Some((p[0]+delta*(d/len),[delta.x/len,delta.y/len]));}d-=len;
        }
        let p=self.points.last().cloned()?;Some((p,[1.0,0.0]))
    }
}
fn norm(x:f32,y:f32)->f32{(x*x+y*y).sqrt()}
pub(super) fn distance(a:P2,b:P2)->f32 {let d=b-a;norm(d.x,d.y)}
pub(super) fn cross(ax:f32,ay:f32,bx:f32,by:f32)->f32{ax*by-ay*bx}
fn position_valid(p:P2)->bool{p.x.is_finite()&&p.y.is_finite()&&p.x.abs()<=1_000_000.0&&p.y.abs()<=1_000_000.0}
pub(super) fn projection(p:P2,a:P2,b:P2)->(P2,f32){let v=b-a;let n=v.x*v.x+v.y*v.y;if n<EPS*EPS{return(a,0.0);}let d=p-a;let t=((d.x*v.x+d.y*v.y)/n).max(0.0).min(1.0);(a+v*t,t)}
/// All parametric intersections along a-b, including collinear touches.
pub(super) fn crossings(a:P2,b:P2,c:P2,d:P2)->Vec<f32>{
    let v=b-a;let w=d-c;let q=c-a;let den=cross(v.x,v.y,w.x,w.y);
    if den.abs()>EPS {let t=cross(q.x,q.y,w.x,w.y)/den;let u=cross(q.x,q.y,v.x,v.y)/den;
        if t>=-EPS&&t<=1.0+EPS&&u>=-EPS&&u<=1.0+EPS{return vec![t.max(0.0).min(1.0)];}return vec![];}
    if cross(q.x,q.y,v.x,v.y).abs()>EPS{return vec![];}
    let n=v.x*v.x+v.y*v.y;if n<EPS*EPS{return if distance(a,projection(a,c,d).0)<EPS{vec![0.0]}else{vec![]};}
    let r=d-a;let t=(q.x*v.x+q.y*v.y)/n;let u=(r.x*v.x+r.y*v.y)/n;let low=t.min(u).max(0.0);let high=t.max(u).min(1.0);
    if low<=high+EPS{vec![low,high]}else{vec![]}
}
pub(super) fn boundary_segments<'a>(area:&'a Area)->impl Iterator<Item=(P2,P2)>+'a{area.primitives.iter().flat_map(|p|p.boundary.path().points.windows(2).map(|w|(w[0],w[1])))}
/// Touching the roadway is blocked everywhere except along a real crossing,
/// where cars wait for people. Never infer safety from colour.
fn clear(a:P2,b:P2,blockers:&[Area])->bool {
    blockers.iter().all(|area| !area.contains(a)&&!area.contains(b)&&!area.contains(a+(b-a)*0.5)&&boundary_segments(area).all(|(c,d)|crossings(a,b,c,d).is_empty()))
}
pub(super) struct Polyline<'a>{id:GestureID,pub(super) path:&'a LinePath,pub(super) offsets:Vec<f32>,nodes:Vec<usize>}
impl<'a> Polyline<'a>{
    pub(super) fn new(p:&'a ActivePathPrototype)->Self{let mut offsets=vec![0.0];for w in p.path.points.windows(2){offsets.push(offsets.last().unwrap()+distance(w[0],w[1]));}Self{id:p.gesture,path:&p.path,offsets,nodes:vec![]}}
    pub(super) fn nearest(&self,p:P2)->(f32,P2,f32){let mut best=(0.0,self.path.points[0],distance(p,self.path.points[0]));for (i,w) in self.path.points.windows(2).enumerate(){let(q,t)=projection(p,w[0],w[1]);let d=distance(p,q);if d<best.2-EPS{best=(self.offsets[i]+t*(self.offsets[i+1]-self.offsets[i]),q,d);}}best}
    pub(super) fn point(&self,offset:f32)->P2{let length=*self.offsets.last().unwrap();let at=offset.max(0.0).min(length);for(i,w)in self.offsets.windows(2).enumerate(){if at<=w[1]+EPS{let len=w[1]-w[0];return if len<EPS{self.path.points[i]}else{self.path.points[i]+(self.path.points[i+1]-self.path.points[i])*((at-w[0])/len).max(0.0).min(1.0)};}}*self.path.points.last().unwrap()}
}
#[derive(Clone)]
struct Edge{to:usize,length:f32}
fn add_edge(edges:&mut [Vec<Edge>],points:&[P2],a:usize,b:usize){if a==b{return;}let len=distance(points[a],points[b]);edges[a].push(Edge{to:b,length:len});edges[b].push(Edge{to:a,length:len});}
fn event_at(events:&[f32],offset:f32)->Option<usize>{events.iter().position(|v|(*v-offset).abs()<EPS*2.0)}

/// Inputs are actual committed native path prototypes, road paved areas and
/// physical access points. Access edges can only be short and unobstructed.
/// Both directions are permitted on active paths; motor lanes never participate.
pub fn plan_route(paths:&[ActivePathPrototype],blockers:&[Area],source:P2,destination:P2,mode:ActiveTravel,max_access:f32)->Option<ActiveRoute>{
    plan_route_impl(paths,blockers,&[],source,destination,mode,max_access,false)
}
fn plan_route_impl(paths:&[ActivePathPrototype],blockers:&[Area],over_roads:&[Crossing],source:P2,destination:P2,mode:ActiveTravel,max_access:f32,frontage_only:bool)->Option<ActiveRoute>{
    if distance(source,destination)<EPS||!position_valid(source)||!position_valid(destination)||!max_access.is_finite()||max_access<0.0||max_access>30.0{return None;}
    let mut eligible:Vec<_>=paths.iter().filter(|p|mode.accepts(p.kind)).collect();eligible.sort_by_key(|p|p.gesture.0.to_string());
    let mut lines:Vec<_>=eligible.iter().map(|p|Polyline::new(p)).collect();
    let mut events:Vec<Vec<f32>>=lines.iter().map(|p|p.offsets.clone()).collect();
    let mut joins=Vec::new();let mut accesses=Vec::new();
    for (i,p) in eligible.iter().enumerate(){
        for link in &p.links{let permitted=match mode{ActiveTravel::Walk=>link.walk,ActiveTravel::Bicycle=>link.cycle};if !permitted{continue;}
            if let Some(j)=lines.iter().position(|l|l.id==link.other){if j<=i{continue;}let(a,pa,da)=lines[i].nearest(link.point);let(b,pb,db)=lines[j].nearest(link.point);
                if da<=JOIN_EPS+EPS&&db<=JOIN_EPS+EPS&&distance(pa,pb)<=JOIN_EPS*2.0+EPS&&clear(pa,pb,blockers){events[i].push(a);events[j].push(b);joins.push((i,a,j,b));}
            }
        }
        for(end,p)in [(0,source),(1,destination)].iter().cloned(){let(off,q,d)=lines[i].nearest(p);let limit=if frontage_only{max_access.min(eligible[i].kind.width()*0.5+0.20)}else{max_access};if d<=limit+EPS&&clear(p,q,blockers){events[i].push(off);accesses.push((end,i,off));}}
        for c in over_roads.iter().filter(|c|c.gesture==lines[i].id){events[i].extend([c.from,c.to].iter().cloned());}
        // Split at exact road boundaries and a small setback, allowing safe
        // same-side portions of a long path to remain usable.
        for (k,w) in lines[i].path.points.windows(2).enumerate(){let len=lines[i].offsets[k+1]-lines[i].offsets[k];for area in blockers{for(c,d)in boundary_segments(area){for t in crossings(w[0],w[1],c,d){let o=lines[i].offsets[k]+len*t;let max=*lines[i].offsets.last().unwrap();events[i].extend([o,(o-ROAD_CLEARANCE).max(0.0),(o+ROAD_CLEARANCE).min(max)].iter().cloned());}}}}
    }
    let mut points=vec![source,destination];
    for (i,event) in events.iter_mut().enumerate(){event.sort_by_key(|x|OrderedFloat(*x));event.dedup_by(|a,b|(*a-*b).abs()<EPS);for &o in event.iter(){lines[i].nodes.push(points.len());points.push(lines[i].point(o));}}
    let mut edges=vec![Vec::<Edge>::new();points.len()];
    for (line,event) in lines.iter().zip(&events){for (pair,at) in line.nodes.windows(2).zip(event.windows(2)){if clear(points[pair[0]],points[pair[1]],blockers)||over_roads.iter().any(|c|c.gesture==line.id&&c.contains(at[0])&&c.contains(at[1])){add_edge(&mut edges,&points,pair[0],pair[1]);}}}
    for(i,a,j,b)in joins{let a=lines[i].nodes[event_at(&events[i],a)?];let b=lines[j].nodes[event_at(&events[j],b)?];add_edge(&mut edges,&points,a,b);}
    for(end,i,o)in accesses{let target=lines[i].nodes[event_at(&events[i],o)?];add_edge(&mut edges,&points,end,target);}
    let mut best=vec![f32::INFINITY;points.len()];let mut prev=vec![None;points.len()];let mut queue=BinaryHeap::new();best[0]=0.0;queue.push(Reverse((OrderedFloat(0.0),0usize)));
    while let Some(Reverse((cost,node)))=queue.pop(){if cost.0>best[node]+EPS{continue;}if node==1{break;}for edge in &edges[node]{let next=cost.0+edge.length;if next+EPS<best[edge.to]{best[edge.to]=next;prev[edge.to]=Some(node);queue.push(Reverse((OrderedFloat(next),edge.to)));}}}
    if !best[1].is_finite(){return None;}
    let mut result=vec![points[1]];let mut node=1;while node!=0{node=prev[node]?;if distance(*result.last().unwrap(),points[node])>EPS{result.push(points[node]);}}result.reverse();
    if result.len()<2||best[1]<EPS{return None;}Some(ActiveRoute{points:result.into(),distance:best[1],mode,from_site:None,to_site:None})
}

/// A local building's actual lot boundary. Gates are derived where that lot
/// touches an eligible active path band; not arbitrary nearby coordinates.
#[derive(Compact, Clone, Debug)]
pub struct ActiveAccess { pub building: ::land_use::buildings::BuildingID, pub lot: Area }

fn frontage_points(paths:&[ActivePathPrototype],blockers:&[Area],access:&ActiveAccess,mode:ActiveTravel)->Vec<P2>{
    let mut candidates=Vec::<(f32,P2)>::new();
    let mut sx=0.0;let mut sy=0.0;let mut n=0.0;
    for (a,_) in boundary_segments(&access.lot){sx+=a.x;sy+=a.y;n+=1.0;}
    if n==0.0{return Vec::new();}let centre=P2::new(sx/n,sy/n);
    for path in paths.iter().filter(|p|mode.accepts(p.kind)){
        let line=Polyline::new(path);let max=path.kind.width()*0.5+0.20;
        let mut nearest=None::<(f32,P2)>;
        for (a,b) in boundary_segments(&access.lot){
            // Lot corners, midpoint, and projection of every native path vertex
            // onto the real lot side. The access connector must lie inside or
            // touch the active-path band, not cross arbitrary neighbouring land.
            let mut gates=vec![a+(b-a)*0.5,a,b,projection(centre,a,b).0];
            gates.extend(path.path.points.iter().map(|p|projection(*p,a,b).0));
            for gate in gates{let(_,q,d)=line.nearest(gate);if d>max||!clear(gate,q,blockers){continue;}
                if nearest.map_or(true,|(old,point)|d<old-EPS||((d-old).abs()<EPS&&distance(gate,centre)<distance(point,centre)-EPS)){nearest=Some((d,gate));}
            }
        }
        if let Some(candidate)=nearest{candidates.push(candidate);}
    }
    candidates.sort_by_key(|(d,p)|(OrderedFloat(*d),OrderedFloat(p.x),OrderedFloat(p.y)));
    candidates.dedup_by(|a,b|distance(a.1,b.1)<0.05);
    candidates.into_iter().take(6).map(|(_,gate)|gate).collect()
}

/// Routes begin/end at physically adjacent building lot gates. A route is
/// never offered merely because a house centre is near a line.
pub fn plan_building_route(paths:&[ActivePathPrototype],blockers:&[Area],over_roads:&[Crossing],source:&ActiveAccess,destination:&ActiveAccess,mode:ActiveTravel)->Option<ActiveRoute>{
    if source.building==destination.building{return None;}
    let sources=frontage_points(paths,blockers,source,mode);let destinations=frontage_points(paths,blockers,destination,mode);
    let mut best=None::<ActiveRoute>;
    for &a in &sources{for &b in &destinations{if let Some(route)=plan_route_impl(paths,blockers,over_roads,a,b,mode,1.95,true){if best.as_ref().map_or(true,|old|route.distance<old.distance-EPS){best=Some(route);}}}}
    best.map(|mut route|{route.from_site=Some(source.building);route.to_site=Some(destination.building);route})
}

/// When native geometry changes mid-trip, check every remaining segment still
/// belongs to some compatible path band and remains free of all road blockers.
/// A failed check ends the genuine trip as RouteForgotten; no teleportation.
pub fn route_still_safe(route:&ActiveRoute,travelled:f32,paths:&[ActivePathPrototype],blockers:&[Area],over_roads:&[Crossing])->bool{
    let over=route_crossings(route,paths,over_roads);let mut along=0.0;
    for pair in route.points.windows(2){let length=distance(pair[0],pair[1]);let before=along;along+=length;if along<travelled-EPS||length<EPS{continue;}
        let a=pair[0]+(pair[1]-pair[0])*((travelled-before)/length).max(0.0).min(1.0);let b=pair[1];if !clear(a,b,blockers)&&!over.iter().any(|(from,to,_)|before>=from-0.01&&along<=to+0.01){return false;}
        // Sample at <=0.2m across the remaining segment; route vertices were
        // generated from exact native centreline segments and tiny gates.
        let steps=(distance(a,b)/0.2).ceil().max(1.0) as usize;
        for i in 0..=steps{let p=a+(b-a)*(i as f32/steps as f32);if !paths.iter().filter(|v|route.mode.accepts(v.kind)).any(|path|Polyline::new(path).nearest(p).2<=path.kind.width()*0.5+0.20+EPS){return false;}}
    }
    true
}

/// Where this route passes over crossings, as distances along the route.
pub fn route_crossings(route:&ActiveRoute,paths:&[ActivePathPrototype],over_roads:&[Crossing])->Vec<(f32,f32,u64)>{
    let mut found=Vec::<(f32,f32,u64)>::new();
    for c in over_roads{for path in paths.iter().filter(|p|p.gesture==c.gesture&&route.mode.accepts(p.kind)){
        let line=Polyline::new(path);let on=|p:P2|{let(offset,_,d)=line.nearest(p);d<0.02&&c.contains(offset)};
        let mut along=0.0;let mut span=None::<(f32,f32)>;
        for w in route.points.windows(2){let next=along+distance(w[0],w[1]);if on(w[0])&&on(w[1]){span=Some((span.map_or(along,|s|s.0),next));}along=next;}
        if let Some((from,to))=span{if to-from>0.1{found.push((from,to,c.id));}}
    }}
    found.sort_by_key(|c|OrderedFloat(c.0));found
}

#[cfg(test)]
mod tests{
    use super::*;use kay::{RawID,TypedID};use ::land_use::buildings::BuildingID;use descartes::{Corner,ClosedLinePath};use super::super::active_path::{network,ActivePathIntent,ActivePathKind};
    fn path(kind:ActivePathKind,p:&[[f32;2]])->(GestureID,ActivePathIntent){let mut i=ActivePathIntent::new(kind);for p in p{i.path=i.path.with_corner_added(true,Corner::new(P2::new(p[0],p[1]),None,None));}(GestureID::new(),i)}
    fn p(x:f32,y:f32)->P2{P2::new(x,y)}
    fn building(n:u32)->BuildingID{BuildingID::from_raw(format!("1_{:X}.0@0",n).parse::<RawID>().unwrap())}
    fn rectangle(x:f32,y:f32,w:f32,h:f32)->Area{Area::new_simple(ClosedLinePath::new(LinePath::new(vec![p(x,y),p(x+w,y),p(x+w,y+h),p(x,y+h),p(x,y)].into()).unwrap()).unwrap().to_clockwise())}
    #[test]fn weighted_shortest_uses_offsets_and_exact_physical_distance(){let a=path(ActivePathKind::Shared,&[[0.,0.],[90.,0.]]);let b=path(ActivePathKind::Shared,&[[0.,0.],[0.,60.],[90.,60.],[90.,0.]]);let g=network(&[a,b]);let r=plan_route(&g,&[],p(10.,0.),p(80.,0.),ActiveTravel::Walk,0.01).unwrap();assert!((r.distance-70.).abs()<0.01);assert_eq!(r.points.first(),Some(&p(10.,0.)));assert_eq!(r.points.last(),Some(&p(80.,0.)));assert!((r.seconds()-50.).abs()<0.01);let pose=r.pose(20.).unwrap();assert_eq!(pose.0,p(30.,0.));assert_eq!(pose.1,[1.,0.]);}
    #[test]fn actual_t_join_respects_mode_and_length(){let a=path(ActivePathKind::Foot,&[[0.,0.],[20.,0.]]);let b=path(ActivePathKind::Shared,&[[10.,0.],[10.,20.]]);let c=path(ActivePathKind::Cycle,&[[10.,20.],[30.,20.]]);let g=network(&[a,b,c]);let r=plan_route(&g,&[],p(2.,0.),p(10.,15.),ActiveTravel::Walk,0.01).unwrap();assert!((r.distance-23.).abs()<0.01);assert!(plan_route(&g,&[],p(2.,0.),p(25.,20.),ActiveTravel::Walk,0.01).is_none());let r=plan_route(&g,&[],p(10.,5.),p(25.,20.),ActiveTravel::Bicycle,0.01).unwrap();assert!((r.distance-30.).abs()<0.01);}
    #[test]fn actual_road_crossing_is_blocked_but_same_side_stays_usable(){let a=path(ActivePathKind::Shared,&[[0.,0.],[100.,0.]]);let g=network(&[a]);let road=rectangle(45.,-10.,10.,20.);assert!(plan_route(&g,&[road.clone()],p(10.,0.),p(90.,0.),ActiveTravel::Walk,0.01).is_none());let r=plan_route(&g,&[road.clone()],p(10.,0.),p(40.,0.),ActiveTravel::Bicycle,0.01).unwrap();assert!((r.distance-30.).abs()<0.01);assert!(plan_route(&g,&[road],p(90.,0.),p(60.,0.),ActiveTravel::Walk,0.01).is_some());}
    #[test]fn actual_building_edge_gates_only(){let a=path(ActivePathKind::Shared,&[[0.,0.],[100.,0.]]);let g=network(&[a]);let source=ActiveAccess{building:building(1),lot:rectangle(8.,1.75,4.,8.)};let dest=ActiveAccess{building:building(2),lot:rectangle(48.,1.75,4.,8.)};let r=plan_building_route(&g,&[],&[],&source,&dest,ActiveTravel::Walk).unwrap();assert_eq!(r.points.first().unwrap().y,1.75);assert_eq!(r.points.last().unwrap().y,1.75);assert_eq!(r.from_site,Some(source.building));assert_eq!(r.to_site,Some(dest.building));assert!(r.distance>30.&&r.distance<50.);let remote=ActiveAccess{building:building(3),lot:rectangle(48.,6.,4.,8.)};assert!(plan_building_route(&g,&[],&[],&source,&remote,ActiveTravel::Walk).is_none());assert!(route_still_safe(&r,0.,&g,&[],&[]));assert!(!route_still_safe(&r,0.,&[],&[],&[]));}
    #[test]fn same_physical_building_and_identical_gate_never_create_out_and_back_agents(){let a=path(ActivePathKind::Shared,&[[0.,0.],[100.,0.]]);let g=network(&[a]);let home=ActiveAccess{building:building(1),lot:rectangle(8.,1.75,4.,8.)};assert!(plan_building_route(&g,&[],&[],&home,&home,ActiveTravel::Walk).is_none());assert!(plan_route(&g,&[],p(10.,1.75),p(10.,1.75),ActiveTravel::Walk,1.95).is_none());let adjacent=ActiveAccess{building:building(2),lot:rectangle(12.,1.75,4.,8.)};let r=plan_building_route(&g,&[],&[],&home,&adjacent,ActiveTravel::Walk).unwrap();assert!(r.distance>3.5);assert!(distance(*r.points.first().unwrap(),*r.points.last().unwrap())>1.0);assert!(ActiveRoute::stationary().pose(0.0).is_none());}
    #[test]fn road_blockers_come_from_actual_native_plan(){use cb_planning::{Plan,Gesture,PlanningLogic,PlanHistory};use planning::{CBPlanningLogic,CBGestureIntent,CBPrototypeKind};use super::super::transport_planning::{RoadIntent,RoadLaneConfig,RoadSurface,RoadPrototype};let active=path(ActivePathKind::Shared,&[[-50.,0.],[50.,0.]]);let road=RoadIntent::new(vec![Corner::new(p(0.,-50.),None,None),Corner::new(p(0.,50.),None,None)],RoadLaneConfig::bounded(1,1,RoadSurface::Asphalt));let plan=Plan::from_gestures(vec![(active.0,Gesture::new(CBGestureIntent::ActivePath(active.1))),(GestureID::new(),Gesture::new(CBGestureIntent::Road(road)))]);let result=CBPlanningLogic::calculate_result(&PlanHistory::new().and_then(std::iter::once(&plan))).unwrap();let paths=result.prototypes.values().filter_map(|p|match p.kind{CBPrototypeKind::ActivePath(ref p)=>Some(p.clone()),_=>None}).collect::<Vec<_>>();let blockers=result.prototypes.values().filter_map(|p|match p.kind{CBPrototypeKind::Road(RoadPrototype::PavedArea(ref a))=>Some(a.clone()),_=>None}).collect::<Vec<_>>();assert_eq!(paths.len(),1);assert_eq!(blockers.len(),1);assert!(plan_route(&paths,&blockers,p(-40.,0.),p(40.,0.),ActiveTravel::Walk,0.01).is_none());assert!(plan_route(&paths,&blockers,p(-40.,0.),p(-20.,0.),ActiveTravel::Bicycle,0.01).is_some());}
    #[test]fn actual_parking_lot_and_apron_block_active_travel(){
        use parking::{layout,ParkingIntent};
        let lot=ParkingIntent{corners:vec![p(0.,0.),p(20.,0.),p(20.,30.),p(0.,30.)].into()};
        let park=layout(&lot,&[(rectangle(-5.,-8.,30.,7.5),rectangle(-5.,-7.,30.,4.))]).unwrap();
        assert!(park.connected);assert_eq!(park.apron.len(),1);
        let blockers=std::iter::once(park.area.clone()).chain(park.apron.iter().cloned()).collect::<Vec<_>>();
        let g=network(&[path(ActivePathKind::Shared,&[[-20.,15.],[40.,15.]]),path(ActivePathKind::Shared,&[[-20.,-1.],[40.,-1.]])]);
        assert!(plan_route(&g,&blockers,p(-15.,15.),p(35.,15.),ActiveTravel::Walk,0.01).is_none());
        assert!(plan_route(&g,&blockers,p(-15.,-1.),p(35.,-1.),ActiveTravel::Bicycle,0.01).is_none());
        assert!(plan_route(&g,&blockers,p(-15.,15.),p(-3.,15.),ActiveTravel::Walk,0.01).is_some());
        assert!(plan_route(&g,&[park.area],p(-15.,-1.),p(35.,-1.),ActiveTravel::Bicycle,0.01).is_some());
    }
    #[test]fn short_access_requires_clear_physical_connector_and_no_teleport(){let a=path(ActivePathKind::Shared,&[[0.,0.],[100.,0.]]);let g=network(&[a]);let r=plan_route(&g,&[],p(10.,2.),p(50.,2.),ActiveTravel::Walk,2.1).unwrap();assert!((r.distance-44.).abs()<0.01);assert!(plan_route(&g,&[],p(10.,2.),p(50.,2.),ActiveTravel::Walk,1.9).is_none());let obstacle=rectangle(9.5,0.5,1.0,1.0);assert!(plan_route(&g,&[obstacle],p(10.,2.),p(50.,2.),ActiveTravel::Walk,2.1).is_none());}
}
