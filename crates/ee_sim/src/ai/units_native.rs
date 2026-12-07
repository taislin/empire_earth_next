//! The per-unit interface's host operations over the game's records (player/tech round 8: were EECPNextUnits.cpp's
//! `ee_ai_units_host_cpp` cases): the per-unit state, the takeover's detach, the selection, a gather goal's
//! resource, the player's production and cost questions, the class kinds, the behaviours, the improvements, the
//! garrison, a goal's location, the wall's pieces, ai.tuning's values, the level test and the events' effects. ee_game
//! ai_host.rs answers the rest (the world's units by id, the human's messages, the slot, the manifest, the tech
//! node's cost, the purchase test, the stance, the gate fit, the resources and the tribute) and asks these first.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::ffi::c_void;

use super::case_ops::*;
use super::host_ops::*;
use super::more::*;
use super::world_ops::*;
use super::*;

/// `kGoalGather`
const GOAL_GATHER: u8 = 6;

/// `EEUnitBehavior::sTable` (the behaviours' Rust list)
fn behaviors() -> usize {
    ee_data::tables::ee_data_list_count(ee_data::tables::EeDataList::UnitBehaviors)
}

fn behavior_at(index: usize) -> *mut c_void {
    ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, index)
}

/// The computer player's operation on its own host (EEComputerPlayer.cpp's `EE_CP_PLAYER_*`), `v` its values.
fn cp_op(me: *mut c_void, op: i32, a: u64, v: &[i64]) -> i64 {
    let ctx = crate::cp::player_game::ctx_of(me as u64);
    let mut io = crate::cp::place_game::place_io();
    io.v[..v.len()].copy_from_slice(v);
    crate::cp::place_game::host_call(&ctx, op, a, 0, &mut io)
}

/// The operation `op` when its body is Rust's (None: ee_game ai_host.rs's).
///
/// # Safety
/// The operation's objects are live; `out` is its record (or null).
pub unsafe fn op(op: i32, me: *mut c_void, a: i64, b: i64, c: i64, out: *mut c_void) -> Option<i64> {
    use crate::world::player_fields::objects_of;
    Some(match op {
        EE_AI_UNITS_HOST_STATE => {
            let o = crate::cp::objects::objects_of(me as u64);
            if (*o).mUnitsState.is_null() {
                (*o).mUnitsState = crate::cp::objects::CpUnitsStateHandle::from_ptr(ee_ai_units_state_new());
            }
            (*o).mUnitsState.raw() as i64
        }
        // the computer player's DetachUnitFromAI (EEComputerPlayer's)
        EE_AI_UNITS_HOST_DETACH => {
            crate::cp::player_game::ee_cp_pl_detach_unit(a as u64);
            0
        }
        // IsHuman: an EEHumanPlayer's mHumanPlayer is itself
        EE_AI_UNITS_HOST_IS_HUMAN => i64::from(!(*objects_of(a as u64)).mHumanPlayer.is_null()),
        EE_AI_UNITS_HOST_GATHER_GOAL | EE_AI_UNITS_HOST_MOVES | EE_AI_UNITS_HOST_GATE_WALL => {
            let (uid, goal) = crate::ai::ai_world(|w| {
                let uid = crate::ai::unit_id_in(w, a as u64);
                let goal = uid
                    .and_then(|id| w.units().get(id))
                    .and_then(|u| u.complex.mGoalState)
                    .map_or(0usize, |g| g.to_raw() as usize);
                (uid, goal)
            });
            match op {
                EE_AI_UNITS_HOST_GATHER_GOAL => {
                    if goal != 0 && crate::units::goal_obj::goal_kind_at(goal) == GOAL_GATHER {
                        goal as i64
                    } else {
                        0
                    }
                }
                EE_AI_UNITS_HOST_MOVES => {
                    let Some(uid) = uid else { return Some(0) };
                    let t = WorldRead::begin();
                    let class = UnitView::of_id(&t, uid).and_then(|u| u.class());
                    i64::from(class.is_some_and(|k| !is_building(&k) && k.unit_class().fields.mMaxVelocity > 0.0))
                }
                EE_AI_UNITS_HOST_GATE_WALL => {
                    let Some(uid) = uid else { return Some(0) };
                    let t = WorldRead::begin();
                    let Some(u) = UnitView::of_id(&t, uid) else { return Some(0) };
                    let wall = u.class().is_some_and(|k| k.wall());
                    let mine = u.player().is_some_and(|p| p.handle() == me as u64);
                    let built = u.complex_unit().is_some_and(|x| x.is_built());
                    i64::from(wall && u.hit_points() > 0 && mine && built)
                }
                _ => unreachable!(),
            }
        }
        EE_AI_UNITS_HOST_GATHER_RESOURCE => crate::units::goal_obj::ee_units_goal_call(
            crate::units::rust_goal::EE_UNITS_GOAL_GATHER_FIELDS,
            std::ptr::with_exposed_provenance(a as usize),
            0,
            0,
            std::ptr::null_mut(),
        ),
        // the player's mActiveGroup's Clear(), Add(a)
        EE_AI_UNITS_HOST_GROUP_CLEAR | EE_AI_UNITS_HOST_SELECT_ADD => {
            let group = (*objects_of(me as u64)).mActiveGroup.cast::<crate::units::group_obj::EeUnitsGroup>();
            let (what, unit) = if op == EE_AI_UNITS_HOST_GROUP_CLEAR {
                (2, std::ptr::null_mut())
            } else {
                (0, std::ptr::with_exposed_provenance_mut(a as usize))
            };
            crate::units::group_host::ee_units_group_do(group, what, unit);
            0
        }
        // EEPlayer::CanProduce(a, 0x20, 1, true, 3, NULL) (the player's own, not the computer player's)
        EE_AI_UNITS_HOST_CAN_PRODUCE => {
            i64::from(crate::units::player_kind::own_can_produce(me as u64, a as i32, 0x20, 1, true, 3, 0))
        }
        EE_AI_UNITS_HOST_CAN_PLACE => i64::from(
            crate::units::uu_ffi::ee_units_uu_can_place_unit_on_tile(
                me as u64,
                0,
                a as i32 as i32,
                b as i32 as i32,
                c as i32 as i32,
                0,
                1,
                None,
            ) != 0,
        ),
        EE_AI_UNITS_HOST_LAND_BUILDING | EE_AI_UNITS_HOST_FLIES_OVER => {
            let row = if op == EE_AI_UNITS_HOST_LAND_BUILDING {
                crate::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING
            } else {
                crate::units::cls_dispatch::EE_UNITS_BODY_FLIES_OVER
            };
            i64::from(
                crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                    row,
                    std::ptr::with_exposed_provenance_mut(a as usize),
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                ) != 0,
            )
        }
        EE_AI_UNITS_HOST_BEHAVIOR_OK => {
            i64::from(a >= 0 && (a as u32 as usize) < behaviors() && !behavior_at(a as u32 as usize).is_null())
        }
        EE_AI_UNITS_HOST_BEHAVIORS => behaviors() as i64,
        EE_AI_UNITS_HOST_BEHAVIOR_AT => behavior_at(a as usize) as usize as i64,
        // CanAfford(a, 0x20, 1): the computer player's (EEComputerPlayer::CanAfford)
        EE_AI_UNITS_HOST_CAN_AFFORD => {
            i64::from(crate::cp::player_game::ee_cp_pl_can_afford(me as u64, a as u64, 0x20, 1))
        }
        EE_AI_UNITS_HOST_POP_COST => {
            let t = WorldRead::begin();
            ClassView::of(&t, a as u64).map_or(0, |k| k.unit_class().fields.mWeight as i64)
        }
        EE_AI_UNITS_HOST_DAMAGES => {
            i64::from(crate::combat::damage_table::ee_combat_damage_factor(a as i32 as i32, b as i32 as i32) != 0.0)
        }
        EE_AI_UNITS_HOST_TEAM_INDEX => crate::units::player_body::game::ee_units_player_body(
            std::ptr::with_exposed_provenance_mut(a as usize),
            crate::units::player_body::EE_UNITS_PLAYER_DO_TEAM_INDEX,
            0,
            0,
            0,
            0.0,
        ) as u32 as i64,
        EE_AI_UNITS_HOST_WONDER_COUNT => crate::units::player_lists::ee_units_lists_len(
            &*(*objects_of(a as u64)).mLists.as_ptr(),
            crate::units::player_lists::EE_UNITS_LISTS_WONDERS,
        ) as u32 as i64,
        // ScaleCost: the computer player's (EEComputerPlayer::ScaleCost)
        EE_AI_UNITS_HOST_SCALE_COST => crate::ai::ai_world(|w| {
            w.player_id_of_addr(me as usize)
                .and_then(|pid| w.computer_player(pid))
                .map_or(0, |cp| cp.fields.scale_cost(a as i32) as i64)
        }),
        // CanProduce(a, b, 1, c, 3, NULL): the computer player's (EEComputerPlayer::CanProduce)
        EE_AI_UNITS_HOST_CAN_PRODUCE_AS => {
            i64::from(crate::cp::player_game::ee_cp_pl_can_produce(me as u64, a as i32, b as i32, 1, c != 0, 3, 0))
        }
        // gUnitClassTable[a]->mImprovements
        EE_AI_UNITS_HOST_CLASS_IMPROVEMENTS => {
            let t = WorldRead::begin();
            ClassView::by_index(&t, a as i32 as usize).map_or(0, |k| k.links().mImprovements.raw() as i64)
        }
        EE_AI_UNITS_HOST_IMPROVE_FACTOR => {
            let table = std::ptr::with_exposed_provenance::<ee_data::tables::EeDataUpgradeFields>(a as usize);
            *out.cast::<f32>() = (*table).mFactors[b as i32 as usize].mScale;
            0
        }
        // GetImprovementLevel(a, b) (the player's econ over its refs)
        EE_AI_UNITS_HOST_IMPROVE_LEVEL => {
            let Some(refs) = crate::units::player::refs_of(me as u64) else { return Some(0) };
            crate::units::player_econ::game::ee_units_player_econ(
                &refs,
                crate::units::player_econ::EE_UNITS_ECON_IMPROVEMENT_LEVEL,
                std::ptr::null_mut(),
                i64::from(a as u32 as i32),
                b as i32 as i64,
                0,
                0,
                0,
                0.0,
                std::ptr::null_mut(),
            ) as i32 as i64
        }
        EE_AI_UNITS_HOST_COST_SCALE => {
            let t = WorldRead::begin();
            *out.cast::<f32>() = StatsView::of(&t, a as u64).map_or(0.0, |s| s.upgrade().fields.mCostScale);
            0
        }
        EE_AI_UNITS_HOST_IS_GATE_CLASS => {
            use crate::units::kinds::{EE_CLASS_KIND_GATE, EE_UNIT_CLASS_KINDS};
            let t = WorldRead::begin();
            i64::from(ClassView::of(&t, a as u64).is_some_and(|k| {
                k.category() < 256 && EE_UNIT_CLASS_KINDS[k.category() as usize] & EE_CLASS_KIND_GATE != 0
            }))
        }
        EE_AI_UNITS_HOST_ADD_GARRISON => i64::from(
            crate::units::cu_body::game::ee_units_cu_body(
                crate::units::cu_cargo::EE_UNITS_CU_DO_ADD_GARRISON,
                std::ptr::with_exposed_provenance_mut(a as usize),
                b as i32 as i64,
                c as i32 as i64,
                0,
            ) != 0,
        ),
        EE_AI_UNITS_HOST_GOAL_LOCATION => {
            crate::units::goal_calls::ee_units_goal_point(
                crate::units::rust_goal::EE_UNITS_GOAL_LOCATION,
                std::ptr::with_exposed_provenance(a as usize),
                0,
                &mut *out.cast::<[f32; 3]>(),
                true,
            );
            0
        }
        // gWorld.mMap != NULL && its terrain mesh's GetIsSpaceMap() (the computer player's host)
        EE_AI_UNITS_HOST_T_SPACE => {
            let has_map = {
                let t = WorldRead::begin();
                WorldView::global(&t).and_then(|w| w.map()).is_some()
            };
            if has_map {
                i64::from(cp_op(me, crate::cp::player_game::EE_CP_PLAYER_SPACE_MAP, 0, &[]) != 0)
            } else {
                0
            }
        }
        // EEPlayer::GetPopulationLimit's base: mPopulationLimitBonus + mShareBonus + gWorld.mPlayerPopulationLimit
        EE_AI_UNITS_HOST_T_POP_LIMIT => {
            let (bonus, share) = crate::ai::ai_world(|w| {
                w.player_id_of_addr(me as usize)
                    .and_then(|pid| w.player(pid))
                    .map_or((0, 0), |p| (p.fields.mPopulationLimitBonus, p.fields.mShareBonus))
            });
            let t = WorldRead::begin();
            let world = WorldView::global(&t).map_or(0, |w| w.player_population_limit());
            bonus.wrapping_add(share).wrapping_add(world as i32) as i64
        }
        EE_AI_UNITS_HOST_T_BEHAVIORS => 0,
        // EEAreTilesLevel over the record's tiles
        EE_AI_UNITS_HOST_TILES_LEVEL => {
            let r = &*out.cast::<EeAiUnitsTiles>();
            let tiles: Vec<[i32; 2]> = r.xy.iter().map(|&(x, y)| [x, y]).collect();
            i64::from(crate::units::ucn_noted::tiles_level(&tiles))
        }
        EE_AI_UNITS_HOST_EVENT_EFFECTS => {
            let e = crate::scenario::event::ee_scenario_ev_event(a as i32);
            if e.is_null() {
                -1
            } else {
                (*e).mNumEffects as i64
            }
        }
        EE_AI_UNITS_HOST_EVENT_EFFECT => {
            let e = crate::scenario::event::ee_scenario_ev_event(a as i32);
            let i = b as u32;
            if i < (*e).mNumEffects {
                *(*e).mEffects.add(i as usize) as i32 as i64
            } else {
                100000
            }
        }
        // an event effect's kind, unit class and attribute
        EE_AI_UNITS_HOST_EFFECT_FIELDS => {
            let e = crate::scenario::event::ee_scenario_ev_effect_at(a as u32);
            if e.is_null() {
                -1
            } else {
                (((((*e).mKind & 0xffff) as u64) << 48)
                    | (((*e).mUnitClass as u32 as u64) << 16)
                    | (((*e).mAttribute & 0xffff) as u64)) as i64
            }
        }
        _ => return None,
    })
}
