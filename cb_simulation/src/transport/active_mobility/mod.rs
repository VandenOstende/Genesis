//! Native committed active mobility registry and genuine trip movement.
use compact::{CVec,CHashMap,COption};
use kay::{ActorSystem,World,Actor,Fate,TypedID,RawID};
use cb_time::actors::{Temporal,TemporalID};
use cb_time::units::{Instant,Ticks};
use descartes::{Area,LinePath,P2};
use super::active_path::{ActivePathPrototype,ActiveTravel};
use super::active_routing::{ActiveRoute,ActiveAccess,plan_building_route,route_crossings,route_still_safe};
use super::crossings::{self,Crossing,CrossingPhase};
use super::microtraffic::LaneLikeID;
use super::trip_owner::TripOwner;
use super::pathfinding::trip::{TripID,TripResult,TripFate};
use cb_planning::{Prototype,GestureID};
use cb_planning::construction::{Constructable,ConstructableID};
use planning::{CBConstructionID,CBPrototypeKind};
use super::transport_planning::RoadPrototype;

#[derive(Compact,Clone)]
/// `Junction`: pavement without a place to cross, such as a junction or ramp.
pub enum ActiveGeometryData{Path(ActivePathPrototype),Road(Area),Junction(Area),Parking(CVec<Area>)}
#[derive(Copy,Clone,PartialEq,Eq,Hash)]
pub enum ActiveGeometryKey{Constructed(RawID),Parking(GestureID)}
#[derive(Compact,Clone)]
pub struct ActiveGeometry{id:ActiveGeometryID}
impl ActiveGeometry{
    pub fn spawn(id:ActiveGeometryID,data:&ActiveGeometryData,report_to:CBConstructionID,world:&mut World)->Self{
        ActiveMobilityID::global_first(world).register_geometry(ActiveGeometryKey::Constructed(id.as_raw()),data.clone(),world);
        report_to.action_done(id.into(),world);Self{id}
    }
}
impl Constructable<CBPrototypeKind> for ActiveGeometry{
    fn morph(&mut self,new_prototype:&Prototype<CBPrototypeKind>,report_to:CBConstructionID,world:&mut World){
        let data=match new_prototype.kind{CBPrototypeKind::ActivePath(ref p)=>ActiveGeometryData::Path(p.clone()),CBPrototypeKind::Road(RoadPrototype::PavedArea(ref a))=>ActiveGeometryData::Road(a.clone()),CBPrototypeKind::Road(RoadPrototype::StructureReservation(ref a))=>ActiveGeometryData::Junction(a.clone()),CBPrototypeKind::Road(RoadPrototype::Intersection(ref i))=>ActiveGeometryData::Junction(i.blocking_area().clone()),_=>unreachable!()};
        ActiveMobilityID::global_first(world).register_geometry(ActiveGeometryKey::Constructed(self.id.as_raw()),data,world);report_to.action_done(self.id.into(),world);
    }
    fn destruct(&mut self,report_to:CBConstructionID,world:&mut World)->Fate{ActiveMobilityID::global_first(world).remove_geometry(ActiveGeometryKey::Constructed(self.id.as_raw()),world);report_to.action_done(self.id.into(),world);Fate::Die}
}
#[derive(Compact,Clone)]
struct ActiveAgent{owner:TripOwner,route:ActiveRoute,distance:f32,checked_revision:u64,invalid_ticks:u8,stops:CVec<(f32,f32,u64)>}
impl ActiveAgent{
    /// On the road itself, not waiting at the kerb or already across.
    fn on_crossing(&self,id:u64)->bool{self.stops.iter().any(|s|s.2==id&&self.distance>s.0+0.001&&self.distance<s.1-0.001)}
}
/// Built crossings for the browser.
#[derive(Compact,Clone,Debug,Serialize,Deserialize)]
pub struct CrossingRenderInfo{pub points:CVec<P2>,pub stripes:(f32,f32),pub width:f32,pub open:bool,pub stop_cars:bool,pub people:u32}
#[derive(Copy,Clone,Debug,Serialize,Deserialize)]
pub struct ActiveRenderInfo{pub trip:TripID,pub owner:TripOwner,pub mode:ActiveTravel,pub position:[f32;2],pub direction:[f32;2],pub distance:f32,pub total_distance:f32,pub from_site: ::land_use::buildings::BuildingID,pub to_site: ::land_use::buildings::BuildingID}

pub trait ActiveQuoteRequester{fn on_active_quote(&mut self,route:&COption<ActiveRoute>,world:&mut World);}
pub trait ActiveMobilityUI{fn on_active_mobility(&mut self,infos:&CVec<ActiveRenderInfo>,crossings:&CVec<CrossingRenderInfo>,unusable:u32,world:&mut World);}

#[derive(Compact,Clone)]
pub struct ActiveMobility{
    id:ActiveMobilityID,
    geometry:CHashMap<ActiveGeometryKey,ActiveGeometryData>,
    agents:CHashMap<TripID,ActiveAgent>,
    revision:u64,
    lanes:CHashMap<LaneLikeID,LinePath>,
    pub crossings:CVec<Crossing>,
    pub unusable:u32,
    crossings_revision:u64,
    next_crossing:u64,
    /// Nobody starts to cross while roads are being rebuilt.
    settling:u8,
}
const SETTLE_TICKS:u8=30;
/// People who keep coming let the cars go once in a while.
const OPEN_TICKS:u32=150;
const CAR_TURN_TICKS:u32=240;
impl ActiveMobility{
    pub fn spawn(id:ActiveMobilityID,_:&mut World)->Self{Self{id,geometry:CHashMap::new(),agents:CHashMap::new(),revision:0,lanes:CHashMap::new(),crossings:CVec::new(),unusable:0,crossings_revision:0,next_crossing:1,settling:0}}
    pub fn register_geometry(&mut self,id:ActiveGeometryKey,data:&ActiveGeometryData,_:&mut World){
        let replacing=self.geometry.contains_key(id);self.geometry.insert(id,data.clone());self.revision=self.revision.wrapping_add(1);
        if let (ActiveGeometryKey::Parking(key),ActiveGeometryData::Parking(ref areas))=(id,data){if ::economy::demand_trace::enabled(){eprintln!("ACTIVE|parking-blocker|upsert|{:?}|{}|{}",key,replacing,areas.len());}}
    }
    pub fn remove_geometry(&mut self,id:ActiveGeometryKey,_:&mut World){if self.geometry.remove(id).is_some(){self.revision=self.revision.wrapping_add(1);if let ActiveGeometryKey::Parking(key)=id{if ::economy::demand_trace::enabled(){eprintln!("ACTIVE|parking-blocker|remove|{:?}",key);}}}}
    fn graph(&self)->(Vec<ActivePathPrototype>,Vec<Area>){let mut paths=Vec::new();let mut blockers=Vec::new();for geom in self.geometry.values(){match *geom{ActiveGeometryData::Path(ref p)=>paths.push(p.clone()),ActiveGeometryData::Road(ref a)|ActiveGeometryData::Junction(ref a)=>blockers.push(a.clone()),ActiveGeometryData::Parking(ref areas)=>blockers.extend(areas.iter().cloned())}}(paths,blockers)}
    pub fn register_lane(&mut self,id:LaneLikeID,path:&LinePath,_:&mut World){self.lanes.insert(id,path.clone());self.revision=self.revision.wrapping_add(1);}
    pub fn remove_lane(&mut self,id:LaneLikeID,_:&mut World){if self.lanes.remove(id).is_some(){self.revision=self.revision.wrapping_add(1);}}
    /// Finds the crossings again after any change. An unchanged crossing keeps
    /// its state; a removed or changed one lets its cars go.
    fn refresh_crossings(&mut self,world:&mut World){
        if self.crossings_revision==self.revision{return;}
        self.crossings_revision=self.revision;self.settling=SETTLE_TICKS;
        let(mut paths,mut roads,mut closed)=(Vec::new(),Vec::new(),Vec::new());
        for geom in self.geometry.values(){match *geom{ActiveGeometryData::Path(ref p)=>paths.push(p.clone()),ActiveGeometryData::Road(ref a)=>roads.push(a.clone()),ActiveGeometryData::Junction(ref a)=>closed.push(a.clone()),ActiveGeometryData::Parking(ref areas)=>closed.extend(areas.iter().cloned())}}
        let (mut found,unusable)=if paths.is_empty(){(Vec::new(),0)}else{
            let lanes=self.lanes.pairs().map(|(id,path)|(*id,path.clone())).collect::<Vec<_>>();
            crossings::find(&paths,&roads,&closed,&lanes)
        };
        let old=self.crossings.to_vec();
        for c in &mut found{
            if let Some(same)=old.iter().find(|o|o.same_place(c)){*c=same.clone();}
            else{c.id=self.next_crossing;self.next_crossing+=1;}
        }
        for o in old.iter().filter(|o|!found.iter().any(|c|c.id==o.id)){for l in o.lanes.iter(){l.lane.release_crossing(o.id,world);}}
        self.crossings=found.into();self.unusable=unusable as u32;
    }
    /// A lane has stopped its cars, or has to let one more pass.
    pub fn crossing_locked(&mut self,id:u64,lane:LaneLikeID,locked:bool,_:&mut World){
        for c in self.crossings.iter_mut().filter(|c|c.id==id){for l in c.lanes.iter_mut().filter(|l|l.lane==lane){l.locked=locked;}}
    }
    fn run_crossings(&mut self,waiting:&[u64],now:Instant,world:&mut World){
        let settled=self.settling==0;let agents=&self.agents;
        for c in self.crossings.iter_mut(){
            let id=c.id;let wanted=waiting.contains(&id);let busy=agents.values().any(|a|a.on_crossing(id));
            let before=c.phase;
            c.phase=match c.phase{
                // Somebody can only be on a free crossing after rebuilding.
                CrossingPhase::Free|CrossingPhase::Rest(_) if busy=>CrossingPhase::Closing,
                CrossingPhase::Free if wanted=>CrossingPhase::Requested,
                CrossingPhase::Requested if !wanted&&!busy=>CrossingPhase::Free,
                CrossingPhase::Requested if settled&&c.lanes.iter().all(|l|l.locked)=>CrossingPhase::Open(now+Ticks(OPEN_TICKS)),
                CrossingPhase::Open(_) if !wanted&&!busy=>CrossingPhase::Rest(now+Ticks(CAR_TURN_TICKS)),
                CrossingPhase::Open(until) if now>=until||!settled=>CrossingPhase::Closing,
                CrossingPhase::Closing if !busy=>CrossingPhase::Rest(now+Ticks(CAR_TURN_TICKS)),
                CrossingPhase::Rest(until) if now>=until=>CrossingPhase::Free,
                same=>same,
            };
            let holds=|p:CrossingPhase|!matches!(p,CrossingPhase::Free|CrossingPhase::Rest(_));
            if holds(c.phase){
                if !holds(before)||now.ticks()%30==0{for l in c.lanes.iter().filter(|l|!l.locked){l.lane.hold_for_crossing(id,l.zone,now,world);}}
            }else if holds(before){for l in c.lanes.iter_mut(){l.locked=false;l.lane.release_crossing(id,world);}}
        }
    }
    pub fn quote(&mut self,source:&ActiveAccess,destination:&ActiveAccess,requester:ActiveQuoteRequesterID,world:&mut World){
        if source.building==destination.building{requester.on_active_quote(COption(Some(ActiveRoute::stationary())),world);return;}
        // Ordinary car-only cities should never clone road footprints or build
        // an empty pedestrian graph for each real market request.
        if !self.geometry.values().any(|g|matches!(g,ActiveGeometryData::Path(_))){requester.on_active_quote(COption(None),world);return;}
        self.refresh_crossings(world);let(paths,blockers)=self.graph();let over=&self.crossings;
        // Bounded local personal-trip policy: prefer walking for short journeys,
        // otherwise cycling when a compatible real network is available. This
        // models available travel modes, not individual bicycle ownership yet.
        let walk=plan_building_route(&paths,&blockers,over,source,destination,ActiveTravel::Walk).filter(|r|r.distance<=400.0);
        let route=walk.or_else(||plan_building_route(&paths,&blockers,over,source,destination,ActiveTravel::Bicycle).filter(|r|r.distance<=2000.0));
        if ::economy::demand_trace::enabled(){eprintln!("ACTIVE|quote|{}|{}|{:?}",paths.len(),blockers.len(),route.as_ref().map(|r|(r.mode,r.distance)));}
        requester.on_active_quote(COption(route),world);
    }
    pub fn begin_trip(&mut self,trip:TripID,owner:TripOwner,route:&ActiveRoute,world:&mut World){
        if self.agents.contains_key(trip){return;}
        if route.distance<=0.0001||route.from_site.is_none()||route.to_site.is_none()||route.from_site==route.to_site{trip.finish(TripResult{location_now:None,fate:TripFate::RouteForgotten},world);return;}
        self.refresh_crossings(world);let(paths,blockers)=self.graph();let stops=route_crossings(route,&paths,&self.crossings).into();
        if !route_still_safe(route,0.0,&paths,&blockers,&self.crossings){trip.finish(TripResult{location_now:None,fate:TripFate::RouteForgotten},world);return;}
        if ::economy::demand_trace::enabled(){eprintln!("ACTIVE|begin|{:?}|{:?}|{}|{:?}|{:.3}|{:?}|{:?}",trip.as_raw(),owner.household.as_raw(),owner.member.as_idx(),route.mode,route.distance,route.from_site.unwrap().as_raw(),route.to_site.unwrap().as_raw());}
        self.agents.insert(trip,ActiveAgent{owner,route:route.clone(),distance:0.0,checked_revision:self.revision,invalid_ticks:0,stops});
    }
    #[cfg(test)]
    pub fn test_routes(&self)->Vec<(TripOwner,ActiveRoute)>{self.agents.values().map(|a|(a.owner,a.route.clone())).collect()}
    #[cfg(test)]
    pub fn test_people(&self)->Vec<(TripID,Option<u64>)>{
        let mut all=self.agents.pairs().map(|(t,a)|(*t,self.crossings.iter().find(|c|a.on_crossing(c.id)).map(|c|c.id))).collect::<Vec<_>>();
        all.sort_by_key(|a|format!("{:?}",a.0));all
    }
    pub fn cancel_trip(&mut self,trip:TripID,_:&mut World){self.agents.remove(trip);}
    pub fn request_info(&mut self,requester:ActiveMobilityUIID,world:&mut World){let infos=self.agents.pairs().filter_map(|(&trip,a)|{let (position,direction)=a.route.pose(a.distance)?;Some(ActiveRenderInfo{trip,owner:a.owner,mode:a.route.mode,position:[position.x,position.y],direction,distance:a.distance,total_distance:a.route.distance,from_site:a.route.from_site?,to_site:a.route.to_site?})}).collect();
        self.refresh_crossings(world);
        let crossings=self.crossings.iter().map(|c|CrossingRenderInfo{points:c.points.clone(),stripes:c.stripes,width:c.width,open:matches!(c.phase,CrossingPhase::Open(_)),stop_cars:!matches!(c.phase,CrossingPhase::Free|CrossingPhase::Rest(_)),people:self.agents.values().filter(|a|a.on_crossing(c.id)).count() as u32}).collect();
        requester.on_active_mobility(infos,crossings,self.unusable,world);}
}
impl Temporal for ActiveMobility{
    fn tick(&mut self,dt:f32,instant:Instant,world:&mut World){
        self.refresh_crossings(world);
        if self.agents.is_empty()&&self.crossings.iter().all(|c|c.phase==CrossingPhase::Free){return;}
        self.settling=self.settling.saturating_sub(1);
        let graph=if self.agents.values().any(|a|a.checked_revision!=self.revision){Some(self.graph())}else{None};
        let revision=self.revision;let mut completed=Vec::new();
        let crossings=self.crossings.to_vec();let mut waiting=Vec::new();
        for (trip,agent) in self.agents.pairs_mut(){
            if agent.checked_revision!=revision{if let Some((ref paths,ref blockers))=graph{if route_still_safe(&agent.route,agent.distance,paths,blockers,&crossings){agent.stops=route_crossings(&agent.route,paths,&crossings).into();agent.checked_revision=revision;agent.invalid_ticks=0;}else{
                // Stop movement immediately when geometry is removed. Briefly
                // allow native reconstruction to finish; never pass a blocker.
                agent.invalid_ticks=agent.invalid_ticks.saturating_add(1);if agent.invalid_ticks>=9{completed.push((trip,TripFate::RouteForgotten));}continue;
            }}}
            let mut next=(agent.distance+agent.route.speed()*dt).min(agent.route.distance);
            for &(from,_,id) in agent.stops.iter(){
                if agent.distance<=from+0.001&&next>from{
                    let open=crossings.iter().any(|c|c.id==id&&matches!(c.phase,CrossingPhase::Open(until) if instant<until)&&c.lanes.iter().all(|l|l.locked));
                    if !open{next=from;waiting.push(id);}
                }
            }
            agent.distance=next;
            if agent.distance>=agent.route.distance{completed.push((trip,TripFate::Success(instant)));}
        }
        for (trip,fate) in completed{self.agents.remove(trip);trip.finish(TripResult{location_now:None,fate},world);}
        self.run_crossings(&waiting,instant,world);
    }
}

pub fn setup(system:&mut ActorSystem){system.register::<ActiveGeometry>();system.register::<ActiveMobility>();auto_setup(system);}
pub fn spawn(world:&mut World){ActiveMobilityID::spawn(world);}
mod kay_auto;pub use self::kay_auto::*;
