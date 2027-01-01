//! This is all auto-generated. Do not touch.
#[allow(unused_imports)]
use kay::{ActorSystem, TypedID, RawID, Fate, Actor, TraitIDFrom, ActorOrActorTrait};
#[allow(unused_imports)]
use super::*;



impl Actor for BrowserTransitUI {
    type ID = BrowserTransitUIID;

    fn id(&self) -> Self::ID {
        self.id
    }
    unsafe fn set_id(&mut self, id: RawID) {
        self.id = Self::ID::from_raw(id);
    }
}

#[derive(Serialize, Deserialize)] #[serde(transparent)]
pub struct BrowserTransitUIID {
    _raw_id: RawID
}

impl Copy for BrowserTransitUIID {}
impl Clone for BrowserTransitUIID { fn clone(&self) -> Self { *self } }
impl ::std::fmt::Debug for BrowserTransitUIID {
    fn fmt(&self, f: &mut ::std::fmt::Formatter) -> ::std::fmt::Result {
        write!(f, "BrowserTransitUIID({:?})", self._raw_id)
    }
}
impl ::std::hash::Hash for BrowserTransitUIID {
    fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
        self._raw_id.hash(state);
    }
}
impl PartialEq for BrowserTransitUIID {
    fn eq(&self, other: &BrowserTransitUIID) -> bool {
        self._raw_id == other._raw_id
    }
}
impl Eq for BrowserTransitUIID {}

impl TypedID for BrowserTransitUIID {
    type Target = BrowserTransitUI;

    fn from_raw(id: RawID) -> Self {
        BrowserTransitUIID { _raw_id: id }
    }

    fn as_raw(&self) -> RawID {
        self._raw_id
    }
}

impl BrowserTransitUIID {
    pub fn spawn(world: &mut World) -> Self {
        let id = BrowserTransitUIID::from_raw(world.allocate_instance_id::<BrowserTransitUI>());
        let swarm = world.local_broadcast::<BrowserTransitUI>();
        world.send(swarm, MSG_BrowserTransitUI_spawn(id, ));
        id
    }
}

#[derive(Copy, Clone)] #[allow(non_camel_case_types)]
struct MSG_BrowserTransitUI_spawn(pub BrowserTransitUIID, );

impl Into<FrameListenerID> for BrowserTransitUIID {
    fn into(self) -> FrameListenerID {
        FrameListenerID::from_raw(self.as_raw())
    }
}

impl Into<TransitUIID> for BrowserTransitUIID {
    fn into(self) -> TransitUIID {
        TransitUIID::from_raw(self.as_raw())
    }
}

#[allow(unused_variables)]
#[allow(unused_mut)]
pub fn auto_setup(system: &mut ActorSystem) {
    
    FrameListenerID::register_implementor::<BrowserTransitUI>(system);
    TransitUIID::register_implementor::<BrowserTransitUI>(system);
    system.add_spawner::<BrowserTransitUI, _, _>(
        |&MSG_BrowserTransitUI_spawn(id, ), world| {
            BrowserTransitUI::spawn(id, world)
        }, false
    );
}