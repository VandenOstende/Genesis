//! Where lanes enter and leave junctions. Lanes of one road that arrive together
//! stop side by side, also where roads meet at a sharp angle.
use descartes::{Area, Intersect, LinePath, PointContainer, N};
use dimensions::LANE_DISTANCE;
use ordered_float::OrderedFloat;

#[derive(Copy, Clone, PartialEq, Debug)]
pub enum JunctionKind { DeadEnd, Shared, Roundabout }

/// One lane through one junction, as distances along that lane.
#[derive(Copy, Clone, Debug)]
pub struct LanePass { pub junction: usize, pub enter: Option<N>, pub leave: Option<N> }

/// A road that starts in a junction may stick out of its far side by this much.
const STUB: N = 8.;
/// Smaller differences between neighbouring lanes are left as they are.
const MAX_STAGGER: N = 1.;
/// Road that always remains between two junctions.
const MIN_BETWEEN: N = 8.;

/// Rounding between two touching roads can leave an area without any width.
pub fn is_sliver(area: &Area) -> bool {
    let path = area.primitives[0].boundary.path();
    let base = path.start();
    let size = path.points.windows(2).map(|w| {
        let (a, b) = (w[0] - base, w[1] - base);
        a.x * b.y - a.y * b.x
    }).sum::<N>().abs() / 2.;
    size < 0.3 * path.length()
}

pub fn passes(lane: &LinePath, junctions: &[(Area, JunctionKind)]) -> Vec<LanePass> {
    let length = lane.length();
    junctions.iter().enumerate().filter_map(|(junction, (area, kind))| {
        let mut at: Vec<N> = (lane, area.primitives[0].boundary.path()).intersect().iter().map(|i| i.along_a).collect();
        at.sort_by_key(|&a| OrderedFloat(a));
        let (starts, ends) = (area.contains(lane.start()), area.contains(lane.end()));
        let pass = |enter, leave| Some(LanePass { junction, enter, leave });
        if *kind != JunctionKind::Shared {
            return match at.len() {
                0 => None,
                1 if starts => pass(None, Some(at[0])),
                1 if ends => pass(Some(at[0]), None),
                1 => None,
                n => pass(Some(at[0]), Some(at[n - 1])),
            };
        }
        if at.is_empty() { return if starts && ends { pass(None, None) } else { None }; }
        let (first, last) = (at[0], at[at.len() - 1]);
        // Short stretches, such as the foot of a bridge, keep their own end.
        let stub = STUB.min(length / 3.);
        let starts = starts || first < stub;
        let ends = ends || last > length - stub;
        match (starts, ends) {
            (false, false) if at.len() == 1 => None, // Only touches a corner.
            (false, false) => pass(Some(first), Some(last)),
            (true, false) => pass(None, Some(last)),
            (false, true) => pass(Some(first), None),
            (true, true) => {
                // Starts and ends here: what remains is the longest stretch outside.
                let outside = at.windows(2).filter(|w| !area.contains(lane.along((w[0] + w[1]) / 2.)))
                    .max_by_key(|w| OrderedFloat(w[1] - w[0]));
                match outside {
                    Some(w) if w[1] - w[0] > STUB => pass(Some(w[1]), Some(w[0])),
                    _ => pass(None, None),
                }
            }
        }
    }).collect()
}

/// Let all lanes of one direction stop, and start, at the lane that does so furthest out.
pub fn square(lanes: &[&LinePath], passes: &mut [Vec<LanePass>], junctions: &[(Area, JunctionKind)]) {
    let original = passes.to_vec();
    for (junction, (_, kind)) in junctions.iter().enumerate() {
        if *kind != JunctionKind::Shared { continue; }
        for &entering in &[true, false] {
            let own = |lane: usize| original[lane].iter().find(|p| p.junction == junction)
                .and_then(|p| if entering { p.enter } else { p.leave });
            // The same cross section on every lane, for each lane's own boundary.
            let on = |from: usize, at: N, to: usize| if from == to { Some(at) } else {
                lanes[to].project_with_max_distance(lanes[from].along(at), 0.5, LANE_DISTANCE * 6.).map(|(along, _)| along)
            };
            for lane in 0..lanes.len() {
                let mine = match own(lane) { Some(at) => at, None => continue };
                let all = (0..lanes.len()).filter_map(|other| on(other, own(other)?, lane));
                let goal = if entering { all.fold(mine, N::min) } else { all.fold(mine, N::max) };
                if (goal - mine).abs() <= MAX_STAGGER { continue; }
                // Stay clear of the junction before or after this one.
                let others = original[lane].iter().filter(|p| p.junction != junction);
                let at = if entering {
                    let before = others.filter_map(|p| p.leave).filter(|&l| l < mine).fold(0., N::max);
                    goal.max((before + mine) / 2.).max((before + MIN_BETWEEN).min(mine))
                } else {
                    let after = others.filter_map(|p| p.enter).filter(|&e| e > mine).fold(lanes[lane].length(), N::min);
                    goal.min((after + mine) / 2.).min((after - MIN_BETWEEN).max(mine))
                };
                let pass = passes[lane].iter_mut().find(|p| p.junction == junction).unwrap();
                if entering { pass.enter = Some(at) } else { pass.leave = Some(at) }
            }
        }
    }
}
