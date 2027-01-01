use kay::{World,TypedID};
use compact::CVec;
use transport::transport_planning::{RoadIntent, RoadPrototype};
use land_use::zone_planning::{ZoneIntent, BuildingIntent, LotPrototype};
use environment::vegetation::{PlantIntent, PlantPrototype};
use cb_planning::{PlanningLogic, PrototypeID, PlanningStepFn};
use cb_planning::plan_manager::{PlanManager, PlanManagerID};
use cb_planning::construction::{
    Construction, ConstructionID, PrototypeKind, GestureIntent, ConstructableID,
};

#[derive(Copy, Clone)]
pub struct CBPlanningLogic {}

impl PlanningLogic for CBPlanningLogic {
    type GestureIntent = CBGestureIntent;
    type PrototypeKind = CBPrototypeKind;

    fn request_implementation_permission(project: ::cb_planning::plan_manager::ProjectID, old: &::cb_planning::PlanResult<CBPrototypeKind>, new: &::cb_planning::PlanResult<CBPrototypeKind>, world:&mut World)->bool{
        use parking_occupancy::{ParkingEdit,ParkingDirectoryID};
        let edits:CVec<ParkingEdit>=old.prototypes.values().filter_map(|p|{
            if let CBPrototypeKind::Parking(ref geometry)=p.kind{
                let key=geometry.facility_key?;
                let replacement=new.prototypes.values().find(|other|match other.kind{CBPrototypeKind::Parking(ref lot)=>lot.facility_key==Some(key),_=>false}).map(|other|other.id);
                if replacement==Some(p.id){None}else{Some(ParkingEdit{key,target:replacement})}
            }else{None}
        }).collect();
        if edits.is_empty(){true}else{ParkingDirectoryID::local_first(world).guard_edits(project,edits,world);false}
    }

    fn planning_step_functions() -> &'static [PlanningStepFn<Self>] {
        &[
            ::transport::transport_planning::calculate_prototypes,
            ::parking::calculate_prototypes,
            ::transport::active_path::calculate_prototypes,
            ::transport::transit::calculate_prototypes,
            ::land_use::zone_planning::calculate_prototypes,
            ::environment::vegetation::calculate_prototypes,
        ]
    }
}

pub type CBPlanManager = PlanManager<CBPlanningLogic>;
pub type CBPlanManagerID = PlanManagerID<CBPlanningLogic>;
pub type CBConstruction = Construction<CBPrototypeKind>;
pub type CBConstructionID = ConstructionID<CBPrototypeKind>;

#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub enum CBGestureIntent {
    Road(RoadIntent),
    Zone(ZoneIntent),
    Building(BuildingIntent),
    Plant(PlantIntent),
    /// History tombstone. Prototype calculators ignore this gesture; keeping
    /// its ID and step preserves deterministic undo/redo and actor demolition.
    Bulldozed,
    Parking(::parking::ParkingIntent),
    ActivePath(::transport::active_path::ActivePathIntent),
    Roundabout(::transport::transport_planning::roundabout::RoundaboutIntent),
    BusLine(::transport::transit::BusLineIntent),
}

impl GestureIntent for CBGestureIntent {}

/// Resolve the same selectable geometry as the road and zoning planners.
/// Existing buildings are represented by their own lot gesture; the UI
/// additionally checks that a current rendered building exists at the click.
pub fn bulldozer_area(intent: &CBGestureIntent) -> Option<::descartes::Area> {
    use descartes::{Area, Band, ClosedLinePath};
    match *intent {
        CBGestureIntent::Road(ref r) => {
            let config = r.lane_config.normalized();
            r.path.resolve().0.map(|path| Band::new_asymmetric(
                path.to_line_path_with_max_angle(0.12),
                f32::from(config.n_lanes_backward) * ::dimensions::LANE_DISTANCE
                    + 0.4 * ::dimensions::LANE_DISTANCE,
                f32::from(config.n_lanes_forward) * ::dimensions::LANE_DISTANCE
                    + 0.4 * ::dimensions::LANE_DISTANCE,
            ).as_area())
        }
        CBGestureIntent::Zone(ref z) => z.boundary.resolve().0
            .map(|path| path.to_line_path_with_max_angle(0.12))
            .and_then(ClosedLinePath::new)
            .map(|boundary| Area::new_simple(boundary.to_clockwise())),
        CBGestureIntent::Building(ref b) => Some(b.lot.area.clone()),
        CBGestureIntent::Parking(ref p) => ::parking::parking_area(p),
        CBGestureIntent::ActivePath(ref p) => p.area(),
        CBGestureIntent::Roundabout(r) => Some(r.bounded().area()),
        _ => None,
    }
}

#[cfg(test)]
mod bulldozer_tests;

#[derive(Compact, Clone, Serialize, Deserialize, Debug)]
pub enum CBPrototypeKind {
    Road(RoadPrototype),
    Lot(LotPrototype),
    Plant(PlantPrototype),
    Parking(::parking::ParkingPrototype),
    ActivePath(::transport::active_path::ActivePathPrototype),
    BusLine(::transport::transit::BusLinePrototype),
}

impl PrototypeKind for CBPrototypeKind {
    fn construct(
        &self,
        prototype_id: PrototypeID,
        report_to: CBConstructionID,
        world: &mut World,
    ) -> CVec<ConstructableID<CBPrototypeKind>> {
        match self {
            CBPrototypeKind::Road(ref road_prototype) => {
                use transport::active_mobility::{ActiveGeometryID,ActiveGeometryData};
                let mut ids=road_prototype.construct(prototype_id,report_to,world);
                let road_area=match road_prototype{RoadPrototype::PavedArea(ref a)=>Some(ActiveGeometryData::Road(a.clone())),RoadPrototype::StructureReservation(ref a)=>Some(ActiveGeometryData::Junction(a.clone())),RoadPrototype::Intersection(ref i)=>Some(ActiveGeometryData::Junction(i.blocking_area().clone())),_=>None};
                if let Some(data)=road_area{ids.push(ActiveGeometryID::spawn(data,report_to,world).into());}ids
            },
            CBPrototypeKind::Lot(ref lot_prototype) => {
                lot_prototype.construct(prototype_id, report_to, world)
            }
            CBPrototypeKind::Parking(ref geometry) => {
                if let Some(key)=geometry.facility_key {
                    let id=::parking_occupancy::ParkingFacilityID::spawn(key,prototype_id,geometry.clone(),world);
                    report_to.action_done(id.into(),world);
                    vec![id.into()].into()
                }else{CVec::new()}
            },
            // Physically reserved and persisted in native plan/prototypes; never spawn a car lane actor.
            CBPrototypeKind::ActivePath(ref path) => vec![::transport::active_mobility::ActiveGeometryID::spawn(::transport::active_mobility::ActiveGeometryData::Path(path.clone()),report_to,world).into()].into(),
            CBPrototypeKind::BusLine(ref line) => vec![::transport::transit::BusLineID::spawn(line.clone(), report_to, world).into()].into(),
            CBPrototypeKind::Plant(ref plant_prototype) => {
                plant_prototype.construct(prototype_id, report_to, world)
            }
        }
    }

    fn morphable_from(&self, other: &Self) -> bool {
        match (&self, &other) {
            (&CBPrototypeKind::Road(ref self_road), &CBPrototypeKind::Road(ref other_road)) => {
                self_road.morphable_from(other_road)
            }
            (&CBPrototypeKind::Lot(ref self_lot), &CBPrototypeKind::Lot(ref other_lot)) => {
                self_lot.morphable_from(other_lot)
            }
            (&CBPrototypeKind::Parking(ref a), &CBPrototypeKind::Parking(ref b)) => a.facility_key.is_some() && a.facility_key==b.facility_key,
            (&CBPrototypeKind::BusLine(ref a), &CBPrototypeKind::BusLine(ref b)) => a.line == b.line,
            (&CBPrototypeKind::Plant(ref self_plant), &CBPrototypeKind::Plant(ref other_plant)) => {
                self_plant.morphable_from(other_plant)
            }
            _ => false,
        }
    }
}
