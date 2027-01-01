//! This is all auto-generated. Do not touch.
#[allow(unused_imports)]
use kay::{ActorSystem, TypedID, RawID, Fate, Actor, TraitIDFrom, ActorOrActorTrait};
#[allow(unused_imports)]
use super::*;

#[derive(Serialize, Deserialize)] #[serde(transparent)]
pub struct ActiveQuoteRequesterID {
    _raw_id: RawID
}

impl Copy for ActiveQuoteRequesterID {}
impl Clone for ActiveQuoteRequesterID { fn clone(&self) -> Self { *self } }
impl ::std::fmt::Debug for ActiveQuoteRequesterID {
    fn fmt(&self, f: &mut ::std::fmt::Formatter) -> ::std::fmt::Result {
        write!(f, "ActiveQuoteRequesterID({:?})", self._raw_id)
    }
}
impl ::std::hash::Hash for ActiveQuoteRequesterID {
    fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
        self._raw_id.hash(state);
    }
}
impl PartialEq for ActiveQuoteRequesterID {
    fn eq(&self, other: &ActiveQuoteRequesterID) -> bool {
        self._raw_id == other._raw_id
    }
}
impl Eq for ActiveQuoteRequesterID {}

pub struct ActiveQuoteRequesterRepresentative;

impl ActorOrActorTrait for ActiveQuoteRequesterRepresentative {
    type ID = ActiveQuoteRequesterID;
}

impl TypedID for ActiveQuoteRequesterID {
    type Target = ActiveQuoteRequesterRepresentative;

    fn from_raw(id: RawID) -> Self {
        ActiveQuoteRequesterID { _raw_id: id }
    }

    fn as_raw(&self) -> RawID {
        self._raw_id
    }
}

impl<Act: Actor + ActiveQuoteRequester> TraitIDFrom<Act> for ActiveQuoteRequesterID {}

impl ActiveQuoteRequesterID {
    pub fn on_active_quote(self, route: COption < ActiveRoute >, world: &mut World) {
        world.send(self.as_raw(), MSG_ActiveQuoteRequester_on_active_quote(route));
    }

    pub fn register_trait(system: &mut ActorSystem) {
        system.register_trait::<ActiveQuoteRequesterRepresentative>();
        system.register_trait_message::<MSG_ActiveQuoteRequester_on_active_quote>();
    }

    pub fn register_implementor<Act: Actor + ActiveQuoteRequester>(system: &mut ActorSystem) {
        system.register_implementor::<Act, ActiveQuoteRequesterRepresentative>();
        system.add_handler::<Act, _, _>(
            |&MSG_ActiveQuoteRequester_on_active_quote(ref route), instance, world| {
                instance.on_active_quote(route, world); Fate::Live
            }, false
        );
    }
}

#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveQuoteRequester_on_active_quote(pub COption < ActiveRoute >);
#[derive(Serialize, Deserialize)] #[serde(transparent)]
pub struct ActiveMobilityUIID {
    _raw_id: RawID
}

impl Copy for ActiveMobilityUIID {}
impl Clone for ActiveMobilityUIID { fn clone(&self) -> Self { *self } }
impl ::std::fmt::Debug for ActiveMobilityUIID {
    fn fmt(&self, f: &mut ::std::fmt::Formatter) -> ::std::fmt::Result {
        write!(f, "ActiveMobilityUIID({:?})", self._raw_id)
    }
}
impl ::std::hash::Hash for ActiveMobilityUIID {
    fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
        self._raw_id.hash(state);
    }
}
impl PartialEq for ActiveMobilityUIID {
    fn eq(&self, other: &ActiveMobilityUIID) -> bool {
        self._raw_id == other._raw_id
    }
}
impl Eq for ActiveMobilityUIID {}

pub struct ActiveMobilityUIRepresentative;

impl ActorOrActorTrait for ActiveMobilityUIRepresentative {
    type ID = ActiveMobilityUIID;
}

impl TypedID for ActiveMobilityUIID {
    type Target = ActiveMobilityUIRepresentative;

    fn from_raw(id: RawID) -> Self {
        ActiveMobilityUIID { _raw_id: id }
    }

    fn as_raw(&self) -> RawID {
        self._raw_id
    }
}

impl<Act: Actor + ActiveMobilityUI> TraitIDFrom<Act> for ActiveMobilityUIID {}

impl ActiveMobilityUIID {
    pub fn on_active_mobility(self, infos: CVec < ActiveRenderInfo >, crossings: CVec < CrossingRenderInfo >, unusable: u32, world: &mut World) {
        world.send(self.as_raw(), MSG_ActiveMobilityUI_on_active_mobility(infos, crossings, unusable));
    }

    pub fn register_trait(system: &mut ActorSystem) {
        system.register_trait::<ActiveMobilityUIRepresentative>();
        system.register_trait_message::<MSG_ActiveMobilityUI_on_active_mobility>();
    }

    pub fn register_implementor<Act: Actor + ActiveMobilityUI>(system: &mut ActorSystem) {
        system.register_implementor::<Act, ActiveMobilityUIRepresentative>();
        system.add_handler::<Act, _, _>(
            |&MSG_ActiveMobilityUI_on_active_mobility(ref infos, ref crossings, unusable), instance, world| {
                instance.on_active_mobility(infos, crossings, unusable, world); Fate::Live
            }, false
        );
    }
}

#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveMobilityUI_on_active_mobility(pub CVec < ActiveRenderInfo >, pub CVec < CrossingRenderInfo >, pub u32);

impl Actor for ActiveGeometry {
    type ID = ActiveGeometryID;

    fn id(&self) -> Self::ID {
        self.id
    }
    unsafe fn set_id(&mut self, id: RawID) {
        self.id = Self::ID::from_raw(id);
    }
}

#[derive(Serialize, Deserialize)] #[serde(transparent)]
pub struct ActiveGeometryID {
    _raw_id: RawID
}

impl Copy for ActiveGeometryID {}
impl Clone for ActiveGeometryID { fn clone(&self) -> Self { *self } }
impl ::std::fmt::Debug for ActiveGeometryID {
    fn fmt(&self, f: &mut ::std::fmt::Formatter) -> ::std::fmt::Result {
        write!(f, "ActiveGeometryID({:?})", self._raw_id)
    }
}
impl ::std::hash::Hash for ActiveGeometryID {
    fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
        self._raw_id.hash(state);
    }
}
impl PartialEq for ActiveGeometryID {
    fn eq(&self, other: &ActiveGeometryID) -> bool {
        self._raw_id == other._raw_id
    }
}
impl Eq for ActiveGeometryID {}

impl TypedID for ActiveGeometryID {
    type Target = ActiveGeometry;

    fn from_raw(id: RawID) -> Self {
        ActiveGeometryID { _raw_id: id }
    }

    fn as_raw(&self) -> RawID {
        self._raw_id
    }
}

impl ActiveGeometryID {
    pub fn spawn(data: ActiveGeometryData, report_to: CBConstructionID, world: &mut World) -> Self {
        let id = ActiveGeometryID::from_raw(world.allocate_instance_id::<ActiveGeometry>());
        let swarm = world.local_broadcast::<ActiveGeometry>();
        world.send(swarm, MSG_ActiveGeometry_spawn(id, data, report_to));
        id
    }
}

#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveGeometry_spawn(pub ActiveGeometryID, pub ActiveGeometryData, pub CBConstructionID);

impl Into<ConstructableID<CBPrototypeKind>> for ActiveGeometryID {
    fn into(self) -> ConstructableID<CBPrototypeKind> {
        ConstructableID::from_raw(self.as_raw())
    }
}
impl Actor for ActiveMobility {
    type ID = ActiveMobilityID;

    fn id(&self) -> Self::ID {
        self.id
    }
    unsafe fn set_id(&mut self, id: RawID) {
        self.id = Self::ID::from_raw(id);
    }
}

#[derive(Serialize, Deserialize)] #[serde(transparent)]
pub struct ActiveMobilityID {
    _raw_id: RawID
}

impl Copy for ActiveMobilityID {}
impl Clone for ActiveMobilityID { fn clone(&self) -> Self { *self } }
impl ::std::fmt::Debug for ActiveMobilityID {
    fn fmt(&self, f: &mut ::std::fmt::Formatter) -> ::std::fmt::Result {
        write!(f, "ActiveMobilityID({:?})", self._raw_id)
    }
}
impl ::std::hash::Hash for ActiveMobilityID {
    fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
        self._raw_id.hash(state);
    }
}
impl PartialEq for ActiveMobilityID {
    fn eq(&self, other: &ActiveMobilityID) -> bool {
        self._raw_id == other._raw_id
    }
}
impl Eq for ActiveMobilityID {}

impl TypedID for ActiveMobilityID {
    type Target = ActiveMobility;

    fn from_raw(id: RawID) -> Self {
        ActiveMobilityID { _raw_id: id }
    }

    fn as_raw(&self) -> RawID {
        self._raw_id
    }
}

impl ActiveMobilityID {
    pub fn spawn(world: &mut World) -> Self {
        let id = ActiveMobilityID::from_raw(world.allocate_instance_id::<ActiveMobility>());
        let swarm = world.local_broadcast::<ActiveMobility>();
        world.send(swarm, MSG_ActiveMobility_spawn(id, ));
        id
    }
    
    pub fn register_geometry(self, id: ActiveGeometryKey, data: ActiveGeometryData, world: &mut World) {
        world.send(self.as_raw(), MSG_ActiveMobility_register_geometry(id, data));
    }
    
    pub fn remove_geometry(self, id: ActiveGeometryKey, world: &mut World) {
        world.send(self.as_raw(), MSG_ActiveMobility_remove_geometry(id));
    }
    
    pub fn register_lane(self, id: LaneLikeID, path: LinePath, world: &mut World) {
        world.send(self.as_raw(), MSG_ActiveMobility_register_lane(id, path));
    }
    
    pub fn remove_lane(self, id: LaneLikeID, world: &mut World) {
        world.send(self.as_raw(), MSG_ActiveMobility_remove_lane(id));
    }
    
    pub fn crossing_locked(self, id: u64, lane: LaneLikeID, locked: bool, world: &mut World) {
        world.send(self.as_raw(), MSG_ActiveMobility_crossing_locked(id, lane, locked));
    }
    
    pub fn quote(self, source: ActiveAccess, destination: ActiveAccess, requester: ActiveQuoteRequesterID, world: &mut World) {
        world.send(self.as_raw(), MSG_ActiveMobility_quote(source, destination, requester));
    }
    
    pub fn begin_trip(self, trip: TripID, owner: TripOwner, route: ActiveRoute, world: &mut World) {
        world.send(self.as_raw(), MSG_ActiveMobility_begin_trip(trip, owner, route));
    }
    
    pub fn cancel_trip(self, trip: TripID, world: &mut World) {
        world.send(self.as_raw(), MSG_ActiveMobility_cancel_trip(trip));
    }
    
    pub fn request_info(self, requester: ActiveMobilityUIID, world: &mut World) {
        world.send(self.as_raw(), MSG_ActiveMobility_request_info(requester));
    }
}

#[derive(Copy, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveMobility_spawn(pub ActiveMobilityID, );
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveMobility_register_geometry(pub ActiveGeometryKey, pub ActiveGeometryData);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveMobility_remove_geometry(pub ActiveGeometryKey);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveMobility_register_lane(pub LaneLikeID, pub LinePath);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveMobility_remove_lane(pub LaneLikeID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveMobility_crossing_locked(pub u64, pub LaneLikeID, pub bool);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveMobility_quote(pub ActiveAccess, pub ActiveAccess, pub ActiveQuoteRequesterID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveMobility_begin_trip(pub TripID, pub TripOwner, pub ActiveRoute);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveMobility_cancel_trip(pub TripID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ActiveMobility_request_info(pub ActiveMobilityUIID);

impl Into<TemporalID> for ActiveMobilityID {
    fn into(self) -> TemporalID {
        TemporalID::from_raw(self.as_raw())
    }
}

#[allow(unused_variables)]
#[allow(unused_mut)]
pub fn auto_setup(system: &mut ActorSystem) {
    ActiveQuoteRequesterID::register_trait(system);
    ActiveMobilityUIID::register_trait(system);
    ConstructableID::<CBPrototypeKind>::register_implementor::<ActiveGeometry>(system);
    system.add_spawner::<ActiveGeometry, _, _>(
        |&MSG_ActiveGeometry_spawn(id, ref data, report_to), world| {
            ActiveGeometry::spawn(id, data, report_to, world)
        }, false
    );
    TemporalID::register_implementor::<ActiveMobility>(system);
    system.add_spawner::<ActiveMobility, _, _>(
        |&MSG_ActiveMobility_spawn(id, ), world| {
            ActiveMobility::spawn(id, world)
        }, false
    );
    
    system.add_handler::<ActiveMobility, _, _>(
        |&MSG_ActiveMobility_register_geometry(id, ref data), instance, world| {
            instance.register_geometry(id, data, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ActiveMobility, _, _>(
        |&MSG_ActiveMobility_remove_geometry(id), instance, world| {
            instance.remove_geometry(id, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ActiveMobility, _, _>(
        |&MSG_ActiveMobility_register_lane(id, ref path), instance, world| {
            instance.register_lane(id, path, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ActiveMobility, _, _>(
        |&MSG_ActiveMobility_remove_lane(id), instance, world| {
            instance.remove_lane(id, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ActiveMobility, _, _>(
        |&MSG_ActiveMobility_crossing_locked(id, lane, locked), instance, world| {
            instance.crossing_locked(id, lane, locked, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ActiveMobility, _, _>(
        |&MSG_ActiveMobility_quote(ref source, ref destination, requester), instance, world| {
            instance.quote(source, destination, requester, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ActiveMobility, _, _>(
        |&MSG_ActiveMobility_begin_trip(trip, owner, ref route), instance, world| {
            instance.begin_trip(trip, owner, route, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ActiveMobility, _, _>(
        |&MSG_ActiveMobility_cancel_trip(trip), instance, world| {
            instance.cancel_trip(trip, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ActiveMobility, _, _>(
        |&MSG_ActiveMobility_request_info(requester), instance, world| {
            instance.request_info(requester, world); Fate::Live
        }, false
    );
}