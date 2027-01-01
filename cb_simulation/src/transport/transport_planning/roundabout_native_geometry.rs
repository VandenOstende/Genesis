//! Native-geometry draft using the same Descartes primitives as Citybound.
//! NOT registered in CBGestureIntent, CBPrototypeKind, construction or UI.
//! `Id` is the caller's exact native PrototypeID; standalone tests use u64.
use descartes::{P2,V2,LinePath,ArcLinePath,ClosedLinePath,Area,Band,AreaEmbedding,AreaFilter,Intersect,WithUniqueOrthogonal,Segment};
use std::{collections::{BTreeMap,HashSet},hash::Hash,f32::consts::{PI,FRAC_PI_2}};
const PORTS:u8=4;
const SAMPLE:f32=0.08;
const LANE_WIDTH:f32=3.9;
const LANE_SPACING:f32=3.9*0.8*1.1;
const CONFLICT_WIDTH:f32=4.5;
const SEAM:f32=0.025;
#[derive(Copy,Clone,Debug)]
pub struct RoundaboutIntent {pub center:P2,pub radius:f32,pub rotation:f32}
#[derive(Copy,Clone,Debug,Eq,PartialEq,Ord,PartialOrd,Hash)]
pub enum RoundaboutRole {In(u8),Out(u8),EntryConnector(u8),ExitConnector(u8),ExitApproach(u8),BetweenExitEntry(u8),EnterDeparture(u8)}
impl RoundaboutRole {
    fn port(self)->u8{match self{Self::In(i)|Self::Out(i)|Self::EntryConnector(i)|Self::ExitConnector(i)|Self::ExitApproach(i)|Self::BetweenExitEntry(i)|Self::EnterDeparture(i)=>i}}
    fn next(self)->Vec<Self>{use self::RoundaboutRole::*;match self{In(i)=>vec![EntryConnector(i)],EntryConnector(i)=>vec![EnterDeparture(i)],ExitApproach(i)=>vec![ExitConnector(i),BetweenExitEntry(i)],BetweenExitEntry(i)=>vec![EnterDeparture(i)],EnterDeparture(i)=>vec![ExitApproach((i+1)%PORTS)],ExitConnector(i)=>vec![Out(i)],Out(_)=>vec![]}}
    fn ring(self)->bool{matches!(self,Self::ExitApproach(_)|Self::BetweenExitEntry(_)|Self::EnterDeparture(_))}
    fn stub(self)->bool{matches!(self,Self::In(_)|Self::Out(_))}
}
#[derive(Clone,Debug)]
pub struct BoundOrdinaryLane<Id>{pub id:Id,pub path:LinePath,pub marked_ground:bool}
#[derive(Clone,Debug)]
pub struct ArmBinding<Id>{pub incoming:BoundOrdinaryLane<Id>,pub outgoing:BoundOrdinaryLane<Id>}
#[derive(Clone,Debug)]
pub struct NativeRoundaboutLane<Id>{pub id:Id,pub role:RoundaboutRole,pub path:LinePath,pub predecessors:Vec<Id>,pub successors:Vec<Id>}
#[derive(Clone,Debug)]
pub struct ConflictInterval{pub port:u8,pub a:RoundaboutRole,pub b:RoundaboutRole,pub station_a:[f32;2],pub station_b:[f32;2],pub area_m2:f32}
#[derive(Clone,Debug)]
pub struct NativeRoundaboutGeometry<Id>{pub lanes:Vec<NativeRoundaboutLane<Id>>,pub reservations:Vec<Area>,pub same_port_conflicts:Vec<ConflictInterval>}
#[derive(Debug,Clone,PartialEq)]
pub enum Reject {InvalidIntent,InvalidExternalBinding(u8),DuplicateId,InvalidPath(RoundaboutRole),NativeSeamMismatch(RoundaboutRole,RoundaboutRole),CenterlineCross(RoundaboutRole,RoundaboutRole),ForeignArea(usize),OrdinaryArmOverlap(u8),UnsafeBandOverlap(RoundaboutRole,RoundaboutRole),NativeAreaError,UnsafeGateBuffer(u8)}
fn radial(a:f32)->V2{V2::new(a.cos(),a.sin())}
fn ring_point(i:RoundaboutIntent,a:f32)->P2{i.center+radial(a)*i.radius}
fn tangent(a:f32)->V2{radial(a).orthogonal_left()}
fn finite(p:P2)->bool{p.x.is_finite()&&p.y.is_finite()}
fn direction_ok(a:V2,b:V2)->bool{a.dot(&b)>0.995}
fn line(a:P2,b:P2)->Option<LinePath>{LinePath::new(vec![a,b].into())}
fn arc(a:P2,ad:V2,b:P2,bd:V2)->Option<LinePath>{
    let p=ArcLinePath::biarc(a,ad,b,bd)?.to_line_path_with_max_angle(SAMPLE);
    if (p.start()-a).norm()>SEAM||(p.end()-b).norm()>SEAM||!direction_ok(p.start_direction(),ad)||!direction_ok(p.end_direction(),bd)||p.length()<2.0||p.points.iter().any(|p|!finite(*p)){None}else{Some(p)}
}
fn port_angle(i:RoundaboutIntent,p:u8)->f32{i.rotation+p as f32*FRAC_PI_2}
/// Exact lane endpoints at the outside seam, prior to native ordinary-road
/// cap suppression. Caller must bind actual existing native lane prototypes.
pub fn external_seams(i:RoundaboutIntent,p:u8)->(P2,P2,V2){
    let d=radial(port_angle(i,p));let lateral=d.orthogonal_left()*LANE_SPACING/2.;let base=i.center+d*(i.radius+40.);
    (base+lateral,base-lateral,d)
}
fn path_specs<Id>(i:RoundaboutIntent,arms:&[ArmBinding<Id>;4])->Result<BTreeMap<RoundaboutRole,LinePath>,Reject>{
    use self::RoundaboutRole::*;let mut out=BTreeMap::new();
    if !finite(i.center)||!i.rotation.is_finite()||i.rotation.abs()>2.*PI||!(30.0..=45.0).contains(&i.radius){return Err(Reject::InvalidIntent);}
    for p in 0..PORTS {
        let angle=port_angle(i,p);let d=radial(angle);let left=d.orthogonal_left()*LANE_SPACING/2.;
        let (expected_in,expected_out,_)=external_seams(i,p);let b=&arms[p as usize];
        if !b.incoming.marked_ground||!b.outgoing.marked_ground||(b.incoming.path.end()-expected_in).norm()>SEAM||(b.outgoing.path.start()-expected_out).norm()>SEAM||!direction_ok(b.incoming.path.end_direction(),-d)||!direction_ok(b.outgoing.path.start_direction(),d){return Err(Reject::InvalidExternalBinding(p));}
        let in_start=b.incoming.path.end();let out_end=b.outgoing.path.start();
        let connector_base=i.center+d*(i.radius+18.);let in_connect=connector_base+left;let out_connect=connector_base-left;
        let exit_angle=angle-0.25;let entry_angle=angle+0.25;
        let exit=ring_point(i,exit_angle);let entry=ring_point(i,entry_angle);
        let prev_mid=angle-FRAC_PI_2/2.;let next_mid=angle+FRAC_PI_2/2.;
        let specs=[(In(p),line(in_start,in_connect)),(Out(p),line(out_connect,out_end)),
            (EntryConnector(p),arc(in_connect,-d,entry,tangent(entry_angle))),
            (ExitConnector(p),arc(exit,tangent(exit_angle),out_connect,d)),
            (ExitApproach(p),arc(ring_point(i,prev_mid),tangent(prev_mid),exit,tangent(exit_angle))),
            (BetweenExitEntry(p),arc(exit,tangent(exit_angle),entry,tangent(entry_angle))),
            (EnterDeparture(p),arc(entry,tangent(entry_angle),ring_point(i,next_mid),tangent(next_mid)))];
        for (role,path) in specs{let path=path.ok_or(Reject::InvalidPath(role))?;
            if role.ring()&&path.points.iter().any(|p|(((*p-i.center).norm())-i.radius).abs()>0.05){return Err(Reject::InvalidPath(role));}
            // No connector/path may enter the center island. Native centerline
            // remains on or outside ring radius, apart from chord sampling.
            if !role.ring()&&path.points.iter().any(|p|(*p-i.center).norm()<i.radius-0.05){return Err(Reject::InvalidPath(role));}
            out.insert(role,path);
        }
    }Ok(out)
}
fn bounds(a:&Area)->[f32;4]{let mut b=[f32::INFINITY,f32::INFINITY,f32::NEG_INFINITY,f32::NEG_INFINITY];for p in a.primitives.iter().flat_map(|x|x.boundary.path().points.iter()){b[0]=b[0].min(p.x);b[1]=b[1].min(p.y);b[2]=b[2].max(p.x);b[3]=b[3].max(p.y);}b}
fn overlap_areas(a:&Area,b:&Area)->Result<Vec<Area>,Reject>{
    let x=bounds(a);let y=bounds(b);if x[2]<=y[0]||y[2]<=x[0]||x[3]<=y[1]||y[3]<=x[1]{return Ok(Vec::new());}
    let mut emb=AreaEmbedding::new(30.0);emb.insert(a.clone(),0u8);emb.insert(b.clone(),1u8);
    Ok(emb.view(AreaFilter::all_of(vec![0u8,1u8])).get_areas_with_pieces().map_err(|_err|{#[cfg(test)] eprintln!("Native AreaEmbedding error {:?}",_err);Reject::NativeAreaError})?.into_iter().map(|(a,_)|a).filter(|a|a.area().abs()>0.05).collect())
}
fn station(path:&LinePath,p:P2)->Option<f32>{
    let mut best=(f32::INFINITY,0.0);
    for (segment,distances) in path.segments_with_distances(){let a=segment.start();let d=segment.direction();let station=(p-a).dot(&d).max(0.).min(segment.length());let err=(p-(a+d*station)).norm();if err<best.0{best=(err,distances[0]+station);}}
    if best.0<=CONFLICT_WIDTH{Some(best.1)}else{#[cfg(test)] eprintln!("point {:?} distance {} exceeds band, path {:?}",p,best.0,path.points);None}
}
fn stations(path:&LinePath,areas:&[Area])->Option<[f32;2]>{let mut a=f32::INFINITY;let mut b=f32::NEG_INFINITY;for p in areas.iter().flat_map(|a|a.primitives.iter()).flat_map(|p|p.boundary.path().points.iter()){let f=station(path,*p)?;a=a.min(f);b=b.max(f);}if a.is_finite()&&b.is_finite(){Some([a,b])}else{None}}
fn common_seams(a:&LinePath,b:&LinePath)->Vec<P2>{let mut p=Vec::new();for x in [a.start(),a.end()]{for y in [b.start(),b.end()]{if (x-y).norm()<=SEAM{p.push(x);}}}p}
/// Validate centerlines and actual native 4.5m overlap bands. Each meaningful
/// overlap must belong to one explicitly identified port conflict region or
/// the verified two parallel ordinary approach lanes. Other overlap is invalid.
fn validate_conflicts(paths:&BTreeMap<RoundaboutRole,LinePath>)->Result<Vec<ConflictInterval>,Reject>{
    use self::RoundaboutRole::*;let mut conflicts=Vec::new();let paths:Vec<_>=paths.iter().collect();
    let bands:Vec<_>=paths.iter().map(|(_,p)|Band::new((*p).clone(),CONFLICT_WIDTH).as_area()).collect();
    for j in 0..paths.len(){for k in j+1..paths.len(){let (ar,a)=paths[j];let(br,b)=paths[k];let seams=common_seams(a,b);
        if seams.len()>1 || (a,b).intersect().iter().any(|x|!seams.iter().any(|s|(x.position-*s).norm()<=SEAM)){return Err(Reject::CenterlineCross(*ar,*br));}
        let overlap=overlap_areas(&bands[j],&bands[k]).map_err(|e|{#[cfg(test)] eprintln!("overlap failed {:?} {:?}",ar,br);e})?;if overlap.is_empty(){continue;}
        let sa=stations(a,&overlap).ok_or_else(||{#[cfg(test)] eprintln!("station failed {:?} {:?} A",ar,br);Reject::NativeAreaError})?;let sb=stations(b,&overlap).ok_or_else(||{#[cfg(test)] eprintln!("station failed {:?} {:?} B",ar,br);Reject::NativeAreaError})?;
        let area=overlap.iter().map(|a|a.area().abs()).sum::<f32>();
        if ar.port()!=br.port(){
            // Same physical successor ring seam only; all mixed-port pavement
            // overlap beyond endpoint sampling tolerance is rejected.
            if !ar.ring()||!br.ring()||seams.len()!=1{return Err(Reject::UnsafeBandOverlap(*ar,*br));}
            let near=|p:&LinePath,s:[f32;2]|if (p.start()-seams[0]).norm()<SEAM{s[1]<=0.3}else{p.length()-s[0]<=0.3};
            if !near(a,sa)||!near(b,sb){return Err(Reject::UnsafeBandOverlap(*ar,*br));}continue;
        }
        if matches!((*ar,*br),(In(_),Out(_))|(Out(_),In(_))){
            if a.start_direction().dot(&b.start_direction())>-0.995||((a.start()-b.end()).norm()-LANE_SPACING).abs()>0.05||((a.end()-b.start()).norm()-LANE_SPACING).abs()>0.05{return Err(Reject::UnsafeBandOverlap(*ar,*br));}continue;
        }
        // Stubs must not hide an uncontrolled merge/crossing. Small boundary
        // overlap with the actual connected lane is okay. Port-side near-parallel
        // inbound/outbound clearance is handled below by the conflict gate.
        if (ar.stub()||br.stub())&&!seams.is_empty()&&sa[1]-sa[0]<0.5&&sb[1]-sb[0]<0.5{continue;}
        // Each nonparallel overlap must be explicitly reserved; use both actual
        // lane station intervals, not a visual ring. Any overlap extending into
        // the staging buffer will reject in the gate-buffer check below.
        conflicts.push(ConflictInterval{port:ar.port(),a:*ar,b:*br,station_a:sa,station_b:sb,area_m2:area});
    }}
    // Native gate must be acquired *before* any overlapping pavement. Require
    // ≥6m unconflicted staging/clearance at start of approach and at departure
    // end (has to be tested against real rear clearance before actor activation).
    for c in &conflicts {for (role,s) in [(c.a,c.station_a),(c.b,c.station_b)]{
        let p=paths.iter().find(|(r,_)|**r==role).unwrap().1;
        let unsafe_buffer=match role{ExitApproach(_)=>s[0]<6.,EnterDeparture(_)=>p.length()-s[1]<6.,In(_)=>p.length()-s[0]>0.5,Out(_)=>s[1]>0.5,_=>false};
        if unsafe_buffer{#[cfg(test)] eprintln!("unsafe buffer {:?} {:?} {:?}",c,role,s);return Err(Reject::UnsafeGateBuffer(c.port));}
    }}
    Ok(conflicts)
}
/// `id_for` must hash native gesture+step+role+all 8 actual external lane
/// bindings and intent bits. Native runtime must additionally check *both*
/// allowed-neighbor sets on every endpoint connection, and never generic
/// switch or intersection turn creation. No actor is registered here.
pub fn prepare_roundabout<Id:Copy+Eq+Hash+Debug>(i:RoundaboutIntent,arms:&[ArmBinding<Id>;4],foreign_occupied:&[Area],id_for:impl Fn(RoundaboutRole,RoundaboutIntent,&[Id;8])->Id)->Result<NativeRoundaboutGeometry<Id>,Reject>{
    use self::RoundaboutRole::*;
    let paths=path_specs(i,arms)?;
    let bindings=std::array::from_fn(|j|if j%2==0{arms[j/2].incoming.id}else{arms[j/2].outgoing.id});
    let mut seen:HashSet<Id>=bindings.iter().cloned().collect();if seen.len()!=8{return Err(Reject::DuplicateId);}
    let mut ids=BTreeMap::new();for &role in paths.keys(){let id=id_for(role,i,&bindings);if !seen.insert(id){return Err(Reject::DuplicateId);}ids.insert(role,id);}
    for (role,path) in &paths {for next in role.next(){let n=&paths[&next];if (path.end()-n.start()).norm()>SEAM||!direction_ok(path.end_direction(),n.start_direction()){return Err(Reject::NativeSeamMismatch(*role,next));}}}
    let same_port_conflicts=validate_conflicts(&paths)?;
    // Native filled island/road reservation covers center island and ring,
    // plus actual asphalt lane bands on connectors and stubs. It is not a
    // decorative road or a driveable disc. Foreign areas include existing roads,
    // grade footprint, parking/active paths, lots/structures as appropriate.
    let mut disk:Vec<P2>=(0..=96).map(|k|i.center+radial(k as f32*2.*PI/96.)*(i.radius+LANE_WIDTH/2.+0.5)).collect();disk[96]=disk[0];
    let disk=ClosedLinePath::new(LinePath::new(disk.into()).ok_or(Reject::InvalidIntent)?).ok_or(Reject::InvalidIntent)?;
    let mut reservations=vec![Area::new_simple(disk.to_clockwise())];
    reservations.extend(paths.values().map(|p|Band::new(p.clone(),LANE_WIDTH).as_area()));
    for (n,foreign) in foreign_occupied.iter().enumerate(){for r in &reservations{if !overlap_areas(r,foreign)?.is_empty(){return Err(Reject::ForeignArea(n));}}}
    for p in 0..PORTS {let arm=&arms[p as usize];for external in [&arm.incoming,&arm.outgoing]{let area=Band::new(external.path.clone(),LANE_WIDTH).as_area();
        // Exclude the other parallel stub's intentional normal lane spacing
        // only if merely touching at the expected exact outside seam. Any
        // positive overlap with reservation means native external road intrudes.
        if reservations.iter().any(|r|overlap_areas(r,&area).map(|v|!v.is_empty()).unwrap_or(true)){return Err(Reject::OrdinaryArmOverlap(p));}
    }}
    let lanes=paths.iter().map(|(role,path)|{
        let mut previous:Vec<_>=paths.keys().filter(|r|r.next().contains(role)).map(|r|ids[r]).collect();let mut next:Vec<_>=role.next().iter().map(|r|ids[r]).collect();
        if let In(p)=*role{previous.push(arms[p as usize].incoming.id);}if let Out(p)=*role{next.push(arms[p as usize].outgoing.id);}
        NativeRoundaboutLane{id:ids[role],role:*role,path:path.clone(),predecessors:previous,successors:next}
    }).collect();Ok(NativeRoundaboutGeometry{lanes,reservations,same_port_conflicts})
}
use std::fmt::Debug;

#[cfg(test)] mod tests{
    use super::*;use descartes::PointContainer;use std::collections::VecDeque;
    fn intent(r:f32,rot:f32)->RoundaboutIntent{RoundaboutIntent{center:P2::new(123.,-57.),radius:r,rotation:rot}}
    fn arms(i:RoundaboutIntent)->[ArmBinding<u64>;4]{std::array::from_fn(|p|{let (a,b,d)=external_seams(i,p as u8);ArmBinding{incoming:BoundOrdinaryLane{id:(p*2+1)as u64,path:line(a+d*50.,a).unwrap(),marked_ground:true},outgoing:BoundOrdinaryLane{id:(p*2+2)as u64,path:line(b,b+d*50.).unwrap(),marked_ground:true}}})}
    fn id(r:RoundaboutRole,_:RoundaboutIntent,b:&[u64;8])->u64{let k=match r{RoundaboutRole::In(_)=>0,RoundaboutRole::Out(_)=>1,RoundaboutRole::EntryConnector(_)=>2,RoundaboutRole::ExitConnector(_)=>3,RoundaboutRole::ExitApproach(_)=>4,RoundaboutRole::BetweenExitEntry(_)=>5,RoundaboutRole::EnterDeparture(_)=>6};100+b.iter().sum::<u64>()*100+10*r.port()as u64+k}
    #[test] fn actual_native_paths_have_exact_seams_and_directed_routes(){for r in [30.,37.,45.]{let i=intent(r,0.28);let a=arms(i);let plan=prepare_roundabout(i,&a,&[],id).unwrap();assert_eq!(plan.lanes.len(),28);assert!(!plan.same_port_conflicts.is_empty());assert!(plan.reservations[0].contains(i.center));let by_id:BTreeMap<_,_>=plan.lanes.iter().map(|l|(l.id,l)).collect();
        for lane in &plan.lanes{for succ in &lane.successors{if let Some(n)=by_id.get(succ){assert!(n.predecessors.contains(&lane.id));assert!((lane.path.end()-n.path.start()).norm()<SEAM);}}}
        for start in 0..4{for end in 0..4{let first=plan.lanes.iter().find(|l|l.role==RoundaboutRole::In(start)).unwrap();let target=a[end as usize].outgoing.id;let mut q=VecDeque::from([vec![first.id]]);let mut seen=HashSet::new();let mut found=None;while let Some(p)=q.pop_front(){let last=*p.last().unwrap();if !seen.insert(last){continue;}if last==target{found=Some(p);break;}if let Some(l)=by_id.get(&last){for &n in &l.successors{let mut p=p.clone();p.push(n);q.push_back(p);}}}let p=found.unwrap();let exits:Vec<_>=p.iter().filter_map(|id|match by_id.get(id).map(|l|l.role){Some(RoundaboutRole::ExitApproach(port))=>Some(port),_=>None}).collect();let loops=if start==end{4}else{(4+end-start)%4};assert_eq!(exits.len(),loops as usize);for(j,port)in exits.iter().enumerate(){assert_eq!(*port,(start+j as u8+1)%4);}}}
    }}
    #[test] fn rejects_binding_id_and_occupied_area(){let i=intent(37.,0.);let mut a=arms(i);a[1].incoming.marked_ground=false;assert_eq!(prepare_roundabout(i,&a,&[],id).unwrap_err(),Reject::InvalidExternalBinding(1));let mut a=arms(i);a[1].incoming.id=a[0].outgoing.id;assert_eq!(prepare_roundabout(i,&a,&[],id).unwrap_err(),Reject::DuplicateId);let a=arms(i);let p=Band::new(line(i.center+V2::new(-100.,0.),i.center+V2::new(100.,0.)).unwrap(),3.9).as_area();assert_eq!(prepare_roundabout(i,&a,&[p],id).unwrap_err(),Reject::ForeignArea(0));}
    #[test] fn real_overlap_station_bounds_and_rotations(){for rot in [0.,0.28,0.75,1.2]{let i=intent(37.,rot);let a=arms(i);let plan=prepare_roundabout(i,&a,&[],id).unwrap();for port in 0..4{let c:Vec<_>=plan.same_port_conflicts.iter().filter(|c|c.port==port).collect();assert!(c.iter().any(|c|matches!((c.a,c.b),(RoundaboutRole::EntryConnector(_),RoundaboutRole::BetweenExitEntry(_))|(RoundaboutRole::BetweenExitEntry(_),RoundaboutRole::EntryConnector(_)))));assert!(c.iter().any(|c|matches!((c.a,c.b),(RoundaboutRole::ExitConnector(_),RoundaboutRole::BetweenExitEntry(_))|(RoundaboutRole::BetweenExitEntry(_),RoundaboutRole::ExitConnector(_)))));if rot==0.&&port==0{for x in &c{eprintln!("native conflict station {:?}",x);}}}}
    }
    #[test] fn malformed_native_arm_seams_and_far_foreign_area(){let i=intent(37.,0.);let mut a=arms(i);let (p,_,d)=external_seams(i,2);a[2].incoming.path=line(p+d*50.+V2::new(1.,0.),p+V2::new(1.,0.)).unwrap();assert_eq!(prepare_roundabout(i,&a,&[],id).unwrap_err(),Reject::InvalidExternalBinding(2));let mut a=arms(i);a[2].incoming.path=line(p,p+d*50.).unwrap();assert_eq!(prepare_roundabout(i,&a,&[],id).unwrap_err(),Reject::InvalidExternalBinding(2));let a=arms(i);let p=Band::new(line(i.center+V2::new(150.,150.),i.center+V2::new(170.,150.)).unwrap(),3.9).as_area();assert!(prepare_roundabout(i,&a,&[p],id).is_ok());}
    #[test] fn changed_exact_external_binding_rekeys_every_lane(){let i=intent(37.,0.);let mut a=arms(i);let before=prepare_roundabout(i,&a,&[],id).unwrap();a[1].incoming.id=59;let after=prepare_roundabout(i,&a,&[],id).unwrap();assert!(before.lanes.iter().all(|l|after.lanes.iter().all(|n|n.id!=l.id)));}
}
