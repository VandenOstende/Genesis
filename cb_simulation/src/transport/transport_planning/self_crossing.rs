//! A road that crosses or reaches itself. The planner only recognises junctions
//! between separate roads, so such a road is divided halfway each loop. Every
//! junction is then an ordinary one, and the two halves join lane to lane.
use super::{FlatRoadSection, RoadLaneConfig, RoadSectionKey};
use cb_planning::StepID;
use std::hash::{Hash, Hasher};
use descartes::{Intersect, LinePath, LineSegment, Segment, N, P2};
use dimensions::LANE_DISTANCE;

/// Sharper than this, a road runs alongside itself instead of across.
const MIN_SINE: N = 0.42;
const MAX_MEETINGS: usize = 40;

/// Identity of one stretch of a divided road. The first keeps the road's own
/// identity, so the prototypes of all other roads stay the same.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(super) struct StretchKey { road: RoadSectionKey, stretch: u8 }
impl StretchKey {
    pub(super) fn whole(road: RoadSectionKey) -> Self { StretchKey { road, stretch: 0 } }
}
impl Hash for StretchKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.road.hash(state);
        if self.stretch != 0 { "self-crossing-stretch-v1".hash(state); self.stretch.hash(state); }
    }
}
pub(super) type Stretch = (StretchKey, StepID, RoadLaneConfig, LinePath, bool, bool);

/// Distances along the road of one place where it meets itself.
#[derive(Copy, Clone, Debug)]
pub struct Meeting { pub first: N, pub second: N, sine: N }

fn clearance(config: RoadLaneConfig) -> N {
    LANE_DISTANCE * (N::from(config.n_lanes_forward) + N::from(config.n_lanes_backward) + 0.8)
}

fn on_segment(q: P2, a: P2, b: P2) -> (N, N) {
    let ab = b - a;
    let t = ((q - a).dot(&ab) / ab.norm_squared().max(1e-6)).max(0.).min(1.);
    (t * ab.norm(), (q - (a + ab * t)).norm())
}

pub fn meetings(path: &LinePath, config: RoadLaneConfig) -> Vec<Meeting> {
    let (points, at, length) = (&path.points, &path.distances, path.length());
    let sine = |a: N, b: N| {
        let (a, b) = (path.direction_along(a), path.direction_along(b));
        (a.x * b.y - a.y * b.x).abs()
    };
    let mut found: Vec<Meeting> = vec![];
    let mut add = |first: N, second: N, sine: N| {
        // A crossing on a shared point of two segments is reported by both.
        if !found.iter().any(|m| (m.first - first).abs() < 1. && (m.second - second).abs() < 1.) {
            found.push(Meeting { first, second, sine });
        }
    };
    // An end that stops on the road's own earlier or later stretch.
    let (wide, apart) = (clearance(config) / 2., clearance(config) * 2.5);
    for &(tip, tip_at) in &[(path.end(), length), (path.start(), 0.)] {
        let nearest = (0..points.len() - 1).filter_map(|i| {
            let (along, distance) = on_segment(tip, points[i], points[i + 1]);
            let along = at[i] + along;
            if (along - tip_at).abs() > apart && distance < wide { Some((along, distance)) } else { None }
        }).min_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        if let Some((along, _)) = nearest {
            let (first, second) = (along.min(tip_at), along.max(tip_at));
            // Start and end of a closed loop simply continue into each other.
            let closing = first < 1. && second > length - 1.
                && path.start_direction().dot(&path.end_direction()) > 0.5;
            add(first, second, if closing { 1. } else { sine(first, second) });
        }
    }
    for i in 0..points.len() - 1 {
        for j in i + 2..points.len() - 1 {
            let (a, b, c, d) = (points[i], points[i + 1], points[j], points[j + 1]);
            if a.x.min(b.x) > c.x.max(d.x) || c.x.min(d.x) > a.x.max(b.x)
                || a.y.min(b.y) > c.y.max(d.y) || c.y.min(d.y) > a.y.max(b.y) { continue; }
            let (one, two) = (LineSegment::new(a, b), LineSegment::new(c, d));
            if let Some(hit) = (one, two).intersect().first() {
                let (a, b) = (one.direction(), two.direction());
                add(at[i] + hit.along_a, at[j] + hit.along_b, (a.x * b.y - a.y * b.x).abs());
            }
        }
    }
    found.sort_by(|a, b| a.second.partial_cmp(&b.second).unwrap());
    found
}

/// How far a junction reaches along either branch of this meeting.
fn reach(meeting: &Meeting, config: RoadLaneConfig) -> N {
    clearance(config) * (1. / meeting.sine.max(MIN_SINE) + 1.)
}

/// Whether the road may be built: it crosses itself cleanly or not at all.
pub fn allowed(path: &LinePath, config: RoadLaneConfig) -> bool {
    let meetings = meetings(path, config);
    if meetings.len() > MAX_MEETINGS || meetings.iter().any(|m|
        m.sine < MIN_SINE || m.second - m.first < 2. * reach(m, config)) { return false; }
    let (points, at, near) = (&path.points, &path.distances, clearance(config));
    for i in 0..points.len() - 1 {
        for j in i + 2..points.len() - 1 {
            let (a, b, c, d) = (points[i], points[i + 1], points[j], points[j + 1]);
            if a.x.min(b.x) > c.x.max(d.x) + near || c.x.min(d.x) > a.x.max(b.x) + near
                || a.y.min(b.y) > c.y.max(d.y) + near || c.y.min(d.y) > a.y.max(b.y) + near { continue; }
            let (pa, da) = on_segment(a, c, d);
            let (pb, db) = on_segment(b, c, d);
            let (pc, dc) = on_segment(c, a, b);
            let (pd, dd) = on_segment(d, a, b);
            let close = [(at[i], at[j] + pa, da), (at[i + 1], at[j] + pb, db),
                (at[i] + pc, at[j], dc), (at[i] + pd, at[j + 1], dd)];
            if close.iter().any(|&(one, two, distance)| distance < near && two - one > near * 2.5 && !meetings.iter().any(|m| {
                let reach = reach(m, config);
                (one - m.first).abs() <= reach && (two - m.second).abs() <= reach
            })) { return false; }
        }
    }
    true
}

/// Divide every road that meets itself; all other roads pass through unchanged.
pub(super) fn divide(roads: Vec<FlatRoadSection>) -> Vec<Stretch> {
    roads.into_iter().flat_map(|road| {
        let (key, step, config, path, cap_start, cap_end) = road;
        let mut cuts = vec![0.];
        for m in meetings(&path, config) {
            if m.first >= *cuts.last().unwrap() { 
                // Halfway a straight piece, so that both halves end at the same angle.
                let middle = (m.first + m.second) / 2.;
                let piece = path.distances.windows(2).find(|d| d[1] >= middle).unwrap();
                let (from, to) = (piece[0].max(m.first), piece[1].min(m.second));
                cuts.push(if to - from > 20. { middle } else { (from + to) / 2. });
            }
        }
        cuts.push(path.length());
        let last = cuts.len() - 2;
        if last == 0 || last > MAX_MEETINGS { return vec![(StretchKey::whole(key), step, config, path, cap_start, cap_end)]; }
        cuts.windows(2).enumerate().filter_map(|(i, ends)| path.subsection(ends[0], ends[1])
            .map(|part| (StretchKey { road: key, stretch: i as u8 }, step, config, part, cap_start && i == 0, cap_end && i == last)))
            .collect()
    }).collect()
}
