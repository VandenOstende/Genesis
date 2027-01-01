use super::*;
use super::super::tests::{history, road};
use cb_planning::{Gesture, GestureID};
use descartes::ArcLinePath;

type Stroke = (GestureID, Gesture<CBGestureIntent>);

/// A stroke as the road tool fits it: smooth arcs through the clicked points.
fn stroke(points: &[(N, N)], first: V2, vertical: RoadVerticalProfile, lanes: (usize, usize)) -> Stroke {
    let points: Vec<_> = points.iter().map(|&(x, y)| P2::new(x, y)).collect();
    let mut incoming = first;
    let mut corners = Vec::new();
    for (i, &point) in points.iter().enumerate() {
        let direction = incoming.normalize();
        corners.push(Corner::new(point, Some(incoming), Some(direction)));
        if let Some(&next) = points.get(i + 1) { incoming = ArcLinePath::arc(point, direction, next).unwrap().end_direction(); }
    }
    (GestureID::new(), Gesture::new(CBGestureIntent::Road(RoadIntent::new(corners,
        RoadLaneConfig::bounded(lanes.0, lanes.1, RoadSurface::Asphalt)).with_vertical_profile(vertical))))
}
fn bend(points: &[(N, N)], vertical: RoadVerticalProfile, lanes: (usize, usize)) -> Stroke {
    stroke(points, V2::new(points[1].0 - points[0].0, points[1].1 - points[0].1).normalize(), vertical, lanes)
}
fn arc_points(radius: N, steps: usize, step: N) -> Vec<(N, N)> {
    (0..steps).map(|i| { let a = i as N * step; (radius * a.cos(), radius * a.sin()) }).collect()
}
/// An S whose ramps are partly in a bend.
pub(in super::super) fn s_bend(mirrored: bool, vertical: RoadVerticalProfile, lanes: usize) -> Stroke {
    let points: Vec<_> = [(0.0, -100.0), (0.0, -60.0), (60.0, 60.0), (120.0, 180.0), (120.0, 260.0)].iter()
        .map(|&(x, y)| (if mirrored { 180.0 - x } else { x }, y)).collect();
    bend(&points, vertical, (lanes, lanes))
}
/// Most of a circle with the given radius.
fn circle(radius: N, vertical: RoadVerticalProfile, lanes: (usize, usize)) -> Stroke {
    stroke(&arc_points(radius, 7, 0.7854), V2::new(0.0, 1.0), vertical, lanes)
}
fn plan(roads: Vec<Stroke>) -> GradeSeparatedRoadPlan { calculate_grade_separated_plan(&history(roads)).unwrap() }
fn refusal(roads: Vec<Stroke>) -> String {
    match calculate_grade_separated_plan(&history(roads)) {
        Err(AreaError::LeftOver(reason)) => reason,
        other => panic!("expected a refusal, got {:?}", other.map(|_| "a plan")),
    }
}
fn signals(plan: &GradeSeparatedRoadPlan, level: RoadLevel) -> usize {
    plan.level(level).prototypes.values().filter(|p| match p.kind {
        CBPrototypeKind::Road(RoadPrototype::Intersection(ref i)) => i.is_signalized_junction(), _ => false }).count()
}

#[test]
fn every_lane_of_a_bend_connects_within_the_grade_and_level_with_its_neighbours() {
    for &profile in &[RoadVerticalProfile::Bridge, RoadVerticalProfile::Tunnel] {
        for &lanes in &[(1, 1), (3, 3), (6, 6), (4, 0), (1, 5)] {
            for stroke in vec![s_bend(false, profile, lanes.0), circle(75.0, profile, lanes), circle(160.0, profile, lanes)] {
                let p = plan(vec![stroke]);
                let count = p.sections[0].config.n_lanes_forward + p.sections[0].config.n_lanes_backward;
                assert_eq!(p.transitions.len(), 2 * count as usize, "every lane has both ramps");
                let ramps: Vec<_> = p.sections.iter().filter(|s| s.is_ramp()).collect();
                for t in &p.transitions {
                    assert!(t.grade() <= MAX_GRADE + 0.0003 && t.grade() > 0.03, "{}", t.grade());
                    // The height across the road is the height of the centreline there.
                    let ramp = ramps.iter().min_by_key(|s| OrderedFloat(
                        ((s.path.start() - t.path.start()).norm()).min((s.path.start() - t.path.end()).norm()))).unwrap();
                    for i in 0..=20 {
                        let station = t.path.length() * i as N / 20.0;
                        let at = t.path.along(station);
                        let along = ramp.path.segments_with_distances().map(|(s, d)| {
                            let on = (at - s.start()).dot(&s.direction()).max(0.0).min(s.length());
                            (OrderedFloat((at - s.along(on)).norm()), d[0] + on)
                        }).min_by_key(|x| x.0).unwrap().1;
                        let expected = ramp.start.height() + (ramp.end.height() - ramp.start.height()) * along / ramp.path.length();
                        assert!((t.height_at(station) - expected).abs() < 0.08, "{} {}", t.height_at(station), expected);
                    }
                }
            }
        }
    }
}

#[test]
fn a_bend_gets_longer_ramps_and_a_straight_bridge_keeps_its_old_ones() {
    let straight = plan(vec![road((0.0, -125.0), (0.0, 125.0), RoadVerticalProfile::Bridge, 6)]);
    for s in straight.sections.iter().filter(|s| s.is_ramp()) { assert!((s.path.length() - 100.0).abs() < 0.01); }
    let bent = plan(vec![circle(75.0, RoadVerticalProfile::Bridge, (6, 6))]);
    for s in bent.sections.iter().filter(|s| s.is_ramp()) {
        assert!(s.path.length() > 125.0 && s.path.length() < 145.0, "{}", s.path.length());
    }
}

#[test]
fn traffic_has_full_clearance_below_a_bend() {
    let ground = road((-150.0, 60.0), (330.0, 60.0), RoadVerticalProfile::Ground, 2);
    for &(profile, level) in &[(RoadVerticalProfile::Bridge, RoadLevel::Bridge), (RoadVerticalProfile::Tunnel, RoadLevel::Tunnel)] {
        let p = plan(vec![ground.clone(), s_bend(false, profile, 2)]);
        for &l in &[RoadLevel::Ground, level] { assert_eq!(signals(&p, l), 0, "no junction between the levels"); }
        let street = p.level(RoadLevel::Ground).prototypes.values().filter_map(|x| match x.kind {
            CBPrototypeKind::Road(RoadPrototype::PavedArea(ref a)) if a.contains(P2::new(-100.0, 60.0)) => Some(a.clone()), _ => None }).next().unwrap();
        let crossing: Vec<_> = p.sections.iter().filter(|s| s.key.profile != RoadVerticalProfile::Ground
            && ::parking::overlaps(&s.envelope(), &street).unwrap()).collect();
        assert_eq!(crossing.len(), 1);
        assert!(crossing[0].start == level && crossing[0].end == level, "the street only meets the level part");
        for s in &p.supports { assert!(!::parking::overlaps(&s.area, &street).unwrap()); }
        let v = p.visual_meshes();
        assert!(v.terrain.indices.len() % 3 == 0 && v.bridge.iter().chain(v.portals.iter()).all(|m| m.vertices.len() < 65536
            && m.vertices.iter().all(|v| v.position.iter().all(|c| c.is_finite()))));
        // Underside of the deck where the street passes, apart from the piers beside it.
        for vertex in v.bridge.iter().flat_map(|m| m.vertices.iter()).filter(|v| street.contains(P2::new(v.position[0], v.position[1]))) {
            assert!(vertex.position[2] >= 5.4, "{:?}", vertex.position);
        }
        if level == RoadLevel::Tunnel {
            assert!(v.portals.iter().flat_map(|m| m.vertices.iter()).all(|v| !street.contains(P2::new(v.position[0], v.position[1]))));
        }
    }
}

#[test]
fn the_deck_lies_just_below_every_lane_of_a_sloping_bend() {
    let p = plan(vec![circle(75.0, RoadVerticalProfile::Bridge, (6, 6))]);
    let meshes = p.visual_meshes().bridge;
    let top = |point: P2| meshes.iter().flat_map(|m| m.indices.chunks(3).filter_map(move |t| {
        let q: Vec<_> = t.iter().map(|&i| m.vertices[i as usize].position).collect();
        let cross = |a: [f32; 3], b: [f32; 3]| (b[0] - a[0]) * (point.y - a[1]) - (b[1] - a[1]) * (point.x - a[0]);
        let (u, v, w) = (cross(q[1], q[2]), cross(q[2], q[0]), cross(q[0], q[1]));
        if u < 0.0 || v < 0.0 || w < 0.0 || u + v + w < 0.0001 { return None; }
        Some((u * q[0][2] + v * q[1][2] + w * q[2][2]) / (u + v + w))
    })).fold(-100.0, N::max);
    for t in &p.transitions {
        for i in 1..60 {
            let station = t.path.length() * i as N / 60.0;
            let gap = t.height_at(station) - top(t.path.along(station));
            assert!(gap > 0.0 && gap < 0.07, "{}", gap);
        }
    }
}

#[test]
fn impossible_shapes_say_what_is_wrong() {
    let bridge = RoadVerticalProfile::Bridge;
    assert!(refusal(vec![stroke(&arc_points(50.0, 8, 0.7854), V2::new(0.0, 1.0), bridge, (1, 1))]).contains("too tight"));
    assert!(refusal(vec![bend(&[(0.0, 0.0), (0.0, 120.0)], bridge, (1, 1))]).contains("at least 250 m"));
    // A full turn that crosses its own start.
    assert!(refusal(vec![stroke(&arc_points(100.0, 10, 0.7854), V2::new(0.0, 1.0), bridge, (1, 1))]).contains("itself"));
    // Long enough when straight, too short for the longer ramps of a bend.
    let reason = refusal(vec![stroke(&arc_points(75.0, 5, 0.87), V2::new(0.0, 1.0), bridge, (6, 6))]);
    assert!(reason.contains("ramps"), "{}", reason);
}
