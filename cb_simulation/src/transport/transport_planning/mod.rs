use compact::{CHashMap, CVec};
use descartes::{
    N, P2, V2, EditArcLinePath, Band, LinePath, ClosedLinePath, Area, Intersect,
    WithUniqueOrthogonal, RoughEq, PointContainer, AreaError, ArcOrLineSegment, Segment,
    AreaEmbedding, AreaFilter, ResolutionStrategy, Closedness, VecLike, Corner
};
use ordered_float::OrderedFloat;

use cb_planning::{
    VersionedGesture, StepID, PrototypeID, PlanHistory, PlanResult, Prototype, GestureID,
};
use planning::{CBPrototypeKind, CBGestureIntent};

mod intersection_connections;
mod junction_markings;
pub mod roundabout;
pub mod roundabout_site;
use self::roundabout::RoundaboutIntent;
pub mod smooth_path;
pub mod vertical_planning;
use self::vertical_planning::{RoadSectionKey, RoadVerticalProfile};
use super::lane::grade::LaneGrade;
use dimensions::{
    LANE_DISTANCE, CENTER_LANE_DISTANCE, MIN_SWITCHING_LANE_LENGTH,
    SWITCHING_LANE_OVERLAP_TOLERANCE,
};

/// Visual surface of a road; does not change speeds or lane geometry.
#[derive(Copy, Clone, Debug, Serialize, Deserialize, Hash, Eq, PartialEq, Ord, PartialOrd)]
pub enum RoadSurface { Dirt, Gravel, Asphalt }

impl Default for RoadSurface { fn default() -> Self { RoadSurface::Asphalt } }
impl RoadSurface {
    pub const ALL: [RoadSurface; 3] = [RoadSurface::Asphalt, RoadSurface::Gravel, RoadSurface::Dirt];
    pub fn marked(self) -> bool { self == RoadSurface::Asphalt }
    pub fn name(self) -> &'static str { match self { RoadSurface::Asphalt => "Asphalt", RoadSurface::Gravel => "Gravel", RoadSurface::Dirt => "Dirt" } }
}

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct RoadLaneConfig {
    pub n_lanes_forward: u8,
    pub n_lanes_backward: u8,
    #[serde(default)]
    pub surface: RoadSurface,
}

impl RoadLaneConfig {
    pub fn bounded(forward: usize, backward: usize, surface: RoadSurface) -> Self {
        let mut f = forward.min(6) as u8;
        let b = backward.min(6) as u8;
        if f == 0 && b == 0 { f = 1; }
        RoadLaneConfig { n_lanes_forward: f, n_lanes_backward: b, surface }
    }
    pub fn normalized(self) -> Self {
        Self::bounded(self.n_lanes_forward as usize, self.n_lanes_backward as usize, self.surface)
    }
}

#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub struct RoadIntent {
    pub path: EditArcLinePath,
    pub lane_config: RoadLaneConfig,
    /// Native vertical profile. Experimental schema only; invalid spans fail closed.
    #[serde(default)]
    pub vertical: RoadVerticalProfile,
}

impl RoadIntent {
    pub fn new<V: Into<VecLike<Corner>>>(corners: V, lane_config: RoadLaneConfig) -> Self {
        RoadIntent { path: EditArcLinePath::new(corners, ResolutionStrategy::AssumeSmooth, Closedness::NeverClosed), lane_config: lane_config.normalized(), vertical: RoadVerticalProfile::Ground }
    }
    pub fn with_vertical_profile(mut self, vertical: RoadVerticalProfile) -> Self {
        self.vertical = vertical;
        self
    }
}

#[derive(Compact, Clone, Serialize, Deserialize, Debug)]
pub enum RoadPrototype {
    Lane(LanePrototype),
    SwitchLane(SwitchLanePrototype),
    Intersection(IntersectionPrototype),
    PavedArea(Area),
    /// A physical structure/approach footprint, never drivable ground frontage.
    StructureReservation(Area),
    // Explicit, schema-changing actual runtime actor prototypes. Grade-bearing
    // actors never morph: changed seam ID references require reconstruction.
    GradeLane(LanePrototype,LaneGrade),
    GradeSwitch(SwitchLanePrototype,LaneGrade),
    GradeIntersection(IntersectionPrototype,LaneGrade),
}

impl RoadPrototype {
    pub fn morphable_from(&self, other: &RoadPrototype) -> bool {
        match (self, other) {
            (&RoadPrototype::Lane(ref lane_1), &RoadPrototype::Lane(ref lane_2)) => {
                lane_1.morphable_from(lane_2)
            }
            (&RoadPrototype::SwitchLane(ref lane_1), &RoadPrototype::SwitchLane(ref lane_2)) => {
                lane_1.morphable_from(lane_2)
            }
            (
                &RoadPrototype::Intersection(ref intersection_1),
                &RoadPrototype::Intersection(ref intersection_2),
            ) => intersection_1.morphable_from(intersection_2),
            _ => false,
        }
    }
}

#[derive(Compact, Clone, Serialize, Deserialize, Debug)]
pub struct LanePrototype(pub LinePath, pub CVec<bool>, pub RoadSurface);

impl LanePrototype {
    pub fn morphable_from(&self, other: &LanePrototype) -> bool {
        match (self, other) {
            (
                &LanePrototype(ref path_1, ref timings_1, surface_1),
                &LanePrototype(ref path_2, ref timings_2, surface_2),
            ) => path_1.rough_eq_by(path_2, 0.05) && timings_1[..] == timings_2[..] && surface_1 == surface_2,
        }
    }
}

#[derive(Compact, Clone, Serialize, Deserialize, Debug)]
pub struct SwitchLanePrototype(pub LinePath, pub RoadSurface);

impl SwitchLanePrototype {
    pub fn morphable_from(&self, other: &SwitchLanePrototype) -> bool {
        match (self, other) {
            (&SwitchLanePrototype(ref path_1, surface_1), &SwitchLanePrototype(ref path_2, surface_2)) => {
                path_1.rough_eq_by(path_2, 0.05) && surface_1 == surface_2
            }
        }
    }
}

#[derive(Copy, Clone, Serialize, Deserialize, Debug)]
pub struct ConnectionRole {
    straight: bool,
    u_turn: bool,
    inner_turn: bool,
    outer_turn: bool,
}

#[derive(Compact, Clone, Serialize, Deserialize, Debug)]
pub struct IntersectionConnector {
    position: P2,
    direction: V2,
    role: ConnectionRole,
}

impl IntersectionConnector {
    fn new(position: P2, direction: V2) -> Self {
        IntersectionConnector {
            position,
            direction,
            role: ConnectionRole {
                straight: false,
                u_turn: false,
                inner_turn: false,
                outer_turn: false,
            },
        }
    }
}

#[derive(Copy, Clone, Hash, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct GestureSideID(i16);

impl GestureSideID {
    pub fn new_forward(gesture_idx: usize) -> Self {
        GestureSideID((gesture_idx + 1) as i16)
    }

    pub fn new_backward(gesture_idx: usize) -> Self {
        GestureSideID(-((gesture_idx + 1) as i16))
    }
}

#[derive(Compact, Clone, Serialize, Deserialize, Debug)]
pub struct IntersectionPrototype {
    area: Area,
    pub surface: RoadSurface,
    incoming: CHashMap<GestureSideID, CVec<IntersectionConnector>>,
    outgoing: CHashMap<GestureSideID, CVec<IntersectionConnector>>,
    pub connecting_lanes: CHashMap<(GestureSideID, GestureSideID), CVec<LanePrototype>>,
}

impl IntersectionPrototype {
    pub fn blocking_area(&self)->&Area { &self.area }
    pub fn is_roundabout(&self) -> bool {
        self.connecting_lanes.get(roundabout::key()).is_some()
    }
    // Caps and simple two-approach continuations can have internal conflict
    // timings, but should not gain roadside traffic lights. Count distinct
    // physical approach directions from actual connectors.
    pub fn is_signalized_junction(&self) -> bool {
        if self.is_roundabout() { return false; }
        let incoming = self.incoming.values().filter_map(|group| group.first()).map(|c| c.direction);
        let outgoing = self.outgoing.values().filter_map(|group| group.first()).map(|c| -c.direction);
        let mut approaches: Vec<V2> = Vec::new();
        for direction in incoming.chain(outgoing) {
            if !approaches.iter().any(|d| d.dot(&direction) > 0.88) { approaches.push(direction); }
        }
        approaches.len() >= 3
    }

    /// Mark only real, straight, one-to-one connector lanes at a degree-two
    /// continuation. This is purely visual: lane selection, paths, timings,
    /// prototypes, construction and routing remain exactly as before.
    pub fn straight_join_marking_paths(&self, roads: &[RoadLaneConfig]) -> Vec<&LinePath> {
        if !self.surface.marked() { return Vec::new(); }
        const ALIGN: N = 0.995;
        const LATERAL_TOLERANCE: N = 0.15;
        let mut approaches: Vec<(i16, V2)> = Vec::new();
        // Incoming directions point inward; negate outgoing directions.
        // Match physical gesture AND approach so parallel/overlapping roads
        // cannot masquerade as a two-ended continuation.
        for (id, connectors, inward) in self.incoming.pairs().map(|(id, c)| (id, c, true))
            .chain(self.outgoing.pairs().map(|(id,c)| (id,c,false))) {
            let first = match connectors.first() { Some(c) => c, None => continue };
            let direction = if inward { first.direction } else { -first.direction };
            if connectors.iter().any(|c| c.direction.dot(&first.direction) < ALIGN) { return Vec::new(); }
            let road = id.0.abs();
            if road == 0 || !roads.get((road-1) as usize).map(|config| config.surface.marked()).unwrap_or(false) {
                return Vec::new(); // No painted line into a gravel or dirt road.
            }
            if !approaches.iter().any(|(r,d)| *r == road && d.dot(&direction) > ALIGN) {
                approaches.push((road,direction));
            }
        }
        if approaches.len()!=2 || approaches[0].0==approaches[1].0 ||
            approaches[0].1.dot(&approaches[1].1)>-ALIGN {
            return Vec::new(); // Dead-end caps, genuine T/X, bends and overlaps.
        }
        let mut paths = Vec::new();
        let mut matched_outgoing = Vec::new();
        for (incoming_id, incoming_group) in self.incoming.pairs() {
            if incoming_group.is_empty() { continue; }
            let direction = incoming_group[0].direction;
            let matches: Vec<_> = self.outgoing.pairs().filter(|(id, group)|
                id.0.abs()!=incoming_id.0.abs() && !group.is_empty() &&
                    group[0].direction.dot(&direction)>ALIGN).collect();
            if matches.len()!=1 {return Vec::new();}
            let (outgoing_id,outgoing_group) = matches[0];
            if incoming_group.len()!=outgoing_group.len() || matched_outgoing.contains(outgoing_id) {
                return Vec::new(); // No misleading continuation over lane merges/splits.
            }
            matched_outgoing.push(*outgoing_id);
            let bundle = match self.connecting_lanes.get((*incoming_id,*outgoing_id)) {
                Some(lanes) if lanes.len()==incoming_group.len()=>lanes,
                _=>return Vec::new(),
            };
            for &LanePrototype(ref path, _, surface) in bundle.iter() {
                let start=path.start();
                let direction=path.start_direction();
                let orthogonal=direction.orthogonal_right();
                if !surface.marked() || path.length()<0.1 ||
                    path.end_direction().dot(&direction)<ALIGN ||
                    path.points.iter().any(|p| (*p-start).dot(&orthogonal).abs()>LATERAL_TOLERANCE) {
                    return Vec::new(); // Actual lane bends/offset conflicts stay unmarked.
                }
                paths.push(path);
            }
        }
        if matched_outgoing.len()!=self.outgoing.values().filter(|g| !g.is_empty()).count() {
            return Vec::new();
        }
        paths
    }

    pub fn morphable_from(&self, other: &IntersectionPrototype) -> bool {
        // TODO: make this better!!
        self.surface == other.surface && self.is_signalized_junction() == other.is_signalized_junction()
            && (&self.area).rough_eq_by(&other.area, 0.1)
            && match (self.connecting_lanes.get(roundabout::key()), other.connecting_lanes.get(roundabout::key())) {
                // The circle stays the same when a road is added or removed; the lanes do not.
                (Some(a), Some(b)) => a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| a.morphable_from(b)),
                (None, None) => true,
                _ => false,
            }
    }
}

pub fn simplify_road_path(points: CVec<P2>) -> CVec<P2> {
    smooth_path::smooth_path_from(&points)
        .map(|path| {
            path.segments()
                .flat_map(|segment| match segment {
                    ArcOrLineSegment::Line(line) => vec![line.start()],
                    ArcOrLineSegment::Arc(arc) => vec![arc.start(), arc.apex()],
                })
                .chain(points.last().cloned())
                .collect()
        })
        .unwrap_or(points)
}

pub fn gesture_intent_smooth_paths(
    history: &PlanHistory<CBGestureIntent>,
) -> Vec<(GestureID, StepID, RoadLaneConfig, LinePath)> {
    history
        .gestures
        .pairs()
        .filter_map(
            |(gesture_id, VersionedGesture(gesture, step_id))| match gesture.intent {
                CBGestureIntent::Road(ref road_intent) => {
                    road_intent.path.resolve().0.map(|arc_line_path| {
                        (
                            *gesture_id,
                            *step_id,
                            road_intent.lane_config.normalized(),
                            arc_line_path.to_line_path_with_max_angle(0.12),
                        )
                    })
                }
                _ => None,
            },
        )
        .collect::<Vec<_>>()
}

/// A roundabout gesture, its version and its bounded shape.
pub type PlannedRoundabout = (GestureID, StepID, RoundaboutIntent);

pub fn planned_roundabouts(history: &PlanHistory<CBGestureIntent>) -> Vec<PlannedRoundabout> {
    history.gestures.pairs().filter_map(|(id, VersionedGesture(gesture, step))| match gesture.intent {
        CBGestureIntent::Roundabout(intent) => Some((*id, *step, intent.bounded())),
        _ => None,
    }).collect()
}

// Separate planar sections receive the exact same native road geometry algorithm.
// Section key zero hashes exactly like the old GestureID; ordinary IDs stay stable.
type FlatRoadSection = (RoadSectionKey, StepID, RoadLaneConfig, LinePath, bool, bool);

pub fn calculate_prototypes(
    history: &PlanHistory<CBGestureIntent>,
    _current_result: &PlanResult<CBPrototypeKind>,
) -> Result<Vec<Prototype<CBPrototypeKind>>, AreaError> {
    // Actual normal PlanManager activation in this isolated experimental schema.
    // Invalid profiles/crossings must return errors, not flattened geometry.
    if history.gestures.values().any(|entry| match entry.0.intent {
        CBGestureIntent::Road(ref r) => r.vertical != RoadVerticalProfile::Ground,
        _ => false,
    }) {
        return vertical_planning::calculate_grade_separated_plan(history)?.into_runtime_prototypes();
    }
    let sections = gesture_intent_smooth_paths(history).into_iter()
        .map(|(id, step, config, path)| (RoadSectionKey::ordinary(id), step, config, path, true, true))
        .collect();
    calculate_flat_prototypes(sections, &planned_roundabouts(history))
}

#[allow(clippy::cognitive_complexity)]
fn calculate_flat_prototypes(
    gesture_intent_smooth_paths: Vec<FlatRoadSection>,
    roundabouts: &[PlannedRoundabout],
) -> Result<Vec<Prototype<CBPrototypeKind>>, AreaError> {

    let gesture_areas_for_intersection = gesture_intent_smooth_paths
        .iter()
        .map(|&(gesture_id, step_id, road_intent, ref path, _, _)| {
            (
                Band::new_asymmetric(
                    path.clone(),
                    f32::from(road_intent.n_lanes_backward) * LANE_DISTANCE
                        + if road_intent.n_lanes_backward > 0 {
                            1.2 * LANE_DISTANCE
                        } else {
                            0.4 * LANE_DISTANCE
                        },
                    f32::from(road_intent.n_lanes_forward) * LANE_DISTANCE
                        + if road_intent.n_lanes_forward > 0 {
                            1.2 * LANE_DISTANCE
                        } else {
                            0.4 * LANE_DISTANCE
                        },
                )
                .as_area(),
                gesture_id,
                step_id,
            )
        })
        .collect::<Vec<_>>();

    let mut road_intersection_embedding = AreaEmbedding::new(15.0);

    #[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
    enum RoadPart {
        StartCap,
        Road,
        EndCap,
        Roundabout,
    }

    for (gesture_area, gesture_id, step_id) in &gesture_areas_for_intersection {
        road_intersection_embedding.insert(
            gesture_area.clone(),
            (*gesture_id, *step_id, RoadPart::Road),
        );
    }

    for &(gesture_id, step_id, intent) in roundabouts {
        road_intersection_embedding.insert(
            intent.area(),
            (RoadSectionKey::ordinary(gesture_id), step_id, RoadPart::Roundabout),
        );
    }

    // add intersections at the starts and ends of gestures
    const ROAD_CAP_DEPTH: N = 15.0;

    let road_caps = gesture_intent_smooth_paths.iter().flat_map(
        |&(gesture_id, step_id, road_intent, ref path, cap_start, cap_end)| {
            [
                (path.start(), path.start_direction(), RoadPart::StartCap, cap_start),
                (path.end(), path.end_direction(), RoadPart::EndCap, cap_end),
            ]
            .iter()
            .filter(|item| item.3)
            .map(|&(point, direction, role, _)| {
                let orthogonal = direction.orthogonal_right();
                let half_depth = direction * ROAD_CAP_DEPTH / 2.0;
                let width_backward = orthogonal
                    * (f32::from(road_intent.n_lanes_backward) * LANE_DISTANCE
                        + 0.4 * LANE_DISTANCE);
                let width_forward = orthogonal
                    * (f32::from(road_intent.n_lanes_forward) * LANE_DISTANCE
                        + 0.4 * LANE_DISTANCE);
                (
                    Area::new_simple(
                        ClosedLinePath::new(
                            LinePath::new(
                                vec![
                                    point - half_depth - width_backward,
                                    point + half_depth - width_backward,
                                    point + half_depth + width_forward,
                                    point - half_depth + width_forward,
                                    point - half_depth - width_backward,
                                ]
                                .into(),
                            )
                            .expect("End intersection path should be valid"),
                        )
                        .expect("End intersection path should be closed"),
                    ),
                    (gesture_id, step_id, role),
                )
            })
            .collect::<Vec<_>>()
        },
    );

    for (road_cap_area, road_cap_label) in road_caps {
        road_intersection_embedding.insert(road_cap_area, road_cap_label);
    }

    let mut intersection_prototypes: Vec<_> = road_intersection_embedding
        .view(AreaFilter::Function(Box::new(|labels| {
            labels.len() >= 2 || labels.iter().any(|(_, _, part)| *part == RoadPart::Roundabout)
        })))
        .get_areas_with_pieces()?
        .into_iter()
        .map(|(area, pieces)| {
            let mut influenced_id = PrototypeID::from_influences(
                pieces
                    .iter()
                    .map(|(_piece, label)| label.own_right_label)
                    .collect::<Vec<_>>(),
            );
            influenced_id = influenced_id.add_influences(vec![
                pieces[0].0.start().x.to_bits(),
                pieces[0].0.start().y.to_bits(),
            ]);
            if roundabouts.iter().any(|(_, _, intent)| area.contains(intent.center)) {
                // The circle itself does not show which roads meet it.
                for (id, step, config, path, _, _) in &gesture_intent_smooth_paths {
                    if area.contains(path.start()) || area.contains(path.end())
                        || !(path, area.primitives[0].boundary.path()).intersect().is_empty() {
                        influenced_id = influenced_id.add_influences((*id, *step, config.surface));
                    }
                }
            }
            // Uniform junction surface: choose the highest-grade participating road.
            // Its caps adopt the single road's surface; mixed junctions are deterministic.
            let surface = pieces.iter().flat_map(|(_, label)| {
                std::iter::once(&label.own_right_label).chain(label.left_labels.iter()).chain(label.right_labels.iter())
            }).filter_map(|(id, _, _)| gesture_intent_smooth_paths.iter()
                .find(|(gesture_id, _, _, _, _, _)| gesture_id == id).map(|(_, _, config, _, _, _)| config.surface))
                .max().unwrap_or_default();
            Prototype {
                representative_position: area.primitives[0].boundary.path().points[0],
                kind: CBPrototypeKind::Road(RoadPrototype::Intersection(IntersectionPrototype {
                    area,
                    surface,
                    incoming: CHashMap::new(),
                    outgoing: CHashMap::new(),
                    connecting_lanes: CHashMap::new(),
                })),
                id: influenced_id,
            }
        })
        .collect();

    let intersected_lane_paths = {
        let raw_lane_paths = gesture_intent_smooth_paths
            .iter()
            .enumerate()
            .flat_map(
                |(gesture_i, &(gesture_id, step_id, road_intent, ref path, _, _))| {
                    (0..road_intent.n_lanes_forward)
                        .map(|lane_i| {
                            (
                                CENTER_LANE_DISTANCE / 2.0 + f32::from(lane_i) * LANE_DISTANCE,
                                lane_i as i8 + 1,
                            )
                        })
                        .chain((0..road_intent.n_lanes_backward).map(|lane_i| {
                            (
                                -(CENTER_LANE_DISTANCE / 2.0 + f32::from(lane_i) * LANE_DISTANCE),
                                -(lane_i as i8) - 1,
                            )
                        }))
                        .filter_map(|(offset, offset_i)| {
                            path.shift_orthogonally(offset).map(|path| {
                                (
                                    if offset < 0.0 {
                                        GestureSideID::new_backward(gesture_i)
                                    } else {
                                        GestureSideID::new_forward(gesture_i)
                                    },
                                    PrototypeID::from_influences((gesture_id, step_id, offset_i)),
                                    if offset < 0.0 { path.reverse() } else { path },
                                    road_intent.surface,
                                )
                            })
                        })
                        .collect::<Vec<_>>()
                },
            )
            .collect::<Vec<_>>();

        raw_lane_paths
            .into_iter()
            .flat_map(|(gesture_side_id, lane_influence_id, raw_lane_path, surface)| {
                let mut start_trim = 0.0f32;
                let mut start_influence = lane_influence_id;
                let mut end_trim = raw_lane_path.length();
                let mut end_influence = lane_influence_id;
                let mut cuts = Vec::new();

                use planning::CBPrototypeKind::Road;

                for prototype in &mut intersection_prototypes {
                    if let Prototype {
                        id: intersection_id,
                        kind: Road(RoadPrototype::Intersection(ref mut intersection)),
                        ..
                    } = prototype
                    {
                        let points = (
                            &raw_lane_path,
                            intersection.area.primitives[0].boundary.path(),
                        )
                            .intersect();

                        if points.len() >= 2 {
                            let entry_distance = points
                                .iter()
                                .map(|p| OrderedFloat(p.along_a))
                                .min()
                                .unwrap();
                            let exit_distance = points
                                .iter()
                                .map(|p| OrderedFloat(p.along_a))
                                .max()
                                .unwrap();
                            intersection.incoming.push_at(
                                gesture_side_id,
                                IntersectionConnector::new(
                                    raw_lane_path.along(*entry_distance),
                                    raw_lane_path.direction_along(*entry_distance),
                                ),
                            );
                            intersection.outgoing.push_at(
                                gesture_side_id,
                                IntersectionConnector::new(
                                    raw_lane_path.along(*exit_distance),
                                    raw_lane_path.direction_along(*exit_distance),
                                ),
                            );
                            cuts.push((*entry_distance, *exit_distance, *intersection_id));
                        } else if points.len() == 1 {
                            if intersection.area.contains(raw_lane_path.start()) {
                                let exit_distance = points[0].along_a;
                                intersection.outgoing.push_at(
                                    gesture_side_id,
                                    IntersectionConnector::new(
                                        raw_lane_path.along(exit_distance),
                                        raw_lane_path.direction_along(exit_distance),
                                    ),
                                );
                                if exit_distance > start_trim {
                                    start_trim = exit_distance;
                                    start_influence = *intersection_id;
                                }
                            } else if intersection.area.contains(raw_lane_path.end()) {
                                let entry_distance = points[0].along_a;
                                intersection.incoming.push_at(
                                    gesture_side_id,
                                    IntersectionConnector::new(
                                        raw_lane_path.along(entry_distance),
                                        raw_lane_path.direction_along(entry_distance),
                                    ),
                                );
                                if entry_distance < end_trim {
                                    end_trim = entry_distance;
                                    end_influence = *intersection_id;
                                }
                            }
                        }
                    } else {
                        unreachable!()
                    }
                }

                cuts.sort_by(|a, b| OrderedFloat(a.0).cmp(&OrderedFloat(b.0)));

                cuts.insert(0, (-1.0, start_trim, start_influence));
                cuts.push((end_trim, raw_lane_path.length() + 1.0, end_influence));

                cuts.windows(2)
                    .filter_map(|two_cuts| {
                        let (
                            (_, exit_distance, exit_influence),
                            (entry_distance, _, entry_influence),
                        ) = (two_cuts[0], two_cuts[1]);
                        let subsection_id =
                            lane_influence_id.add_influences((exit_influence, entry_influence));
                        raw_lane_path
                            .subsection(exit_distance, entry_distance)
                            .map(|subsection| (subsection, subsection_id, surface))
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };

    let switch_lane_paths = {
        #[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
        enum SwitchLaneLabel {
            Left(PrototypeID, RoadSurface),
            Right(PrototypeID, RoadSurface),
        };

        let mut switch_lane_embedding = AreaEmbedding::new(30.0);

        let right_lane_bands = intersected_lane_paths.iter().filter_map(|(path, id, surface)| {
            path.shift_orthogonally(0.5 * LANE_DISTANCE + 0.5 * SWITCHING_LANE_OVERLAP_TOLERANCE)
                .map(|right_path| {
                    let band =
                        Band::new(right_path.clone(), SWITCHING_LANE_OVERLAP_TOLERANCE * 2.0);
                    (band.as_area(), *id, *surface)
                })
        });

        for (band_area, id, surface) in right_lane_bands {
            switch_lane_embedding.insert(band_area, SwitchLaneLabel::Right(id, surface))
        }

        let left_lane_bands = intersected_lane_paths.iter().filter_map(|(path, id, surface)| {
            path.shift_orthogonally(-0.5 * LANE_DISTANCE - 0.5 * SWITCHING_LANE_OVERLAP_TOLERANCE)
                .map(|left_path| {
                    let band = Band::new(left_path.clone(), SWITCHING_LANE_OVERLAP_TOLERANCE * 2.0);
                    (band.as_area(), *id, *surface)
                })
        });

        for (band_area, id, surface) in left_lane_bands {
            switch_lane_embedding.insert(band_area, SwitchLaneLabel::Left(id, surface))
        }

        switch_lane_embedding
            .view(AreaFilter::Function(Box::new(|labels| {
                labels.iter().any(|label| {
                    if let SwitchLaneLabel::Left(_, _) = label {
                        true
                    } else {
                        false
                    }
                }) && labels.iter().any(|label| {
                    if let SwitchLaneLabel::Right(_, _) = label {
                        true
                    } else {
                        false
                    }
                })
            })))
            .get_unique_pieces()
            .into_iter()
            .filter_map(|(piece, piece_area_label)| {
                if let SwitchLaneLabel::Right(own_id, surface) = piece_area_label.own_right_label {
                    if piece.length() > MIN_SWITCHING_LANE_LENGTH {
                        let mut influenced_id = PrototypeID::from_influences(own_id);
                        influenced_id = influenced_id.add_influences(
                            piece_area_label.left_labels.iter().collect::<Vec<_>>(),
                        );
                        influenced_id = influenced_id.add_influences(
                            piece_area_label.right_labels.iter().collect::<Vec<_>>(),
                        );
                        influenced_id = influenced_id.add_influences(piece.points[0].x.to_bits());
                        influenced_id = influenced_id.add_influences(piece.points[0].y.to_bits());
                        // Only draw a painted-line gap when both adjacent lanes are paved.
                        let switch_surface = piece_area_label.left_labels.iter()
                            .chain(piece_area_label.right_labels.iter())
                            .map(|label| match *label { SwitchLaneLabel::Left(_, s) | SwitchLaneLabel::Right(_, s) => s })
                            .fold(surface, |a, b| a.min(b));
                        Some((piece, influenced_id, switch_surface))
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
    };

    for prototype in &mut intersection_prototypes {
        if let CBPrototypeKind::Road(RoadPrototype::Intersection(ref mut intersection)) =
            prototype.kind
        {
            let rings = roundabouts.iter().filter(|(_, _, intent)| intersection.area.contains(intent.center))
                .collect::<Vec<_>>();
            let ring = if rings.len() == 1 {
                roundabout::connecting_lanes(rings[0].2, intersection).ok()
            } else { None };
            if let Some(lanes) = ring {
                intersection.connecting_lanes = std::iter::once((roundabout::key(), lanes.into())).collect();
            } else {
                // Also keeps traffic moving when roads no longer allow a ring.
                intersection_connections::create_connecting_lanes(intersection);
            }
        } else {
            unreachable!()
        }
    }

    Ok(intersection_prototypes
        .into_iter()
        .chain(
            intersected_lane_paths
                .into_iter()
                .map(|(path, id, surface)| Prototype {
                    representative_position: path.points[0],
                    kind: CBPrototypeKind::Road(RoadPrototype::Lane(LanePrototype(
                        path,
                        CVec::new(),
                        surface,
                    ))),
                    id,
                }),
        )
        .chain(switch_lane_paths.map(|(path, id, surface)| Prototype {
            representative_position: path.points[0],
            kind: CBPrototypeKind::Road(RoadPrototype::SwitchLane(SwitchLanePrototype(path, surface))),
            id,
        }))
        .chain(
            gesture_areas_for_intersection
                .into_iter()
                .map(|(area, gesture_id, step_id)| Prototype {
                    representative_position: area.primitives[0].boundary.path().points[0],
                    kind: CBPrototypeKind::Road(RoadPrototype::PavedArea(area)),
                    id: PrototypeID::from_influences((gesture_id, step_id)),
                }),
        )
        .chain(roundabouts.iter().map(|&(gesture_id, step_id, intent)| Prototype {
            representative_position: intent.center,
            kind: CBPrototypeKind::Road(RoadPrototype::PavedArea(intent.area())),
            id: PrototypeID::from_influences((gesture_id, step_id, "roundabout")),
        }))
        .collect())
}

/// Browser-only render aid from the real road prototype engine. The authoring
/// history, native lane actors, timings and route graph are not modified.
pub fn straight_join_marking_meshes(history: &PlanHistory<CBGestureIntent>) -> Result<Vec<::michelangelo::Mesh>, AreaError> {
    let configs: Vec<_> = gesture_intent_smooth_paths(history).iter().map(|(_,_,config,_)| *config).collect();
    let mut meshes = Vec::new();
    let prototypes=calculate_prototypes(history, &PlanResult::new())?;
    let ends=junction_markings::OrdinaryEnds::new(prototypes.iter().filter_map(|p| match p.kind {CBPrototypeKind::Road(RoadPrototype::Lane(ref lane))=>Some(lane), _=>None}));
    for prototype in &prototypes {
        if let CBPrototypeKind::Road(RoadPrototype::Intersection(ref join))=prototype.kind {
            // Keep each junction in its own modest mesh (u16 indices).
            let mut mesh = ::michelangelo::Mesh::empty();
            for path in join.straight_join_marking_paths(&configs) {
                let (left,right)=::transport::ui::marker_mesh(path);
                mesh += left + right;
            }
            for corner in junction_markings::corner_markings(join,&ends) {mesh += corner;}
            if !mesh.indices.is_empty() {meshes.push(mesh);}
        }
    }
    Ok(meshes)
}

#[cfg(test)]
mod straight_join_tests {
    use super::*;
    use cb_planning::{Plan, Gesture, GestureID};
    fn road(a:(N,N), b:(N,N), forward:usize, backward:usize, surface:RoadSurface)->(GestureID,Gesture<CBGestureIntent>) {
        let start=P2::new(a.0,a.1);
        let end=P2::new(b.0,b.1);
        let direction=(end-start).normalize();
        (GestureID::new(),Gesture::new(CBGestureIntent::Road(RoadIntent::new(
            vec![Corner::new(start,Some(direction),Some(direction)),
                Corner::new(end,Some(direction),Some(direction))], RoadLaneConfig::bounded(forward,backward,surface)))))
    }
    fn count(roads: Vec<(GestureID,Gesture<CBGestureIntent>)>) -> (usize,usize) {
        let history=PlanHistory::new().and_then(std::iter::once(&Plan::from_gestures(roads)));
        let configs:Vec<_>=gesture_intent_smooth_paths(&history).iter().map(|(_,_,config,_)|*config).collect();
        let prototypes=calculate_prototypes(&history,&PlanResult::new()).unwrap();
        let mut n=0;let mut all=0;
        for p in &prototypes {
            if let CBPrototypeKind::Road(RoadPrototype::Intersection(ref join))=p.kind {
                let actual=join.connecting_lanes.values().map(|g|g.len()).sum::<usize>();
                let candidates=join.straight_join_marking_paths(&configs);
                n+=candidates.len();all+=actual;
                assert_eq!(actual,join.connecting_lanes.values().map(|g|g.len()).sum::<usize>());
            }
        }
        let meshes=straight_join_marking_meshes(&history).unwrap();
        if n>0 {assert!(!meshes.is_empty());}
        (n,all)
    }
    fn a() -> (GestureID,Gesture<CBGestureIntent>) { road((-100.,0.),(0.,0.),1,1,RoadSurface::Asphalt) }
    fn b() -> (GestureID,Gesture<CBGestureIntent>) { road((0.,0.),(100.,0.),1,1,RoadSurface::Asphalt) }
    #[test]
    fn collinear_streets_mark_exactly_two_real_through_lanes_in_either_draw_direction() {
        let (marked,native)=count(vec![a(),b()]);assert_eq!(marked,2);assert!(native>=marked);
        assert_eq!(count(vec![a(),road((100.,0.),(0.,0.),1,1,RoadSurface::Asphalt)]).0,2);
    }
    #[test]
    fn real_t_and_x_junctions_and_single_road_caps_never_gain_join_lines() {
        assert_eq!(count(vec![a()]).0,0);
        assert_eq!(count(vec![a(),b(),road((0.,0.),(0.,100.),1,1,RoadSurface::Asphalt)]).0,0);
        assert_eq!(count(vec![a(),b(),road((0.,-100.),(0.,100.),1,1,RoadSurface::Asphalt)]).0,0);
    }
    fn corner_count(roads: Vec<(GestureID,Gesture<CBGestureIntent>)>) -> usize {
        let history=PlanHistory::new().and_then(std::iter::once(&Plan::from_gestures(roads)));
        let prototypes=calculate_prototypes(&history,&PlanResult::new()).unwrap();
        let ends=junction_markings::OrdinaryEnds::new(prototypes.iter().filter_map(|p| match p.kind {CBPrototypeKind::Road(RoadPrototype::Lane(ref lane))=>Some(lane), _=>None}));
        prototypes.iter().filter_map(|p| match p.kind {
            CBPrototypeKind::Road(RoadPrototype::Intersection(ref join))=>Some(junction_markings::corner_markings(join,&ends).len()), _=>None
        }).sum()
    }
    #[test]
    fn real_t_x_have_only_outer_native_connector_markings() {
        assert_eq!(corner_count(vec![road((-100.,0.),(100.,0.),1,1,RoadSurface::Asphalt),road((0.,0.),(0.,100.),1,1,RoadSurface::Asphalt)]),3);
        assert_eq!(corner_count(vec![road((-100.,0.),(100.,0.),1,1,RoadSurface::Asphalt),road((0.,-100.),(0.,100.),1,1,RoadSurface::Asphalt)]),4);
        assert_eq!(corner_count(vec![road((-100.,0.),(100.,0.),1,1,RoadSurface::Asphalt),road((0.,0.),(0.,100.),1,1,RoadSurface::Gravel)]),0);
        assert_eq!(corner_count(vec![a(),b()]),0);
        assert_eq!(corner_count(vec![a()]),0);
    }
    #[test]
    fn changes_in_material_lanes_or_direction_never_gain_join_lines() {
        assert_eq!(count(vec![a(),road((0.,0.),(100.,0.),1,1,RoadSurface::Gravel)]).0,0);
        assert_eq!(count(vec![a(),road((0.,0.),(100.,0.),2,2,RoadSurface::Asphalt)]).0,0);
        assert_eq!(count(vec![a(),road((0.,0.),(100.,60.),1,1,RoadSurface::Asphalt)]).0,0);
    }
}

#[cfg(test)]
mod surface_tests {
    use super::{RoadLaneConfig, RoadSurface};
    #[test]
    fn bounds_preserve_surface_and_nonzero_total() {
        let widest = RoadLaneConfig::bounded(usize::max_value(), 9, RoadSurface::Gravel);
        assert_eq!((widest.n_lanes_forward, widest.n_lanes_backward, widest.surface), (6, 6, RoadSurface::Gravel));
        let empty = RoadLaneConfig::bounded(0, 0, RoadSurface::Dirt);
        assert_eq!((empty.n_lanes_forward, empty.n_lanes_backward, empty.surface), (1, 0, RoadSurface::Dirt));
        assert!(RoadSurface::Asphalt.marked());
        assert!(!RoadSurface::Gravel.marked());
        assert!(!RoadSurface::Dirt.marked());
        assert_eq!(RoadSurface::Asphalt.max(RoadSurface::Dirt), RoadSurface::Asphalt);
    }

    #[test]
    fn surfaces_follow_lanes_caps_and_mixed_junctions() {
        use super::{calculate_prototypes, RoadIntent, RoadPrototype, LanePrototype};
        use cb_planning::{Plan, PlanHistory, PlanResult, Gesture, GestureID};
        use planning::{CBGestureIntent, CBPrototypeKind};
        use descartes::{P2, Corner, PointContainer};
        let road = |start: P2, end: P2, surface| {
            let direction = (end - start).normalize();
            (GestureID::new(), Gesture::new(CBGestureIntent::Road(RoadIntent::new(
                vec![Corner::new(start, Some(direction), Some(direction)),
                     Corner::new(end, Some(direction), Some(direction))],
                RoadLaneConfig::bounded(1, 1, surface)))))
        };
        let plan = Plan::from_gestures(vec![
            road(P2::new(-100.0, 0.0), P2::new(100.0, 0.0), RoadSurface::Asphalt),
            road(P2::new(0.0, -100.0), P2::new(0.0, 100.0), RoadSurface::Dirt),
            road(P2::new(-100.0, 150.0), P2::new(100.0, 150.0), RoadSurface::Gravel),
        ]);
        let history = PlanHistory::new().and_then(std::iter::once(&plan));
        let prototypes = calculate_prototypes(&history, &PlanResult::new()).expect("material roads should plan");
        for surface in RoadSurface::ALL.iter() {
            assert!(prototypes.iter().any(|p| match &p.kind {
                CBPrototypeKind::Road(RoadPrototype::Lane(LanePrototype(_, _, s))) => s == surface,
                _ => false,
            }));
            assert!(prototypes.iter().any(|p| match &p.kind {
                CBPrototypeKind::Road(RoadPrototype::Intersection(intersection)) => &intersection.surface == surface,
                _ => false,
            }));
        }
        let junction = prototypes.iter().filter_map(|p| match &p.kind {
            CBPrototypeKind::Road(RoadPrototype::Intersection(intersection)) if intersection.area.contains(P2::new(0.0, 0.0)) => Some(intersection),
            _ => None,
        }).next().expect("mixed junction exists");
        assert_eq!(junction.surface, RoadSurface::Asphalt);
        let lanes: Vec<_> = junction.connecting_lanes.values().flat_map(|lanes| lanes).collect();
        assert!(!lanes.is_empty());
        assert!(lanes.iter().all(|lane| lane.2 == RoadSurface::Asphalt));
    }
}

#[cfg(test)]
mod roundabout_tests;
