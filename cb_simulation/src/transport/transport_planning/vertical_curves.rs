//! Bends in bridges and tunnels: which centrelines are allowed, where the level
//! sections end and how long a ramp must be to keep every lane within the grade.
use super::*;

/// Tightest centreline bend of a bridge or tunnel.
pub const MIN_CURVE_RADIUS_M: N = 60.0;
/// Structures follow a bend more finely than surface roads, because neighbouring
/// lanes and the deck have to share the same sloping cross-sections.
pub const CURVE_STEP: N = 0.04;
// The arc subdivision rounds down, so one step can be almost twice as large.
const MAX_KINK: N = 2.1 * CURVE_STEP;
const STRAIGHT: N = 0.002;

fn turn(a: V2, b: V2) -> N { (a.x * b.y - a.y * b.x).atan2(a.dot(&b)).abs() }

/// Signed centre offset and index of every lane, negative for backward lanes.
pub(super) fn lane_offsets(config: RoadLaneConfig) -> Vec<(N, i8)> {
    let offset = |i: u8| CENTER_LANE_DISTANCE / 2.0 + f32::from(i) * LANE_DISTANCE;
    (0..config.n_lanes_forward).map(|i| (offset(i), i as i8 + 1))
        .chain((0..config.n_lanes_backward).map(|i| (-offset(i), -(i as i8) - 1))).collect()
}

/// Reserved width left and right of the centreline.
pub(super) fn reserved_sides(config: RoadLaneConfig) -> (N, N) {
    let side = |n: u8| f32::from(n) * LANE_DISTANCE + if n > 0 { 1.2 * LANE_DISTANCE } else { 0.4 * LANE_DISTANCE };
    (side(config.n_lanes_backward), side(config.n_lanes_forward))
}

pub(super) fn check_centreline(path: &LinePath, config: RoadLaneConfig) -> Result<(), AreaError> {
    let segments: Vec<_> = path.segments().collect();
    let mut curved = false;
    for pair in segments.windows(2) {
        let angle = turn(pair[0].direction(), pair[1].direction());
        if angle < STRAIGHT { continue; }
        curved = true;
        let radius = (pair[0].length() + pair[1].length()) / 2.0 / angle;
        if angle > MAX_KINK || radius < 0.99 * MIN_CURVE_RADIUS_M {
            return Err(invalid(&format!("This bend is too tight; bridges and tunnels need a radius of at least {} m", MIN_CURVE_RADIUS_M)));
        }
    }
    if !curved { return Ok(()); }
    // One stroke is planned per level without knowing where it meets itself.
    let (left, right) = reserved_sides(config);
    let clearance = left + right;
    let distance = |p: P2, a: P2, b: P2| {
        let ab = b - a;
        (p - (a + ab * ((p - a).dot(&ab) / ab.norm_squared()).max(0.0).min(1.0))).norm()
    };
    for (i, one) in segments.iter().enumerate() {
        let (a, b) = (one.start(), one.end());
        for (j, other) in segments.iter().enumerate().skip(i + 2) {
            let (c, d) = (other.start(), other.end());
            if a.x.min(b.x) > c.x.max(d.x) + clearance || c.x.min(d.x) > a.x.max(b.x) + clearance
                || a.y.min(b.y) > c.y.max(d.y) + clearance || c.y.min(d.y) > a.y.max(b.y) + clearance { continue; }
            let apart = path.distances[j] - path.distances[i + 1] >= clearance * 2.5;
            if !(*one, *other).intersect().is_empty()
                || apart && distance(a, c, d).min(distance(b, c, d)).min(distance(c, a, b)).min(distance(d, a, b)) < clearance {
                return Err(invalid("A bridge or tunnel cannot cross or touch itself"));
            }
        }
    }
    Ok(())
}

/// The first station from `from` where the road can be cut. Neighbouring sections
/// only meet lane by lane when the cut is square to both, so inside a bend the cut
/// has to be in the middle of a step. Elsewhere it stays clear of the bend.
fn seam(path: &LinePath, from: N) -> Option<N> {
    let segments: Vec<_> = path.segments().collect();
    let corner = |i: usize| if i == 0 || i == segments.len() { 0.0 } else {
        (turn(segments[i - 1].direction(), segments[i].direction()) / 2.0).tan()
    };
    (0..segments.len()).filter_map(|i| {
        let (first, last, length) = (path.distances[i], path.distances[i + 1], segments[i].length());
        let (before, after) = (corner(i), corner(i + 1));
        let radius = (0.999 * length / (before + after).max(0.0001)).min(2.0 * MIN_CURVE_RADIUS_M);
        if before + after > STRAIGHT && (length < 0.3 || radius < 0.8 * MIN_CURVE_RADIUS_M) { return None; }
        let station = (first + radius * before).max(from);
        if station <= last - radius * after { Some(station) } else { None }
    }).next()
}

/// How much steeper the steepest lane is than the centreline of this ramp.
fn steepness(ramp: &LinePath, config: RoadLaneConfig) -> N {
    lane_offsets(config).iter().map(|&(offset, _)| {
        let lane: Vec<P2> = ramp.points.iter().zip(ramp.shift_orthogonally_vectors())
            .map(|(p, v)| *p + offset * v.0).collect();
        ramp.points.windows(2).zip(lane.windows(2)).map(|(centre, lane)| {
            (centre[1] - centre[0]).norm() / (lane[1] - lane[0]).norm().max(0.001)
        }).fold(1.0, N::max)
    }).fold(1.0, N::max)
}

/// Stations where the first ramp starts and where it reaches full height.
pub(super) fn approach(path: &LinePath, config: RoadLaneConfig) -> Result<(N, N), AreaError> {
    let short = || invalid("There is not enough room for the ramps; draw a longer bridge or tunnel");
    let start = seam(path, GROUND_LEAD_M).ok_or_else(short)?;
    let mut top = seam(path, start + APPROACH_LENGTH_M).ok_or_else(short)?;
    for _ in 0..64 {
        let needed = APPROACH_LENGTH_M * steepness(&path.subsection(start, top).ok_or_else(short)?, config);
        if top - start + 0.001 >= needed { return Ok((start, top)); }
        top = seam(path, (start + needed).max(top + 0.01)).ok_or_else(short)?;
    }
    Err(short())
}

#[cfg(test)]
#[path = "vertical_curves_tests.rs"]
pub(super) mod tests;
