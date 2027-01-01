use descartes::{LinePath, Segment, WithUniqueOrthogonal};
use compact::CVec;
use kay::{ActorSystem, World, TypedID, RawID};
use michelangelo::Mesh;
use super::lane::{Lane, LaneID, SwitchLane, SwitchLaneID};
use super::lane::grade::LaneGrade;
use transport::pathfinding::trip::TripID;
use parking_occupancy::ParkingSnapshot;
use super::transport_planning::RoadSurface;
use super::lane::connectivity::Interaction;

use dimensions::{LANE_DISTANCE, LANE_WIDTH, LANE_MARKER_WIDTH, LANE_MARKER_DASH_GAP,
LANE_MARKER_DASH_LENGTH};

use itertools::Itertools;
pub mod approaches;

#[derive(Compact, Clone, Serialize, Deserialize)]
pub struct CarRenderInfo {
    pub position: [f32; 2],
    pub direction: [f32; 2],
    pub elevation: f32,
    pub trip: TripID,
    pub vehicle: Option<::parking_occupancy::VehicleID>,
    /// Colour number of the line, for buses only.
    pub bus: Option<u8>,
}

/// Live state from an actual intersection connector. No separate display timer.
#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct SignalRenderInfo {
    pub entry: [f32; 2],
    pub direction: [f32; 2],
    pub elevation: f32,
    // -1 left, 0 straight, 1 right, 2 U-turn (relative to travel direction).
    pub movement: i8,
    pub green: bool,
    pub marked: bool,
}

fn movement_for(start: [f32; 2], end: [f32; 2]) -> i8 {
    let dot = start[0] * end[0] + start[1] * end[1];
    let cross = start[0] * end[1] - start[1] * end[0];
    if dot > 0.85 { 0 } else if dot < -0.85 { 2 } else if cross > 0.0 { -1 } else { 1 }
}

/// Requested on demand for diagnostics, not streamed with every car frame.
#[derive(Compact, Clone, Serialize, Deserialize)]
pub struct LaneStatusInfo {
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub elevation: [f32; 2],
    pub location:Option<RawID>,
    pub landmark:Option<RawID>,
    pub route_links:CVec<RawID>,
    pub routing_timeout:u16,
    pub intersection: bool,
    pub previous: CVec<RawID>,
    pub next: CVec<RawID>,
    pub signal: Option<SignalRenderInfo>,
    pub cars: CVec<CarRenderInfo>,
}

pub trait TransportUI {
    fn on_lane_constructed(
        &mut self,
        id: RawID,
        lane_path: &LinePath,
        is_switch: bool,
        on_intersection: bool,
        surface: RoadSurface,
        grade: LaneGrade,
        _world: &mut World,
    );

    fn on_lane_destructed(
        &mut self,
        id: RawID,
        is_switch: bool,
        on_intersection: bool,
        surface: RoadSurface,
        grade: LaneGrade,
        _world: &mut World,
    );
    fn on_car_info(&mut self, from_lane: RawID, infos: &CVec<CarRenderInfo>, signal: Option<SignalRenderInfo>, _: &mut World);
    fn on_lane_status(&mut self, request_id: u32, from_lane: RawID, status: &LaneStatusInfo, _: &mut World);
    fn on_parking_snapshot(&mut self,request_id:u32,snapshot:&ParkingSnapshot,_world:&mut World);
}

impl Lane {
    pub(crate) fn car_info(&self) -> CVec<CarRenderInfo> {
        let mut cars_iter = self.microtraffic.cars.iter();
        let mut car_infos = CVec::with_capacity(self.microtraffic.cars.len());
        if self.microtraffic.cars.is_empty() { return car_infos; }
        let heights = self.construction.grade.profile(&self.construction.path);
        for (segment, distance_pair) in self.construction.path.segments_with_distances() {
            for car in
                cars_iter.take_while_ref(|car| *car.position - distance_pair[0] < segment.length())
            {
                let position2d = segment.along(*car.position - distance_pair[0]);
                let direction = segment.direction();
                car_infos.push(CarRenderInfo {
                    position: [position2d.x, position2d.y],
                    direction: [direction.x, direction.y],
                    elevation: heights.height_at(*car.position),
                    trip: car.trip,
                    vehicle: car.vehicle, bus: car.bus.map(|b| b.color),
                })
            }
        }

        car_infos
    }

    fn signal_info(&self) -> Option<SignalRenderInfo> {
        if !self.signal_controlled || !self.microtraffic.is_signalized() { return None; }
        // Do not display unconnected construction intermediates as a live signal.
        if !self.connectivity.interactions.iter().any(|i| matches!(i, Interaction::Previous { .. }))
            || !self.connectivity.interactions.iter().any(|i| matches!(i, Interaction::Next { .. })) { return None; }
        let path = &self.construction.path;
        let entry = path.start();
        let direction = path.start_direction();
        let end = path.end_direction();
        Some(SignalRenderInfo { entry: [entry.x, entry.y], direction: [direction.x, direction.y], elevation:self.construction.grade.start.height(),
            movement: movement_for([direction.x, direction.y], [end.x, end.y]), green: self.microtraffic.green,
            marked: self.surface.marked() })
    }

    pub fn get_car_info(&self, ui: TransportUIID, world: &mut World) {
        ui.on_car_info(self.id.as_raw(), self.car_info(), self.signal_info(), world);
    }

    pub fn get_lane_status(&self, request_id: u32, ui: TransportUIID, world: &mut World) {
        let path = &self.construction.path;
        let status = LaneStatusInfo {
            start: [path.start().x, path.start().y], end: [path.end().x, path.end().y],
            elevation:[self.construction.grade.start.height(),self.construction.grade.end.height()],
            location:self.pathfinding.location.map(|l|l.link.as_raw()),
            landmark:self.pathfinding.location.map(|l|l.landmark.as_raw()),
            route_links:self.pathfinding.routes.keys().map(|l|l.link.as_raw()).collect(),
            routing_timeout:self.pathfinding.routing_timeout,
            intersection: self.connectivity.on_intersection,
            previous: self.connectivity.interactions.iter().filter_map(|i| match *i {
                Interaction::Previous { previous, .. } => Some(previous.as_raw()), _ => None,
            }).collect(),
            next: self.connectivity.interactions.iter().filter_map(|i| match *i {
                Interaction::Next { next, .. } => Some(next.as_raw()), _ => None,
            }).collect(),
            signal: self.signal_info(), cars: self.car_info(),
        };
        ui.on_lane_status(request_id, self.id.as_raw(), status, world);
    }
}

pub fn lane_mesh(path: &LinePath) -> Mesh {
    Mesh::from_path_as_band(path, LANE_WIDTH, 0.0)
}

/// Native mesh elevation. XY geometry and indices are unchanged. Existing ground
/// meshes are returned bit-for-bit.
pub fn elevate_mesh(mut mesh:Mesh, path:&LinePath, grade:super::lane::grade::LaneGrade)->Mesh {
    if grade.has_ground_frontage() { return mesh; }
    let heights=grade.profile(path);
    for vertex in &mut mesh.vertices {
        vertex.position[2]+=heights.height_beside(path,::descartes::P2::new(vertex.position[0],vertex.position[1]));
    }
    mesh
}
pub fn lane_mesh_at_grade(path:&LinePath, grade:super::lane::grade::LaneGrade)->Mesh {
    elevate_mesh(lane_mesh(path),path,grade)
}

pub fn marker_mesh(path: &LinePath) -> (Mesh, Mesh) {
    // use negative widths to simulate a shifted band on each side
    (
        Mesh::from_path_as_band_asymmetric(
            &path,
            LANE_DISTANCE / 2.0 + LANE_MARKER_WIDTH / 2.0,
            -(LANE_DISTANCE / 2.0 - LANE_MARKER_WIDTH / 2.0),
            0.1,
        ),
        Mesh::from_path_as_band_asymmetric(
            &path,
            -(LANE_DISTANCE / 2.0 - LANE_MARKER_WIDTH / 2.0),
            LANE_DISTANCE / 2.0 + LANE_MARKER_WIDTH / 2.0,
            0.1,
        ),
    )
}

pub fn switch_marker_gap_mesh(path: &LinePath) -> Mesh {
    path.dash(LANE_MARKER_DASH_GAP, LANE_MARKER_DASH_LENGTH)
        .filter_map(|maybe_dash| {
            maybe_dash.map(|dash| Mesh::from_path_as_band(&dash, LANE_MARKER_WIDTH * 2.0, 0.0))
        })
        .sum()
}

impl Lane {
    pub fn get_render_info(&mut self, ui: TransportUIID, world: &mut World) {
        ui.on_lane_constructed(
            self.id.as_raw(),
            self.construction.path.clone(),
            false,
            self.connectivity.on_intersection,
            self.surface,
            self.construction.grade,
            world,
        );
    }
}

impl SwitchLane {
    pub fn get_render_info(&mut self, ui: TransportUIID, world: &mut World) {
        ui.on_lane_constructed(
            self.id.as_raw(),
            self.construction.path.clone(),
            true,
            false,
            self.surface,
            self.construction.grade,
            world,
        );
    }
}

impl SwitchLane {
    pub(crate) fn car_info(&self) -> CVec<CarRenderInfo> {
        let mut cars_iter = self.microtraffic.cars.iter();
        let mut car_infos = CVec::with_capacity(self.microtraffic.cars.len());
        if self.microtraffic.cars.is_empty() { return car_infos; }
        let heights = self.construction.grade.profile(&self.construction.path);
        for (segment, distance_pair) in self.construction.path.segments_with_distances() {
            for car in
                cars_iter.take_while_ref(|car| *car.position - distance_pair[0] < segment.length())
            {
                let position2d = segment.along(*car.position - distance_pair[0]);
                let direction = segment.direction();
                let rotated_direction = (direction
                    + 0.3 * car.switch_velocity * direction.orthogonal_right())
                .normalize();
                let shifted_position2d =
                    position2d + 2.5 * direction.orthogonal_right() * car.switch_position;
                car_infos.push(CarRenderInfo {
                    position: [shifted_position2d.x, shifted_position2d.y],
                    direction: [rotated_direction.x, rotated_direction.y],
                    elevation: heights.height_at(*car.position),
                    trip: car.trip,
                    vehicle: car.vehicle, bus: car.bus.map(|b| b.color),
                })
            }
        }

        car_infos
    }

    pub fn get_car_info(&mut self, ui: TransportUIID, world: &mut World) {
        ui.on_car_info(self.id.as_raw(), self.car_info(), None, world);
    }
}

pub fn on_build(lane: &Lane, world: &mut World) {
    if lane.construction.grade.has_ground_frontage() && !lane.connectivity.on_intersection {
        ::parking_occupancy::ParkingDirectoryID::local_first(world).register_lane(lane.id,lane.construction.path.clone(),lane.pathfinding.location,world);
        ::transport::transit::TransitID::local_first(world).register_lane(lane.id,lane.construction.path.clone(),lane.pathfinding.location,world);
    }
    TransportUIID::global_broadcast(world).on_lane_constructed(
        lane.id.as_raw(),
        lane.construction.path.clone(),
        false,
        lane.connectivity.on_intersection,
        lane.surface,
        lane.construction.grade,
        world,
    );
}

pub fn on_build_switch(lane: &SwitchLane, world: &mut World) {
    TransportUIID::global_broadcast(world).on_lane_constructed(
        lane.id.as_raw(),
        lane.construction.path.clone(),
        true,
        false,
        lane.surface,
        lane.construction.grade,
        world,
    );
}

pub fn on_unbuild(lane: &Lane, world: &mut World) {
    if lane.construction.grade.has_ground_frontage() && !lane.connectivity.on_intersection {
        ::parking_occupancy::ParkingDirectoryID::local_first(world).remove_lane(lane.id,world);
        ::transport::transit::TransitID::local_first(world).remove_lane(lane.id,world);
    }
    TransportUIID::global_broadcast(world).on_lane_destructed(
        lane.id.as_raw(),
        false,
        lane.connectivity.on_intersection,
        lane.surface,
        lane.construction.grade,
        world,
    );
}

pub fn on_unbuild_switch(lane: &SwitchLane, world: &mut World) {
    TransportUIID::global_broadcast(world).on_lane_destructed(lane.id.as_raw(), true, false, lane.surface, lane.construction.grade, world);
}

pub fn setup(system: &mut ActorSystem) {
    auto_setup(system);
}

mod kay_auto;
pub use self::kay_auto::*;

#[cfg(test)]
mod signal_tests {
    use super::movement_for;
    use transport::microtraffic::Microtraffic;
    use compact::CVec;
    #[test]
    fn only_changing_native_timing_is_signalized() {
        assert!(!Microtraffic::new(CVec::new()).is_signalized());
        assert!(!Microtraffic::new(vec![true,true].into()).is_signalized());
        assert!(!Microtraffic::new(vec![false,false].into()).is_signalized());
        assert!(Microtraffic::new(vec![true,false,true].into()).is_signalized());
    }
    #[test]
    fn movement_uses_native_connector_directions() {
        assert_eq!(movement_for([1.0,0.0],[1.0,0.0]),0);
        assert_eq!(movement_for([1.0,0.0],[0.0,1.0]),-1);
        assert_eq!(movement_for([1.0,0.0],[0.0,-1.0]),1);
        assert_eq!(movement_for([1.0,0.0],[-1.0,0.0]),2);
    }
}
