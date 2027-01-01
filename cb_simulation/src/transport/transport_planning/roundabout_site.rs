//! Used by the building tool: where a roundabout fits, and why it does not.
use descartes::{N, P2, LinePath, Intersect, PointContainer};
use cb_planning::{Gesture, GestureID, Plan, PlanHistory, PlanResult, PlanResultUpdate};
use compact::CVec;
use planning::{CBGestureIntent, CBPrototypeKind};
use ordered_float::OrderedFloat;

use super::{calculate_prototypes, gesture_intent_smooth_paths, LanePrototype, RoadPrototype};
use super::roundabout::{connecting_lanes, RoundaboutIntent};

pub type Entries = Vec<(GestureID, CBGestureIntent)>;

/// Everything further from the ring than this has no influence on it.
const SURROUNDINGS: N = 60.0;

pub fn road_path(intent: &CBGestureIntent) -> Option<LinePath> {
    if let CBGestureIntent::Road(ref road) = *intent {
        road.path.resolve().0.map(|path| path.to_line_path_with_max_angle(0.12))
    } else { None }
}

pub fn history(entries: Entries) -> PlanHistory<CBGestureIntent> {
    let plan = Plan::from_gestures(entries.into_iter().map(|(id, intent)| (id, Gesture::new(intent))));
    PlanHistory::new().and_then(std::iter::once(&plan))
}

fn surroundings(intent: RoundaboutIntent, entries: &[(GestureID, CBGestureIntent)]) -> Entries {
    let reach = intent.outer_radius() + SURROUNDINGS;
    entries.iter().filter(|(_, other)| match *other {
        CBGestureIntent::Road(_) => road_path(other).map_or(false, |p| p.distance_to(intent.center) < reach),
        CBGestureIntent::Roundabout(r) => (r.center - intent.center).norm() < reach + r.bounded().outer_radius(),
        CBGestureIntent::Parking(ref p) => p.corners.iter().any(|c| (c - intent.center).norm() < reach),
        CBGestureIntent::Building(ref b) => b.lot.area.primitives.iter()
            .any(|p| p.boundary.path().distance_to(intent.center) < reach),
        _ => false,
    }).cloned().collect()
}

/// The lanes of this roundabout between everything already built, or the reason
/// why it cannot be built. `entries` may contain an earlier version of it.
pub fn check(id: GestureID, intent: RoundaboutIntent, entries: &[(GestureID, CBGestureIntent)]) -> Result<Vec<LanePrototype>, &'static str> {
    if !intent.center.x.is_finite() || !intent.center.y.is_finite() || !intent.radius.is_finite() {
        return Err("Choose a place on the map");
    }
    let intent = intent.bounded();
    let area = intent.area();
    let mut near = surroundings(intent, entries);
    near.retain(|(other, _)| *other != id);
    for (_, other) in &near {
        match *other {
            CBGestureIntent::Roundabout(r) =>
                if (r.center - intent.center).norm() < intent.outer_radius() + r.bounded().outer_radius() {
                    return Err("Another roundabout is too close");
                },
            CBGestureIntent::Building(ref b) => if ::parking::overlaps(&area, &b.lot.area).unwrap_or(true) {
                return Err("A building is in the way");
            },
            _ => {}
        }
    }
    near.retain(|(_, other)| !matches!(*other, CBGestureIntent::Building(_)));
    near.push((id, CBGestureIntent::Roundabout(intent)));
    let history = history(near);
    let roads = calculate_prototypes(&history, &PlanResult::new())
        .map_err(|_| "A bridge or tunnel approach is in the way")?;
    let lanes = {
        let junction = roads.iter().filter_map(|p| match p.kind {
            CBPrototypeKind::Road(RoadPrototype::Intersection(ref i)) if i.area.contains(intent.center) => Some(i),
            _ => None,
        }).next().ok_or("Connect at least one road")?;
        connecting_lanes(intent, junction)?
    };
    let mut result = PlanResult::new();
    result.apply_update(&PlanResultUpdate { prototypes_to_drop: CVec::new(), new_prototypes: roads.into() });
    ::parking::calculate_prototypes(&history, &result).map_err(|_| "A parking lot is in the way")?;
    Ok(lanes)
}

/// Whether this change turns a working roundabout nearby into an ordinary
/// junction. Returns the reason.
pub fn broken_by(id: GestureID, change: CBGestureIntent, entries: &[(GestureID, CBGestureIntent)]) -> Option<&'static str> {
    let path = road_path(&change)?;
    let mut changed = entries.iter().filter(|(other, _)| *other != id).cloned().collect::<Entries>();
    changed.push((id, change));
    entries.iter().filter_map(|&(other, ref intent)| match *intent {
        CBGestureIntent::Roundabout(r) if path.distance_to(r.center) < r.bounded().outer_radius() + SURROUNDINGS => {
            if check(other, r, entries).is_ok() { check(other, r, &changed).err() } else { None }
        }
        _ => None,
    }).next()
}

/// The crossing or road end near this point, otherwise the nearest road.
pub fn snap(point: P2, entries: &[(GestureID, CBGestureIntent)], distance: N) -> P2 {
    let roads = gesture_intent_smooth_paths(&history(entries.iter()
        .filter(|(_, i)| road_path(i).map_or(false, |p| p.distance_to(point) < distance)).cloned().collect()))
        .into_iter().map(|(_, _, _, path)| path).collect::<Vec<_>>();
    let nearest = |points: Vec<P2>| points.into_iter().filter(|p| (p - point).norm() < distance)
        .min_by_key(|p| OrderedFloat((p - point).norm()));
    let mut crossings = Vec::new();
    for (i, a) in roads.iter().enumerate() {
        for b in &roads[i + 1..] {
            crossings.extend((a, b).intersect().iter().map(|hit| hit.position));
        }
        crossings.extend(vec![a.start(), a.end()]);
    }
    nearest(crossings)
        .or_else(|| nearest(roads.iter()
            .filter_map(|r| r.project_with_max_distance(point, distance, distance).map(|(_, p)| p)).collect()))
        .unwrap_or(point)
}

#[cfg(test)]
mod tests {
    use super::*;
    use city_tests::{building, parking, road, GestureAt};
    use land_use::buildings::BuildingStyle;

    fn entries(gestures: Vec<GestureAt>) -> Entries { gestures.into_iter().map(|(id, g)| (id, g.intent)).collect() }
    fn cross() -> Vec<GestureAt> {
        vec![road(P2::new(-150., 0.), P2::new(150., 0.)), road(P2::new(0., -150.), P2::new(0., 150.))]
    }
    fn at(x: N, y: N, radius: N) -> RoundaboutIntent { RoundaboutIntent { center: P2::new(x, y), radius } }

    #[test]
    fn explains_where_a_roundabout_fits() {
        let id = GestureID::new();
        let town = entries(cross());
        for radius in &[18., 24., 32., 40.] { assert!(check(id, at(0., 0., *radius), &town).is_ok(), "{}", radius); }
        assert_eq!(check(id, at(0., 0., 24.), &town).unwrap().len(), 16);
        assert_eq!(check(id, at(400., 0., 24.), &town).err(), Some("Connect at least one road"));
        // Halfway a road it has two arms; beside a crossing the junctions touch.
        assert!(check(id, at(90., 0., 24.), &town).is_ok());
        assert!(check(id, at(30., 0., 24.), &town).is_err());

        let with = |extra: GestureAt| { let mut all = cross(); all.push(extra); entries(all) };
        assert_eq!(check(id, at(0., 0., 24.), &with(building(0., 12., BuildingStyle::Bakery))).err(), Some("A building is in the way"));
        assert_eq!(check(id, at(0., 0., 24.), &with(parking(0., 20., 20.))).err(), Some("A parking lot is in the way"));
        assert!(check(id, at(0., 0., 24.), &with(parking(0., 60., 20.))).is_ok());
        let mut two = town.clone();
        two.push((GestureID::new(), CBGestureIntent::Roundabout(at(50., 0., 18.))));
        assert_eq!(check(id, at(0., 0., 24.), &two).err(), Some("Another roundabout is too close"));
        // An earlier version of the same roundabout does not count.
        let mut same = town;
        same.push((id, CBGestureIntent::Roundabout(at(0., 0., 18.))));
        assert!(check(id, at(0., 0., 24.), &same).is_ok());
    }

    #[test]
    fn later_roads_may_join_but_not_break_a_roundabout() {
        let mut town = entries(cross());
        town.push((GestureID::new(), CBGestureIntent::Roundabout(at(0., 0., 32.))));
        let intent = |a: P2, b: P2| road(a, b).1.intent;
        assert_eq!(broken_by(GestureID::new(), intent(P2::new(0., 0.), P2::new(106., 106.)), &town), None);
        assert_eq!(broken_by(GestureID::new(), intent(P2::new(-100., 80.), P2::new(100., 80.)), &town), None);
        assert!(broken_by(GestureID::new(), intent(P2::new(-100., 15.), P2::new(100., 15.)), &town).is_some());
        assert!(broken_by(GestureID::new(), intent(P2::new(0., 0.), P2::new(150., 20.)), &town).is_some());
    }

    #[test]
    fn snaps_to_crossings_first() {
        let town = entries(cross());
        assert!((snap(P2::new(9., 6.), &town, 20.) - P2::new(0., 0.)).norm() < 0.1);
        assert!((snap(P2::new(70., 6.), &town, 20.) - P2::new(70., 0.)).norm() < 0.1);
        assert_eq!(snap(P2::new(70., 60.), &town, 20.), P2::new(70., 60.));
    }
}
