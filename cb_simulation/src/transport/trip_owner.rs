//! Stable identity of an actual household member across trip modes.
use economy::households::{HouseholdID, MemberIdx};

#[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TripOwner {
    pub household: HouseholdID,
    pub member: MemberIdx,
}
