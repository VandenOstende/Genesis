//! People and cars share crossings in whole cities. Nobody is ordered to walk
//! or drive: every trip comes from the economy.
use city_tests::{on_thread, road, building_at, City, GestureAt, Seen};
use cb_planning::{Gesture, GestureID};
use descartes::{Corner, P2};
use land_use::buildings::BuildingStyle;
use planning::CBGestureIntent;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use transport::active_path::{ActivePathIntent, ActivePathKind};
use transport::active_routing::ActiveRoute;
use transport::crossings::{CrossingHold, CrossingPhase, CrossingZone, Extent};
use transport::pathfinding::trip::{take_vertical_test_results, TripFate, TripID};
use transport::transport_planning::{RoadIntent, RoadLaneConfig, RoadSurface, roundabout::RoundaboutIntent};
use cb_time::units::Instant;

fn p(x: f32, y: f32) -> P2 { P2::new(x, y) }

fn path(kind: ActivePathKind, a: P2, b: P2) -> GestureAt {
    let mut intent = ActivePathIntent::new(kind);
    for c in &[a, b] { intent.path = intent.path.with_corner_added(true, Corner::new(*c, None, None)); }
    (GestureID::new(), Gesture::new(CBGestureIntent::ActivePath(intent)))
}

fn lot(x: f32, y: f32, width: f32, depth: f32, style: BuildingStyle) -> GestureAt {
    building_at(vec![p(x, y), p(x + width, y), p(x + width, y + depth), p(x, y + depth)], style)
}

fn wide_road(a: P2, b: P2, lanes: usize) -> GestureAt {
    (GestureID::new(), Gesture::new(CBGestureIntent::Road(RoadIntent::new(
        vec![Corner::new(a, None, None), Corner::new(b, None, None)], RoadLaneConfig::bounded(lanes, lanes, RoadSurface::Asphalt)))))
}

/// Houses north and shops south of a road, joined by paths across it. The
/// houses further away have no path and drive along the same road.
fn town(lanes: usize) -> Vec<GestureAt> {
    let edge = 3.12 * lanes as f32 + 4.;
    let street = if lanes == 1 { road(p(-300., 0.), p(300., 0.)) } else { wide_road(p(-300., 0.), p(300., 0.), lanes) };
    let mut all = vec![street];
    // Roundabouts at both ends, so that everybody can turn around.
    for &x in &[-300., 300.] {
        all.push((GestureID::new(), Gesture::new(CBGestureIntent::Roundabout(RoundaboutIntent { center: p(x, 0.), radius: if lanes == 1 { 18. } else { 30. } }))));
        all.push(road(p(x, 0.), p(x, 150.)));
        all.push(road(p(x, 0.), p(x, -150.)));
    }
    for &x in &[-40., 40.] {
        all.push(path(ActivePathKind::Shared, p(x, -edge - 40.), p(x, edge + 40.)));
        all.push(lot(x + 1.75, edge, 18., 20., BuildingStyle::FamilyHouse));
        all.push(lot(x - 19.75, edge, 18., 20., BuildingStyle::FamilyHouse));
        all.push(lot(x + 1.75, -edge, 18., -20., BuildingStyle::GroceryShop));
    }
    for i in 0..6 {
        all.push(lot(90. + 25. * i as f32, edge, 20., 20., BuildingStyle::FamilyHouse));
        all.push(lot(-110. - 25. * i as f32, -edge, 20., -20., BuildingStyle::FamilyHouse));
    }
    all.push(lot(-110., edge, 20., 20., BuildingStyle::Bakery));
    all.push(lot(220., -edge, 20., -20., BuildingStyle::Mill));
    all
}

/// Nobody ever shares the road surface with a car.
fn check(seen: &Seen, tick: usize) {
    for c in &seen.crossings {
        let people = seen.walkers.iter().filter(|w| w.1 == Some(c.id)).count();
        if people == 0 { continue; }
        assert!(!matches!(c.phase, CrossingPhase::Free | CrossingPhase::Requested | CrossingPhase::Rest(_)), "tick {}: on the road in {:?}", tick, c.phase);
        for l in c.lanes.iter() {
            let hold = CrossingHold { id: c.id, zone: l.zone, since: Instant::new(0), locked: true };
            for (trip, car) in seen.traffic.iter().filter(|t| t.0 == l.lane).flat_map(|t| t.1.iter()) {
                assert!(!hold.covers(*car), "tick {}: {:?} {:?} drives on an occupied crossing {:?}", tick, trip, car, l.zone);
            }
        }
    }
}

#[derive(Default)]
struct Result { stopped_and_drove_on: usize, crossed: usize, failed: Vec<String>, arrived: HashSet<TripID>, tick: usize }

/// Runs the city and looks at every single tick while a crossing is in use.
/// `extra` may add trips, `sample` is the speed at which to look.
fn observe(city: &mut City, until: usize, sample: u16, mut extra: impl FnMut(&mut City, &Seen), enough: impl Fn(&Result) -> bool, mut reopen: bool) -> Result {
    let mut r = Result::default();
    // Cars that came driving, then stood still before an occupied crossing.
    let (mut driving, mut stopped, mut counted, mut on_road) = (HashSet::new(), HashMap::new(), HashSet::new(), HashSet::new());
    let (mut report, fast) = (0, city.speed);
    let _ = take_vertical_test_results();
    while city.tick < until && !enough(&r) {
        city.frame();
        r.tick = city.tick;
        let seen = city.look();
        check(&seen, city.tick);
        extra(city, &seen);
        let busy = !stopped.is_empty() || seen.crossings.iter().any(|c| c.phase != CrossingPhase::Free);
        city.speed = if busy { sample } else if !seen.walkers.is_empty() { sample.max(4) } else { fast };
        if city.tick >= report {
            report = city.tick + 2000;
            println!("PROGRESS tick {} cars {} walkers {} crossed {} stopped {} arrived {} failed {} phases {:?}", city.tick, seen.cars, seen.walkers.len(), r.crossed, r.stopped_and_drove_on, r.arrived.len(), r.failed.len(), seen.crossings.iter().map(|c| c.phase).collect::<Vec<_>>());
        }
        for (trip, fate) in take_vertical_test_results() {
            stopped.retain(|(_, t), _| *t != trip);
            match fate {
                TripFate::Success(_) => { r.arrived.insert(trip); }
                // The neighbouring towns cannot be reached without a road there.
                TripFate::SourceOrDestinationNotResolvable => {}
                _ => { println!("FAILED {:?} {:?} at {}", trip, fate, city.tick); r.failed.push(format!("{:?} {:?}", trip, fate)); }
            }
        }
        let now = seen.walkers.iter().filter_map(|w| w.1.map(|c| (w.0, c))).collect::<HashSet<_>>();
        r.crossed += on_road.iter().filter(|w| !now.contains(w)).count();
        on_road = now;
        for c in &seen.crossings {
            let people = on_road.iter().any(|w| w.1 == c.id);
            for l in c.lanes.iter() {
                for (trip, car) in seen.traffic.iter().filter(|t| t.0 == l.lane).flat_map(|t| t.1.iter()) {
                    let key = (c.id, *trip);
                    if car.front <= l.zone.line {
                        if car.velocity > 2. { driving.insert(key); }
                        if people && car.velocity < 0.5 && l.zone.line - car.front < 4. && driving.contains(&key) && !counted.contains(&key) {
                            stopped.entry(key).or_insert(city.tick);
                        }
                    } else if car.rear > l.zone.end {
                        if let Some(since) = stopped.remove(&key) {
                            counted.insert(key);
                            r.stopped_and_drove_on += 1;
                            println!("CAR {:?} stopped at tick {} for somebody on crossing {}, drove on and was across at tick {}", trip, since, c.id, city.tick);
                        }
                    }
                }
            }
        }
        if reopen && !on_road.is_empty() {
            // Close the city with somebody in the middle of the road.
            reopen = false;
            let old = ::std::mem::replace(city, City::closed());
            *city = old.reopen();
            let again = city.look();
            assert_eq!(again.walkers, seen.walkers, "people stay where they were");
            assert_eq!(again.crossings.iter().map(|c| (c.id, c.phase)).collect::<Vec<_>>(), seen.crossings.iter().map(|c| (c.id, c.phase)).collect::<Vec<_>>());
            println!("reopened at tick {} with {} on the road", city.tick, on_road.len());
        }
    }
    println!("CROSSINGS crossed {} stopped and drove on {} arrived {} failed {:?} at tick {}", r.crossed, r.stopped_and_drove_on, r.arrived.len(), r.failed, city.tick);
    r
}

const DAY: usize = 259_200;

/// Residents walk to the shop across the road by themselves.
#[test]
fn residents_cross_by_themselves() {
    on_thread(|| {
        let mut city = City::new(town(1), 32);
        let r = observe(&mut city, DAY, 1, |_, _| {}, |r| r.crossed >= 8, true);
        assert!(r.crossed >= 8 && r.failed.is_empty());
    });
}

/// The walks of residents are repeated and cars are sent along the street in
/// both directions, so that they meet all the time.
fn busy_street(lanes: usize, sample: u16, ticks: usize, car_every: usize, stops: usize) {
    on_thread(move || {
        let mut city = City::new(town(lanes), 32);
        for _ in 0..40 { city.frame(); }
        let seen = city.look();
        assert_eq!(seen.crossings.len(), 2);
        println!("lanes per crossing {:?}", seen.crossings.iter().map(|c| c.lanes.len()).collect::<Vec<_>>());
        assert!(seen.crossings.iter().all(|c| c.lanes.len() >= 2 * lanes));
        let mut walks = Vec::new();
        while walks.len() < 2 {
            city.frame();
            for walk in city.look().routes {
                if walks.iter().all(|w: &(_, ActiveRoute)| w.1.points[0] != walk.1.points[0]) { walks.push(walk); }
            }
            assert!(city.tick < DAY);
        }
        // Give the routes of the cars time to spread over the town.
        while city.tick < 12_000 { city.frame(); }
        city.speed = sample.max(8);
        let (start, mut next_car, mut next_walk, sent) = (city.tick, city.tick, city.tick, RefCell::new(HashSet::new()));
        // Shows what the same street does without people.
        let people = std::env::var_os("GENESIS_NO_WALKS").is_none();
        let end = start + ticks;
        let r = observe(&mut city, end + 30_000, sample, |city, seen| {
            if city.tick >= end { return; }
            if city.tick >= next_car {
                next_car = city.tick + car_every;
                for side in &[-1., 1.] {
                    let stub = |at: f32, leaving: bool| seen.roads.iter().find(|(_, a, b)| {
                        let (inner, outer) = if leaving { (a, b) } else { (b, a) };
                        (inner.x - at).abs() < 20. && inner.y.abs() < 60. && outer.y > 120. && (outer.x - at).abs() < 20.
                    }).map(|r| r.0);
                    if let (Some(from), Some(to)) = (stub(300. * side, false), stub(-300. * side, true)) { let trip = city.send(from, to, None); sent.borrow_mut().insert(trip); }
                }
            }
            if people && city.tick >= next_walk {
                next_walk = city.tick + 170;
                for walk in &walks { let trip = city.send(walk.1.from_site.unwrap().into(), walk.1.to_site.unwrap().into(), Some(walk)); sent.borrow_mut().insert(trip); }
            }
        }, |r| r.tick >= end && sent.borrow().is_subset(&r.arrived), false);
        println!("BUSY {} lanes speed {}: sent {}, still driving {}", lanes, sample, sent.borrow().len(), city.look().cars);
        if !people { return; }
        assert!(r.failed.is_empty());
        assert!(sent.borrow().len() > 20 && sent.borrow().is_subset(&r.arrived), "traffic keeps flowing");
        assert!(r.crossed >= ticks / 170, "people do not wait forever");
        assert!(r.stopped_and_drove_on >= stops);
        let seen = city.look();
        assert!(seen.held == 0 || seen.crossings.iter().any(|c| c.phase != CrossingPhase::Free), "no lane stays closed");
    });
}

#[test] fn cars_stop_for_people_and_drive_on() { busy_street(1, 1, 5_000, 150, 10); }
#[test] fn cars_stop_on_every_lane_of_a_wide_road() { busy_street(3, 1, 5_000, 150, 10); }
#[test] fn crossings_stay_safe_at_high_speed() { busy_street(1, 32, 30_000, 150, 0); }

/// Path and road disappear while somebody is on the crossing.
#[test]
fn removing_path_or_road_under_people_settles() {
    on_thread(|| {
        let all = town(1);
        let (street, walk) = (all[0].clone(), all[7].clone());
        let gone = |g: &GestureAt| (g.0, Gesture::new(CBGestureIntent::Bulldozed));
        let mut city = City::new(all, 32);
        let on_road = |s: &Seen| s.walkers.iter().any(|w| w.1.is_some());
        let first = |city: &mut City| loop {
            city.frame();
            let seen = city.look();
            check(&seen, city.tick);
            city.speed = if seen.walkers.is_empty() { 32 } else { 1 };
            if on_road(&seen) { return seen; }
            assert!(city.tick < 4 * DAY);
        };
        first(&mut city);
        city.implement(vec![gone(&walk)]);
        for _ in 0..40 { city.frame(); }
        assert_eq!(city.look().crossings.len(), 1);
        city.implement(vec![walk.clone()]);
        for _ in 0..40 { city.frame(); }
        assert_eq!(city.look().crossings.len(), 2);
        first(&mut city);
        city.implement(vec![gone(&street)]);
        for _ in 0..40 { city.frame(); }
        let seen = city.look();
        assert!(seen.crossings.is_empty() && seen.unbuilding == 0 && !on_road(&seen));
        city.implement(vec![street.clone()]);
        for _ in 0..40 { city.frame(); }
        let r = observe(&mut city, 6 * DAY, 1, |_, _| {}, |r| r.crossed >= 3, false);
        assert!(r.crossed >= 3, "people cross the new road");
        assert!(city.look().held == 0 || !city.look().walkers.is_empty(), "no lane stays closed");
    });
}

#[test]
fn no_crossing_in_or_beside_a_junction_or_along_the_road() {
    on_thread(|| {
        let mut city = City::new(vec![
            road(p(-200., 0.), p(200., 0.)), road(p(0., 0.), p(0., 200.)),
            path(ActivePathKind::Foot, p(1., -30.), p(-1., 30.)),      // through the junction
            path(ActivePathKind::Foot, p(12., -30.), p(12., 30.)),     // right beside it
            path(ActivePathKind::Foot, p(50., -8.), p(150., 8.)),      // almost along the road
            path(ActivePathKind::Foot, p(-60., 0.), p(-60., 30.)),     // ends on the road
            path(ActivePathKind::Cycle, p(-100., -30.), p(-100., 30.)),
        ], 1);
        for _ in 0..40 { city.frame(); }
        let seen = city.look();
        println!("usable {} unusable {}", seen.crossings.len(), seen.unusable);
        assert_eq!((seen.crossings.len(), seen.unusable), (1, 4));
    });
}

#[test]
fn a_lane_locks_only_when_every_car_stands_or_is_far() {
    let hold = CrossingHold { id: 1, zone: CrossingZone { line: 100., end: 106., seconds: 3. }, since: Instant::new(0), locked: false };
    let car = |middle: f32, velocity: f32| Extent { front: middle + 2., rear: middle - 2., velocity };
    let lock = |cars: &[Extent]| hold.can_lock(Instant::new(10), cars.iter().cloned());
    assert!(lock(&[]) && lock(&[car(60., 8.)]) && lock(&[car(97., 0.)]) && lock(&[car(109., 3.)]));
    assert!(!lock(&[car(85., 8.)]), "close and driving");
    assert!(!lock(&[car(103., 0.)]), "standing on the crossing");
    assert!(!lock(&[car(107., 0.)]), "tail still on the crossing");
    assert!(!hold.stops(car(95., 8.)), "too close to stop");
    assert!(hold.stops(car(80., 8.)));
    // A long vehicle counts from nose to tail.
    assert!(!lock(&[Extent { front: 112., rear: 100., velocity: 0. }]));
}

/// Buses are longer than cars: they stop before people too, and people never
/// step onto the road behind the front of one.
#[test]
fn buses_wait_for_people() {
    on_thread(|| {
        let mut gestures = town(1);
        let stops = vec![p(-190., -4.3), p(0., -4.3), p(190., 4.3), p(0., 4.3)];
        gestures.push((GestureID::new(), Gesture::new(CBGestureIntent::BusLine(::transport::transit::BusLineIntent { stops: stops.into(), buses: 10 }))));
        let mut city = City::new(gestures, 32);
        let (passed, waited) = (RefCell::new(HashSet::new()), RefCell::new(HashSet::new()));
        let r = observe(&mut city, 2 * DAY, 1, |_, seen| {
            for c in &seen.crossings {
                let people = seen.walkers.iter().any(|w| w.1 == Some(c.id));
                for l in c.lanes.iter() {
                    for (trip, car) in seen.traffic.iter().filter(|t| t.0 == l.lane).flat_map(|t| t.1.iter()).filter(|t| seen.buses.contains(&t.0)) {
                        assert!(car.front - car.rear > 9., "a bus is longer than a car");
                        if car.front > l.zone.line && car.rear <= l.zone.end { passed.borrow_mut().insert(*trip); }
                        if people && car.velocity < 0.5 && car.front <= l.zone.line && l.zone.line - car.front < 4. { waited.borrow_mut().insert(*trip); }
                    }
                }
            }
        }, |r| r.crossed >= 8 && waited.borrow().len() >= 2 && passed.borrow().len() >= 2, true);
        println!("BUSES {} drove over a crossing, {} waited for people, {} people crossed", passed.borrow().len(), waited.borrow().len(), r.crossed);
        assert!(r.crossed >= 8 && waited.borrow().len() >= 2 && passed.borrow().len() >= 2);
        // A bus that finds no room at its first stop tries again.
        assert!(r.failed.iter().all(|f| f.contains("ForceStopped")), "{:?}", r.failed);
    });
}
