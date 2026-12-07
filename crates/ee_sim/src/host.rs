//! The game's functions the simulation calls: a table ee_game fills and registers at startup (`register`), in
//! place of the link-time imports of ee_game's symbols this crate had. A simulation call before the registration
//! panics: a missing function is a compile error in the table's literal (crates/ee_game/src/sim_host.rs), never an
//! unresolved symbol.
//!
//! All entries use the Rust ABI; entries taking safe Rust types are safe `fn`s, while entries accepting raw
//! pointers that they dereference retain their safety preconditions.

#![allow(clippy::type_complexity)]

use std::ffi::{c_void, CStr};
use std::sync::OnceLock;

#[cfg(not(test))]
use crate::cp::place_game::{EeCpPlaceCtx, EeCpPlaceIo};
use crate::records::EeAreaEffectList;
use crate::scenario::entry::{EeScenarioEntryIo, EeScenarioStreamIo};
use crate::scenario::host::EeScenarioTiles;
use crate::tech::area_effect::EeCxxAreaEffect;
#[cfg(not(test))]
use crate::units::group_host::EeUnitsGroupIo;
use ee_base::math::types::{Ge3DPoint, GeOrientation, GeTransformation};

/// The game's functions (each field names the symbol it replaced).
pub struct GameHost {
    pub ee_ai_next_host: unsafe fn(i32, *mut c_void, i64, i64, i64, *mut c_void) -> i64,
    /// The operations on the game's objects (EECPNextUnits.cpp).
    pub ee_ai_units_host_cpp: unsafe fn(i32, *mut c_void, i64, i64, i64, *mut c_void) -> i64,
    /// 0: the terrain mesh's `GetIsSpaceMap()`; 1: complex unit `unit`'s `mPlanetID`, given its land continent
    /// (`EEGetLandContinentOf`, with the original's trace) when 0 (EEAIContinentManager.cpp)
    pub ee_astar_cm_unit_host: fn(i32, u64) -> u32,
    /// `EEAfterLoad(fixup)` (ee_game path_host.rs).
    pub ee_path_after_load: fn(extern "C" fn()),
    /// `EEAfterLoadLast(f)` (ee_game path_host.rs)
    pub ee_path_after_load_last: fn(extern "C" fn()),
    /// The animal table's reads (EEPlayer.cpp; `EEAnimal::sTable` is C++): `EE_CP_ANIMAL_*` of `v`.
    pub ee_cp_animal_host: fn(i32, u64) -> u64,
    /// `EEMedia::LoadMedia()` / `UnloadMedia()` (ee_game preload_media.rs: its header declares it)
    pub ee_media_load: unsafe fn(*mut std::ffi::c_void, bool) -> i32,
    /// The operations whose callee is still C++ (EEPlayer.cpp; the player's, the placement's and the centres' left)
    #[cfg(not(test))]
    pub ee_cp_player_host: fn(&EeCpPlaceCtx, i32, u64, u64, &mut EeCpPlaceIo) -> i64,
    pub ee_cp_engine_sees_all: fn(*mut c_void) -> bool,
    pub ee_cp_engine_fills_garrison: fn(*mut c_void) -> bool,
    pub ee_gamecpp_wonder_enough: fn(usize) -> bool,
    pub ee_gamecpp_tech_obj_obsolete: fn(*mut c_void) -> bool,
    pub ee_gamecpp_tech_obj_get: fn(*mut c_void, i32) -> *mut c_void,
    pub ee_screens_civm_has_power: fn(usize, i32) -> bool,
    pub ee_screens_ae_radius: fn(usize) -> f32,
    pub ee_screens_ae_recount: fn(usize, f32),
    pub ee_screens_ae_level: fn(usize) -> i64,
    pub ee_gamecpp_tech_tree_player: fn(*mut c_void) -> *mut c_void,
    pub ee_screens_aem_has_area_effect: fn(i32, i32, i32, i32) -> bool,
    pub ee_screens_aem_template_radius: fn(u32) -> f32,
    pub ee_scenariocpp_entry: fn(u32, u64, i64, EeScenarioEntryIo<'_>) -> i64,
    pub ee_scenariocpp_host_read: fn(u32, i32, i32, i32, i32) -> i64,
    pub ee_scenariocpp_host_players: fn(i32, bool, i32, Option<&[i32]>, u32),
    pub ee_scenariocpp_host_write: fn(u32, i32, i64, i64, i64),
    pub ee_scenariocpp_host_tiles: fn(u32, i32, i32, i32, &mut EeScenarioTiles),
    pub ee_scenariocpp_host_world: fn(&mut crate::scenario::run_state::EeScenarioRun, u32, &[i64; 6]) -> i64,
    pub ee_scenariocpp_world_cu: fn(u64, u32, &[i64; 6]) -> i64,
    pub ee_scenariocpp_world_class: fn(u32, &[i64; 6]) -> i64,
    pub ee_scenariocpp_world_read: fn(u32, &[i64; 6]) -> i64,
    pub ee_scenariocpp_world_y: fn(
        crate::scenario::entry::EeScenarioYCtx<'_>,
        u32,
        &[i64; 6],
        Option<&mut crate::scenario::elements::EESMDialogMessage>,
    ) -> i64,
    pub ee_scenariocpp_world_object: fn(Option<&crate::scenario::elements::EESMCondition>, u32, &[i64; 6]) -> i64,
    pub ee_scenariocpp_world_create: fn(&mut crate::scenario::run_state::EeScenarioRun, u32, &[i64; 6]) -> i64,
    pub ee_scenariocpp_world_atom: fn(&mut crate::scenario::run_state::EeScenarioRun, u32, &[i64; 6]) -> i64,
    pub ee_scenariocpp_host_object: fn(i32) -> *const crate::scenario::fields::EeScenarioObjectFields,
    pub ee_scenariocpp_stream_io: fn(u64, EeScenarioStreamIo<'_>) -> i32,
    pub ee_scenariocpp_list_op: fn(u32, u32, usize) -> *mut c_void,
    pub ee_scenariocpp_round_op: fn(u32, i64, i64, f32, Option<&crate::scenario::elements::EESMDialogMessage>) -> i64,
    pub ee_scenariocpp_text_op: fn(u64, u32, i32, &CStr, &CStr, &mut Vec<u8>) -> bool,
    pub ee_screenscpp_aec_media_at: fn(u64) -> usize,
    pub ee_screenscpp_civh_variant_factor: fn(i64) -> f32,
    pub ee_screenscpp_civl_open: fn(usize) -> i32,
    pub ee_screenscpp_civl_length: fn(usize, *mut u32) -> i32,
    pub ee_gamecpp_tech_node_set_button: fn(*mut c_void, u32),
    pub ee_screens_ui_post: fn(u32, *mut c_void, *mut c_void) -> i32,
    pub ee_units_upgrade_call: unsafe fn(i32, *mut c_void, i32, *mut c_void) -> u64,
    /// One read (`EE_SCENARIO_CAP_*`; EEScenarioCapture.cpp).
    pub ee_scenariocpp_capture: fn(u32, u64, i64, i64) -> i64,
    /// One float read.
    pub ee_scenariocpp_capture_f: fn(u32) -> f64,
    pub ee_contagion_world: fn(u32, u64, u64, u64, f32, crate::tech::contagion_store::EeContagionWorldIo<'_>) -> i64,
    pub ee_units_cls_cond_host: fn(i32, u64, u64, i64, i64) -> i64,
    pub ee_units_dm_host: fn(i32, u64, i64, i64) -> i64,
    pub ee_units_dop_host: fn(i32, u64, u64, i64, i64) -> i64,
    /// (eu_more.rs's statements too: units round 14 merged `ee_units_eum_host` into it)
    pub ee_units_eu_host: unsafe fn(i32, *mut c_void) -> i64,
    pub ee_units_game_over_host: fn(i32, i64, i64) -> i64,
    pub ee_units_ghost_host: unsafe fn(i32, *mut c_void, u64, i64, i64) -> i64,
    #[cfg(not(test))]
    pub ee_units_group_host: fn(i32, u64, u64, i64, i64, Option<&mut EeUnitsGroupIo>) -> i64,
    /// The maps' and terrain meshes' questions (ee_game gamecpp unit_map.rs; `map` 0: the world's)
    pub ee_units_map_mesh_q: fn(u64, u32, u32, u32) -> i64,
    pub ee_units_map_mesh_z: fn(u64, f32, f32) -> f32,
    pub ee_units_map_ground_point: fn(u64, [f32; 3]) -> [f32; 3],
    pub ee_units_map_closest_tile: fn(u64, [f32; 3]) -> (u64, i32, i32),
    /// The calamity manager's and the weather's answers (ee_game gamecpp unit_map.rs)
    pub ee_units_g_calamity_active: fn(i32) -> bool,
    pub ee_units_g_calamity_class: fn(u32) -> *mut c_void,
    pub ee_units_g_calamity_media: fn(*mut c_void, u32, bool),
    pub ee_units_g_calamity_create: fn(i32, u32, u32, u32, i32, i32, u32) -> bool,
    pub ee_gamecpp_calamity_class_place: fn(*mut c_void, *mut c_void, u32, u32),
    pub ee_gamecpp_play_for_local: fn(*mut c_void, *mut c_void) -> u32,
    pub ee_gamecpp_civ_add_upgrades: fn(*mut c_void, *const u32, usize, i32, bool),
    pub ee_gamecpp_tech_obj_cost: fn(*mut c_void, i32, i32, f32) -> i32,
    pub ee_rts_player_unit: fn(*mut c_void, u32) -> *mut c_void,
    pub ee_units_g_in_storm: fn(i32, i32) -> bool,
    /// The decals (gamecpp effect_host.rs), the map's sight (map_more.rs)
    pub ee_gamecpp_fx_place_impact_decal: fn(*mut c_void, *const Ge3DPoint),
    pub ee_gamecpp_fx_place_track_decal: fn(*mut c_void),
    pub ee_gamecpp_mx_sight: fn(*mut c_void, *mut c_void, f32, f32, f32, bool, bool),
    pub ee_units_map_mesh_handle: fn(u64) -> u64,
    pub ee_units_mesh_handle_z: fn(u64, u32, u32, bool, f32) -> f32,
    pub ee_gamecpp_map_raised_corners: fn(*mut c_void, u32, u32) -> i32,
    pub ee_gamecpp_map_tile_flat: fn(*mut c_void, u32, u32) -> bool,
    pub ee_gamecpp_map_terrain_pitch: fn(*mut c_void, *const GeTransformation) -> f32,
    pub ee_gamecpp_map_terrain_roll: fn(*mut c_void, *const GeTransformation) -> f32,
    pub ee_gamecpp_map_tile_location: fn(*mut c_void, i32, i32, *mut Ge3DPoint) -> bool,
    pub ee_gamecpp_map_clear_runs: fn(*mut c_void),
    pub ee_gamecpp_map_area_outlines: fn(&[[i32; 4]], &[u16]),
    pub ee_screens_ae_dereference: fn(*mut EeCxxAreaEffect),
    pub ee_screens_ael_add: fn(*mut EeAreaEffectList, *mut EeCxxAreaEffect),
    pub ee_screens_ael_clear: fn(*mut EeAreaEffectList),
    pub ee_screens_ael_assign: fn(*mut EeAreaEffectList, *const EeAreaEffectList),
    pub ee_screens_ae_checksum: fn(*mut EeCxxAreaEffect) -> i32,
    pub ee_screens_ae_dump: unsafe fn(*mut EeCxxAreaEffect, *mut c_void),
    pub ee_screens_ae_removed_from: fn(usize, usize),
    pub ee_screens_ael_keep_strongest: fn(usize),
    /// `EEWorld::ActivateUnit`, `DeactivateUnit`, `ResortUnit` (gamecpp)
    pub ee_gamecpp_world_activate: fn(*mut c_void),
    pub ee_gamecpp_world_deactivate: fn(*mut c_void),
    pub ee_gamecpp_world_resort: fn(*mut c_void),
    pub ee_gamecpp_world_clear_ghosts: fn(*mut c_void),
    pub ee_gamecpp_state_doppelganger_push: fn(*mut c_void),
    pub ee_gamecpp_tile_remove_image: fn(*mut c_void, *mut c_void),
    pub ee_gamecpp_find_loaded_ghost_unit: fn(u32) -> *mut c_void,
    /// `EEPhysics`' unit kind swap (physics.rs)
    pub ee_physics_unit_swap_kind: fn(*mut c_void, *mut c_void) -> i32,
    /// `RTSUnit::Invalidate`, `RTSPlayer::KillUnit` (rts)
    pub ee_app_camera_unit: fn(u32) -> u32,
    pub ee_rts_unit_invalidate: fn(*mut c_void),
    pub ee_rts_player_kill_unit: fn(*mut c_void, *mut c_void, bool),
    /// `EEWorld::ReleaseResourceUser` (delta -1), `AddResourceUser` (+1) (gamecpp world.rs)
    pub ee_gamecpp_world_resource_users: fn(*mut c_void, *mut c_void, i32) -> u32,
    /// the minimap's unit move and sight cell count (gamecpp minimap.rs)
    pub ee_gamecpp_minimap_move_unit: fn(*mut c_void, *mut c_void, i32, i32, i32, i32),
    pub ee_gamecpp_minimap_count_cell: fn(*mut c_void, i32, i32, bool),
    /// the area-effect list's modifiers, a new area effect of the manager (screens)
    pub ee_screens_ael_apply_modifiers: fn(*mut c_void, i32, *const i32, *mut i32, *mut c_void),
    pub ee_screens_aem_create: fn(usize, u64, usize) -> usize,
    /// the camera's units cleared (gamecpp camera_io.rs), a doppelganger's minimap dot (gamecpp minimap.rs)
    pub ee_screenscpp_camera_clear_unit_a: fn(),
    pub ee_screenscpp_camera_clear_unit_b: fn(),
    pub ee_gamecpp_minimap_doppelganger: fn(*mut c_void, *mut c_void, i32, i32, bool, bool),
    /// `gUserInterface`'s once-only icon bar post (screens ui_objects_ffi.rs; its record is the class's only base)
    pub ee_screens_ui_post_icon_bar_once: fn(),
    /// the area-effect list's dirty mark (screens), a player's pending unit (rts units.rs), the physics' unit
    /// swap queue (physics.rs)
    pub ee_screens_ael_mark_dirty: fn(*mut c_void),
    pub ee_rts_player_pending_unit: fn(*mut c_void, u32) -> *mut c_void,
    pub ee_physics_queue_unit_swap: fn(*mut c_void, *mut c_void, *mut c_void),
    /// `gEEAIRegionSize` (a `long&`: the path manager's member, ee_game global_objects.rs)
    /// `RTSWorld::FlushQueuedPlacements` (rts world)
    pub ee_rts_world_flush_queued_placements: fn(),
    pub ee_rts_world_unit: fn(u32) -> *mut c_void,
    pub ee_rts_eeplayer_add_pending_units:
        fn(*mut c_void, &mut crate::units::group_obj::EeUnitsPlayerGroups, bool, bool),
    pub ee_gamecpp_tech_obj_unit_class: fn(*mut c_void, u32) -> i32,
    pub ee_ge_pm_set_model: unsafe fn(*mut *mut c_void, *mut c_void),
    pub ee_rts_minimap_ping: fn(&[f32; 2]),
    pub ee_screens_aem_find: fn(*mut c_void, i32, f32, f32, u32, bool, *mut c_void) -> *mut c_void,
    pub ee_units_snd_get: fn(u32) -> *mut c_void,
    pub ee_units_snd_media: unsafe fn(*mut c_void, bool) -> i32,
    pub ee_units_snd_play: unsafe fn(*mut c_void, f32, f32, f32) -> i32,
    pub ee_units_snd_volume: unsafe fn(*const c_void) -> f32,
    pub ee_units_snd_play_sample: unsafe fn(*const c_void, f32, f32, f32, bool, bool),
    pub ee_units_snd_play_node: unsafe fn(*const c_void, f32, f32, f32) -> *mut c_void,
    pub ee_units_snd_node_op: fn(usize, i32, f32, f32, f32) -> i64,
    pub ee_units_fx_media: unsafe fn(*mut c_void, bool),
    pub ee_units_media_get: fn(u32) -> *mut c_void,
    pub ee_units_media_load: unsafe fn(*mut c_void, bool) -> i32,
    pub ee_units_btn_get: fn(i32) -> *mut c_void,
    pub ee_units_btn_acquire: fn(i32, bool),
    pub ee_gfx_orbital_update: fn(&mut f32, f32, f32),
    pub ee_units_gobj_model: unsafe fn(*const c_void, usize) -> *mut c_void,
    pub ee_units_gobj_main_model: unsafe fn(*const c_void) -> *mut c_void,
    pub ee_units_gobj_sound: unsafe fn(*const c_void, i32, usize) -> *mut c_void,
    pub ee_units_gobj_tag_points: unsafe fn(*const c_void, usize) -> *mut c_void,
    pub ee_units_gobj_find_tags: unsafe fn(*const c_void, usize, i32) -> *mut c_void,
    pub ee_units_tag_op: unsafe fn(i32, *const c_void, usize) -> (*mut c_void, usize),
    pub ee_units_gobj_vec_len: unsafe fn(*const c_void, i32) -> usize,
    pub ee_units_gemod_parent: unsafe fn(*const c_void) -> *mut c_void,
    pub ee_units_gemod_frame_count: unsafe fn(*const c_void) -> u32,
    pub ee_gfx_tag_point: unsafe fn(*const c_void, u32, *const [[f32; 4]; 4], *const f32, *mut [f32; 3]),
    pub ee_gfx_tag_offset: unsafe fn(*const c_void, u32, *const f32, *mut [f32; 3]),
    pub ee_gfx_tags_scale: fn(&mut GeTransformation, f32),
    pub ee_preload_find_turret_part: unsafe fn(*mut c_void, *const c_void, *mut u32) -> i32,
    /// `EECPNextClassName(key)` (`op` 0) or `EECPNextTechName(key)` (1) into `text` -> its length; `EEGameLogLine`
    /// of the NUL-ended `text` (2) (ee_game game_log.rs)
    pub ee_units_order_log_host: fn(u8, i64, &mut [u8]) -> usize,
    pub ee_units_player_body_host: unsafe fn(i32, *mut c_void, u64, i64, i64, *mut c_void) -> i64,
    pub ee_game_log_income: fn(u64, i32, i32),
    pub ee_gamecpp_civ_reapply: fn(*mut c_void, *mut c_void) -> i32,
    pub ee_rts_player_repair_pointers: fn(*mut c_void, u32, u32) -> i32,
    pub ee_screens_cb_set_blinking: fn(bool) -> i32,
    pub ee_gamecpp_db_button_release: fn(*mut c_void) -> i32,
    pub ee_gamecpp_db_button_acquire: fn(*mut c_void) -> i32,
    pub ee_rts_player_checksum: fn(*mut c_void, *mut c_void),
    pub ee_rts_player_add_unit: fn(*mut c_void, *mut c_void, bool),
    pub ee_game_log_unit_lost: fn(u64, u64),
    pub ee_gamecpp_civ_load: fn(*mut c_void, u32, u32, *mut c_void) -> i32,
    pub ee_gamecpp_civ_save: fn(*mut c_void, *mut c_void) -> i32,
    #[allow(non_snake_case)]
    pub EEPlayerUnitOperation:
        unsafe fn(*mut c_void, i32, u32, *mut crate::units::player_save::EeUnitsPlayerSaveIo) -> i32,
    pub ee_rts_player_save_units: fn(*mut c_void, u32, u32, *mut c_void) -> i32,
    pub ee_screens_ui_in_scenario_editor: fn() -> bool,
    pub ee_units_pm_host_collision: fn(u8) -> u32,
    pub ee_units_pm_host_is_edge_tile: fn(i32, i32) -> u8,
    pub ee_units_pm_host_ground_point: fn(f32, f32, f32) -> [f32; 3],
    pub ee_units_pm_host_terrain_tilt: fn(&[f32; 16], u8) -> f32,
    pub ee_units_pm_host_carrier: fn(i32, u64, i32, Option<&mut [f32; 16]>, Option<&mut [f32; 3]>) -> u64,
    pub ee_units_pm_host_edge_plane: fn(i32) -> *const f32,
    pub ee_units_pm_host_mesh: fn(i32, f32, f32) -> f32,
    pub ee_units_pm_host_effect: fn(i32, u64, &[f32; 3]),
    pub ee_gamecpp_map_place_on_ground: fn(*mut c_void),
    /// the virtual `LoadMedia` / `UnloadMedia` of a node or an epoch (ee_game tech_tree objects.rs)
    pub ee_gamecpp_tech_obj_media: fn(*mut c_void, *mut c_void, bool),
    /// the virtual `GetBuildTime` of a node or an epoch (as above)
    pub ee_gamecpp_tech_obj_build_time: fn(*mut c_void) -> i32,
    pub ee_app_sight_open_tile: fn(u32, *const c_void, *const c_void, i32, i32, u32),
    pub ee_app_sight_open_circle: fn(u32, *const c_void, f32, f32, f32, f32, f32, u32),
    pub ee_app_sight_close: fn(),
    pub ee_rts_player_remove_killed_units: fn(*mut c_void),
    pub ee_rts_world_add_unit_entry: fn(u64, u64),
    pub ee_units_uh_host: fn(i32, u64, u64, i64, i64) -> i64,
    pub ee_ge_t_save: fn(&GeTransformation, *mut c_void) -> i32,
    pub ee_ge_t_load: fn(&mut GeTransformation, *mut c_void) -> i32,
    pub ee_ge_3d_point_save: fn(&Ge3DPoint, *mut c_void) -> i32,
    pub ee_ge_3d_point_load: fn(&mut Ge3DPoint, *mut c_void) -> i32,
    pub ee_ge_orientation_save: fn(&GeOrientation, *mut c_void) -> i32,
    pub ee_ge_orientation_load: fn(&mut GeOrientation, *mut c_void) -> i32,
    pub ee_units_upgrade_host: fn(i32) -> i32,
    pub ee_screens_aem_template_media: fn(usize, u64, bool),
    /// a fresh `std::vector<U2DPoint<long> >` (a body's local list), and its end
    pub ee_units_uu_host_tiles_new: fn() -> *mut c_void,
    pub ee_units_uu_host_tiles_delete: unsafe fn(*mut c_void),
    /// a fresh `std::vector<EEUnit*>`, and its end
    pub ee_units_uu_host_units_new: fn() -> *mut c_void,
    pub ee_units_uu_host_units_delete: unsafe fn(*mut c_void),
    pub ee_units_uu_host_units_len: unsafe fn(*const c_void) -> u32,
    pub ee_units_uu_host_units_get: unsafe fn(*const c_void, &mut [u64]),
    pub ee_units_uu_host_units_set: unsafe fn(*mut c_void, &[u64]),
    pub ee_units_uu_host_world: fn(i32, u64, u64, u64, i32, i32, f32) -> u64,
    /// EEComplexUnit.cpp: the context's unit's physical model intersecting the candidate's
    pub ee_units_cgq_intersects:
        fn(&crate::world::unit::Unit, &crate::world::unit::Unit, Option<&[f32; 6]>, u32, f32) -> i32,
    pub ee_units_cu_host: unsafe fn(i32, *mut c_void, u64, i64, i64, *mut [f32; 4]) -> i64,
    /// `EECalamityClass::CanCastAt` (gamecpp calamity_objects.rs)
    pub ee_gamecpp_calamity_class_can_cast:
        unsafe fn(*mut c_void, *mut c_void, *const [f32; 3], u32, u32, bool, *mut c_void) -> i32,
    pub ee_gamecpp_calamity_class_random_location: unsafe fn(*mut c_void, &[f32; 3], &mut [f32; 3]),
    pub ee_units_uu_host_sound_view: fn(i32, Option<&[f32; 3]>, Option<&mut [f32; 4]>) -> f32,
    pub ee_units_gobj_point: unsafe fn(*const c_void, bool, *mut [f32; 3]),
    pub ee_units_gobj_turret_part: unsafe fn(*const c_void, usize, *mut [f32; 3], *mut [[f32; 4]; 4]),
    pub ee_units_gemod_box_top: unsafe fn(*const c_void, u32, *mut [f32; 3]),
    pub ee_units_gemod_box_transform_top_z: unsafe fn(*const c_void, u32, *const [[f32; 4]; 4]) -> f32,
    pub ee_units_gemod_internal_transform: unsafe fn(*const c_void, u32, *mut [[f32; 4]; 4]),
    pub ee_units_gemod_tag_point: unsafe fn(*const c_void, u32, u32, *mut [f32; 3]),
    pub ee_ge_color_load: fn(&mut [f32; 3], *mut c_void) -> i32,
    pub ee_ge_color_save: fn(&[f32; 3], *mut c_void) -> i32,
    /// the class host (EEUnitClass.cpp)
    pub ee_units_uc_host: unsafe fn(i32, *mut c_void, *mut c_void, u64, i64, i64, *mut [f32; 4]) -> i64,
    pub ee_units_ub_host: fn(i32, u64, u64, i64, i64, i64, Option<&mut [f32; 4]>) -> i64,
    pub ee_units_uu_host_tiles_set: unsafe fn(*mut c_void, &[[i32; 2]]),
    // the game's globals (ee_game gamecpp globals.rs, global_objects.rs): their addresses
    /// `gFreeCamera`
    pub g_free_camera: fn() -> *mut bool,
    /// `gSightUpdatesEnabled`
    pub g_sight_updates_enabled: fn() -> *mut bool,
    /// `gGhostUnitsChanged`
    pub g_ghost_units_changed: fn() -> *mut bool,
    /// `gCameraFollowing`
    pub g_camera_following: fn() -> *mut bool,
    /// `gMiniMap`
    pub g_mini_map: fn() -> *mut *mut c_void,
    /// `gDataPreLoading`
    pub g_data_preloading: fn() -> *mut *mut c_void,
    /// `gUserInterface`
    pub g_user_interface: fn() -> *mut *mut c_void,
    /// `gAEManager` (the object)
    pub g_ae_manager: fn() -> *mut u8,
    /// `gEEAIRegionSize` (a `long&`: the path manager's member)
    pub g_ai_region_size: fn() -> *const i32,
}

static HOST: OnceLock<&'static GameHost> = OnceLock::new();

/// Registers the game's table (once, at startup; a second call with another table panics).
pub fn register(host: &'static GameHost) {
    let now = HOST.get_or_init(|| host);
    assert!(std::ptr::eq(*now, host), "ee_sim::host::register: a second game table");
}

/// The registered table.
#[inline]
pub fn game() -> &'static GameHost {
    HOST.get().expect("ee_sim: the game's table is not registered (ee_sim::host::register)")
}
