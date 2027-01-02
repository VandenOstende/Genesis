//! How busy a city is at every hour of the day, measured in a town that fills
//! its own zones. Nothing is ordered by the test itself.
use cb_time::units::{Instant, TimeOfDay};
use city_tests::{gesture, on_thread, road, City, GestureAt, Seen};
use descartes::{Closedness, Corner, EditArcLinePath, P2, ResolutionStrategy};
use economy::households::tasks::TaskState;
use economy::resources::Resource;
use kay::TypedID;
use land_use::zone_planning::{LandUse, ZoneConfig, ZoneIntent};
use planning::CBGestureIntent;
use std::collections::{BTreeMap, HashMap};
use transport::pathfinding::trip::{take_vertical_test_results, TripFate, TripID};
use transport::transit::{BusLineIntent, RiderPhase};

pub const DAY: usize = 24 * 3600 * 3;
const HOUR: usize = DAY / 24;

fn lots(land_use: LandUse, x: f32, n: usize, side: f32, y: f32) -> Vec<GestureAt> {
    (0..n).map(|i| {
        let (a, b) = (x + 26. * i as f32, x + 26. * i as f32 + 23.);
        gesture(CBGestureIntent::Zone(ZoneIntent {
            boundary: EditArcLinePath::new(vec![(a, y), (b, y), (b, y + side * 40.), (a, y + side * 40.)].into_iter()
                .map(|(x, y)| Corner::new(P2::new(x, y), None, None)).collect::<Vec<_>>(), ResolutionStrategy::AssumeLines, Closedness::AlwaysClosed),
            config: ZoneConfig { land_use, max_height: None, set_back: None },
        }))
    }).collect()
}

/// Three streets and two cross streets: six junctions, and roads that lead out
/// of town. `homes` is the number of lots for homes on every stretch.
fn town(homes: usize, work: usize, buses: u8) -> Vec<GestureAt> {
    let mut all = vec![];
    for y in &[-180., 0., 180.] { all.push(road(P2::new(-420., *y), P2::new(420., *y))); }
    for x in &[-120., 120.] { all.push(road(P2::new(*x, -330.), P2::new(*x, 330.))); }
    for y in &[-180., 0., 180.] {
        for side in &[-1., 1.] { all.extend(lots(LandUse::Residential, -390., homes, *side, *y)); }
    }
    all.extend(lots(LandUse::Commercial, -85., work.min(6), 1., 0.));
    all.extend(lots(LandUse::Industrial, -85., work.min(6), -1., 0.));
    all.extend(lots(LandUse::Industrial, 150., work, 1., 0.));
    all.extend(lots(LandUse::Agricultural, 150., work, 1., 180.));
    if buses > 0 {
        let stops = vec![(-300., -4.3), (0., -4.3), (250., -4.3), (250., 4.3), (0., 4.3), (-300., 4.3)];
        all.push(gesture(CBGestureIntent::BusLine(BusLineIntent { stops: stops.into_iter().map(|(x, y)| P2::new(x, y)).collect(), buses })));
    }
    all
}

#[derive(Default, Debug, Clone)]
struct Hour { samples: usize, cars: usize, queued: usize, buses: usize, moving: usize, riders: usize, walkers: usize, trips: BTreeMap<&'static str, usize>, minutes: Vec<f32>, failed: usize }

fn purpose(kind: &'static str, goal: Resource) -> &'static str {
    match (kind, goal) {
        ("Family", Resource::Money) => "work", ("Family", Resource::Groceries) => "shop", ("Family", Resource::Wakefulness) => "home", ("Family", _) => "leisure",
        _ => "goods",
    }
}

fn hour(tick: usize) -> usize { TimeOfDay::from(Instant::new(tick)).hours_minutes().0 }

struct Measured { hours: Vec<Hour>, last: Seen, failed: HashMap<String, usize> }

/// Lets the town grow for a day, and then counts for `days` days.
fn measure(name: &str, gestures: Vec<GestureAt>, days: usize) -> Measured {
    let mut city = City::new(gestures, 32);
    while city.tick < DAY { city.frame(); }
    let _ = take_vertical_test_results();
    let mut hours = vec![Hour::default(); 24];
    let (mut open, mut known) = (HashMap::<TripID, usize>::new(), HashMap::<TripID, ()>::new());
    let mut failed = HashMap::new();
    let mut before = HashMap::<TripID, (String, f32)>::new();
    let end = city.tick + days * DAY;
    let mut frame = 0;
    let mut last = city.look();
    while city.tick < end {
        city.frame();
        frame += 1;
        let h = hour(city.tick);
        for (id, fate) in take_vertical_test_results() {
            if let Some(start) = open.remove(&id) {
                if let TripFate::Success(_) = fate { hours[h].minutes.push((city.tick - start) as f32 / 180.); }
            }
            if !matches!(fate, TripFate::Success(_)) { hours[h].failed += 1; *failed.entry(format!("{:?}", fate)).or_insert(0) += 1; }
        }
        if frame % 4 != 0 { continue; }
        let seen = city.look();
        let now = &mut hours[h];
        for home in seen.households.values() {
            for task in home.core.member_tasks.iter() {
                if let (Some((goal, _)), TaskState::InTrip(trip)) = (task.goal, task.state) {
                    if known.insert(trip, ()).is_none() { *now.trips.entry(purpose(home.kind, goal)).or_insert(0) += 1; open.insert(trip, city.tick); }
                }
            }
        }
        now.samples += 1;
        if frame % 340 == 0 && seen.queued > 45 { for note in &seen.notes { println!("NOTE {:.2} {}", city.tick as f32 / DAY as f32, note); } }
        if frame % 340 == 0 { println!("RUN {} day {:.2} cars {} queued {} trips {}", name, city.tick as f32 / DAY as f32, seen.cars, seen.queued, open.len()); }
        now.cars += seen.cars - seen.buses.len().min(seen.cars);
        now.queued += seen.queued;
        now.walkers += seen.walkers.len();
        if let Some(t) = &seen.transit {
            now.buses += t.lines.iter().map(|l| l.buses.len()).sum::<usize>();
            now.riders += t.riders.iter().filter(|r| matches!(r.phase, RiderPhase::Riding(_))).count();
        }
        let mut places = HashMap::new();
        for (lane, cars) in &seen.traffic { for (trip, car) in cars { if seen.buses.contains(trip) { places.insert(*trip, (format!("{:?}", lane.as_raw()), car.front)); } } }
        now.moving += places.iter().filter(|(trip, place)| before.get(trip).map_or(true, |b| b.0 != place.0 || (b.1 - place.1).abs() > 0.5)).count();
        before = places;
        last = seen;
    }
    let count = |kind: &str| last.households.values().filter(|h| h.kind == kind).count();
    println!("RHYTHM {} families {} shops {} bakeries {} mills {} farms {} towns {}", name, count("Family"), count("GroceryShop"), count("Bakery"), count("Mill"),
        count("CowFarm") + count("GrainFarm") + count("VegetableFarm"), count("NeighboringTownTrade"));
    for h in 0..24 {
        let (h, r) = ((h + 5) % 24, &hours[(h + 5) % 24]);
        let n = r.samples.max(1) as f32;
        let mut minutes = r.minutes.clone();
        minutes.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!("RHYTHM {:02}h cars {:5.1} queued {:4.1} walkers {:4.1} buses {:3.1} moving {:3.1} riders {:3.1} trips/day {:?} median {:.0} min p95 {:.0} failed {}", h, r.cars as f32 / n, r.queued as f32 / n, r.walkers as f32 / n,
            r.buses as f32 / n, r.moving as f32 / n, r.riders as f32 / n, r.trips.iter().map(|(k, v)| (*k, *v as f32 / days as f32)).collect::<Vec<_>>(),
            minutes.get(minutes.len() / 2).unwrap_or(&0.), minutes.get(minutes.len() * 95 / 100).unwrap_or(&0.), r.failed);
    }
    println!("RHYTHM {} failed {:?}", name, failed);
    Measured { hours, last, failed }
}

fn days() -> usize { std::env::var("GENESIS_RHYTHM_DAYS").ok().and_then(|d| d.parse().ok()).unwrap_or(1) }

/// Every hour has traffic in a town of some size, and it never stands still.
fn check(name: &'static str, homes: usize, work: usize, buses: u8) {
    on_thread(move || {
        let all = measure(name, town(homes, work, buses), days());
        let trips = |hours: &[usize]| hours.iter().map(|h| all.hours[*h].trips.values().sum::<usize>()).sum::<usize>();
        assert!(trips(&[23, 0, 1, 2, 3]) > 0, "somebody drives at night");
        assert!(trips(&[7, 8, 13, 14]) > trips(&[0, 1, 2, 3]), "the day is busier than the night");
        for (h, hour) in all.hours.iter().enumerate() { assert!(hour.moving * 5 > hour.buses, "the buses stand still at {}", h); }
        let total = trips(&(0..24).collect::<Vec<_>>());
        assert!(all.failed.values().sum::<usize>() * 50 <= total, "{:?} of {} trips failed", all.failed, total);
        assert!(all.last.cars < 110, "{} cars are still on the road", all.last.cars);
    });
}

#[test] fn rhythm_small() { check("small", 2, 2, 2); }
#[test] fn rhythm_middle() { check("middle", 5, 4, 4); }
#[test] fn rhythm_large() { check("large", 10, 9, 6); }

/// Keeps `wanted` cars on a bare network of six junctions, and then lets all
/// of them finish. A junction that locks up keeps its cars forever.
fn rush(wanted: usize, speed: u16) {
    let mut city = City::new(town(0, 0, 6), speed);
    let roads = city.until("roads with buses", 30_000, |s, _| s.buses.len() == 6).roads;
    let (mut arrived, mut failed, mut number) = (0, 0, 0usize);
    let _ = take_vertical_test_results();
    let start = city.tick;
    let mut left = 0;
    for round in 0..250 {
        for _ in 0..(600 / speed as usize) { city.frame(); }
        for (_, fate) in take_vertical_test_results() { if let TripFate::Success(_) = fate { arrived += 1; } else { failed += 1; } }
        let seen = city.look();
        left = seen.cars - seen.buses.len().min(seen.cars);
        if round % 15 == 14 { println!("RUSH {} speed {} at {} cars {} queued {} arrived {} failed {}", wanted, speed, city.tick - start, left, seen.queued, arrived, failed); }
        if round == 249 { for note in &seen.notes { println!("NOTE {}", note); } }
        if round >= 110 { if left == 0 { break; } continue; }
        for _ in left..wanted.min(left + 12) {
            number += 1;
            let (from, to) = (roads[number * 7 % roads.len()].0, roads[(number * 13 + number / roads.len() + 5) % roads.len()].0);
            if from != to { city.send(from, to, None); }
        }
    }
    println!("RUSH {} speed {} ended with {} arrived {} failed {}", wanted, speed, left, arrived, failed);
    assert_eq!(left, 0, "cars that never arrive");
}

#[test] fn a_busy_town_does_not_lock_up() { on_thread(|| rush(100, 8)); }
#[test] fn a_very_busy_town_does_not_lock_up() { on_thread(|| rush(180, 8)); }
#[test] fn a_very_busy_town_does_not_lock_up_at_speed_32() { on_thread(|| rush(180, 32)); }

/// Homes on one side and shops on the other, with a bus line in between. The
/// neighbouring town is closer to the homes than the shops are.
#[test]
fn people_shop_and_work_in_their_own_city() { on_thread(|| {
    let mut all = vec![road(P2::new(-400., 0.), P2::new(400., 0.)), road(P2::new(0., 0.), P2::new(0., 250.))];
    for side in &[-1., 1.] { all.extend(lots(LandUse::Residential, -330., 6, *side, 0.)); all.extend(lots(LandUse::Commercial, 180., 4, *side, 0.)); }
    let stops = vec![P2::new(-230., -4.3), P2::new(230., -4.3), P2::new(230., 4.3), P2::new(-230., 4.3)];
    all.push(gesture(CBGestureIntent::BusLine(BusLineIntent { stops: stops.into(), buses: 4 })));
    let mut city = City::new(all, 32);
    let (mut known, mut to) = (HashMap::new(), BTreeMap::new());
    while city.tick < 5 * DAY / 2 {
        for _ in 0..8 { city.frame(); }
        let seen = city.look();
        // Families of the neighbouring towns shop where they want.
        let towns = seen.households.values().filter(|h| h.kind == "NeighboringTownTrade").map(|h| h.site).collect::<Vec<_>>();
        for home in seen.households.values().filter(|h| h.kind == "Family" && !towns.contains(&h.site)) {
            for task in home.core.member_tasks.iter() {
                if let (Some((goal, offer)), TaskState::InTrip(trip)) = (task.goal, task.state) {
                    let host = seen.households.get(&format!("{:?}", offer.household.as_raw())).map_or("?", |h| h.kind);
                    if known.insert(trip, ()).is_none() && city.tick > DAY / 2 { *to.entry((purpose("Family", goal), host)).or_insert(0) += 1; }
                }
            }
        }
    }
    let seen = city.look();
    let carried = seen.transit.as_ref().unwrap().lines[0].carried;
    println!("OWN CITY {:?} carried by bus {}", to, carried);
    let count = |kind: &'static str| *to.get(&("shop", kind)).unwrap_or(&0);
    assert!(count("GroceryShop") > 3 * count("NeighboringTownTrade"), "people shop in their own city");
    assert!(carried >= 10, "people take the bus");
}); }
