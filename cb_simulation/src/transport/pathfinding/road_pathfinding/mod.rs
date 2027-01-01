use kay::{World, Actor, TypedID};
use transport::lane::{Lane, LaneID};
use transport::lane::connectivity::Interaction;

use super::{PathfindingCore, Link, LinkID, Location, LinkConnection,
CommunicatedRoutingEntry, RoughLocation, RoughLocationResolve, PreciseLocation, RoughLocationID};
use super::trip::{TripResult, TripFate};

impl Link for Lane {
    fn on_native_location_changed(&self,world:&mut World){
        if self.construction.grade.has_ground_frontage()&&!self.connectivity.on_intersection{::parking_occupancy::ParkingDirectoryID::local_first(world).update_lane_location(self.id,self.pathfinding.location,world);
            ::transport::transit::TransitID::local_first(world).update_lane_location(self.id,self.pathfinding.location,world);}
    }
    fn core(&self) -> &PathfindingCore {
        &self.pathfinding
    }

    fn core_mut(&mut self) -> &mut PathfindingCore {
        &mut self.pathfinding
    }

    fn self_as_route(&self) -> Option<(Location, CommunicatedRoutingEntry)> {
        if self.connectivity.on_intersection {
            None
        } else {
            self.core().location.map(|destination| {
                (
                    destination,
                    CommunicatedRoutingEntry {
                        distance: self.construction.length,
                        distance_hops: 0,
                    },
                )
            })
        }
    }

    fn can_be_landmark(&self) -> bool {
        !self.connectivity.on_intersection
    }
    fn can_seed_grade_landmark(&self)->bool {
        self.construction.grade.is_flat()&&!self.construction.grade.has_ground_frontage()&&!self.connectivity.on_intersection
    }

    fn map_connected_link_to_idx(&self, link: LinkID) -> Option<usize> {
        self.connectivity
            .interactions
            .iter()
            .position(|interaction| {
                let partner_as_link: LinkID = interaction.indirect_lane_partner().into();
                partner_as_link == link
            })
    }

    fn successors(&self) -> Vec<LinkConnection> {
        self.connectivity
            .interactions
            .iter()
            .filter_map(|interaction| match *interaction {
                Interaction::Switch { to, is_left, .. } => Some(LinkConnection {
                    link: to.into(),
                    connection_cost: if is_left {
                        LANE_CHANGE_COST_LEFT
                    } else {
                        LANE_CHANGE_COST_RIGHT
                    },
                }),
                Interaction::Next { next, .. } => Some(LinkConnection {
                    link: next.into(),
                    connection_cost: self.construction.length,
                }),
                _ => None,
            })
            .collect()
    }

    fn predecessors(&self) -> Vec<LinkConnection> {
        self.connectivity
            .interactions
            .iter()
            .filter_map(|interaction| match *interaction {
                Interaction::Switch { to, is_left, .. } => Some(LinkConnection {
                    link: to.into(),
                    connection_cost: if is_left {
                        LANE_CHANGE_COST_RIGHT
                    } else {
                        LANE_CHANGE_COST_LEFT
                    },
                }),
                Interaction::Previous { previous, .. } => Some(LinkConnection {
                    link: previous.into(),
                    connection_cost: self.construction.length,
                }),
                _ => None,
            })
            .collect()
    }

    fn after_route_forgotten(&mut self, forgotten_route: Location, world: &mut World) {
        let self_as_rough_location = self.id_as();

        self.microtraffic.cars.retain(|car| {
            // A bus at its stop gets a new destination when it leaves.
            if car.bus.map_or(false, |bus| bus.stopped) { return true; }
            let car_was_going_there = if forgotten_route.is_landmark() {
                car.destination.landmark == forgotten_route.landmark
            } else {
                car.destination.location == forgotten_route
            };

            if car_was_going_there {
                car.trip.finish(
                    TripResult {
                        location_now: Some(self_as_rough_location),
                        fate: TripFate::RouteForgotten,
                    },
                    world,
                );
                false
            } else {
                true
            }
        });
    }
}

impl Lane {
    /// To be called after connections were removed.
    pub(crate) fn drop_disconnected_landmark(&mut self, world: &mut World) {
        let lost = self.pathfinding.learned_landmark_from.map_or(false, |parent| {
            !self.predecessors().iter().any(|connection| connection.link == parent)
        });
        if lost {
            self.lose_landmark(world);
        }
    }

    /// A road leaving a roundabout has a single predecessor, so it would never
    /// become a landmark like the roads leaving an ordinary junction.
    pub fn seed_landmark_after_roundabout(&mut self, world: &mut World) {
        if self.pathfinding.location.is_none() && self.can_be_landmark() {
            self.become_landmark(world);
        }
    }
}

pub fn on_unbuild(lane: &Lane, world: &mut World) {
    for attachee in &lane.pathfinding.attachees {
        attachee.location_changed(lane.pathfinding.location, None, world);
    }
}

impl RoughLocation for Lane {
    fn resolve(&self) -> RoughLocationResolve {
        RoughLocationResolve::Done(
            self.pathfinding.location.map(|location| PreciseLocation {
                location,
                offset: 0.0,
            }),
            self.construction.path.along(self.construction.length / 2.0),
        )
    }
}

const LANE_CHANGE_COST_LEFT: f32 = 5.0;
const LANE_CHANGE_COST_RIGHT: f32 = 3.0;

mod kay_auto;
pub use self::kay_auto::*;
