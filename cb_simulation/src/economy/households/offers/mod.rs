use compact::CVec;
use economy::market::Deal;
use super::{HouseholdID, MemberIdx};
use cb_time::units::{Duration, TimeOfDayRange};
use economy::resources::Resource;

#[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct OfferIdx(pub u16);

#[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct OfferID {
    pub household: HouseholdID,
    pub idx: OfferIdx,
}

#[derive(Compact, Clone, Debug, Serialize)]
pub struct Offer {
    pub offering_member: MemberIdx,
    pub opening_hours: TimeOfDayRange,
    pub deal: Deal,
    pub max_users: u32,
    pub is_internal: bool,
    pub users: CVec<(HouseholdID, Option<MemberIdx>)>,
    pub active_users: CVec<(HouseholdID, MemberIdx)>,
    pub being_withdrawn: bool,
}

impl Offer {
    pub fn new(
        offering_member: MemberIdx,
        opening_hours: TimeOfDayRange,
        deal: Deal,
        max_users: usize,
        is_internal: bool,
    ) -> Offer {
        Offer {
            offering_member,
            opening_hours,
            deal,
            users: CVec::new(),
            active_users: CVec::new(),
            is_internal,
            max_users: max_users as u32,
            being_withdrawn: false,
        }
    }
}

//     // The offer stays alive until the withdrawal is confirmed
//     // to prevent offers being used while they're being withdrawn
//     pub fn withdraw(&mut self, world: &mut World) {
//         Market::global_first(world).withdraw(self.deal.main_given(), self.id, world);
//         self.being_withdrawn = true;
//     }

//     // Internal users are manually responsible for forgetting about this offer
//     pub fn withdraw_internal(&mut self, _: &mut World) -> Fate {
//         Fate::Die
//     }

/// When people start. A shift lasts eight hours.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Shift { Day, Evening, Night }

impl Offer {
    pub fn job(shift: Shift, workers: usize) -> Offer { Offer::job_for(WAGE, shift, workers) }

    pub fn job_for(wage: f32, shift: Shift, workers: usize) -> Offer {
        let start = match shift {
            Shift::Day => TimeOfDayRange::new(5, 0, 11, 0),
            Shift::Evening => TimeOfDayRange::new(11, 0, 18, 0),
            Shift::Night => TimeOfDayRange::new(20, 0, 2, 0),
        };
        Offer::new(MemberIdx(0), start, Deal::new(Some((Resource::Money, wage)), Duration::from_hours(8)), workers, false)
    }

    /// Goods that a customer comes to get.
    pub fn goods(resource: Resource, amount: f32, price: f32, open: TimeOfDayRange, minutes: usize, customers: usize) -> Offer {
        Offer::new(MemberIdx(0), open, Deal::new(vec![(resource, amount), (Resource::Money, -amount * price)], Duration::from_minutes(minutes)), customers, false)
    }
}

/// For one shift of eight hours.
pub const WAGE: f32 = 80.0;
