//! Game-owned lookups required by the path manager.

#[cfg(not(test))]
pub(crate) fn services() -> ee_sim::astar::pm::PathServices {
    ee_sim::astar::pm::PathServices {
        lookup_unit: |id| crate::rts::world::g_world_unit(id) as u64,
        closest_tile: |map, point| crate::gamecpp::rast::terrain_of(map as usize).closest_tile_to_point(point),
    }
}

/// The loaded game's fix-ups (pm.rs, request.rs): run at its first tick (`EEAfterLoad`), and after every owner's
/// own (`EEAfterLoadLast`).
pub fn ee_path_after_load(fixup: fn()) {
    crate::physics::after_load_rust(Box::new(fixup));
}

pub fn ee_path_after_load_last(fixup: fn()) {
    crate::physics::after_load_rust_last(Box::new(fixup));
}
