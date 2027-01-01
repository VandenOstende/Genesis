//! UNREGISTERED native roundabout port-envelope adapter contract. These are
//! concrete existing Citybound types and hook signatures; no actor setup,
//! schema change, actual grant service or ordinary traffic change is activated.
use cb_planning::{GestureID,StepID,PrototypeID};
use cb_planning::plan_manager::ProjectID;
use cb_time::units::Instant;
use compact::CVec;
use kay::World;
use ::parking_occupancy::VehicleID;
use super::lane::{Lane,LaneID};
use super::microtraffic::LaneCar;
use super::pathfinding::trip::TripID;
use super::transport_planning::roundabout_native_geometry::{NativeRoundaboutGeometry,RoundaboutRole};
use super::super::planning::CBConstructionID;

#[derive(Copy,Clone,Debug,Eq,PartialEq)]
pub struct NativeRoundaboutGeneration{pub gesture:GestureID,pub step:StepID,pub serial:u64}
#[derive(Copy,Clone,Debug,Eq,PartialEq)]
pub struct NativeBoundLane{pub actor:LaneID,pub prototype:PrototypeID,pub generation:NativeRoundaboutGeneration,pub role:RoundaboutRole}
// Base native actor identity only; actual role/generation must additionally match registered native role metadata.
impl NativeBoundLane{pub fn matches(&self,lane:&Lane)->bool{self.actor==lane.id&&self.prototype==lane.construction.grade.prototype}}
#[derive(Copy,Clone,Debug,Eq,PartialEq)]
pub struct NativeCarIdentity{pub trip:TripID,pub vehicle:Option<VehicleID>}
impl NativeCarIdentity{pub fn of(car:&LaneCar)->Self{Self{trip:car.trip,vehicle:car.vehicle}}}
#[derive(Copy,Clone,Debug,Eq,PartialEq)]
pub enum NativeMovement{RingContinue,RingExit,Entry}
#[derive(Copy,Clone,Debug)]
pub struct NativePortBounds{
    pub ring_hold_front:f32,pub ring_first_conflict:f32,pub ring_approach_length:f32,
    pub entry_hold_front:f32,pub entry_first_conflict:f32,pub inbound_length:f32,
    pub departure_last_conflict:f32,pub departure_rear_clear:f32,pub departure_length:f32,
    pub outbound_last_conflict:f32,pub outbound_rear_clear:f32,pub outbound_length:f32,
    pub verified_max_car_length:f32,pub headway:f32,
}
/// Derive hold and rear-clear locations from measured actual native 4.5m-band
/// station intervals, not a decorative sign or merge endpoint coordinate.
/// `verified_max_car_length` must be checked against current native vehicle
/// representation; unknown length/unsupported vehicle is not admitted.
pub fn derive_bounds(shape:&NativeRoundaboutGeometry<PrototypeID>,port:u8,verified_max_car_length:f32,headway:f32)->Option<NativePortBounds>{
    use self::RoundaboutRole::*;
    if port>=4||!verified_max_car_length.is_finite()||verified_max_car_length<=0.||!headway.is_finite()||headway<=0.{return None;}
    let length=|role|shape.lanes.iter().find(|l|l.role==role).map(|l|l.path.length());
    let range=|role:RoundaboutRole|shape.same_port_conflicts.iter().filter_map(|c|if c.a==role{Some(c.station_a)}else if c.b==role{Some(c.station_b)}else{None}).collect::<Vec<_>>();
    let ring_len=length(ExitApproach(port))?;let in_len=length(In(port))?;let departure_len=length(EnterDeparture(port))?;let out_len=length(Out(port))?;
    // EntryConnector first conflict can start at station 0; therefore hold on In
    // before its entire connector. Ring exit/continue hold on ExitApproach.
    let first=|role,len:f32|range(role).iter().fold(len,|a,s|a.min(s[0]));
    let last=|role|range(role).iter().fold(0.0f32,|a,s|a.max(s[1]));
    let ring_first=first(ExitApproach(port),ring_len);let entry_first=first(In(port),in_len);
    let departure_last=last(EnterDeparture(port));let out_last=last(Out(port));
    let ring_hold=ring_first-2.;let entry_hold=entry_first-2.;let departure_clear=departure_last+0.5;let out_clear=out_last+0.5;
    if ring_hold<verified_max_car_length+headway||entry_hold<verified_max_car_length+headway||departure_clear+verified_max_car_length+headway>departure_len||out_clear+verified_max_car_length+headway>out_len{return None;}
    Some(NativePortBounds{ring_hold_front:ring_hold,ring_first_conflict:ring_first,ring_approach_length:ring_len,entry_hold_front:entry_hold,entry_first_conflict:entry_first,inbound_length:in_len,departure_last_conflict:departure_last,departure_rear_clear:departure_clear,departure_length:departure_len,outbound_last_conflict:out_last,outbound_rear_clear:out_clear,outbound_length:out_len,verified_max_car_length,headway})
}
#[derive(Copy,Clone,Debug)]
pub struct NativeKinematics{pub center:f32,pub front:f32,pub rear:f32,pub length:f32,pub speed:f32}
/// LaneCar currently stores center station and velocity, not length. Supply a
/// verified actual bounded vehicle length; never assign an invented smaller
/// length to make a rear-clear/receiving capacity predicate pass.
pub fn kinematics(car:&LaneCar,length:f32,bounds:&NativePortBounds)->Option<NativeKinematics>{
    let center=*car.as_obstacle.position;let speed=car.as_obstacle.velocity;
    if !length.is_finite()||length<=0.||length>bounds.verified_max_car_length||!center.is_finite()||!speed.is_finite()||speed<0.{return None;}
    Some(NativeKinematics{center,front:center+length/2.,rear:center-length/2.,length,speed})
}
#[derive(Copy,Clone,Debug,Eq,PartialEq)]
pub struct NativePortToken{
    pub generation:NativeRoundaboutGeneration,pub port:u8,pub serial:u64,pub epoch:usize,
    pub car:NativeCarIdentity,pub movement:NativeMovement,pub exact_path:[NativeBoundLane;3],
}
impl NativePortToken{
    pub fn validates(&self)->bool{
        use self::RoundaboutRole::*;let p=self.port;if p>=4||self.serial==0||self.generation.serial==0{return false;}
        let roles=match self.movement{NativeMovement::RingContinue=>[ExitApproach(p),BetweenExitEntry(p),EnterDeparture(p)],NativeMovement::RingExit=>[ExitApproach(p),ExitConnector(p),Out(p)],NativeMovement::Entry=>[In(p),EntryConnector(p),EnterDeparture(p)]};
        let lanes=&self.exact_path;lanes.iter().zip(roles.iter()).all(|(lane,role)|lane.generation==self.generation&&lane.role==*role)&&lanes[0].actor!=lanes[1].actor&&lanes[0].actor!=lanes[2].actor&&lanes[1].actor!=lanes[2].actor&&lanes[0].prototype!=lanes[1].prototype&&lanes[0].prototype!=lanes[2].prototype&&lanes[1].prototype!=lanes[2].prototype
    }
}
#[derive(Copy,Clone,Debug,Eq,PartialEq)]
pub struct NativeTransferKey{pub token:NativePortToken,pub leg:u8,pub from:NativeBoundLane,pub to:NativeBoundLane}
impl NativeTransferKey{
    pub fn validates(&self)->bool{let leg=self.leg as usize;self.token.validates()&&leg<2&&self.from==self.token.exact_path[leg]&&self.to==self.token.exact_path[leg+1]&&self.from.generation==self.token.generation&&self.to.generation==self.token.generation}
}
/// Persistent identity while resident *between* port claims. A real Entry
/// completion creates it; RingContinue advances exact next port after rear
/// clearance; RingExit removes it. No arbitrary ring injection/owner change.
#[derive(Copy,Clone,Debug,Eq,PartialEq)]
pub struct NativeRingResident{pub generation:NativeRoundaboutGeneration,pub car:NativeCarIdentity,pub next_port:u8,pub last_departure:NativeBoundLane}
#[derive(Copy,Clone,Debug)]
pub struct NativePortRequest{pub car:NativeCarIdentity,pub movement:NativeMovement,pub exact_path:[NativeBoundLane;3],pub front_station:f32,pub vehicle_length:f32}
/// Real authoritative lane snapshot, including source head and conflict range.
/// Gate actor must collect complete, same-epoch snapshots for every bound lane
/// plus upstream circulating horizon and actual downstream receiving capacity.
#[derive(Compact,Clone)]
pub struct NativeLaneEpochSample{
    pub lane:NativeBoundLane,pub epoch:usize,pub head:Option<NativePortRequest>,
    pub actual_cars:CVec<NativeCarIdentity>,pub reserved_transfer_keys:CVec<NativeTransferKey>,
    pub earliest_rear:f32,pub receiving_capacity_known:bool,pub receiving_gap_sufficient:bool,
}
#[derive(Copy,Clone,Debug)]
pub enum HardGateDecision{
    /// Existing logic only when neither relevant endpoint is bound to this ring.
    Unrelated,
    /// Hold front before actual conflict; no native transfer or source removal.
    Wait{hold_front_station:f32},
    /// Exact coordinator-committed token, not green/yellow/timing state.
    EnterEnvelope(NativePortToken),
    /// Actual native role-specific handoff preparation; source still owns car.
    Prepare(NativeTransferKey),
}
#[derive(Copy,Clone,Debug,Eq,PartialEq)]
pub enum DurableTransferPhase{Prepared,Escrowed,Accepted}
/// Compact-persisted native payload journal draft. `LaneCar` is the actual
/// native payload (trip, owner, route/destination, obstacle, position, velocity).
/// Source journal must persist the escrow payload AND exact removal receipt
/// together; destination must persist exact insertion+accept receipt together.
/// A coordinator message alone is not proof of source removal or target insert.
#[derive(Compact,Clone)]
pub struct NativeEscrowJournal{
    pub transfer:NativeTransferKey,pub phase:DurableTransferPhase,pub payload:CVec<LaneCar>,
    pub source_removed:bool,pub destination_inserted:bool,
}
impl NativeEscrowJournal{
    pub fn exact_payload(&self)->Option<&LaneCar>{
        let consistent=match self.phase{
            DurableTransferPhase::Prepared=>!self.source_removed&&!self.destination_inserted,
            DurableTransferPhase::Escrowed=>self.source_removed&&!self.destination_inserted,
            DurableTransferPhase::Accepted=>self.source_removed&&self.destination_inserted,
        };
        if !consistent||self.payload.len()!=1||!self.transfer.validates(){return None;}let p=&self.payload[0];if NativeCarIdentity::of(p)!=self.transfer.token.car{None}else{Some(p)}}
}
#[derive(Copy,Clone,Debug,Eq,PartialEq)]
pub struct NativeRoundaboutEditLock{pub generation:NativeRoundaboutGeneration,pub project:ProjectID,pub serial:u64,pub epoch:usize}
/// Future native actor/runtime integration contract. Nothing implements or
/// registers this trait today. `None`/unknown must deny, not fall back ordinary.
/// Existing Kay async actor messages require durable ACK/retry and coherent
/// same-epoch occupancy barrier. All decisions use real native LaneCar identity.
pub trait NativePortEnvelopeHooks{
    // Hook Lane::Temporal::tick before integrating a bound source vehicle past
    // hold station, and BEFORE existing Interaction::Next transfer/removal loop.
    fn before_conflict(&mut self,lane:&Lane,car:&LaneCar,binding:NativeBoundLane,instant:Instant,world:&mut World)->HardGateDecision;
    // Hook at every role-controlled Next transfer. Revalidate exact committed
    // token, role path, target actor generation and reserved receiving space.
    fn prepare_target(&mut self,destination:&mut Lane,key:NativeTransferKey,car:&LaneCar,instant:Instant,world:&mut World)->bool;
    // Validate protected target ingress as well as source egress. Never allow
    // a generic direct trip spawn onto protected ring/connector geometry.
    // External ordinary seam ingress to In / egress from Out require exact
    // native binding; internal transfer requires committed exact key.
    fn authorize_bound_ingress(&mut self,target:&Lane,source:Option<LaneID>,car:&LaneCar,key:Option<NativeTransferKey>,instant:Instant,world:&mut World)->bool;
    // Hook source removal only after durable exact payload escrow. Cannot use
    // generic LaneLike::add_car after removal, since that can finish NoRoute.
    fn journal_source_removal(&mut self,source:&mut Lane,key:NativeTransferKey,instant:Instant,world:&mut World)->Option<NativeEscrowJournal>;
    // Hook destination insertion+durable receipt exactly once, route already
    // validated/reserved. Stale/duplicate receipt must not insert duplicate car.
    fn accept_reserved_transfer(&mut self,destination:&mut Lane,journal:&NativeEscrowJournal,instant:Instant,world:&mut World)->bool;
    // Physical release only at actual rear-clear station on exact final native
    // receiving lane, not elapsed time, front crossing or generic trip Success.
    fn report_rear_clear(&mut self,lane:&Lane,car:&LaneCar,token:NativePortToken,physical:NativeKinematics,instant:Instant,world:&mut World)->bool;
    // Durable coordinator+native source/target journals, all four ports in
    // single fresh epoch. Unknown/native owner mismatch leaves entire ring closed.
    fn reconcile_after_restore(&mut self,generation:NativeRoundaboutGeneration,actual_residents:&CVec<NativeRingResident>,instant:Instant,world:&mut World)->bool;
    // Composite PlanManager permission with parking+active guards. Busy rejects
    // WITHOUT closing ring. Only whole-ring empty lock permits Construction.
    fn try_lock_native_edit(&mut self,project:ProjectID,generation:NativeRoundaboutGeneration,instant:Instant,world:&mut World)->Option<NativeRoundaboutEditLock>;
    // Actual native destruction+route invalidation acknowledgements; terminal
    // generation tombstone cannot be reopened by old grants or stale callbacks.
    fn finish_native_demolition(&mut self,lock:NativeRoundaboutEditLock,construction:CBConstructionID,instant:Instant,world:&mut World)->bool;
}

#[cfg(test)]
mod native_port_tests {
    use super::*;
    use transport::transport_planning::roundabout_native_binding_draft::{
        prepare_native_roundabout_plan,native_plan_tests::fixture};
    use transport::microtraffic::Obstacle;
    use transport::pathfinding::{Location,LinkID,PreciseLocation};
    use transport::pathfinding::trip::Trip;
    use transport::trip_owner::TripOwner;
    use economy::households::{HouseholdID,MemberIdx};
    use economy::households::household_kinds::family::Family;
    use kay::{ActorSystem,Networking,Tuning,TypedID};
    use ordered_float::OrderedFloat;

    // Current game has a single 4.0m physical-model car and a 4.5m rendered
    // mesh. Conservatively bound both by 4.5m; larger future types must reject.
    const MAX_CURRENT_CAR:f32=4.5;
    const MIN_SPACING:f32=4.0;

    #[test]
    fn actual_planner_envelopes_fit_current_native_car_and_headway() {
        for (r,angle) in [(30.,0.),(37.,0.28),(45.,0.75)] {
            let (h,i)=fixture(true,r,angle);
            let plan=prepare_native_roundabout_plan(&h,&i,GestureID::new(),h.latest_step_id(),&[]).unwrap();
            for p in 0..4 {
                let b=derive_bounds(&plan.roundabout.shape,p,MAX_CURRENT_CAR,MIN_SPACING).unwrap();
                assert!(b.ring_hold_front>=MAX_CURRENT_CAR+MIN_SPACING);
                assert!(b.entry_hold_front>=MAX_CURRENT_CAR+MIN_SPACING);
                assert!(b.ring_hold_front<b.ring_first_conflict);
                assert!(b.entry_hold_front<b.entry_first_conflict);
                assert!(b.departure_rear_clear+MAX_CURRENT_CAR+MIN_SPACING<=b.departure_length);
                assert!(b.outbound_rear_clear+MAX_CURRENT_CAR+MIN_SPACING<=b.outbound_length);
                assert!(derive_bounds(&plan.roundabout.shape,p,20.,MIN_SPACING).is_none());
            }
        }
        // Verify the exact currently rendered single mesh has this size. A
        // change to renderer or physical-model car must re-evaluate gate bounds.
        let mesh=include_str!("../../../cb_browser_ui/src/transport_browser/carMesh.js");
        let body=mesh.split("new Float32Array([").nth(1).unwrap().split("])").next().unwrap();
        let coords:Vec<f32>=body.lines().map(|line|line.split("//").next().unwrap())
            .flat_map(|line|line.split(',')).filter_map(|s|s.trim().parse().ok()).collect();
        assert_eq!(coords.len(),48);
        let x_min=coords.iter().step_by(3).copied().fold(f32::INFINITY,f32::min);
        let x_max=coords.iter().step_by(3).copied().fold(f32::NEG_INFINITY,f32::max);
        assert_eq!(x_max-x_min,MAX_CURRENT_CAR);
        assert!(include_str!("microtraffic/intelligent_acceleration.rs").contains("let car_length = 4.0;"));
        assert!(include_str!("microtraffic/intelligent_acceleration.rs").contains("let minimum_spacing = 4.0;"));
    }

    #[test]
    fn native_token_exact_path_and_owned_payload_fail_closed() {
        let (h,i)=fixture(true,37.0,0.28);
        let g=GestureID::new();let step=h.latest_step_id();
        let plan=prepare_native_roundabout_plan(&h,&i,g,step,&[]).unwrap();
        let generation=NativeRoundaboutGeneration{gesture:g,step,serial:1};
        let mut system=ActorSystem::new(Networking::new(0,vec!["127.0.0.1:0".into()],500_000,2,1),
            Tuning{instance_chunk_size:64*1024,instance_entry_chunk_size:64*1024,
                   instance_versions_chunk_size:64*1024,instance_free_chunk_size:64*1024,
                   inbox_queue_chunk_size:64*1024});
        system.register::<Lane>();system.register::<Trip>();system.register::<Family>();
        let mut world=system.world();
        let mut bind=|role| NativeBoundLane{actor:LaneID::from_raw(world.allocate_instance_id::<Lane>()),
            prototype:plan.roundabout.shape.lanes.iter().find(|l|l.role==role).unwrap().id,
            generation,role};
        let exact_path=[bind(RoundaboutRole::In(0)),bind(RoundaboutRole::EntryConnector(0)),
                        bind(RoundaboutRole::EnterDeparture(0))];
        let trip=TripID::from_raw(world.allocate_instance_id::<Trip>());
        let household=HouseholdID::from_raw(world.allocate_instance_id::<Family>());
        let vehicle=VehicleID(TripOwner{household,member:MemberIdx::new(2)});
        let destination=LinkID::from_raw(exact_path[2].actor.as_raw());
        let car=LaneCar{trip,vehicle:Some(vehicle),as_obstacle:Obstacle{position:OrderedFloat(9.0),
                velocity:1.0,max_velocity:5.0},acceleration:0.1,
            destination:PreciseLocation{location:Location{landmark:destination,link:destination},offset:11.0},
            next_hop_interaction:Some(0)};
        let token=NativePortToken{generation,port:0,serial:1,epoch:120,car:NativeCarIdentity::of(&car),movement:NativeMovement::Entry,exact_path};
        assert!(token.validates());
        let mut wrong=token;wrong.generation.serial=2;assert!(!wrong.validates());
        let mut wrong=token;wrong.exact_path[1].role=RoundaboutRole::ExitConnector(0);assert!(!wrong.validates());
        let mut wrong=token;wrong.exact_path[1].actor=wrong.exact_path[0].actor;assert!(!wrong.validates());
        let key=NativeTransferKey{token,leg:0,from:exact_path[0],to:exact_path[1]};
        assert!(key.validates());
        let mut wrong=key;wrong.leg=1;assert!(!wrong.validates());
        let mut journal=NativeEscrowJournal{transfer:key,phase:DurableTransferPhase::Escrowed,payload:vec![car].into(),
            source_removed:true,destination_inserted:false};
        let p=journal.exact_payload().unwrap();
        assert_eq!(p.trip,car.trip);assert_eq!(p.vehicle,car.vehicle);assert_eq!(p.destination,car.destination);
        assert_eq!(*p.position,9.0);
        journal.destination_inserted=true;assert!(journal.exact_payload().is_none());
        journal.destination_inserted=false;
        journal.payload[0].vehicle=Some(VehicleID(TripOwner{household,member:MemberIdx::new(3)}));
        assert!(journal.exact_payload().is_none());
        journal.payload[0]=car;
        journal.payload.push(car);assert!(journal.exact_payload().is_none());
        let b=derive_bounds(&plan.roundabout.shape,0,MAX_CURRENT_CAR,MIN_SPACING).unwrap();
        let k=kinematics(&car,MAX_CURRENT_CAR,&b).unwrap();
        assert_eq!(k.front,11.25);assert_eq!(k.rear,6.75);
        assert!(kinematics(&car,MAX_CURRENT_CAR+0.01,&b).is_none());
    }
}

