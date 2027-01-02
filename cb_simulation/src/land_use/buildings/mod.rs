use kay::{ActorSystem, World, Actor, Fate, TypedID};
use compact::{CVec, COption};
use descartes::P2;

use transport::lane::LaneID;
use cb_time::actors::TimeID;
use cb_time::units::Ticks;
use cb_planning::Prototype;
use cb_planning::construction::{Constructable, ConstructableID};
use planning::{CBConstructionID, CBPrototypeKind};

pub mod rendering;
pub mod architecture;
pub mod plotted;
use self::plotted::PlottedID;

use economy::households::HouseholdID;
use transport::pathfinding::PreciseLocation;
use economy::immigration_and_development::ImmigrationManagerID;
use land_use::zone_planning::{Lot, LandUse};
use super::ui::{LandUseUIID};

use cb_util::log::debug;
const LOG_T: &str = "Buildings";

#[derive(Copy, Clone)]
pub struct Unit(Option<HouseholdID>, UnitType);

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum UnitType {
    Dwelling,
    Retail,
    Agriculture,
    Mill,
    Bakery,
    NeighboringTownTrade,
}

#[derive(Copy, Clone)]
pub struct UnitIdx(usize);

#[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum BuildingStyle {
    FamilyHouse,
    GroceryShop,
    Field,
    Mill,
    Bakery,
    NeighboringTownConnection,
    /// Placed by the player, never developed in a zone.
    Plotted(PlottedID),
}

impl BuildingStyle {
    pub fn can_appear_in(self, land_use: LandUse) -> bool {
        match (self, land_use) {
            (BuildingStyle::FamilyHouse, LandUse::Residential) => true,
            (BuildingStyle::GroceryShop, LandUse::Commercial) => true,
            // Existing production households may develop on industrial land as
            // well as commercial land; shops and dwellings retain their zoning.
            (BuildingStyle::Mill, LandUse::Commercial) | (BuildingStyle::Mill, LandUse::Industrial) => true,
            (BuildingStyle::Bakery, LandUse::Commercial) | (BuildingStyle::Bakery, LandUse::Industrial) => true,
            (BuildingStyle::Field, LandUse::Agricultural) => true,
            _ => false,
        }
    }
}

#[derive(Compact, Clone)]
pub struct Building {
    id: BuildingID,
    units: CVec<Unit>,
    lot: Lot,
    pub location: Option<PreciseLocation>,
    style: BuildingStyle,
    being_destroyed_for: COption<CBConstructionID>,
}

//use stagemaster::geometry::add_debug_line;

impl Building {
    #[cfg(test)]
    pub fn test_style(&self) -> BuildingStyle {
        self.style
    }

    pub fn spawn(id: BuildingID, style: BuildingStyle, lot: &Lot, world: &mut World) -> Building {
        debug(LOG_T, format!("Spawned building {:?}", style), id, world);

        rendering::on_add(id, lot, vec![], style, world);

        TimeID::local_first(world).wake_up_in(
            Ticks::from(Duration::from_minutes(10)),
            id.into(),
            world,
        );

        Building {
            id,
            units: units_for_style(style),
            lot: lot.clone(),
            location: None,
            style,
            being_destroyed_for: COption(None),
        }
    }

    pub fn try_offer_unit(
        &mut self,
        required_unit_type: UnitType,
        requester: ImmigrationManagerID,
        world: &mut World,
    ) {
        debug(
            LOG_T,
            format!(
                "{:?} got offer request for {:?}",
                self.style, required_unit_type
            ),
            self.id(),
            world,
        );
        if self.being_destroyed_for.is_none() {
            if let Some(idx) = self.units.iter().position(|&Unit(household, unit_type)| {
                household.is_none() && unit_type == required_unit_type
            }) {
                requester.on_unit_offer(self.id, UnitIdx(idx), world);
                debug(LOG_T, "...and responded positively!", self.id(), world);
            } else {
                debug(LOG_T, "...but doesn't have the unit type", self.id(), world);
            }
        } else {
            debug(LOG_T, "...but is being destroyed", self.id(), world);
        }
    }

    pub fn add_household(&mut self, household: HouseholdID, unit: UnitIdx, world: &mut World) {
        self.units[unit.0].0 = Some(household);
        if ::economy::demand_trace::enabled() {
            eprintln!("DEMAND|occupy|{:?}|{:?}|{:?}", household.as_raw(), self.id.as_raw(), self.style);
        }
        // Refresh appearance
        rendering::on_destroy(self.id, world);
        rendering::on_add(self.id, &self.lot, self.all_households(), self.style, world);
    }

    pub fn remove_household(&mut self, household: HouseholdID, world: &mut World) {
        let position = self
            .units
            .iter()
            .position(|&Unit(user, _)| user == Some(household))
            .expect("Tried to remove a household not in the building");
        self.units[position].0 = None;
        if ::economy::demand_trace::enabled() {
            eprintln!("DEMAND|vacate|{:?}", household.as_raw());
        }

        if self.being_destroyed_for.is_some() && self.all_households().is_empty() {
            self.id.finally_destroy(world);
        } else {
            // Refresh appearance
            rendering::on_destroy(self.id, world);
            rendering::on_add(self.id, &self.lot, self.all_households(), self.style, world);
        }
    }

    pub fn all_households(&self) -> Vec<HouseholdID> {
        self.units
            .iter()
            .filter_map(|&Unit(user, _)| user)
            .collect()
    }

    pub fn finally_destroy(&mut self, world: &mut World) -> Fate {
        rendering::on_destroy(self.id, world);
        if let Some(location) = self.location {
            location.link.remove_attachee(self.id_as(), world);
        }
        self.being_destroyed_for
            .unwrap()
            .action_done(self.id.into(), world);
        Fate::Die
    }

    pub fn get_ui_info(&mut self, requester: LandUseUIID, world: &mut World) {
        requester.on_building_ui_info(self.id, self.style, self.all_households().into(), world);
    }
}

impl Constructable<CBPrototypeKind> for Building {
    fn morph(
        &mut self,
        new_prototype: &Prototype<CBPrototypeKind>,
        report_to: CBConstructionID,
        world: &mut World,
    ) {
        if let CBPrototypeKind::Lot(ref lot_prototype) = new_prototype.kind {
            self.lot = lot_prototype.lot.clone();
            rendering::on_destroy(self.id, world);
            rendering::on_add(self.id, &self.lot, self.all_households(), self.style, world);
            report_to.action_done(self.id.into(), world);
        } else {
            unreachable!()
        }
    }

    fn destruct(&mut self, report_to: CBConstructionID, world: &mut World) -> Fate {
        self.being_destroyed_for = COption(Some(report_to));

        if self.all_households().is_empty() {
            self.finally_destroy(world)
        } else {
            for household in &self.all_households() {
                household.destroy(world);
            }

            Fate::Live
        }
    }
}

use transport::pathfinding::{Location, Attachee, AttacheeID};
use cb_time::actors::{Sleeper, SleeperID};
use cb_time::units::Duration;

impl Attachee for Building {
    fn location_changed(
        &mut self,
        _old: Option<Location>,
        maybe_new: Option<Location>,
        world: &mut World,
    ) {
        if let Some(new) = maybe_new {
            self.location
                .as_mut()
                .expect("Only an existing location can change")
                .location = new;
        } else {
            self.location = None;
            TimeID::local_first(world).wake_up_in(
                Ticks::from(Duration::from_minutes(10)),
                self.id_as(),
                world,
            );
        }
    }
}

impl Sleeper for Building {
    fn wake(&mut self, _instant: Instant, world: &mut World) {
        // Keep trying: the road may not be built or known to the route
        // planner yet.
        if self.location.is_none() {
            debug(
                LOG_T,
                format!("Trying to connect building {:?}", self.id),
                self.id,
                world,
            );
            // A neighboring town lies around the very end of a road, not beside it.
            let front = if self.style == BuildingStyle::NeighboringTownConnection {
                self.lot.center_point()
            } else {
                self.lot.best_road_connection().0
            };
            LaneID::global_broadcast(world).try_reconnect_building(
                self.id,
                front,
                world,
            );
            TimeID::local_first(world).wake_up_in(
                Ticks::from(Duration::from_minutes(10)),
                self.id_as(),
                world,
            );
        }
    }
}

impl Building {
    pub fn reconnect(
        &mut self,
        new_location: PreciseLocation,
        _new_connection_point: P2,
        world: &mut World,
    ) {
        if self.location.is_none() {
            debug(
                LOG_T,
                format!("{:?} reconnected to {:?}", self.id, new_location),
                self.id(),
                world,
            );
            self.location = Some(new_location);
            new_location.link.add_attachee(self.id_as(), world);
        }
    }
}

use transport::pathfinding::{RoughLocation, RoughLocationID, RoughLocationResolve};
use cb_time::units::Instant;

impl RoughLocation for Building {
    fn resolve(&self) -> RoughLocationResolve {
        RoughLocationResolve::Done(self.location, self.lot.center_point())
    }
    fn active_access(&self)->::transport::pathfinding::ActiveAccessResolve {
        use transport::pathfinding::ActiveAccessResolve;
        if self.style==BuildingStyle::NeighboringTownConnection||self.being_destroyed_for.is_some(){ActiveAccessResolve::Done(None)}
        else{ActiveAccessResolve::Done(Some(::transport::active_routing::ActiveAccess{building:self.id,lot:self.lot.area.clone()}))}
    }
}

const FAMILIES_PER_NEIGHBORING_TOWN: usize = 5;

pub fn units_for_style(style: BuildingStyle) -> CVec<Unit> {
    match style {
        BuildingStyle::FamilyHouse => vec![Unit(None, UnitType::Dwelling)],
        BuildingStyle::GroceryShop => vec![Unit(None, UnitType::Retail)],
        BuildingStyle::Bakery => vec![Unit(None, UnitType::Bakery)],
        BuildingStyle::Mill => vec![Unit(None, UnitType::Mill)],
        BuildingStyle::Field => vec![Unit(None, UnitType::Agriculture)],
        BuildingStyle::Plotted(_) => vec![],
        BuildingStyle::NeighboringTownConnection => {
            Some(Unit(None, UnitType::NeighboringTownTrade))
                .into_iter()
                .chain(vec![
                    Unit(None, UnitType::Dwelling);
                    FAMILIES_PER_NEIGHBORING_TOWN
                ])
                .collect()
        }
    }
    .into()
}

#[derive(Compact, Clone, Default)]
pub struct BuildingPlanResultDelta {
    buildings_to_destroy: CVec<BuildingID>,
}

pub fn setup(system: &mut ActorSystem) {
    system.register::<Building>();
    kay_auto::auto_setup(system);
    rendering::auto_setup(system);
    architecture::setup(system);
}

pub fn spawn(world: &mut World) {
    architecture::spawn(world);
}

mod kay_auto;
pub use self::kay_auto::*;


#[cfg(test)]
mod industrial_zoning_tests {
    use super::{BuildingStyle, LandUse};
    #[test]
    fn real_production_households_can_use_industrial_lots() {
        for style in [BuildingStyle::Mill, BuildingStyle::Bakery].iter() {
            assert!(style.can_appear_in(LandUse::Industrial));
            assert!(style.can_appear_in(LandUse::Commercial));
            assert!(!style.can_appear_in(LandUse::Residential));
        }
        assert!(!BuildingStyle::FamilyHouse.can_appear_in(LandUse::Industrial));
        assert!(!BuildingStyle::GroceryShop.can_appear_in(LandUse::Industrial));
        assert!(!BuildingStyle::Field.can_appear_in(LandUse::Industrial));
        assert!(BuildingStyle::Field.can_appear_in(LandUse::Agricultural));
    }
    #[test]
    fn placed_buildings_never_develop_in_a_zone() {
        use land_use::zone_planning::LAND_USES;
        for land_use in LAND_USES.iter() {
            for design in super::plotted::designs() { assert!(!BuildingStyle::Plotted(design.number).can_appear_in(*land_use)); }
        }
    }
}
