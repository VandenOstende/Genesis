//! This is all auto-generated. Do not touch.
#[allow(unused_imports)]
use kay::{ActorSystem, TypedID, RawID, Fate, Actor, TraitIDFrom, ActorOrActorTrait};
#[allow(unused_imports)]
use super::*;

#[derive(Serialize, Deserialize)] #[serde(transparent)]
pub struct BusQuoteRequesterID {
    _raw_id: RawID
}

impl Copy for BusQuoteRequesterID {}
impl Clone for BusQuoteRequesterID { fn clone(&self) -> Self { *self } }
impl ::std::fmt::Debug for BusQuoteRequesterID {
    fn fmt(&self, f: &mut ::std::fmt::Formatter) -> ::std::fmt::Result {
        write!(f, "BusQuoteRequesterID({:?})", self._raw_id)
    }
}
impl ::std::hash::Hash for BusQuoteRequesterID {
    fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
        self._raw_id.hash(state);
    }
}
impl PartialEq for BusQuoteRequesterID {
    fn eq(&self, other: &BusQuoteRequesterID) -> bool {
        self._raw_id == other._raw_id
    }
}
impl Eq for BusQuoteRequesterID {}

pub struct BusQuoteRequesterRepresentative;

impl ActorOrActorTrait for BusQuoteRequesterRepresentative {
    type ID = BusQuoteRequesterID;
}

impl TypedID for BusQuoteRequesterID {
    type Target = BusQuoteRequesterRepresentative;

    fn from_raw(id: RawID) -> Self {
        BusQuoteRequesterID { _raw_id: id }
    }

    fn as_raw(&self) -> RawID {
        self._raw_id
    }
}

impl<Act: Actor + BusQuoteRequester> TraitIDFrom<Act> for BusQuoteRequesterID {}

impl BusQuoteRequesterID {
    pub fn on_bus_quote(self, quote: COption < BusQuote >, world: &mut World) {
        world.send(self.as_raw(), MSG_BusQuoteRequester_on_bus_quote(quote));
    }

    pub fn register_trait(system: &mut ActorSystem) {
        system.register_trait::<BusQuoteRequesterRepresentative>();
        system.register_trait_message::<MSG_BusQuoteRequester_on_bus_quote>();
    }

    pub fn register_implementor<Act: Actor + BusQuoteRequester>(system: &mut ActorSystem) {
        system.register_implementor::<Act, BusQuoteRequesterRepresentative>();
        system.add_handler::<Act, _, _>(
            |&MSG_BusQuoteRequester_on_bus_quote(ref quote), instance, world| {
                instance.on_bus_quote(quote, world); Fate::Live
            }, false
        );
    }
}

#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_BusQuoteRequester_on_bus_quote(pub COption < BusQuote >);
#[derive(Serialize, Deserialize)] #[serde(transparent)]
pub struct TransitUIID {
    _raw_id: RawID
}

impl Copy for TransitUIID {}
impl Clone for TransitUIID { fn clone(&self) -> Self { *self } }
impl ::std::fmt::Debug for TransitUIID {
    fn fmt(&self, f: &mut ::std::fmt::Formatter) -> ::std::fmt::Result {
        write!(f, "TransitUIID({:?})", self._raw_id)
    }
}
impl ::std::hash::Hash for TransitUIID {
    fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
        self._raw_id.hash(state);
    }
}
impl PartialEq for TransitUIID {
    fn eq(&self, other: &TransitUIID) -> bool {
        self._raw_id == other._raw_id
    }
}
impl Eq for TransitUIID {}

pub struct TransitUIRepresentative;

impl ActorOrActorTrait for TransitUIRepresentative {
    type ID = TransitUIID;
}

impl TypedID for TransitUIID {
    type Target = TransitUIRepresentative;

    fn from_raw(id: RawID) -> Self {
        TransitUIID { _raw_id: id }
    }

    fn as_raw(&self) -> RawID {
        self._raw_id
    }
}

impl<Act: Actor + TransitUI> TraitIDFrom<Act> for TransitUIID {}

impl TransitUIID {
    pub fn on_transit(self, info: TransitRenderInfo, world: &mut World) {
        world.send(self.as_raw(), MSG_TransitUI_on_transit(info));
    }

    pub fn register_trait(system: &mut ActorSystem) {
        system.register_trait::<TransitUIRepresentative>();
        system.register_trait_message::<MSG_TransitUI_on_transit>();
    }

    pub fn register_implementor<Act: Actor + TransitUI>(system: &mut ActorSystem) {
        system.register_implementor::<Act, TransitUIRepresentative>();
        system.add_handler::<Act, _, _>(
            |&MSG_TransitUI_on_transit(ref info), instance, world| {
                instance.on_transit(info, world); Fate::Live
            }, false
        );
    }
}

#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_TransitUI_on_transit(pub TransitRenderInfo);

impl Actor for BusLine {
    type ID = BusLineID;

    fn id(&self) -> Self::ID {
        self.id
    }
    unsafe fn set_id(&mut self, id: RawID) {
        self.id = Self::ID::from_raw(id);
    }
}

#[derive(Serialize, Deserialize)] #[serde(transparent)]
pub struct BusLineID {
    _raw_id: RawID
}

impl Copy for BusLineID {}
impl Clone for BusLineID { fn clone(&self) -> Self { *self } }
impl ::std::fmt::Debug for BusLineID {
    fn fmt(&self, f: &mut ::std::fmt::Formatter) -> ::std::fmt::Result {
        write!(f, "BusLineID({:?})", self._raw_id)
    }
}
impl ::std::hash::Hash for BusLineID {
    fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
        self._raw_id.hash(state);
    }
}
impl PartialEq for BusLineID {
    fn eq(&self, other: &BusLineID) -> bool {
        self._raw_id == other._raw_id
    }
}
impl Eq for BusLineID {}

impl TypedID for BusLineID {
    type Target = BusLine;

    fn from_raw(id: RawID) -> Self {
        BusLineID { _raw_id: id }
    }

    fn as_raw(&self) -> RawID {
        self._raw_id
    }
}

impl BusLineID {
    pub fn spawn(prototype: BusLinePrototype, report_to: CBConstructionID, world: &mut World) -> Self {
        let id = BusLineID::from_raw(world.allocate_instance_id::<BusLine>());
        let swarm = world.local_broadcast::<BusLine>();
        world.send(swarm, MSG_BusLine_spawn(id, prototype, report_to));
        id
    }
}

#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_BusLine_spawn(pub BusLineID, pub BusLinePrototype, pub CBConstructionID);

impl Into<ConstructableID<CBPrototypeKind>> for BusLineID {
    fn into(self) -> ConstructableID<CBPrototypeKind> {
        ConstructableID::from_raw(self.as_raw())
    }
}
impl Actor for Transit {
    type ID = TransitID;

    fn id(&self) -> Self::ID {
        self.id
    }
    unsafe fn set_id(&mut self, id: RawID) {
        self.id = Self::ID::from_raw(id);
    }
}

#[derive(Serialize, Deserialize)] #[serde(transparent)]
pub struct TransitID {
    _raw_id: RawID
}

impl Copy for TransitID {}
impl Clone for TransitID { fn clone(&self) -> Self { *self } }
impl ::std::fmt::Debug for TransitID {
    fn fmt(&self, f: &mut ::std::fmt::Formatter) -> ::std::fmt::Result {
        write!(f, "TransitID({:?})", self._raw_id)
    }
}
impl ::std::hash::Hash for TransitID {
    fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
        self._raw_id.hash(state);
    }
}
impl PartialEq for TransitID {
    fn eq(&self, other: &TransitID) -> bool {
        self._raw_id == other._raw_id
    }
}
impl Eq for TransitID {}

impl TypedID for TransitID {
    type Target = Transit;

    fn from_raw(id: RawID) -> Self {
        TransitID { _raw_id: id }
    }

    fn as_raw(&self) -> RawID {
        self._raw_id
    }
}

impl TransitID {
    pub fn spawn(world: &mut World) -> Self {
        let id = TransitID::from_raw(world.allocate_instance_id::<Transit>());
        let swarm = world.local_broadcast::<Transit>();
        world.send(swarm, MSG_Transit_spawn(id, ));
        id
    }
    
    pub fn register_lane(self, lane: LaneID, path: LinePath, location: Option < Location >, world: &mut World) {
        world.send(self.as_raw(), MSG_Transit_register_lane(lane, path, location));
    }
    
    pub fn update_lane_location(self, lane: LaneID, location: Option < Location >, world: &mut World) {
        world.send(self.as_raw(), MSG_Transit_update_lane_location(lane, location));
    }
    
    pub fn remove_lane(self, lane: LaneID, world: &mut World) {
        world.send(self.as_raw(), MSG_Transit_remove_lane(lane));
    }
    
    pub fn set_line(self, prototype: BusLinePrototype, world: &mut World) {
        world.send(self.as_raw(), MSG_Transit_set_line(prototype));
    }
    
    pub fn remove_line(self, line: GestureID, world: &mut World) {
        world.send(self.as_raw(), MSG_Transit_remove_line(line));
    }
    
    pub fn quote(self, from: ActiveAccess, to: ActiveAccess, by_car: Option < f32 >, requester: BusQuoteRequesterID, world: &mut World) {
        world.send(self.as_raw(), MSG_Transit_quote(from, to, by_car, requester));
    }
    
    pub fn begin_ride(self, trip: TripID, owner: TripOwner, ride: BusRide, world: &mut World) {
        world.send(self.as_raw(), MSG_Transit_begin_ride(trip, owner, ride));
    }
    
    pub fn cancel_rider(self, trip: TripID, world: &mut World) {
        world.send(self.as_raw(), MSG_Transit_cancel_rider(trip));
    }
    
    pub fn bus_arrived(self, trip: TripID, instant: Instant, world: &mut World) {
        world.send(self.as_raw(), MSG_Transit_bus_arrived(trip, instant));
    }
    
    pub fn on_leg(self, line: GestureID, stop: u16, revision: u32, distance: Option < f32 >, world: &mut World) {
        world.send(self.as_raw(), MSG_Transit_on_leg(line, stop, revision, distance));
    }
    
    pub fn request_info(self, requester: TransitUIID, world: &mut World) {
        world.send(self.as_raw(), MSG_Transit_request_info(requester));
    }
}

#[derive(Copy, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_spawn(pub TransitID, );
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_register_lane(pub LaneID, pub LinePath, pub Option < Location >);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_update_lane_location(pub LaneID, pub Option < Location >);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_remove_lane(pub LaneID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_set_line(pub BusLinePrototype);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_remove_line(pub GestureID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_quote(pub ActiveAccess, pub ActiveAccess, pub Option < f32 >, pub BusQuoteRequesterID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_begin_ride(pub TripID, pub TripOwner, pub BusRide);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_cancel_rider(pub TripID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_bus_arrived(pub TripID, pub Instant);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_on_leg(pub GestureID, pub u16, pub u32, pub Option < f32 >);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Transit_request_info(pub TransitUIID);

impl Into<TemporalID> for TransitID {
    fn into(self) -> TemporalID {
        TemporalID::from_raw(self.as_raw())
    }
}

impl Into<TripListenerID> for TransitID {
    fn into(self) -> TripListenerID {
        TripListenerID::from_raw(self.as_raw())
    }
}

#[allow(unused_variables)]
#[allow(unused_mut)]
pub fn auto_setup(system: &mut ActorSystem) {
    BusQuoteRequesterID::register_trait(system);
    TransitUIID::register_trait(system);
    ConstructableID::<CBPrototypeKind>::register_implementor::<BusLine>(system);
    system.add_spawner::<BusLine, _, _>(
        |&MSG_BusLine_spawn(id, ref prototype, report_to), world| {
            BusLine::spawn(id, prototype, report_to, world)
        }, false
    );
    TemporalID::register_implementor::<Transit>(system);
    TripListenerID::register_implementor::<Transit>(system);
    system.add_spawner::<Transit, _, _>(
        |&MSG_Transit_spawn(id, ), world| {
            Transit::spawn(id, world)
        }, false
    );
    
    system.add_handler::<Transit, _, _>(
        |&MSG_Transit_register_lane(lane, ref path, location), instance, world| {
            instance.register_lane(lane, path, location, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Transit, _, _>(
        |&MSG_Transit_update_lane_location(lane, location), instance, world| {
            instance.update_lane_location(lane, location, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Transit, _, _>(
        |&MSG_Transit_remove_lane(lane), instance, world| {
            instance.remove_lane(lane, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Transit, _, _>(
        |&MSG_Transit_set_line(ref prototype), instance, world| {
            instance.set_line(prototype, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Transit, _, _>(
        |&MSG_Transit_remove_line(line), instance, world| {
            instance.remove_line(line, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Transit, _, _>(
        |&MSG_Transit_quote(ref from, ref to, by_car, requester), instance, world| {
            instance.quote(from, to, by_car, requester, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Transit, _, _>(
        |&MSG_Transit_begin_ride(trip, owner, ref ride), instance, world| {
            instance.begin_ride(trip, owner, ride, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Transit, _, _>(
        |&MSG_Transit_cancel_rider(trip), instance, world| {
            instance.cancel_rider(trip, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Transit, _, _>(
        |&MSG_Transit_bus_arrived(trip, instant), instance, world| {
            instance.bus_arrived(trip, instant, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Transit, _, _>(
        |&MSG_Transit_on_leg(line, stop, revision, distance), instance, world| {
            instance.on_leg(line, stop, revision, distance, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Transit, _, _>(
        |&MSG_Transit_request_info(requester), instance, world| {
            instance.request_info(requester, world); Fate::Live
        }, false
    );
}