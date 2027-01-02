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
pub struct Mill {
    id: MillID,
    site: BuildingID,
    core: HouseholdCore,
}

impl Mill {
    pub fn move_into(id: MillID, site: BuildingID, time: TimeID, world: &mut World) -> Mill {
        time.wake_up_in(Ticks(0), id.into(), world);

        Mill {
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

impl Household for Mill {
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
            Offer::goods(Flour, 200.0, 0.3, TimeOfDayRange::new(0, 0, 23, 59), 10, 4),
            Offer::job(Shift::Day, 3),
            Offer::job(Shift::Evening, 2),
            Offer::job(Shift::Night, 2),
        ]
    }

    /// Who fetches supplies brings them back.
    fn returns_to_site() -> bool { true }

    fn importance(resource: Resource, time: TimeOfDay) -> f32 {
        let hour = time.hours_minutes().0;

        let bihourly_importance = match resource {
            Grain => Some([1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]),
            _ => None,
        };

        bihourly_importance
            .map(|lookup| lookup[hour / 2] as f32)
            .unwrap_or(0.0)
    }

    fn interesting_resources() -> &'static [Resource] {
        &[Resource::Money, Resource::Grain, Resource::Flour]
    }

    fn decay(&mut self, dt: Duration, _: &mut World) {
        {
            let flour = self.core.resources.mut_entry_or(Flour, 0.0);
            *flour += 800.0 * dt.as_days();
        }

        {
            let grain = self.core.resources.mut_entry_or(Grain, 0.0);
            *grain -= 800.0 * 1.0 * dt.as_days();
        }
    }

    fn on_destroy(&mut self, world: &mut World) {
        self.site.remove_household(self.id_as(), world);
    }

    fn household_name(&self) -> String {
        "Mill".to_owned()
    }

    fn member_name(&self, member: MemberIdx) -> String {
        format!("Miller {}", member.0 + 1)
    }
}

use cb_time::units::Instant;
use cb_time::actors::{Temporal, TemporalID, Sleeper, SleeperID};

impl Temporal for Mill {
    fn tick(&mut self, _dt: f32, current_instant: Instant, world: &mut World) {
        self.on_tick(current_instant, world);
    }
}

impl Sleeper for Mill {
    fn wake(&mut self, current_instant: Instant, world: &mut World) {
        self.update_core(current_instant, world);
    }
}

impl EvaluationRequester for Mill {
    fn expect_n_results(&mut self, resource: Resource, n: u32, world: &mut World) {
        self.update_results(resource, &::economy::households::ResultAspect::SetTarget(n), world);
    }

    fn on_result(&mut self, result: &EvaluatedSearchResult, world: &mut World) {
        self.update_results(result.resource,
            &::economy::households::ResultAspect::AddDeals(result.evaluated_deals.clone()), world);
    }
}

use transport::pathfinding::{RoughLocationID, RoughLocation, RoughLocationResolve};

impl RoughLocation for Mill {
    fn resolve(&self) -> RoughLocationResolve {
        RoughLocationResolve::SameAs(self.site())
    }
}

use transport::pathfinding::trip::{TripListener, TripListenerID, TripID, TripResult};

impl TripListener for Mill {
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
    system.register::<Mill>();
    auto_setup(system);
}

mod kay_auto;
pub use self::kay_auto::*;
