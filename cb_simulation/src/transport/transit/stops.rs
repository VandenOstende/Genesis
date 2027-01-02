//! Where bus stops can be and who can walk to them. The building tool uses the
//! same functions, so a stop that fits there also fits in the simulation.
use descartes::{Area, LinePath, P2, V2, WithUniqueOrthogonal};
use dimensions::{LANE_DISTANCE, LANE_WIDTH};

/// From the centre of the kerb lane to the people waiting beside it.
pub const KERB: f32 = LANE_WIDTH / 2.0 + 0.6;
/// A bus must not stop on a junction or just after one.
const ROOM_BEHIND: f32 = 14.0;
const ROOM_AHEAD: f32 = 8.0;
const STOP_TOLERANCE: f32 = 1.5;
/// How far a stop moves along when its road changes.
const MOVED_STOP: f32 = 25.0;
/// How far a lot may be from the kerb lane to have its front door there.
const MAX_FRONT: f32 = 12.0;
pub const MAX_WALK: f32 = 250.0;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct StopPlace {
    pub offset: f32,
    pub kerb: P2,
    pub direction: V2,
}

fn beside(path: &LinePath, offset: f32) -> (P2, V2) {
    let direction = path.direction_along(offset);
    (path.along(offset) + direction.orthogonal_right() * KERB, direction)
}

fn at(path: &LinePath, offset: f32) -> StopPlace {
    let (kerb, direction) = beside(path, offset);
    StopPlace { offset, kerb, direction }
}

fn has_room(path: &LinePath, offset: f32) -> bool {
    offset >= ROOM_BEHIND && offset <= path.length() - ROOM_AHEAD
}

/// Another lane in the same direction lies between this one and the kerb.
fn has_lane_to_the_right<'a>(path: &LinePath, offset: f32, lanes: impl Iterator<Item = &'a LinePath>) -> bool {
    let direction = path.direction_along(offset);
    let right = path.along(offset) + direction.orthogonal_right() * LANE_DISTANCE;
    lanes.filter_map(|other| other.project_with_max_distance(right, 0.5, 1.0).map(|(along, _)| other.direction_along(along)))
        .any(|other| other.dot(&direction) > 0.8)
}

/// The stop that belongs to a click on or beside a road.
pub fn snap<'a, K: Copy>(lanes: impl Iterator<Item = (K, &'a LinePath)>, point: P2, max_distance: f32) -> Option<(K, StopPlace)> {
    let near = lanes.filter_map(|(key, path)| {
        let (offset, projected) = path.project_with_max_distance(point, 0.5, max_distance)?;
        Some((key, path, offset, (projected - point).norm()))
    }).collect::<Vec<_>>();
    near.iter()
        .filter(|(_, path, ..)| path.length() >= ROOM_BEHIND + ROOM_AHEAD)
        .map(|&(key, path, offset, distance)| (key, path, offset.max(ROOM_BEHIND).min(path.length() - ROOM_AHEAD), distance))
        .filter(|(_, path, offset, _)| !has_lane_to_the_right(path, *offset, near.iter().map(|other| other.1)))
        .min_by(|a, b| a.3.partial_cmp(&b.3).unwrap_or(::std::cmp::Ordering::Equal))
        .map(|(key, path, offset, _)| (key, at(path, offset)))
}

/// The lane at which a planned stop stands, if that is still there.
pub fn bind<'a, K: Copy>(lanes: impl Iterator<Item = (K, &'a LinePath)> + Clone, kerb: P2) -> Option<(K, StopPlace)> {
    lanes.clone().filter_map(|(key, path)| {
        let (offset, _) = path.project_with_max_distance(kerb, 0.5, KERB + STOP_TOLERANCE)?;
        let place = at(path, offset);
        let error = (place.kerb - kerb).norm();
        if has_room(path, offset) && error <= STOP_TOLERANCE && !has_lane_to_the_right(path, offset, lanes.clone().map(|other| other.1)) { Some((key, place, error)) } else { None }
    }).min_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(::std::cmp::Ordering::Equal))
        .map(|(key, place, _)| (key, place))
}

/// The player changed the road at a stop. It moves along to the nearest kerb
/// for the same driving direction, so that the line keeps running.
pub fn bind_moved<'a, K: Copy>(lanes: impl Iterator<Item = (K, &'a LinePath)> + Clone, kerb: P2, direction: V2) -> Option<(K, StopPlace)> {
    let same_way = lanes.filter(|(_, path)| path.project_with_max_distance(kerb, 0.5, MOVED_STOP)
        .map_or(false, |(offset, _)| path.direction_along(offset).dot(&direction.normalize()) > 0.8));
    snap(same_way, kerb, MOVED_STOP)
}

/// The walk along the kerb from a lot to a stop on the same side of the same
/// stretch of road. Nobody has to cross a road for it.
pub fn walk_from_lot(path: &LinePath, stop: f32, lot: &Area) -> Option<Vec<P2>> {
    let mut front = None::<(f32, f32, P2)>;
    for primitive in lot.primitives.iter() {
        for corners in primitive.boundary.path().points.windows(2) {
            for &part in &[0.0, 0.25, 0.5, 0.75] {
                let gate = corners[0] + (corners[1] - corners[0]) * part;
                let (offset, projected) = match path.project_with_max_distance(gate, 0.5, MAX_FRONT) { Some(found) => found, None => continue };
                let side = (gate - projected).dot(&path.direction_along(offset).orthogonal_right());
                if side <= LANE_WIDTH / 2.0 { continue; }
                // Nearest to the road first, then nearest to the stop.
                let better = front.map_or(true, |(best_side, best_offset, _)| {
                    side < best_side - 0.1 || (side < best_side + 0.1 && (offset - stop).abs() < (best_offset - stop).abs())
                });
                if better { front = Some((side, offset, gate)); }
            }
        }
    }
    let (_, start, gate) = front?;
    if (start - stop).abs() > MAX_WALK { return None; }
    let steps = ((start - stop).abs() / 5.0).ceil().max(1.0) as usize;
    Some(::std::iter::once(gate)
        .chain((0..=steps).map(|i| beside(path, start + (stop - start) * (i as f32 / steps as f32)).0))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use descartes::ClosedLinePath;

    fn line(a: (f32, f32), b: (f32, f32)) -> LinePath {
        LinePath::new(vec![P2::new(a.0, a.1), P2::new(b.0, b.1)].into()).unwrap()
    }
    fn lot(x: f32, y: f32) -> Area {
        let p = vec![P2::new(x, y), P2::new(x + 20., y), P2::new(x + 20., y - 20.), P2::new(x, y - 20.), P2::new(x, y)];
        Area::new_simple(ClosedLinePath::new(LinePath::new(p.into()).unwrap()).unwrap().to_clockwise())
    }
    /// Two lanes each way; travelling to +x the kerb is at the lower side.
    fn road() -> Vec<LinePath> {
        vec![line((0., -1.7), (200., -1.7)), line((0., -4.82), (200., -4.82)), line((200., 1.7), (0., 1.7)), line((200., 4.82), (0., 4.82))]
    }

    #[test]
    fn stops_are_at_the_kerb_and_away_from_junctions() {
        let lanes = road();
        let find = |x, y| snap(lanes.iter().enumerate(), P2::new(x, y), 15.);
        let (lane, place) = find(100., -1.5).unwrap();
        assert_eq!(lane, 1, "the inner lane has no kerb");
        assert!((place.kerb.y + 4.82 + KERB).abs() < 0.01 && (place.offset - 100.).abs() < 0.1);
        assert_eq!(find(100., 9.).unwrap().0, 3);
        assert!((find(1., -8.).unwrap().1.offset - ROOM_BEHIND).abs() < 0.1);
        assert!(find(100., 60.).is_none());
        for &(x, y) in &[(100., -8.), (1., 9.), (199., -8.)] {
            let (lane, place) = find(x, y).unwrap();
            assert_eq!(bind(lanes.iter().enumerate(), place.kerb).unwrap().0, lane, "a snapped stop can be built");
        }
        assert!(bind(lanes.iter().take(1).enumerate(), find(100., -8.).unwrap().1.kerb).is_none(), "the road became narrower");
        let old = find(100., -8.).unwrap().1;
        assert_eq!(bind_moved(lanes.iter().take(1).enumerate(), old.kerb, old.direction).unwrap().0, 0, "the stop moves to the new kerb");
        assert!(bind_moved(lanes.iter().skip(2).enumerate(), old.kerb, old.direction).is_none(), "never to the other direction");
        let narrow = at(&lanes[0], 100.).kerb;
        assert!(bind(lanes.iter().take(1).enumerate(), narrow).is_some() && bind(lanes.iter().enumerate(), narrow).is_none(), "the road became wider");
        assert_eq!(bind_moved(lanes.iter().enumerate(), narrow, old.direction).unwrap().0, 1);
    }

    #[test]
    fn people_walk_on_their_own_side_only() {
        let lanes = road();
        let walk = walk_from_lot(&lanes[1], 100., &lot(30., -8.)).unwrap();
        assert_eq!(walk[0], P2::new(50., -8.));
        assert!((walk.last().unwrap() - P2::new(100., -4.82 - KERB)).norm() < 0.01);
        assert!(walk.iter().skip(1).all(|p| (p.y + 4.82 + KERB).abs() < 0.01));
        assert!(walk_from_lot(&lanes[3], 100., &lot(30., -8.)).is_none(), "the other side of the road");
        assert!(walk_from_lot(&lanes[1], 100., &lot(30., -25.)).is_none(), "not at this road");
    }
}
