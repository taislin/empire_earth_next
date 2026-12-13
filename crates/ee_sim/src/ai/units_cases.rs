//! AI command dispatch, borrowed player slots, building placement and improvement costs.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::ffi::c_void;

use super::more;
use super::*;

// ---- the C++ host's cases these bodies ask (EECPNextUnits.cpp ee_ai_units_host_cpp)
/// the message record `out` of type `a` built and run as the human's, from the slot `b` (0: as it is)
pub const EE_AI_UNITS_HOST_EXEC_RUN: i32 = 147;
/// the player's `mSlot`; `mSlot = a`; `gWorld.GetPlayerBySlot(a) == me`
pub const EE_AI_UNITS_HOST_SLOT_IS_ME: i32 = 150;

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

/// The next level's cost of class `ty`'s improvement `imp`, as the improve verb pays it (ai.improve_cost): false for
/// no class, no tech tree, no available node now or no such improvement.
pub(super) fn improve_cost(g: &Game<'_>, ty: i32, imp: i32, out: &mut more::EeAiUnitsImproveCost) -> bool {
    let Some(class) = class_at(g, ty) else { return false };
    let table = class.links().mImprovements.raw();
    let Some(node) = tech_ops::player_node(&g.me, class.technology() as i32) else { return false };
    let Some(data) = crate::tech::store::data_fields(node) else { return false };
    if !tech_ops::available(node) || crate::tech::tree_objects::is_obsolete(node) {
        return false;
    }
    if !(0..16).contains(&imp) || table == 0 {
        return false;
    }
    let Some(upg) = ee_data::tables::upgrade_by_addr(table as usize) else {
        return false;
    };
    let upgrade = g.me.player().objects.upgrades.get(ty as usize).copied().unwrap_or(0);
    out.level = crate::units::player::refs_of(g.me_ptr.0).map_or(0, |refs| {
        crate::units::player_econ::game::ee_units_player_econ(
            &refs,
            crate::units::player_econ::EE_UNITS_ECON_IMPROVEMENT_LEVEL,
            std::ptr::null_mut(),
            i64::from(ty),
            i64::from(imp),
            0,
            0,
            0,
            0.0,
            std::ptr::null_mut(),
        ) as i32
    });
    out.max = upg.mMaxLevel as i32;
    let cost_factor = upg.mFactors[imp as usize].mScale;
    let factor = cost_factor * out.level as f32;
    let scale = crate::world::unit_class_upgrade::with_upgrade(upgrade as u64, |u| u.fields.mCostScale).unwrap_or(0.0);
    for i in 0..5 {
        let base = data.mCosts[2 + i];
        let value = ee_base::math::um::lrintf(base as f32 * scale * factor);
        out.cost[i] = more::scale_cost(g, value as i32);
    }
    true
}

pub(super) fn block_takes(me: *mut c_void, unit_type: i32, x: i32, y: i32, size: i32) -> bool {
    let me64 = me as usize as u64;
    let x = x.wrapping_sub(1);
    let y = y.wrapping_sub(1);
    let span = size.wrapping_add(2);
    crate::units::uu_ffi::ee_units_uu_block_takes(me64, unit_type, x, y, span, span, 0) != 0
}

/// A command's message (`EE_AI_UNITS_HOST_EXEC`): run as it is, or under the borrowed slot (the
/// player's own slot put back after; on the selection the selection is cleared after).
pub(super) fn exec(g: &Game<'_>, m: &EeAiUnitsMessage) {
    let me = g.me_ptr.as_ptr();
    let out = std::ptr::from_ref(m).cast_mut().cast();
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
        clear_selection(&g.me);
    }
}

/// Snapshot just the current group before dispatch. Group updates may re-enter the game.
pub(super) fn clear_selection(player: &PlayerView<'_>) -> bool {
    let group = player.player().objects.mActiveGroup;
    if group.is_null() {
        return false;
    }
    crate::units::group_host::ee_units_group_do(group.cast(), 2, std::ptr::null_mut());
    true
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
}
