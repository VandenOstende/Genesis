use compact::CVec;
use descartes::{P2,V2,Area,LinePath,ClosedLinePath,AreaError,AreaEmbedding,AreaFilter,PointContainer,Band};
use cb_planning::{PlanHistory, PlanResult, Prototype, VersionedGesture, GestureID};
use planning::{CBGestureIntent,CBPrototypeKind};
use transport::transport_planning::RoadPrototype;

#[derive(Compact,Clone,Debug,Serialize,Deserialize)]
pub struct ParkingIntent { pub corners: CVec<P2> }

#[derive(Compact,Clone,Debug,Serialize,Deserialize)]
pub struct ParkingBay { pub corners: [P2;4] }

#[derive(Compact,Clone,Debug,Serialize,Deserialize)]
pub struct ParkingPrototype {
    pub area: Area,
    pub bays: CVec<ParkingBay>,
    pub apron: CVec<Area>,
    // Physical connection to road frontage, not yet a vehicle-routing link.
    pub connected: bool,
    pub entrance: [P2;2],
    pub facility_key: Option<GestureID>,
    pub access_point: Option<P2>,
}

fn cross(a:V2,b:V2)->f32 { a.x*b.y-a.y*b.x }
pub fn parking_area(intent:&ParkingIntent)->Option<Area> {
    let points=&intent.corners;
    if points.len()<3 || points.len()>32 || points.iter().any(|p| !p.x.is_finite()||!p.y.is_finite()) {return None;}
    if points.iter().any(|p| (p-points[0]).norm()>400.0) {return None;}
    for i in 0..points.len(){
        for j in i+1..points.len(){ if (points[i]-points[j]).norm()<0.2 {return None;} }
    }
    // Require a simple convex site. This makes containment of every corner
    // sufficient to keep each entire parking bay and driving aisle inside.
    let mut sign=0.0f32;
    for i in 0..points.len(){
        let a=points[i];let b=points[(i+1)%points.len()];
        for &p in points.iter(){
            let c=cross(b-a,p-a);
            if c.abs()>0.01 { if sign==0.0 {sign=c.signum();} else if c.signum()!=sign {return None;} }
        }
    }
    if sign==0.0 {return None;}
    let mut closed:Vec<P2>=points.iter().cloned().collect();closed.push(points[0]);
    let area=Area::new_simple(ClosedLinePath::new(LinePath::new(closed.into())?)?.to_clockwise());
    if area.area().abs()<40.0 {None}else{Some(area)}
}

fn bounds(area:&Area)->(f32,f32,f32,f32){
    let mut b=(f32::INFINITY,f32::INFINITY,f32::NEG_INFINITY,f32::NEG_INFINITY);
    for p in &area.primitives {for v in &p.boundary.path().points {b.0=b.0.min(v.x);b.1=b.1.min(v.y);b.2=b.2.max(v.x);b.3=b.3.max(v.y);}}
    b
}
pub fn overlaps(a:&Area,b:&Area)->Result<bool,AreaError>{
    let x=bounds(a);let y=bounds(b);
    if x.2<=y.0||y.2<=x.0||x.3<=y.1||y.3<=x.1 {return Ok(false);}
    let mut embedding=AreaEmbedding::new(30.0);
    embedding.insert(a.clone(),0u8);embedding.insert(b.clone(),1u8);
    let common=embedding.view(AreaFilter::all_of(vec![0u8,1u8])).get_areas_with_pieces()?;
    Ok(common.iter().any(|(area,_)| area.area().abs()>0.05))
}

/// Paved width left and right of the drawn line, as used by the transport planner.
pub fn road_sides(intent:&::transport::transport_planning::RoadIntent)->(f32,f32){
    let c=intent.lane_config.normalized();
    let d=::dimensions::LANE_DISTANCE;
    let side=|lanes:u8|f32::from(lanes)*d+if lanes>0{1.2*d}else{0.4*d};
    (side(c.n_lanes_backward),side(c.n_lanes_forward))
}
pub fn road_area(intent:&::transport::transport_planning::RoadIntent)->Option<Area>{
    let (left,right)=road_sides(intent);
    intent.path.resolve().0.map(|p|Band::new_asymmetric(p.to_line_path_with_max_angle(0.12),left,right).as_area())
}

/// Visible outer road surface, excluding the extra reservation/shoulder
/// required by the road planner. Same normal lane widths and offsets.
pub fn road_access(intent:&::transport::transport_planning::RoadIntent)->Option<(Area,Area)> {
    // Conservative first slice: do not advertise parking access anywhere on
    // a structure stroke (including its short ground landing).
    if intent.vertical != ::transport::transport_planning::vertical_planning::RoadVerticalProfile::Ground {return None;}
    let c=intent.lane_config.normalized();
    let d=::dimensions::LANE_DISTANCE;
    let center=::dimensions::CENTER_LANE_DISTANCE/2.0;
    let half=::dimensions::LANE_WIDTH/2.0;
    let side=|n:u8| if n>0 { center+(f32::from(n)-1.0)*d+half } else { (half-center).max(0.0) };
    let path=intent.path.resolve().0?.to_line_path_with_max_angle(0.12);
    let visible=Band::new_asymmetric(path,side(c.n_lanes_backward),side(c.n_lanes_forward)).as_area();
    Some((road_area(intent)?,visible))
}

pub fn physical_overlap(a:&ParkingPrototype,b:&ParkingPrototype)->Result<bool,AreaError>{
    for x in std::iter::once(&a.area).chain(a.apron.iter()) {
        for y in std::iter::once(&b.area).chain(b.apron.iter()) {
            if overlaps(x,y)?{return Ok(true);}
        }
    }
    Ok(false)
}
pub fn overlaps_parcel(a:&ParkingPrototype,b:&Area)->Result<bool,AreaError>{
    for x in std::iter::once(&a.area).chain(a.apron.iter()) {if overlaps(x,b)?{return Ok(true);}}
    Ok(false)
}

// Find the actual lane surface along the direction from the lot entrance
// toward the road. The drawn apron only crosses the reserved shoulder and
// the small permitted lot-to-road gap; it is not a routable vehicle lane.
fn make_apron(midpoint:P2,axis:V2,inward:V2,paved:&Area,surface:&Area)->Option<(Area,P2)> {
    let sides=[midpoint-axis*3.0,midpoint,midpoint+axis*3.0];
    if !sides.iter().all(|p|paved.primitives.iter().any(|r|r.boundary.path().distance_to(*p)<=1.5)){return None;}
    let cast=|p:P2|->Option<P2>{
        // 6m is more than the maximum normal shoulder plus the 1.5m
        // permitted gap. Fail rather than connect across unrelated land.
        for n in 0..=120 {let d=n as f32*0.05;let q=p-inward*d;if surface.contains(q){return Some(q);}}
        None
    };
    let left=cast(sides[0])?;let center=cast(sides[1])?;let right=cast(sides[2])?;
    // Require center access and avoid a folded/discontinuous road edge.
    if (left+(right-left)*0.5-center).norm()>0.6{return None;}
    let a=sides[0]+inward*0.1;let b=sides[2]+inward*0.1;
    let path=LinePath::new(vec![a,b,right,left,a].into())?;
    Some((Area::new_simple(ClosedLinePath::new(path)?.to_clockwise()),center))
}

pub fn layout(intent:&ParkingIntent,roads:&[(Area,Area)])->Option<ParkingPrototype>{
    let area=parking_area(intent)?;
    let points=&intent.corners;
    let centroid=P2::from_coordinates(points.iter().fold(V2::new(0.0,0.0),|s,p|s+p.coords)/(points.len() as f32));
    let mut choices=Vec::new();
    for i in 0..points.len(){
        let a=points[i];let b=points[(i+1)%points.len()]; let length=(b-a).norm();
        if length<6.6 {continue;}
        let axis=(b-a)/length;let midpoint=a+(b-a)*0.5;
        let mut inward=V2::new(-axis.y,axis.x);if (centroid-midpoint).dot(&inward)<0.0{inward=-inward;}
        // Require near-contact with the actual roadway at both sides and
        // centre of a 6m entrance. A merely nearby corner is not an entrance.
        let apron=roads.iter().filter_map(|(paved,surface)|make_apron(midpoint,axis,inward,paved,surface))
            .min_by(|a,b|a.0.area().abs().partial_cmp(&b.0.area().abs()).unwrap_or(std::cmp::Ordering::Equal));
        let connected=apron.is_some();
        let spot=|x:f32,y:f32|midpoint+axis*x+inward*y;
        let rect=|x0:f32,x1:f32,y0:f32,y1:f32|[spot(x0,y0),spot(x1,y0),spot(x1,y1),spot(x0,y1)];
        let fits=|r:&[P2;4]|r.iter().all(|p|area.contains(*p));
        let mut bays:Vec<ParkingBay>=Vec::new();
        // One 6m shared drive aisle, two flanking 2.5 x 5m rows. Each
        // successive aisle segment must fit: no isolated unreachable bays.
        for n in 0..150 {
            let y0=1.0+n as f32*2.5;let y1=y0+2.5;
            if !fits(&rect(-3.0,3.0,0.05,y1+0.2)){break;}
            for &(left,right) in &[(-8.1,-3.1),(3.1,8.1)]{
                let b=rect(left,right,y0,y1);
                if fits(&b){bays.push(ParkingBay{corners:b});}
            }
        }
        if !bays.is_empty(){choices.push((connected,bays.len(),i,midpoint,inward,bays,apron));}
    }
    choices.sort_by(|a,b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
    let (connected,_,_,midpoint,inward,bays,apron)=choices.into_iter().next()?;
    let access_point=apron.as_ref().map(|(_,point)|*point);
    Some(ParkingPrototype{area,bays:bays.into(),apron:apron.into_iter().map(|(area,_)|area).collect(),connected,entrance:[midpoint,midpoint+inward*1.0],facility_key:None,access_point})
}

pub fn calculate_prototypes(history:&PlanHistory<CBGestureIntent>,result:&PlanResult<CBPrototypeKind>)->Result<Vec<Prototype<CBPrototypeKind>>,AreaError>{
    let roads=result.prototypes.values().filter_map(|p|if let CBPrototypeKind::Road(RoadPrototype::PavedArea(ref a))=p.kind{Some(a.clone())}else{None}).collect::<Vec<_>>();
    let structures=result.prototypes.values().filter_map(|p|if let CBPrototypeKind::Road(RoadPrototype::StructureReservation(ref a))=p.kind{Some(a.clone())}else{None}).collect::<Vec<_>>();
    let access=history.gestures.values().filter_map(|v|if let CBGestureIntent::Road(ref r)=v.0.intent{road_access(r)}else{None}).collect::<Vec<_>>();
    let mut out:Vec<Prototype<CBPrototypeKind>>=Vec::new();
    for (id,VersionedGesture(g,step)) in history.gestures.pairs(){
        if let CBGestureIntent::Parking(ref intent)=g.intent {
            // Incomplete gestures are harmless plan previews. Completed
            // malformed geometry is rejected by the plan manager.
            if intent.corners.len()<3 {continue;}
            let mut lot=layout(intent,&access).ok_or_else(||AreaError::LeftOver("Parking must be a convex site with at least one reachable bay".to_owned()))?;
            for road in &roads{if overlaps(&lot.area,road)?{return Err(AreaError::LeftOver("Parking must not overlap a roadway".to_owned()));}}
            for reserve in &structures{if overlaps_parcel(&lot,reserve)?{return Err(AreaError::LeftOver("Parking must not overlap a vertical structure or its approach".to_owned()));}}
            for other in &out{if let CBPrototypeKind::Parking(ref p)=other.kind{if physical_overlap(&lot,p)?{return Err(AreaError::LeftOver("Parking lots cannot overlap".to_owned()));}}}
            for (_,VersionedGesture(gesture,_)) in history.gestures.pairs(){
                if let CBGestureIntent::Building(ref b)=gesture.intent{if overlaps_parcel(&lot,&b.lot.area)?{return Err(AreaError::LeftOver("Parking cannot overlap an existing building lot".to_owned()));}}
            }
            lot.facility_key=Some(*id);
            // Include access state so road removal updates the prototype.
            let access_points=lot.apron.iter().flat_map(|a|a.primitives.iter()).flat_map(|p|p.boundary.path().points.iter()).map(|p|(p.x.to_bits(),p.y.to_bits())).collect::<Vec<_>>();
            let influences=(*id,*step,lot.connected,lot.entrance[0].x.to_bits(),lot.entrance[0].y.to_bits(),lot.bays.len(),access_points);
            out.push(Prototype::new_with_influences(influences,CBPrototypeKind::Parking(lot),intent.corners[0]));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests{
    use super::*;
    fn rect(x:f32,y:f32,w:f32,h:f32)->ParkingIntent{ParkingIntent{corners:vec![P2::new(x,y),P2::new(x+w,y),P2::new(x+w,y+h),P2::new(x,y+h)].into()}}
    #[test]fn capacities_and_connections(){
        let lot=rect(0.0,0.0,20.0,30.0);let road=parking_area(&rect(-5.0,-8.0,30.0,7.5)).unwrap();
        let surface=parking_area(&rect(-5.0,-7.0,30.0,4.0)).unwrap();
        let p=layout(&lot,&[(road.clone(),surface.clone())]).unwrap();assert!(p.connected);assert_eq!(p.bays.len(),22);assert_eq!(p.apron.len(),1);assert!(p.apron[0].contains(P2::new(10.0,-1.0)));assert!(overlaps(&p.apron[0],&surface).unwrap() || p.apron[0].contains(P2::new(10.0,-3.0)));
        assert!(p.bays.iter().all(|b|b.corners.iter().all(|c|p.area.contains(*c))));
        assert!(!overlaps(&p.area,&road).unwrap());assert!(overlaps(&p.area,&parking_area(&rect(5.0,5.0,20.0,20.0)).unwrap()).unwrap());
        assert!(!layout(&lot,&[]).unwrap().connected);
        assert!(layout(&rect(0.0,0.0,5.0,8.0),&[]).is_none());
    }
    #[test]fn real_plan_reserves_footprint_and_releases_it(){
        use cb_planning::{Plan,Gesture,GestureID,PlanningLogic};
        use planning::CBPlanningLogic;
        use transport::transport_planning::{RoadIntent,RoadLaneConfig,RoadSurface};
        use descartes::{Corner,EditArcLinePath,ResolutionStrategy,Closedness};
        use land_use::zone_planning::{ZoneIntent,ZoneConfig,LandUse,LotOccupancy};
        let road=CBGestureIntent::Road(RoadIntent::new(vec![Corner::new(P2::new(-70.0,0.0),None,None),Corner::new(P2::new(70.0,0.0),None,None)],RoadLaneConfig::bounded(1,1,RoadSurface::Asphalt)));
        let park=rect(-10.0,7.5,20.0,30.0);let footprint=parking_area(&park).unwrap();
        let zone=CBGestureIntent::Zone(ZoneIntent{boundary:EditArcLinePath::new(vec![Corner::new(P2::new(-35.0,7.5),None,None),Corner::new(P2::new(35.0,7.5),None,None),Corner::new(P2::new(35.0,45.0),None,None),Corner::new(P2::new(-35.0,45.0),None,None)],ResolutionStrategy::AssumeLines,Closedness::AlwaysClosed),config:ZoneConfig{land_use:LandUse::Residential,max_height:None,set_back:None}});
        let park_id=GestureID::new();
        let plan=Plan::from_gestures(vec![(GestureID::new(),Gesture::new(road)),(park_id,Gesture::new(CBGestureIntent::Parking(park))),(GestureID::new(),Gesture::new(zone))]);
        let history=PlanHistory::new().and_then(std::iter::once(&plan));
        let result=CBPlanningLogic::calculate_result(&history).unwrap();
        let parking=result.prototypes.values().filter_map(|p|if let CBPrototypeKind::Parking(ref p)=p.kind{Some(p)}else{None}).collect::<Vec<_>>();
        assert_eq!(parking.len(),1);assert!(parking[0].connected);assert_eq!(parking[0].bays.len(),22);assert_eq!(parking[0].apron.len(),1);
        let lots=result.prototypes.values().filter_map(|p|if let CBPrototypeKind::Lot(ref l)=p.kind{if l.occupancy==LotOccupancy::Vacant{Some(l)}else{None}}else{None}).collect::<Vec<_>>();
        assert!(!lots.is_empty());assert!(lots.iter().all(|l|!overlaps_parcel(parking[0],&l.lot.area).unwrap()));
        let removal=Plan::from_gestures(vec![(park_id,Gesture::new(CBGestureIntent::Bulldozed))]);
        let removed=CBPlanningLogic::calculate_result(&history.and_then(std::iter::once(&removal))).unwrap();
        assert!(!removed.prototypes.values().any(|p|matches!(p.kind,CBPrototypeKind::Parking(_))));
        assert!(removed.prototypes.values().any(|p|if let CBPrototypeKind::Lot(ref l)=p.kind{overlaps(&footprint,&l.lot.area).unwrap()}else{false}));
    }
    #[test]fn malformed_rejected(){
        let mut lot=rect(0.0,0.0,20.0,30.0);lot.corners.swap(1,2);assert!(parking_area(&lot).is_none());
        let mut lot=rect(0.0,0.0,20.0,30.0);lot.corners[0].x=f32::NAN;assert!(parking_area(&lot).is_none());
    }
}
