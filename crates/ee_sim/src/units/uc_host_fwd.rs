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
use crate::units::goal_obj::{ee_units_goal_dealloc, EeUnitsGoalBase};
use crate::units::host_fwd::{cx, destroy_effect, queue, rts, uf, world_float};
use crate::units::rust_goal::*;
use crate::units::uu::UuHost;
use crate::units::uu_host::Game;
use crate::world::view::{ClassView, WorldRead, WorldView};

use crate::units::uc_anim::*;
use crate::units::uc_body::*;
use crate::units::uc_class::*;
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

fn g(h: u64) -> *const EeUnitsGoalBase {
    ptr_ref(h)
}

fn p(h: u64) -> *mut c_void {
    ptr_mut(h)
}

fn h<T>(ptr: *mut T) -> u64 {
    ptr as usize as u64
}

/// `goal->mKind` (0 for none)
///
/// # Safety
/// `goal` a live goal or 0.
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
fn set_goal(unit: u64, goal: *mut EeUnitsGoalBase) -> i64 {
    crate::units::goals::ee_units_unit_set_goal(unit, h(goal), false, 0);
    0
}

/// `EEUGRust::NewAttackGround(point, arg)`
fn new_ground(f: &[f32; 4], arg: bool) -> *mut EeUnitsGoalBase {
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

/// `stats->mMaxHitPoints` of a live stats record
fn max_hit_points(stats: u64) -> Option<i32> {
    crate::units::rec::with_stats(stats, |s| s.upgrade().fields.mMaxHitPoints)
}

/// The class's `mHealDelay`, `mAmmunition` and `mBehavior`
fn class_members(class: u64) -> Option<(f32, i32, Option<crate::ids::BehaviorId>)> {
    read_class(class, |k| (k.unit_class().fields.mHealDelay, k.unit_class().fields.mAmmunition, k.links().mBehavior))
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

/// `gWorld.mEffectManager->CreateUnitEffect(unit, effect, out, keeps_unit, 0, 0)` (world effects.rs: the game's
/// registered effects): the new effect's handle into `out` (0: none) when it made one; its result
fn unit_effect(unit: u64, effect: u64, out: u64, keeps_unit: bool) -> i64 {
    use crate::world::effects::{effects, EffectPlace};
    let place = EffectPlace::Unit { unit, keeps_unit, tag_point: 0, goal_index: 0 };
    created(effects().create(&crate::world::effects::EffectRequest { graphic_effect: effect, place }), out)
}

/// `CreateEffectBetweenUnits(from, to, effect, out)`
fn between_units(from: u64, to: u64, effect: u64, out: u64) -> i64 {
    use crate::world::effects::{effects, EffectPlace, EffectRequest};
    created(
        effects().create(&EffectRequest { graphic_effect: effect, place: EffectPlace::BetweenUnits { from, to } }),
        out,
    )
}

/// An entry point's answer: the handle into `out` when it made an effect, its result
fn created(c: crate::world::effects::EffectCreated, out: u64) -> i64 {
    if out != 0 && !c.handle.is_none() {
        // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
        *unsafe { crate::world::unit_arrays::mut_at::<u32>(out as usize) } = c.handle.0;
    }
    i64::from(c.result)
}

/// `EEGraphicEffect::Get(index)`
fn graphic_effect(index: u32) -> u64 {
    crate::world::effects::effects().graphic_effect(index)
}

/// The class's effect links (`mAttachedEffect` .. : `GetEffects`' array)
fn class_links(class: u64) -> Option<crate::world::unit_class_fields::EeUnitsUnitClassLinks> {
    read_class(class, |k| *k.links())
}

/// A live class's record (writable)
fn class_fields(class: u64) -> Option<*mut crate::world::unit_class_fields::EeUnitsUnitClassFields> {
    read_class(class, crate::units::uc_view::class_mut)
}

/// `player->GetPlayerID()` of a live player
fn player_id(player: u64) -> Option<u32> {
    read_player(player, |p| p.id())
}

/// `gUnitClassTable[index]` (0 for none)
fn class_at(index: usize) -> u64 {
    with_read(|t| ClassView::by_index(t, index).map_or(0, |k| k.handle()))
}

/// Mutable pointer to a `UnitClass`'s `links` record.
fn class_links_mut(class: u64) -> *mut crate::world::unit_class_fields::EeUnitsUnitClassLinks {
    crate::units::host_fwd::at(class, std::mem::offset_of!(crate::world::UnitClass, links))
}

/// Mutable pointer to a `UnitClass`'s `fields` record.
fn class_fields_mut(class: u64) -> *mut crate::world::unit_class_fields::EeUnitsUnitClassFields {
    crate::units::host_fwd::at(class, std::mem::offset_of!(crate::world::UnitClass, fields))
}

/// Mutable pointer to a `UnitClassUpgrade`'s `fields` record.
fn stats_fields_mut(stats: u64) -> *mut crate::world::stats_fields::EeUnitsUnitClassUpgradeFields {
    crate::units::host_fwd::at(stats, std::mem::offset_of!(crate::world::UnitClassUpgrade, fields))
}

/// Mutable pointer to a `UnitClassUpgrade`'s `links` record.
fn stats_links_mut(stats: u64) -> *mut crate::world::stats_fields::EeUnitsUnitClassUpgradeLinks {
    crate::units::host_fwd::at(stats, std::mem::offset_of!(crate::world::UnitClassUpgrade, links))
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

/// The answer of the class host's statement `op` (None: the C++ host answers it).
///
/// # Safety
/// As the host's: `class` a live class (or 0), `unit` its live unit, `a` the statement's object.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn uc(op: i32, class: u64, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    // SAFETY: the host's contract: each statement on live objects, as its C++ did
    unsafe {
        let state = || (*cx(unit)).mGoalState.map_or(0, crate::ids::GoalId::to_raw);
        let other = a;
        Some(match op {
            // the maps' geometry (ee_game gamecpp unit_map.rs, map.rs; sim round 1): a the map, or the world's
            EE_UNITS_UC_GROUND_POINT => {
                let out = (crate::host::game().ee_units_map_ground_point)(a, [f[0], f[1], f[2]]);
                f[..3].copy_from_slice(&out);
                0
            }
            EE_UNITS_UC_FIND_ANIMAL => {
                let rec = ptr_ref::<ee_data::tables::DbUnitClass>(unit);
                ee_data::ffi::ee_data_animal_find((*rec).mUnitType as i32) as usize as i64
            }
            EE_UNITS_UC_SET_CREATION_SOUND => {
                let rec = ptr_ref::<ee_data::tables::DbUnitClass>(unit);
                (*class_links_mut(class)).mCreationSound = crate::world::unit_class_fields::SoundObjectHandle::from_ptr(
                    (crate::host::game().ee_units_snd_get)((*rec).mCreationSound as u32).cast(),
                );
                0
            }
            EE_UNITS_UC_SET_ACKNOWLEDGE_SOUND => {
                let rec = ptr_ref::<ee_data::tables::DbUnitClass>(unit);
                let id = if b == 0 { (*rec).mAcknowledgeSound1 } else { (*rec).mAcknowledgeSound2 };
                (*class_links_mut(class)).mAcknowledgeSounds[b as usize] =
                    crate::world::unit_class_fields::SoundObjectHandle::from_ptr(
                        (crate::host::game().ee_units_snd_get)(id as u32).cast(),
                    );
                0
            }
            EE_UNITS_UC_SET_SELECTION_SOUND => {
                let rec = ptr_ref::<ee_data::tables::DbUnitClass>(unit);
                let id = if b == 0 { (*rec).mSelectionSound1 } else { (*rec).mSelectionSound2 };
                (*class_links_mut(class)).mSelectionSounds[b as usize] =
                    crate::world::unit_class_fields::SoundObjectHandle::from_ptr(
                        (crate::host::game().ee_units_snd_get)(id as u32).cast(),
                    );
                0
            }
            EE_UNITS_UC_SET_DEATH_SOUND => {
                let rec = ptr_ref::<ee_data::tables::DbUnitClass>(unit);
                (*class_links_mut(class)).mDeathSound = crate::world::unit_class_fields::SoundObjectHandle::from_ptr(
                    (crate::host::game().ee_units_snd_get)((*rec).mDeathSound as u32).cast(),
                );
                0
            }
            EE_UNITS_UC_R_SOUND_VOLUME => {
                f[0] = (crate::host::game().ee_units_snd_volume)(a);
                0
            }
            EE_UNITS_UC_R_LOAD_INDICATOR => {
                let fx =
                    graphic_effect(crate::game_ids::EEGraphicEffectID::kGraphicEffectPriestConversionIndiator as u32);
                (crate::host::game().ee_units_fx_media)(fx, true);
                0
            }
            EE_UNITS_UC_R_UNLOAD_INDICATOR => {
                let fx =
                    graphic_effect(crate::game_ids::EEGraphicEffectID::kGraphicEffectPriestConversionIndiator as u32);
                (crate::host::game().ee_units_fx_media)(fx, false);
                0
            }
            EE_UNITS_UC_PLAY_SAMPLE => {
                (crate::host::game().ee_units_snd_play_sample)(a, 0.0, 0.0, 1.0, true, false);
                0
            }
            EE_UNITS_UC_SOUND_NONE => (crate::host::game().ee_units_snd_node_op)(
                crate::ids::SoundInstanceHandle::opt_raw((*cx(unit)).mSound),
                5,
                0.0,
                0.0,
                0.0,
            ),
            EE_UNITS_UC_SOUND_SAMPLE => (crate::host::game().ee_units_snd_node_op)(
                crate::ids::SoundInstanceHandle::opt_raw((*cx(unit)).mSound),
                6,
                0.0,
                0.0,
                0.0,
            ),
            EE_UNITS_UC_SET_SOUND_PARAMETERS => (crate::host::game().ee_units_snd_node_op)(
                crate::ids::SoundInstanceHandle::opt_raw((*cx(unit)).mSound),
                7,
                f[0],
                f[1],
                f[2],
            ),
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
            EE_UNITS_UC_RECORD_EFFECT => {
                let rec = &*ptr_ref::<ee_data::tables::DbUnitClass>(unit);
                let id = crate::world::unit_class_fields::record_effect(rec, b as usize);
                graphic_effect(id as u32) as i64
            }
            EE_UNITS_UC_R_RTS_TILE_REMOVE | EE_UNITS_UCG_TILE_REMOVE => {
                if a != 0 {
                    (*p(a).cast::<crate::world::Tile>()).remove_unit(b as u64);
                }
                0
            }
            EE_UNITS_UC_R_CONTINENT_IS_LAND => i64::from(
                crate::astar::objects::with_continent(a, |c| c.category).unwrap_or(0)
                    == crate::game_ids::EEAIContinentCategory::kContinentCategoryLand as u8,
            ),
            EE_UNITS_UC_AREA_EFFECT_AT => {
                let r = &*rts(other);
                let pid = crate::units::host_fwd::player_id_of(crate::units::rec::player_handle(r.mPlayer));
                (crate::host::game().ee_screens_aem_find)(
                    (crate::host::game().g_ae_manager)().cast(),
                    8,
                    r.mTileX as f32,
                    r.mTileY as f32,
                    pid,
                    false,
                    null_mut(),
                ) as usize as i64
            }
            EE_UNITS_UC_PHYSICS_STEP => {
                let pm = class_links(class)?.mPhysicsModel.as_ptr().cast::<i32>();
                crate::units::pm::ee_units_pm_step(*pm, p(unit));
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
            EE_UNITS_UC_SET_PHYSICAL_LOCATION => {
                crate::units::host_fwd::set_unit_transform(other, *ptr_ref::<[[f32; 4]; 4]>(b as u64));
                0
            }
            EE_UNITS_UC_LAUNCH_PROJECTILE => {
                let pt = [f[0], f[1], f[2]];
                i64::from(
                    crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                        crate::units::cls_dispatch::EE_UNITS_BODY_LAUNCH_PROJECTILE,
                        p(a),
                        p(b as u64),
                        std::ptr::addr_of!(pt) as usize as u64,
                        0,
                        0,
                        null_mut(),
                    ) != 0,
                )
            }
            EE_UNITS_UC_CAN_ATTACK_CLASS => {
                i64::from(crate::units::host_fwd::can_attack_class(unit, crate::units::rec::unit_class_handle(a)))
            }
            EE_UNITS_UC_CREATE_DEATH_CLASS_UNIT => {
                let death_cls = crate::world::unit_class::class_id_to_handle(class_links(class)?.mDeathClass);
                let r = &*rts(unit);
                let t = WorldRead::begin();
                let p0_id = WorldView::global(&t)?.player(0)?.id() as i32 as i64;
                crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                    crate::units::cls_dispatch::EE_UNITS_BODY_CREATE_UNIT,
                    core::ptr::with_exposed_provenance_mut(death_cls as usize),
                    null_mut(),
                    0,
                    (r.mTileX as u32 as i64) | ((r.mTileY as u32 as u64 as i64) << 32),
                    p0_id * 2,
                    null_mut(),
                );
                0
            }
            EE_UNITS_UC_RESET_TRAIL_TIMER => {
                let fx = class_links(class)?.mTrailEffect.as_ptr().cast::<ee_data::tables::EeDataGraphicEffectFields>();
                let t = (*fx).mTime1 as i32;
                let slot = &mut (*cx(unit)).mTrailEffectTimer;
                if *slot != t {
                    *slot = t;
                }
                0
            }
            EE_UNITS_UC_RIPPLE_EFFECT_AT => {
                use crate::world::effects::{effects, EffectPlace, EffectRequest};
                let m = *ptr_ref::<[[f32; 4]; 4]>(a);
                effects().create(&EffectRequest {
                    graphic_effect: class_links(class)?.mRippleEffect.raw() as u64,
                    place: EffectPlace::Transformation(ee_base::math::types::GeTransformation { m }),
                });
                0
            }
            EE_UNITS_UCS_BALLISTIC_PITCH => {
                let u = &*cx(unit);
                let launcher_type =
                    (*class_fields(crate::units::rec::class_handle(u.mLauncherClass))?).mUnitType as usize;
                let stats =
                    crate::units::player_upgrades::at(crate::units::rec::unit_player_handle(unit), launcher_type);
                i64::from(
                    crate::units::uu_fill::game::ee_units_lf_ballistic_pitch(
                        crate::units::rec::unit_handle(u.mOwner),
                        stats,
                        *ptr_ref::<[f32; 3]>(a),
                        *ptr_ref::<[f32; 3]>(b as u64),
                        &mut f[0],
                    ) != 0,
                )
            }
            EE_UNITS_UCS_SET_BLINK_COLOR => {
                let slot = &mut (*cx(other)).mColor;
                let col = ee_base::math::types::GeColor { red: 0.9, green: 0.0, blue: 0.2 };
                if *slot != col {
                    *slot = col;
                }
                0
            }
            EE_UNITS_UCP_PROTECTED_OF => {
                i64::from(crate::units::host_fwd::is_protected(crate::units::rec::complex_handle(other)))
            }
            EE_UNITS_UCP_TILE_SEEN => {
                let player = crate::units::rec::unit_player_handle(unit);
                let t = WorldRead::begin();
                let sees_all = crate::world::view::PlayerView::of(&t, player).is_some_and(|pl| pl.sees_all());
                let seen = crate::units::host_fwd::tile_visibility(crate::units::rec::unit_tile_handle(a), player) > 1
                    || sees_all;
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
                let lists = (*crate::units::player_objects::objects_of(a)).mGroupLists.as_ptr();
                (crate::host::game().ee_rts_eeplayer_add_pending_units)(p(a), &mut *lists, false, true);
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
                let slot = &mut (*cx(other)).mColor;
                let col = if b != 0 {
                    ee_base::math::types::GeColor { red: 0.0, green: 1.0, blue: 0.0 }
                } else {
                    ee_base::math::types::GeColor { red: 1.0, green: 1.0, blue: 1.0 }
                };
                if *slot != col {
                    *slot = col;
                }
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
                let s = (*crate::units::rec::stats(other)).mScale
                    * ((f[0] * 0.5) / (*crate::units::rec::class(other)).mCruiseAltitude + 0.5);
                crate::units::host_fwd::set_unit_scale(other, s);
                0
            }
            EE_UNITS_UCA_AIRPLANE_MODEL => {
                let pm = class_links(class)?.mPhysicsModel.as_ptr().cast::<i32>();
                i64::from(!pm.is_null() && (*pm == 1 || *pm == 10))
            }
            EE_UNITS_UC_TERRAIN_PITCH => {
                f[0] =
                    (crate::host::game().ee_gamecpp_map_terrain_pitch)(p(a), ptr_ref::<[[f32; 4]; 4]>(b as u64).cast());
                0
            }
            EE_UNITS_UC_TERRAIN_ROLL => {
                f[0] =
                    (crate::host::game().ee_gamecpp_map_terrain_roll)(p(a), ptr_ref::<[[f32; 4]; 4]>(b as u64).cast());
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
            EE_UNITS_UC_CLOSEST_TILE => {
                let xy = ptr_mut::<i32>(a);
                let (_, x, y) = (crate::host::game().ee_units_map_closest_tile)(0, [f[0], f[1], f[2]]);
                *xy = x;
                *xy.add(1) = y;
                0
            }
            crate::units::uca_air::EE_UNITS_UCA_CLOSEST_TILE => {
                let xy = ptr_mut::<i32>(a);
                let (tile, x, y) = (crate::host::game().ee_units_map_closest_tile)(0, [f[0], f[1], f[2]]);
                *xy = x;
                *xy.add(1) = y;
                tile as i64
            }
            // the players' events (player_events.rs): the converted unit a's player's, from the priest's tile; the
            // transport's player's at (b, c)
            EE_UNITS_UCP_CONVERSION_EVENT => {
                let (o, u) = (&*rts(a), &*rts(unit));
                crate::units::host_fwd::add_event(
                    crate::units::rec::player_handle(o.mPlayer),
                    o.mTileX,
                    o.mTileY,
                    (u.mTileX, u.mTileY),
                    1,
                    -1,
                )
            }
            EE_UNITS_UCX_UNLOAD_EVENT => crate::units::host_fwd::add_event(
                crate::units::rec::unit_player_handle(unit),
                b as i32,
                c as i32,
                crate::units::host_fwd::NO_SOURCE,
                2,
                0x274e,
            ),
            // the calamity manager's class media for player a; the volcano's class into the pointer at a
            EE_UNITS_UC_CALAMITY_LOAD | EE_UNITS_UC_CALAMITY_UNLOAD => {
                (crate::host::game().ee_units_g_calamity_media)(p(a), b as u32, op == EE_UNITS_UC_CALAMITY_LOAD);
                0
            }
            EE_UNITS_UCB_R_VOLCANO_CLASS => {
                let class = (crate::host::game().ee_units_g_calamity_class)(9);
                *ptr_mut::<*mut c_void>(a) = class;
                i64::from(!class.is_null())
            }
            EE_UNITS_UCS_DECAL => {
                (crate::host::game().ee_gamecpp_fx_place_impact_decal)(p(unit), f.as_ptr().cast());
                0
            }
            // the weather's IsInStorm(the unit's tile, false, true)
            EE_UNITS_UC_IN_STORM => {
                let r = &*rts(unit);
                i64::from((crate::host::game().ee_units_g_in_storm)(r.mTileX, r.mTileY))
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
                let t = WorldRead::begin();
                let w = &*WorldView::global(&t)?.rts().ptr();
                let m = w.mTransformation.m;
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
                    ee_units_goal_dealloc(ptr_mut::<EeUnitsGoalBase>(a));
                }
                0
            }
            EE_UNITS_UC_QUEUED_GOAL => crate::units::goals::ee_units_unit_queued_goal(unit, b as u32 as u32) as i64,
            EE_UNITS_UC_QUEUE_LEN => (*queue(unit, b as u32 as i64)).len() as i64,
            EE_UNITS_UC_QUEUE_GOAL => (*queue(unit, b as u32 as i64)).goal(c as usize).unwrap_or(0) as i64,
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
                let at = ee_units_goal_location_point_any(g(a));
                f[..3].copy_from_slice(&[at.x, at.y, at.z]);
                0
            }
            EE_UNITS_UCA_PATROL_TILE_X => (*rts(call(EE_UNITS_GOAL_PATROL_TARGET, a, 0, 0) as u64)).mTileX as i64,
            EE_UNITS_UCA_PATROL_TILE_Y => (*rts(call(EE_UNITS_GOAL_PATROL_TARGET, a, 0, 0) as u64)).mTileY as i64,
            // the new goals (EEUGRust::New*)
            EE_UNITS_UC_NEW_LOCATION => {
                h(ee_units_goal_new_location(false, f[0], f[1], f[2], true, false, 0.0, false, 0)) as i64
            }
            EE_UNITS_UC_NEW_LOCATION_2D => {
                h(ee_units_goal_new_location(false, f[0], f[1], 0.0, true, false, 0.0, false, 0)) as i64
            }
            EE_UNITS_UCA_NEW_LOCATION => {
                h(ee_units_goal_new_location(b != 0, f[0], f[1], f[2], true, false, 0.0, false, 0)) as i64
            }
            EE_UNITS_UC_NEW_GATHER => {
                h(ee_units_goal_new_io(K::kGoalGather as u8, true, EE_UNITS_GOAL_NEW_GATHER, a, 0, None)) as i64
            }
            EE_UNITS_UC_NEW_ATTACK_GROUND => h(new_ground(f, false)) as i64,
            EE_UNITS_UC_NEW_ATTACK_UNIT => h(ee_units_goal_new_call(
                K::kGoalAttackUnit as u8,
                false,
                EE_COMBAT_GOAL_NEW_ATTACK,
                other,
                b as u64,
                0,
                0,
                0,
            )) as i64,
            EE_UNITS_UCG_NEW_UNLOAD_TRANSPORT | EE_UNITS_UCB_NEW_UNLOAD_TRANSPORT => new_unload(other, b, c),
            EE_UNITS_UCS_ATTACK_GROUND | EE_UNITS_UCB_R_ATTACK_GROUND => set_goal(unit, new_ground(f, false)),
            EE_UNITS_UCA_ATTACK_GROUND_GOAL => set_goal(unit, new_ground(f, crate::units::goal_obj::goal_b1c(a))),
            EE_UNITS_UCA_SET_GOAL => set_goal(unit, ptr_mut::<EeUnitsGoalBase>(a)),
            // the unit's Rust bodies on a goal's answer
            EE_UNITS_UC_ADD_BUILD_TARGET => {
                use crate::units::{cu_body::game::ee_units_cu_body, cu_cargo::EE_UNITS_CU_DO_ADD_BUILD_TARGET};
                let target = call(EE_UNITS_GOAL_BUILD_FIELDS, cast(b as u64, K::kGoalBuildRepair), 0, 0);
                ee_units_cu_body(EE_UNITS_CU_DO_ADD_BUILD_TARGET, p(other), target, 0, 0);
                0
            }
            EE_UNITS_UC_START_GOAL_ACTION => {
                use crate::units::cu_body::{game::ee_units_cu_body, EE_UNITS_CU_DO_START_ACTION};
                let action = call(
                    EE_UNITS_GOAL_START_ACTION,
                    (*cx(other)).mGoalState.map_or(0, crate::ids::GoalId::to_raw),
                    0,
                    0,
                ) as i32;
                ee_units_cu_body(EE_UNITS_CU_DO_START_ACTION, p(other), action as i64, 0, 0);
                0
            }
            EE_UNITS_UCA_HOME_LOAD => {
                use crate::units::{cu_body::game::ee_units_cu_body, cu_cargo::EE_UNITS_CU_DO_LOAD_CARGO};
                let home = p(crate::units::rec::unit_handle((*cx(unit)).mHomeBase));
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
            // EEUnit.h's inline setters (`if (m != v) m = v`)
            EE_UNITS_UC_SET_PRODUCTION_TIME => {
                (*cx(unit)).mProductionTime = b as i32;
                0
            }
            EE_UNITS_UC_SET_ROTTING => {
                (*cx(other)).mRottingAwayTime = b as i32;
                0
            }
            EE_UNITS_UC_SET_REGENERATION_TIMER => {
                (*cx(unit)).mRegenerationTimer = b as i32;
                0
            }
            EE_UNITS_UC_SET_PHYSICS_ACTION => {
                (*cx(unit)).mCurrentPhysicsAction = b as i32 as u32;
                0
            }
            EE_UNITS_UC_NOT_COMMANDABLE => {
                (*cx(unit)).mIsCommandable = false;
                0
            }
            EE_UNITS_UC_SET_PAUSED => {
                (*cx(unit)).mIsAnimationPaused = b != 0;
                0
            }
            EE_UNITS_UC_SET_ANIMATION_TIME => {
                (*cx(unit)).mAnimationTime = b as u32;
                0
            }
            EE_UNITS_UC_SET_NEXT_FRAME => {
                (*cx(unit)).mNextFrame = b as u32 as i32;
                0
            }
            EE_UNITS_UC_SET_TRAIL_TIMER => {
                (*cx(unit)).mTrailEffectTimer = b as i32;
                0
            }
            EE_UNITS_UC_KEEP_LAST_HIT_POINTS => {
                (*cx(unit)).mLastHitPoints = (*uf(unit)).mHitPoints;
                0
            }
            EE_UNITS_UC_OWN_LAUNCHER_CLASS => {
                (*cx(other)).mLauncherClass = (*uf(other)).mUnitClass;
                0
            }
            EE_UNITS_UC_SET_LAUNCHER => {
                (*cx(other)).mLauncherClass = crate::world::unit_class::class_id_of_handle(class);
                0
            }
            // SetHeight: written only when it compares unequal (a -0.0 keeps a 0.0's bits, as the C++ setter did)
            EE_UNITS_UC_SET_HEIGHT_OF => {
                if (*cx(other)).mHeight != f[0] {
                    (*cx(other)).mHeight = f[0];
                }
                0
            }
            EE_UNITS_UC_R_SET_HEIGHT => {
                if (*cx(unit)).mHeight != f[0] {
                    (*cx(unit)).mHeight = f[0];
                }
                0
            }
            EE_UNITS_UCB_SET_GATE_DIRECTION_OF => {
                (*cx(other)).mGateDirection = b as u32;
                0
            }
            EE_UNITS_UCB_SET_EXITING => {
                (*cx(unit)).mExitingUnitID = b as u32 as i32;
                0
            }
            EE_UNITS_UCB_SET_FACING => {
                (*cx(unit)).mFacing = b as u32;
                0
            }
            EE_UNITS_UCB_SET_TINTED | EE_UNITS_UCS_SET_TINTED => {
                (*cx(other)).mIsTinted = b != 0;
                0
            }
            EE_UNITS_UCX_SET_POWER => {
                (*cx(unit)).mPower = b as i32;
                0
            }
            EE_UNITS_UC_SET_FULL_LAST_HIT_POINTS => {
                (*cx(unit)).mLastHitPoints = max_hit_points(crate::ids::StatsHandle::opt_u64((*uf(unit)).mStats))?;
                0
            }
            EE_UNITS_UC_SET_HEAL_SEARCH_TIMER => {
                (*cx(unit)).mHealSearchTimer = class_members(class)?.0;
                0
            }
            EE_UNITS_UC_SET_AMMUNITION => {
                (*cx(unit)).mAmmunition = class_members(class)?.1 as u32;
                0
            }
            EE_UNITS_UC_SET_BEHAVIOR => {
                (*cx(unit)).mBehavior = class_members(class)?.2;
                0
            }
            // the effects (world effects.rs: the game's registered ones)
            EE_UNITS_UC_HEAL_BETWEEN => i64::from(
                between_units(unit, crate::combat::goal_heal::ee_combat_heal_target(b as u64), a, c as u64) != 0,
            ),
            EE_UNITS_UC_HEAL_ON_TARGET => i64::from(
                unit_effect(crate::combat::goal_heal::ee_combat_heal_target(b as u64), a, c as u64, false) != 0,
            ),
            EE_UNITS_UC_PLACED_EFFECT => {
                use crate::world::effects::{effects, EffectPlace, EffectRequest};
                let at = ee_base::math::types::Ge3DPoint { x: f[0], y: f[1], z: f[2] };
                effects().create(&EffectRequest { graphic_effect: a, place: EffectPlace::Placed { at } });
                0
            }
            EE_UNITS_UC_ATTACHED_EFFECT_ON => {
                unit_effect(a, class_links(class)?.mAttachedEffect.raw() as u64, 0, b != 0);
                0
            }
            EE_UNITS_UC_CREATION_EFFECT_ON | EE_UNITS_UC_WORLD_CREATION_EFFECT_ON => {
                unit_effect(a, class_links(class)?.mCreationEffect.raw() as u64, 0, false);
                0
            }
            EE_UNITS_UC_DEATH_EFFECT_ON => {
                unit_effect(unit, class_links(class)?.mDeathEffect.raw() as u64, 0, false);
                0
            }
            EE_UNITS_UC_TRAIL_EFFECT_ON => {
                unit_effect(unit, class_links(class)?.mTrailEffect.raw() as u64, 0, false);
                0
            }
            EE_UNITS_UC_HORSE_BREATH => {
                between_units(
                    unit,
                    unit,
                    graphic_effect(crate::game_ids::EEGraphicEffectID::kGraphicEffectHorseBreathUnits as u32),
                    0,
                );
                0
            }
            EE_UNITS_UCP_CREATE_INDICATOR => unit_effect(
                other,
                graphic_effect(crate::game_ids::EEGraphicEffectID::kGraphicEffectPriestConversionIndiator as u32),
                c as u64,
                false,
            ) as i32 as i64,
            EE_UNITS_UCP_CREATE_EFFECT => {
                unit_effect(unit, graphic_effect(b as i32 as u32), c as u64, false) as i32 as i64
            }
            EE_UNITS_UCP_HAS_ADAPTATION => {
                crate::units::host_fwd::has_power(unit, crate::tech_consts::EECivPowerID::kCivPowerAdaptation as i32)
            }
            EE_UNITS_UCP_DESTROY_CLOAKED_EFFECT => destroy_effect((*cx(unit)).mCloaked as u32),
            EE_UNITS_UCP_DESTROY_GROW_EFFECT => destroy_effect((*cx(unit)).mGrowTime as u32),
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
            // the class's flags (CreateUnitClasses')
            EE_UNITS_UC_SET_IS_WALL
            | EE_UNITS_UC_SET_IS_CYBER
            | EE_UNITS_UC_SET_IS_HORSE
            | EE_UNITS_UC_SET_IS_HUMAN
            | EE_UNITS_UC_SET_IS_MEDIC
            | EE_UNITS_UC_SET_IS_FLARE
            | EE_UNITS_UC_SET_IS_BOOBY_TRAP
            | EE_UNITS_UC_SET_IS_PARATROOPER_BOMBER
            | EE_UNITS_UC_SET_SKIPS_LINE_OF_FIRE => {
                let k = class_fields(a)?;
                let set = |s: usize| crate::app::unit_sets::ee_unit_sets_contains(s, (*k).mUnitType as u32);
                match op {
                    EE_UNITS_UC_SET_IS_WALL => (*k).mIsWall = set(9),
                    EE_UNITS_UC_SET_IS_CYBER => (*k).mIsCyber = set(0x38),
                    EE_UNITS_UC_SET_IS_HORSE => (*k).mIsHorse = set(0x6e),
                    EE_UNITS_UC_SET_IS_HUMAN => (*k).mIsHuman = set(0x71),
                    EE_UNITS_UC_SET_IS_MEDIC => (*k).mIsMedic = set(0x81),
                    EE_UNITS_UC_SET_IS_FLARE => (*k).mIsFlare = set(0x8a),
                    EE_UNITS_UC_SET_IS_BOOBY_TRAP => (*k).mIsBoobyTrap = set(0x97),
                    EE_UNITS_UC_SET_IS_PARATROOPER_BOMBER => (*k).mIsParatrooperBomber = set(0x96),
                    _ => (*k).mSkipsLineOfFireCheck = set(0x86),
                }
                0
            }
            EE_UNITS_UC_SET_LAND_BUILDING_CLASS => {
                use crate::units::{
                    cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING, uck_dispatch::game::ee_units_uck_dispatch,
                };
                let land =
                    ee_units_uck_dispatch(EE_UNITS_BODY_IS_LAND_BUILDING, p(a), null_mut(), 0, 0, 0, null_mut()) != 0;
                (*class_fields(a)?).mIsLandBuildingClass = land;
                0
            }
            // more Rust bodies (round 21, fork D's second pass)
            EE_UNITS_UC_UPDATE_ROTTING => {
                use crate::units::ucp_people::{game::ee_units_ucp_call, EE_UNITS_UCP_DO_ROTTING_TIME};
                ee_units_ucp_call(EE_UNITS_UCP_DO_ROTTING_TIME, null_mut(), p(unit), 0, 0) as i32 as i64
            }
            EE_UNITS_UC_CONTINUE_PRODUCTION => {
                use crate::units::cu_body::{game::ee_units_cu_body, EE_UNITS_CU_DO_START_PRODUCTION};
                if (*cx(unit)).mProductionTime == 0 && !(*cx(unit)).mBuildQueue.is_empty() {
                    ee_units_cu_body(EE_UNITS_CU_DO_START_PRODUCTION, p(unit), 0, 0, 0);
                }
                0
            }
            // SetProjectileStart: written only when a coordinate compares unequal (GE3DPoint's operator!=)
            EE_UNITS_UC_SET_PROJECTILE_START => {
                let s = &mut (*cx(other)).mProjectileStart;
                if s.x != f[0] || s.y != f[1] || s.z != f[2] {
                    *s = ee_base::math::types::Ge3DPoint { x: f[0], y: f[1], z: f[2] };
                }
                0
            }
            EE_UNITS_UC_IS_FOUNDATION => {
                let kinds = &crate::units::kinds::EE_UNIT_OBJECT_KINDS;
                let complex = kinds[(*rts(unit)).mObjectKind.mValue as u8 as usize]
                    & crate::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT
                    != 0;
                i64::from(complex && (*cx(unit)).mIsFoundation)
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
                let tech = class_fields(b as u64).map(|k| (*k).mTechnology)?;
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
                let unit_type = (*crate::tech::civ::ee_tech_civ_power_record(power)).mUnitType;
                class_at(unit_type as i32 as usize) as i64
            }
            EE_UNITS_UC_SET_PLANET => {
                use crate::units::uu_cloak::{game::ee_units_ck_body, EE_UNITS_CK_DO_LAND_CONTINENT_OF};
                (*cx(other)).mPlanetID = ee_units_ck_body(EE_UNITS_CK_DO_LAND_CONTINENT_OF, other, 0, 0, 0) as u16;
                0
            }
            EE_UNITS_UC_CHECK_BUTTONS | EE_UNITS_UC_LOAD_CLASS_MEDIA_OF => {
                use crate::units::player_rest::{game::ee_units_player_rest, EE_UNITS_PLAYER_REST_MEDIA_CHECK};
                let unit_type = class_fields(class).map(|k| (*k).mUnitType)?;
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
            EE_UNITS_UC_R_ELEVATION => {
                f[0] = crate::combat::captured::ee_combat_elevation_captured(&*ptr_ref(a));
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
            EE_UNITS_UCB_FIT_ON_UNIT => i64::from(crate::units::ucn_noted::ee_units_ucn_wall_gate_fit(
                (*rts(other)).mTileX as i32,
                (*rts(other)).mTileY as i32,
                b as i32,
                (b >> 32) as i32 as u32,
                c as u64,
            )),
            EE_UNITS_UCB_TILE_FREE => {
                use crate::units::uc_rest::{game::call as uc_rest_call, EE_UNITS_UC_DO_R_TILE_FREE};
                let x = b as u32 as i64;
                let y = c as u32 as i64;
                i64::from(uc_rest_call(EE_UNITS_UC_DO_R_TILE_FREE, (0, other), (0, x, y)) != 0)
            }
            EE_UNITS_UCB_FACING_QUARTER => {
                crate::units::ucn_noted::ee_units_ucn_facing(2, (*rts(unit)).mTileX as i32, (*rts(unit)).mTileY as i32)
                    as i32 as i64
            }
            EE_UNITS_UCP_CONVERSION_COST => conversion_cost(other),
            EE_UNITS_UCP_SPEND_FAITH => {
                (*cx(unit)).mPower = ((*cx(unit)).mPower as i64 - conversion_cost(unit)) as i32;
                0
            }
            // the players' (player_kind.rs: `IsHuman` is the kind tag; the rts lists are ee_game's)
            EE_UNITS_UC_IS_HUMAN => is_human(crate::units::rec::unit_player_handle(unit)),
            EE_UNITS_UC_PLAYER_IS_HUMAN => is_human(a),
            EE_UNITS_UCB_HUMAN_OF | EE_UNITS_UCB_PLAYER_HUMAN_OF => {
                is_human(crate::units::rec::unit_player_handle(other))
            }
            EE_UNITS_UCB_QUEUE_SHIFT_MODE => {
                let owner = (*queue(unit, b as usize as i64)).unit;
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
                crate::cp::player_world::total_population(crate::units::rec::unit_player_handle(unit), true, false)
                    as i32 as i64
            }
            EE_UNITS_UCX_TOTAL_POPULATION => {
                crate::cp::player_world::total_population(crate::units::rec::unit_player_handle(unit), false, false)
                    as i32 as i64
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
                // TODO(WP-A/WP-E): thread &mut World through uc_host_fwd
                let mut world = crate::World::new();
                crate::units::upd_entry::ee_units_class_action_changed(&mut world, b as i32, class, unit);
                0
            }
            crate::units::uck_kinds::EE_UNITS_UCK_UPDATE => {
                // TODO(WP-A/WP-E): thread &mut World through uc_host_fwd
                let mut world = crate::World::new();
                crate::units::upd_entry::ee_units_class_update(&mut world, b as i32, class, unit);
                0
            }
            crate::units::uck_dispatch::EE_UNITS_UCK_D_IS_SIDE_PART => {
                i64::from(crate::combat::cg_context::side_part(unit)?)
            }
            EE_UNITS_UC_CLASS_IS_AIRCRAFT => crate::units::cu_fwd_view::is_aircraft(a),
            EE_UNITS_UC_ATTACK_FRAME_SET => {
                let k = class_fields(crate::units::rec::unit_class_handle(unit))?;
                let stats = stats_fields_mut(crate::ids::StatsHandle::opt_u64((*uf(unit)).mStats));
                i64::from(crate::units::cu_wheel::ee_units_cu_attack_frame_set(
                    (*cx(unit)).mIsSpecialAttack,
                    (*k).mUnitType as u32,
                    (*stats).mCanFireOverWalls,
                    (*cx(unit)).mIsFiringHigh,
                )) as i32 as i64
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
            EE_UNITS_UCP_CONVERSION => {
                *ptr_mut::<crate::combat::EeCombatConversionOut>(b as u64) =
                    crate::combat::captured::ee_combat_conversion_captured(&*ptr_ref(a));
                0
            }
            EE_UNITS_UCB_FACING_QUARTER_AT => {
                crate::units::ucn_noted::ee_units_ucn_facing(2, b as i32 as i32, c as i32 as i32) as i32 as i64
            }
            EE_UNITS_UCB_SET_LOCATION_OF => {
                let of = crate::units::rec::complex_handle(a);
                crate::units::u12a_small::game::cu_set_location(of, f[0], f[1], f[2], true);
                0
            }
            // the upgrade's button and range from its class (Init's)
            EE_UNITS_UC_R_UPGRADE_BUTTON | EE_UNITS_UC_R_UPGRADE_RANGE => {
                let links = stats_links_mut(a);
                let own = crate::world::unit_class::class_id_to_handle((*links).mUnitClass);
                let own_links = class_links(own)?;
                if op == EE_UNITS_UC_R_UPGRADE_BUTTON {
                    (*links).mButton = own_links.mButton;
                } else {
                    let projectile = crate::world::unit_class::class_id_to_handle(own_links.mProjectileClass);
                    let range = (*class_fields_mut(own)).mRange;
                    crate::units::improve::ee_units_upgrade_set_range(
                        &mut *stats_fields_mut(a),
                        &*class_fields_mut(own),
                        if projectile == 0 { None } else { Some(&*class_fields_mut(projectile)) },
                        range,
                    );
                }
                0
            }
            // the empty UpdateDone, the queue's front, the target tests, the stats' scale
            EE_UNITS_UC_UPDATE_DONE => 0,
            EE_UNITS_UCB_QUEUE_FRONT_OF => (*queue(other, b as usize as i64)).goal(0).unwrap_or(0) as i64,
            EE_UNITS_UCS_TARGET_BUILDING => {
                let k = crate::units::rec::unit_class_handle(a);
                let land = crate::units::cu_fwd_view::class_test(
                    crate::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING,
                    k,
                );
                i64::from(land != 0 || (*class_fields(k)?).mIsWall)
            }
            EE_UNITS_UCB_TARGET_BUILDING => {
                let k = crate::units::rec::unit_class_handle(a);
                let land = crate::units::cu_fwd_view::class_test(
                    crate::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING,
                    k,
                );
                i64::from(
                    land != 0 && (*uf(a)).mHitPoints > 0 && crate::units::uu_ffi::ee_units_uu_targetable(0, k, 0) != 0,
                )
            }
            EE_UNITS_UCA_STATS_SCALE => {
                f[0] = (*stats_fields_mut(crate::ids::StatsHandle::opt_u64((*uf(unit)).mStats))).mScale;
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
                tech_node(crate::units::rec::unit_player_handle(unit), (*cx(unit)).mCurrentResearch as i64, |n| {
                    n.handle()
                })
                .unwrap_or(0) as i64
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
            EE_UNITS_UC_SET_BUTTON => {
                let rec = &*ptr_ref::<ee_data::tables::DbUnitClass>(unit);
                (*class_links_mut(class)).mButton = crate::world::unit_class_fields::ButtonHandle::from_ptr(
                    (crate::host::game().ee_units_btn_get)(rec.mButton).cast(),
                );
                0
            }
            EE_UNITS_UC_SET_MODEL => {
                let rec = &*ptr_ref::<ee_data::tables::DbUnitClass>(unit);
                (*class_links_mut(class)).mModel = crate::world::unit_class_fields::GraphicObjectHandle::from_ptr(
                    (crate::host::game().ee_units_media_get)(rec.mGraphic as u32).cast(),
                );
                0
            }
            EE_UNITS_UC_ANIMAL_ID => (*ptr_ref::<ee_data::tables::EeDataAnimalFields>(a)).mAnimalID as i64,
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
            EE_UNITS_UC_R_UPGRADE_MODEL => {
                let cls = crate::world::unit_class::class_id_to_handle((*stats_links_mut(a)).mUnitClass);
                crate::units::host_fwd::upgrade_set_media(
                    a,
                    crate::units::upgrade_media::EE_UNITS_MEDIA_MODEL,
                    (*class_links_mut(cls)).mModel.raw() as u64,
                );
                0
            }
            EE_UNITS_UC_R_UPGRADE_ACKNOWLEDGE => {
                let cls = crate::world::unit_class::class_id_to_handle((*stats_links_mut(a)).mUnitClass);
                crate::units::host_fwd::upgrade_set_media(
                    a,
                    crate::units::upgrade_media::EE_UNITS_MEDIA_ACKNOWLEDGE + b as usize,
                    (*class_links_mut(cls)).mAcknowledgeSounds[b as usize].raw() as u64,
                );
                0
            }
            EE_UNITS_UC_R_UPGRADE_CREATION => {
                let cls = crate::world::unit_class::class_id_to_handle((*stats_links_mut(a)).mUnitClass);
                crate::units::host_fwd::upgrade_set_media(
                    a,
                    crate::units::upgrade_media::EE_UNITS_MEDIA_CREATION,
                    (*class_links_mut(cls)).mCreationSound.raw() as u64,
                );
                0
            }
            EE_UNITS_UC_R_UPGRADE_DEATH => {
                let cls = crate::world::unit_class::class_id_to_handle((*stats_links_mut(a)).mUnitClass);
                crate::units::host_fwd::upgrade_set_media(
                    a,
                    crate::units::upgrade_media::EE_UNITS_MEDIA_DEATH,
                    (*class_links_mut(cls)).mDeathSound.raw() as u64,
                );
                0
            }
            EE_UNITS_UC_R_UPGRADE_SELECTION => {
                let cls = crate::world::unit_class::class_id_to_handle((*stats_links_mut(a)).mUnitClass);
                crate::units::host_fwd::upgrade_set_media(
                    a,
                    crate::units::upgrade_media::EE_UNITS_MEDIA_SELECTION + b as usize,
                    (*class_links_mut(cls)).mSelectionSounds[b as usize].raw() as u64,
                );
                0
            }
            EE_UNITS_UC_R_ORBITAL_UPDATE => {
                let orb = &mut (&mut (*cx(unit)).mOrbitals)[b as usize];
                (crate::host::game().ee_gfx_orbital_update)(
                    &mut orb.angle,
                    orb.speed,
                    crate::units::host_fwd::tick_seconds(),
                );
                0
            }
            crate::units::ucg_sea::EE_UNITS_UCG_WHEEL_UPDATE => {
                let cxf = &mut *cx(unit);
                let stats = &*crate::units::rec::stats(unit);
                let (mode, speed, yaw) = (cxf.mCurrentPhysicsAction, cxf.mVelocity, cxf.mAngularVelocity.yaw);
                let wheel = &mut cxf.mWheels[b as usize];
                wheel.angle = crate::units::cu_wheel::ee_units_cu_wheel_angle(crate::units::cu_wheel::EeUnitsWheelIn {
                    angle: wheel.angle,
                    scale: crate::units::host_fwd::unit_scale(unit),
                    radius: wheel.radius,
                    mode,
                    speed,
                    yaw,
                    inverse_max_velocity: stats.mInverseMaxVelocity,
                    inverse_max_angular_velocity: stats.mInverseMaxAngularVelocity,
                    max_velocity: stats.mMaxVelocity,
                    tick_seconds: crate::units::host_fwd::tick_seconds(),
                });
                0
            }
            crate::units::uck_dispatch::EE_UNITS_UCK_D_AIR_SOUND => {
                let out = ptr_ref::<*mut f32>(c as u64);
                let (v, pan, pitch) = (*out, *out.add(1), *out.add(2));
                let mut outs = crate::units::uc_rest::SoundOuts { volume: &mut *v, pan: &mut *pan, pitch: &mut *pitch };
                crate::units::uc_rest::game::ee_units_uc_rest_sound(
                    crate::units::uc_rest::EE_UNITS_UC_SOUND_BASE,
                    [class, a, b as u64],
                    &mut outs,
                );
                let mut cam_out = [0.0f32; 4];
                (crate::host::game().ee_units_uu_host_sound_view)(
                    crate::units::uu_world::EE_UNITS_UU_SOUND_CAMERA,
                    Some(&[0.0; 3]),
                    Some(&mut cam_out),
                );
                let cam = [cam_out[0], cam_out[1], cam_out[2]];
                let cxu = crate::units::rec::complex_handle(a);
                let loc = crate::units::host_fwd::unit_transform(cxu);
                crate::units::uu_ffi::doppler_pitch_unnoted(*v, (*cx(cxu)).mVelocity, &loc, cam, &mut *pitch);
                0
            }
            EE_UNITS_UCP_REMOVAL_SOUND | EE_UNITS_UCP_THUNDER_SOUND => {
                let epoch = crate::units::host_fwd::player_epoch(crate::units::rec::unit_player_handle(unit));
                crate::units::host_fwd::epoch_sound(epoch, op == EE_UNITS_UCP_THUNDER_SOUND) as i64
            }
            EE_UNITS_UC_MODEL_SOUND1 => {
                let m = crate::units::host_fwd::unit_model(unit);
                (crate::host::game().ee_units_gobj_sound)(m, false, (*cx(unit)).mAnimation as usize) as i64
            }
            EE_UNITS_UC_MODEL_SOUND2 => {
                let m = crate::units::host_fwd::unit_model(unit);
                (crate::host::game().ee_units_gobj_sound)(m, true, (*cx(unit)).mAnimation as usize) as i64
            }
            EE_UNITS_UC_MODEL_SOUNDS1_AT => {
                let m = crate::units::host_fwd::unit_model(unit);
                (crate::host::game().ee_units_gobj_sound)(m, false, b as usize) as i64
            }
            EE_UNITS_UC_MODEL_SOUNDS2_AT => {
                let m = crate::units::host_fwd::unit_model(unit);
                (crate::host::game().ee_units_gobj_sound)(m, true, b as usize) as i64
            }
            EE_UNITS_UC_TAG_LIST | EE_UNITS_UCA_TAG_LIST => {
                let m = crate::units::host_fwd::unit_model(unit);
                (crate::host::game().ee_units_gobj_tag_points)(m, (*cx(unit)).mAnimation as usize) as i64
            }
            EE_UNITS_UC_TAG_COUNT | EE_UNITS_UC_TAGS_SIZE | EE_UNITS_UCA_TAG_COUNT => {
                (crate::host::game().ee_units_tag_op)(0, a, 0).1 as i64
            }
            EE_UNITS_UC_FIND_TURRET_PART => {
                let m = crate::units::host_fwd::unit_model(unit);
                let list = (crate::host::game().ee_units_gobj_tag_points)(m, (*cx(unit)).mAnimation as usize);
                let tag = (crate::host::game().ee_units_tag_op)(1, list, (*cx(unit)).mWeaponTagPoint as usize).0;
                let (tag_model, _) = (crate::host::game().ee_units_tag_op)(2, tag, 0);
                i64::from((crate::host::game().ee_preload_find_turret_part)(m, tag_model, &mut *ptr_mut::<u32>(a)))
            }
            EE_UNITS_UC_MODEL_TAGS => {
                let m = crate::units::host_fwd::unit_model(unit);
                (crate::host::game().ee_units_gobj_find_tags)(m, b as u8, c as i32) as i64
            }
            EE_UNITS_UC_RIPPLE_TAGS => {
                let m = crate::units::host_fwd::unit_model(unit);
                (crate::host::game().ee_units_gobj_find_tags)(m, (*cx(unit)).mAnimation as u8, 0x22) as i64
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
            EE_UNITS_UC_TURRET_PART_TRANSFORM => {
                let m = crate::units::host_fwd::unit_model(unit);
                (crate::host::game().ee_units_gobj_turret_part)(
                    m,
                    b as usize,
                    None,
                    Some(&mut *ptr_mut::<[[f32; 4]; 4]>(a)),
                );
                0
            }
            EE_UNITS_UC_TAGS_SCALE => {
                (crate::host::game().ee_gfx_tags_scale)(
                    &mut *ptr_mut::<ee_base::math::types::GeTransformation>(b as u64),
                    crate::units::host_fwd::unit_scale(unit),
                );
                0
            }
            EE_UNITS_UC_TAG_POINT_AT => {
                let tag = (crate::host::game().ee_units_tag_op)(1, a, b as u32 as usize).0;
                let mut pt = [0.0f32; 3];
                (crate::host::game().ee_gfx_tag_point)(
                    p(tag),
                    crate::units::host_fwd::unit_frame(unit),
                    ptr_ref::<[[f32; 4]; 4]>(c as u64),
                    std::ptr::null(),
                    &mut pt,
                );
                f[0] = pt[0];
                f[1] = pt[1];
                f[2] = pt[2];
                0
            }
            EE_UNITS_UCB_TAGS_EMPTY => i64::from((crate::host::game().ee_units_tag_op)(0, a, 0).1 == 0),
            EE_UNITS_UCB_TAGS_SCALE_STATS => {
                (crate::host::game().ee_gfx_tags_scale)(
                    &mut *ptr_mut::<ee_base::math::types::GeTransformation>(b as u64),
                    (*crate::units::rec::stats(unit)).mScale,
                );
                0
            }
            EE_UNITS_UCB_TAG0_POINT => {
                let tag = (crate::host::game().ee_units_tag_op)(1, a, 0).0;
                let mut pt = [0.0f32; 3];
                (crate::host::game().ee_gfx_tag_point)(
                    p(tag),
                    crate::units::host_fwd::unit_frame(b as u64),
                    ptr_ref::<[[f32; 4]; 4]>(c as u64),
                    std::ptr::null(),
                    &mut pt,
                );
                f[0] = pt[0];
                f[1] = pt[1];
                f[2] = pt[2];
                0
            }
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
                let tag = (crate::host::game().ee_units_tag_op)(1, a, (*cx(unit)).mWeaponTagPoint as usize).0;
                let mut pt = [0.0f32; 3];
                (crate::host::game().ee_gfx_tag_offset)(
                    p(tag),
                    crate::units::host_fwd::unit_frame(unit),
                    std::ptr::null(),
                    &mut pt,
                );
                f[0] = pt[0];
                f[1] = pt[1];
                f[2] = pt[2];
                0
            }
            _ => return None,
        })
    }
}

/// The answer of the class bodies' host's statement `op` (`ee_units_cls_host`'s and `EEUnitClassMoveOp`'s: `a` the
/// unit, `b` a goal or another object, `io.p` a point; None: the C++ host answers it).
///
/// # Safety
/// As the host's: live objects.
pub(crate) unsafe fn cls(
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

    // SAFETY: the host's contract: each statement on live objects, as its C++ did
    unsafe {
        let state = || (*cx(a)).mGoalState.map_or(0, crate::ids::GoalId::to_raw);
        Some(match op {
            // the world's map and mesh (ee_game gamecpp unit_map.rs; sim round 1)
            crate::units::cls_host::EE_UNITS_CLS_IS_SPACE_MAP => crate::units::host_fwd::is_space_map(),
            EE_UNITS_CLS_CR_SET_SCALE => {
                crate::units::host_fwd::set_unit_scale(a, io.f);
                0
            }
            crate::units::cls_level_host::EE_UNITS_CLS_LV_CAMERA_OFF => {
                (crate::host::game().g_camera_following)().write(false);
                0
            }
            EE_UNITS_CLS_MV_CLOSEST_TILE => {
                let xy = io.list.cast::<i32>();
                let (tile, x, y) = (crate::host::game().ee_units_map_closest_tile)(0, io.p);
                *xy = x;
                *xy.add(1) = y;
                tile as i64
            }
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
            EE_UNITS_CLS_QUEUE_GOALS => (*queue(a, c as u32 as i64)).len() as i64,
            EE_UNITS_CLS_MV_GOAL_LOCATION => {
                ee_units_goal_point(EE_UNITS_GOAL_LOCATION, g(b), 0, &mut io.p, true);
                0
            }
            EE_UNITS_CLS_MV_GOAL_DESTINATION => {
                ee_units_goal_point(EE_UNITS_GOAL_DESTINATION, g(b), a, &mut io.p, true);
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
                crate::units::goals::ee_units_unit_set_goal(a, h(goal), c != 0, 0);
                0
            }
            EE_UNITS_CLS_CR_HAS_LOCATION => has_location(b),
            EE_UNITS_CLS_CR_DECK_GOAL => {
                h(ee_units_goal_new_location(false, io.p[0], io.p[1], io.p[2], true, false, 0.0, false, 0)) as i64
            }
            EE_UNITS_CLS_CR_SET_LOCATION_POINT => {
                crate::units::goal_calls::ee_units_goal_set_location_point_any(g(b), io.p[0], io.p[1], io.p[2]);
                0
            }
            EE_UNITS_CLS_CR_LOCATION_GOAL_POINT => {
                let at = ee_units_goal_location_point_any(g(state()));
                io.p = [at.x, at.y, at.z];
                0
            }
            EE_UNITS_CLS_LV_SET_FACING => {
                (*cx(a)).mFacing = c as u32;
                0
            }
            EE_UNITS_CLS_ST_CAMOUFLAGE_TIMING => {
                use ee_data::world_constants::EEWorldConstant as W;
                io.f = f32::from_bits(world_float(W::kWorldCamouflageTiming as u32, false) as u32);
                0
            }
            EE_UNITS_CLS_R_LOAD_GOAL => cast(state(), K::kGoalLoadTransport) as i64,
            EE_UNITS_CLS_R_LOAD_GOAL_TILE => {
                let x = crate::units::goal_calls::ee_units_goal_field(EE_UNITS_GOAL_LOAD_FIELDS, g(b), 2) as i32;
                let y = crate::units::goal_calls::ee_units_goal_field(EE_UNITS_GOAL_LOAD_FIELDS, g(b), 3) as i32;
                i64::from(x as u32) | (i64::from(y as u32) << 32)
            }
            EE_UNITS_CLS_R_ATTACK_GOAL => cast(state(), K::kGoalAttackUnit) as i64,
            EE_UNITS_CLS_R_ATTACK_TARGET_OF => attack_of(b).target as i64,
            EE_UNITS_CLS_R_PATROL_TARGET => call(EE_UNITS_GOAL_PATROL_TARGET, b, 0, 0),
            // round 21, fork H: the minimap's dot, the cloak's area effects, the trial location
            crate::units::cls_status_host::EE_UNITS_CLS_ST_MINI_MAP
            | crate::units::cls_status_host::EE_UNITS_CLS_ST_MINI_MAP_SHOW => {
                use crate::units::host_fwd::minimap;
                let (x, y) = ((*rts(a)).mTileX, (*rts(a)).mTileY);
                if op == crate::units::cls_status_host::EE_UNITS_CLS_ST_MINI_MAP {
                    (crate::host::game().ee_gamecpp_minimap_move_unit)(minimap(), p(a), x, y, -10000, -10000);
                } else {
                    (crate::host::game().ee_gamecpp_minimap_move_unit)(minimap(), p(a), -10000, -10000, x, y);
                }
                0
            }
            crate::units::cls_status_host::EE_UNITS_CLS_ST_AREA_CLOAK => {
                let list = std::ptr::addr_of_mut!((*cx(a)).mAffectingAreaEffects);
                let v = io.list.cast::<i32>();
                (crate::host::game().ee_screens_ael_apply_modifiers)(list.cast(), 3, v, v.add(1), p(a));
                0
            }
            crate::units::cls_host::EE_UNITS_CLS_SET_LOCATION => {
                crate::units::u12a_small::game::cu_set_location(a, io.p[0], io.p[1], io.p[2], false);
                0
            }
            crate::units::cls_carrier_host::EE_UNITS_CLS_CR_TAG_LIST => {
                let m = crate::units::host_fwd::unit_model(a);
                (crate::host::game().ee_units_gobj_tag_points)(m, (*cx(a)).mAnimation as usize) as i64
            }
            crate::units::cls_carrier_host::EE_UNITS_CLS_CR_TAG_COUNT => {
                (crate::host::game().ee_units_tag_op)(0, b, 0).1 as i64
            }
            crate::units::cls_carrier_host::EE_UNITS_CLS_CR_TAG => {
                let tag = (crate::host::game().ee_units_tag_op)(1, d as u64, c as usize).0;
                (crate::host::game().ee_gfx_tag_point)(
                    p(tag),
                    crate::units::host_fwd::unit_frame(b),
                    io.list.cast::<[[f32; 4]; 4]>(),
                    std::ptr::null(),
                    &mut io.p,
                );
                0
            }
            crate::units::cls_host::EE_UNITS_CLS_R_HULL_CENTER => {
                let hc = crate::astar::objects::with_area(b, |ar, _| ar.hull_center).unwrap_or_default();
                (hc.x as u32 as i64) | ((hc.y as u32 as i64) << 32)
            }
            crate::units::cls_host::EE_UNITS_CLS_SHORE_IN_REGION => {
                let id = b as u16;
                let list = &mut *io.list.cast::<crate::units::cls_host::EeUnitsClsListHandle>();
                for (x, y) in crate::astar::area_shore::ee_astar_continent_shore_in_regions(a, &[id], c as i32) {
                    crate::units::cls_host::ee_units_cls_push(list, x, y);
                }
                0
            }
            crate::units::cls_host::EE_UNITS_CLS_SHORE_NEXT_TO => {
                let list = &mut *io.list.cast::<crate::units::cls_host::EeUnitsClsListHandle>();
                for (x, y) in crate::astar::area_shore::ee_astar_continent_shore_next_to(a, b as u16) {
                    crate::units::cls_host::ee_units_cls_push(list, x, y);
                }
                0
            }
            crate::units::cls_host::EE_UNITS_CLS_ADJACENT_IDS => {
                if let Some(r) = crate::astar::world_view::cm() {
                    for id in crate::astar::cm_queries::adjacent_ids(r, b as u16, false) {
                        crate::units::cls_host::ee_units_cls_push(
                            &mut *io.list.cast::<crate::units::cls_host::EeUnitsClsListHandle>(),
                            i32::from(id),
                            0,
                        );
                    }
                }
                0
            }
            _ => return None,
        })
    }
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
            let ptr = crate::tech::civ::ee_tech_civ_power_record(power);
            // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
            (unsafe { crate::world::view::Record::from_ptr(ptr) }.get().mChance as f32).to_bits() as i32
        }
        EE_COMBAT_SHOT_R_FREE_CAMERA => crate::units::host_fwd::free_camera() as i32,
        EE_COMBAT_SHOT_MINIMAP_OFF => {
            use crate::units::host_fwd::minimap;
            let (tx, ty) = crate::units::rec::with_unit(unit, |u| (u.rts.mTileX, u.rts.mTileY)).unwrap_or((0, 0));
            (crate::host::game().ee_gamecpp_minimap_move_unit)(minimap(), p(unit), tx, ty, -10000, -10000);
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
            unit_effect(unit, class_links(class)?.mDeathEffect.raw() as u64, 0, false);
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
            // TODO(WP-A/WP-E): thread &mut World through uc_host_fwd
            let mut world = crate::World::new();
            ee_units_class_action_changed(&mut world, EE_UNITS_ACTION_BASE, class, unit);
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
            // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
            let kind = *unsafe { crate::world::view::Record::<i32>::at_offset(pm, 0) }.get();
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
        EE_COMBAT_SHOT_X_SET_CONTAINS => {
            // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
            let set =
                unsafe { crate::world::view::Record::<crate::app::unit_sets::EeUnitSet>::at_offset(a as usize, 0) }
                    .get();
            i64::from(crate::app::unit_sets::ee_unit_set_contains(set, b as u32 as u32))
        }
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
            ee_units_goal_point(EE_UNITS_GOAL_LOCATION, g(a), 0, &mut pt, true);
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
            // SAFETY: a live calamity class (host contract, unverified: census-laundering.md)
            let set = unsafe { crate::units::rec::with_calamity_class(a, |c| c.mUnitSet as usize) }.unwrap_or(0);
            crate::app::unit_sets::ee_unit_sets_get(set) as usize as i64
        }
        EE_COMBAT_SHOT_X_PLAY => {
            (crate::host::game().ee_units_snd_play_sample)(a, at[0], at[1], at[2], false, true);
            0
        }
        _ => return None,
    })
}
