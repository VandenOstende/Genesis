//! Places where one road simply goes on as another, for example with more lanes.
//! Such a join is no crossing: it takes little room and traffic never waits.
use descartes::{Intersect, LinePath, N, P2, V2};
use dimensions::LANE_DISTANCE;
use super::self_crossing::Stretch;

const CAP_DEPTH: N = 7.5;
const MIN_CAP_DEPTH: N = 1.25;
const NEARBY: N = 40.;

pub(super) struct Joins { next: Vec<[Option<(usize, usize)>; 2]>, depth: Vec<[N; 2]>, endless: Vec<bool> }

/// Ends of a stretch: its place and the direction away from the stretch.
fn tip(path: &LinePath, end: usize) -> (P2, V2) {
    if end == 0 { (path.start(), -path.start_direction()) } else { (path.end(), path.end_direction()) }
}

fn half_width(road: &Stretch) -> N { (N::from(road.2.n_lanes_forward.max(road.2.n_lanes_backward)) + 1.2) * LANE_DISTANCE }

/// Whether as many lanes arrive at this join as go on, both ways.
fn same_lanes(a: &Stretch, a_end: usize, b: &Stretch, b_end: usize) -> bool {
    let (ahead, back) = (a.2.n_lanes_forward, a.2.n_lanes_backward);
    if a_end != b_end { (ahead, back) == (b.2.n_lanes_forward, b.2.n_lanes_backward) }
    else { (ahead, back) == (b.2.n_lanes_backward, b.2.n_lanes_forward) }
}

/// How much of this stretch is free between this end and the next crossing.
fn free(roads: &[Stretch], index: usize, end: usize, partner: usize) -> N {
    let path = &roads[index].3;
    let length = path.length();
    let from_end = |along: N| if end == 0 { along } else { length - along };
    let here = tip(path, end).0;
    roads.iter().enumerate().filter(|(i, _)| *i != index && *i != partner)
        .filter(|(_, other)| other.3.distance_to(here) < NEARBY)
        .flat_map(|(_, other)| {
            let wide = half_width(other);
            let ends = [other.3.start(), other.3.end()];
            let touching = ends.iter().filter(|p| path.distance_to(**p) < half_width(&roads[index]))
                .filter_map(|p| path.project(*p)).map(|(along, _)| along).collect::<Vec<_>>();
            (path, &other.3).intersect().iter().map(|hit| hit.along_a).chain(touching)
                .map(|along| from_end(along) - wide).collect::<Vec<_>>()
        }).fold(length, N::min)
}

impl Joins {
    pub(super) fn of(roads: &[Stretch]) -> Self {
        let tips: Vec<(usize, usize, P2, V2)> = roads.iter().enumerate().flat_map(|(i, road)| {
            [(0, road.4), (1, road.5)].iter().filter(|e| e.1).map(|e| { let (p, d) = tip(&road.3, e.0); (i, e.0, p, d) }).collect::<Vec<_>>()
        }).collect();
        let mut next = vec![[None, None]; roads.len()];
        for &(i, end, p, d) in &tips {
            let here: Vec<_> = tips.iter().filter(|o| (o.0, o.1) != (i, end) && (o.2 - p).norm() < 0.5).collect();
            if let [&(j, other_end, _, other)] = here.as_slice() {
                let crossed = roads.iter().enumerate().any(|(k, road)| k != i && k != j && road.3.distance_to(p) < half_width(road));
                if j != i && d.dot(&other) < -0.95 && !crossed { next[i][end] = Some((j, other_end)); }
            }
        }
        let mut depth = vec![[CAP_DEPTH; 2]; roads.len()];
        for i in 0..roads.len() { for end in 0..2 {
            if let Some((j, other_end)) = next[i][end] {
                let own = free(roads, i, end, j);
                // Where lanes begin or end, cars need all the length there is
                // to pass a car that waits beside them.
                let room = if same_lanes(&roads[i], end, &roads[j], other_end) { own.min(free(roads, j, other_end, i)) } else { own };
                depth[i][end] = (room / 3.).min(CAP_DEPTH).max(MIN_CAP_DEPTH);
            }
        } }
        // A ring of roads without any other junction still needs places to turn.
        let endless = (0..roads.len()).map(|start| {
            let (mut road, mut end) = (start, 1);
            for _ in 0..roads.len() {
                match next[road][end] {
                    Some((j, _)) if j == start => return true,
                    Some((j, other_end)) => { road = j; end = 1 - other_end; }
                    None => return if end == 0 { !roads[road].4 } else { !roads[road].5 },
                }
            }
            true
        }).collect();
        Joins { next, depth, endless }
    }
    /// How far the junction area at this end reaches into the road, and past it.
    pub(super) fn cap_depth(&self, road: usize, end: usize) -> (N, N) {
        let own = self.depth[road][end];
        (own, if self.next[road][end].is_some() { MIN_CAP_DEPTH } else { own })
    }
    /// Whether these two roads are one continuing road.
    pub(super) fn flows(&self, a: usize, b: usize) -> bool {
        !self.endless[a] && !self.endless[b] && self.next[a].iter().any(|n| n.map_or(false, |n| n.0 == b))
    }
}
