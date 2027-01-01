//! Runtime metadata carried by real Lane and SwitchLane actors and their connection messages.
use cb_planning::PrototypeID;
use super::super::transport_planning::vertical_planning::{RoadLevel, TransitionLanePrototype};
use descartes::N;

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct LaneGrade {
    pub prototype: PrototypeID,
    pub start: RoadLevel,
    pub end: RoadLevel,
    pub required_previous: Option<PrototypeID>,
    pub required_next: Option<PrototypeID>,
}
impl LaneGrade {
    pub fn flat(prototype: PrototypeID, level:RoadLevel) -> Self {
        Self { prototype, start:level, end:level, required_previous:None, required_next:None }
    }
    pub fn transition(p:&TransitionLanePrototype) -> Self {
        Self {prototype:p.id,start:p.from.level,end:p.to.level,
            required_previous:Some(p.from.flat_lane),required_next:Some(p.to.flat_lane)}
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
    pub fn height_at(self, station:N, length:N) -> N {
        let t=if length>0.0 {(station/length).max(0.0).min(1.0)} else {0.0};
        self.start.height()+(self.end.height()-self.start.height())*t
    }
}
