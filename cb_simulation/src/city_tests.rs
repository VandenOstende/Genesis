//! Whole cities as the server runs them: real plan manager, construction,
//! immigration, market and clock. Nothing is ordered by the test itself.
use cb_planning::{Gesture, GestureID, Plan, Project};
use cb_time::{actors::TimeID, units::{Instant, TimeOfDay}};
use descartes::{Area, Closedness, EditArcLinePath, ResolutionStrategy, ClosedLinePath, Corner, LinePath, P2, V2, WithUniqueOrthogonal};
use economy::households::{DecisionState, Household, HouseholdCore, HouseholdID, OfferID};
use economy::market::Market;
use economy::households::household_kinds::{bakery::Bakery, family::Family, grocery_shop::GroceryShop, mill::Mill, cow_farm::CowFarm, grain_farm::GrainFarm, vegetable_farm::VegetableFarm, neighboring_town_trade::NeighboringTownTrade};
use economy::households::tasks::TaskState;
use economy::resources::Resource;
use kay::{Actor, ActorSystem, Fate, Networking, Tuning, TypedID};
use land_use::buildings::{Building, BuildingStyle};
use land_use::zone_planning::{BuildingIntent, LandUse, Lot, ZoneConfig, ZoneIntent};
use parking_occupancy::{BayState, ParkingBook, ParkingDirectory, VehicleLocation};
use planning::{CBGestureIntent, CBPlanManagerID};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use transport::active_mobility::ActiveMobility;
use transport::crossings::{Crossing, Extent};
use transport::lane::{Lane, SwitchLane};
use transport::microtraffic::LaneLikeID;
use transport::pathfinding::{RoughLocation, RoughLocationID};
use transport::pathfinding::trip::{take_vertical_test_results, TripFate, TripID};
use transport::transport_planning::{RoadIntent, RoadLaneConfig, RoadSurface, roundabout::RoundaboutIntent};

type N = f32;
type Gestures = Vec<(GestureID, Gesture<CBGestureIntent>)>;

pub fn gesture(intent: CBGestureIntent) -> (GestureID, Gesture<CBGestureIntent>) { (GestureID::new(), Gesture::new(intent)) }

pub type GestureAt = (GestureID, Gesture<CBGestureIntent>);

pub fn road(a: P2, b: P2) -> (GestureID, Gesture<CBGestureIntent>) {
    let d = (b - a).normalize();
    gesture(CBGestureIntent::Road(RoadIntent::new(
        vec![Corner::new(a, Some(d), Some(d)), Corner::new(b, Some(d), Some(d))],
        RoadLaneConfig::bounded(1, 1, RoadSurface::Asphalt))))
}

/// A point beside a road through the centre: `along` from the centre, `side` to
/// the right when looking away from it.
pub fn beside(degrees: N, along: N, side: N) -> P2 {
    let d = V2::new(degrees.to_radians().cos(), degrees.to_radians().sin());
    P2::new(0., 0.) + d * along + d.orthogonal_right() * side
}

/// The corners of a site with its front along such a road.
fn site(degrees: N, along: N, width: N, depth: N, side: N) -> Vec<P2> {
    vec![beside(degrees, along, side), beside(degrees, along + width, side),
        beside(degrees, along + width, side + side.signum() * depth), beside(degrees, along, side + side.signum() * depth)]
}

pub fn building_at(corners: Vec<P2>, style: BuildingStyle) -> (GestureID, Gesture<CBGestureIntent>) {
    let mut closed = corners.clone();
    closed.push(corners[0]);
    let area = Area::new_simple(ClosedLinePath::new(LinePath::new(closed.into()).unwrap()).unwrap().to_clockwise());
    gesture(CBGestureIntent::Building(BuildingIntent { building_style: style, lot: Lot {
        area: area.clone(), original_area: area, original_lot_id: corners[0].x.to_bits() ^ corners[0].y.to_bits(),
        zone_configs: Default::default(),
        road_boundaries: vec![LinePath::new(vec![corners[0], corners[1]].into()).unwrap()].into(),
    } }))
}

pub fn building(degrees: N, along: N, style: BuildingStyle) -> (GestureID, Gesture<CBGestureIntent>) {
    building_at(site(degrees, along, 20., 20., 6.), style)
}

/// A zone that the town itself fills with buildings.
pub fn zone(degrees: N, along: N, width: N, land_use: LandUse) -> (GestureID, Gesture<CBGestureIntent>) {
    gesture(CBGestureIntent::Zone(ZoneIntent {
        boundary: EditArcLinePath::new(site(degrees, along, width, 40., 0.).into_iter().map(|p| Corner::new(p, None, None)).collect::<Vec<_>>(),
            ResolutionStrategy::AssumeLines, Closedness::AlwaysClosed),
        config: ZoneConfig { land_use, max_height: None, set_back: None },
    }))
}

pub fn parking(degrees: N, along: N, depth: N) -> (GestureID, Gesture<CBGestureIntent>) {
    gesture(CBGestureIntent::Parking(::parking::ParkingIntent { corners: site(degrees, along, 20., depth, 7.5).into() }))
}

pub fn roundabout_town() -> Gestures {
    let mut all = vec![gesture(CBGestureIntent::Roundabout(RoundaboutIntent { center: P2::new(0., 0.), radius: 18. }))];
    all.extend([0., 90., 180., 270.].iter().map(|a| road(P2::new(0., 0.), beside(*a, 250., 0.))));
    all
}

#[derive(Copy, Clone)] struct Look;

#[derive(Clone)]
pub struct SeenHousehold { pub kind: &'static str, pub core: HouseholdCore, pub site: RoughLocationID }
#[derive(Clone)]
pub struct SeenBuilding { pub id: RoughLocationID, pub style: BuildingStyle, pub connected: bool }

#[derive(Default, Clone)]
pub struct Seen {
    pub households: HashMap<String, SeenHousehold>,
    pub buildings: Vec<SeenBuilding>,
    pub book: Option<ParkingBook>,
    pub cars: usize,
    /// Lanes on a roundabout, cars on them, and lanes that wait to disappear.
    pub ring: (usize, usize),
    pub unbuilding: usize,
    pub crossings: Vec<Crossing>,
    pub unusable: u32,
    /// People on the way, and the crossing they are on right now.
    pub walkers: Vec<(TripID, Option<u64>)>,
    /// Cars on lanes that stop for a crossing.
    pub traffic: Vec<(LaneLikeID, Vec<(TripID, Extent)>)>,
    pub held: usize,
    /// Cars that stand still in front of a junction.
    pub queued: usize,
    pub routes: Vec<(::transport::trip_owner::TripOwner, ::transport::active_routing::ActiveRoute)>,
    /// Ordinary lanes with their two ends.
    pub roads: Vec<(RoughLocationID, P2, P2)>,
    /// The landmark of every lane, and all lanes.
    pub landmarks: Vec<::transport::pathfinding::LinkID>,
    pub lanes: Vec<::transport::pathfinding::LinkID>,
    pub offers: Vec<OfferID>,
    pub transit: Option<::transport::transit::Transit>,
    /// Buses on lanes, and the smallest space behind one.
    pub buses: Vec<TripID>,
    pub behind_bus: Option<f32>,
    /// Every lane with cars in words, only with GENESIS_LANE_NOTES.
    pub notes: Vec<String>,
}

impl Seen {
    /// Nobody waits at a place that is gone, and the market only offers what exists.
    fn leftovers(&self) -> (usize, usize) {
        let mut places = self.lanes.iter().map(|l| l.as_raw()).collect::<Vec<_>>();
        places.extend(self.buildings.iter().map(|b| b.id.as_raw()));
        let lost = self.households.values().flat_map(|h| h.core.member_tasks.iter()).filter(|t| match t.state {
            TaskState::IdleAt(place) => !places.contains(&place.as_raw()) && !self.households.contains_key(&format!("{:?}", place.as_raw())),
            _ => false,
        }).count();
        (lost, self.offers.iter().filter(|o| !self.households.contains_key(&key(o.household))).count())
    }
}

pub struct City { sys: Option<Box<ActorSystem>>, seen: Rc<RefCell<Seen>>, save: std::path::PathBuf, pub tick: usize, pub speed: u16 }

fn key(id: HouseholdID) -> String { format!("{:?}", id.as_raw()) }

impl City {
    fn open(save: std::path::PathBuf, tick: usize, speed: u16) -> Self {
        let mut sys = Box::new(ActorSystem::new_mmap_persisted(
            Networking::new(0, vec!["127.0.0.1:0".into()], 500_000, 2, 5), &save,
            Tuning { instance_chunk_size: 256 * 1024, instance_entry_chunk_size: 64 * 1024,
                instance_versions_chunk_size: 64 * 1024, instance_free_chunk_size: 64 * 1024, inbox_queue_chunk_size: 256 * 1024 }));
        ::setup_common(&mut sys);
        assert_eq!(sys.validate_compact_state(), Ok(()));
        let seen = Rc::new(RefCell::new(Seen::default()));
        macro_rules! household { ($($kind:ident)*) => { $({
            let out = seen.clone();
            sys.add_handler::<$kind, Look, _>(move |_, h, _| {
                let id: HouseholdID = h.id_as();
                out.borrow_mut().households.insert(key(id), SeenHousehold { kind: stringify!($kind), core: h.core().clone(), site: h.site() });
                Fate::Live
            }, false);
        })* } }
        household!(Family GroceryShop Bakery Mill CowFarm GrainFarm VegetableFarm NeighboringTownTrade);
        let out = seen.clone();
        sys.add_handler::<Building, Look, _>(move |_, b, _| {
            out.borrow_mut().buildings.push(SeenBuilding { id: b.id_as(), style: b.test_style(), connected: b.location.is_some() });
            Fate::Live
        }, false);
        let out = seen.clone();
        sys.add_handler::<Market, Look, _>(move |_, m, _| { out.borrow_mut().offers = m.test_offers(); Fate::Live }, false);
        let out = seen.clone();
        sys.add_handler::<ParkingDirectory, Look, _>(move |_, d, _| { out.borrow_mut().book = Some(d.test_book()); Fate::Live }, false);
        let out = seen.clone();
        sys.add_handler::<Lane, Look, _>(move |_, l, _| { 
            let mut seen = out.borrow_mut();
            if !l.microtraffic.cars.is_empty() && std::env::var_os("GENESIS_LANE_NOTES").is_some() {
                let (a, b) = (l.construction.path.start(), l.construction.path.end());
                seen.notes.push(format!("LANE {:?} junction {} ({:.0} {:.0})-({:.0} {:.0}) length {:.1} green {} unbuilding {:?} holds {} cars {:?} obstacles {:?}", l.id.as_raw(), l.connectivity.on_intersection, a.x, a.y, b.x, b.y,
                    l.construction.length, l.microtraffic.green, l.construction.unbuilding_for.is_some(), l.microtraffic.holds.len(),
                    l.microtraffic.cars.iter().map(|c| format!("{:.1} v{:.1} a{:.1}{} {}", *c.position, c.velocity, c.acceleration, if c.bus.is_some() { " bus" } else { "" },
                        c.next_hop_interaction.map_or("here".into(), |i| match l.connectivity.interactions[i as usize] {
                            ::transport::lane::connectivity::Interaction::Next { next, green } => format!("next {:?} {}", next.as_raw(), green),
                            ::transport::lane::connectivity::Interaction::Switch { via, start, end, .. } => format!("switch {:?} {:.0}-{:.0}", via.as_raw(), start, end), _ => "?".into() }))).collect::<Vec<_>>(),
                    l.microtraffic.obstacles.iter().map(|(o, from)| format!("{:.1} v{:.1} {:?}", *o.position, o.velocity, from.as_raw())).collect::<Vec<_>>()));
            }
            seen.lanes.push(l.id_as());
            seen.landmarks.extend(l.pathfinding.location.map(|location| location.landmark));
            seen.cars += l.microtraffic.cars.len();
            if !l.connectivity.on_intersection { seen.queued += l.microtraffic.cars.iter().filter(|c| c.bus.is_none() && c.velocity < 0.3).count(); }
            if l.on_roundabout() { seen.ring.0 += 1; seen.ring.1 += l.microtraffic.cars.len(); }
            for (i, car) in l.microtraffic.cars.iter().enumerate().filter(|(_, car)| car.bus.is_some()) {
                seen.buses.push(car.trip);
                if i > 0 {
                    let space = car.rear() - l.microtraffic.cars[i - 1].front();
                    seen.behind_bus = Some(seen.behind_bus.map_or(space, |s| s.min(space)));
                }
            }
            if l.construction.unbuilding_for.is_some() { seen.unbuilding += 1; }
            seen.held += l.microtraffic.holds.len();
            if !l.connectivity.on_intersection && l.pathfinding.location.is_some() { seen.roads.push((l.id_as(), l.construction.path.start(), l.construction.path.end())); }
            if !l.connectivity.on_intersection { seen.traffic.push((l.id_as(), l.microtraffic.cars.iter().map(|c| (c.trip, c.extent())).collect())); }
            Fate::Live
        }, false);
        let out = seen.clone();
        sys.add_handler::<SwitchLane, Look, _>(move |_, l, _| {
            let mut seen = out.borrow_mut();
            if !l.microtraffic.cars.is_empty() && std::env::var_os("GENESIS_LANE_NOTES").is_some() {
                seen.notes.push(format!("SWITCH {:?} length {:.1} holds {} cars {:?}", l.id.as_raw(), l.construction.length, l.microtraffic.holds.len(),
                    l.microtraffic.cars.iter().map(|c| format!("{:.1} v{:.1} a{:.1} side {:.2}", *c.position, c.velocity, c.acceleration, c.switch_position)).collect::<Vec<_>>()));
            }
            seen.held += l.microtraffic.holds.len();
            seen.buses.extend(l.microtraffic.cars.iter().filter(|car| car.bus.is_some()).map(|car| car.trip));
            seen.traffic.push((l.id_as(), l.microtraffic.cars.iter().map(|c| (c.trip, c.extent())).collect()));
            Fate::Live
        }, false);
        let out = seen.clone();
        sys.add_handler::<ActiveMobility, Look, _>(move |_, a, _| {
            let mut seen = out.borrow_mut();
            seen.crossings = a.crossings.to_vec();
            seen.unusable = a.unusable;
            seen.walkers = a.test_people();
            seen.routes = a.test_routes();
            Fate::Live
        }, false);
        let out = seen.clone();
        sys.add_handler::<::transport::transit::Transit, Look, _>(move |_, t, _| { out.borrow_mut().transit = Some(t.clone()); Fate::Live }, false);
        City { sys: Some(sys), seen, save, tick, speed }
    }

    pub fn new(gestures: Gestures, speed: u16) -> Self {
        let base = std::env::var_os("GENESIS_ROUNDABOUT_TEST_MMAP_ROOT").map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let save = base.join(format!("genesis-city-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&save).unwrap();
        let mut city = Self::open(save, 0, speed);
        let sys = city.sys.as_mut().unwrap();
        ::spawn_for_server(&mut sys.world());
        sys.process_all_messages();
        city.implement(gestures);
        city
    }

    /// Placeholder while the real city is being reopened.
    pub fn closed() -> Self { City { sys: None, seen: Default::default(), save: Default::default(), tick: 0, speed: 1 } }

    pub fn implement(&mut self, gestures: Gestures) {
        let sys = self.sys.as_mut().unwrap();
        let world = &mut sys.world();
        CBPlanManagerID::global_first(world).implement_artificial_project(
            Project::from_plan(Plan::from_gestures(gestures)), Default::default(), world);
        sys.process_all_messages();
    }

    pub fn reopen(mut self) -> Self {
        assert_eq!(self.sys.as_mut().unwrap().validate_compact_state(), Ok(()));
        drop(self.sys.take());
        Self::open(self.save.clone(), self.tick, self.speed)
    }

    /// An extra trip on top of those of the households.
    pub fn send(&mut self, from: RoughLocationID, to: RoughLocationID, walk: Option<&(::transport::trip_owner::TripOwner, ::transport::active_routing::ActiveRoute)>) -> TripID {
        let (now, sys) = (Instant::new(self.tick), self.sys.as_mut().unwrap());
        let world = &mut sys.world();
        let trip = match walk {
            Some((owner, route)) => { TripID::spawn_with_owner(from, to, None, now, *owner, false, ::compact::COption(Some(route.clone())), ::compact::COption(None), world) }
            None => { TripID::spawn(from, to, None, None, now, world) }
        };
        sys.process_all_messages();
        trip
    }

    /// One frame, exactly as in the server.
    pub fn frame(&mut self) {
        let sys = self.sys.as_mut().unwrap();
        let world = &mut sys.world();
        let time = TimeID::global_first(world);
        time.set_speed(self.speed, world);
        time.progress(world);
        sys.process_all_messages();
        assert!(!sys.panic_happened, "tick {}", self.tick);
        self.tick += self.speed as usize;
    }

    pub fn look(&mut self) -> Seen {
        *self.seen.borrow_mut() = Seen::default();
        let sys = self.sys.as_mut().unwrap();
        let world = &mut sys.world();
        macro_rules! ask { ($($kind:ident)*) => { $({
            let all = <$kind as Actor>::ID::global_broadcast(world).as_raw();
            world.send(all, Look);
        })* } }
        ask!(Family GroceryShop Bakery Mill CowFarm GrainFarm VegetableFarm NeighboringTownTrade Building ParkingDirectory Lane SwitchLane ActiveMobility Market);
        let transit = ::transport::transit::TransitID::global_first(world).as_raw();
        world.send(transit, Look);
        sys.process_all_messages();
        assert!(!sys.panic_happened);
        self.seen.borrow().clone()
    }

    pub fn until(&mut self, what: &str, limit: usize, mut done: impl FnMut(&Seen, usize) -> bool) -> Seen {
        let end = self.tick + limit;
        loop {
            let seen = self.look();
            if done(&seen, self.tick) { println!("{} at tick {} ({:?})", what, self.tick, TimeOfDay::from(Instant::new(self.tick))); return seen; }
            if self.tick >= end {
                for h in seen.households.values() {
                    println!("{} {:?} {:?} {:?}", h.kind, h.core.resources, h.core.member_tasks, match h.core.decision_state { DecisionState::None => "none", DecisionState::Choosing(..) => "choosing", _ => "waiting" });
                }
                for b in &seen.buildings { println!("{:?} connected {}", b.style, b.connected); }
                panic!("{}: not within {} ticks", what, limit);
            }
            self.frame();
        }
    }
}

pub fn on_thread(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(32 * 1024 * 1024).spawn(f).unwrap().join().unwrap();
}

fn shop_trip(seen: &Seen) -> Option<(HouseholdID, TaskState)> {
    seen.households.values().filter(|h| h.kind == "Family").flat_map(|h| h.core.member_tasks.iter())
        .filter_map(|t| match t.goal { Some((Resource::Groceries, offer)) => Some((offer.household, t.state)), _ => None }).next()
}

/// The clock, hunger and the market lead to the first purchase, at the
/// reachable shops only.
fn first_purchase(speed: u16) {
    on_thread(move || {
        let mut gestures = roundabout_town();
        gestures.extend(vec![
            building(0., 60., BuildingStyle::FamilyHouse),
            building(90., 60., BuildingStyle::GroceryShop),
            building(180., 200., BuildingStyle::GroceryShop),
            building(270., 60., BuildingStyle::Bakery),
            building(270., 120., BuildingStyle::Mill),
            // A third shop beside a road that leads nowhere.
            road(P2::new(110., -150.), P2::new(200., -150.)),
            building_at(vec![P2::new(145., -156.), P2::new(165., -156.), P2::new(165., -176.), P2::new(145., -176.)], BuildingStyle::GroceryShop),
        ]);
        let mut city = City::new(gestures, speed);
        // Businesses get their supplies in the same way, before or after.
        let mut flour = false;
        let mut note_flour = |s: &Seen| {
            flour = flour || s.households.values().filter(|h| h.kind == "Bakery").flat_map(|h| h.core.member_tasks.iter())
                .any(|t| matches!(t.goal, Some((Resource::Flour, _))) && matches!(t.state, TaskState::StartedAt(..)));
            flour
        };
        let seen = city.until("trip to a shop", 40_000, |s, _| { note_flour(s); shop_trip(s).map_or(false, |t| matches!(t.1, TaskState::InTrip(_))) });
        let chosen = shop_trip(&seen).unwrap().0;
        let shops = seen.households.values().filter(|h| h.kind == "GroceryShop").count();
        let connected = |site: RoughLocationID| seen.buildings.iter().find(|b| b.id == site).unwrap().connected;
        println!("{} shops to choose from, chosen {:?}", shops, chosen);
        assert!(shops >= 2, "there is a choice");
        assert!(connected(seen.households[&key(chosen)].site), "only a reachable shop");
        assert!(seen.households.values().any(|h| h.kind == "GroceryShop" && !connected(h.site)), "one shop is unreachable");
        let family = seen.households.values().find(|h| h.kind == "Family").unwrap();
        assert!(family.core.resources.get(Resource::Groceries).cloned().unwrap_or(0.) > 15.);
        let seen = city.until("shopping", 10_000, |s, _| { note_flour(s); shop_trip(s).map_or(false, |t| matches!(t.1, TaskState::StartedAt(..))) });
        assert_eq!(shop_trip(&seen).unwrap().0, chosen);
        city.until("flour trip", 60_000, |s, _| note_flour(s));
    });
}

#[test] fn first_purchase_starts_by_itself() { first_purchase(1); }
#[test] fn first_purchase_starts_by_itself_at_speed_4() { first_purchase(4); }
#[test] fn first_purchase_starts_by_itself_at_speed_32() { first_purchase(32); }

/// Two full days: shops only get customers during opening hours, and sales
/// continue the next morning.
#[test]
fn shops_sell_only_during_opening_hours() {
    on_thread(|| {
        let mut gestures = roundabout_town();
        gestures.extend(vec![
            building(0., 60., BuildingStyle::FamilyHouse), building(0., 120., BuildingStyle::FamilyHouse),
            building(180., 60., BuildingStyle::FamilyHouse), building(180., 120., BuildingStyle::FamilyHouse),
            building(90., 60., BuildingStyle::GroceryShop),
        ]);
        let mut city = City::new(gestures, 32);
        let mut trips: HashMap<TripID, usize> = HashMap::new();
        const DAY: usize = 24 * 3600 * 3;
        while city.tick < 3 * DAY / 2 {
            for _ in 0..4 { city.frame(); }
            let now = city.tick;
            for h in city.look().households.values() {
                for t in h.core.member_tasks.iter() {
                    if let (Some((Resource::Groceries, _)), TaskState::InTrip(id)) = (t.goal, t.state) { trips.entry(id).or_insert(now); }
                }
            }
        }
        let mut starts = trips.values().cloned().collect::<Vec<_>>();
        starts.sort();
        println!("shop trips {:?}", starts.iter().map(|t| (t / DAY, TimeOfDay::from(Instant::new(*t)))).collect::<Vec<_>>());
        for t in &starts {
            let hour = TimeOfDay::from(Instant::new(*t)).hours_minutes().0;
            assert!(hour >= 6 && hour < 22, "closed at {}", hour);
        }
        assert!(starts.iter().any(|t| *t > DAY * 3 / 4), "shopping goes on the next day");
    });
}

/// Every car exists once, and a bay is only free again when its car drives.
fn check_parking(before: &Option<ParkingBook>, book: &ParkingBook) {
    let bays = || book.facilities.iter().flat_map(|f| f.slots.iter());
    let mut vehicles = book.vehicles.iter().map(|v| v.vehicle.0).collect::<Vec<_>>();
    let all = vehicles.len();
    vehicles.sort_by_key(|o| format!("{:?}", o));
    vehicles.dedup();
    assert_eq!(all, vehicles.len(), "one car per member");
    for v in book.vehicles.iter() {
        let occupied = bays().filter(|b| matches!(b.state, BayState::Occupied { vehicle, .. } if vehicle == v.vehicle)).map(|b| b.id).collect::<Vec<_>>();
        match v.location {
            VehicleLocation::Parked(bay) => assert_eq!(occupied, vec![bay]),
            _ => assert!(occupied.is_empty(), "{:?} is not parked but fills {:?}", v, occupied),
        }
    }
    if let Some(before) = before {
        for bay in before.facilities.iter().flat_map(|f| f.slots.iter()) {
            if let BayState::Occupied { vehicle, .. } = bay.state {
                let still = bays().any(|b| b.id == bay.id && matches!(b.state, BayState::Occupied { vehicle: v, .. } if v == vehicle));
                let now = book.vehicles.iter().find(|v| v.vehicle == vehicle).map(|v| v.location);
                assert!(still || !matches!(now, Some(VehicleLocation::Parked(b)) if b == bay.id));
            }
        }
    }
}

/// Parks, closes the city, and drives on with the same car. With more cars than
/// bays the others stop at the door as before.
fn parking_day(families: usize, depth: N, speed: u16, days: N, full: bool) {
    on_thread(move || {
        let mut gestures = roundabout_town();
        for i in 0..families {
            let arm = [0., 180.][i % 2];
            gestures.push(building(arm, 50. + 25. * (i / 2) as N, BuildingStyle::FamilyHouse));
        }
        gestures.extend(vec![
            building(90., 40., BuildingStyle::GroceryShop), parking(90., 65., depth),
            building(270., 40., BuildingStyle::Bakery), parking(270., 65., depth), building(270., 90., BuildingStyle::Mill),
        ]);
        let mut city = City::new(gestures, speed);
        let parked = |s: &Seen| s.book.as_ref().unwrap().vehicles.iter()
            .filter_map(|v| match v.location { VehicleLocation::Parked(bay) => Some((v.vehicle, bay)), _ => None }).collect::<Vec<_>>();
        // A family car: people go home to sleep, a trader may stay at a supplier.
        let family_car = |s: &Seen| parked(s).into_iter().find(|(v, _)| s.households[&key(v.0.household)].kind == "Family");
        let seen = city.until("first parked car", 60_000, |s, _| {
            check_parking(&None, s.book.as_ref().unwrap());
            family_car(s).is_some()
        });
        let first = family_car(&seen).unwrap();
        let bays = seen.book.as_ref().unwrap().counts();
        let mut city = city.reopen();
        let again = city.look();
        assert_eq!(parked(&again), parked(&seen), "parked cars survive closing the city");
        assert_eq!(again.book.as_ref().unwrap().counts(), bays);

        let end = city.tick + (days * 259_200.) as usize;
        let (mut before, mut most, mut returned, mut reparked, mut finished) = (again.book, 0, false, HashMap::new(), 0);
        let _ = take_vertical_test_results();
        let mut failed = Vec::new();
        while city.tick < end {
            city.frame();
            for (id, fate) in take_vertical_test_results() {
                finished += 1;
                if !matches!(fate, TripFate::Success(_)) { failed.push((id, format!("{:?}", fate))); }
            }
            let seen = city.look();
            let book = seen.book.unwrap();
            check_parking(&before, &book);
            most = most.max(book.counts().2);
            for v in book.vehicles.iter() {
                if v.vehicle == first.0 && matches!(v.location, VehicleLocation::Moving(_)) { returned = true; }
                if let VehicleLocation::Parked(bay) = v.location {
                    let visits = reparked.entry(format!("{:?}", v.vehicle)).or_insert(Vec::new());
                    if visits.last() != Some(&bay) { visits.push(bay); }
                }
            }
            before = Some(book);
        }
        let kinds = before.unwrap().vehicles.len();
        println!("PARKING {} families: {} trips, failed {:?}, {} cars, most parked {} of {}, visits {:?}", families, finished, failed, kinds, most, bays.0 + bays.1 + bays.2,
            reparked.values().map(|v| v.len()).collect::<Vec<_>>());
        assert!(returned, "the same car drives on");
        assert!(failed.is_empty());
        if full { assert!(most < kinds, "more cars than bays"); }
    });
}

#[test] fn parked_cars_survive_reopening_and_drive_on() { parking_day(1, 30., 4, 0.5, false); }
#[test] fn busy_parking_keeps_every_car_and_bay_consistent() { parking_day(14, 30., 32, 1.2, false); }
#[test] fn full_car_parks_send_the_others_to_the_door() { parking_day(14, 10., 32, 1.2, true); }

/// Roundabouts, roads and car parks are removed and rebuilt under traffic.
#[test]
fn demolition_under_traffic_settles_and_traffic_resumes() {
    on_thread(|| {
        let mut gestures = roundabout_town();
        for i in 0..14 { gestures.push(building([0., 180.][i % 2], 50. + 25. * (i / 2) as N, BuildingStyle::FamilyHouse)); }
        let shop_parking = parking(90., 65., 30.);
        gestures.extend(vec![
            building(90., 40., BuildingStyle::GroceryShop), shop_parking.clone(),
            building(270., 40., BuildingStyle::Bakery), building(270., 90., BuildingStyle::Mill),
        ]);
        let (ring, arm) = (gestures[0].clone(), gestures[4].clone());
        let gone = |g: &(GestureID, Gesture<CBGestureIntent>)| (g.0, Gesture::new(CBGestureIntent::Bulldozed));
        let mut city = City::new(gestures, 4);
        let on_ring = |s: &Seen| s.ring.0 > 0 && s.ring.1 >= 2;
        let seen = city.until("cars on the ring", 40_000, |s, _| on_ring(s) && s.book.as_ref().unwrap().counts().2 > 0);
        let full_ring = seen.ring.0;
        assert_eq!(full_ring, 16);

        // A car park in use protects itself, and with it the whole plan.
        city.implement(vec![gone(&shop_parking), gone(&ring)]);
        for _ in 0..50 { city.frame(); }
        let seen = city.look();
        assert_eq!(seen.ring.0, full_ring, "nothing of a refused plan is carried out");
        assert!(seen.book.unwrap().counts().2 > 0);

        // Remove the ring with cars on it, and close the city halfway.
        city.until("cars on the ring", 40_000, |s, _| on_ring(s));
        city.implement(vec![gone(&ring)]);
        city.frame();
        let mut city = city.reopen();
        city.until("ordinary junction", 2_000, |s, _| { check_parking(&None, s.book.as_ref().unwrap()); s.ring.0 == 0 && s.unbuilding == 0 });

        // Rebuild and remove in quick succession: the last order counts.
        city.implement(vec![ring.clone()]);
        city.implement(vec![gone(&ring)]);
        city.implement(vec![ring.clone()]);
        let mut city = city.reopen();
        city.until("ring is back", 4_000, |s, _| s.ring.0 == full_ring && s.unbuilding == 0);
        // One arm less, while the others stay in use.
        city.until("cars on the new ring", 90_000, |s, _| { check_parking(&None, s.book.as_ref().unwrap()); on_ring(s) });
        city.implement(vec![gone(&arm)]);
        city.until("three arms", 4_000, |s, _| s.ring.0 == 12 && s.unbuilding == 0);
        city.implement(vec![arm.clone()]);
        city.until("four arms", 4_000, |s, _| s.ring.0 == full_ring && s.unbuilding == 0);

        let _ = take_vertical_test_results();
        let end = city.tick + 130_000;
        let (mut good, mut bad) = (0, 0);
        while city.tick < end {
            city.frame();
            // The first hours the routes are still spreading again.
            for (_, fate) in take_vertical_test_results() { if city.tick > end - 90_000 { match fate { TripFate::Success(_) => good += 1, _ => bad += 1 } } }
        }
        let seen = city.look();
        let book = seen.book.clone().unwrap();
        check_parking(&None, &book);
        println!("LEFTOVERS after demolition {:?}", seen.leftovers());
        assert_eq!(seen.leftovers(), (0, 0));
        println!("AFTER DEMOLITION good {} bad {} cars on roads {} parking {:?}", good, bad, seen.cars, book.counts());
        assert!(good > 50 && bad == 0);
        let travelling = |s: &Seen| s.households.values().flat_map(|h| h.core.member_tasks.iter())
            .filter_map(|t| match t.state { TaskState::InTrip(id) => Some(id), _ => None }).collect::<Vec<_>>();
        let first = travelling(&seen);
        for _ in 0..3000 { city.frame(); }
        let later = travelling(&city.look());
        assert!(first.iter().all(|t| !later.contains(t)), "nobody stays on the way for hours");
    });
}

/// A town that grows by itself gets a shop before mills and bakeries have
/// filled the land, and people go there.
#[test]
fn a_growing_town_gets_a_shop_first() {
    on_thread(|| {
        let mut gestures = roundabout_town();
        for i in 0..5 { gestures.push(zone(0., 90. + 25. * i as N, 22., LandUse::Residential)); }
        gestures.extend(vec![zone(180., 60., 24., LandUse::Commercial), zone(180., 100., 24., LandUse::Industrial), zone(180., 130., 24., LandUse::Industrial)]);
        let mut city = City::new(gestures, 4);
        let _ = take_vertical_test_results();
        let seen = city.until("somebody in the shop", 40_000, |s, _| shop_trip(s).map_or(false, |t| matches!(t.1, TaskState::StartedAt(..))));
        let count = |kind: &str| seen.households.values().filter(|h| h.kind == kind).count();
        println!("GROWN families {} shops {} bakeries {} mills {}", count("Family"), count("GroceryShop"), count("Bakery"), count("Mill"));
        assert!(count("Family") > 0 && count("GroceryShop") > 0);
        assert!(take_vertical_test_results().iter().all(|(_, fate)| matches!(fate, TripFate::Success(_))));
    });
}

/// A removed shop takes its staff, its customers and its offers with it.
#[test]
fn a_removed_shop_leaves_nothing_behind() {
    on_thread(|| {
        let mut gestures = roundabout_town();
        for i in 0..14 { gestures.push(building([0., 180.][i % 2], 50. + 25. * (i / 2) as N, BuildingStyle::FamilyHouse)); }
        let shop = building(90., 40., BuildingStyle::GroceryShop);
        gestures.extend(vec![shop.clone(), building(270., 40., BuildingStyle::GroceryShop)]);
        let mut city = City::new(gestures, 16);
        city.until("all jobs taken", 60_000, |s, _| {
            let shops = s.households.values().filter(|h| h.kind == "GroceryShop").collect::<Vec<_>>();
            shops.len() == 2 && shops.iter().all(|h| h.core.provided_offers.iter().any(|o| !o.is_internal && o.max_users < 50 && o.users.len() >= o.max_users as usize))
        });
        city.implement(vec![(shop.0, Gesture::new(CBGestureIntent::Bulldozed))]);
        city.until("shop gone", 2_000, |s, _| s.buildings.iter().filter(|b| b.style == BuildingStyle::GroceryShop).count() == 1);
        assert!(!city.look().offers.is_empty());
        let end = city.tick + 6_000;
        while city.tick < end { city.frame(); }
        let seen = city.look();
        println!("LEFTOVERS after shop {:?}", seen.leftovers());
        assert_eq!(seen.households.values().filter(|h| h.kind == "GroceryShop").count(), 1);
        assert_eq!(seen.leftovers(), (0, 0));
    });
}

/// Changing a crossing may not keep people at home for hours.
#[test]
fn traffic_starts_soon_after_a_crossing_changes() {
    on_thread(|| {
        let crossing = vec![road(P2::new(-250., 0.), P2::new(250., 0.)), road(P2::new(0., -250.), P2::new(0., 250.))];
        let ring = roundabout_town()[0].clone();
        let gone = || (ring.0, Gesture::new(CBGestureIntent::Bulldozed));
        let change = [vec![], vec![vec![ring.clone()]], vec![vec![ring.clone()], vec![gone()], vec![ring.clone()]]];
        for (i, steps) in change.iter().enumerate() {
            let mut gestures = crossing.clone();
            for i in 0..10 { gestures.push(building(180., 70. + 25. * (i / 2) as N + (i % 2) as N * 3., BuildingStyle::FamilyHouse)); }
            gestures.truncate(2 + 10);
            gestures.extend(vec![building(0., 60., BuildingStyle::GroceryShop), building(0., 90., BuildingStyle::GroceryShop)]);
            let mut city = City::new(gestures, 1);
            for _ in 0..300 { city.frame(); }
            for step in steps { city.implement(step.clone()); for _ in 0..200 { city.frame(); } }
            let changed = city.tick;
            city.speed = 16;
            let away = |s: &Seen| s.households.values().flat_map(|h| h.core.member_tasks.iter())
                .filter(|t| matches!(t.goal, Some((Resource::Groceries, _))) && matches!(t.state, TaskState::InTrip(_) | TaskState::StartedAt(..))).count();
            let mut first = None;
            while city.tick < changed + 12_000 && first.is_none() {
                city.frame();
                if away(&city.look()) > 0 { first = Some(city.tick - changed); }
            }
            let now = city.look();
            let dead = now.landmarks.iter().filter(|l| !now.lanes.contains(l)).count();
            println!("CHANGES {}: first shopping after {:?} ticks, {} dead landmarks", i, first, dead);
            assert_eq!(dead, 0);
            assert!(first.is_some(), "nobody goes shopping after change {}", i);
        }
    });
}

/// Placed buildings appear at once, only where the player puts them. An old
/// Civic or Parks zone stays empty, and everything survives a restart.
#[test]
fn placed_buildings_stand_where_the_player_puts_them() {
    use descartes::{Closedness, EditArcLinePath, ResolutionStrategy};
    use land_use::buildings::plotted::{check, place, PlottedID};
    use land_use::zone_planning::{LandUse, ZoneConfig, ZoneIntent};
    on_thread(|| {
        let zone = |land_use, degrees| gesture(CBGestureIntent::Zone(ZoneIntent {
            boundary: EditArcLinePath::new(site(degrees, 150., 25., 35., 0.).into_iter().map(|p| Corner::new(p, None, None)).collect::<Vec<_>>(),
                ResolutionStrategy::AssumeLines, Closedness::AlwaysClosed),
            config: ZoneConfig { land_use, max_height: None, set_back: None },
        }));
        let roads = vec![road(P2::new(-250., 0.), P2::new(250., 0.)), road(P2::new(0., -250.), P2::new(0., 250.))];
        let mut start = roads.clone();
        start.extend(vec![zone(LandUse::Administrative, 0.), zone(LandUse::Recreational, 90.), zone(LandUse::Residential, 180.)]);
        let plotted = |s: &Seen| s.buildings.iter().filter(|b| matches!(b.style, BuildingStyle::Plotted(_))).count();
        // Construction takes a few steps of the clock, nothing more.
        let count = |city: &mut City, n: usize| { for _ in 0..30 { city.frame(); } assert_eq!(plotted(&city.look()), n); };
        let mut city = City::new(start, 8);
        let homes = |s: &Seen| s.buildings.iter().filter(|b| b.style == BuildingStyle::FamilyHouse).count();
        let seen = city.until("a home in the residential zone", 60_000, |s, _| homes(s) > 0);
        assert!(seen.buildings.iter().all(|b| b.style == BuildingStyle::FamilyHouse || b.style == BuildingStyle::NeighboringTownConnection));

        let entries = roads.iter().map(|(id, g)| (*id, g.intent.clone())).collect::<Vec<_>>();
        let mut put = |number, x, y| {
            let intent = place(PlottedID(number), P2::new(x, y), 0, &entries).unwrap();
            let all = gesture(CBGestureIntent::Building(intent.clone()));
            assert_eq!(check(all.0, &intent, &entries), Ok(()));
            city.implement(vec![all.clone()]);
            all
        };
        let hall = put(1, 60., -30.);
        // On top of the old Civic zone, and a park.
        put(5, 165., -20.);
        put(101, -30., 120.);
        count(&mut city, 3);
        // The simulation itself refuses a second one in the same place.
        city.implement(vec![gesture(hall.1.intent.clone())]);
        count(&mut city, 3);
        city.until("all connected to the road", 20_000, |s, _| s.buildings.iter().filter(|b| b.connected && matches!(b.style, BuildingStyle::Plotted(_))).count() == 3);

        let mut city = city.reopen();
        count(&mut city, 3);
        city.implement(vec![(hall.0, Gesture::new(CBGestureIntent::Bulldozed))]);
        count(&mut city, 2);
        city.implement(vec![hall.clone()]);
        count(&mut city, 3);
        for _ in 0..500 { city.frame(); }
        count(&mut city, 3);
    });
}
