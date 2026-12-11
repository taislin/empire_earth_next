//! The player's body operations the Rust does itself (the player/tech lane, round 2): the ones of
//! `ee_units_player_body_host` (EEPlayer.cpp) that only read or wrote a pointer member of the player, a field of its
//! Rust records (`EeUnitsPlayerSaved`, `EeUnitsPlayerFields`) or called another Rust export. The game's
//! [`PlayerBodyHost`](crate::units::player_body::PlayerBodyHost) asks [`body`] before calling the C++; the bodies'
//! unit tests' hosts answer every operation themselves, so the bodies and their tests are unchanged.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::units::player_body::*;
use crate::units::player_rest::{
    EE_UNITS_PLAYER_BODY_ADD_CHECKSUM, EE_UNITS_PLAYER_BODY_ATC_UPDATE, EE_UNITS_PLAYER_BODY_CLOAKED,
    EE_UNITS_PLAYER_BODY_DETACHED, EE_UNITS_PLAYER_BODY_GAME_TIME, EE_UNITS_PLAYER_BODY_NO_DEFEAT_HIT,
    EE_UNITS_PLAYER_BODY_NO_HUMAN_DEFEAT, EE_UNITS_PLAYER_BODY_SET_CLOAKED, EE_UNITS_PLAYER_BODY_SET_DETACHED,
    EE_UNITS_PLAYER_BODY_TECH_APPLY_SAVED, EE_UNITS_PLAYER_BODY_TECH_LOAD, EE_UNITS_PLAYER_BODY_TECH_RESET_RANGE,
    EE_UNITS_PLAYER_BODY_TECH_SAVE, EE_UNITS_PLAYER_BODY_TOWN_CONTINENT,
};
use crate::units::town_split::{
    EE_UNITS_PLAYER_BODY_TOWN_COUNTER, EE_UNITS_PLAYER_BODY_TOWN_ID, EE_UNITS_PLAYER_BODY_TOWN_NEAR_EDGE,
    EE_UNITS_PLAYER_BODY_TOWN_NEAR_WATER, EE_UNITS_PLAYER_BODY_TOWN_SET_CONTINENT,
    EE_UNITS_PLAYER_BODY_TOWN_SET_COUNTER, EE_UNITS_PLAYER_BODY_TOWN_SET_ID, EE_UNITS_PLAYER_BODY_TOWN_SET_NEAR_EDGE,
    EE_UNITS_PLAYER_BODY_TOWN_SET_NEAR_WATER,
};
use std::ffi::c_void;

/// Herd `h`'s record (an `EEHerd*`).
fn herd(h: u64) -> *mut crate::cp::herd::EeHerdFields {
    crate::astar::objects::herd_fields_ptr(h)
}

/// `&mut gWorld`'s `EeWorldFields` record.
///
/// # Safety
/// Caller holds the world for write.
fn world_fields_mut() -> *mut crate::records::EeWorldFields {
    crate::units::rec::with_read(|t| crate::world::WorldView::global(t).expect("world").fields().ptr().cast_mut())
}

/// The world table's row `row`: `GetLongValue` (`unsigned long`), `GetLongValue2`, `GetFloatValue`.
fn world_long(row: i64) -> i64 {
    ee_data::tables::ee_data_world_entry(row as u32).mLongValue as u32 as i64
}
fn world_long2(row: i64) -> u32 {
    ee_data::tables::ee_data_world_entry(row as u32).mLongValue2 as u32
}
fn world_float(row: i64) -> f32 {
    ee_data::tables::ee_data_world_entry(row as u32).mFloatValue
}
use ee_data::world_constants::EEWorldConstant as W;

/// Town `t`'s three addresses as ee_cp's town bodies take them (EETown.h: the object, its `EEAIArea`, its record).
fn town_parts(t: u64) -> (*mut c_void, *mut c_void, *mut crate::cp::town::EeTownFields) {
    let area = ptr(t);
    (ptr(t), area, town(t))
}

/// `EEPlayer::RestartTowns` of player `p`: every town's `UpdateNearWater`, the last first.
///
/// # Safety
/// `p` is a live player.
pub fn restart_towns(p: u64) {
    use crate::units::player_lists::{player_op, ListOp, EE_UNITS_LISTS_TOWNS};
    let n = player_op(p, EE_UNITS_LISTS_TOWNS, ListOp::Len) as usize;
    for i in (0..n).rev() {
        let t = player_op(p, EE_UNITS_LISTS_TOWNS, ListOp::At(i));
        if t != 0 {
            let (town, area, f) = town_parts(t);
            crate::cp::town_game::update_near_water(town, area, f);
        }
    }
}

/// A handle as a typed pointer member's value.
fn ptr<T>(v: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(v as usize)
}

fn cptr<T>(v: u64) -> *const T {
    std::ptr::with_exposed_provenance(v as usize)
}

/// Player `p`'s records.
use crate::world::player_fields::{objects_of as objects, saved_of as saved};

fn player_fields_ptr(p: u64) -> *mut crate::world::player_fields::EeUnitsPlayerFields {
    std::ptr::with_exposed_provenance_mut(
        (p as usize).wrapping_add(std::mem::offset_of!(crate::world::player::Player, fields)),
    )
}

/// Town `t`'s record (an `EETown*`).
fn town(t: u64) -> *mut crate::cp::town::EeTownFields {
    crate::astar::objects::town_fields_ptr(t)
}

/// Town `f`'s counter `i` (the towns' save's order: the value (a `long`), the walls, the buildings, the wonders, the
/// docks, the airports, the units, the reach; the original `EETownCounter`).
fn town_counter_get(f: &crate::cp::town::EeTownFields, i: i64) -> i64 {
    match i {
        0 => (f.mValue as i32) as i64,
        1 => f.mNumWalls as i64,
        2 => f.mL80 as i64,
        3 => f.mNumWonders as i64,
        4 => f.mNumDocks as i64,
        5 => f.mNumAirports as i64,
        6 => f.mNumUnits as i64,
        _ => f.mReach as i64,
    }
}

fn town_counter_set(f: &mut crate::cp::town::EeTownFields, i: i64, value: i32) {
    match i {
        0 => f.mValue = value as u32,
        1 => f.mNumWalls = value,
        2 => f.mL80 = value,
        3 => f.mNumWonders = value,
        4 => f.mNumDocks = value,
        5 => f.mNumAirports = value,
        6 => f.mNumUnits = value,
        _ => f.mReach = value,
    }
}

/// The answer of body operation `op` of player `p` (None: the C++ does it).
///
/// # Safety
/// `p` is a live `EEPlayer` and `a`, `b`, `c` the operation's live objects and values, as the C++ host takes them.
pub unsafe fn body(op: i32, p: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    if !crate::world::game_hooks::is_installed() {
        return None;
    }
    // SAFETY (every block below): the caller's contract; the offsets are the build's (EEWorldLayout.cpp), the records
    // the player's own
    unsafe {
        use crate::units::player_objects::{
            ComputerPlayerHandle, GroupHandle, HumanPlayerHandle, RtsUnitHandle, SelectedGroupHandle, UnitSetHandle,
        };
        let o = objects(p);
        let atc = |i: i64| &mut (*o).mAirTraffic[i as usize];
        match op {
            EE_UNITS_PLAYER_BODY_SET_ACTIVE => (*o).mActiveGroup = SelectedGroupHandle::from_raw(a as usize),
            EE_UNITS_PLAYER_BODY_SET_SELECTED => (*o).mSelectedGroup = SelectedGroupHandle::from_raw(a as usize),
            EE_UNITS_PLAYER_BODY_SET_HOT_KEY => (*o).mGroups[b as usize] = GroupHandle::from_raw(a as usize),
            EE_UNITS_PLAYER_BODY_SELECTED_VIEWED => return Some((*o).mSelectedViewedUnit.raw() as i64),
            EE_UNITS_PLAYER_BODY_SET_SELECTED_VIEWED => (*o).mSelectedViewedUnit = RtsUnitHandle::from_raw(a as usize),
            EE_UNITS_PLAYER_BODY_SET_VIEWED => (*o).mViewedUnit = RtsUnitHandle::from_raw(a as usize),
            EE_UNITS_PLAYER_BODY_LAST_UNIT => return Some((*o).mLastUnit.raw() as i64),
            // the control's id crosses the body's integer argument (`EE_UNITS_PLAYER_BODY_ATC_NEW`'s `to_raw`)
            EE_UNITS_PLAYER_BODY_ATC_SET => *atc(b) = crate::ids::AtcId::from_raw(a as u64),
            EE_UNITS_PLAYER_BODY_ATC_DELETE => {
                if let Some(id) = *atc(b) {
                    crate::units::atc::delete(id);
                }
            }
            EE_UNITS_PLAYER_BODY_ATC_REPAIR => {
                return Some((*atc(b)).map_or(0, |id| crate::units::atc::host_repair_pointers(id) as i64))
            }
            EE_UNITS_PLAYER_BODY_ATC_UPDATE => {
                if let Some(id) = *atc(b) {
                    crate::units::atc::host_update(id);
                }
            }
            EE_UNITS_PLAYER_BODY_STORE_TABLE => crate::units::us_fill::game::ee_units_store_player_table(p),
            EE_UNITS_PLAYER_BODY_HEALED_CLEAR => (*o).mHealedUnitSet = UnitSetHandle::NONE,
            EE_UNITS_PLAYER_BODY_TECH_NULL => (*o).mTechnologies = None,
            EE_UNITS_PLAYER_BODY_TECH_NEW
            | EE_UNITS_PLAYER_BODY_TECH_COPY
            | EE_UNITS_PLAYER_BODY_TECH_DELETE
            | EE_UNITS_PLAYER_BODY_TECH_OBSOLETE
            | EE_UNITS_PLAYER_BODY_TECH_ALLOW
            | EE_UNITS_PLAYER_BODY_TECH_SET_INDEX
            | EE_UNITS_PLAYER_BODY_TECH_SET_PLAYER
            | EE_UNITS_PLAYER_BODY_TECH_SAVE
            | EE_UNITS_PLAYER_BODY_TECH_LOAD
            | EE_UNITS_PLAYER_BODY_TECH_RESET_RANGE
            | EE_UNITS_PLAYER_BODY_TECH_APPLY_SAVED => {
                use crate::tech::nodes::EeTechTreeOp;
                use crate::tech::tree_objects as to;
                let tb = to::tree_bodies()?;
                let tree = to::tree_raw((*o).mTechnologies);
                // the statements' nodes are the tree's
                let node = |id: i64| to::tree_get(tree, id as i32).expect("the tree's tech node");
                match op {
                    // the new tree's id crosses the bodies' integer answer (`to_raw`)
                    EE_UNITS_PLAYER_BODY_TECH_NEW => {
                        (*o).mTechnologies = crate::ids::TechTreeId::from_raw((tb.new)() as u64)
                    }
                    EE_UNITS_PLAYER_BODY_TECH_COPY => (tb.copy_global)(tree),
                    EE_UNITS_PLAYER_BODY_TECH_DELETE => (tb.delete)(tree),
                    EE_UNITS_PLAYER_BODY_TECH_OBSOLETE => return Some(i64::from(to::is_obsolete(node(b)))),
                    EE_UNITS_PLAYER_BODY_TECH_ALLOW => to::with_node_mut(node(b), |n| n.mIsAllowed = c != 0),
                    EE_UNITS_PLAYER_BODY_TECH_SET_INDEX => {
                        to::with_tree_mut(tree, |t| t.mPlayerIndex = b as i32);
                    }
                    EE_UNITS_PLAYER_BODY_TECH_SET_PLAYER => {
                        let w = crate::world::WorldRead::begin();
                        let pid = crate::world::PlayerView::of(&w, p)?.id() as i32;
                        let pl = crate::units::player_objects::HumanPlayerHandle::from_ptr(ptr(p));
                        to::with_tree_mut(tree, |t| {
                            t.mPlayer = pl;
                            t.mPlayerIndex = pid;
                        });
                    }
                    EE_UNITS_PLAYER_BODY_TECH_RESET_RANGE => {
                        to::walk_tree(tree, EeTechTreeOp::ResetEpochRange, b as i32, c as i32, 0);
                    }
                    EE_UNITS_PLAYER_BODY_TECH_APPLY_SAVED => {
                        to::walk_tree(tree, EeTechTreeOp::ApplySavedState, 1, i32::from(b != 0), 0);
                    }
                    _ => {
                        let load = op == EE_UNITS_PLAYER_BODY_TECH_LOAD;
                        let (major, minor) = (tb.save_version)();
                        let r = (tb.file)(tree, a as usize, load, major, minor);
                        return Some(if load { r as i64 } else { 0 });
                    }
                }
            }
            // TEST ONLY: the headless simulation's idle local human (platform/PlatSim.h; player/tech round 12: were
            // EEPlayer.cpp's cases)
            EE_UNITS_PLAYER_BODY_NO_HUMAN_DEFEAT => {
                return Some(ee_base::plat_core::sim::gPlatSimNoHumanDefeat.get() as i64)
            }
            EE_UNITS_PLAYER_BODY_NO_DEFEAT_HIT => {
                let hits = &ee_base::plat_core::sim::gPlatSimNoHumanDefeatHits;
                hits.set(hits.get().wrapping_add(1))
            }
            // `gWorld.mExecutingLocalSelection = b != 0` (player/tech round 12: was EEPlayer.cpp's case)
            EE_UNITS_PLAYER_BODY_EXECUTING_LOCAL => (*world_fields_mut()).mExecutingLocalSelection = b != 0,
            // `((ESChecksum*)a)->AddChecksum("EEPlayer", b)` (lle/LowLevelEngine.h: one pointer to its record;
            // player/tech round 12: was EEPlayer.cpp's case)
            EE_UNITS_PLAYER_BODY_ADD_CHECKSUM => {
                (**cptr::<*mut ee_base::error::checksum::EeErrorChecksum>(a)).add(b"EEPlayer", b as u32);
            }
            EE_UNITS_PLAYER_BODY_COMPUTER_CLEAR => (*o).mComputerPlayer = ComputerPlayerHandle::NONE,
            EE_UNITS_PLAYER_BODY_HUMAN_CLEAR => (*o).mHumanPlayer = HumanPlayerHandle::NONE,
            EE_UNITS_PLAYER_BODY_QUEUED_NEW | EE_UNITS_PLAYER_BODY_QUEUED_FREE => {
                (*player_fields_ptr(p)).mQueued.map.clear();
            }
            EE_UNITS_PLAYER_BODY_WONDER_STATE_NEW | EE_UNITS_PLAYER_BODY_WONDER_STATE_FREE => {
                (*player_fields_ptr(p)).mWonderState.counts.clear();
                (*player_fields_ptr(p)).mWonderState.powers.clear();
            }
            EE_UNITS_PLAYER_BODY_LISTS_NEW
            | EE_UNITS_PLAYER_BODY_LISTS_FREE
            | EE_UNITS_PLAYER_BODY_GROUP_LISTS_NEW
            | EE_UNITS_PLAYER_BODY_GROUP_LISTS_FREE => {
                let mut old_lists = None;
                let mut old_groups = None;
                // a player is registered in the World before its constructor makes its lists: one outside it is a bug
                crate::world::game_hooks::with_world_mut(|w| match op {
                    EE_UNITS_PLAYER_BODY_LISTS_NEW => {
                        let pl = w.player_by_handle_mut(p).expect("the player's lists made for a player in the World");
                        old_lists = crate::units::player_lists::alloc_for_player_in(pl);
                    }
                    EE_UNITS_PLAYER_BODY_LISTS_FREE => {
                        if let Some(pl) = w.player_by_handle_mut(p) {
                            old_lists = crate::units::player_lists::free_for_player_in(pl);
                        }
                    }
                    EE_UNITS_PLAYER_BODY_GROUP_LISTS_NEW => {
                        let pl =
                            w.player_by_handle_mut(p).expect("the player's group lists made for a player in the World");
                        old_groups = crate::units::group_obj::alloc_player_groups_for_in(pl);
                    }
                    _ => {
                        if let Some(pl) = w.player_by_handle_mut(p) {
                            old_groups = crate::units::group_obj::free_player_groups_for_in(pl);
                        }
                    }
                });
                drop((old_lists, old_groups));
            }
            EE_UNITS_PLAYER_BODY_BB44_CLEAR => (*player_fields_ptr(p)).mBB44 = false,
            EE_UNITS_PLAYER_BODY_POPULATION_BONUS_CLEAR => (*player_fields_ptr(p)).mPopulationLimitBonus = 0,
            EE_UNITS_PLAYER_BODY_TRIBUTE_RESET => {
                (*player_fields_ptr(p)).mTributeFee = crate::units::player::EE_UNITS_PLAYER_TRIBUTE_FEE
            }
            EE_UNITS_PLAYER_BODY_DAMAGE_ADD => (*player_fields_ptr(p)).mDamageFrom[b as usize] += c as i32,
            EE_UNITS_PLAYER_BODY_SET_COMBAT => (*saved(p)).mCombatState = b as _,
            EE_UNITS_PLAYER_BODY_CAPITOLS => return Some((*saved(p)).mNumCapitols as i64),
            EE_UNITS_PLAYER_BODY_TOWN_ID => return Some((*town(a)).mTownID as i64),
            EE_UNITS_PLAYER_BODY_TOWN_SET_ID => (*town(a)).mTownID = b as _,
            EE_UNITS_PLAYER_BODY_TOWN_COUNTER => return Some(town_counter_get(&*town(a), b)),
            EE_UNITS_PLAYER_BODY_TOWN_SET_COUNTER => town_counter_set(&mut *town(a), b, c as _),
            EE_UNITS_PLAYER_BODY_TOWN_NEAR_WATER => return Some(i64::from((*town(a)).mNearWater)),
            EE_UNITS_PLAYER_BODY_TOWN_SET_NEAR_WATER => (*town(a)).mNearWater = b != 0,
            EE_UNITS_PLAYER_BODY_TOWN_NEAR_EDGE => return Some(i64::from((*town(a)).mNearMapEdge)),
            EE_UNITS_PLAYER_BODY_TOWN_SET_NEAR_EDGE => (*town(a)).mNearMapEdge = b != 0,
            EE_UNITS_PLAYER_BODY_TOWN_CONTINENT => return Some(i64::from((*town(a)).mContinent)),
            EE_UNITS_PLAYER_BODY_TOWN_SET_CONTINENT => (*town(a)).mContinent = b as u16,
            EE_UNITS_PLAYER_BODY_DETACHED | EE_UNITS_PLAYER_BODY_DISABLED | EE_UNITS_PLAYER_BODY_CLOAKED => {
                return Some(
                    crate::units::rec::with_unit(a, |u| match op {
                        EE_UNITS_PLAYER_BODY_DETACHED => i64::from(u.complex.mIsDetachedFromAI),
                        EE_UNITS_PLAYER_BODY_DISABLED => i64::from(u.complex.mIsDisabled),
                        _ => u.complex.mCloaked as i64,
                    })
                    .unwrap_or(0),
                );
            }
            EE_UNITS_PLAYER_BODY_SET_DETACHED => edit_unit(a, |u| u.complex.mIsDetachedFromAI = b != 0),
            EE_UNITS_PLAYER_BODY_SET_CLOAKED => edit_unit(a, |u| u.complex.mCloaked = b as _),
            EE_UNITS_PLAYER_BODY_SET_CAMOUFLAGE_TIMER => edit_unit(a, |u| u.complex.mCamouflageTimer = b as _),
            EE_UNITS_PLAYER_BODY_CLEAR_U32C => edit_unit(a, |u| u.complex.mU32C = 0),
            EE_UNITS_PLAYER_BODY_NEXT_UNIT
            | EE_UNITS_PLAYER_BODY_COMPLEX_OF
            | EE_UNITS_PLAYER_BODY_TILE_X
            | EE_UNITS_PLAYER_BODY_TILE_Y
            | EE_UNITS_PLAYER_BODY_SIGHT_ZERO
            | EE_UNITS_PLAYER_BODY_IS_LOCAL
            | EE_UNITS_PLAYER_BODY_GAME_TIME
            | EE_UNITS_PLAYER_BODY_PATROL_OF
            | EE_UNITS_PLAYER_BODY_COMMAND_TYPE
            | EE_UNITS_PLAYER_BODY_UNBUILT_WALL
            | EE_UNITS_PLAYER_BODY_MAP_SIZE
            | EE_UNITS_PLAYER_BODY_CLASS_COUNT => {
                let t = crate::world::WorldRead::begin();
                let unit = || crate::units::rec::unit_view(&t, a);
                return Some(match op {
                    EE_UNITS_PLAYER_BODY_NEXT_UNIT => {
                        let next =
                            if a == 0 { crate::world::PlayerView::of(&t, p)?.first_unit() } else { unit()?.next() };
                        next.map_or(0, |u| u.handle() as i64)
                    }
                    EE_UNITS_PLAYER_BODY_COMPLEX_OF => unit()?.complex_unit_handle() as i64,
                    EE_UNITS_PLAYER_BODY_TILE_X => unit()?.tile_xy().0,
                    EE_UNITS_PLAYER_BODY_TILE_Y => unit()?.tile_xy().1,
                    EE_UNITS_PLAYER_BODY_SIGHT_ZERO => {
                        let cx = unit()?.complex_unit_handle();
                        edit_unit(cx, |u| u.complex.mSight = 0.0);
                        0
                    }
                    EE_UNITS_PLAYER_BODY_GAME_TIME => crate::world::WorldView::global(&t)?.game_time(),
                    // a complex unit's mPatrolGroup, `mCommand ? mCommand->mType : 0`, an unbuilt wall
                    EE_UNITS_PLAYER_BODY_PATROL_OF => unit()?.patrol_group_handle() as i64,
                    EE_UNITS_PLAYER_BODY_COMMAND_TYPE => unit()?.command_type() as i64,
                    EE_UNITS_PLAYER_BODY_UNBUILT_WALL => {
                        let u = unit()?;
                        i64::from(u.class()?.wall() && !u.is_built())
                    }
                    EE_UNITS_PLAYER_BODY_MAP_SIZE => crate::world::WorldView::global(&t)?.map()?.size(),
                    EE_UNITS_PLAYER_BODY_IS_LOCAL => {
                        let w = crate::world::WorldView::global(&t)?;
                        i64::from(w.current_player().is_some_and(|c| c.handle() == p))
                    }
                    _ => crate::world::ClassView::count(&t) as i64,
                });
            }
            // a herd's animal, a town's patrol group, the world table, the teams, a patrol group's nearest point
            crate::units::player_rest::EE_UNITS_PLAYER_BODY_HERD_ANIMAL => return Some((*herd(a)).mAnimalID as i64),
            EE_UNITS_PLAYER_BODY_TOWN_PATROL => {
                return Some((*town(a)).mPatrolGroup.map_or(0, crate::ids::PatrolGroupId::to_raw) as i64)
            }
            crate::units::player_rest::EE_UNITS_PLAYER_BODY_TOWN_SET_PATROL => {
                (*town(a)).mPatrolGroup = crate::ids::PatrolGroupId::from_raw(b as u64)
            }
            EE_UNITS_PLAYER_BODY_WORLD_LONG => return Some(world_long(b)),
            EE_UNITS_PLAYER_BODY_TEAM_COUNT => {
                return Some(crate::app::teams_ffi::ee_app_teams_get(usize::MAX, &mut []) as i64)
            }
            EE_UNITS_PLAYER_BODY_TEAM_HAS => {
                return Some(i64::from(crate::app::teams_ffi::ee_app_teams_contains(b as usize, c as u32)))
            }
            EE_UNITS_PLAYER_BODY_PATROL_NEAREST => {
                return Some(crate::units::patrol_group::ee_units_pg_nearest(a, (b as i32, c as i32)) as i64)
            }
            // an upgrade's (EEUnitStats') terrain mask, button loads, class's unit type
            EE_UNITS_PLAYER_BODY_TERRAIN_MASK
            | EE_UNITS_PLAYER_BODY_BUTTON_LOADS
            | crate::units::player_rest::EE_UNITS_PLAYER_BODY_STATS_TYPE => {
                let t = crate::world::WorldRead::begin();
                let s = crate::world::StatsView::of(&t, a)?;
                return Some(match op {
                    EE_UNITS_PLAYER_BODY_TERRAIN_MASK => (*s.fields().ptr()).mTerrainMask as i64,
                    EE_UNITS_PLAYER_BODY_BUTTON_LOADS => (*s.fields().ptr()).mButtonLoadCount as i64,
                    _ => s.class()?.unit_type() as i64,
                });
            }
            // the saved game's live state (save_versions.rs); town `a`'s hull (its EEAIArea's record: the point
            // count, point b packed); unit `a`'s line of sight (its stats', the float's bits)
            EE_UNITS_PLAYER_BODY_LIVE_STATE => {
                return Some(i64::from(crate::save_versions::EESaveHasLiveState(b as u32, c as u32)))
            }
            crate::units::player_rest::EE_UNITS_PLAYER_BODY_HULL_COUNT
            | crate::units::player_rest::EE_UNITS_PLAYER_BODY_HULL_POINT => {
                let area = &*cptr::<crate::astar::area::EeAStarAreaRecord>(a);
                let points = crate::astar::area::ee_astar_area_hull_points(area);
                return Some(if op == crate::units::player_rest::EE_UNITS_PLAYER_BODY_HULL_COUNT {
                    points.len() as u32 as i64
                } else {
                    let pt = points[b as i32 as usize];
                    ((u64::from(pt.x as u32) << 32) | u64::from(pt.y as u32)) as i64
                });
            }
            // complex unit `a`'s mActiveGroup (an EEActiveGroup is its EeUnitsGroup: no vtable before it)
            crate::units::player_rest::EE_UNITS_PLAYER_BODY_ACTIVE_GROUP => {
                let t = crate::world::WorldRead::begin();
                return Some(crate::units::rec::unit_view(&t, a)?.active_group_handle() as i64);
            }
            EE_UNITS_PLAYER_BODY_LINE_OF_SIGHT => {
                let t = crate::world::WorldRead::begin();
                let s = crate::units::rec::unit_view(&t, a)?.stats()?;
                return Some((*s.fields().ptr()).mLineOfSight.to_bits() as i32 as i64);
            }
            // the unit sets (ee_sim app unit_sets.rs; EEUnitSetManager.h): set `a` holds type b, set c holds type b
            EE_UNITS_PLAYER_BODY_SET_HAS => {
                return Some(i64::from(crate::app::unit_sets::contains_handle(a, b as u32)))
            }
            crate::units::player_rest::EE_UNITS_PLAYER_BODY_SET_MANAGER_CONTAINS => {
                return Some(i64::from(crate::app::unit_sets::ee_unit_sets_contains(c as u32 as usize, b as u32)))
            }
            // the continent manager's: a town's or herd's serial and area, the continent of tile (b, c)
            crate::units::player_rest::EE_UNITS_PLAYER_BODY_TOWN_SERIAL
            | crate::units::player_rest::EE_UNITS_PLAYER_BODY_HERD_SERIAL => {
                let r = crate::astar::world_view::cm_ptr();
                (*r).last_serial += 1;
                (*ptr::<crate::astar::area::EeAStarAreaRecord>(a)).serial = (*r).last_serial;
            }
            crate::units::player_rest::EE_UNITS_PLAYER_BODY_TOWN_ADD_AREA
            | crate::units::player_rest::EE_UNITS_PLAYER_BODY_HERD_ADD_AREA => {
                (*crate::astar::world_view::cm_ptr()).add_object_area(a);
            }
            crate::units::player_rest::EE_UNITS_PLAYER_BODY_CONTINENT_ID => {
                let r = crate::astar::world_view::registered();
                return Some(i64::from(r.continent_id_at(b as i32, c as i32)));
            }
            // unit `a` out of the world's influence table at tile (b, c) (ee_cp's table)
            #[cfg(not(test))]
            crate::units::player_rest::EE_UNITS_PLAYER_BODY_INFLUENCE_REMOVE => {
                let (table, _) = crate::astar::modifier_obj::mod_host_influence();
                let table = ptr::<crate::cp::influence::EeCpInfluence>(table as u64);
                if !table.is_null() {
                    crate::cp::ffi::ee_cp_influence_unit(&mut *table, false, a, b as i32, c as i32);
                }
            }
            // a town made with id b, town `a` deleted (player/tech round 12: a Rust object, cp town_game.rs), town
            // `a`'s tile closest to (b, c) (packed: x high, y low)
            #[cfg(not(test))]
            crate::units::town_split::EE_UNITS_PLAYER_BODY_TOWN_NEW => {
                return Some(crate::cp::town_game::new_town(p, b as i32) as i64)
            }
            #[cfg(not(test))]
            crate::units::town_split::EE_UNITS_PLAYER_BODY_TOWN_DELETE => crate::cp::town_game::delete_town(a),
            crate::units::player_rest::EE_UNITS_PLAYER_BODY_TOWN_CLOSEST => {
                let q = ee_base::sparse::ee_sparse_closest_point(
                    crate::astar::objects::area_tiles_ptr(a),
                    b as i32,
                    c as i32,
                );
                return Some(((q.x as u32 as u64) << 32 | q.y as u32 as u64) as i64);
            }
            // town `a`'s RefreshPatrolGroup, herd `a`'s RepairPointers(b, c) (ee_cp's bodies)
            EE_UNITS_PLAYER_BODY_TOWN_REFRESH => {
                let (t, area, f) = town_parts(a);
                crate::cp::town_game::ee_cp_town_refresh_patrol_group(t, area, f);
            }
            // `delete` of herd `a` (player/tech round 11: a Rust object, cp herd_game.rs)
            #[cfg(not(test))]
            crate::units::player_rest::EE_UNITS_PLAYER_BODY_HERD_DELETE => crate::cp::herd_game::delete_herd(a),
            EE_UNITS_PLAYER_BODY_HERD_REPAIR => {
                crate::cp::herd_game::repair_pointers(a, b as u32, c as u32);
            }
            // the map's waterless flag, its tile (b, c) (`GetTile`: none off the map)
            EE_UNITS_PLAYER_BODY_WATERLESS | EE_UNITS_PLAYER_BODY_TILE_PRESENT => {
                let t = crate::world::WorldRead::begin();
                let map = crate::world::WorldView::global(&t)?.map()?;
                return Some(if op == EE_UNITS_PLAYER_BODY_WATERLESS {
                    i64::from((*map.fields().ptr()).mMapCharacteristics & 2 == 2)
                } else {
                    i64::from(map.tile(b as u32 as i64, c as u32 as i64).is_some())
                });
            }
            EE_UNITS_PLAYER_BODY_IS_SELF | EE_UNITS_PLAYER_BODY_ENEMY_OF => {
                let t = crate::world::WorldRead::begin();
                let other = crate::world::WorldView::global(&t)?.player(b as usize);
                return Some(if op == EE_UNITS_PLAYER_BODY_IS_SELF {
                    i64::from(other.is_some_and(|o| o.handle() == p))
                } else {
                    (*saved(p)).mEnemies[other.map_or(0, |o| o.id()) as usize] as i64
                });
            }
            EE_UNITS_PLAYER_BODY_NEXT_COMPLEX => {
                return Some(game::ee_units_player_body(ptr(p), EE_UNITS_PLAYER_DO_NEXT_COMPLEX, a, 0, 0, 0.0))
            }
            EE_UNITS_PLAYER_BODY_UNLOAD_ALL_MEDIA => {
                game::ee_units_player_body(ptr(p), EE_UNITS_PLAYER_DO_UNLOAD_ALL_MEDIA, 0, 0, 0, 0.0);
            }
            // were EEPlayer's RecountPopulation (`EEPlayerUnits(this, 4)`) and AddOffMapUnit(unit a)
            EE_UNITS_PLAYER_BODY_RECOUNT_POPULATION => {
                let refs = crate::units::player::refs_of(p)?;
                crate::units::player_units::ee_units_player_units(&refs, 4, std::ptr::null_mut(), false, false);
            }
            EE_UNITS_PLAYER_BODY_ADD_OFF_MAP => {
                if a != 0 {
                    let t = crate::world::WorldRead::begin();
                    let (x, y) = crate::units::rec::unit_view(&t, a)?.tile_xy();
                    let time = crate::world::WorldView::global(&t)?.game_time();
                    drop(t);
                    crate::units::player_lists::player_off_map(
                        p,
                        crate::units::player_lists::OffMapOp::Add {
                            unit: a,
                            x: x as i32,
                            y: y as i32,
                            time: time as u32,
                        },
                    );
                }
            }
            _ => {
                use crate::units::player_rest as pr;
                use crate::units::unit_calls as vc;
                let pv = ptr(p);
                let av = ptr(a);
                let unit_call =
                    |what: i32, unit: u64, x: i64, y: i64| vc::game::ee_units_unit_call(what, ptr(unit), x, y, 0, 0);
                match op {
                    EE_UNITS_PLAYER_BODY_EVENTS_CLEAR => {
                        let player = if b != 0 { p } else { 0 };
                        crate::units::player_events::player_call(
                            p,
                            player,
                            crate::units::player_events::EE_UNITS_EVENTS_CLEAR,
                            0.0,
                        )?
                    }
                    EE_UNITS_PLAYER_BODY_EVENTS_REPAIR => crate::units::player_events::player_call(
                        p,
                        p,
                        crate::units::player_events::EE_UNITS_EVENTS_REPAIR,
                        0.0,
                    )?,
                    EE_UNITS_PLAYER_BODY_STATS_CLEAR => {
                        let st = crate::units::player_objects::statistics_of(p);
                        (*st).mName.assign_str("");
                        (*st).mEndTime = 0;
                        (*(*st).mStats.as_ptr()).clear();
                    }
                    EE_UNITS_PLAYER_BODY_STATS_NAME => {
                        let st = crate::units::player_objects::statistics_of(p);
                        (*st).mName.assign(&(*crate::units::player_objects::names_of(p)).mName);
                    }
                    #[cfg(not(test))]
                    pr::EE_UNITS_PLAYER_BODY_CLASS_UNLOAD_MEDIA | pr::EE_UNITS_PLAYER_BODY_STATS_LOAD_MEDIA => {
                        let (what, class) = if op == pr::EE_UNITS_PLAYER_BODY_CLASS_UNLOAD_MEDIA {
                            let t = crate::world::WorldRead::begin();
                            let class = crate::world::ClassView::by_index(&t, b as usize).map_or(0, |k| k.handle());
                            (crate::units::uc_media::EE_UNITS_UC_DO_UNLOAD_CLASS_MEDIA, class)
                        } else {
                            let class = (*cptr::<crate::world::UnitClassUpgrade>(a)).class_handle();
                            (crate::units::uc_media::EE_UNITS_UC_DO_LOAD_CLASS_MEDIA, class)
                        };
                        crate::units::uc_create::game::call(what, [class, 0, 0], [0, 0], None, None);
                    }
                    pr::EE_UNITS_PLAYER_BODY_WAYPOINTS | pr::EE_UNITS_PLAYER_BODY_PATH_START => {
                        if op == pr::EE_UNITS_PLAYER_BODY_WAYPOINTS {
                            let n = crate::units::rec::with_unit(a, |u| u.waypoints.as_deref().map_or(0, |w| w.len()));
                            return Some(n.unwrap_or(0) as i64);
                        }
                        let start =
                            crate::units::rec::with_unit(a, |u| u.waypoints.as_deref().and_then(|w| w.path_start()))
                                .flatten();
                        return Some(match start {
                            Some((point, length)) => {
                                let (out, out_length) = (ptr::<[f32; 3]>(b as u64), ptr::<f32>(c as u64));
                                if !out.is_null() {
                                    *out = point;
                                }
                                if !out_length.is_null() {
                                    *out_length = length;
                                }
                                0
                            }
                            None => crate::units::waypoints::EE_UNITS_WAYPOINTS_NONE as i32 as i64,
                        });
                    }
                    pr::EE_UNITS_PLAYER_BODY_STATS_MEDIA_COUNT => {
                        return Some((*cptr::<crate::world::UnitClassUpgrade>(a)).fields.mMediaCount as i64);
                    }
                    #[cfg(not(test))]
                    pr::EE_UNITS_PLAYER_BODY_REMOVE_FROM_TILE | pr::EE_UNITS_PLAYER_BODY_REMOVE_FROM_REGION => {
                        let row = if op == pr::EE_UNITS_PLAYER_BODY_REMOVE_FROM_TILE {
                            crate::units::cls_dispatch::EE_UNITS_BODY_REMOVE_FROM_TILE
                        } else {
                            crate::units::cls_dispatch::EE_UNITS_BODY_REMOVE_FROM_REGION
                        };
                        let class = std::ptr::with_exposed_provenance_mut::<c_void>(
                            crate::units::rec::unit_class_handle(a) as usize,
                        );
                        crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                            row,
                            class,
                            null(),
                            a,
                            0,
                            0,
                            std::ptr::null_mut(),
                        );
                    }
                    #[cfg(not(test))]
                    EE_UNITS_PLAYER_BODY_MAKE_SAVED_TOWNS | EE_UNITS_PLAYER_BODY_APPLY_SAVED_TOWNS => {
                        let id = (*crate::world::player_fields::rts_of(p)).mPlayerID as u32;
                        let apply = op == EE_UNITS_PLAYER_BODY_APPLY_SAVED_TOWNS;
                        return Some(i64::from(crate::units::town_save::repair(p, id, apply)));
                    }
                    EE_UNITS_PLAYER_BODY_CIV_POINTS => {
                        let civ = &*crate::units::player_objects::civilization_of(p);
                        return Some(i64::from(!civ.mNoPointsAdded && civ.mAvailablePoints != 0));
                    }
                    EE_UNITS_PLAYER_BODY_UNIT_REFERENCE => crate::units::cu_fwd_view::unit_reference(a),
                    EE_UNITS_PLAYER_BODY_UNIT_DEREFERENCE => crate::units::cu_fwd_view::unit_dereference(a),
                    EE_UNITS_PLAYER_BODY_DOPPELGANGERS => {
                        let what = crate::units::dm_body::EE_UNITS_DM_DO_UNREGISTER_PLAYER;
                        crate::units::dm_body::game::ee_units_dm_body(what, pv, 0, 0, 0);
                    }
                    EE_UNITS_PLAYER_BODY_CIV_REAPPLY => {
                        (crate::host::game().ee_gamecpp_civ_reapply)(
                            crate::units::player_objects::civilization_of(p).cast(),
                            pv,
                        );
                    }
                    EE_UNITS_PLAYER_BODY_RTS_REPAIR => {
                        (crate::host::game().ee_rts_player_repair_pointers)(pv, b as u32, c as u32);
                    }
                    EE_UNITS_PLAYER_BODY_ADD_TO_TOWN => {
                        let refs = crate::units::player::refs_of(p)?;
                        return Some(i64::from(crate::units::player_areas::ee_units_player_areas(&refs, 0, av)));
                    }
                    EE_UNITS_PLAYER_BODY_CIV_BLINK => {
                        return Some((crate::host::game().ee_screens_cb_set_blinking)(true) as i64)
                    }
                    EE_UNITS_PLAYER_BODY_REGISTER_HERDS => {
                        pr::game::ee_units_player_rest(pv, pr::EE_UNITS_PLAYER_REST_REGISTER, 0, 1, 0);
                    }
                    EE_UNITS_PLAYER_BODY_REQUEUE => {
                        let refs = crate::units::player::refs_of(p)?;
                        crate::units::player::requeue(&refs);
                    }
                    EE_UNITS_PLAYER_BODY_RECOUNT_HEROES => {
                        let refs = crate::units::player::refs_of(p)?;
                        crate::units::player_units::ee_units_player_units(&refs, 5, null(), false, false);
                    }
                    EE_UNITS_PLAYER_BODY_KEEP_MOBILE => crate::units::ag_host::ee_units_ag_keep_mobile(a),
                    EE_UNITS_PLAYER_BODY_PLAN => crate::units::ag_host::ee_units_ag_plan(a),
                    EE_UNITS_PLAYER_BODY_KILL => {
                        unit_call(vc::EE_UNITS_VC_KILL, a, 0, 0);
                    }
                    pr::EE_UNITS_PLAYER_BODY_KILL_KILLED => {
                        unit_call(vc::EE_UNITS_VC_KILL, a, i64::from(b != 0), 0);
                    }
                    EE_UNITS_PLAYER_BODY_KILL_UNIT => (crate::host::game().ee_rts_player_kill_unit)(pv, av, false),
                    EE_UNITS_PLAYER_BODY_COMPLEX_SIGHT_OFF => {
                        unit_call(vc::EE_UNITS_VC_SIGHT_OFF_HERE, complex_of(a), 0, 0);
                    }
                    EE_UNITS_PLAYER_BODY_SET_SIGHT => {
                        edit_unit(complex_of(a), |u| u.complex.mSight = f32::from_bits(b as i32 as u32));
                    }
                    EE_UNITS_PLAYER_BODY_SIGHT_ON => {
                        unit_call(vc::EE_UNITS_VC_SIGHT_ON_HERE, a, 0, 0);
                    }
                    EE_UNITS_PLAYER_BODY_HAS_CAMOUFLAGE => {
                        let id = crate::tech_consts::EECivPowerID::kCivPowerCamouflage as i32;
                        return Some(i64::from((crate::host::game().ee_screens_civm_has_power)(p as usize, id)));
                    }
                    EE_UNITS_PLAYER_BODY_CLOAKABLE_OFF => pr::game::ee_units_cloak_chain(a, 0, false),
                    EE_UNITS_PLAYER_BODY_CLOAKED_OFF => pr::game::ee_units_cloak_chain(a, 1, false),
                    EE_UNITS_PLAYER_BODY_IS_HUMAN => {
                        use crate::units::player_kind::{kind_of, EeUnitsPlayerKindTag};
                        return Some(i64::from(kind_of(p) == EeUnitsPlayerKindTag::Human));
                    }
                    EE_UNITS_PLAYER_BODY_BUTTON_RELEASE => {
                        (crate::host::game().ee_gamecpp_db_button_release)(av);
                    }
                    EE_UNITS_PLAYER_BODY_BUTTON_ACQUIRE => {
                        (crate::host::game().ee_gamecpp_db_button_acquire)(av);
                    }
                    pr::EE_UNITS_PLAYER_BODY_RTS_CHECKSUM => (crate::host::game().ee_rts_player_checksum)(pv, av),
                    pr::EE_UNITS_PLAYER_BODY_CLEAR_GOAL_QUEUE => {
                        let what = crate::units::cu_misc::EE_UNITS_CU_DO_CLEAR_GOAL_QUEUE;
                        crate::units::cu_body::game::ee_units_cu_body(what, av, b as u32 as i64, 0, 0);
                    }
                    pr::EE_UNITS_PLAYER_BODY_FINISH_LOAD => {
                        unit_call(vc::EE_UNITS_VC_FINISH_LOAD, a, b as i32 as i64, c as i32 as i64);
                    }
                    pr::EE_UNITS_PLAYER_BODY_BUILD_QUEUE_SIZE => {
                        return Some(
                            crate::units::rec::with_unit(a, |u| u.complex.mCitizenBuildQueue.len() as i64).unwrap_or(0),
                        );
                    }
                    pr::EE_UNITS_PLAYER_BODY_GROUP_REMOVE => {
                        crate::units::group_host::ee_units_group_do(ptr(a), 1, ptr(b as u64))
                    }
                    pr::EE_UNITS_PLAYER_BODY_NEXT_WAYPOINT => {
                        return Some(crate::units::waypoints::ee_units_waypoints_next(a) as i32 as i64)
                    }
                    EE_UNITS_PLAYER_BODY_NEAREST_TOWN => {
                        let what = crate::units::cu_world::EE_UNITS_CU_DO_FIND_NEAREST_TOWN;
                        return Some(crate::units::cu_body::game::ee_units_cu_body(what, av, 0, 0, 0));
                    }
                    pr::EE_UNITS_PLAYER_BODY_DROP_PATH => crate::units::waypoints::ee_units_waypoints_drop(a),
                    pr::EE_UNITS_PLAYER_BODY_START_IDLE => {
                        crate::units::cu_body::game::ee_units_cu_body(
                            crate::units::cu_body::EE_UNITS_CU_DO_START_ACTION,
                            av,
                            5000,
                            0,
                            0,
                        );
                    }
                    pr::EE_UNITS_PLAYER_BODY_ACTION_CHANGED => {
                        let class = std::ptr::with_exposed_provenance_mut::<c_void>(
                            crate::units::rec::unit_class_handle(a) as usize,
                        );
                        let what = crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED;
                        crate::units::uck_kinds::game::ee_units_uck_call(what, class, av, 0, 0, 0, 0.0);
                    }
                    crate::units::town_split::EE_UNITS_PLAYER_BODY_TOWN_READ_AREA => {
                        let area = a;
                        let data = if c == 0 { std::ptr::null() } else { cptr::<u8>(b as u64) };
                        let block = if c == 0 { &[][..] } else { std::slice::from_raw_parts(data, c as usize) };
                        return Some(i64::from(crate::astar::cm_io::read_area_bytes(area, block)));
                    }
                    _ => return None,
                }
            }
        }
    }
    Some(0)
}

use crate::cp::town_world::game::ee_cp_town_is_town_unit as g_cp_town_is_town_unit;

/// Unit `u`'s `mComplexUnit` (an `EEUnit*`'s).
fn complex_of(u: u64) -> u64 {
    crate::units::rec::complex_handle(u)
}

/// `NULL` as the Rust exports' pointer arguments.
fn null() -> *mut c_void {
    std::ptr::null_mut()
}

/// `gPhysics`.
fn physics() -> *mut c_void {
    ptr(crate::world::game_hooks::physics_ptr())
}

/// Unit `u`'s owner (`mPlayer`).
fn owner_of(u: u64) -> u64 {
    crate::units::rec::unit_player_handle(u)
}

fn edit_unit(unit: u64, f: impl FnOnce(&mut crate::world::unit::Unit)) {
    crate::units::rec::with_unit_mut(unit, f);
}

/// The answer of player host operation `op` (`EEPlayerHost`'s) of player `p` that is a call of another of the
/// player's Rust bodies, or a read of a unit or a unit class (None: the C++ does it).
#[cfg_attr(test, allow(unused_variables))]
pub fn player(
    op: i32,
    p: u64,
    io: &mut crate::units::player::EeUnitsPlayerIo,
    host: (crate::units::player::EeUnitsPlayerFn, usize),
) -> Option<i64> {
    use crate::units::player_diplomacy::EE_UNITS_PLAYER_RESET_WONDER_TIMERS;
    use crate::units::player_rest::{
        game::ee_units_player_rest, EE_UNITS_PLAYER_REST_CLEAR_FOOTPRINT, EE_UNITS_PLAYER_REST_RESET_WONDER_TIMERS,
    };
    use crate::units::player_split::*;
    use crate::units::player_split_more::*;
    use crate::units::player_units::{EE_UNITS_PLAYER_CLEAR_FOOTPRINT, EE_UNITS_PLAYER_NEXT_COMPLEX};
    use crate::world::{ClassView, WorldRead, WorldView};
    if !crate::world::game_hooks::is_installed() {
        return None;
    }
    let a0 = io.i[0];
    let pv = p as *mut c_void;
    // SAFETY (every block below): the caller's contract; the C++ host read `a[0]` as the same unit, class or player
    unsafe {
        {
            use crate::units::player::{EE_UNITS_PLAYER_ADD, EE_UNITS_PLAYER_METALLURGY, EE_UNITS_PLAYER_NODE_COST};
            use crate::units::player_units as pu;
            use crate::units::unit_calls as vc;
            let a = io.i;
            let (u0, a1) = (a[0] as u64, a[1]);
            let uv = ptr(u0);
            let unit_call =
                |what: i32, unit: u64, x: i64, y: i64| vc::game::ee_units_unit_call(what, ptr(unit), x, y, 0, 0);
            match op {
                EE_UNITS_PLAYER_NODE_COST => {
                    let node = crate::tech::tree_objects::from_handle(u0 as i64).expect("a live tech node");
                    return Some(
                        (crate::host::game().ee_gamecpp_tech_obj_cost)(node, a1 as i32, a[2] as i32, 1.0) as i64
                    );
                }
                EE_UNITS_PLAYER_METALLURGY | pu::EE_UNITS_PLAYER_CIV_POWER => {
                    let id = if op == EE_UNITS_PLAYER_METALLURGY {
                        crate::tech_consts::EECivPowerID::kCivPowerMetallurgy as i32
                    } else {
                        u0 as i32
                    };
                    return Some(i64::from((crate::host::game().ee_screens_civm_has_power)(p as usize, id)));
                }
                EE_UNITS_PLAYER_ADD => {
                    crate::units::player_kind::ee_units_player_add_resource(pv, u0 as i32, a1 as i32);
                    return Some(0);
                }
                pu::EE_UNITS_PLAYER_RTS_ADD_UNIT => {
                    (crate::host::game().ee_rts_player_add_unit)(pv, uv, a1 != 0);
                    return Some(0);
                }
                pu::EE_UNITS_PLAYER_ACTIVATE => {
                    (crate::host::game().ee_gamecpp_world_activate)(uv);
                    return Some(0);
                }
                pu::EE_UNITS_PLAYER_UNIT_PLACED => {
                    crate::units::player_kind::unit_placed(p, u0);
                    return Some(0);
                }
                pu::EE_UNITS_PLAYER_LOG_LOST => {
                    (crate::host::game().ee_game_log_unit_lost)(p, u0);
                    return Some(0);
                }
                pu::EE_UNITS_PLAYER_OWNER_ADD_WONDER => {
                    let refs = crate::units::player::refs_of(owner_of(u0))?;
                    crate::units::player_units::ee_units_player_units(&refs, 7, uv, false, false);
                    return Some(0);
                }
                crate::units::player_diplomacy::EE_UNITS_PLAYER_REFRESH_TERRAIN => {
                    let current = {
                        let t = crate::world::WorldRead::begin();
                        crate::world::WorldView::global(&t)?.current_player().map_or(0, |c| c.handle())
                    };
                    let what = EE_UNITS_PLAYER_DO_REFRESH_TERRAIN;
                    game::ee_units_player_body(ptr(current), what, 0, 0, 0, 0.0);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_SHARER_ADD | EE_UNITS_PLAYER_X_SHARER_REMOVE => {
                    let other = if u0 != 0 { u0 } else { p };
                    let refs = crate::units::player::refs_of(other)?;
                    let what = if op == EE_UNITS_PLAYER_X_SHARER_ADD { 1 } else { 2 };
                    crate::units::player_diplomacy::ee_units_player_diplomacy(&refs, what, pv, 0, false);
                    return Some(0);
                }
                pu::EE_UNITS_PLAYER_SWAP_KIND => {
                    return Some((crate::host::game().ee_physics_unit_swap_kind)(physics(), uv) as i64)
                }
                crate::units::player_areas::EE_UNITS_PLAYER_RANDOM => {
                    return Some(crate::units::uc_view::physics_random_range(u0 as i32, a1 as i32) as i64)
                }
                pu::EE_UNITS_PLAYER_GENERATE => {
                    io.f[0] = crate::units::uc_view::physics_generate();
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_EVENTS_SHOW | EE_UNITS_PLAYER_X_EVENTS_HIDE => {
                    use crate::units::player_events::{
                        player_call, EE_UNITS_EVENTS_HIDE_ALL, EE_UNITS_EVENTS_SHOW_ALL,
                    };
                    let other = if u0 != 0 { u0 } else { p };
                    let what = if op == EE_UNITS_PLAYER_X_EVENTS_SHOW {
                        EE_UNITS_EVENTS_SHOW_ALL
                    } else {
                        EE_UNITS_EVENTS_HIDE_ALL
                    };
                    player_call(other, other, what, 0.0)?;
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_COMPLEX_SIGHT_ON => {
                    unit_call(vc::EE_UNITS_VC_SIGHT_ON_HERE, complex_of(u0), 0, 0);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_COMPLEX_SIGHT_OFF => {
                    unit_call(vc::EE_UNITS_VC_SIGHT_OFF_HERE, complex_of(u0), 0, 0);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_SIGHT_ON => {
                    unit_call(vc::EE_UNITS_VC_SIGHT_ON_HERE, u0, 0, 0);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_SIGHT_OFF => {
                    unit_call(vc::EE_UNITS_VC_SIGHT_OFF_HERE, u0, 0, 0);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_SET_FLIGHT_TIME => {
                    edit_unit(u0, |u| u.complex.mFlightTime = a1 as i32);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_SET_POWER => {
                    edit_unit(u0, |u| u.complex.mPower = a1 as i32);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_SET_HIT_POINTS => {
                    let what = crate::units::eu_body::EE_UNITS_EU_DO_SET_HIT_POINTS;
                    crate::units::eu_body::game::ee_units_eu_body(what, uv, a1 as i32 as i64, 0, 0);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_FOREST_REMOVE => {
                    crate::astar::cm_queries::remove_forest_tile(&mut *crate::astar::world_view::cm_ptr(), u0);
                    return Some(0);
                }
                crate::units::player_areas::EE_UNITS_PLAYER_TOWN_UNIT => {
                    return Some(i64::from(g_cp_town_is_town_unit(u0)))
                }
                EE_UNITS_PLAYER_X_CLASS_POPULATION => {
                    return Some((*cptr::<crate::world::UnitClass>(u0)).fields.mWeight as i64);
                }
                EE_UNITS_PLAYER_X_PAY_IMPROVEMENT => {
                    crate::units::player_kind::pay_improvement(p, u0, a1 as i32);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_PULSE_SIGHT => {
                    let id = crate::units::rec::with_unit(u0, |u| u.rts.mUnitID as i32 as i64 as u64).unwrap_or(0);
                    game::ee_units_player_body(pv, EE_UNITS_PLAYER_DO_PULSE_SIGHT, id, 1, 0, io.f[0]);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_POINT_UNPATROL => {
                    let what = crate::units::cu_world::EE_UNITS_CU_DO_SET_PATROL_GROUP;
                    crate::units::cu_body::game::ee_units_cu_body(what, uv, 0, 0, 0);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_POINT_KILL => {
                    unit_call(vc::EE_UNITS_VC_KILL, u0, 1, 0);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_POINT_KILL_UNIT => {
                    (crate::host::game().ee_rts_player_kill_unit)(ptr(owner_of(u0)), uv, false);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_FIND_AREA_TILE => {
                    let t = unit_call(vc::EE_UNITS_VC_FIND_AREA_TILE, u0, 1, 1) as u64;
                    return Some(t.rotate_left(32) as i64);
                }
                #[cfg(not(test))]
                crate::units::player::EE_UNITS_PLAYER_STATS_LOWER
                | EE_UNITS_PLAYER_X_STATS_LOWER
                | pu::EE_UNITS_PLAYER_STATS_RESET => {
                    let what = if op == pu::EE_UNITS_PLAYER_STATS_RESET { 1 } else { 2 };
                    crate::units::player_stats::player_record(p, what, u0 as i64, a1);
                    return Some(0);
                }
                EE_UNITS_PLAYER_X_LAST_FLOOR_X | EE_UNITS_PLAYER_X_LAST_FLOOR_Y => {
                    let at = crate::units::rec::with_unit(u0, |u| u.complex.mLastMapPosition).unwrap_or_default();
                    let v = if op == EE_UNITS_PLAYER_X_LAST_FLOOR_X { at.x } else { at.y };
                    return Some(ee_base::math::um::floor(v) as i32 as i64);
                }
                _ => {}
            }
        }
        match op {
            EE_UNITS_PLAYER_NEXT_COMPLEX => {
                return Some(game::ee_units_player_body(pv, EE_UNITS_PLAYER_DO_NEXT_COMPLEX, a0 as u64, 0, 0, 0.0))
            }
            // `gResource->GetString(a[0], *(UWideString*)a[1])` (player/tech round 12: was EEPlayer.cpp's case)
            EE_UNITS_PLAYER_X_STRING => {
                if let Some(text) = ee_base::util::strings::resource_string_for_get(a0 as u16) {
                    let s = &mut *(io.i[1] as usize as *mut ee_base::ustring::EeUWideStringObj);
                    s.assign_bytes(&text[..text.len() - 1]);
                } else {
                    ee_base::error::ee_error_record_native(1814);
                }
                return Some(0);
            }
            EE_UNITS_PLAYER_X_CAMOUFLAGE_ON | EE_UNITS_PLAYER_X_CAMOUFLAGE_OFF => {
                let on = i64::from(op == EE_UNITS_PLAYER_X_CAMOUFLAGE_ON);
                game::ee_units_player_body(pv, EE_UNITS_PLAYER_DO_CAMOUFLAGE, 0, on, 0, 0.0);
                return Some(0);
            }
            EE_UNITS_PLAYER_RESET_WONDER_TIMERS => {
                let other = if a0 != 0 { a0 as u64 } else { p };
                ee_units_player_rest(pv, EE_UNITS_PLAYER_REST_RESET_WONDER_TIMERS, other, 0, 0);
                return Some(0);
            }
            crate::units::player_diplomacy::EE_UNITS_PLAYER_UNVIEW => {
                crate::units::group_host::selection_call(p, 0, (0, 0), &[], (true, false));
                return Some(0);
            }
            crate::units::player_diplomacy::EE_UNITS_PLAYER_STORE_TABLE => {
                crate::units::us_fill::game::ee_units_store_player_table(p);
                return Some(0);
            }
            EE_UNITS_PLAYER_X_CLOAKED_CLEAR => {
                edit_unit(a0 as u64, |u| u.complex.mCloaked = 0);
                return Some(0);
            }
            crate::units::player_units::EE_UNITS_PLAYER_NODE_IS_AVAILABLE => {
                return Some(i64::from(crate::units::rec::update_node(a0 as u64, |n| n.mIsAvailable)))
            }
            EE_UNITS_PLAYER_X_NODE_ALLOW => {
                crate::units::rec::update_node(a0 as u64, |n| n.mIsAllowed = io.i[1] != 0);
                return Some(0);
            }
            EE_UNITS_PLAYER_X_RESOURCE_CLEAR => {
                edit_unit(a0 as u64, |u| u.unit.mResourceAmount = 0);
                return Some(0);
            }
            EE_UNITS_PLAYER_X_CLOAKED_NOW => {
                let t = WorldRead::begin();
                let gt = WorldView::global(&t)?.game_time() as _;
                edit_unit(a0 as u64, |u| u.complex.mCloaked = gt);
                return Some(0);
            }
            EE_UNITS_PLAYER_X_TABLE_STEP | EE_UNITS_PLAYER_X_TABLE_COST_FACTOR | EE_UNITS_PLAYER_X_TABLE_MAX_LEVEL => {
                let table = &*(a0 as usize as *const ee_data::tables::EeDataUpgradeFields);
                return Some(match op {
                    EE_UNITS_PLAYER_X_TABLE_MAX_LEVEL => table.mMaxLevel as i64,
                    _ => {
                        let f = table.mFactors[io.i[1] as usize];
                        io.f[0] = if op == EE_UNITS_PLAYER_X_TABLE_STEP { f.mOffset } else { f.mScale };
                        0
                    }
                });
            }
            // was EEPlayer::SuggestRecomputeAllAreaEffects
            crate::units::player_units::EE_UNITS_PLAYER_RECOMPUTE_AREAS => {
                crate::units::uu_body::game::ee_units_ub_body(
                    crate::units::uu_body::EE_UNITS_UB_DO_RECOMPUTE_AREA_EFFECTS,
                    p,
                    0,
                    0,
                    0,
                    0,
                );
                return Some(0);
            }
            EE_UNITS_PLAYER_CLEAR_FOOTPRINT => {
                ee_units_player_rest(pv, EE_UNITS_PLAYER_REST_CLEAR_FOOTPRINT, a0 as u64, 0, 0);
                return Some(0);
            }
            // the virtuals EEComputerPlayer overrides, dispatched here on the player's `mComputerPlayer`
            // (ee/EEComputerPlayer.h): ScaleCost, TakeResource; GetExtraPopulation is 1 and WonderStarted empty for
            // every player
            // EEPlayer's virtuals that EEComputerPlayer overrides, dispatched on `mComputerPlayer` (player_econ.rs)
            #[cfg(not(test))]
            crate::units::player::EE_UNITS_PLAYER_POPULATION_LIMIT
            | crate::units::player::EE_UNITS_PLAYER_HERO_COUNT
            | crate::units::player::EE_UNITS_PLAYER_CAN_AFFORD => {
                let refs = crate::units::player::EeUnitsPlayerRefs {
                    player: pv,
                    host: host.0,
                    stats: std::ptr::with_exposed_provenance(host.1),
                };
                let (object, a, b) = match op {
                    crate::units::player::EE_UNITS_PLAYER_POPULATION_LIMIT => (0, 0, 0),
                    crate::units::player::EE_UNITS_PLAYER_HERO_COUNT => {
                        (0, i64::from(a0 != 0), i64::from(io.i[1] != 0))
                    }
                    _ => (a0, io.i[1] as i32 as i64, io.i[2] as i32 as i64),
                };
                return Some(crate::units::player_econ::ee_units_player_virtual(
                    &refs,
                    op,
                    object as usize as *mut c_void,
                    a,
                    b,
                    false,
                ));
            }
            crate::units::player::EE_UNITS_PLAYER_SCALE_COST => {
                return Some(
                    crate::units::host_fwd::with_player(p as u64, |pl| {
                        pl.computer.as_deref().map_or(a0, |cp| cp.fields.scale_cost(a0 as i32) as i64)
                    })
                    .unwrap_or(a0),
                );
            }
            crate::units::player::EE_UNITS_PLAYER_TAKE => {
                if !(*objects(p)).mComputerPlayer.is_null() {
                    crate::cp::player_game::ee_cp_pl_take_resource(p, a0 as i32, io.i[1] as i32);
                } else {
                    (*saved(p)).mResourceCaps[a0 as usize] -= io.i[1] as i32;
                }
                return Some(0);
            }
            crate::units::player::EE_UNITS_PLAYER_EXTRA_POPULATION => return Some(1),
            // a complex unit's mHolder
            crate::units::player_areas::EE_UNITS_PLAYER_HOLDER => {
                let t = WorldRead::begin();
                return Some(crate::units::rec::unit_view(&t, a0 as u64)?.holder_handle() as i64);
            }
            EE_UNITS_PLAYER_X_WONDER_STARTED => return Some(0),
            // the dead unit's statistic (player_rest.rs)
            #[cfg(not(test))]
            crate::units::player_units::EE_UNITS_PLAYER_DEAD_STATISTIC => {
                return Some(crate::units::player_rest::game::ee_units_dead_unit_statistic(a0 as u64) as i64)
            }
            // set a[0] holds type a[1]; the healed units' set (a[1]: set a[0], else none)
            crate::units::player_units::EE_UNITS_PLAYER_SET_CONTAINS => {
                return Some(i64::from(crate::app::unit_sets::ee_unit_sets_contains(
                    a0 as u32 as usize,
                    io.i[1] as u32,
                )));
            }
            crate::units::player_units::EE_UNITS_PLAYER_HEALED_SET => {
                let set = if io.i[1] != 0 { crate::app::unit_sets::set_handle(a0 as u32 as usize) } else { 0 };
                (*objects(p)).mHealedUnitSet = crate::units::player_objects::UnitSetHandle::from_raw(set as usize);
                return Some(0);
            }
            // the unit added to or removed from its town or herd (player_areas.rs)
            #[cfg(not(test))]
            crate::units::player_units::EE_UNITS_PLAYER_ADD_TO_TOWN
            | crate::units::player_units::EE_UNITS_PLAYER_ADD_TO_HERD
            | crate::units::player_units::EE_UNITS_PLAYER_REMOVE_FROM_TOWN
            | crate::units::player_units::EE_UNITS_PLAYER_REMOVE_FROM_HERD => {
                use crate::units::player_units as pu;
                let refs = crate::units::player::EeUnitsPlayerRefs {
                    player: pv,
                    host: host.0,
                    stats: std::ptr::with_exposed_provenance(host.1),
                };
                let what = match op {
                    pu::EE_UNITS_PLAYER_ADD_TO_TOWN => 0,
                    pu::EE_UNITS_PLAYER_ADD_TO_HERD => 1,
                    pu::EE_UNITS_PLAYER_REMOVE_FROM_TOWN => 2,
                    _ => 3,
                };
                let r = crate::units::player_areas::ee_units_player_areas(&refs, what, a0 as usize as *mut c_void);
                return Some(if what < 2 { i64::from(r) } else { 0 });
            }
            // the towns' and herds' bodies (ee_cp town_game.rs, herd_game.rs; EETown.h, EEHerd.h): a[0] 0 a town, 1 a
            // herd (the list), the area, the unit
            crate::units::player_areas::EE_UNITS_PLAYER_AREA_CAN_TAKE
            | crate::units::player_areas::EE_UNITS_PLAYER_AREA_ADD => {
                let (area, unit) = (io.i[1] as u64, io.i[2] as u64);
                let add = op == crate::units::player_areas::EE_UNITS_PLAYER_AREA_ADD;
                return Some(i64::from(match (a0 == 0, add) {
                    (true, false) => {
                        let (t, ar, f) = town_parts(area);
                        crate::cp::town_game::can_take(t, ar, f, unit)
                    }
                    (true, true) => {
                        let (t, ar, f) = town_parts(area);
                        crate::cp::town_game::add_unit(t, ar, f, unit)
                    }
                    (false, false) => crate::cp::herd_game::can_take(area, unit, true),
                    (false, true) => crate::cp::herd_game::add_unit(area, unit),
                }));
            }
            crate::units::player_areas::EE_UNITS_PLAYER_HERD_HAS => {
                return Some(i64::from(crate::cp::herd_game::has_unit(a0 as u64, io.i[1] as u64)));
            }
            EE_UNITS_PLAYER_X_TOWN_SERIAL
            | EE_UNITS_PLAYER_X_TOWN_ADD_AREA
            | EE_UNITS_PLAYER_X_TOWN_REMOVE_AREA
            | EE_UNITS_PLAYER_X_HERD_SERIAL
            | EE_UNITS_PLAYER_X_HERD_ADD_AREA
            | EE_UNITS_PLAYER_X_HERD_REMOVE_AREA => {
                let r = crate::astar::world_view::cm_ptr();
                match op {
                    EE_UNITS_PLAYER_X_TOWN_SERIAL | EE_UNITS_PLAYER_X_HERD_SERIAL => {
                        (*r).last_serial += 1;
                        (*ptr::<crate::astar::area::EeAStarAreaRecord>(a0 as u64)).serial = (*r).last_serial;
                    }
                    EE_UNITS_PLAYER_X_TOWN_ADD_AREA | EE_UNITS_PLAYER_X_HERD_ADD_AREA => {
                        (*r).add_object_area(a0 as u64);
                    }
                    _ => {
                        (*r).remove_object_area(a0 as u64);
                    }
                }
                return Some(0);
            }
            EE_UNITS_PLAYER_X_TOWN_REMOVE_UNIT => {
                let (t, ar, f) = town_parts(a0 as u64);
                crate::cp::town_game::remove_unit(t, ar, f, io.i[1] as u64);
                return Some(0);
            }
            // a new herd of the unit's animal (the world's next herd id), a herd deleted, an area's tile count (a[0] 0 a
            // town), whether a unit is a placed animal (player/tech round 11: the herd is a Rust object)
            #[cfg(not(test))]
            crate::units::player_split_more::EE_UNITS_PLAYER_X_HERD_NEW => {
                let animal = (*crate::units::rec::class(a0 as u64)).mAnimalID;
                let w = world_fields_mut();
                (*w).mHerdIDCounter = (*w).mHerdIDCounter.wrapping_add(1);
                return Some(crate::cp::herd_game::new_herd(pv as u64, animal, (*w).mHerdIDCounter) as i64);
            }
            // unit a[0]'s goal if it is a patrol (EEPatrolGoalCast), goal a[0]'s patrol group, and its set to group a[1]
            // (the goals are Rust objects: goal_obj.rs)
            crate::units::player_split_more::EE_UNITS_PLAYER_X_PATROL_GOAL => {
                let goal = crate::units::rec::with_unit(a0 as u64, |u| {
                    u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw) as usize
                })
                .unwrap_or(0);
                let patrol = goal != 0 && crate::units::goal_obj::goal_kind_at(goal) == 9; // kGoalPatrol
                return Some(if patrol { goal as i64 } else { 0 });
            }
            crate::units::player_split_more::EE_UNITS_PLAYER_X_GOAL_PATROL_GROUP
            | crate::units::player_split_more::EE_UNITS_PLAYER_X_GOAL_SET_PATROL => {
                use crate::units::rust_goal::{EE_UNITS_GOAL_PATROL_GROUP, EE_UNITS_GOAL_PATROL_SET_GROUP};
                let set = op == crate::units::player_split_more::EE_UNITS_PLAYER_X_GOAL_SET_PATROL;
                let what = if set { EE_UNITS_GOAL_PATROL_SET_GROUP } else { EE_UNITS_GOAL_PATROL_GROUP };
                let goal = a0 as usize as *const _;
                let r = crate::units::goal_obj::ee_units_goal_call(what, goal, io.i[1] as u64, 0, std::ptr::null_mut());
                return Some(if set { 0 } else { r });
            }
            // a new town (the world's next town id), a town deleted, whether town a[0] holds tile (a[1], a[2]): its
            // hull, then its tiles (player/tech round 12: the town is a Rust object)
            #[cfg(not(test))]
            crate::units::player_split_more::EE_UNITS_PLAYER_X_TOWN_NEW => {
                let w = world_fields_mut();
                (*w).mTownIDCounter = (*w).mTownIDCounter.wrapping_add(1);
                return Some(crate::cp::town_game::new_town(pv as u64, (*w).mTownIDCounter) as i64);
            }
            #[cfg(not(test))]
            crate::units::player_split_more::EE_UNITS_PLAYER_X_TOWN_DELETE => {
                crate::cp::town_game::delete_town(a0 as u64);
                return Some(0);
            }
            crate::units::player_areas::EE_UNITS_PLAYER_TOWN_CONTAINS => {
                let (x, y) = (io.i[1] as i32, io.i[2] as i32);
                let area = &*(a0 as usize as *const crate::astar::area::EeAStarAreaRecord);
                let point = crate::astar::hull::EeHullPoint::new(x as _, y as _);
                return Some(i64::from(
                    crate::astar::area_ops::ee_astar_area_hull_contains(area, point)
                        && ee_base::sparse::ee_sparse_contains(crate::astar::objects::area_tiles_ptr(a0 as u64), x, y),
                ));
            }
            #[cfg(not(test))]
            crate::units::player_split_more::EE_UNITS_PLAYER_X_HERD_DELETE => {
                crate::cp::herd_game::delete_herd(a0 as u64);
                return Some(0);
            }
            #[cfg(not(test))]
            crate::units::player_areas::EE_UNITS_PLAYER_AREA_TILES => {
                let tiles = crate::astar::objects::area_tiles_ptr(io.i[1] as u64);
                return Some(ee_base::sparse::ee_sparse_size(tiles) as i32 as i64);
            }
            #[cfg(not(test))]
            crate::units::player_areas::EE_UNITS_PLAYER_HERD_ANIMAL => {
                return Some(i64::from(crate::cp::herd_world::ee_cp_is_animal_on_map(a0 as u64)));
            }
            EE_UNITS_PLAYER_X_HERD_REMOVE_UNIT => {
                crate::cp::herd_game::remove_unit(a0 as u64, io.i[1] as u64);
                return Some(0);
            }
            EE_UNITS_PLAYER_X_TOWN_MERGE => {
                let (t, ar, f) = town_parts(a0 as u64);
                let other = io.i[1] as u64;
                crate::cp::town_game::ee_cp_town_merge(t, ar, f, other, &*town(other));
                return Some(0);
            }
            EE_UNITS_PLAYER_X_TOWN_REFRESH_PATROL => {
                let (t, ar, f) = town_parts(a0 as u64);
                crate::cp::town_game::ee_cp_town_refresh_patrol_group(t, ar, f);
                return Some(0);
            }
            // a town's patrol group; the world table's rows
            EE_UNITS_PLAYER_X_TOWN_PATROL_OF => {
                return Some((*town(a0 as u64)).mPatrolGroup.map_or(0, crate::ids::PatrolGroupId::to_raw) as i64)
            }
            EE_UNITS_PLAYER_X_POINTS_MAX => return Some(world_long(W::kWorldUnitImprovementPointsMax as i64)),
            EE_UNITS_PLAYER_X_WONDER_HIT_POINT_BONUS => {
                io.f[0] = world_float(W::kWorldWonderHitPointBonus as i64);
                return Some(0);
            }
            EE_UNITS_PLAYER_X_IMPROVEMENT_TIME1 | EE_UNITS_PLAYER_X_IMPROVEMENT_TIME2 => {
                // `(long)` of GetLongValue(2)(EEWorldImprovementTime(a[0]))
                let row = W::kWorldImprovementTimeAreaEffect as i64 + a0 as i32 as i64;
                let v =
                    if op == EE_UNITS_PLAYER_X_IMPROVEMENT_TIME1 { world_long(row) as u32 } else { world_long2(row) };
                return Some(v as i32 as i64);
            }
            _ => {}
        }
        {
            use crate::tech::nodes::{EeTechNodeOp, EeTechTreeOp};
            use crate::tech::tree_objects as to;
            use crate::units::player::{
                EE_UNITS_PLAYER_NODE, EE_UNITS_PLAYER_NODE_AVAILABLE, EE_UNITS_PLAYER_NODE_UNIT_CLASS,
            };
            use crate::units::player_units::{
                EE_UNITS_PLAYER_CITIZEN_CONTAINS, EE_UNITS_PLAYER_RESEARCH, EE_UNITS_PLAYER_SET_NODE_AVAILABLE,
                EE_UNITS_PLAYER_TECH_OBSOLETE, EE_UNITS_PLAYER_UNIT_NODE,
            };
            let a = io.i;
            let tree = to::tree_raw((*objects(p)).mTechnologies);
            let get = |id: i64| to::tree_get(tree, id as i32);
            // a node statement's node (the callers pass a live one)
            let node = |h: i64| to::from_handle(h).expect("a live tech node");
            match op {
                EE_UNITS_PLAYER_NODE | EE_UNITS_PLAYER_X_NODE => return Some(to::handle(get(a[0]))),
                EE_UNITS_PLAYER_NODE_AVAILABLE => {
                    return Some(to::walk_node(node(a[0]), EeTechNodeOp::IsAvailable, 0, false, 0) as i64)
                }
                EE_UNITS_PLAYER_NODE_UNIT_CLASS => return Some(to::unit_class(node(a[0]), a[1] as usize) as i64),
                EE_UNITS_PLAYER_SET_NODE_AVAILABLE => {
                    to::walk_tree(tree, EeTechTreeOp::SetNodeAvailable, a[0] as i32, i32::from(a[1] != 0), 0);
                    return Some(0);
                }
                EE_UNITS_PLAYER_RESEARCH => {
                    to::walk_tree(tree, EeTechTreeOp::Research, a[0] as i32, 0, 0);
                    return Some(0);
                }
                EE_UNITS_PLAYER_CITIZEN_CONTAINS => {
                    let citizen =
                        get(crate::tech_tree_ids::EETechTreeTechID::kTechCitizen as i64).expect("the citizen");
                    let contains = to::with_node_data(citizen, |d| d.contains_class(a[0] as i32));
                    return Some(i64::from(contains.expect("the citizen's data")));
                }
                EE_UNITS_PLAYER_TECH_OBSOLETE => {
                    return Some(i64::from(get(a[0]).is_some_and(to::is_obsolete)));
                }
                EE_UNITS_PLAYER_UNIT_NODE => {
                    let t = crate::world::WorldRead::begin();
                    let u = crate::units::rec::unit_view(&t, a[0] as u64)?;
                    let owner = to::tree_raw((*objects(u.player()?.handle())).mTechnologies);
                    return Some(to::handle(to::tree_get(owner, u.class()?.technology() as i32)));
                }
                _ => {}
            }
        }
        let t = WorldRead::begin();
        let unit = || crate::units::rec::unit_view(&t, a0 as u64);
        let class = || ClassView::of(&t, a0 as u64);
        let stats = || crate::world::StatsView::of(&t, a0 as u64);
        Some(match op {
            EE_UNITS_PLAYER_X_FIRST_UNIT => {
                let other = if a0 != 0 { a0 as u64 } else { p };
                crate::world::PlayerView::of(&t, other)?.first_unit().map_or(0, |u| u.handle() as i64)
            }
            EE_UNITS_PLAYER_X_NEXT_UNIT => unit()?.next().map_or(0, |u| u.handle() as i64),
            EE_UNITS_PLAYER_X_IS_SELF => {
                i64::from(WorldView::global(&t)?.player(a0 as usize).is_some_and(|o| o.handle() == p))
            }
            EE_UNITS_PLAYER_X_TILE_X => unit()?.tile_xy().0,
            EE_UNITS_PLAYER_X_TILE_Y => unit()?.tile_xy().1,
            EE_UNITS_PLAYER_X_RESOURCE => unit()?.resource_amount(),
            EE_UNITS_PLAYER_X_LAND_BUILDING => i64::from(unit()?.class()?.land_building()),
            EE_UNITS_PLAYER_X_UPGRADE_UNIT_TYPE => stats()?.class()?.unit_type() as i64,
            EE_UNITS_PLAYER_X_UP_MAX_HIT_POINTS => stats()?.max_hit_points(),
            EE_UNITS_PLAYER_X_UP_FLIGHT_TIME => stats()?.upgrade().fields.mFlightTime as i64,
            EE_UNITS_PLAYER_X_UP_POWER => stats()?.upgrade().fields.mPower as i64,
            EE_UNITS_PLAYER_X_COMPLEX => unit()?.complex_unit_handle() as i64,
            EE_UNITS_PLAYER_X_CLASS_COUNT => ClassView::count(&t) as i64,
            EE_UNITS_PLAYER_X_CLASS_AT => ClassView::by_index(&t, a0 as usize).map_or(0, |c| c.handle() as i64),
            EE_UNITS_PLAYER_X_CLASS_TECH => class()?.technology(),
            EE_UNITS_PLAYER_X_CLASS_TYPE => class()?.unit_type() as i64,
            EE_UNITS_PLAYER_X_CLASS_AI_KIND => class()?.ai_kind() as i64,
            EE_UNITS_PLAYER_X_CLASS_WEIGHT => class()?.unit_class().fields.mWeight as i64,
            EE_UNITS_PLAYER_X_CLASS_FLIGHT_TIME => class()?.unit_class().fields.mFlightTime as i64,
            // player/tech round 12: were the C++ host's (`ee_plcpp_host`) statements over Rust bodies
            EE_UNITS_PLAYER_X_CLASS_IMPROVEMENTS => class()?.links().mImprovements.raw() as i64,
            EE_UNITS_PLAYER_X_UP_CAN_UPGRADE => {
                let class = &stats()?.class()?.unit_class().fields;
                i64::from(crate::units::improve::ee_units_improve_can_upgrade_class(class, io.i[1] as i32))
            }
            EE_UNITS_PLAYER_X_UP_COST => crate::units::improve::ee_units_improve_cost(io.i[1] as i32 as i32) as i64,
            crate::units::player_units::EE_UNITS_PLAYER_PRODUCE => {
                let u = unit()?;
                let class = u.class()?.handle() as usize as *mut c_void;
                let made = ClassView::by_index(&t, io.i[1] as usize).map_or(0, |c| c.handle()) as usize as *mut c_void;
                let complex = u.complex_unit_handle() as usize as *mut c_void;
                i64::from(crate::units::uc_produce::game::ee_units_uc_produce(class, complex, made, false))
            }
            _ => return None,
        })
    }
}

/// The answer of tick operation `op` (`EEPlayerTickOperation`'s) of player `p` that is a call of another Rust body
/// or a read of the player's units or tech tree (None: the C++ does it).
///
/// # Safety
/// As [`body`]; `io` the operation's operands (`io.i` a unit of the player, 0 for none).
pub fn tick(op: i32, p: u64, index: u32, io: &mut crate::units::player_save::EeUnitsPlayerSaveIo) -> Option<i32> {
    use crate::units::player_rest::{game::ee_units_player_rest, EE_UNITS_PLAYER_REST_UPDATE_AIR_TRAFFIC};
    use crate::units::player_tick::*;
    use crate::world::{PlayerView, WorldRead};
    if !crate::world::game_hooks::is_installed() {
        return None;
    }
    let pv = p as *mut c_void;
    match op {
        EE_UNITS_PLAYER_TICK_X_VALIDATE_GROUPS => crate::units::group_host::ee_units_groups_player(pv, 4),
        EE_UNITS_PLAYER_TICK_X_EVENTS => {
            // `mEvents.TickEvents(gPhysics->mTickTime)`
            let elapsed = {
                let t = WorldRead::begin();
                crate::world::WorldView::global(&t)?.physics()?.get().mTickTime
            };
            let what = crate::units::player_events::EE_UNITS_EVENTS_TICK;
            crate::units::player_events::player_call(p, p, what, elapsed)?
        }
        // the queued improvements' apply and advance, a unit's hit points, whether the viewed units are only the
        // player's (were EEPlayerTickOperation's cases, player/tech round 10)
        EE_UNITS_PLAYER_TICK_QUEUED_APPLY | EE_UNITS_PLAYER_TICK_QUEUED_ADVANCE => {
            use crate::units::player_econ::{
                game::ee_units_player_econ, EE_UNITS_ECON_ADVANCE_IMPROVEMENT, EE_UNITS_ECON_APPLY_IMPROVEMENT,
            };
            let refs = crate::units::player::refs_of(p)?;
            let null = std::ptr::null_mut();
            return Some(if op == EE_UNITS_PLAYER_TICK_QUEUED_APPLY {
                let (a, b) = (io.i as i32 as i64, index as i32 as i64);
                ee_units_player_econ(&refs, EE_UNITS_ECON_APPLY_IMPROVEMENT, null, a, b, 0, 0, 0, 0.0, null);
                0
            } else {
                let a = io.i as u32 as i32 as i64;
                i32::from(
                    ee_units_player_econ(&refs, EE_UNITS_ECON_ADVANCE_IMPROVEMENT, null, a, 0, 0, 0, 0, 0.0, null) != 0,
                )
            });
        }
        EE_UNITS_PLAYER_TICK_UNIT_SET_HIT_POINTS => {
            let what = crate::units::eu_body::EE_UNITS_EU_DO_SET_HIT_POINTS;
            let unit = io.i as usize as *mut c_void;
            crate::units::eu_body::game::ee_units_eu_body(what, unit, index as i32 as i32 as i64, 0, 0);
        }
        EE_UNITS_PLAYER_TICK_X_VIEWED_ALONE | EE_UNITS_PLAYER_TICK_X_SELECTED_VIEWED_ALONE => {
            let unit = crate::units::player::with_player(p, |pl| {
                if op == EE_UNITS_PLAYER_TICK_X_VIEWED_ALONE {
                    pl.objects.mViewedUnit.raw() as u64
                } else {
                    pl.objects.mSelectedViewedUnit.raw() as u64
                }
            })?;
            return Some(i32::from(unit != 0 && crate::units::cu_fwd_view::reference_count(unit) == 1));
        }
        EE_UNITS_PLAYER_TICK_X_UNVIEW => {
            crate::units::group_host::selection_call(p, 0, (0, 0), &[], (true, false));
        }
        EE_UNITS_PLAYER_TICK_X_SELECTED_UNVIEW => {
            game::ee_units_player_body(pv, EE_UNITS_PLAYER_DO_SET_SELECTED_VIEWED, 0, 0, 0, 0.0);
        }
        EE_UNITS_PLAYER_TICK_X_AIR => {
            ee_units_player_rest(pv, EE_UNITS_PLAYER_REST_UPDATE_AIR_TRAFFIC, 0, 0, 0);
        }
        // herd `index`'s due time and activity, its update, its state
        EE_UNITS_PLAYER_TICK_HERD_DUE | EE_UNITS_PLAYER_TICK_HERD_UPDATE | EE_UNITS_PLAYER_TICK_HERD_STATE => {
            let h = crate::units::player_lists::with_lists_mut(p, |lists| {
                crate::units::player_lists::ee_units_lists_at(
                    lists,
                    crate::units::player_lists::EE_UNITS_LISTS_HERDS,
                    index as usize,
                )
            });
            match op {
                EE_UNITS_PLAYER_TICK_HERD_DUE => {
                    let (due, active) = crate::astar::objects::with_herd_fields(h, |f| {
                        (f.mNextUpdateTime as i64, u8::from(f.mIsActive))
                    })
                    .unwrap_or((0, 0));
                    io.i = due;
                    io.b = active;
                }
                EE_UNITS_PLAYER_TICK_HERD_UPDATE => crate::cp::herd_game::update(h, io.i as u32),
                _ => {
                    return Some(crate::astar::objects::with_herd_fields(h, |f| f.mState as i32).unwrap_or(0));
                }
            }
        }
        // the wonders' heal: unit io.i's type in the healed units' set; the world table's
        EE_UNITS_PLAYER_TICK_X_HEALED => {
            let set = crate::units::player::with_player(p, |pl| pl.objects.mHealedUnitSet.raw() as u64)?;
            let t = WorldRead::begin();
            let unit_type = crate::units::rec::unit_view(&t, io.i as u64)?.class()?.unit_type();
            return Some(i32::from(crate::app::unit_sets::contains_handle(set, unit_type as u32)));
        }
        EE_UNITS_PLAYER_TICK_X_HEAL_AMOUNT => io.i = world_long(W::kWorldWonderHealAmount as i64),
        EE_UNITS_PLAYER_TICK_X_HEAL_STEP => io.i = world_long(W::kWorldWonderHealEpochStep as i64),
        EE_UNITS_PLAYER_TICK_X_HEAL_FACTOR => io.f = world_float(W::kWorldWonderHealEpochFactor as i64),
        // gPhysics->GetTickTime()
        EE_UNITS_PLAYER_TICK_TICK_TIME => {
            let t = WorldRead::begin();
            io.f = crate::world::WorldView::global(&t)?.physics()?.get().mTickTime;
        }
        EE_UNITS_PLAYER_TICK_GAME_TIME | EE_UNITS_PLAYER_TICK_TICK_MS => {
            let t = WorldRead::begin();
            let w = crate::world::WorldView::global(&t)?;
            io.i = if op == EE_UNITS_PLAYER_TICK_GAME_TIME { w.game_time() } else { w.tick_ms() };
        }
        EE_UNITS_PLAYER_TICK_X_EPOCH | EE_UNITS_PLAYER_TICK_X_NEXT_UNIT => {
            let t = WorldRead::begin();
            let me = PlayerView::of(&t, p)?;
            io.i = if op == EE_UNITS_PLAYER_TICK_X_EPOCH {
                me.tech_tree()?.current_epoch()
            } else if io.i == 0 {
                me.first_unit().map_or(0, |u| u.handle() as i64)
            } else {
                crate::units::rec::unit_view(&t, io.i as u64)?.next().map_or(0, |u| u.handle() as i64)
            };
        }
        _ => return None,
    }
    Some(0)
}

/// The answer of save operation `op` (`EEPlayerSaveOperation`'s) of player `p` that is a call of another Rust export
/// or a read of the player or the unit classes (None: the C++ does it).
///
/// # Safety
/// As [`body`]; `io` the operation's operands.
pub fn save(
    op: i32,
    p: u64,
    index: u32,
    io: &mut crate::units::player_save::EeUnitsPlayerSaveIo,
    file: crate::units::player_save::SaveFile,
) -> Option<i32> {
    use crate::units::player_save::{EE_UNITS_PLAYER_SAVE_STORE_PLAYER_TABLE, EE_UNITS_PLAYER_SAVE_TECH_PRESENT};
    use crate::units::player_save_split::*;
    use crate::world::{ClassView, WorldRead};
    if !crate::world::game_hooks::is_installed() {
        return None;
    }
    // a unit's save or load (LoadUnit, SaveUnit: no player): the class table's and the unit's reads
    if matches!(
        op,
        EE_UNITS_PLAYER_SAVE_X_CLASS_THERE
            | EE_UNITS_PLAYER_SAVE_X_CLASS_TYPE
            | EE_UNITS_PLAYER_SAVE_X_CLASS_COMPLEX
            | EE_UNITS_PLAYER_SAVE_X_UNIT_QUEUED_DELETE
    ) {
        return crate::units::rec::with_read(|t| {
            let class = ClassView::by_index(t, io.i as u64 as usize);
            Some(match op {
                EE_UNITS_PLAYER_SAVE_X_CLASS_THERE => i32::from(class.is_some()),
                EE_UNITS_PLAYER_SAVE_X_CLASS_TYPE => class?.unit_type() as i32,
                EE_UNITS_PLAYER_SAVE_X_CLASS_COMPLEX => class?.unit_class().fields.mIsComplex,
                _ => i32::from(crate::units::rec::unit_view(t, io.i as u64)?.queued_for_delete()),
            })
        });
    }
    if p == 0 {
        return None;
    }
    match op {
        EE_UNITS_PLAYER_SAVE_STORE_PLAYER_TABLE => crate::units::us_fill::game::ee_units_store_player_table(p),
        EE_UNITS_PLAYER_SAVE_X_TECH_NULL => {
            crate::units::player::with_player_mut(p, |pl| {
                pl.objects.mTechnologies = None;
            });
        }
        EE_UNITS_PLAYER_SAVE_X_TECH_INDEX | EE_UNITS_PLAYER_SAVE_X_TECH_PLAYER => {
            // SetPlayerIndex(mPlayerID), SetPlayer(this) (its index too)
            let tree_h = crate::units::player::with_player(p, |pl| {
                crate::tech::tree_objects::tree_raw(pl.objects.mTechnologies) as u64
            })?;
            let id = {
                let w = crate::world::WorldRead::begin();
                crate::world::PlayerView::of(&w, p)?.id() as i32
            };
            crate::tech::tree_objects::with_tree_mut(tree_h as usize, |t| {
                if op == EE_UNITS_PLAYER_SAVE_X_TECH_PLAYER {
                    t.mPlayer = crate::units::player_objects::HumanPlayerHandle::from_ptr(ptr(p));
                }
                t.mPlayerIndex = id;
            });
        }
        // the player's tree made, copied from gTechTree, loaded, saved and freed (ee_game's bodies)
        EE_UNITS_PLAYER_SAVE_X_TECH_NEW
        | EE_UNITS_PLAYER_SAVE_X_TECH_COPY
        | EE_UNITS_PLAYER_SAVE_X_TECH_DELETE
        | EE_UNITS_PLAYER_SAVE_X_TECH_LOAD
        | EE_UNITS_PLAYER_SAVE_X_TECH_SAVE => {
            let tb = crate::tech::tree_objects::tree_bodies()?;
            match op {
                EE_UNITS_PLAYER_SAVE_X_TECH_NEW => {
                    let new_tree = (tb.new)();
                    crate::units::player::with_player_mut(p, |pl| {
                        // the new tree's id crosses the bodies' integer answer (`to_raw`)
                        pl.objects.mTechnologies = crate::ids::TechTreeId::from_raw(new_tree as u64);
                    });
                }
                _ => {
                    let tree = crate::units::player::with_player(p, |pl| {
                        crate::tech::tree_objects::tree_raw(pl.objects.mTechnologies)
                    })?;
                    match op {
                        EE_UNITS_PLAYER_SAVE_X_TECH_COPY => (tb.copy_global)(tree),
                        EE_UNITS_PLAYER_SAVE_X_TECH_DELETE => (tb.delete)(tree),
                        _ => {
                            let load = op == EE_UNITS_PLAYER_SAVE_X_TECH_LOAD;
                            let (major, minor) = (file.major as u32, file.minor as u32);
                            return Some((tb.file)(tree, file.file, load, major, minor) as i32);
                        }
                    }
                }
            }
        }
        EE_UNITS_PLAYER_SAVE_TECH_PRESENT => {
            return Some(i32::from(
                crate::units::player::with_player(p, |pl| pl.objects.mTechnologies.is_some()).unwrap_or(false),
            ));
        }
        EE_UNITS_PLAYER_SAVE_X_PATROL_NEW => io.i = crate::units::patrol_group::ee_units_pg_new() as i64,
        EE_UNITS_PLAYER_SAVE_X_PATROL_RELEASE => crate::units::patrol_group::game_dereference(io.i as u64),
        EE_UNITS_PLAYER_SAVE_X_CLASS_COUNT | EE_UNITS_PLAYER_SAVE_X_CLASS_PRESENT => {
            let t = WorldRead::begin();
            return Some(if op == EE_UNITS_PLAYER_SAVE_X_CLASS_COUNT {
                ClassView::count(&t) as i32
            } else {
                i32::from(ClassView::by_index(&t, index as usize).is_some())
            });
        }
        _ => return None,
    }
    Some(0)
}
