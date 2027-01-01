use compact::CVec;
use kay::{ActorSystem, World, Actor, Fate, TypedID};
use descartes::{P2, LinePath};
use cb_planning::{GestureID, Prototype, PrototypeID};
use cb_planning::plan_manager::ProjectID;
use cb_time::units::Instant;
use cb_planning::construction::{Constructable,ConstructableID};
use planning::{CBConstructionID, CBPrototypeKind, CBPlanManagerID};
use parking::{ParkingPrototype, ParkingBay};
pub use transport::trip_owner::TripOwner;
use transport::lane::LaneID;
use transport::pathfinding::{Location, PreciseLocation, RoughLocationID};
use transport::pathfinding::trip::TripID;
use transport::ui::TransportUIID;
use transport::active_mobility::{ActiveMobilityID,ActiveGeometryKey,ActiveGeometryData};

/// One car identity per actual household member, including actor generation.
/// Debug/manual trips have no owner and never participate in parking.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct VehicleID(pub TripOwner);

#[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct BayID { pub site: GestureID, pub generation: u32, pub index: u16 }

#[derive(Copy, Clone, PartialEq, Debug)]
pub struct ParkingTicket {
    pub token: u64,
    pub bay: BayID,
    pub owner: TripOwner,
    pub vehicle: VehicleID,
    pub trip: TripID,
    pub source: PreciseLocation,
    pub access: PreciseLocation,
    pub logical_destination: RoughLocationID,
}

/// A tracked vehicle can depart to an ordinary (legacy door) destination
/// if no physical parking is available there. It never teleports out of
/// a previous bay and never contributes fictional parking occupancy.
#[derive(Copy,Clone,PartialEq,Debug)]
pub struct DepartureTicket {
    pub token:u64, pub owner:TripOwner, pub vehicle:VehicleID, pub trip:TripID,
    pub source:PreciseLocation, pub destination:PreciseLocation,
    pub logical_destination:RoughLocationID, pub previous:Option<BayID>,
}
#[derive(Copy,Clone,PartialEq,Debug)]
pub enum ParkingPlan { Park(ParkingTicket), Door(DepartureTicket) }
impl ParkingPlan {
    pub fn source(self)->PreciseLocation{match self{ParkingPlan::Park(t)=>t.source,ParkingPlan::Door(t)=>t.source}}
    pub fn destination(self)->PreciseLocation{match self{ParkingPlan::Park(t)=>t.access,ParkingPlan::Door(t)=>t.destination}}
    pub fn vehicle(self)->VehicleID{match self{ParkingPlan::Park(t)=>t.vehicle,ParkingPlan::Door(t)=>t.vehicle}}
    pub fn trip(self)->TripID{match self{ParkingPlan::Park(t)=>t.trip,ParkingPlan::Door(t)=>t.trip}}
}
#[derive(Copy,Clone,PartialEq,Debug)]
pub enum ParkingChoice { Plan(ParkingPlan), Legacy, Denied }
#[derive(Copy,Clone,Debug)]
struct Departure { ticket:DepartureTicket, injected:bool, fetched:bool }

#[derive(Copy, Clone, PartialEq, Debug)]
pub enum BayState { Free, Reserved(ParkingTicket), Occupied { vehicle: VehicleID, destination: RoughLocationID } }
#[derive(Compact, Clone, Debug)]
pub struct BaySlot { pub id: BayID, pub geometry: ParkingBay, pub state: BayState }

#[derive(Copy, Clone, PartialEq, Debug)]
pub enum VehicleLocation { AtLogical(RoughLocationID), Moving(TripID), Parked(BayID), Unavailable }
#[derive(Copy, Clone, Debug)]
pub struct VehicleRecord { pub vehicle: VehicleID, pub location: VehicleLocation }

#[derive(Copy, Clone, Debug)]
struct Reservation {
    ticket: ParkingTicket,
    previous: Option<BayID>,
    injected: bool,
    /// The car starts at the member instead of at its previous bay.
    fetched: bool,
}

#[derive(Compact, Clone, Debug)]
pub struct FacilityRecord {
    pub key: GestureID,
    pub generation: u32,
    pub geometry: ParkingPrototype,
    pub slots: CVec<BaySlot>,
    pub access: Option<PreciseLocation>,
    // Retired geometry never accepts new reservations, but an occupied
    // vehicle is not silently deleted. Real demolition policy is a later
    // admission gate before occupancy is enabled in gameplay.
    pub retired: bool,
    pub blocked_geometry_change: bool,
}

#[derive(Compact, Clone)]
pub struct LaneRecord {
    pub lane: LaneID,
    pub path: LinePath,
    pub location: Option<Location>,
}

/// Exact target of an approved native geometry edit. A queued construction
/// of the previous prototype cannot clear the lock for its replacement.
#[derive(Copy,Clone,Debug,PartialEq,Eq)]
pub struct ParkingEdit{pub key:GestureID,pub target:Option<PrototypeID>}

/// Pure, compact/persistable state machine owned by the native directory
/// actor. No invented vehicles or timer-driven occupancy.
#[derive(Compact, Clone)]
pub struct ParkingBook {
    pub facilities: CVec<FacilityRecord>,
    pub lanes: CVec<LaneRecord>,
    pub vehicles: CVec<VehicleRecord>,
    reservations: CVec<Reservation>,
    departures: CVec<Departure>,
    invalidated: CVec<ParkingPlan>,
    next_token: u64,
    edit_locks:CVec<ParkingEdit>,
}

impl ParkingBook {
    pub fn new() -> Self {
        Self{facilities:CVec::new(),lanes:CVec::new(),vehicles:CVec::new(),reservations:CVec::new(),departures:CVec::new(),invalidated:CVec::new(),next_token:1,edit_locks:CVec::new()}
    }
    pub fn guard_edits(&mut self,edits:&[ParkingEdit])->bool{
        if edits.iter().any(|e|self.edit_locks.iter().any(|l|l.key==e.key)||self.site_index(e.key).map(|i|self.facilities[i].slots.iter().any(|s|s.state!=BayState::Free)).unwrap_or(false)){return false;}
        self.edit_locks.extend(edits.iter().cloned());true
    }
    pub fn complete_edit(&mut self,key:GestureID,target:Option<PrototypeID>){self.edit_locks.retain(|e|e.key!=key||e.target!=target);}
    fn site_index(&self,key:GestureID)->Option<usize>{self.facilities.iter().position(|f|f.key==key)}
    fn vehicle_index(&self,owner:TripOwner)->Option<usize>{self.vehicles.iter().position(|v|v.vehicle.0==owner)}
    fn reservation_index(&self,ticket:ParkingTicket)->Option<usize>{
        self.reservations.iter().position(|r|r.ticket==ticket)
    }
    fn slot(&self,id:BayID)->Option<&BaySlot>{
        let f=&self.facilities[self.site_index(id.site)?];
        if f.generation!=id.generation{return None;}
        f.slots.get(id.index as usize).filter(|s|s.id==id)
    }
    fn slot_mut(&mut self,id:BayID)->Option<&mut BaySlot>{
        let index=self.site_index(id.site)?;
        let f=&mut self.facilities[index];
        if f.generation!=id.generation{return None;}
        f.slots.get_mut(id.index as usize).filter(|s|s.id==id)
    }
    fn slot_layout(key:GestureID,generation:u32,layout:&ParkingPrototype)->CVec<BaySlot>{
        layout.bays.iter().enumerate().map(|(i,b)|BaySlot{id:BayID{site:key,generation,index:i as u16},geometry:b.clone(),state:BayState::Free}).collect()
    }
    pub fn register_site(&mut self,key:GestureID,geometry:ParkingPrototype){
        if let Some(i)=self.site_index(key){
            let existing=&mut self.facilities[i];
            let same=existing.slots.len()==geometry.bays.len()&&existing.slots.iter().zip(geometry.bays.iter()).all(|(a,b)|a.geometry.corners==b.corners);
            if same {
                existing.geometry=geometry;
                existing.retired=false;
                existing.blocked_geometry_change=false;
            }else if existing.slots.iter().all(|s|s.state==BayState::Free){
                existing.generation=existing.generation.checked_add(1).expect("Parking generation exhausted");
                existing.slots=Self::slot_layout(key,existing.generation,&geometry);
                existing.geometry=geometry;
                existing.retired=false;
                existing.blocked_geometry_change=false;
            }else{
                // Preserve occupied geometry and prohibit new reservations
                // until a native edit/evacuation policy handles this case.
                existing.blocked_geometry_change=true;
            }
        }else{
            self.facilities.push(FacilityRecord{key,generation:1,slots:Self::slot_layout(key,1,&geometry),
                geometry,access:None,retired:false,blocked_geometry_change:false});
        }
        self.recompute_access();
    }
    /// Empty facilities disappear. Busy retired facilities remain as
    /// unavailable records with their real vehicle identity intact.
    pub fn retire_site(&mut self,key:GestureID){
        if let Some(i)=self.site_index(key){
            self.facilities[i].retired=true;
            self.facilities[i].access=None;
            self.cancel_invalidated();
            if self.facilities[i].slots.iter().all(|s|s.state==BayState::Free){self.facilities.remove(i);}
        }
    }
    /// Actual non-intersection lane created by native construction.
    pub fn register_lane(&mut self,lane:LaneID,path:LinePath,location:Option<Location>){
        if let Some(i)=self.lanes.iter().position(|l|l.lane==lane){self.lanes[i]=LaneRecord{lane,path,location};}
        else {self.lanes.push(LaneRecord{lane,path,location});}
        if !self.facilities.is_empty(){self.recompute_access();}
    }
    pub fn update_lane_location(&mut self,lane:LaneID,location:Option<Location>){
        if let Some(i)=self.lanes.iter().position(|l|l.lane==lane){
            if self.lanes[i].location!=location{self.lanes[i].location=location;self.recompute_access();}
        }
    }
    pub fn remove_lane(&mut self,lane:LaneID){
        self.lanes.retain(|l|l.lane!=lane);
        self.recompute_access();
    }
    fn resolve_access(lanes:&[LaneRecord],facility:&FacilityRecord)->Option<PreciseLocation>{
        if facility.retired||facility.blocked_geometry_change||!facility.geometry.connected{return None;}
        let p=facility.geometry.access_point?;
        // Parking apron touches only the visible edge. Bind to a real
        // normal lane centerline, not a road prototype, switch or junction.
        lanes.iter().filter_map(|l|{
            let location=l.location?;
            if location.link.as_raw()!=l.lane.as_raw(){return None;}
            let (offset,projected)=l.path.project_with_max_distance(p,0.5,::dimensions::LANE_WIDTH/2.0+0.4)?;
            if offset<2.0||offset>l.path.length()-2.0{return None;}
            let d=(projected-p).norm();
            Some((d,l.lane,PreciseLocation{location,offset}))
        }).min_by(|a,b|{
            let x=a.1.as_raw();let y=b.1.as_raw();
            a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(
                (x.machine.0,x.type_id.as_u16(),x.instance_id,x.version).cmp(&(y.machine.0,y.type_id.as_u16(),y.instance_id,y.version)))
        }).map(|(_,_,access)|access)
    }
    fn recompute_access(&mut self){
        for facility in &mut self.facilities{
            facility.access=Self::resolve_access(&self.lanes,facility);
        }
        self.cancel_invalidated();
    }
    fn cancel_invalidated(&mut self){
        let obsolete=self.reservations.iter().filter(|r| {
            self.site_index(r.ticket.bay.site).and_then(|i|self.facilities[i].access)!=Some(r.ticket.access)
                || (!r.injected && !r.fetched && r.previous.map(|b|self.site_index(b.site).and_then(|i|self.facilities[i].access)!=Some(r.ticket.source)).unwrap_or(false))
        }).map(|r|r.ticket).collect::<Vec<_>>();
        for ticket in obsolete{if self.fail(ticket){self.invalidated.push(ParkingPlan::Park(ticket));}}
        let departed=self.departures.iter().filter(|d|!d.injected&&!d.fetched&&d.ticket.previous.map(|b|self.site_index(b.site).and_then(|i|self.facilities[i].access)!=Some(d.ticket.source)).unwrap_or(false)).map(|d|d.ticket).collect::<Vec<_>>();
        for ticket in departed{if self.fail_door(ticket){self.invalidated.push(ParkingPlan::Door(ticket));}}
    }

    /// Where a member's car starts its next trip: (source, bay it leaves,
    /// fetched). A car that is not at the member (left behind by a walk, or
    /// taken off the road after a failed trip) is fetched, otherwise that
    /// member could never drive again. Its old bay is still only released
    /// once the car is really on the road.
    fn car_start(&self,owner:TripOwner,logical_source:RoughLocationID,source:PreciseLocation)->Option<(PreciseLocation,Option<BayID>,bool)>{
        match self.vehicle_index(owner).map(|v|self.vehicles[v].location){
            None|Some(VehicleLocation::AtLogical(_))|Some(VehicleLocation::Unavailable)=>Some((source,None,false)),
            Some(VehicleLocation::Moving(_))=>None,
            Some(VehicleLocation::Parked(bay))=>match self.slot(bay)?.state{
                BayState::Occupied{vehicle,destination} if vehicle==VehicleID(owner)=>{
                    let access=self.facilities[self.site_index(bay.site)?].access;
                    match access{
                        Some(access) if destination==logical_source=>Some((access,Some(bay),false)),
                        _=>Some((source,Some(bay),true)),
                    }
                },
                _=>None,
            },
        }
    }

    /// Reservation consumes actual physical bay capacity. It does NOT make
    /// a vehicle parked, and does not release a previously occupied bay.
    pub fn reserve(&mut self,owner:TripOwner,trip:TripID,logical_source:RoughLocationID,
        source:PreciseLocation,logical_destination:RoughLocationID,destination:P2)->Option<ParkingTicket>{
        if self.reservations.iter().any(|r|r.ticket.owner==owner||r.ticket.trip==trip)||self.departures.iter().any(|r|r.ticket.owner==owner||r.ticket.trip==trip){return None;}
        if !destination.x.is_finite()||!destination.y.is_finite()||!source.offset.is_finite(){return None;}
        let (actual_source,previous,fetched)=self.car_start(owner,logical_source,source)?;
        let candidate=self.facilities.iter().filter_map(|f|{
            if self.edit_locks.iter().any(|edit|edit.key==f.key){return None;}
            let access=f.access?;
            // Actual Lane::add_car treats same-lane behind/equal offsets
            // as immediate success. Never let that create parked occupancy.
            if actual_source.link==access.link && actual_source.offset+0.5>=access.offset{return None;}
            let d=(f.geometry.entrance[0]-destination).norm();
            if d>120.0{return None;}
            let slot=f.slots.iter().find(|s|s.state==BayState::Free)?;
            Some((d,slot.id,access))
        }).min_by(|a,b|a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)
            .then_with(||format!("{:?}",a.1).cmp(&format!("{:?}",b.1))))?;
        let (_,bay,access)=candidate;
        let token=self.next_token;self.next_token=self.next_token.checked_add(1)?;
        let ticket=ParkingTicket{token,bay,owner,vehicle:VehicleID(owner),trip,source:actual_source,access,logical_destination};
        self.slot_mut(bay)?.state=BayState::Reserved(ticket);
        if self.vehicle_index(owner).is_none(){self.vehicles.push(VehicleRecord{vehicle:VehicleID(owner),location:VehicleLocation::AtLogical(logical_source)});}
        self.reservations.push(Reservation{ticket,previous,injected:false,fetched});
        Some(ticket)
    }
    /// Call exclusively after an actual native initial LaneCar insertion.
    /// Before this acknowledgement a previously occupied bay is untouched.
    pub fn injected(&mut self,ticket:ParkingTicket,source:PreciseLocation)->bool{
        let i=match self.reservation_index(ticket){Some(i)=>i,None=>return false};
        if self.reservations[i].injected||ticket.source!=source{return false;}
        if self.slot(ticket.bay).map(|s|s.state)!=Some(BayState::Reserved(ticket)){return false;}
        let previous=self.reservations[i].previous;
        let v=match self.vehicle_index(ticket.owner){Some(v)=>v,None=>return false};
        if let Some(bay)=previous{
            if !matches!(self.slot(bay).map(|s|s.state),Some(BayState::Occupied{vehicle,..}) if vehicle==ticket.vehicle){return false;}
            self.slot_mut(bay).unwrap().state=BayState::Free;
        }
        self.vehicles[v].location=VehicleLocation::Moving(ticket.trip);
        self.reservations[i].injected=true;true
    }
    /// Only actual arrival on the reserved native lane/offset after
    /// acknowledged insertion transitions to occupied; stale/duplicate
    /// events and wrong lane/offset are harmless.
    pub fn arrived(&mut self,ticket:ParkingTicket,arrived_at:PreciseLocation)->bool{
        let i=match self.reservation_index(ticket){Some(i)=>i,None=>return false};
        if !self.reservations[i].injected||ticket.access.location!=arrived_at.location || !arrived_at.offset.is_finite()
            || arrived_at.offset+0.02<ticket.access.offset{return false;}
        if self.site_index(ticket.bay.site).and_then(|i|self.facilities[i].access)!=Some(ticket.access){return false;}
        if self.slot(ticket.bay).map(|s|s.state)!=Some(BayState::Reserved(ticket)){return false;}
        let v=match self.vehicle_index(ticket.owner){Some(v)=>v,None=>return false};
        if self.vehicles[v].location!=VehicleLocation::Moving(ticket.trip){return false;}
        self.slot_mut(ticket.bay).unwrap().state=BayState::Occupied{vehicle:ticket.vehicle,destination:ticket.logical_destination};
        self.vehicles[v].location=VehicleLocation::Parked(ticket.bay);
        self.reservations.remove(i);true
    }
    /// Rejecting a pending journey releases only its target reservation.
    /// Failure after actual injection does not invent a new parked car.
    pub fn fail(&mut self,ticket:ParkingTicket)->bool{
        let i=match self.reservation_index(ticket){Some(i)=>i,None=>return false};
        let reservation=self.reservations.remove(i);
        if let Some(slot)=self.slot_mut(ticket.bay){if slot.state==BayState::Reserved(ticket){slot.state=BayState::Free;}}
        if reservation.injected{
            if let Some(v)=self.vehicle_index(ticket.owner){
                if self.vehicles[v].location==VehicleLocation::Moving(ticket.trip){self.vehicles[v].location=VehicleLocation::Unavailable;}
            }
        }
        true
    }
    pub fn begin_door(&mut self,owner:TripOwner,trip:TripID,logical_source:RoughLocationID,source:PreciseLocation,
        logical_destination:RoughLocationID,destination:PreciseLocation)->Option<DepartureTicket>{
        if self.reservations.iter().any(|r|r.ticket.owner==owner||r.ticket.trip==trip)||self.departures.iter().any(|r|r.ticket.owner==owner||r.ticket.trip==trip){return None;}
        self.vehicle_index(owner)?;
        let (source,previous,fetched)=self.car_start(owner,logical_source,source)?;
        if !source.offset.is_finite()||!destination.offset.is_finite()||(source.link==destination.link&&source.offset+0.5>=destination.offset){return None;}
        let token=self.next_token;self.next_token=self.next_token.checked_add(1)?;
        let ticket=DepartureTicket{token,owner,vehicle:VehicleID(owner),trip,source,destination,logical_destination,previous};
        self.departures.push(Departure{ticket,injected:false,fetched});Some(ticket)
    }
    fn injected_door(&mut self,t:DepartureTicket,source:PreciseLocation)->bool{
        let i=match self.departures.iter().position(|d|d.ticket==t){Some(i)=>i,None=>return false};
        if self.departures[i].injected||source!=t.source{return false;}
        let v=match self.vehicle_index(t.owner){Some(v)=>v,None=>return false};
        if let Some(b)=t.previous{
            if !matches!(self.slot(b).map(|s|s.state),Some(BayState::Occupied{vehicle,..}) if vehicle==t.vehicle){return false;}
            self.slot_mut(b).unwrap().state=BayState::Free;
        }
        self.vehicles[v].location=VehicleLocation::Moving(t.trip);self.departures[i].injected=true;true
    }
    fn arrived_door(&mut self,t:DepartureTicket,actual:PreciseLocation)->bool{
        let i=match self.departures.iter().position(|d|d.ticket==t){Some(i)=>i,None=>return false};
        if !self.departures[i].injected||actual.location!=t.destination.location||!actual.offset.is_finite()||actual.offset+0.02<t.destination.offset{return false;}
        let v=match self.vehicle_index(t.owner){Some(v)=>v,None=>return false};
        if self.vehicles[v].location!=VehicleLocation::Moving(t.trip){return false;}
        self.vehicles[v].location=VehicleLocation::AtLogical(t.logical_destination);self.departures.remove(i);true
    }
    fn fail_door(&mut self,t:DepartureTicket)->bool{
        let i=match self.departures.iter().position(|d|d.ticket==t){Some(i)=>i,None=>return false};
        let d=self.departures.remove(i);
        if d.injected{if let Some(v)=self.vehicle_index(t.owner){if self.vehicles[v].location==VehicleLocation::Moving(t.trip){self.vehicles[v].location=VehicleLocation::Unavailable;}}}
        true
    }
    pub fn plan_trip(&mut self,owner:TripOwner,trip:TripID,logical_source:RoughLocationID,source:PreciseLocation,
        logical_destination:RoughLocationID,destination:PreciseLocation,position:P2,try_parking:bool)->ParkingChoice{
        if try_parking{if let Some(t)=self.reserve(owner,trip,logical_source,source,logical_destination,position){return ParkingChoice::Plan(ParkingPlan::Park(t));}}
        if let Some(t)=self.begin_door(owner,trip,logical_source,source,logical_destination,destination){return ParkingChoice::Plan(ParkingPlan::Door(t));}
        // Just behind on the same lane is a short walk; the car stays where it is.
        let nearby=self.car_start(owner,logical_source,source).map_or(false,|(from,..)|from.link==destination.link&&from.offset+0.5>=destination.offset);
        if nearby||self.vehicle_index(owner).is_none(){ParkingChoice::Legacy}else{ParkingChoice::Denied}
    }
    pub fn plan_injected(&mut self,p:ParkingPlan,actual:PreciseLocation)->bool{match p{ParkingPlan::Park(t)=>self.injected(t,actual),ParkingPlan::Door(t)=>self.injected_door(t,actual)}}
    pub fn plan_arrived(&mut self,p:ParkingPlan,actual:PreciseLocation)->bool{match p{ParkingPlan::Park(t)=>self.arrived(t,actual),ParkingPlan::Door(t)=>self.arrived_door(t,actual)}}
    pub fn plan_failed(&mut self,p:ParkingPlan)->bool{match p{ParkingPlan::Park(t)=>self.fail(t),ParkingPlan::Door(t)=>self.fail_door(t)}}
    pub fn take_invalidated(&mut self)->Vec<ParkingPlan>{let a=self.invalidated.iter().cloned().collect::<Vec<_>>();self.invalidated.clear();a}
    pub fn retire_owner(&mut self,owner:TripOwner){
        let tickets=self.reservations.iter().filter(|r|r.ticket.owner==owner).map(|r|r.ticket).collect::<Vec<_>>();
        for ticket in tickets{if self.fail(ticket){self.invalidated.push(ParkingPlan::Park(ticket));}}
        let departures=self.departures.iter().filter(|d|d.ticket.owner==owner).map(|d|d.ticket).collect::<Vec<_>>();
        for ticket in departures{if self.fail_door(ticket){self.invalidated.push(ParkingPlan::Door(ticket));}}
        if let Some(i)=self.vehicle_index(owner){if let VehicleLocation::Parked(bay)=self.vehicles[i].location{
            if let Some(s)=self.slot_mut(bay){if matches!(s.state,BayState::Occupied{vehicle,..} if vehicle==VehicleID(owner)){s.state=BayState::Free;}}
        } self.vehicles.remove(i);}
    }
    pub fn counts(&self)->(usize,usize,usize){
        let mut count=(0,0,0);for s in self.facilities.iter().flat_map(|f|f.slots.iter()){
            match s.state{BayState::Free=>count.0+=1,BayState::Reserved(_)=>count.1+=1,BayState::Occupied{..}=>count.2+=1}
        }count
    }
}

#[derive(Copy,Clone,Debug,Serialize,Deserialize)]
pub struct ParkedVehicleInfo {
    pub bay:BayID,
    pub vehicle:VehicleID,
    pub position:[f32;2],
    pub direction:[f32;2],
    pub logical_destination:RoughLocationID,
    pub unavailable:bool,
}
#[derive(Compact,Clone,Debug,Serialize,Deserialize)]
pub struct ParkingSnapshot {
    pub sites:u32,pub accessible:u32,pub free:u32,pub reserved:u32,pub occupied:u32,
    pub parked:CVec<ParkedVehicleInfo>,
}
impl ParkingBook{
    pub fn snapshot(&self)->ParkingSnapshot{
        let(free,reserved,occupied)=self.counts();
        let parked=self.facilities.iter().flat_map(|f|f.slots.iter().filter_map(move |s|{
            if let BayState::Occupied{vehicle,destination}=s.state{
                let p=&s.geometry.corners;
                let center=P2::from_coordinates((p[0].coords+p[1].coords+p[2].coords+p[3].coords)*0.25);
                let mut dir=(p[1]-p[0]).normalize();
                let inward=(f.geometry.entrance[1]-f.geometry.entrance[0]).normalize();
                let on_axis=f.geometry.entrance[0]+inward*(center-f.geometry.entrance[0]).dot(&inward);
                if (on_axis-center).dot(&dir)<0.0{dir=-dir;}
                Some(ParkedVehicleInfo{bay:s.id,vehicle,position:[center.x,center.y],direction:[dir.x,dir.y],
                    logical_destination:destination,unavailable:f.access.is_none()||f.retired})
            }else{None}
        })).collect();
        ParkingSnapshot{sites:self.facilities.iter().filter(|s|!s.retired).count() as u32,accessible:self.facilities.iter().filter(|s|s.access.is_some()).count() as u32,
            free:free as u32,reserved:reserved as u32,occupied:occupied as u32,parked}
    }
}

/// Persisted server actor. Physical lots register with it via normal
/// construction; no occupancy indicators are exposed until real trip
/// callbacks and rendering are integrated and validated.
#[derive(Compact, Clone)]
pub struct ParkingDirectory { id: ParkingDirectoryID, book: ParkingBook }
impl ParkingDirectory {
    #[cfg(test)] pub fn test_book(&self)->ParkingBook{self.book.clone()}
    pub fn spawn(id:ParkingDirectoryID,_world:&mut World)->ParkingDirectory{Self{id,book:ParkingBook::new()}}
    fn trace(&self){
        if ::economy::demand_trace::enabled(){
            let(free,reserved,occupied)=self.book.counts();
            let accessible=self.book.facilities.iter().filter(|s|s.access.is_some()).count();
            eprintln!("PARK|directory|{}|{}|{}|{}|{}",self.book.facilities.len(),accessible,free,reserved,occupied);
        }
    }
    fn notify_invalidated(&mut self,world:&mut World){for plan in self.book.take_invalidated(){plan.trip().parking_invalidated(plan,world);}}
    pub fn guard_edits(&mut self,project:ProjectID,edits:&CVec<ParkingEdit>,world:&mut World){
        let allowed=self.book.guard_edits(edits);
        if ::economy::demand_trace::enabled(){eprintln!("PARK|edit|{:?}|{}",project,allowed);}
        CBPlanManagerID::local_first(world).complete_implementation_permission(project,allowed,world);
    }
    pub fn register_site(&mut self,key:GestureID,prototype:PrototypeID,geometry:&ParkingPrototype,world:&mut World){
        self.book.register_site(key,geometry.clone());self.book.complete_edit(key,Some(prototype));self.notify_invalidated(world);self.trace();
        // Register actual accepted/retained facility geometry, not an unsafe
        // proposed edit. Stable gesture identity outlives native actor changes.
        if let Some(i)=self.book.site_index(key){let actual=&self.book.facilities[i].geometry;
            let blocked=std::iter::once(&actual.area).chain(actual.apron.iter()).cloned().collect();
            ActiveMobilityID::local_first(world).register_geometry(ActiveGeometryKey::Parking(key),ActiveGeometryData::Parking(blocked),world);
        }
    }
    pub fn retire_site(&mut self,key:GestureID,world:&mut World){self.book.retire_site(key);self.book.complete_edit(key,None);self.notify_invalidated(world);self.trace();
        // The defensive retired-but-occupied record retains its actual
        // footprint blocker. Only a genuinely removed facility releases it.
        if self.book.site_index(key).is_none(){ActiveMobilityID::local_first(world).remove_geometry(ActiveGeometryKey::Parking(key),world);}
    }
    pub fn register_lane(&mut self,lane:LaneID,path:&LinePath,location:Option<Location>,world:&mut World){
        self.book.register_lane(lane,path.clone(),location);self.notify_invalidated(world);
        if !self.book.facilities.is_empty(){self.trace();}
    }
    pub fn update_lane_location(&mut self,lane:LaneID,location:Option<Location>,world:&mut World){
        self.book.update_lane_location(lane,location);self.notify_invalidated(world);if !self.book.facilities.is_empty(){self.trace();}
    }
    pub fn remove_lane(&mut self,lane:LaneID,world:&mut World){self.book.remove_lane(lane);self.notify_invalidated(world);if !self.book.facilities.is_empty(){self.trace();}}
    pub fn request_plan(&mut self,owner:TripOwner,trip:TripID,logical_source:RoughLocationID,source:PreciseLocation,
        logical_destination:RoughLocationID,destination:PreciseLocation,position:P2,try_parking:bool,instant:Instant,world:&mut World){
        let choice=self.book.plan_trip(owner,trip,logical_source,source,logical_destination,destination,position,try_parking);
        if let ParkingChoice::Plan(plan)=choice{if ::economy::demand_trace::enabled(){eprintln!("PARK|plan|{:?}|{:?}",trip.as_raw(),plan);}}
        trip.parking_choice(choice,instant,world);
    }
    pub fn acknowledge_injection(&mut self,plan:ParkingPlan,source:PreciseLocation,instant:Instant,world:&mut World){
        let before=self.book.counts();let accepted=self.book.plan_injected(plan,source);
        if accepted && ::economy::demand_trace::enabled(){let after=self.book.counts();eprintln!("PARK|inject|{:?}|{:?}|released={}",plan.trip().as_raw(),plan.vehicle(),before.2>after.2);}
        if accepted{self.trace();}
        plan.trip().parking_injected(plan,accepted,instant,world);
    }
    pub fn acknowledge_arrival(&mut self,plan:ParkingPlan,actual:PreciseLocation,instant:Instant,world:&mut World){
        let accepted=self.book.plan_arrived(plan,actual);
        if accepted&&::economy::demand_trace::enabled(){eprintln!("PARK|arrive|{:?}|{:?}|{:?}",plan.trip().as_raw(),plan.vehicle(),plan);}
        if accepted{self.trace();}
        plan.trip().parking_arrived(plan,accepted,instant,world);
    }
    pub fn cancel_plan(&mut self,plan:ParkingPlan,_world:&mut World){if self.book.plan_failed(plan){self.trace();}}
    pub fn cancel_trip(&mut self,trip:TripID,_world:&mut World){let a=self.book.reservations.iter().filter(|r|r.ticket.trip==trip).map(|r|ParkingPlan::Park(r.ticket)).chain(self.book.departures.iter().filter(|d|d.ticket.trip==trip).map(|d|ParkingPlan::Door(d.ticket))).collect::<Vec<_>>();for p in a{if self.book.plan_failed(p){self.trace();}}}
    pub fn retire_owner(&mut self,owner:TripOwner,world:&mut World){let was_parked=self.book.vehicle_index(owner).map_or(false,|i|matches!(self.book.vehicles[i].location,VehicleLocation::Parked(_)));self.book.retire_owner(owner);self.notify_invalidated(world);self.trace();if ::economy::demand_trace::enabled(){eprintln!("PARK|retire-owner|{:?}|{}|{}",owner.household.as_raw(),owner.member.as_idx(),was_parked);}}
    pub fn get_snapshot(&self,request_id:u32,ui:TransportUIID,world:&mut World){ui.on_parking_snapshot(request_id,self.book.snapshot(),world);}
}

#[derive(Compact, Clone)]
pub struct ParkingFacility { id:ParkingFacilityID, key:GestureID }
impl ParkingFacility {
    pub fn spawn(id:ParkingFacilityID,key:GestureID,prototype:PrototypeID,geometry:&ParkingPrototype,world:&mut World)->ParkingFacility{
        ParkingDirectoryID::local_first(world).register_site(key,prototype,geometry.clone(),world);
        Self{id,key}
    }
}
impl Constructable<CBPrototypeKind> for ParkingFacility {
    fn morph(&mut self,prototype:&Prototype<CBPrototypeKind>,report_to:CBConstructionID,world:&mut World){
        if let CBPrototypeKind::Parking(ref geometry)=prototype.kind{
            ParkingDirectoryID::local_first(world).register_site(self.key,prototype.id,geometry.clone(),world);
        }
        report_to.action_done(self.id_as(),world);
    }
    fn destruct(&mut self,report_to:CBConstructionID,world:&mut World)->Fate{
        ParkingDirectoryID::local_first(world).retire_site(self.key,world);
        report_to.action_done(self.id_as(),world);Fate::Die
    }
}
pub fn setup(system:&mut ActorSystem){system.register::<ParkingDirectory>();system.register::<ParkingFacility>();auto_setup(system);}
pub fn spawn(world:&mut World){ParkingDirectoryID::spawn(world);}
#[cfg(test)]
mod tests;
mod kay_auto;
pub use self::kay_auto::*;
