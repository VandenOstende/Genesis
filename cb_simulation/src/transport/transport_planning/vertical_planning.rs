//! Experimental native planning only. Do not construct these prototypes using planar actors.
//! A real UI feature requires profile-aware actors, renderer, terrain portals, and a new save schema.
use super::*;
use cb_planning::PlanResultUpdate;
use std::collections::{BTreeMap, HashSet};
use std::hash::{Hash, Hasher};
use dimensions::LANE_CONNECTION_TOLERANCE;
#[path="vertical_structures.rs"]
mod structures;
pub use self::structures::VerticalVisualMeshes;
use self::structures::BridgeSupport;
#[path="vertical_curves.rs"]
mod curves;
pub use self::curves::{MIN_CURVE_RADIUS_M,CURVE_STEP};

pub const LEVEL_HEIGHT_M: N = 6.0;
pub const MAX_GRADE: N = 0.06;
pub const APPROACH_LENGTH_M: N = LEVEL_HEIGHT_M / MAX_GRADE;
pub const GROUND_LEAD_M: N = 15.0;
pub const MIN_PLATEAU_M: N = 20.0;
pub const MIN_TOTAL_LENGTH_M: N = 2.0 * (APPROACH_LENGTH_M + GROUND_LEAD_M) + MIN_PLATEAU_M;

/// One stroke, straight or with gentle bends, with two graded approaches;
/// default/deserialized old logical road intent is still ground. Not mmap compatibility.
#[derive(Copy, Clone, Debug, Serialize, Deserialize, Hash, Eq, PartialEq)]
pub enum RoadVerticalProfile { Ground, Bridge, Tunnel }
impl Default for RoadVerticalProfile { fn default() -> Self { RoadVerticalProfile::Ground } }
impl RoadVerticalProfile {
    pub fn level(self) -> RoadLevel { match self {
        RoadVerticalProfile::Ground => RoadLevel::Ground,
        RoadVerticalProfile::Bridge => RoadLevel::Bridge,
        RoadVerticalProfile::Tunnel => RoadLevel::Tunnel,
    }}
}

#[derive(Copy, Clone, Debug, Serialize, Deserialize, Hash, Eq, PartialEq, Ord, PartialOrd)]
pub enum RoadLevel { Tunnel, Ground, Bridge }
impl RoadLevel {
    pub const ALL: [RoadLevel;3] = [RoadLevel::Tunnel,RoadLevel::Ground,RoadLevel::Bridge];
    pub fn height(self) -> N { match self { RoadLevel::Tunnel => -LEVEL_HEIGHT_M, RoadLevel::Ground => 0.0, RoadLevel::Bridge => LEVEL_HEIGHT_M } }
}

/// Identity for independent sections of one gesture. Preserve the hash domain of ordinary
/// GestureID exactly; nonzero section ordinals use the explicit new domain.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(super) struct RoadSectionKey { gesture: GestureID, ordinal: u8, profile: RoadVerticalProfile }
impl RoadSectionKey { pub(super) fn ordinary(gesture:GestureID)->Self { Self{gesture,ordinal:0,profile:RoadVerticalProfile::Ground} } }
impl Hash for RoadSectionKey {
    fn hash<H:Hasher>(&self, state:&mut H) {
        self.gesture.hash(state);
        if self.ordinal != 0 { "vertical-road-section-v1".hash(state); self.ordinal.hash(state); self.profile.hash(state); }
    }
}

#[derive(Clone, Debug)]
struct Section {
    key: RoadSectionKey, step: StepID, config: RoadLaneConfig, path:LinePath,
    start:RoadLevel, end:RoadLevel, cap_start:bool, cap_end:bool,
}
impl Section {
    fn is_ramp(&self)->bool { self.start != self.end }
    fn flat(&self)->FlatRoadSection { (self.key,self.step,self.config,self.path.clone(),self.cap_start,self.cap_end) }
    fn envelope(&self)->Area {
        let (left,right)=curves::reserved_sides(self.config);
        Band::new_asymmetric(self.path.clone(),left,right).as_area()
    }
}

fn invalid(msg:&str)->AreaError { AreaError::LeftOver(msg.to_string()) }
/// A refusal in words for the player.
pub fn explain(error:AreaError)->String { match error { AreaError::LeftOver(reason)=>reason, other=>format!("{:?}",other) } }

fn sections_for(gesture:GestureID,step:StepID,config:RoadLaneConfig,path:LinePath,vertical:RoadVerticalProfile)->Result<Vec<Section>,AreaError>{
    let level=vertical.level();
    if level==RoadLevel::Ground {
        return Ok(vec![Section{key:RoadSectionKey::ordinary(gesture),step,config,path,start:level,end:level,cap_start:true,cap_end:true}]);
    }
    let length=path.length();
    if length>20_000.0 || path.points.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()||p.x.abs()>1_000_000.0||p.y.abs()>1_000_000.0) {return Err(invalid("Vertical profile exceeds supported geometry bounds"));}
    if !length.is_finite() || length+0.001<MIN_TOTAL_LENGTH_M {return Err(invalid(&format!("A bridge or tunnel needs at least {} m for two 6% ramps and a level part; this is {} m",MIN_TOTAL_LENGTH_M,length.floor())));}
    curves::check_centreline(&path,config)?;
    // Ramps in a bend are longer, so that the inside lane stays within the grade.
    let (lead_a,top_a)=curves::approach(&path,config)?;
    // Seen from the far end the forward lanes lie on the other side.
    let mirrored=RoadLaneConfig{n_lanes_forward:config.n_lanes_backward,n_lanes_backward:config.n_lanes_forward,..config};
    let (lead_b,top_b)=curves::approach(&path.reverse(),mirrored)?;
    if length+0.001<top_a+top_b+MIN_PLATEAU_M {
        return Err(invalid(&format!("The ramps in this shape need a length of at least {} m; this is {} m",(top_a+top_b+MIN_PLATEAU_M).ceil(),length.floor())));
    }
    let knots=[(0.0,RoadLevel::Ground),(lead_a,RoadLevel::Ground),(top_a,level),(length-top_b,level),(length-lead_b,RoadLevel::Ground),(length,RoadLevel::Ground)];
    let mut sections=Vec::with_capacity(5);
    for (i,pair) in knots.windows(2).enumerate() {
        let p=path.subsection(pair[0].0,pair[1].0).ok_or_else(||invalid("Invalid vertical road section"))?;
        sections.push(Section{key:RoadSectionKey{gesture,ordinal:(i+1) as u8,profile:vertical},step,config,path:p,start:pair[0].1,end:pair[1].1,cap_start:i==0,cap_end:i==4});
    }
    Ok(sections)
}

#[derive(Copy,Clone,Debug,Eq,PartialEq,Hash)]
struct EnvelopeLabel { gesture:GestureID, ramp:bool }

fn reject_ramp_crossings(sections:&[Section])->Result<(),AreaError> {
    if sections.iter().all(|s|!s.is_ramp()) {return Ok(());}
    let mut embedding=AreaEmbedding::new(30.0);
    for s in sections {embedding.insert(s.envelope(),EnvelopeLabel{gesture:s.key.gesture,ramp:s.is_ramp()});}
    // Deliberately conservative v1: even potentially safe mid-ramp overlaps are
    // forbidden until continuous clearance and ramp-specific connectors exist.
    let conflicts=embedding.view(AreaFilter::Function(Box::new(|labels| {
        labels.iter().any(|a| a.ramp && labels.iter().any(|b|a.gesture!=b.gesture))
    }))).get_areas_with_pieces()?;
    if !conflicts.is_empty(){return Err(invalid("A ramp touches another road; let the roads cross at the level part"));}
    Ok(())
}

/// Each PlanResult uses the native planar prototype calculator, only within a fixed elevation.
/// Never flatten these results into gameplay: XY overlap is valid and grade-bearing actors do not exist yet.
#[derive(Clone,Debug)]
pub struct LevelRoadPlan { pub level:RoadLevel, pub result:PlanResult<CBPrototypeKind> }
#[derive(Copy,Clone,Debug)]
pub struct GradeSeam {
    /// Stable seam identity derived from original gesture, longitudinal boundary and direction-specific lane.
    pub id:PrototypeID,
    pub level:RoadLevel,
    pub point:P2,
    pub flat_lane:PrototypeID,
}
#[derive(Clone,Debug)]
pub struct TransitionLanePrototype {
    pub id:PrototypeID,
    pub path:LinePath,
    pub surface:RoadSurface,
    pub from:GradeSeam,
    pub to:GradeSeam,
    /// Distance from the road centreline, which decides the height in a bend.
    pub center_offset:N,
}
impl TransitionLanePrototype {
    /// Station is measured along this lane.
    pub fn height_at(&self,station:N)->N {LaneGrade::transition(self).profile(&self.path).height_at(station)}
    /// The steepest part of this lane.
    pub fn grade(&self)->N {LaneGrade::transition(self).profile(&self.path).steepest()}
}
#[derive(Clone,Debug)]
pub struct GradeSeparatedRoadPlan {
    pub levels:Vec<LevelRoadPlan>,
    pub transitions:Vec<TransitionLanePrototype>,
    /// Approaches occupy physical ground space; this is not frontage and not yet applied to land use.
    pub reserved_approach_areas:Vec<Area>,
    pub reserved_span_areas:Vec<Area>,
    pub tunnel_approach_areas:Vec<Area>,
    pub tunnel_span_areas:Vec<Area>,
    sections:Vec<Section>,
    supports:Vec<BridgeSupport>,
}
impl GradeSeparatedRoadPlan {
    pub fn visual_meshes(&self)->VerticalVisualMeshes { structures::visual_meshes(self) }
    /// Deck, piers and portals of one stroke, without the terrain.
    pub fn visual_meshes_of(&self,gesture:GestureID)->VerticalVisualMeshes { structures::structure_meshes(self,&|g|g==gesture) }
    /// Only actual ground flats have native PavedArea frontage.
    /// Conservative first slice also reserves the whole projected span against
    /// lots/parking/trees; bridge piers, tunnel foundations/clearance are not yet modeled.
    pub fn ground_land_use_plan(&self)-> Result<PlanResult<CBPrototypeKind>,AreaError> {
        let mut prototypes:Vec<_>=self.level(RoadLevel::Ground).prototypes.values().cloned().collect();
        let mut reserved_ids=HashSet::new();
        for area in self.reserved_approach_areas.iter().chain(self.reserved_span_areas.iter()) {
            let path=area.primitives[0].boundary.path();
            let corners=path.points.iter().map(|p|(p.x.to_bits(),p.y.to_bits())).collect::<Vec<_>>();
            let reservation=Prototype::new_with_influences(("grade-structure-reservation-v1",corners),
                CBPrototypeKind::Road(RoadPrototype::StructureReservation(area.clone())),path.points[0]);
            if reserved_ids.insert(reservation.id){prototypes.push(reservation);}
        }
        plan_result(prototypes)
    }
    /// Native prototype list for ordinary PlanManager lifecycle. Do not retain
    /// separate actor maps or bypass Construction. GradeLane IDs match exact
    /// seam targets, and all grade variants are intentionally non-morphable.
    pub fn into_runtime_prototypes(self)->Result<Vec<Prototype<CBPrototypeKind>>,AreaError> {
        use super::super::lane::grade::LaneGrade;
        let seam_targets:HashSet<_>=self.transitions.iter().flat_map(|t|[t.from.flat_lane,t.to.flat_lane].iter().cloned().collect::<Vec<_>>()).collect();
        let mut out:Vec<_>=self.ground_land_use_plan()?.prototypes.values().filter(|p|matches!(p.kind,CBPrototypeKind::Road(RoadPrototype::StructureReservation(_)))).cloned().collect();
        for level in &self.levels {for prototype in level.result.prototypes.values() {
            let mut p=prototype.clone();
            let grade=LaneGrade::flat(p.id,level.level);
            if level.level!=RoadLevel::Ground || seam_targets.contains(&p.id) {
                p.kind=match p.kind {
                    CBPrototypeKind::Road(RoadPrototype::Lane(l))=>CBPrototypeKind::Road(RoadPrototype::GradeLane(l,grade)),
                    CBPrototypeKind::Road(RoadPrototype::SwitchLane(l))=>CBPrototypeKind::Road(RoadPrototype::GradeSwitch(l,grade)),
                    CBPrototypeKind::Road(RoadPrototype::Intersection(i))=>CBPrototypeKind::Road(RoadPrototype::GradeIntersection(i,grade)),
                    other=>other
                };
            }
            out.push(p);
        }}
        for transition in &self.transitions {
            let p=Prototype{ id:transition.id,
                representative_position:transition.path.along(transition.path.length()/2.0),
                kind:CBPrototypeKind::Road(RoadPrototype::GradeLane(LanePrototype(transition.path.clone(),CVec::new(),transition.surface),LaneGrade::transition(transition)))};
            out.push(p);
        }
        let mut unique=HashSet::new();
        if out.iter().any(|p|!unique.insert(p.id)){return Err(invalid("Duplicate normal grade prototype ID"));}
        Ok(out)
    }
    pub fn level(&self,level:RoadLevel)->&PlanResult<CBPrototypeKind> {
        &self.levels.iter().find(|p|p.level==level).expect("fixed level always present").result
    }
}

fn plan_result(prototypes:Vec<Prototype<CBPrototypeKind>>)->Result<PlanResult<CBPrototypeKind>,AreaError> {
    let mut ids=HashSet::new();
    if prototypes.iter().any(|p|!ids.insert(p.id)) {return Err(invalid("Duplicate vertical road prototype ID"));}
    let mut result=PlanResult::new();
    result.apply_update(&PlanResultUpdate {prototypes_to_drop:CVec::new(),new_prototypes:prototypes.into()});
    Ok(result)
}

fn flat_seam(plan:&GradeSeparatedRoadPlan,level:RoadLevel,point:P2,direction:V2,incoming:bool,key:RoadSectionKey,boundary:u8,offset_i:i8)->Result<GradeSeam,AreaError> {
    // A ramp is permitted to meet exactly one ordinary native lane of the appropriate
    // level and heading. Intersection connectors are not legal seam targets in v1.
    let matches:Vec<_>=plan.level(level).prototypes.values().filter_map(|p|match p.kind {
        CBPrototypeKind::Road(RoadPrototype::Lane(ref l)) => {
            let (at,dir)=if incoming {(l.0.end(),l.0.end_direction())} else {(l.0.start(),l.0.start_direction())};
            if (at-point).norm()<=LANE_CONNECTION_TOLERANCE && dir.dot(&direction)>0.98 {Some(p.id)} else {None}
        }, _=>None,
    }).collect();
    if matches.len()!=1 {return Err(invalid("Another road is too close to the end of a ramp"));}
    Ok(GradeSeam{id:PrototypeID::from_influences(("grade-seam-v1",key.gesture,key.profile,boundary,offset_i)),level,point,flat_lane:matches[0]})
}

/// Use before any actor integration or visual bridge/tunnel UI. This accepts the
/// actual RoadIntent field, not a second fake road data model. Native intersections,
/// trim and switch generation never see a different flat elevation. Ramps are
/// separate directed lane prototypes with exact existing native lane endpoint IDs.
pub fn calculate_grade_separated_plan(history:&PlanHistory<CBGestureIntent>)->Result<GradeSeparatedRoadPlan,AreaError> {
    let mut sections=Vec::new();
    for (gesture_id,VersionedGesture(gesture,step)) in history.gestures.pairs() {
        if let CBGestureIntent::Road(ref r)=gesture.intent {
            if let Some(alp)=r.path.resolve().0 {
                sections.extend(sections_for(*gesture_id,*step,r.lane_config.normalized(),alp.to_line_path_with_max_angle(if r.vertical==RoadVerticalProfile::Ground {0.12} else {CURVE_STEP}),r.vertical)?);
            } else if r.vertical!=RoadVerticalProfile::Ground {return Err(invalid("A bridge or tunnel needs a complete path"));}
        }
    }
    if sections.iter().filter(|s|s.key.profile!=RoadVerticalProfile::Ground).count()>320 {return Err(invalid("Experimental limit is 64 vertical roads per city"));}
    reject_ramp_crossings(&sections)?;
    let mut groups=BTreeMap::<RoadLevel,Vec<FlatRoadSection>>::new();
    for section in sections.iter().filter(|s|!s.is_ramp()) {groups.entry(section.start).or_insert_with(Vec::new).push(section.flat());}
    let mut levels=Vec::new();let mut global_ids=HashSet::new();
    for &level in RoadLevel::ALL.iter() {
        let roundabouts=if level==RoadLevel::Ground {super::planned_roundabouts(history)} else {Vec::new()};
        let mut prototypes=calculate_flat_prototypes(groups.remove(&level).unwrap_or_else(Vec::new),&roundabouts)?;
        if level!=RoadLevel::Ground {
            // Do not feed overhead/underground footprints to ground zoning/vegetation.
            prototypes.retain(|p|!matches!(p.kind,CBPrototypeKind::Road(RoadPrototype::PavedArea(_))));
        }
        if prototypes.iter().any(|p|!global_ids.insert(p.id)) {return Err(invalid("Prototype ID collides across vertical levels"));}
        levels.push(LevelRoadPlan{level,result:plan_result(prototypes)?});
    }
    let mut plan=GradeSeparatedRoadPlan{levels,transitions:Vec::new(),reserved_approach_areas:Vec::new(),reserved_span_areas:sections.iter().filter(|s|!s.is_ramp()&&s.start!=RoadLevel::Ground).map(Section::envelope).collect(),tunnel_approach_areas:sections.iter().filter(|s|s.is_ramp()&&(s.start==RoadLevel::Tunnel||s.end==RoadLevel::Tunnel)).map(Section::envelope).collect(),tunnel_span_areas:sections.iter().filter(|s|!s.is_ramp()&&s.start==RoadLevel::Tunnel).map(Section::envelope).collect(),sections:sections.clone(),supports:Vec::new()};
    for section in sections.iter().filter(|s|s.is_ramp()) {
        plan.reserved_approach_areas.push(section.envelope());
        for (offset,offset_i) in curves::lane_offsets(section.config) {
            let lane=section.path.shift_orthogonally(offset).ok_or_else(||invalid("Cannot offset vertical approach lane"))?;
            let (path,start,end,from_boundary,to_boundary)=if offset<0.0 {(lane.reverse(),section.end,section.start,section.key.ordinal,section.key.ordinal-1)}
                else {(lane,section.start,section.end,section.key.ordinal-1,section.key.ordinal)};
            let from=flat_seam(&plan,start,path.start(),path.start_direction(),true,section.key,from_boundary,offset_i)?;
            let to=flat_seam(&plan,end,path.end(),path.end_direction(),false,section.key,to_boundary,offset_i)?;
            // The exact native seam lanes are persistent actor bindings. A later plan may
            // change those even when the ramp geometry and its own gesture are unchanged.
            // Reconstruct rather than retain stale exact-ID bindings.
            let id=PrototypeID::from_influences(("grade-transition-v2",section.key,section.step,offset_i,from.flat_lane,to.flat_lane));
            if !global_ids.insert(id) { return Err(invalid("Duplicate grade transition ID")); }
            let transition=TransitionLanePrototype{id,path,surface:section.config.surface,from,to,center_offset:offset.abs()};
            if !transition.grade().is_finite() || transition.grade()>MAX_GRADE+0.0003 {return Err(invalid("Vertical approach exceeds maximum grade"));}
            plan.transitions.push(transition);
        }
    }
    plan.supports=structures::plan_supports(&plan)?;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cb_planning::{Plan,Gesture,GestureID};
    pub(super) fn road(a:(N,N),b:(N,N),vertical:RoadVerticalProfile,lanes:usize)->(GestureID,Gesture<CBGestureIntent>){
        let start=P2::new(a.0,a.1);let end=P2::new(b.0,b.1);let d=(end-start).normalize();
        (GestureID::new(),Gesture::new(CBGestureIntent::Road(RoadIntent::new(vec![Corner::new(start,Some(d),Some(d)),Corner::new(end,Some(d),Some(d))],RoadLaneConfig::bounded(lanes,lanes,RoadSurface::Asphalt)).with_vertical_profile(vertical))))
    }
    pub(super) fn history(roads:Vec<(GestureID,Gesture<CBGestureIntent>)>)->PlanHistory<CBGestureIntent>{let plan=Plan::from_gestures(roads);PlanHistory::new().and_then(std::iter::once(&plan))}
    fn signals(result:&PlanResult<CBPrototypeKind>)->usize{result.prototypes.values().filter(|p|match p.kind{CBPrototypeKind::Road(RoadPrototype::Intersection(ref i))=>i.is_signalized_junction(),_=>false}).count()}
    fn switch_count(result:&PlanResult<CBPrototypeKind>)->usize{result.prototypes.values().filter(|p|matches!(p.kind,CBPrototypeKind::Road(RoadPrototype::SwitchLane(_)))).count()}
    fn paved(result:&PlanResult<CBPrototypeKind>)->usize{result.prototypes.values().filter(|p|matches!(p.kind,CBPrototypeKind::Road(RoadPrototype::PavedArea(_)))).count()}
    fn transition_chain(plan:&GradeSeparatedRoadPlan,level:RoadLevel,forward:bool){
        let into=plan.transitions.iter().find(|r|r.from.level==RoadLevel::Ground&&r.to.level==level&&(r.path.start().y<r.path.end().y)==forward).unwrap();
        let out=plan.transitions.iter().find(|r|r.from.level==level&&r.to.level==RoadLevel::Ground&&(r.path.start().y<r.path.end().y)==forward).unwrap();
        assert_eq!(into.to.flat_lane,out.from.flat_lane,"native plateau lane connects both approach seams");
        assert!(plan.level(RoadLevel::Ground).prototypes.get(into.from.flat_lane).is_some());
        assert!(plan.level(RoadLevel::Ground).prototypes.get(out.to.flat_lane).is_some());
        assert!(plan.level(level).prototypes.get(into.to.flat_lane).is_some());
        assert!((into.grade()-MAX_GRADE).abs()<0.0001);
        assert!((into.height_at(into.path.length()/2.0)-level.height()/2.0).abs()<0.001);
        assert!((out.height_at(out.path.length()/2.0)-level.height()/2.0).abs()<0.001);
    }
    #[test]
    fn ordinary_level_keeps_native_prototype_ids_and_intersection(){
        let h=history(vec![road((-150.0,0.0),(150.0,0.0),RoadVerticalProfile::Ground,1),road((0.0,-150.0),(0.0,150.0),RoadVerticalProfile::Ground,1)]);
        let native=calculate_prototypes(&h,&PlanResult::new()).unwrap();let separated=calculate_grade_separated_plan(&h).unwrap();
        let a:HashSet<_>=native.into_iter().map(|p|p.id).collect();let b:HashSet<_>=separated.level(RoadLevel::Ground).prototypes.values().map(|p|p.id).collect();assert_eq!(a,b);
        assert_eq!(signals(separated.level(RoadLevel::Ground)),1);assert!(separated.transitions.is_empty());
        let g=GestureID::new();assert_eq!(PrototypeID::from_influences((g,1u8)),PrototypeID::from_influences((RoadSectionKey::ordinary(g),1u8)));
        let bridge=RoadSectionKey{gesture:g,ordinal:3,profile:RoadVerticalProfile::Bridge};
        let tunnel=RoadSectionKey{gesture:g,ordinal:3,profile:RoadVerticalProfile::Tunnel};
        assert_ne!(PrototypeID::from_influences(bridge),PrototypeID::from_influences(tunnel),"profile type contributes to the split section identity");
    }
    #[test]
    fn bridge_and_tunnel_partition_native_junctions_and_seams() {
        for &(profile,level) in [(RoadVerticalProfile::Bridge,RoadLevel::Bridge),(RoadVerticalProfile::Tunnel,RoadLevel::Tunnel)].iter(){
            let h=history(vec![road((-150.0,0.0),(150.0,0.0),RoadVerticalProfile::Ground,1),road((0.0,-150.0),(0.0,150.0),profile,1)]);
            let p=calculate_grade_separated_plan(&h).unwrap();assert_eq!(signals(p.level(RoadLevel::Ground)),0);assert_eq!(signals(p.level(level)),0);
            assert_eq!(p.transitions.len(),4);assert_eq!(p.reserved_approach_areas.len(),2);assert_eq!(paved(p.level(level)),0);
            let seam_ids:HashSet<_>=p.transitions.iter().flat_map(|r|[r.from.id,r.to.id].iter().cloned().collect::<Vec<_>>()).collect();assert_eq!(seam_ids.len(),8,"each direction/boundary has an independent seam");
            assert_eq!(paved(p.level(RoadLevel::Ground)),3,"one surface road plus two genuine ground landings; not bridge/tunnel span or ramps");
            transition_chain(&p,level,true);transition_chain(&p,level,false);
            let q=calculate_grade_separated_plan(&h).unwrap();let ids=|plan:&GradeSeparatedRoadPlan|plan.transitions.iter().map(|r|(r.id,r.from.id,r.to.id,r.from.flat_lane,r.to.flat_lane)).collect::<HashSet<_>>();assert_eq!(ids(&p),ids(&q));
            let activated=calculate_prototypes(&h,&PlanResult::new()).unwrap();
            assert!(activated.iter().any(|p|matches!(p.kind,CBPrototypeKind::Road(RoadPrototype::GradeLane(_,g)) if g.start==level || g.end==level)));
            assert!(activated.iter().any(|p|matches!(p.kind,CBPrototypeKind::Road(RoadPrototype::StructureReservation(_)))));
            assert!(activated.iter().filter(|p|matches!(p.kind,CBPrototypeKind::Road(RoadPrototype::GradeLane(_,g)) if !g.is_flat())).count()==4);
        }
    }
    #[test]
    fn coincident_cross_level_switch_geometry_is_partitioned() {
        let a=road((-15.0,0.0),(15.0,0.0),RoadVerticalProfile::Ground,2);
        let b=road((-150.0,0.0),(150.0,0.0),RoadVerticalProfile::Bridge,2);
        let ground=calculate_grade_separated_plan(&history(vec![a.clone()])).unwrap();let bridge=calculate_grade_separated_plan(&history(vec![b.clone()])).unwrap();
        let both=calculate_grade_separated_plan(&history(vec![a,b])).unwrap();
        assert!(switch_count(bridge.level(RoadLevel::Bridge))>0);assert!(switch_count(ground.level(RoadLevel::Ground))>0);
        assert_eq!(switch_count(both.level(RoadLevel::Bridge)),switch_count(bridge.level(RoadLevel::Bridge)));
        assert_eq!(switch_count(both.level(RoadLevel::Ground)),switch_count(ground.level(RoadLevel::Ground))+switch_count(bridge.level(RoadLevel::Ground)));
        assert_eq!(signals(both.level(RoadLevel::Ground)),0);assert_eq!(signals(both.level(RoadLevel::Bridge)),0);
    }
    #[test]
    fn same_level_bridge_plateaus_create_native_junction_without_ground_false_link(){
        let h=history(vec![road((-150.0,0.0),(150.0,0.0),RoadVerticalProfile::Bridge,1),road((0.0,-150.0),(0.0,150.0),RoadVerticalProfile::Bridge,1)]);
        let p=calculate_grade_separated_plan(&h).unwrap();assert_eq!(signals(p.level(RoadLevel::Bridge)),1);assert_eq!(signals(p.level(RoadLevel::Ground)),0);assert_eq!(p.transitions.len(),8);
    }
    #[test]
    fn three_native_levels_can_share_one_projected_crossing(){
        let h=history(vec![road((-180.0,0.0),(180.0,0.0),RoadVerticalProfile::Ground,1),road((0.0,-160.0),(0.0,160.0),RoadVerticalProfile::Bridge,1),road((-160.0,-160.0),(160.0,160.0),RoadVerticalProfile::Tunnel,1)]);
        let p=calculate_grade_separated_plan(&h).unwrap();
        for &level in RoadLevel::ALL.iter(){assert_eq!(signals(p.level(level)),0);}
        assert_eq!(p.transitions.len(),8);assert_eq!(p.reserved_approach_areas.len(),4);
        assert_eq!(paved(p.level(RoadLevel::Ground)),5);assert_eq!(paved(p.level(RoadLevel::Bridge)),0);assert_eq!(paved(p.level(RoadLevel::Tunnel)),0);
    }
    #[test]
    fn native_actor_grade_connections() {
        drive_all_levels(||history(vec![road((-180.0,0.0),(180.0,0.0),RoadVerticalProfile::Ground,1),
            road((0.0,-160.0),(0.0,160.0),RoadVerticalProfile::Bridge,1),
            road((-160.0,-160.0),(160.0,160.0),RoadVerticalProfile::Tunnel,1)]));
    }
    #[test]
    fn native_actors_drive_over_and_under_bends() {
        use super::curves::tests::s_bend;
        drive_all_levels(||history(vec![road((-150.0,60.0),(330.0,60.0),RoadVerticalProfile::Ground,1),
            s_bend(false,RoadVerticalProfile::Bridge,2),s_bend(true,RoadVerticalProfile::Tunnel,2)]));
    }
    /// Roads on all levels, drawn towards higher y, and not connected to each other.
    fn drive_all_levels(draw:fn()->PlanHistory<CBGestureIntent>) {
        // Real Kay actors in RAM only; ephemeral loopback listener, no city/save.
        // We inspect native Interaction graphs after actual constructor broadcasts.
        std::thread::Builder::new().stack_size(32*1024*1024).spawn(move ||{
            use kay::{ActorSystem, Networking, Tuning, Fate, TypedID};
            use super::super::super::lane::{Lane,LaneID};
            use super::super::super::lane::grade::LaneGrade;
            use super::super::super::lane::connectivity::Interaction;
            use std::{rc::Rc, cell::RefCell, collections::HashMap};
            use super::super::super::pathfinding::{LinkID,Location};
            use super::super::super::pathfinding::trip::{TripID,TripFate,take_vertical_test_results};
            use super::super::super::ui::CarRenderInfo;
            use cb_time::{actors::TemporalID, units::Instant};

            #[derive(Copy,Clone)]
            struct Capture;
            #[derive(Clone)]
            struct ActorLane { grade:LaneGrade, start:P2, end:P2, length:N, interactions:Vec<Interaction>,
                cars:Vec<CarRenderInfo>, location:Option<Location>, routes:HashSet<Location> }
            let plan=calculate_grade_separated_plan(&draw()).unwrap();
            let mut sys=Box::new(ActorSystem::new(Networking::new(0,vec!["127.0.0.1:0".to_string()],500000,2,5),Tuning::default()));
            ::setup_common(&mut sys);
            let captured=Rc::new(RefCell::new(HashMap::<LaneID,ActorLane>::new()));
            let output=captured.clone();
            sys.add_handler::<Lane,Capture,_>(move|_, lane, _|{
                output.borrow_mut().insert(lane.id,ActorLane{
                    grade:lane.construction.grade,
                    start:lane.construction.path.start(),end:lane.construction.path.end(),
                    length:lane.construction.length,
                    interactions:lane.connectivity.interactions.iter().cloned().collect(),
                    cars:lane.car_info().iter().cloned().collect(),
                    location:lane.pathfinding.location,routes:lane.pathfinding.routes.keys().cloned().collect(),
                });
                Fate::Live
            },false);
            let mut world=sys.world();
            ::cb_util::log::spawn(&mut world);
            ::parking_occupancy::spawn(&mut world);
            ::cb_planning::construction::spawn::<CBPrototypeKind>(&mut world);
            sys.process_all_messages();
            let construction=::planning::CBConstructionID::global_first(&mut world);
            for level in &plan.levels {
                for proto in level.result.prototypes.values() {
                    if let CBPrototypeKind::Road(ref r)=proto.kind {
                        r.construct_with_grade(LaneGrade::flat(proto.id,level.level),construction,&mut world);
                    }
                }
            }
            for ramp in &plan.transitions {
                RoadPrototype::Lane(LanePrototype(ramp.path.clone(),CVec::new(),ramp.surface))
                    .construct_with_grade(LaneGrade::transition(ramp),construction,&mut world);
            }
            sys.process_all_messages();
            let all=LaneID::global_broadcast(&mut world); world.send(all.as_raw(),Capture);
            sys.process_all_messages();
            assert!(!sys.panic_happened);
            let lanes=captured.borrow();
            assert!(lanes.len()>plan.transitions.len()+8);
            for actor in lanes.values() {
                for i in &actor.interactions {
                    match *i {
                        Interaction::Next{next,..}=>assert!(actor.grade.allows_next(lanes[&next].grade)),
                        Interaction::Previous{previous,..}=>assert!(lanes[&previous].grade.allows_next(actor.grade)),
                        Interaction::Conflicting{conflicting,..}=>assert!(actor.grade.can_share_level(lanes[&conflicting].grade)),
                        Interaction::Switch{to,..}=>assert!(actor.grade.can_share_level(lanes[&to].grade)),
                    }
                }
            }
            let by_proto=|proto| lanes.iter().find(|&(_,a)|a.grade.prototype==proto).map(|(id,_)|*id).unwrap();
            let reachable=|start:LaneID,target:LaneID|{
                let mut pending=vec![start];let mut visited=HashSet::new();
                while let Some(id)=pending.pop(){if id==target{return true;}if !visited.insert(id){continue;}
                    for i in &lanes[&id].interactions {match *i {Interaction::Next{next,..}=>pending.push(next),Interaction::Switch{to,..}=>pending.push(to),_=>{}}}
                }
                false
            };
            for ramp in &plan.transitions {
                let ramp_id=by_proto(ramp.id);
                let from=by_proto(ramp.from.flat_lane);let to=by_proto(ramp.to.flat_lane);
                let actor=&lanes[&ramp_id];
                assert_eq!(actor.interactions.iter().filter(|i|matches!(**i,Interaction::Previous{..})).count(),1);
                assert_eq!(actor.interactions.iter().filter(|i|matches!(**i,Interaction::Next{..})).count(),1);
                assert!(actor.interactions.iter().any(|i|matches!(*i,Interaction::Previous{previous,..} if previous==from)));
                assert!(actor.interactions.iter().any(|i|matches!(*i,Interaction::Next{next,..} if next==to)));
                assert!(!actor.grade.has_ground_frontage());
                assert!((actor.grade.profile(&ramp.path).height_at(actor.length/2.0)-ramp.height_at(ramp.path.length()/2.0)).abs()<0.001);
            }
            // Both vertical structures contain route-continuous bidirectional ramp/plateau/ramp chains.
            let bridge_mid=lanes.iter().find(|&(_,a)|a.grade.start==RoadLevel::Bridge&&a.grade.is_flat()&&a.start.y<a.end.y).map(|(id,_)|*id).unwrap();
            let tunnel_mid=lanes.iter().find(|&(_,a)|a.grade.start==RoadLevel::Tunnel&&a.grade.is_flat()&&a.start.y<a.end.y).map(|(id,_)|*id).unwrap();
            let ground_mid=lanes.iter().find(|&(_,a)|a.grade.has_ground_frontage()&&a.length>200.0).map(|(id,_)|*id).unwrap();
            assert!(!reachable(bridge_mid,tunnel_mid));assert!(!reachable(bridge_mid,ground_mid));assert!(!reachable(ground_mid,bridge_mid));assert!(!reachable(tunnel_mid,ground_mid));
            let mut tests=Vec::new();
            for &level in &[RoadLevel::Bridge,RoadLevel::Tunnel] {
                for &forward in &[true,false] {
                    let into=plan.transitions.iter().find(|r|r.from.level==RoadLevel::Ground&&r.to.level==level&&(r.path.start().y<r.path.end().y)==forward).unwrap();
                    let out=plan.transitions.iter().find(|r|r.from.level==level&&r.to.level==RoadLevel::Ground&&(r.path.start().y<r.path.end().y)==forward).unwrap();
                    assert!(reachable(by_proto(into.from.flat_lane),by_proto(out.to.flat_lane)));
                    tests.push((by_proto(into.from.flat_lane),by_proto(out.to.flat_lane),level));
                }
            }
            // This minimal fixture has no at-grade junction on any component; native
            // automatic landmarks require >=3 incoming lanes. Bootstrap exactly one
            // ordinary native landmark per independent component, via normal messages.
            // We do NOT inject route tables, cars, or force any destination.
            drop(lanes);
            // The grade components now bootstrap their own real native landmarks.
            // Legacy isolated plain ground line still needs one test-only seed.
            for &seed in &[ground_mid] {
                let link:LinkID=seed.into();
                link.join_landmark(link,Location{landmark:link,link},0,&mut world);
            }
            sys.process_all_messages();
            for _ in 0..100 { LinkID::global_broadcast(&mut world).pathfinding_tick(&mut world);sys.process_all_messages(); }
            world.send(all.as_raw(),Capture);sys.process_all_messages();
            {
                let current=captured.borrow();
                for &(from,to,_) in &tests {
                    let target=current[&to].location.expect("native destination resolved");
                    assert!(current[&from].routes.contains(&target),"native route propagated across ramp span");
                }
                let target=current[&ground_mid].location.expect("ground route location resolved");
                assert!(!current[&bridge_mid].routes.contains(&target));
            }
            let mut real_trips=Vec::new();
            for &(from,to,level) in &tests {
                let trip=TripID::spawn(from.into(),to.into(),None,None,Instant::new(0),&mut world);
                real_trips.push((trip,level));
            }
            let forbidden=TripID::spawn(bridge_mid.into(),ground_mid.into(),None,None,Instant::new(0),&mut world);
            sys.process_all_messages();
            let mut got_results=take_vertical_test_results();
            let mut elevations=HashMap::<TripID,(f32,f32)>::new();
            for tick in 1..2400 {
                TemporalID::global_broadcast(&mut world).tick(1.0,Instant::new(tick),&mut world);
                sys.process_all_messages();
                if tick%5==0 {
                    world.send(all.as_raw(),Capture);sys.process_all_messages();
                    for actor in captured.borrow().values(){
                        for car in &actor.cars {
                            let range=elevations.entry(car.trip).or_insert((car.elevation,car.elevation));
                            range.0=range.0.min(car.elevation);range.1=range.1.max(car.elevation);
                        }
                    }
                }
                got_results.extend(take_vertical_test_results());
                if got_results.len()>=real_trips.len()+1 {break;}
            }
            assert!(!sys.panic_happened);
            for &(trip,level) in &real_trips {
                let fate=got_results.iter().find(|r|r.0==trip).map(|r|r.1).expect("native car trip must finish");
                assert!(matches!(fate,TripFate::Success(_)),"native trip result: {:?}",fate);
                let (min,max)=elevations[&trip];
                if level==RoadLevel::Bridge {assert!(max>=5.99 && min<=0.01);}
                else {assert!(min<=-5.99 && max>=-0.01);}
            }
            assert!(got_results.iter().any(|&(id,fate)|id==forbidden&&matches!(fate,TripFate::NoRoute)));
        }).unwrap().join().unwrap();
    }
    #[test]
    fn native_grade_mesh_elevation_matches_actor_station() {
        use super::super::super::lane::grade::LaneGrade;
        use super::super::super::ui::{lane_mesh,lane_mesh_at_grade};
        let h=history(vec![road((0.0,-160.0),(0.0,160.0),RoadVerticalProfile::Bridge,1)]);
        let p=calculate_grade_separated_plan(&h).unwrap();
        for ramp in &p.transitions {
            let g=LaneGrade::transition(ramp);
            let flat=lane_mesh(&ramp.path);
            let elevated=lane_mesh_at_grade(&ramp.path,g);
            assert_eq!(flat.indices[..],elevated.indices[..]);
            let (mut lo,mut hi)=(f32::INFINITY,f32::NEG_INFINITY);
            for (a,b) in flat.vertices.iter().zip(elevated.vertices.iter()) {
                assert_eq!(&a.position[..2],&b.position[..2]);
                let station=(P2::new(b.position[0],b.position[1])-ramp.path.start()).dot(&ramp.path.start_direction());
                assert!((b.position[2]-g.profile(&ramp.path).height_at(station)).abs()<0.001);
                lo=lo.min(b.position[2]);hi=hi.max(b.position[2]);
            }
            assert!(lo.abs()<0.001&&(hi-6.0).abs()<0.001);
            let ordinary=lane_mesh_at_grade(&ramp.path,LaneGrade::flat(ramp.id,RoadLevel::Ground));
            assert_eq!(ordinary.vertices.iter().map(|v|v.position).collect::<Vec<_>>(),flat.vertices.iter().map(|v|v.position).collect::<Vec<_>>());
        }
    }
    #[test]
    fn ground_zone_and_parking_reservations_do_not_create_structure_frontage(){
        use land_use::zone_planning::{self,ZoneIntent,ZoneConfig,LandUse,LotOccupancy};
        use parking::{self,ParkingIntent};
        let bridge=road((0.0,-160.0),(0.0,160.0),RoadVerticalProfile::Bridge,1);
        let zone=Gesture::new(CBGestureIntent::Zone(ZoneIntent{
            boundary:EditArcLinePath::new([(-30.,-30.),(30.,-30.),(30.,30.),(-30.,30.)].iter().map(|&(x,y)|Corner::new(P2::new(x,y),None,None)).collect::<Vec<_>>(),ResolutionStrategy::AssumeLines,Closedness::AlwaysClosed),
            config:ZoneConfig{land_use:LandUse::Residential,max_height:None,set_back:None}
        }));
        let h=history(vec![bridge.clone(),(GestureID::new(),zone)]);
        let plan=calculate_grade_separated_plan(&h).unwrap();
        let land=plan.ground_land_use_plan().unwrap();
        let reserved:Vec<_>=land.prototypes.values().filter_map(|p|match p.kind{
            CBPrototypeKind::Road(RoadPrototype::StructureReservation(ref a))=>Some(a),_=>None
        }).collect();
        assert_eq!(reserved.len(),3);
        assert!(reserved.iter().any(|a|a.contains(P2::new(0.0,0.0))));
        let lots=zone_planning::calculate_prototypes(&h,&land).unwrap();
        let mut vacant=0;
        for p in lots { if let CBPrototypeKind::Lot(ref l)=p.kind { if l.occupancy==LotOccupancy::Vacant {
            vacant+=1;assert!(l.lot.road_boundaries.is_empty(),"no elevated frontage");
            for a in &reserved {assert!(!parking::overlaps(&l.lot.area,a).unwrap());}
        }}}
        assert!(vacant>0);
        let road_intent=match bridge.1.intent {CBGestureIntent::Road(ref r)=>r,_=>unreachable!()};
        assert!(parking::road_access(road_intent).is_none());
        let overlap=Gesture::new(CBGestureIntent::Parking(ParkingIntent{corners:vec![P2::new(-8.,-10.),P2::new(12.,-10.),P2::new(12.,20.),P2::new(-8.,20.)].into()}));
        let p_history=history(vec![bridge,(GestureID::new(),overlap)]);
        assert!(parking::calculate_prototypes(&p_history,&land).is_err());
    }
    #[test]
    fn normal_planning_result_activates_and_demolishes_grade_prototypes() {
        use cb_planning::PlanningLogic;
        use planning::CBPlanningLogic;
        let ground=road((-180.0,0.0),(180.0,0.0),RoadVerticalProfile::Ground,1);
        let bridge=road((0.0,-160.0),(0.0,160.0),RoadVerticalProfile::Bridge,1);
        let baseline=history(vec![ground.clone()]);
        let before=CBPlanningLogic::calculate_result(&baseline).unwrap();
        let addition=Plan::from_gestures(vec![bridge.clone()]);
        let after_history=baseline.and_then(std::iter::once(&addition));
        let after=CBPlanningLogic::calculate_result(&after_history).unwrap();
        let grade=|p:&Prototype<CBPrototypeKind>|matches!(p.kind,CBPrototypeKind::Road(RoadPrototype::GradeLane(..)|RoadPrototype::GradeSwitch(..)|RoadPrototype::GradeIntersection(..)|RoadPrototype::StructureReservation(_)));
        assert!(after.prototypes.values().any(grade));assert!(!before.prototypes.values().any(grade));
        let removal=Plan::from_gestures(vec![(bridge.0,Gesture::new(CBGestureIntent::Bulldozed))]);
        let demolished=CBPlanningLogic::calculate_result(&after_history.and_then(std::iter::once(&removal))).unwrap();
        assert!(!demolished.prototypes.values().any(grade));
        let ids=|r:&PlanResult<CBPrototypeKind>|r.prototypes.values().map(|p|p.id).collect::<HashSet<_>>();
        let road_ids=|r:&PlanResult<CBPrototypeKind>|r.prototypes.values().filter(|p|matches!(p.kind,CBPrototypeKind::Road(_))).map(|p|p.id).collect::<HashSet<_>>();
        assert_eq!(road_ids(&before),road_ids(&demolished));
        assert!(ids(&before).is_subset(&ids(&demolished)) || road_ids(&before)==road_ids(&demolished));
        let invalid=history(vec![ground,road((0.0,-90.0),(0.0,90.0),RoadVerticalProfile::Tunnel,1)]);
        assert!(CBPlanningLogic::calculate_result(&invalid).is_err());
    }
    #[test]
    fn transition_identity_tracks_exact_adjacent_ground_lane_seam_replans() {
        let bridge=road((-160.0,0.0),(160.0,0.0),RoadVerticalProfile::Bridge,1);
        let before=history(vec![bridge]);
        let a=calculate_grade_separated_plan(&before).unwrap();
        let extensions=Plan::from_gestures(vec![
            road((-660.0,0.0),(-160.0,0.0),RoadVerticalProfile::Ground,1),
            road((160.0,0.0),(660.0,0.0),RoadVerticalProfile::Ground,1)]);
        let after=before.and_then(std::iter::once(&extensions));
        let b=calculate_grade_separated_plan(&after).unwrap();
        let check=|old:&GradeSeparatedRoadPlan,new:&GradeSeparatedRoadPlan|{
            let mut changed=0;
            for x in &old.transitions {
                let y=new.transitions.iter().find(|t|t.from.id==x.from.id&&t.to.id==x.to.id).expect("same physical directional ramp");
                let same_binding=x.from.flat_lane==y.from.flat_lane&&x.to.flat_lane==y.to.flat_lane;
                if same_binding {assert_eq!(x.id,y.id,"unchanged seam keeps transition identity");}
                else {changed+=1;assert_ne!(x.id,y.id,"changed exact seam target requires reconstructing ramp actor");}
            }
            changed
        };
        assert!(check(&a,&b)>0,"adjacent road attachment changes native lead-lane bindings");
        // Unrelated gestures can reorder compact history and planar influence calculation.
        // A replan may keep or change a lead identity; the ramp must always agree.
        let unrelated=Plan::from_gestures((0..32).map(|_|(GestureID::new(),Gesture::new(CBGestureIntent::Bulldozed))).collect::<Vec<_>>());
        let c=calculate_grade_separated_plan(&after.and_then(std::iter::once(&unrelated))).unwrap();
        check(&b,&c);
    }

    #[test]
    fn invalid_short_and_mid_ramp_crossing_are_blocked(){
        let short=history(vec![road((0.0,-100.0),(0.0,100.0),RoadVerticalProfile::Bridge,1)]);assert!(calculate_grade_separated_plan(&short).is_err());
        let overlap=history(vec![road((0.0,-150.0),(0.0,150.0),RoadVerticalProfile::Bridge,1),road((-100.0,100.0),(100.0,100.0),RoadVerticalProfile::Ground,1)]);assert!(calculate_grade_separated_plan(&overlap).is_err());
        let tight=Gesture::new(CBGestureIntent::Road(RoadIntent::new(vec![Corner::new(P2::new(0.0,-200.0),None,None),Corner::new(P2::new(0.0,0.0),None,None),Corner::new(P2::new(40.0,0.0),None,None),Corner::new(P2::new(40.0,-200.0),None,None)],RoadLaneConfig::bounded(1,1,RoadSurface::Asphalt)).with_vertical_profile(RoadVerticalProfile::Tunnel)));
        let h=history(vec![(GestureID::new(),tight)]);assert!(calculate_grade_separated_plan(&h).is_err());
    }
}
