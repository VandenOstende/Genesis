//! Buildings that the player puts on the map himself. They never develop in a
//! zone. Every building comes from `plotted.json`: add an entry with a new,
//! permanent number there and it can be built; no code is needed.
use std::collections::HashMap;
use std::sync::OnceLock;
use cb_planning::{GestureID, PlanHistory, PlanResult, PlanResultUpdate, VersionedGesture};
use compact::CVec;
use descartes::{Area, AreaError, ClosedLinePath, LinePath, N, P2, V2, WithUniqueOrthogonal};
use michelangelo::{Mesh, Vertex};
use ordered_float::OrderedFloat;

use dimensions::LANE_DISTANCE;
use land_use::zone_planning::{BuildingIntent, Lot};
use planning::{CBGestureIntent, CBPrototypeKind};
use transport::transport_planning::{RoadPrototype, roundabout_site};
use transport::transport_planning::roundabout_site::{Entries, road_path};
use transport::transport_planning::vertical_planning::RoadVerticalProfile;
use super::architecture::materials_and_props::BuildingMaterial;
use super::BuildingStyle;

/// The permanent number of a design. Saved in cities, so never reuse one.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct PlottedID(pub u16);

/// Metres; the origin is the middle of the lot, x runs along the road, y up
/// and z towards the road.
#[derive(Deserialize)]
pub struct Design {
    pub number: PlottedID,
    pub key: String,
    pub name: String,
    pub category: String,
    pub group: String,
    /// Width along the road and depth.
    pub lot: (N, N),
    parts: Vec<Part>,
    #[serde(default)]
    trees: Vec<Tree>,
}

#[derive(Deserialize)]
struct Part { material: BuildingMaterial, vertices: Vec<N>, indices: Vec<u16> }

#[derive(Deserialize)]
struct Tree { x: N, z: N, scale: N }

#[derive(Deserialize)]
struct Catalogue { buildings: Vec<Design> }

pub fn designs() -> &'static [Design] {
    static DESIGNS: OnceLock<Vec<Design>> = OnceLock::new();
    DESIGNS.get_or_init(|| ::serde_json::from_str::<Catalogue>(include_str!("plotted.json"))
        .expect("plotted.json should be valid").buildings)
}

pub fn design(id: PlottedID) -> Option<&'static Design> { designs().iter().find(|d| d.number == id) }

impl Design {
    /// "TownHall" as "Town hall".
    pub fn label(&self) -> String {
        let mut label = String::new();
        for c in self.key.chars() {
            if c.is_uppercase() && !label.is_empty() { label.push(' '); label.extend(c.to_lowercase()); } else { label.push(c); }
        }
        label
    }

    /// One mesh per material around the origin, z up. The side of the road is -y.
    pub fn meshes(&self) -> HashMap<BuildingMaterial, Mesh> {
        let mut meshes = HashMap::<BuildingMaterial, Mesh>::new();
        let mut add = |material, points: &mut Iterator<Item = (N, N, N)>, indices| {
            let mesh = Mesh::new(points.map(|(x, y, z)| Vertex { position: [x, -z, y] }).collect(), indices);
            *meshes.entry(material).or_insert_with(Mesh::empty) += mesh;
        };
        for part in &self.parts {
            add(part.material, &mut part.vertices.chunks(3).map(|p| (p[0], p[1], p[2])), part.indices.clone());
        }
        for tree in &self.trees {
            for &(material, bottom, top, lower, upper) in &[
                (BuildingMaterial::TreeTrunk, 0.0, 1.8, 0.22, 0.22),
                (BuildingMaterial::TreeCanopy, 1.7, 2.9, 1.1, 1.9),
                (BuildingMaterial::TreeCanopy, 2.9, 6.0, 1.9, 0.5),
            ] {
                let s = tree.scale;
                let ring = |radius: N, y: N| (0..6).map(move |i| {
                    let a = i as N * ::std::f32::consts::PI / 3.0;
                    (tree.x + radius * s * a.cos(), y * s, tree.z - radius * s * a.sin())
                });
                let sides = (0..6u16).flat_map(|i| { let j = (i + 1) % 6; vec![i, j, 6 + j, 6 + j, 6 + i, i] });
                let cap = (1..5u16).flat_map(|i| vec![6, 6 + i, 7 + i]);
                add(material, &mut ring(lower, bottom).chain(ring(upper, top)), sides.chain(cap).collect());
            }
        }
        meshes
    }
}

/// Where a building stands: its middle and the direction of its x axis.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Pose { pub center: P2, pub along: V2 }

fn corners(pose: Pose, (width, depth): (N, N)) -> Vec<P2> {
    let x = pose.along * (width / 2.0);
    let front = pose.along.orthogonal_right() * (depth / 2.0);
    // Clockwise, and the first two are the front: `pose` depends on it.
    vec![pose.center + x + front, pose.center - x + front, pose.center - x - front, pose.center + x - front]
}

fn rectangle(c: &[P2]) -> Area {
    Area::new_simple(ClosedLinePath::new(LinePath::new(vec![c[0], c[1], c[2], c[3], c[0]].into())
        .expect("a lot has a size")).expect("a lot is closed").to_clockwise())
}

pub fn pose(lot: &Lot) -> Pose {
    let p = &lot.original_area.primitives[0].boundary.path().points;
    Pose { center: p[0] + (p[2] - p[0]) * 0.5, along: (p[0] - p[1]).normalize() }
}

pub fn placed_meshes(id: PlottedID, lot: &Lot) -> Result<HashMap<BuildingMaterial, Mesh>, String> {
    let Pose { center, along } = pose(lot);
    let up = -along.orthogonal_right();
    Ok(design(id).ok_or_else(|| format!("Unknown building {}", id.0))?.meshes().into_iter().map(|(material, mut mesh)| {
        for vertex in mesh.vertices.iter_mut() {
            let p = center + along * vertex.position[0] + up * vertex.position[1];
            vertex.position = [p.x, p.y, vertex.position[2]];
        }
        (material, mesh)
    }).collect())
}

/// Free space between the lot and the paved area of the road.
const GAP: N = 0.25;
/// How far from a road the pointer may be to still place a building along it.
const REACH: N = 45.0;
/// As far as a lane looks for buildings that want to connect.
const MAX_LANE_DISTANCE: N = 3.0 * LANE_DISTANCE;
/// Everything further from the lot than this has no influence on it.
const SURROUNDINGS: N = 80.0;

/// The building beside the road that is closest to this point, turned a number
/// of quarters. Away from roads it just lies at the point.
pub fn place(id: PlottedID, point: P2, turn: u8, entries: &[(GestureID, CBGestureIntent)]) -> Option<BuildingIntent> {
    if !point.x.is_finite() || !point.y.is_finite() { return None; }
    let size = design(id)?.lot;
    let (frontage, depth) = if turn % 2 == 0 { size } else { (size.1, size.0) };
    let road = entries.iter().filter_map(|(_, intent)| match *intent {
        CBGestureIntent::Road(ref road) if road.vertical == RoadVerticalProfile::Ground =>
            road_path(intent).map(|path| (path.distance_to(point), path, ::parking::road_sides(road))),
        _ => None,
    }).filter(|(distance, _, sides)| *distance < REACH + depth / 2.0 + sides.0.max(sides.1))
        .min_by_key(|(distance, ..)| OrderedFloat(*distance));

    // The middle of the edge at the road, and the direction away from the road.
    let (edge, away) = if let Some((_, path, (left, right))) = road {
        let length = path.length();
        let nearest = path.project_with_tolerance(point, 0.5).map(|(along, _)| along)
            .unwrap_or_else(|| if (point - path.start()).norm() < (point - path.end()).norm() { 0.0 } else { length });
        let along = if length > frontage { nearest.max(frontage / 2.0).min(length - frontage / 2.0) } else { length / 2.0 };
        let (origin, direction) = (path.along(along), path.direction_along(along));
        let (side, half_width) = if (point - origin).dot(&direction.orthogonal_right()) >= 0.0 { (1.0, right) } else { (-1.0, left) };
        let away = direction.orthogonal_right() * side;
        // In a bend the road may come closer beside the middle.
        let shift = (-(frontage as i32)..=frontage as i32).filter_map(|s| {
            let s = along + s as N;
            if s < 0.0 || s > length { return None; }
            let border = path.along(s) + path.direction_along(s).orthogonal_right() * (side * half_width) - origin;
            if border.dot(&direction).abs() <= frontage / 2.0 + 1.0 { Some(border.dot(&away)) } else { None }
        }).fold(half_width, N::max);
        (origin + away * (shift + GAP), away)
    } else {
        let away = V2::new(0.0, 1.0);
        (point - away * (depth / 2.0), away)
    };

    let mut along = away.orthogonal_right();
    along = -along;
    // The front of an unturned building is at the road.
    if along.orthogonal_right().dot(&away) > 0.0 { along = -along; }
    for _ in 0..turn % 4 { along = along.orthogonal_right(); }
    let corners = corners(Pose { center: edge + away * (depth / 2.0), along }, size);
    let area = rectangle(&corners);
    let half = away.orthogonal_right() * (frontage / 2.0);
    Some(BuildingIntent {
        building_style: BuildingStyle::Plotted(id),
        lot: Lot {
            area: area.clone(), original_area: area,
            original_lot_id: corners[0].x.to_bits() ^ corners[0].y.to_bits().rotate_left(16),
            zone_configs: CVec::new(),
            road_boundaries: vec![LinePath::new(vec![edge - half, edge + half].into())?].into(),
        },
    })
}

fn radius(lot: &Lot) -> N {
    let p = &lot.original_area.primitives[0].boundary.path().points;
    (p[2] - p[0]).norm() / 2.0
}

/// Everything except buildings that is built close to this lot.
fn surroundings(id: GestureID, lot: &Lot, entries: &[(GestureID, CBGestureIntent)]) -> Result<PlanResult<CBPrototypeKind>, &'static str> {
    let (center, reach) = (pose(lot).center, radius(lot) + SURROUNDINGS);
    let near = entries.iter().filter(|(other, intent)| *other != id && match *intent {
        CBGestureIntent::Road(_) => road_path(intent).map_or(false, |p| p.distance_to(center) < reach),
        CBGestureIntent::Roundabout(r) => (r.center - center).norm() < reach + r.bounded().outer_radius(),
        CBGestureIntent::Parking(ref p) => p.corners.iter().any(|c| (c - center).norm() < reach),
        CBGestureIntent::ActivePath(ref p) => p.resolved().map_or(false, |p| p.distance_to(center) < reach),
        _ => false,
    }).cloned().collect::<Entries>();
    let history = roundabout_site::history(near);
    let mut result = PlanResult::new();
    for &(step, reason) in &[
        (::transport::transport_planning::calculate_prototypes as fn(&_, &_) -> _, "A bridge or tunnel approach is in the way"),
        (::parking::calculate_prototypes, "A parking lot is in the way"),
        (::transport::active_path::calculate_prototypes, "A path is in the way"),
    ] {
        let new: Vec<_> = step(&history, &result).map_err(|_| reason)?;
        result.apply_update(&PlanResultUpdate { prototypes_to_drop: CVec::new(), new_prototypes: new.into() });
    }
    Ok(result)
}

fn in_the_way(lot: &Lot, built: &PlanResult<CBPrototypeKind>) -> Option<&'static str> {
    let hits = |area: &Area| ::parking::overlaps(&lot.area, area).unwrap_or(true);
    built.prototypes.values().filter_map(|prototype| match prototype.kind {
        CBPrototypeKind::Road(RoadPrototype::PavedArea(ref a)) if hits(a) => Some("A road is in the way"),
        CBPrototypeKind::Road(RoadPrototype::StructureReservation(ref a)) if hits(a) => Some("A bridge or tunnel is in the way"),
        CBPrototypeKind::Parking(ref p) if hits(&p.area) || p.apron.iter().any(|a| hits(a)) => Some("A parking lot is in the way"),
        CBPrototypeKind::ActivePath(ref p) if hits(&p.area) => Some("A path is in the way"),
        _ => None,
    }).next()
}

/// Whether this building fits between everything already built, or why not.
pub fn check(id: GestureID, intent: &BuildingIntent, entries: &[(GestureID, CBGestureIntent)]) -> Result<(), &'static str> {
    match intent.building_style {
        BuildingStyle::Plotted(kind) if design(kind).is_some() => {}
        _ => return Err("This building is not available"),
    }
    for (other, built) in entries {
        if let CBGestureIntent::Building(ref b) = *built {
            if *other != id && ::parking::overlaps(&intent.lot.area, &b.lot.area).unwrap_or(true) {
                return Err("Another building is in the way");
            }
        }
    }
    let built = surroundings(id, &intent.lot, entries)?;
    if let Some(reason) = in_the_way(&intent.lot, &built) { return Err(reason); }
    let entrance = intent.lot.best_road_connection().0;
    let connected = built.prototypes.values().any(|prototype| match prototype.kind {
        CBPrototypeKind::Road(RoadPrototype::Lane(ref lane)) =>
            lane.0.project_with_max_distance(entrance, 0.5, MAX_LANE_DISTANCE).is_some(),
        _ => false,
    });
    if connected { Ok(()) } else { Err("Place it beside a road, away from the junction") }
}

/// The plotted building that this new or changed road or path would run
/// through. `entries` may contain an earlier version of the road.
pub fn blocked_by(id: GestureID, change: CBGestureIntent, entries: &[(GestureID, CBGestureIntent)]) -> Option<String> {
    let path = match change {
        CBGestureIntent::ActivePath(ref p) => p.resolved(),
        _ => road_path(&change),
    }?;
    let mut changed = entries.iter().filter(|(other, _)| *other != id).cloned().collect::<Entries>();
    changed.push((id, change));
    entries.iter().filter_map(|&(building, ref intent)| match *intent {
        CBGestureIntent::Building(BuildingIntent { building_style: BuildingStyle::Plotted(kind), ref lot })
            if path.distance_to(pose(lot).center) < radius(lot) + SURROUNDINGS => {
            let hit = |all: &[_]| surroundings(building, lot, all).ok().map_or(false, |built| in_the_way(lot, &built).is_some());
            if hit(&changed) && !hit(entries) { Some(design(kind).map_or_else(|| "building".to_owned(), Design::label)) } else { None }
        }
        _ => None,
    }).next()
}

/// The simulation's own guard, also against plans that were made at the same
/// moment. `left` is what roads and other sites leave of the lot; small
/// differences are allowed so that an existing city always stays editable.
pub fn guard(id: GestureID, lot: &Lot, left: Option<&Area>, history: &PlanHistory<CBGestureIntent>) -> Result<(), AreaError> {
    let refuse = |what: &str| Err(AreaError::LeftOver(format!("A placed building overlaps {}", what)));
    if left.map_or(0.0, |area| area.area().abs()) < 0.95 * lot.original_area.area().abs() { return refuse("a road or site"); }
    for (other, VersionedGesture(gesture, _)) in history.gestures.pairs() {
        if let CBGestureIntent::Building(ref b) = gesture.intent {
            if *other != id && ::parking::overlaps(&lot.original_area, &b.lot.area)? { return refuse("another building"); }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use city_tests::{building, parking, road, GestureAt};
    use cb_planning::{Gesture, Plan, PlanningLogic};
    use planning::CBPlanningLogic;
    use std::collections::HashSet;

    const TOWN_HALL: PlottedID = PlottedID(1);
    fn entries(gestures: Vec<GestureAt>) -> Entries { gestures.into_iter().map(|(id, g)| (id, g.intent)).collect() }
    fn cross() -> Entries {
        entries(vec![road(P2::new(-250., 0.), P2::new(250., 0.)), road(P2::new(0., -250.), P2::new(0., 250.))])
    }
    fn calculates(entries: &Entries) -> bool {
        let plan = Plan::from_gestures(entries.iter().cloned().map(|(id, i)| (id, Gesture::new(i))));
        CBPlanningLogic::calculate_result(&PlanHistory::new().and_then(::std::iter::once(&plan))).is_ok()
    }

    #[test]
    fn every_design_can_be_built() {
        let (mut numbers, mut keys) = (HashSet::new(), HashSet::new());
        let town = cross();
        for d in designs() {
            assert!(numbers.insert(d.number) && keys.insert(&d.key), "{} is not unique", d.key);
            assert!(d.category == "civic" || d.category == "parks", "{}", d.key);
            for (material, mesh) in d.meshes() {
                let n = mesh.vertices.len();
                assert!(n < 65_536 && mesh.indices.len() % 3 == 0 && mesh.indices.iter().all(|i| (*i as usize) < n), "{} {:?}", d.key, material);
                for v in mesh.vertices.iter() {
                    // Crowns may hang over the edge.
                    let over = if material == BuildingMaterial::TreeCanopy { 3. } else { 0.1 };
                    assert!(v.position.iter().all(|c| c.is_finite()) && v.position[0].abs() <= d.lot.0 / 2. + over
                        && v.position[1].abs() <= d.lot.1 / 2. + over && v.position[2] >= 0., "{} {:?} {:?}", d.key, material, v.position);
                }
            }
            for turn in 0..4 {
                let intent = place(d.number, P2::new(120., 30.), turn, &town).unwrap();
                assert_eq!(check(GestureID::new(), &intent, &town), Ok(()), "{} turned {}", d.key, turn);
            }
        }
        assert_eq!(design(TOWN_HALL).unwrap().label(), "Town hall");
        assert!(design(PlottedID(9999)).is_none());
    }

    #[test]
    fn lies_along_the_road_and_turns() {
        let town = cross();
        let at = |x, y, turn| place(TOWN_HALL, P2::new(x, y), turn, &town).unwrap();
        // Above the road the front looks down, and seen from there x goes right.
        let p = pose(&at(100., 30., 0).lot);
        assert!((p.along - V2::new(1., 0.)).norm() < 0.01 && (p.center.x - 100.).abs() < 0.1, "{:?}", p);
        assert!((pose(&at(100., -30., 0).lot).along - V2::new(-1., 0.)).norm() < 0.01);
        assert!((pose(&at(100., 30., 2).lot).along - V2::new(-1., 0.)).norm() < 0.01);
        for turn in 0..4 {
            let lot = at(100., 30., turn).lot;
            let (edge, into) = lot.best_road_connection();
            assert!((edge.x - 100.).abs() < 0.1 && edge.y > 3. && edge.y < 12., "{:?}", edge);
            assert!((into - V2::new(0., 1.)).norm() < 0.01);
            assert!((lot.area.area().abs() - 2000.).abs() < 1.);
            assert!((pose(&lot).center.y - edge.y - if turn % 2 == 0 { 20. } else { 25. }).abs() < 0.1);
        }
        // The far end of the road still gives a full frontage.
        assert!((pose(&at(260., 30., 0).lot).center.x - 225.).abs() < 0.1);
    }

    #[test]
    fn explains_why_a_place_does_not_fit() {
        let id = GestureID::new();
        let town = cross();
        let reason = |x, y, town: &Entries| check(id, &place(TOWN_HALL, P2::new(x, y), 0, town).unwrap(), town).err();
        let with = |extra: GestureAt| { let mut all = town.clone(); all.extend(entries(vec![extra])); all };
        assert_eq!(reason(100., 30., &town), None);
        assert_eq!(reason(150., 150., &town), Some("Place it beside a road, away from the junction"));
        assert_eq!(reason(15., 30., &town), Some("A road is in the way"));
        assert_eq!(reason(100., -30., &with(building(0., 100., BuildingStyle::FamilyHouse))), Some("Another building is in the way"));
        assert_eq!(reason(100., -30., &with(parking(0., 100., 20.))), Some("A parking lot is in the way"));
        let mut two = town.clone();
        two.push((id, CBGestureIntent::Building(place(TOWN_HALL, P2::new(100., 30.), 0, &town).unwrap())));
        assert_eq!(reason(110., 30., &two), None, "the same building may move");
        let other = place(TOWN_HALL, P2::new(110., 30.), 0, &two).unwrap();
        assert_eq!(check(GestureID::new(), &other, &two), Err("Another building is in the way"));
        let unknown = BuildingIntent { building_style: BuildingStyle::Plotted(PlottedID(9999)), ..other.clone() };
        assert!(check(GestureID::new(), &unknown, &town).is_err());
        let house = BuildingIntent { building_style: BuildingStyle::FamilyHouse, ..other };
        assert!(check(GestureID::new(), &house, &town).is_err(), "houses only develop in zones");
    }

    #[test]
    fn stays_clear_of_bends() {
        use transport::transport_planning::{RoadIntent, RoadLaneConfig, RoadSurface};
        use descartes::Corner;
        for &lanes in &[1, 3] {
            let bend = vec![(GestureID::new(), CBGestureIntent::Road(RoadIntent::new(vec![
                Corner::new(P2::new(-120., 0.), Some(V2::new(1., 0.)), Some(V2::new(1., 0.))),
                Corner::new(P2::new(0., 120.), Some(V2::new(0., 1.)), Some(V2::new(0., 1.))),
            ], RoadLaneConfig::bounded(lanes, lanes, RoadSurface::Asphalt))))];
            // Inside and outside of the bend.
            for &point in &[P2::new(-70., 70.), P2::new(0., 0.)] {
                let small = place(PlottedID(5), point, 0, &bend).unwrap();
                assert_eq!(check(GestureID::new(), &small, &bend), Ok(()), "{} lanes at {:?}", lanes, point);
            }
        }
    }

    #[test]
    fn simulation_refuses_overlap_and_roads_stay_out() {
        let mut town = cross();
        let hall = GestureID::new();
        town.push((hall, CBGestureIntent::Building(place(TOWN_HALL, P2::new(100., 30.), 0, &town).unwrap())));
        assert!(calculates(&town));
        let through = road(P2::new(100., 0.), P2::new(100., 150.));
        let beside = road(P2::new(150., 0.), P2::new(150., 150.));
        assert_eq!(blocked_by(through.0, through.1.intent.clone(), &town), Some("Town hall".to_owned()));
        assert_eq!(blocked_by(beside.0, beside.1.intent.clone(), &town), None);
        let and = |extra: GestureAt| { let mut all = town.clone(); all.extend(entries(vec![extra])); all };
        assert!(!calculates(&and(through)));
        assert!(calculates(&and(beside)));
        // Overlapping plans from elsewhere, such as a house in a zone.
        let mut twice = town.clone();
        twice.push((GestureID::new(), CBGestureIntent::Building(place(TOWN_HALL, P2::new(120., 30.), 0, &town).unwrap())));
        assert!(!calculates(&twice));
    }

    #[test]
    fn follows_the_bend_of_a_bridge() {
        use transport::transport_planning::{RoadIntent, RoadLaneConfig, RoadSurface};
        use descartes::Corner;
        // A quarter of a circle; the road below passes the middle of both the
        // bend, at (-73, 73), and the straight line between its ends, at (-125, 125).
        let bridge = (GestureID::new(), CBGestureIntent::Road(RoadIntent::new(vec![
            Corner::new(P2::new(-250., 0.), Some(V2::new(1., 0.)), Some(V2::new(1., 0.))),
            Corner::new(P2::new(0., 250.), Some(V2::new(0., 1.)), Some(V2::new(0., 1.))),
        ], RoadLaneConfig::bounded(1, 1, RoadSurface::Asphalt)).with_vertical_profile(RoadVerticalProfile::Bridge)));
        let mut town = entries(vec![road(P2::new(-225., 225.), P2::new(75., -75.))]);
        town.push(bridge.clone());
        assert!(calculates(&town));
        let id = GestureID::new();
        let reason = |x, y| check(id, &place(PlottedID(5), P2::new(x, y), 0, &town).unwrap(), &town).err();
        assert_eq!(reason(-110., 140.), None);
        assert_eq!(reason(-58., 88.), Some("A bridge or tunnel is in the way"));
        let under = CBGestureIntent::Building(place(PlottedID(5), P2::new(-58., 88.), 0, &town).unwrap());
        let before = vec![town[0].clone(), (id, under)];
        assert!(blocked_by(bridge.0, bridge.1, &before).is_some(), "the bridge stays away from the building too");
    }

    #[test]
    fn stands_beside_bus_stops_and_crossings() {
        use transport::active_path::{ActivePathIntent, ActivePathKind};
        use descartes::Corner;
        let mut town = cross();
        let mut path = ActivePathIntent::new(ActivePathKind::Shared);
        for &y in &[-60., 60.] { path.path = path.path.with_corner_added(true, Corner::new(P2::new(100., y), None, None)); }
        town.push((GestureID::new(), CBGestureIntent::ActivePath(path)));
        town.push((GestureID::new(), CBGestureIntent::BusLine(::transport::transit::BusLineIntent {
            stops: vec![P2::new(150., 4.3), P2::new(-150., -4.3)].into(), buses: 2 })));
        assert!(calculates(&town));
        let id = GestureID::new();
        let hall = |x| place(TOWN_HALL, P2::new(x, 30.), 0, &town).unwrap();
        assert_eq!(check(id, &hall(150.), &town), Ok(()));
        assert_eq!(check(id, &hall(110.), &town), Err("A path is in the way"));
        let mut all = town.clone();
        all.push((id, CBGestureIntent::Building(hall(150.))));
        assert!(calculates(&all));
    }
}
