//! Dividing roads into pieces, and real traffic over the result.
use super::*;
use super::super::{LanePrototype, RoadSurface};
use cb_planning::Prototype;
use std::collections::HashMap;
use transport::transport_planning::roundabout::RoundaboutIntent;

fn lanes(forward: usize, backward: usize) -> RoadLaneConfig { RoadLaneConfig::bounded(forward, backward, RoadSurface::Asphalt) }
fn line(a: (N, N), b: (N, N)) -> (GestureID, CBGestureIntent) {
    let (a, b) = (P2::new(a.0, a.1), P2::new(b.0, b.1));
    let d = (b - a).normalize();
    (GestureID::new(), ground_road(vec![Corner::new(a, Some(d), Some(d)), Corner::new(b, Some(d), Some(d))], lanes(1, 1)))
}
fn bend() -> (GestureID, CBGestureIntent) {
    let arc = ArcLinePath::arc(P2::new(0., 0.), V2::new(1., 0.), P2::new(70., 50.)).unwrap();
    let out = arc.end_direction();
    (GestureID::new(), ground_road(vec![
        Corner::new(P2::new(-60., 0.), Some(V2::new(1., 0.)), Some(V2::new(1., 0.))),
        Corner::new(P2::new(0., 0.), Some(V2::new(1., 0.)), Some(V2::new(1., 0.))),
        Corner::new(P2::new(70., 50.), Some(out), Some(out.normalize()))], lanes(1, 1)))
}
fn lengths(entries: &Entries, id: GestureID) -> Vec<N> {
    pieces(entries).iter().filter(|p| p.road == id).map(|p| (p.shown.length() * 10.).round() / 10.).collect()
}
fn apply(entries: &mut Entries, selected: &[(GestureID, usize)], new: Option<RoadLaneConfig>) -> Entries {
    let changed = change(entries, selected, new, &mut GestureID::new).unwrap();
    *entries = with(entries, &changed);
    changed
}
fn roads(entries: &Entries) -> Vec<(N, (u8, u8))> {
    let mut all: Vec<_> = entries.iter().filter_map(|(_, i)| road(i).map(|r| (road_path(i).unwrap(), r.lane_config))).collect();
    all.sort_by(|a, b| a.0.start().x.partial_cmp(&b.0.start().x).unwrap());
    all.iter().map(|(p, c)| (p.length().round(), (c.n_lanes_forward, c.n_lanes_backward))).collect()
}
fn plan(entries: &Entries) -> Vec<Prototype<CBPrototypeKind>> {
    calculate_prototypes(&history(entries.clone()), &PlanResult::new()).unwrap()
}
/// Every lane that starts or ends in the open must go on, except at dead ends.
fn loose_ends(entries: &Entries, dead_ends: &[P2]) -> Vec<(P2, bool)> {
    let prototypes = plan(entries);
    let mut paths: Vec<LinePath> = vec![];
    for p in &prototypes {
        match p.kind {
            CBPrototypeKind::Road(RoadPrototype::Lane(LanePrototype(ref path, _, _))) => paths.push(path.clone()),
            CBPrototypeKind::Road(RoadPrototype::Intersection(ref i)) => paths.extend(i.connecting_lanes.values().flat_map(|l| l.iter().map(|l| l.0.clone()))),
            _ => {}
        }
    }
    let close = |a: P2, b: P2| (a - b).norm() < ::dimensions::LANE_CONNECTION_TOLERANCE;
    paths.iter().flat_map(|path| vec![(path.start(), true), (path.end(), false)])
        .filter(|(p, start)| !dead_ends.iter().any(|d| (d - p).norm() < 30.)
            && !paths.iter().any(|o| close(if *start { o.end() } else { o.start() }, *p))).collect()
}

#[test]
fn pieces_are_fifteen_metres_with_a_shorter_rest() {
    let road = line((0., 0.), (100., 0.));
    let id = road.0;
    assert_eq!(lengths(&vec![road], id), vec![15., 15., 15., 15., 15., 15., 10.]);
    let road = line((0., 0.), (48., 0.));
    let id = road.0;
    assert_eq!(lengths(&vec![road], id), vec![15., 15., 18.]);
    let road = line((0., 0.), (9., 0.));
    let id = road.0;
    assert_eq!(lengths(&vec![road], id), vec![9.]);
}

#[test]
fn a_crossing_is_a_node_and_pieces_start_at_its_edge() {
    let (a, b) = (line((-100., 0.), (100., 0.)), line((0., -100.), (0., 100.)));
    let town = vec![a.clone(), b.clone()];
    let all = pieces(&town);
    let own: Vec<&RoadPiece> = all.iter().filter(|p| p.road == a.0).collect();
    let at = own.iter().position(|p| p.to > 99.).unwrap();
    assert!((own[at].to - 100.).abs() < 0.2 && (own[at + 1].from - 100.).abs() < 0.2, "{:?}", own[at]);
    assert!(own[at + 1].shown.start().x > 3. && (own[at + 1].shown.length() - 15.).abs() < 0.1);
    // A side road that ends on this one is a node as well.
    let side = vec![a.clone(), line((20., 0.), (20., 100.))];
    assert!(pieces(&side).iter().any(|p| p.road == a.0 && (p.to - 120.).abs() < 0.2));
}

#[test]
fn one_piece_gets_wider_and_narrower_again() {
    let road = line((0., 0.), (100., 0.));
    let id = road.0;
    let mut town = vec![road];
    apply(&mut town, &[(id, 2)], Some(lanes(2, 2)));
    assert_eq!(roads(&town), vec![(30., (1, 1)), (15., (2, 2)), (55., (1, 1))]);
    assert!(change(&town, &[(id, 0)], Some(lanes(1, 1)), &mut GestureID::new).unwrap().is_empty());
    // The pieces stay where they were.
    assert_eq!(pieces(&town).iter().map(|p| (p.shown.end().x).round()).collect::<Vec<_>>(), vec![15., 30., 45., 60., 75., 90., 100.]);
    let wide = pieces(&town).into_iter().find(|p| p.config.n_lanes_forward == 2).unwrap();
    apply(&mut town, &[(wide.road, wide.index)], Some(lanes(1, 1)));
    assert_eq!(roads(&town), vec![(100., (1, 1))]);
    assert_eq!(town[0].0, id);
    assert_eq!(super::super::roundabout_site::road_path(&town[0].1).unwrap().points.len(), 2);
}

#[test]
fn pieces_disappear_from_the_middle_the_end_and_everywhere() {
    let road = line((0., 0.), (60., 0.));
    let id = road.0;
    let mut town = vec![road];
    apply(&mut town, &[(id, 1)], None);
    assert_eq!(roads(&town), vec![(15., (1, 1)), (30., (1, 1))]);
    apply(&mut town, &[(id, 0)], None);
    assert_eq!(roads(&town), vec![(30., (1, 1))]);
    let last = town[0].0;
    let changed = apply(&mut town, &[(last, 0), (last, 1)], None);
    assert!(matches!(changed[0].1, CBGestureIntent::Bulldozed) && town.is_empty());
}

#[test]
fn a_bend_keeps_its_shape() {
    let road = bend();
    let old = road_path(&road.1).unwrap();
    for piece in 0..pieces(&vec![road.clone()]).len() {
        let mut town = vec![road.clone()];
        apply(&mut town, &[(road.0, piece)], Some(lanes(2, 2)));
        for (_, intent) in &town {
            let path = road_path(intent).unwrap();
            assert!(path.points.iter().all(|p| old.distance_to(*p) < 0.15), "piece {}", piece);
        }
        assert!((town.iter().map(|t| road_path(&t.1).unwrap().length()).sum::<N>() - old.length()).abs() < 0.2);
        assert!(loose_ends(&town, &[old.start(), old.end()]).is_empty());
        let wide = pieces(&town).into_iter().find(|p| p.config.n_lanes_forward == 2).unwrap();
        apply(&mut town, &[(wide.road, wide.index)], Some(lanes(1, 1)));
        assert_eq!(town.len(), 1, "piece {}", piece);
    }
}

#[test]
fn bridges_change_as_a_whole() {
    let mut road = line((0., 0.), (300., 0.));
    if let CBGestureIntent::Road(ref mut r) = road.1 { r.vertical = RoadVerticalProfile::Bridge; }
    let id = road.0;
    let mut town = vec![road];
    assert_eq!(pieces(&town).len(), 1);
    apply(&mut town, &[(id, 0)], Some(lanes(2, 2)));
    assert_eq!(roads(&town), vec![(300., (2, 2))]);
}

#[test]
fn every_piece_of_a_town_can_change_and_stays_connected() {
    let ring = (GestureID::new(), CBGestureIntent::Roundabout(RoundaboutIntent { center: P2::new(200., 0.), radius: 20. }));
    let town = vec![line((-150., 0.), (350., 0.)), line((0., -120.), (0., 131.)), line((200., -100.), (200., 100.)),
        line((-70., 0.), (-95., 90.)), ring];
    let ends: Vec<P2> = town.iter().filter_map(|t| road_path(&t.1)).flat_map(|p| vec![p.start(), p.end()]).collect();
    assert!(loose_ends(&town, &ends).is_empty());
    let mut refusals = vec![];
    for piece in pieces(&town) {
        for &(f, b) in &[(2, 2), (3, 3), (1, 0), (2, 1)] {
            let mut next = town.clone();
            let changed = match change(&next, &[(piece.road, piece.index)], Some(lanes(f, b)), &mut GestureID::new) {
                Ok(c) => c,
                Err(reason) => { refusals.push((piece.index, f, b, reason)); continue; }
            };
            next = with(&next, &changed);
            // One-way pieces leave lanes without a way on by design.
            if f == b { let loose = loose_ends(&next, &ends); assert!(loose.is_empty(), "{:?} {:?} {:?}", piece, (f, b), loose); }
            let back: Vec<_> = pieces(&next).into_iter().filter(|p| same(p.config, lanes(f, b))).map(|p| (p.road, p.index)).collect();
            assert!(!back.is_empty());
            let restored = with(&next, &change(&next, &back, Some(lanes(1, 1)), &mut GestureID::new).unwrap());
            assert_eq!(roads(&restored), roads(&town));
        }
        let gone = with(&town, &change(&town, &[(piece.road, piece.index)], None, &mut GestureID::new).unwrap());
        plan(&gone);
    }
    println!("REFUSED {:?}", refusals);
}

#[test]
fn traffic_goes_on_over_joins_without_lights() {
    let road = line((0., 0.), (100., 0.));
    let id = road.0;
    let mut town = vec![road];
    apply(&mut town, &[(id, 2)], Some(lanes(2, 2)));
    let mut joins = 0;
    for p in plan(&town) {
        if let CBPrototypeKind::Road(RoadPrototype::Intersection(ref i)) = p.kind {
            if ![30., 45.].iter().any(|x| i.area.contains(P2::new(*x, 0.3))) { continue; } // Dead end.
            let all: Vec<_> = i.connecting_lanes.values().flat_map(|l| l.iter()).collect();
            assert_eq!(all.len(), 4);
            joins += 1;
            for lane in &all {
                // Only the two lanes that merge take turns.
                let merging: Vec<_> = all.iter().filter(|o| (o.0.end() - lane.0.end()).norm() < 0.1).collect();
                let green = |at: usize| merging.iter().filter(|l| l.1[at % l.1.len()]).count();
                assert!((0..lane.1.len()).all(|at| green(at) <= 1) && lane.1.iter().any(|green| *green));
                assert!(merging.len() == 2 || lane.1.iter().all(|green| *green));
            }
            assert!(!i.is_signalized_junction());
        }
    }
    assert_eq!(joins, 2);
}
