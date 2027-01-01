// SPDX-License-Identifier: AGPL-3.0-only
use super::{CBGestureIntent, CBPlanningLogic, CBPrototypeKind, bulldozer_area};
use cb_planning::{Action, Gesture, GestureID, Plan, PlanHistory, PlanResult, PlanningLogic, Project, PrototypeID};
use descartes::{Area, ClosedLinePath, Closedness, Corner, EditArcLinePath, LinePath, P2, PointContainer, ResolutionStrategy};
use land_use::buildings::BuildingStyle;
use land_use::zone_planning::{BuildingIntent, LandUse, Lot, LotOccupancy, ZoneIntent, ZoneConfig};
use transport::transport_planning::{RoadIntent, RoadLaneConfig, RoadSurface};

fn rect_points(x: f32, y: f32) -> Vec<P2> {
    vec![P2::new(x,y), P2::new(x,y+30.0), P2::new(x+45.0,y+30.0), P2::new(x+45.0,y), P2::new(x,y)]
}
fn road(y: f32) -> CBGestureIntent {
    let a = P2::new(-100.0,y);
    let b = P2::new(100.0,y);
    let dir = (b-a).normalize();
    CBGestureIntent::Road(RoadIntent::new(vec![Corner::new(a,Some(dir),Some(dir)),Corner::new(b,Some(dir),Some(dir))],
        RoadLaneConfig::bounded(1,1,RoadSurface::Asphalt)))
}
fn zone(x: f32, y: f32) -> CBGestureIntent {
    let points = rect_points(x,y);
    CBGestureIntent::Zone(ZoneIntent {
        boundary: EditArcLinePath::new(points[..4].iter().map(|p|Corner::new(*p,None,None)).collect::<Vec<_>>(),
            ResolutionStrategy::AssumeLines, Closedness::AlwaysClosed),
        config: ZoneConfig { land_use: LandUse::Residential, max_height:None, set_back:None },
    })
}
fn building(x: f32, y: f32, id:u32) -> CBGestureIntent {
    let points=rect_points(x,y);
    let area=Area::new_simple(ClosedLinePath::new(LinePath::new(points.clone().into()).unwrap()).unwrap().to_clockwise());
    CBGestureIntent::Building(BuildingIntent {
        lot:Lot {
            area:area.clone(), original_area:area, original_lot_id:id,
            zone_configs:vec![ZoneConfig{land_use:LandUse::Residential,max_height:None,set_back:None}].into(),
            road_boundaries:vec![LinePath::new(vec![points[0],points[3]].into()).unwrap()].into(),
        }, building_style:BuildingStyle::FamilyHouse,
    })
}
fn latest(history:&PlanHistory<CBGestureIntent>) -> PlanResult<CBPrototypeKind> {
    CBPlanningLogic::calculate_result(history).expect("fixture plan should calculate")
}
fn exercise(target:CBGestureIntent, neighbor:CBGestureIntent, target_point:P2, neighbor_point:P2) {
    let a=GestureID::new(); let b=GestureID::new();
    assert!(bulldozer_area(&target).unwrap().contains(target_point));
    assert!(!bulldozer_area(&target).unwrap().contains(neighbor_point));
    assert!(bulldozer_area(&neighbor).unwrap().contains(neighbor_point));
    assert!(bulldozer_area(&CBGestureIntent::Bulldozed).is_none());
    let master=PlanHistory::new().and_then(std::iter::once(&Plan::from_gestures(vec![
        (a,Gesture::new(target)),(b,Gesture::new(neighbor)),
    ])));
    let before=latest(&master);
    // Compare IDs from unchanged geometry in exactly the same base step.
    let mut remove_target=Project::new();
    remove_target.set_ongoing_step(Plan::from_gestures(Some((a,Gesture::new(CBGestureIntent::Bulldozed)))));
    remove_target.start_new_step();
    let effective=master.and_then(remove_target.current_history());
    let after=latest(&effective);
    let (actions,_)=before.actions_to(&after);
    let destructed:Vec<PrototypeID>=actions.0.iter().flat_map(|group|group.0.iter()).filter_map(|act|match *act {
        Action::Destruct(id)=>Some(id),_=>None,
    }).collect();
    assert!(!destructed.is_empty(),"deleting actual planned object must produce destruction actions");
    assert!(!after.prototypes.is_empty(),"unrelated geometry must survive");
    for (id,new_proto) in after.prototypes.pairs() {
        if !before.prototypes.contains_key(*id) {
            assert!(before.prototypes.values().any(|old| new_proto.morphable_from(old)),
                "unchanged neighbor must retain its geometry via morph even if planner-generated IDs change: {:?}",new_proto.kind);
            assert!(actions.0.iter().flat_map(|group|group.0.iter()).any(|act|matches!(*act,Action::Morph(_,to) if to==*id)),
                "neighbor changed prototype ID without preserving its construction actor");
        }
    }
    assert!(destructed.iter().all(|id|!after.prototypes.contains_key(*id)));
    assert!(matches!(master.gestures.get(a).unwrap().0.intent, CBGestureIntent::Road(_) | CBGestureIntent::Zone(_) | CBGestureIntent::Building(_)));
    assert!(matches!(effective.gestures.get(a).unwrap().0.intent, CBGestureIntent::Bulldozed));
    let remain_count=after.prototypes.len();
    remove_target.undo();
    let undone=latest(&master.and_then(remove_target.current_history()));
    assert_eq!(undone.prototypes.len(),before.prototypes.len());
    assert!(before.prototypes.keys().all(|id|undone.prototypes.contains_key(*id)));
    remove_target.redo();
    let redone=latest(&master.and_then(remove_target.current_history()));
    assert_eq!(redone.prototypes.len(),remain_count);
    assert!(after.prototypes.keys().all(|id|redone.prototypes.contains_key(*id)));
}
#[test]
fn road_tombstone_destructs_only_target_and_undo_redo_restores_it() {
    exercise(road(0.0),road(120.0),P2::new(0.0,0.0),P2::new(0.0,120.0));
}
#[test]
fn zoning_tombstone_removes_only_selected_vacant_zone() {
    exercise(zone(-50.0,0.0),zone(80.0,0.0),P2::new(-30.0,15.0),P2::new(100.0,15.0));
}
#[test]
fn building_tombstone_produces_actual_lot_destruction_without_neighbor() {
    exercise(building(-50.0,0.0,8),building(80.0,0.0,9),P2::new(-30.0,15.0),P2::new(100.0,15.0));
}
#[test]
fn removing_building_keeps_zoning_for_natural_redevelopment() {
    let z=GestureID::new(); let b=GestureID::new();
    let history=PlanHistory::new().and_then(std::iter::once(&Plan::from_gestures(vec![
        (z,Gesture::new(zone(-50.0,0.0))),(b,Gesture::new(building(-50.0,0.0,42))),
    ])));
    let before=latest(&history);
    assert!(before.prototypes.values().any(|p| matches!(p.kind,CBPrototypeKind::Lot(ref lot) if matches!(lot.occupancy,LotOccupancy::Occupied(_)))));
    let after=latest(&history.and_then(std::iter::once(&Plan::from_gestures(Some((b,Gesture::new(CBGestureIntent::Bulldozed)))))));
    assert!(!after.prototypes.values().any(|p| matches!(p.kind,CBPrototypeKind::Lot(ref lot) if matches!(lot.occupancy,LotOccupancy::Occupied(_)))));
    assert!(after.prototypes.values().any(|p| matches!(p.kind,CBPrototypeKind::Lot(ref lot) if lot.occupancy==LotOccupancy::Vacant)));
}
