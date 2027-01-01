//! The bridge or tunnel that is being drawn, built by the simulation's own planner.
use stdweb::serde::Serde;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use stdweb::js_export;
use descartes::Area;
use michelangelo::Mesh;
use cb_planning::{Gesture, GestureID, Plan, PlanHistory};
use planning::CBGestureIntent;
use transport::transport_planning::vertical_planning::{calculate_grade_separated_plan, explain, RoadVerticalProfile};
use browser_utils::to_js_mesh;

fn bounds(area: &Area) -> (f32, f32, f32, f32) {
    use std::f32::INFINITY;
    area.primitives.iter().flat_map(|p| p.boundary.path().points.iter())
        .fold((INFINITY, INFINITY, -INFINITY, -INFINITY), |b, p| (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y)))
}

/// Deck, piers and tunnel walls of one draft, or its plain shape and why it
/// cannot be built. Only roads near the draft can make a difference.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn structure_preview(id: Serde<GestureID>, intent: Serde<CBGestureIntent>, context: Serde<Vec<(GestureID, CBGestureIntent)>>) -> ::stdweb::Value {
    let road = match intent.0 {
        CBGestureIntent::Road(ref road) if road.vertical != RoadVerticalProfile::Ground => road.clone(),
        _ => return ::stdweb::Value::Null,
    };
    let here = match ::parking::road_area(&road) { Some(area) => bounds(&area), None => return ::stdweb::Value::Null };
    let near = context.0.into_iter().filter(|&(other, ref intent)| other != id.0 && match *intent {
        CBGestureIntent::Road(ref r) => ::parking::road_area(r).map_or(false, |area| {
            let b = bounds(&area);
            b.0 < here.2 && here.0 < b.2 && b.1 < here.3 && here.1 < b.3
        }),
        _ => false,
    });
    let gestures: Vec<_> = near.chain(Some((id.0, intent.0))).map(|(id, intent)| (id, Gesture::new(intent))).collect();
    let history = PlanHistory::new().and_then(Some(&Plan::from_gestures(gestures)));
    let meshes = |list: &[Mesh]| ::stdweb::Array::from(list.iter().map(to_js_mesh).collect::<Vec<_>>());
    match calculate_grade_separated_plan(&history) {
        Ok(plan) => {
            let v = plan.visual_meshes_of(id.0);
            js! { return { valid: true, reason: null, bridge: @{meshes(&v.bridge)}, portals: @{meshes(&v.portals)}, shape: null }; }
        }
        Err(error) => {
            let shape = ::parking::road_area(&road).map(|area| Mesh::from_area(&area)).unwrap_or_else(Mesh::empty);
            js! { return { valid: false, reason: @{explain(error)}, bridge: [], portals: [], shape: @{to_js_mesh(&shape)} }; }
        }
    }
}
