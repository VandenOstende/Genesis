//! This is all auto-generated. Do not touch.
#[allow(unused_imports)]
use kay::{ActorSystem, TypedID, RawID, Fate, Actor, TraitIDFrom, ActorOrActorTrait};
#[allow(unused_imports)]
use super::*;



impl Actor for ParkingDirectory {
    type ID = ParkingDirectoryID;

    fn id(&self) -> Self::ID {
        self.id
    }
    unsafe fn set_id(&mut self, id: RawID) {
        self.id = Self::ID::from_raw(id);
    }
}

#[derive(Serialize, Deserialize)] #[serde(transparent)]
pub struct ParkingDirectoryID {
    _raw_id: RawID
}

impl Copy for ParkingDirectoryID {}
impl Clone for ParkingDirectoryID { fn clone(&self) -> Self { *self } }
impl ::std::fmt::Debug for ParkingDirectoryID {
    fn fmt(&self, f: &mut ::std::fmt::Formatter) -> ::std::fmt::Result {
        write!(f, "ParkingDirectoryID({:?})", self._raw_id)
    }
}
impl ::std::hash::Hash for ParkingDirectoryID {
    fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
        self._raw_id.hash(state);
    }
}
impl PartialEq for ParkingDirectoryID {
    fn eq(&self, other: &ParkingDirectoryID) -> bool {
        self._raw_id == other._raw_id
    }
}
impl Eq for ParkingDirectoryID {}

impl TypedID for ParkingDirectoryID {
    type Target = ParkingDirectory;

    fn from_raw(id: RawID) -> Self {
        ParkingDirectoryID { _raw_id: id }
    }

    fn as_raw(&self) -> RawID {
        self._raw_id
    }
}

impl ParkingDirectoryID {
    pub fn spawn(world: &mut World) -> Self {
        let id = ParkingDirectoryID::from_raw(world.allocate_instance_id::<ParkingDirectory>());
        let swarm = world.local_broadcast::<ParkingDirectory>();
        world.send(swarm, MSG_ParkingDirectory_spawn(id, ));
        id
    }
    
    pub fn guard_edits(self, project: ProjectID, edits: CVec < ParkingEdit >, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_guard_edits(project, edits));
    }
    
    pub fn register_site(self, key: GestureID, prototype: PrototypeID, geometry: ParkingPrototype, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_register_site(key, prototype, geometry));
    }
    
    pub fn retire_site(self, key: GestureID, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_retire_site(key));
    }
    
    pub fn register_lane(self, lane: LaneID, path: LinePath, location: Option < Location >, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_register_lane(lane, path, location));
    }
    
    pub fn update_lane_location(self, lane: LaneID, location: Option < Location >, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_update_lane_location(lane, location));
    }
    
    pub fn remove_lane(self, lane: LaneID, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_remove_lane(lane));
    }
    
    pub fn request_plan(self, owner: TripOwner, trip: TripID, logical_source: RoughLocationID, source: PreciseLocation, logical_destination: RoughLocationID, destination: PreciseLocation, position: P2, try_parking: bool, instant: Instant, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_request_plan(owner, trip, logical_source, source, logical_destination, destination, position, try_parking, instant));
    }
    
    pub fn acknowledge_injection(self, plan: ParkingPlan, source: PreciseLocation, instant: Instant, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_acknowledge_injection(plan, source, instant));
    }
    
    pub fn acknowledge_arrival(self, plan: ParkingPlan, actual: PreciseLocation, instant: Instant, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_acknowledge_arrival(plan, actual, instant));
    }
    
    pub fn cancel_plan(self, plan: ParkingPlan, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_cancel_plan(plan));
    }
    
    pub fn cancel_trip(self, trip: TripID, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_cancel_trip(trip));
    }
    
    pub fn retire_owner(self, owner: TripOwner, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_retire_owner(owner));
    }
    
    pub fn get_snapshot(self, request_id: u32, ui: TransportUIID, world: &mut World) {
        world.send(self.as_raw(), MSG_ParkingDirectory_get_snapshot(request_id, ui));
    }
}

#[derive(Copy, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_spawn(pub ParkingDirectoryID, );
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_guard_edits(pub ProjectID, pub CVec < ParkingEdit >);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_register_site(pub GestureID, pub PrototypeID, pub ParkingPrototype);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_retire_site(pub GestureID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_register_lane(pub LaneID, pub LinePath, pub Option < Location >);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_update_lane_location(pub LaneID, pub Option < Location >);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_remove_lane(pub LaneID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_request_plan(pub TripOwner, pub TripID, pub RoughLocationID, pub PreciseLocation, pub RoughLocationID, pub PreciseLocation, pub P2, pub bool, pub Instant);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_acknowledge_injection(pub ParkingPlan, pub PreciseLocation, pub Instant);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_acknowledge_arrival(pub ParkingPlan, pub PreciseLocation, pub Instant);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_cancel_plan(pub ParkingPlan);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_cancel_trip(pub TripID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_retire_owner(pub TripOwner);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingDirectory_get_snapshot(pub u32, pub TransportUIID);


impl Actor for ParkingFacility {
    type ID = ParkingFacilityID;

    fn id(&self) -> Self::ID {
        self.id
    }
    unsafe fn set_id(&mut self, id: RawID) {
        self.id = Self::ID::from_raw(id);
    }
}

#[derive(Serialize, Deserialize)] #[serde(transparent)]
pub struct ParkingFacilityID {
    _raw_id: RawID
}

impl Copy for ParkingFacilityID {}
impl Clone for ParkingFacilityID { fn clone(&self) -> Self { *self } }
impl ::std::fmt::Debug for ParkingFacilityID {
    fn fmt(&self, f: &mut ::std::fmt::Formatter) -> ::std::fmt::Result {
        write!(f, "ParkingFacilityID({:?})", self._raw_id)
    }
}
impl ::std::hash::Hash for ParkingFacilityID {
    fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
        self._raw_id.hash(state);
    }
}
impl PartialEq for ParkingFacilityID {
    fn eq(&self, other: &ParkingFacilityID) -> bool {
        self._raw_id == other._raw_id
    }
}
impl Eq for ParkingFacilityID {}

impl TypedID for ParkingFacilityID {
    type Target = ParkingFacility;

    fn from_raw(id: RawID) -> Self {
        ParkingFacilityID { _raw_id: id }
    }

    fn as_raw(&self) -> RawID {
        self._raw_id
    }
}

impl ParkingFacilityID {
    pub fn spawn(key: GestureID, prototype: PrototypeID, geometry: ParkingPrototype, world: &mut World) -> Self {
        let id = ParkingFacilityID::from_raw(world.allocate_instance_id::<ParkingFacility>());
        let swarm = world.local_broadcast::<ParkingFacility>();
        world.send(swarm, MSG_ParkingFacility_spawn(id, key, prototype, geometry));
        id
    }
}

#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_ParkingFacility_spawn(pub ParkingFacilityID, pub GestureID, pub PrototypeID, pub ParkingPrototype);

impl Into<ConstructableID<CBPrototypeKind>> for ParkingFacilityID {
    fn into(self) -> ConstructableID<CBPrototypeKind> {
        ConstructableID::from_raw(self.as_raw())
    }
}

#[allow(unused_variables)]
#[allow(unused_mut)]
pub fn auto_setup(system: &mut ActorSystem) {
    
    
    system.add_spawner::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_spawn(id, ), world| {
            ParkingDirectory::spawn(id, world)
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_guard_edits(project, ref edits), instance, world| {
            instance.guard_edits(project, edits, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_register_site(key, prototype, ref geometry), instance, world| {
            instance.register_site(key, prototype, geometry, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_retire_site(key), instance, world| {
            instance.retire_site(key, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_register_lane(lane, ref path, location), instance, world| {
            instance.register_lane(lane, path, location, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_update_lane_location(lane, location), instance, world| {
            instance.update_lane_location(lane, location, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_remove_lane(lane), instance, world| {
            instance.remove_lane(lane, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_request_plan(owner, trip, logical_source, source, logical_destination, destination, position, try_parking, instant), instance, world| {
            instance.request_plan(owner, trip, logical_source, source, logical_destination, destination, position, try_parking, instant, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_acknowledge_injection(plan, source, instant), instance, world| {
            instance.acknowledge_injection(plan, source, instant, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_acknowledge_arrival(plan, actual, instant), instance, world| {
            instance.acknowledge_arrival(plan, actual, instant, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_cancel_plan(plan), instance, world| {
            instance.cancel_plan(plan, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_cancel_trip(trip), instance, world| {
            instance.cancel_trip(trip, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_retire_owner(owner), instance, world| {
            instance.retire_owner(owner, world); Fate::Live
        }, false
    );
    
    system.add_handler::<ParkingDirectory, _, _>(
        |&MSG_ParkingDirectory_get_snapshot(request_id, ui), instance, world| {
            instance.get_snapshot(request_id, ui, world); Fate::Live
        }, false
    );
    ConstructableID::<CBPrototypeKind>::register_implementor::<ParkingFacility>(system);
    system.add_spawner::<ParkingFacility, _, _>(
        |&MSG_ParkingFacility_spawn(id, key, prototype, ref geometry), world| {
            ParkingFacility::spawn(id, key, prototype, geometry, world)
        }, false
    );
}