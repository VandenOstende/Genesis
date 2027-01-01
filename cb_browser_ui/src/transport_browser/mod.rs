use kay::{World, ActorSystem, Actor, RawID, External, TypedID};
use compact::CVec;
use std::collections::{HashMap, HashSet};
use stdweb::serde::Serde;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use stdweb::js_export;
use SYSTEM;
use transport::lane::{LaneID};
use parking_occupancy::{ParkingSnapshot,ParkingDirectoryID,VehicleID};
use transport::ui::approaches::{IncomingLaneEnds,ApproachPose};
use transport::pathfinding::trip::{TripID, TripListener, TripListenerID, TripResult};
use transport::pathfinding::RoughLocationID;
use cb_time::units::Instant;
use descartes::LinePath;
use michelangelo::Instance;
use mesh_batcher::MeshGrouper;
use browser_utils::{FrameListener, FrameListenerID, flatten_instances, updated_groups_to_js};

#[derive(Compact, Clone)]
pub struct BrowserTransportUI {
    id: BrowserTransportUIID,
    state: External<BrowserTransportUINonPersistedState>,
}

impl ::std::ops::Deref for BrowserTransportUI {
    type Target = BrowserTransportUINonPersistedState;

    fn deref(&self) -> &BrowserTransportUINonPersistedState {
        &self.state
    }
}

impl ::std::ops::DerefMut for BrowserTransportUI {
    fn deref_mut(&mut self) -> &mut BrowserTransportUINonPersistedState {
        &mut self.state
    }
}

type VehicleKey=(RawID,usize);
fn vehicle_key(vehicle:VehicleID)->VehicleKey{(vehicle.0.household.as_raw(),vehicle.0.member.as_idx())}
fn vehicle_color(vehicle:VehicleID,palette:&[[f32;3]])->[f32;3]{
    let (owner,member)=vehicle_key(vehicle);
    palette[(owner.instance_id as usize).wrapping_mul(31).wrapping_add(member).wrapping_add(owner.version as usize)%palette.len()]
}

pub struct BrowserTransportUINonPersistedState {
    car_instance_buffers: HashMap<RawID, Vec<(Option<VehicleKey>,::michelangelo::Instance)>>,
    bus_instance_buffers: HashMap<RawID, Vec<(TripID,::michelangelo::Instance)>>,
    parking_snapshot:Option<ParkingSnapshot>,
    parking_request_pending:bool,
    parking_frames:u8,
    car_colors: Vec<[f32; 3]>,
    signal_buffers: HashMap<RawID, SignalRenderInfo>,
    incoming_lane_ends: IncomingLaneEnds<RawID>,
    status_request_id: u32,
    status_buffer: HashMap<RawID, LaneStatusInfo>,
    status_dirty: bool,

    // transport geometry
    surface_groupers: HashMap<RoadSurface, MeshGrouper<RawID>>,
    lane_marker_grouper: MeshGrouper<RawID>,
    lane_marker_gaps_grouper: MeshGrouper<RawID>,
    structure_surface_groupers: HashMap<RoadSurface,MeshGrouper<RawID>>,
    structure_marker_grouper: MeshGrouper<RawID>,
    structure_gaps_grouper: MeshGrouper<RawID>,
}

impl BrowserTransportUI {
    pub fn spawn(id: BrowserTransportUIID, world: &mut World) -> BrowserTransportUI {
        {
            ::transport::lane::LaneID::global_broadcast(world).get_render_info(id.into(), world);
            ::transport::lane::SwitchLaneID::global_broadcast(world)
                .get_render_info(id.into(), world);
        }

        BrowserTransportUI {
            id,
            state: External::new(BrowserTransportUINonPersistedState {
                car_instance_buffers: HashMap::new(),
                bus_instance_buffers: HashMap::new(),
                parking_snapshot:None, parking_request_pending:false, parking_frames:0,
                car_colors: vec![[0.0, 0.0, 0.0]],
                signal_buffers: HashMap::new(),
                incoming_lane_ends: IncomingLaneEnds::new(),
                status_request_id: 0,
                status_buffer: HashMap::new(),
                status_dirty: false,
                surface_groupers: RoadSurface::ALL.iter().map(|s| (*s, MeshGrouper::new(2000))).collect(),
                lane_marker_grouper: MeshGrouper::new(2000),
                lane_marker_gaps_grouper: MeshGrouper::new(2000),
                structure_surface_groupers: RoadSurface::ALL.iter().map(|s|(*s,MeshGrouper::new(2000))).collect(),
                structure_marker_grouper:MeshGrouper::new(2000),
                structure_gaps_grouper:MeshGrouper::new(2000),
            }),
        }
    }
}

impl BrowserTransportUI {
    pub fn begin_status_request(&mut self, request_id: u32, world: &mut World) {
        self.status_request_id = request_id;
        self.status_buffer.clear();
        self.status_dirty = true;
        LaneID::global_broadcast(world).get_lane_status(request_id, self.id_as(), world);
    }
}

#[derive(Serialize)]
struct SignalApproach {
    pose: ApproachPose,
    signal_ids: Vec<RawID>,
}

impl FrameListener for BrowserTransportUI {
    fn on_frame(&mut self, world: &mut World) {
        ::transport::lane::LaneID::global_broadcast(world).get_car_info(self.id_as(), world);
        ::transport::lane::SwitchLaneID::global_broadcast(world).get_car_info(self.id_as(), world);

        // Poll authoritative native occupied poses at no more than one
        // outstanding request and once every 20 rendered frames. Never
        // derive parking population from lot capacity or a timer.
        self.parking_frames=self.parking_frames.wrapping_add(1);
        if !self.parking_request_pending && (self.parking_frames>=20 || self.parking_snapshot.is_none()) {
            self.parking_frames=0;self.parking_request_pending=true;
            ParkingDirectoryID::global_first(world).get_snapshot(0,self.id_as(),world);
        }
        let mut car_instances = Vec::with_capacity(600_000);
        let mut seen:HashSet<VehicleKey>=HashSet::new();
        for lane_instances in self.car_instance_buffers.values() {
            for &(key,ref instance) in lane_instances {
                if key.map(|k|seen.insert(k)).unwrap_or(true){car_instances.push(instance.clone());}
            }
        }
        let mut seen_buses: HashSet<TripID> = HashSet::new();
        let bus_instances: Vec<Instance> = self.bus_instance_buffers.values().flatten()
            .filter(|(trip, _)| seen_buses.insert(*trip)).map(|(_, instance)| instance.clone()).collect();
        let bus_instances_js: ::stdweb::web::TypedArray<f32> = flatten_instances(&bus_instances).as_slice().into();
        let parked_instances:Vec<Instance>=self.parking_snapshot.iter().flat_map(|s|s.parked.iter()).filter_map(|parked|{
            // Network updates to lane and directory may arrive in different
            // frames. One real vehicle ID can never be drawn in both places.
            if !seen.insert(vehicle_key(parked.vehicle)){return None;}
            Some(Instance{instance_position:[parked.position[0],parked.position[1],0.0],instance_direction:parked.direction,instance_color:vehicle_color(parked.vehicle,&self.car_colors)})
        }).collect();
        let parked_instances_js: ::stdweb::web::TypedArray<f32>=flatten_instances(&parked_instances).as_slice().into();

        let car_instances_js: ::stdweb::web::TypedArray<f32> =
            flatten_instances(&car_instances).as_slice().into();

        let signals: Vec<_> = self.signal_buffers.iter().map(|(id, signal)| (*id, *signal)).collect();
        // The native signal payload is per intersection connector/movement.
        // Match it against actual normal incoming lane endpoints, as native
        // Lane::connect does, and deduplicate by the physical lane actor ID.
        let mut by_lane: HashMap<RawID, SignalApproach> = HashMap::new();
        for (signal_id,signal) in &signals {
            for (lane_id,pose) in self.incoming_lane_ends.matching_at_height(signal.entry,signal.elevation) {
                by_lane.entry(lane_id).or_insert_with(||SignalApproach{
                    pose, signal_ids:Vec::new()
                }).signal_ids.push(*signal_id);
            }
        }
        let approaches: Vec<_> = by_lane.into_iter().collect();

        js! { @(no_return)
            window.cbReactApp.boundSetState(oldState => update(oldState, {
                transport: {rendering: {
                    carInstances: {"$set": @{car_instances_js}},
                    busInstances: {"$set": @{bus_instances_js}},
                    parkedCarInstances: {"$set": @{parked_instances_js}},
                    signalStates: {"$set": @{Serde(signals)}},
                    signalApproaches: {"$set": @{Serde(approaches)}}
                }}
            }))
        }

        if self.status_dirty {
            let request_id = self.status_request_id;
            let entries: Vec<_> = self.status_buffer.iter().map(|(id,status)| (*id,status)).collect();
            // Commit the collected native snapshot together. Avoid per-lane
            // asynchronous React updates racing the frame transport updates.
            js! { @(no_return)
                const lanes = Object.fromEntries(@{Serde(entries)});
                window.cbReactApp.boundSetState(oldState => update(oldState, {transport:{diagnostics:{requestId:{"$set": @{request_id}},lanes:{"$set": lanes}}}}));
            }
            self.status_dirty = false;
        }

        use ::stdweb::unstable::TryInto;

        let car_color_vals: Vec<::stdweb::Value> = js! {
            return require("../../../src/colors").default.carColors;
        }
        .try_into()
        .unwrap();

        self.car_colors = car_color_vals
            .into_iter()
            .map(|color_val| {
                let color: Vec<f64> = color_val.try_into().unwrap();
                [color[0] as f32, color[1] as f32, color[2] as f32]
            })
            .collect();
    }
}

use transport::ui::{TransportUI, TransportUIID, CarRenderInfo, SignalRenderInfo, LaneStatusInfo};
use transport::transport_planning::RoadSurface;
use transport::lane::grade::LaneGrade;

impl TransportUI for BrowserTransportUI {
    fn on_parking_snapshot(&mut self,request_id:u32,snapshot:&ParkingSnapshot,_world:&mut World){
        if request_id==0 {self.parking_snapshot=Some(snapshot.clone());self.parking_request_pending=false;return;}
        js! { @(no_return) window.cbReactApp.boundSetState(oldState=>update(oldState,{transport:{diagnostics:{parking:{"$set":{requestId:@{request_id},snapshot:@{Serde(snapshot)}}}}}})); }
    }
    fn on_lane_constructed(
        &mut self,
        id: RawID,
        lane_path: &LinePath,
        is_switch: bool,
        on_intersection: bool,
        surface: RoadSurface,
        grade: LaneGrade,
        _world: &mut World,
    ) {
        use ::transport::ui::{lane_mesh, marker_mesh, switch_marker_gap_mesh,elevate_mesh,lane_mesh_at_grade};
        if !is_switch && !on_intersection && grade.has_ground_frontage() { transit::add_lane(id, lane_path.clone()); }
        if !is_switch && !on_intersection {
            self.incoming_lane_ends.insert_at_height(id,lane_path,surface,grade.end.height());
        } else {
            self.incoming_lane_ends.remove(id);
        }
        if !grade.has_ground_frontage() {
            if is_switch {
                if !surface.marked(){return;}
                let mut mesh=elevate_mesh(switch_marker_gap_mesh(lane_path),lane_path,grade); for v in &mut mesh.vertices {v.position[2]+=0.12;}
                let changed=self.structure_gaps_grouper.update(None,Some((id,mesh)));
                js!{@(no_return) window.cbReactApp.boundSetState(oldState=>update(oldState,{transport:{rendering:{structureGapGroups:{"$add":@{updated_groups_to_js(changed)}}}}}));}
            } else {
                let mesh=lane_mesh_at_grade(lane_path,grade);
                let changed=self.structure_surface_groupers.get_mut(&surface).unwrap().update(None,Some((id,mesh)));
                let group_name=format!("structure{}Groups",surface.name());
                js!{@(no_return) window.cbReactApp.boundSetState(oldState=>update(oldState,{transport:{rendering:{[@{group_name}]:{"$add":@{updated_groups_to_js(changed)}}}}}));}
                if surface.marked()&&!on_intersection {
                    let marker=marker_mesh(lane_path);
                    let changed=self.structure_marker_grouper.update(None,vec![(id,elevate_mesh(marker.0,lane_path,grade)),(id,elevate_mesh(marker.1,lane_path,grade))]);
                    js!{@(no_return) window.cbReactApp.boundSetState(oldState=>update(oldState,{transport:{rendering:{structureMarkerGroups:{"$add":@{updated_groups_to_js(changed)}}}}}));}
                }
            }
            return;
        }
        if is_switch {
            if !surface.marked() { return; }
            let updated_lane_marker_gaps_groups = self
                .lane_marker_gaps_grouper
                .update(None, Some((id, switch_marker_gap_mesh(lane_path))));

            js! { @(no_return)
                window.cbReactApp.boundSetState(oldState => update(oldState, {
                    transport: {rendering: {
                        laneMarkerGapGroups: {
                            "$add": @{updated_groups_to_js(
                                updated_lane_marker_gaps_groups
                            )}
                        }
                    }}
                }));
            }
        } else {
            let mesh = lane_mesh(lane_path);
            let updated_asphalt_groups = self.surface_groupers.get_mut(&surface).unwrap().update(None, Some((id, mesh)));

            let group_name = format!("lane{}Groups", surface.name());
            if on_intersection || !surface.marked() {
                js! { @(no_return)
                    window.cbReactApp.boundSetState(oldState => update(oldState, {
                        transport: {rendering: {
                            [@{group_name}]: {
                                "$add": @{updated_groups_to_js(
                                    updated_asphalt_groups
                                )}
                            }
                        }}
                    }));
                }
            } else {
                let marker_meshes = marker_mesh(lane_path);
                let updated_lane_marker_groups = self
                    .lane_marker_grouper
                    .update(None, Some((id, marker_meshes.0 + marker_meshes.1)));
                js! { @(no_return)
                    window.cbReactApp.boundSetState(oldState => update(oldState, {
                        transport: {rendering: {
                            [@{group_name}]: {
                                "$add": @{updated_groups_to_js(
                                    updated_asphalt_groups
                                )}
                            },
                            laneMarkerGroups: {
                                "$add": @{updated_groups_to_js(
                                    updated_lane_marker_groups
                                )}
                            }
                        }}
                    }));
                }
            }
        }
    }

    fn on_lane_destructed(
        &mut self,
        id: RawID,
        is_switch: bool,
        on_intersection: bool,
        surface: RoadSurface,
        grade: LaneGrade,
        _world: &mut World,
    ) {
        // Clear dynamic data even when there is no painted mesh to remove.
        self.car_instance_buffers.remove(&id);
        self.bus_instance_buffers.remove(&id);
        transit::remove_lane(id);
        self.signal_buffers.remove(&id);
        self.incoming_lane_ends.remove(id);
        if self.status_buffer.remove(&id).is_some() { self.status_dirty = true; }
        if !grade.has_ground_frontage() {
            if is_switch {
                if !surface.marked(){return;}
                let changed=self.structure_gaps_grouper.update(Some(id),None);
                js!{@(no_return) window.cbReactApp.boundSetState(oldState=>update(oldState,{transport:{rendering:{structureGapGroups:{"$add":@{updated_groups_to_js(changed)}}}}}));}
            } else {
                let changed=self.structure_surface_groupers.get_mut(&surface).unwrap().update(Some(id),None);
                let group_name=format!("structure{}Groups",surface.name());
                js!{@(no_return) window.cbReactApp.boundSetState(oldState=>update(oldState,{transport:{rendering:{[@{group_name}]:{"$add":@{updated_groups_to_js(changed)}}}}}));}
                if surface.marked()&&!on_intersection {
                    let changed=self.structure_marker_grouper.update(Some(id),None);
                    js!{@(no_return) window.cbReactApp.boundSetState(oldState=>update(oldState,{transport:{rendering:{structureMarkerGroups:{"$add":@{updated_groups_to_js(changed)}}}}}));}
                }
            }
            return;
        }
        if is_switch {
            if !surface.marked() { return; }
            let updated_lane_marker_gaps_groups =
                self.lane_marker_gaps_grouper.update(Some(id), None);

            js! { @(no_return)
                window.cbReactApp.boundSetState(oldState => update(oldState, {
                    transport: {rendering: {
                        laneMarkerGapGroups: {
                            "$add": @{updated_groups_to_js(
                                updated_lane_marker_gaps_groups
                            )}
                        }
                    }}
                }));
            }
        } else {
            let updated_asphalt_groups = self.surface_groupers.get_mut(&surface).unwrap().update(Some(id), None);

            let group_name = format!("lane{}Groups", surface.name());
            if on_intersection || !surface.marked() {
                js! { @(no_return)
                    window.cbReactApp.boundSetState(oldState => update(oldState, {
                        transport: {rendering: {
                            [@{group_name}]: {
                                "$add": @{updated_groups_to_js(
                                    updated_asphalt_groups
                                )}
                            }
                        }}
                    }));
                }
            } else {
                let updated_lane_marker_groups = self.lane_marker_grouper.update(Some(id), None);
                js! { @(no_return)
                    window.cbReactApp.boundSetState(oldState => update(oldState, {
                        transport: {rendering: {
                            [@{group_name}]: {
                                "$add": @{updated_groups_to_js(
                                    updated_asphalt_groups
                                )}
                            },
                            laneMarkerGroups: {
                                "$add": @{updated_groups_to_js(
                                    updated_lane_marker_groups
                                )}
                            }
                        }}
                    }));
                }
            }
        }
    }

    fn on_car_info(&mut self, from_lane: RawID, infos: &CVec<CarRenderInfo>, signal: Option<SignalRenderInfo>, _: &mut World) {
        if let Some(info) = signal { self.signal_buffers.insert(from_lane, info); }
        else { self.signal_buffers.remove(&from_lane); }
        // The line number takes the place of the colour; see busMesh.js.
        let buses: Vec<_> = infos.iter().filter_map(|info| info.bus.map(|line| (info.trip, Instance {
            instance_position: [info.position[0], info.position[1], info.elevation],
            instance_direction: info.direction,
            instance_color: [f32::from(line), 0.0, 0.0],
        }))).collect();
        if buses.is_empty() { self.bus_instance_buffers.remove(&from_lane); } else { self.bus_instance_buffers.insert(from_lane, buses); }
        let colored = infos
            .iter()
            .filter(|info| info.bus.is_none())
            .map(|render_info| (render_info.vehicle.map(vehicle_key),Instance {
                instance_position: [render_info.position[0], render_info.position[1], render_info.elevation],
                instance_direction: render_info.direction,
                instance_color: render_info.vehicle.map(|v|vehicle_color(v,&self.car_colors)).unwrap_or_else(||self.car_colors[render_info.trip.as_raw().instance_id as usize % self.car_colors.len()]),
            }))
            .collect();
        self.car_instance_buffers.insert(from_lane, colored);
    }

    fn on_lane_status(&mut self, request_id: u32, from_lane: RawID, status: &LaneStatusInfo, _: &mut World) {
        if request_id == self.status_request_id {
            self.status_buffer.insert(from_lane, status.clone());
            self.status_dirty = true;
        }
    }
}

// Read-only live topology inspector; demand-driven, not a continuous broadcast.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn request_transport_status(request_id: u32) {
    let system = unsafe { &mut *SYSTEM };
    let world = &mut system.world();
    BrowserTransportUIID::local_first(world).begin_status_request(request_id, world);
}

// Explicit route diagnostic: creates a normal simulated Trip, never a decorative
// car. It is not called by gameplay or natural-demand tests.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn debug_request_route_trip(from: Serde<LaneID>, to: Serde<LaneID>, ticks: u32) -> Serde<TripID> {
    let system = unsafe { &mut *SYSTEM };
    let world = &mut system.world();
    let listener: TripListenerID = BrowserTransportUIID::local_first(world).into();
    Serde(TripID::spawn(from.0.into(), to.0.into(), Some(listener), None, Instant::new(ticks as usize), world))
}

#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn debug_request_parking_snapshot(request_id:u32){
    let system=unsafe{&mut *SYSTEM};let world=&mut system.world();
    ParkingDirectoryID::global_first(world).get_snapshot(request_id,BrowserTransportUIID::local_first(world).into(),world);
}

impl TripListener for BrowserTransportUI {
    fn trip_created(&mut self, trip: TripID, _: &mut World) {
        js! { @(no_return) window.cbReactApp.boundSetState(oldState => update(oldState, {transport:{diagnostics:{routeResults:{[@{Serde(trip)}]:{"$set": {fate:"Pending"}}}}}})); }
    }
    fn trip_result(&mut self, trip: TripID, result: TripResult, source: RoughLocationID, destination: RoughLocationID, _: &mut World) {
        let fate = format!("{:?}", result.fate);
        js! { @(no_return) window.cbReactApp.boundSetState(oldState => update(oldState, {transport:{diagnostics:{routeResults:{[@{Serde(trip)}]:{"$set": {fate:@{fate},source:@{Serde(source)},destination:@{Serde(destination)}}}}}}})); }
    }
}

mod active_mobility;
mod transit;
mod kay_auto;
pub use self::kay_auto::*;

pub fn setup(system: &mut ActorSystem) {
    system.register::<BrowserTransportUI>();
    auto_setup(system);
    active_mobility::setup(system);
    transit::setup(system);
}

pub fn spawn(world: &mut World) {
    BrowserTransportUIID::spawn(world);
    active_mobility::spawn(world);
    transit::spawn(world);
}
