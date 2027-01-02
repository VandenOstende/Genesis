use kay::{ActorSystem, World, TypedID, Actor};
use compact::CVec;
use ordered_float::OrderedFloat;
use std::f32::INFINITY;
use std::ops::{Deref, DerefMut};

use super::lane::{Lane, LaneID, SwitchLane, SwitchLaneID};
use super::lane::connectivity::{Interaction};
use super::pathfinding;
use super::crossings::{CrossingHold, CrossingZone, Extent};
use super::active_mobility::ActiveMobilityID;

mod intelligent_acceleration;
use self::intelligent_acceleration::intelligent_acceleration;

use cb_util::log::debug;
const LOG_T: &str = "Microtraffic";

// TODO: move all iteration, updates, etc into one huge retain loop (see identical TODO below)

#[derive(Compact, Clone)]
pub struct Microtraffic {
    pub obstacles: CVec<(Obstacle, LaneLikeID)>,
    pub cars: CVec<LaneCar>,
    timings: CVec<bool>,
    pub green: bool,
    pub yellow_to_green: bool,
    pub yellow_to_red: bool,
    /// Crossings where cars wait for people, and cars that wait beside the road
    /// because they would join on top of one.
    pub holds: CVec<CrossingHold>,
    pub joining: CVec<LaneCar>,
}

impl Microtraffic {
    /// A real changing signal schedule (not an always-permitted dead-end cap).
    pub fn is_signalized(&self) -> bool {
        self.timings.iter().any(|&green| green) && self.timings.iter().any(|&green| !green)
    }

    pub fn new(timings: CVec<bool>) -> Self {
        Microtraffic {
            obstacles: CVec::new(),
            cars: CVec::new(),
            timings,
            green: false,
            yellow_to_green: false,
            yellow_to_red: false,
            holds: CVec::new(),
            joining: CVec::new(),
        }
    }
}

// makes "time pass slower" for traffic, so we can still use realistic
// unit values while traffic happening at a slower pace to be visible
pub const MICROTRAFFIC_UNREALISTIC_SLOWDOWN: f32 = 6.0;

#[derive(Compact, Clone, Default)]
pub struct TransferringMicrotraffic {
    pub left_obstacles: CVec<Obstacle>,
    pub right_obstacles: CVec<Obstacle>,
    pub cars: CVec<TransferringLaneCar>,
    pub holds: CVec<CrossingHold>,
}

#[derive(Copy, Clone)]
pub struct Obstacle {
    pub position: OrderedFloat<f32>,
    pub velocity: f32,
    pub max_velocity: f32,
}

impl Obstacle {
    fn far_ahead() -> Obstacle {
        Obstacle {
            position: OrderedFloat(INFINITY),
            velocity: INFINITY,
            max_velocity: INFINITY,
        }
    }
    fn standing_at(position: f32) -> Obstacle {
        Obstacle { position: OrderedFloat(position), velocity: 0.0, max_velocity: 0.0 }
    }
    fn offset_by(&self, delta: f32) -> Obstacle {
        Obstacle {
            position: OrderedFloat(*self.position + delta),
            ..*self
        }
    }
}

use super::pathfinding::trip::{TripID, TripResult, TripFate};
use super::pathfinding::Link;

/// Only buses have this: they stop at their destination and stay on the road.
#[derive(Copy, Clone)]
pub struct BusTag {
    pub transit: ::transport::transit::TransitID,
    pub stopped: bool,
    pub color: u8,
}

/// Positions are those of a car; a bus sticks out this much further behind.
pub const BUS_EXTRA_LENGTH: f32 = 5.5;

#[derive(Copy, Clone)]
pub struct LaneCar {
    pub trip: TripID,
    pub vehicle: Option<::parking_occupancy::VehicleID>,
    pub bus: Option<BusTag>,
    pub as_obstacle: Obstacle,
    pub acceleration: f32,
    pub destination: pathfinding::PreciseLocation,
    pub next_hop_interaction: Option<u8>,
}

impl LaneCar {
    pub fn extent(&self) -> Extent { Extent { front: self.front(), rear: self.rear(), velocity: self.velocity } }

    fn acceleration_before(&self, holds: &[CrossingHold]) -> f32 {
        let nose = self.front() - *self.position;
        holds.iter().filter(|hold| hold.stops(self.extent()))
            .map(|hold| intelligent_acceleration(self, &Obstacle::standing_at(hold.obstacle_position(nose)), 2.0))
            .fold(INFINITY, f32::min)
    }

    /// Never over the line of a crossing that people rely on.
    fn keep_before(&mut self, front_before: f32, holds: &[CrossingHold]) {
        let excess = holds.iter().map(|hold| hold.excess(front_before, self.front())).fold(0.0, f32::max);
        if excess > 0.0 {
            *self.position -= excess;
            self.velocity = 0.0;
        }
    }

    fn offset_by(&self, delta: f32) -> LaneCar {
        LaneCar {
            as_obstacle: self.as_obstacle.offset_by(delta),
            ..*self
        }
    }
}

impl LaneCar {
    fn extra_length(&self) -> f32 {
        if self.bus.is_some() { BUS_EXTRA_LENGTH } else { 0.0 }
    }

    /// The nose and tail on the lane; the only places that know a car's length.
    pub fn front(&self) -> f32 {
        *self.position + 2.0
    }

    pub fn rear(&self) -> f32 {
        *self.position - 2.0 - self.extra_length()
    }

    /// What a car behind this one has to keep its distance from.
    fn rear_obstacle(&self) -> Obstacle {
        self.as_obstacle.offset_by(-self.extra_length())
    }

    /// For cars on another lane, which can also be next to a bus.
    fn outline(&self) -> impl Iterator<Item = Obstacle> {
        let rear = if self.bus.is_some() { Some(self.rear_obstacle()) } else { None };
        rear.into_iter().chain(Some(self.as_obstacle))
    }

    fn bus_is_at_its_stop(&self) -> bool {
        self.bus.map_or(false, |bus| !bus.stopped) && self.next_hop_interaction.is_none()
            && *self.position >= self.destination.offset - 1.5 && self.velocity < 0.3
    }
}

impl Deref for LaneCar {
    type Target = Obstacle;

    fn deref(&self) -> &Obstacle {
        &self.as_obstacle
    }
}

impl DerefMut for LaneCar {
    fn deref_mut(&mut self) -> &mut Obstacle {
        &mut self.as_obstacle
    }
}

#[derive(Copy, Clone)]
pub struct TransferringLaneCar {
    as_lane_car: LaneCar,
    pub switch_position: f32,
    pub switch_velocity: f32,
    pub switch_acceleration: f32,
    cancelling: bool,
}

impl Deref for TransferringLaneCar {
    type Target = LaneCar;

    fn deref(&self) -> &LaneCar {
        &self.as_lane_car
    }
}

impl DerefMut for TransferringLaneCar {
    fn deref_mut(&mut self) -> &mut LaneCar {
        &mut self.as_lane_car
    }
}

use cb_time::units::Instant;

pub trait LaneLike {
    fn add_car(
        &mut self,
        car: LaneCar,
        from: Option<LaneLikeID>,
        instant: Instant,
        world: &mut World,
    );
    fn add_obstacles(&mut self, obstacles: &CVec<Obstacle>, from: LaneLikeID, world: &mut World);
    /// People want to cross: let cars wait, and report when it is safe.
    fn hold_for_crossing(&mut self, id: u64, zone: CrossingZone, since: Instant, world: &mut World);
    fn release_crossing(&mut self, id: u64, world: &mut World);
}

/// Locks every crossing that is safe now; gives back the newly locked ones.
fn lock_crossings(holds: &mut CVec<CrossingHold>, cars: &[Extent], now: Instant) -> Vec<u64> {
    holds.iter_mut().filter(|hold| !hold.locked && hold.can_lock(now, cars.iter().cloned()))
        .map(|hold| { hold.locked = true; hold.id }).collect()
}

use self::pathfinding::StoredRoutingEntry;

use cb_time::actors::{Temporal, TemporalID};

const TRAFFIC_LOGIC_THROTTLING: usize = 10;
const PATHFINDING_THROTTLING: usize = 10;
const ROUNDABOUT_SPEED: f32 = 6.0;
/// Entering needs this much room behind a slow car on the ring, so that a
/// busy ring always keeps some slack and cannot lock up.
const ROUNDABOUT_ROOM: f32 = 10.0;
const ROUNDABOUT_SLOW: f32 = 2.0;

/// Entry lanes of one road take turns of this many ticks. The turns are fixed,
/// because cars that are still on the road cannot be seen from the other entry.
/// Nobody starts in the last part, so that the previous car can clear the way.
const SIDE_ENTRY_TURN: usize = 480;
const SIDE_ENTRY_CLEARANCE: usize = 60;

/// Whether `lane` goes before `other` in this turn; a new order every turn, so
/// that a constant stream on one lane cannot keep the other waiting.
fn side_entry_turn(lane: u32, other: u32, tick: usize) -> bool {
    let turn = (tick / SIDE_ENTRY_TURN) as u32;
    let rank = |id: u32| {
        let mixed = (id ^ turn.wrapping_mul(0x85EB_CA6B)).wrapping_mul(0x9E37_79B1);
        ((mixed ^ (mixed >> 15)).wrapping_mul(0xC2B2_AE35), id)
    };
    tick % SIDE_ENTRY_TURN < SIDE_ENTRY_TURN - SIDE_ENTRY_CLEARANCE && rank(lane) < rank(other)
}

/// A standing car and the space before it, and a bus with the space before it.
const QUEUE_SPACE: f32 = 8.0;
const JUNCTION_EXIT_ROOM: f32 = 2.0 + QUEUE_SPACE + BUS_EXTRA_LENGTH;
const JUNCTION_EXIT_SLOW: f32 = 2.0;

/// Nobody drives onto a junction that they cannot leave again. Cars that wait
/// on it for a full road behind it block the other directions, and a few such
/// junctions in a circle would keep each other blocked forever.
/// `behind` is the last car on the road behind the junction, measured from the
/// start of this lane.
fn can_clear_junction(length: f32, cars: &[LaneCar], behind: impl Iterator<Item = Obstacle>) -> bool {
    let needed = length + JUNCTION_EXIT_ROOM + cars.iter().map(|car| QUEUE_SPACE + car.extra_length()).sum::<f32>();
    !behind.into_iter().any(|last| last.velocity < JUNCTION_EXIT_SLOW && *last.position < needed)
}

fn holds_side_entry(cars: &[LaneCar], line: f32, other_has_turn: bool) -> bool {
    !other_has_turn || cars.iter().any(|car| *car.position > line - 1.0)
}

impl Lane {
    /// Ordinary connecting lanes always have a signal plan; ring, entry and
    /// exit lanes of a roundabout never do.
    pub fn on_roundabout(&self) -> bool {
        self.connectivity.on_intersection && self.microtraffic.timings.is_empty()
    }

    /// Entry lanes only: where to wait for a gap.
    fn give_way_line(&self) -> Option<f32> {
        self.connectivity.interactions.iter().filter_map(|interaction| match *interaction {
            Interaction::Conflicting { start, can_weave: true, .. } => Some(start),
            _ => None,
        }).next()
    }

    /// What the lanes before this one may do: the light, and room to drive on.
    fn lets_cars_in(&self) -> bool {
        // Nobody crosses where a road only goes on with more or fewer lanes.
        // Who turns back only blocks the road that it comes from and the one it
        // goes to. Two full roads that turn into each other need that place.
        let path = &self.construction.path;
        let turns_back = path.start_direction().dot(&path.end_direction()) < -0.7;
        let crossing = self.signal_controlled && !self.on_roundabout() && !turns_back;
        self.microtraffic.green && (!crossing || can_clear_junction(self.construction.length, &self.microtraffic.cars,
            self.microtraffic.obstacles.iter().filter(|&&(_, from)| self.connectivity.interactions.iter().any(|i| match *i {
                Interaction::Next { next, .. } => from == next.into(),
                _ => false,
            })).map(|&(obstacle, _)| obstacle)))
    }

    fn hold_entry_while_ring_is_full(&mut self) {
        let own_id: LaneLikeID = self.id_as();
        self.microtraffic.obstacles.retain(|&(_, from)| from != own_id);
        if let Some(line) = self.give_way_line() {
            let merge = self.construction.length;
            let full = self.microtraffic.obstacles.iter().any(|&(obstacle, _)| {
                *obstacle.position >= merge && *obstacle.position < merge + ROUNDABOUT_ROOM
                    && obstacle.velocity < ROUNDABOUT_SLOW
            });
            if full { self.microtraffic.obstacles.push((Obstacle::standing_at(line), own_id)); }
        }
    }
}

/// A car that just changed lanes goes on along the road: an outdated route can
/// point back to the lane it came from, and the car would hop to and fro forever.
fn not_straight_back(interactions: &[Interaction], hop: usize, from: Option<LaneLikeID>) -> usize {
    let back = match interactions.get(hop) {
        Some(&Interaction::Switch { via, .. }) => {
            let via: LaneLikeID = via.into();
            from == Some(via)
        }
        _ => false,
    };
    if !back { return hop; }
    interactions.iter().position(|interaction| match *interaction {
        Interaction::Next { .. } => true,
        _ => false,
    }).unwrap_or(hop)
}

impl LaneLike for Lane {
    fn add_car(
        &mut self,
        car: LaneCar,
        _from: Option<LaneLikeID>,
        instant: Instant,
        world: &mut World,
    ) {
        if self.microtraffic.holds.iter().any(|hold| hold.locked && hold.covers(car.extent())) {
            if _from.is_none() {
                self.microtraffic.joining.push(car);
                return;
            }
            // It was still changing lanes: people have to wait after all.
            let own_id = self.id_as();
            for hold in self.microtraffic.holds.iter_mut().filter(|hold| hold.locked && hold.covers(car.extent())) {
                hold.locked = false;
                ActiveMobilityID::global_first(world).crossing_locked(hold.id, own_id, false, world);
            }
        }
        // Nobody drives off into the side of a car or bus that is passing by.
        if _from.is_none() && self.microtraffic.cars.iter().any(|other| other.front() + 0.5 > car.rear() && other.rear() < car.front() + 0.5) {
            self.microtraffic.joining.push(car);
            return;
        }
        if _from.is_none() && car.vehicle.is_some() && self.pathfinding.location.is_none(){
            car.trip.finish(TripResult{location_now:Some(self.id_as()),fate:TripFate::NoRoute},world);return;
        }
        if let Some(self_as_location) = self.pathfinding.location {
            if car.bus.is_none() && car.destination.location == self_as_location
                && *car.position >= car.destination.offset
            {
                if car.vehicle.is_some() {
                    if _from.is_none(){car.trip.finish(TripResult{location_now:Some(self.id_as()),fate:TripFate::NoRoute},world);}
                    else{car.trip.road_arrived(pathfinding::PreciseLocation{location:self_as_location,offset:*car.position},instant,world);}
                }else{car.trip.finish(TripResult{location_now:None,fate:TripFate::Success(instant)},world);}

                return;
            }
        }

        let (maybe_next_hop_interaction, almost_there) =
            if Some(car.destination.location) == self.pathfinding.location {
                (None, true)
            } else {
                let maybe_hop = self
                    .pathfinding
                    .routes
                    .get(car.destination.location)
                    .or_else(|| {
                        self.pathfinding
                            .routes
                            .get(car.destination.landmark_destination())
                    })
                    .map(|&StoredRoutingEntry { outgoing_idx, .. }| outgoing_idx as usize);

                (maybe_hop, false)
            };

        let maybe_next_hop_interaction = maybe_next_hop_interaction
            .map(|hop| not_straight_back(&self.connectivity.interactions, hop, _from));

        if maybe_next_hop_interaction.is_some() || almost_there {
            if _from.is_none() && ::economy::demand_trace::enabled() {
                eprintln!("DEMAND|car|{}|{:?}|{:?}", instant.ticks(), car.trip.as_raw(), self.id.as_raw());
            }
            let routed_car = LaneCar {
                next_hop_interaction: maybe_next_hop_interaction.map(|hop| hop as u8),
                ..car
            };

            // TODO: optimize using BinaryHeap?
            let maybe_next_car_position =
                self.microtraffic.cars.iter().position(|other_car| {
                    other_car.as_obstacle.position > car.as_obstacle.position
                });
            match maybe_next_car_position {
                Some(next_car_position) => {
                    self.microtraffic.cars.insert(next_car_position, routed_car)
                }
                None => self.microtraffic.cars.push(routed_car),
            }
            if _from.is_none() && car.vehicle.is_some(){
                if let Some(location)=self.pathfinding.location{car.trip.road_injected(pathfinding::PreciseLocation{location,offset:*car.position},instant,world);}
            }
        } else {
            car.trip.finish(
                TripResult {
                    location_now: Some(self.id_as()),
                    fate: TripFate::NoRoute,
                },
                world,
            );
        }
    }

    fn add_obstacles(&mut self, obstacles: &CVec<Obstacle>, from: LaneLikeID, _: &mut World) {
        self.microtraffic
            .obstacles
            .retain(|&(_, received_from)| received_from != from);
        self.microtraffic
            .obstacles
            .extend(obstacles.iter().map(|obstacle| (*obstacle, from)));
    }

    fn hold_for_crossing(&mut self, id: u64, zone: CrossingZone, since: Instant, world: &mut World) {
        let known = self.microtraffic.holds.iter().find(|hold| hold.id == id).cloned();
        match known {
            // The answer may have crossed an earlier cancellation.
            Some(hold) => if hold.locked {
                ActiveMobilityID::global_first(world).crossing_locked(id, self.id_as(), true, world);
            },
            None => self.microtraffic.holds.push(CrossingHold { id, zone, since, locked: false }),
        }
    }

    fn release_crossing(&mut self, id: u64, _: &mut World) {
        self.microtraffic.holds.retain(|hold| hold.id != id);
    }
}

impl Lane {
    /// A new bus starts at its first stop, as soon as there is room.
    pub fn start_bus(&mut self, bus: LaneCar, world: &mut World) {
        let position = bus.as_obstacle.position;
        if self.microtraffic.cars.iter().any(|car| (*car.position - *position).abs() < 15.0)
            || self.microtraffic.holds.iter().any(|hold| hold.locked && hold.covers(bus.extent())) {
            bus.trip.finish(TripResult { location_now: None, fate: TripFate::ForceStopped }, world);
            return;
        }
        let index = self.microtraffic.cars.iter().position(|car| car.as_obstacle.position > position)
            .unwrap_or_else(|| self.microtraffic.cars.len());
        self.microtraffic.cars.insert(index, bus);
    }

    fn hop_for_bus(&self, from: f32, to: pathfinding::PreciseLocation) -> Option<Option<StoredRoutingEntry>> {
        if Some(to.location) == self.pathfinding.location && to.offset > from { return Some(None); }
        let routes = &self.pathfinding.routes;
        routes.get(to.location).or_else(|| routes.get(to.landmark_destination())).map(|route| Some(*route))
    }

    pub fn depart_bus(&mut self, trip: TripID, to: pathfinding::PreciseLocation, world: &mut World) {
        let index = match self.microtraffic.cars.iter().position(|car| car.trip == trip) { Some(index) => index, None => return };
        match self.hop_for_bus(*self.microtraffic.cars[index].position, to) {
            Some(hop) => {
                let car = &mut self.microtraffic.cars[index];
                car.destination = to;
                car.next_hop_interaction = hop.map(|route| route.outgoing_idx);
                if let Some(ref mut bus) = car.bus { bus.stopped = false; }
            }
            None => {
                self.microtraffic.cars.remove(index);
                trip.finish(TripResult { location_now: Some(self.id_as()), fate: TripFate::NoRoute }, world);
            }
        }
    }

    pub fn measure_bus_leg(&self, from: f32, to: pathfinding::PreciseLocation, line: ::cb_planning::GestureID, stop: u16, revision: u32,
        transit: ::transport::transit::TransitID, world: &mut World) {
        let distance = self.hop_for_bus(from, to).map(|hop| match hop {
            Some(route) => (route.distance - from).max(1.0),
            None => to.offset - from,
        });
        transit.on_leg(line, stop, revision, distance, world);
    }

    pub fn cancel_owned_trip(&mut self,trip:TripID,_world:&mut World){self.microtraffic.cars.retain(|c|c.trip!=trip);self.microtraffic.joining.retain(|c|c.trip!=trip);}
    pub fn on_signal_changed(&mut self, from: LaneID, new_green: bool, _: &mut World) {
        for interaction in self.connectivity.interactions.iter_mut() {
            match *interaction {
                Interaction::Next {
                    next,
                    ref mut green,
                } if next == from => *green = new_green,
                _ => {}
            }
        }
    }
}

impl Temporal for Lane {
    fn tick(&mut self, dt: f32, current_instant: Instant, world: &mut World) {
        let dt = dt / MICROTRAFFIC_UNREALISTIC_SLOWDOWN;

        // self.construction.progress += dt * 400.0;

        if !self.microtraffic.holds.is_empty() || !self.microtraffic.joining.is_empty() {
            let cars = self.microtraffic.cars.iter().map(|car| car.extent()).collect::<Vec<_>>();
            for id in lock_crossings(&mut self.microtraffic.holds, &cars, current_instant) {
                ActiveMobilityID::global_first(world).crossing_locked(id, self.id_as(), true, world);
            }
            let waiting: Vec<LaneCar> = self.microtraffic.joining.drain().collect();
            for car in waiting { self.add_car(car, None, current_instant, world); }
        }

        let on_roundabout = self.on_roundabout();
        let do_traffic = current_instant.ticks() % TRAFFIC_LOGIC_THROTTLING
            == self.id.as_raw().instance_id as usize % TRAFFIC_LOGIC_THROTTLING;

        let old_green = self.microtraffic.green;
        self.microtraffic.yellow_to_red = if self.microtraffic.timings.is_empty() {
            true
        } else {
            !self.microtraffic.timings
                [((current_instant.ticks() + 100) / 30) % self.microtraffic.timings.len()]
        };
        self.microtraffic.yellow_to_green = if self.microtraffic.timings.is_empty() {
            true
        } else {
            self.microtraffic.timings
                [((current_instant.ticks() + 100) / 30) % self.microtraffic.timings.len()]
        };
        self.microtraffic.green = if self.microtraffic.timings.is_empty() {
            true
        } else {
            self.microtraffic.timings
                [(current_instant.ticks() / 30) % self.microtraffic.timings.len()]
        };

        // TODO: this is just a hacky way to update new lanes about existing lane's green
        if old_green != self.microtraffic.green || do_traffic {
            let open = self.lets_cars_in();
            for interaction in &self.connectivity.interactions {
                if let Interaction::Previous { previous, .. } = *interaction {
                    previous.on_signal_changed(self.id, open, world);
                }
            }
        }

        if current_instant.ticks() % PATHFINDING_THROTTLING
            == self.id.as_raw().instance_id as usize % PATHFINDING_THROTTLING
        {
            self.pathfinding_tick(world);
            if on_roundabout && self.pathfinding.location.is_none() {
                for interaction in &self.connectivity.interactions {
                    if let Interaction::Next { next, .. } = *interaction {
                        next.seed_landmark_after_roundabout(world);
                    }
                }
            }
        }

        if do_traffic {
            if on_roundabout { self.hold_entry_while_ring_is_full(); }
            let roundabout_speed = if on_roundabout {
                ROUNDABOUT_SPEED * ::transport::transport_planning::roundabout::speed_on(&self.construction.path)
            } else { ROUNDABOUT_SPEED };
            // TODO: optimize using BinaryHeap?
            self.microtraffic
                .obstacles
                .sort_by_key(|&(ref obstacle, _id)| obstacle.position);

            let mut obstacles = self
                .microtraffic
                .obstacles
                .iter()
                .map(|&(ref obstacle, _id)| obstacle);
            let mut maybe_next_obstacle = obstacles.next();

            for c in 0..self.microtraffic.cars.len() {
                let next_obstacle = self
                    .microtraffic
                    .cars
                    .get(c + 1)
                    .map_or(Obstacle::far_ahead(), |car| car.rear_obstacle());
                let car = &mut self.microtraffic.cars[c];
                let normal_max_velocity = car.max_velocity;
                if on_roundabout {
                    car.max_velocity = car.max_velocity.min(roundabout_speed);
                }
                let next_car_acceleration = intelligent_acceleration(car, &next_obstacle, 2.0);

                maybe_next_obstacle = maybe_next_obstacle.and_then(|obstacle| {
                    let mut following_obstacle = Some(obstacle);
                    while following_obstacle.is_some()
                        && *following_obstacle.unwrap().position < *car.position + 0.1
                    {
                        following_obstacle = obstacles.next();
                    }
                    following_obstacle
                });

                let next_obstacle_acceleration = if let Some(next_obstacle) = maybe_next_obstacle {
                    intelligent_acceleration(car, next_obstacle, 3.0)
                } else {
                    INFINITY
                };

                car.acceleration = next_car_acceleration.min(next_obstacle_acceleration);
                if car.bus.is_some() && car.next_hop_interaction.is_none() {
                    // Comes to a stand just past the stop, see `intelligent_acceleration`.
                    let stop = Obstacle::standing_at(car.destination.offset + 8.5);
                    let braking = if *car.position < car.destination.offset + 0.4 { intelligent_acceleration(car, &stop, 1.0) } else { -3.0 };
                    car.acceleration = car.acceleration.min(braking);
                }
                car.max_velocity = normal_max_velocity;
                car.acceleration = car.acceleration.min(car.acceleration_before(&self.microtraffic.holds));

                if let Some(next_hop_interaction) = car.next_hop_interaction {
                    if let Interaction::Next { green, .. } =
                        self.connectivity.interactions[next_hop_interaction as usize]
                    {
                        if !green {
                            car.acceleration = car.acceleration.min(intelligent_acceleration(
                                car,
                                &Obstacle {
                                    position: OrderedFloat(self.construction.length + 2.0),
                                    velocity: 0.0,
                                    max_velocity: 0.0,
                                },
                                2.0,
                            ))
                        }
                    }
                }
            }
        }

        for car in &mut self.microtraffic.cars {
            if car.bus_is_at_its_stop() {
                let trip = car.trip;
                if let Some(ref mut bus) = car.bus {
                    bus.stopped = true;
                    bus.transit.bus_arrived(trip, current_instant, world);
                }
            }
            if car.bus.map_or(false, |bus| bus.stopped) {
                car.velocity = 0.0;
                continue;
            }
            let front = car.front();
            *car.position += dt * car.velocity;
            car.velocity = (car.velocity + dt * car.acceleration)
                .min(car.max_velocity)
                .max(0.0);
            car.keep_before(front, &self.microtraffic.holds);
        }

        for &mut (ref mut obstacle, _id) in &mut self.microtraffic.obstacles {
            *obstacle.position += dt * obstacle.velocity;
        }

        if self.microtraffic.cars.len() > 1 {
            for i in (0..self.microtraffic.cars.len() - 1).rev() {
                self.microtraffic.cars[i].position = OrderedFloat(
                    (*self.microtraffic.cars[i].position)
                        .min(*self.microtraffic.cars[i + 1].position),
                );
            }
        }

        // TODO: move all iteration, updates, etc into one huge retain loop

        if let Some(self_as_location) = self.pathfinding.location {
            self.microtraffic.cars.retain(|car| {
                if car.bus.is_none() && car.destination.location == self_as_location
                    && *car.position >= car.destination.offset
                {
                    if car.vehicle.is_some(){car.trip.road_arrived(pathfinding::PreciseLocation{location:self_as_location,offset:*car.position},current_instant,world);}
                    else{car.trip.finish(TripResult{location_now:None,fate:TripFate::Success(current_instant)},world);}

                    false
                } else {
                    true
                }
            });
        }

        loop {
            let maybe_switch_car: Option<(usize, LaneLikeID, f32)> = self
                .microtraffic
                .cars
                .iter()
                .enumerate()
                .rev()
                .filter_map(|(i, &car)| {
                    let interaction = car.next_hop_interaction.map(|hop_interaction| {
                        self.connectivity.interactions[hop_interaction as usize]
                    });

                    match interaction {
                        Some(Interaction::Switch {
                            start, end, via, ..
                        }) => {
                            if *car.position > start && *car.position > end - 300.0 {
                                Some((i, via.into(), start))
                            } else {
                                None
                            }
                        }
                        Some(Interaction::Next { next, .. }) => {
                            if *car.position > self.construction.length {
                                Some((i, next.into(), self.construction.length))
                            } else {
                                None
                            }
                        }
                        Some(_) => {
                            unreachable!("Car has a next hop that is neither Next nor Switch")
                        }
                        None => None,
                    }
                })
                .next();

            if let Some((idx_to_remove, next_lane, start)) = maybe_switch_car {
                let car = self.microtraffic.cars.remove(idx_to_remove);
                next_lane.add_car(
                    car.offset_by(-start),
                    Some(self.id_as()),
                    current_instant,
                    world,
                );
            } else {
                break;
            }
        }

        // ASSUMPTION: only one interaction per Lane/Lane pair, except on
        // roundabouts, where the obstacles for one partner are combined.
        let mut combined: Vec<(LaneLikeID, CVec<Obstacle>)> = Vec::new();
        for interaction in self.connectivity.interactions.iter() {
            let cars = self.microtraffic.cars.iter();

            if (current_instant.ticks() + 1) % TRAFFIC_LOGIC_THROTTLING
                == interaction.direct_partner().as_raw().instance_id as usize
                    % TRAFFIC_LOGIC_THROTTLING
            {
                let maybe_obstacles = match *interaction {
                    Interaction::Conflicting { conflicting, start, end, conflicting_start, .. }
                        if on_roundabout && start == end => {
                        let other_has_turn = side_entry_turn(
                            conflicting.as_raw().instance_id,
                            self.id.as_raw().instance_id,
                            current_instant.ticks(),
                        );
                        Some(if holds_side_entry(&self.microtraffic.cars, start, other_has_turn) {
                            vec![Obstacle::standing_at(conflicting_start)].into()
                        } else {
                            CVec::new()
                        })
                    }
                    Interaction::Previous { previous_length, .. }
                        if !on_roundabout && !self.microtraffic.holds.is_empty() => {
                        // Whatever comes first: a car, or the line of a crossing.
                        let waiting = self.microtraffic.holds.iter()
                            .map(|hold| Obstacle::standing_at(hold.obstacle_position(2.0)));
                        Some(cars.map(|car| car.as_obstacle).chain(waiting)
                            .chain(self.microtraffic.obstacles.iter().map(|&(obstacle, _)| obstacle))
                            .filter(|obstacle| *obstacle.position >= -2.0)
                            .min_by_key(|obstacle| obstacle.position)
                            .map(|first| first.offset_by(previous_length)).into_iter().collect())
                    }
                    _ => obstacles_for_interaction(
                        interaction,
                        cars,
                        self.microtraffic.obstacles.iter(),
                        on_roundabout,
                    ),
                };

                if let Some(obstacles) = maybe_obstacles {
                    let partner = interaction.direct_partner();
                    if !on_roundabout {
                        partner.add_obstacles(obstacles, self.id_as(), world);
                    } else if let Some(entry) = combined.iter_mut().find(|entry| entry.0 == partner) {
                        entry.1.extend(obstacles.iter().cloned());
                    } else {
                        combined.push((partner, obstacles));
                    }
                }
            }
        }
        for (partner, obstacles) in combined {
            partner.add_obstacles(obstacles, self.id_as(), world);
        }
    }
}

impl SwitchLane{pub fn cancel_owned_trip(&mut self,trip:TripID,_world:&mut World){self.microtraffic.cars.retain(|c|c.trip!=trip);}}

impl LaneLike for SwitchLane {
    fn add_car(
        &mut self,
        car: LaneCar,
        maybe_from: Option<LaneLikeID>,
        _tick: Instant,
        _: &mut World,
    ) {
        let from = maybe_from.expect("car has to come from somewhere on switch lane");

        let from_left = from
            == self
                .connectivity
                .left
                .expect("should have a left lane")
                .0
                .into();
        let side_multiplier = if from_left { -1.0 } else { 1.0 };
        let offset = self.interaction_to_self_offset(*car.position, from_left);
        self.microtraffic.cars.push(TransferringLaneCar {
            as_lane_car: car.offset_by(offset),
            switch_position: 1.0 * side_multiplier,
            switch_velocity: 0.0,
            switch_acceleration: 0.3 * -side_multiplier,
            cancelling: false,
        });
        // TODO: optimize using BinaryHeap?
        self.microtraffic
            .cars
            .sort_by_key(|car| car.as_obstacle.position);
    }

    fn add_obstacles(&mut self, obstacles: &CVec<Obstacle>, from: LaneLikeID, world: &mut World) {
        if let (Some((left_id, ..)), Some(_)) = (self.connectivity.left, self.connectivity.right) {
            // TODO: ugly: untyped RawID shenanigans
            if left_id.as_raw() == from.as_raw() {
                self.microtraffic.left_obstacles = obstacles
                    .iter()
                    .map(|obstacle| {
                        obstacle
                            .offset_by(self.interaction_to_self_offset(*obstacle.position, true))
                    })
                    .collect();
            } else {
                self.microtraffic.right_obstacles = obstacles
                    .iter()
                    .map(|obstacle| {
                        obstacle
                            .offset_by(self.interaction_to_self_offset(*obstacle.position, false))
                    })
                    .collect();
            };
        } else {
            debug(
                LOG_T,
                "switch lane not connected for obstacles yet",
                self.id(),
                world,
            );
        }
    }

    fn hold_for_crossing(&mut self, id: u64, zone: CrossingZone, since: Instant, world: &mut World) {
        let known = self.microtraffic.holds.iter().find(|hold| hold.id == id).cloned();
        match known {
            // The answer may have crossed an earlier cancellation.
            Some(hold) => if hold.locked {
                ActiveMobilityID::global_first(world).crossing_locked(id, self.id_as(), true, world);
            },
            None => self.microtraffic.holds.push(CrossingHold { id, zone, since, locked: false }),
        }
    }

    fn release_crossing(&mut self, id: u64, _: &mut World) {
        self.microtraffic.holds.retain(|hold| hold.id != id);
    }
}

impl Temporal for SwitchLane {
    fn tick(&mut self, dt: f32, current_instant: Instant, world: &mut World) {
        let dt = dt / MICROTRAFFIC_UNREALISTIC_SLOWDOWN;

        // self.construction.progress += dt * 400.0;

        if !self.microtraffic.holds.is_empty() {
            let cars = self.microtraffic.cars.iter().map(|car| car.extent()).collect::<Vec<_>>();
            for id in lock_crossings(&mut self.microtraffic.holds, &cars, current_instant) {
                ActiveMobilityID::global_first(world).crossing_locked(id, self.id_as(), true, world);
            }
        }

        let do_traffic = current_instant.ticks() % TRAFFIC_LOGIC_THROTTLING
            == self.id.as_raw().instance_id as usize % TRAFFIC_LOGIC_THROTTLING;

        if do_traffic {
            // TODO: optimize using BinaryHeap?
            self.microtraffic
                .left_obstacles
                .sort_by_key(|obstacle| obstacle.position);
            self.microtraffic
                .right_obstacles
                .sort_by_key(|obstacle| obstacle.position);

            for c in 0..self.microtraffic.cars.len() {
                let (acceleration, dangerous) = {
                    let car = &self.microtraffic.cars[c];
                    let next_car = self
                        .microtraffic
                        .cars
                        .iter()
                        .find(|other_car| *other_car.position > *car.position)
                        .map(|other_car| other_car.rear_obstacle());

                    let maybe_next_left_obstacle =
                        if car.switch_position < 0.3 || car.switch_acceleration < 0.0 {
                            self.microtraffic
                                .left_obstacles
                                .iter()
                                .find(|obstacle| *obstacle.position + 5.0 > *car.position)
                        } else {
                            None
                        };

                    let maybe_next_right_obstacle =
                        if car.switch_position > -0.3 || car.switch_acceleration > 0.0 {
                            self.microtraffic
                                .right_obstacles
                                .iter()
                                .find(|obstacle| *obstacle.position + 5.0 > *car.position)
                        } else {
                            None
                        };

                    let mut dangerous = false;
                    let next_obstacle_acceleration = *next_car
                        .iter()
                        .chain(maybe_next_left_obstacle)
                        .chain(maybe_next_right_obstacle)
                        .chain(&[Obstacle::far_ahead()])
                        .filter_map(|obstacle| {
                            if *obstacle.position < *car.position + 0.1 {
                                dangerous = true;
                                None
                            } else {
                                Some(OrderedFloat(intelligent_acceleration(car, obstacle, 1.0)))
                            }
                        })
                        .min()
                        .unwrap();

                    let switch_before_end_velocity =
                        (self.construction.length + 1.0 - *car.position) / 1.5;
                    let switch_before_end_acceleration = switch_before_end_velocity - car.velocity;

                    (
                        next_obstacle_acceleration.min(switch_before_end_acceleration),
                        dangerous,
                    )
                };

                let car = &mut self.microtraffic.cars[c];
                car.acceleration = acceleration.min(car.acceleration_before(&self.microtraffic.holds));

                if dangerous && !car.cancelling {
                    car.switch_acceleration = -car.switch_acceleration;
                    car.cancelling = true;
                }
            }
        }

        for car in &mut self.microtraffic.cars {
            let front = car.front();
            *car.position += dt * car.velocity;
            car.velocity = (car.velocity + dt * car.acceleration)
                .min(car.max_velocity)
                .max(0.0);
            car.keep_before(front, &self.microtraffic.holds);
            car.switch_position += dt * car.switch_velocity;
            car.switch_velocity += dt * car.switch_acceleration;
            if car.switch_velocity.abs() > car.velocity / 12.0 {
                car.switch_velocity = car.velocity / 12.0 * car.switch_velocity.signum();
            }
        }

        for obstacle in self
            .microtraffic
            .left_obstacles
            .iter_mut()
            .chain(self.microtraffic.right_obstacles.iter_mut())
        {
            *obstacle.position += dt * obstacle.velocity;
        }

        if self.microtraffic.cars.len() > 1 {
            for i in (0..self.microtraffic.cars.len() - 1).rev() {
                if self.microtraffic.cars[i].position > self.microtraffic.cars[i + 1].position {
                    self.microtraffic.cars.swap(i, i + 1);
                }
            }
        }

        if let (Some((left, left_start, _)), Some((right, right_start, _))) =
            (self.connectivity.left, self.connectivity.right)
        {
            let mut i = 0;
            loop {
                let (should_remove, done) = if let Some(car) = self.microtraffic.cars.get(i) {
                    if car.switch_position > 1.0
                        || (*car.position > self.construction.length
                            && car.switch_acceleration > 0.0)
                    {
                        let right_as_lane: LaneLikeID = right.into();
                        right_as_lane.add_car(
                            car.as_lane_car.offset_by(
                                right_start + self.self_to_interaction_offset(*car.position, false),
                            ),
                            Some(self.id_as()),
                            current_instant,
                            world,
                        );
                        (true, false)
                    } else if car.switch_position < -1.0
                        || (*car.position > self.construction.length
                            && car.switch_acceleration <= 0.0)
                    {
                        let left_as_lane: LaneLikeID = left.into();
                        left_as_lane.add_car(
                            car.as_lane_car.offset_by(
                                left_start + self.self_to_interaction_offset(*car.position, true),
                            ),
                            Some(self.id_as()),
                            current_instant,
                            world,
                        );
                        (true, false)
                    } else {
                        i += 1;
                        (false, false)
                    }
                } else {
                    (false, true)
                };
                if done {
                    break;
                }
                if should_remove {
                    self.microtraffic.cars.remove(i);
                }
            }

            if (current_instant.ticks() + 1) % TRAFFIC_LOGIC_THROTTLING
                == left.as_raw().instance_id as usize % TRAFFIC_LOGIC_THROTTLING
            {
                let obstacles = self
                    .microtraffic
                    .cars
                    .iter()
                    .filter_map(|car| {
                        if car.switch_position < 0.3 || car.switch_acceleration < 0.0 {
                            Some(car.as_obstacle.offset_by(
                                left_start + self.self_to_interaction_offset(*car.position, true),
                            ))
                        } else {
                            None
                        }
                    })
                    .collect();
                let left_as_lane: LaneLikeID = left.into();
                left_as_lane.add_obstacles(obstacles, self.id_as(), world);
            }

            if (current_instant.ticks() + 1) % TRAFFIC_LOGIC_THROTTLING
                == right.as_raw().instance_id as usize % TRAFFIC_LOGIC_THROTTLING
            {
                let obstacles = self
                    .microtraffic
                    .cars
                    .iter()
                    .filter_map(|car| {
                        if car.switch_position > -0.3 || car.switch_acceleration > 0.0 {
                            Some(car.as_obstacle.offset_by(
                                right_start + self.self_to_interaction_offset(*car.position, false),
                            ))
                        } else {
                            None
                        }
                    })
                    .collect();
                let right_as_lane: LaneLikeID = right.into();
                right_as_lane.add_obstacles(obstacles, self.id_as(), world);
            }
        }
    }
}

pub fn setup(system: &mut ActorSystem) {
    auto_setup(system);
}

fn obstacles_for_interaction(
    interaction: &Interaction,
    mut cars: ::std::slice::Iter<LaneCar>,
    self_obstacles_iter: ::std::slice::Iter<(Obstacle, LaneLikeID)>,
    on_roundabout: bool,
) -> Option<CVec<Obstacle>> {
    match *interaction {
        Interaction::Conflicting {
            start,
            conflicting_start,
            end,
            conflicting_end,
            can_weave,
            ..
        } => {
            if can_weave && on_roundabout {
                // Only cars past their give-way line have a place in the ring.
                Some(
                    cars.filter(|car| *car.position >= start)
                        .flat_map(|car| car.outline())
                        .map(|car| car.offset_by(-start + conflicting_start))
                        .collect(),
                )
            } else if on_roundabout {
                // Hold cars at the give-way line, and let a car that already
                // passed it follow whoever is closer to the merge.
                let near = |car: &&LaneCar| *car.position + 2.0 * car.velocity > start;
                let held = cars.clone().any(|car| near(&car));
                Some(
                    cars.flat_map(|car| car.outline())
                        .map(|car| car.offset_by(-end + conflicting_end))
                        .filter(|car| *car.position > conflicting_start)
                        .chain(if held { Some(Obstacle::standing_at(conflicting_start)) } else { None })
                        .collect(),
                )
            } else if can_weave {
                Some(
                    cars.skip_while(|car: &&LaneCar| *car.position + 2.0 * car.velocity < start)
                        .take_while(|car: &&LaneCar| *car.position < end)
                        .flat_map(|car| car.outline())
                        .map(|car| car.offset_by(-start + conflicting_start))
                        .collect(),
                )
            } else {
                let in_overlap = |car: &LaneCar| {
                    *car.position + 2.0 * car.velocity > start && car.rear() < end
                };
                if cars.any(in_overlap) {
                    Some(
                        vec![Obstacle {
                            position: OrderedFloat(conflicting_start),
                            velocity: 0.0,
                            max_velocity: 0.0,
                        }]
                        .into(),
                    )
                } else {
                    Some(CVec::new())
                }
            }
        }
        Interaction::Switch { start, end, .. } => Some(
            cars.skip_while(|car: &&LaneCar| *car.position + 2.0 * car.velocity < start)
                .take_while(|car: &&LaneCar| *car.position < end)
                .flat_map(|car| car.outline())
                .collect(),
        ),
        Interaction::Previous {
            previous_length, ..
        } if on_roundabout => Some(
            // A give-way line can lie behind a car that already passed it.
            cars.map(|car| (car.as_obstacle, car.extra_length()))
                .chain(self_obstacles_iter.map(|&(obstacle, _id)| (obstacle, 0.0)))
                .filter(|(car, _)| *car.position >= -2.0)
                .min_by_key(|(car, _)| car.position)
                .map(|(first_car, extra_length)| first_car.offset_by(previous_length - extra_length))
                .into_iter()
                .collect(),
        ),
        Interaction::Previous {
            previous_length, ..
        } => Some(
            cars.map(|car| (car.as_obstacle, car.extra_length()))
                .chain(self_obstacles_iter.map(|&(obstacle, _id)| (obstacle, 0.0)))
                .find(|(car, _)| *car.position >= -2.0)
                .map(|(first_car, extra_length)| first_car.offset_by(previous_length - extra_length))
                .into_iter()
                .collect(),
        ),
        _ => None,
    }
}

#[cfg(test)]
mod junction_tests {
    use super::{can_clear_junction, Obstacle};
    use ordered_float::OrderedFloat;
    fn clear(position: f32, velocity: f32) -> bool {
        can_clear_junction(14.0, &[], Some(Obstacle { position: OrderedFloat(position), velocity, max_velocity: 20.0 }).into_iter())
    }
    #[test] fn a_junction_stays_free_when_the_road_behind_it_is_full() {
        assert!(!clear(20.0, 0.0), "no room behind the junction");
        assert!(clear(20.0, 8.0), "traffic that drives on makes room");
        assert!(clear(40.0, 0.0), "there is room for a bus");
        assert!(can_clear_junction(14.0, &[], None.into_iter()), "an empty road");
    }
}

mod kay_auto;
pub use self::kay_auto::*;
