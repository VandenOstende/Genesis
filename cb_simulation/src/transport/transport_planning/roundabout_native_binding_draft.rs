//! Concrete native adapter draft. This file is intentionally not declared as a
//! module or exposed in CBGestureIntent, CBPrototypeKind, construction or UI.
//! It cannot produce generic LanePrototype/RoadPrototype, because doing so
//! would admit unsignalized traffic without the missing hard admission actor.
use cb_planning::{GestureID,StepID,PrototypeID,Prototype};
use planning::CBPrototypeKind;
use compact::CVec;
use descartes::{P2,Area};
use super::{RoadPrototype,RoadSurface};
use super::roundabout_native_geometry as geometry;
use std::convert::TryInto;

#[derive(Copy,Clone,Debug,Serialize,Deserialize)]
pub struct RoundaboutPortIntent {
    /// Real named ordinary-road gesture. Resolver must use the native planner's
    /// own section provenance, not search for a visually nearby lane.
    pub road:GestureID,
    pub at_start:bool,
}
/// Future authored gesture payload only. Do not append it to CBGestureIntent
/// until actor admission, lifecycle and the new explicit save marker pass.
#[derive(Compact,Clone,Debug,Serialize,Deserialize)]
pub struct AuthoredRoundaboutIntent {
    pub center:P2,
    pub radius:f32,
    pub rotation:f32,
    pub ports:CVec<RoundaboutPortIntent>, // must contain exactly four distinct roads
}
/// Exact native ordinary flat road lane prototypes after cap-suppression and
/// trimming at the declared arm seams. These are native planner results, not
/// synthetic lane paths supplied by the UI. Resolver not implemented yet.
pub struct ResolvedNativeArm<'a>{
    pub source_road:GestureID,
    pub at_start:bool,
    pub incoming:&'a Prototype<CBPrototypeKind>,
    pub outgoing:&'a Prototype<CBPrototypeKind>,
}
#[derive(Debug)]
pub enum NativeRoundaboutReject {ArmCount,ArmProvenance(usize),OrdinaryLaneRequired(usize),Geometry(geometry::Reject)}
/// Concrete real PrototypeID-bound draft; no actor creation method exists.
pub struct NativeRoundaboutDraft {
    pub gesture:GestureID,
    pub step:StepID,
    pub shape:geometry::NativeRoundaboutGeometry<PrototypeID>,
    pub ordinary_seams:[geometry::ArmBinding<PrototypeID>;4],
}
fn ordinary_lane(prototype:&Prototype<CBPrototypeKind>)->Option<geometry::BoundOrdinaryLane<PrototypeID>> {
    match prototype.kind {
        CBPrototypeKind::Road(RoadPrototype::Lane(ref l)) if l.2==RoadSurface::Asphalt=>Some(geometry::BoundOrdinaryLane{id:prototype.id,path:l.0.clone(),marked_ground:true}),
        // GradeLane, SwitchLane, generic Intersection, non-asphalt etc are not
        // accepted. No implicit flatten or grade seam fallback.
        _=>None,
    }
}
pub fn prepare_native_roundabout(intent:&AuthoredRoundaboutIntent,gesture:GestureID,step:StepID,resolved:&[ResolvedNativeArm;4],foreign_occupied:&[Area])->Result<NativeRoundaboutDraft,NativeRoundaboutReject>{
    if intent.ports.len()!=4{return Err(NativeRoundaboutReject::ArmCount);}
    let mut arms=Vec::new();
    for (n,r) in resolved.iter().enumerate(){
        let declared=intent.ports[n];
        if r.source_road!=declared.road||r.at_start!=declared.at_start||intent.ports[..n].iter().any(|p|p.road==declared.road){return Err(NativeRoundaboutReject::ArmProvenance(n));}
        let incoming=ordinary_lane(r.incoming).ok_or(NativeRoundaboutReject::OrdinaryLaneRequired(n))?;
        let outgoing=ordinary_lane(r.outgoing).ok_or(NativeRoundaboutReject::OrdinaryLaneRequired(n))?;
        arms.push(geometry::ArmBinding{incoming,outgoing});
    }
    let arms:[geometry::ArmBinding<PrototypeID>;4]=arms.try_into().map_err(|_|NativeRoundaboutReject::ArmCount)?;
    let i=geometry::RoundaboutIntent{center:intent.center,radius:intent.radius,rotation:intent.rotation};
    let shape=geometry::prepare_roundabout(i,&arms,foreign_occupied,|role,geometry,exact_bindings|
        PrototypeID::from_influences(("explicit-roundabout-v1",gesture,step,role,
            geometry.center.x.to_bits(),geometry.center.y.to_bits(),geometry.radius.to_bits(),geometry.rotation.to_bits(),*exact_bindings)))
        .map_err(NativeRoundaboutReject::Geometry)?;
    Ok(NativeRoundaboutDraft{gesture,step,shape,ordinary_seams:arms})
}
impl NativeRoundaboutDraft {
    /// A native future connection is additionally checked for XY endpoint
    /// equality, grade and actor generation. Both sides' typed bindings must
    /// permit it. None means neither relevant seam is under this draft's control;
    /// the pre-existing ordinary connection rules remain responsible.
    pub fn exact_link_constraint(&self,from:PrototypeID,to:PrototypeID)->Option<bool>{
        let from_internal=self.shape.lanes.iter().find(|l|l.id==from);
        let to_internal=self.shape.lanes.iter().find(|l|l.id==to);
        let from_incoming=self.ordinary_seams.iter().position(|a|a.incoming.id==from);
        let to_outgoing=self.ordinary_seams.iter().position(|a|a.outgoing.id==to);
        let mut controlled=false;let mut ok=true;
        if let Some(l)=from_internal{controlled=true;ok&=l.successors.contains(&to);}
        if let Some(l)=to_internal{controlled=true;ok&=l.predecessors.contains(&from);}
        if let Some(p)=from_incoming{controlled=true;ok&=to_internal.map_or(false,|l|l.role==geometry::RoundaboutRole::In(p as u8));}
        if let Some(p)=to_outgoing{controlled=true;ok&=from_internal.map_or(false,|l|l.role==geometry::RoundaboutRole::Out(p as u8));}
        if controlled{Some(ok)}else{None}
    }
}

// Resolve the four named arm ends through the actual native planner, rather
// than matching rounded positions or creating stand-in LanePrototypes.
// Deliberately test-only: do not return these prototypes to live construction.
use super::{FlatRoadSection, FlatLaneProvenance, calculate_flat_prototypes_with_provenance,
    RoadLaneConfig, RoadVerticalProfile, RoadSectionKey};
use cb_planning::PlanHistory;
use planning::CBGestureIntent;
use descartes::{LinePath, Band, AreaError, WithUniqueOrthogonal};
use std::collections::HashSet;

#[derive(Debug)]
pub enum NativeRoundaboutPlanReject {
    ArmCount, InvalidIntent, MissingOrDuplicateArm(usize), UnsupportedRoad(usize),
    InvalidArmStroke(usize), UnresolvedRoad, VerticalRoadUnsupported,
    MissingTerminal(usize), AmbiguousTerminal(usize), NativePlanning(AreaError),
    NativeGeometry(NativeRoundaboutReject),
}

/// A candidate native plan, never automatically constructed. All ordinary
/// prototype IDs and provenance are actual calculate_flat_prototypes output.
pub struct BoundRoundaboutPlan {
    pub ordinary_prototypes: Vec<Prototype<CBPrototypeKind>>,
    pub roundabout: NativeRoundaboutDraft,
}

fn strict_radial_stroke(path: &LinePath, i: geometry::RoundaboutIntent, port: usize,
                       at_start: bool) -> bool {
    let (a,b,radial) = geometry::external_seams(i, port as u8);
    let seam = a + (b-a)*0.5;
    let (near,far) = if at_start {(path.start(),path.end())}else{(path.end(),path.start())};
    let axis = far-near;
    if !path.length().is_finite() || path.length()<30.0 ||
        path.length()>20_000.0 || (near-seam).norm()>0.005 ||
        axis.dot(&radial)<30.0 || (axis.norm()-path.length()).abs()>0.01 { return false; }
    let orth = radial.orthogonal_left();
    path.points.iter().all(|p| p.x.is_finite() && p.y.is_finite() &&
        (*p-near).dot(&radial)>=-0.005 &&
        (*p-seam).dot(&orth).abs()<0.005)
}

pub fn prepare_native_roundabout_plan(
    history:&PlanHistory<CBGestureIntent>, intent:&AuthoredRoundaboutIntent,
    roundabout_gesture:GestureID, step:StepID, foreign_occupied:&[Area],
) -> Result<BoundRoundaboutPlan,NativeRoundaboutPlanReject> {
    use self::NativeRoundaboutPlanReject::*;
    use std::f32::consts::PI;
    if intent.ports.len()!=4 {return Err(ArmCount);}
    let i=geometry::RoundaboutIntent{center:intent.center,radius:intent.radius,rotation:intent.rotation};
    if !i.center.x.is_finite()||!i.center.y.is_finite()||
       i.center.x.abs()>1_000_000.0||i.center.y.abs()>1_000_000.0||
       !i.rotation.is_finite()||i.rotation.abs()>2.*PI||
       !(30.0..=45.0).contains(&i.radius) {return Err(InvalidIntent);}
    let mut declared=HashSet::new();
    for (p,arm) in intent.ports.iter().enumerate() {
        if !declared.insert(arm.road) || arm.road==roundabout_gesture ||
            !history.gestures.contains_key(arm.road) {return Err(MissingOrDuplicateArm(p));}
    }
    let mut sections:Vec<FlatRoadSection>=Vec::new();
    let mut arm_sections:[Option<usize>;4]=[None;4];
    let mut excluded_paved=HashSet::new();
    let mut obstacles=foreign_occupied.to_vec();
    for (gesture_id, versioned) in history.gestures.pairs() {
        let road=match versioned.0.intent {
            CBGestureIntent::Road(ref r)=>r,
            ref other=>{
                if let Some(area)=::planning::bulldozer_area(other) {obstacles.push(area);}
                continue;
            }
        };
        // Do not flatten any grade-separated road. This first adapter is
        // intentionally limited to an all-ground candidate. A future adapter
        // must call each vertical planner layer and validate its footprints.
        if road.vertical!=RoadVerticalProfile::Ground {return Err(VerticalRoadUnsupported);}
        let path=road.path.resolve().0.ok_or(UnresolvedRoad)?
            .to_line_path_with_max_angle(0.12);
        let config:RoadLaneConfig=road.lane_config.normalized();
        let port=intent.ports.iter().position(|a|a.road==*gesture_id);
        let (cap_start,cap_end)=if let Some(p)=port {
            if config.n_lanes_forward!=1 || config.n_lanes_backward!=1 ||
                config.surface!=RoadSurface::Asphalt {return Err(UnsupportedRoad(p));}
            let at_start=intent.ports[p].at_start;
            if !strict_radial_stroke(&path,i,p,at_start) {return Err(InvalidArmStroke(p));}
            arm_sections[p]=Some(sections.len());
            excluded_paved.insert(PrototypeID::from_influences((RoadSectionKey::ordinary(*gesture_id),versioned.1)));
            (!at_start,at_start)
        }else{(true,true)};
        sections.push((RoadSectionKey::ordinary(*gesture_id),versioned.1,config,path,cap_start,cap_end));
    }
    let mut provenance:Vec<FlatLaneProvenance>=Vec::new();
    let ordinary=calculate_flat_prototypes_with_provenance(sections,Some(&mut provenance))
        .map_err(NativePlanning)?;
    for p in &ordinary {
        match p.kind {
            CBPrototypeKind::Road(RoadPrototype::PavedArea(ref area)) if !excluded_paved.contains(&p.id)=>obstacles.push(area.clone()),
            CBPrototypeKind::Road(RoadPrototype::Intersection(ref join))=>obstacles.push(join.blocking_area().clone()),
            CBPrototypeKind::Road(RoadPrototype::SwitchLane(ref lane))=>obstacles.push(Band::new(lane.0.clone(),::dimensions::LANE_WIDTH).as_area()),
            _=>{}
        }
    }
    // Both names refer to the untrimmed *authored* terminal, not a lane
    // somewhere nearby. An ordinary intersection cutting off the terminal
    // means the required provenance is absent and authoring fails closed.
    let mut resolved=Vec::new();
    let mut ids=HashSet::new();
    for p in 0..4 {
        let section=arm_sections[p].ok_or(MissingOrDuplicateArm(p))?;
        let arm=intent.ports[p];
        let terminal=|forward:bool,raw_start:bool|->Result<&Prototype<CBPrototypeKind>,NativeRoundaboutPlanReject>{
            let mut rows=provenance.iter().filter(|r| r.section==section &&
                r.forward==forward && if raw_start{r.at_raw_start}else{r.at_raw_end});
            let record=rows.next().ok_or(MissingTerminal(p))?;
            if rows.next().is_some(){return Err(AmbiguousTerminal(p));}
            let mut exact=ordinary.iter().filter(|x|x.id==record.id);
            let prototype=exact.next().ok_or(MissingTerminal(p))?;
            if exact.next().is_some(){return Err(AmbiguousTerminal(p));}
            Ok(prototype)
        };
        let incoming=terminal(!arm.at_start,false)?;
        let outgoing=terminal(arm.at_start,true)?;
        if !ids.insert(incoming.id)||!ids.insert(outgoing.id){return Err(AmbiguousTerminal(p));}
        resolved.push(ResolvedNativeArm{source_road:arm.road,at_start:arm.at_start,incoming,outgoing});
    }
    let resolved:[ResolvedNativeArm;4]=resolved.try_into().map_err(|_|ArmCount)?;
    let roundabout=prepare_native_roundabout(intent,roundabout_gesture,step,&resolved,&obstacles)
        .map_err(NativeGeometry)?;
    Ok(BoundRoundaboutPlan{ordinary_prototypes:ordinary,roundabout})
}

#[cfg(test)]
pub(crate) mod native_plan_tests {
    use super::*;
    use cb_planning::{Plan,Gesture,PlanResult};
    use descartes::Corner;
    use super::super::{RoadIntent,calculate_prototypes};

    fn road(a:P2,b:P2,config:RoadLaneConfig)->Gesture<CBGestureIntent> {
        let dir=(b-a).normalize();
        Gesture::new(CBGestureIntent::Road(RoadIntent::new(vec![
            Corner::new(a,Some(dir),Some(dir)),Corner::new(b,Some(dir),Some(dir))
        ],config)))
    }
    pub(crate) fn fixture(reverse_alternate:bool, radius:f32, rotation:f32) ->
        (PlanHistory<CBGestureIntent>,AuthoredRoundaboutIntent) {
        let i=geometry::RoundaboutIntent{center:P2::new(123.0,-57.0),radius,rotation};
        let mut roads=Vec::new();let mut arms=Vec::new();
        for p in 0..4 {
            let (a,b,d)=geometry::external_seams(i,p);
            let seam=a+(b-a)*0.5;let far=seam+d*100.0;
            let at_start=!(reverse_alternate&&p%2==1);
            let (start,end)=if at_start{(seam,far)}else{(far,seam)};
            let id=GestureID::new();
            roads.push((id,road(start,end,RoadLaneConfig::bounded(1,1,RoadSurface::Asphalt))));
            arms.push(RoundaboutPortIntent{road:id,at_start});
        }
        let history=PlanHistory::new().and_then(std::iter::once(&Plan::from_gestures(roads)));
        (history,AuthoredRoundaboutIntent{center:i.center,radius:i.radius,rotation:i.rotation,ports:arms.into()})
    }
    #[test]
    fn exact_actual_planner_arm_lanes_bind_in_either_stroke_direction(){
        for (r,angle) in [(30.,0.),(37.,0.28),(45.,0.75)] {
            let (h,intent)=fixture(true,r,angle);
            let g=GestureID::new();let step=h.latest_step_id();
            let b=prepare_native_roundabout_plan(&h,&intent,g,step,&[]).unwrap();
            assert_eq!(b.roundabout.shape.lanes.len(),28);
            let ordinary_count=b.ordinary_prototypes.iter().filter(|p|matches!(p.kind,CBPrototypeKind::Road(RoadPrototype::Lane(_)))).count();
            assert_eq!(ordinary_count,8);
            for (p,arm) in b.roundabout.ordinary_seams.iter().enumerate(){
                let a=arm.incoming.id;let z=arm.outgoing.id;
                let entry=b.roundabout.shape.lanes.iter().find(|x|x.role==geometry::RoundaboutRole::In(p as u8)).unwrap().id;
                let exit=b.roundabout.shape.lanes.iter().find(|x|x.role==geometry::RoundaboutRole::Out(p as u8)).unwrap().id;
                assert_eq!(b.roundabout.exact_link_constraint(a,entry),Some(true));
                assert_eq!(b.roundabout.exact_link_constraint(exit,z),Some(true));
                assert_eq!(b.roundabout.exact_link_constraint(a,z),Some(false));
            }
            // Existing unmodified planner still creates the four inner caps.
            let original=calculate_prototypes(&h,&PlanResult::new()).unwrap();
            let caps=|p:&[Prototype<CBPrototypeKind>]|p.iter().filter(|x|matches!(x.kind,CBPrototypeKind::Road(RoadPrototype::Intersection(_)))).count();
            assert_eq!(caps(&original),caps(&b.ordinary_prototypes)+4);
        }
    }
    #[test]
    fn rejects_wrong_arm_and_foreign_crossing_without_rebinding_nearby_lane(){
        let (h,mut intent)=fixture(true,37.0,0.28);
        let g=GestureID::new();let step=h.latest_step_id();
        let old=intent.ports[2];intent.ports[2]=intent.ports[0];
        assert!(matches!(prepare_native_roundabout_plan(&h,&intent,g,step,&[]),Err(NativeRoundaboutPlanReject::MissingOrDuplicateArm(2))));
        intent.ports[2]=old;
        let i=geometry::RoundaboutIntent{center:intent.center,radius:intent.radius,rotation:intent.rotation};
        let far=Band::new(LinePath::new(vec![i.center+descartes::V2::new(-200.,0.),i.center+descartes::V2::new(200.,0.)].into()).unwrap(),3.9).as_area();
        assert!(prepare_native_roundabout_plan(&h,&intent,g,step,&[far]).is_err());
        intent.ports[0].at_start=!intent.ports[0].at_start;
        assert!(matches!(prepare_native_roundabout_plan(&h,&intent,g,step,&[]),Err(NativeRoundaboutPlanReject::InvalidArmStroke(0))));
    }
    #[test]
    fn provenance_collection_does_not_change_ordinary_native_prototypes(){
        let (h,_)=fixture(false,37.0,0.28);
        let mk=||super::super::gesture_intent_smooth_paths(&h).into_iter().map(|(id,step,config,path)|
            (RoadSectionKey::ordinary(id),step,config,path,true,true)).collect();
        let regular=super::super::calculate_flat_prototypes(mk()).unwrap();
        let mut records=Vec::new();
        let traced=calculate_flat_prototypes_with_provenance(mk(),Some(&mut records)).unwrap();
        let fingerprint=|p:&[Prototype<CBPrototypeKind>]|{
            let mut v:Vec<_>=p.iter().map(|x|(x.id,format!("{:?}",x.kind))).collect();
            v.sort_by_key(|x|x.0);v
        };
        assert_eq!(fingerprint(&regular),fingerprint(&traced));
        assert_eq!(records.len(),8);
    }
}

