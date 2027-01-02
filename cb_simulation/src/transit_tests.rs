//! Whole cities with bus lines. People decide for themselves whether they take
//! the bus.
use cb_planning::{Gesture, GestureID};
use city_tests::{beside, building, gesture, on_thread, roundabout_town, City, GestureAt, Seen};
use economy::households::tasks::TaskState;
use economy::resources::Resource;
use land_use::buildings::BuildingStyle;
use planning::CBGestureIntent;
use transport::pathfinding::trip::{take_vertical_test_results, TripFate};
use transport::transport_planning::{RoadLaneConfig, RoadSurface};
use transport::transit::{BusLineIntent, Line, RiderPhase, Transit};

/// A stop beside the lane that leads away from the centre.
fn stop(degrees: f32, along: f32) -> ::descartes::P2 { beside(degrees, along, 4.3) }

fn line(stops: &[(f32, f32)], buses: u8) -> GestureAt {
    gesture(CBGestureIntent::BusLine(BusLineIntent { stops: stops.iter().map(|s| stop(s.0, s.1)).collect(), buses }))
}

fn town(families: usize, buses: u8) -> (Vec<GestureAt>, GestureID) {
    let mut all = roundabout_town();
    for i in 0..families { all.push(building([0., 90.][i % 2], 50. + 25. * (i / 2) as f32, BuildingStyle::FamilyHouse)); }
    all.push(building(180., 90., BuildingStyle::GroceryShop));
    let line = line(&[(0., 110.), (180., 120.), (90., 110.)], buses);
    let id = line.0;
    all.push(line);
    (all, id)
}

fn transit(seen: &Seen) -> &Transit { seen.transit.as_ref().unwrap() }
fn only_line(seen: &Seen) -> &Line { &transit(seen).lines[0] }

/// The line is not there until it is built.
fn buses_on(seen: &Seen) -> usize { transit(seen).lines.iter().map(|l| l.buses.len()).sum() }

fn consistent(seen: &Seen) {
    let t = transit(seen);
    for l in t.lines.iter() {
        for bus in l.buses.iter() {
            assert!(seen.buses.iter().filter(|b| **b == bus.trip).count() <= 1, "a bus exists once");
        }
    }
    for rider in t.riders.iter() {
        let travelling = seen.households.values().flat_map(|h| h.core.member_tasks.iter())
            .any(|task| matches!(task.state, TaskState::InTrip(trip) if trip == rider.trip));
        assert!(travelling, "{:?} belongs to nobody on the way", rider.trip);
        if let RiderPhase::Riding(bus) = rider.phase { assert!(t.lines.iter().any(|l| l.buses.iter().any(|b| b.trip == bus))); }
    }
    if let Some(space) = seen.behind_bus { assert!(space > -0.5, "a car drives into a bus: {}", space); }
}

#[test]
fn a_shopper_takes_the_bus_there_and_back() {
    on_thread(|| {
        let (gestures, _) = town(1, 2);
        let mut city = City::new(gestures, 4);
        let seen = city.until("two buses", 20_000, |s, _| buses_on(s) == 2);
        println!("legs {:?}", only_line(&seen).stops.iter().map(|s| s.leg).collect::<Vec<_>>());
        let seen = city.until("walking to the stop", 60_000, |s, _| transit(s).riders.iter().any(|r| matches!(r.phase, RiderPhase::ToStop(_))));
        let trip = transit(&seen).riders[0].trip;
        assert_eq!((transit(&seen).riders[0].ride.from, transit(&seen).riders[0].ride.to), (0, 1));
        let phase = move |s: &Seen| transit(s).riders.iter().find(|r| r.trip == trip).map(|r| r.phase);
        city.until("waiting", 3_000, |s, _| { consistent(s); matches!(phase(s), Some(RiderPhase::Waiting(_))) });
        let seen = city.until("on the bus", 20_000, |s, _| { consistent(s); matches!(phase(s), Some(RiderPhase::Riding(_))) });
        // Close the city halfway the journey.
        let before = (phase(&seen), only_line(&seen).buses.iter().map(|b| (b.trip, b.stop)).collect::<Vec<_>>());
        let mut city = city.reopen();
        let seen = city.look();
        assert_eq!(before, (phase(&seen), only_line(&seen).buses.iter().map(|b| (b.trip, b.stop)).collect::<Vec<_>>()));
        city.until("walking to the shop", 20_000, |s, _| { consistent(s); matches!(phase(s), Some(RiderPhase::FromStop(_))) });
        city.until("shopping", 3_000, |s, _| s.households.values().filter(|h| h.kind == "Family").flat_map(|h| h.core.member_tasks.iter())
            .any(|t| matches!(t.goal, Some((Resource::Groceries, _))) && matches!(t.state, TaskState::StartedAt(..))));
        city.until("the way back", 60_000, |s, _| transit(s).riders.iter().any(|r| r.ride.from == 1 && r.ride.to == 0 && matches!(r.phase, RiderPhase::FromStop(_))));
    });
}

#[test]
fn a_busy_line_keeps_running() {
    on_thread(|| {
        let (mut gestures, _) = town(14, 4);
        // A second line uses two of the same stops, so buses queue behind each other.
        gestures.push(line(&[(180., 120.), (90., 110.), (270., 110.)], 4));
        let mut city = City::new(gestures, 32);
        city.until("all buses", 60_000, |s, _| buses_on(s) == 8);
        let buses = |s: &Seen| { let mut b = transit(s).lines.iter().flat_map(|l| l.buses.iter()).map(|b| b.trip).collect::<Vec<_>>(); b.sort_by_key(|t| format!("{:?}", t)); b };
        city.until("routes settled", 60_000, |_, tick| tick > 30_000);
        let first = { let seen = city.look(); buses(&seen) };
        let _ = take_vertical_test_results();
        let end = city.tick + 259_200;
        let (mut good, mut bad, mut space, mut longest) = (0, Vec::new(), None::<f32>, 0);
        while city.tick < end {
            city.frame();
            for (id, fate) in take_vertical_test_results() { if let TripFate::Success(_) = fate { good += 1; } else { bad.push((id, format!("{:?}", fate))); } }
            let seen = city.look();
            consistent(&seen);
            assert_eq!(seen.buses.len(), 8, "buses stay on the road");
            if let Some(s) = seen.behind_bus { space = Some(space.map_or(s, |old| old.min(s))); }
            for r in transit(&seen).riders.iter() { if let RiderPhase::Waiting(since) = r.phase { longest = longest.max(city.tick.saturating_sub(since)); } }
        }
        let seen = city.look();
        let carried: u32 = transit(&seen).lines.iter().map(|l| l.carried).sum();
        println!("BUSY LINE {} trips, failed {:?}, {} by bus, least space behind a bus {:?}, longest wait {} ticks", good, bad, carried, space, longest);
        assert_eq!(buses(&seen), first, "the same buses all day");
        assert!(space.unwrap() < 20.0, "something drove behind a bus");
        assert!(bad.is_empty());
        assert!(carried > 10);
    });
}

#[test]
fn lines_can_be_removed_and_rebuilt_in_use() {
    on_thread(|| {
        let (gestures, id) = town(8, 3);
        let (road, bus_line) = (gestures[1].clone(), gestures.last().unwrap().clone());
        let gone = |id: GestureID| (id, Gesture::new(CBGestureIntent::Bulldozed));
        let mut city = City::new(gestures, 4);
        let riding = |s: &Seen| transit(s).riders.iter().any(|r| matches!(r.phase, RiderPhase::Riding(_)));
        city.until("someone on the bus", 90_000, |s, _| riding(s));
        city.implement(vec![gone(id)]);
        for _ in 0..5 { city.frame(); }
        let seen = city.look();
        assert!(transit(&seen).lines.is_empty() && seen.buses.is_empty());
        assert!(transit(&seen).riders.iter().all(|r| matches!(r.phase, RiderPhase::FromStop(_))));
        let mut city = city.reopen();
        // A line without a route stands still; it starts once the road is back.
        city.implement(vec![gone(road.0)]);
        city.implement(vec![bus_line]);
        for _ in 0..2000 { city.frame(); }
        let seen = city.look();
        assert!(!only_line(&seen).is_operating() && seen.buses.is_empty());
        city.implement(vec![road]);
        city.until("buses again", 30_000, |s, _| { consistent(s); only_line(s).buses.len() == 3 });
        city.until("passengers again", 300_000, |s, _| { consistent(s); only_line(s).carried > 0 });
    });
}

#[test]
fn nobody_takes_a_bus_that_is_slower() {
    on_thread(|| {
        let mut gestures = roundabout_town();
        gestures.extend(vec![building(0., 60., BuildingStyle::FamilyHouse), building(180., 60., BuildingStyle::GroceryShop)]);
        // Stops far out, a detour and one bus.
        gestures.push(line(&[(0., 225.), (90., 225.), (270., 225.), (180., 225.), (90., 200.), (270., 200.)], 1));
        let mut city = City::new(gestures, 4);
        for _ in 0..1000 { city.frame(); }
        let seen = city.look();
        println!("SLOW LINE at tick {} {:?}", city.tick, only_line(&seen).stops.iter().map(|s| (s.at, s.leg)).collect::<Vec<_>>());
        city.until("the bus", 20_000, |s, _| buses_on(s) == 1);
        let _ = take_vertical_test_results();
        let mut trips = 0;
        city.until("three trips", 200_000, |s, _| {
            assert!(transit(s).riders.is_empty());
            trips += take_vertical_test_results().iter().filter(|r| matches!(r.1, TripFate::Success(_))).count();
            trips >= 3
        });
    });
}

/// The player widens the road at two stops, and makes it narrow again.
#[test]
fn a_line_keeps_running_when_its_road_changes() {
    on_thread(|| {
        let (gestures, _) = town(1, 2);
        let narrow = gestures[1].clone();
        let mut wide = narrow.clone();
        if let CBGestureIntent::Road(ref mut road) = wide.1.intent { road.lane_config = RoadLaneConfig::bounded(3, 3, RoadSurface::Asphalt); } else { panic!("a road"); }
        let mut city = City::new(gestures, 4);
        let at = |s: &Seen| only_line(s).stops[0].at.map(|at| at.0);
        let running = |s: &Seen| !transit(s).lines.is_empty() && only_line(s).is_operating() && buses_on(s) == 2;
        let first = at(&city.until("two buses", 20_000, |s, _| running(s)));
        city.implement(vec![wide]);
        let second = at(&city.until("running on the wide road", 20_000, |s, _| running(s) && at(s) != first));
        let mut city = city.reopen();
        city.implement(vec![narrow]);
        city.until("running on the narrow road", 20_000, |s, _| running(s) && at(s) != second);
        city.until("a passenger", 260_000, |s, _| only_line(s).carried > 0);
    });
}
