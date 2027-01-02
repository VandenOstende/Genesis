use stdweb::serde::Serde;
use kay::{World, Actor, External, ActorSystem, TypedID};
use compact::{CHashMap};
use std::collections::{HashMap, HashSet};
use descartes::{LinePath, P2, EditArcLinePath, ResolutionStrategy, Closedness};
use mesh_batcher::MeshGrouper;
use cb_planning::{
    Project, GestureID, StepID, VersionedGesture, PrototypeID, PlanHistory, PlanResult, PlanHistoryUpdate, ProjectUpdate,
    PlanResultUpdate, ActionGroups, Action, Prototype,
};
use cb_planning::plan_manager::ProjectID;
use cb_planning::plan_manager::ui::{PlanningUI, PlanningUIID};
use planning::{CBPlanningLogic, CBPlanManagerID, CBGestureIntent, CBPrototypeKind};
use land_use::zone_planning::{LandUse, LAND_USES, ZoneIntent, ZoneConfig};
use browser_utils::{updated_groups_to_js, to_js_mesh, FrameListener, FrameListenerID};

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use stdweb::js_export;
use SYSTEM;

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn start_new_gesture(
    project_id: Serde<ProjectID>,
    gesture_id: Serde<GestureID>,
    intent: Serde<CBGestureIntent>,
) {
    let mut intent = intent.0;
    if let CBGestureIntent::Road(ref mut road) = intent { road.lane_config = road.lane_config.normalized(); }
    let system = unsafe { &mut *SYSTEM };
    let world = &mut system.world();
    CBPlanManagerID::global_first(world).start_new_gesture(
        project_id.0,
        gesture_id.0,
        intent,
        world,
    )
}

use descartes::{Corner};

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn with_control_point_added(
    intent: Serde<CBGestureIntent>,
    point: Serde<P2>,
    add_to_end: bool,
) -> Serde<CBGestureIntent> {
    Serde(match intent.0 {
        CBGestureIntent::Road(road_intent) => CBGestureIntent::Road(RoadIntent {
            path: road_intent
                .path
                .with_corner_added(add_to_end, Corner::new(point.0, None, None)),
            ..road_intent
        }),
        CBGestureIntent::Zone(zone_intent) => CBGestureIntent::Zone(ZoneIntent {
            boundary: zone_intent
                .boundary
                .with_corner_added(add_to_end, Corner::new(point.0, None, None)),
            ..zone_intent
        }),
        CBGestureIntent::Parking(mut parking) => {
            if parking.corners.len()<32 {parking.corners.push(point.0);}
            CBGestureIntent::Parking(parking)
        },
        CBGestureIntent::ActivePath(path_intent) => CBGestureIntent::ActivePath(::transport::active_path::ActivePathIntent {
            path: path_intent.path.with_corner_added(add_to_end, Corner::new(point.0,None,None)),
            ..path_intent
        }),
        other => other,
    })
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn set_intent(
    project_id: Serde<ProjectID>,
    gesture_id: Serde<GestureID>,
    intent: Serde<CBGestureIntent>,
    commit: bool,
) {
    let mut intent = intent.0;
    if let CBGestureIntent::Road(ref mut road) = intent { road.lane_config = road.lane_config.normalized(); }
    let system = unsafe { &mut *SYSTEM };
    let world = &mut system.world();
    CBPlanManagerID::global_first(world).set_intent(
        project_id.0,
        gesture_id.0,
        intent,
        commit,
        world,
    )
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn undo(project_id: Serde<ProjectID>) {
    let system = unsafe { &mut *SYSTEM };
    let world = &mut system.world();
    CBPlanManagerID::global_first(world).undo(project_id.0, world)
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn redo(project_id: Serde<ProjectID>) {
    let system = unsafe { &mut *SYSTEM };
    let world = &mut system.world();
    CBPlanManagerID::global_first(world).redo(project_id.0, world)
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn implement_project(project_id: Serde<ProjectID>) {
    let system = unsafe { &mut *SYSTEM };
    let world = &mut system.world();
    CBPlanManagerID::global_first(world).implement(project_id.0, world);
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn start_new_project(project_id: Serde<ProjectID>) {
    let system = unsafe { &mut *SYSTEM };
    let world = &mut system.world();
    CBPlanManagerID::global_first(world).start_new_project(project_id.0, world);
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn discard_project(project_id: Serde<ProjectID>) {
    let system = unsafe { &mut *SYSTEM };
    let world = &mut system.world();
    CBPlanManagerID::global_first(world).discard_project(project_id.0, world);
}

use transport::transport_planning::{RoadIntent, RoadLaneConfig, RoadSurface};
use transport::transport_planning::vertical_planning::{RoadVerticalProfile,calculate_grade_separated_plan,explain};
mod structure_preview;

// Browser uses the same native parking geometry and road footprint math as
// the authoritative simulation. Only actual accepted master gestures render
// as constructed sites, not speculative previews or counterfeit parked cars.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn parking_visual(intent: Serde<CBGestureIntent>, context: Serde<Vec<CBGestureIntent>>) -> ::stdweb::Value {
    if let CBGestureIntent::Parking(parking)=intent.0 {
        let roads=context.0.iter().filter_map(|i|if let CBGestureIntent::Road(ref r)=*i{::parking::road_access(r)}else{None}).collect::<Vec<_>>();
        if let Some(lot)=::parking::layout(&parking,&roads){
            let mut overlap=false;
            for (road,_) in &roads {overlap|=::parking::overlaps(&lot.area,road).unwrap_or(true);}
            for item in &context.0 {
                match *item {
                    CBGestureIntent::Parking(ref p)=>if let Some(other)=::parking::layout(p,&roads){overlap|=::parking::physical_overlap(&lot,&other).unwrap_or(true);},
                    CBGestureIntent::Building(ref b)=>{overlap|=::parking::overlaps_parcel(&lot,&b.lot.area).unwrap_or(true);},
                    CBGestureIntent::Roundabout(r)=>{overlap|=::parking::overlaps_parcel(&lot,&r.bounded().area()).unwrap_or(true);},
                    _=>{},
                }
            }
            let mut markings=Mesh::empty();
            for bay in &lot.bays {
                let p=&bay.corners;
                // Thin parallel stripes around all bay edges.
                for i in 0..4 {
                    if let Some(path)=LinePath::new(vec![p[i],p[(i+1)%4]].into()) {markings+=Mesh::from_path_as_band(&path,0.12,0.0);}
                }
            }
            let gate=LinePath::new(lot.entrance.to_vec().into()).map(|p|Mesh::from_path_as_band(&p,6.0,0.0)).unwrap_or_else(Mesh::empty);
            let apron:Mesh=lot.apron.iter().map(Mesh::from_area).sum();
            return js! {return {apron:@{to_js_mesh(&apron)},area:@{Serde(&lot.area)},pavement:@{to_js_mesh(&Mesh::from_area(&lot.area))},
                markings:@{to_js_mesh(&markings)},gate:@{to_js_mesh(&gate)},capacity:@{lot.bays.len() as u32},
                connected:@{lot.connected},valid:@{lot.connected&&!overlap},overlap:@{overlap}};};
        }
    }
    ::stdweb::Value::Null
}

use transport::transport_planning::roundabout::{RoundaboutIntent, MIN_RADIUS, MAX_RADIUS};
use transport::transport_planning::roundabout_site;

/// Where a roundabout goes when the player points here.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn snap_roundabout(point: Serde<P2>, context: Serde<roundabout_site::Entries>) -> Serde<P2> {
    if !point.0.x.is_finite() || !point.0.y.is_finite() { return point; }
    Serde(roundabout_site::snap(point.0, &context.0, 20.0))
}

/// The ring as the simulation would build it, or why it does not fit.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn roundabout_visual(id: Serde<GestureID>, intent: Serde<CBGestureIntent>, context: Serde<roundabout_site::Entries>) -> ::stdweb::Value {
    let ring: RoundaboutIntent = match intent.0 { CBGestureIntent::Roundabout(r) => r.bounded(), _ => return ::stdweb::Value::Null };
    if !ring.center.x.is_finite() || !ring.center.y.is_finite() { return ::stdweb::Value::Null; }
    let area = ring.area();
    let outline = Mesh::from_path_as_band_asymmetric(area.primitives[0].boundary.path(), 1.0, 0.0, 0.0);
    let (lanes, reason) = match roundabout_site::check(id.0, ring, &context.0) {
        Ok(lanes) => (lanes.iter().map(|lane| ::transport::ui::lane_mesh(&lane.0)).sum(), None),
        Err(reason) => {
            let circle = ArcLinePath::circle(ring.center, ring.radius).map(|c| c.to_line_path());
            (circle.map(|c| Mesh::from_path_as_band(&c, 3.0, 0.0)).unwrap_or_else(Mesh::empty), Some(reason.to_owned()))
        }
    };
    js! { return { valid: @{reason.is_none()}, reason: @{reason}, lanes: @{to_js_mesh(&lanes)}, outline: @{to_js_mesh(&outline)} }; }
}

/// Why this road would stop an existing roundabout from working, if it does.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn roundabout_broken_by(id: Serde<GestureID>, intent: Serde<CBGestureIntent>, context: Serde<roundabout_site::Entries>) -> Option<String> {
    roundabout_site::broken_by(id.0, intent.0, &context.0).map(|reason| reason.to_owned())
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn roundabout_radius_limits() -> Serde<(f32, f32)> { Serde((MIN_RADIUS, MAX_RADIUS)) }

use transport::transport_planning::road_pieces;

/// Every road piece between two nodes: road, number, line, left and right edge, lanes, whole, nodes.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn road_pieces(context: Serde<roundabout_site::Entries>) -> Serde<Vec<(GestureID, usize, Vec<P2>, (f32, f32), RoadLaneConfig, bool, (P2, P2))>> {
    Serde(road_pieces::pieces(&context.0).into_iter().map(|piece|
        (piece.road, piece.index, piece.shown.points.to_vec(), road_pieces::edges(piece.config), piece.config, piece.whole, piece.nodes)).collect())
}

/// The gestures that change when these pieces get other lanes, or disappear
/// without lanes. `fresh` names the parts that a road is divided into.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn change_road_pieces(context: Serde<roundabout_site::Entries>, selected: Serde<Vec<(GestureID, usize)>>, lanes: Serde<Option<RoadLaneConfig>>,
    fresh: Serde<Vec<GestureID>>) -> ::stdweb::Value {
    let mut fresh = fresh.0.into_iter();
    match road_pieces::change(&context.0, &selected.0, lanes.0, &mut || fresh.next().expect("Enough new IDs")) {
        Ok(changed) => js! { return { changed: @{Serde(changed)}, reason: null }; },
        Err(reason) => js! { return { changed: [], reason: @{reason} }; },
    }
}

/// Why these roads cannot be put back like this, if they cannot.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn road_change_refused(context: Serde<roundabout_site::Entries>, changed: Serde<roundabout_site::Entries>) -> Option<String> {
    road_pieces::refused(&context.0, &changed.0, None).err()
}

/// The surface of one road piece.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn road_piece_mesh(points: Serde<Vec<P2>>, left: f64, right: f64) -> ::stdweb::Value {
    to_js_mesh(&LinePath::new(points.0.into()).map(|path| Mesh::from_path_as_band_asymmetric(&path, left as f32, right as f32, 0.0)).unwrap_or_else(Mesh::empty))
}

use land_use::buildings::plotted::{self, PlottedID};

/// Every building that the player can place, with its shape around the origin.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn plot_designs() -> ::stdweb::Array {
    ::stdweb::Array::from(plotted::designs().iter().map(|design| {
        let meshes = ::stdweb::Array::from(design.meshes().iter().map(|(material, mesh)|
            js! { return { material: @{material.to_string()}, mesh: @{to_js_mesh(mesh)} }; }).collect::<Vec<_>>());
        js! { return { number: @{u32::from(design.number.0)}, label: @{design.label()}, name: @{&design.name}, category: @{&design.category},
            group: @{&design.group}, lot: [@{f64::from(design.lot.0)}, @{f64::from(design.lot.1)}], meshes: @{meshes} }; }
    }).collect::<Vec<_>>())
}

/// Where this building lands when the player points here, and whether it fits.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn plot_visual(id: Serde<GestureID>, number: u32, point: Serde<P2>, turn: u32, context: Serde<roundabout_site::Entries>) -> ::stdweb::Value {
    let intent = match plotted::place(PlottedID(number as u16), point.0, (turn % 4) as u8, &context.0) { Some(i) => i, None => return ::stdweb::Value::Null };
    let reason = plotted::check(id.0, &intent, &context.0).err().map(|reason| reason.to_owned());
    let pose = plotted::pose(&intent.lot);
    let outline = Mesh::from_path_as_band_asymmetric(intent.lot.area.primitives[0].boundary.path(), 1.0, 0.0, 0.0);
    js! { return { valid: @{reason.is_none()}, reason: @{reason}, intent: @{Serde(CBGestureIntent::Building(intent))}, outline: @{to_js_mesh(&outline)},
        pose: [@{f64::from(pose.center.x)}, @{f64::from(pose.center.y)}, 0, @{f64::from(pose.along.x)}, @{f64::from(pose.along.y)}] }; }
}

/// Why this placed building does not fit, if it does not.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn plot_refused(id: Serde<GestureID>, intent: Serde<CBGestureIntent>, context: Serde<roundabout_site::Entries>) -> Option<String> {
    match intent.0 {
        CBGestureIntent::Building(ref b) => plotted::check(id.0, b, &context.0).err().map(|reason| reason.to_owned()),
        _ => Some("This is not a building".to_owned()),
    }
}

/// The placed building that this road or path would run through, if any.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn plot_blocking(id: Serde<GestureID>, intent: Serde<CBGestureIntent>, context: Serde<roundabout_site::Entries>) -> Option<String> {
    plotted::blocked_by(id.0, intent.0, &context.0)
}

/// The same resolved road bands and zone geometry used by planning. Return
/// None for incomplete gestures, natural vegetation and history tombstones.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn bulldozer_area(intent: Serde<CBGestureIntent>) -> Serde<Option<::descartes::Area>> {
    // Descartes keeps its corner vector private and AlwaysClosed::resolve
    // indexes corner zero. Validate the serialized gesture before resolving
    // geometry, especially for partially drawn or empty plans.
    let complete = js! {
        var gesture = @{Serde(&intent.0)};
        return Boolean(gesture.Building || gesture.Roundabout || (gesture.Parking && gesture.Parking.corners.length >= 3) ||
            (gesture.Road && gesture.Road.path && gesture.Road.path.corners.length >= 2) ||
            (gesture.Zone && gesture.Zone.boundary && gesture.Zone.boundary.corners.length >= 3) ||
            (gesture.ActivePath && gesture.ActivePath.path && gesture.ActivePath.path.corners.length >= 2));
    };
    if matches!(complete, ::stdweb::Value::Bool(true)) {
        Serde(::planning::bulldozer_area(&intent.0))
    } else {
        Serde(None)
    }
}

/// Fit authored road, bridge and tunnel points using Descartes' real minor arcs. Its
/// arc end tangent is radius-scaled; using that exact native tangent avoids
/// the library's degenerate biarc fallback when a straight enters a curve.
/// The serialized Corner fields are unchanged and old saved roads are not
/// rewritten. Each existing segment remains fixed as another is appended.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn fit_ground_road(intent: Serde<CBGestureIntent>, points: Serde<Vec<P2>>) -> Serde<Option<CBGestureIntent>> {
    use descartes::V2;
    let mut road=match intent.0 { CBGestureIntent::Road(r)=>r,_=>return Serde(None) };
    let pts=points.0;
    if pts.len()<2 || pts.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()){return Serde(None);}
    let chords:Vec<V2>=pts.windows(2).map(|p|p[1]-p[0]).collect();
    if chords.iter().any(|c|c.norm()<0.05||!c.norm().is_finite()){return Serde(None);}
    let mut incoming=vec![None;pts.len()];
    let mut outgoing=vec![None;pts.len()];
    let mut prior=chords[0].normalize();
    let max_turn=70.0f32.to_radians();
    for i in 0..chords.len() {
        let chord=chords[i].normalize();
        let heading=chord.y.atan2(chord.x);
        let a=prior.y.atan2(prior.x)-heading;
        let offset=a.sin().atan2(a.cos()).max(-max_turn).min(max_turn);
        let direction=if offset.abs()<0.00001 {chord} else {V2::new((heading+offset).cos(),(heading+offset).sin())};
        let arc=match ArcLinePath::arc(pts[i],direction,pts[i+1]) {Some(p)=>p,None=>return Serde(None)};
        let end=arc.end_direction();
        if !end.x.is_finite() || !end.y.is_finite() || end.norm()<0.00001 {return Serde(None);}
        outgoing[i]=Some(direction);
        incoming[i+1]=Some(end);
        prior=end.normalize();
    }
    incoming[0]=outgoing[0];
    outgoing[pts.len()-1]=incoming[pts.len()-1].map(|d|d.normalize());
    road.path=EditArcLinePath::new(pts.iter().enumerate().map(|(i,&p)|Corner::new(p,incoming[i],outgoing[i])).collect::<Vec<_>>(),ResolutionStrategy::AssumeSmooth,Closedness::NeverClosed);
    Serde(Some(CBGestureIntent::Road(road)))
}


/// Validate the same centerline used by the native planner, rather than
/// accepting Descartes' partial segment fallback as a complete street.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn road_shape_validation(intent: Serde<CBGestureIntent>, points: Serde<Vec<P2>>) -> bool {
    if points.0.len()<2 || points.0.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {return false;}
    if let CBGestureIntent::Road(ref road)=intent.0 {
        if let Some(arc)=road.path.resolve().0 {
            let path=arc.to_line_path_with_max_angle(0.12);
            let n=points.0.len();
            if (path.start()-points.0[0]).norm()>0.2 || (path.end()-points.0[n-1]).norm()>0.2 || !path.length().is_finite(){return false;}
            // A road may cross or reach itself, but not run alongside itself.
            if !::transport::transport_planning::self_crossing::allowed(&path,road.lane_config.normalized()) {return false;}

            let mut last=0.0;
            for i in 1..n {
                let p=points.0[i];
                let chord=(p-points.0[i-1]).norm();
                // Look only just ahead: a road that crosses itself passes some places twice.
                let along=if i+1==n {path.length()} else {
                    match path.subsection(last,(last+chord*1.65+0.6).min(path.length()))
                        .and_then(|ahead|ahead.project_with_max_distance(p,0.2,0.25)) { Some((s,_))=>last+s,None=>return false }
                };
                let span=along-last;
                if chord<0.05 || span<0.0 || span>chord*1.65+0.5 {return false;}
                last=along;
            }
            return true;
        }
    }
    false
}


/// Outline the actual selected/planned demolition area, rather than hiding
/// the live actors before the project has been implemented.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn bulldozer_outline(area: Serde<::descartes::Area>) -> ::stdweb::Value {
    let mut mesh = Mesh::empty();
    for primitive in &area.0.primitives {
        mesh += Mesh::from_path_as_band_asymmetric(primitive.boundary.path(), 1.5, -0.5, 0.0);
    }
    to_js_mesh(&mesh)
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn new_road_intent(n_lanes_forward: usize, n_lanes_backward: usize) -> Serde<RoadIntent> {
    new_road_intent_with_surface(n_lanes_forward, n_lanes_backward, Serde(RoadSurface::Asphalt))
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn new_road_intent_with_surface(n_lanes_forward: usize, n_lanes_backward: usize, surface: Serde<RoadSurface>) -> Serde<RoadIntent> {
    Serde(RoadIntent::new(vec![], RoadLaneConfig::bounded(n_lanes_forward, n_lanes_backward, surface.0)))
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn new_road_intent_with_profile(forward:usize,backward:usize,surface:Serde<RoadSurface>,profile:Serde<RoadVerticalProfile>)->Serde<RoadIntent> {
    Serde(RoadIntent::new(vec![],RoadLaneConfig::bounded(forward,backward,surface.0)).with_vertical_profile(profile.0))
}
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn vertical_road_validation(intent:Serde<CBGestureIntent>,context:Serde<Vec<(GestureID,CBGestureIntent)>>,candidate:Serde<GestureID>)->::stdweb::Value {
    if let CBGestureIntent::Road(_) = intent.0 {
        let p=::cb_planning::Plan::from_gestures(context.0.into_iter().filter(|(id,i)|*id!=candidate.0&&matches!(*i,CBGestureIntent::Road(_))).map(|(id,i)|(id,::cb_planning::Gesture::new(i))).chain(std::iter::once((candidate.0,::cb_planning::Gesture::new(intent.0)))));
        let h=PlanHistory::new().and_then(std::iter::once(&p));
        match calculate_grade_separated_plan(&h) {
            Ok(_)=>js!{return {valid:true};},
            Err(e)=>{let reason=explain(e);js!{return {valid:false,reason:@{reason}};}}
        }
    } else { js!{return {valid:false,reason:"Not a road"};} }
}

/// Native accepted-master structural visuals; no screenshots or decorative
/// bridge substitutes. Ground roads and actual grade actors remain the renderer's
/// normal road groups. The terrain slab only covers the bounded tunnel region.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn vertical_visual_meshes(context:Serde<Vec<(GestureID,CBGestureIntent)>>)->::stdweb::Value {
    let roads:Vec<_>=context.0.into_iter().filter(|(_,i)|matches!(*i,CBGestureIntent::Road(_))).collect();
    if !roads.iter().any(|(_,i)|match *i{CBGestureIntent::Road(ref r)=>r.vertical!=RoadVerticalProfile::Ground,_=>false}) {
        return js!{return {valid:true,terrain:null,bridge:null,portals:null};};
    }
    let p=::cb_planning::Plan::from_gestures(roads.into_iter().map(|(id,r)|(id,::cb_planning::Gesture::new(r))));
    let h=PlanHistory::new().and_then(std::iter::once(&p));
    match calculate_grade_separated_plan(&h) {
        Ok(plan)=>{
            let v=plan.visual_meshes();
            let list=|meshes:&[Mesh]|::stdweb::Array::from(meshes.iter().map(to_js_mesh).collect::<Vec<_>>());
            js!{return {valid:true,terrain:@{to_js_mesh(&v.terrain)},bridge:@{list(&v.bridge)},portals:@{list(&v.portals)}};}
        }
        Err(e)=>{let reason=explain(e);js!{return {valid:false,reason:@{reason},terrain:null,bridge:null,portals:null};}}
    }
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn new_zone_intent(new_land_use: Serde<LandUse>) -> Serde<ZoneIntent> {
    Serde(ZoneIntent {
        boundary: EditArcLinePath::new(
            vec![],
            ResolutionStrategy::AssumeLines,
            Closedness::AlwaysClosed,
        ),
        config: ZoneConfig {
            land_use: new_land_use.0,
            max_height: None,
            set_back: None,
        },
    })
}

use transport::active_path::{ActivePathIntent, ActivePathKind, ActivePathPrototype, ActiveTravel};
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn new_active_path_intent(kind: Serde<ActivePathKind>) -> Serde<ActivePathIntent> { Serde(ActivePathIntent::new(kind.0)) }
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn active_path_mesh(intent: Serde<ActivePathIntent>) -> ::stdweb::Value {
    match intent.0.resolved() { Some(path)=>to_js_mesh(&Mesh::from_path_as_band(&path,intent.0.kind.width(),0.0)), None=>to_js_mesh(&Mesh::empty()) }
}
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn active_path_network(entries: Serde<Vec<(GestureID,ActivePathIntent)>>) -> Serde<Vec<ActivePathPrototype>> { Serde(::transport::active_path::network(&entries.0)) }
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn active_path_route(entries: Serde<Vec<(GestureID,ActivePathIntent)>>,from:Serde<GestureID>,to:Serde<GestureID>,mode:Serde<ActiveTravel>) -> Serde<Option<Vec<GestureID>>> {
    Serde(::transport::active_path::route(&::transport::active_path::network(&entries.0),from.0,to.0,mode.0))
}
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn snap_active_path(entries:Serde<Vec<(GestureID,ActivePathIntent)>>,kind:Serde<ActivePathKind>,point:Serde<P2>,excluded:Serde<Option<GestureID>>) -> Serde<P2> {
    Serde(::transport::active_path::snap(&entries.0,kind.0,point.0,excluded.0))
}

#[derive(Compact, Clone)]
pub struct BrowserPlanningUI {
    id: BrowserPlanningUIID,
    state: External<BrowserPlanningUINonPersistedState>,
}

impl ::std::ops::Deref for BrowserPlanningUI {
    type Target = BrowserPlanningUINonPersistedState;

    fn deref(&self) -> &BrowserPlanningUINonPersistedState {
        &self.state
    }
}

impl ::std::ops::DerefMut for BrowserPlanningUI {
    fn deref_mut(&mut self) -> &mut BrowserPlanningUINonPersistedState {
        &mut self.state
    }
}

pub struct BrowserPlanningUINonPersistedState {
    // TODO: replace these with only known states and store them in JS only
    master_plan: PlanHistory<CBGestureIntent>,
    marked_road_steps: HashMap<GestureID, StepID>,
    projects: HashMap<ProjectID, Project<CBGestureIntent>>,
    result_preview: PlanResult<CBPrototypeKind>,
    // Exactly the road prototypes whose meshes are in the construction preview.
    previewed_road_prototypes: HashSet<PrototypeID>,
    awaiting_preview_update: bool,
    awaiting_plans_update: bool,

    // planning geometry
    surface_groupers: HashMap<RoadSurface, MeshGrouper<PrototypeID>>,
    lanes_to_construct_marker_grouper: MeshGrouper<PrototypeID>,
    lanes_to_construct_marker_gaps_grouper: MeshGrouper<PrototypeID>,
    zone_groupers: HashMap<LandUse, MeshGrouper<PrototypeID>>,
    zone_outline_groupers: HashMap<LandUse, MeshGrouper<PrototypeID>>,
    building_outlines_grouper: MeshGrouper<PrototypeID>,
}

use descartes::ArcLinePath;
use michelangelo::{Mesh};
use dimensions::CONTROL_POINT_HANDLE_RADIUS;

pub fn static_meshes() -> Vec<(&'static str, Mesh)> {
    let dot_mesh = Mesh::from_path_as_band(
        &ArcLinePath::circle(P2::new(0.0, 0.0), CONTROL_POINT_HANDLE_RADIUS)
            .unwrap()
            .to_line_path(),
        0.3,
        0.2,
    );

    let split_mesh = Mesh::from_path_as_band(
        &LinePath::new(vec![P2::new(0.0, -10.0), P2::new(0.0, 10.0)].into()).unwrap(),
        0.3,
        0.2,
    );

    let change_n_lanes_mesh = Mesh::from_path_as_band(
        &LinePath::new(vec![P2::new(-3.0, 0.0), P2::new(3.0, 0.0)].into()).unwrap(),
        0.3,
        0.2,
    );

    vec![
        ("GestureDot", dot_mesh),
        ("GestureSplit", split_mesh),
        ("GestureChangeNLanes", change_n_lanes_mesh),
    ]
}

impl BrowserPlanningUI {
    pub fn spawn(id: BrowserPlanningUIID, _world: &mut World) -> BrowserPlanningUI {
        {
            for (name, mesh) in static_meshes() {
                js! { @(no_return)
                    window.cbReactApp.boundSetState(oldState => update(oldState, {
                        planning: {rendering: {staticMeshes: {
                            [@{name}]: {"$set": @{to_js_mesh(&mesh)}}
                        }}}
                    }));
                }
            }
        }

        BrowserPlanningUI {
            id,
            state: External::new(BrowserPlanningUINonPersistedState {
                master_plan: PlanHistory::new(),
                marked_road_steps: HashMap::new(),
                projects: HashMap::new(),
                result_preview: PlanResult::new(),
                previewed_road_prototypes: HashSet::new(),
                awaiting_preview_update: false,
                awaiting_plans_update: false,
                surface_groupers: RoadSurface::ALL.iter().map(|s| (*s, MeshGrouper::new(2000))).collect(),
                lanes_to_construct_marker_grouper: MeshGrouper::new(2000),
                lanes_to_construct_marker_gaps_grouper: MeshGrouper::new(2000),
                zone_groupers: LAND_USES
                    .iter()
                    .map(|land_use| (*land_use, MeshGrouper::new(2000)))
                    .collect(),
                zone_outline_groupers: LAND_USES
                    .iter()
                    .map(|land_use| (*land_use, MeshGrouper::new(2000)))
                    .collect(),
                building_outlines_grouper: MeshGrouper::new(2000),
            }),
        }
    }
}

impl FrameListener for BrowserPlanningUI {
    fn on_frame(&mut self, world: &mut World) {
        use stdweb::unstable::TryInto;

        // Keep one authoritative plan request in flight. Per-frame duplicate
        // requests based on stale known history could roll back accepted gestures.
        if !self.awaiting_plans_update {
            self.awaiting_plans_update = true;
            CBPlanManagerID::global_first(world).get_all_plans(
            self.id_as(),
            self.master_plan.as_known_state(),
            self.projects
                .iter()
                .map(|(project_id, project)| (*project_id, project.as_known_state()))
                .collect(),
            world,
            );
        }

        let maybe_current_project_id: Result<Serde<ProjectID>, _> = js! {
            return (window.cbReactApp.state.uiMode == "planning" &&
                window.cbReactApp.state.planning.currentProject);
        }
        .try_into();
        if let Ok(Serde(current_project_id)) = maybe_current_project_id {
            if !self.awaiting_preview_update {
                CBPlanManagerID::global_first(world).get_project_preview_update(
                    self.id_as(),
                    current_project_id,
                    self.result_preview.as_known_state(),
                    world,
                );
                self.awaiting_preview_update = true;
            }
        }
    }
}

impl PlanningUI<CBPlanningLogic> for BrowserPlanningUI {
    fn on_plans_update(
        &mut self,
        master_update: &PlanHistoryUpdate<CBGestureIntent>,
        project_updates: &CHashMap<ProjectID, ProjectUpdate<CBGestureIntent>>,
        _world: &mut World,
    ) {
        self.awaiting_plans_update = false;
        if !master_update.is_empty() {
            self.master_plan.apply_update(master_update);
            let road_steps: HashMap<GestureID, StepID> = self.master_plan.gestures.pairs()
                .filter_map(|(id, VersionedGesture(gesture, step))|
                    match gesture.intent {
                        CBGestureIntent::Road(_) | CBGestureIntent::Roundabout(_) => Some((*id,*step)), _ => None })
                .collect();
            // The master also changes for vegetation and buildings. Do not
            // rerun road geometry unless a real road gesture has changed.
            if self.marked_road_steps != road_steps {
                let meshes = ::transport::transport_planning::straight_join_marking_meshes(&self.master_plan)
                    .unwrap_or_else(|_| Vec::new());
                let join_markers = ::stdweb::Array::from(meshes.iter().map(to_js_mesh).collect::<Vec<_>>());
                self.marked_road_steps = road_steps;
                js! { @(no_return)
                    window.cbReactApp.boundSetState(oldState => update(oldState, {
                        transport: { rendering: { joinMarkerMeshes: {"$set": @{join_markers}} } }
                    }));
                }
            }

            js! { @(no_return)
                window.cbReactApp.boundSetState(oldState => update(oldState, {
                    planning: {
                        master: {"$set": @{Serde(&self.master_plan)}},
                    }
                }));
                console.log("Got master plan update");
            }
        }
        for (project_id, project_update) in project_updates.pairs() {
            match project_update {
                ProjectUpdate::None => {}
                ProjectUpdate::ChangedOngoing(new_ongoing) => {
                    js! { @(no_return)
                        window.cbReactApp.boundSetState(oldState => update(oldState, {
                            planning: {
                                projects: {
                                    [@{Serde(*project_id)}]: {
                                        ongoing: {"$set": @{Serde(new_ongoing)}}
                                    }
                                }
                            }
                        }));
                        console.log("Changed ongoing project");
                    }
                    self.projects
                        .get_mut(project_id)
                        .expect("Should already have project")
                        .set_ongoing_step(new_ongoing.clone());
                }
                ProjectUpdate::ChangedCompletely(new_project) => {
                    js! { @(no_return)
                        window.cbReactApp.boundSetState(oldState => update(oldState, {
                            planning: {
                                projects: {
                                    [@{Serde(*project_id)}]: {"$set": @{Serde(new_project)}}
                                }
                            }
                        }));
                        console.log("Replaced ongoing project");
                    }
                    self.projects.insert(*project_id, new_project.clone());
                }
                ProjectUpdate::Removed => {
                    js! { @(no_return)
                       window.cbReactApp.boundSetState(oldState => update(oldState, {
                           planning: {
                               projects: {
                                   "$unset": [@{Serde(*project_id)}]
                               }
                           }
                       }));
                       console.log("Removed ongoing project");
                    }
                    self.projects.remove(project_id);
                }
            }
        }
    }

    fn on_project_preview_update(
        &mut self,
        _project_id: ProjectID,
        effective_history: &PlanHistory<CBGestureIntent>,
        result_update: &PlanResultUpdate<CBPrototypeKind>,
        new_actions: &ActionGroups,
        _world: &mut World,
    ) {
        use transport::transport_planning::{
            RoadPrototype, LanePrototype, SwitchLanePrototype, IntersectionPrototype,
        };
        use transport::ui::{lane_mesh, marker_mesh, switch_marker_gap_mesh,lane_mesh_at_grade,elevate_mesh};
        use land_use::zone_planning::{LotPrototype, LotOccupancy};

        let mut lanes_to_construct_add: HashMap<RoadSurface, _> = RoadSurface::ALL.iter().map(|s| (*s, Vec::new())).collect();
        let mut lanes_to_construct_rem: HashMap<RoadSurface, _> = RoadSurface::ALL.iter().map(|s| (*s, Vec::new())).collect();

        let mut lanes_to_construct_marker_add = Vec::new();
        let mut lanes_to_construct_marker_rem = Vec::new();

        let mut lanes_to_construct_marker_gaps_add = Vec::new();
        let mut lanes_to_construct_marker_gaps_rem = Vec::new();

        let mut zones_add: HashMap<LandUse, _> = LAND_USES
            .iter()
            .map(|land_use| (*land_use, Vec::new()))
            .collect();
        let mut zones_rem: HashMap<LandUse, _> = LAND_USES
            .iter()
            .map(|land_use| (*land_use, Vec::new()))
            .collect();

        let mut zone_outlines_add: HashMap<LandUse, _> = LAND_USES
            .iter()
            .map(|land_use| (*land_use, Vec::new()))
            .collect();
        let mut zone_outlines_rem: HashMap<LandUse, _> = LAND_USES
            .iter()
            .map(|land_use| (*land_use, Vec::new()))
            .collect();

        let mut building_outlines_add = Vec::new();
        let mut building_outlines_rem = Vec::new();

        for prototype_id in &result_update.prototypes_to_drop {
            let prototype = self
                .result_preview
                .prototypes
                .get(*prototype_id)
                .expect("Should have prototype about to be dropped");

            match prototype.kind {
                CBPrototypeKind::Lot(LotPrototype {
                    ref lot, occupancy, ..
                }) => {
                    if let LotOccupancy::Occupied(_) = occupancy {
                        building_outlines_rem.push(*prototype_id)
                    }
                    for config in &lot.zone_configs {
                        zones_rem
                            .get_mut(&config.land_use)
                            .expect("Should have land use to update removes")
                            .push(*prototype_id);
                        zone_outlines_rem
                            .get_mut(&config.land_use)
                            .expect("Should have land use to update removes")
                            .push(*prototype_id);
                    }
                }
                _ => {}
            }
        }

        self.result_preview.apply_update(result_update);

        // A road stays in the plan under the same prototype once it has been
        // built, but is then no longer "to be constructed". Derive the preview
        // from the current actions instead of only from changed prototypes:
        // otherwise built roads keep their preview mesh, which then stays
        // behind at the old position when the road is moved.
        let to_construct: HashSet<PrototypeID> = new_actions.0.iter()
            .flat_map(|group| group.0.iter())
            .filter_map(|action| if let Action::Construct(id) = *action { Some(id) } else { None })
            .collect();
        for &id in self.previewed_road_prototypes.difference(&to_construct) {
            for removed in lanes_to_construct_rem.values_mut() { removed.push(id); }
            lanes_to_construct_marker_rem.push(id);
            lanes_to_construct_marker_gaps_rem.push(id);
        }
        let mut previewed_road_prototypes = HashSet::new();
        for &id in &to_construct {
            let road = match self.result_preview.prototypes.get(id) {
                Some(Prototype { kind: CBPrototypeKind::Road(road), .. }) => road,
                _ => continue,
            };
            previewed_road_prototypes.insert(id);
            if self.previewed_road_prototypes.contains(&id) { continue; }
            match *road {
                RoadPrototype::Lane(LanePrototype(ref path, _, surface)) => {
                    lanes_to_construct_add.get_mut(&surface).unwrap().push((id, lane_mesh(path)));
                    if surface.marked() {
                        let marker = marker_mesh(path);
                        lanes_to_construct_marker_add.push((id, marker.0));
                        lanes_to_construct_marker_add.push((id, marker.1));
                    }
                }
                RoadPrototype::GradeLane(LanePrototype(ref path, _, surface), grade) => {
                    lanes_to_construct_add.get_mut(&surface).unwrap().push((id, lane_mesh_at_grade(path, grade)));
                    if surface.marked() {
                        let marker = marker_mesh(path);
                        lanes_to_construct_marker_add.push((id, elevate_mesh(marker.0, path, grade)));
                        lanes_to_construct_marker_add.push((id, elevate_mesh(marker.1, path, grade)));
                    }
                }
                RoadPrototype::SwitchLane(SwitchLanePrototype(ref path, surface)) => if surface.marked() {
                    lanes_to_construct_marker_gaps_add.push((id, switch_marker_gap_mesh(path)));
                },
                RoadPrototype::GradeSwitch(SwitchLanePrototype(ref path, surface), grade) => if surface.marked() {
                    lanes_to_construct_marker_gaps_add.push((id, elevate_mesh(switch_marker_gap_mesh(path), path, grade)));
                },
                RoadPrototype::Intersection(IntersectionPrototype { ref connecting_lanes, surface, .. }) => {
                    for &LanePrototype(ref path, _, _) in connecting_lanes.values().flat_map(|lanes| lanes) {
                        lanes_to_construct_add.get_mut(&surface).unwrap().push((id, lane_mesh(path)));
                    }
                }
                RoadPrototype::GradeIntersection(IntersectionPrototype { ref connecting_lanes, surface, .. }, grade) => {
                    for &LanePrototype(ref path, _, _) in connecting_lanes.values().flat_map(|lanes| lanes) {
                        lanes_to_construct_add.get_mut(&surface).unwrap().push((id, lane_mesh_at_grade(path, grade)));
                    }
                }
                _ => {}
            }
        }
        self.previewed_road_prototypes = previewed_road_prototypes;

        for new_prototype in &result_update.new_prototypes {
            match new_prototype.kind {
                CBPrototypeKind::Lot(LotPrototype {
                    ref lot, occupancy, ..
                }) => {
                    let mesh = Mesh::from_area(&lot.area);
                    let outline_mesh = Mesh::from_path_as_band_asymmetric(
                        lot.area.primitives[0].boundary.path(),
                        1.5,
                        -0.5,
                        0.0,
                    );
                    if let LotOccupancy::Occupied(_) = occupancy {
                        let thin_outline_mesh = Mesh::from_path_as_band_asymmetric(
                            lot.area.primitives[0].boundary.path(),
                            0.75,
                            -0.25,
                            0.0,
                        );
                        building_outlines_add.push((new_prototype.id, thin_outline_mesh))
                    }
                    for config in &lot.zone_configs {
                        zones_add
                            .get_mut(&config.land_use)
                            .expect("Should have land use to update adds")
                            .push((new_prototype.id, mesh.clone()));
                        zone_outlines_add
                            .get_mut(&config.land_use)
                            .expect("Should have land use to update adds")
                            .push((new_prototype.id, outline_mesh.clone()));
                    }
                }
                _ => {}
            }
        }

        let updated_surface_groups: ::stdweb::Object = self.surface_groupers.iter_mut().map(|(surface, grouper)| {
            let rem = lanes_to_construct_rem.remove(surface).unwrap();
            let add = lanes_to_construct_add.remove(surface).unwrap();
            let js_groups = updated_groups_to_js(grouper.update(rem, add));
            let add_op: ::stdweb::Object = Some(("$add", js_groups)).into_iter().collect::<HashMap<_, _>>().into();
            (surface.name().to_owned(), add_op)
        }).collect::<HashMap<_, _>>().into();

        let updated_lanes_to_construct_marker_groups = self
            .lanes_to_construct_marker_grouper
            .update(lanes_to_construct_marker_rem, lanes_to_construct_marker_add);

        let updated_lanes_to_construct_marker_gaps_groups =
            self.lanes_to_construct_marker_gaps_grouper.update(
                lanes_to_construct_marker_gaps_rem,
                lanes_to_construct_marker_gaps_add,
            );

        let updated_zones_all_groups: ::stdweb::Object = self
            .zone_groupers
            .iter_mut()
            .map(|(land_use, grouper)| {
                let rem = zones_rem
                    .remove(land_use)
                    .expect("Should have land use removes");
                let add = zones_add
                    .remove(land_use)
                    .expect("Should have land use adds");
                let updated_groups_js = updated_groups_to_js(grouper.update(rem, add));
                let add_op: ::stdweb::Object = Some(("$add", updated_groups_js))
                    .into_iter()
                    .collect::<HashMap<_, _>>()
                    .into();
                (land_use.to_string(), add_op)
            })
            .collect::<HashMap<_, _>>()
            .into();

        let updated_zones_all_outline_groups: ::stdweb::Object = self
            .zone_outline_groupers
            .iter_mut()
            .map(|(land_use, grouper)| {
                let rem = zone_outlines_rem
                    .remove(land_use)
                    .expect("Should have land use removes");
                let add = zone_outlines_add
                    .remove(land_use)
                    .expect("Should have land use adds");
                let updated_groups_js = updated_groups_to_js(grouper.update(rem, add));
                let add_op: ::stdweb::Object = Some(("$add", updated_groups_js))
                    .into_iter()
                    .collect::<HashMap<_, _>>()
                    .into();
                (land_use.to_string(), add_op)
            })
            .collect::<HashMap<_, _>>()
            .into();

        let updated_building_outlines_groups = self
            .building_outlines_grouper
            .update(building_outlines_rem, building_outlines_add);

        #[derive(Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RoadInfo {
            center_line: LinePath,
            outline: LinePath,
            n_lanes_forward: usize,
            n_lanes_backward: usize,
            surface: RoadSurface,
            vertical:RoadVerticalProfile,
        }

        let road_infos: HashMap<GestureID, RoadInfo> =
            ::transport::transport_planning::gesture_intent_smooth_paths(effective_history)
                .into_iter()
                .map(|(gesture_id, _, road_intent, path)| {
                    (
                        gesture_id,
                        RoadInfo {
                            outline: ::descartes::Band::new_asymmetric(
                                path.clone(),
                                f32::from(road_intent.n_lanes_backward)
                                    * ::dimensions::LANE_DISTANCE
                                    + 0.4 * ::dimensions::LANE_DISTANCE,
                                f32::from(road_intent.n_lanes_forward)
                                    * ::dimensions::LANE_DISTANCE
                                    + 0.4 * ::dimensions::LANE_DISTANCE,
                            )
                            .outline()
                            .0,
                            center_line: path,
                            n_lanes_forward: road_intent.n_lanes_forward as usize,
                            n_lanes_backward: road_intent.n_lanes_backward as usize,
                            surface: road_intent.surface,
                            vertical:effective_history.gestures.get(gesture_id).map(|v|match v.0.intent{CBGestureIntent::Road(ref r)=>r.vertical,_=>RoadVerticalProfile::Ground}).unwrap_or(RoadVerticalProfile::Ground),
                        },
                    )
                })
                .collect();

        js! { @(no_return)
            window.cbReactApp.boundSetState(oldState => update(oldState, {
                planning: {rendering: {
                    currentPreview: {
                        surfaceGroups: @{updated_surface_groups},
                        lanesToConstructMarkerGroups: {
                            "$add": @{updated_groups_to_js(
                                updated_lanes_to_construct_marker_groups
                            )}
                        },
                        lanesToConstructMarkerGapsGroups: {
                            "$add": @{updated_groups_to_js(
                                updated_lanes_to_construct_marker_gaps_groups
                            )}
                        },
                        zoneGroups: @{updated_zones_all_groups},
                        zoneOutlineGroups: @{updated_zones_all_outline_groups},
                        buildingOutlinesGroup: {
                            "$add": @{updated_groups_to_js(
                                updated_building_outlines_groups
                            )}
                        },
                    },
                    roadInfos: {"$set": @{Serde(road_infos)}},
                }}
            }));
        }

        self.awaiting_preview_update = false;
    }
}

mod kay_auto;
pub use self::kay_auto::*;

pub fn setup(system: &mut ActorSystem) {
    system.register::<BrowserPlanningUI>();
    auto_setup(system);
}

pub fn spawn(world: &mut World) {
    BrowserPlanningUIID::spawn(world);
}
