//! The effects' world tables in Rust (game core lane, round 11; was EEEffectHost.cpp's `EEGfxObjectLayoutRegister`,
//! `EEMakeWorld`, `EEMakeManagerWorld`, `Ask`, `EEGoalOps`, `EEFileOps`, `EEStormHostOps`, `EEEffectFile` and
//! `CreateWeatherEffect`, and EEEffectManager.h's entry points, Load and Save): the members ee_gfx reads in place
//! (each offset one case), the C++ world the effects and their manager call into (each C++ call one case of
//! EEEffectHost.cpp's `EECore11OpA2`), the effects' file over an `FSFile`, and the manager's `Create*` arguments.
//! The tables are registered before `main` (EEEffectHost.cpp's static initializer calls [`ee_gamecpp_fw_register`]).
//!
//! The effects run in EE-SIM (the oracle, the `effects` and `calamity` captures); their drawing only in a game with a
//! window.

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeTransformation};
use ee_render::gfx::effect_manager::EeGfxEffectEntry;
use ee_render::gfx::effect_obj::{
    ee_gfx_effect_world_set, EeGfxEffectAnswers2D, EeGfxEffectAnswers3D, EeGfxEffectAsk, EeGfxEffectRegions,
    EeGfxEffectTick, EeGfxEffectWorld,
};
use ee_render::gfx::effect_reads::{ee_gfx_object_layout_set, EeGfxObjectLayout};
use ee_render::gfx::effect_state::EeGfxEffectRecord;
use ee_render::gfx::ffi::ee_gfx_effect_in_view;
use ee_render::gfx::ffi_effect::{EeGfxEffectFile, EeGfxStormHost};
use ee_render::gfx::ffi_manager::{
    ee_gfx_manager_create, ee_gfx_manager_load, ee_gfx_manager_save, ee_gfx_manager_world_set, EeGfxEffectArgs,
    EeGfxEffectManager, EeGfxManagerWorld,
};
use ee_render::gfx::goal_markers::EeGfxGoalHost;
use ee_render::gfx::raster::ModelVolumes;

use super::effect_host::{
    ee_gamecpp_fx_animation_sound, ee_gamecpp_fx_capture, ee_gamecpp_fx_confirm_goal, ee_gamecpp_fx_damaged_tick,
    ee_gamecpp_fx_doppelganger, ee_gamecpp_fx_effect_detail, ee_gamecpp_fx_emitter_sound,
    ee_gamecpp_fx_farm_doppelganger, ee_gamecpp_fx_farm_drop_site, ee_gamecpp_fx_farm_opacity,
    ee_gamecpp_fx_farm_terrain, ee_gamecpp_fx_glow_area, ee_gamecpp_fx_goal_count, ee_gamecpp_fx_goal_facts,
    ee_gamecpp_fx_goal_ground, ee_gamecpp_fx_goal_location, ee_gamecpp_fx_goal_player, ee_gamecpp_fx_goal_step,
    ee_gamecpp_fx_goal_target, ee_gamecpp_fx_goal_unit_location, ee_gamecpp_fx_ground_at, ee_gamecpp_fx_ground_point,
    ee_gamecpp_fx_icons_selected, ee_gamecpp_fx_memory_file_data, ee_gamecpp_fx_part_sound, ee_gamecpp_fx_rain_sounds,
    ee_gamecpp_fx_set_area_effects, ee_gamecpp_fx_sound_object_load, ee_gamecpp_fx_sound_object_unload,
    ee_gamecpp_fx_sound_release, ee_gamecpp_fx_storm_is_water, ee_gamecpp_fx_storm_ripple,
    ee_gamecpp_fx_storm_step_toward, ee_gamecpp_fx_tile_seen, ee_gamecpp_fx_volcano_build,
    ee_gamecpp_fx_wall_gate_posts, ee_gamecpp_fx_wall_piece, ee_gamecpp_fx_weapon_point,
};
use super::persistent::Pf;
use super::P;

// ---- the layout (ee_gfx effect_reads.rs EeGfxObjectLayout): the C++ fills it (EEEffectHost.cpp's
// EEGfxObjectLayoutRegister, every member's place as its compiler put it)

// ---- the effects' world (ee_gfx effect_obj.rs EeGfxEffectWorld)

fn unit_reference(u: u64) {
    super::unit_reference(u as P);
}
fn unit_release(u: u64) {
    super::unit_dereference(u as P);
}
fn unit_by_id(id: u32) -> u64 {
    crate::gamecpp::gameops_direct::world_unit(0, &[id as i64], &[]) as u64
}
fn graphic_effect_reference(e: u64) {
    super::reference_counted(e as P);
}
fn graphic_effect_release(e: u64) {
    super::release_counted(e as P);
}
fn graphic_effect_load(e: u64, on_demand: bool) {
    crate::preload_media::effect_load(e as P, on_demand);
}
fn graphic_effect_unload(e: u64) {
    crate::preload_media::effect_unload(e as P);
}
fn graphic_effect_media(e: u64) -> u64 {
    crate::preload_media::effect_media_of(e as P) as u64
}
fn graphic_effect_by_id(id: u32) -> u64 {
    ee_render::gfx::geffect_table::ee_gfx_geffect_get(id) as u64
}
fn graphic_effect_count() -> u32 {
    ee_render::gfx::geffect_table::ee_gfx_geffect_count()
}
enum FwCmd<'a> {
    ModDeref(u64),
    Init(&'a EeGfxObjectLayout),
    ManagerIo(*mut EeGfxEffectManager, &'a EeGfxEffectFile, u32, u32, bool),
    ManagerCreate(*mut EeGfxEffectManager, &'a EeGfxEffectArgs, *mut u32),
}

fn exec_fw(cmd: FwCmd<'_>) -> i32 {
    // SAFETY: live GE model and gfx effect manager handles
    unsafe {
        match cmd {
            FwCmd::ModDeref(m) => {
                ee_render::ge::modobj::ee_ge_mod_dereference(ee_render::ge::cppobj::counted(m as usize));
                0
            }
            FwCmd::Init(layout) => {
                ee_gfx_object_layout_set(layout);
                ee_gfx_effect_world_set(Box::leak(Box::new(world())));
                ee_gfx_manager_world_set(Box::leak(Box::new(manager_world())));
                0
            }
            FwCmd::ManagerIo(m, f, major, minor, save) => {
                if save {
                    ee_gfx_manager_save(m, f, major, minor) as i32
                } else {
                    ee_gfx_manager_load(m, f, major, minor) as i32
                }
            }
            FwCmd::ManagerCreate(m, a, handle) => ee_gfx_manager_create(m, a, handle) as i32,
        }
    }
}

fn model_release(m: u64) {
    exec_fw(FwCmd::ModDeref(m));
}
fn media_load(o: u64) -> i32 {
    super::media_load(o as P, true)
}
fn media_unload(o: u64) {
    super::media_load(o as P, false);
}
fn unit_damaged(u: u64) {
    let (cid, cx) = super::records::with_units(|units| {
        let unit = units.get_by_handle(u).expect("live unit");
        (unit.unit.mUnitClass, units.handle_of_opt(unit.unit.mComplexUnit))
    });
    let cls = crate::gamecpp::records::class_handle(cid) as u64;
    ee_sim::units::cls_status_host::ee_units_st_unit_damaged(cls, cx);
}
fn loading_saved_game() -> bool {
    super::records::g_fields().mLoadingSavedGame
}
fn regions() -> *mut EeGfxEffectRegions {
    let map = super::map::world_map();
    if map == 0 {
        return std::ptr::null_mut();
    }
    // SAFETY: the live map's record
    crate::rts::map::map(map).effect_regions_handle() as *mut EeGfxEffectRegions
}
fn in_view(point: *const Ge3DPoint, radius: f32) -> bool {
    let vp = super::rast::game_viewport_ref();
    let pt = *super::records::at_head_mut::<Ge3DPoint>(point as P, 0);
    ee_gfx_effect_in_view(vp, super::global_objects::with_pref(|p| p.mB5D6), pt, radius)
}

/// `(uint32_t)(unsigned long)gPhysics->mGameTime` from its `(int64_t)` widening.
fn game_time_bits(game_time: i64) -> u32 {
    game_time as i32 as u32 as u32
}

fn tick() -> EeGfxEffectTick {
    let game_time = crate::gamecpp::records::g_physics_saved().mGameTime as i64;
    let w = crate::gamecpp::records::g_fields().mWindDirection;
    let wind = Ge3DPoint { x: w.x, y: w.y, z: w.z };
    EeGfxEffectTick {
        tick_seconds: super::records::g_physics_saved().mTickSeconds,
        tick_time: super::records::g_physics_saved().mTickTime,
        game_time_bits: game_time_bits(game_time),
        free_camera: super::globals::get!(gFreeCamera),
        speed: crate::gamecpp::records::g_physics_rts().mSpeed,
        world_speed: super::records::g_rts().mGameSpeed,
        game_time,
        game_clock: super::records::g_physics_saved().mGameClock,
        game_over: (crate::gamecpp::records::g_physics_saved().mGameOver as i64) != 0,
        wind,
    }
}
fn screen(preferences: bool) -> u32 {
    let _ = preferences;
    super::rast::screen_index()
}
fn height(point: *const Ge3DPoint) -> f32 {
    // SAFETY: the caller's point
    let at = *super::records::at_head_mut::<Ge3DPoint>(point as P, 0);
    super::rast::world_terrain().mesh_z(at.x, at.y)
}
fn terrain() -> &'static ee_sim::terrain::TerrainField {
    super::rast::world_terrain()
}
fn unit_graphic(_: *mut c_void, u: u64) -> u64 {
    crate::gamecpp::gameops_direct::un_get_model(u as P, &[], &[]) as u64
}

// the weather storms' map
fn storm_on_map(_: *mut c_void, x: i32, y: i32) -> bool {
    crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize != 0
}
fn storm_ground_z(_: *mut c_void, x: i32, y: i32) -> f32 {
    super::rast::terrain_of(super::map::world_map()).z(x as u32, y as u32)
}

/// The unit handle of an answer's effect.
fn ask_effect_unit(ask: P) -> u64 {
    // SAFETY: the context of every answer is the live ask of the effect's call, its effect live
    let effect = super::records::at_head_mut::<EeGfxEffectAsk>(ask as P, 0).effect;
    super::records::ref_of(effect).unit
}

/// The complex unit of an effect's unit handle within an already-held `Units` borrow.
fn unit_complex_in(units: &ee_sim::world::unit::Units, unit: u64) -> u64 {
    let uid = super::records::unit_id_in(units, unit).expect("live effect unit");
    units.handle_of_opt(units.get(uid).expect("live effect unit").unit.mComplexUnit)
}

/// The complex unit of an answer's effect's unit.
fn ask_complex(ask: *mut c_void) -> P {
    let unit = ask_effect_unit(ask as P);
    super::records::with_units(|units| unit_complex_in(units, unit) as P)
}

fn farm_set_variant(ask: *mut c_void, variant: i32) {
    let unit = ask_effect_unit(ask as P);
    super::records::with_units_mut(|units| {
        let cx = unit_complex_in(units, unit);
        let cx_id = super::records::unit_id_in(units, cx).expect("live complex unit");
        units.get_mut(cx_id).expect("live complex unit").complex.mCloaked = variant as u32;
    });
}
fn farm_doppelganger_any(ask: *mut c_void) -> bool {
    let unit = ask_effect_unit(ask as P);
    ee_sim::units::dm_body::game::ee_units_dm_body(
        4,
        core::ptr::with_exposed_provenance_mut(super::records::unit_tile(unit as P)),
        unit as i64,
        0,
        0,
    ) != 0
}
/// The farm's ground as its unit's physical model (`SetScaledModel`): the ground is built in Rust, so the unit keeps
/// its bounding volumes (the GE model it held released, the tile scale set), or no model.
fn set_scaled_volumes(ask: *mut c_void, volumes: Option<ModelVolumes>) {
    let complex = ask_complex(ask);
    crate::gamecpp::sim_calls::cu_set_scaled_model(complex, 0);
    if volumes.is_some() {
        super::records::with_unit_mut(complex, |u| u.physical_model.built_volumes = volumes);
    }
}
fn draw_blood(_: *mut c_void) -> bool {
    super::global_objects::with_pref(|p| p.mShowBlood)
}
fn tile_blocked(_: *mut c_void, x: i32, y: i32) -> bool {
    let tile = super::map::map_tile(super::map::world_map(), x as i64, y as i64);
    super::map::tile_height(tile) < 0.0
}
fn area_effect(ask: *mut c_void, kind: i32, x: f32, y: f32, player: u32) -> bool {
    super::gfxops_direct::area_effect(ask_complex(ask), kind, player, x, y)
}
fn area_effects(ask: *mut c_void) -> i32 {
    let unit = ask_effect_unit(ask as P);
    super::records::with_units(|units| {
        let cx = unit_complex_in(units, unit);
        let cx_id = super::records::unit_id_in(units, cx).expect("live complex unit");
        units.get(cx_id).expect("live complex unit").complex.mNumAreaEffects as i32
    })
}
fn glow_rows(_: *mut c_void) -> u32 {
    super::gfxops_direct::glow_rows()
}

fn world() -> EeGfxEffectWorld {
    EeGfxEffectWorld {
        ge_texture: super::ro_models::ge_texture,
        unit_reference,
        unit_release,
        unit_by_id,
        graphic_effect_reference,
        graphic_effect_release,
        graphic_effect_load,
        graphic_effect_unload,
        graphic_effect_media,
        graphic_effect_by_id,
        graphic_effect_count,
        model_release,
        media_load,
        media_unload,
        sound_release: ee_gamecpp_fx_sound_release,
        sound_object_unload: ee_gamecpp_fx_sound_object_unload,
        sound_object_load: ee_gamecpp_fx_sound_object_load,
        unit_damaged,
        loading_saved_game,
        regions,
        tile_seen: ee_gamecpp_fx_tile_seen,
        doppelganger: ee_gamecpp_fx_doppelganger,
        in_view,
        tick,
        screen,
        weapon_point: ee_gamecpp_fx_weapon_point,
        height,
        terrain,
        raster: super::ro_raster::ee_gamecpp_ro_raster(),
        unit_graphic,
        storm: EeGfxStormHost {
            context: std::ptr::null_mut(),
            on_map: storm_on_map,
            is_water: ee_gamecpp_fx_storm_is_water,
            ground_z: storm_ground_z,
            step_toward: ee_gamecpp_fx_storm_step_toward,
            ripple: ee_gamecpp_fx_storm_ripple,
        },
        answers3d: EeGfxEffectAnswers3D {
            animation_sound: ee_gamecpp_fx_animation_sound,
            wall_gate_posts: ee_gamecpp_fx_wall_gate_posts,
            wall_piece: ee_gamecpp_fx_wall_piece,
            volcano_build: ee_gamecpp_fx_volcano_build,
            farm_terrain: ee_gamecpp_fx_farm_terrain,
            farm_drop_site: ee_gamecpp_fx_farm_drop_site,
            farm_set_variant,
            farm_doppelganger_any,
            farm_doppelganger: ee_gamecpp_fx_farm_doppelganger,
            farm_opacity: ee_gamecpp_fx_farm_opacity,
            set_scaled_volumes,
            ground_point: ee_gamecpp_fx_ground_point,
            rain_sounds: ee_gamecpp_fx_rain_sounds,
            emitter_sound: ee_gamecpp_fx_emitter_sound,
        },
        answers2d: EeGfxEffectAnswers2D {
            confirm_goal: ee_gamecpp_fx_confirm_goal,
            animation_sound: ee_gamecpp_fx_part_sound,
            draw_blood,
            tile_blocked,
            area_effect,
            area_effects,
            set_area_effects: ee_gamecpp_fx_set_area_effects,
            icons_selected: ee_gamecpp_fx_icons_selected,
            ground_point: ee_gamecpp_fx_ground_at,
            glow_area: ee_gamecpp_fx_glow_area,
            glow_rows,
        },
    }
}

// ---- the manager's world (ee_gfx ffi_manager.rs EeGfxManagerWorld)

pub(crate) fn current() -> *mut EeGfxEffectManager {
    let m = super::records::g_fields().mEffectManager;
    if m.is_null() {
        core::ptr::null_mut()
    } else {
        *super::records::at_head_mut::<*mut EeGfxEffectManager>(m as P, 0)
    }
}
fn goal_current_player(_: *mut c_void) -> u32 {
    super::records::g_fields().mCurrentPlayer as u32
}
fn goal_player_count(_: *mut c_void) -> u32 {
    super::records::g_rts().mNumPlayers as u32
}
fn memory_file() -> EeGfxEffectFile {
    file(ee_base::fs::path_obj::new_memory_file(Box::into_raw(Box::new(ee_base::fs::EeFsMemFile::new(1000, true, 1)))))
}
fn memory_file_rewind(context: *mut c_void) {
    super::cpp_file_rewind(context as P);
}
fn memory_file_free(context: *mut c_void) {
    super::file_spec_delete(context as P);
}

// the markers' effect calls: the manager answers them itself (ffi_manager.rs replaces these; the C++ passed NULL)
fn goal_create(_: *mut c_void, _: u32, _: u32) -> u32 {
    0
}
fn goal_destroy(_: *mut c_void, _: u32) {}
fn goal_move_line(_: *mut c_void, _: u32, _: *const Ge3DPoint, _: *const Ge3DPoint) {}
fn goal_move_icon(_: *mut c_void, _: u32, _: *const Ge3DPoint) {}

fn manager_world() -> EeGfxManagerWorld {
    EeGfxManagerWorld {
        damaged_tick: ee_gamecpp_fx_damaged_tick,
        effect_detail: ee_gamecpp_fx_effect_detail,
        current,
        goals: EeGfxGoalHost {
            context: std::ptr::null_mut(),
            current_player: goal_current_player,
            player_count: goal_player_count,
            player: ee_gamecpp_fx_goal_player,
            unit: ee_gamecpp_fx_goal_facts,
            goal_count: ee_gamecpp_fx_goal_count,
            goal: ee_gamecpp_fx_goal_step,
            goal_location: ee_gamecpp_fx_goal_location,
            unit_location: ee_gamecpp_fx_goal_unit_location,
            target: ee_gamecpp_fx_goal_target,
            ground: ee_gamecpp_fx_goal_ground,
            create: goal_create,
            destroy: goal_destroy,
            move_line: goal_move_line,
            move_icon: goal_move_icon,
        },
        capture: ee_gamecpp_fx_capture,
        memory_file,
        memory_file_data: ee_gamecpp_fx_memory_file_data,
        memory_file_rewind,
        memory_file_free,
        save_major: super::global_objects::kSaveGameMajorVersion as u32,
        save_minor: super::global_objects::kSaveGameMinorVersion as u32,
    }
}

/// Registers the effects' layout, world and manager world (was EEGraphics.cpp's `EEGfxObjectLayoutRegister`).
/// Called once from `ee_gamecpp_world_init` right after `EEWorldLayoutRegister`.
pub(crate) fn register_gfx_layout() {
    use crate::preload_media::{
        EeGameGraphicEffect as Ge, EeGameGraphicObject as Go, EeOrbital as Or, EeTurretPart as Tp,
    };
    use ee_sim::world::stats_fields::EeUnitsUnitClassUpgradeLinks as UpLinks;
    use ee_sim::world::unit::Unit;
    use ee_sim::world::unit_fields::EeUnitsComplexUnitFields as CuF;
    use ee_sim::world::UnitClassUpgrade as Up;
    use std::mem::{offset_of, size_of};

    let layout = EeGfxObjectLayout {
        size: size_of::<EeGfxObjectLayout>() as u64,
        gobj_fields: offset_of!(Go, fields) as u64,
        gobj_models: offset_of!(Go, mModels) as u64,
        gobj_textures: offset_of!(Go, mTextures) as u64,
        gobj_tag_points: offset_of!(Go, mTagPoints) as u64,
        gobj_tags: offset_of!(Go, mTags) as u64,
        gobj_model: offset_of!(Go, mModel) as u64,
        gobj_default_point: offset_of!(Go, mDefaultPoint) as u64,
        gobj_top_point: offset_of!(Go, mTopPoint) as u64,
        gobj_turret_parts: offset_of!(Go, mTurretParts) as u64,
        gobj_orbitals: offset_of!(Go, mOrbitals) as u64,
        turret_part_model: offset_of!(Tp, mModel) as u64,
        orbital_model: offset_of!(Or, mModel) as u64,
        orbital_speed: offset_of!(Or, mSpeed) as u64,
        orbital_angle: offset_of!(Or, mAngle) as u64,
        geffect_fields: offset_of!(Ge, fields) as u64,
        geffect_object: offset_of!(Ge, mGraphicObject) as u64,
        complex_turret_angles: (offset_of!(Unit, complex) + offset_of!(CuF, mTurretAngles)) as u64,
        stats_model: (offset_of!(Up, links) + offset_of!(UpLinks, mModel)) as u64,
        geffect_linked: offset_of!(Ge, mLinkedEffect1) as u64,
        gobj_file_name: offset_of!(Go, mFileName) as u64,
        gobj_texture_name: offset_of!(Go, mTextureName) as u64,
        gobj_shadow_model_name: offset_of!(Go, mShadowModelName) as u64,
        gobj_shadow_texture_name: offset_of!(Go, mShadowTextureName) as u64,
        gobj_model_names: offset_of!(Go, mModelNames) as u64,
        gobj_texture_names: offset_of!(Go, mTextureNames) as u64,
        gobj_texture: offset_of!(Go, mTexture) as u64,
        gobj_shadow_model: offset_of!(Go, mShadowModel) as u64,
        gobj_shadow_texture: offset_of!(Go, mShadowTexture) as u64,
        gobj_sounds1: offset_of!(Go, mSounds1) as u64,
        gobj_sounds2: offset_of!(Go, mSounds2) as u64,
        gobj_bar: offset_of!(Go, mBar) as u64,
        gobj_media_use: offset_of!(Go, usage) as u64,
        geffect_num_loads: offset_of!(Ge, mNumLoads) as u64,
    };
    exec_fw(FwCmd::Init(&layout));
}

// ---- the effects' file over an FSFile (each the FSFile call of that type)

fn file_is_open(context: *mut c_void) -> bool {
    Pf(context as P).is_open()
}
// `FSFile::Read(v, 4)`: the bytes read land in `*v` itself, so a failed or short read leaves the rest of the old value
// in place (as the C++ and the host op these replaced did).
fn file_read_u32(context: *mut c_void, v: *mut u32) -> i32 {
    let mut buf = super::read_unaligned(v).to_ne_bytes();
    let r = super::cpp_file_read_bytes(context as P, &mut buf);
    super::write_unaligned(v, u32::from_ne_bytes(buf));
    r
}
fn file_read_i32(context: *mut c_void, v: *mut i32) -> i32 {
    let mut buf = super::read_unaligned(v).to_ne_bytes();
    let r = super::cpp_file_read_bytes(context as P, &mut buf);
    super::write_unaligned(v, i32::from_ne_bytes(buf));
    r
}
fn file_read_f32(context: *mut c_void, v: *mut f32) -> i32 {
    Pf(context as P).read_f32(v) as i32
}
fn file_read_bool(context: *mut c_void, v: *mut bool) -> i32 {
    Pf(context as P).read_bool(v) as i32
}
fn file_write_u32(context: *mut c_void, v: u32) -> i32 {
    super::cpp_file_write_bytes(context as P, &v.to_ne_bytes())
}
fn file_write_i32(context: *mut c_void, v: i32) -> i32 {
    super::cpp_file_write_bytes(context as P, &v.to_ne_bytes())
}
fn file_write_f32(context: *mut c_void, v: f32) -> i32 {
    Pf(context as P).write_f32(v) as i32
}
fn file_write_bool(context: *mut c_void, v: bool) -> i32 {
    Pf(context as P).write_bool(v) as i32
}

fn file(context: *mut c_void) -> EeGfxEffectFile {
    EeGfxEffectFile {
        context,
        is_open: file_is_open,
        read_u32: file_read_u32,
        read_i32: file_read_i32,
        read_f32: file_read_f32,
        read_bool: file_read_bool,
        write_u32: file_write_u32,
        write_i32: file_write_i32,
        write_f32: file_write_f32,
        write_bool: file_write_bool,
    }
}

fn manager_io(m: *mut EeGfxEffectManager, file_: *mut c_void, major: u32, minor: u32, save: bool) -> i32 {
    let f = file(file_);
    exec_fw(FwCmd::ManagerIo(m, &f, major, minor, save))
}

/// EEEffectManager::Load: the manager's effects from the file.
pub fn ee_gamecpp_fw_load(m: *mut EeGfxEffectManager, file_: *mut c_void, major: u32, minor: u32) -> i32 {
    manager_io(m, file_, major, minor, false)
}

/// EEEffectManager::Save: the manager's effects to the file.
pub fn ee_gamecpp_fw_save(m: *mut EeGfxEffectManager, file_: *mut c_void, major: u32, minor: u32) -> i32 {
    manager_io(m, file_, major, minor, true)
}

// ---- the manager's entry points (EEEffectManager's Create methods: the entry's arguments)

/// An entry's arguments: the graphic effect, everything else zero (the C++'s `= {}`).
fn args(entry: EeGfxEffectEntry, effect: *mut c_void) -> EeGfxEffectArgs {
    EeGfxEffectArgs {
        entry,
        graphic_effect: effect as usize as u64,
        unit: 0,
        to_unit: 0,
        at: Ge3DPoint::default(),
        to: Ge3DPoint::default(),
        transformation: GeTransformation { m: [[0.0; 4]; 4] },
        line: Ge3DLine::default(),
        tiles: std::ptr::null(),
        tile_count: 0,
        keeps_unit: false,
        tag_point: 0,
        goal_index: 0,
    }
}

fn create(m: *mut EeGfxEffectManager, a: &EeGfxEffectArgs, handle: *mut u32) -> i32 {
    exec_fw(FwCmd::ManagerCreate(m, a, handle))
}

fn point(at: *const Ge3DPoint) -> Ge3DPoint {
    // SAFETY: the caller's point
    *super::records::at_head_mut(at as P, 0)
}

/// CreateUnitEffect: on a unit (`keeps_unit`: the light glow's; `tag_point`: the emitter's; `goal_index`: the
/// confirmation's goal queue).
pub fn ee_gamecpp_fw_unit_effect(
    m: *mut EeGfxEffectManager,
    unit: *mut c_void,
    effect: *mut c_void,
    handle: *mut u32,
    keeps_unit: bool,
    tag_point: i32,
    goal_index: i32,
) -> i32 {
    let a = EeGfxEffectArgs {
        unit: unit as usize as u64,
        keeps_unit,
        tag_point: tag_point as i32,
        goal_index: goal_index as u32,
        ..args(EeGfxEffectEntry::Unit, effect)
    };
    create(m, &a, handle)
}

/// CreateEffectBetweenUnits: from a unit to a unit.
pub fn ee_gamecpp_fw_between_units(
    m: *mut EeGfxEffectManager,
    from: *mut c_void,
    to: *mut c_void,
    effect: *mut c_void,
    handle: *mut u32,
) -> i32 {
    let a = EeGfxEffectArgs {
        unit: from as usize as u64,
        to_unit: to as usize as u64,
        ..args(EeGfxEffectEntry::BetweenUnits, effect)
    };
    create(m, &a, handle)
}

/// CreateEffect: from a unit to a point.
pub fn ee_gamecpp_fw_unit_to_point(
    m: *mut EeGfxEffectManager,
    unit: *mut c_void,
    at: *const Ge3DPoint,
    effect: *mut c_void,
    handle: *mut u32,
    goal_index: i32,
) -> i32 {
    let a = EeGfxEffectArgs {
        unit: unit as usize as u64,
        at: point(at),
        goal_index: goal_index as u32,
        ..args(EeGfxEffectEntry::UnitToPoint, effect)
    };
    create(m, &a, handle)
}

/// CreatePlacedEffect: at a point.
pub fn ee_gamecpp_fw_placed(
    m: *mut EeGfxEffectManager,
    at: *const Ge3DPoint,
    effect: *mut c_void,
    handle: *mut u32,
) -> i32 {
    let a = EeGfxEffectArgs { at: point(at), ..args(EeGfxEffectEntry::Placed, effect) };
    create(m, &a, handle)
}

/// CreateEffectBetween: between two points.
pub fn ee_gamecpp_fw_between(
    m: *mut EeGfxEffectManager,
    from: *const Ge3DPoint,
    to: *const Ge3DPoint,
    effect: *mut c_void,
    handle: *mut u32,
) -> i32 {
    let a = EeGfxEffectArgs { at: point(from), to: point(to), ..args(EeGfxEffectEntry::Between, effect) };
    create(m, &a, handle)
}

/// The tiles' coordinates as x, y pairs of 32 bits.
fn tile_pairs(tiles: &[i32]) -> Vec<i32> {
    tiles.iter().map(|&v| v as i32).collect()
}

/// CreateWeatherEffect: rain or snow over a set of tiles (`tiles`: `count` x, y pairs of `long`).
pub fn ee_gamecpp_fw_weather(
    m: *mut EeGfxEffectManager,
    tiles: *const i32,
    count: usize,
    effect: *mut c_void,
    handle: *mut u32,
) -> i32 {
    let pairs = if count == 0 {
        Vec::new()
    } else {
        // SAFETY: the caller's count of coordinate pairs
        tile_pairs(super::slice_from_raw(tiles, 2 * count))
    };
    let a = EeGfxEffectArgs {
        tiles: if pairs.is_empty() { std::ptr::null() } else { pairs.as_ptr() },
        tile_count: count as u32,
        ..args(EeGfxEffectEntry::Weather, effect)
    };
    create(m, &a, handle)
}

/// EEEffect::SetLocalTo: shown only to `player`, not saved.
pub fn ee_gamecpp_fw_set_local(record: *mut EeGfxEffectRecord, player: i32) {
    // SAFETY: a live effect's record
    let r = super::records::at_head_mut::<EeGfxEffectRecord>(record as P, 0);
    r.saved = false;
    r.local_only = true;
    r.player = player as i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_time_bits_are_its_low_word() {
        assert_eq!(game_time_bits(5), 5);
        assert_eq!(game_time_bits(-1), u32::MAX);
        assert_eq!(game_time_bits(0x1_0000_0002), 2);
    }

    #[test]
    fn the_tiles_are_pairs_of_32_bits_and_the_arguments_start_at_zero() {
        assert_eq!(tile_pairs(&[1, 2, -3, 4]), vec![1, 2, -3, 4]);
        let a = args(EeGfxEffectEntry::Weather, 0x10 as *mut c_void);
        assert_eq!(a.graphic_effect, 0x10);
        assert_eq!(a.transformation.m, [[0.0; 4]; 4]);
        assert!(a.tiles.is_null() && a.unit == 0 && !a.keeps_unit);
    }

    #[test]
    fn a_failed_read_keeps_the_old_value() {
        // wave 7 (877a8bae1) read into a zeroed local and always stored it: a failed read wrote 0 over `*v`
        let f = memory_file();
        let (mut u, mut i) = (0xdead_beef_u32, -7_i32);
        assert_ne!((f.read_u32)(f.context, &mut u), 0);
        assert_ne!((f.read_i32)(f.context, &mut i), 0);
        memory_file_free(f.context);
        assert_eq!((u, i), (0xdead_beef, -7));
    }

    #[test]
    fn set_local_hides_the_effect_from_the_save() {
        // SAFETY: a zeroed record is a valid plain record
        let mut r: EeGfxEffectRecord = unsafe { super::super::mem_zeroed() };
        r.saved = true;
        ee_gamecpp_fw_set_local(&mut r, 3);
        assert!(!r.saved && r.local_only);
        assert_eq!(r.player, 3);
    }
}
