//! EEGameOps.cpp's cases answered in Rust (game core round 25): the units', unit classes', players', world's, map's,
//! effects' and sounds' calls and members the gamecpp bodies ask for. Each function is the C++ statement it replaced,
//! with its casts (`long` is `c_long`): a record read or write, or the Rust export the C++ member forwarded to. Game
//! core round 26: one function per operation, called by its callers directly (were arms behind `h`/`hd`, the
//! EeGameCpp variants gone); the arguments keep the old entry's form (`p`, the integers, the floats). The tests run
//! no C++ (and none of these exports), so there every function panics.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64
#![allow(clippy::too_many_lines)]

#[cfg(not(test))]
pub(crate) use imp::*;
#[cfg(test)]
pub(crate) use stubs::*;

/// cbindgen:ignore
#[cfg(test)]
mod stubs {
    use super::super::P;

    pub(crate) fn un_get_complex(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UnGetComplex: no C++ in the tests")
    }

    pub(crate) fn un_player(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UnPlayer: no C++ in the tests")
    }

    pub(crate) fn un_tile_node(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UnTileNode: no C++ in the tests")
    }

    pub(crate) fn unit_position(_: P) -> ee_base::math::types::Ge3DPoint {
        unreachable!("unit position requires a running world")
    }

    pub(crate) fn un_position(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UnPosition: no C++ in the tests")
    }

    pub(crate) fn un_get_model(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UnGetModel: no C++ in the tests")
    }

    pub(crate) fn un_kill(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UnKill: no C++ in the tests")
    }

    pub(crate) fn un_take_hit(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UnTakeHit: no C++ in the tests")
    }

    pub(crate) fn un_tech_node(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UnTechNode: no C++ in the tests")
    }

    pub(crate) fn un_cast_complex(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UnCastComplex: no C++ in the tests")
    }

    pub(crate) fn cx_location(_: P) -> ee_base::math::types::GeTransformation {
        unreachable!("CxLocation: no C++ in the tests")
    }

    pub(crate) fn pw_cx_set_placement(_: P, _: &ee_base::math::types::GeTransformation) {
        unreachable!("SetLocation: no C++ in the tests")
    }

    pub(crate) fn pw_gather_goal(_: P) -> P {
        unreachable!("EEGatherGoalCast: no C++ in the tests")
    }

    pub(crate) fn pw_gather_units(_: P) -> (P, P) {
        unreachable!("the gather goal's units: no C++ in the tests")
    }

    pub(crate) fn cx_set_transformation(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetTransformation: no C++ in the tests")
    }

    pub(crate) fn cx_clear_build_targets(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxClearBuildTargets: no C++ in the tests")
    }

    pub(crate) fn cx_num_goal_queues(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxNumGoalQueues: no C++ in the tests")
    }

    pub(crate) fn cx_clear_goal_queue(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxClearGoalQueue: no C++ in the tests")
    }

    pub(crate) fn cx_clear_goals(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxClearGoals: no C++ in the tests")
    }

    pub(crate) fn cx_set_disabled(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetDisabled: no C++ in the tests")
    }

    pub(crate) fn cx_start_action(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxStartAction: no C++ in the tests")
    }

    pub(crate) fn cx_halt(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxHalt: no C++ in the tests")
    }

    pub(crate) fn cx_set_built(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetBuilt: no C++ in the tests")
    }

    pub(crate) fn cx_set_is_tinted(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetIsTinted: no C++ in the tests")
    }

    pub(crate) fn cx_take_off_map(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxTakeOffMap: no C++ in the tests")
    }

    pub(crate) fn cx_set_hit_points(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetHitPoints: no C++ in the tests")
    }

    pub(crate) fn cx_set_open_fraction(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetOpenFraction: no C++ in the tests")
    }

    pub(crate) fn cx_waypoint_count(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxWaypointCount: no C++ in the tests")
    }

    pub(crate) fn cx_next_waypoint(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxNextWaypoint: no C++ in the tests")
    }

    pub(crate) fn cx_get_path_start(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxGetPathStart: no C++ in the tests")
    }

    pub(crate) fn cx_drop_path(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxDropPath: no C++ in the tests")
    }

    pub(crate) fn cx_set2_d_position(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSet2DPosition: no C++ in the tests")
    }

    pub(crate) fn cx_u0_dc(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxU0DC: no C++ in the tests")
    }

    pub(crate) fn group_tell(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("GroupTell: no C++ in the tests")
    }

    pub(crate) fn cx_set_launcher_class(_: P, _: P) {
        unreachable!("CxSetLauncherClass: no C++ in the tests")
    }

    pub(crate) fn cx_set_owner(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetOwner: no C++ in the tests")
    }

    pub(crate) fn cx_set_goal(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetGoal: no C++ in the tests")
    }

    pub(crate) fn cx_set_velocity(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetVelocity: no C++ in the tests")
    }

    pub(crate) fn cx_set_projectile_start(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetProjectileStart: no C++ in the tests")
    }

    pub(crate) fn cx_set_location(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetLocation: no C++ in the tests")
    }

    pub(crate) fn cx_set_height(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetHeight: no C++ in the tests")
    }

    pub(crate) fn cx_set_flight_time(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetFlightTime: no C++ in the tests")
    }

    pub(crate) fn cx_set_orientation(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetOrientation: no C++ in the tests")
    }

    pub(crate) fn cx_play_effect(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxPlayEffect: no C++ in the tests")
    }

    pub(crate) fn play_unit_effect(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("PlayUnitEffect: no C++ in the tests")
    }

    pub(crate) fn cx_sight_off_here(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSightOffHere: no C++ in the tests")
    }

    pub(crate) fn cx_sight_on_here(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSightOnHere: no C++ in the tests")
    }

    pub(crate) fn cx_set_sight(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetSight: no C++ in the tests")
    }

    pub(crate) fn cx_is_protected(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxIsProtected: no C++ in the tests")
    }

    pub(crate) fn cx_set_is_deletable(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetIsDeletable: no C++ in the tests")
    }

    pub(crate) fn cx_area_effects_add(
        _: &crate::sim_world::WorldCell,
        _: &ee_sim::tech::area_records::AreaRecords,
        _: P,
        _: ee_sim::ids::AreaEffectHandle,
    ) {
        unreachable!("CxAreaEffectsAdd: no C++ in the tests")
    }

    pub(crate) fn cx_area_effects_remove(
        _: &crate::sim_world::WorldCell,
        _: &ee_sim::tech::area_records::AreaRecords,
        _: P,
        _: i32,
    ) {
        unreachable!("CxAreaEffectsRemove: no C++ in the tests")
    }

    pub(crate) fn combat_find_drop(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CombatFindDrop: no C++ in the tests")
    }

    pub(crate) fn new_attack_ground(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("NewAttackGround: no C++ in the tests")
    }

    pub(crate) fn new_attack_unit(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("NewAttackUnit: no C++ in the tests")
    }

    pub(crate) fn new_cast_calamity(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("NewCastCalamity: no C++ in the tests")
    }

    pub(crate) fn new_location(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("NewLocation: no C++ in the tests")
    }

    pub(crate) fn uc_action_changed(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UcActionChanged: no C++ in the tests")
    }

    pub(crate) fn uc_is_land_building(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UcIsLandBuilding: no C++ in the tests")
    }

    pub(crate) fn uc_ground_location(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UcGroundLocation: no C++ in the tests")
    }

    pub(crate) fn uc_create_unit(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UcCreateUnit: no C++ in the tests")
    }

    pub(crate) fn uc_play_creation_effect(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UcPlayCreationEffect: no C++ in the tests")
    }

    pub(crate) fn uc_last_linked_carrier(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UcLastLinkedCarrier: no C++ in the tests")
    }

    pub(crate) fn uc_last_linked(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("UcLastLinked: no C++ in the tests")
    }

    pub(crate) fn pl_can_afford(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("PlCanAfford: no C++ in the tests")
    }

    pub(crate) fn pl_pay(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("PlPay: no C++ in the tests")
    }

    pub(crate) fn pl_add_wonder(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("PlAddWonder: no C++ in the tests")
    }

    pub(crate) fn pl_deselect(_: &crate::sim_world::WorldCell, _: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("PlDeselect: no C++ in the tests")
    }

    pub(crate) fn pl_load_class_media(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("PlLoadClassMedia: no C++ in the tests")
    }

    pub(crate) fn world_addr(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("WorldAddr: no C++ in the tests")
    }

    pub(crate) fn world_current_player(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("WorldCurrentPlayer: no C++ in the tests")
    }

    pub(crate) fn world_unit(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("WorldUnit: no C++ in the tests")
    }

    pub(crate) fn map_tile(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("MapTile: no C++ in the tests")
    }

    pub(crate) fn mesh_valid_tile(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("MeshValidTile: no C++ in the tests")
    }

    pub(crate) fn mesh_is_space_map(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("MeshIsSpaceMap: no C++ in the tests")
    }

    pub(crate) fn continent_of_unit(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("ContinentOfUnit: no C++ in the tests")
    }

    pub(crate) fn viewport_inverse_apply(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("ViewportInverseApply: no C++ in the tests")
    }

    pub(crate) fn verify(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("Verify: no C++ in the tests")
    }

    pub(crate) fn eff_unit(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("EffUnit: no C++ in the tests")
    }

    pub(crate) fn eff_between_units(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("EffBetweenUnits: no C++ in the tests")
    }

    pub(crate) fn eff_at(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("EffAt: no C++ in the tests")
    }

    pub(crate) fn eff_placed(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("EffPlaced: no C++ in the tests")
    }

    pub(crate) fn eff_between(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("EffBetween: no C++ in the tests")
    }

    pub(crate) fn eff_destroy(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("EffDestroy: no C++ in the tests")
    }

    pub(crate) fn eff_get(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("EffGet: no C++ in the tests")
    }

    pub(crate) fn eff_kind_of(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("EffKindOf: no C++ in the tests")
    }

    pub(crate) fn eff_finish_damaged(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("EffFinishDamaged: no C++ in the tests")
    }

    pub(crate) fn sound_object_get(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("SoundObjectGet: no C++ in the tests")
    }

    pub(crate) fn so_play_node(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("SoPlayNode: no C++ in the tests")
    }

    pub(crate) fn so_play(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("SoPlay: no C++ in the tests")
    }

    pub(crate) fn so_play_once(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("SoPlayOnce: no C++ in the tests")
    }

    pub(crate) fn sound_unload_sample(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("SoundUnloadSample: no C++ in the tests")
    }

    pub(crate) fn sound_stop(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("SoundStop: no C++ in the tests")
    }

    pub(crate) fn so_set_params(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("SoSetParams: no C++ in the tests")
    }

    pub(crate) fn node_reference(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("NodeReference: no C++ in the tests")
    }

    pub(crate) fn node_dereference(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("NodeDereference: no C++ in the tests")
    }

    pub(crate) fn so_calamity_params(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("SoCalamityParams: no C++ in the tests")
    }

    pub(crate) fn model_part0(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("ModelPart0: no C++ in the tests")
    }

    pub(crate) fn cx_is_color(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxIsColor: no C++ in the tests")
    }

    pub(crate) fn cx_set_color(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("CxSetColor: no C++ in the tests")
    }

    pub(crate) fn file_open_read(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("FileOpenRead: no C++ in the tests")
    }

    pub(crate) fn file_close(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("FileClose: no C++ in the tests")
    }

    pub(crate) fn file_read_u_long(_: P, _: &[i64], _: &[f32]) -> i64 {
        unreachable!("FileReadULong: no C++ in the tests")
    }

    pub(crate) fn cx_effect_height_f(_: P, _: &[i64], _: &[f32]) -> f64 {
        unreachable!("CxEffectHeight: no C++ in the tests")
    }

    pub(crate) fn cx_max_velocity_f(_: P, _: &[i64], _: &[f32]) -> f64 {
        unreachable!("CxMaxVelocity: no C++ in the tests")
    }

    pub(crate) fn uc_height_at_f(_: P, _: &[i64], _: &[f32]) -> f64 {
        unreachable!("UcHeightAt: no C++ in the tests")
    }

    pub(crate) fn tile_height_f(_: P, _: &[i64], _: &[f32]) -> f64 {
        unreachable!("TileHeight: no C++ in the tests")
    }

    pub(crate) fn mesh_z_f(_: P, _: &[i64], _: &[f32]) -> f64 {
        unreachable!("MeshZ: no C++ in the tests")
    }

    pub(crate) fn mesh_get_z_f(_: P, _: &[i64], _: &[f32]) -> f64 {
        unreachable!("MeshGetZ: no C++ in the tests")
    }

    pub(crate) fn ae_radius_f(_: &ee_sim::tech::area_records::AreaRecords, _: P) -> f32 {
        unreachable!("AeRadius: no C++ in the tests")
    }

    pub(crate) fn so_volume_f(_: P, _: &[i64], _: &[f32]) -> f64 {
        unreachable!("SoVolume: no C++ in the tests")
    }

    pub(crate) fn ge_model_radius_f(_: P, _: &[i64], _: &[f32]) -> f64 {
        unreachable!("GeModelRadius: no C++ in the tests")
    }

    pub(crate) fn un_stats_attack_f(_: P, _: &[i64], _: &[f32]) -> f64 {
        unreachable!("UnStatsAttack: no C++ in the tests")
    }

    pub(crate) fn variant_quake_factor_f(_: P, _: &[i64], _: &[f32]) -> f64 {
        unreachable!("VariantQuakeFactor: no C++ in the tests")
    }
}

/// cbindgen:ignore
#[cfg(not(test))]
mod imp {
    use std::ffi::c_void;

    use ee_base::math::types::{Ge3DPoint, GeColor, GeOrientation, GeTransformation, U2DPointFloat};
    use ee_render::gfx::effect_reads::{model_radius, Gobj};
    use ee_render::gfx::effect_state::EeGfxEffectRecord;
    use ee_render::gfx::ffi_manager::{ee_gfx_manager_destroy, ee_gfx_manager_find, EeGfxEffectManager};

    use crate::screens::area_effect_ffi::{ee_screens_ae_radius, ee_screens_ael_add};
    use crate::screens::civ_whole_ffi::ee_screens_ael_remove;

    use super::super::records as rec;
    use super::super::{map, rast, P};

    use ee_base::fs::{CppFile, FsFile};
    use ee_sim::combat::cg_query::ee_units_cgq_find_drop_location;
    use ee_sim::units::cu_inline::ee_units_cu_set_velocity;
    use ee_sim::units::eu_hit::game::ee_units_eu_take_hit;

    use ee_sim::units::goal_calls::ee_units_goal_new_location;

    use ee_sim::units::goals::ee_units_unit_set_goal;
    use ee_sim::units::group_host::ee_units_group_tell;
    use ee_sim::units::player_kind::ee_units_player_pay;
    use ee_sim::units::ucn_noted::ee_units_ucn_height_at;
    use ee_sim::units::uu_ffi::ee_units_uu_compute_sound;
    use ee_sim::units::waypoints::advance_waypoint;
    use ee_sim::units::waypoints::ee_units_waypoints_drop;

    // the bodies' constants (ee_sim's, as the C++ passed them)

    /// `kAIPathNonSpace` (rust/sim/game_ids.h)
    const AI_PATH_NON_SPACE: i32 = 4;
    /// `kFileAccessRead` (rust/base/lle_enums.h)
    const FILE_ACCESS_READ: u32 = 1;

    fn v(p: P) -> *mut c_void {
        p as *mut c_void
    }

    /// A pointer argument as the C++ cast it.
    fn at<'a, T>(x: i64) -> &'a mut T {
        // SAFETY: the caller's live object of that type (the C++ case dereferenced the same pointer)
        super::super::records::at_head_mut(x as usize, 0)
    }

    fn b(x: i64) -> bool {
        x != 0
    }

    fn l(x: i64) -> i32 {
        x as i32
    }

    /// `EEUnitCast<EEComplexUnit>(unit)`.
    fn complex_cast(u: P) -> P {
        if u == 0 {
            return 0;
        }
        let kind = rec::rts(u).mObjectKind.mValue as usize;
        if ee_sim::units::kinds::EE_UNIT_OBJECT_KINDS[kind] & ee_sim::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT != 0 {
            u
        } else {
            0
        }
    }

    /// `cx->mPhysicalModel.GetLocation()`.
    fn location<'a>(cx: P) -> &'a mut GeTransformation {
        at((cx
            + core::mem::offset_of!(ee_sim::world::unit::Unit, physical_model)
            + core::mem::offset_of!(ee_sim::world::unit::UnitPhysicalModel, location)) as i64)
    }

    /// `EEUnit::GetPosition`: a complex unit's model's location, else the centre of its tile at ground height.
    pub(crate) fn unit_position(u: P) -> Ge3DPoint {
        if complex_cast(u) != 0 {
            let t = location(u);
            return Ge3DPoint { x: t.x(), y: t.y(), z: t.z() };
        }
        let r = rec::rts(u);
        Ge3DPoint { x: r.mTileX as f32 + 0.5, y: r.mTileY as f32 + 0.5, z: map::tile_height(rec::unit_tile(u)) }
    }

    /// `EEUnit::GetModel`: a complex foundation's is its player's foundation graphic, else its upgrade's model.
    fn unit_model(u: P) -> P {
        let cx = complex_cast(u);
        if cx != 0 && rec::cx(cx).mIsFoundation {
            return rec::read_unit(rec::UnitKey::Handle(u), |world, unit| {
                let class = unit.unit.mUnitClass.and_then(|id| world.class(id));
                Some(ee_sim::units::uu_body::foundation_graphic(world, unit.rts.mPlayer, class).raw())
            })
            .unwrap_or_default();
        }
        rec::stats_links(ee_sim::ids::StatsHandle::opt_raw(rec::un(u).mStats)).mModel.raw()
    }

    /// `gWorld.mEffectManager->mRust`.
    fn effects() -> *mut EeGfxEffectManager {
        *rec::at_head_mut::<*mut EeGfxEffectManager>(rec::g_fields().mEffectManager as P, 0)
    }

    fn sound_manager() -> usize {
        super::super::globals::get!(gSoundManager) as usize
    }

    /// `gContinentManager.mRecord` (its only member).
    fn continents() -> &'static ee_sim::astar::cm::EeAStarCmRecord {
        rec::at_head_mut(super::super::global_objects::gContinentManager.as_mut_ptr() as P, 0)
    }

    /// `EEPlayerRefs(player)` (the player's records and the registered host).
    fn refs(pl: P) -> ee_sim::units::player::EeUnitsPlayerRefs {
        ee_sim::units::player::refs_of(pl as u64).expect("a player host")
    }

    fn effect_record<'a>(e: P) -> &'a mut EeGfxEffectRecord {
        let p = *rec::at_head_mut::<P>(e, 0);
        rec::at_head_mut(p, 0)
    }

    /// `ESVERIFY_AT(ok, line)`.
    fn verify_at(ok: bool, line: i64) {
        if !ok {
            ee_base::error::verify("C:\\EEX\\Empire Earth\\Empire Earth\\EEGameOps.cpp", line as u32, "a[0] != 0");
        }
    }

    /// The arguments padded to the C++ entry's eight (an operation reads only its own).
    fn pad(a: &[i64], f: &[f32]) -> ([i64; 8], [f32; 8]) {
        let mut ai = [0i64; 8];
        ai[..a.len()].copy_from_slice(a);
        let mut fi = [0f32; 8];
        fi[..f.len()].copy_from_slice(f);
        (ai, fi)
    }

    /// `UnGetComplex`.
    #[allow(unused_variables)]
    pub(crate) fn un_get_complex(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        rec::complex_of(p) as i64
    }

    /// `UnPlayer`.
    #[allow(unused_variables)]
    pub(crate) fn un_player(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        rec::unit_player(p) as i64
    }

    /// `UnTileNode`.
    #[allow(unused_variables)]
    pub(crate) fn un_tile_node(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_sim::ids::TileNodeHandle::opt_raw(rec::rts(p).mTileNode) as i64
    }

    /// `UnPosition`.
    #[allow(unused_variables)]
    pub(crate) fn un_position(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            {
                *at::<Ge3DPoint>(a[0]) = unit_position(p);
                0
            }
        }
    }

    /// `UnGetModel`.
    #[allow(unused_variables)]
    pub(crate) fn un_get_model(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        unit_model(p) as i64
    }

    /// `UnKill`.
    #[allow(unused_variables)]
    pub(crate) fn un_kill(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            ee_sim::units::unit_calls::game::kill(p as u64, b(a[0]), b(a[1]), b(a[2]));
            0
        }
    }

    /// `UnTakeHit`.
    #[allow(unused_variables)]
    pub(crate) fn un_take_hit(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_units_eu_take_hit(
                    v(p),
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                    l(a[1]) as i64,
                    a[2] as u32 as u32,
                    l(a[3]) as i64,
                );
                0
            }
        }
    }

    /// `UnTechNode`.
    #[allow(unused_variables)]
    pub(crate) fn un_tech_node(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            {
                let tree = crate::tech_tree::objects::player_tree(rec::unit_player(p));
                let class = rec::unit_class(p);
                let node = crate::tech_tree::objects::get(tree, rec::uc(class).mTechnology as i32);
                crate::tech_tree::objects::handle_of(node) as i64
            }
        }
    }

    /// `UnCastComplex`.
    #[allow(unused_variables)]
    pub(crate) fn un_cast_complex(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        complex_cast(p) as i64
    }

    /// `CxLocation`.
    #[allow(unused_variables)]
    pub(crate) fn cx_location(p: P) -> GeTransformation {
        *location(p)
    }

    // ---- the loaded ghosts' units and the gather goals' units (player/tech round 13: were EESaveLoad.cpp's Pw cases)

    /// `cx->mPhysicalModel.SetLocation(t)`.
    pub(crate) fn pw_cx_set_placement(cx: P, t: &GeTransformation) {
        *location(cx) = *t;
    }

    /// `EEGatherGoalCast(goal)`: the goal when it is a gather goal (`kGoalGather`), else 0.
    pub(crate) fn pw_gather_goal(goal: P) -> P {
        if goal != 0 && ee_sim::units::goal_obj::goal_kind_at(goal) == 6 {
            goal
        } else {
            0
        }
    }

    /// A gather goal's resource and storage (`GetGatherResource()`, `GetGatherStorage()`).
    pub(crate) fn pw_gather_units(goal: P) -> (P, P) {
        let (resource, storage) = ee_sim::units::goal_obj::gather_units(goal as u64);
        (resource as P, storage as P)
    }

    /// `CxSetTransformation`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_transformation(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                let t = *at::<GeTransformation>(a[0]);
                ee_sim::units::u12a_small::game::ee_units_cu_set_transformation(p as u64, &t.m, b(a[1]));
                0
            }
        }
    }

    /// `CxClearBuildTargets`.
    #[allow(unused_variables)]
    pub(crate) fn cx_clear_build_targets(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::cu_world::clear_build_targets(
                    &mut ee_sim::units::cu_body::game::Game::default(),
                    p as u64,
                );
                0
            }
        }
    }

    /// Count live queues without copying their handles.
    pub(crate) fn cx_num_goal_queues(p: P, _: &[i64], _: &[f32]) -> i64 {
        rec::try_with_unit(p, |unit| {
            if unit.rts.mObjectKind.mValue == ee_sim::units::kinds::EE_OBJECT_COMPLEX_UNIT {
                i64::from(unit.goal_queues().len() as u32)
            } else {
                0
            }
        })
        .unwrap_or(0)
    }

    /// `CxClearGoalQueue`.
    #[allow(unused_variables)]
    pub(crate) fn cx_clear_goal_queue(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::cu_misc::clear_goal_queue(
                    &mut ee_sim::units::cu_body::game::Game::default(),
                    p as u64,
                    a[0] as u32 as i64,
                );
                0
            }
        }
    }

    /// `CxClearGoals`.
    #[allow(unused_variables)]
    pub(crate) fn cx_clear_goals(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::cu_life::clear_goals(
                    &mut ee_sim::units::cu_body::game::Game::default(),
                    p as u64,
                    l(a[0]) as i64,
                );
                0
            }
        }
    }

    /// `CxSetDisabled`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_disabled(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::cu_misc::set_disabled(
                    &mut ee_sim::units::cu_body::game::Game::default(),
                    p as u64,
                    b(a[0]),
                    l(a[1]) as i64,
                );
                0
            }
        }
    }

    /// `CxStartAction`.
    #[allow(unused_variables)]
    pub(crate) fn cx_start_action(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::cu_body::start_action(
                    &mut ee_sim::units::cu_body::game::Game::default(),
                    p as u64,
                    l(a[0]) as i64,
                );
                0
            }
        }
    }

    /// `CxHalt`.
    #[allow(unused_variables)]
    pub(crate) fn cx_halt(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::cu_misc::halt(&mut ee_sim::units::cu_body::game::Game::default(), p as u64);
                0
            }
        }
    }

    /// `CxSetBuilt`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_built(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, _) = pad(a, f);
        ee_sim::units::cu_body::game::set_built_with_input(
            p as u64,
            l(a[0]) != 0,
            l(a[1]) != 0,
            l(a[2]) == 1,
            crate::gamecpp::unit_ai_host::replant,
        );
        0
    }

    /// `CxSetIsTinted`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_is_tinted(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        {
            {
                cx().mIsTinted = b(a[0]);
                0
            }
        }
    }

    /// `CxTakeOffMap`.
    #[allow(unused_variables)]
    pub(crate) fn cx_take_off_map(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::cu_misc::take_off_map(&mut ee_sim::units::cu_body::game::Game::default(), p as u64);
                0
            }
        }
    }

    /// `CxSetHitPoints`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_hit_points(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::eu_body::game::set_hit_points(v(p) as usize as u64, l(a[0]) as i64);
                0
            }
        }
    }

    /// `CxSetOpenFraction`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_open_fraction(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        {
            {
                cx().mOpenFraction = f[0];
                0
            }
        }
    }

    /// `CxWaypointCount`.
    #[allow(unused_variables)]
    pub(crate) fn cx_waypoint_count(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let list = rec::at_head_mut::<ee_sim::world::unit::Unit>(p, 0).waypoints.as_deref();
        list.map_or(0, |l| l.len() as i64)
    }

    // The game operation ABI still returns status 7 for a missing path.
    const NO_WAYPOINT: i64 = 7;

    /// `CxNextWaypoint`.
    #[allow(unused_variables)]
    pub(crate) fn cx_next_waypoint(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        if advance_waypoint(p as u64) {
            0
        } else {
            NO_WAYPOINT
        }
    }

    /// `CxGetPathStart`.
    #[allow(unused_variables)]
    pub(crate) fn cx_get_path_start(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let start =
            rec::at_head_mut::<ee_sim::world::unit::Unit>(p, 0).waypoints.as_deref().and_then(|l| l.path_start());
        match start {
            Some((point, length)) => {
                let out = at::<Ge3DPoint>(a[0]);
                (out.x, out.y, out.z) = (point[0], point[1], point[2]);
                if a[1] != 0 {
                    *at::<f32>(a[1]) = length;
                }
                0
            }
            None => NO_WAYPOINT,
        }
    }

    /// `CxDropPath`.
    #[allow(unused_variables)]
    pub(crate) fn cx_drop_path(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_units_waypoints_drop(p as u64);
                0
            }
        }
    }

    /// `CxSet2DPosition`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set2_d_position(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        {
            {
                cx().mU0DC = *at::<U2DPointFloat>(a[0]);
                0
            }
        }
    }

    /// `CxU0DC`.
    #[allow(unused_variables)]
    pub(crate) fn cx_u0_dc(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        std::ptr::addr_of_mut!(cx().mU0DC) as i64
    }

    /// `GroupTell`.
    #[allow(unused_variables)]
    pub(crate) fn group_tell(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_units_group_tell(
            v(p).cast(),
            core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
            *at::<[f32; 3]>(a[1]),
        );
        0
    }

    pub(crate) fn cx_set_launcher_class(unit: P, class: P) {
        let id = rec::try_with_class(class, ee_sim::world::UnitClass::id);
        rec::cx(unit).mLauncherClass = id;
    }

    /// `CxSetOwner`.
    pub(crate) fn cx_set_owner(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, _) = pad(a, f);
        ee_sim::units::u12a_small::set_owner(&mut ee_sim::units::cu_body::game::Game::default(), p as u64, a[0] as u64);
        0
    }

    /// `CxSetGoal`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_goal(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            {
                ee_units_unit_set_goal(p as u64, a[0] as u64, b(a[1]), l(a[2]) as i32);
                0
            }
        }
    }

    /// `CxSetVelocity`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_velocity(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        ee_units_cu_set_velocity(rec::at_head_mut(rec::un_fields(p) as P, 0), rec::cx(p), f[0]);
        0
    }

    /// `CxSetProjectileStart`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_projectile_start(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        {
            {
                cx().mProjectileStart = *at::<Ge3DPoint>(a[0]);
                0
            }
        }
    }

    /// `CxSetLocation`.
    pub(crate) fn cx_set_location(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, _) = pad(a, f);
        let at = *at::<Ge3DPoint>(a[0]);
        ee_sim::units::u12a_small::game::cu_set_location(p as u64, at.x, at.y, at.z, b(a[1]));
        0
    }

    /// `CxSetHeight`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_height(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        {
            {
                cx().mHeight = f[0];
                0
            }
        }
    }

    /// `CxSetFlightTime`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_flight_time(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        {
            {
                cx().mFlightTime = l(a[0]);
                0
            }
        }
    }

    /// `CxSetOrientation`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_orientation(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        {
            {
                cx().mOrientation = GeOrientation { yaw: f[0], pitch: f[1], roll: f[2] };
                0
            }
        }
    }

    /// `CxPlayEffect`.
    #[allow(unused_variables)]
    pub(crate) fn cx_play_effect(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::cu_misc::play_effect(
                    &mut ee_sim::units::cu_body::game::Game::default(),
                    p as u64,
                    l(a[0]) as i64,
                );
                0
            }
        }
    }

    /// `PlayUnitEffect`.
    #[allow(unused_variables)]
    pub(crate) fn play_unit_effect(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::ucp_people::game::play_effect(p as u64, l(a[0]) as i32);
                0
            }
        }
    }

    /// `CxSightOffHere`.
    #[allow(unused_variables)]
    pub(crate) fn cx_sight_off_here(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::unit_calls::game::sight_here(p as u64, false);
                0
            }
        }
    }

    /// `CxSightOnHere`.
    #[allow(unused_variables)]
    pub(crate) fn cx_sight_on_here(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::unit_calls::game::sight_here(p as u64, true);
                0
            }
        }
    }

    /// `CxSetSight`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_sight(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        {
            {
                cx().mSight = f[0];
                0
            }
        }
    }

    /// `CxIsProtected`.
    #[allow(unused_variables)]
    pub(crate) fn cx_is_protected(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        {
            {
                let c = cx();
                (c.mIsDisabled && (c.mDisabledReason == 0x1a || c.mDisabledReason == 0x1c)) as i64
            }
        }
    }

    /// `CxSetIsDeletable`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_is_deletable(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        {
            {
                cx().mIsDeletable = b(a[0]);
                0
            }
        }
    }

    /// `CxAreaEffectsAdd`.
    pub(crate) fn cx_area_effects_add(
        owner: &crate::sim_world::WorldCell,
        records: &ee_sim::tech::area_records::AreaRecords,
        p: P,
        effect: ee_sim::ids::AreaEffectHandle,
    ) {
        ee_screens_ael_add(owner, records, p, effect)
    }

    /// `CxAreaEffectsRemove`.
    pub(crate) fn cx_area_effects_remove(
        owner: &crate::sim_world::WorldCell,
        records: &ee_sim::tech::area_records::AreaRecords,
        p: P,
        kind: i32,
    ) {
        ee_screens_ael_remove(owner, records, p, kind);
    }

    /// `CombatFindDrop`.
    #[allow(unused_variables)]
    pub(crate) fn combat_find_drop(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_units_cgq_find_drop_location(p as u64, a[0] as u64, &mut *at::<[f32; 3]>(a[1])) as i64
    }

    /// `NewAttackGround`.
    #[allow(unused_variables)]
    pub(crate) fn new_attack_ground(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            {
                let t = *at::<Ge3DPoint>(a[0]);
                ee_sim::units::goal_calls::attack_ground(b(a[1]), [t.x, t.y, t.z]) as i64
            }
        }
    }

    /// `NewAttackUnit`.
    #[allow(unused_variables)]
    pub(crate) fn new_attack_unit(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            ee_sim::units::goal_calls::attack(b(a[1]), p as u64, a[0] as u64, b(a[2])) as i64
        }
    }

    /// `NewCastCalamity`.
    #[allow(unused_variables)]
    pub(crate) fn new_cast_calamity(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            ee_sim::units::goal_calls::calamity(b(a[4]), p as u64, a[0] as u64, [l(a[1]), l(a[2])], l(a[3])) as i64
        }
    }

    /// `NewLocation`.
    #[allow(unused_variables)]
    pub(crate) fn new_location(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            {
                let t = *at::<Ge3DPoint>(a[0]);
                ee_units_goal_new_location(b(a[1]), t.x, t.y, t.z, b(a[2]), b(a[3]), f[0], b(a[4]), a[5] as u8) as i64
            }
        }
    }

    /// `UcActionChanged`.
    #[allow(unused_variables)]
    pub(crate) fn uc_action_changed(p: P, a: &[i64], _: &[f32]) -> i64 {
        ee_sim::units::uck_kinds::game::action_changed(p as u64, a.first().copied().unwrap_or(0) as usize as u64);
        0
    }

    /// `UcIsLandBuilding`.
    #[allow(unused_variables)]
    pub(crate) fn uc_is_land_building(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_sim::units::cls_dispatch::class_is_land_building(p as u64) as i64
    }

    /// `UcGroundLocation`.
    #[allow(unused_variables)]
    pub(crate) fn uc_ground_location(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let pt = at::<Ge3DPoint>(a[0]);
        let mut point = [pt.x, pt.y, pt.z];
        ee_sim::units::uck_dispatch::game::ground_location(p as u64, &mut point);
        [pt.x, pt.y, pt.z] = point;
        0
    }

    /// `UcCreateUnit`.
    #[allow(unused_variables)]
    pub(crate) fn uc_create_unit(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_sim::units::uck_dispatch::game::create_unit(p as u64, a[4] as u64, [l(a[0]), l(a[1])], l(a[2]), b(a[3]))
    }

    /// `UcPlayCreationEffect`.
    #[allow(unused_variables)]
    pub(crate) fn uc_play_creation_effect(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            {
                let effect = rec::uc_links(p).mCreationEffect.raw();
                if effect != 0 {
                    super::super::fx_world::ee_gamecpp_fw_unit_effect(
                        effects(),
                        core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                        v(effect),
                        std::ptr::null_mut(),
                        false,
                        0,
                        0,
                    );
                }
                0
            }
        }
    }

    /// `UcLastLinkedCarrier`.
    #[allow(unused_variables)]
    pub(crate) fn uc_last_linked_carrier(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let last = ee_sim::units::uc_rest::game::last_linked(a[0] as u64) as i64;
        rec::unit_handle_opt(rec::cx(last as P).mPreviousPart) as i64
    }

    /// `UcLastLinked`.
    #[allow(unused_variables)]
    pub(crate) fn uc_last_linked(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_sim::units::uc_rest::game::last_linked(a[0] as u64) as i64
    }

    /// `PlCanAfford`.
    #[allow(unused_variables)]
    pub(crate) fn pl_can_afford(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let r = refs(p);
        i64::from(r.can_afford(a[0] as u64, l(a[1]), l(a[2])))
    }

    /// `PlPay`.
    #[allow(unused_variables)]
    pub(crate) fn pl_pay(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_units_player_pay(
                    v(p),
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                    l(a[1]),
                    f[0],
                );
                0
            }
        }
    }

    /// `PlAddWonder`.
    #[allow(unused_variables)]
    pub(crate) fn pl_add_wonder(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, _f) = pad(a, f);
        let r = refs(p);
        ee_sim::units::player::with_ref(&r, |p| p.add_wonder(a[0] as u64, b(a[1])));
        0
    }

    /// `PlDeselect`.
    #[allow(unused_variables)]
    pub(crate) fn pl_deselect(owner: &crate::sim_world::WorldCell, p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_sim::units::selection::deselect_unit(
            &mut ee_sim::units::group_host::GameGroups::for_owner(owner),
            p as u64,
            a[0] as u64,
        );
        0
    }

    /// `PlLoadClassMedia`.
    #[allow(unused_variables)]
    pub(crate) fn pl_load_class_media(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live objects the caller passed
        {
            {
                ee_sim::units::player_rest::media_check(
                    &mut ee_sim::units::player_rest::game::Game,
                    p as u64,
                    l(a[0]),
                    false,
                );
                0
            }
        }
    }

    /// `WorldAddr`.
    #[allow(unused_variables)]
    pub(crate) fn world_addr(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        rec::g_world() as i64
    }

    /// `WorldCurrentPlayer`.
    #[allow(unused_variables)]
    pub(crate) fn world_current_player(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        map::local_player() as i64
    }

    /// `WorldUnit`.
    #[allow(unused_variables)]
    pub(crate) fn world_unit(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        map::world_unit(a[0] as u32 as i64) as i64
    }

    /// `MapTile`.
    #[allow(unused_variables)]
    pub(crate) fn map_tile(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        map::map_tile(map::world_map(), l(a[0]) as i64, l(a[1]) as i64) as i64
    }

    /// `MeshValidTile`.
    #[allow(unused_variables)]
    pub(crate) fn mesh_valid_tile(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        rast::world_terrain().is_valid_tile(l(a[0]) as u32, l(a[1]) as u32) as i64
    }

    /// `MeshIsSpaceMap`.
    #[allow(unused_variables)]
    pub(crate) fn mesh_is_space_map(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        rast::world_terrain().is_space_map() as i64
    }

    /// `ContinentOfUnit`.
    #[allow(unused_variables)]
    pub(crate) fn continent_of_unit(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        i64::from(continents().unit_region_id(p as u64, AI_PATH_NON_SPACE))
    }

    /// `ContinentOfTile`.
    #[allow(unused_variables)]
    pub(crate) fn continent_of_tile(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        i64::from(continents().region_id(l(a[0]), l(a[1]), AI_PATH_NON_SPACE))
    }

    /// `ViewportInverseApply`.
    #[allow(unused_variables)]
    pub(crate) fn viewport_inverse_apply(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let inverse = rast::game_viewport_ref().camera_inverse;
        *at::<Ge3DPoint>(a[1]) = inverse.apply_point(*at::<Ge3DPoint>(a[0]));
        0
    }

    /// `Verify`.
    #[allow(unused_variables)]
    pub(crate) fn verify(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            {
                verify_at(a[0] != 0, a[1]);
                0
            }
        }
    }

    /// `EffUnit`.
    #[allow(unused_variables)]
    pub(crate) fn eff_unit(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            super::super::fx_world::ee_gamecpp_fw_unit_effect(
                effects(),
                v(p),
                core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                core::ptr::with_exposed_provenance_mut::<u32>(a[1] as usize),
                b(a[2]),
                a[3] as i32,
                a[4] as i32,
            ) as i64
        }
    }

    /// `EffBetweenUnits`.
    #[allow(unused_variables)]
    pub(crate) fn eff_between_units(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            super::super::fx_world::ee_gamecpp_fw_between_units(
                effects(),
                v(p),
                core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                core::ptr::with_exposed_provenance_mut::<c_void>(a[1] as usize),
                core::ptr::with_exposed_provenance_mut::<u32>(a[2] as usize),
            ) as i64
        }
    }

    /// `EffAt`.
    #[allow(unused_variables)]
    pub(crate) fn eff_at(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            super::super::fx_world::ee_gamecpp_fw_unit_to_point(
                effects(),
                v(p),
                core::ptr::with_exposed_provenance::<Ge3DPoint>(a[0] as usize),
                core::ptr::with_exposed_provenance_mut::<c_void>(a[1] as usize),
                core::ptr::with_exposed_provenance_mut::<u32>(a[2] as usize),
                a[3] as i32,
            ) as i64
        }
    }

    /// `EffPlaced`.
    #[allow(unused_variables)]
    pub(crate) fn eff_placed(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            super::super::fx_world::ee_gamecpp_fw_placed(
                effects(),
                core::ptr::with_exposed_provenance::<Ge3DPoint>(a[0] as usize),
                core::ptr::with_exposed_provenance_mut::<c_void>(a[1] as usize),
                core::ptr::with_exposed_provenance_mut::<u32>(a[2] as usize),
            ) as i64
        }
    }

    /// `EffBetween`.
    #[allow(unused_variables)]
    pub(crate) fn eff_between(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            super::super::fx_world::ee_gamecpp_fw_between(
                effects(),
                core::ptr::with_exposed_provenance::<Ge3DPoint>(a[0] as usize),
                core::ptr::with_exposed_provenance::<Ge3DPoint>(a[1] as usize),
                core::ptr::with_exposed_provenance_mut::<c_void>(a[2] as usize),
                core::ptr::with_exposed_provenance_mut::<u32>(a[3] as usize),
            ) as i64
        }
    }

    /// `EffDestroy`.
    #[allow(unused_variables)]
    pub(crate) fn eff_destroy(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            {
                ee_gfx_manager_destroy(effects(), a[0] as u32);
                0
            }
        }
    }

    /// `EffGet`.
    #[allow(unused_variables)]
    pub(crate) fn eff_get(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_gfx_manager_find(effects(), a[0] as u32) as i64
    }

    /// `EffKindOf`.
    #[allow(unused_variables)]
    pub(crate) fn eff_kind_of(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        effect_record(p).kind as i32 as i64
    }

    /// `EffFinishDamaged`.
    #[allow(unused_variables)]
    pub(crate) fn eff_finish_damaged(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        {
            {
                effect_record(p).damaged.finished = true;
                0
            }
        }
    }

    /// `SoundObjectGet`.
    #[allow(unused_variables)]
    pub(crate) fn sound_object_get(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        crate::preload_media::sound_get(l(a[0]) as u32) as i64
    }

    /// `SoPlayNode`.
    pub(crate) fn so_play_node(p: P, _: &[i64], f: &[f32]) -> i64 {
        let Some(row) = crate::preload_media::sound_obj(p) else { return 0 };
        let (_, f) = pad(&[], f);
        ee_audio::sound::managerobj::ee_sound_manager_play_node(
            sound_manager(),
            row.sample(),
            f[0],
            f[1],
            f[2],
            row.fields().mLooping,
        ) as i64
    }

    fn play_sample(p: P, f: &[f32], once: bool) -> i64 {
        let Some(row) = crate::preload_media::sound_obj(p) else { return i64::from(u32::MAX) };
        let (_, f) = pad(&[], f);
        i64::from(ee_audio::sound::managerobj::ee_sound_manager_play(
            sound_manager(),
            row.sample(),
            f[0],
            f[1],
            f[2],
            !once && row.fields().mLooping,
        ))
    }

    pub(crate) fn so_play(p: P, _: &[i64], f: &[f32]) -> i64 {
        play_sample(p, f, false)
    }

    pub(crate) fn so_play_once(p: P, _: &[i64], f: &[f32]) -> i64 {
        play_sample(p, f, true)
    }

    pub(crate) fn sound_unload_sample(p: P, _: &[i64], _: &[f32]) -> i64 {
        if let Some(row) = crate::preload_media::sound_obj(p) {
            ee_audio::sound::managerobj::ee_sound_manager_unload(sound_manager(), row.sample());
        }
        0
    }

    /// `SoundStop`.
    #[allow(unused_variables)]
    pub(crate) fn sound_stop(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_audio::sound::managerobj::ee_sound_manager_stop_node(sound_manager(), p, b(a[0]));
        0
    }

    /// `SoSetParams`.
    #[allow(unused_variables)]
    pub(crate) fn so_set_params(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_audio::sound::managerobj::ee_sound_manager_node_set_parameters(sound_manager(), p, f[0], f[1], f[2]);
        0
    }

    /// `NodeReference`.
    #[allow(unused_variables)]
    pub(crate) fn node_reference(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_audio::sound::objects::ee_sound_node_reference(p);
        0
    }

    /// `NodeDereference`.
    #[allow(unused_variables)]
    pub(crate) fn node_dereference(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        ee_audio::sound::objects::ee_sound_node_dereference(p);
        0
    }

    /// `SoCalamityParams`.
    #[allow(unused_variables)]
    pub(crate) fn so_calamity_params(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let out = ee_units_uu_compute_sound(f[0], *at::<[f32; 3]>(a[0]));
        *at::<f32>(a[1]) = out[0];
        *at::<f32>(a[2]) = out[1];
        *at::<f32>(a[3]) = out[2];
        0
    }

    /// `ModelPart0`.
    #[allow(unused_variables)]
    pub(crate) fn model_part0(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // (the model's handle as the operation's integer)
        ee_sim::geom::model_handle::ModelHandle::raw_of(Gobj(p).model(0)) as i64
    }

    /// `CxIsColor`.
    #[allow(unused_variables)]
    pub(crate) fn cx_is_color(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        (cx().mColor == GeColor { red: f[0], green: f[1], blue: f[2] }) as i64
    }

    /// `CxSetColor`.
    #[allow(unused_variables)]
    pub(crate) fn cx_set_color(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        let cx = || rec::cx(p);
        {
            {
                cx().mColor = GeColor { red: f[0], green: f[1], blue: f[2] };
                0
            }
        }
    }

    /// `FileOpenRead`.
    #[allow(unused_variables)]
    pub(crate) fn file_open_read(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        CppFile(v(p)).open(FILE_ACCESS_READ);
        0
    }

    /// `FileClose`.
    #[allow(unused_variables)]
    pub(crate) fn file_close(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        CppFile(v(p)).close();
        0
    }

    /// `FileReadULong`.
    #[allow(unused_variables)]
    pub(crate) fn file_read_u_long(p: P, a: &[i64], f: &[f32]) -> i64 {
        let (a, f) = pad(a, f);
        // SAFETY: the C++ case's call, over the live out value the caller passed
        CppFile(v(p)).read_u32(super::super::records::at_head_mut::<u32>(a[0] as usize, 0)) as i64
    }

    /// `CxEffectHeight`.
    #[allow(unused_variables)]
    pub(crate) fn cx_effect_height_f(p: P, a: &[i64], f: &[f32]) -> f64 {
        let (a, f) = pad(a, f);
        f64::from(ee_sim::units::cu_more::effect_height(
            &mut ee_sim::units::cu_body::game::Game::default(),
            p as u64,
            b(a[0]),
        ))
    }

    /// `CxMaxVelocity`.
    #[allow(unused_variables)]
    pub(crate) fn cx_max_velocity_f(p: P, a: &[i64], f: &[f32]) -> f64 {
        let (a, f) = pad(a, f);
        rec::read_unit(rec::UnitKey::Handle(p), |world, unit| {
            if let Some(group) = unit.complex.mActiveGroup.and_then(|id| world.groups().get(id)) {
                if group.fields.mMovesTogether {
                    return Some(f64::from(group.fields.mSpeed));
                }
            }
            let stats = world.upgrade(ee_sim::ids::StatsHandle::opt_u64(unit.unit.mStats))?;
            Some(f64::from(stats.fields.mMaxVelocity))
        })
        .expect("live unit velocity")
    }

    /// `UcHeightAt`.
    #[allow(unused_variables)]
    pub(crate) fn uc_height_at_f(p: P, a: &[i64], f: &[f32]) -> f64 {
        let (a, f) = pad(a, f);
        {
            {
                let t = *at::<Ge3DPoint>(a[1]);
                f64::from(ee_units_ucn_height_at(p as u64, a[0] as u64, t.x, t.y, t.z))
            }
        }
    }

    /// `TileHeight`.
    #[allow(unused_variables)]
    pub(crate) fn tile_height_f(p: P, a: &[i64], f: &[f32]) -> f64 {
        let (a, f) = pad(a, f);
        f64::from(map::tile_height(p))
    }

    /// `MeshZ`.
    #[allow(unused_variables)]
    pub(crate) fn mesh_z_f(p: P, a: &[i64], f: &[f32]) -> f64 {
        let (a, f) = pad(a, f);
        f64::from(rast::world_terrain().mesh_z(f[0], f[1]))
    }

    /// `MeshGetZ`.
    #[allow(unused_variables)]
    pub(crate) fn mesh_get_z_f(p: P, a: &[i64], f: &[f32]) -> f64 {
        let (a, f) = pad(a, f);
        f64::from(rast::world_terrain().z(l(a[0]) as u32, l(a[1]) as u32))
    }

    /// `AeRadius`.
    pub(crate) fn ae_radius_f(records: &ee_sim::tech::area_records::AreaRecords, p: P) -> f32 {
        ee_screens_ae_radius(records, p)
    }

    /// `SoVolume`.
    #[allow(unused_variables)]
    pub(crate) fn so_volume_f(p: P, a: &[i64], f: &[f32]) -> f64 {
        let (a, f) = pad(a, f);
        f64::from(crate::preload_media::sound_fields(p).mVolume)
    }

    /// `GeModelRadius`.
    #[allow(unused_variables)]
    pub(crate) fn ge_model_radius_f(p: P, a: &[i64], f: &[f32]) -> f64 {
        let (a, f) = pad(a, f);
        f64::from(model_radius(ee_sim::geom::model_handle::ModelHandle::from_raw(p as u64), a[0] as u32 as usize))
    }

    /// `UnStatsAttack`.
    #[allow(unused_variables)]
    pub(crate) fn un_stats_attack_f(p: P, a: &[i64], f: &[f32]) -> f64 {
        let (a, f) = pad(a, f);
        f64::from(rec::stats(ee_sim::ids::StatsHandle::opt_raw(rec::un(p).mStats)).mAttack)
    }

    /// `VariantQuakeFactor`.
    #[allow(unused_variables)]
    pub(crate) fn variant_quake_factor_f(p: P, a: &[i64], f: &[f32]) -> f64 {
        let (a, f) = pad(a, f);
        let variant = rec::at_head_mut::<ee_data::tables::EeDataGameVariantFields>(
            ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::GameVariants, l(a[0]) as usize) as P,
            0,
        );
        f64::from(variant.mEarthquakeDamageFactor)
    }
}
