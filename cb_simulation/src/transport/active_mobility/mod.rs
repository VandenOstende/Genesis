//! Native committed active mobility registry and genuine trip movement.
use compact::{CVec,CHashMap,COption};
use kay::{ActorSystem,World,Actor,Fate,TypedID,RawID};
use cb_time::actors::{Temporal,TemporalID};
use cb_time::units::Instant;
use descartes::{Area,P2};
use super::active_path::{ActivePathPrototype,ActiveTravel};
use super::active_routing::{ActiveRoute,ActiveAccess,plan_building_route,route_still_safe};
use super::trip_owner::TripOwner;
use super::pathfinding::trip::{TripID,TripResult,TripFate};
use cb_planning::{Prototype,GestureID};
use cb_planning::construction::{Constructable,ConstructableID};
use planning::{CBConstructionID,CBPrototypeKind};
use super::transport_planning::RoadPrototype;

#[derive(Compact,Clone)]
pub enum ActiveGeometryData{Path(ActivePathPrototype),Road(Area),Parking(CVec<Area>)}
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
        let data=match new_prototype.kind{CBPrototypeKind::ActivePath(ref p)=>ActiveGeometryData::Path(p.clone()),CBPrototypeKind::Road(RoadPrototype::PavedArea(ref a))|CBPrototypeKind::Road(RoadPrototype::StructureReservation(ref a))=>ActiveGeometryData::Road(a.clone()),CBPrototypeKind::Road(RoadPrototype::Intersection(ref i))=>ActiveGeometryData::Road(i.blocking_area().clone()),_=>unreachable!()};
        ActiveMobilityID::global_first(world).register_geometry(ActiveGeometryKey::Constructed(self.id.as_raw()),data,world);report_to.action_done(self.id.into(),world);
    }
    fn destruct(&mut self,report_to:CBConstructionID,world:&mut World)->Fate{ActiveMobilityID::global_first(world).remove_geometry(ActiveGeometryKey::Constructed(self.id.as_raw()),world);report_to.action_done(self.id.into(),world);Fate::Die}
}
#[derive(Compact,Clone)]
struct ActiveAgent{owner:TripOwner,route:ActiveRoute,distance:f32,checked_revision:u64,invalid_ticks:u8}
#[derive(Copy,Clone,Debug,Serialize,Deserialize)]
pub struct ActiveRenderInfo{pub trip:TripID,pub owner:TripOwner,pub mode:ActiveTravel,pub position:[f32;2],pub direction:[f32;2],pub distance:f32,pub total_distance:f32,pub from_site: ::land_use::buildings::BuildingID,pub to_site: ::land_use::buildings::BuildingID}

pub trait ActiveQuoteRequester{fn on_active_quote(&mut self,route:&COption<ActiveRoute>,world:&mut World);}
pub trait ActiveMobilityUI{fn on_active_mobility(&mut self,infos:&CVec<ActiveRenderInfo>,world:&mut World);}

#[derive(Compact,Clone)]
pub struct ActiveMobility{
    id:ActiveMobilityID,
    geometry:CHashMap<ActiveGeometryKey,ActiveGeometryData>,
    agents:CHashMap<TripID,ActiveAgent>,
    revision:u64,
}
impl ActiveMobility{
    pub fn spawn(id:ActiveMobilityID,_:&mut World)->Self{Self{id,geometry:CHashMap::new(),agents:CHashMap::new(),revision:0}}
    pub fn register_geometry(&mut self,id:ActiveGeometryKey,data:&ActiveGeometryData,_:&mut World){
        let replacing=self.geometry.contains_key(id);self.geometry.insert(id,data.clone());self.revision=self.revision.wrapping_add(1);
        if let (ActiveGeometryKey::Parking(key),ActiveGeometryData::Parking(ref areas))=(id,data){if ::economy::demand_trace::enabled(){eprintln!("ACTIVE|parking-blocker|upsert|{:?}|{}|{}",key,replacing,areas.len());}}
    }
    pub fn remove_geometry(&mut self,id:ActiveGeometryKey,_:&mut World){if self.geometry.remove(id).is_some(){self.revision=self.revision.wrapping_add(1);if let ActiveGeometryKey::Parking(key)=id{if ::economy::demand_trace::enabled(){eprintln!("ACTIVE|parking-blocker|remove|{:?}",key);}}}}
    fn graph(&self)->(Vec<ActivePathPrototype>,Vec<Area>){let mut paths=Vec::new();let mut blockers=Vec::new();for geom in self.geometry.values(){match *geom{ActiveGeometryData::Path(ref p)=>paths.push(p.clone()),ActiveGeometryData::Road(ref a)=>blockers.push(a.clone()),ActiveGeometryData::Parking(ref areas)=>blockers.extend(areas.iter().cloned())}}(paths,blockers)}
    pub fn quote(&self,source:&ActiveAccess,destination:&ActiveAccess,requester:ActiveQuoteRequesterID,world:&mut World){
        if source.building==destination.building{requester.on_active_quote(COption(Some(ActiveRoute::stationary())),world);return;}
        // Ordinary car-only cities should never clone road footprints or build
        // an empty pedestrian graph for each real market request.
        if !self.geometry.values().any(|g|matches!(g,ActiveGeometryData::Path(_))){requester.on_active_quote(COption(None),world);return;}
        let(paths,blockers)=self.graph();
        // Bounded local personal-trip policy: prefer walking for short journeys,
        // otherwise cycling when a compatible real network is available. This
        // models available travel modes, not individual bicycle ownership yet.
        let walk=plan_building_route(&paths,&blockers,source,destination,ActiveTravel::Walk).filter(|r|r.distance<=400.0);
        let route=walk.or_else(||plan_building_route(&paths,&blockers,source,destination,ActiveTravel::Bicycle).filter(|r|r.distance<=2000.0));
        if ::economy::demand_trace::enabled(){eprintln!("ACTIVE|quote|{}|{}|{:?}",paths.len(),blockers.len(),route.as_ref().map(|r|(r.mode,r.distance)));}
        requester.on_active_quote(COption(route),world);
    }
    pub fn begin_trip(&mut self,trip:TripID,owner:TripOwner,route:&ActiveRoute,world:&mut World){
        if self.agents.contains_key(trip){return;}
        if route.distance<=0.0001||route.from_site.is_none()||route.to_site.is_none()||route.from_site==route.to_site{trip.finish(TripResult{location_now:None,fate:TripFate::RouteForgotten},world);return;}
        let(paths,blockers)=self.graph();if !route_still_safe(route,0.0,&paths,&blockers){trip.finish(TripResult{location_now:None,fate:TripFate::RouteForgotten},world);return;}
        if ::economy::demand_trace::enabled(){eprintln!("ACTIVE|begin|{:?}|{:?}|{}|{:?}|{:.3}|{:?}|{:?}",trip.as_raw(),owner.household.as_raw(),owner.member.as_idx(),route.mode,route.distance,route.from_site.unwrap().as_raw(),route.to_site.unwrap().as_raw());}
        self.agents.insert(trip,ActiveAgent{owner,route:route.clone(),distance:0.0,checked_revision:self.revision,invalid_ticks:0});
    }
    pub fn cancel_trip(&mut self,trip:TripID,_:&mut World){self.agents.remove(trip);}
    pub fn request_info(&self,requester:ActiveMobilityUIID,world:&mut World){let infos=self.agents.pairs().filter_map(|(&trip,a)|{let (position,direction)=a.route.pose(a.distance)?;Some(ActiveRenderInfo{trip,owner:a.owner,mode:a.route.mode,position:[position.x,position.y],direction,distance:a.distance,total_distance:a.route.distance,from_site:a.route.from_site?,to_site:a.route.to_site?})}).collect();requester.on_active_mobility(infos,world);}
}
impl Temporal for ActiveMobility{
    fn tick(&mut self,dt:f32,instant:Instant,world:&mut World){
        if self.agents.is_empty(){return;}
        let graph=if self.agents.values().any(|a|a.checked_revision!=self.revision){Some(self.graph())}else{None};
        let revision=self.revision;let mut completed=Vec::new();
        for (trip,agent) in self.agents.pairs_mut(){
            if agent.checked_revision!=revision{if let Some((ref paths,ref blockers))=graph{if route_still_safe(&agent.route,agent.distance,paths,blockers){agent.checked_revision=revision;agent.invalid_ticks=0;}else{
                // Stop movement immediately when geometry is removed. Briefly
                // allow native reconstruction to finish; never pass a blocker.
                agent.invalid_ticks=agent.invalid_ticks.saturating_add(1);if agent.invalid_ticks>=9{completed.push((trip,TripFate::RouteForgotten));}continue;
            }}}
            agent.distance=(agent.distance+agent.route.speed()*dt).min(agent.route.distance);
            if agent.distance>=agent.route.distance{completed.push((trip,TripFate::Success(instant)));}
        }
        for (trip,fate) in completed{self.agents.remove(trip);trip.finish(TripResult{location_now:None,fate},world);}
    }
}

pub fn setup(system:&mut ActorSystem){system.register::<ActiveGeometry>();system.register::<ActiveMobility>();auto_setup(system);}
pub fn spawn(world:&mut World){ActiveMobilityID::spawn(world);}
mod kay_auto;pub use self::kay_auto::*;
