use kay::{ActorSystem, World, Actor};
use cb_time::actors::{Temporal, TemporalID, TimeID};
use cb_time::units::{TimeOfDay, TimeOfDayRange, Duration, Instant, Ticks};
use economy::resources::Resource;
use economy::resources::Resource::*;
use economy::market::{EvaluationRequester, EvaluationRequesterID, EvaluatedSearchResult};
use land_use::buildings::BuildingID;
use transport::pathfinding::RoughLocationID;
use transport::pathfinding::trip::{TripListener, TripListenerID, TripID, TripResult};

use economy::households::{Household, HouseholdID, HouseholdCore, MemberIdx, Offer};
use economy::households::offers::Shift;

#[derive(Compact, Clone)]
pub struct NeighboringTownTrade {
    id: NeighboringTownTradeID,
    town: BuildingID,
    core: HouseholdCore,
}

impl NeighboringTownTrade {
    pub fn move_into(
        id: NeighboringTownTradeID,
        town: BuildingID,
        time: TimeID,
        world: &mut World,
    ) -> Self {
        time.wake_up_in(Ticks(0), id.into(), world);

        NeighboringTownTrade {
            id,
            town,
            core: HouseholdCore::new(id.into(), world, 10, town.into(), Self::offers().into()),
        }
    }
}

/// The city comes first: a job there pays better and its goods cost less, so
/// people only leave the city for what it does not have.
const WAGE: f32 = 65.0;
const DEARER: f32 = 1.3;
/// Minutes: the town itself lies further away than the edge of the map.
const BEYOND: usize = 40;

impl Household for NeighboringTownTrade {
    fn can_use_parking(&self)->bool{false}
    fn core(&self) -> &HouseholdCore {
        &self.core
    }

    fn core_mut(&mut self) -> &mut HouseholdCore {
        &mut self.core
    }

    fn site(&self) -> RoughLocationID {
        self.town.into()
    }

    fn is_shared(_: Resource) -> bool {
        true
    }

    fn supplier_shared(_: Resource) -> bool {
        true
    }

    // The order is part of every saved city: only add at the end.
    fn offers() -> Vec<Offer> {
        let wholesale = TimeOfDayRange::new(0, 0, 23, 59);
        vec![
            Offer::job_for(WAGE, Shift::Day, 300),
            Offer::goods(Groceries, 30.0, 2.7 * DEARER, TimeOfDayRange::new(7, 0, 22, 0), 30 + BEYOND, 32),
            Offer::goods(Produce, 20.0, 1.3 * DEARER, wholesale, 10 + BEYOND, 8),
            Offer::goods(Grain, 200.0, 0.13 * DEARER, wholesale, 10 + BEYOND, 8),
            Offer::goods(Flour, 200.0, 0.3 * DEARER, wholesale, 10 + BEYOND, 8),
            Offer::goods(BakedGoods, 100.0, 2.5 * DEARER, wholesale, 10 + BEYOND, 60),
            Offer::goods(Meat, 5.0, 3.0 * DEARER, wholesale, 10 + BEYOND, 8),
            Offer::goods(DairyGoods, 10.0, 1.31 * DEARER, wholesale, 10 + BEYOND, 8),
            Offer::job_for(WAGE, Shift::Evening, 60),
            Offer::job_for(WAGE, Shift::Night, 60),
        ]
    }

    /// Whoever lives in the neighboring town and works there is not simulated.
    fn serves_only_visitors() -> bool { true }

    fn importance(_: Resource, _: TimeOfDay) -> f32 {
        1.0
    }

    fn interesting_resources() -> &'static [Resource] {
        &[
            //Entertainment,
            //Services,
            Groceries, Produce, Grain, Flour, BakedGoods, Meat,
            DairyGoods,
            /* Wood,
             *Furniture,
             *TextileGoods,
             *Clothes,
             *Devices, */
        ]
    }

    fn decay(&mut self, _dt: Duration, _: &mut World) {}

    fn household_name(&self) -> String {
        "Neighboring Town".to_owned()
    }

    fn member_name(&self, member: MemberIdx) -> String {
        format!("Neighboring Town Worker {}", member.0 + 1)
    }

    fn on_destroy(&mut self, world: &mut World) {
        self.town.remove_household(self.id_as(), world);
    }
}

use cb_time::actors::{Sleeper, SleeperID};

impl Sleeper for NeighboringTownTrade {
    fn wake(&mut self, current_instant: Instant, world: &mut World) {
        self.update_core(current_instant, world);
    }
}

use economy::households::ResultAspect;

impl EvaluationRequester for NeighboringTownTrade {
    fn expect_n_results(&mut self, resource: Resource, n: u32, world: &mut World) {
        self.update_results(resource, &ResultAspect::SetTarget(n), world);
    }

    fn on_result(&mut self, result: &EvaluatedSearchResult, world: &mut World) {
        let &EvaluatedSearchResult {
            resource,
            ref evaluated_deals,
            ..
        } = result;
        self.update_results(
            resource,
            &ResultAspect::AddDeals(evaluated_deals.clone()),
            world,
        );
    }
}

impl TripListener for NeighboringTownTrade {
    fn trip_created(&mut self, trip: TripID, world: &mut World) {
        self.on_trip_created(trip, world);
    }

    fn trip_result(
        &mut self,
        trip: TripID,
        result: TripResult,
        rough_source: RoughLocationID,
        rough_destination: RoughLocationID,
        world: &mut World,
    ) {
        self.on_trip_result(trip, result, rough_source, rough_destination, world);
    }
}

impl Temporal for NeighboringTownTrade {
    fn tick(&mut self, _dt: f32, current_instant: Instant, world: &mut World) {
        self.on_tick(current_instant, world);
    }
}

use transport::pathfinding::{RoughLocation, RoughLocationResolve};

impl RoughLocation for NeighboringTownTrade {
    fn resolve(&self) -> RoughLocationResolve {
        RoughLocationResolve::SameAs(self.site())
    }
}

pub fn setup(system: &mut ActorSystem) {
    system.register::<NeighboringTownTrade>();
    auto_setup(system);
}

mod kay_auto;
pub use self::kay_auto::*;
