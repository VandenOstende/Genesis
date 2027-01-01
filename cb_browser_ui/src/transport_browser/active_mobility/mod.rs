use kay::{ActorSystem,World,TypedID};
use compact::CVec;
use stdweb::serde::Serde;
use transport::active_mobility::{ActiveMobilityID,ActiveMobilityUI,ActiveMobilityUIID,ActiveRenderInfo,CrossingRenderInfo};
use browser_utils::{FrameListener,FrameListenerID};
#[derive(Compact,Clone)]
pub struct BrowserActiveMobilityUI{id:BrowserActiveMobilityUIID,awaiting:bool}
impl BrowserActiveMobilityUI{pub fn spawn(id:BrowserActiveMobilityUIID,_:&mut World)->Self{Self{id,awaiting:false}}}
impl FrameListener for BrowserActiveMobilityUI{
 fn on_frame(&mut self,world:&mut World){if !self.awaiting{self.awaiting=true;ActiveMobilityID::global_first(world).request_info(self.id.into(),world);}}
}
impl ActiveMobilityUI for BrowserActiveMobilityUI{
 fn on_active_mobility(&mut self,infos:&CVec<ActiveRenderInfo>,crossings:&CVec<CrossingRenderInfo>,unusable:u32,_:&mut World){self.awaiting=false;let info=infos.to_vec();let crossing=crossings.to_vec();js!{ @(no_return) window.cbReactApp.boundSetState(s=>update(s,{transport:{rendering:{activeMobility:{"$set":@{Serde(info)}},crossings:{"$set":@{Serde(crossing)}},unusableCrossings:{"$set":@{unusable}}}}}));}}
}
pub fn setup(system:&mut ActorSystem){system.register::<BrowserActiveMobilityUI>();auto_setup(system);}
pub fn spawn(world:&mut World){BrowserActiveMobilityUIID::spawn(world);}
mod kay_auto;pub use self::kay_auto::*;
