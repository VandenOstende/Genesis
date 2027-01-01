//! Runtime metadata carried by real Lane and SwitchLane actors and their connection messages.
use cb_planning::PrototypeID;
use super::super::transport_planning::vertical_planning::{RoadLevel, TransitionLanePrototype};
use descartes::{N, P2, LinePath, Segment};

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct LaneGrade {
    pub prototype: PrototypeID,
    pub start: RoadLevel,
    pub end: RoadLevel,
    pub required_previous: Option<PrototypeID>,
    pub required_next: Option<PrototypeID>,
    /// How far the road centreline lies to the left of this lane.
    pub center_offset: N,
}
impl LaneGrade {
    pub fn flat(prototype: PrototypeID, level:RoadLevel) -> Self {
        Self { prototype, start:level, end:level, required_previous:None, required_next:None, center_offset:0.0 }
    }
    pub fn transition(p:&TransitionLanePrototype) -> Self {
        Self {prototype:p.id,start:p.from.level,end:p.to.level,
            required_previous:Some(p.from.flat_lane),required_next:Some(p.to.flat_lane),center_offset:p.center_offset}
    }
    pub fn is_flat(self) -> bool { self.start==self.end }
    pub fn has_ground_frontage(self) -> bool {
        self.start==RoadLevel::Ground && self.end==RoadLevel::Ground
    }
    pub fn allows_next(self, other:Self) -> bool {
        self.end==other.start &&
        self.required_next.map_or(true,|id|id==other.prototype) &&
        other.required_previous.map_or(true,|id|id==self.prototype)
    }
    pub fn can_share_level(self, other:Self) -> bool {
        self.is_flat() && other.is_flat() && self.start==other.start
    }
    /// Heights along a lane with this grade. On a ramp they follow the road
    /// centreline, so that all lanes and the deck have the same height side by
    /// side, also where the inside of a bend is shorter than the outside.
    pub fn profile(self, path:&LinePath) -> HeightProfile {
        if self.is_flat() { return HeightProfile { stations:vec![0.0], heights:vec![self.start.height()] }; }
        let centre:Vec<P2>=path.points.iter().zip(path.shift_orthogonally_vectors())
            .map(|(p,v)|*p-self.center_offset*v.0).collect();
        let mut travelled=vec![0.0];
        for pair in centre.windows(2) { let last=travelled[travelled.len()-1]; travelled.push(last+(pair[1]-pair[0]).norm()); }
        let total=travelled[travelled.len()-1].max(0.001);
        let (from,to)=(self.start.height(),self.end.height());
        HeightProfile { stations:path.distances.iter().cloned().collect(),
            heights:travelled.iter().map(|t|from+(to-from)*t/total).collect() }
    }
}

/// Height at every point of a lane path; straight in between.
#[derive(Clone, Debug)]
pub struct HeightProfile { stations:Vec<N>, heights:Vec<N> }
impl HeightProfile {
    pub fn height_at(&self, station:N) -> N {
        let next=match self.stations.iter().position(|s|*s>=station) {
            Some(0) => return self.heights[0],
            Some(i) => i,
            None => return self.heights[self.heights.len()-1],
        };
        let (a,b)=(self.stations[next-1],self.stations[next]);
        self.heights[next-1]+(self.heights[next]-self.heights[next-1])*(station-a)/(b-a)
    }
    /// Height of a point beside the lane, at the nearest place on `path`.
    pub fn height_beside(&self, path:&LinePath, point:P2) -> N {
        if self.heights.len()==1 { return self.heights[0]; }
        let mut best=(::std::f32::INFINITY,0.0);
        for (segment,distances) in path.segments_with_distances() {
            let along=(point-segment.start()).dot(&segment.direction()).max(0.0).min(segment.length());
            let away=(point-segment.along(along)).norm();
            if away<best.0 { best=(away,distances[0]+along); }
        }
        self.height_at(best.1)
    }
    pub fn steepest(&self) -> N {
        self.stations.windows(2).zip(self.heights.windows(2))
            .map(|(s,h)|(h[1]-h[0]).abs()/(s[1]-s[0])).fold(0.0,N::max)
    }
}
