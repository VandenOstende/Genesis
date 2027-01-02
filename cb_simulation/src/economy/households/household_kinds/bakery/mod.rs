use kay::{ActorSystem, World, TypedID, Actor};
use cb_time::units::{TimeOfDay, TimeOfDayRange, Duration, Ticks};
use cb_time::actors::TimeID;
use economy::resources::Resource;
use economy::resources::Resource::*;
use economy::market::{EvaluationRequester, EvaluationRequesterID, EvaluatedSearchResult};
use land_use::buildings::BuildingID;

use economy::households::{Household, HouseholdID, HouseholdCore, MemberIdx, Offer};
use economy::households::offers::Shift;

#[derive(Compact, Clone)]
pub struct Bakery {
    id: BakeryID,
    site: BuildingID,
    core: HouseholdCore,
}

impl Bakery {
    pub fn move_into(id: BakeryID, site: BuildingID, time: TimeID, world: &mut World) -> Bakery {
        time.wake_up_in(Ticks(0), id.into(), world);

        Bakery {
            id,
            site,
            core: HouseholdCore::new(
                id.into(),
                world,
                1,
                site.into(),
                Self::offers().into(),
            ),
        }
    }
}

// Production adds output and consumes inputs. Negative inventory expresses
// shortages to the existing market offer/task system, not decorative trips.
fn production_stock_deltas(dt: Duration) -> (f32, f32, f32) {
    let output = 300.0 * dt.as_days();
    (output, -output * 0.1, -output * 0.05)
}

impl Household for Bakery {
    fn core(&self) -> &HouseholdCore {
        &self.core
    }

    fn core_mut(&mut self) -> &mut HouseholdCore {
        &mut self.core
    }

    fn site(&self) -> RoughLocationID {
        self.site.into()
    }

    fn is_shared(_: Resource) -> bool {
        true
    }

    fn supplier_shared(_: Resource) -> bool {
        true
    }

    // The order is part of every saved city: only add at the end.
    fn offers() -> Vec<Offer> {
        vec![
            Offer::goods(BakedGoods, 100.0, 2.5, TimeOfDayRange::new(0, 0, 20, 0), 10, 30),
            Offer::job(Shift::Day, 3),
            Offer::job(Shift::Night, 2),
        ]
    }

    /// Who fetches supplies brings them back.
    fn returns_to_site() -> bool { true }

    fn importance(resource: Resource, time: TimeOfDay) -> f32 {
        let hour = time.hours_minutes().0;

        let bihourly_importance = match resource {
            Flour | DairyGoods => Some([1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]),
            _ => None,
        };

        bihourly_importance
            .map(|lookup| lookup[hour / 2] as f32)
            .unwrap_or(0.0)
    }

    fn interesting_resources() -> &'static [Resource] {
        &[
            Resource::Money,
            Resource::Flour,
            Resource::DairyGoods,
            Resource::BakedGoods,
        ]
    }

    fn decay(&mut self, dt: Duration, _: &mut World) {
        let (baked, flour, dairy) = production_stock_deltas(dt);
        *self.core.resources.mut_entry_or(BakedGoods, 0.0) += baked;
        *self.core.resources.mut_entry_or(Flour, 0.0) += flour;
        *self.core.resources.mut_entry_or(DairyGoods, 0.0) += dairy;
    }

    fn on_destroy(&mut self, world: &mut World) {
        self.site.remove_household(self.id_as(), world);
    }

    fn household_name(&self) -> String {
        "Bakery".to_owned()
    }

    fn member_name(&self, member: MemberIdx) -> String {
        format!("Baker {}", member.0 + 1)
    }
}

use cb_time::units::Instant;
use cb_time::actors::{Temporal, TemporalID, Sleeper, SleeperID};

impl Temporal for Bakery {
    fn tick(&mut self, _dt: f32, current_instant: Instant, world: &mut World) {
        self.on_tick(current_instant, world);
    }
}

impl Sleeper for Bakery {
    fn wake(&mut self, current_instant: Instant, world: &mut World) {
        self.update_core(current_instant, world);
    }
}

impl EvaluationRequester for Bakery {
    fn expect_n_results(&mut self, resource: Resource, n: u32, world: &mut World) {
        self.update_results(resource, &::economy::households::ResultAspect::SetTarget(n), world);
    }

    fn on_result(&mut self, result: &EvaluatedSearchResult, world: &mut World) {
        self.update_results(result.resource,
            &::economy::households::ResultAspect::AddDeals(result.evaluated_deals.clone()), world);
    }
}

use transport::pathfinding::{RoughLocationID, RoughLocation, RoughLocationResolve};

impl RoughLocation for Bakery {
    fn resolve(&self) -> RoughLocationResolve {
        RoughLocationResolve::SameAs(self.site())
    }
}

use transport::pathfinding::trip::{TripListener, TripListenerID, TripID, TripResult};

impl TripListener for Bakery {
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

pub fn setup(system: &mut ActorSystem) {
    system.register::<Bakery>();
    auto_setup(system);
}

mod kay_auto;
pub use self::kay_auto::*;


#[cfg(test)]
mod production_tests {
    use super::{production_stock_deltas, Duration};
    #[test]
    fn baking_consumes_real_flour_and_dairy_inventory() {
        let (baked, flour, dairy) = production_stock_deltas(Duration::from_hours(24));
        assert_eq!(baked, 300.0);
        assert_eq!(flour, -30.0);
        assert_eq!(dairy, -15.0);
    }
}
