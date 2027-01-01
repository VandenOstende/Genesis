/* SPDX-License-Identifier: AGPL-3.0-only */
// Read-only index of real, normal incoming lane endpoints. The same
// coincidence tolerance as native Lane::connect; no routing or actor changes.
use std::collections::HashMap;
use std::hash::Hash;
use descartes::{LinePath, P2, RoughEq, Segment};
use dimensions::LANE_CONNECTION_TOLERANCE;
use transport::transport_planning::RoadSurface;

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct ApproachPose {
    pub entry: [f32;2],
    pub direction: [f32;2],
    pub marked: bool,
    pub elevation:f32,
}

pub struct IncomingLaneEnds<K: Copy + Eq + Hash> {
    by_id: HashMap<K, ApproachPose>,
    by_cell: HashMap<(i32,i32), Vec<K>>,
}

fn cell(position: [f32;2]) -> (i32,i32) {
    ((position[0]/LANE_CONNECTION_TOLERANCE).floor() as i32,
     (position[1]/LANE_CONNECTION_TOLERANCE).floor() as i32)
}

impl<K: Copy + Eq + Hash> IncomingLaneEnds<K> {
    pub fn new() -> Self {
        Self { by_id:HashMap::new(), by_cell:HashMap::new() }
    }
    pub fn remove(&mut self, id: K) {
        if let Some(old)=self.by_id.remove(&id) {
            let key=cell(old.entry);
            let empty=if let Some(ids)=self.by_cell.get_mut(&key) {
                ids.retain(|candidate|*candidate!=id);
                ids.is_empty()
            } else {false};
            if empty {self.by_cell.remove(&key);}
        }
    }
    pub fn insert(&mut self, id: K, path: &LinePath, surface: RoadSurface) {
        self.insert_at_height(id,path,surface,0.0)
    }
    pub fn insert_at_height(&mut self,id:K,path:&LinePath,surface:RoadSurface,elevation:f32) {
        self.remove(id); // Reconnect/morph may report the same actor again.
        let end=path.end();
        let tangent=path.end_direction();
        let pose=ApproachPose {entry:[end.x,end.y],direction:[tangent.x,tangent.y],marked:surface.marked(),elevation};
        if !elevation.is_finite()|| !pose.entry.iter().chain(pose.direction.iter()).all(|v|v.is_finite()) {return;}
        self.by_cell.entry(cell(pose.entry)).or_insert_with(Vec::new).push(id);
        self.by_id.insert(id,pose);
    }
    pub fn matching(&self, entry:[f32;2]) -> Vec<(K,ApproachPose)> {
        self.matching_at_height(entry,0.0)
    }
    pub fn matching_at_height(&self,entry:[f32;2],elevation:f32)->Vec<(K,ApproachPose)> {
        if !elevation.is_finite()|| !entry.iter().all(|v|v.is_finite()) {return Vec::new();}
        let (x,y)=cell(entry);
        let point=P2::new(entry[0],entry[1]);
        let mut matches=Vec::new();
        // Neighbor cells matter when points straddle a quantization boundary.
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(ids)=self.by_cell.get(&(x.saturating_add(dx),y.saturating_add(dy))) {
                    for id in ids {
                        let pose=self.by_id[id];
                        if (pose.elevation-elevation).abs()<=0.01 && point.rough_eq_by(P2::new(pose.entry[0],pose.entry[1]),LANE_CONNECTION_TOLERANCE) {
                            matches.push((*id,pose));
                        }
                    }
                }
            }
        }
        matches
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn path(points: &[(f32,f32)]) -> LinePath {
        LinePath::new(points.iter().map(|(x,y)|P2::new(*x,*y)).collect::<Vec<_>>().into()).unwrap()
    }
    #[test]
    fn actual_lane_endpoint_and_final_tangent_not_turn_tangent() {
        let mut index=IncomingLaneEnds::new();
        index.insert(7,&path(&[(-40.,-15.),(-15.,0.),(0.,0.)]),RoadSurface::Asphalt);
        for entry in [[0.,0.],[-0.04,0.02],[0.06,0.03]] {
            let matches=index.matching(entry);assert_eq!(matches.len(),1);
            let (id,pose)=matches[0];assert_eq!(id,7);assert_eq!(pose.entry,[0.,0.]);assert_eq!(pose.direction,[1.,0.]);assert!(pose.marked);
        }
        assert!(index.matching([0.2,0.]).is_empty());
    }
    #[test]
    fn projected_same_xy_signal_approaches_match_only_real_height() {
        let mut index=IncomingLaneEnds::new();let p=path(&[(-20.,0.),(0.,0.)]);
        index.insert_at_height(1,&p,RoadSurface::Asphalt,0.0);
        index.insert_at_height(2,&p,RoadSurface::Asphalt,6.0);
        index.insert_at_height(3,&p,RoadSurface::Asphalt,-6.0);
        assert_eq!(index.matching([0.0,0.0])[0].0,1);
        assert_eq!(index.matching_at_height([0.0,0.0],6.0)[0].0,2);
        assert_eq!(index.matching_at_height([0.0,0.0],-6.0)[0].0,3);
        assert!(index.matching_at_height([0.0,0.0],3.0).is_empty());
    }
    #[test]
    fn separate_physical_lanes_and_materials_survive_update_and_delete() {
        let mut index=IncomingLaneEnds::new();
        index.insert(1,&path(&[(-20.,0.),(0.,0.)]),RoadSurface::Asphalt);
        index.insert(2,&path(&[(-20.,3.12),(0.,3.12)]),RoadSurface::Gravel);
        assert!(index.matching([0.,0.])[0].1.marked);
        assert!(!index.matching([0.,3.12])[0].1.marked);
        index.insert(1,&path(&[(10.,0.),(10.,10.)]),RoadSurface::Asphalt);
        assert!(index.matching([0.,0.]).is_empty());
        assert_eq!(index.matching([10.,10.])[0].1.direction,[0.,1.]);
        index.remove(1);index.remove(1);
        assert!(index.matching([10.,10.]).is_empty());
        assert_eq!(index.matching([0.,3.12])[0].0,2);
    }
}
