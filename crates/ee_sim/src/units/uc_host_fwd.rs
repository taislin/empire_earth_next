//! The class host's statements whose callee has a Rust body now (the units' lane, round 21): `ee_units_uc_host`'s
//! cases (EEUnitClass.cpp) that only called a goal's Rust entry points (EEUnitGoal's members are one call each, its
//! `New*` makers too), set a member of a unit's record (EEUnit.h's inline setters) or read the world table, the
//! effects, the store or another Rust body, are answered here before the C++ host is asked; their cases left the
//! host's switch. Each answer is the original statement on the same objects.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]
// a constant not in scope would be a binding pattern: refuse it
#![deny(unreachable_patterns, non_snake_case)]

use std::os::raw::c_void;
use std::ptr::null_mut;

use crate::combat::goal_attack::attack_of;
use crate::combat::goal_dispatch::{EE_COMBAT_GOAL_NEW_ATTACK, EE_COMBAT_GOAL_NEW_GROUND, EE_COMBAT_GOAL_SET_TARGET};
use crate::unit_ids::EEUnitGoalKind as K;
use crate::units::goal_calls::{
    ee_units_goal_location_point_any, ee_units_goal_new_call, ee_units_goal_new_io, ee_units_goal_new_location,
    ee_units_goal_new_point, ee_units_goal_point, ee_units_location_goal_set_point,
};
use crate::units::host_fwd::{destroy_effect, unit_model_state, world_float};
use crate::units::rec::{with_tile_mut, with_unit, with_unit_mut};
use crate::units::rust_goal::*;
use crate::units::uu::UuHost;
use crate::units::uu_host::Game;
use crate::world::view::{ClassView, WorldRead, WorldView};

use crate::units::uc_anim::*;
use crate::units::uc_body::*;
use crate::units::uc_create::*;
use crate::units::uc_media::*;
use crate::units::uc_produce::*;
use crate::units::uc_rest::*;
use crate::units::uca_air::*;
use crate::units::ucb_gate::*;
use crate::units::ucb_release::*;
use crate::units::ucg_ground::*;
use crate::units::ucp_people::*;
use crate::units::ucs_impact::*;
use crate::units::ucs_shots::*;
use crate::units::ucx_transports::*;

fn ptr_ref<T>(addr: u64) -> *const T {
    std::ptr::with_exposed_provenance(addr as usize)
}

fn ptr_mut<T>(addr: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(addr as usize)
}

fn p(h: u64) -> *mut c_void {
    ptr_mut(h)
}

/// `goal->mKind` (0 for none)
fn kind(goal: u64) -> u8 {
    crate::units::goal_obj::goal_kind_at(goal as usize)
}

/// `EERustGoalCast(goal, kind)`: the goal when it is of `kind`, else 0
fn cast(goal: u64, k: K) -> u64 {
    if kind(goal) == k as u8 {
        goal
    } else {
        0
    }
}

/// `EEGoalHasLocation(goal)`: a location or heal goal
fn has_location(goal: u64) -> i64 {
    let k = kind(goal);
    i64::from(goal != 0 && (k == K::kGoalLocation as u8 || k == K::kGoalHealUnit as u8))
}

/// `goal->Call(op, a, b)` (no answer block)
fn call(op: i32, goal: u64, a: u64, b: u64) -> i64 {
    crate::units::goal_obj::invoke(goal, op, (a, b))
}

/// `goal->GetGoalLocation(f)` / `GetDestination(unit, f)`: the point operation seeded with `f[0..3]`
fn point(op: i32, goal: u64, unit: u64, f: &mut [f32; 4]) -> i64 {
    let mut io = EeUnitsGoalIo::default();
    io.f[..3].copy_from_slice(&f[..3]);
    crate::units::goal_obj::invoke_io(goal, op, (unit, 0), &mut io);
    f[..3].copy_from_slice(&io.f[..3]);
    0
}

/// `ee_units_unit_set_goal(unit, goal, 0, 0)` (the units' `SetGoal(goal)`)
fn set_goal(unit: u64, goal: u64) -> i64 {
    crate::units::goals::ee_units_unit_set_goal(unit, goal, false, 0);
    0
}

/// `EEUGRust::NewAttackGround(point, arg)`
fn new_ground(f: &[f32; 4], arg: bool) -> u64 {
    ee_units_goal_new_point(K::kGoalAttackGround as u8, arg, EE_COMBAT_GOAL_NEW_GROUND, f[0], f[1], f[2])
}

/// `EEUGRust::NewUnloadTransport(transport, x, y, false)`
fn new_unload(transport: u64, x: i64, y: i64) -> i64 {
    crate::units::goal_spec::make(&crate::units::goal_spec::GoalPlan {
        kind: K::kGoalUnloadTransport as u8,
        arg: false,
        op: EE_UNITS_GOAL_NEW_UNLOAD,
        a: transport,
        b: 0,
        i: [x as i32 as i64, y as i32 as i64, 0, 0],
        f: [0.0; 4],
        group_movement: None,
    }) as i64
}

/// Runs `f` under a `WorldRead` token (class bodies run on the simulation thread while the world is held).
fn with_read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
    crate::units::uu_host::read(f)
}

/// Runs `f` on a live `ClassView` (None when `class == 0`).
fn read_class<R>(class: u64, f: impl FnOnce(&ClassView<'_>) -> R) -> Option<R> {
    if class == 0 {
        return None;
    }
    crate::units::uu_host::class_read(class, |k| Some(f(&k)))
}

/// Runs `f` on a live `PlayerView` (None when `player == 0`).
fn read_player<R>(player: u64, f: impl FnOnce(&crate::world::view::PlayerView<'_>) -> R) -> Option<R> {
    if player == 0 {
        return None;
    }
    crate::units::uu_host::player_read(player, |p| Some(f(&p)))
}

/// `player->mTechnologies->Get(id)`'s answer `f` (None: no player, tree or node)
fn tech_node<R>(player: u64, id: i64, f: impl FnOnce(&crate::world::tech_view::NodeView<'_>) -> R) -> Option<R> {
    read_player(player, |p| p.tech_tree()?.node(id).map(|n| f(&n))).flatten()
}

/// A node's `mData->mUnitClass` (None: no data)
fn node_unit_class(n: &crate::world::tech_view::NodeView<'_>) -> Option<i32> {
    Some(n.data()?.mUnitClass)
}

/// The live node `node`'s `mButton`
fn node_button(node: u64) -> Option<*mut c_void> {
    crate::units::rec::with_node(node, |n| n.fields().mButton.cast())
}

/// `player->IsHuman()`: its kind tag (player_kind.rs)
fn is_human(player: u64) -> i64 {
    i64::from(crate::units::player_kind::kind_of(player) == crate::units::player_kind::EeUnitsPlayerKindTag::Human)
}

/// `gWorld.mInCinematic`
fn in_cinematic() -> Option<bool> {
    with_read(|t| Some(WorldView::global(t)?.in_cinematic()))
}

/// `gWorld.GetCurrentPlayer()`'s handle
fn current_player() -> Option<u64> {
    with_read(|t| {
        let w = WorldView::global(t)?;
        Some(w.player(w.current_player_index() as usize).map_or(0, |pl| pl.handle()))
    })
}

/// `CreateUnitEffect` ignoring its output handle.
fn unit_effect(unit: u64, effect: u64, keeps_unit: bool) -> i64 {
    use crate::world::effects::{effects, EffectPlace, EffectRequest};
    let place = EffectPlace::Unit { unit, keeps_unit, tag_point: 0, goal_index: 0 };
    i64::from(effects().create(&EffectRequest { graphic_effect: effect, place }).result)
}

/// `CreateEffectBetweenUnits` ignoring its output handle.
fn between_units(from: u64, to: u64, effect: u64) -> i64 {
    use crate::world::effects::{effects, EffectPlace, EffectRequest};
    let place = EffectPlace::BetweenUnits { from, to };
    i64::from(effects().create(&EffectRequest { graphic_effect: effect, place }).result)
}

/// `EEGraphicEffect::Get(index)`
fn graphic_effect(index: u32) -> u64 {
    crate::world::effects::effects().graphic_effect(index)
}

/// The class's effect links (`mAttachedEffect` .. : `GetEffects`' array)
pub(super) fn class_links(class: u64) -> Option<crate::world::unit_class_fields::EeUnitsUnitClassLinks> {
    read_class(class, |k| *k.links())
}

/// Reads an `i32` field at `off` from a `DbUnitClass` row in `ee_data::tables` by its registered address.
fn db_i32(addr: u64, off: usize) -> Option<i32> {
    let bytes = ee_data::tables::object_bytes_by_addr(addr as usize)?;
    Some(i32::from_ne_bytes(bytes.get(off..off + 4)?.try_into().ok()?))
}

/// `player->GetPlayerID()` of a live player
fn player_id(player: u64) -> Option<u32> {
    read_player(player, |p| p.id())
}

/// `gUnitClassTable[index]` (0 for none)
fn class_at(index: usize) -> u64 {
    with_read(|t| ClassView::by_index(t, index).map_or(0, |k| k.handle()))
}

/// `EEGetConversionCost(unit)`: the world table's conversion cost, at most the unit's power (the CBCC record's)
pub(crate) fn conversion_cost(unit: u64) -> i64 {
    use ee_data::world_constants::EEWorldConstant as W;
    let power = with_read(|t| {
        crate::units::rec::unit_view(t, unit).and_then(|u| u.stats()).map_or(0, |s| s.upgrade().fields.mPower)
    });
    let input = crate::combat::EeCombatConversionCostIn {
        cost: crate::units::host_fwd::world_long(W::kWorldConversionFaithCost as u32) as i32,
        power: power as i32,
    };
    i64::from(crate::combat::captured::ee_combat_conversion_cost_captured(&input))
}

pub(super) fn air_sound(class: u64, unit: u64, sound: u64, outs: &mut crate::units::uc_rest::SoundOuts<'_>) {
    crate::units::uc_rest::game::ee_units_uc_rest_sound(
        crate::units::uc_rest::EE_UNITS_UC_SOUND_BASE,
        [class, unit, sound],
        outs,
    );
    let mut cam_out = [0.0f32; 4];
    (crate::host::game().ee_units_uu_host_sound_view)(
        crate::units::uu_world::EE_UNITS_UU_SOUND_CAMERA,
        Some(&[0.0; 3]),
        Some(&mut cam_out),
    );
    let cam = [cam_out[0], cam_out[1], cam_out[2]];
    let (loc, vel) =
        crate::units::host_fwd::with_complex_unit(unit, |u| (u.physical_model.location.m, u.complex.mVelocity))
            .unwrap_or_default();
    crate::units::uu_ffi::doppler_pitch_unnoted(*outs.volume, vel, &loc, cam, outs.pitch);
}

pub(super) fn ballistic(unit: u64, from: [f32; 3], to: [f32; 3], pitch: &mut f32) -> Option<i64> {
    let (launcher_type, player, owner) = crate::units::host_fwd::with_unit_and_class(unit, |world, u, _| {
        let launcher = world.class(u.complex.mLauncherClass?)?;
        Some((
            launcher.fields.mUnitType as usize,
            crate::units::rec::player_handle_in(world, u.rts.mPlayer),
            world.units().handle_of_opt(u.complex.mOwner),
        ))
    })??;
    let stats = crate::units::player_upgrades::at(player, launcher_type);
    Some(i64::from(crate::units::uu_fill::game::ee_units_lf_ballistic_pitch(owner, stats, from, to, pitch) != 0))
}

pub(super) fn animal_id(record: u64) -> Option<i32> {
    let ut = db_i32(record, core::mem::offset_of!(ee_data::tables::DbUnitClass, mUnitType))?;
    ee_data::db_tables::find_animal_id(ut)
}

/// The answer of the class host's statement `op` (None: the C++ host answers it).
#[allow(clippy::too_many_arguments)]
pub(crate) fn uc(op: i32, class: u64, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    let state = || with_unit(unit, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw)).unwrap_or(0);
    let other = a;
    Some(match op {
        // the maps' geometry (ee_game gamecpp unit_map.rs, map.rs; sim round 1): a the map, or the world's
        EE_UNITS_UC_GROUND_POINT => {
            let out = (crate::host::game().ee_units_map_ground_point)(a, [f[0], f[1], f[2]]);
            f[..3].copy_from_slice(&out);
            0
        }
        EE_UNITS_UC_R_SOUND_VOLUME => {
            f[0] = (crate::host::game().ee_units_snd_volume)(a);
            0
        }
        EE_UNITS_UC_R_LOAD_INDICATOR => {
            let fx = graphic_effect(crate::game_ids::EEGraphicEffectID::kGraphicEffectPriestConversionIndiator as u32);
            (crate::host::game().ee_units_fx_media)(fx, true);
            0
        }
        EE_UNITS_UC_R_UNLOAD_INDICATOR => {
            let fx = graphic_effect(crate::game_ids::EEGraphicEffectID::kGraphicEffectPriestConversionIndiator as u32);
            (crate::host::game().ee_units_fx_media)(fx, false);
            0
        }
        EE_UNITS_UC_PLAY_SAMPLE => {
            (crate::host::game().ee_units_snd_play_sample)(a, 0.0, 0.0, 1.0, true, false);
            0
        }
        EE_UNITS_UC_SOUND_NONE => {
            let snd = with_unit(unit, |u| crate::ids::SoundInstanceHandle::opt_raw(u.complex.mSound)).unwrap_or(0);
            (crate::host::game().ee_units_snd_node_op)(snd, 5, 0.0, 0.0, 0.0)
        }
        EE_UNITS_UC_SOUND_SAMPLE => {
            let snd = with_unit(unit, |u| crate::ids::SoundInstanceHandle::opt_raw(u.complex.mSound)).unwrap_or(0);
            (crate::host::game().ee_units_snd_node_op)(snd, 6, 0.0, 0.0, 0.0)
        }
        EE_UNITS_UC_SET_SOUND_PARAMETERS => {
            let snd = with_unit(unit, |u| crate::ids::SoundInstanceHandle::opt_raw(u.complex.mSound)).unwrap_or(0);
            (crate::host::game().ee_units_snd_node_op)(snd, 7, f[0], f[1], f[2])
        }
        EE_UNITS_UC_PLAY_SOUND => {
            (crate::host::game().ee_units_snd_play_sample)(a, f[0], f[1], f[2], false, true);
            0
        }
        EE_UNITS_UC_STOP_SOUND => (crate::host::game().ee_units_snd_node_op)(a as usize, 3, 0.0, 0.0, 0.0),
        EE_UNITS_UC_IS_LOOPING => (crate::host::game().ee_units_snd_node_op)(a as usize, 4, 0.0, 0.0, 0.0),
        EE_UNITS_UC_PLAY_REFERENCED => (crate::host::game().ee_units_snd_play_node)(a, f[0], f[1], f[2]) as i64,
        EE_UNITS_UC_NODE_DEREFERENCE => (crate::host::game().ee_units_snd_node_op)(a as usize, 1, 0.0, 0.0, 0.0),
        EE_UNITS_UC_SOUND_LOAD => {
            (crate::host::game().ee_units_snd_media)(a, true);
            0
        }
        EE_UNITS_UC_SOUND_UNLOAD => {
            (crate::host::game().ee_units_snd_media)(a, false);
            0
        }
        EE_UNITS_UC_EFFECT_LOAD_ID => {
            let fx = graphic_effect(b as i32 as u32);
            (crate::host::game().ee_units_fx_media)(fx, true);
            0
        }
        EE_UNITS_UC_EFFECT_UNLOAD_ID => {
            let fx = graphic_effect(b as i32 as u32);
            (crate::host::game().ee_units_fx_media)(fx, false);
            0
        }
        EE_UNITS_UC_EFFECT_LOAD => {
            (crate::host::game().ee_units_fx_media)(a, true);
            0
        }
        EE_UNITS_UC_EFFECT_UNLOAD => {
            (crate::host::game().ee_units_fx_media)(a, false);
            0
        }
        EE_UNITS_UCP_SOUND_PLAY => {
            (crate::host::game().ee_units_snd_play)(a, f[0], f[1], f[2]);
            0
        }
        EE_UNITS_UCP_PLAY_FULL => {
            (crate::host::game().ee_units_snd_play_sample)(a, 1.0, 0.0, 1.0, false, false);
            0
        }
        EE_UNITS_UCP_TOWER_SOUND_AT => {
            let snd =
                (crate::host::game().ee_units_snd_get)(crate::game_ids::EESoundID::kSoundPriestTowerConvert as u32)
                    as usize as u64;
            let vol = (crate::host::game().ee_units_snd_volume)(snd);
            let loc = [f[0], f[1], f[2]];
            let out = crate::units::uu_ffi::compute_sound(vol, loc);
            f[0] = out[0];
            f[1] = out[1];
            f[2] = out[2];
            0
        }
        EE_UNITS_UCP_PLAY_TOWER_SOUND => {
            let snd =
                (crate::host::game().ee_units_snd_get)(crate::game_ids::EESoundID::kSoundPriestTowerConvert as u32)
                    as usize as u64;
            (crate::host::game().ee_units_snd_play_sample)(snd, f[0], f[1], f[2], false, false);
            0
        }
        EE_UNITS_UC_R_RTS_TILE_ADD | EE_UNITS_UCG_TILE_ADD => {
            // Never take a second world borrow via reference while the tile is live.
            if with_tile_mut(a, |t| t.add_unit_raw(b as u64)).is_some() && b != 0 {
                crate::units::unit_calls::shims::reference(b as usize);
            }
            0
        }
        EE_UNITS_UC_R_RTS_TILE_REMOVE | EE_UNITS_UCG_TILE_REMOVE => {
            if a != 0 {
                let removed = with_tile_mut(a, |t| t.remove_unit_raw(b as u64)).unwrap_or(false);
                if removed && b != 0 {
                    crate::units::unit_calls::shims::dereference(b as usize);
                }
            }
            0
        }
        EE_UNITS_UC_R_CONTINENT_IS_LAND => i64::from(
            crate::astar::objects::with_continent(a, |c| c.category).unwrap_or(0)
                == crate::game_ids::EEAIContinentCategory::kContinentCategoryLand as u8,
        ),
        EE_UNITS_UC_AREA_EFFECT_AT => {
            let (tx, ty, pid) = crate::units::host_fwd::with_unit_and_class(other, |w, u, _| {
                let player = crate::units::rec::player_handle_in(w, u.rts.mPlayer);
                (u.rts.mTileX, u.rts.mTileY, w.player_by_handle(player).map_or(0, |p| p.raw_id()))
            })?;
            crate::ids::AreaEffectHandle::opt_raw((crate::host::game().ee_screens_aem_find)(
                8, tx as f32, ty as f32, pid, false, None,
            )) as i64
        }
        EE_UNITS_UC_PHYSICS_STEP => {
            let kind = crate::units::uc_view::physics_model_kind(class_links(class)?.mPhysicsModel.raw())?;
            crate::units::pm::ee_units_pm_step(kind, p(unit));
            0
        }
        EE_UNITS_UC_SOUND_PARAMETERS => {
            let [v, pan, pitch, _] = f;
            let mut outs = crate::units::uc_rest::SoundOuts { volume: v, pan, pitch };
            crate::units::uck_dispatch::game::sound_params([class, unit, a], &mut outs);
            0
        }
        EE_UNITS_UC_COMPLEX_CREATE => {
            crate::units::u12a_small::game::cu_create_init(class, a, b as u64, c as u32) as i64
        }
        EE_UNITS_UC_LAUNCH_PROJECTILE => {
            let mut pt = [f[0], f[1], f[2]];
            i64::from(
                crate::units::uck_dispatch::game::run_dispatch(
                    crate::units::cls_dispatch::EE_UNITS_BODY_LAUNCH_PROJECTILE,
                    (a, b as u64),
                    (0, 0, 0),
                    Some(&mut pt),
                ) != 0,
            )
        }
        EE_UNITS_UC_CAN_ATTACK_CLASS => {
            i64::from(crate::units::host_fwd::can_attack_class(unit, crate::units::rec::unit_class_handle(a)))
        }
        EE_UNITS_UC_CREATE_DEATH_CLASS_UNIT => {
            let death_cls = crate::world::unit_class::class_id_to_handle(class_links(class)?.mDeathClass);
            let (tx, ty) = with_unit(unit, |u| (u.rts.mTileX, u.rts.mTileY))?;
            let p0_id = with_read(|t| Some(WorldView::global(t)?.player(0)?.id() as i32 as i64))?;
            crate::units::uck_dispatch::game::run_dispatch(
                crate::units::cls_dispatch::EE_UNITS_BODY_CREATE_UNIT,
                (death_cls, 0),
                (0, (tx as u32 as i64) | ((ty as u32 as u64 as i64) << 32), p0_id * 2),
                None,
            );
            0
        }
        EE_UNITS_UC_RESET_TRAIL_TIMER => {
            let fx = class_links(class)?.mTrailEffect.raw() as u64;
            let t = crate::units::uc_view::effect_fields(fx).mTime1 as i32;
            with_unit_mut(unit, |u| {
                if u.complex.mTrailEffectTimer != t {
                    u.complex.mTrailEffectTimer = t;
                }
            });
            0
        }
        EE_UNITS_UCS_SET_BLINK_COLOR => {
            let col = ee_base::math::types::GeColor { red: 0.9, green: 0.0, blue: 0.2 };
            with_unit_mut(other, |u| {
                if u.complex.mColor != col {
                    u.complex.mColor = col;
                }
            });
            0
        }
        EE_UNITS_UCP_PROTECTED_OF => {
            i64::from(crate::units::host_fwd::is_protected(crate::units::rec::complex_handle(other)))
        }
        EE_UNITS_UCP_TILE_SEEN => {
            let player = crate::units::rec::unit_player_handle(unit);
            let t = WorldRead::begin();
            let sees_all = crate::world::view::PlayerView::of(&t, player).is_some_and(|pl| pl.sees_all());
            let seen =
                crate::units::host_fwd::tile_visibility(crate::units::rec::unit_tile_handle(a), player) > 1 || sees_all;
            i64::from(seen)
        }
        EE_UNITS_UCB_R_RANDOM_LOCATION => {
            let center = [f[0], f[1], f[2]];
            let mut out = [f[0], f[1], f[2]];
            (crate::host::game().ee_gamecpp_calamity_class_random_location)(a, &center, &mut out);
            f[0] = out[0];
            f[1] = out[1];
            f[2] = out[2];
            0
        }
        EE_UNITS_UCB_ADD_PENDING => {
            (crate::host::game().ee_rts_eeplayer_add_pending_units)(p(a), false, true);
            0
        }
        EE_UNITS_UCB_ENERGY_WALL => {
            crate::units::uu_body::game::ee_units_ub_body(
                crate::units::uu_body::EE_UNITS_UB_DO_SPACE_ENERGY_WALL,
                crate::units::rec::complex_handle(a),
                0,
                1,
                0,
                0,
            );
            0
        }
        EE_UNITS_UCB_SET_COLOR => {
            let col = if b != 0 {
                ee_base::math::types::GeColor { red: 0.0, green: 1.0, blue: 0.0 }
            } else {
                ee_base::math::types::GeColor { red: 1.0, green: 1.0, blue: 1.0 }
            };
            with_unit_mut(other, |u| {
                if u.complex.mColor != col {
                    u.complex.mColor = col;
                }
            });
            0
        }
        EE_UNITS_UCB_LOCATION_YAW => {
            let orient = ee_base::math::types::GeTransformation { m: crate::units::host_fwd::unit_transform(unit) }
                .orientation();
            f[0] = orient.yaw;
            f[1] = orient.pitch;
            f[2] = orient.roll;
            0
        }
        EE_UNITS_UCB_SET_CARGO_SCALE => {
            let (scale, cruise) = crate::units::host_fwd::with_unit_and_class(other, |w, u, class| {
                let stats = crate::ids::StatsHandle::opt_u64(u.unit.mStats);
                Some((w.upgrade(stats)?.fields.mScale, class?.fields.mCruiseAltitude))
            })??;
            let s = scale * ((f[0] * 0.5) / cruise + 0.5);
            crate::units::host_fwd::set_unit_scale(other, s);
            0
        }
        EE_UNITS_UCA_AIRPLANE_MODEL => {
            let pm = class_links(class)?.mPhysicsModel.raw();
            i64::from(crate::units::uc_view::physics_model_kind(pm).is_some_and(|k| k == 1 || k == 10))
        }
        EE_UNITS_UC_TERRAIN_PITCH => {
            f[0] = (crate::host::game().ee_gamecpp_map_terrain_pitch)(p(a), ptr_ref::<[[f32; 4]; 4]>(b as u64).cast());
            0
        }
        EE_UNITS_UC_TERRAIN_ROLL => {
            f[0] = (crate::host::game().ee_gamecpp_map_terrain_roll)(p(a), ptr_ref::<[[f32; 4]; 4]>(b as u64).cast());
            0
        }
        EE_UNITS_UC_LEVEL_GROUND => {
            let mesh = (crate::host::game().ee_units_map_mesh_handle)(a);
            crate::units::cls_level_host::ee_units_lv_level_ground(
                class,
                mesh,
                b as u32 as u64,
                c as u32 as u64,
                &mut f[0],
            );
            0
        }
        // the players' events (player_events.rs): the converted unit a's player's, from the priest's tile; the
        // transport's player's at (b, c)
        EE_UNITS_UCP_CONVERSION_EVENT => {
            let (o_player, ox, oy, ux, uy) = crate::world::game_hooks::with_world(|w| {
                let o = crate::units::rec::unit_in(w, a)?;
                let u = crate::units::rec::unit_in(w, unit)?;
                Some((
                    crate::units::rec::player_handle_in(w, o.rts.mPlayer),
                    o.rts.mTileX,
                    o.rts.mTileY,
                    u.rts.mTileX,
                    u.rts.mTileY,
                ))
            })?;
            crate::units::host_fwd::add_event(o_player, ox, oy, (ux, uy), 1, -1)
        }
        EE_UNITS_UCX_UNLOAD_EVENT => crate::units::host_fwd::add_event(
            crate::units::rec::unit_player_handle(unit),
            b as i32,
            c as i32,
            crate::units::host_fwd::NO_SOURCE,
            2,
            0x274e,
        ),
        // The calamity manager's class media for player a and the volcano class handle.
        EE_UNITS_UC_CALAMITY_LOAD | EE_UNITS_UC_CALAMITY_UNLOAD => {
            (crate::host::game().ee_units_g_calamity_media)(p(a), b as u32, op == EE_UNITS_UC_CALAMITY_LOAD);
            0
        }
        EE_UNITS_UCB_R_VOLCANO_CLASS => {
            let class = (crate::host::game().ee_units_g_calamity_class)(9);
            class as usize as i64
        }
        EE_UNITS_UCS_DECAL => {
            (crate::host::game().ee_gamecpp_fx_place_impact_decal)(p(unit), f.as_ptr().cast());
            0
        }
        // the weather's IsInStorm(the unit's tile, false, true)
        EE_UNITS_UC_IN_STORM => {
            let (tx, ty) = with_unit(unit, |u| (u.rts.mTileX, u.rts.mTileY))?;
            i64::from((crate::host::game().ee_units_g_in_storm)(tx, ty))
        }
        // `EEReplaceUnit(a, b, class c)` (uu_body.rs)
        EE_UNITS_UCB_REPLACE_UNIT => crate::units::uu_body::game::ee_units_ub_body(
            crate::units::uu_body::EE_UNITS_UB_DO_REPLACE_UNIT,
            a,
            c as u64,
            b as i32 as u32 as i64,
            0,
            0,
        ),
        // `EEComputeSoundParameters(volume, the point f, f[0], f[1], f[2], 4)` (uu_ffi.rs)
        EE_UNITS_UC_R_COMPUTE_SOUND | EE_UNITS_UCP_SOUND_AT => {
            let at = [f[0], f[1], f[2]];
            let volume = if op == EE_UNITS_UC_R_COMPUTE_SOUND { f[3] } else { 1.0 };
            let out = crate::units::uu_ffi::compute_sound(volume, at);
            f[..3].copy_from_slice(&out);
            0
        }
        // `EEGetDopplerPitch(unit a, sound b, &f[0], &f[1], &f[2])`: the pitch of volume f[0] against the camera
        // (`gWorld.mTransformation`'s position; uu_adapt.rs)
        EE_UNITS_UC_R_DOPPLER_PITCH => {
            let m = with_read(|t| Some(WorldView::global(t)?.rts().get().mTransformation.m))?;
            crate::units::uu_adapt::doppler_pitch_of(a, f[0], [m[0][3], m[1][3], m[2][3]], &mut f[2]);
            0
        }
        // the goals' members (EEUnitAI.cpp's one-call bodies)
        EE_UNITS_UC_HEAL_GOAL => cast(state(), K::kGoalHealUnit) as i64,
        EE_UNITS_UC_GOAL_LOCATION | EE_UNITS_UCA_GOAL_LOCATION => point(EE_UNITS_GOAL_LOCATION, a, 0, f),
        EE_UNITS_UCS_GOAL_LOCATION => point(EE_UNITS_GOAL_LOCATION, state(), 0, f),
        EE_UNITS_UC_R_GOAL_DESTINATION | EE_UNITS_UCX_DESTINATION | EE_UNITS_UCA_DESTINATION => {
            point(EE_UNITS_GOAL_DESTINATION, a, unit, f)
        }
        EE_UNITS_UC_GOAL_KIND => i64::from(kind(a)),
        EE_UNITS_UC_ATTACK_TARGET => attack_of(cast(a, K::kGoalAttackUnit)).target as i64,
        EE_UNITS_UCS_ATTACK_TARGET => attack_of(state()).target as i64,
        EE_UNITS_UCA_ATTACK_TARGET => attack_of(a).target as i64,
        EE_UNITS_UCP_CONVERSION_TARGET => attack_of(cast(state(), K::kGoalAttackUnit)).target as i64,
        EE_UNITS_UC_GOAL_SUITS => i64::from(call(EE_UNITS_GOAL_SUITS, a, b as u64, 0) != 0),
        EE_UNITS_UC_GOAL_CLONE => call(EE_UNITS_GOAL_CLONE, a, 0, u64::from(crate::units::goal_obj::goal_b1c(a))),
        EE_UNITS_UC_GOAL_IS_LOAD => i64::from(kind(a) == 7 || kind(a) == 12),
        EE_UNITS_UC_GOAL_ADD_CREATED => {
            call(EE_UNITS_GOAL_ADD_CREATED_UNIT, a, b as u64, 0);
            0
        }
        EE_UNITS_UC_LOAD_CONTAINER => call(EE_UNITS_GOAL_LOAD_FIELDS, cast(a, K::kGoalLoadGarrison), 0, 0),
        EE_UNITS_UC_ADD_LOAD_UNIT => {
            call(EE_UNITS_GOAL_LOAD_ADD_UNIT, cast(a, K::kGoalLoadGarrison), b as u64, 0);
            0
        }
        EE_UNITS_UC_R_GATHER_RESOURCE => call(EE_UNITS_GOAL_GATHER_FIELDS, a, 0, 0),
        EE_UNITS_UC_GOAL_SET_LOCATION => {
            ee_units_location_goal_set_point(a, f[0], f[1], f[2]);
            0
        }
        // `delete goal`: its destructor's DESTROY, then its storage
        EE_UNITS_UC_DELETE_GOAL => {
            if a != 0 {
                call(EE_UNITS_GOAL_DESTROY, a, 0, 0);
                crate::units::goal_obj::dealloc(a);
            }
            0
        }
        EE_UNITS_UC_QUEUED_GOAL => crate::units::goals::ee_units_unit_queued_goal(unit, b as u32 as u32) as i64,
        EE_UNITS_UC_QUEUE_LEN => crate::units::goals::queue_len(unit, b as u32 as usize).unwrap_or(0) as i64,
        EE_UNITS_UC_QUEUE_GOAL => {
            crate::units::goals::with_queue(unit, b as u32 as usize, |q| q.goal(c as usize).unwrap_or(0)).unwrap_or(0)
                as i64
        }
        EE_UNITS_UCB_CLEAR_QUEUE0 => {
            crate::units::goals::clear_queue(other, 0);
            0
        }
        EE_UNITS_UCB_GOAL_WORK | EE_UNITS_UCP_GOAL_WORK => {
            call(EE_UNITS_GOAL_WORK, state(), unit, 0);
            0
        }
        EE_UNITS_UCA_GOAL_STEP => {
            call(EE_UNITS_GOAL_STEP, a, unit, 0);
            0
        }
        EE_UNITS_UCA_GOAL_START_ACTION => call(EE_UNITS_GOAL_START_ACTION, a, 0, 0) as i32 as i64,
        EE_UNITS_UCA_SET_ATTACK_TARGET => {
            call(EE_COMBAT_GOAL_SET_TARGET, a, b as u64, 0);
            0
        }
        EE_UNITS_UCA_GOAL_B1C => i64::from(crate::units::goal_obj::goal_b1c(a)),
        EE_UNITS_UCB_EXPLORE_CAST => cast(a, K::kGoalExplore) as i64,
        EE_UNITS_UCB_ATTACK_CAST => cast(a, K::kGoalAttackUnit) as i64,
        EE_UNITS_UCB_HAS_LOCATION | EE_UNITS_UCA_HAS_LOCATION => has_location(a),
        EE_UNITS_UCA_GOAL_CAST => {
            if a != 0 && i64::from(kind(a)) == b as u8 as i64 {
                a as i64
            } else {
                0
            }
        }
        EE_UNITS_UCA_LOCATION_POINT => {
            let at = ee_units_goal_location_point_any(a);
            f[..3].copy_from_slice(&[at.x, at.y, at.z]);
            0
        }
        EE_UNITS_UCA_PATROL_TILE_X => {
            let target = call(EE_UNITS_GOAL_PATROL_TARGET, a, 0, 0) as u64;
            with_unit(target, |u| u.rts.mTileX as i64).unwrap_or(0)
        }
        EE_UNITS_UCA_PATROL_TILE_Y => {
            let target = call(EE_UNITS_GOAL_PATROL_TARGET, a, 0, 0) as u64;
            with_unit(target, |u| u.rts.mTileY as i64).unwrap_or(0)
        }
        // the new goals (EEUGRust::New*)
        EE_UNITS_UC_NEW_LOCATION => {
            ee_units_goal_new_location(false, f[0], f[1], f[2], true, false, 0.0, false, 0) as i64
        }
        EE_UNITS_UC_NEW_LOCATION_2D => {
            ee_units_goal_new_location(false, f[0], f[1], 0.0, true, false, 0.0, false, 0) as i64
        }
        EE_UNITS_UCA_NEW_LOCATION => {
            ee_units_goal_new_location(b != 0, f[0], f[1], f[2], true, false, 0.0, false, 0) as i64
        }
        EE_UNITS_UC_NEW_GATHER => {
            ee_units_goal_new_io(K::kGoalGather as u8, true, EE_UNITS_GOAL_NEW_GATHER, a, 0, None) as i64
        }
        EE_UNITS_UC_NEW_ATTACK_GROUND => new_ground(f, false) as i64,
        EE_UNITS_UC_NEW_ATTACK_UNIT => {
            ee_units_goal_new_call(K::kGoalAttackUnit as u8, false, EE_COMBAT_GOAL_NEW_ATTACK, other, b as u64, 0, 0, 0)
                as i64
        }
        EE_UNITS_UCG_NEW_UNLOAD_TRANSPORT | EE_UNITS_UCB_NEW_UNLOAD_TRANSPORT => new_unload(other, b, c),
        EE_UNITS_UCS_ATTACK_GROUND | EE_UNITS_UCB_R_ATTACK_GROUND => set_goal(unit, new_ground(f, false)),
        EE_UNITS_UCA_ATTACK_GROUND_GOAL => set_goal(unit, new_ground(f, crate::units::goal_obj::goal_b1c(a))),
        EE_UNITS_UCA_SET_GOAL => set_goal(unit, a),
        // the unit's Rust bodies on a goal's answer
        EE_UNITS_UC_ADD_BUILD_TARGET => {
            use crate::units::{cu_body::game::ee_units_cu_body, cu_cargo::EE_UNITS_CU_DO_ADD_BUILD_TARGET};
            let target = call(EE_UNITS_GOAL_BUILD_FIELDS, cast(b as u64, K::kGoalBuildRepair), 0, 0);
            ee_units_cu_body(EE_UNITS_CU_DO_ADD_BUILD_TARGET, p(other), target, 0, 0);
            0
        }
        EE_UNITS_UC_START_GOAL_ACTION => {
            use crate::units::cu_body::{game::ee_units_cu_body, EE_UNITS_CU_DO_START_ACTION};
            let goal = with_unit(other, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw)).unwrap_or(0);
            let action = call(EE_UNITS_GOAL_START_ACTION, goal, 0, 0) as i32;
            ee_units_cu_body(EE_UNITS_CU_DO_START_ACTION, p(other), action as i64, 0, 0);
            0
        }
        EE_UNITS_UCA_HOME_LOAD => {
            use crate::units::{cu_body::game::ee_units_cu_body, cu_cargo::EE_UNITS_CU_DO_LOAD_CARGO};
            let home =
                p(crate::units::host_fwd::with_world_unit(unit, |w, u| w.units().handle_of_opt(u.complex.mHomeBase))
                    .unwrap_or(0));
            ee_units_cu_body(EE_UNITS_CU_DO_LOAD_CARGO, home, unit as i64, 1, 0);
            0
        }
        EE_UNITS_UC_INVERSE_MAX_VELOCITY => {
            use crate::units::uc_rest::game::ee_units_uc_rest_f;
            f[0] = ee_units_uc_rest_f(EE_UNITS_UC_DO_R_INVERSE_MAX_VELOCITY, null_mut(), p(unit), 0, 0.0, 0.0, 0.0);
            0
        }
        EE_UNITS_UC_UNIT_LOAD_MEDIA => {
            use crate::units::unit_calls::{game::ee_units_unit_call, EE_UNITS_VC_LOAD_MEDIA};
            ee_units_unit_call(EE_UNITS_VC_LOAD_MEDIA, p(a), i64::from(b != 0), 0, 0, 0);
            0
        }
        EE_UNITS_UC_INSERT_UNLISTED => {
            crate::units::us_fill::game::ee_units_store_insert_unlisted_object(a);
            0
        }
        // the effects (world effects.rs: the game's registered ones)
        EE_UNITS_UC_PLACED_EFFECT => {
            use crate::world::effects::{effects, EffectPlace, EffectRequest};
            let at = ee_base::math::types::Ge3DPoint { x: f[0], y: f[1], z: f[2] };
            effects().create(&EffectRequest { graphic_effect: a, place: EffectPlace::Placed { at } });
            0
        }
        EE_UNITS_UC_ATTACHED_EFFECT_ON => {
            unit_effect(a, class_links(class)?.mAttachedEffect.raw() as u64, b != 0);
            0
        }
        EE_UNITS_UC_CREATION_EFFECT_ON | EE_UNITS_UC_WORLD_CREATION_EFFECT_ON => {
            unit_effect(a, class_links(class)?.mCreationEffect.raw() as u64, false);
            0
        }
        EE_UNITS_UC_DEATH_EFFECT_ON => {
            unit_effect(unit, class_links(class)?.mDeathEffect.raw() as u64, false);
            0
        }
        EE_UNITS_UC_TRAIL_EFFECT_ON => {
            unit_effect(unit, class_links(class)?.mTrailEffect.raw() as u64, false);
            0
        }
        EE_UNITS_UC_HORSE_BREATH => {
            between_units(
                unit,
                unit,
                graphic_effect(crate::game_ids::EEGraphicEffectID::kGraphicEffectHorseBreathUnits as u32),
            );
            0
        }
        EE_UNITS_UCP_HAS_ADAPTATION => {
            crate::units::host_fwd::has_power(unit, crate::tech_consts::EECivPowerID::kCivPowerAdaptation as i32)
        }
        EE_UNITS_UCP_DESTROY_CLOAKED_EFFECT => {
            let fx = with_unit(unit, |u| u.complex.mCloaked as u32).unwrap_or(0);
            destroy_effect(fx)
        }
        EE_UNITS_UCP_DESTROY_GROW_EFFECT => {
            let fx = with_unit(unit, |u| u.complex.mGrowTime as u32).unwrap_or(0);
            destroy_effect(fx)
        }
        // the world's
        EE_UNITS_UC_WORLD_FLOAT | EE_UNITS_UC_R_WORLD_FLOAT => {
            f[0] = f32::from_bits(world_float(b as u32, false) as u32);
            0
        }
        EE_UNITS_UC_EXTRA_POPULATION => 1,
        EE_UNITS_UC_IN_CINEMATIC => i64::from(in_cinematic()?),
        EE_UNITS_UC_SEEN_BY_CURRENT => {
            i64::from(crate::combat::cg_query::ee_units_cgq_is_seen_by(unit, current_player()?, true))
        }
        // more Rust bodies (round 21, fork D's second pass)
        EE_UNITS_UC_UPDATE_ROTTING => {
            use crate::units::ucp_people::{game::ee_units_ucp_call, EE_UNITS_UCP_DO_ROTTING_TIME};
            ee_units_ucp_call(EE_UNITS_UCP_DO_ROTTING_TIME, null_mut(), p(unit), 0, 0) as i32 as i64
        }
        EE_UNITS_UC_CONTINUE_PRODUCTION => {
            use crate::units::cu_body::{game::ee_units_cu_body, EE_UNITS_CU_DO_START_PRODUCTION};
            let ready = with_unit(unit, |u| u.complex.mProductionTime == 0 && !u.complex.mBuildQueue.is_empty())
                .unwrap_or(false);
            if ready {
                ee_units_cu_body(EE_UNITS_CU_DO_START_PRODUCTION, p(unit), 0, 0, 0);
            }
            0
        }
        // SetProjectileStart: written only when a coordinate compares unequal (GE3DPoint's operator!=)
        EE_UNITS_UC_SET_PROJECTILE_START => {
            with_unit_mut(other, |u| {
                let s = &mut u.complex.mProjectileStart;
                if s.x != f[0] || s.y != f[1] || s.z != f[2] {
                    *s = ee_base::math::types::Ge3DPoint { x: f[0], y: f[1], z: f[2] };
                }
            });
            0
        }
        EE_UNITS_UC_IS_FOUNDATION => {
            let kinds = &crate::units::kinds::EE_UNIT_OBJECT_KINDS;
            let found = with_unit(unit, |u| {
                let complex =
                    kinds[u.rts.mObjectKind.mValue as usize] & crate::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT != 0;
                complex && u.complex.mIsFoundation
            })
            .unwrap_or(false);
            i64::from(found)
        }
        EE_UNITS_UC_CREATE_RUNWAYS => {
            let player = player_id(b as u64)?;
            crate::units::cls_level_host::ee_units_lv_create_runways(
                class,
                other,
                player as i32 as i64,
                u8::from(c != 0),
            );
            0
        }
        EE_UNITS_UC_CAN_PRODUCE => {
            let tech = crate::units::host_fwd::with_class(b as u64, |k| k.fields.mTechnology)?;
            i64::from(crate::units::player_kind::ee_units_player_can_produce(
                p(a),
                tech as i32,
                0x20,
                1,
                false,
                3,
                null_mut(),
            ))
        }
        EE_UNITS_UC_FLAMING_CLASS => {
            let power = crate::tech_consts::EECivPowerID::kCivPowerFlamingArrows as i32;
            let unit_type = crate::tech::civ::with_tables(|t| t.power(power).map_or(0, |p| p.mUnitType));
            class_at(unit_type as i32 as usize) as i64
        }
        EE_UNITS_UC_SET_PLANET => {
            use crate::units::uu_cloak::{game::ee_units_ck_body, EE_UNITS_CK_DO_LAND_CONTINENT_OF};
            let planet = ee_units_ck_body(EE_UNITS_CK_DO_LAND_CONTINENT_OF, other, 0, 0, 0) as u16;
            with_unit_mut(other, |u| u.complex.mPlanetID = planet);
            0
        }
        EE_UNITS_UC_CHECK_BUTTONS | EE_UNITS_UC_LOAD_CLASS_MEDIA_OF => {
            use crate::units::player_rest::{game::ee_units_player_rest, EE_UNITS_PLAYER_REST_MEDIA_CHECK};
            let unit_type = crate::units::host_fwd::with_class(class, |k| k.fields.mUnitType)?;
            ee_units_player_rest(
                p(a),
                EE_UNITS_PLAYER_REST_MEDIA_CHECK,
                unit_type as u64,
                i64::from(op == EE_UNITS_UC_CHECK_BUTTONS),
                0,
            );
            0
        }
        EE_UNITS_UC_R_CAN_GET_TO_UNIT => i64::from(crate::astar::cm_inline::can_get_to_unit(a, unit)),
        EE_UNITS_UC_R_FIND_DROP_LOCATION => {
            let mut at = [f[0], f[1], f[2]];
            crate::combat::cg_query::ee_units_cgq_find_drop_location(unit, 0, &mut at);
            f[..3].copy_from_slice(&at);
            0
        }
        EE_UNITS_UC_R_CONTINENT_OF => crate::units::host_fwd::cm().unit_continent_at(other) as i64,
        EE_UNITS_UC_R_IS_SEEN => {
            i64::from(crate::combat::cg_query::ee_units_cgq_is_seen_by(a, current_player()?, true))
        }
        EE_UNITS_UC_IS_SEEN => {
            i64::from(crate::combat::cg_query::ee_units_cgq_is_seen_by(unit, current_player()?, true))
        }
        // the buildings' and people's free functions' bodies (ucn_noted.rs, uc_rest.rs, the conversion's cost)
        EE_UNITS_UCB_TILE_FREE => {
            use crate::units::uc_rest::{game::call as uc_rest_call, EE_UNITS_UC_DO_R_TILE_FREE};
            let x = b as u32 as i64;
            let y = c as u32 as i64;
            i64::from(uc_rest_call(EE_UNITS_UC_DO_R_TILE_FREE, (0, other), (0, x, y)) != 0)
        }
        EE_UNITS_UCB_FACING_QUARTER => {
            let (tx, ty) = with_unit(unit, |u| (u.rts.mTileX as i32, u.rts.mTileY as i32))?;
            crate::units::ucn_noted::ee_units_ucn_facing(2, tx, ty) as i32 as i64
        }
        EE_UNITS_UCP_CONVERSION_COST => conversion_cost(other),
        EE_UNITS_UCP_SPEND_FAITH => {
            let cost = conversion_cost(unit);
            with_unit_mut(unit, |u| u.complex.mPower = (u.complex.mPower as i64 - cost) as i32);
            0
        }
        // the players' (player_kind.rs: `IsHuman` is the kind tag; the rts lists are ee_game's)
        EE_UNITS_UC_IS_HUMAN => is_human(crate::units::rec::unit_player_handle(unit)),
        EE_UNITS_UC_PLAYER_IS_HUMAN => is_human(a),
        EE_UNITS_UCB_HUMAN_OF | EE_UNITS_UCB_PLAYER_HUMAN_OF => is_human(crate::units::rec::unit_player_handle(other)),
        EE_UNITS_UCB_QUEUE_SHIFT_MODE => {
            let owner = crate::units::goals::with_queue(unit, b as usize, |q| q.unit).unwrap_or(0);
            let player = crate::units::rec::unit_player_handle(owner);
            i64::from(crate::units::host_fwd::with_player(player, |pl| pl.fields.mShiftMode).unwrap_or(false))
        }
        EE_UNITS_UCB_REMOVE_KILLED => {
            (crate::host::game().ee_rts_player_remove_killed_units)(p(a));
            0
        }
        EE_UNITS_UCB_FLUSH_PLACEMENTS => {
            (crate::host::game().ee_rts_world_flush_queued_placements)();
            0
        }
        EE_UNITS_UC_ADD_UNIT_ENTRY => {
            (crate::host::game().ee_rts_world_add_unit_entry)(a, b as u64);
            0
        }
        // round 21, fork H: the players' totals (cp player_world.rs), the globals, the positions, the map's
        // tiles and continents (uu_host.rs), the kinds' dispatchers and the shots' Rust bodies
        EE_UNITS_UC_TOTAL_POPULATION => {
            crate::cp::player_world::total_population(crate::units::rec::unit_player_handle(unit), true, false) as i32
                as i64
        }
        EE_UNITS_UCX_TOTAL_POPULATION => {
            crate::cp::player_world::total_population(crate::units::rec::unit_player_handle(unit), false, false) as i32
                as i64
        }
        EE_UNITS_UC_FREE_CAMERA => crate::units::host_fwd::free_camera(),
        EE_UNITS_UC_POSITION | EE_UNITS_UCS_POSITION | EE_UNITS_UCA_POSITION | EE_UNITS_UCB_POSITION_OF => {
            let of = match op {
                EE_UNITS_UC_POSITION => a,
                EE_UNITS_UCB_POSITION_OF => crate::units::rec::complex_handle(a),
                _ => unit,
            };
            f[..3].copy_from_slice(&crate::units::unit_geom::position_of(of));
            0
        }
        EE_UNITS_UC_R_CONTINENT_AT_TILE => Game.continent_at(b as i32 as i32, c as i32 as i32) as i64,
        EE_UNITS_UC_R_MAP_TILE_AT_TILE | EE_UNITS_UC_GET_TILE | EE_UNITS_UCA_GET_TILE | EE_UNITS_UCB_MAP_TILE => {
            let map = Game.map();
            Game.map_tile(map, b as i32 as i32, c as i32 as i32) as i64
        }
        EE_UNITS_UC_R_EDGE_TILE => i64::from(Game.is_edge_tile(b as i32 as i32, c as i32 as i32)),
        crate::units::uck_kinds::EE_UNITS_UCK_ACTION_CHANGED => {
            let target = crate::units::upd_entry::UpdateTarget::of(unit);
            crate::units::upd_entry::ee_units_class_action_changed(b as i32, class, target);
            0
        }
        crate::units::uck_kinds::EE_UNITS_UCK_UPDATE => {
            let target = crate::units::upd_entry::UpdateTarget::of(unit);
            crate::units::upd_entry::ee_units_class_update(b as i32, class, target);
            0
        }
        crate::units::uck_dispatch::EE_UNITS_UCK_D_IS_SIDE_PART => {
            i64::from(crate::combat::cg_context::side_part(unit)?)
        }
        EE_UNITS_UC_CLASS_IS_AIRCRAFT => crate::units::cu_fwd_view::is_aircraft(a),
        EE_UNITS_UC_ATTACK_FRAME_SET => {
            let (special, firing_high, over_walls, unit_type) =
                crate::units::host_fwd::with_unit_and_class(unit, |w, u, class| {
                    let stats = crate::ids::StatsHandle::opt_u64(u.unit.mStats);
                    Some((
                        u.complex.mIsSpecialAttack,
                        u.complex.mIsFiringHigh,
                        w.upgrade(stats)?.fields.mCanFireOverWalls,
                        class?.fields.mUnitType,
                    ))
                })??;
            i64::from(crate::units::cu_wheel::ee_units_cu_attack_frame_set(special, unit_type, over_walls, firing_high))
                as i32 as i64
        }
        EE_UNITS_UCS_ON_TARGET_TILES => {
            use crate::units::ucs_shots::{game::ee_units_ucs_call, EE_UNITS_UCS_DO_ON_TARGET_TILES};
            let target = attack_of(state()).target;
            i64::from(ee_units_ucs_call(EE_UNITS_UCS_DO_ON_TARGET_TILES, (0, unit), target, None) != 0)
        }
        EE_UNITS_UCS_FIND_DROP | EE_UNITS_UCA_FIND_DROP => {
            let mut at = [f[0], f[1], f[2]];
            let target = crate::combat::cg_query::ee_units_cgq_find_drop_location(unit, 0, &mut at);
            f[..3].copy_from_slice(&at);
            target as i64
        }
        EE_UNITS_UCA_HIT_DISTANCE => {
            f[0] = crate::combat::cg_query::cgq_hit_distance_squared(unit, a, -10000.0, -10000.0);
            0
        }
        EE_UNITS_UCA_CLASS_AT => class_at(b as usize) as i64,
        EE_UNITS_UCB_FACING_QUARTER_AT => {
            crate::units::ucn_noted::ee_units_ucn_facing(2, b as i32 as i32, c as i32 as i32) as i32 as i64
        }
        EE_UNITS_UCB_SET_LOCATION_OF => {
            let of = crate::units::rec::complex_handle(a);
            crate::units::u12a_small::game::cu_set_location(of, f[0], f[1], f[2], true);
            0
        }
        // the empty UpdateDone, the queue's front, the target tests, the stats' scale
        EE_UNITS_UC_UPDATE_DONE => 0,
        EE_UNITS_UCB_QUEUE_FRONT_OF => {
            crate::units::goals::with_queue(other, b as usize, |q| q.goal(0).unwrap_or(0)).unwrap_or(0) as i64
        }
        EE_UNITS_UCS_TARGET_BUILDING => {
            let k = crate::units::rec::unit_class_handle(a);
            let land =
                crate::units::cu_fwd_view::class_test(crate::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING, k);
            i64::from(land != 0 || crate::units::host_fwd::with_class(k, |cf| cf.fields.mIsWall)?)
        }
        EE_UNITS_UCB_TARGET_BUILDING => {
            let k = crate::units::rec::unit_class_handle(a);
            let land =
                crate::units::cu_fwd_view::class_test(crate::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING, k);
            let alive = with_unit(a, |u| u.unit.mHitPoints > 0).unwrap_or(false);
            i64::from(land != 0 && alive && crate::units::uu_ffi::ee_units_uu_targetable(0, k, 0) != 0)
        }
        EE_UNITS_UCA_STATS_SCALE => {
            f[0] = crate::units::rec::with_unit_stats(unit, |s| s.mScale)?;
            0
        }
        // the players' tech trees (tech_view.rs: `mTechnologies->Get(id)`)
        EE_UNITS_UC_FARM_TYPE => {
            let robotic = crate::tech_tree_ids::EETechTreeTechID::kTechRoboticFarmUpgrade as i64;
            if tech_node(a, robotic, |n| n.researched())? {
                0x33a
            } else {
                0x2a
            }
        }
        EE_UNITS_UCB_TECH_CLASS => {
            let class = tech_node(a, b as i32 as i64, node_unit_class)??;
            class_at(class as usize) as i64
        }
        EE_UNITS_UCA_FIGHTER_CLASS => {
            let player = {
                let t = WorldRead::begin();
                WorldView::global(&t)?.player(b as usize)?.handle()
            };
            tech_node(player, c, node_unit_class)?? as i64
        }
        EE_UNITS_UCP_RESEARCH_NODE => {
            let (player, research) = crate::units::host_fwd::with_world_unit(unit, |w, u| {
                (crate::units::rec::player_handle_in(w, u.rts.mPlayer), u.complex.mCurrentResearch as i64)
            })?;
            tech_node(player, research, |n| n.handle()).unwrap_or(0) as i64
        }
        // the buttons' counts (ee_game gamecpp)
        EE_UNITS_UC_BUTTON_ACQUIRE => {
            (crate::host::game().ee_gamecpp_db_button_acquire)(p(a));
            0
        }
        EE_UNITS_UC_BUTTON_RELEASE => {
            (crate::host::game().ee_gamecpp_db_button_release)(p(a));
            0
        }
        EE_UNITS_UC_NODE_BUTTON_ACQUIRE | EE_UNITS_UC_NODE_BUTTON_RELEASE => {
            let button = node_button(a)?;
            if op == EE_UNITS_UC_NODE_BUTTON_ACQUIRE {
                (crate::host::game().ee_gamecpp_db_button_acquire)(button);
            } else {
                (crate::host::game().ee_gamecpp_db_button_release)(button);
            }
            0
        }
        EE_UNITS_UC_MODEL_LOAD | EE_UNITS_UC_MODEL_UNLOAD => {
            (crate::host::game().ee_units_media_load)(a, op == EE_UNITS_UC_MODEL_LOAD);
            0
        }
        EE_UNITS_UC_COMMAND_ACQUIRE | EE_UNITS_UC_COMMAND_RELEASE => {
            (crate::host::game().ee_units_btn_acquire)(b as i32, op == EE_UNITS_UC_COMMAND_ACQUIRE);
            0
        }
        EE_UNITS_UC_SET_CLASS_MEDIA => {
            crate::units::host_fwd::player_class_media(
                a,
                b as i32,
                crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD,
            );
            0
        }
        EE_UNITS_UC_UNLOAD_CLASS_MEDIA => {
            crate::units::host_fwd::player_class_media(
                a,
                b as i32,
                crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD,
            );
            0
        }
        EE_UNITS_UCP_REMOVAL_SOUND | EE_UNITS_UCP_THUNDER_SOUND => {
            let epoch = crate::units::host_fwd::player_epoch(crate::units::rec::unit_player_handle(unit));
            crate::units::host_fwd::epoch_sound(epoch, op == EE_UNITS_UCP_THUNDER_SOUND) as i64
        }
        EE_UNITS_UC_MODEL_SOUND1
        | EE_UNITS_UC_MODEL_SOUND2
        | EE_UNITS_UC_MODEL_SOUNDS1_AT
        | EE_UNITS_UC_MODEL_SOUNDS2_AT => {
            let m = unit_model_state(unit);
            let second = matches!(op, EE_UNITS_UC_MODEL_SOUND2 | EE_UNITS_UC_MODEL_SOUNDS2_AT);
            let index = if matches!(op, EE_UNITS_UC_MODEL_SOUNDS1_AT | EE_UNITS_UC_MODEL_SOUNDS2_AT) {
                b as usize
            } else {
                m.animation
            };
            (crate::host::game().ee_units_gobj_sound)(m.handle, second, index) as i64
        }
        EE_UNITS_UC_TAG_LIST | EE_UNITS_UCA_TAG_LIST => {
            let m = unit_model_state(unit);
            (crate::host::game().ee_units_gobj_tag_points)(m.handle, m.animation) as i64
        }
        EE_UNITS_UC_TAG_COUNT | EE_UNITS_UC_TAGS_SIZE | EE_UNITS_UCA_TAG_COUNT => {
            (crate::host::game().ee_units_tag_op)(0, a, 0).1 as i64
        }
        EE_UNITS_UC_FIND_TURRET_PART => {
            let crate::units::host_fwd::UnitModel { handle: m, animation, weapon_tag } = unit_model_state(unit);
            let list = (crate::host::game().ee_units_gobj_tag_points)(m, animation);
            let tag_model = (crate::host::game().ee_units_tag_at)(list, weapon_tag).map(|(model, _)| model);
            let mut index = 0;
            if (crate::host::game().ee_preload_find_turret_part)(m, tag_model, &mut index) == 0 {
                i64::from(index)
            } else {
                -1
            }
        }
        EE_UNITS_UC_MODEL_TAGS => {
            let m = crate::units::host_fwd::unit_model(unit);
            (crate::host::game().ee_units_gobj_find_tags)(m, b as u8, c as i32) as i64
        }
        EE_UNITS_UC_RIPPLE_TAGS => {
            let m = unit_model_state(unit);
            (crate::host::game().ee_units_gobj_find_tags)(m.handle, m.animation as u8, 0x22) as i64
        }
        EE_UNITS_UC_TURRET_PART_COUNT => {
            let m = crate::units::host_fwd::unit_model(unit);
            (crate::host::game().ee_units_gobj_vec_len)(m, 0) as i64
        }
        EE_UNITS_UC_TURRET_PART_POSITION => {
            let m = crate::units::host_fwd::unit_model(unit);
            let mut pos = [0.0f32; 3];
            (crate::host::game().ee_units_gobj_turret_part)(m, b as usize, Some(&mut pos), None);
            f[0] = pos[0];
            f[1] = pos[1];
            f[2] = pos[2];
            0
        }
        EE_UNITS_UCB_TAGS_EMPTY => i64::from((crate::host::game().ee_units_tag_op)(0, a, 0).1 == 0),
        EE_UNITS_UCB_UPDATE_TURRETS => {
            let m = crate::units::host_fwd::unit_model(unit);
            if (crate::host::game().ee_units_gobj_vec_len)(m, 0) != 0 {
                crate::units::uc_create::game::call(
                    crate::units::uc_anim::EE_UNITS_UC_DO_TURN_TURRETS,
                    [crate::units::rec::unit_class_handle(unit), unit, 0],
                    [0, 0],
                    None,
                    None,
                );
            }
            0
        }
        EE_UNITS_UCA_TAG_OFFSET => {
            let weapon_tag = with_unit(unit, |u| u.complex.mWeaponTagPoint as usize).unwrap_or(0);
            let offset = (crate::host::game().ee_units_tag_at)(a, weapon_tag)
                .map(|tag| (crate::host::game().ee_gfx_tag_offset)(tag, crate::units::host_fwd::unit_frame(unit)));
            let pt = offset.unwrap_or_default();
            f[..3].copy_from_slice(&[pt.x, pt.y, pt.z]);
            0
        }
        _ => return None,
    })
}

/// The answer of the class bodies' host's statement `op` (`ee_units_cls_host`'s and `EEUnitClassMoveOp`'s: `a` the
/// unit, `b` a goal or another object, `io.p` a point; None: the C++ host answers it).
pub(crate) fn cls(
    op: i32,
    a: u64,
    b: u64,
    c: i64,
    d: i64,
    io: &mut crate::units::cls_host::EeUnitsClsIo,
) -> Option<i64> {
    use crate::units::cls_carrier_host::*;
    use crate::units::cls_host::{
        EE_UNITS_CLS_GOAL_HAS_LOCATION, EE_UNITS_CLS_QUEUE_GOALS, EE_UNITS_CLS_R_ATTACK_GOAL,
        EE_UNITS_CLS_R_ATTACK_TARGET_OF, EE_UNITS_CLS_R_LOAD_GOAL, EE_UNITS_CLS_R_LOAD_GOAL_TILE,
        EE_UNITS_CLS_R_PATROL_TARGET,
    };
    use crate::units::cls_level_host::EE_UNITS_CLS_LV_SET_FACING;
    use crate::units::cls_move_host::*;
    use crate::units::cls_status_host::EE_UNITS_CLS_ST_CAMOUFLAGE_TIMING;

    let state = || with_unit(a, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw)).unwrap_or(0);
    Some(match op {
        // the world's map and mesh (ee_game gamecpp unit_map.rs; sim round 1)
        crate::units::cls_host::EE_UNITS_CLS_IS_SPACE_MAP => crate::units::host_fwd::is_space_map(),
        EE_UNITS_CLS_CR_SET_SCALE => {
            crate::units::host_fwd::set_unit_scale(a, io.f);
            0
        }
        crate::units::cls_level_host::EE_UNITS_CLS_LV_CAMERA_OFF => {
            (crate::host::game().stop_camera_following)();
            0
        }
        EE_UNITS_CLS_MV_CLOSEST_TILE => (crate::host::game().ee_units_map_closest_tile)(0, io.p).0 as i64,
        crate::units::cls_level_host::EE_UNITS_CLS_LV_MESH_Z => {
            io.f = (crate::host::game().ee_units_mesh_handle_z)(a, c as u32, d as u32, false, 0.0);
            0
        }
        crate::units::cls_level_host::EE_UNITS_CLS_LV_SET_MESH_Z => {
            (crate::host::game().ee_units_mesh_handle_z)(a, c as u32, d as u32, true, io.f);
            0
        }
        crate::units::cls_level_host::EE_UNITS_CLS_LV_MAP_MESH => {
            (crate::host::game().ee_units_map_mesh_handle)(0) as i64
        }
        crate::units::cls_host::EE_UNITS_CLS_R_TILE_LOCATION => {
            (crate::host::game().ee_gamecpp_map_tile_location)(
                p(crate::units::host_fwd::world_map()),
                c as i32,
                d as i32,
                io.p.as_mut_ptr().cast(),
            );
            0
        }
        EE_UNITS_CLS_GOAL_HAS_LOCATION => has_location(state()),
        EE_UNITS_CLS_QUEUE_GOALS => crate::units::goals::queue_len(a, c as u32 as usize).unwrap_or(0) as i64,
        EE_UNITS_CLS_MV_GOAL_LOCATION => {
            ee_units_goal_point(EE_UNITS_GOAL_LOCATION, b, 0, &mut io.p, true);
            0
        }
        EE_UNITS_CLS_MV_GOAL_DESTINATION => {
            ee_units_goal_point(EE_UNITS_GOAL_DESTINATION, b, a, &mut io.p, true);
            0
        }
        EE_UNITS_CLS_MV_AUTO_WAYPOINT => {
            i64::from(crate::units::goal_calls::ee_units_location_goal_of(b).auto_waypoint)
        }
        EE_UNITS_CLS_MV_GATHER_GOAL => cast(b, K::kGoalGather) as i64,
        EE_UNITS_CLS_MV_GATHER_RESOURCE => call(EE_UNITS_GOAL_GATHER_FIELDS, b, 0, 0),
        // `GetAttackTarget()->GetComplexUnit()`
        EE_UNITS_CLS_MV_ATTACK_TARGET => crate::units::rec::complex_handle(attack_of(b).target) as i64,
        EE_UNITS_CLS_MV_AVOIDS_ENEMIES => {
            i64::from(crate::units::player_kind::avoids_enemies(crate::units::rec::unit_player_handle(a), a))
        }
        EE_UNITS_CLS_MV_FLEE_GOAL => {
            let goal = ee_units_goal_new_location(true, io.p[0], io.p[1], 0.0, true, false, 0.0, false, 0);
            crate::units::goals::ee_units_unit_set_goal(a, goal, c != 0, 0);
            0
        }
        EE_UNITS_CLS_CR_HAS_LOCATION => has_location(b),
        EE_UNITS_CLS_CR_DECK_GOAL => {
            ee_units_goal_new_location(false, io.p[0], io.p[1], io.p[2], true, false, 0.0, false, 0) as i64
        }
        EE_UNITS_CLS_CR_SET_LOCATION_POINT => {
            crate::units::goal_calls::ee_units_goal_set_location_point_any(b, io.p[0], io.p[1], io.p[2]);
            0
        }
        EE_UNITS_CLS_CR_LOCATION_GOAL_POINT => {
            let at = ee_units_goal_location_point_any(state());
            io.p = [at.x, at.y, at.z];
            0
        }
        EE_UNITS_CLS_LV_SET_FACING => {
            with_unit_mut(a, |u| u.complex.mFacing = c as u32);
            0
        }
        EE_UNITS_CLS_ST_CAMOUFLAGE_TIMING => {
            use ee_data::world_constants::EEWorldConstant as W;
            io.f = f32::from_bits(world_float(W::kWorldCamouflageTiming as u32, false) as u32);
            0
        }
        EE_UNITS_CLS_R_LOAD_GOAL => cast(state(), K::kGoalLoadTransport) as i64,
        EE_UNITS_CLS_R_LOAD_GOAL_TILE => {
            let [x, y] = crate::units::load::load_unit_tile(b);
            i64::from(x as u32) | (i64::from(y as u32) << 32)
        }
        EE_UNITS_CLS_R_ATTACK_GOAL => cast(state(), K::kGoalAttackUnit) as i64,
        EE_UNITS_CLS_R_ATTACK_TARGET_OF => attack_of(b).target as i64,
        EE_UNITS_CLS_R_PATROL_TARGET => call(EE_UNITS_GOAL_PATROL_TARGET, b, 0, 0),
        // round 21, fork H: the minimap's dot, the cloak's area effects, the trial location
        crate::units::cls_status_host::EE_UNITS_CLS_ST_MINI_MAP
        | crate::units::cls_status_host::EE_UNITS_CLS_ST_MINI_MAP_SHOW => {
            let (x, y) = with_unit(a, |u| (u.rts.mTileX, u.rts.mTileY)).unwrap_or((0, 0));
            if op == crate::units::cls_status_host::EE_UNITS_CLS_ST_MINI_MAP {
                (crate::host::game().ee_gamecpp_minimap_move_unit)(a, x, y, -10000, -10000);
            } else {
                (crate::host::game().ee_gamecpp_minimap_move_unit)(a, -10000, -10000, x, y);
            }
            0
        }
        crate::units::cls_status_host::EE_UNITS_CLS_ST_AREA_CLOAK => {
            i64::from((crate::host::game().ee_screens_ael_apply_modifiers)(a as usize, 3, 0))
        }
        crate::units::cls_host::EE_UNITS_CLS_SET_LOCATION => {
            crate::units::u12a_small::game::cu_set_location(a, io.p[0], io.p[1], io.p[2], false);
            0
        }
        crate::units::cls_carrier_host::EE_UNITS_CLS_CR_TAG_LIST => {
            let m = unit_model_state(a);
            (crate::host::game().ee_units_gobj_tag_points)(m.handle, m.animation) as i64
        }
        crate::units::cls_carrier_host::EE_UNITS_CLS_CR_TAG_COUNT => {
            (crate::host::game().ee_units_tag_op)(0, b, 0).1 as i64
        }
        crate::units::cls_host::EE_UNITS_CLS_R_HULL_CENTER => {
            let hc = crate::astar::objects::with_area(b, |ar, _| ar.hull_center).unwrap_or_default();
            (hc.x as u32 as i64) | ((hc.y as u32 as i64) << 32)
        }
        crate::units::cls_host::EE_UNITS_CLS_SHORE_IN_REGION => {
            let id = b as u16;
            for (x, y) in crate::astar::area_shore::ee_astar_continent_shore_in_regions(a, &[id], c as i32) {
                io.list.push([x, y]);
            }
            0
        }
        crate::units::cls_host::EE_UNITS_CLS_SHORE_NEXT_TO => {
            for (x, y) in crate::astar::area_shore::ee_astar_continent_shore_next_to(a, b as u16) {
                io.list.push([x, y]);
            }
            0
        }
        crate::units::cls_host::EE_UNITS_CLS_ADJACENT_IDS => {
            if let Some(r) = crate::astar::world_view::cm() {
                for id in crate::astar::cm_queries::adjacent_ids(r, b as u16, false) {
                    io.list.push([i32::from(id), 0]);
                }
            }
            0
        }
        _ => return None,
    })
}

/// The answer of the shot host's statement `op` (`ee_units_shot_op`'s: `unit` the shot, `class` its class, `arg`,
/// `arg1` values; None: the C++ host answers it).
pub(crate) fn shot(op: i32, unit: u64, class: u64, arg: i32, arg1: i32) -> Option<i32> {
    use crate::combat::shots::*;
    Some(match op {
        EE_COMBAT_SHOT_R_RANDOM => crate::units::uc_view::physics_generate().to_bits() as i32,
        EE_COMBAT_SHOT_R_WORLD_CLEARING => {
            let t = WorldRead::begin();
            i32::from(WorldView::global(&t)?.clearing())
        }
        EE_COMBAT_SHOT_R_FLAMING_CHANCE => {
            let power = crate::tech_consts::EECivPowerID::kCivPowerFlamingArrows as i32;
            crate::tech::civ::with_tables(|t| t.power(power).map_or(0.0, |p| p.mChance as f32)).to_bits() as i32
        }
        EE_COMBAT_SHOT_R_FREE_CAMERA => crate::units::host_fwd::free_camera() as i32,
        EE_COMBAT_SHOT_MINIMAP_OFF => {
            let (tx, ty) = crate::units::rec::with_unit(unit, |u| (u.rts.mTileX, u.rts.mTileY)).unwrap_or((0, 0));
            (crate::host::game().ee_gamecpp_minimap_move_unit)(unit, tx, ty, -10000, -10000);
            0
        }
        EE_COMBAT_SHOT_R_TARGET_HIT_POINTS => {
            let goal =
                crate::units::rec::with_unit(unit, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw))
                    .unwrap_or(0);
            let target = attack_of(goal).target;
            crate::units::rec::with_unit(target, |u| u.unit.mHitPoints as i32).unwrap_or(0)
        }
        EE_COMBAT_SHOT_UPDATE_ROTTING => {
            use crate::units::ucp_people::{game::ee_units_ucp_call, EE_UNITS_UCP_DO_ROTTING_TIME};
            ee_units_ucp_call(EE_UNITS_UCP_DO_ROTTING_TIME, null_mut(), p(unit), 0, 0);
            0
        }
        EE_COMBAT_SHOT_DEATH_EFFECT => {
            unit_effect(unit, class_links(class)?.mDeathEffect.raw() as u64, false);
            0
        }
        EE_COMBAT_SHOT_UNLOAD_CARGO => {
            use crate::units::cu_body::game::ee_units_cu_body;
            use crate::units::cu_cargo::EE_UNITS_CU_DO_UNLOAD_CARGO_AT_TILE;
            let (x, y) = (f32::from_bits(arg as u32) as i32, f32::from_bits(arg1 as u32) as i32);
            ee_units_cu_body(EE_UNITS_CU_DO_UNLOAD_CARGO_AT_TILE, p(unit), x as i64, y as i64, 0);
            0
        }
        EE_COMBAT_SHOT_SIGHT_OFF | EE_COMBAT_SHOT_SIGHT_ON => {
            use crate::units::unit_calls::{
                game::ee_units_unit_call, EE_UNITS_VC_SIGHT_OFF_HERE, EE_UNITS_VC_SIGHT_ON_HERE,
            };
            let what =
                if op == EE_COMBAT_SHOT_SIGHT_OFF { EE_UNITS_VC_SIGHT_OFF_HERE } else { EE_UNITS_VC_SIGHT_ON_HERE };
            ee_units_unit_call(what, p(unit), 0, 0, 0, 0);
            0
        }
        EE_COMBAT_SHOT_HANDLE_ACTION_CHANGED => {
            use crate::units::{actions::EE_UNITS_ACTION_BASE, upd_entry::ee_units_class_action_changed};
            let target = crate::units::upd_entry::UpdateTarget::of(unit);
            ee_units_class_action_changed(EE_UNITS_ACTION_BASE, class, target);
            0
        }
        EE_COMBAT_SHOT_REFRESH_SOUND => {
            use crate::units::uc_body::{game::ee_units_uc_body, EE_UNITS_UC_DO_REFRESH_SOUND};
            ee_units_uc_body(EE_UNITS_UC_DO_REFRESH_SOUND, p(class), p(unit));
            0
        }
        EE_COMBAT_SHOT_CREATE_CALAMITY => {
            let cx_h = crate::units::rec::complex_handle(unit);
            let goal =
                crate::units::rec::with_unit(cx_h, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw))
                    .unwrap_or(0);
            let target = attack_of(goal).target;
            let tid = crate::units::rec::with_unit(target, |u| u.rts.mUnitID as u32).unwrap_or(0);
            let pid = crate::units::host_fwd::player_id_of(crate::units::rec::unit_player_handle(unit));
            (crate::host::game().ee_units_g_calamity_create)(2, 0x18, u32::MAX, tid, 0, 0, pid);
            0
        }
        EE_COMBAT_SHOT_STEP_PHYSICS => {
            let pm = class_links(class)?.mPhysicsModel.raw();
            let kind = crate::units::uc_view::physics_model_kind(pm)?;
            crate::units::pm::ee_units_pm_step(kind, p(unit));
            0
        }
        _ => return None,
    })
}

/// The answer of the shot host's statement `op` (`ee_units_shot_op64`'s: `a` an object, `b` a value, `f` a point;
/// None: the C++ host answers it).
pub(crate) fn shot64(op: i32, unit: u64, class: u64, a: u64, b: i64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::combat::shots::*;
    let at = [f[0], f[1], f[2], 0.0];
    Some(match op {
        // the flaming calamity's class handle
        EE_COMBAT_SHOT_X_FLAMING_CLASS => (crate::host::game().ee_units_g_calamity_class)(0x17) as usize as i64,
        EE_COMBAT_SHOT_X_COMPLEX_GOAL_TARGET => {
            let cx_h = crate::units::rec::complex_handle(unit);
            let goal =
                crate::units::rec::with_unit(cx_h, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw))
                    .unwrap_or(0);
            attack_of(goal).target as i64
        }
        EE_COMBAT_SHOT_X_ATTACK_GOAL => {
            crate::units::rec::with_unit(unit, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw) as i64)
                .unwrap_or(0)
        }
        EE_COMBAT_SHOT_X_SET_CONTAINS => i64::from(crate::app::unit_sets::contains_handle(a, b as u32)),
        // `EEUnitCast<EEComplexUnit>(a)`: the unit when it is a complex one
        EE_COMBAT_SHOT_X_COMPLEX_CAST => {
            let kinds = &crate::units::kinds::EE_UNIT_OBJECT_KINDS;
            let is_cx = a != 0
                && crate::units::rec::with_unit(a, |u| {
                    kinds[u.rts.mObjectKind.mValue as usize] & crate::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT != 0
                })
                .unwrap_or(false);
            if is_cx {
                a as i64
            } else {
                0
            }
        }
        EE_COMBAT_SHOT_X_ATTACK_TARGET => attack_of(a).target as i64,
        EE_COMBAT_SHOT_X_UNTINT => {
            crate::units::rec::with_unit_mut(a, |u| u.complex.mIsTinted = false);
            0
        }
        EE_COMBAT_SHOT_X_ATTACK_GROUND => set_goal(unit, new_ground(&at, b != 0)),
        EE_COMBAT_SHOT_X_SET_ATTACK_TARGET => {
            call(EE_COMBAT_GOAL_SET_TARGET, a, b as u64, 0);
            0
        }
        EE_COMBAT_SHOT_X_GOAL_LOCATION => {
            let mut pt = [f[0], f[1], f[2]];
            ee_units_goal_point(EE_UNITS_GOAL_LOCATION, a, 0, &mut pt, true);
            f[..3].copy_from_slice(&pt);
            0
        }
        EE_COMBAT_SHOT_X_GOAL_B1C => i64::from(crate::units::goal_obj::goal_b1c(a)),
        EE_COMBAT_SHOT_X_POSITION => {
            let at = crate::units::unit_geom::position_of(unit);
            f[..3].copy_from_slice(&at);
            0
        }
        EE_COMBAT_SHOT_X_MAP_TILE => {
            let map = Game.map();
            Game.map_tile(map, a as i32 as i32, b as i32 as i32) as i64
        }
        EE_COMBAT_SHOT_X_SPLASH_AT => {
            use crate::world::effects::{effects, EffectPlace, EffectRequest};
            let place = EffectPlace::Placed { at: ee_base::math::types::Ge3DPoint { x: at[0], y: at[1], z: at[2] } };
            effects().create(&EffectRequest { graphic_effect: class_links(class)?.mSplashEffect.raw() as u64, place });
            0
        }
        EE_COMBAT_SHOT_X_SET_LOCATION_XYZ => {
            crate::units::host_fwd::set_unit_location_xyz(unit, at[0], at[1], at[2]);
            0
        }
        EE_COMBAT_SHOT_X_SOUND_PARAMETERS => {
            let [f0, f1, f2, _] = f;
            crate::units::uck_dispatch::game::ee_units_uck_sound(p(class), p(unit), p(a), f0, f1, f2);
            0
        }
        EE_COMBAT_SHOT_X_UNIT_SET => {
            let set = (crate::host::game().ee_units_g_calamity_class_fields)(a).map_or(0, |c| c.mUnitSet as usize);
            crate::app::unit_sets::set_handle(set) as i64
        }
        EE_COMBAT_SHOT_X_PLAY => {
            (crate::host::game().ee_units_snd_play_sample)(a, at[0], at[1], at[2], false, true);
            0
        }
        _ => return None,
    })
}
