//! Independent walking/cycling geometry and connectivity. These are never car lanes.
use compact::CVec;
use descartes::{P2, Corner, LinePath, EditArcLinePath, ResolutionStrategy, Closedness, Band, Area, AreaError};
use cb_planning::{GestureID, StepID, Prototype, PrototypeID, PlanHistory, PlanResult, VersionedGesture};
use planning::{CBGestureIntent, CBPrototypeKind};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Copy, Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Hash)]
pub enum ActivePathKind { Foot, Cycle, Shared }
impl ActivePathKind {
    pub fn width(self) -> f32 { match self { Self::Foot=>1.8, Self::Cycle=>2.6, Self::Shared=>3.5 } }
    pub fn walk(self) -> bool { self!=Self::Cycle }
    pub fn cycle(self) -> bool { self!=Self::Foot }
}
#[derive(Copy, Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub enum ActiveTravel { Walk, Bicycle }
impl ActiveTravel { pub fn accepts(self, kind: ActivePathKind) -> bool { match self { Self::Walk=>kind.walk(), Self::Bicycle=>kind.cycle() } } }
#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub struct ActivePathIntent { pub path: EditArcLinePath, pub kind: ActivePathKind }
impl ActivePathIntent {
    pub fn new(kind: ActivePathKind) -> Self { Self { path: EditArcLinePath::new(Vec::<Corner>::new(), ResolutionStrategy::AssumeSmooth, Closedness::NeverClosed), kind } }
    pub fn resolved(&self) -> Option<LinePath> {
        let line=self.path.resolve().0?.to_line_path_with_max_angle(0.12);
        if line.length()<0.5 || line.points.len()>4096 || line.points.iter().any(|p| !p.x.is_finite()||!p.y.is_finite()||p.x.abs()>1_000_000.0||p.y.abs()>1_000_000.0) { None } else { Some(line) }
    }
    pub fn area(&self) -> Option<Area> { self.resolved().map(|line| Band::new(line,self.kind.width()).as_area()) }
}
#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct ActivePathLink { pub other: GestureID, pub point: P2, pub walk: bool, pub cycle: bool }
#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub struct ActivePathPrototype {
    pub gesture: GestureID, pub kind: ActivePathKind,
    pub path: LinePath, pub area: Area, pub links: CVec<ActivePathLink>,
}
const JOIN_EPS:f32=0.15;
fn dist2(a:P2,b:P2)->f32 { let d=a-b;d.x*d.x+d.y*d.y }
fn cross(ax:f32,ay:f32,bx:f32,by:f32)->f32 { ax*by-ay*bx }
fn projected(p:P2,a:P2,b:P2)->P2 { let v=b-a; let d=p-a; let n=v.x*v.x+v.y*v.y; if n<1e-8 {a} else {a+v*((d.x*v.x+d.y*v.y)/n).max(0.0).min(1.0)} }
fn bounds(path:&LinePath)->(f32,f32,f32,f32) { path.points.iter().fold((f32::INFINITY,f32::INFINITY,f32::NEG_INFINITY,f32::NEG_INFINITY), |(x0,y0,x1,y1),p|(x0.min(p.x),y0.min(p.y),x1.max(p.x),y1.max(p.y))) }
fn join_points(a:&LinePath,b:&LinePath)->Vec<P2> {
    let (a0,a1,a2,a3)=bounds(a);let (b0,b1,b2,b3)=bounds(b);
    if a2+JOIN_EPS<b0||b2+JOIN_EPS<a0||a3+JOIN_EPS<b1||b3+JOIN_EPS<a1{return vec![];}
    let mut joins=Vec::new();
    let mut add=|p:P2|{if !joins.iter().any(|q|dist2(*q,p)<JOIN_EPS*JOIN_EPS){joins.push(p);}};
    for sa in a.points.windows(2) { for sb in b.points.windows(2) {
        if sa[0].x.max(sa[1].x)+JOIN_EPS<sb[0].x.min(sb[1].x)||sb[0].x.max(sb[1].x)+JOIN_EPS<sa[0].x.min(sa[1].x)||sa[0].y.max(sa[1].y)+JOIN_EPS<sb[0].y.min(sb[1].y)||sb[0].y.max(sb[1].y)+JOIN_EPS<sa[0].y.min(sa[1].y){continue;}
        let (p,q)=(sa[0],sb[0]);let v=sa[1]-p;let w=sb[1]-q;let d=q-p;
        let den=cross(v.x,v.y,w.x,w.y);
        if den.abs()>1e-6 {
            let t=cross(d.x,d.y,w.x,w.y)/den;let u=cross(d.x,d.y,v.x,v.y)/den;
            if t>=-1e-5&&t<=1.00001&&u>=-1e-5&&u<=1.00001 {add(p+v*t.max(0.0).min(1.0));}
        }
        // Endpoint-to-centreline contacts, including collinear touches. A
        // 15 cm numerical tolerance never auto-connects separate nearby paths.
        for &end in &[sa[0],sa[1]] {let x=projected(end,sb[0],sb[1]);if dist2(end,x)<=JOIN_EPS*JOIN_EPS {add(x);}}
        for &end in &[sb[0],sb[1]] {let x=projected(end,sa[0],sa[1]);if dist2(end,x)<=JOIN_EPS*JOIN_EPS {add(x);}}
    }}
    joins
}
pub fn network(entries:&[(GestureID,ActivePathIntent)])->Vec<ActivePathPrototype> {
    let mut paths:Vec<_>=entries.iter().filter_map(|(id,intent)| intent.resolved().map(|path|ActivePathPrototype{gesture:*id,kind:intent.kind,area:Band::new(path.clone(),intent.kind.width()).as_area(),path,links:CVec::new()})).collect();
    paths.sort_by_key(|p| p.gesture.0.to_string());
    for i in 0..paths.len() {for j in i+1..paths.len(){
        let (walk,cycle)=(paths[i].kind.walk()&&paths[j].kind.walk(),paths[i].kind.cycle()&&paths[j].kind.cycle());
        if !walk&&!cycle {continue;}
        let joins=join_points(&paths[i].path,&paths[j].path);let ai=paths[i].gesture;let bj=paths[j].gesture;
        for point in joins { paths[i].links.push(ActivePathLink{other:bj,point,walk,cycle});paths[j].links.push(ActivePathLink{other:ai,point,walk,cycle}); }
    }}
    paths
}
pub fn route(paths:&[ActivePathPrototype],from:GestureID,to:GestureID,mode:ActiveTravel)->Option<Vec<GestureID>> {
    let nodes:HashMap<_,_>=paths.iter().map(|p|(p.gesture,p)).collect();
    if !mode.accepts(nodes.get(&from)?.kind)||!mode.accepts(nodes.get(&to)?.kind){return None;}
    let mut visited=HashSet::new();let mut queue=VecDeque::new();let mut prev=HashMap::new();visited.insert(from);queue.push_back(from);
    while let Some(node)=queue.pop_front(){if node==to {let mut route=vec![to];while *route.last().unwrap()!=from{route.push(*prev.get(route.last().unwrap())?);}route.reverse();return Some(route);}
        for link in &nodes.get(&node)?.links {let permitted=match mode{ActiveTravel::Walk=>link.walk,ActiveTravel::Bicycle=>link.cycle};if permitted&&visited.insert(link.other){prev.insert(link.other,node);queue.push_back(link.other);}}
    } None
}
pub fn snap(entries:&[(GestureID,ActivePathIntent)],kind:ActivePathKind,p:P2,excluded:Option<GestureID>)->P2 {
    let mut nearest=p;let mut best=2.0f32*2.0;for (id,intent) in entries {if Some(*id)==excluded||(!kind.walk()||!intent.kind.walk())&&(!kind.cycle()||!intent.kind.cycle()){continue;}
        if let Some(line)=intent.resolved(){for s in line.points.windows(2){let q=projected(p,s[0],s[1]);let d=dist2(p,q);if d<best{best=d;nearest=q;}}}
    }nearest
}
pub fn calculate_prototypes(history:&PlanHistory<CBGestureIntent>,result:&PlanResult<CBPrototypeKind>)->Result<Vec<Prototype<CBPrototypeKind>>,AreaError>{
    let mut steps=HashMap::<GestureID,StepID>::new();let entries:Vec<_>=history.gestures.pairs().filter_map(|(id,VersionedGesture(g,step))|match g.intent{CBGestureIntent::ActivePath(ref p)=>{steps.insert(*id,*step);Some((*id,p.clone()))},_=>None}).collect();
    let planned=network(&entries);
    // No mixed-grade active path links until their actual actors/clearance exist.
    for p in &planned {
        for r in result.prototypes.values() {
            if let CBPrototypeKind::Road(::transport::transport_planning::RoadPrototype::StructureReservation(ref reserve))=r.kind {
                if ::parking::overlaps(&p.area,reserve)? {return Err(AreaError::LeftOver("Active path overlaps an experimental vertical structure".to_owned()));}
            }
        }
    }
    Ok(planned.into_iter().map(|prototype|{
        let mut neighbors:Vec<_>=prototype.links.iter().map(|l|(l.other,*steps.get(&l.other).unwrap())).collect();neighbors.sort_by_key(|(id,_)|id.0.to_string());neighbors.dedup();
        let id=PrototypeID::from_influences(("active-path",prototype.gesture,*steps.get(&prototype.gesture).unwrap(),neighbors));
        Prototype{id,representative_position:prototype.path.points[0],kind:CBPrototypeKind::ActivePath(prototype)}
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn path(kind:ActivePathKind,points:&[[f32;2]])->(GestureID,ActivePathIntent){let mut intent=ActivePathIntent::new(kind);for p in points {intent.path=intent.path.with_corner_added(true,Corner::new(P2::new(p[0],p[1]),None,None));}(GestureID::new(),intent)}
    #[test] fn routes_distinguish_foot_cycle_and_shared_actual_joins(){
        let a=path(ActivePathKind::Foot,&[[0.,0.],[20.,0.]]);let b=path(ActivePathKind::Shared,&[[10.,-10.],[10.,10.]]);let c=path(ActivePathKind::Cycle,&[[10.,10.],[30.,10.]]);let d=path(ActivePathKind::Foot,&[[20.5,0.],[30.,0.]]);
        let g=network(&[a.clone(),b.clone(),c.clone(),d.clone()]);assert_eq!(route(&g,a.0,b.0,ActiveTravel::Walk),Some(vec![a.0,b.0]));assert_eq!(route(&g,b.0,c.0,ActiveTravel::Bicycle),Some(vec![b.0,c.0]));assert!(route(&g,a.0,c.0,ActiveTravel::Walk).is_none());assert!(route(&g,a.0,c.0,ActiveTravel::Bicycle).is_none());assert!(route(&g,a.0,d.0,ActiveTravel::Walk).is_none());
    }
    #[test] fn t_junction_and_snap_are_compatible_only(){let a=path(ActivePathKind::Foot,&[[0.,0.],[20.,0.]]);let b=path(ActivePathKind::Foot,&[[10.,0.],[10.,15.]]);let g=network(&[a.clone(),b.clone()]);assert!(route(&g,a.0,b.0,ActiveTravel::Walk).is_some());assert_eq!(snap(&[a.clone()],ActivePathKind::Foot,P2::new(8.,1.),None),P2::new(8.,0.));assert_eq!(snap(&[a],ActivePathKind::Cycle,P2::new(8.,1.),None),P2::new(8.,1.));}

    #[test] fn actual_plan_prototypes_are_not_vehicle_lanes_and_erase_independently(){
        use cb_planning::{Plan,Gesture,PlanningLogic};use planning::CBPlanningLogic;
        let a=path(ActivePathKind::Foot,&[[0.,0.],[20.,0.]]);let b=path(ActivePathKind::Shared,&[[10.,0.],[10.,15.]]);
        let base=Plan::from_gestures(vec![(a.0,Gesture::new(CBGestureIntent::ActivePath(a.1))),(b.0,Gesture::new(CBGestureIntent::ActivePath(b.1)))]);
        let history=PlanHistory::new().and_then(std::iter::once(&base));let p=CBPlanningLogic::calculate_result(&history).unwrap();
        assert_eq!(p.prototypes.values().filter(|v| matches!(v.kind,CBPrototypeKind::ActivePath(_))).count(),2);
        assert_eq!(p.prototypes.values().filter(|v| matches!(v.kind,CBPrototypeKind::Road(_))).count(),0);
        let erase=Plan::from_gestures(Some((a.0,Gesture::new(CBGestureIntent::Bulldozed))));let after=CBPlanningLogic::calculate_result(&history.and_then(std::iter::once(&erase))).unwrap();
        let remaining:Vec<_>=after.prototypes.values().filter_map(|v|match v.kind{CBPrototypeKind::ActivePath(ref p)=>Some(p),_=>None}).collect();assert_eq!(remaining.len(),1);assert_eq!(remaining[0].gesture,b.0);assert!(remaining[0].links.is_empty());
    }
}

