//! The table of the game's functions the simulation calls (ee_sim::host::GameHost), registered at startup.

use std::ffi::c_void;

use ee_sim::host::GameHost;

/// The table (crates/ee_sim/src/host.rs).
pub(crate) static GAME_HOST: GameHost = GameHost {
    ee_ai_next_host: crate::ai_host::ee_ai_next_host,
    ee_ai_units_host_cpp: crate::ai_host::ee_ai_units_host_cpp,
    ee_astar_cm_unit_host: crate::continent_host::ee_astar_cm_unit_host,
    ee_path_after_load: crate::path_host::ee_path_after_load,
    ee_path_after_load_last: crate::path_host::ee_path_after_load_last,
    ee_cp_animal_host: crate::gamecpp::player_hosts::hosts::ee_cp_animal_host,
    ee_media_load: crate::preload_media::ee_media_load,
    ee_cp_player_host: crate::gamecpp::player_hosts::hosts::ee_cp_player_host,
    ee_cp_engine_sees_all: crate::ai_host::ee_cp_engine_sees_all,
    ee_cp_engine_fills_garrison: crate::ai_host::ee_cp_engine_fills_garrison,
    ee_gamecpp_wonder_enough: crate::civilization::ee_gamecpp_wonder_enough,
    ee_gamecpp_tech_obj_obsolete: crate::tech_tree::objects::ee_gamecpp_tech_obj_obsolete,
    ee_gamecpp_tech_obj_get: crate::tech_tree::objects::ee_gamecpp_tech_obj_get,
    ee_screens_civm_has_power: crate::screens::civ_manager_ffi::ee_screens_civm_has_power,
    ee_screens_ae_radius: crate::screens::area_effect_ffi::ee_screens_ae_radius,
    ee_screens_ae_recount: crate::screens::area_effect_ffi::ee_screens_ae_recount,
    ee_screens_ae_level: crate::screens::area_effect_ffi::ee_screens_ae_level,
    ee_gamecpp_tech_tree_player: crate::tech_tree::host::ee_gamecpp_tech_tree_player,
    ee_screens_aem_has_area_effect: crate::screens::civ_whole_ffi::ee_screens_aem_has_area_effect,
    ee_screens_aem_template_radius: crate::screens::civ_whole_ffi::ee_screens_aem_template_radius,
    ee_scenariocpp_entry: crate::gamecpp::scenario_host::entry,
    ee_scenariocpp_host_read: crate::gamecpp::scenario_host::host_read,
    ee_scenariocpp_host_players: crate::gamecpp::scenario_host::host_players,
    ee_scenariocpp_host_write: crate::gamecpp::scenario_host::host_write,
    ee_scenariocpp_host_tiles: crate::gamecpp::scenario_host::host_tiles,
    ee_scenariocpp_host_world: crate::gamecpp::scenario_host::host_world,
    ee_scenariocpp_world_cu: crate::gamecpp::scenario_host::world_cu,
    ee_scenariocpp_world_class: crate::gamecpp::scenario_host::world_class,
    ee_scenariocpp_world_read: crate::gamecpp::scenario_host::world_read,
    ee_scenariocpp_world_y: crate::gamecpp::scenario_host::world_y,
    ee_scenariocpp_world_object: crate::gamecpp::scenario_host::world_object,
    ee_scenariocpp_world_create: crate::gamecpp::scenario_host::world_create,
    ee_scenariocpp_world_atom: crate::gamecpp::scenario_host::world_atom,
    ee_scenariocpp_host_object: crate::gamecpp::scenario_host::host_object,
    ee_scenariocpp_stream_io: crate::gamecpp::scenario_host::stream_io,
    ee_scenariocpp_list_op: crate::gamecpp::scenario_host::list_op,
    ee_scenariocpp_round_op: crate::gamecpp::scenario_host::round_op,
    ee_scenariocpp_text_op: crate::gamecpp::scenario_host::text_op,
    ee_screenscpp_aec_media_at: crate::screens::ae_direct::ee_screenscpp_aec_media_at,
    ee_screenscpp_civh_variant_factor: crate::screens::civ_direct2::ee_screenscpp_civh_variant_factor,
    ee_screenscpp_civl_open: crate::screens::civ_direct2::ee_screenscpp_civl_open,
    ee_screenscpp_civl_length: crate::screens::civ_direct2::ee_screenscpp_civl_length,
    ee_gamecpp_tech_node_set_button: crate::tech_tree::load::ee_gamecpp_tech_node_set_button,
    ee_screens_ui_post: ui_post,
    ee_units_upgrade_call: crate::gamecpp::unit_class_host::upgrade_call,
    ee_scenariocpp_capture: crate::gamecpp::scenario_host::capture,
    ee_scenariocpp_capture_f: crate::gamecpp::scenario_host::capture_f,
    ee_contagion_world: crate::gamecpp::calamity_io::world::ee_contagion_world,
    ee_units_cls_cond_host: crate::gamecpp::unit_ai_host::cls_cond_host,
    ee_units_dm_host: crate::gamecpp::unit_complex_host::dm_host,
    ee_units_dop_host: crate::gamecpp::unit_ai_host::dop_host,
    ee_units_eu_host: crate::gamecpp::unit_complex_host::eu_host,
    ee_units_game_over_host: crate::gamecpp::app_direct_ops::ee_units_game_over_host,
    ee_units_ghost_host: crate::gamecpp::unit_ai_host::ghost_host,
    ee_units_group_host: crate::gamecpp::unit_ai_host::group_host,
    ee_units_map_mesh_q: crate::gamecpp::unit_map::ee_units_map_mesh_q,
    ee_units_map_mesh_z: crate::gamecpp::unit_map::ee_units_map_mesh_z,
    ee_units_map_ground_point: crate::gamecpp::unit_map::ee_units_map_ground_point,
    ee_units_map_closest_tile: crate::gamecpp::unit_map::ee_units_map_closest_tile,
    ee_units_g_calamity_active: crate::gamecpp::unit_map::ee_units_g_calamity_active,
    ee_units_g_calamity_class: crate::gamecpp::unit_map::ee_units_g_calamity_class,
    ee_units_g_calamity_media: crate::gamecpp::unit_map::ee_units_g_calamity_media,
    ee_units_g_calamity_create: crate::gamecpp::unit_map::ee_units_g_calamity_create,
    ee_gamecpp_calamity_class_place: crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_place,
    ee_gamecpp_play_for_local: crate::gamecpp::utilities::ee_gamecpp_play_for_local,
    ee_gamecpp_civ_add_upgrades: crate::civilization::ee_gamecpp_civ_add_upgrades,
    ee_gamecpp_tech_obj_cost: crate::tech_tree::objects::ee_gamecpp_tech_obj_cost,
    ee_rts_player_unit: crate::rts::units::ffi::ee_rts_player_unit,
    ee_units_g_in_storm: crate::gamecpp::unit_map::ee_units_g_in_storm,
    ee_gamecpp_fx_place_impact_decal: crate::gamecpp::effect_host::ee_gamecpp_fx_place_impact_decal,
    ee_gamecpp_fx_place_track_decal: crate::gamecpp::effect_host::ee_gamecpp_fx_place_track_decal,
    ee_gamecpp_mx_sight: crate::gamecpp::map_more::ee_gamecpp_mx_sight,
    ee_units_map_mesh_handle: crate::gamecpp::unit_map::ee_units_map_mesh_handle,
    ee_units_mesh_handle_z: crate::gamecpp::unit_map::ee_units_mesh_handle_z,
    ee_gamecpp_map_raised_corners: crate::gamecpp::map_more::ee_gamecpp_map_raised_corners,
    ee_gamecpp_map_tile_flat: crate::gamecpp::map_more::ee_gamecpp_map_tile_flat,
    ee_gamecpp_map_terrain_pitch: crate::gamecpp::map::ee_gamecpp_map_terrain_pitch,
    ee_gamecpp_map_terrain_roll: crate::gamecpp::map::ee_gamecpp_map_terrain_roll,
    ee_gamecpp_map_tile_location: crate::gamecpp::map::ee_gamecpp_map_tile_location,
    ee_gamecpp_map_clear_runs: crate::gamecpp::map::ee_gamecpp_map_clear_runs,
    ee_gamecpp_map_area_outlines: crate::gamecpp::map::ee_gamecpp_map_area_outlines,
    ee_screens_ae_dereference: crate::screens::area_effect_ffi::ee_screens_ae_dereference,
    ee_screens_ael_add: crate::screens::area_effect_ffi::ee_screens_ael_add,
    ee_screens_ael_clear: crate::screens::area_effect_ffi::ee_screens_ael_clear,
    ee_screens_ael_assign: crate::screens::area_effect_ffi::ee_screens_ael_assign,
    ee_screens_ae_checksum: crate::screens::area_effect_ffi::ee_screens_ae_checksum,
    ee_screens_ae_dump: crate::screens::area_effect_ffi::ee_screens_ae_dump,
    ee_screens_ae_removed_from: crate::screens::area_effect_ffi::ee_screens_ae_removed_from,
    ee_screens_ael_keep_strongest: crate::screens::area_effect_ffi::ee_screens_ael_keep_strongest,
    ee_gamecpp_world_activate: crate::gamecpp::world::ee_gamecpp_world_activate,
    ee_gamecpp_world_deactivate: crate::gamecpp::world::ee_gamecpp_world_deactivate,
    ee_gamecpp_world_resort: crate::gamecpp::world::ee_gamecpp_world_resort,
    ee_gamecpp_world_clear_ghosts: crate::gamecpp::world::ee_gamecpp_world_clear_ghosts,
    ee_gamecpp_state_doppelganger_push: crate::gamecpp::state::ee_gamecpp_state_doppelganger_push,
    ee_gamecpp_tile_remove_image: crate::gamecpp::tile::ee_gamecpp_tile_remove_image,
    ee_gamecpp_find_loaded_ghost_unit: crate::gamecpp::persist_world::ee_gamecpp_find_loaded_ghost_unit,
    ee_physics_unit_swap_kind: crate::physics::ee_physics_unit_swap_kind,
    ee_app_camera_unit: crate::app::camera_ffi::ee_app_camera_unit,
    ee_rts_unit_invalidate: crate::rts::units::ffi::ee_rts_unit_invalidate,
    ee_rts_player_kill_unit: crate::rts::units::ffi::ee_rts_player_kill_unit,
    ee_gamecpp_world_resource_users: crate::gamecpp::world::ee_gamecpp_world_resource_users,
    ee_gamecpp_minimap_move_unit: crate::gamecpp::minimap::ee_gamecpp_minimap_move_unit,
    ee_gamecpp_minimap_count_cell: crate::gamecpp::minimap::ee_gamecpp_minimap_count_cell,
    ee_screens_ael_apply_modifiers: crate::screens::civ_whole_ffi::ee_screens_ael_apply_modifiers,
    ee_screens_aem_create: crate::screens::area_effect_ffi::ee_screens_aem_create,
    ee_screenscpp_camera_clear_unit_a: crate::gamecpp::camera_io::ee_screenscpp_camera_clear_unit_a,
    ee_screenscpp_camera_clear_unit_b: crate::gamecpp::camera_io::ee_screenscpp_camera_clear_unit_b,
    ee_gamecpp_minimap_doppelganger: crate::gamecpp::minimap::ee_gamecpp_minimap_doppelganger,
    ee_screens_ui_post_icon_bar_once: ui_post_icon_bar_once,
    ee_screens_ael_mark_dirty: crate::screens::civ_whole_ffi::ee_screens_ael_mark_dirty,
    ee_rts_player_pending_unit: crate::rts::units::ffi::ee_rts_player_pending_unit,
    ee_physics_queue_unit_swap: crate::physics::ee_physics_queue_unit_swap,
    ee_rts_world_flush_queued_placements: world_flush_queued_placements,
    ee_rts_world_unit: world_unit,
    ee_rts_eeplayer_add_pending_units: crate::rts::units::ffi::ee_rts_eeplayer_add_pending_units,
    ee_gamecpp_tech_obj_unit_class: crate::tech_tree::objects::ee_gamecpp_tech_obj_unit_class,
    ee_ge_pm_set_model: ee_render::ge::modobj::ee_ge_pm_set_model,
    ee_rts_minimap_ping: minimap_ping,
    ee_screens_aem_find: crate::screens::civ_whole_ffi::ee_screens_aem_find,
    ee_units_snd_get: crate::gamecpp::unit_media::ee_units_snd_get,
    ee_units_snd_media: crate::gamecpp::unit_media::ee_units_snd_media,
    ee_units_snd_play: crate::gamecpp::unit_media::ee_units_snd_play,
    ee_units_snd_volume: crate::gamecpp::unit_media::ee_units_snd_volume,
    ee_units_snd_play_sample: crate::gamecpp::unit_media::ee_units_snd_play_sample,
    ee_units_snd_play_node: crate::gamecpp::unit_media::ee_units_snd_play_node,
    ee_units_snd_node_op: crate::gamecpp::unit_media::ee_units_snd_node_op,
    ee_units_fx_media: crate::gamecpp::unit_media::ee_units_fx_media,
    ee_units_media_get: crate::gamecpp::unit_media::ee_units_media_get,
    ee_units_media_load: crate::gamecpp::unit_media::ee_units_media_load,
    ee_units_btn_get: crate::gamecpp::unit_media::ee_units_btn_get,
    ee_units_btn_acquire: crate::gamecpp::unit_media::ee_units_btn_acquire,
    ee_gfx_orbital_update: ee_render::gfx::effect_orbit::ee_gfx_orbital_update,
    ee_units_gobj_model: crate::gamecpp::unit_gfx::ee_units_gobj_model,
    ee_units_gobj_main_model: crate::gamecpp::unit_gfx::ee_units_gobj_main_model,
    ee_units_gobj_sound: crate::gamecpp::unit_gfx::ee_units_gobj_sound,
    ee_units_gobj_tag_points: crate::gamecpp::unit_gfx::ee_units_gobj_tag_points,
    ee_units_gobj_find_tags: crate::gamecpp::unit_gfx::ee_units_gobj_find_tags,
    ee_units_tag_op: crate::gamecpp::unit_gfx::ee_units_tag_op,
    ee_units_gobj_vec_len: crate::gamecpp::unit_gfx::ee_units_gobj_vec_len,
    ee_units_gemod_parent: crate::gamecpp::unit_gfx::ee_units_gemod_parent,
    ee_units_gemod_frame_count: crate::gamecpp::unit_gfx::ee_units_gemod_frame_count,
    ee_gfx_tag_point: tag_point,
    ee_gfx_tag_offset: tag_offset,
    ee_gfx_tags_scale: ee_render::gfx::tags::ee_gfx_tags_scale,
    ee_preload_find_turret_part: crate::preload_media::ee_preload_find_turret_part,
    ee_units_order_log_host: crate::game_log::ee_units_order_log_host,
    ee_units_player_body_host: crate::gamecpp::player_hosts::hosts::ee_units_player_body_host,
    ee_game_log_income: crate::game_log::ee_game_log_income,
    ee_gamecpp_civ_reapply: crate::civilization::ee_gamecpp_civ_reapply,
    ee_rts_player_repair_pointers: crate::rts::units::ffi::ee_rts_player_repair_pointers,
    ee_screens_cb_set_blinking: crate::screens::civ_whole_ffi::ee_screens_cb_set_blinking,
    ee_gamecpp_db_button_release: crate::gamecpp::db_media::ee_gamecpp_db_button_release,
    ee_gamecpp_db_button_acquire: crate::gamecpp::db_media::ee_gamecpp_db_button_acquire,
    ee_rts_player_checksum: crate::rts::units::ffi::ee_rts_player_checksum,
    ee_rts_player_add_unit: crate::rts::units::ffi::ee_rts_player_add_unit,
    ee_game_log_unit_lost: crate::game_log::ee_game_log_unit_lost,
    ee_gamecpp_civ_load: crate::civilization::ee_gamecpp_civ_load,
    ee_gamecpp_civ_save: crate::civilization::ee_gamecpp_civ_save,
    EEPlayerUnitOperation: crate::gamecpp::player_hosts::hosts::EEPlayerUnitOperation,
    ee_rts_player_save_units: crate::rts::units::ffi::ee_rts_player_save_units,
    ee_screens_ui_in_scenario_editor: crate::screens::ui_objects::ee_screens_ui_in_scenario_editor,
    ee_units_pm_host_collision: crate::gamecpp::pm_host::ee_units_pm_host_collision,
    ee_units_pm_host_is_edge_tile: crate::gamecpp::pm_host::ee_units_pm_host_is_edge_tile,
    ee_units_pm_host_ground_point: crate::gamecpp::pm_host::ee_units_pm_host_ground_point,
    ee_units_pm_host_terrain_tilt: crate::gamecpp::pm_host::ee_units_pm_host_terrain_tilt,
    ee_units_pm_host_carrier: crate::gamecpp::pm_host::ee_units_pm_host_carrier,
    ee_units_pm_host_edge_plane: crate::gamecpp::pm_host::ee_units_pm_host_edge_plane,
    ee_units_pm_host_mesh: crate::gamecpp::pm_host::ee_units_pm_host_mesh,
    ee_units_pm_host_effect: crate::gamecpp::pm_host::ee_units_pm_host_effect,
    ee_gamecpp_map_place_on_ground: crate::gamecpp::map::ee_gamecpp_map_place_on_ground,
    ee_gamecpp_tech_obj_media: crate::tech_tree::objects::ee_gamecpp_tech_obj_media,
    ee_gamecpp_tech_obj_build_time: crate::tech_tree::objects::ee_gamecpp_tech_obj_build_time,
    ee_app_sight_open_tile: crate::sight_capture::ee_app_sight_open_tile,
    ee_app_sight_open_circle: crate::sight_capture::ee_app_sight_open_circle,
    ee_app_sight_close: crate::sight_capture::ee_app_sight_close,
    ee_rts_player_remove_killed_units: crate::rts::units::ffi::ee_rts_player_remove_killed_units,
    ee_rts_world_add_unit_entry: world_add_unit_entry,
    ee_units_uh_host: crate::gamecpp::unit_ai_host::uh_host,
    ee_ge_t_save: ee_render::geval::values::ee_ge_t_save,
    ee_ge_t_load: ee_render::geval::values::ee_ge_t_load,
    ee_ge_3d_point_save: ee_render::geval::values::ee_ge_3d_point_save,
    ee_ge_3d_point_load: ee_render::geval::values::ee_ge_3d_point_load,
    ee_ge_orientation_save: ee_render::geval::values::ee_ge_orientation_save,
    ee_ge_orientation_load: ee_render::geval::values::ee_ge_orientation_load,
    ee_units_upgrade_host: crate::gamecpp::unit_ai_host::upgrade_host,
    ee_screens_aem_template_media: crate::screens::area_effect_ffi::ee_screens_aem_template_media,
    ee_units_uu_host_tiles_new: crate::gamecpp::app_direct_ops::ee_units_uu_host_tiles_new,
    ee_units_uu_host_tiles_delete: crate::gamecpp::app_direct_ops::ee_units_uu_host_tiles_delete,
    ee_units_uu_host_units_new: crate::gamecpp::app_direct_ops::ee_units_uu_host_units_new,
    ee_units_uu_host_units_delete: crate::gamecpp::app_direct_ops::ee_units_uu_host_units_delete,
    ee_units_uu_host_units_len: crate::gamecpp::unit_ai_host::uu_host_units_len,
    ee_units_uu_host_units_get: crate::gamecpp::unit_ai_host::uu_host_units_get,
    ee_units_uu_host_units_set: crate::gamecpp::app_direct_ops::ee_units_uu_host_units_set,
    ee_units_uu_host_world: crate::gamecpp::unit_ai_host::uu_host_world,
    ee_units_cgq_intersects: crate::gamecpp::app_direct_ops::ee_units_cgq_intersects,
    ee_units_cu_host: crate::gamecpp::unit_complex_host::cu_host,
    ee_gamecpp_calamity_class_can_cast: crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_can_cast,
    ee_gamecpp_calamity_class_random_location:
        crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_random_location,
    ee_units_uu_host_sound_view: crate::gamecpp::unit_ai_host::uu_host_sound_view,
    ee_units_gobj_point: crate::gamecpp::unit_gfx::ee_units_gobj_point,
    ee_units_gobj_turret_part: crate::gamecpp::unit_gfx::ee_units_gobj_turret_part,
    ee_units_gemod_box_top: crate::gamecpp::unit_gfx::ee_units_gemod_box_top,
    ee_units_gemod_box_transform_top_z: crate::gamecpp::unit_gfx::ee_units_gemod_box_transform_top_z,
    ee_units_gemod_internal_transform: crate::gamecpp::unit_gfx::ee_units_gemod_internal_transform,
    ee_units_gemod_tag_point: crate::gamecpp::unit_gfx::ee_units_gemod_tag_point,
    ee_ge_color_load: ee_render::geval::values::ee_ge_color_load,
    ee_ge_color_save: ee_render::geval::values::ee_ge_color_save,
    ee_units_uc_host: crate::gamecpp::unit_class_host::uc_host,
    ee_units_ub_host: crate::gamecpp::unit_ai_host::ub_host,
    ee_units_uu_host_tiles_set: crate::gamecpp::app_direct_ops::ee_units_uu_host_tiles_set,
    g_free_camera: || crate::gamecpp::globals::gFreeCamera.as_ptr(),
    g_sight_updates_enabled: || crate::gamecpp::globals::gSightUpdatesEnabled.as_ptr(),
    g_ghost_units_changed: || crate::gamecpp::globals::gGhostUnitsChanged.as_ptr(),
    g_camera_following: || crate::gamecpp::globals::gCameraFollowing.as_ptr(),
    g_mini_map: || crate::gamecpp::globals::gMiniMap.as_ptr(),
    g_data_preloading: || crate::gamecpp::globals::gDataPreLoading.as_ptr(),
    g_user_interface: || crate::gamecpp::globals::gUserInterface.as_ptr(),
    g_ae_manager: || crate::gamecpp::global_objects::gAEManager.as_mut_ptr().cast(),
    g_ai_region_size: || crate::gamecpp::global_objects::gEEAIRegionSize.0.cast_const().cast(),
};

/// The unit store's bridges of the combat reads (ee_sim combat store.rs).
static COMBAT_STORE: ee_sim::combat::store::StoreHost = ee_sim::combat::store::StoreHost {
    unit_of: crate::ee_combat_store_unit_of,
    player_of: crate::ee_combat_store_player_of,
    stats_of: crate::ee_combat_store_stats_of,
};

/// Registers the tables with the simulation (before any simulation call).
pub fn register() {
    ee_sim::host::register(&GAME_HOST);
    ee_sim::combat::store::register(&COMBAT_STORE);
}

// The functions whose records the simulation cannot name (the user interface's, the minimap's, the renderer's tag
// point): the same call with the pointers cast to them.

fn ui_post(message: u32, p1: *mut c_void, p2: *mut c_void) -> i32 {
    let rec = crate::gamecpp::globals::get!(gUserInterface);
    // SAFETY: global `gUserInterface`
    unsafe { crate::screens::ui_objects_ffi::ee_screens_ui_post(rec.cast(), message, p1, p2) }
}

fn ui_post_icon_bar_once() {
    let rec = crate::gamecpp::globals::get!(gUserInterface);
    // SAFETY: global `gUserInterface` (null-checked by callee)
    unsafe { crate::screens::ui_objects_ffi::ee_screens_ui_post_icon_bar_once(rec.cast()) }
}

fn minimap_ping(point: &[f32; 2]) {
    let map = crate::gamecpp::globals::get!(gMiniMap);
    // SAFETY: global `gMiniMap`
    unsafe { crate::rts::minimap::ffi::ee_rts_minimap_ping(map.cast(), point.as_ptr().cast()) }
}

fn world_flush_queued_placements() {
    crate::rts::world::ffi::ee_rts_world_flush_queued_placements(crate::gamecpp::records::g_world() as *mut c_void)
}

fn world_unit(id: u32) -> *mut c_void {
    crate::rts::world::g_world_unit(id) as *mut c_void
}

fn world_add_unit_entry(unit: u64, after: u64) {
    crate::rts::world::add_unit_entry(&mut ee_base::shim::ShimFfi, 0, unit as usize, after as usize)
}

unsafe fn tag_point(tag: *const c_void, frame: u32, t: *const [[f32; 4]; 4], part: *const f32, out: *mut [f32; 3]) {
    ee_render::gfx::tags::ee_gfx_tag_point(tag.cast(), frame, t.cast(), part.cast(), out.cast())
}

unsafe fn tag_offset(tag: *const c_void, frame: u32, part: *const f32, out: *mut [f32; 3]) {
    ee_render::gfx::tags::ee_gfx_tag_offset(tag.cast(), frame, part.cast(), out.cast())
}
