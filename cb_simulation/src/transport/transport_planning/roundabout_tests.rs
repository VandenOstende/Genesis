//! Real planner, real lane actors, real trips. Time advances as in the game.
use super::*;
use cb_planning::{Gesture, Plan};
use cb_time::{actors::TimeID, units::Instant};
use kay::{ActorSystem, Fate, Networking, Tuning, TypedID};
use std::{cell::RefCell, collections::{HashMap, HashSet}, rc::Rc};
use transport::lane::{Lane, LaneID};
use transport::microtraffic::{LaneLikeID, Obstacle};
use transport::pathfinding::Location;
use transport::pathfinding::trip::{take_vertical_test_results, TripFate, TripID};

type Entry = (GestureID, Gesture<CBGestureIntent>);

fn road(a: P2, b: P2, lanes: usize) -> Entry {
    let d = (b - a).normalize();
    (GestureID::new(), Gesture::new(CBGestureIntent::Road(RoadIntent::new(
        vec![Corner::new(a, Some(d), Some(d)), Corner::new(b, Some(d), Some(d))],
        RoadLaneConfig::bounded(lanes, lanes, RoadSurface::Asphalt)))))
}

fn arm(degrees: N, lanes: usize) -> Entry {
    let angle = degrees.to_radians();
    road(P2::new(0., 0.), P2::new(angle.cos() * 150., angle.sin() * 150.), lanes)
}

fn ring(radius: N) -> Entry {
    (GestureID::new(), Gesture::new(CBGestureIntent::Roundabout(RoundaboutIntent {
        center: P2::new(0., 0.), radius,
    })))
}

fn history(entries: Vec<Entry>) -> PlanHistory<CBGestureIntent> {
    PlanHistory::new().and_then(std::iter::once(&Plan::from_gestures(entries)))
}

fn plan(entries: Vec<Entry>) -> Vec<Prototype<CBPrototypeKind>> {
    calculate_prototypes(&history(entries), &PlanResult::new()).unwrap()
}

fn rings(prototypes: &[Prototype<CBPrototypeKind>]) -> Vec<&IntersectionPrototype> {
    prototypes.iter().filter_map(|p| match p.kind {
        CBPrototypeKind::Road(RoadPrototype::Intersection(ref i)) if i.is_roundabout() => Some(i),
        _ => None,
    }).collect()
}

#[derive(Clone)]
struct Seen { path: LinePath, internal: bool, location: Option<Location>, routes: HashSet<Location>, cars: Vec<(TripID, N, N)> }
#[derive(Copy, Clone)] struct Look;

struct World { sys: Option<Box<ActorSystem>>, seen: Rc<RefCell<HashMap<LaneID, Seen>>>, tick: usize, save: std::path::PathBuf, speed: usize }

impl World {
    fn open(save: std::path::PathBuf, tick: usize) -> Self {
        let seen = Rc::new(RefCell::new(HashMap::new()));
        let mut sys = Box::new(ActorSystem::new_mmap_persisted(
            Networking::new(0, vec!["127.0.0.1:0".into()], 500_000, 2, 5), &save,
            Tuning { instance_chunk_size: 256 * 1024, instance_entry_chunk_size: 64 * 1024,
                instance_versions_chunk_size: 64 * 1024, instance_free_chunk_size: 64 * 1024, inbox_queue_chunk_size: 256 * 1024 }));
        ::setup_common(&mut sys);
        let out = seen.clone();
        sys.add_handler::<Lane, Look, _>(move |_, lane, _| {
            out.borrow_mut().insert(lane.id, Seen {
                path: lane.construction.path.clone(), internal: lane.on_roundabout(),
                location: lane.pathfinding.location, routes: lane.pathfinding.routes.keys().cloned().collect(),
                cars: lane.microtraffic.cars.iter().map(|c| (c.trip, *c.position, c.velocity)).collect(),
            });
            Fate::Live
        }, false);
        World { sys: Some(sys), seen, tick, save, speed: 1 }
    }
    fn new(prototypes: &[Prototype<CBPrototypeKind>]) -> Self {
        let base = std::env::var_os("GENESIS_ROUNDABOUT_TEST_MMAP_ROOT").map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let save = base.join(format!("genesis-roundabout-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&save).unwrap();
        let mut w = Self::open(save, 0);
        let sys = w.sys.as_mut().unwrap();
        let world = &mut sys.world();
        ::cb_util::log::spawn(world);
        TimeID::spawn(world);
        ::parking_occupancy::spawn(world);
        ::cb_planning::construction::spawn::<CBPrototypeKind>(world);
        sys.process_all_messages();
        let construction = ::planning::CBConstructionID::global_first(world);
        for p in prototypes {
            if let CBPrototypeKind::Road(ref r) = p.kind { r.construct(p.id, construction, world); }
        }
        sys.process_all_messages();
        w
    }
    fn reopen(mut self) -> Self {
        assert_eq!(self.sys.as_mut().unwrap().validate_compact_state(), Ok(()));
        let (save, tick, speed) = (self.save.clone(), self.tick, self.speed);
        drop(self.sys.take());
        let mut w = Self::open(save, tick);
        w.speed = speed;
        w
    }
    fn step(&mut self) {
        let sys = self.sys.as_mut().unwrap();
        let world = &mut sys.world();
        let time = TimeID::global_first(world);
        time.set_speed(self.speed as u16, world);
        time.progress(world);
        self.tick += self.speed;
        sys.process_all_messages();
        assert!(!sys.panic_happened);
    }
    fn look(&mut self) -> HashMap<LaneID, Seen> {
        self.seen.borrow_mut().clear();
        let sys = self.sys.as_mut().unwrap();
        let world = &mut sys.world();
        let all = LaneID::global_broadcast(world).as_raw();
        world.send(all, Look);
        sys.process_all_messages();
        self.seen.borrow().clone()
    }
    fn close_exit(&mut self, exit: LaneID, reporter: LaneID, closed: bool) {
        let sys = self.sys.as_mut().unwrap();
        let obstacles = if closed {
            vec![Obstacle { position: OrderedFloat(6.), velocity: 0., max_velocity: 0. }]
        } else { vec![] };
        let exit: LaneLikeID = exit.into();
        exit.add_obstacles(obstacles.into(), reporter.into(), &mut sys.world());
        sys.process_all_messages();
    }
    fn drive(&mut self, from: LaneID, to: LaneID) -> TripID {
        let sys = self.sys.as_mut().unwrap();
        let id = TripID::spawn(from.into(), to.into(), None, None, Instant::new(self.tick), &mut sys.world());
        sys.process_all_messages();
        id
    }
    /// Lanes towards and away from the ring, in order of angle.
    fn arms(&mut self, outer: N) -> (Vec<LaneID>, Vec<LaneID>) {
        let seen = self.look();
        let mut sides = (Vec::new(), Vec::new());
        for (id, l) in seen.iter().filter(|(_, l)| !l.internal && l.path.length() > 30.) {
            let (a, b) = (l.path.start().coords.norm(), l.path.end().coords.norm());
            if b < outer + 1. { sides.0.push((OrderedFloat(l.path.end().y.atan2(l.path.end().x)), *id)); }
            else if a < outer + 1. { sides.1.push((OrderedFloat(l.path.start().y.atan2(l.path.start().x)), *id)); }
        }
        sides.0.sort_by_key(|e| e.0);
        sides.1.sort_by_key(|e| e.0);
        (sides.0.into_iter().map(|e| e.1).collect(), sides.1.into_iter().map(|e| e.1).collect())
    }
    fn wait_for_routes(&mut self, from: &[LaneID], to: &[LaneID]) {
        for _ in 0..6000 {
            self.step();
            if self.tick % 200 < self.speed {
                let seen = self.look();
                if from.iter().all(|f| to.iter().all(|t| seen[t].location.map_or(false, |l|
                    seen[f].routes.contains(&l) || seen[f].routes.contains(&l.landmark_destination())))) {
                    println!("routes ready at tick {}", self.tick);
                    return;
                }
            }
        }
        panic!("no routes across the roundabout");
    }
}


/// Smallest gap between two car bodies (4.5 by 1.8 m, as drawn).
fn closest(seen: &HashMap<LaneID, Seen>) -> (N, String) { closest_of(seen, false) }

fn closest_of(seen: &HashMap<LaneID, Seen>, everywhere: bool) -> (N, String) {
    let cars = seen.values().flat_map(|l| l.cars.iter().map(move |c| {
        let at = c.1.max(0.).min(l.path.length());
        (c.0, l.path.along(at), l.path.direction_along(at), c.2, l.internal)
    })).collect::<Vec<_>>();
    let mut best = (std::f32::INFINITY, String::new());
    for (i, a) in cars.iter().enumerate() {
        for b in &cars[i + 1..] {
            if (!everywhere && !a.4 && !b.4) || (a.1 - b.1).norm() > 8. { continue; }
            for &x in &[-1.35f32, -0.45, 0.45, 1.35] { for &y in &[-1.35f32, -0.45, 0.45, 1.35] {
                let gap = ((a.1 + a.2 * x) - (b.1 + b.2 * y)).norm() - 1.8;
                if gap < best.0 { best = (gap, format!("{:?} {:?} v{:.1} / {:?} {:?} v{:.1}", a.0, a.1, a.3, b.0, b.1, b.3)); }
            } }
        }
    }
    best
}

fn on_thread(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(32 * 1024 * 1024).spawn(f).unwrap().join().unwrap();
}

#[test]
fn crossing_roads_and_any_reasonable_arms_become_one_ring() {
    let through = vec![ring(18.), road(P2::new(-150., 0.), P2::new(150., 0.), 1), road(P2::new(0., -150.), P2::new(0., 150.), 1)];
    for (entries, arms) in vec![
        (through, 4),
        (vec![ring(18.), arm(0., 1), arm(90., 1), arm(180., 1), arm(270., 1)], 4),
        (vec![ring(18.), arm(20., 1), arm(130., 1), arm(250., 1)], 3),
        (vec![ring(30.), arm(0., 1), arm(72., 1), arm(144., 1), arm(216., 1), arm(288., 1)], 5),
        (vec![ring(26.), arm(0., 2), arm(90., 2), arm(180., 2), arm(270., 2)], 8),
    ] {
        let prototypes = plan(entries);
        let found = rings(&prototypes);
        assert_eq!(found.len(), 1, "{} arms", arms);
        assert!(!found[0].is_signalized_junction());
        let lanes = found[0].connecting_lanes.get(roundabout::key()).unwrap();
        // Per road lane one entry, one exit and the two ring pieces between them.
        assert_eq!(lanes.len(), 4 * arms);
        assert!(lanes.iter().all(|l| l.1.is_empty()));
    }
}

#[test]
fn impossible_roundabouts_stay_ordinary_junctions() {
    for entries in vec![
        vec![ring(16.), arm(0., 1), arm(20., 1), arm(180., 1)],
        vec![ring(16.), road(P2::new(-150., 18.), P2::new(150., 18.), 1)],
    ] {
        let prototypes = plan(entries);
        assert!(rings(&prototypes).is_empty());
        assert!(prototypes.iter().any(|p| match p.kind {
            CBPrototypeKind::Road(RoadPrototype::Intersection(ref i)) => i.connecting_lanes.values().any(|g| !g.is_empty()),
            _ => false,
        }));
    }
}

#[test]
fn adding_a_road_rebuilds_the_ring_and_unrelated_roads_do_not() {
    let base = vec![ring(18.), arm(0., 1), arm(90., 1), arm(180., 1)];
    let id = |h: &PlanHistory<CBGestureIntent>| {
        let p = calculate_prototypes(h, &PlanResult::new()).unwrap();
        let found = p.iter().filter(|p| match p.kind {
            CBPrototypeKind::Road(RoadPrototype::Intersection(ref i)) => i.is_roundabout(), _ => false,
        }).map(|p| (p.id, p.kind.clone())).next().unwrap();
        found
    };
    let first = history(base);
    let far = first.and_then(std::iter::once(&Plan::from_gestures(vec![road(P2::new(400., 0.), P2::new(600., 0.), 1)])));
    let more = first.and_then(std::iter::once(&Plan::from_gestures(vec![arm(270., 1)])));
    use cb_planning::construction::PrototypeKind;
    assert!(id(&first).1.morphable_from(&id(&far).1));
    assert!(!id(&first).1.morphable_from(&id(&more).1));
    assert!(id(&first).0 != id(&more).0);
}

#[derive(Clone)]
struct Flow { entries: Vec<Entry>, outer: N, every: usize, ticks: usize, speed: usize, reopen: bool, all_arrive: bool, blocked: bool }

#[derive(Debug)]
struct Outcome { arrived: usize, most: usize, gap: N, slowest: usize }

/// Steady traffic in all directions until every car has arrived.
fn flow(name: &str, Flow { entries, outer, every, ticks, speed, reopen, all_arrive, blocked }: Flow) -> Outcome {
    let mut w = World::new(&plan(entries));
    w.speed = speed;
    let (from, to) = w.arms(outer);
    assert!(!from.is_empty() && from.len() == to.len());
    w.wait_for_routes(&from, &to);
    take_vertical_test_results();
    let (mut started, mut arrived, mut gap, mut most, mut where_, mut slowest) =
        (HashMap::new(), 0, std::f32::INFINITY, 0, String::new(), 0);
    let begin = w.tick;
    let mut n = 0;
    let mut reopened = !reopen;
    let (mut closed, mut reopened_exit) = (false, false);
    let mut per_arm: HashMap<LaneID, (usize, usize, usize)> = HashMap::new();
    while w.tick < begin + ticks || (!started.is_empty() && w.tick < begin + 3 * ticks) {
        if blocked {
            // A standing obstacle just after one exit, later removed again.
            if !closed && w.tick >= begin + 600 { w.close_exit(to[0], from[0], true); closed = true; }
            if !reopened_exit && w.tick >= begin + 3000 { w.close_exit(to[0], from[0], false); reopened_exit = true; }
        }
        w.step();
        let seen = w.look();
        let now = closest(&seen);
        if !reopened && seen.values().filter(|l| l.internal).map(|l| l.cars.len()).sum::<usize>() >= 4 {
            let cars = |seen: &HashMap<LaneID, Seen>| {
                let mut all = seen.values().flat_map(|l| l.cars.iter().map(|c| (format!("{:?}", c.0), c.1.to_bits(), c.2.to_bits()))).collect::<Vec<_>>();
                all.sort();
                all
            };
            w = w.reopen();
            assert_eq!(cars(&seen), cars(&w.look()));
            reopened = true;
        }
        if now.0 < 0. && gap >= 0. { println!("FIRST TOUCH tick {} {} {}", w.tick, now.0, now.1); }
        if now.0 < gap { gap = now.0; where_ = format!("tick {}: {}", w.tick, now.1); }
        most = most.max(seen.values().filter(|l| l.internal).map(|l| l.cars.len()).sum());
        if w.tick < begin + ticks && w.tick % every < speed {
            for (i, lane) in from.iter().enumerate() {
                if seen[lane].cars.first().map_or(true, |c| c.1 > 15.) {
                    n += 1;
                    let id = w.drive(*lane, to[(i + 1 + n % to.len()) % to.len()]);
                    started.insert(id, (w.tick, *lane));
                }
            }
        }
        for (id, fate) in take_vertical_test_results() {
            let (since, lane) = started.remove(&id).expect("known trip ends once");
            assert!(matches!(fate, TripFate::Success(_)), "{:?} {:?}", id, fate);
            slowest = slowest.max(w.tick - since);
            let arm = per_arm.entry(lane).or_insert((0, 0, 0));
            *arm = (arm.0 + 1, arm.1 + w.tick - since, arm.2.max(w.tick - since));
            arrived += 1;
        }
    }
    assert!(reopened);
    println!("ARMS {}: {:?}", name, from.iter().filter_map(|l| per_arm.get(l)).map(|a| (a.0, a.1 / a.0, a.2)).collect::<Vec<_>>());
    assert!(from.iter().all(|l| per_arm.contains_key(l)), "every arm gets a turn");
    println!("FLOW {}: started {} arrived {} left {} max on ring {} gap {:.2} slowest {} ticks | {}", name, n, arrived, started.len(), most, gap, slowest, where_);
    assert!(!all_arrive || started.is_empty(), "every car arrives: {:?} {:?}", started, w.look().values().filter(|l| !l.cars.is_empty()).map(|l| (l.internal, l.path.length(), l.path.start(), l.path.end(), l.cars.clone())).collect::<Vec<_>>());
    Outcome { arrived, most, gap, slowest }
}

fn four(lanes: usize) -> Vec<Entry> { vec![arm(0., lanes), arm(90., lanes), arm(180., lanes), arm(270., lanes)] }

fn run(name: &'static str, flow_: fn() -> Flow, check: impl FnOnce(Outcome) + Send + 'static) {
    on_thread(move || check(flow(name, flow_())));
}

fn busy(entries: Vec<Entry>, radius: N) -> Flow {
    let mut entries = entries;
    entries.push(ring(radius));
    Flow { entries, outer: RoundaboutIntent { center: P2::new(0., 0.), radius }.outer_radius(), every: 60, ticks: 6000, speed: 1, reopen: false, all_arrive: true, blocked: false }
}

#[test]
fn light_traffic_flows_without_touching() {
    run("light", || Flow { every: 600, ..busy(four(1), 18.) }, |r| assert!(r.gap > 0.5 && r.slowest < 1200));
}

#[test]
fn heavy_traffic_shares_the_ring_and_survives_reopening() {
    run("heavy", || Flow { reopen: true, ..busy(four(1), 18.) }, |r| assert!(r.most >= 3 && r.gap > 0.5));
}

#[test]
fn traffic_lights_with_the_same_demand_for_comparison() {
    run("signals", || Flow { entries: four(1), outer: 15., all_arrive: false, ..busy(vec![], 18.) }, |r| assert!(r.arrived > 0));
}

#[test]
fn smallest_ring_with_three_uneven_arms_stays_safe() {
    run("small", || busy(vec![arm(10., 1), arm(120., 1), arm(245., 1)], 16.), |r| assert!(r.gap > 0.5));
}

#[test]
fn large_ring_with_six_arms_stays_safe() {
    run("large", || busy((0..6).map(|i| arm(i as N * 60. + 7., 1)).collect(), 34.), |r| assert!(r.gap > 0.5));
}

#[test]
fn two_lanes_per_direction_stay_safe() {
    run("two lanes", || Flow { every: 400, ..busy(four(2), 26.) }, |r| assert!(r.gap > 0.5));
}

#[test]
fn highest_game_speed_stays_safe() {
    run("speed", || Flow { speed: 32, ..busy(four(1), 18.) }, |r| assert!(r.gap > 0.5));
}

#[test]
fn half_size_rings_stay_safe() {
    let through = vec![ring(8.), road(P2::new(-150., 0.), P2::new(150., 0.), 1), road(P2::new(0., -150.), P2::new(0., 150.), 1)];
    assert_eq!(rings(&plan(through)).len(), 1);
    run("half size", || busy(four(1), 8.), |r| assert!(r.gap > 0.5 && r.arrived > 100));
}

#[test]
fn half_size_ring_at_the_highest_speed_survives_reopening() {
    run("half size fast", || Flow { reopen: true, speed: 32, ..busy(four(1), 8.) }, |r| assert!(r.gap > 0.5));
}

#[test]
fn half_size_ring_with_three_uneven_arms_stays_safe() {
    run("half size uneven", || busy(vec![arm(10., 1), arm(125., 1), arm(245., 1)], 8.), |r| assert!(r.gap > 0.5));
}

#[test]
fn rings_between_half_and_full_size_stay_safe() {
    run("ten", || busy(four(1), 10.), |r| assert!(r.gap > 0.5));
    run("thirteen", || busy(four(1), 13.), |r| assert!(r.gap > 0.5));
}

/// Steady traffic both ways over a road whose middle pieces have other lanes.
fn over_pieces(name: &str, lanes: usize, middle: &[(usize, usize, RoadLaneConfig)], speed: usize) {
    // Crossings at both ends, because cars find their way by the junctions.
    let town: roundabout_site::Entries = vec![road(P2::new(-220., 0.), P2::new(220., 0.), lanes),
        road(P2::new(-140., -80.), P2::new(-140., 80.), 1), road(P2::new(140., -80.), P2::new(140., 80.), 1)]
        .into_iter().map(|(id, gesture)| (id, gesture.intent)).collect();
    let mut changed = town.clone();
    for &(skip, count, config) in middle {
        let all = road_pieces::pieces(&changed);
        let at = |x: N| all.iter().find(|p| (p.nodes.0.x - x).abs() < 5. && p.nodes.0.y.abs() < 1. && p.nodes.1.y.abs() < 1.).unwrap();
        let selected = (0..count).map(|i| at(-16. + 15. * (skip + i) as N)).map(|p| (p.road, p.index)).collect::<Vec<_>>();
        let new = road_pieces::change(&changed, &selected, Some(config), &mut GestureID::new).unwrap();
        changed.retain(|(id, _)| !new.iter().any(|n| n.0 == *id));
        changed.extend(new);
    }
    let mut w = World::new(&plan(changed.into_iter().map(|(id, intent)| (id, Gesture::new(intent))).collect()));
    w.speed = speed;
    let seen = w.look();
    let side = |x: N, towards: N| seen.iter().filter(|(_, l)| l.path.length() > 30.
        && l.path.start_direction().x * towards > 0.9 && l.path.along(1.).x * x > 0. && l.path.start().x.abs() < 140. && l.path.end().x.abs() < 140.).map(|(id, _)| *id).collect::<Vec<_>>();
    let ways = vec![(side(-1., 1.), side(1., 1.)), (side(1., -1.), side(-1., -1.))];
    assert!(ways.iter().all(|w| w.0.len() == lanes && w.1.len() == lanes), "{:?}", ways);
    for (from, to) in &ways { w.wait_for_routes(from, to); }
    take_vertical_test_results();
    let (begin, mut started, mut arrived, mut gap, mut place, mut slowest) = (w.tick, HashMap::new(), 0, std::f32::INFINITY, String::new(), 0);
    while w.tick < begin + 4000 || (!started.is_empty() && w.tick < begin + 12000) {
        w.step();
        let seen = w.look();
        let now = closest_of(&seen, true);
        if std::env::var("GENESIS_PIECES_TRACE").is_ok() && w.tick % 30 == 0 {
            for (id, l) in &seen { for c in &l.cars {
                println!("TRACE {} {:?} start {:.1},{:.1} len {:.1} at {:.2} v{:.2} {:?}", w.tick, id, l.path.start().x, l.path.start().y, l.path.length(), c.1, c.2, c.0);
            } }
        }
        if now.0 < gap { gap = now.0; place = format!("tick {}: {}", w.tick, now.1); }
        if w.tick < begin + 4000 && w.tick % 120 < speed {
            for (from, to) in &ways { for (i, lane) in from.iter().enumerate() {
                if seen[lane].cars.first().map_or(true, |c| c.1 > 15.) { started.insert(w.drive(*lane, to[(i + w.tick / 120) % to.len()]), w.tick); }
            } }
        }
        for (id, fate) in take_vertical_test_results() {
            let since = started.remove(&id).expect("known trip ends once");
            assert!(matches!(fate, TripFate::Success(_)), "{:?} {:?}", id, fate);
            slowest = slowest.max(w.tick - since);
            arrived += 1;
        }
    }
    if !started.is_empty() {
        for (id, l) in w.look() { for c in &l.cars {
            println!("STUCK {} {:?} inside={} len={:.1} {:?}->{:?} at {:.1} v{:.2} {:?}", name, id, l.internal, l.path.length(), l.path.start(), l.path.end(), c.1, c.2, c.0);
        } }
    }
    println!("PIECES {}: arrived {} left {} gap {:.2} slowest {} | {}", name, arrived, started.len(), gap, slowest, place);
    assert!(started.is_empty() && arrived > 20, "every car arrives");
    assert!(gap > 0.5, "cars stay clear of each other");
}

#[test]
fn traffic_passes_a_wider_piece() {
    on_thread(|| over_pieces("wider", 1, &[(0, 1, RoadLaneConfig::bounded(2, 2, RoadSurface::Asphalt))], 1));
}

#[test]
fn traffic_passes_a_narrower_piece() {
    on_thread(|| over_pieces("narrower", 2, &[(0, 1, RoadLaneConfig::bounded(1, 1, RoadSurface::Asphalt))], 1));
}

#[test]
fn traffic_passes_several_wide_pieces_fast() {
    on_thread(|| over_pieces("several", 1, &[(0, 3, RoadLaneConfig::bounded(3, 3, RoadSurface::Asphalt))], 32));
}

#[test]
fn blocked_exit_stays_safe_and_recovers() {
    run("blocked", || Flow { blocked: true, every: 120, ..busy(four(1), 18.) }, |r| assert!(r.gap > 0.5));
}

fn alternating() -> Vec<(usize, usize, RoadLaneConfig)> {
    vec![(0, 1, RoadLaneConfig::bounded(2, 2, RoadSurface::Asphalt)), (2, 1, RoadLaneConfig::bounded(1, 2, RoadSurface::Asphalt))]
}

#[test]
fn traffic_passes_alternating_pieces() {
    on_thread(|| over_pieces("alternating", 1, &alternating(), 1));
}

#[test]
fn traffic_passes_alternating_pieces_fast() {
    on_thread(|| over_pieces("alternating fast", 1, &alternating(), 32));
}
