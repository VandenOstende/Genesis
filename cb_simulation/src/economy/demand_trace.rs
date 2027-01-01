//! Opt-in native trip diagnostics. No synthetic traffic, actor state or save schema changes.
#[cfg(not(target_arch = "wasm32"))]
pub fn enabled() -> bool {
    use std::sync::OnceLock;
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("CITYBOUND_TRAFFIC_DEMAND_TRACE").map(|v| v == "1").unwrap_or(false))
}
#[cfg(target_arch = "wasm32")]
pub fn enabled() -> bool { false }
