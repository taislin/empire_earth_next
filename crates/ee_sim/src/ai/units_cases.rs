//! The classic_lua units host's operations whose bodies moved to Rust in the AI Thread cluster's round 9 (were
//! EECPNextUnits.cpp's cases with more than one statement): the map's size, a unit's attach, a player's upgrade of a
//! class, a gatherer's target, the selection's start, a command's message under the borrowed slot, the building
//! block test, the affordability of a tech, the garrison fill. What only C++ holds is one `ee_ai_units_host_cpp` case
//! each (EE_AI_UNITS_HOST_* from 141).

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::ffi::{c_void, CStr};

use super::more;
use super::*;
use crate::ai::names_db;
use crate::world::view::{WorldRead, WorldView};

// ---- the C++ host's cases these bodies ask (EECPNextUnits.cpp ee_ai_units_host_cpp)
/// player `a`'s `mUnitClassUpgrades.size()`, its element `b`
pub const EE_AI_UNITS_HOST_UPGRADE_COUNT: i32 = 141;
pub const EE_AI_UNITS_HOST_UPGRADE_AT: i32 = 142;
/// `EEGatherGoalCast(a->GetGoalState())` of unit `a`; the gather goal `a`'s `GetGatherResource()` (an `RTSUnit*`)
pub const EE_AI_UNITS_HOST_GATHER_GOAL: i32 = 143;
pub const EE_AI_UNITS_HOST_GATHER_RESOURCE: i32 = 144;
/// the player's `mActiveGroup`'s `Clear()`
pub const EE_AI_UNITS_HOST_GROUP_CLEAR: i32 = 146;
/// the message record `out` of type `a` built and run as the human's, from the slot `b` (0: as it is)
pub const EE_AI_UNITS_HOST_EXEC_RUN: i32 = 147;
/// the player's `mSlot`; `mSlot = a`; `gWorld.GetPlayerBySlot(a) == me`
pub const EE_AI_UNITS_HOST_SLOT_IS_ME: i32 = 150;
/// the player's `mTechnologies->Get(a)`; `CanAfford(a, 0x20, 1)`
pub const EE_AI_UNITS_HOST_NODE_OF: i32 = 151;
pub const EE_AI_UNITS_HOST_CAN_AFFORD: i32 = 152;
/// unit `a`'s `AddGarrison(b, c)`
pub const EE_AI_UNITS_HOST_ADD_GARRISON: i32 = 153;
/// the tech node `a`'s `mData != NULL`; its `mData->mCosts[kResourceFood + b]`
pub const EE_AI_UNITS_HOST_NODE_HAS_DATA: i32 = 154;
pub const EE_AI_UNITS_HOST_NODE_COST_AT: i32 = 155;
/// `gUnitClassTable[a]->mImprovements`; the table `a`'s `GetMaxLevel()`, its `mEntries[b].mCostFactor` (a float into
/// `out`); the player's `GetImprovementLevel(a, b)`; the upgrade `a`'s `mCostScale` (a float into `out`)
pub const EE_AI_UNITS_HOST_CLASS_IMPROVEMENTS: i32 = 156;
pub const EE_AI_UNITS_HOST_IMPROVE_FACTOR: i32 = 158;
pub const EE_AI_UNITS_HOST_IMPROVE_LEVEL: i32 = 159;
pub const EE_AI_UNITS_HOST_COST_SCALE: i32 = 160;

/// The slot id a computer player answers to while its order runs.
const BORROWED_SLOT: i64 = 0xfd;
/// `EE_AI_UNITS_HOST_EXEC`'s modes: 0 on the selection under the borrowed slot (the selection cleared after), 1 as it
/// is, 2 under the borrowed slot unchecked, 3 under it when it names the player (the selection kept)
const MODE_SELECTION: i32 = 0;
const MODE_AS_IS: i32 = 1;
const MODE_BORROWED: i32 = 2;

/// The message types of `EE_AI_UNITS_MSG_*` (ee/EEMessageID.h kMessage*: path to, attack unit, attack ground,
/// gather, build, repair, load garrison, load transport, unload, research, behaviour, stop, explore, kill, heal,
/// rally, remove tech, formation, pack, drop off, replant, smart farmers, cast, patrol point, lock, build wall,
/// improve, hack a new unit, build gate, exchange).
pub const MESSAGE_TYPES: [u8; 31] = [
    0x00, 0x4d, 0x4c, 0x9f, 0x51, 0x56, 0x57, 0x7b, 0x67, 0x68, 0x52, 0x9e, 0x8a, 0x79, 0x5c, 0x92, 0x66, 0x53, 0x78,
    0xab, 0x61, 0x81, 0x8f, 0x75, 0x72, 0x8c, 0x59, 0x77, 0x6b, 0x86, 0xae,
];

use super::cpp_call as cpp;

/// The operations whose bodies are Rust (None: the others').
///
/// # Safety
/// As `ee_ai_units_host`.
pub(super) unsafe fn op(op: i32, me: *mut c_void, a: i64, b: i64, c: i64, out: *mut c_void) -> Option<i64> {
    let null = std::ptr::null_mut();
    Some(match op {
        EE_AI_UNITS_HOST_MAP_SIZE => {
            // `gMapWidth | gMapHeight << 32` (the continent manager's record holds them), 0 without a map
            let t = WorldRead::begin();
            let has_map = WorldView::global(&t).is_some_and(|w| w.map().is_some());
            let (w, h) = match crate::astar::world_view::cm() {
                Some(r) if has_map => (r.width as i32, r.height as i32),
                _ => (0, 0),
            };
            pack(w, h)
        }
        EE_AI_UNITS_HOST_CLASS_BY_NAME => {
            names_db::class_by_name(CStr::from_ptr(std::ptr::with_exposed_provenance(a as usize)).to_bytes())
        }
        EE_AI_UNITS_HOST_TECH_BY_NAME => {
            names_db::tech_by_name(CStr::from_ptr(std::ptr::with_exposed_provenance(a as usize)).to_bytes())
        }
        EE_AI_UNITS_HOST_CLASS_NAME => {
            name_into(&mut *out.cast::<[u8; 1024]>(), &names_db::class_name(i64::from(a as i32)))
        }
        more::EE_AI_UNITS_HOST_TECH_NAME => {
            name_into(&mut *out.cast::<[u8; 1024]>(), &names_db::tech_name(i64::from(a as i32)))
        }
        // the gather safety (ee_ai next_game.rs)
        #[cfg(not(test))]
        EE_AI_UNITS_HOST_ASSIGNED => i64::from(crate::ai::next_game::next_assigned(me, a as u64)),
        #[cfg(not(test))]
        EE_AI_UNITS_HOST_HAS_ROOM => i64::from(crate::ai::next_game::next_has_room(me, a as u64)),
        #[cfg(not(test))]
        more::EE_AI_UNITS_HOST_SITE_BLOCKED => i64::from(crate::ai::next_game::next_site_blocked(me, a as u64).0),
        #[cfg(not(test))]
        more::EE_AI_UNITS_HOST_BUILD_UNSAFE => {
            i64::from(crate::ai::next_game::next_build_unsafe(me, a as i32, b as i32))
        }
        #[cfg(not(test))]
        more::EE_AI_UNITS_HOST_SITE_THREAT => {
            i64::from(crate::ai::next_game::next_site_threat(me, a as i32, b as i32, false).0)
        }
        more::EE_AI_UNITS_HOST_IMPROVE_COST => {
            i64::from(improve_cost(me, a as i32, b as i32, &mut *out.cast::<more::EeAiUnitsImproveCost>()))
        }
        EE_AI_UNITS_HOST_ATTACH => {
            // `mIsDetachedFromAI` cleared when set
            crate::ai::ai_world_mut(|w| {
                let Some(id) = crate::ai::unit_id_in(w, a as u64) else { return };
                if let Some(u) = w.units_mut().get_mut(id) {
                    if u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT
                        && u.complex.mIsDetachedFromAI
                    {
                        u.complex.mIsDetachedFromAI = false;
                    }
                }
            });
            0
        }
        EE_AI_UNITS_HOST_UPGRADE => {
            if b < 0 || b >= cpp(EE_AI_UNITS_HOST_UPGRADE_COUNT, me, a, 0, 0, null) {
                0
            } else {
                cpp(EE_AI_UNITS_HOST_UPGRADE_AT, me, a, b, 0, null)
            }
        }
        EE_AI_UNITS_HOST_GATHER_TARGET => {
            // the gather goal's resource, when it is valid: its id
            let goal = cpp(EE_AI_UNITS_HOST_GATHER_GOAL, me, a, 0, 0, null);
            let resource = if goal != 0 { cpp(EE_AI_UNITS_HOST_GATHER_RESOURCE, me, goal, 0, 0, null) } else { 0 };
            if resource == 0 {
                return Some(0);
            }
            crate::ai::ai_world(|w| {
                crate::ai::unit_id_in(w, resource as u64)
                    .and_then(|id| w.units().get(id))
                    .filter(|u| u.rts.mIsValid)
                    .map_or(0, |u| i64::from(u.rts.mUnitID))
            })
        }
        EE_AI_UNITS_HOST_SELECT_BEGIN => {
            // `mActiveGroup == NULL` (`me` the computer player, its `EEPlayer` base at offset 0)
            let no_group = crate::ai::ai_world(|w| {
                w.player_id_of_addr(me as usize)
                    .and_then(|pid| w.player(pid))
                    .is_none_or(|p| p.objects.mActiveGroup.is_null())
            });
            if no_group {
                0
            } else {
                cpp(EE_AI_UNITS_HOST_GROUP_CLEAR, me, 0, 0, 0, null);
                1
            }
        }
        EE_AI_UNITS_HOST_EXEC => {
            exec(me, &*out.cast::<EeAiUnitsMessage>(), out);
            0
        }
        EE_AI_UNITS_HOST_BLOCK_TAKES => {
            // a building of type `a` and size `*out` with its margin at (b, c)
            let size = *out.cast::<i32>();
            let me64 = me as usize as u64;
            let x = (b as i32 as i32).wrapping_sub(1);
            let y = (c as i32 as i32).wrapping_sub(1);
            let span = size.wrapping_add(2);
            i64::from(crate::units::uu_ffi::ee_units_uu_block_takes(me64, a as i32 as i32, x, y, span, span, 0) != 0)
        }
        EE_AI_UNITS_HOST_NODE_AFFORD => {
            let node = cpp(EE_AI_UNITS_HOST_NODE_OF, me, a, 0, 0, null);
            if node == 0 {
                -1
            } else {
                cpp(EE_AI_UNITS_HOST_CAN_AFFORD, me, node, 0, 0, null)
            }
        }
        more::EE_AI_UNITS_HOST_GARRISON_FILL => {
            // `AddGarrison(mGarrisonCount + b, mGarrisonPopulation)`
            let Some((cur, pop)) = crate::ai::ai_world(|w| {
                crate::ai::unit_id_in(w, a as u64)
                    .and_then(|id| w.units().get(id))
                    .filter(|u| u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)
                    .map(|u| (u.complex.mGarrisonCount as i32, u.complex.mGarrisonPopulation as i64))
            }) else {
                return Some(0);
            };
            let count = cur.wrapping_add(b as i32);
            cpp(EE_AI_UNITS_HOST_ADD_GARRISON, me, a, count as i64, pop, null)
        }
        _ => return None,
    })
}

/// The next level's cost of class `ty`'s improvement `imp`, as the improve verb pays it (ai.improve_cost): false for
/// no class, no tech tree, no available node now or no such improvement.
fn improve_cost(me: *mut c_void, ty: i32, imp: i32, out: &mut more::EeAiUnitsImproveCost) -> bool {
    let null = std::ptr::null_mut();
    let Some(technology) = crate::ai::ai_world_read(|t| {
        if ty < 0 {
            None
        } else {
            crate::world::ClassView::by_index(t, ty as usize).map(|c| c.technology())
        }
    }) else {
        return false;
    };
    if cpp(EE_AI_UNITS_HOST_HAS_TREE, me, 0, 0, 0, null) == 0 {
        return false;
    }
    let node = cpp(EE_AI_UNITS_HOST_NODE_OF, me, technology, 0, 0, null);
    if node == 0
        || cpp(EE_AI_UNITS_HOST_NODE_HAS_DATA, me, node, 0, 0, null) == 0
        || cpp(more::EE_AI_UNITS_HOST_NODE_AVAILABLE, me, node, 0, 0, null) == 0
        || cpp(more::EE_AI_UNITS_HOST_NODE_OBSOLETE, me, node, 0, 0, null) != 0
    {
        return false;
    }
    let table = cpp(EE_AI_UNITS_HOST_CLASS_IMPROVEMENTS, me, ty as i64, 0, 0, null);
    if !(0..16).contains(&imp) || table == 0 {
        return false;
    }
    let upgrade = cpp(EE_AI_UNITS_HOST_UPGRADE_AT, me, me as usize as i64, ty as i64, 0, null);
    out.level = cpp(EE_AI_UNITS_HOST_IMPROVE_LEVEL, me, ty as i64, imp as i64, 0, null) as i32;
    // SAFETY: the class's live improvement table (an EeDataUpgradeFields)
    out.max = unsafe {
        (*std::ptr::with_exposed_provenance::<ee_data::tables::EeDataUpgradeFields>(table as usize)).mMaxLevel
    } as i32;
    let mut cost_factor = 0.0f32;
    cpp(EE_AI_UNITS_HOST_IMPROVE_FACTOR, me, table, imp as i64, 0, std::ptr::from_mut(&mut cost_factor).cast());
    let factor = cost_factor * out.level as f32;
    let mut scale = 0.0f32;
    cpp(EE_AI_UNITS_HOST_COST_SCALE, me, upgrade, 0, 0, std::ptr::from_mut(&mut scale).cast());
    for i in 0..5 {
        let base = cpp(EE_AI_UNITS_HOST_NODE_COST_AT, me, node, i, 0, null) as i32;
        let value = ee_base::math::um::lrintf(base as f32 * scale * factor);
        out.cost[i as usize] = cpp(more::EE_AI_UNITS_HOST_SCALE_COST, me, value as i64, 0, 0, null) as i32;
    }
    true
}

/// A name into the 1024-byte record `out` (at most 1023 bytes, then a NUL) -> its length.
fn name_into(out: &mut [u8; 1024], name: &[u8]) -> i64 {
    let n = name.len().min(1023);
    out[..n].copy_from_slice(&name[..n]);
    out[n] = 0;
    n as i64
}

fn pack(w: i32, h: i32) -> i64 {
    (((h as u32 as u64) << 32) | (w as u32 as u64)) as i64
}

/// A command's message (`EE_AI_UNITS_HOST_EXEC`, the record `out`): run as it is, or under the borrowed slot (the
/// player's own slot put back after; on the selection the selection is cleared after).
fn exec(me: *mut c_void, m: &EeAiUnitsMessage, out: *mut c_void) {
    let kind = i64::from(MESSAGE_TYPES.get(m.message as usize).copied().unwrap_or(0));
    if m.mode == MODE_AS_IS {
        cpp(EE_AI_UNITS_HOST_EXEC_RUN, me, kind, 0, 0, out);
        return;
    }
    let null = std::ptr::null_mut();
    // the computer player's RTSPlayer record (its EEPlayer base at 0)
    let slot = crate::ai::ai_world_mut(|w| {
        let pid = w.player_id_of_addr(me as usize)?;
        let p = w.player_mut(pid)?;
        let prev = p.rts.mSlot;
        p.rts.mSlot = BORROWED_SLOT as u8;
        Some((pid, prev))
    });
    if m.mode == MODE_BORROWED || cpp(EE_AI_UNITS_HOST_SLOT_IS_ME, me, BORROWED_SLOT, 0, 0, null) != 0 {
        cpp(EE_AI_UNITS_HOST_EXEC_RUN, me, kind, BORROWED_SLOT, 0, out);
    }
    if let Some((pid, prev)) = slot {
        crate::ai::ai_world_mut(|w| {
            if let Some(p) = w.player_mut(pid) {
                p.rts.mSlot = prev;
            }
        });
    }
    if m.mode == MODE_SELECTION {
        cpp(EE_AI_UNITS_HOST_GROUP_CLEAR, me, 0, 0, 0, null);
    }
}

#[cfg(test)]
mod tests {
    use super::more;
    use super::*;

    #[test]
    fn message_types_cover_every_message() {
        assert_eq!(MESSAGE_TYPES.len() as i32, more::EE_AI_UNITS_MSG_EXCHANGE + 1);
        assert_eq!(MESSAGE_TYPES[EE_AI_UNITS_MSG_PATH_TO as usize], 0x4d);
        assert_eq!(MESSAGE_TYPES[more::EE_AI_UNITS_MSG_EXCHANGE as usize], 0xae);
        // every message but the empty slot 0 is a game message type (0x41..0xfd)
        assert!(MESSAGE_TYPES[1..].iter().all(|&t| (0x41..=0xfd).contains(&t)));
    }

    #[test]
    fn packs_width_low() {
        assert_eq!(pack(160, 120), (120i64 << 32) | 160);
        assert_eq!(pack(0, 0), 0);
    }
}
