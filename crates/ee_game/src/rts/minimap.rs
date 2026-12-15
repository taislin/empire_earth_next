//! The renderer and simulation both use the current world's CPU minimap.

pub use ee_sim::app::minimap_state::EeRtsMiniMapFields;

#[cfg(not(test))]
pub(crate) fn install(minimap: &ee_sim::app::minimap_state::MiniMap) {
    minimap.install();
}

pub(crate) fn remove(minimap: &ee_sim::app::minimap_state::MiniMap) {
    minimap.remove();
}

pub(crate) fn installed() -> bool {
    crate::sim_world::shared().minimap.installed()
}

/// Retain the map's own camera and recording throughout a redraw, including its tile callbacks.
pub(crate) fn with_map_mut<R>(
    visit: impl FnOnce(&mut EeRtsMiniMapFields, &ee_sim::world::game_hooks::SharedWorld) -> R,
) -> Option<R> {
    let shared = crate::sim_world::shared();
    shared.minimap.visit(|map| visit(map, &shared))
}
pub(crate) fn with_map<R>(read: impl FnOnce(&EeRtsMiniMapFields) -> R) -> Option<R> {
    with_map_mut(|map, _| read(map))
}
