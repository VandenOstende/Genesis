use kay::{ActorSystem, Fate, World, Actor, TypedID};
use compact::{CVec, CDict, COption};
use transport::active_routing::{ActiveAccess,ActiveRoute};
use transport::active_mobility::{ActiveMobilityID,ActiveQuoteRequester,ActiveQuoteRequesterID};
use transport::transit::{TransitID,BusRide,BusQuote,BusQuoteRequester,BusQuoteRequesterID};
use transport::pathfinding::{ActiveAccessRequester,ActiveAccessRequesterID};
use super::resources::{Inventory, Entry, Resource, ResourceAmount};
use super::households::OfferID;
use cb_time::units::{TimeOfDayRange, Duration, Instant};
use transport::pathfinding::{RoughLocationID, LocationRequesterID};
use cb_util::log::warn;
const LOG_T: &str = "Market";

#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub struct Deal {
    pub duration: Duration,
    pub delta: Inventory,
}

impl Deal {
    pub fn new<T: IntoIterator<Item = (Resource, ResourceAmount)>>(
        delta: T,
        duration: Duration,
    ) -> Self {
        Deal {
            duration,
            delta: delta.into_iter().collect(),
        }
    }

    pub fn main_given(&self) -> Resource {
        self.delta
            .iter()
            .filter_map(|&Entry(resource, amount)| if amount > 0.0 { Some(resource) } else { None })
            .next()
            .unwrap()
    }
}

pub trait EvaluationRequester {
    fn expect_n_results(&mut self, resource: Resource, n: u32, world: &mut World);
    fn on_result(&mut self, result: &EvaluatedSearchResult, world: &mut World);
}

#[derive(Compact, Clone)]
pub struct Market {
    id: MarketID,
    offers_by_resource: CDict<Resource, CVec<OfferID>>,
}

impl Market {
    pub fn spawn(id: MarketID, _: &mut World) -> Market {
        Market {
            id,
            offers_by_resource: CDict::new(),
        }
    }

    #[cfg(test)]
    pub fn test_offers(&self) -> Vec<OfferID> {
        self.offers_by_resource.values().flat_map(|offers| offers.iter().cloned()).collect()
    }

    pub fn search(
        &mut self,
        instant: Instant,
        location: RoughLocationID,
        resource: Resource,
        allow_active: bool,
        requester: EvaluationRequesterID,
        world: &mut World,
    ) {
        let n_to_expect = if let Some(offers) = self.offers_by_resource.get(resource) {
            for offer in offers.iter() {
                offer
                    .household
                    .evaluate(offer.idx, instant, location, allow_active, requester, world);
            }

            offers.len()
        } else {
            0
        };

        requester.expect_n_results(resource, n_to_expect as u32, world);
    }

    pub fn register(&mut self, resource: Resource, offer: OfferID, _: &mut World) {
        self.offers_by_resource.push_at(resource, offer);
    }

    pub fn withdraw(&mut self, resource: Resource, offer: OfferID, world: &mut World) {
        if let Some(offers) = self.offers_by_resource.get_mut(resource) {
            offers.retain(|o| *o != offer);
        }
        offer.household.withdrawal_confirmed(offer.idx, world);
    }
}

#[derive(Compact, Clone, Debug, Serialize, Deserialize)]
pub struct EvaluatedDeal {
    pub offer: OfferID,
    pub deal: Deal,
    pub opening_hours: TimeOfDayRange,
    pub active_route: COption<ActiveRoute>,
    pub bus: COption<BusRide>,
    pub travel_duration: Duration,
}

#[derive(Compact, Clone)]
pub struct EvaluatedSearchResult {
    pub resource: Resource,
    pub evaluated_deals: CVec<EvaluatedDeal>,
}

use transport::pathfinding::{PreciseLocation, LocationRequester, DistanceRequester,
DistanceRequesterID};

#[derive(Compact, Clone)]
pub struct TripCostEstimator {
    id: TripCostEstimatorID,
    requester: EvaluationRequesterID,
    rough_source: RoughLocationID,
    source: Option<PreciseLocation>,
    rough_destination: RoughLocationID,
    destination: Option<PreciseLocation>,
    n_resolved: u8,
    base_result: EvaluatedSearchResult,
    active_source: COption<ActiveAccess>,
    active_destination: COption<ActiveAccess>,
    active_resolved: u8,
    car_distance: Option<f32>,
    instant: Instant,
}

impl TripCostEstimator {
    pub fn spawn(
        id: TripCostEstimatorID,
        requester: EvaluationRequesterID,
        rough_source: RoughLocationID,
        rough_destination: RoughLocationID,
        base_result: &EvaluatedSearchResult,
        instant: Instant,
        allow_active: bool,
        world: &mut World,
    ) -> TripCostEstimator {
        if rough_source==rough_destination {
            let distance_requester:DistanceRequesterID=id.into();distance_requester.on_distance(Some(0.0),world);
        }else if allow_active {
            rough_source.resolve_as_active_access(id.into(),rough_source,world);
            rough_destination.resolve_as_active_access(id.into(),rough_destination,world);
        }else{
            rough_source.resolve_as_location(id.into(), rough_source, instant, world);
            rough_destination.resolve_as_location(id.into(), rough_destination, instant, world);
        }

        TripCostEstimator {
            id,
            requester,
            rough_source,
            rough_destination,
            base_result: base_result.clone(),
            source: None,
            n_resolved: 0,
            destination: None,
            active_source:COption(None),active_destination:COption(None),active_resolved:0,car_distance:None,instant,
        }
    }

    pub fn done(&mut self, _: &mut World) -> Fate {
        Fate::Die
    }
}

impl ActiveAccessRequester for TripCostEstimator {
    fn active_access_resolved(&mut self, rough_location:RoughLocationID, access:&COption<ActiveAccess>, world:&mut World){
        if rough_location==self.rough_source{self.active_source=access.clone();}else if rough_location==self.rough_destination{self.active_destination=access.clone();}else{return;}
        self.active_resolved+=1;
        if self.active_resolved==2{
            if let (Some(source),Some(dest))=(&self.active_source.0,&self.active_destination.0){ActiveMobilityID::global_first(world).quote(source.clone(),dest.clone(),self.id_as(),world);}
            else{self.rough_source.resolve_as_location(self.id_as(),self.rough_source,self.instant,world);self.rough_destination.resolve_as_location(self.id_as(),self.rough_destination,self.instant,world);}
        }
    }
}
impl ActiveQuoteRequester for TripCostEstimator {
    fn on_active_quote(&mut self,route:&COption<ActiveRoute>,world:&mut World){
        if let Some(ref route)=route.0{
            let travel=Duration(route.seconds().ceil() as u32);
            let result=EvaluatedSearchResult{evaluated_deals:self.base_result.evaluated_deals.iter().map(|d|{let mut d=d.clone();d.deal.duration+=travel;d.opening_hours=d.opening_hours.earlier_by(travel);d.active_route=COption(Some(route.clone()));d.travel_duration=travel;d}).collect(),..self.base_result};
            self.requester.on_result(result,world);self.id.done(world);
        }else{self.rough_source.resolve_as_location(self.id_as(),self.rough_source,self.instant,world);self.rough_destination.resolve_as_location(self.id_as(),self.rough_destination,self.instant,world);}
    }
}

impl LocationRequester for TripCostEstimator {
    fn location_resolved(
        &mut self,
        rough_location: RoughLocationID,
        location: Option<PreciseLocation>,
        _tick: Instant,
        world: &mut World,
    ) {
        if self.rough_source == rough_location {
            self.source = location;
        } else if self.rough_destination == rough_location {
            self.destination = location;
        } else {
            panic!("Should have this rough source/destination")
        }

        self.n_resolved += 1;

        if let (Some(source), Some(destination)) = (self.source, self.destination) {
            if source.link==destination.link&&(source.offset-destination.offset).abs()<0.001{self.on_distance(Some(0.0),world);}else{source.link.get_distance_to(destination.location,self.id_as(),world);}
        } else if self.n_resolved == 2 {
            warn(
                LOG_T,
                format!(
                    "Either source or dest not resolvable for {}",
                    self.base_result.resource
                ),
                self.id(),
                world,
            );

            self.requester.on_result(
                EvaluatedSearchResult {
                    resource: self.base_result.resource,
                    evaluated_deals: CVec::new(),
                },
                world,
            );
            self.id.done(world);
        }
    }
}

impl DistanceRequester for TripCostEstimator {
    fn on_distance(&mut self, maybe_distance: Option<f32>, world: &mut World) {
        // Members who may walk or cycle can also take the bus.
        if let (Some(source), Some(destination)) = (&self.active_source.0, &self.active_destination.0) {
            self.car_distance = maybe_distance;
            TransitID::global_first(world).quote(source.clone(), destination.clone(),
                maybe_distance.map(|d| d / ASSUMED_AVG_SPEED), self.id_as(), world);
        } else {
            self.finish_by_car(maybe_distance, world);
        }
    }
}

impl BusQuoteRequester for TripCostEstimator {
    fn on_bus_quote(&mut self, quote: &COption<BusQuote>, world: &mut World) {
        if let Some(ref quote) = quote.0 {
            let travel = Duration(quote.seconds.ceil() as u32);
            let evaluated_deals = self.base_result.evaluated_deals.iter().map(|d| {
                let mut d = d.clone();
                d.deal.duration += travel;
                d.opening_hours = d.opening_hours.earlier_by(travel);
                d.bus = COption(Some(quote.ride.clone()));
                d.travel_duration = travel;
                d
            }).collect();
            self.requester.on_result(EvaluatedSearchResult { evaluated_deals, ..self.base_result }, world);
            self.id.done(world);
        } else {
            self.finish_by_car(self.car_distance, world);
        }
    }
}

const ASSUMED_AVG_SPEED: f32 = 10.0; // m/s

impl TripCostEstimator {
    fn finish_by_car(&mut self, maybe_distance: Option<f32>, world: &mut World) {
        let result = if let Some(distance) = maybe_distance {
            EvaluatedSearchResult {
                evaluated_deals: self
                    .base_result
                    .evaluated_deals
                    .iter()
                    .map(|evaluated_deal| {
                        let estimated_travel_time = Duration((distance / ASSUMED_AVG_SPEED) as u32);
                        let mut new_deal = evaluated_deal.clone();
                        new_deal.deal.duration += estimated_travel_time;
                        new_deal.travel_duration=estimated_travel_time;
                        new_deal.opening_hours =
                            new_deal.opening_hours.earlier_by(estimated_travel_time);
                        // TODO: adjust resources to incorporate travel costs
                        new_deal
                    })
                    .collect(),
                ..self.base_result
            }
        } else {
            warn(
                LOG_T,
                format!(
                    "No distance for {}, from {:?} to {:?}",
                    self.base_result.resource, self.source, self.destination
                ),
                self.id(),
                world,
            );
            EvaluatedSearchResult {
                resource: self.base_result.resource,
                evaluated_deals: CVec::new(),
            }
        };
        self.requester.on_result(result, world);
        self.id.done(world);
    }
}

pub fn setup(system: &mut ActorSystem) {
    system.register::<Market>();
    system.register::<TripCostEstimator>();
    kay_auto::auto_setup(system);
}

pub fn spawn(world: &mut World) {
    MarketID::spawn(world);
}

mod kay_auto;
pub use self::kay_auto::*;
