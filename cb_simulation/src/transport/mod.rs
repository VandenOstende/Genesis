pub mod lane;
pub mod construction;
pub mod microtraffic;
pub mod ui;

pub mod transport_planning;
pub mod active_path;
pub mod active_routing;
pub mod crossings;
pub mod active_mobility;
pub mod trip_owner;
pub mod transit;
pub mod pathfinding;

use kay::{ActorSystem, World};
use cb_time::actors::TimeID;

pub fn setup(system: &mut ActorSystem) {
    self::lane::setup(system);
    self::construction::setup(system);
    self::microtraffic::setup(system);
    self::pathfinding::setup(system);
    self::ui::setup(system);
    self::active_mobility::setup(system);
    self::transit::setup(system);
}

pub fn spawn(world: &mut World, time: TimeID) {
    self::pathfinding::spawn(world, time);
    self::active_mobility::spawn(world);
    self::transit::spawn(world);
}
