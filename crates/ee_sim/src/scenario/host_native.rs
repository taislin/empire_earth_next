//! The scenario manager's world-channel statements answered in Rust (scenario/RTS round 5, fork E): the cases of
//! EEScenarioManager.cpp's `ee_scenariocpp_world_*` hosts that only read or wrote a Rust record (a unit's, a
//! complex unit's, a player's, a computer player's, the manager's, the host context's) or only called a Rust export
//! (`ee_units_*`, `ee_cp_pl_*`, `ee_scenario_en_*`). entry.rs's `world` asks [`world`] after the world views; None
//! hands the operation on to the C++ host. Each answer is the C++ statement's, with its `int64_t` conversions.

// the records keep the C++ member names; c_long/c_ulong are 32 bits on Windows
#![allow(non_snake_case, clippy::unnecessary_cast)]

use std::ffi::c_void;

use crate::scenario::ai_store::{EE_SCENARIO_WK_AI_FIELDS, EE_SCENARIO_WK_AI_NEXT_ATTACK_NOW};
use crate::scenario::ca_compose::{EE_SCENARIO_WK_CAPTURE, EE_SCENARIO_WK_SIGHT_OFF, EE_SCENARIO_WK_SIGHT_ON};
use crate::scenario::effect::*;
use crate::scenario::effect_text::*;
use crate::scenario::entry::{
    ee_scenario_en_cap_unit_change, ee_scenario_en_effect_create_units, ee_scenario_en_find_placement,
    ee_scenario_en_object_pick_unit_type, ee_scenario_en_round, EeScenarioHostContext, EE_SCENARIO_MN_ADD_PENDING,
    EE_SCENARIO_MN_END_CINEMATIC, EE_SCENARIO_MN_SET_TIMED_HAS_RUN, EE_SCENARIO_MN_START_CINEMATIC,
};
use crate::scenario::lists::EE_SCENARIO_LIST_OBJECTS;
use crate::scenario::object_reads::{EE_SCENARIO_WZ_PREVIOUS_X, EE_SCENARIO_WZ_PREVIOUS_Y};
use crate::scenario::task::*;
use crate::scenario::unit_change::*;
use crate::scenario::world_compose::*;
use crate::scenario::world_route::{
    ee_scenario_bits_f32 as fb, ee_scenario_f32_bits as bits, EE_SCENARIO_WORLD_RUN_CREATED,
    EE_SCENARIO_WORLD_RUN_OBJECT, EE_SCENARIO_WORLD_RUN_SET_UNITS,
};
use crate::units::ag_host as ag;
use crate::units::goal_calls as gc;
use crate::units::group_host as go;
use crate::units::player_kind::{kind_of, EeUnitsPlayerKindTag};
use crate::world::view::WorldView;

// the exports the statements called
mod sys {
    pub use crate::ai::next_game::trace::ee_ai_out_of_synch_checksum;
    pub use crate::cp::player_game::{ee_cp_pl_set_active, ee_cp_pl_set_next_attack_time};
    pub use crate::units::cu_body::game::ee_units_cu_body;
    pub use crate::units::player_body::game::ee_units_player_body;
    pub use crate::units::player_kind::{detach_unit, unit_taken};
    pub use crate::units::player_rest::game::ee_units_player_rest;
    pub use crate::units::u12a_small::game::ee_units_cu_tiny;
    pub use crate::units::uck_kinds::game::ee_units_uck_call;
    pub use crate::units::unit_calls::game::ee_units_unit_call;
}

fn p(h: u64) -> *mut c_void {
    core::ptr::with_exposed_provenance_mut(h as usize)
}

use crate::scenario::world_views::{
    complex_of_id_in, mutate_complex, mutate_unit, read_world, unit_id_in, write_world,
};

fn complex_in(w: &crate::World, h: u64) -> u64 {
    unit_id_in(w, h).and_then(|id| w.units().get(id)).map_or(0, |u| w.units().handle_of_opt(u.unit.mComplexUnit))
}

fn read_unit<R: Default>(h: u64, f: impl FnOnce(&crate::world::unit::Unit) -> R) -> R {
    crate::scenario::world_views::read_unit(h, f).unwrap_or_default()
}

fn read_complex<R: Default>(h: u64, f: impl FnOnce(u64, &crate::world::unit::Unit) -> R) -> R {
    crate::scenario::world_views::read_complex(h, f).unwrap_or_default()
}

fn complex_of(h: u64) -> u64 {
    read_world(|w| complex_in(w, h))
}

fn player_of(h: u64) -> u64 {
    crate::units::rec::unit_player_handle(h)
}

fn class_of(h: u64) -> u64 {
    crate::units::rec::unit_class_handle(h)
}

fn tile_xy_of(h: u64) -> (i64, i64) {
    read_unit(h, |u| (u.rts.mTileX as i64, u.rts.mTileY as i64))
}

use crate::scenario::world_views::with_read;

/// The answer to world operation `op` (arguments `a`, context `ctx`), or None for the C++ host's. `unit` is
/// `gWorld.GetUnit(id)`'s handle; `manager` is `gWorld.mScenarioManager`.
///
pub fn world(
    ctx: &mut crate::scenario::host::ScenarioHostTarget<'_>,
    op: u32,
    a: &[i64],
    unit: &dyn Fn(i64) -> u64,
    manager: &dyn Fn() -> *mut c_void,
) -> Option<i64> {
    let (ctx_host, mut ctx_run) = match ctx {
        crate::scenario::host::ScenarioHostTarget::Host(h) => (&mut **h, None),
        crate::scenario::host::ScenarioHostTarget::Run(r) => (&mut r.ctx, Some(&mut r.state)),
    };
    use crate::units::cls_dispatch::EE_UNITS_BODY_FLIES_OVER;
    use crate::units::cu_body::{EE_UNITS_CU_DO_SET_BUILT, EE_UNITS_CU_DO_START_ACTION};
    use crate::units::cu_cargo::{EE_UNITS_CU_DO_ADD_GARRISON, EE_UNITS_CU_DO_ORDER_REPAIR};
    use crate::units::cu_life::EE_UNITS_CU_DO_CLEAR_GOALS;
    use crate::units::cu_misc::{
        EE_UNITS_CU_DO_CLEAR_GOAL_QUEUE, EE_UNITS_CU_DO_SET_DISABLED, EE_UNITS_CU_DO_TAKE_OFF_MAP,
    };
    use crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED;
    use crate::units::unit_calls::{EE_UNITS_VC_KILL, EE_UNITS_VC_SIGHT_OFF_HERE, EE_UNITS_VC_SIGHT_ON_HERE};
    with_read(|t| {
        let w = WorldView::global(t);
        // `gWorld.GetPlayer((unsigned long)i)`
        let player_at = |i: i64| w.and_then(|w| w.player(i as u32 as usize)).map_or(0, |p| p.handle());
        // `gWorld.mScenarioManager->GetScenarioObject((unsigned long)i)` (NULL past the end)
        let object_at = |i: i64| {
            crate::ids::ScenarioManagerId::from_raw(manager() as usize as u64)
                .and_then(|mid| {
                    crate::scenario::store::with_manager(mid, |mgr| {
                        mgr.lists.list(EE_SCENARIO_LIST_OBJECTS).get(i as u32 as usize).map_or(0, |id| id.to_raw())
                    })
                })
                .unwrap_or(0)
        };
        {
            let effect = || {
                crate::ids::ScenarioElementId::from_raw(ctx_host.effect as usize as u64)
                    .and_then(|id| crate::scenario::store::with_effect(id, |e| e.mFields))
                    .unwrap_or_default()
            };
            let with_cp = |player: u64, f: &dyn Fn(&mut crate::cp::fields::EeCpFields)| {
                write_world(|w| {
                    if let Some(cp) = w
                        .player_id_of_addr(player as usize)
                        .and_then(|id| w.player_mut(id))
                        .and_then(|p| p.computer.as_deref_mut())
                    {
                        f(&mut cp.fields);
                    }
                });
            };
            // `EEUnitClassOfKind<kind>(class)`: the class when its category's kinds have the bit, else NULL
            let class_of_kind = |class: u64, kind: u64| {
                if class == 0 {
                    return 0;
                }
                let Some(category) = read_world(|w| w.unit_classes().by_handle(class).map(|c| c.fields.mCategory))
                else {
                    return 0;
                };
                let kinds =
                    if category < 256 { crate::units::kinds::EE_UNIT_CLASS_KINDS[category as usize] } else { 0 };
                if kinds & kind != 0 {
                    class
                } else {
                    0
                }
            };
            if op == EE_SCENARIO_WORLD_CU_SET {
                // EEChangeUnit's writes of the context's unit (field a0, value a1)
                let u = ctx_host.unit as u64;
                match a[0] {
                    // `SetResourceAmount(value)` / `SetFlightTime(value)` / unit variables
                    EE_SCENARIO_CU_RESOURCE_AMOUNT | EE_SCENARIO_CU_RESOURCE_TYPE | EE_SCENARIO_CU_FLIGHT_TIME => {
                        write_world(|w| {
                            let Some(uid) = unit_id_in(w, u) else {
                                return;
                            };
                            match a[0] {
                                EE_SCENARIO_CU_RESOURCE_AMOUNT => {
                                    if let Some(unit) = w.units_mut().get_mut(uid) {
                                        unit.unit.mResourceAmount = a[1] as i32;
                                    }
                                }
                                EE_SCENARIO_CU_RESOURCE_TYPE => {
                                    if let Some(unit) = w.units_mut().get_mut(uid) {
                                        unit.unit.mResourceType = a[1] as u32;
                                    }
                                }
                                _ => {
                                    if let Some((_, cid)) = complex_of_id_in(w, uid) {
                                        if let Some(unit) = w.units_mut().get_mut(cid) {
                                            unit.complex.mFlightTime = a[1] as i32;
                                        }
                                    }
                                }
                            }
                        });
                    }
                    EE_SCENARIO_CU_GARRISON => {
                        let (c, population) = read_complex(u, |c, unit| (c, unit.complex.mGarrisonPopulation as i64));
                        sys::ee_units_cu_body(EE_UNITS_CU_DO_ADD_GARRISON, p(c), a[1] as i32 as i64, population, 0);
                    }
                    EE_SCENARIO_CU_BUILT => {
                        let c = complex_of(u);
                        sys::ee_units_cu_body(EE_UNITS_CU_DO_SET_BUILT, p(c), (a[1] != 0) as i64, 1, 1);
                    }
                    f if (EE_SCENARIO_CU_VARIABLE..EE_SCENARIO_CU_VARIABLE + 3).contains(&f) => {
                        let idx = (f - EE_SCENARIO_CU_VARIABLE) as usize;
                        write_world(|w| {
                            if let Some((_, cid)) = unit_id_in(w, u).and_then(|uid| complex_of_id_in(w, uid)) {
                                if let Some(unit) = w.units_mut().get_mut(cid) {
                                    if let Some(slot) = unit.complex.mUnitVariables.get_mut(idx) {
                                        *slot = a[1] as i32;
                                    }
                                }
                            }
                        });
                    }
                    _ => return None,
                }
                return Some(0);
            }
            Some(match op {
                // a class attribute's and Set AI Variable's (ca_compose.rs, ai_store.rs; on handles)
                EE_SCENARIO_WK_CAPTURE => {
                    // TEST ONLY: SMCU
                    let args: [i32; 7] = [
                        a[0] as u32 as i32,
                        (a[0] >> 32) as i32,
                        a[1] as u32 as i32,
                        (a[1] >> 32) as i32,
                        a[2] as u32 as i32,
                        (a[2] >> 32) as i32,
                        0,
                    ];
                    ee_scenario_en_cap_unit_change(
                        1,
                        &args,
                        std::ptr::null(),
                        p(a[3] as u64),
                        p(a[4] as u64),
                        a[5] as u32,
                    );
                    0
                }
                EE_SCENARIO_WK_SIGHT_OFF => {
                    sys::ee_units_unit_call(EE_UNITS_VC_SIGHT_OFF_HERE, p(complex_of(a[0] as u64)), 0, 0, 0, 0);
                    0
                }
                EE_SCENARIO_WK_SIGHT_ON => {
                    sys::ee_units_unit_call(EE_UNITS_VC_SIGHT_ON_HERE, p(a[0] as u64), 0, 0, 0, 0);
                    0
                }
                EE_SCENARIO_WK_AI_FIELDS => {
                    let player = player_at(a[0]);
                    if player == 0 {
                        0
                    } else {
                        write_world(|w| {
                            w.player_id_of_addr(player as usize)
                                .and_then(|id| w.player_mut(id))
                                .and_then(|p| p.computer.as_deref_mut())
                                .map_or(0, |cp| core::ptr::from_mut(&mut cp.fields) as usize as i64)
                        })
                    }
                }
                EE_SCENARIO_WK_AI_NEXT_ATTACK_NOW => {
                    let time = w.map_or(0, |w| w.game_time());
                    sys::ee_cp_pl_set_next_attack_time(player_at(a[0]), time as i32 as u32);
                    0
                }
                // the effect run's single statements (world_compose.rs; units by id, players by index)
                EE_SCENARIO_WX_DETACH => {
                    let u = unit(a[0]);
                    let (pl, c) = read_world(|w| {
                        unit_id_in(w, u).and_then(|id| w.units().get(id)).map_or((0, 0), |unit| {
                            (
                                crate::units::rec::player_handle_in(w, unit.rts.mPlayer),
                                w.units().handle_of_opt(unit.unit.mComplexUnit),
                            )
                        })
                    });
                    sys::detach_unit(pl, c);
                    0
                }
                EE_SCENARIO_WX_ORDER_REPAIR => {
                    let c = complex_of(unit(a[0]));
                    sys::ee_units_cu_body(EE_UNITS_CU_DO_ORDER_REPAIR, p(c), unit(a[1]) as i64, 0, 0);
                    0
                }
                EE_SCENARIO_WX_START_ACTION => {
                    let c = complex_of(unit(a[0]));
                    sys::ee_units_cu_body(EE_UNITS_CU_DO_START_ACTION, p(c), a[1] as i32 as i64, 0, 0);
                    0
                }
                EE_SCENARIO_WX_ACTION_CHANGED => {
                    let (c, cls_id) = read_complex(unit(a[0]), |c, u| (c, u.unit.mUnitClass));
                    let cls = crate::units::rec::class_handle(cls_id);
                    sys::ee_units_uck_call(EE_UNITS_UCK_DO_ACTION_CHANGED, p(cls), p(c), 0, 0, 0, 0.0);
                    0
                }
                EE_SCENARIO_WX_TAKE_OFF_MAP => {
                    sys::ee_units_cu_body(EE_UNITS_CU_DO_TAKE_OFF_MAP, p(complex_of(unit(a[0]))), 0, 0, 0);
                    0
                }
                x if (EE_SCENARIO_WX_AI_TOGGLE..EE_SCENARIO_WX_AI_TOGGLE + 8).contains(&x) => {
                    let player = player_at(a[0]);
                    let on = a[1] != 0;
                    match x - EE_SCENARIO_WX_AI_TOGGLE {
                        0 => sys::ee_cp_pl_set_active(player, on),
                        1 => with_cp(player, &|c| c.mIsCheating = on),
                        2 => with_cp(player, &|c| c.mCanAttack = on),
                        3 => with_cp(player, &|c| c.mCanDefend = on),
                        4 => with_cp(player, &|c| c.mCanBuild = on),
                        5 => with_cp(player, &|c| c.mCanExplore = on),
                        6 => with_cp(player, &|c| c.mIgnoreOthers = on),
                        _ => with_cp(player, &|c| c.mCanGather = on),
                    }
                    0
                }
                EE_SCENARIO_WX_AI_FAVORITE_AIR => {
                    with_cp(player_at(a[0]), &|c| c.mFavoriteAirType = a[1] as u32);
                    0
                }
                EE_SCENARIO_WX_AI_FAVORITE_LAND => {
                    with_cp(player_at(a[0]), &|c| c.mFavoriteLandType = a[1] as u32);
                    0
                }
                EE_SCENARIO_WX_AI_FAVORITE_SEA => {
                    with_cp(player_at(a[0]), &|c| c.mFavoriteSeaType = a[1] as u32);
                    0
                }
                EE_SCENARIO_WX_U0DC_X => bits(read_complex(unit(a[0]), |_, u| u.complex.mU0DC.x)),
                EE_SCENARIO_WX_U0DC_Y => bits(read_complex(unit(a[0]), |_, u| u.complex.mU0DC.y)),
                EE_SCENARIO_WX_LAST_MAP_POSITION => {
                    let m = ctx_run.as_deref_mut().expect("effect run").mTransformation.m;
                    mutate_complex(unit(a[0]), |u| {
                        u.complex.mLastMapPosition =
                            ee_base::math::types::Ge3DPoint { x: m[0][3], y: m[1][3], z: m[2][3] };
                    });
                    0
                }
                EE_SCENARIO_WX_CLASS_FLIES_OVER => {
                    let class = crate::world::view::ClassView::by_index(t, a[0] as usize).map_or(0, |k| k.handle());
                    let r = crate::units::uck_dispatch::game::run_dispatch(
                        EE_UNITS_BODY_FLIES_OVER,
                        (class, 0),
                        (0, 0, 0),
                        None,
                    );
                    (r != 0) as i64
                }
                // the object reads' (object_reads.rs): the context's unit's previous location
                EE_SCENARIO_WZ_PREVIOUS_X => read_complex(ctx_host.unit as u64, |_, u| u.complex.mU0DC.x as i32 as i64),
                EE_SCENARIO_WZ_PREVIOUS_Y => read_complex(ctx_host.unit as u64, |_, u| u.complex.mU0DC.y as i32 as i64),
                // the effect run's texts' Change Unit statements (effect_text.rs) on the context's unit
                EE_SCENARIO_WY_CU_START_ACTION => {
                    let c = complex_of(ctx_host.unit as u64);
                    sys::ee_units_cu_body(EE_UNITS_CU_DO_START_ACTION, p(c), a[0] as i32 as i64, 0, 0);
                    0
                }
                EE_SCENARIO_WY_CU_ACTION_CHANGED => {
                    let (c, cls_id) = read_complex(ctx_host.unit as u64, |c, u| (c, u.unit.mUnitClass));
                    let cls = crate::units::rec::class_handle(cls_id);
                    sys::ee_units_uck_call(EE_UNITS_UCK_DO_ACTION_CHANGED, p(cls), p(c), 0, 0, 0, 0.0);
                    0
                }
                EE_SCENARIO_WY_CU_KILL => {
                    sys::ee_units_unit_call(EE_UNITS_VC_KILL, ctx_host.unit, 0, 0, 0, 0);
                    0
                }
                EE_SCENARIO_WY_CU_RESOURCE_ZERO => {
                    // `SetResourceAmount(0)`
                    mutate_unit(ctx_host.unit as u64, |unit| unit.unit.mResourceAmount = 0);
                    0
                }
                EE_SCENARIO_WY_CU_TAKEN => {
                    let u = ctx_host.unit as u64;
                    sys::unit_taken(player_of(u), u, false);
                    0
                }
                // the run host's (effect.rs)
                EE_SCENARIO_WORLD_PLAYER_IS_HUMAN => (kind_of(player_at(a[0])) == EeUnitsPlayerKindTag::Human) as i64,
                EE_SCENARIO_WORLD_PLAYER_IS_COMPUTER => {
                    (kind_of(player_at(a[0])) == EeUnitsPlayerKindTag::Computer) as i64
                }
                EE_SCENARIO_WORLD_OBJECT_PICK => ee_scenario_en_object_pick_unit_type(p(object_at(a[0]))) as i64,
                EE_SCENARIO_WORLD_CREATE_UNITS => {
                    ee_scenario_en_effect_create_units(ctx_host.effect);
                    0
                }
                EE_SCENARIO_WORLD_CLEAR_GOALS => {
                    let c = complex_of(unit(a[0]));
                    sys::ee_units_cu_body(EE_UNITS_CU_DO_CLEAR_GOALS, p(c), a[1] as u32 as i32 as i64, 0, 0);
                    0
                }
                EE_SCENARIO_WORLD_CLEAR_QUEUE => {
                    let c = complex_of(unit(a[0]));
                    sys::ee_units_cu_body(EE_UNITS_CU_DO_CLEAR_GOAL_QUEUE, p(c), a[1] as u32 as i64, 0, 0);
                    0
                }
                EE_SCENARIO_WORLD_SET_DISABLED => {
                    let c = complex_of(unit(a[0]));
                    sys::ee_units_cu_body(EE_UNITS_CU_DO_SET_DISABLED, p(c), (a[1] != 0) as i64, 0, 0);
                    0
                }
                EE_SCENARIO_WORLD_COMPUTER_SET_ACTIVE => {
                    let player = w.and_then(|w| w.player(a[0] as u32 as usize));
                    sys::ee_cp_pl_set_active(player.map_or(0, |p| p.computer_player_handle()), a[1] != 0);
                    0
                }
                EE_SCENARIO_WORLD_DIALOG_IDLE => {
                    // `!mIsShowingDialog && mMessages.size() == 0` (the manager's records)
                    let m = manager();
                    let idle = crate::ids::ScenarioManagerId::from_raw(m as usize as u64)
                        .and_then(|mid| {
                            crate::scenario::store::with_manager(mid, |mgr| {
                                !mgr.fields.mIsShowingDialog && mgr.messages.items.is_empty()
                            })
                        })
                        .unwrap_or(false);
                    idle as i64
                }
                // the upgrade's SetRange and SetMaxVelocity (a class attribute's; on handles)
                crate::scenario::ca_compose::EE_SCENARIO_WK_SET_RANGE => {
                    crate::scenario::event_native::set_range(
                        a[0] as u64,
                        crate::scenario::world_route::ee_scenario_bits_f32(a[1]),
                    );
                    0
                }
                crate::scenario::ca_compose::EE_SCENARIO_WK_SET_VELOCITY => {
                    crate::scenario::event_native::set_max_velocity(
                        a[0] as u64,
                        crate::scenario::world_route::ee_scenario_bits_f32(a[1]),
                    );
                    0
                }
                // EEPlayer::NoticeTargetPlayer: empty, never overridden
                EE_SCENARIO_WORLD_NOTICE_TARGET => 0,
                EE_SCENARIO_WORLD_ADD_PENDING => {
                    ee_scenario_en_round(manager(), EE_SCENARIO_MN_ADD_PENDING, ctx_host.effect, 0, 0);
                    0
                }
                EE_SCENARIO_WORLD_START_CINEMATIC => {
                    ee_scenario_en_round(manager(), EE_SCENARIO_MN_START_CINEMATIC, std::ptr::null(), 0, 0);
                    0
                }
                EE_SCENARIO_WORLD_END_CINEMATIC => {
                    ee_scenario_en_round(manager(), EE_SCENARIO_MN_END_CINEMATIC, std::ptr::null(), 0, 0);
                    0
                }
                EE_SCENARIO_WORLD_TIMED_NOT_RUN => {
                    ee_scenario_en_round(manager(), EE_SCENARIO_MN_SET_TIMED_HAS_RUN, ctx_host.effect, 0, 0);
                    0
                }
                EE_SCENARIO_WORLD_RUN_OBJECT => {
                    let o = object_at(effect().mObject as i64);
                    ctx_host.object = p(o);
                    o as i64
                }
                // the run's group, found units and held unit (run_state.rs: the record's)
                EE_SCENARIO_WX_GROUP_CREATE => {
                    ctx_run.as_deref_mut().expect("effect run").mGroup =
                        go::ee_units_group_new(2, p(player_at(a[0])), 0);
                    ctx_run.as_deref_mut().expect("effect run").mGroup as i64
                }
                EE_SCENARIO_WX_UNIT_GROUP_CREATE => {
                    let pl = crate::units::rec::player_handle(read_complex(unit(a[0]), |_, u| u.rts.mPlayer));
                    ctx_run.as_deref_mut().expect("effect run").mGroup = go::ee_units_group_new(2, p(pl), 0);
                    ctx_run.as_deref_mut().expect("effect run").mGroup as i64
                }
                EE_SCENARIO_WX_GROUP_PEND => {
                    pend(player_at(a[0]), ctx_run.as_deref_mut().expect("effect run").mGroup);
                    0
                }
                EE_SCENARIO_WX_UNIT_GROUP_PEND => {
                    let pl = crate::units::rec::player_handle(read_complex(unit(a[0]), |_, u| u.rts.mPlayer));
                    pend(pl, ctx_run.as_deref_mut().expect("effect run").mGroup);
                    0
                }
                EE_SCENARIO_WX_GROUP_FIND | EE_SCENARIO_WX_GROUP_FIND_NAVAL => {
                    let (i, kind) = if op == EE_SCENARIO_WX_GROUP_FIND {
                        (0, crate::unit_ids::EEUnitKindFlag::kUnitKindCitizen as i64)
                    } else {
                        (1, crate::unit_ids::EEUnitKindFlag::kUnitKindNavalCitizen as i64)
                    };
                    ctx_run.as_deref_mut().expect("effect run").mFound[i] = core::ptr::with_exposed_provenance_mut(
                        go::ee_units_group_get(ctx_run.as_deref_mut().expect("effect run").mGroup, 4, kind) as usize,
                    );
                    ctx_run.as_deref_mut().expect("effect run").mFound[i] as i64
                }
                EE_SCENARIO_WX_FOUND => {
                    (!ctx_run.as_deref_mut().expect("effect run").mFound[a[0] as usize].is_null()) as i64
                }
                EE_SCENARIO_WX_GROUP_SPREAD_AT_UNIT => {
                    let (x, y) = tile_xy_of(unit(a[0]));
                    ag::ee_units_ag_spread_around_tile(
                        ctx_run.as_deref_mut().expect("effect run").mGroup as u64,
                        x as i32,
                        y as i32,
                        0,
                    );
                    0
                }
                EE_SCENARIO_WX_GROUP_SPREAD_AROUND => {
                    let u = unit(a[0]);
                    let (x, y) = tile_xy_of(u);
                    ag::ee_units_ag_spread_around_unit(
                        ctx_run.as_deref_mut().expect("effect run").mGroup as u64,
                        u,
                        x as i32,
                        y as i32,
                    );
                    0
                }
                EE_SCENARIO_WORLD_GROUP_SPREAD => {
                    ag::ee_units_ag_spread_around_tile(
                        ctx_run.as_deref_mut().expect("effect run").mGroup as u64,
                        a[0] as i32 as i32,
                        a[1] as i32 as i32,
                        0,
                    );
                    0
                }
                EE_SCENARIO_WX_GROUP_CLEAR_GOAL => {
                    go::ee_units_group_do(ctx_run.as_deref_mut().expect("effect run").mGroup, 16, std::ptr::null_mut());
                    0
                }
                EE_SCENARIO_WX_GROUP_FINISH => {
                    go::ee_units_group_do(ctx_run.as_deref_mut().expect("effect run").mGroup, 15, std::ptr::null_mut());
                    0
                }
                EE_SCENARIO_WX_GROUP_ADD_COMPLEX => {
                    go::ee_units_group_do(
                        ctx_run.as_deref_mut().expect("effect run").mGroup,
                        13,
                        p(complex_of(unit(a[0]))),
                    );
                    0
                }
                EE_SCENARIO_WORLD_GROUP_ADD => {
                    go::ee_units_group_do(
                        ctx_run.as_deref_mut().expect("effect run").mGroup,
                        13,
                        p(complex_of(unit(a[0]))),
                    );
                    0
                }
                EE_SCENARIO_WX_GROUP_ACTION => crate::units::group_obj::with_fields_mut(
                    ctx_run.as_deref_mut().expect("effect run").mGroup as usize as u64,
                    |f| {
                        f.mAction = a[0] as i32;
                        f.mAction as i64
                    },
                ),
                EE_SCENARIO_WX_GROUP_PLAN => {
                    ag::ee_units_ag_plan(ctx_run.as_deref_mut().expect("effect run").mGroup as u64);
                    0
                }
                EE_SCENARIO_WORLD_GROUP_KEEP_MOBILE => {
                    ag::ee_units_ag_keep_mobile(ctx_run.as_deref_mut().expect("effect run").mGroup as u64);
                    0
                }
                EE_SCENARIO_WX_GROUP_UNIT_IS_NOT => {
                    (go::ee_units_group_unit(ctx_run.as_deref_mut().expect("effect run").mGroup, a[0] as u32 as i32)
                        as u64
                        != unit(a[1])) as i64
                }
                EE_SCENARIO_WX_FIRST_TILE_X | EE_SCENARIO_WX_FIRST_TILE_Y => {
                    let (x, y) = tile_xy_of(go::ee_units_group_unit(
                        ctx_run.as_deref_mut().expect("effect run").mGroup,
                        0,
                    ) as u64);
                    if op == EE_SCENARIO_WX_FIRST_TILE_X {
                        x
                    } else {
                        y
                    }
                }
                EE_SCENARIO_WORLD_GROUP_COUNT => {
                    go::ee_units_group_len(ctx_run.as_deref_mut().expect("effect run").mGroup) as i64
                }
                EE_SCENARIO_WORLD_GROUP_UNIT | EE_SCENARIO_WORLD_GROUP_FIRST => {
                    let i = if op == EE_SCENARIO_WORLD_GROUP_UNIT { a[0] as u32 as i32 } else { 0 };
                    // `SMEID(unit)`: its id as 32 bits, -1 for none
                    let h = go::ee_units_group_unit(ctx_run.as_deref_mut().expect("effect run").mGroup, i) as u64;
                    read_unit(h, |u| Some(u.rts.mUnitID as i64)).unwrap_or(-1)
                }
                EE_SCENARIO_WX_HOLD => {
                    ctx_run.as_deref_mut().expect("effect run").mHeld = p(unit(a[0]));
                    ctx_run.as_deref_mut().expect("effect run").mHeld as i64
                }
                EE_SCENARIO_WX_HELD_KILL => {
                    sys::ee_units_unit_call(
                        EE_UNITS_VC_KILL,
                        ctx_run.as_deref_mut().expect("effect run").mHeld,
                        (a[0] != 0) as i64,
                        0,
                        0,
                        0,
                    );
                    0
                }
                EE_SCENARIO_WX_HELD_ON_NODE => {
                    read_unit(ctx_run.as_deref_mut().expect("effect run").mHeld as u64, |u| u.rts.mTileNode.is_some())
                        as i64
                }
                // the calamity's class
                EE_SCENARIO_WX_CAL_HAS => !ctx_run.as_deref_mut().expect("effect run").mCalamity.is_null() as i64,
                EE_SCENARIO_WX_CAL_KIND | EE_SCENARIO_WY_CAL_TARGET_KIND => {
                    let class = ctx_run.as_deref_mut().expect("effect run").mCalamity as u64;
                    let kind = (crate::host::game().ee_units_g_calamity_class_fields)(class)
                        .map_or(0, |f| f.mClassEnum as i32);
                    crate::tech::calamity_class::ee_calamity_class_target_kind(kind) as i32 as i64
                }
                // the calamity's tile walk: `gWorld.mMap->GetTile((long)x, (long)y)` (the task placement's point for
                // PLACE_TILE), its height, its unit nodes (the members at the world layout's offsets)
                EE_SCENARIO_WX_MAP_TILE | EE_SCENARIO_WX_PLACE_TILE => {
                    let (x, y) = if op == EE_SCENARIO_WX_MAP_TILE {
                        (a[0] as i32, a[1] as i32)
                    } else {
                        (
                            ctx_run.as_deref_mut().expect("effect run").mPlace.x as i32,
                            ctx_run.as_deref_mut().expect("effect run").mPlace.y as i32,
                        )
                    };
                    let tile = w
                        .and_then(|w| w.map())
                        .and_then(|m| m.tile(x as u32 as i64, y as u32 as i64))
                        .map_or(0, |k| k.handle());
                    ctx_run.as_deref_mut().expect("effect run").mMapTile =
                        core::ptr::with_exposed_provenance_mut(tile as usize);
                    tile as i64
                }
                EE_SCENARIO_WX_PLACE_TILE_HEIGHT => bits(
                    crate::units::rec::with_tile_mut(
                        ctx_run.as_deref_mut().expect("effect run").mMapTile as usize as u64,
                        |t| t.height(),
                    )
                    .unwrap_or(0.0),
                ),
                EE_SCENARIO_WX_NODE_FIRST | EE_SCENARIO_WX_NODE_NEXT => {
                    let node = if op == EE_SCENARIO_WX_NODE_FIRST {
                        crate::units::rec::with_tile_mut(
                            ctx_run.as_deref_mut().expect("effect run").mMapTile as usize as u64,
                            |t| crate::world::map::tile_cursor::first(t) as usize,
                        )
                        .unwrap_or(0)
                    } else {
                        crate::world::map::tile_cursor::next(
                            ctx_run.as_deref_mut().expect("effect run").mNode as usize as u64,
                        ) as usize
                    };
                    ctx_run.as_deref_mut().expect("effect run").mNode = core::ptr::with_exposed_provenance_mut(node);
                    node as i64
                }
                EE_SCENARIO_WX_NODE_NO_UNIT => {
                    (crate::world::map::tile_cursor::unit(
                        ctx_run.as_deref_mut().expect("effect run").mNode as usize as u64,
                    ) == 0) as i64
                }
                // `unit->GetPlayer()->KillUnit(unit, false)` (ee_game's RTSPlayer, through the game hooks)
                EE_SCENARIO_WX_HELD_PLAYER_KILL | EE_SCENARIO_WY_CU_KILL_UNIT => {
                    let u = if op == EE_SCENARIO_WY_CU_KILL_UNIT {
                        ctx_host.unit
                    } else {
                        ctx_run.as_deref_mut().expect("effect run").mHeld
                    } as u64;
                    crate::world::game_hooks::player_kill_unit(player_of(u), u);
                    0
                }
                // the airport's controller: the complex unit's player's `mAirTraffic[class's mAirTrafficType - 1]`
                EE_SCENARIO_WX_AIRPORT_REMOVE | EE_SCENARIO_WX_AIRPORT_ADD => {
                    let u = unit(a[0]);
                    let (c, atc) = read_world(|w| {
                        let Some(uid) = unit_id_in(w, u) else {
                            return (0, None);
                        };
                        let Some(unit_rec) = w.units().get(uid) else {
                            return (0, None);
                        };
                        let kind = unit_rec
                            .unit
                            .mUnitClass
                            .and_then(|cid| w.class(cid))
                            .map_or(0, |k| k.fields.mAirTrafficType as usize);
                        let Some((c, cid)) = complex_of_id_in(w, uid) else {
                            return (0, None);
                        };
                        let pid = w.units().get(cid).and_then(|cu| cu.rts.mPlayer);
                        let atc = pid
                            .and_then(|id| w.player(id))
                            .and_then(|pl| pl.objects.mAirTraffic.get(kind.wrapping_sub(1)).copied().flatten());
                        (c, atc)
                    });
                    if let Some(atc) = atc {
                        if op == EE_SCENARIO_WX_AIRPORT_REMOVE {
                            crate::units::atc::ee_units_atc_remove_airport(atc, p(c));
                        } else {
                            crate::units::atc::host_add_airport(atc, p(c));
                        }
                    }
                    0
                }
                // the complex unit's off-map record in its player's lists (its reason set to 2)
                EE_SCENARIO_WX_OFF_MAP_INFO | EE_SCENARIO_WX_OFF_MAP_REASON => {
                    let (c, pid) = read_complex(unit(a[0]), |c, cu| (c, cu.rts.mPlayer));
                    let pl = crate::units::rec::player_handle(pid);
                    write_world(|w| {
                        let Some(lists) = w
                            .player_id_of_addr(pl as usize)
                            .and_then(|id| w.player_mut(id))
                            .and_then(|p| p.lists.as_deref_mut())
                        else {
                            return 0;
                        };
                        if op == EE_SCENARIO_WX_OFF_MAP_INFO {
                            crate::units::player_lists::ee_units_off_map_info(lists, c) as i64
                        } else {
                            if let Some(info) = lists.off_map_find(c) {
                                info.mReason = 2;
                            }
                            2
                        }
                    })
                }
                // ---- sim round 1: the run's goals, town patrol and lists (run_state.rs), the units' refits
                // `complex->GetComplexUnit()->SetFlightTime(complex->GetStats()->mFlightTime)` and its ammunition twin
                // (units by id); Create Units' on a unit's handle
                EE_SCENARIO_WX_REFUEL | EE_SCENARIO_WC_REFUEL | EE_SCENARIO_WC_SET_POWER => {
                    let base = if op == EE_SCENARIO_WX_REFUEL { unit(a[0]) } else { a[0] as u64 };
                    let is_wx = op == EE_SCENARIO_WX_REFUEL;
                    write_world(|w| {
                        let u = if is_wx { complex_in(w, base) } else { base };
                        let Some(uid) = unit_id_in(w, u) else {
                            return;
                        };
                        let Some((_, cid)) = complex_of_id_in(w, uid) else {
                            return;
                        };
                        let Some(stats_h) = w.units().get(uid).and_then(|unit| unit.unit.mStats) else {
                            return;
                        };
                        let Some(stats) = w.upgrade(stats_h.raw() as u64).map(|u| u.fields) else {
                            return;
                        };
                        if op == EE_SCENARIO_WC_SET_POWER {
                            let power = stats.mPower;
                            if let Some(unit) = w.units_mut().get_mut(cid) {
                                unit.complex.mPower = power;
                            }
                        } else {
                            let ft = stats.mFlightTime;
                            if let Some(unit) = w.units_mut().get_mut(cid) {
                                unit.complex.mFlightTime = ft;
                            }
                        }
                    });
                    0
                }
                EE_SCENARIO_WX_REARM | EE_SCENARIO_WC_REARM => {
                    let base = if op == EE_SCENARIO_WX_REARM { unit(a[0]) } else { a[0] as u64 };
                    let is_wx = op == EE_SCENARIO_WX_REARM;
                    write_world(|w| {
                        let u = if is_wx { complex_in(w, base) } else { base };
                        let Some(uid) = unit_id_in(w, u) else {
                            return;
                        };
                        let Some((_, cid)) = complex_of_id_in(w, uid) else {
                            return;
                        };
                        let class_h = w
                            .units()
                            .get(uid)
                            .and_then(|unit| unit.unit.mUnitClass)
                            .and_then(|cid| w.class(cid))
                            .map_or(0, crate::world::UnitClass::as_handle);
                        let Some(cls) = w.unit_classes().by_handle(class_h) else {
                            return;
                        };
                        let ammo = cls.fields.mAmmunition as u32;
                        if let Some(unit) = w.units_mut().get_mut(cid) {
                            unit.complex.mAmmunition = ammo;
                        }
                    });
                    0
                }
                EE_SCENARIO_WC_SET_BUILT => {
                    sys::ee_units_cu_body(EE_UNITS_CU_DO_SET_BUILT, p(complex_of(a[0] as u64)), 1, 0, 1);
                    0
                }
                EE_SCENARIO_WC_FIND_PLACEMENT => {
                    let s = ctx_run.as_deref_mut().expect("effect run");
                    ee_scenario_en_find_placement(
                        ctx_host.object,
                        a[0] as u32,
                        &mut s.mCreateLocation.x,
                        &mut s.mCreateLocation.y,
                        true,
                    ) as i64
                }
                // `class->CreateUnit(NULL, (long)x, (long)y, player, false)` at the run's location
                EE_SCENARIO_WC_CREATE => {
                    let l = ctx_run.as_deref_mut().expect("effect run").mCreateLocation;
                    let xy = (l.x as i32 as u32) as i64 | (((l.y as i32 as u32) as u64) << 32) as i64;
                    crate::units::uck_dispatch::game::run_dispatch(
                        crate::units::cls_dispatch::EE_UNITS_BODY_CREATE_UNIT,
                        (a[0] as u64, 0),
                        (0, xy, (a[1] as i32 as i64) * 2),
                        None,
                    )
                }
                EE_SCENARIO_WC_T_APPLY | EE_SCENARIO_WX_T_APPLY | EE_SCENARIO_WX_FACE_APPLY => {
                    let s = ctx_run.as_deref_mut().expect("effect run");
                    let (u, t) = match op {
                        EE_SCENARIO_WC_T_APPLY => (complex_of(a[0] as u64), &s.mCreateTransform),
                        EE_SCENARIO_WX_T_APPLY => (complex_of(unit(a[0])), &s.mTransformation),
                        _ => (complex_of(unit(a[0])), &s.mFace),
                    };
                    crate::units::u12a_small::game::ee_units_cu_set_transformation(u, &t.m, true);
                    0
                }
                EE_SCENARIO_WC_PUSH_CREATED => {
                    let id = read_unit(a[0] as u64, |u| u.rts.mUnitID);
                    ctx_run.as_deref_mut().expect("effect run").lists().created.push(id);
                    0
                }
                EE_SCENARIO_WORLD_RUN_CREATED => {
                    ctx_run.as_deref_mut().expect("effect run").lists().created.len() as i64
                }
                EE_SCENARIO_WORLD_RUN_SET_UNITS => {
                    use crate::world::unit_arrays::VecMember;
                    let created: Vec<u32> =
                        std::mem::take(&mut ctx_run.as_deref_mut().expect("effect run").lists().created);
                    if let Some(oid) = crate::ids::ScenarioElementId::from_raw(ctx_host.object as usize as u64) {
                        crate::scenario::store::with_object_mut(oid, |o| o.mUnits.assign(&created));
                    }
                    ctx_run.as_deref_mut().expect("effect run").lists().created = created;
                    0
                }
                // the calamity's tile walk: the units it has seen
                EE_SCENARIO_WX_NODE_SEEN | EE_SCENARIO_WX_NODE_MARK => {
                    let u = crate::world::map::tile_cursor::unit(
                        ctx_run.as_deref_mut().expect("effect run").mNode as usize as u64,
                    ) as usize;
                    if op == EE_SCENARIO_WX_NODE_MARK {
                        ctx_run.as_deref_mut().expect("effect run").lists().seen.push(u);
                        0
                    } else {
                        ctx_run.as_deref_mut().expect("effect run").lists().seen.contains(&u) as i64
                    }
                }
                // the group's new goal
                EE_SCENARIO_WX_GOAL_GATHER
                | EE_SCENARIO_WX_GOAL_ATTACK
                | EE_SCENARIO_WX_GOAL_DROPOFF
                | EE_SCENARIO_WX_GOAL_TILE
                | EE_SCENARIO_WX_GOAL_PATROL_POINT
                | EE_SCENARIO_WX_GOAL_PATROL_NEW
                | EE_SCENARIO_WX_GOAL_MOVE
                | EE_SCENARIO_WX_GOAL_EXPLORE
                | EE_SCENARIO_WX_GOAL_TOWN_PATROL => {
                    use crate::units::rust_goal::*;
                    let gather = crate::unit_ids::EEUnitGoalKind::kGoalGather as u8;
                    let s = ctx_run.as_deref_mut().expect("effect run");
                    let goal = match op {
                        EE_SCENARIO_WX_GOAL_GATHER => {
                            gc::ee_units_goal_new_io(gather, true, EE_UNITS_GOAL_NEW_GATHER, unit(a[0]), 0, None)
                        }
                        EE_SCENARIO_WX_GOAL_ATTACK => gc::ee_units_goal_new_call(
                            2,
                            true,
                            crate::combat::goal_dispatch::EE_COMBAT_GOAL_NEW_ATTACK,
                            go::ee_units_group_unit(s.mGroup, 0) as u64,
                            unit(a[0]),
                            0,
                            0,
                            0,
                        ),
                        EE_SCENARIO_WX_GOAL_DROPOFF => gc::ee_units_goal_new_io(
                            gather,
                            true,
                            EE_UNITS_GOAL_NEW_GATHER,
                            0,
                            complex_of(unit(a[0])),
                            None,
                        ),
                        EE_SCENARIO_WX_GOAL_TILE => gc::ee_units_goal_new_location(
                            true,
                            a[0] as i32 as f32,
                            a[1] as i32 as f32,
                            0.0,
                            true,
                            false,
                            0.0,
                            false,
                            0,
                        ),
                        EE_SCENARIO_WX_GOAL_PATROL_POINT => {
                            let (c, patrol) = read_complex(unit(a[0]), |c, u| {
                                (c, u.complex.mPatrolGroup.map_or(0, crate::ids::PatrolGroupId::to_raw))
                            });
                            gc::ee_units_goal_new_io(9, true, EE_UNITS_GOAL_NEW_PATROL, patrol, c, None)
                        }
                        EE_SCENARIO_WX_GOAL_PATROL_NEW => {
                            gc::ee_units_goal_new_io(9, true, EE_UNITS_GOAL_PATROL_NEW_EMPTY, 0, 0, None)
                        }
                        EE_SCENARIO_WX_GOAL_MOVE => gc::ee_units_goal_new_location(
                            true,
                            fb(a[0]),
                            fb(a[1]),
                            0.0,
                            a[2] != 0,
                            false,
                            0.0,
                            false,
                            0,
                        ),
                        EE_SCENARIO_WX_GOAL_EXPLORE => {
                            gc::ee_units_goal_new_io(10, true, EE_UNITS_GOAL_NEW_EXPLORE, 0, 0, None)
                        }
                        _ => gc::ee_units_goal_new_io(
                            9,
                            true,
                            EE_UNITS_GOAL_NEW_PATROL,
                            s.mPatrol.map_or(0, crate::ids::PatrolGroupId::to_raw),
                            s.mPatrolTarget as u64,
                            None,
                        ),
                    };
                    s.mGroupGoal = goal;
                    goal as i64
                }
                EE_SCENARIO_WX_GROUP_SET_GOAL => {
                    go::ee_units_group_set_goal(
                        ctx_run.as_deref_mut().expect("effect run").mGroup,
                        ctx_run.as_deref_mut().expect("effect run").mGroupGoal.cast(),
                        false,
                    );
                    0
                }
                // a unit's new goal
                EE_SCENARIO_WX_UGOAL_HEAL
                | EE_SCENARIO_WX_UGOAL_LOCATION
                | EE_SCENARIO_WX_UGOAL_UNLOAD
                | EE_SCENARIO_WX_UGOAL_POINT => {
                    let goal = match op {
                        EE_SCENARIO_WX_UGOAL_HEAL => gc::ee_units_goal_new_io(
                            15,
                            true,
                            crate::combat::goal_dispatch::EE_COMBAT_GOAL_NEW_HEAL,
                            complex_of(unit(a[0])),
                            0,
                            None,
                        ),
                        EE_SCENARIO_WX_UGOAL_LOCATION => gc::ee_units_goal_new_location(
                            true,
                            fb(a[0]),
                            fb(a[1]),
                            0.0,
                            a[2] != 0,
                            false,
                            0.0,
                            false,
                            0,
                        ),
                        EE_SCENARIO_WX_UGOAL_UNLOAD => gc::ee_units_goal_new_call(
                            8,
                            true,
                            crate::units::rust_goal::EE_UNITS_GOAL_NEW_UNLOAD,
                            complex_of(unit(a[0])),
                            0,
                            fb(a[1]) as i32 as i64,
                            fb(a[2]) as i32 as i64,
                            0,
                        ),
                        _ => gc::ee_units_goal_new_location(true, fb(a[0]), fb(a[1]), 0.0, true, false, 0.0, false, 0),
                    };
                    ctx_run.as_deref_mut().expect("effect run").mUnitGoal = goal;
                    goal as i64
                }
                EE_SCENARIO_WX_UNIT_SET_GOAL => {
                    crate::units::goals::ee_units_unit_set_goal(
                        complex_of(unit(a[0])),
                        ctx_run.as_deref_mut().expect("effect run").mUnitGoal as u64,
                        false,
                        0,
                    );
                    0
                }
                EE_SCENARIO_WX_UGOAL_CAN_UNLOAD => {
                    let can = crate::units::goal_obj::ee_units_goal_call(
                        crate::units::rust_goal::EE_UNITS_GOAL_UNLOAD_CAN_UNLOAD,
                        ctx_run.as_deref_mut().expect("effect run").mUnitGoal,
                        0,
                        0,
                        std::ptr::null_mut(),
                    );
                    (can != 0) as i64
                }
                // `delete goal`
                EE_SCENARIO_WX_UGOAL_DELETE | EE_SCENARIO_WORLD_GOAL_DELETE => {
                    let goal = if op == EE_SCENARIO_WX_UGOAL_DELETE {
                        ctx_run.as_deref_mut().expect("effect run").mUnitGoal
                    } else {
                        ctx_run.as_deref_mut().expect("effect run").mGoal
                    };
                    if !goal.is_null() {
                        crate::units::goal_obj::ee_units_goal_call(
                            crate::units::rust_goal::EE_UNITS_GOAL_DESTROY,
                            goal,
                            0,
                            0,
                            std::ptr::null_mut(),
                        );
                        crate::units::goal_obj::ee_units_goal_dealloc(goal);
                    }
                    0
                }
                // the load goal: `EELoadGarrisonGoalCast(complex->GetGoal())` and the transport's
                EE_SCENARIO_WX_GOAL_CAST_GARRISON | EE_SCENARIO_WX_GOAL_CAST_TRANSPORT => {
                    let kind = if op == EE_SCENARIO_WX_GOAL_CAST_GARRISON {
                        crate::unit_ids::EEUnitGoalKind::kGoalLoadGarrison
                    } else {
                        crate::unit_ids::EEUnitGoalKind::kGoalLoadTransport
                    } as u8;
                    let goal = read_complex(unit(a[0]), |_, u| {
                        core::ptr::without_provenance_mut::<crate::units::goal_obj::EeUnitsGoalBase>(
                            u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw) as usize,
                        )
                    });
                    ctx_run.as_deref_mut().expect("effect run").mGoal =
                        if !goal.is_null() && crate::units::goal_obj::goal_kind_at(goal as usize) == kind {
                            goal
                        } else {
                            std::ptr::null_mut()
                        };
                    ctx_run.as_deref_mut().expect("effect run").mGoal as i64
                }
                EE_SCENARIO_WX_SET_RUN_GOAL => {
                    crate::units::goals::ee_units_unit_set_goal(
                        complex_of(unit(a[0])),
                        ctx_run.as_deref_mut().expect("effect run").mGoal as u64,
                        false,
                        0,
                    );
                    0
                }
                EE_SCENARIO_WX_SET_RUN_GOAL_CLONE => {
                    let goal = ctx_run.as_deref_mut().expect("effect run").mGoal;
                    let clone = crate::units::goal_obj::ee_units_goal_call(
                        crate::units::rust_goal::EE_UNITS_GOAL_CLONE,
                        goal,
                        0,
                        u64::from(crate::units::goal_obj::goal_b1c(goal as usize as u64)),
                        std::ptr::null_mut(),
                    );
                    crate::units::goals::ee_units_unit_set_goal(complex_of(unit(a[0])), clone as u64, false, 0);
                    0
                }
                EE_SCENARIO_WORLD_GOAL_VALID => {
                    (gc::ee_units_goal_field(
                        crate::units::rust_goal::EE_UNITS_GOAL_LOAD_FIELDS,
                        ctx_run.as_deref_mut().expect("effect run").mGoal,
                        4,
                    ) != 0) as i64
                }
                EE_SCENARIO_WORLD_GOAL_LOAD_TILE => {
                    let goal = ctx_run.as_deref().expect("effect run").mGoal;
                    let f = |i| gc::ee_units_goal_field(crate::units::rust_goal::EE_UNITS_GOAL_LOAD_FIELDS, goal, i);
                    crate::scenario::world_route::ee_scenario_pack_xy(f(2) as i32, f(3) as i32)
                }
                // the patrol goal's group: its points, the first unit's player's patrol list
                EE_SCENARIO_WX_PATROL_ADD_FIRST | EE_SCENARIO_WX_PATROL_ADD | EE_SCENARIO_WX_FIRST_ADD_PATROL => {
                    let s = ctx_run.as_deref_mut().expect("effect run");
                    // the goal's group crosses its integer answer (the id's `to_raw`)
                    let group = crate::units::goal_obj::ee_units_goal_call(
                        crate::units::rust_goal::EE_UNITS_GOAL_PATROL_GROUP,
                        s.mGroupGoal,
                        0,
                        0,
                        std::ptr::null_mut(),
                    ) as u64;
                    let first = go::ee_units_group_unit(s.mGroup, 0) as u64;
                    match op {
                        EE_SCENARIO_WX_PATROL_ADD_FIRST => {
                            let (x, y) = tile_xy_of(first);
                            crate::units::patrol_group::game_add_point(
                                group,
                                x as i32 as f32,
                                y as i32 as f32,
                                a[0] as u32,
                            );
                        }
                        EE_SCENARIO_WX_PATROL_ADD => {
                            crate::units::patrol_group::game_add_point(group, fb(a[1]), fb(a[2]), a[0] as u32);
                        }
                        _ => {
                            crate::units::player_lists::player_op(
                                player_of(first),
                                crate::units::player_lists::EE_UNITS_LISTS_PATROLS,
                                crate::units::player_lists::ListOp::Add(group as u64),
                            );
                        }
                    }
                    0
                }
                EE_SCENARIO_WX_QUEUE_LOCATION => {
                    let goal =
                        gc::ee_units_goal_new_location(true, fb(a[1]), fb(a[2]), 0.0, a[3] != 0, false, 0.0, false, 0);
                    crate::units::goals::ee_units_unit_queue_goal(
                        complex_of(unit(a[0])),
                        goal as u64,
                        a[4] as u32 as u32,
                    );
                    0
                }
                EE_SCENARIO_WX_OBJECT_EVALUATE => {
                    crate::scenario::entry::ee_scenario_en_object_evaluate(p(object_at(a[0])), false) as i64
                }
                EE_SCENARIO_WX_PLACE_ON_GROUND => {
                    let f = ctx_run.as_deref_mut().expect("effect run").mFacePoint;
                    crate::units::cu_more::game::ee_units_cu_more(
                        crate::units::cu_more::EE_UNITS_CUM_DO_PLACE_ON_GROUND,
                        complex_of(unit(a[0])),
                        0,
                        0,
                        0,
                        f.x,
                        f.y,
                        f.z,
                        None,
                        None,
                    );
                    0
                }
                EE_SCENARIO_WX_UNLOAD_CARGO => {
                    let (id, container_id) =
                        read_complex(unit(a[0]), |_, u| (u.rts.mUnitID as i64, u.complex.mContainer));
                    let container = crate::units::rec::unit_handle(container_id);
                    let t = ctx_run.as_deref_mut().expect("effect run").mTransformation.m;
                    crate::units::cu_body::game::unload_cargo_by_id_matrix(container, id, &t);
                    0
                }
                // the town patrol: the complex unit's nearest town, its patrol group, the group's nearest unit
                EE_SCENARIO_WX_TOWN_FIND => {
                    let town = sys::ee_units_cu_body(
                        crate::units::cu_world::EE_UNITS_CU_DO_FIND_NEAREST_TOWN,
                        p(complex_of(unit(a[0]))),
                        0,
                        0,
                        0,
                    );
                    ctx_run.as_deref_mut().expect("effect run").mTown =
                        core::ptr::with_exposed_provenance_mut(town as usize);
                    ctx_run.as_deref_mut().expect("effect run").mTown as i64
                }
                EE_SCENARIO_WX_TOWN_PATROL => {
                    let town = ctx_run.as_deref_mut().expect("effect run").mTown as u64;
                    let pg = crate::astar::objects::with_town_fields(town, |t| t.mPatrolGroup).flatten();
                    ctx_run.as_deref_mut().expect("effect run").mPatrol = pg;
                    // the group crosses the answer as its id (`to_raw`, 0 none)
                    pg.map_or(0, crate::ids::PatrolGroupId::to_raw) as i64
                }
                EE_SCENARIO_WX_PATROL_NEAREST => {
                    let (x, y) = read_complex(unit(a[0]), |_, u| (u.rts.mTileX as i64, u.rts.mTileY as i64));
                    let group =
                        ctx_run.as_deref().expect("effect run").mPatrol.map_or(0, crate::ids::PatrolGroupId::to_raw);
                    let target = crate::units::patrol_group::ee_units_pg_nearest(group, (x as i32, y as i32));
                    // the point's unit (an `EEComplexUnit*`, as the run keeps it)
                    ctx_run.as_deref_mut().expect("effect run").mPatrolTarget =
                        core::ptr::with_exposed_provenance_mut(target as usize);
                    ctx_run.as_deref_mut().expect("effect run").mPatrolTarget as i64
                }
                EE_SCENARIO_WX_TASK_FIND_PLACEMENT => {
                    let u = unit(a[0]);
                    let kind = read_world(|w| {
                        unit_id_in(w, u)
                            .and_then(|id| w.units().get(id))
                            .and_then(|u| u.unit.mUnitClass)
                            .and_then(|cid| w.class(cid))
                            .map_or(0, |k| k.fields.mUnitType)
                    });
                    let s = ctx_run.as_deref_mut().expect("effect run");
                    ee_scenario_en_find_placement(
                        p(object_at(effect().mObject as i64)),
                        kind,
                        &mut s.mPlace.x,
                        &mut s.mPlace.y,
                        true,
                    ) as i64
                }
                // `SetIsDeletable` / `SetIsCommandable` (each writes only a changed value: the same)
                EE_SCENARIO_WORLD_SET_DELETABLE => {
                    mutate_complex(unit(a[0]), |u| u.complex.mIsDeletable = a[1] != 0);
                    0
                }
                EE_SCENARIO_WORLD_SET_COMMANDABLE => {
                    mutate_complex(unit(a[0]), |u| u.complex.mIsCommandable = a[1] != 0);
                    0
                }
                // the object reads' (on handles)
                crate::scenario::object_reads::EE_SCENARIO_WZ_AREA => {
                    crate::ids::ScenarioManagerId::from_raw(manager() as usize as u64)
                        .and_then(|mid| {
                            crate::scenario::store::with_manager(mid, |mgr| {
                                mgr.lists
                                    .list(crate::scenario::lists::EE_SCENARIO_LIST_AREAS)
                                    .get(a[0] as u32 as usize)
                                    .map_or(0, |e| e.to_raw() as i64)
                            })
                        })
                        .unwrap_or(0)
                }
                crate::scenario::object_reads::EE_SCENARIO_WZ_AREA_CONTAINS_UNIT => {
                    crate::scenario::entry::ee_scenario_en_area_contains_unit(p(a[0] as u64), p(a[1] as u64)) as i64
                }
                crate::scenario::object_reads::EE_SCENARIO_WZ_NEAREST_TILE => {
                    let (mut tx, mut ty) = (0i32, 0i32);
                    crate::units::eu_body::game::ee_units_eu_nearest_footprint_tile(
                        a[0] as u64,
                        a[1] as u64,
                        &mut tx,
                        &mut ty,
                    );
                    crate::scenario::object_reads::pack(tx, ty)
                }
                crate::scenario::ca_compose::EE_SCENARIO_WK_HERD_ACTIVE => {
                    crate::astar::objects::with_herd_fields_mut(a[0] as u64, |h| h.mIsActive = a[1] != 0);
                    (a[1] != 0) as i64
                }
                // ---- the load goal's units and the units its transport refused (the run's lists)
                EE_SCENARIO_WORLD_LOAD_CLEAR => {
                    ctx_run.as_deref_mut().expect("effect run").lists().load.clear();
                    0
                }
                EE_SCENARIO_WORLD_LOAD_PUSH => {
                    let c = complex_of(unit(a[0]));
                    ctx_run.as_deref_mut().expect("effect run").lists().load.push(c);
                    0
                }
                EE_SCENARIO_WX_LOAD_PUSH_GROUP_UNIT => {
                    let u =
                        go::ee_units_group_unit(ctx_run.as_deref_mut().expect("effect run").mGroup, a[0] as u32 as i32)
                            as u64;
                    ctx_run.as_deref_mut().expect("effect run").lists().load.push(u);
                    0
                }
                EE_SCENARIO_WORLD_LOAD_COUNT => ctx_run.as_deref_mut().expect("effect run").lists().load.len() as i64,
                // `SMEID(unit)`: its id as 32 bits, -1 for none
                EE_SCENARIO_WORLD_LOAD_AT => {
                    let h = ctx_run.as_deref_mut().expect("effect run").lists().load[a[0] as usize];
                    read_unit(h, |u| Some(u.rts.mUnitID as i64)).unwrap_or(-1)
                }
                EE_SCENARIO_WORLD_REJECTED_COUNT => {
                    ctx_run.as_deref_mut().expect("effect run").lists().rejected.len() as i64
                }
                EE_SCENARIO_WX_GROUP_ADD_REJECTED => {
                    let u = ctx_run.as_deref_mut().expect("effect run").lists().rejected[a[0] as usize];
                    go::ee_units_group_do(ctx_run.as_deref_mut().expect("effect run").mGroup, 13, p(u));
                    0
                }
                // `goal->AddUnits(load)`
                EE_SCENARIO_WX_GOAL_ADD_LOAD => {
                    let goal = ctx_run.as_deref_mut().expect("effect run").mGoal;
                    for u in ctx_run.as_deref_mut().expect("effect run").lists().load.clone() {
                        crate::units::goal_obj::ee_units_goal_call(
                            crate::units::rust_goal::EE_UNITS_GOAL_LOAD_ADD_UNIT,
                            goal,
                            u,
                            0,
                            std::ptr::null_mut(),
                        );
                    }
                    0
                }
                // `EEUGRust::NewLoad(kind, true, container, load)` (it sorts the list by id and drops the repeats)
                EE_SCENARIO_WX_GOAL_NEW_LOAD => {
                    let container = complex_of(unit(a[1]));
                    let mut load = std::mem::take(&mut ctx_run.as_deref_mut().expect("effect run").lists().load);
                    gc::sort_load_units(&mut load);
                    let goal = gc::new_load(a[0] as u8, true, container, &load);
                    ctx_run.as_deref_mut().expect("effect run").lists().load = load;
                    ctx_run.as_deref_mut().expect("effect run").mGoal = goal;
                    goal as i64
                }
                // the transport's class's FilterLoadable (NULL for a class of another kind, as the C++ cast's)
                EE_SCENARIO_WX_FILTER_LOADABLE => {
                    let u = unit(a[0]);
                    let (cls, transport) = read_world(|w| {
                        unit_id_in(w, u).and_then(|id| w.units().get(id)).map_or((0, 0), |unit| {
                            (
                                unit.unit
                                    .mUnitClass
                                    .and_then(|cid| w.class(cid))
                                    .map_or(0, crate::world::UnitClass::as_handle),
                                w.units().handle_of_opt(unit.unit.mComplexUnit),
                            )
                        })
                    });
                    let class = class_of_kind(cls, crate::units::kinds::EE_CLASS_KIND_TRANSPORT);
                    let lists = ctx_run.expect("effect run").lists();
                    let (mut load, mut rejected) =
                        (std::mem::take(&mut lists.load), std::mem::take(&mut lists.rejected));
                    crate::units::ucn_noted::filter_loadable_list(class, &mut load, transport, &mut rejected);
                    lists.load = load;
                    lists.rejected = rejected;
                    0
                }
                EE_SCENARIO_WORLD_CAN_HEAL => {
                    let (u0, u1) = (unit(a[0]), unit(a[1]));
                    let (c, target) = read_world(|w| (complex_in(w, u0), complex_in(w, u1)));
                    (crate::units::uu_fill::game::ee_units_lf_can_heal(c, target) != 0) as i64
                }
                // the gate's other parts (the class NULL for a class of another kind, as the C++ cast's)
                EE_SCENARIO_WX_GATE_SECOND | EE_SCENARIO_WX_GATE_FOURTH => {
                    let (c, cls_id) = read_complex(unit(a[0]), |c, u| (c, u.unit.mUnitClass));
                    let cls = crate::units::rec::class_handle(cls_id);
                    let what = if op == EE_SCENARIO_WX_GATE_SECOND {
                        crate::units::uc_rest::EE_UNITS_UC_DO_R_SECOND_PART
                    } else {
                        crate::units::uc_rest::EE_UNITS_UC_DO_R_FOURTH_PART
                    };
                    let class = class_of_kind(cls, crate::units::kinds::EE_CLASS_KIND_GATE);
                    crate::units::uc_rest::game::call(what, (class, 0), (c, 0, 0))
                }
                // Create Units' object's unit's class
                EE_SCENARIO_WC_OBJECT_UNIT_CLASS => {
                    use crate::world::unit_arrays::VecMember;
                    let id = crate::ids::ScenarioElementId::from_raw(ctx_host.object as usize as u64)
                        .and_then(|oid| {
                            crate::scenario::store::with_object(oid, |o| o.mUnits.as_slice()[a[0] as u32 as usize])
                        })
                        .unwrap_or(0);
                    class_of(unit(id as i64)) as i64
                }
                _ => return crate::world::game_hooks::scenario_world(core::ptr::from_mut(ctx_host).cast(), op, a),
            })
        }
    })
}

/// `ee_units_player_groups_push(player->mGroupLists, EE_UNITS_PLAYER_GROUPS_PENDING, group)`.
///
fn pend(player: u64, group: *mut crate::units::group_obj::EeUnitsGroup) {
    crate::units::group_host::with_lists(player, |lists| {
        crate::units::group_obj::ee_units_player_groups_push(
            lists,
            crate::units::group_obj::EE_UNITS_PLAYER_GROUPS_PENDING,
            group,
        );
    });
}

/// The host read `op` (`EE_SCENARIO_READ_*`, EEScenarioManager.cpp's `ee_scenariocpp_host_read` and its object reads)
/// answered from a record or a Rust export, or None for the C++ host's.
#[allow(clippy::too_many_arguments)]
pub fn read(
    ctx: &EeScenarioHostContext,
    op: u32,
    a: i32,
    b: i32,
    c: i32,
    d: i32,
    unit: &dyn Fn(i64) -> u64,
    manager: &dyn Fn() -> *mut c_void,
) -> Option<i64> {
    use crate::scenario::entry::{
        ee_scenario_en_area_contains_tile, ee_scenario_en_object_evaluate, ee_scenario_en_unit_attribute,
    };
    use crate::scenario::host::*;
    use crate::scenario::lists::EE_SCENARIO_LIST_AREAS;
    use crate::scenario::objeval::*;
    use crate::scenario::placement::*;
    use crate::units::cu_world::EE_UNITS_CU_DO_CAN_REACH_TILE;
    use crate::units::u12a_small::EE_UNITS_CU_T_DO_IS_IN_REACH;
    with_read(|t| {
        // `gWorld.GetUnit((unsigned long)(uint32_t)id)`
        let by_id = |id: i32| unit(id as u32 as i64);
        // `gWorld.mScenarioManager->Get*((unsigned long)a)` (NULL past the end)
        let entry = |list: u32| {
            crate::ids::ScenarioManagerId::from_raw(manager() as usize as u64)
                .and_then(|mid| {
                    crate::scenario::store::with_manager(mid, |mgr| {
                        mgr.lists.list(list).get(a as u32 as usize).map_or(0, |e| e.to_raw())
                    })
                })
                .unwrap_or(0)
        };
        // `Player(inA)`: NULL outside the array
        let human = || {
            let player = if a >= 0 { WorldView::global(t).and_then(|w| w.player(a as usize)) } else { None };
            player.is_some_and(|p| !p.player().objects.mHumanPlayer.is_null())
        };
        Some(match op {
            EE_SCENARIO_READ_CONTEXT_UNIT => ctx.unit as i64,
            EE_SCENARIO_READ_WORLD => WorldView::global(t).map_or(0, |w| w.handle() as i64),
            EE_SCENARIO_READ_PLAYER_HUMAN => human() as i64,
            EE_SCENARIO_READ_TIME => {
                let m = manager();
                let time = crate::ids::ScenarioManagerId::from_raw(m as usize as u64)
                    .and_then(|mid| crate::scenario::store::with_manager(mid, |mgr| mgr.fields.mTime))
                    .unwrap_or(0.0);
                bits(time)
            }
            EE_SCENARIO_READ_OBJECT_PICK => {
                ee_scenario_en_object_pick_unit_type(p(entry(EE_SCENARIO_LIST_OBJECTS))) as i64
            }
            EE_SCENARIO_READ_OBJ_EVALUATE => {
                ee_scenario_en_object_evaluate(p(entry(EE_SCENARIO_LIST_OBJECTS)), b != 0) as i64
            }
            EE_SCENARIO_READ_UNIT_ATTRIBUTE => ee_scenario_en_unit_attribute(b as u32, c != 0, p(by_id(a))) as i64,
            EE_SCENARIO_READ_AREA_CONTAINS_TILE => {
                ee_scenario_en_area_contains_tile(p(entry(EE_SCENARIO_LIST_AREAS)), b as i32, c as i32) as i64
            }
            EE_SCENARIO_READ_BLOCK_TAKES => crate::units::uu_ffi::ee_units_uu_block_takes(0, a, b, c, d, d, 0) as i64,
            EE_SCENARIO_READ_UNIT_CAN_REACH_TILE => {
                let cu = complex_of(by_id(a));
                (cu != 0 && sys::ee_units_cu_body(EE_UNITS_CU_DO_CAN_REACH_TILE, p(cu), b as i64, c as i64, 0) != 0)
                    as i64
            }
            EE_SCENARIO_READ_UNIT_IN_REACH => {
                let cu = complex_of(by_id(a));
                (cu != 0
                    && sys::ee_units_cu_tiny(EE_UNITS_CU_T_DO_IS_IN_REACH, p(cu), p(by_id(b)), 0, 0, 0.0, 0.0, 0.0)
                        != 0) as i64
            }
            _ => return None,
        })
    })
}

/// The host write `op` (`EE_SCENARIO_WRITE_*`) made in Rust, or false for the C++ host's.
pub fn write(ctx: &EeScenarioHostContext, op: u32, player: i32, b: i64, c: i64, d: i64) -> bool {
    use crate::scenario::player::EE_SCENARIO_WRITE_SET_ATTRIBUTE;
    if op != EE_SCENARIO_WRITE_SET_ATTRIBUTE {
        return false;
    }
    crate::scenario::entry::ee_scenario_en_effect_set_player_attribute(
        ctx.effect, player, b as u32, c as i32, d as i32,
    );
    true
}

/// The round operation `op` (`EE_SCENARIO_ROUND_*` on the manager `m`) made in Rust, or None for the C++ host's.
///
pub fn round(mid: crate::ids::ScenarioManagerId, op: u32, a: i64, b: i64) -> Option<i64> {
    let m: *mut c_void = core::ptr::without_provenance_mut(mid.to_raw() as usize);
    use crate::scenario::cinematic::*;
    use crate::scenario::entry::{ee_scenario_en_cap_update, EE_SCENARIO_MN_MOVE_CAMERA};
    use crate::scenario::manager_compose::{
        EE_SCENARIO_ROUND_CAPTURE_RECORD, EE_SCENARIO_ROUND_TIMED_FORGET, EE_SCENARIO_ROUND_TIMED_FREE,
    };
    use crate::scenario::round::EE_SCENARIO_ROUND_MOVE_CAMERA;
    use crate::units::player_body::EE_UNITS_PLAYER_DO_UNSELECT_ALL;
    use crate::units::player_rest::EE_UNITS_PLAYER_REST_DELAY_WONDER_TIMERS;
    with_read(|t| {
        // `gWorld.GetPlayer((unsigned long)a)`
        let player = || WorldView::global(t).and_then(|w| w.player(a as u32 as usize));
        let handle = || player().map_or(0, |p| p.handle());
        // `mSelectedGroup`, `mActiveGroup`
        let groups = || {
            player().map(|pl| {
                let o = &pl.player().objects;
                (o.mSelectedGroup.cast::<c_void>(), o.mActiveGroup.cast::<c_void>())
            })
        };
        let cam_result = crate::scenario::store::with_manager_mut(mid, |mgr| {
            round_camera(mgr.fields.mSavedZoom, &mut mgr.camera_key, op)
        })
        .flatten();
        if let Some(v) = cam_result {
            return Some(v);
        }
        match op {
            EE_SCENARIO_ROUND_TIMED_FREE => {
                crate::scenario::store::with_manager_mut(mid, |mgr| mgr.timed.entries.clear());
                return Some(0);
            }
            EE_SCENARIO_ROUND_TIMED_FORGET => return Some(0),
            _ => {}
        }
        Some(match op {
            EE_SCENARIO_ROUND_MOVE_CAMERA => {
                ee_scenario_en_round(m, EE_SCENARIO_MN_MOVE_CAMERA, std::ptr::null(), 0, 0);
                0
            }
            EE_SCENARIO_ROUND_CAPTURE_RECORD => {
                // TEST ONLY (SMUP)
                ee_scenario_en_cap_update(m, a != 0);
                0
            }
            EE_SCENARIO_ROUND_DELAY_WONDERS => {
                sys::ee_units_player_rest(p(handle()), EE_UNITS_PLAYER_REST_DELAY_WONDER_TIMERS, 0, b as i32 as i64, 0);
                0
            }
            EE_SCENARIO_ROUND_PLAYER_HUMAN => (kind_of(handle()) == EeUnitsPlayerKindTag::Human) as i64,
            EE_SCENARIO_ROUND_UNSELECT => {
                sys::ee_units_player_body(p(handle()), EE_UNITS_PLAYER_DO_UNSELECT_ALL, 0, 0, 0, 0.0);
                0
            }
            EE_SCENARIO_ROUND_COPY_SELECTION => {
                let (selected, active) = groups()?;
                go::ee_units_group_with(selected.cast(), 2, active.cast());
                0
            }
            _ => return None,
        })
    })
}

/// The capture read `op` (`EE_SCENARIO_CAP_*` on `object`) answered from a record or a Rust export, or None for the
/// C++ host's. TEST ONLY.
pub fn capture(op: u32, object: u64) -> Option<i64> {
    use crate::scenario::sm_capture::*;
    use crate::units::group_obj::{
        ee_units_player_groups_len, EE_UNITS_PLAYER_GROUPS_PENDING, EE_UNITS_PLAYER_GROUPS_RUNNING,
    };
    use crate::units::unit_calls::EE_UNITS_VC_GET_CHECKSUM;
    with_read(|t| {
        let objects = || crate::world::view::PlayerView::of(t, object).map(|pl| &pl.player().objects);
        let computer = || objects().map_or(0, |o| o.mComputerPlayer.raw() as i64);
        Some(match op {
            EE_SCENARIO_CAP_MESSAGES => crate::ids::ScenarioManagerId::from_raw(object)
                .and_then(|mid| crate::scenario::store::with_manager(mid, |mgr| mgr.messages.items.len() as i64))
                .unwrap_or(0),
            EE_SCENARIO_CAP_TIMED => object as i64,
            EE_SCENARIO_CAP_PLAYER_COMPUTER => computer(),
            EE_SCENARIO_CAP_PLAYER_PENDING_GROUPS | EE_SCENARIO_CAP_PLAYER_RUNNING_GROUPS => {
                let list = if op == EE_SCENARIO_CAP_PLAYER_PENDING_GROUPS {
                    EE_UNITS_PLAYER_GROUPS_PENDING
                } else {
                    EE_UNITS_PLAYER_GROUPS_RUNNING
                };
                crate::units::group_host::with_lists(object, |gl| ee_units_player_groups_len(gl, list) as i64)
            }
            EE_SCENARIO_CAP_UNIT_CHECKSUM => {
                sys::ee_units_unit_call(EE_UNITS_VC_GET_CHECKSUM, p(object), 3, 0, 0, 0) as i32 as i64
            }
            EE_SCENARIO_CAP_CP_SUM => sys::ee_ai_out_of_synch_checksum() as i64,
            _ => return None,
        })
    })
}

/// The round's statements between the world's camera and the manager's saved key, None for another operation.
fn round_camera(zoom: f32, key: &mut crate::scenario::store::ScenarioCameraKey, op: u32) -> Option<i64> {
    use crate::scenario::cinematic::*;
    use crate::scenario::world_views as v;
    let point = |x: &mut ee_base::math::types::Ge3DPoint| core::ptr::from_mut(x) as usize as i64;
    let turn = |x: &mut ee_base::math::types::GeTransformation| core::ptr::from_mut(x) as usize as i64;
    let (statement, a) = match op {
        EE_SCENARIO_ROUND_CAMERA_SET_ZOOM => (v::EE_SCENARIO_CAMERA_SET_ZOOM, zoom.to_bits() as i64),
        EE_SCENARIO_ROUND_CAMERA_SET_OFFSET => (v::EE_SCENARIO_CAMERA_SET_OFFSET, point(&mut key.offset)),
        EE_SCENARIO_ROUND_CAMERA_SET_LOCATION => (v::EE_SCENARIO_CAMERA_SET_LOCATION, point(&mut key.focus)),
        EE_SCENARIO_ROUND_CAMERA_SET_VIEW_TURN => (v::EE_SCENARIO_CAMERA_SET_VIEW_TURN, turn(&mut key.view_turn)),
        EE_SCENARIO_ROUND_CAMERA_SET_OFFSET_TURN => (v::EE_SCENARIO_CAMERA_SET_OFFSET_TURN, turn(&mut key.offset_turn)),
        EE_SCENARIO_ROUND_CAMERA_GET_OFFSET => (v::EE_SCENARIO_CAMERA_GET_OFFSET, point(&mut key.offset)),
        EE_SCENARIO_ROUND_CAMERA_GET_LOCATION => (v::EE_SCENARIO_CAMERA_GET_LOCATION, point(&mut key.focus)),
        EE_SCENARIO_ROUND_CAMERA_GET_VIEW_TURN => (v::EE_SCENARIO_CAMERA_GET_VIEW_TURN, turn(&mut key.view_turn)),
        EE_SCENARIO_ROUND_CAMERA_GET_OFFSET_TURN => (v::EE_SCENARIO_CAMERA_GET_OFFSET_TURN, turn(&mut key.offset_turn)),
        _ => return None,
    };
    let _ = (key.wait, key.rate, key.changed);
    v::camera(statement, a).map(|_| 0)
}
