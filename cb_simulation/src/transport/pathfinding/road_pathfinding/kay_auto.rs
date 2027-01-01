//! This is all auto-generated. Do not touch.
#[allow(unused_imports)]
use kay::{ActorSystem, TypedID, RawID, Fate, Actor, TraitIDFrom, ActorOrActorTrait};
#[allow(unused_imports)]
use super::*;





impl LaneID {
    pub fn seed_landmark_after_roundabout(self, world: &mut World) {
        world.send(self.as_raw(), MSG_Lane_seed_landmark_after_roundabout());
    }
}

#[derive(Copy, Clone)] #[allow(non_camel_case_types)]
struct MSG_Lane_seed_landmark_after_roundabout();

impl Into<LinkID> for LaneID {
    fn into(self) -> LinkID {
        LinkID::from_raw(self.as_raw())
    }
}

impl Into<RoughLocationID> for LaneID {
    fn into(self) -> RoughLocationID {
        RoughLocationID::from_raw(self.as_raw())
    }
}

#[allow(unused_variables)]
#[allow(unused_mut)]
pub fn auto_setup(system: &mut ActorSystem) {
    
    LinkID::register_implementor::<Lane>(system);
    RoughLocationID::register_implementor::<Lane>(system);
    system.add_handler::<Lane, _, _>(
        |&MSG_Lane_seed_landmark_after_roundabout(), instance, world| {
            instance.seed_landmark_after_roundabout(world); Fate::Live
        }, false
    );
}