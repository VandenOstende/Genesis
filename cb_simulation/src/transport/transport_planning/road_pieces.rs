//! Roads are drawn as one line, but the player changes them piece by piece.
//! Nodes divide every road: one at each end and junction, and one every 15 m
//! in between. Pieces are derived from the plan and never saved. Changing some
//! of them divides the road gesture there; equal neighbours become one again.
use descartes::{ArcLinePath, ArcOrLineSegment, Area, Closedness, Corner, EditArcLinePath, Intersect,
    LinePath, N, P2, PointContainer, ResolutionStrategy, Segment, V2, WithUniqueOrthogonal};
use cb_planning::{GestureID, PlanResult, PlanResultUpdate};
use compact::CVec;
use dimensions::LANE_DISTANCE;
use planning::{CBGestureIntent, CBPrototypeKind};
use super::{calculate_prototypes, self_crossing, IntersectionPrototype, RoadIntent, RoadLaneConfig, RoadPrototype};
use super::roundabout_site::{self, history, road_path, Entries};
use super::vertical_planning::{explain, RoadVerticalProfile};

pub const PIECE_LENGTH: N = 15.;
/// A shorter rest has no room for a lane of its own and joins its neighbour.
pub const MIN_REST: N = 5.;
/// Ends this close, in the same direction, are one continuing road.
const SAME_PLACE: N = 0.2;
const SAME_DIRECTION: N = 0.9998;
const SURROUNDINGS: N = 60.;
const MAX_ANGLE: N = 0.12;

/// One piece of one road. `shown` leaves out what lies inside a junction.
#[derive(Clone, Debug)]
pub struct RoadPiece {
    pub road: GestureID,
    pub index: usize,
    pub shown: LinePath,
    pub config: RoadLaneConfig,
    /// Bridges and tunnels keep their ramps, so they only change as a whole.
    pub whole: bool,
    /// The nodes at both ends.
    pub nodes: (P2, P2),
    from: N,
    to: N,
}

/// Distance from the drawn line to the left and right edge of the lanes.
pub fn edges(config: RoadLaneConfig) -> (N, N) {
    let side = |lanes: u8| (N::from(lanes) + 0.1).max(0.4) * LANE_DISTANCE;
    (side(config.n_lanes_backward), side(config.n_lanes_forward))
}

fn road(intent: &CBGestureIntent) -> Option<&RoadIntent> {
    if let CBGestureIntent::Road(ref road) = *intent { Some(road) } else { None }
}

fn bounds(points: &[P2]) -> [N; 4] {
    points.iter().fold([N::MAX, N::MAX, N::MIN, N::MIN], |b, p| [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)])
}

fn apart(a: &[N; 4], b: &[N; 4], margin: N) -> bool {
    a[0] > b[2] + margin || b[0] > a[2] + margin || a[1] > b[3] + margin || b[1] > a[3] + margin
}

/// Where `line` runs inside `area`, as distances along `line`.
fn inside(line: &LinePath, area: &Area) -> Vec<(N, N)> {
    let mut at: Vec<N> = (line, area.primitives[0].boundary.path()).intersect().iter().map(|hit| hit.along_a).collect();
    at.push(0.);
    at.push(line.length());
    at.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut found: Vec<(N, N)> = vec![];
    for ends in at.windows(2) {
        if ends[1] - ends[0] < 0.01 || !area.contains(line.along((ends[0] + ends[1]) / 2.)) { continue; }
        match found.last_mut() {
            Some(last) if ends[0] - last.1 < 0.1 => last.1 = ends[1],
            _ => found.push((ends[0], ends[1])),
        }
    }
    found
}

struct Line { id: GestureID, intent: RoadIntent, path: LinePath, bounds: [N; 4] }

fn lines(entries: &[(GestureID, CBGestureIntent)]) -> Vec<Line> {
    entries.iter().filter_map(|(id, intent)| {
        let path = road_path(intent)?;
        Some(Line { id: *id, intent: road(intent)?.clone(), bounds: bounds(&path.points), path })
    }).collect()
}

/// A junction along a road: the node, and the stretch that belongs to it.
#[derive(Copy, Clone, Debug)]
struct Stop { node: N, from: N, to: N }

fn stops(line: &Line, all: &[Line], junctions: &[(Area, [N; 4])], rings: &[P2]) -> Vec<Stop> {
    let (path, length) = (&line.path, line.path.length());
    let (left, right) = edges(line.intent.lane_config.normalized());
    let mut found: Vec<Stop> = vec![];
    for (area, size) in junctions.iter().filter(|(_, size)| !apart(size, &line.bounds, left.max(right))) {
        let others: Vec<&Line> = all.iter().filter(|other| other.id != line.id && !apart(size, &other.bounds, 0.)
            && (area.contains(other.path.start()) || area.contains(other.path.end())
                || !(&other.path, area.primitives[0].boundary.path()).intersect().is_empty())).collect();
        let ring = rings.iter().find(|center| area.contains(**center));
        let edges: Vec<Vec<(N, N)>> = [-left, right].iter().filter_map(|&side| path.shift_orthogonally(side)).map(|edge|
            inside(&edge, area).into_iter().filter_map(|(from, to)| {
                let on = |at: N| path.project_with_max_distance(edge.along(at), 0.5, left.max(right) + 1.).map(|(along, _)| along);
                Some((on(from)?, on(to)?))
            }).collect()).collect();
        for (mut from, mut to) in inside(path, area) {
            let (starts, ends) = (from < 0.1, to > length - 0.1);
            // The end of this road, or one road that simply goes on from there.
            let own_end = if starts { path.start() } else { path.end() };
            let plain = ring.is_none() && (starts != ends) && match others.as_slice() {
                [] => true,
                [other] => {
                    let own = if starts { -path.start_direction() } else { path.end_direction() };
                    let close = |p: P2| (p - own_end).norm() < 0.5;
                    (close(other.path.start()) && other.path.start_direction().dot(&own) > 0.95)
                        || (close(other.path.end()) && other.path.end_direction().dot(&-own) > 0.95)
                }
                _ => false,
            };
            if plain {
                let node = if starts { 0. } else { length };
                found.push(Stop { node, from: node, to: node });
                continue;
            }
            for &(a, b) in edges.iter().flat_map(|e| e) {
                if a < to && b > from { from = from.min(a); to = to.max(b); }
            }
            let node = if starts { 0. } else if ends { length } else {
                let meets: Vec<N> = others.iter().flat_map(|other| (path, &other.path).intersect().iter().map(|hit| hit.along_a).collect::<Vec<_>>())
                    .filter(|&at| at > from && at < to).collect();
                let near = |p: P2| path.project(p).map(|(along, _)| along).filter(|&at| at > from && at < to);
                ring.and_then(|center| near(*center))
                    .or_else(|| if meets.is_empty() { None } else { Some(meets.iter().sum::<N>() / meets.len() as N) })
                    .or_else(|| others.iter().flat_map(|other| vec![other.path.start(), other.path.end()])
                        .filter(|p| area.contains(*p)).filter_map(near).next())
                    .unwrap_or((from + to) / 2.)
            };
            found.push(Stop { node, from: if starts { 0. } else { from }, to: if ends { length } else { to } });
        }
    }
    found.sort_by(|a, b| a.node.partial_cmp(&b.node).unwrap());
    let mut joined: Vec<Stop> = vec![];
    for stop in found {
        match joined.last_mut() {
            Some(last) if stop.from <= last.to + 0.1 && stop.node - last.node < 1. => { last.from = last.from.min(stop.from); last.to = last.to.max(stop.to); }
            _ => joined.push(stop),
        }
    }
    joined
}

/// Node to node, and the part of it outside junctions.
fn divide(length: N, stops: &[Stop]) -> Vec<(N, N, N, N)> {
    let mut nodes = stops.to_vec();
    if nodes.first().map_or(true, |s| s.node > 0.) { nodes.insert(0, Stop { node: 0., from: 0., to: 0. }); }
    if nodes.last().unwrap().node < length { nodes.push(Stop { node: length, from: length, to: length }); }
    nodes.windows(2).flat_map(|ends| {
        let (a, b) = (ends[0], ends[1]);
        let free = b.from - a.to;
        if free < 1. { return vec![(a.node, b.node, a.node, b.node)]; }
        let mut count = (free / PIECE_LENGTH).floor() as usize;
        if count == 0 || free - count as N * PIECE_LENGTH >= MIN_REST { count += 1; }
        (0..count).map(|i| {
            let (from, to) = (a.to + i as N * PIECE_LENGTH, a.to + (i + 1) as N * PIECE_LENGTH);
            let (first, last) = (i == 0, i + 1 == count);
            (if first { a.node } else { from }, if last { b.node } else { to }, from, if last { b.from } else { to })
        }).collect()
    }).collect()
}

fn roads_and_rings(entries: &[(GestureID, CBGestureIntent)]) -> Entries {
    entries.iter().filter(|(_, i)| matches!(*i, CBGestureIntent::Road(_) | CBGestureIntent::Roundabout(_))).cloned().collect()
}

/// Every piece of every road, in the order in which each road was drawn.
pub fn pieces(entries: &[(GestureID, CBGestureIntent)]) -> Vec<RoadPiece> {
    let entries = roads_and_rings(entries);
    let prototypes = calculate_prototypes(&history(entries.clone()), &PlanResult::new()).unwrap_or_default();
    let junctions: Vec<(Area, [N; 4])> = prototypes.iter().filter_map(|p| match p.kind {
        CBPrototypeKind::Road(RoadPrototype::Intersection(IntersectionPrototype { ref area, .. })) =>
            Some((area.clone(), bounds(&area.primitives[0].boundary.path().points))),
        CBPrototypeKind::Road(RoadPrototype::GradeIntersection(IntersectionPrototype { ref area, .. }, grade)) if grade.has_ground_frontage() =>
            Some((area.clone(), bounds(&area.primitives[0].boundary.path().points))),
        _ => None,
    }).collect();
    let rings: Vec<P2> = entries.iter().filter_map(|(_, i)| if let CBGestureIntent::Roundabout(r) = *i { Some(r.center) } else { None }).collect();
    let all = lines(&entries);
    all.iter().flat_map(|line| {
        let whole = line.intent.vertical != RoadVerticalProfile::Ground;
        let length = line.path.length();
        let parts = if whole { vec![(0., length, 0., length)] } else { divide(length, &stops(line, &all, &junctions, &rings)) };
        parts.into_iter().enumerate().filter_map(|(index, (from, to, shown_from, shown_to))| Some(RoadPiece {
            road: line.id, index, whole, from, to, nodes: (line.path.along(from), line.path.along(to)), config: line.intent.lane_config.normalized(),
            shown: line.path.subsection(shown_from, shown_to)?,
        })).collect::<Vec<_>>()
    }).collect()
}

/// The same curve between two distances along its line path.
fn part(whole: &ArcLinePath, from: N, to: N) -> Option<Vec<Corner>> {
    let mut before = 0.;
    // Each corner with its exact tangent.
    let mut points: Vec<(P2, V2)> = vec![];
    for segment in whole.segments() {
        let drawn = LinePath::new(segment.subdivisions_without_end(MAX_ANGLE).into_iter().chain(Some(segment.end())).collect::<Vec<_>>().into());
        let drawn = match drawn { Some(d) => d, None => continue };
        let length = drawn.length();
        let at = |distance: N| -> (P2, V2) {
            let on = drawn.along(distance);
            match segment {
                ArcOrLineSegment::Line(ref line) => (on, line.direction()),
                ArcOrLineSegment::Arc(ref arc) => {
                    let outward = (on - arc.center()).normalize();
                    let along = outward.orthogonal_right();
                    let along = if along.dot(&drawn.direction_along(distance)) < 0. { -along } else { along };
                    (arc.center() + outward * arc.radius(), along)
                }
            }
        };
        let (a, b) = ((from - before).max(0.), (to - before).min(length));
        if b - a > 0.02 {
            let first = if a <= 0. { (segment.start(), segment.start_direction().normalize()) } else { at(a) };
            let last = if b >= length { (segment.end(), segment.end_direction().normalize()) } else { at(b) };
            match points.last().cloned() {
                None => points.push(first),
                Some(_) => { points.pop(); points.push(first); } // Leave a corner in the direction of what follows.
            }
            points.push(last);
        }
        before += length;
    }
    if points.len() < 2 { return None; }
    // See `fit_ground_road`: descartes only recognises a single arc by its own end tangent.
    let mut corners = vec![Corner::new(points[0].0, Some(points[0].1), Some(points[0].1))];
    for ends in points.windows(2) {
        let arc = ArcLinePath::arc(ends[0].0, ends[0].1, ends[1].0)?;
        corners.push(Corner::new(ends[1].0, Some(arc.end_direction()), Some(ends[1].1)));
    }
    Some(corners)
}

fn ground_road(corners: Vec<Corner>, config: RoadLaneConfig) -> CBGestureIntent {
    CBGestureIntent::Road(RoadIntent {
        path: EditArcLinePath::new(corners, ResolutionStrategy::AssumeSmooth, Closedness::NeverClosed),
        lane_config: config, vertical: RoadVerticalProfile::Ground,
    })
}

fn same(a: RoadLaneConfig, b: RoadLaneConfig) -> bool {
    (a.n_lanes_forward, a.n_lanes_backward, a.surface) == (b.n_lanes_forward, b.n_lanes_backward, b.surface)
}

/// Both roads as one, when `b` goes on where `a` ends.
fn joined(a: &CBGestureIntent, b: &CBGestureIntent) -> Option<CBGestureIntent> {
    let (one, two) = (road(a)?, road(b)?);
    let config = one.lane_config.normalized();
    if one.vertical != RoadVerticalProfile::Ground || two.vertical != RoadVerticalProfile::Ground
        || !same(config, two.lane_config.normalized()) { return None; }
    let (before, after) = (one.path.resolve().0?, two.path.resolve().0?);
    let (out, on) = (before.end_direction().normalize(), after.start_direction().normalize());
    if (before.end() - after.start()).norm() > SAME_PLACE || out.dot(&on) < SAME_DIRECTION
        || (before.start() - after.end()).norm() < 1. { return None; }
    // A straight road needs no corner where it was divided.
    let segments: Vec<ArcOrLineSegment> = before.segments().chain(after.segments()).collect();
    let mut points: Vec<(P2, V2)> = vec![];
    let mut straight = false;
    for segment in &segments {
        let line = matches!(segment, ArcOrLineSegment::Line(_));
        let direction = segment.start_direction().normalize();
        let goes_on = straight && line && points.last().map_or(false, |p| p.1.dot(&direction) > 0.999_999);
        if !goes_on { points.push((segment.start(), direction)); }
        straight = line;
    }
    let end = segments.last()?;
    points.push((end.end(), end.end_direction().normalize()));
    let mut corners = vec![Corner::new(points[0].0, Some(points[0].1), Some(points[0].1))];
    for ends in points.windows(2) {
        let arc = ArcLinePath::arc(ends[0].0, ends[0].1, ends[1].0)?;
        corners.push(Corner::new(ends[1].0, Some(arc.end_direction()), Some(ends[1].1)));
    }
    let whole = ground_road(corners, config);
    let path = road_path(&whole)?;
    let (a, b) = (road_path(a)?, road_path(b)?);
    if (path.length() - a.length() - b.length()).abs() > 0.5 || !self_crossing::allowed(&path, config) { return None; }
    Some(whole)
}

/// The new version of every road that changes when these pieces get other
/// lanes, or disappear without `lanes`. Nothing when they already are like that.
/// `new_id` names the parts that a road is divided into.
pub fn change(entries: &[(GestureID, CBGestureIntent)], selected: &[(GestureID, usize)], lanes: Option<RoadLaneConfig>,
    new_id: &mut dyn FnMut() -> GestureID) -> Result<Entries, String> {
    let lanes = lanes.map(|config| config.normalized());
    let roads = roads_and_rings(entries);
    let pieces = pieces(&roads);
    let mut changed: Entries = vec![];
    for (id, intent) in &roads {
        let old = match road(intent) { Some(r) if selected.iter().any(|s| s.0 == *id) => r, _ => continue };
        let config = old.lane_config.normalized();
        let own: Vec<&RoadPiece> = pieces.iter().filter(|p| p.road == *id).collect();
        if own.iter().any(|p| p.whole) {
            match lanes {
                None => changed.push((*id, CBGestureIntent::Bulldozed)),
                Some(new) if !same(new, config) => changed.push((*id, CBGestureIntent::Road(RoadIntent { lane_config: new, ..old.clone() }))),
                _ => {}
            }
            continue;
        }
        let mut runs: Vec<(N, N, Option<RoadLaneConfig>)> = vec![];
        for piece in &own {
            let new = if selected.contains(&(*id, piece.index)) { lanes } else { Some(config) };
            match runs.last_mut() {
                Some(run) if run.2.is_some() == new.is_some() && run.2.map_or(true, |r| new.map_or(false, |n| same(r, n))) => run.1 = piece.to,
                _ => runs.push((piece.from, piece.to, new)),
            }
        }
        if runs.len() == 1 && runs[0].2.map_or(false, |new| same(new, config)) { continue; }
        let kept: Vec<_> = runs.iter().filter_map(|run| run.2.map(|new| (run.0, run.1, new))).collect();
        if kept.is_empty() { changed.push((*id, CBGestureIntent::Bulldozed)); continue; }
        if kept.len() == 1 && runs.len() == 1 {
            changed.push((*id, CBGestureIntent::Road(RoadIntent { lane_config: kept[0].2, ..old.clone() })));
            continue;
        }
        let path = old.path.resolve().0.ok_or("This road has no shape")?;
        let drawn = road_path(intent).ok_or("This road has no shape")?;
        for (i, &(from, to, new)) in kept.iter().enumerate() {
            let intent = ground_road(part(&path, from, to).ok_or("This piece is too short to change")?, new);
            let fits = road_path(&intent).map_or(false, |p| (p.start() - drawn.along(from)).norm() < 0.3
                && (p.end() - drawn.along(to)).norm() < 0.3 && (p.length() - (to - from)).abs() < 0.5);
            if !fits { return Err("This bend cannot be divided here".into()); }
            changed.push((if i == 0 { *id } else { new_id() }, intent));
        }
    }
    join_equal_neighbours(&roads, &mut changed);
    if lanes.is_some() { refused(entries, &changed, lanes)?; }
    Ok(changed)
}

fn with(entries: &[(GestureID, CBGestureIntent)], changed: &[(GestureID, CBGestureIntent)]) -> Entries {
    entries.iter().filter(|(id, _)| !changed.iter().any(|c| c.0 == *id)).chain(changed)
        .filter(|(_, i)| !matches!(*i, CBGestureIntent::Bulldozed)).cloned().collect()
}

fn join_equal_neighbours(roads: &[(GestureID, CBGestureIntent)], changed: &mut Entries) {
    let existing = |id: GestureID| roads.iter().any(|r| r.0 == id);
    'again: loop {
        let now = with(roads, changed);
        let at = |p: P2, q: P2| (p - q).norm() < SAME_PLACE;
        let ends: Vec<Option<(P2, P2)>> = now.iter().map(|(_, i)| road_path(i).map(|p| (p.start(), p.end()))).collect();
        for (a, a_ends) in now.iter().zip(&ends) {
            for (b, b_ends) in now.iter().zip(&ends) {
                let touch = a_ends.map_or(false, |a| b_ends.map_or(false, |b| at(a.1, b.0)));
                if a.0 == b.0 || !touch || !changed.iter().any(|c| c.0 == a.0 || c.0 == b.0) { continue; }
                let whole = match joined(&a.1, &b.1) { Some(whole) => whole, None => continue };
                // Keep a road that is already there, so that it does not get a new identity.
                let (keep, drop) = if existing(a.0) || !existing(b.0) { (a.0, b.0) } else { (b.0, a.0) };
                changed.retain(|c| c.0 != keep && c.0 != drop);
                if existing(drop) { changed.push((drop, CBGestureIntent::Bulldozed)); }
                changed.push((keep, whole));
                continue 'again;
            }
        }
        return;
    }
}

/// Why the changed roads cannot be built, in words for the player.
/// With `lanes`, only roads like that can have become wider.
pub fn refused(entries: &[(GestureID, CBGestureIntent)], changed: &[(GestureID, CBGestureIntent)], lanes: Option<RoadLaneConfig>) -> Result<(), String> {
    let lines: Vec<(GestureID, LinePath, RoadLaneConfig)> = changed.iter()
        .filter_map(|(id, i)| Some((*id, road_path(i)?, road(i)?.lane_config.normalized()))).collect();
    if lines.iter().any(|(_, path, config)| !self_crossing::allowed(path, *config)) { return Err("The road would run into itself".into()); }
    let after = with(entries, changed);
    let widened = |p: &(GestureID, LinePath, RoadLaneConfig)| lanes.map_or(true, |new| same(p.2, new.normalized()));
    for (id, _, _) in lines.iter().filter(|p| widened(p)) {
        let intent = changed.iter().find(|c| c.0 == *id).unwrap().1.clone();
        if let Some(hit) = ::land_use::buildings::plotted::blocked_by(*id, intent, entries) {
            return Err(format!("This would run through the {}", hit.to_lowercase()));
        }
    }
    let near = |p: P2, reach: N| lines.iter().any(|(_, path, _)| path.distance_to(p) < reach);
    for (id, intent) in entries {
        if let CBGestureIntent::Roundabout(ring) = *intent {
            if !near(ring.center, ring.bounded().outer_radius() + SURROUNDINGS) { continue; }
            if let (Ok(_), Err(reason)) = (roundabout_site::check(*id, ring, entries), roundabout_site::check(*id, ring, &after)) {
                return Err(format!("This would break the roundabout: {}", reason.to_lowercase()));
            }
        }
    }
    let roads: Entries = after.into_iter().filter(|(_, intent)| match *intent {
        CBGestureIntent::Parking(ref lot) => lot.corners.iter().any(|c| near(*c, SURROUNDINGS)),
        CBGestureIntent::Road(_) | CBGestureIntent::Roundabout(_) => true,
        _ => false,
    }).collect();
    let history = history(roads);
    let planned = calculate_prototypes(&history, &PlanResult::new()).map_err(explain)?;
    let mut result = PlanResult::new();
    result.apply_update(&PlanResultUpdate { prototypes_to_drop: CVec::new(), new_prototypes: planned.into() });
    ::parking::calculate_prototypes(&history, &result).map_err(|_| "A parking lot is in the way".to_owned())?;
    Ok(())
}

#[cfg(test)]
#[path = "road_pieces_tests.rs"]
mod tests;
