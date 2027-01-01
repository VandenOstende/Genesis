use kay::{ActorSystem, World, TypedID, RawID};
use descartes::{LinePath, P2};
use std::cell::RefCell;
use std::collections::HashMap;
use stdweb::serde::Serde;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use stdweb::js_export;
use transport::transit::{stops, TransitID, TransitUI, TransitUIID, TransitRenderInfo};
use browser_utils::{FrameListener, FrameListenerID};

// The building tool needs its answer at once, so the lanes that are on the map
// are also kept outside the actors.
thread_local! { static LANES: RefCell<HashMap<RawID, LinePath>> = RefCell::new(HashMap::new()); }
pub fn add_lane(id: RawID, path: LinePath) { LANES.with(|lanes| { lanes.borrow_mut().insert(id, path); }); }
pub fn remove_lane(id: RawID) { LANES.with(|lanes| { lanes.borrow_mut().remove(&id); }); }

/// Where a bus stop goes when the player points here: its place at the kerb
/// and the driving direction, or nothing if there is no suitable road.
#[cfg_attr(all(target_arch = "wasm32", target_os = "unknown"), js_export)]
pub fn snap_bus_stop(point: Serde<P2>) -> Serde<Option<([f32; 2], [f32; 2])>> {
    if !point.0.x.is_finite() || !point.0.y.is_finite() { return Serde(None); }
    Serde(LANES.with(|lanes| stops::snap(lanes.borrow().iter().map(|(id, path)| (*id, path)), point.0, 15.0))
        .map(|(_, place)| ([place.kerb.x, place.kerb.y], [place.direction.x, place.direction.y])))
}

#[derive(Compact, Clone)]
pub struct BrowserTransitUI { id: BrowserTransitUIID, awaiting: bool }

impl BrowserTransitUI {
    pub fn spawn(id: BrowserTransitUIID, _: &mut World) -> BrowserTransitUI { BrowserTransitUI { id, awaiting: false } }
}

impl FrameListener for BrowserTransitUI {
    fn on_frame(&mut self, world: &mut World) {
        if !self.awaiting {
            self.awaiting = true;
            TransitID::global_first(world).request_info(self.id.into(), world);
        }
    }
}

impl TransitUI for BrowserTransitUI {
    fn on_transit(&mut self, info: &TransitRenderInfo, _: &mut World) {
        self.awaiting = false;
        js! { @(no_return)
            window.cbReactApp.boundSetState(s => update(s, {transport: {rendering: {transit: {"$set": @{Serde(info)}}}}}));
        }
    }
}

pub fn setup(system: &mut ActorSystem) {
    system.register::<BrowserTransitUI>();
    auto_setup(system);
}

pub fn spawn(world: &mut World) { BrowserTransitUIID::spawn(world); }

mod kay_auto;
pub use self::kay_auto::*;
