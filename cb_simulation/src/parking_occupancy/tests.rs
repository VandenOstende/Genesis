use super::*;
use economy::households::{HouseholdID,MemberIdx};
use descartes::{P2, Corner};
use transport::pathfinding::LinkID;
use transport::transport_planning::{RoadIntent,RoadLaneConfig,RoadSurface};

fn raw(kind:u16,id:u32,version:u8)->::kay::RawID{format!("{:X}_{:X}.{:X}@0",kind,id,version).parse().unwrap()}
fn lane(id:u32,version:u8)->LaneID{LaneID::from_raw(raw(5,id,version))}
fn trip(id:u32)->TripID{TripID::from_raw(raw(9,id,0))}
fn rough(id:u32)->RoughLocationID{RoughLocationID::from_raw(raw(8,id,0))}
fn owner(id:u32,member:usize)->TripOwner{TripOwner{household:HouseholdID::from_raw(raw(7,id,0)),member:MemberIdx::new(member)}}
fn location(lane:LaneID)->Location{let id=LinkID::from_raw(lane.as_raw());Location{link:id,landmark:id}}
fn precise(lane:LaneID,offset:f32)->PreciseLocation{PreciseLocation{location:location(lane),offset}}
fn path()->LinePath{LinePath::new(vec![P2::new(0.0,1.716),P2::new(160.0,1.716)].into()).unwrap()}
fn geometry(x:f32)->ParkingPrototype{
    let road=RoadIntent::new(vec![Corner::new(P2::new(0.0,0.0),None,None),Corner::new(P2::new(160.0,0.0),None,None)],RoadLaneConfig::bounded(1,1,RoadSurface::Asphalt));
    let access=::parking::road_access(&road).unwrap();
    let intent=::parking::ParkingIntent{corners:vec![P2::new(x,7.5),P2::new(x+20.0,7.5),P2::new(x+20.0,37.5),P2::new(x,37.5)].into()};
    let mut lot=::parking::layout(&intent,&[access]).unwrap();
    assert!(lot.connected&&lot.access_point.is_some());
    // Capacity-one bookkeeping fixture derived from a real geometric bay.
    lot.bays=vec![lot.bays[0].clone()].into();
    lot
}
fn fixture()->(ParkingBook,GestureID,LaneID){
    let mut book=ParkingBook::new();let key=GestureID::new();let l=lane(1,0);
    book.register_site(key,geometry(20.0));
    // A real geometric apron is NOT enough to attach cars.
    assert!(book.facilities[0].access.is_none());
    book.register_lane(l,path(),None);
    assert!(book.facilities[0].access.is_none());
    book.update_lane_location(l,Some(location(l)));
    assert!(book.facilities[0].access.is_some());
    (book,key,l)
}
#[test]
fn reserve_capacity_arrival_requires_injected_native_route(){
    let (mut b,_,l)=fixture();let a=owner(1,0);let t=b.reserve(a,trip(1),rough(1),precise(l,5.0),rough(2),P2::new(30.0,20.0)).unwrap();
    assert_eq!(b.counts(),(0,1,0));
    // A competing actual member cannot reserve the same already reserved slot.
    assert!(b.reserve(owner(2,0),trip(2),rough(1),precise(l,5.0),rough(2),P2::new(30.0,20.0)).is_none());
    assert!(!b.arrived(t,t.access));assert!(!b.injected(t,precise(l,6.0)));
    assert!(b.injected(t,t.source));assert!(!b.injected(t,t.source));
    assert_eq!(b.counts(),(0,1,0));
    assert!(!b.arrived(t,precise(lane(2,0),t.access.offset)));
    assert!(!b.arrived(t,precise(l,t.access.offset-1.0)));
    assert!(b.arrived(t,t.access));assert!(!b.arrived(t,t.access));assert!(!b.fail(t));
    assert_eq!(b.counts(),(0,0,1));
    assert_eq!(b.vehicles[0].location,VehicleLocation::Parked(t.bay));
}
#[test]
fn failed_departure_preserves_previous_bay_and_actual_injection_releases_once(){
    let (mut b,key,l)=fixture();let a=owner(1,0);
    let first=b.reserve(a,trip(1),rough(1),precise(l,5.0),rough(2),P2::new(30.0,20.0)).unwrap();
    assert!(b.injected(first,first.source));assert!(b.arrived(first,first.access));
    let second_key=GestureID::new();b.register_site(second_key,geometry(80.0));
    // A member that walked on fetches the car. Until it is really on the
    // road its old bay stays occupied, also when that trip is cancelled.
    let t=b.reserve(a,trip(2),rough(99),precise(l,5.0),rough(3),P2::new(90.0,20.0)).unwrap();
    assert_eq!(t.source,precise(l,5.0));assert_eq!(b.counts(),(0,1,1));
    b.register_lane(lane(7,0),path(),None);assert_eq!(b.counts(),(0,1,1));
    assert!(b.fail(t));assert_eq!(b.counts(),(1,0,1));
    let t=b.reserve(a,trip(2),rough(2),precise(l,40.0),rough(3),P2::new(90.0,20.0)).unwrap();
    assert_eq!(t.source,first.access);assert_eq!(t.bay.site,second_key);
    assert_eq!(b.counts(),(0,1,1));assert!(b.fail(t));assert_eq!(b.counts(),(1,0,1));
    assert!(matches!(b.facilities[b.site_index(key).unwrap()].slots[0].state,BayState::Occupied{..}));
    let t=b.reserve(a,trip(3),rough(2),precise(l,40.0),rough(3),P2::new(90.0,20.0)).unwrap();
    assert!(b.injected(t,t.source));assert_eq!(b.counts(),(1,1,0));
    assert!(b.arrived(t,t.access));assert_eq!(b.counts(),(1,0,1));
    assert_eq!(b.vehicles[0].vehicle,VehicleID(a));assert_eq!(b.vehicles[0].location,VehicleLocation::Parked(t.bay));
}
#[test]
fn same_lane_backwards_and_missing_access_never_reserve(){
    let (mut b,_,l)=fixture();let a=owner(1,0);let p=b.facilities[0].access.unwrap();
    assert!(b.reserve(a,trip(1),rough(1),precise(l,p.offset+3.0),rough(2),P2::new(30.0,20.0)).is_none());
    assert!(b.reserve(a,trip(1),rough(1),p,rough(2),P2::new(30.0,20.0)).is_none());
    b.remove_lane(l);assert!(b.facilities[0].access.is_none());
    assert!(b.reserve(a,trip(1),rough(1),precise(l,5.0),rough(2),P2::new(30.0,20.0)).is_none());
    assert_eq!(b.counts(),(1,0,0));assert!(b.vehicles.is_empty());
}
#[test]
fn removal_cancellation_and_generation_preserve_identity(){
    let (mut b,key,l)=fixture();let a=owner(1,0);
    let t=b.reserve(a,trip(1),rough(1),precise(l,5.0),rough(2),P2::new(30.0,20.0)).unwrap();
    b.remove_lane(l);assert_eq!(b.counts(),(1,0,0));assert!(!b.injected(t,t.source));
    // Reused lane actor slot with a new generation is not the previous access.
    let new_lane=lane(1,1);b.register_lane(new_lane,path(),Some(location(new_lane)));
    let t=b.reserve(a,trip(2),rough(1),precise(new_lane,5.0),rough(2),P2::new(30.0,20.0)).unwrap();
    assert!(b.injected(t,t.source));assert!(b.arrived(t,t.access));
    b.remove_lane(new_lane);assert_eq!(b.counts(),(0,0,1));assert!(b.facilities[0].access.is_none());
    b.retire_site(key);assert!(b.facilities[0].retired);assert_eq!(b.counts(),(0,0,1));
    // A household member removed from the native simulation releases only its own car.
    b.retire_owner(owner(1,1));assert_eq!(b.counts(),(0,0,1));
    b.retire_owner(a);assert_eq!(b.counts(),(1,0,0));
    b.retire_site(key);assert!(b.facilities.is_empty());
}
#[test]
fn after_injection_failure_does_not_spawn_second_vehicle(){
    let (mut b,_,l)=fixture();let a=owner(1,0);
    let t=b.reserve(a,trip(1),rough(1),precise(l,5.0),rough(2),P2::new(30.0,20.0)).unwrap();
    assert!(b.injected(t,t.source));assert!(b.fail(t));assert_eq!(b.vehicles[0].location,VehicleLocation::Unavailable);
    assert_eq!(b.counts(),(1,0,0));
    // The car was taken off the road with the failed trip: the same car can
    // leave again, and messages of the old trip no longer count.
    let again=b.reserve(a,trip(2),rough(1),precise(l,5.0),rough(2),P2::new(30.0,20.0)).unwrap();
    assert!(!b.injected(t,t.source));assert!(!b.arrived(t,t.access));
    assert!(b.injected(again,again.source));assert!(!b.arrived(t,t.access));
    assert!(b.reserve(a,trip(3),rough(1),precise(l,5.0),rough(2),P2::new(30.0,20.0)).is_none());
    assert!(b.arrived(again,again.access));
    assert_eq!(b.vehicles.len(),1);assert_eq!(b.counts(),(0,0,1));
}

#[test]
fn actual_door_departure_only_releases_parked_vehicle_on_native_insertion(){
    let (mut b,_,l)=fixture();let a=owner(1,0);
    let first=b.reserve(a,trip(1),rough(1),precise(l,5.0),rough(2),P2::new(30.0,20.0)).unwrap();
    assert!(b.injected(first,first.source));assert!(b.arrived(first,first.access));
    let choice=b.plan_trip(a,trip(2),rough(2),precise(l,40.0),rough(3),precise(l,90.0),P2::new(145.0,100.0),true);
    let door=match choice{ParkingChoice::Plan(ParkingPlan::Door(t))=>t,_=>panic!("expected real prior-bay departure")};
    let plan=ParkingPlan::Door(door);
    assert_eq!(door.source,first.access);assert_eq!(b.counts(),(0,0,1));
    assert!(!b.plan_arrived(plan,door.destination));assert!(b.plan_failed(plan));
    assert_eq!(b.counts(),(0,0,1));
    let choice=b.plan_trip(a,trip(3),rough(2),precise(l,40.0),rough(3),precise(l,90.0),P2::new(145.0,100.0),false);
    let p=match choice{ParkingChoice::Plan(p)=>p,_=>panic!("expected departure")};
    assert!(b.plan_injected(p,p.source()));assert_eq!(b.counts(),(1,0,0));
    assert!(b.plan_arrived(p,p.destination()));assert_eq!(b.vehicles[0].location,VehicleLocation::AtLogical(rough(3)));
    assert_eq!(b.vehicles.len(),1);assert_eq!(b.vehicles[0].vehicle,VehicleID(a));
    assert!(!b.plan_arrived(p,p.destination()));
}

#[test]
fn guarded_edit_never_destroys_occupied_or_reserved_bay_and_lock_matches_target(){
    let(mut b,key,l)=fixture();let edit=ParkingEdit{key,target:None};
    let t=b.reserve(owner(1,0),trip(1),rough(1),precise(l,5.0),rough(2),P2::new(30.0,20.0)).unwrap();
    assert!(!b.guard_edits(&[edit]));assert_eq!(b.counts(),(0,1,0));
    assert!(b.injected(t,t.source));assert!(b.arrived(t,t.access));
    assert!(!b.guard_edits(&[edit]));assert_eq!(b.counts(),(0,0,1));
    b.retire_owner(owner(1,0));assert!(b.guard_edits(&[edit]));
    assert!(!b.guard_edits(&[edit]));assert!(b.reserve(owner(2,0),trip(2),rough(1),precise(l,5.0),rough(2),P2::new(30.0,20.0)).is_none());
    b.complete_edit(key,Some(PrototypeID::from_influences(99u32)));assert!(!b.edit_locks.is_empty());
    b.retire_site(key);b.complete_edit(key,None);assert!(b.edit_locks.is_empty());assert!(b.facilities.is_empty());
}
