//! Sharp, wide and self-crossing junctions through the real planner.
//! Set GENESIS_JUNCTION_SVG to a folder to see every layout that is checked.
use super::*;
use cb_planning::{Gesture, Plan};
use descartes::ArcLinePath;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

type Entry = (GestureID, Gesture<CBGestureIntent>);

fn p(x: N, y: N) -> P2 { P2::new(x, y) }

fn road(a: P2, b: P2, lanes: usize) -> Entry {
    let d = (b - a).normalize();
    (GestureID::new(), Gesture::new(CBGestureIntent::Road(RoadIntent::new(
        vec![Corner::new(a, Some(d), Some(d)), Corner::new(b, Some(d), Some(d))],
        RoadLaneConfig::bounded(lanes, lanes, RoadSurface::Asphalt)))))
}

/// A road that leaves the centre at this angle.
fn arm(degrees: N, lanes: usize) -> Entry {
    let angle = degrees.to_radians();
    road(p(0., 0.), p(angle.cos() * 250., angle.sin() * 250.), lanes)
}

/// One stroke through these points, bent like the drawing tool does.
fn stroke(points: &[(N, N)], first: V2, lanes: usize) -> Entry {
    let mut heading = first.normalize();
    let mut corners = vec![Corner::new(p(points[0].0, points[0].1), Some(heading), Some(heading))];
    for pair in points.windows(2) {
        let (a, b) = (p(pair[0].0, pair[0].1), p(pair[1].0, pair[1].1));
        let arc = ArcLinePath::arc(a, heading, b).unwrap();
        heading = arc.end_direction().normalize();
        corners.push(Corner::new(b, Some(arc.end_direction()), Some(heading)));
    }
    (GestureID::new(), Gesture::new(CBGestureIntent::Road(RoadIntent::new(corners,
        RoadLaneConfig::bounded(lanes, lanes, RoadSurface::Asphalt)))))
}

const LOOP: [(N, N); 5] = [(-250., 0.), (40., 0.), (80., 40.), (40., 80.), (0., 40.)];

fn looped(last: (N, N), lanes: usize) -> Entry {
    let mut points = LOOP.to_vec();
    points.push(last);
    stroke(&points, V2::new(1., 0.), lanes)
}

fn history(entries: Vec<Entry>) -> PlanHistory<CBGestureIntent> {
    PlanHistory::new().and_then(std::iter::once(&Plan::from_gestures(entries)))
}

struct Network { lanes: Vec<LinePath>, inner: Vec<LinePath>, switches: Vec<LinePath>, areas: Vec<LinePath> }

fn network(entries: Vec<Entry>) -> Network {
    let mut n = Network { lanes: vec![], inner: vec![], switches: vec![], areas: vec![] };
    let prototypes = calculate_prototypes(&history(entries), &PlanResult::new()).unwrap();
    let mut ids = HashSet::new();
    for prototype in prototypes {
        assert!(ids.insert(prototype.id), "two prototypes share an id");
        match prototype.kind {
            CBPrototypeKind::Road(RoadPrototype::Lane(l)) => n.lanes.push(l.0),
            CBPrototypeKind::Road(RoadPrototype::SwitchLane(l)) => n.switches.push(l.0),
            CBPrototypeKind::Road(RoadPrototype::Intersection(i)) => {
                n.areas.push(i.area.primitives[0].boundary.path().clone());
                n.inner.extend(i.connecting_lanes.values().flat_map(|g| g.iter()).map(|l| l.0.clone()));
            }
            _ => {}
        }
    }
    n
}

impl Network {
    /// Everything wrong with this layout, in words.
    fn faults(&self) -> Vec<String> {
        let mut faults = vec![];
        let all: Vec<&LinePath> = self.lanes.iter().chain(&self.inner).collect();
        let near = |a: P2, b: P2| (a - b).norm() <= ::dimensions::LANE_CONNECTION_TOLERANCE;
        let mut next: Vec<Vec<usize>> = all.iter().map(|a| all.iter().enumerate()
            .filter(|(_, b)| near(a.end(), b.start())).map(|(j, _)| j).collect()).collect();
        for (i, a) in self.lanes.iter().enumerate() {
            if next[i].is_empty() { faults.push(format!("lane ends loose at {:.0} {:.0}", a.end().x, a.end().y)); }
            if !all.iter().any(|b| near(b.end(), a.start())) {
                faults.push(format!("lane starts loose at {:.0} {:.0}", a.start().x, a.start().y));
            }
        }
        for s in &self.switches {
            let mid = s.along(s.length() / 2.);
            let beside: Vec<usize> = self.lanes.iter().enumerate()
                .filter(|(_, l)| l.distance_to(mid) < 0.6 * LANE_DISTANCE).map(|(i, _)| i).collect();
            for &i in &beside { for &j in &beside { if i != j { next[i].push(j); } } }
        }
        let unreachable: usize = (0..self.lanes.len()).map(|from| {
            let (mut seen, mut todo) = (HashSet::new(), vec![from]);
            while let Some(i) = todo.pop() { if seen.insert(i) { todo.extend(&next[i]); } }
            (0..self.lanes.len()).filter(|i| !seen.contains(i)).count()
        }).sum();
        if unreachable > 0 { faults.push(format!("{} lane pairs without a route", unreachable)); }
        // Separate lanes closer than one lane width paint through each other.
        let mut overlap = 0;
        for (i, a) in self.lanes.iter().enumerate() {
            for b in &self.lanes[i + 1..] {
                let steps = (a.length() / 0.5) as usize;
                overlap += (0..=steps).map(|s| a.along(s as N * 0.5)).filter(|&q|
                    b.distance_to(q) < 0.9 * LANE_DISTANCE
                        && !near(a.end(), b.start()) && !near(b.end(), a.start())).count();
            }
        }
        if overlap > 0 { faults.push(format!("{:.1} m of lanes on top of each other", overlap as N * 0.5)); }
        for l in &self.inner {
            let turn: N = l.points.windows(3).map(|w| {
                let (a, b) = (w[1] - w[0], w[2] - w[1]);
                (a.x * b.y - a.y * b.x).atan2(a.dot(&b)).abs()
            }).sum();
            if turn.to_degrees() > 200. {
                faults.push(format!("a turn of {:.0} degrees at {:.0} {:.0}", turn.to_degrees(), l.start().x, l.start().y));
            }
        }
        let short = self.lanes.iter().filter(|l| l.length() < 3.).count();
        if short > 0 { faults.push(format!("{} lanes shorter than 3 m", short)); }
        faults
    }

    fn draw(&self, name: &str) {
        let folder = match std::env::var_os("GENESIS_JUNCTION_SVG") { Some(f) => f, None => return };
        let mut svg = String::from("<svg xmlns='http://www.w3.org/2000/svg' width='900' height='900' viewBox='-75 -75 150 150'><rect x='-75' y='-75' width='150' height='150' fill='#9cb37a'/>");
        let mut draw = |path: &LinePath, style: &str| {
            let points = path.points.iter().map(|q| format!("{:.2},{:.2}", q.x, -q.y)).collect::<Vec<_>>().join(" ");
            write!(svg, "<polyline points='{}' {}/>", points, style).unwrap();
        };
        for l in self.lanes.iter().chain(&self.inner) { draw(l, "fill='none' stroke='#555' stroke-width='3.9'"); }
        for a in &self.areas { draw(a, "fill='#f80' fill-opacity='.15' stroke='#f80' stroke-width='.2'"); }
        for l in &self.lanes { for side in &[-0.5, 0.5] {
            if let Some(m) = l.shift_orthogonally(side * LANE_DISTANCE) { draw(&m, "fill='none' stroke='#fff' stroke-width='.3'"); }
        } }
        for l in &self.inner { draw(l, "fill='none' stroke='#6cf' stroke-width='.25'"); }
        svg += "</svg>";
        std::fs::write(std::path::Path::new(&folder).join(format!("{}.svg", name)), svg).unwrap();
    }
}

/// Name, roads. Every layout a player can reasonably draw.
fn layouts() -> Vec<(String, Vec<Entry>)> {
    let mut all = vec![];
    for &lanes in &[1, 2, 3] {
        for &angle in &[90., 60., 45., 30., 20.] {
            all.push((format!("bend-{}-{}", angle, lanes), vec![arm(0., lanes), arm(angle, lanes)]));
            all.push((format!("fork-{}-{}", angle, lanes), vec![arm(180., lanes), arm(0., lanes), arm(angle, lanes)]));
            all.push((format!("split-{}-{}", angle, lanes), vec![arm(180., lanes), arm(-angle / 2., lanes), arm(angle / 2., lanes)]));
            all.push((format!("tee-{}-{}", angle, lanes), vec![road(p(-250., 0.), p(250., 0.), lanes), arm(angle, lanes)]));
            let (s, c) = angle.to_radians().sin_cos();
            all.push((format!("cross-{}-{}", angle, lanes), vec![road(p(-250., 0.), p(250., 0.), lanes),
                road(p(-250. * c, -250. * s), p(250. * c, 250. * s), lanes)]));
        }
        all.push((format!("five-{}", lanes), [0., 50., 120., 200., 290.].iter().map(|&a| arm(a, lanes)).collect()));
        all.push((format!("six-{}", lanes), (0..6).map(|a| arm(a as N * 60., lanes)).collect()));
        all.push((format!("narrow-five-{}", lanes), [0., 25., 110., 180., 250.].iter().map(|&a| arm(a, lanes)).collect()));
    }
    for &lanes in &[1, 2, 3] {
        all.push((format!("loop-{}", lanes), vec![looped((0., -250.), lanes)]));
        all.push((format!("loop-stop-{}", lanes), vec![looped((0., 0.), lanes)]));
        all.push((format!("loop-crossed-{}", lanes), vec![looped((0., -250.), lanes), road(p(-250., 40.), p(250., 40.), lanes)]));
        // Joins exactly where the planner divides the loop.
        all.push((format!("loop-joined-{}", lanes), vec![looped((0., -250.), lanes), road(p(68.3, 68.3), p(250., 250.), lanes)]));
        all.push((format!("ring-{}", lanes), vec![stroke(&[(60., 0.), (0., 60.), (-60., 0.), (0., -60.), (60., 0.)], V2::new(0., 1.), lanes)]));
        all.push((format!("ring-road-{}", lanes), vec![stroke(&[(60., 0.), (0., 60.), (-60., 0.), (0., -60.), (60., 0.)], V2::new(0., 1.), lanes), arm(0., lanes)]));
    }
    all.push(("wide-cross".into(), vec![road(p(-250., 0.), p(250., 0.), 6), road(p(0., -250.), p(0., 250.), 6)]));
    all.push(("wide-narrow".into(), vec![road(p(-250., 0.), p(250., 0.), 6), arm(45., 1)]));
    all
}

#[test]
fn every_lane_connects_and_no_lanes_overlap() {
    let wrong: Vec<String> = layouts().into_iter().filter_map(|(name, roads)| {
        let n = network(roads);
        n.draw(&name);
        let faults = n.faults();
        if faults.is_empty() { None } else { Some(format!("JUNCTION|{}|{}", name, faults.join("; "))) }
    }).collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn roads_may_cross_themselves_but_not_run_alongside_themselves() {
    let check = |entry: Entry| {
        let h = history(vec![entry]);
        let (_, _, config, path) = gesture_intent_smooth_paths(&h).pop().unwrap();
        self_crossing::allowed(&path, config)
    };
    let east = V2::new(1., 0.);
    for &lanes in &[1, 2, 3] {
        assert!(check(looped((0., -250.), lanes)), "crossing, {} lanes", lanes);
        assert!(check(looped((0., 0.), lanes)), "ending on itself, {} lanes", lanes);
    }
    assert!(check(stroke(&[(60., 0.), (0., 60.), (-60., 0.), (0., -60.), (60., 0.)], V2::new(0., 1.), 2)), "closed ring");
    assert!(!check(stroke(&[(0., 0.), (100., 0.), (100., 5.), (0., 5.)], east, 1)), "two legs side by side");
    assert!(!check(stroke(&[(-100., 0.), (4., 0.), (8., 4.), (4., 8.), (0., 4.), (0., -100.)], east, 1)), "loop smaller than its junction");
}

/// Real lanes and real trips, with time passing as in the game.
mod traffic {
    use super::*;
    use cb_time::{actors::TimeID, units::Instant};
    use kay::{ActorSystem, Fate, Networking, Tuning, TypedID};
    use std::{cell::RefCell, rc::Rc};
    use transport::lane::{Lane, LaneID};
    use transport::pathfinding::Location;
    use transport::pathfinding::trip::{take_vertical_test_results, TripFate, TripID};

    #[derive(Clone)]
    struct Seen { path: LinePath, location: Option<Location>, routes: HashSet<Location>, cars: Vec<(String, u32)> }
    #[derive(Copy, Clone)] struct Look;
    struct City { sys: Option<Box<ActorSystem>>, seen: Rc<RefCell<HashMap<LaneID, Seen>>>, tick: usize, save: std::path::PathBuf }

    impl City {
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
                    path: lane.construction.path.clone(),
                    location: lane.pathfinding.location, routes: lane.pathfinding.routes.keys().cloned().collect(),
                    cars: lane.microtraffic.cars.iter().map(|c| (format!("{:?}", c.trip), c.position.to_bits())).collect(),
                });
                Fate::Live
            }, false);
            City { sys: Some(sys), seen, tick, save }
        }
        fn new(entries: Vec<Entry>) -> Self {
            let base = std::env::var_os("GENESIS_ROUNDABOUT_TEST_MMAP_ROOT").map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            let save = base.join(format!("genesis-junction-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&save).unwrap();
            let mut city = Self::open(save, 0);
            let sys = city.sys.as_mut().unwrap();
            let world = &mut sys.world();
            ::cb_util::log::spawn(world);
            TimeID::spawn(world);
            ::parking_occupancy::spawn(world);
            ::cb_planning::construction::spawn::<CBPrototypeKind>(world);
            sys.process_all_messages();
            let construction = ::planning::CBConstructionID::global_first(world);
            for p in calculate_prototypes(&history(entries), &PlanResult::new()).unwrap() {
                if let CBPrototypeKind::Road(ref r) = p.kind { r.construct(p.id, construction, world); }
            }
            sys.process_all_messages();
            city
        }
        fn reopen(mut self) -> Self {
            assert_eq!(self.sys.as_mut().unwrap().validate_compact_state(), Ok(()));
            let (save, tick) = (self.save.clone(), self.tick);
            drop(self.sys.take());
            Self::open(save, tick)
        }
        fn step(&mut self) {
            let sys = self.sys.as_mut().unwrap();
            let world = &mut sys.world();
            TimeID::global_first(world).progress(world);
            self.tick += 1;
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
        fn cars(&mut self) -> Vec<(String, u32)> {
            let mut all: Vec<_> = self.look().values().flat_map(|l| l.cars.clone()).collect();
            all.sort();
            all
        }
    }

    /// Cars from every outer lane to every outer lane. All of them must arrive,
    /// and the city is closed and opened again while they are on their way.
    fn everybody_arrives(name: &str) {
        let wanted = name.to_string();
        std::thread::Builder::new().stack_size(32 * 1024 * 1024).spawn(move || {
            let roads = layouts().into_iter().find(|(name, _)| *name == wanted).unwrap().1;
            let mut city = City::new(roads);
            let lanes = city.look();
            let far = |q: P2| q.coords.norm() > 200.;
            let long = || lanes.iter().filter(|(_, l)| l.path.length() > 30.);
            let from: Vec<LaneID> = long().filter(|(_, l)| far(l.path.start())).map(|(id, _)| *id).collect();
            let to: Vec<LaneID> = long().filter(|(_, l)| far(l.path.end())).map(|(id, _)| *id).collect();
            assert!(from.len() >= 2 && from.len() == to.len(), "{} {}", from.len(), to.len());
            let ready = |seen: &HashMap<LaneID, Seen>| from.iter().all(|f| to.iter().all(|t| seen[t].location.map_or(false, |l|
                seen[f].routes.contains(&l) || seen[f].routes.contains(&l.landmark_destination()))));
            while { let seen = city.look(); !ready(&seen) } {
                for _ in 0..200 { city.step(); }
                assert!(city.tick < 12_000, "{}: no routes", wanted);
            }
            take_vertical_test_results();
            let mut due: Vec<(LaneID, LaneID)> = vec![];
            for shift in 0..to.len() { for (i, f) in from.iter().enumerate() { due.push((*f, to[(i + shift) % to.len()])); } }
            let (total, begin) = (due.len(), city.tick);
            let (mut under_way, mut arrived, mut reopened) = (HashSet::new(), 0, false);
            while arrived < total {
                if (city.tick - begin) % 40 == 0 { if let Some((f, t)) = due.pop() {
                    let sys = city.sys.as_mut().unwrap();
                    under_way.insert(TripID::spawn(f.into(), t.into(), None, None, Instant::new(city.tick), &mut sys.world()));
                    sys.process_all_messages();
                } }
                city.step();
                if !reopened && arrived > 0 && under_way.len() > 2 {
                    let before = city.cars();
                    city = city.reopen();
                    assert_eq!(before, city.cars());
                    reopened = true;
                }
                for (id, fate) in take_vertical_test_results() {
                    assert!(under_way.remove(&id));
                    assert!(matches!(fate, TripFate::Success(_)), "{}: {:?}", wanted, fate);
                    arrived += 1;
                }
                if city.tick - begin >= total * 40 + 40_000 {
                    let stuck: Vec<_> = city.look().values().filter(|l| !l.cars.is_empty()).map(|l| (l.path.points.clone(),
                        l.cars.iter().map(|c| (c.0.clone(), N::from_bits(c.1))).collect::<Vec<_>>())).collect();
                    panic!("{}: {} of {} arrived, left: {:?}", wanted, arrived, total, stuck);
                }
            }
            assert!(reopened);
            println!("JUNCTION|{}|{} cars arrived in {} ticks", wanted, arrived, city.tick - begin);
        }).unwrap().join().unwrap();
    }

    #[test] fn sharp_bend() { everybody_arrives("bend-60-2"); }
    #[test] fn sharp_fork() { everybody_arrives("fork-30-2"); }
    #[test] fn sharp_crossing() { everybody_arrives("cross-30-2"); }
    #[test] fn wide_bend() { everybody_arrives("bend-90-3"); }
    #[test] fn five_roads() { everybody_arrives("five-2"); }
    #[test] fn road_crosses_itself() { everybody_arrives("loop-2"); }
    #[test] fn road_joins_a_divided_loop() { everybody_arrives("loop-joined-1"); }
}
