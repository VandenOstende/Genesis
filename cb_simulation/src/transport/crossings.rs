//! Where a walking or cycling path crosses an ordinary road, and the rules by
//! which people and cars share that place.
//!
//! A crossing works like a gate with two sides. Somebody waiting at the kerb
//! makes every lane hold its cars before the crossing. A lane reports that it
//! is locked when nobody drives on the crossing and every car that could reach
//! it has stopped; from then on no car passes the line. Only when all lanes
//! are locked people may step onto the road, and the lanes stay locked until
//! the last one has left it.
use compact::CVec;
use descartes::{Area, LinePath, P2, PointContainer};
use ordered_float::OrderedFloat;
use std::f32::INFINITY;
use dimensions::LANE_WIDTH;
use cb_planning::GestureID;
use cb_time::units::{Instant, Ticks};
use super::active_path::ActivePathPrototype;
use super::active_routing::{boundary_segments, crossings, cross, distance, Polyline, ROAD_CLEARANCE};
use super::microtraffic::{LaneLikeID, MICROTRAFFIC_UNREALISTIC_SLOWDOWN};

/// Free space between the nose of a waiting car and people on the crossing.
const STOP_GAP: f32 = 1.5;
const LEAVE_GAP: f32 = 0.5;
/// Room for a waiting car after a junction, and for a car that just left.
const ROOM_BEFORE: f32 = 8.0;
const ROOM_AFTER: f32 = 6.0;
/// The next lane takes a vehicle over at its middle, when its tail is still
/// here; the tail of a bus is 7.5 m further back.
const LONGEST_TAIL: f32 = 8.0;
/// Crossing must be quick, so a path may not run along the road (45 degrees).
const MIN_SINE: f32 = 0.7;
const SLOWEST_SPEED: f32 = 1.4;
/// Cars come to rest with their middle about 8 m before an obstacle.
const STOPPED_AT: f32 = 8.0;
const STANDING: f32 = 0.5;
const HARDEST_BRAKING: f32 = 4.0;
/// Cars still on the previous lane need this long to appear or to brake.
const NEAR_LANE_START: f32 = 40.0;
const NEAR_START_TICKS: u32 = 60;

/// Part of one lane: the nose of a car waits at `line`, and a car has left the
/// crossing when its tail is past `end`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CrossingZone { pub line: f32, pub end: f32, pub seconds: f32 }

/// Where a vehicle begins and ends on its lane, whatever its length.
#[derive(Copy, Clone, Debug)]
pub struct Extent { pub front: f32, pub rear: f32, pub velocity: f32 }

#[derive(Copy, Clone)]
pub struct CrossingHold { pub id: u64, pub zone: CrossingZone, pub since: Instant, pub locked: bool }

impl CrossingHold {
    pub fn covers(&self, car: Extent) -> bool { car.front > self.zone.line && car.rear <= self.zone.end }

    /// The standing obstacle that makes a car, whose nose is `nose` metres
    /// ahead of its position, stop just before the line.
    pub fn obstacle_position(&self, nose: f32) -> f32 { self.zone.line - 0.5 - nose + STOPPED_AT }

    /// Whether this car has to wait. A car too close to stop drives on, and
    /// people wait for it.
    pub fn stops(&self, car: Extent) -> bool {
        let room = self.zone.line - car.front;
        room >= 0.0 && (self.locked || car.velocity < STANDING || car.velocity * car.velocity <= 2.0 * HARDEST_BRAKING * room)
    }

    /// Safe without trusting anyone's brakes: cars stand still, or are too far
    /// away to arrive before people are across.
    pub fn can_lock(&self, now: Instant, mut cars: impl Iterator<Item = Extent>) -> bool {
        let wait = if self.zone.line < NEAR_LANE_START { NEAR_START_TICKS } else { 0 };
        now >= self.since + Ticks(wait) && cars.all(|car| {
            car.rear > self.zone.end
                || (car.front <= self.zone.line
                    && (car.velocity < STANDING || self.zone.line - car.front > car.velocity * self.zone.seconds))
        })
    }

    /// How far a car has to be set back: the line cannot be passed once people
    /// rely on it.
    pub fn excess(&self, before: f32, after: f32) -> f32 {
        if self.locked && before <= self.zone.line && after > self.zone.line { after - self.zone.line } else { 0.0 }
    }
}

#[derive(Copy, Clone)]
pub struct CrossingLane { pub lane: LaneLikeID, pub zone: CrossingZone, pub locked: bool }

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum CrossingPhase { Free, Requested, Open(Instant), Closing, Rest(Instant) }

/// `from` and `to` are the kerbs, measured along the path.
#[derive(Compact, Clone)]
pub struct Crossing {
    pub id: u64,
    pub gesture: GestureID,
    pub from: f32,
    pub to: f32,
    pub width: f32,
    pub points: CVec<P2>,
    /// The part of `points` that lies on the lanes themselves, for the stripes.
    pub stripes: (f32, f32),
    pub lanes: CVec<CrossingLane>,
    pub phase: CrossingPhase,
}

impl Crossing {
    pub fn same_place(&self, other: &Crossing) -> bool {
        self.gesture == other.gesture && (self.from - other.from).abs() < 0.01 && (self.to - other.to).abs() < 0.01
            && self.lanes.len() == other.lanes.len()
            && self.lanes.iter().all(|a| other.lanes.iter().any(|b| a.lane == b.lane && a.zone == b.zone))
    }
    pub fn contains(&self, offset: f32) -> bool { offset >= self.from - 0.02 && offset <= self.to + 0.02 }
}

fn cut(line: &Polyline, from: f32, to: f32) -> Vec<P2> {
    let mut points = vec![line.point(from)];
    points.extend(line.offsets.iter().zip(line.path.points.iter())
        .filter(|(o, _)| **o > from + 0.001 && **o < to - 0.001).map(|(_, p)| *p));
    points.push(line.point(to));
    points
}

fn to_segments(p: P2, points: &[P2]) -> f32 {
    points.windows(2).map(|w| distance(p, super::active_routing::projection(p, w[0], w[1]).0))
        .min_by_key(|d| OrderedFloat(*d)).unwrap_or(INFINITY)
}

/// The part of one lane below the crossing. `Ok(None)` if it stays clear.
fn zone(points: &[P2], width: f32, lane: &LinePath, seconds: f32) -> Result<Option<(CrossingZone, f32)>, ()> {
    let near = |p: P2, room: f32| to_segments(p, points) < width * 0.5 + room;
    let (mut along, mut hits) = (0.0, Vec::<(f32, f32, f32)>::new());
    let middle = points[points.len() / 2];
    let reach = points.iter().map(|p| distance(*p, middle)).fold(0.0, f32::max) + width + 10.0;
    for l in lane.points.windows(2) {
        let length = distance(l[0], l[1]);
        // Most lanes of a city are nowhere near this crossing.
        let is_near = distance(super::active_routing::projection(middle, l[0], l[1]).0, middle) < reach;
        let mut walked = 0.0;
        for w in points.windows(2).filter(|_| is_near) {
            for t in crossings(l[0], l[1], w[0], w[1]) {
                let (v, d) = (l[1] - l[0], w[1] - w[0]);
                let sine = cross(v.x, v.y, d.x, d.y).abs() / (length * distance(w[0], w[1])).max(0.0001);
                if !hits.iter().any(|h| (h.0 - (along + t * length)).abs() < 0.05) { hits.push((along + t * length, sine, walked + distance(w[0], l[0] + v * t))); }
            }
            walked += distance(w[0], w[1]);
        }
        along += length;
    }
    match hits.len() {
        0 if near(lane.points[0], ROOM_AFTER) || near(*lane.points.last().unwrap(), ROOM_AFTER) => Err(()),
        0 => Ok(None),
        1 => {
            let (at, sine, walked) = hits[0];
            if sine < MIN_SINE { return Err(()); }
            let half = (width * 0.5 + 1.6 * (1.0 - sine * sine).max(0.0).sqrt()) / sine + 0.3;
            let zone = CrossingZone { line: at - half - STOP_GAP, end: at + half + LEAVE_GAP, seconds };
            if zone.line < ROOM_BEFORE || zone.end > along - LONGEST_TAIL { Err(()) } else { Ok(Some((zone, walked))) }
        }
        _ => Err(()),
    }
}

/// All usable crossings, and the number of places where a path meets a road
/// but nobody can cross: in or close to a junction, at a flat angle, or where
/// the path ends on the road. `closed` areas can never be crossed.
pub fn find(paths: &[ActivePathPrototype], roads: &[Area], closed: &[Area], lanes: &[(LaneLikeID, LinePath)]) -> (Vec<Crossing>, usize) {
    let (mut found, mut unusable) = (Vec::new(), 0);
    for path in paths {
        let line = Polyline::new(path);
        let length = *line.offsets.last().unwrap();
        let hits = |areas: &[Area]| {
            let mut all = Vec::new();
            for (i, w) in path.path.points.windows(2).enumerate() {
                let low = P2::new(w[0].x.min(w[1].x), w[0].y.min(w[1].y));
                let high = P2::new(w[0].x.max(w[1].x), w[0].y.max(w[1].y));
                for (c, d) in areas.iter().flat_map(|a| boundary_segments(a)) {
                    if c.x.max(d.x) < low.x || c.x.min(d.x) > high.x || c.y.max(d.y) < low.y || c.y.min(d.y) > high.y { continue; }
                    all.extend(crossings(w[0], w[1], c, d).into_iter().map(|t| line.offsets[i] + t * (line.offsets[i + 1] - line.offsets[i])));
                }
            }
            all
        };
        let mut cuts = hits(roads);
        cuts.extend([0.0, length].iter().cloned());
        cuts.sort_by_key(|o| OrderedFloat(*o));
        let mut spans = Vec::<(f32, f32)>::new();
        for pair in cuts.windows(2) {
            let middle = line.point((pair[0] + pair[1]) * 0.5);
            if pair[1] - pair[0] < 0.001 || !roads.iter().any(|a| a.contains(middle)) { continue; }
            let (from, to) = (pair[0] - ROAD_CLEARANCE, pair[1] + ROAD_CLEARANCE);
            match spans.last_mut() {
                Some(ref mut last) if last.1 >= from => last.1 = to,
                _ => spans.push((from, to)),
            }
        }
        if spans.is_empty() { continue; }
        let blocked = hits(closed);
        for (from, to) in spans {
            let points = cut(&line, from.max(0.0), to.min(length));
            let middle = line.point((from + to) * 0.5);
            let free = from >= 0.0 && to <= length && !blocked.iter().any(|o| *o >= from && *o <= to)
                && !closed.iter().any(|a| a.contains(middle));
            let seconds = (to - from) / SLOWEST_SPEED / MICROTRAFFIC_UNREALISTIC_SLOWDOWN + 1.5;
            let on_lanes = if free {
                lanes.iter().filter_map(|(id, lane)| match zone(&points, path.kind.width(), lane, seconds) {
                    Ok(None) => None,
                    Ok(Some((zone, walked))) => Some(Ok((CrossingLane { lane: *id, zone, locked: false }, walked))),
                    Err(()) => Some(Err(())),
                }).collect::<Result<Vec<_>, ()>>()
            } else { Err(()) };
            match on_lanes {
                Ok(ref on) if !on.is_empty() => found.push(Crossing {
                    id: 0, gesture: path.gesture, from, to, width: path.kind.width(), points: points.into(),
                    stripes: on.iter().fold((INFINITY, 0.0), |s, (_, at)| (s.0.min(at - LANE_WIDTH * 0.5), s.1.max(at + LANE_WIDTH * 0.5))),
                    lanes: on.iter().map(|(lane, _)| *lane).collect(), phase: CrossingPhase::Free,
                }),
                _ => unusable += 1,
            }
        }
    }
    (found, unusable)
}
