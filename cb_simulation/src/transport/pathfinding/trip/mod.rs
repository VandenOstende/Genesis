use kay::{World, ActorSystem, Fate, TypedID, Actor};
use compact::{CVec,COption};
use transport::active_routing::ActiveRoute;
use transport::active_mobility::ActiveMobilityID;
use ordered_float::OrderedFloat;
use cb_time::units::Instant;

use transport::lane::LaneID;
use super::{PreciseLocation, RoughLocationID, LocationRequester, LocationRequesterID, DistanceRequester, DistanceRequesterID, Link};
use transport::trip_owner::TripOwner;
use transport::transit::{BusRide,TransitID};
use parking_occupancy::{ParkingDirectoryID,ParkingPlan,ParkingChoice};

use itertools::Itertools;
use super::super::lane::Lane;

use cb_util::log::{debug, warn};
const LOG_T: &str = "Trips";

#[derive(Compact, Clone)]
pub struct Trip {
    id: TripID,
    rough_source: RoughLocationID,
    rough_destination: RoughLocationID,
    source: Option<PreciseLocation>,
    destination: Option<PreciseLocation>,
    listener: Option<TripListenerID>,
    owner:Option<TripOwner>,
    destination_position:Option<P2>,
    requested_at:Instant,
    parking_plan:Option<ParkingPlan>,
    phase:ParkingPhase,
    attempted_fallback:bool,
    pending_arrival:Option<(PreciseLocation,Instant)>,
}
#[derive(Copy,Clone,PartialEq,Eq)]
enum ParkingPhase { Resolving, WaitingPlan, Quoting, Injecting, Driving, Arriving, Legacy, Active, Transit }

#[derive(Copy, Clone)]
pub struct TripResult {
    pub location_now: Option<RoughLocationID>,
    //pub instant: Instant,
    pub fate: TripFate,
}

#[derive(Copy, Clone, Debug)]
pub enum TripFate {
    Success(Instant),
    SourceOrDestinationNotResolvable,
    NoRoute,
    RouteForgotten,
    HopDisconnected,
    LaneUnbuilt,
    ForceStopped,
}

const DEBUG_FAILED_TRIPS_VISUALLY: bool = false;
// Isolated native tests observe actual Trip termination, not a decorative vehicle.
#[cfg(test)]
thread_local!{ static VERTICAL_TEST_RESULTS: ::std::cell::RefCell<Vec<(TripID,TripFate)>> = ::std::cell::RefCell::new(Vec::new()); }
#[cfg(test)]
pub(crate) fn take_vertical_test_results()->Vec<(TripID,TripFate)> {
    VERTICAL_TEST_RESULTS.with(|r| ::std::mem::replace(&mut *r.borrow_mut(),Vec::new()))
}


impl Trip {
    pub fn spawn(
        id: TripID,
        rough_source: RoughLocationID,
        rough_destination: RoughLocationID,
        listener: Option<TripListenerID>,
        owner:Option<TripOwner>,
        instant: Instant,
        world: &mut World,
    ) -> Self {
        rough_source.resolve_as_location(id.into(), rough_source, instant, world);
        if owner.is_some()&&rough_source!=rough_destination{rough_destination.resolve_as_position(id.into(),rough_destination,world);}

        if let Some(listener) = listener {
            listener.trip_created(id, world);
        }

        Trip {
            id,
            rough_source,
            rough_destination,
            listener,
            source: None,
            destination: None,
            owner,destination_position:None,requested_at:instant,parking_plan:None,phase:ParkingPhase::Resolving,attempted_fallback:false,pending_arrival:None,
        }
    }

    /// Real household member travel: stationary before parking; active modes
    /// leave any owned/parked car untouched. Only eligible Family car fallback
    /// receives the parking owner, preserving all native reservation guards.
    pub fn spawn_with_owner(id:TripID,rough_source:RoughLocationID,rough_destination:RoughLocationID,listener:Option<TripListenerID>,instant:Instant,owner:TripOwner,allow_parking:bool,route:&COption<ActiveRoute>,bus:&COption<BusRide>,world:&mut World)->Self{
        if let (Some(ref ride),true)=(&bus.0,rough_source!=rough_destination){
            if let Some(listener)=listener{listener.trip_created(id,world);}
            TransitID::global_first(world).begin_ride(id,owner,ride.clone(),world);
            return Trip{id,rough_source,rough_destination,listener,source:None,destination:None,owner:Some(owner),destination_position:None,requested_at:instant,parking_plan:None,phase:ParkingPhase::Transit,attempted_fallback:false,pending_arrival:None};
        }
        if rough_source==rough_destination||route.0.as_ref().map_or(false,|r|r.distance<=0.0001){
            if let Some(listener)=listener{listener.trip_created(id,world);}
            if ::economy::demand_trace::enabled(){eprintln!("ACTIVE|stationary|{:?}|{:?}|{}",id.as_raw(),owner.household.as_raw(),owner.member.as_idx());}
            id.finish(TripResult{location_now:Some(rough_destination),fate:TripFate::Success(instant)},world);
            return Trip{id,rough_source,rough_destination,listener,source:None,destination:None,owner:None,destination_position:None,requested_at:instant,parking_plan:None,phase:ParkingPhase::Legacy,attempted_fallback:false,pending_arrival:None};
        }
        if let Some(ref route)=route.0{
            if let Some(listener)=listener{listener.trip_created(id,world);}
            ActiveMobilityID::global_first(world).begin_trip(id,owner,route.clone(),world);
            Trip{id,rough_source,rough_destination,listener,source:None,destination:None,owner:Some(owner),destination_position:None,requested_at:instant,parking_plan:None,phase:ParkingPhase::Active,attempted_fallback:false,pending_arrival:None}
        }else{Self::spawn(id,rough_source,rough_destination,listener,if allow_parking{Some(owner)}else{None},instant,world)}
    }

    /// A bus keeps one trip for as long as it is on the road. The bus lines put
    /// it on a lane themselves.
    pub fn spawn_bus(id:TripID,rough_source:RoughLocationID,listener:TripListenerID,instant:Instant,_:&mut World)->Self{
        Trip{id,rough_source,rough_destination:rough_source,listener:Some(listener),source:None,destination:None,owner:None,destination_position:None,requested_at:instant,parking_plan:None,phase:ParkingPhase::Legacy,attempted_fallback:false,pending_arrival:None}
    }

    fn begin_when_resolved(&mut self,world:&mut World){
        if self.phase!=ParkingPhase::Resolving{return;}
        if let (Some(source),Some(destination))=(self.source,self.destination){
            if source.link==destination.link&&(source.offset-destination.offset).abs()<0.001{
                self.phase=ParkingPhase::Legacy;
                self.id.finish(TripResult{location_now:Some(self.rough_destination),fate:TripFate::Success(self.requested_at)},world);return;
            }
            if self.owner.is_some()&&self.rough_source!=self.rough_destination {
                if self.destination_position.is_none(){return;}
                self.request_parking(true,world);
            }else{
                self.phase=ParkingPhase::Legacy;
                self.inject_car(source,destination,None,self.requested_at,world);
            }
        }
    }
    fn request_parking(&mut self,try_parking:bool,world:&mut World){
        self.phase=ParkingPhase::WaitingPlan;
        ParkingDirectoryID::local_first(world).request_plan(self.owner.unwrap(),self.id,self.rough_source,self.source.unwrap(),
            self.rough_destination,self.destination.unwrap(),self.destination_position.unwrap(),try_parking,self.requested_at,world);
    }
    pub fn parking_choice(&mut self,choice:ParkingChoice,instant:Instant,world:&mut World){
        if self.phase!=ParkingPhase::WaitingPlan{return;}
        self.requested_at=instant;
        match choice{
            ParkingChoice::Legacy=>{self.phase=ParkingPhase::Legacy;self.inject_car(self.source.unwrap(),self.destination.unwrap(),None,instant,world);}
            ParkingChoice::Denied=>{self.id.finish(TripResult{location_now:Some(self.rough_source),fate:TripFate::NoRoute},world);}
            ParkingChoice::Plan(plan)=>{
                self.parking_plan=Some(plan);self.phase=ParkingPhase::Quoting;
                let source=plan.source();let dest=plan.destination();
                if source.link==dest.link && source.offset<dest.offset {
                    self.start_owned_injection(plan,world);
                }else{source.link.get_distance_to(dest.location,self.id_as(),world);}
            }
        }
    }
    fn start_owned_injection(&mut self,plan:ParkingPlan,world:&mut World){
        self.phase=ParkingPhase::Injecting;
        self.inject_car(plan.source(),plan.destination(),Some(plan.vehicle()),self.requested_at,world);
    }
    fn inject_car(&mut self,source:PreciseLocation,destination:PreciseLocation,vehicle:Option<::parking_occupancy::VehicleID>,instant:Instant,world:&mut World){
        let source_as_lane: LaneLikeID = LaneLikeID::from_raw(source.link.as_raw());
        source_as_lane.add_car(LaneCar {trip:self.id,vehicle,bus:None,
            as_obstacle:Obstacle{position:OrderedFloat(source.offset),velocity:0.0,max_velocity:8.0},
            acceleration:0.0,destination,next_hop_interaction:None},None,instant,world);
    }
    /// Native initial insertion (not a route quote or immediate same-lane success).
    pub fn road_injected(&mut self,source:PreciseLocation,instant:Instant,world:&mut World){
        if self.phase!=ParkingPhase::Injecting{return;}
        if let Some(plan)=self.parking_plan{
            ParkingDirectoryID::local_first(world).acknowledge_injection(plan,source,instant,world);
        }
    }
    pub fn parking_injected(&mut self,plan:ParkingPlan,accepted:bool,_instant:Instant,world:&mut World){
        if self.parking_plan!=Some(plan)||self.phase!=ParkingPhase::Injecting{return;}
        if !accepted{self.id.finish(TripResult{location_now:Some(self.rough_source),fate:TripFate::NoRoute},world);return;}
        self.phase=ParkingPhase::Driving;
        if let Some((actual,instant))=self.pending_arrival.take(){self.road_arrived(actual,instant,world);}
    }
    /// Real Lane reaches the actual reserved access offset. Carry the
    /// resolved native location, never interpret a generic Success as parking.
    pub fn road_arrived(&mut self,actual:PreciseLocation,instant:Instant,world:&mut World){
        if self.phase==ParkingPhase::Injecting{self.pending_arrival=Some((actual,instant));return;}
        if self.phase!=ParkingPhase::Driving{return;}
        if let Some(plan)=self.parking_plan{
            self.phase=ParkingPhase::Arriving;
            ParkingDirectoryID::local_first(world).acknowledge_arrival(plan,actual,instant,world);
        }
    }
    pub fn parking_arrived(&mut self,plan:ParkingPlan,accepted:bool,instant:Instant,world:&mut World)->Fate{
        if self.parking_plan!=Some(plan)||self.phase!=ParkingPhase::Arriving{return Fate::Live;}
        if accepted{
            // The final few metres to the original household destination are
            // abstracted for now; active-path routing is a separate stage.
            self.parking_plan=None;
            self.complete(TripResult{location_now:None,fate:TripFate::Success(instant)},world)
        }else{self.finish(TripResult{location_now:Some(self.rough_source),fate:TripFate::NoRoute},world)}
    }
    pub fn parking_invalidated(&mut self,plan:ParkingPlan,world:&mut World)->Fate{
        if self.parking_plan==Some(plan){self.finish(TripResult{location_now:Some(self.rough_source),fate:TripFate::NoRoute},world)}else{Fate::Live}
    }
    /// Native household destruction abandons only the exact owned trip. A
    /// dead household must not receive a result or retain a moving agent/car.
    pub fn retire_owner(&mut self,owner:TripOwner,world:&mut World)->Fate{
        if self.owner!=Some(owner){return Fate::Live;}
        self.listener=None;
        if ::economy::demand_trace::enabled(){eprintln!("MOBILITY|retire-owner|{:?}|{:?}|{}|{}",self.id.as_raw(),owner.household.as_raw(),owner.member.as_idx(),self.phase==ParkingPhase::Active);}
        if self.phase!=ParkingPhase::Active&&self.phase!=ParkingPhase::Transit{
            LaneID::global_broadcast(world).cancel_owned_trip(self.id,world);
            ::transport::lane::SwitchLaneID::global_broadcast(world).cancel_owned_trip(self.id,world);
        }
        self.finish(TripResult{location_now:None,fate:TripFate::ForceStopped},world)
    }

    pub fn finish(&mut self, mut result: TripResult, world: &mut World) -> Fate {
        if self.phase==ParkingPhase::Active{
            ActiveMobilityID::global_first(world).cancel_trip(self.id,world);
            return self.complete(result,world);
        }
        if self.phase==ParkingPhase::Transit{
            TransitID::global_first(world).cancel_rider(self.id,world);
            match result.fate{TripFate::Success(_)=>{},_=>if result.location_now.is_none(){result.location_now=Some(self.rough_source);}}
            return self.complete(result,world);
        }
        if self.owner.is_some(){
            // Cancellation also covers a reservation response still in flight.
            ParkingDirectoryID::local_first(world).cancel_trip(self.id,world);
        }
        if self.parking_plan.is_some(){
            // Never count the legacy same-lane Success shortcut as a real
            // parked vehicle. Actual owned arrivals use parking_arrived.
            if let TripFate::Success(_)=result.fate{result.fate=TripFate::NoRoute;}
            LaneID::global_broadcast(world).cancel_owned_trip(self.id,world);
            ::transport::lane::SwitchLaneID::global_broadcast(world).cancel_owned_trip(self.id,world);
        }
        self.complete(result,world)
    }
    fn complete(&mut self, result:TripResult,world:&mut World)->Fate {
        #[cfg(test)] VERTICAL_TEST_RESULTS.with(|r|r.borrow_mut().push((self.id,result.fate)));
        if ::economy::demand_trace::enabled() {
            eprintln!("DEMAND|finish|{:?}|{:?}", self.id.as_raw(), result.fate);
        }
        match result.fate {
            TripFate::Success(_) | TripFate::ForceStopped => {}
            reason => {
                warn(
                    LOG_T,
                    format!(
                        "Trip {:?} failed! ({:?}) {:?} ({:?}) -> {:?} ({:?})",
                        self.id,
                        reason,
                        self.rough_source,
                        self.source,
                        self.rough_destination,
                        self.destination
                    ),
                    self.id(),
                    world,
                );
                if DEBUG_FAILED_TRIPS_VISUALLY {
                    FailedTripDebuggerID::spawn(self.rough_source, self.rough_destination, world);
                }
            }
        }

        if let Some(listener) = self.listener {
            listener.trip_result(
                self.id,
                result,
                self.rough_source,
                self.rough_destination,
                world,
            );
        }

        Fate::Die
    }
}

impl LocationRequester for Trip {
    fn location_resolved(
        &mut self,
        rough_location: RoughLocationID,
        location: Option<PreciseLocation>,
        instant: Instant,
        world: &mut World,
    ) {
        if let Some(precise) = location {
            if rough_location == self.rough_source {
                self.source = Some(precise);

                if self.rough_source == self.rough_destination {
                    self.destination = Some(precise);
                } else {
                    self.rough_destination.resolve_as_location(
                        self.id_as(),
                        self.rough_destination,
                        instant,
                        world,
                    );
                }
            } else if rough_location == self.rough_destination {
                self.destination = Some(precise);
            } else {
                unreachable!();
            }

            self.begin_when_resolved(world);
        } else {
            debug(
                LOG_T,
                format!(
                    "{:?} is not a source/destination yet",
                    rough_location.as_raw()
                ),
                self.id(),
                world,
            );
            self.id.finish(
                TripResult {
                    location_now: Some(self.rough_source),
                    fate: TripFate::SourceOrDestinationNotResolvable,
                },
                world,
            );
        }
    }
}

impl PositionRequester for Trip{
    fn position_resolved(&mut self,rough_location:RoughLocationID,position:P2,world:&mut World){
        if rough_location==self.rough_destination && position.x.is_finite()&&position.y.is_finite(){
            self.destination_position=Some(position);self.begin_when_resolved(world);
        }
    }
}
impl DistanceRequester for Trip{
    fn on_distance(&mut self,distance:Option<f32>,world:&mut World){
        if self.phase!=ParkingPhase::Quoting{return;}
        if let Some(plan)=self.parking_plan{
            if distance.map(|d|d.is_finite()&&d>=0.0).unwrap_or(false){self.start_owned_injection(plan,world);}
            else if matches!(plan,ParkingPlan::Park(_))&&!self.attempted_fallback{
                self.attempted_fallback=true;self.parking_plan=None;
                ParkingDirectoryID::local_first(world).cancel_plan(plan,world);
                self.request_parking(false,world);
            }else{self.id.finish(TripResult{location_now:Some(self.rough_source),fate:TripFate::NoRoute},world);}
        }
    }
}

use cb_time::actors::{TimeID, Sleeper, SleeperID};
use cb_time::units::Ticks;
use super::super::microtraffic::{LaneLikeID, LaneCar, Obstacle};

pub trait TripListener {
    fn trip_created(&mut self, trip: TripID, world: &mut World);
    fn trip_result(
        &mut self,
        trip: TripID,
        result: TripResult,
        rough_source: RoughLocationID,
        rough_destination: RoughLocationID,
        world: &mut World,
    );
}

#[derive(Compact, Clone)]
pub struct TripCreator {
    id: TripCreatorID,
    time: TimeID,
    lanes: CVec<LaneID>,
}

impl TripCreator {
    pub fn spawn(id: TripCreatorID, time: TimeID, _: &mut World) -> TripCreator {
        TripCreator {
            id,
            time,
            lanes: CVec::new(),
        }
    }

    pub fn add_lane_for_trip(&mut self, lane_id: LaneID, world: &mut World) {
        self.lanes.push(lane_id);

        if self.lanes.len() > 1 {
            self.time.wake_up_in(Ticks(50), self.id_as(), world);
        }
    }
}

use rand::Rng;

impl Sleeper for TripCreator {
    fn wake(&mut self, current_instant: Instant, world: &mut World) {
        ::rand::thread_rng().shuffle(&mut self.lanes);

        for mut pair in &self.lanes.iter().chunks(2) {
            if let (Some(source), Some(dest)) = (pair.next(), pair.next()) {
                TripID::spawn(
                    (*source).into(),
                    (*dest).into(),
                    None,
                    None,
                    current_instant,
                    world,
                );
            }
        }

        self.lanes = CVec::new();
    }
}

pub const DEBUG_MANUALLY_SPAWN_CARS: bool = false;

impl Lane {
    pub fn manually_spawn_car_add_lane(&self, world: &mut World) {
        if !self.connectivity.on_intersection {
            // TODO: ugly/wrong
            TripCreatorID::local_first(world).add_lane_for_trip(self.id, world);
        }
    }
}

use super::{PositionRequester, PositionRequesterID};
use descartes::{P2};

#[derive(Compact, Clone)]
pub struct FailedTripDebugger {
    id: FailedTripDebuggerID,
    rough_source: RoughLocationID,
    source_position: Option<P2>,
    rough_destination: RoughLocationID,
    destination_position: Option<P2>,
}

impl FailedTripDebugger {
    pub fn spawn(
        id: FailedTripDebuggerID,
        rough_source: RoughLocationID,
        rough_destination: RoughLocationID,
        world: &mut World,
    ) -> Self {
        rough_source.resolve_as_position(id.into(), rough_source, world);
        rough_destination.resolve_as_position(id.into(), rough_destination, world);
        FailedTripDebugger {
            id,
            rough_source,
            source_position: None,
            rough_destination,
            destination_position: None,
        }
    }

    pub fn done(&mut self, _: &mut World) -> ::kay::Fate {
        ::kay::Fate::Die
    }
}

impl PositionRequester for FailedTripDebugger {
    fn position_resolved(
        &mut self,
        rough_location: RoughLocationID,
        position: P2,
        world: &mut World,
    ) {
        if rough_location == self.rough_source {
            self.source_position = Some(position);
        } else {
            self.destination_position = Some(position);
        }

        if let (Some(_source_position), Some(_destination_position)) =
            (self.source_position, self.destination_position)
        {
            // TODO: render this again
            self.id.done(world);
        }
    }
}

pub fn setup(system: &mut ActorSystem) {
    system.register::<Trip>();
    system.register::<TripCreator>();
    system.register::<FailedTripDebugger>();
    auto_setup(system);
}

pub fn spawn(world: &mut World, time: TimeID) {
    TripCreatorID::spawn(time, world);
}

mod kay_auto;
pub use self::kay_auto::*;
