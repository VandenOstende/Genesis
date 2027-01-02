//! Roundabouts are an ordinary native junction area whose connecting lanes form
//! a one-way ring. Cars use the normal lane actors, routing and car following;
//! entering lanes give way to the ring (see `yield_rules` and `microtraffic`).
use compact::CVec;
use descartes::{
    N, P2, V2, Area, ArcLinePath, ClosedLinePath, LinePath, Intersect, WithUniqueOrthogonal,
};
use ordered_float::OrderedFloat;
use std::f32::consts::PI;

use super::{GestureSideID, IntersectionPrototype, LanePrototype, RoadSurface};
use super::super::lane::LaneID;
use super::super::lane::connectivity::Interaction;

#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoundaboutIntent {
    pub center: P2,
    /// Radius of the driving line of the ring.
    pub radius: N,
}

pub const MIN_RADIUS: N = 8.0;
/// Below this radius the approaches shrink along with the ring.
const COMPACT_RADIUS: N = 16.0;
pub const MAX_RADIUS: N = 40.0;
/// Space between the ring and the point where the roads are cut off.
const APPROACH: N = 9.0;
/// Distance along the ring used by an entry or exit curve.
const ADVANCE: N = 7.5;
const MIN_NODE_GAP: N = 2.0;
const MIN_WEAVE: N = 4.0;
/// Same sideways force on every tight curve; wider ones keep the normal speed.
const TIGHT_RADIUS: N = 10.0;
/// Lateral distance at which a car on an entry would touch one on the ring.
const SIDE_CLEARANCE: N = 3.0;
const HALF_CAR: N = 2.5;
/// A car on the ring that is less than this much further from the merge than an
/// entering car at its give-way line blocks the entry, even when standing still.
/// Moving cars block earlier: two seconds of travel are added in microtraffic.
const PRIORITY_DISTANCE: N = 8.0;
const LOOKBACK: N = 30.0;
const SIDE_ENTRY_DISTANCE: N = 8.0;

impl RoundaboutIntent {
    pub fn bounded(self) -> Self {
        RoundaboutIntent { radius: self.radius.max(MIN_RADIUS).min(MAX_RADIUS), ..self }
    }

    pub fn outer_radius(self) -> N {
        self.radius + APPROACH.min(5.0 + self.radius / 4.0)
    }

    fn advance(self) -> N {
        if self.radius < COMPACT_RADIUS { self.radius * 0.44 } else { ADVANCE }
    }

    fn min_weave(self) -> N {
        MIN_WEAVE.min(self.radius * 0.4)
    }

    pub fn area(self) -> Area {
        let n = 64;
        let radius = self.outer_radius();
        let at = |i: usize| {
            // Half a step off the axes, so no road runs exactly through a vertex.
            let angle = (i % n) as N * 2.0 * PI / n as N + 0.0137;
            self.center + V2::new(angle.cos(), angle.sin()) * radius
        };
        Area::new_simple(
            ClosedLinePath::new(
                LinePath::new((0..=n).map(at).collect::<Vec<_>>().into())
                    .expect("circle is a valid path"),
            ).expect("circle is closed").to_clockwise(),
        )
    }

    fn on_ring(self, angle: N) -> P2 {
        self.center + V2::new(angle.cos(), angle.sin()) * self.radius
    }

    // Right-hand traffic keeps the island on its left: counter-clockwise.
    fn tangent(angle: N) -> V2 {
        V2::new(-angle.sin(), angle.cos())
    }
}

fn normalized(angle: N) -> N {
    let a = angle % (2.0 * PI);
    if a < 0.0 { a + 2.0 * PI } else { a }
}

pub fn key() -> (GestureSideID, GestureSideID) {
    (GestureSideID(0), GestureSideID(0))
}

/// Builds the ring, or explains why these roads cannot form a roundabout.
pub fn connecting_lanes(
    intent: RoundaboutIntent,
    intersection: &IntersectionPrototype,
) -> Result<Vec<LanePrototype>, &'static str> {
    struct Node { angle: N, entry: bool, path: LinePath, direction: V2 }
    let mut nodes = Vec::new();
    let connectors = intersection.incoming.values().flat_map(|g| g.iter()).map(|c| (c, true))
        .chain(intersection.outgoing.values().flat_map(|g| g.iter()).map(|c| (c, false)));
    for (connector, entry) in connectors {
        let from_center = connector.position - intent.center;
        if (from_center.norm() - intent.outer_radius()).abs() > 1.5 {
            return Err("Another junction is too close");
        }
        let inward = if entry { connector.direction } else { -connector.direction };
        if inward.dot(&-from_center.normalize()) < 0.8 {
            return Err("Roads must point towards the centre");
        }
        let own_angle = from_center.y.atan2(from_center.x);
        let shift = intent.advance() / intent.radius;
        let angle = normalized(if entry { own_angle + shift } else { own_angle - shift });
        let (on_ring, tangent) = (intent.on_ring(angle), RoundaboutIntent::tangent(angle));
        let curve = if entry {
            ArcLinePath::biarc(connector.position, connector.direction, on_ring, tangent)
        } else {
            ArcLinePath::biarc(on_ring, tangent, connector.position, connector.direction)
        }.ok_or("A road cannot curve onto the ring")?;
        nodes.push(Node { angle, entry, path: curve.to_line_path_with_max_angle(0.12), direction: inward });
    }
    if !nodes.iter().any(|n| n.entry) || !nodes.iter().any(|n| !n.entry) {
        return Err("Connect at least one road");
    }
    nodes.sort_by_key(|n| OrderedFloat(n.angle));

    let mut lanes = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        let next = &nodes[(i + 1) % nodes.len()];
        let mut sweep = next.angle - node.angle;
        if sweep <= 0.0 { sweep += 2.0 * PI; }
        let same_road = node.direction.dot(&next.direction) > 0.95;
        if sweep * intent.radius < if same_road { MIN_NODE_GAP } else { intent.min_weave() } {
            return Err("Roads are too close together for this size");
        }
        let steps = (sweep / 0.12).ceil() as usize;
        let mut points = (0..steps)
            .map(|s| intent.on_ring(node.angle + sweep * s as N / steps as N))
            .collect::<Vec<_>>();
        points.push(intent.on_ring(next.angle));
        lanes.push(LinePath::new(points.into()).ok_or("Ring segment is invalid")?);
    }
    for (i, a) in nodes.iter().enumerate() {
        for b in &nodes[i + 1..] {
            if !(&a.path, &b.path).intersect().is_empty() {
                return Err("Roads are too close together for this size");
            }
        }
    }
    lanes.extend(nodes.into_iter().map(|n| n.path));
    let surface: RoadSurface = intersection.surface;
    Ok(lanes.into_iter().map(|path| LanePrototype(path, CVec::new(), surface)).collect())
}

/// The part of the normal speed on a roundabout that suits this curve.
pub fn speed_on(path: &LinePath) -> N {
    let turned = path.start_direction().dot(&path.end_direction()).max(-1.0).min(1.0).acos();
    if turned < 0.05 { return 1.0; }
    (path.length() / turned / TIGHT_RADIUS).sqrt().min(1.0)
}

fn meets(a: P2, b: P2) -> bool {
    (a - b).norm() < ::dimensions::LANE_CONNECTION_TOLERANCE
}

fn meets_side_by_side(a: &LinePath, b: &LinePath) -> bool {
    a.start_direction().dot(&b.start_direction()) > 0.95 && (a.start() - b.start()).norm() < SIDE_ENTRY_DISTANCE
}

/// Two entry lanes of the same road take turns, because their cars would touch
/// before they reach the ring. Recognizable by its empty overlap (start = end).
fn side_entry(held: LaneID, reporter_line: N, held_line: N) -> Interaction {
    Interaction::Conflicting {
        conflicting: held, start: reporter_line, end: reporter_line,
        conflicting_start: held_line, conflicting_end: held_line, can_weave: false,
    }
}

/// One-sided priority, as pairs of (lane that reports, interaction).
/// A ring car near the merge holds entering cars at their give-way line. Once
/// a car has passed that line it is reported to the ring as a car to follow.
pub fn yield_rules(lanes: &[(LaneID, LinePath)]) -> Vec<(LaneID, Interaction)> {
    let is_entry = |path: &LinePath| !lanes.iter().any(|(_, o)| meets(o.end(), path.start()))
        && lanes.iter().any(|(_, o)| meets(o.start(), path.end()));
    // Every ring segment lies on the circle through its own ends; the distance
    // between the paths is all that is needed here.
    let give_way = |entry: &LinePath, ring: &LinePath| {
        let length = entry.length();
        let mut at = 0.0;
        while at < length {
            let p = entry.along(at);
            if ring.distance_to(p) < SIDE_CLEARANCE { break; }
            at += 0.25;
        }
        (at - HALF_CAR).max(0.3).min(length)
    };
    let line_of = |entry: &LinePath| {
        // With several lanes per direction the neighbouring entry curves in
        // front of this one just before it reaches the ring.
        let onto_ring = lanes.iter().filter(|(_, o)| meets(o.end(), entry.end()) && !meets(o.start(), entry.start())).collect::<Vec<_>>();
        let neighbours = lanes.iter().filter(|(_, o)| is_entry(o)
            && onto_ring.iter().any(|(_, ring)| meets(ring.start(), o.end())));
        onto_ring.iter().cloned().chain(neighbours)
            .map(|(_, other)| give_way(entry, other))
            .min_by_key(|d| OrderedFloat(*d)).unwrap_or(0.3)
    };
    let mut rules = Vec::new();
    for &(entry_id, ref entry) in lanes.iter().filter(|(_, p)| is_entry(p)) {
        let line = line_of(entry);
        let entry_length = entry.length();
        // Walk upstream from the merge.
        let mut open = lanes.iter().filter(|(id, o)| *id != entry_id && meets(o.end(), entry.end()))
            .map(|l| (l, 0.0)).collect::<Vec<_>>();
        let mut seen = vec![entry_id];
        while let Some((&(other_id, ref other), beyond)) = open.pop() {
            if seen.contains(&other_id) { continue; }
            seen.push(other_id);
            let other_length = other.length();
            let projected = other_length + beyond - (entry_length - line);
            let mut start = projected - PRIORITY_DISTANCE;
            if is_entry(other) { start = start.max(line_of(other)); }
            // Lanes of one road enter side by side: see `side_entry`.
            if is_entry(other) && meets_side_by_side(entry, other) {
                for &(reporter, held, reporter_line, held_line) in &[
                    (other_id, entry_id, line_of(other), line), (entry_id, other_id, line, line_of(other)),
                ] {
                    rules.push((reporter, side_entry(held, reporter_line, held_line)));
                }
            }
            rules.push((other_id, Interaction::Conflicting {
                conflicting: entry_id, start, end: other_length + beyond,
                conflicting_start: line, conflicting_end: entry_length, can_weave: false,
            }));
            rules.push((entry_id, Interaction::Conflicting {
                conflicting: other_id, start: line, end: entry_length,
                conflicting_start: projected, conflicting_end: other_length, can_weave: true,
            }));
            let further = beyond + other_length;
            if further < LOOKBACK {
                open.extend(lanes.iter().filter(|(_, o)| meets(o.end(), other.start()))
                    .map(|l| (l, further)));
            }
        }
    }
    rules
}
