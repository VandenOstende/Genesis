//! Bus lines: stops along the kerb, real buses on the ordinary lanes and
//! household members who walk to a stop, wait, ride and walk on.
use compact::{CVec, COption};
use kay::{ActorSystem, World, Actor, Fate, TypedID};
use cb_time::actors::{Temporal, TemporalID};
use cb_time::units::{Instant, TICKS_PER_SIM_SECOND};
use cb_planning::{GestureID, PlanHistory, PlanResult, Prototype, PrototypeID, VersionedGesture};
use cb_planning::construction::{Constructable, ConstructableID};
use descartes::{Area, AreaError, LinePath, P2, V2, WithUniqueOrthogonal};
use ordered_float::OrderedFloat;
use planning::{CBConstructionID, CBGestureIntent, CBPrototypeKind};
use parking_occupancy::LaneRecord;
use super::active_mobility::ActiveRenderInfo;
use super::active_path::ActiveTravel;
use super::active_routing::{ActiveAccess, ActiveRoute};
use super::lane::LaneID;
use super::microtraffic::{BusTag, LaneCar, Obstacle};
use super::pathfinding::{Location, PreciseLocation, RoughLocationID};
use super::pathfinding::trip::{TripFate, TripID, TripListener, TripListenerID, TripResult};
use super::trip_owner::TripOwner;

pub mod stops;

pub const MAX_STOPS: usize = 24;
pub const MAX_BUSES: u8 = 12;
pub const CAPACITY: usize = 40;

/// The planned stops in driving order, as points at the kerb. After the last
/// stop the buses drive back to the first.
#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub struct BusLineIntent { pub stops: CVec<P2>, pub buses: u8 }

#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub struct BusLinePrototype { pub line: GestureID, pub stops: CVec<P2>, pub buses: u8 }

pub fn calculate_prototypes(history: &PlanHistory<CBGestureIntent>, _: &PlanResult<CBPrototypeKind>) -> Result<Vec<Prototype<CBPrototypeKind>>, AreaError> {
    Ok(history.gestures.pairs().filter_map(|(id, VersionedGesture(gesture, step))| match gesture.intent {
        CBGestureIntent::BusLine(ref line) => {
            let stops = line.stops.iter().filter(|p| p.x.is_finite() && p.y.is_finite()).take(MAX_STOPS).cloned().collect::<CVec<_>>();
            if stops.len() < 2 { return None; }
            Some(Prototype {
                id: PrototypeID::from_influences(("bus-line", *id, *step)),
                representative_position: stops[0],
                kind: CBPrototypeKind::BusLine(BusLinePrototype { line: *id, stops, buses: line.buses.max(1).min(MAX_BUSES) }),
            })
        }
        _ => None,
    }).collect())
}

/// Ties a line to the plan, so that it is built and removed like a road.
#[derive(Compact, Clone)]
pub struct BusLine { id: BusLineID, line: GestureID }

impl BusLine {
    pub fn spawn(id: BusLineID, prototype: &BusLinePrototype, report_to: CBConstructionID, world: &mut World) -> BusLine {
        TransitID::global_first(world).set_line(prototype.clone(), world);
        report_to.action_done(id.into(), world);
        BusLine { id, line: prototype.line }
    }
}

impl Constructable<CBPrototypeKind> for BusLine {
    fn morph(&mut self, new_prototype: &Prototype<CBPrototypeKind>, report_to: CBConstructionID, world: &mut World) {
        if let CBPrototypeKind::BusLine(ref prototype) = new_prototype.kind {
            TransitID::global_first(world).set_line(prototype.clone(), world);
        }
        report_to.action_done(self.id.into(), world);
    }

    fn destruct(&mut self, report_to: CBConstructionID, world: &mut World) -> Fate {
        TransitID::global_first(world).remove_line(self.line, world);
        report_to.action_done(self.id.into(), world);
        Fate::Die
    }
}

/// Estimates use the same scale as car trips on the market: metres per second
/// before traffic is slowed down to be visible.
const DRIVING_SPEED: f32 = 10.0;
const WALKING_SPEED: f32 = 1.4;
const TRAFFIC_SECOND: f32 = 6.0 * TICKS_PER_SIM_SECOND as f32;
const DWELL: f32 = 10.0;
/// Walking to the car, looking for a parking space and walking on.
pub const CAR_DOOR_TO_DOOR: f32 = 180.0;

const WORK_EVERY: usize = 10;
const PROBE_EVERY: usize = 300;
const REFRESH_EVERY: usize = 3000;
const RETRY: usize = 200;
/// A stopped bus that cannot continue leaves the road again after this.
const MAX_HOLD: usize = 900;
const MIN_PATIENCE: usize = 9000;

/// A chosen journey by bus.
#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub struct BusRide { pub line: GestureID, pub from: u16, pub to: u16, pub walk_in: ActiveRoute, pub walk_out: ActiveRoute }

#[derive(Compact, Clone, Debug)]
pub struct BusQuote { pub ride: BusRide, pub seconds: f32 }

pub trait BusQuoteRequester {
    fn on_bus_quote(&mut self, quote: &COption<BusQuote>, world: &mut World);
}

#[derive(Copy, Clone, Debug)]
pub struct Stop {
    pub place: P2,
    /// The driving direction, if there is a road. Without one, half the last
    /// direction is remembered; see `on_road`.
    pub direction: Option<V2>,
    /// Known once the lane is part of the road network for routes.
    pub at: Option<(LaneID, PreciseLocation)>,
    /// Driving distance to the next stop.
    pub leg: Option<f32>,
}

impl Stop {
    fn on_road(&self) -> bool { self.direction.map_or(false, |d| d.norm() > 0.75) }
}

#[derive(Copy, Clone, Debug)]
pub struct Bus { pub trip: TripID, pub stop: u16, pub waiting_since: Option<usize> }

#[derive(Compact, Clone)]
pub struct Line {
    pub id: GestureID,
    pub buses_wanted: u8,
    pub stops: CVec<Stop>,
    pub buses: CVec<Bus>,
    pub carried: u32,
    revision: u32,
    next_bus: usize,
}

impl Line {
    pub fn is_operating(&self) -> bool { self.stops.len() >= 2 && self.stops.iter().all(|s| s.at.is_some() && s.leg.is_some()) }
    fn loop_seconds(&self, speed: f32) -> f32 { self.stops.iter().filter_map(|s| s.leg).sum::<f32>() / speed + self.stops.len() as f32 * DWELL }
    fn ride_seconds(&self, from: usize, to: usize) -> f32 {
        let n = self.stops.len();
        let legs = (to + n - from) % n;
        (0..legs).filter_map(|i| self.stops[(from + i) % n].leg).sum::<f32>() / DRIVING_SPEED + legs.saturating_sub(1) as f32 * DWELL
    }
    fn color(&self) -> u8 { self.id.0.as_bytes()[0] % 8 }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum RiderPhase { ToStop(f32), Waiting(usize), Riding(TripID), FromStop(f32) }

#[derive(Compact, Clone)]
pub struct Rider { pub trip: TripID, pub owner: TripOwner, pub ride: BusRide, pub phase: RiderPhase }

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct StopRenderInfo { pub position: [f32; 2], pub direction: [f32; 2], pub waiting: u32, pub on_road: bool, pub reaches_next: bool }

#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub struct LineRenderInfo {
    pub line: GestureID, pub color: u8, pub stops: CVec<StopRenderInfo>, pub buses: u32, pub buses_wanted: u32,
    pub operating: bool, pub riding: u32, pub carried: u32,
}

#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub struct TransitRenderInfo { pub lines: CVec<LineRenderInfo>, pub people: CVec<ActiveRenderInfo> }

pub trait TransitUI {
    fn on_transit(&mut self, info: &TransitRenderInfo, world: &mut World);
}

#[derive(Compact, Clone)]
pub struct Transit {
    id: TransitID,
    lanes: CVec<LaneRecord>,
    lanes_changed: bool,
    pub lines: CVec<Line>,
    pub riders: CVec<Rider>,
    now: usize,
}

fn walk(points: Vec<P2>, from: &ActiveAccess, to: &ActiveAccess) -> ActiveRoute {
    let distance = points.windows(2).map(|p| (p[1] - p[0]).norm()).sum();
    ActiveRoute { points: points.into(), distance, mode: ActiveTravel::Walk, from_site: Some(from.building), to_site: Some(to.building) }
}

impl Transit {
    pub fn spawn(id: TransitID, _: &mut World) -> Transit {
        Transit { id, lanes: CVec::new(), lanes_changed: false, lines: CVec::new(), riders: CVec::new(), now: 0 }
    }

    // Lanes along which a stop can stand.

    pub fn register_lane(&mut self, lane: LaneID, path: &LinePath, location: Option<Location>, _: &mut World) {
        self.lanes.retain(|l| l.lane != lane);
        self.lanes.push(LaneRecord { lane, path: path.clone(), location });
        self.lanes_changed = true;
    }

    pub fn update_lane_location(&mut self, lane: LaneID, location: Option<Location>, _: &mut World) {
        if let Some(record) = self.lanes.iter_mut().find(|l| l.lane == lane) {
            if record.location != location {
                record.location = location;
                self.lanes_changed = true;
            }
        }
    }

    pub fn remove_lane(&mut self, lane: LaneID, _: &mut World) {
        self.lanes.retain(|l| l.lane != lane);
        self.lanes_changed = true;
    }

    fn lane_path(&self, lane: LaneID) -> Option<&LinePath> {
        self.lanes.iter().find(|l| l.lane == lane).map(|l| &l.path)
    }

    /// Where the stop stands now; a changed road can move it.
    fn kerb(&self, stop: &Stop) -> P2 {
        stop.at.and_then(|(lane, at)| self.lane_path(lane).map(|path| path.along(at.offset) + path.direction_along(at.offset).orthogonal_right() * stops::KERB))
            .unwrap_or(stop.place)
    }

    fn bind_stops(&mut self) {
        let lanes = &self.lanes;
        for line in self.lines.iter_mut() {
            let n = line.stops.len();
            for i in 0..n {
                let (place, last) = (line.stops[i].place, line.stops[i].direction);
                let paths = lanes.iter().map(|l| ((l.lane, l.location), &l.path));
                let found = stops::bind(paths.clone(), place).or_else(|| stops::bind_moved(paths, place, last?));
                line.stops[i].direction = found.as_ref().map(|(_, place)| place.direction).or_else(|| last.map(|d| d.normalize() * 0.5));
                let at = found.and_then(|((lane, location), place)| location.map(|location| (lane, PreciseLocation { location, offset: place.offset })));
                if at.map(|a| a.0) != line.stops[i].at.map(|a| a.0) {
                    line.stops[i].leg = None;
                    line.stops[(i + n - 1) % n].leg = None;
                    line.revision = line.revision.wrapping_add(1);
                }
                line.stops[i].at = at;
            }
        }
    }

    // Building and removing lines.

    pub fn set_line(&mut self, prototype: &BusLinePrototype, world: &mut World) {
        let old = self.take_line(prototype.line, world);
        self.lines.push(Line {
            id: prototype.line,
            buses_wanted: prototype.buses,
            stops: prototype.stops.iter().map(|&place| Stop { place, direction: None, at: None, leg: None }).collect(),
            buses: CVec::new(),
            carried: old.as_ref().map_or(0, |l| l.carried),
            revision: old.map_or(0, |l| l.revision.wrapping_add(1)),
            next_bus: 0,
        });
        self.lanes_changed = true;
    }

    pub fn remove_line(&mut self, line: GestureID, world: &mut World) { self.take_line(line, world); }

    fn take_line(&mut self, id: GestureID, world: &mut World) -> Option<Line> {
        let index = self.lines.iter().position(|l| l.id == id)?;
        let line = self.lines.remove(index);
        for bus in line.buses.iter() { Self::take_off_road(bus.trip, world); }
        // Someone who already left the bus can walk on.
        self.give_up(|r| r.ride.line == id && !matches!(r.phase, RiderPhase::FromStop(_)), world);
        Some(line)
    }

    fn take_off_road(bus: TripID, world: &mut World) {
        LaneID::global_broadcast(world).cancel_owned_trip(bus, world);
        ::transport::lane::SwitchLaneID::global_broadcast(world).cancel_owned_trip(bus, world);
        bus.finish(TripResult { location_now: None, fate: TripFate::ForceStopped }, world);
    }

    fn give_up(&mut self, who: impl Fn(&Rider) -> bool, world: &mut World) {
        let gone = self.riders.iter().filter(|r| who(r)).map(|r| r.trip).collect::<Vec<_>>();
        self.riders.retain(|r| !gone.contains(&r.trip));
        for trip in gone { trip.finish(TripResult { location_now: None, fate: TripFate::NoRoute }, world); }
    }

    // Passengers.

    /// The fastest journey by bus, if that is faster than the car.
    pub fn quote(&self, from: &ActiveAccess, to: &ActiveAccess, by_car: Option<f32>, requester: BusQuoteRequesterID, world: &mut World) {
        let mut best = None::<BusQuote>;
        if from.building != to.building {
            for line in self.lines.iter().filter(|l| l.is_operating() && !l.buses.is_empty()) {
                let walks = |lot: &Area| line.stops.iter().enumerate().filter_map(|(i, stop)| {
                    let (lane, at) = stop.at?;
                    Some((i, stops::walk_from_lot(self.lane_path(lane)?, at.offset, lot)?))
                }).collect::<Vec<_>>();
                let ins = walks(&from.lot);
                if ins.is_empty() { continue; }
                let outs = walks(&to.lot);
                let wait = line.loop_seconds(DRIVING_SPEED) / line.buses.len() as f32 / 2.0;
                for (a, walk_in) in &ins {
                    for (b, walk_out) in outs.iter().filter(|(b, _)| b != a) {
                        let walk_in = walk(walk_in.clone(), from, to);
                        let walk_out = walk(walk_out.iter().rev().cloned().collect(), from, to);
                        let seconds = (walk_in.distance + walk_out.distance) / WALKING_SPEED + wait + line.ride_seconds(*a, *b);
                        if best.as_ref().map_or(true, |q| seconds < q.seconds) {
                            best = Some(BusQuote { seconds, ride: BusRide { line: line.id, from: *a as u16, to: *b as u16, walk_in, walk_out } });
                        }
                    }
                }
            }
        }
        let faster = best.filter(|q| by_car.map_or(true, |car| q.seconds < car + CAR_DOOR_TO_DOOR));
        requester.on_bus_quote(COption(faster), world);
    }

    pub fn begin_ride(&mut self, trip: TripID, owner: TripOwner, ride: &BusRide, world: &mut World) {
        let fits = self.lines.iter().any(|l| l.id == ride.line && l.stops.len() > ride.from.max(ride.to) as usize);
        if fits && !self.riders.iter().any(|r| r.trip == trip) {
            self.riders.push(Rider { trip, owner, ride: ride.clone(), phase: RiderPhase::ToStop(0.0) });
        } else {
            trip.finish(TripResult { location_now: None, fate: TripFate::NoRoute }, world);
        }
    }

    pub fn cancel_rider(&mut self, trip: TripID, _: &mut World) { self.riders.retain(|r| r.trip != trip); }

    fn board(&mut self, line: GestureID, stop: u16, bus: TripID) {
        let mut seats = CAPACITY.saturating_sub(self.riders.iter().filter(|r| r.phase == RiderPhase::Riding(bus)).count());
        for rider in self.riders.iter_mut().filter(|r| r.ride.line == line && r.ride.from == stop) {
            if let (true, RiderPhase::Waiting(_)) = (seats > 0, rider.phase) {
                rider.phase = RiderPhase::Riding(bus);
                seats -= 1;
            }
        }
    }

    fn move_riders(&mut self, dt: f32, instant: Instant, world: &mut World) {
        let now = instant.ticks();
        for rider in self.riders.iter_mut() {
            rider.phase = match rider.phase {
                RiderPhase::ToStop(d) if d >= rider.ride.walk_in.distance => RiderPhase::Waiting(now),
                RiderPhase::ToStop(d) => RiderPhase::ToStop(d + WALKING_SPEED * dt),
                RiderPhase::FromStop(d) => RiderPhase::FromStop(d + WALKING_SPEED * dt),
                other => other,
            };
        }
        let there = |r: &Rider| match r.phase { RiderPhase::FromStop(d) => d >= r.ride.walk_out.distance, _ => false };
        let done = self.riders.iter().filter(|r| there(r)).map(|r| r.trip).collect::<Vec<_>>();
        if !done.is_empty() {
            self.riders.retain(|r| !there(r));
            for trip in done { trip.finish(TripResult { location_now: None, fate: TripFate::Success(instant) }, world); }
        }
    }

    // Buses.

    /// A lane reports that the bus stands still at its stop.
    pub fn bus_arrived(&mut self, trip: TripID, instant: Instant, world: &mut World) {
        let found = self.lines.iter_mut().filter_map(|l| {
            let line = l.id;
            l.buses.iter_mut().find(|b| b.trip == trip).map(|bus| {
                bus.waiting_since = Some(instant.ticks());
                (line, bus.stop)
            })
        }).next();
        if let Some((line, stop)) = found {
            let mut left = 0;
            for rider in self.riders.iter_mut().filter(|r| r.phase == RiderPhase::Riding(trip) && r.ride.to == stop) {
                rider.phase = RiderPhase::FromStop(0.0);
                left += 1;
            }
            if let Some(line) = self.lines.iter_mut().find(|l| l.id == line) { line.carried += left; }
            self.board(line, stop, trip);
        } else {
            Self::take_off_road(trip, world);
        }
    }

    pub fn on_leg(&mut self, line: GestureID, stop: u16, revision: u32, distance: Option<f32>, _: &mut World) {
        if let Some(line) = self.lines.iter_mut().find(|l| l.id == line && l.revision == revision) {
            line.stops[stop as usize].leg = distance.filter(|d| d.is_finite());
        }
    }

    fn run_buses(&mut self, instant: Instant, world: &mut World) {
        let now = instant.ticks();
        let id = self.id;
        let mut boarding = Vec::new();
        let mut stranded = Vec::new();
        for line in self.lines.iter_mut() {
            let n = line.stops.len();
            let operating = line.is_operating();
            if now % REFRESH_EVERY < WORK_EVERY || (!operating && now % PROBE_EVERY < WORK_EVERY) {
                for i in 0..n {
                    if let (Some((lane, from)), Some((_, to))) = (line.stops[i].at, line.stops[(i + 1) % n].at) {
                        lane.measure_bus_leg(from.offset, to, line.id, i as u16, line.revision, id, world);
                    }
                }
            }
            for bus in line.buses.iter_mut() {
                let since = match bus.waiting_since { Some(since) => since, None => continue };
                if now < since + (DWELL * TRAFFIC_SECOND) as usize { continue; }
                let next = (bus.stop as usize + 1) % n;
                if let (true, Some((lane, _)), Some((_, to))) = (operating, line.stops[bus.stop as usize].at, line.stops[next].at) {
                    boarding.push((line.id, bus.stop, bus.trip));
                    lane.depart_bus(bus.trip, to, world);
                    bus.stop = next as u16;
                    bus.waiting_since = None;
                } else if now > since + MAX_HOLD {
                    stranded.push(bus.trip);
                }
            }
            if operating && line.buses.len() < line.buses_wanted as usize && now >= line.next_bus {
                let (lane, at) = line.stops[0].at.unwrap();
                let rough: RoughLocationID = lane.into();
                let listener: TripListenerID = id.into();
                let trip = TripID::spawn_bus(rough, listener, instant, world);
                lane.start_bus(LaneCar {
                    trip,
                    vehicle: None,
                    bus: Some(BusTag { transit: id, stopped: false, color: line.color() }),
                    as_obstacle: Obstacle { position: OrderedFloat(at.offset), velocity: 0.0, max_velocity: 8.0 },
                    acceleration: 0.0,
                    destination: at,
                    next_hop_interaction: None,
                }, world);
                line.buses.push(Bus { trip, stop: 0, waiting_since: None });
                line.next_bus = now + (line.loop_seconds(8.0) * TRAFFIC_SECOND / f32::from(line.buses_wanted)) as usize;
            }
        }
        for (line, stop, bus) in boarding { self.board(line, stop, bus); }
        for bus in stranded {
            self.lose_bus(bus, world);
            Self::take_off_road(bus, world);
        }
    }

    fn lose_bus(&mut self, trip: TripID, world: &mut World) {
        let retry = self.now + RETRY;
        for line in self.lines.iter_mut() {
            if line.buses.iter().any(|b| b.trip == trip) {
                line.buses.retain(|b| b.trip != trip);
                line.next_bus = retry;
            }
        }
        self.give_up(|r| r.phase == RiderPhase::Riding(trip), world);
    }

    fn lose_patience(&mut self, world: &mut World) {
        let patience = self.lines.iter().map(|l| (l.id, MIN_PATIENCE.max((3.0 * l.loop_seconds(8.0) * TRAFFIC_SECOND) as usize))).collect::<Vec<_>>();
        let now = self.now;
        self.give_up(|r| match r.phase {
            RiderPhase::Waiting(since) => patience.iter().find(|p| p.0 == r.ride.line).map_or(true, |p| now > since + p.1),
            _ => false,
        }, world);
    }

    pub fn request_info(&self, requester: TransitUIID, world: &mut World) {
        let waiting = |line: GestureID, stop: usize| self.riders.iter()
            .filter(move |r| r.ride.line == line && r.ride.from as usize == stop && matches!(r.phase, RiderPhase::Waiting(_)));
        let lines = self.lines.iter().map(|line| LineRenderInfo {
            line: line.id,
            color: line.color(),
            stops: line.stops.iter().enumerate().map(|(i, stop)| {
                let place = self.kerb(stop);
                StopRenderInfo {
                    position: [place.x, place.y],
                    direction: stop.direction.map_or([1.0, 0.0], |d| { let d = d.normalize(); [d.x, d.y] }),
                    waiting: waiting(line.id, i).count() as u32,
                    on_road: stop.on_road(),
                    reaches_next: stop.leg.is_some(),
                }
            }).collect(),
            buses: line.buses.len() as u32,
            buses_wanted: u32::from(line.buses_wanted),
            operating: line.is_operating(),
            riding: self.riders.iter().filter(|r| r.ride.line == line.id && matches!(r.phase, RiderPhase::Riding(_))).count() as u32,
            carried: line.carried,
        }).collect();
        let people = self.riders.iter().filter_map(|rider| {
            let (route, distance, position, direction) = match rider.phase {
                RiderPhase::ToStop(d) => { let (p, dir) = rider.ride.walk_in.pose(d)?; (&rider.ride.walk_in, d, p, dir) }
                RiderPhase::FromStop(d) => { let (p, dir) = rider.ride.walk_out.pose(d)?; (&rider.ride.walk_out, d, p, dir) }
                RiderPhase::Waiting(_) => {
                    // A queue along the kerb, facing the road.
                    let line = self.lines.iter().find(|l| l.id == rider.ride.line)?;
                    let stop = line.stops[rider.ride.from as usize];
                    let (lane, at) = stop.at?;
                    let along = self.lane_path(lane)?.direction_along(at.offset);
                    let place = waiting(line.id, rider.ride.from as usize).position(|r| r.trip == rider.trip)?;
                    let to_road = -along.orthogonal_right();
                    let row = (place / 10) as f32;
                    (&rider.ride.walk_in, rider.ride.walk_in.distance, self.kerb(&stop) - along * (0.8 * (place % 10) as f32) - to_road * (0.7 * row), [to_road.x, to_road.y])
                }
                RiderPhase::Riding(_) => return None,
            };
            Some(ActiveRenderInfo {
                trip: rider.trip, owner: rider.owner, mode: ActiveTravel::Walk, position: [position.x, position.y], direction, distance,
                total_distance: route.distance, from_site: route.from_site?, to_site: route.to_site?,
            })
        }).collect();
        requester.on_transit(TransitRenderInfo { lines, people }, world);
    }
}

impl Temporal for Transit {
    fn tick(&mut self, dt: f32, instant: Instant, world: &mut World) {
        self.now = instant.ticks();
        if self.lines.is_empty() && self.riders.is_empty() { return; }
        self.move_riders(dt, instant, world);
        if self.now % WORK_EVERY == 0 {
            if self.lanes_changed {
                self.lanes_changed = false;
                self.bind_stops();
            }
            self.run_buses(instant, world);
            self.lose_patience(world);
        }
    }
}

impl TripListener for Transit {
    fn trip_created(&mut self, _: TripID, _: &mut World) {}
    /// Buses only end their trip when they cannot drive on.
    fn trip_result(&mut self, trip: TripID, _: TripResult, _: RoughLocationID, _: RoughLocationID, world: &mut World) {
        self.lose_bus(trip, world);
    }
}

pub fn setup(system: &mut ActorSystem) {
    system.register::<Transit>();
    system.register::<BusLine>();
    auto_setup(system);
}

pub fn spawn(world: &mut World) { TransitID::spawn(world); }

mod kay_auto;
pub use self::kay_auto::*;
