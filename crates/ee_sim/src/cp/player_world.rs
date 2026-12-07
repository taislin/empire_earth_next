//! The computer player's, the placement's and the centres' one-statement host operations answered in Rust
//! (player/tech round 10: were `ee_cp_player_host`'s, `ee_cp_place_host`'s and `ee_cp_center_host`'s cases,
//! EEComputerPlayer.cpp, deleted): each the Rust body, record or world view the C++ member reached. The few whose
//! callee is C++ still (the civilization file, the player's own load and save, the tech tree's epoch walks and
//! obsolescence, the area effect manager and its effects' radius, recount and level (ee_game's), the civ powers, the space map and the explore cheat) are EEPlayer.cpp's
//! `ee_cp_player_host`. Absent from a test binary.

#![cfg(not(test))]
// `c_long`/`c_ulong` are 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast, clippy::useless_conversion)]

use std::ffi::c_void;
use std::ptr::null_mut;

use super::place_game::*;
use super::place_world::{
    EE_CP_CENTER_EFFECT_AT, EE_CP_CENTER_EFFECT_COUNT, EE_CP_CENTER_EFFECT_DIRTY, EE_CP_CENTER_UPGRADE,
};
use super::player_game::*;
use crate::world::{ClassView, PlayerView, StatsView, UnitView, WorldRead, WorldView};

fn p(h: u64) -> *mut c_void {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

fn ptr_mut<T>(h: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

fn ptr_const<T>(h: u64) -> *const T {
    std::ptr::with_exposed_provenance(h as usize)
}

fn goal_ptr(h: u64) -> *const crate::units::goal_obj::EeUnitsGoalBase {
    ptr_const(h)
}

fn b(v: bool) -> i64 {
    i64::from(v)
}

/// `EEClassBody(class, row)` (ee/EEUnitKind.h): the class's body of the row by its category.
fn class_body(class: u64, row: usize) -> u8 {
    let category = crate::cp::cp_world_read(|t| crate::cp::cp_class_view(t, class).map_or(0, |c| c.category() as u32));
    if category < 256 {
        crate::units::cls_dispatch::EE_UNIT_CLASS_BODIES[row][category as usize]
    } else {
        0
    }
}

/// `gUnitClassTable[class]->mTerrainTypes[terrain]`
fn class_terrain(class: usize, terrain: usize) -> bool {
    crate::cp::cp_world_read(|t| {
        ClassView::by_index(t, class).is_some_and(|c| c.unit_class().fields.mTerrainTypes[terrain])
    })
}

/// `EEPlayerRefs(player)` (the player's records and host).
fn refs(player: u64) -> crate::units::player::EeUnitsPlayerRefs {
    crate::units::player::refs_of(player).expect("a player was made")
}

/// The player's `GetPopulation`-style total (`ee_units_player_econ(TOTAL_POPULATION, a, b)`).
///
/// # Safety
/// `player` a live player.
pub(crate) unsafe fn total_population(player: u64, a: bool, b: bool) -> i64 {
    let r = refs(player);
    let n = crate::units::player_econ::game::ee_units_player_econ(
        &r,
        crate::units::player_econ::EE_UNITS_ECON_TOTAL_POPULATION,
        null_mut(),
        i64::from(a),
        i64::from(b),
        0,
        0,
        0,
        0.0,
        null_mut(),
    );
    n as i32 as i64
}

/// `EEComplexUnit::QueueGoal(goal, 0)`.
fn queue_goal(unit: u64, goal: u64) {
    crate::units::goals::ee_units_unit_queue_goal(unit, goal, 0);
}

/// `gContinentManager`'s record (the continent manager's queries take it).
fn cm() -> &'static crate::astar::cm::EeAStarCmRecord {
    crate::astar::world_view::registered()
}

enum UnitRead {
    Done(i64),
    NotFound,
    Class(u64),
    ClassStats(u64, u64),
    UnitId(crate::ids::UnitId),
    Repairable(i64, bool, u64),
    Group(u64),
    Obsolete(u64, u64),
}

/// The operation `op` in Rust (`None`: EEPlayer.cpp's `ee_cp_player_host`).
pub(crate) fn cpp_op(ctx: &EeCpPlaceCtx, op: i32, a: u64, b_: u64, io: &mut EeCpPlaceIo) -> Option<i64> {
    let me = ctx.player;
    let v = io.v;
    let (v0, v1) = (v[0] as i32, v[1] as i32);
    // SAFETY: `ctx`, `a`, `b_` are live simulation objects for the requested op.
    unsafe {
        let base_virtual = |player: u64, op: i32, object: u64, a: i64, b: i64| -> i64 {
            let r = refs(player);
            crate::units::player_econ::ee_units_player_virtual(&r, op, p(object), a, b, true)
        };
        let tree = || (*crate::units::player_objects::objects_of(me)).mTechnologies.cast::<c_void>();
        Some(match op {
            EE_CP_PLAYER_TEAM_WONDERS => b((crate::host::game().ee_gamecpp_wonder_enough)(v[0] as usize)),
            EE_CP_PLAYER_NODE_OBSOLETE => b((crate::host::game().ee_gamecpp_tech_obj_obsolete)((crate::host::game()
                .ee_gamecpp_tech_obj_get)(
                tree(), v[0] as i32
            ))),
            EE_CP_PLACE_HAS_PATHFINDING => b((crate::host::game().ee_screens_civm_has_power)(
                me as usize,
                crate::tech_consts::EECivPowerID::kCivPowerPathfinding as i32,
            )),
            EE_CP_PLAYER_RESET_SOL => {
                let t = tree().cast::<crate::tech::nodes::EeTechTreeFields>();
                (*crate::tech::tree_objects::tree_get(t, (*t).mCurrentEpoch)).mCurrentSOL = 0;
                0
            }
            super::place_world::EE_CP_CENTER_EFFECT_RADIUS => {
                io.f[0] = (crate::host::game().ee_screens_ae_radius)(b_ as usize);
                0
            }
            super::place_world::EE_CP_CENTER_EFFECT_RECOUNT => {
                (crate::host::game().ee_screens_ae_recount)(b_ as usize, 0.0);
                0
            }
            super::place_world::EE_CP_CENTER_EFFECT_LEVEL => {
                (crate::host::game().ee_screens_ae_level)(b_ as usize) as i32 as i64
            }
            // ---- the computer player's (EE_CP_PLAYER_*)
            EE_CP_PLAYER_BEHAVIOR_FLOAT => {
                io.f[0] = ee_data::tables::cp_behavior(v0 as usize).mFloatValue;
                0
            }
            EE_CP_PLAYER_BEHAVIORS => 0,
            EE_CP_PLAYER_BASE_POP_LIMIT => {
                base_virtual(me, crate::units::player::EE_UNITS_PLAYER_POPULATION_LIMIT, 0, 0, 0)
            }
            EE_CP_PLAYER_BASE_POP_LIMIT_OF => {
                base_virtual(me, crate::units::player::EE_UNITS_PLAYER_POPULATION_LIMIT, 0, v0 as i64, 0)
            }
            EE_CP_PLAYER_BASE_CAN_AFFORD => {
                b(base_virtual(me, crate::units::player::EE_UNITS_PLAYER_CAN_AFFORD, a, v0 as i64, v1 as i64) != 0)
            }
            EE_CP_PLAYER_NUM_PLAYERS => {
                let t = WorldRead::begin();
                WorldView::global(&t).map_or(0, |w| w.num_players() as u32 as i64)
            }
            EE_CP_PLAYER_HUMAN => {
                let player = {
                    let t = WorldRead::begin();
                    WorldView::global(&t).and_then(|w| w.player(v[0] as usize)).map_or(0, |p| p.handle())
                };
                if player == 0 {
                    -1
                } else {
                    b(crate::units::player_kind::kind_of(player)
                        == crate::units::player_kind::EeUnitsPlayerKindTag::Human)
                }
            }
            EE_CP_PLAYER_POPULATION => {
                let player = {
                    let t = WorldRead::begin();
                    WorldView::global(&t).and_then(|w| w.player(v[0] as usize)).map_or(0, |p| p.handle())
                };
                total_population(player, true, true)
            }
            EE_CP_PLAYER_TOTAL_POPULATION => total_population(me, v[0] != 0, v[1] != 0),
            EE_CP_PLAYER_HANDLE => {
                let t = WorldRead::begin();
                WorldView::global(&t).and_then(|w| w.player(v[0] as u32 as usize)).map_or(0, |p| p.handle() as i64)
            }
            EE_CP_PLAYER_UNIT_CONTINENT_AT => cm().unit_continent_at(a) as i64,
            EE_CP_PLAYER_IS_EPOCH => b(v0 >= 0 && v0 < crate::tech::tech_ids::ee_tech_epoch_count() as i32),
            EE_CP_PLAYER_EPOCH_COUNT => crate::tech::tech_ids::ee_tech_epoch_count() as i32 as i64,
            EE_CP_PLAYER_UNIT_IS_BUILDING
            | EE_CP_PLAYER_IS_TRANSPORT
            | EE_CP_PLAYER_CAN_MOVE_ON
            | EE_CP_PLAYER_GOAL_STATE_KIND
            | EE_CP_PLAYER_REPAIRABLE
            | EE_CP_PLAYER_ACTION_CHANGED
            | EE_CP_PLAYER_GROUP_REMOVE
            | EE_CP_CENTER_EFFECT_COUNT
            | EE_CP_CENTER_EFFECT_AT
            | EE_CP_PLAYER_UNIT_OBSOLETE => {
                // Single World read for all unit-handle ops; released before any follow-up call.
                let snap = crate::cp::cp_world(|w| {
                    let id = crate::cp::unit_id_in(w, a);
                    let u = id.and_then(|id| w.units().get(id));
                    match op {
                        EE_CP_CENTER_EFFECT_COUNT => {
                            UnitRead::Done(u.map_or(0, |u| u.complex.mAreaEffects.mCount as i64))
                        }
                        EE_CP_CENTER_EFFECT_AT => UnitRead::Done(
                            u.map_or(0, |u| *u.complex.mAreaEffects.mItems.add(v[0] as usize) as usize as i64),
                        ),
                        EE_CP_PLAYER_UNIT_IS_BUILDING | EE_CP_PLAYER_IS_TRANSPORT | EE_CP_PLAYER_ACTION_CHANGED => {
                            UnitRead::Class(
                                u.and_then(|u| u.unit.mUnitClass)
                                    .and_then(|cid| w.class(cid))
                                    .map_or(0, crate::world::UnitClass::as_handle),
                            )
                        }
                        EE_CP_PLAYER_CAN_MOVE_ON => UnitRead::ClassStats(
                            u.and_then(|u| u.unit.mUnitClass)
                                .and_then(|cid| w.class(cid))
                                .map_or(0, crate::world::UnitClass::as_handle),
                            u.map_or(0, |u| crate::ids::StatsHandle::opt_u64(u.unit.mStats)),
                        ),
                        EE_CP_PLAYER_GOAL_STATE_KIND => id.map_or(UnitRead::Done(-1), UnitRead::UnitId),
                        EE_CP_PLAYER_REPAIRABLE => u.map_or(UnitRead::Done(0), |u| {
                            UnitRead::Repairable(
                                i64::from(u.unit.mHitPoints),
                                u.complex.mIsBuilt,
                                crate::ids::StatsHandle::opt_u64(u.unit.mStats),
                            )
                        }),
                        EE_CP_PLAYER_GROUP_REMOVE => UnitRead::Group(
                            u.and_then(|u| u.complex.mActiveGroup).map_or(0, crate::ids::GroupId::to_raw),
                        ),
                        EE_CP_PLAYER_UNIT_OBSOLETE => u.map_or(UnitRead::NotFound, |u| {
                            UnitRead::Obsolete(
                                crate::units::rec::player_handle_in(w, u.rts.mPlayer),
                                u.unit
                                    .mUnitClass
                                    .and_then(|cid| w.class(cid))
                                    .map_or(0, crate::world::UnitClass::as_handle),
                            )
                        }),
                        _ => unreachable!(),
                    }
                });
                match (op, snap) {
                    (_, UnitRead::Done(r)) => r,
                    (_, UnitRead::NotFound) => return None,
                    (EE_CP_PLAYER_UNIT_IS_BUILDING, UnitRead::Class(class)) => {
                        b(class_body(class, crate::units::cls_dispatch::EE_UNITS_BODY_IS_BUILDING) == 1)
                    }
                    (EE_CP_PLAYER_IS_TRANSPORT, UnitRead::Class(class)) => {
                        b(crate::units::uc_is::ee_units_uc_is(class, crate::units::uc_is::EE_UNITS_UC_IS_TRANSPORT))
                    }
                    (EE_CP_PLAYER_ACTION_CHANGED, UnitRead::Class(class)) => {
                        crate::units::uck_kinds::game::ee_units_uck_call(
                            crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED,
                            p(class),
                            p(a),
                            0,
                            0,
                            0,
                            0.0,
                        );
                        0
                    }
                    (EE_CP_PLAYER_CAN_MOVE_ON, UnitRead::ClassStats(class_h, stats_h)) => {
                        let t = WorldRead::begin();
                        let Some(class) = ClassView::of(&t, class_h) else { return Some(0) };
                        let stats = StatsView::of(&t, stats_h);
                        b(crate::units::cls_answers::ee_units_cls_can_move_on_terrain(
                            class.fields().get(),
                            stats.map(|s| s.fields().get()),
                            v0 as i32,
                        ) != 0)
                    }
                    (EE_CP_PLAYER_GOAL_STATE_KIND, UnitRead::UnitId(id)) => {
                        let t = WorldRead::begin();
                        UnitView::of_id(&t, id).and_then(|u| u.goal()).map_or(-1, |(k, _)| i64::from(k))
                    }
                    (EE_CP_PLAYER_REPAIRABLE, UnitRead::Repairable(hp, built, stats_h)) => {
                        if hp <= 0 || !built {
                            return Some(0);
                        }
                        let t = WorldRead::begin();
                        b(StatsView::of(&t, stats_h).is_some_and(|s| hp < s.max_hit_points()))
                    }
                    (EE_CP_PLAYER_GROUP_REMOVE, UnitRead::Group(group)) => {
                        crate::units::group_host::ee_units_group_do(ptr_mut(group), 1, p(a));
                        0
                    }
                    (EE_CP_PLAYER_UNIT_OBSOLETE, UnitRead::Obsolete(owner, class_h)) => {
                        if owner == 0 || class_h == 0 {
                            return None;
                        }
                        let technology = {
                            let t = WorldRead::begin();
                            ClassView::of(&t, class_h)?.technology()
                        };
                        let tree = (*crate::units::player_objects::objects_of(owner)).mTechnologies.cast::<c_void>();
                        let node = (crate::host::game().ee_gamecpp_tech_obj_get)(tree, technology as i32);
                        b(!node.is_null() && (crate::host::game().ee_gamecpp_tech_obj_obsolete)(node))
                    }
                    _ => unreachable!(),
                }
            }
            EE_CP_PLAYER_CLASS_IS_BUILDING => {
                b(class_body(a, crate::units::cls_dispatch::EE_UNITS_BODY_IS_BUILDING) == 1)
            }
            EE_CP_PLAYER_SEEN_BY => b(crate::combat::cg_query::ee_units_cgq_is_seen_by(a, b_, true)),
            EE_CP_PLAYER_KILL => {
                crate::units::unit_calls::game::ee_units_unit_call(
                    crate::units::unit_calls::EE_UNITS_VC_KILL,
                    p(a),
                    1,
                    0,
                    0,
                    0,
                );
                0
            }
            EE_CP_PLAYER_CLASS_IS_TRANSPORT => {
                b(crate::units::uc_is::ee_units_uc_is(a, crate::units::uc_is::EE_UNITS_UC_IS_TRANSPORT))
            }
            EE_CP_PLAYER_CLASS_IS_DROP_SITE => {
                b(crate::units::uc_is::ee_units_uc_is(a, crate::units::uc_is::EE_UNITS_UC_IS_DROP_SITE))
            }
            EE_CP_PLAYER_CLASS_IS_PRIEST => {
                b(crate::units::uc_is::ee_units_uc_is(a, crate::units::uc_is::EE_UNITS_UC_IS_PRIEST))
            }
            EE_CP_PLAYER_CLASS_FLIES_OVER => b(crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                crate::units::cls_dispatch::EE_UNITS_BODY_FLIES_OVER,
                p(a),
                null_mut(),
                0,
                0,
                0,
                null_mut(),
            ) != 0),
            EE_CP_PLAYER_IS_ALLY => {
                // IsAlly(a): itself, or a player it is not the enemy of
                let t = WorldRead::begin();
                let id = PlayerView::of(&t, a).map_or(0, |o| o.id());
                b(a == me || PlayerView::of(&t, me).is_some_and(|m| m.enemy(id as usize) == 0))
            }
            EE_CP_PLAYER_ADD_STRANDED => {
                let lists = &mut *(*crate::units::player_objects::objects_of(me)).mLists.as_ptr();
                crate::units::player_lists::ee_units_lists_add(
                    lists,
                    crate::units::player_lists::EE_UNITS_LISTS_STRANDED,
                    a,
                );
                0
            }
            EE_CP_PLAYER_QUEUE_LOCATION => {
                // QueueGoal(NewLocation(f0, f1, f2, false, true, false, 0, false, false), 0)
                let goal = crate::units::goal_calls::ee_units_goal_new_location(
                    false, io.f[0], io.f[1], io.f[2], true, false, 0.0, false, 0,
                );
                queue_goal(a, goal as usize as u64);
                0
            }
            EE_CP_PLAYER_QUEUE_GOAL => {
                queue_goal(a, b_);
                0
            }
            EE_CP_PLAYER_EPOCH_SPAN => {
                let o = crate::world::view::world_options(false);
                (o.mEpochEnd - o.mEpochStart + 1) as i64
            }
            EE_CP_PLAYER_RANDOM_RANGE => super::herd_world::random_long(v0, v1) as i64,
            EE_CP_PLAYER_FILE_OPEN => b(ee_base::fs::cppfile::file_is_open(p(a))),
            EE_CP_PLAYER_AI_LEVEL => {
                // ee_data_rules_ai_level(the rules, the lobby's difficulty)
                let d = crate::world::view::world_options(true).mDifficulty as u32;
                match crate::tech::civ::rules().game_options.difficulties.get(d as usize) {
                    Some(x) => x.ai_level as i32 as i64,
                    None => d as i32 as i64,
                }
            }
            EE_CP_PLAYER_GOAL_COUNT => crate::units::goals::queue_len(a, 0).unwrap_or(0) as i64,
            EE_CP_PLAYER_CLEAR_GOALS => {
                crate::units::cu_body::game::ee_units_cu_body(
                    crate::units::cu_misc::EE_UNITS_CU_DO_CLEAR_GOAL_QUEUE,
                    p(a),
                    0,
                    0,
                    0,
                );
                0
            }
            EE_CP_PLAYER_START_ACTION => {
                crate::units::cu_body::game::ee_units_cu_body(
                    crate::units::cu_body::EE_UNITS_CU_DO_START_ACTION,
                    p(a),
                    v0 as i64,
                    0,
                    0,
                );
                0
            }
            EE_CP_PLAYER_LOAD_UNITS => {
                let g = goal_ptr(b_);
                crate::units::goal_obj::ee_units_goal_call(
                    crate::units::rust_goal::EE_UNITS_GOAL_LOAD_UNIT_COUNT,
                    g,
                    0,
                    0,
                    null_mut(),
                ) as u32 as i64
            }
            EE_CP_PLAYER_HAS_LOAD_UNIT => {
                let g = goal_ptr(b_);
                b(crate::units::goal_obj::ee_units_goal_call(
                    crate::units::rust_goal::EE_UNITS_GOAL_LOAD_HAS_UNIT,
                    g,
                    a,
                    0,
                    null_mut(),
                ) != 0)
            }
            EE_CP_PLAYER_GOAL_CONDITION => {
                let g = goal_ptr(b_);
                b(crate::units::goal_obj::ee_units_goal_call(
                    crate::units::rust_goal::EE_UNITS_GOAL_EVALUATE,
                    g,
                    a,
                    v[0] as u32 as u64,
                    null_mut(),
                ) != 0)
            }
            EE_CP_PLAYER_LOAD_TILE_X | EE_CP_PLAYER_LOAD_TILE_Y => {
                let g = goal_ptr(b_);
                let i = i32::from(op == EE_CP_PLAYER_LOAD_TILE_Y);
                crate::units::goal_calls::ee_units_goal_field(crate::units::rust_goal::EE_UNITS_GOAL_LOAD_FIELDS, g, i)
                    as i32 as i64
            }
            EE_CP_PLAYER_UNLOAD_AT => {
                crate::units::cu_body::game::ee_units_cu_body(
                    crate::units::cu_cargo::EE_UNITS_CU_DO_UNLOAD_CARGO_AT_TILE,
                    p(a),
                    v0 as i64,
                    v1 as i64,
                    1,
                );
                0
            }
            EE_CP_PLAYER_NEW_UNLOAD => crate::units::goal_calls::ee_units_goal_new_call(
                8,
                true,
                crate::units::rust_goal::EE_UNITS_GOAL_NEW_UNLOAD,
                a,
                0,
                v0 as i64,
                v1 as i64,
                0,
            ) as usize as i64,
            EE_CP_PLAYER_CAN_UNLOAD => {
                let g = goal_ptr(b_);
                b(crate::units::goal_obj::ee_units_goal_call(
                    crate::units::rust_goal::EE_UNITS_GOAL_UNLOAD_CAN_UNLOAD,
                    g,
                    0,
                    0,
                    null_mut(),
                ) != 0)
            }
            EE_CP_PLAYER_SET_EMPTY => b((*crate::app::unit_sets::ee_unit_sets_get(v0 as usize)).is_empty()),
            EE_CP_PLAYER_SET_HAS => b(crate::app::unit_sets::ee_unit_sets_contains(v0 as usize, v1 as u32)),

            // ---- the placement's (EE_CP_PLACE_*)
            EE_CP_PLACE_PASSABILITY => crate::units::player_body::game::ee_units_player_body(
                p(me),
                crate::units::player_body::EE_UNITS_PLAYER_DO_CITIZEN_PASSABILITY,
                0,
                0,
                0,
                0.0,
            ) as i32 as i64,
            EE_CP_PLACE_HAS_PLAYER0 => {
                let t = WorldRead::begin();
                b(WorldView::global(&t).is_some_and(|w| w.player(0).is_some()))
            }
            EE_CP_PLACE_WORLD_UNIT => crate::world::game_hooks::world_unit(v[0] as u32 as u32) as i64,
            EE_CP_PLACE_CLASS_COUNT => {
                let t = WorldRead::begin();
                ClassView::count(&t) as i64
            }
            EE_CP_PLACE_CLASS_EXISTS => {
                let t = WorldRead::begin();
                b(ClassView::by_index(&t, v0 as usize).is_some())
            }
            EE_CP_PLACE_CLASS_TILE_SIZE => {
                let t = WorldRead::begin();
                ClassView::by_index(&t, v0 as usize).map_or(0, |c| c.tile_size())
            }
            EE_CP_PLACE_CLASS_TERRAIN => b(class_terrain(v0 as usize, v1 as usize)),
            EE_CP_PLACE_CLASS_TECHNOLOGY => {
                let t = WorldRead::begin();
                ClassView::by_index(&t, v0 as usize).map_or(0, |c| c.technology())
            }
            EE_CP_PLACE_HAS_MAP => {
                let t = WorldRead::begin();
                b(WorldView::global(&t).is_some_and(|w| w.map().is_some()))
            }
            EE_CP_PLACE_IS_EDGE => {
                b(crate::units::uu::UuHost::is_edge_tile(&mut crate::units::uu_host::Game, v0 as i32, v1 as i32))
            }
            EE_CP_PLACE_LARGEST_CONTINENT => cm().largest_continent(v0) as i64,
            EE_CP_PLACE_CONTINENT_FROM_ID | EE_CP_PLACE_CONTINENT_BY_ID => {
                crate::astar::world_view::cm().map_or(0, |r| {
                    r.tables().tables[crate::astar::cm::EeAStarCmTable::Continents as usize]
                        .get(v[0] as u16 as usize)
                        .copied()
                        .unwrap_or(0) as i64
                })
            }
            EE_CP_PLACE_CONTINENT_AT => cm().continent_at(v0, v1) as i64,
            EE_CP_PLACE_CONTINENT_ID => i64::from(crate::astar::objects::with_continent(a, |c| c.id).unwrap_or(0)),
            EE_CP_PLACE_CONTINENT_FLAG => {
                let r = cm();
                b(r.adjacent(v0 as usize, v1 as usize))
            }
            EE_CP_PLACE_ARE_CONNECTED => b(crate::astar::cm_queries::are_connected(a, b_, v0)),
            EE_CP_PLACE_TILE_CONTINENT => i64::from(cm().region_id(v0, v1, 2)),
            EE_CP_PLACE_UNIT_CONTINENT => i64::from(cm().unit_region_id(a, 2)),
            EE_CP_PLACE_CONTINENT_ID_AT => i64::from(cm().continent_id_at(v0, v1)),
            EE_CP_PLACE_CHOKE_AT => b(cm().area_at(crate::astar::cm_queries::CmArea::ChokePoint, v0, v1) != 0),
            EE_CP_PLACE_HILL_AT => b(cm().area_at(crate::astar::cm_queries::CmArea::Hill, v0, v1) != 0),
            EE_CP_PLACE_PATH_AREA_AT => cm().area_at(crate::astar::cm_queries::CmArea::PathArea, v0, v1) as i64,
            EE_CP_PLACE_UNIT_PATH_AREA => cm().unit_area_at(crate::astar::cm_queries::CmArea::PathArea, a) as i64,
            EE_CP_PLACE_FACING_QUARTER => {
                crate::units::ucn_noted::ee_units_ucn_facing(2, v0 as i32, v1 as i32) as i32 as i64
            }
            EE_CP_PLACE_SITE_THREAT => b(crate::ai::next_game::next_site_threat(p(me), v0, v1, false).0 != 0),
            EE_CP_PLACE_RANDOM => super::herd_world::random_long(0, v0) as i64,
            EE_CP_PLACE_SPACE_DOCK_OPEN => b(crate::units::uu_cloak::game::ee_units_ck_body(
                crate::units::uu_cloak::EE_UNITS_CK_DO_SPACE_DOCK_SITE_OPEN,
                me,
                0,
                v0 as i64,
                v1 as i64,
            ) != 0),

            // ---- the centres' (EE_CP_CENTER_*)
            EE_CP_CENTER_UNIT_REFERENCE => {
                crate::units::unit_calls::shims::reference(a as usize);
                0
            }
            EE_CP_CENTER_UNIT_DEREFERENCE => {
                crate::units::unit_calls::shims::dereference(a as usize);
                0
            }
            EE_CP_CENTER_WORLD_COMPLEX => crate::world::game_hooks::world_complex(v[0] as u32) as i64,
            EE_CP_CENTER_EFFECT_DIRTY => {
                crate::tech::area_effect::ee_area_effect_mark_dirty(&mut *ptr_mut(
                    b_ + std::mem::offset_of!(crate::world::heads::AreaEffectHead, fields) as u64,
                ));
                0
            }
            EE_CP_CENTER_UPGRADE => crate::units::player_upgrades::at(me, v0 as usize) as usize as i64,
            // the epoch's kind-7 nodes researched (only those researched with the epoch), its kind-7 media
            EE_CP_PLAYER_EPOCH_RESEARCH | EE_CP_PLAYER_EPOCH_MEDIA => {
                use crate::tech::nodes::EeTechEpochOp;
                use crate::tech::tree_objects as to;
                let tree = (*crate::units::player_objects::objects_of(me)).mTechnologies;
                let node = to::tree_get(tree.cast(), v0) as usize;
                if op == EE_CP_PLAYER_EPOCH_MEDIA {
                    let player = (crate::host::game().ee_gamecpp_tech_tree_player)(tree.cast()) as usize;
                    to::walk_epoch(node, EeTechEpochOp::MediaOfKind, 7, v1 != 0, player);
                } else if node != 0 && to::is_epoch(node) {
                    to::walk_epoch(node, EeTechEpochOp::ResearchKind, 7, true, 0);
                }
                0
            }
            EE_CP_CENTER_HAS_AREA_EFFECT => {
                b((crate::host::game().ee_screens_aem_has_area_effect)(v0, v1, v[2] as i32, v[3] as i32))
            }
            EE_CP_CENTER_TEMPLATE_RADIUS => {
                io.f[0] = (crate::host::game().ee_screens_aem_template_radius)(v0 as u32);
                0
            }
            #[cfg(not(test))]
            EE_CP_PLAYER_SAVE_PRIMITIVE => {
                (crate::units::player_save_members::file_primitive as crate::units::player_save::EeUnitsPlayerSaveFn)
                    as usize as i64
            }
            _ => return None,
        })
    }
}
