//! This is all auto-generated. Do not touch.
#[allow(unused_imports)]
use kay::{ActorSystem, TypedID, RawID, Fate, Actor, TraitIDFrom, ActorOrActorTrait};
#[allow(unused_imports)]
use super::*;





impl LaneID {
    pub fn spawn_and_connect(path: LinePath, on_intersection: bool, signal_controlled: bool, timings: CVec < bool >, surface: RoadSurface, grade: LaneGrade, report_to: CBConstructionID, world: &mut World) -> Self {
        let id = LaneID::from_raw(world.allocate_instance_id::<Lane>());
        let swarm = world.local_broadcast::<Lane>();
        world.send(swarm, MSG_Lane_spawn_and_connect(id, path, on_intersection, signal_controlled, timings, surface, grade, report_to));
        id
    }
    
    pub fn add_yield_rule(self, rule: Interaction, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_add_yield_rule(rule));
    }
    
    pub fn start_connecting_overlaps(self, lanes: CVec < LaneID >, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_start_connecting_overlaps(lanes));
    }
    
    pub fn connect(self, other_id: LaneID, other_start: P2, other_end: P2, other_length: N, other_grade: LaneGrade, reply_needed: bool, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_connect(other_id, other_start, other_end, other_length, other_grade, reply_needed));
    }
    
    pub fn connect_overlaps(self, other_id: LaneID, other_path: LinePath, other_grade: LaneGrade, reply_needed: bool, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_connect_overlaps(other_id, other_path, other_grade, reply_needed));
    }
    
    pub fn connect_to_switch(self, other_id: SwitchLaneID, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_connect_to_switch(other_id));
    }
    
    pub fn add_switch_lane_interaction(self, interaction: Interaction, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_add_switch_lane_interaction(interaction));
    }
    
    pub fn disconnect(self, other_id: LaneID, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_disconnect(other_id));
    }
    
    pub fn disconnect_switch(self, other_id: SwitchLaneID, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_disconnect_switch(other_id));
    }
    
    pub fn unbuild(self, report_to: CBConstructionID, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_unbuild(report_to));
    }
    
    pub fn on_confirm_disconnect(self, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_on_confirm_disconnect());
    }
    
    pub fn try_reconnect_building(self, building: BuildingID, lot_position: P2, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_try_reconnect_building(building, lot_position));
    }
}

#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_spawn_and_connect(pub LaneID, pub LinePath, pub bool, pub bool, pub CVec < bool >, pub RoadSurface, pub LaneGrade, pub CBConstructionID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_add_yield_rule(pub Interaction);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_start_connecting_overlaps(pub CVec < LaneID >);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_connect(pub LaneID, pub P2, pub P2, pub N, pub LaneGrade, pub bool);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_connect_overlaps(pub LaneID, pub LinePath, pub LaneGrade, pub bool);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_connect_to_switch(pub SwitchLaneID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_add_switch_lane_interaction(pub Interaction);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_disconnect(pub LaneID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_disconnect_switch(pub SwitchLaneID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_unbuild(pub CBConstructionID);
#[derive(Copy, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_on_confirm_disconnect();
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_try_reconnect_building(pub BuildingID, pub P2);

impl Into<ConstructableID<CBPrototypeKind>> for LaneID {
    fn into(self) -> ConstructableID<CBPrototypeKind> {
        ConstructableID::from_raw(self.as_raw())
    }
}


impl SwitchLaneID {
    pub fn spawn_and_connect(path: LinePath, surface: RoadSurface, grade: LaneGrade, report_to: CBConstructionID, world: &mut World) -> Self {
        let id = SwitchLaneID::from_raw(world.allocate_instance_id::<SwitchLane>());
        let swarm = world.local_broadcast::<SwitchLane>();
        world.send(swarm, MSG_SwitchLane_spawn_and_connect(id, path, surface, grade, report_to));
        id
    }
    
    pub fn connect_switch_to_normal(self, other_id: LaneID, other_path: LinePath, other_grade: LaneGrade, world: &mut World) {
        world.send(self.as_raw(), MSG_SwitchLane_connect_switch_to_normal(other_id, other_path, other_grade));
    }
    
    pub fn disconnect(self, other: LaneID, world: &mut World) {
        world.send(self.as_raw(), MSG_SwitchLane_disconnect(other));
    }
    
    pub fn unbuild(self, report_to: CBConstructionID, world: &mut World) {
        world.send(self.as_raw(), MSG_SwitchLane_unbuild(report_to));
    }
    
    pub fn on_confirm_disconnect(self, world: &mut World) {
        world.send(self.as_raw(), MSG_SwitchLane_on_confirm_disconnect());
    }
}

#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_SwitchLane_spawn_and_connect(pub SwitchLaneID, pub LinePath, pub RoadSurface, pub LaneGrade, pub CBConstructionID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_SwitchLane_connect_switch_to_normal(pub LaneID, pub LinePath, pub LaneGrade);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_SwitchLane_disconnect(pub LaneID);
#[derive(Compact, Clone)] #[allow(non_camel_case_types)]
struct MSG_SwitchLane_unbuild(pub CBConstructionID);
#[derive(Copy, Clone)] #[allow(non_camel_case_types)]
struct MSG_SwitchLane_on_confirm_disconnect();

impl Into<ConstructableID<CBPrototypeKind>> for SwitchLaneID {
    fn into(self) -> ConstructableID<CBPrototypeKind> {
        ConstructableID::from_raw(self.as_raw())
    }
}

#[allow(unused_variables)]
#[allow(unused_mut)]
pub fn auto_setup(system: &mut ActorSystem) {
    
    ConstructableID::<CBPrototypeKind>::register_implementor::<Lane>(system);
    system.add_spawner::<Lane, _, _>(
        |&MSG_Lane_spawn_and_connect(id, ref path, on_intersection, signal_controlled, ref timings, surface, grade, report_to), world| {
            Lane::spawn_and_connect(id, path, on_intersection, signal_controlled, timings, surface, grade, report_to, world)
        }, false
    );
    
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_add_yield_rule(rule), instance, world| {
            instance.add_yield_rule(rule, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_start_connecting_overlaps(ref lanes), instance, world| {
            instance.start_connecting_overlaps(lanes, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_connect(other_id, other_start, other_end, other_length, other_grade, reply_needed), instance, world| {
            instance.connect(other_id, other_start, other_end, other_length, other_grade, reply_needed, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_connect_overlaps(other_id, ref other_path, other_grade, reply_needed), instance, world| {
            instance.connect_overlaps(other_id, other_path, other_grade, reply_needed, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_connect_to_switch(other_id), instance, world| {
            instance.connect_to_switch(other_id, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_add_switch_lane_interaction(interaction), instance, world| {
            instance.add_switch_lane_interaction(interaction, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_disconnect(other_id), instance, world| {
            instance.disconnect(other_id, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_disconnect_switch(other_id), instance, world| {
            instance.disconnect_switch(other_id, world); Fate::Live
        }, false
    );
    
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_unbuild(report_to), instance, world| {
            instance.unbuild(report_to, world)
        }, false
    );
    
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_on_confirm_disconnect(), instance, world| {
            instance.on_confirm_disconnect(world)
        }, false
    );
    
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_try_reconnect_building(building, lot_position), instance, world| {
            instance.try_reconnect_building(building, lot_position, world); Fate::Live
        }, false
    );
    ConstructableID::<CBPrototypeKind>::register_implementor::<SwitchLane>(system);
    system.add_spawner::<SwitchLane, _, _>(
        |&MSG_SwitchLane_spawn_and_connect(id, ref path, surface, grade, report_to), world| {
            SwitchLane::spawn_and_connect(id, path, surface, grade, report_to, world)
        }, false
    );
    
    system.add_handler::<SwitchLane, _, _>(
        |&MSG_SwitchLane_connect_switch_to_normal(other_id, ref other_path, other_grade), instance, world| {
            instance.connect_switch_to_normal(other_id, other_path, other_grade, world); Fate::Live
        }, false
    );
    
    system.add_handler::<SwitchLane, _, _>(
        |&MSG_SwitchLane_disconnect(other), instance, world| {
            instance.disconnect(other, world); Fate::Live
        }, false
    );
    
    system.add_handler::<SwitchLane, _, _>(
        |&MSG_SwitchLane_unbuild(report_to), instance, world| {
            instance.unbuild(report_to, world)
        }, false
    );
    
    system.add_handler::<SwitchLane, _, _>(
        |&MSG_SwitchLane_on_confirm_disconnect(), instance, world| {
            instance.on_confirm_disconnect(world)
        }, false
    );
}