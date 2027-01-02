use compact::CVec;
use kay::{ActorSystem, World, Fate, Actor, TypedID};
use descartes::{
    N, P2, Band, LinePath, ClosedLinePath, Segment, RoughEq, Intersect, WithUniqueOrthogonal,
};
use itertools::Itertools;
use ordered_float::OrderedFloat;

use super::lane::{Lane, LaneID, SwitchLane, SwitchLaneID};
use super::lane::connectivity::Interaction;
use super::microtraffic::LaneLikeID;
use super::active_mobility::ActiveMobilityID;

use cb_planning::{Prototype, PrototypeID};
use super::lane::grade::LaneGrade;
use super::transport_planning::vertical_planning::RoadLevel;
use cb_planning::construction::{Constructable, ConstructableID};
use planning::{CBConstructionID, CBPrototypeKind};
use super::transport_planning::{
    RoadPrototype, LanePrototype, SwitchLanePrototype, IntersectionPrototype, RoadSurface,
};

use cb_util::log::debug;
const LOG_T: &str = "Transport Construction";

use dimensions::{LANE_CONNECTION_TOLERANCE, MAX_SWITCHING_LANE_DISTANCE, MIN_SWITCHING_LANE_LENGTH};

impl RoadPrototype {
    pub fn construct(
        &self,
        prototype: PrototypeID,
        report_to: CBConstructionID,
        world: &mut World,
    ) -> CVec<ConstructableID<CBPrototypeKind>> {
        match *self {
            RoadPrototype::GradeLane(ref lane,grade)=>RoadPrototype::Lane(lane.clone()).construct_with_grade(grade,report_to,world),
            RoadPrototype::GradeSwitch(ref lane,grade)=>RoadPrototype::SwitchLane(lane.clone()).construct_with_grade(grade,report_to,world),
            RoadPrototype::GradeIntersection(ref i,grade)=>RoadPrototype::Intersection(i.clone()).construct_with_grade(grade,report_to,world),
            _=>self.construct_with_grade(LaneGrade::flat(prototype,RoadLevel::Ground),report_to,world)
        }
    }

    /// Research entry point used only by the isolated native actor harness.
    /// No ordinary gameplay plan currently yields any elevated actor.
    pub(crate) fn construct_with_grade(&self, grade:LaneGrade, report_to:CBConstructionID, world:&mut World)
        -> CVec<ConstructableID<CBPrototypeKind>> {
        match *self {
            RoadPrototype::Lane(LanePrototype(ref path, _, surface)) => {
                vec![
                    LaneID::spawn_and_connect(path.clone(), false, false, CVec::new(), surface, grade, report_to, world)
                        .into(),
                ]
                .into()
            }
            RoadPrototype::SwitchLane(SwitchLanePrototype(ref path, surface)) => {
                vec![SwitchLaneID::spawn_and_connect(path.clone(), surface, grade, report_to, world).into()].into()
            }
            RoadPrototype::Intersection(ref intersection) => {
                let signal_controlled = intersection.is_signalized_junction();
                let ids = intersection.connecting_lanes
                    .values()
                    .flat_map(|group| {
                        group
                            .iter()
                            .map(|&LanePrototype(ref path, ref timings, surface)| {
                                LaneID::spawn_and_connect(
                                    path.clone(),
                                    true,
                                    signal_controlled,
                                    timings.clone(),
                                    surface,
                                    grade,
                                    report_to,
                                    world,
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>();

                if intersection.is_roundabout() {
                    let paths = intersection.connecting_lanes.values()
                        .flat_map(|group| group.iter().map(|lane| lane.0.clone()));
                    let lanes = ids.iter().cloned().zip(paths).collect::<Vec<_>>();
                    for (reporter, rule) in super::transport_planning::roundabout::yield_rules(&lanes) {
                        reporter.add_yield_rule(rule, world);
                    }
                    return ids.into_iter().map(std::convert::Into::into).collect();
                }

                for id in &ids {
                    id.start_connecting_overlaps(
                        ids.iter().filter(|&other| other != id).cloned().collect(),
                        world,
                    )
                }

                ids.into_iter().map(std::convert::Into::into).collect()
            }
            RoadPrototype::PavedArea(_) | RoadPrototype::StructureReservation(_) => CVec::new(),
            RoadPrototype::GradeLane(..)|RoadPrototype::GradeSwitch(..)|RoadPrototype::GradeIntersection(..)=>unreachable!("grade prototype must dispatch through normal construct"),
        }
    }
}

impl Constructable<CBPrototypeKind> for Lane {
    fn morph(
        &mut self,
        new_prototype: &Prototype<CBPrototypeKind>,
        report_to: CBConstructionID,
        world: &mut World,
    ) {
        self.construction.grade.prototype = new_prototype.id;
        report_to.action_done(self.id_as(), world);
    }
    fn destruct(&mut self, report_to: CBConstructionID, world: &mut World) -> Fate {
        self.unbuild(report_to, world);
        Fate::Live
    }
}

impl Constructable<CBPrototypeKind> for SwitchLane {
    fn morph(
        &mut self,
        new_prototype: &Prototype<CBPrototypeKind>,
        report_to: CBConstructionID,
        world: &mut World,
    ) {
        self.construction.grade.prototype = new_prototype.id;
        report_to.action_done(self.id_as(), world);
    }
    fn destruct(&mut self, report_to: CBConstructionID, world: &mut World) -> Fate {
        self.unbuild(report_to, world);
        Fate::Live
    }
}

#[derive(Compact, Clone)]
pub struct ConstructionInfo {
    pub length: f32,
    pub path: LinePath,
    pub grade: LaneGrade,
    pub progress: f32,
    pub(crate) unbuilding_for: Option<CBConstructionID>,
    disconnects_remaining: u8,
}

impl ConstructionInfo {
    pub fn from_path(path: LinePath, grade: LaneGrade) -> Self {
        ConstructionInfo {
            length: path.length(),
            path,
            grade,
            progress: 0.0,
            unbuilding_for: None,
            disconnects_remaining: 0,
        }
    }
}

use fnv::FnvHashMap;

// TODO: not thread safe for now
static mut MEMOIZED_BANDS_OUTLINES: Option<FnvHashMap<LaneLikeID, (Band, ClosedLinePath)>> = None;

impl Lane {
    pub fn spawn_and_connect(
        id: LaneID,
        path: &LinePath,
        on_intersection: bool,
        signal_controlled: bool,
        timings: &CVec<bool>,
        surface: RoadSurface,
        grade: LaneGrade,
        report_to: CBConstructionID,
        world: &mut World,
    ) -> Lane {
        LaneID::global_broadcast(world).connect(
            id,
            path.start(),
            path.end(),
            path.length(),
            grade,
            true,
            world,
        );
        if !on_intersection && grade.is_flat() {
            SwitchLaneID::global_broadcast(world).connect_switch_to_normal(id, path.clone(), grade, world);
            ActiveMobilityID::global_first(world).register_lane(id.into(), path.clone(), world);
        }
        report_to.action_done(id.into(), world);
        Lane::spawn(id, path, on_intersection, signal_controlled, timings, surface, grade, world)
    }

    pub fn add_yield_rule(&mut self, rule: Interaction, _: &mut World) {
        self.connectivity.interactions.push(rule);
    }

    pub fn start_connecting_overlaps(&mut self, lanes: &CVec<LaneID>, world: &mut World) {
        for &lane_id in lanes.iter() {
            lane_id.connect_overlaps(self.id, self.construction.path.clone(), self.construction.grade, true, world);
        }
    }

    pub fn connect(
        &mut self,
        other_id: LaneID,
        other_start: P2,
        other_end: P2,
        other_length: N,
        other_grade: LaneGrade,
        reply_needed: bool,
        world: &mut World,
    ) {
        if other_id == self.id {
            return;
        };

        let mut connected = false;

        if self.construction.grade.allows_next(other_grade) && other_start.rough_eq_by(self.construction.path.end(), LANE_CONNECTION_TOLERANCE) {
            connected = true;

            let already_a_partner =
                self.connectivity
                    .interactions
                    .iter()
                    .any(|interaction| match *interaction {
                        Interaction::Next { next, .. } => next == other_id,
                        _ => false,
                    });
            if !already_a_partner {
                self.connectivity.interactions.push(Interaction::Next {
                    next: other_id,
                    green: false,
                });
            }

            ::transport::pathfinding::Link::on_connect(self);
        }

        if other_grade.allows_next(self.construction.grade) && other_end.rough_eq_by(self.construction.path.start(), LANE_CONNECTION_TOLERANCE) {
            connected = true;

            let already_a_partner =
                self.connectivity
                    .interactions
                    .iter()
                    .any(|interaction| match *interaction {
                        Interaction::Previous { previous, .. } => previous == other_id,
                        _ => false,
                    });
            if !already_a_partner {
                self.connectivity.interactions.push(Interaction::Previous {
                    previous: other_id,
                    previous_length: other_length,
                });
            }

            ::transport::pathfinding::Link::on_connect(self);
        }

        if reply_needed && connected {
            let path = &self.construction.path;
            other_id.connect(
                self.id,
                path.start(),
                path.end(),
                path.length(),
                self.construction.grade,
                false,
                world,
            );
        }
    }

    pub fn connect_overlaps(
        &mut self,
        other_id: LaneID,
        other_path: &LinePath,
        other_grade: LaneGrade,
        reply_needed: bool,
        world: &mut World,
    ) {
        if !self.construction.grade.can_share_level(other_grade) { return; }
        if pass_each_other(&self.construction.path, other_path) {
            if reply_needed {
                other_id.connect_overlaps(self.id, self.construction.path.clone(), self.construction.grade, false, world);
            }
            return;
        }
        let &(ref lane_band, ref lane_outline) = {
            let band = Band::new(self.construction.path.clone(), 4.5);
            let outline = band.outline();
            &(band, outline)
        };

        let &(ref other_band, ref other_outline) = {
            let band = Band::new(other_path.clone(), 4.5);
            let outline = band.outline();
            &(band, outline)
        };

        // TODO: memoize bands as externals in lane itself

        // let &(ref lane_band, ref lane_outline) = unsafe {
        //     MEMOIZED_BANDS_OUTLINES
        //         .get_or_insert_with(FnvHashMap::default)
        //         .entry(self.id_as())
        //         .or_insert_with(|| {
        //             let band = Band::new(self.construction.path.clone(), 4.5);
        //             let outline = band.outline();
        //             (band, outline)
        //         }) as &(Band, ClosedLinePath)
        // };

        // let &(ref other_band, ref other_outline) = unsafe {
        //     MEMOIZED_BANDS_OUTLINES
        //         .get_or_insert_with(FnvHashMap::default)
        //         .entry(other_id.into())
        //         .or_insert_with(|| {
        //             let band = Band::new(other_path.clone(), 4.5);
        //             let outline = band.outline();
        //             (band, outline)
        //         }) as &(Band, ClosedLinePath)
        // };

        let intersections = (lane_outline, other_outline).intersect();
        if intersections.len() >= 2 {
            if let ::itertools::MinMaxResult::MinMax(
                (entry_intersection, entry_distance),
                (exit_intersection, exit_distance),
            ) = intersections
                .iter()
                .map(|intersection| {
                    (
                        intersection,
                        lane_band.outline_distance_to_path_distance(intersection.along_a),
                    )
                })
                .minmax_by_key(|&(_, distance)| OrderedFloat(distance))
            {
                let other_entry_distance =
                    other_band.outline_distance_to_path_distance(entry_intersection.along_b);
                let other_exit_distance =
                    other_band.outline_distance_to_path_distance(exit_intersection.along_b);

                // Where a road goes on with fewer lanes, one lane at a time may
                // merge; cars next to each other would end up in one place.
                let lane_ends = !self.signal_controlled
                    && (other_path.end() - self.construction.path.end()).norm() < 0.1;
                let can_weave = !lane_ends && (other_path
                    .direction_along(other_entry_distance)
                    .rough_eq_by(self.construction.path.direction_along(entry_distance), 0.1)
                    || other_path
                        .direction_along(other_exit_distance)
                        .rough_eq_by(self.construction.path.direction_along(exit_distance), 0.1));

                self.connectivity
                    .interactions
                    .push(Interaction::Conflicting {
                        conflicting: other_id,
                        start: if lane_ends { 0.0 } else { entry_distance },
                        conflicting_start: if lane_ends { 0.0 } else { other_entry_distance.min(other_exit_distance) },
                        end: if lane_ends { self.construction.length } else { exit_distance },
                        conflicting_end: if lane_ends { other_path.length() } else { other_exit_distance.max(other_entry_distance) },
                        can_weave,
                    });
            } else {
                panic!("both entry and exit should exist")
            }
        }

        if reply_needed {
            other_id.connect_overlaps(self.id, self.construction.path.clone(), self.construction.grade, false, world);
        }
    }

    pub fn connect_to_switch(&mut self, other_id: SwitchLaneID, world: &mut World) {
        if self.construction.grade.is_flat() { other_id.connect_switch_to_normal(self.id, self.construction.path.clone(), self.construction.grade, world); }
    }

    pub fn add_switch_lane_interaction(&mut self, interaction: Interaction, _: &mut World) {
        let already_a_partner = self
            .connectivity
            .interactions
            .iter()
            .any(|existing| existing.direct_partner() == interaction.direct_partner());
        if !already_a_partner {
            self.connectivity.interactions.push(interaction);
            ::transport::pathfinding::Link::on_connect(self);
        }
    }
}

use transport::pathfinding::trip::{TripResult, TripFate};

/// Oncoming traffic that stays in its own lane. Without this, two short road
/// pieces can wait for each other's oncoming cars forever.
fn pass_each_other(a: &LinePath, b: &LinePath) -> bool {
    const CLEAR: f32 = 3.2;
    let steps = |path: &LinePath| {
        let count = path.length().ceil().max(1.0) as usize;
        let step = path.length() / count as f32;
        (0..count + 1).map(|i| (path.along(i as f32 * step), path.direction_along(i as f32 * step))).collect::<Vec<_>>()
    };
    let (a, b) = (steps(a), steps(b));
    a.iter().all(|from| b.iter().all(|to| from.1.dot(&to.1) < -0.7 && (from.0 - to.0).norm() > CLEAR))
}

impl Lane {
    pub fn disconnect(&mut self, other_id: LaneID, world: &mut World) {
        self.connectivity
            .interactions
            .retain(|interaction| interaction.direct_lane_partner() != Some(other_id));

        self.microtraffic.obstacles.drain();

        // Nobody can go on from a lane that is about to disappear.
        let location_now = if self.construction.unbuilding_for.is_some() {
            None
        } else {
            Some(self.id_as())
        };

        for car in self.microtraffic.cars.drain().chain(self.microtraffic.joining.drain()) {
            car.trip.finish(
                TripResult {
                    location_now,
                    fate: TripFate::HopDisconnected,
                },
                world,
            );
        }

        ::transport::pathfinding::Link::on_disconnect(self);
        self.drop_disconnected_landmark(world);
        other_id.on_confirm_disconnect(world);
    }

    pub fn disconnect_switch(&mut self, other_id: SwitchLaneID, world: &mut World) {
        self.connectivity
            .interactions
            .retain(|interaction| interaction.direct_switch_partner() != Some(other_id));

        self.microtraffic.obstacles.drain();

        // Nobody can go on from a lane that is about to disappear.
        let location_now = if self.construction.unbuilding_for.is_some() {
            None
        } else {
            Some(self.id_as())
        };

        for car in self.microtraffic.cars.drain().chain(self.microtraffic.joining.drain()) {
            car.trip.finish(
                TripResult {
                    location_now,
                    fate: TripFate::HopDisconnected,
                },
                world,
            );
        }

        ::transport::pathfinding::Link::on_disconnect(self);
        self.drop_disconnected_landmark(world);
        other_id.on_confirm_disconnect(world);
    }

    pub fn unbuild(&mut self, report_to: CBConstructionID, world: &mut World) -> Fate {
        let mut disconnects_remaining = 0;

        for lane in self
            .connectivity
            .interactions
            .iter()
            .filter_map(Interaction::direct_lane_partner)
            .unique()
        {
            lane.disconnect(self.id, world);
            disconnects_remaining += 1;
        }

        for switch_lane in self
            .connectivity
            .interactions
            .iter()
            .filter_map(Interaction::direct_switch_partner)
            .unique()
        {
            switch_lane.disconnect(self.id, world);
            disconnects_remaining += 1;
        }

        super::ui::on_unbuild(self, world);
        unsafe {
            MEMOIZED_BANDS_OUTLINES
                .get_or_insert_with(FnvHashMap::default)
                .remove(&self.id_as());
        }

        if disconnects_remaining == 0 {
            self.finalize(report_to, world);
            Fate::Die
        } else {
            self.construction.disconnects_remaining = disconnects_remaining;
            self.construction.unbuilding_for = Some(report_to);
            Fate::Live
        }
    }

    pub fn on_confirm_disconnect(&mut self, world: &mut World) -> Fate {
        self.construction.disconnects_remaining -= 1;
        if self.construction.disconnects_remaining == 0 {
            self.finalize(
                self.construction
                    .unbuilding_for
                    .expect("should be unbuilding"),
                world,
            );
            Fate::Die
        } else {
            Fate::Live
        }
    }
}

impl Lane {
    fn finalize(&self, report_to: CBConstructionID, world: &mut World) {
        report_to.action_done(self.id_as(), world);
        ActiveMobilityID::global_first(world).remove_lane(self.id_as(), world);

        for car in self.microtraffic.cars.iter().chain(self.microtraffic.joining.iter()) {
            car.trip.finish(
                TripResult {
                    location_now: None,
                    fate: TripFate::LaneUnbuilt,
                },
                world,
            );
        }

        ::transport::pathfinding::road_pathfinding::on_unbuild(self, world);
    }
}

use land_use::buildings::{BuildingID};
use dimensions::LANE_DISTANCE;
use transport::pathfinding::PreciseLocation;

impl Lane {
    pub fn try_reconnect_building(
        &mut self,
        building: BuildingID,
        lot_position: P2,
        world: &mut World,
    ) {
        if let Some(location) = self.pathfinding.location {
            if !self.connectivity.on_intersection && self.construction.grade.has_ground_frontage() {
                let path = &self.construction.path;
                let distance = path.distance_to(lot_position);

                debug(
                    LOG_T,
                    format!(
                        "Building {:?} lane {:?} distance: {}",
                        building, self.id, distance
                    ),
                    self.id(),
                    world,
                );

                if distance <= 3.0 * LANE_DISTANCE {
                    if let Some((offset, projected_point)) =
                        path.project_with_max_distance(lot_position, 0.5, 3.0 * LANE_DISTANCE)
                    {
                        debug(LOG_T, format!("Projected: {}", offset), self.id(), world);
                        building.reconnect(
                            PreciseLocation { location, offset },
                            projected_point,
                            world,
                        );
                    }
                }
            }
        }
    }
}

impl SwitchLane {
    pub fn spawn_and_connect(
        id: SwitchLaneID,
        path: &LinePath,
        surface: RoadSurface,
        grade: LaneGrade,
        report_to: CBConstructionID,
        world: &mut World,
    ) -> SwitchLane {
        LaneID::global_broadcast(world).connect_to_switch(id, world);
        if grade.is_flat() {
            ActiveMobilityID::global_first(world).register_lane(id.into(), path.clone(), world);
        }

        let lane = SwitchLane::spawn(id, path, surface, grade, world);
        super::ui::on_build_switch(&lane, world);

        report_to.action_done(id.into(), world);

        lane
    }

    pub fn connect_switch_to_normal(
        &mut self,
        other_id: LaneID,
        other_path: &LinePath,
        other_grade: LaneGrade,
        world: &mut World,
    ) {
        if !self.construction.grade.can_share_level(other_grade) { return; }
        let projections = (
            other_path.project_with_max_distance(
                self.construction.path.start(),
                MAX_SWITCHING_LANE_DISTANCE,
                MAX_SWITCHING_LANE_DISTANCE,
            ),
            other_path.project_with_max_distance(
                self.construction.path.end(),
                MAX_SWITCHING_LANE_DISTANCE,
                MAX_SWITCHING_LANE_DISTANCE,
            ),
        );
        if let (
            Some((start_on_other_distance, start_on_other)),
            Some((end_on_other_distance, end_on_other)),
        ) = projections
        {
            if start_on_other_distance < end_on_other_distance
                && end_on_other_distance - start_on_other_distance > MIN_SWITCHING_LANE_LENGTH
                && start_on_other
                    .rough_eq_by(self.construction.path.start(), MAX_SWITCHING_LANE_DISTANCE)
                && end_on_other.rough_eq_by(self.construction.path.end(), 3.0)
            {
                let mut distance_covered = 0.0;
                let distance_map = self
                    .construction
                    .path
                    .segments()
                    .map(|segment| {
                        distance_covered += segment.length();
                        let segment_end_on_other_distance = other_path
                            .project_with_tolerance(segment.end(), MAX_SWITCHING_LANE_DISTANCE)
                            .expect("should contain switch lane segment end")
                            .0;
                        (
                            distance_covered,
                            segment_end_on_other_distance - start_on_other_distance,
                        )
                    })
                    .collect();

                let other_is_right = (start_on_other - self.construction.path.start())
                    .dot(&self.construction.path.start_direction().orthogonal_right())
                    > 0.0;

                if other_is_right {
                    self.connectivity.right =
                        Some((other_id, start_on_other_distance, end_on_other_distance));
                    self.connectivity.right_distance_map = distance_map;
                } else {
                    self.connectivity.left =
                        Some((other_id, start_on_other_distance, end_on_other_distance));
                    self.connectivity.left_distance_map = distance_map;
                }

                if let (
                    Some((left, left_start_on_other_distance, left_end_on_other_distance)),
                    Some((right, right_start_on_other_distance, right_end_on_other_distance)),
                ) = (self.connectivity.left, self.connectivity.right)
                {
                    left.add_switch_lane_interaction(
                        Interaction::Switch {
                            via: self.id,
                            to: right,
                            start: left_start_on_other_distance,
                            end: left_end_on_other_distance,
                            is_left: false,
                        },
                        world,
                    );

                    right.add_switch_lane_interaction(
                        Interaction::Switch {
                            via: self.id,
                            to: left,
                            start: right_start_on_other_distance,
                            end: right_end_on_other_distance,
                            is_left: true,
                        },
                        world,
                    );
                }
            }
        }
    }
}

impl SwitchLane {
    pub fn disconnect(&mut self, other: LaneID, world: &mut World) {
        self.connectivity.left = self
            .connectivity
            .left
            .filter(|(left_id, ..)| *left_id != other);
        self.connectivity.right = self
            .connectivity
            .right
            .filter(|(right_id, ..)| *right_id != other);
        other.on_confirm_disconnect(world);
    }

    pub fn unbuild(&mut self, report_to: CBConstructionID, world: &mut World) -> Fate {
        self.construction.disconnects_remaining = 0;

        if let (Some((left_id, ..)), Some((right_id, ..))) =
            (self.connectivity.left, self.connectivity.right)
        {
            left_id.disconnect_switch(self.id, world);
            right_id.disconnect_switch(self.id, world);
            self.construction.disconnects_remaining = 2;
        }

        super::ui::on_unbuild_switch(self, world);
        if self.construction.disconnects_remaining == 0 {
            self.finalize(report_to, world);
            Fate::Die
        } else {
            self.construction.unbuilding_for = Some(report_to);
            Fate::Live
        }
    }

    pub fn on_confirm_disconnect(&mut self, world: &mut World) -> Fate {
        self.construction.disconnects_remaining -= 1;
        if self.construction.disconnects_remaining == 0 {
            self.finalize(
                self.construction
                    .unbuilding_for
                    .expect("should be unbuilding"),
                world,
            );
            Fate::Die
        } else {
            Fate::Live
        }
    }
}

impl SwitchLane {
    fn finalize(&self, report_to: CBConstructionID, world: &mut World) {
        report_to.action_done(self.id_as(), world);
        ActiveMobilityID::global_first(world).remove_lane(self.id_as(), world);

        for car in &self.microtraffic.cars {
            car.trip.finish(
                TripResult {
                    location_now: None,
                    fate: TripFate::LaneUnbuilt,
                },
                world,
            );
        }
    }
}

pub fn setup(system: &mut ActorSystem) {
    auto_setup(system);
}

mod kay_auto;
pub use self::kay_auto::*;
