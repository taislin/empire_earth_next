//! Scenario editor access to player, AI and tech tree records.

#![cfg_attr(test, allow(dead_code))]
#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::screens::editor_players::EE_SCREENS_SEPL_OP_EPOCH_RANGE;
use crate::screens::editor_seax::{
    EE_SCREENS_SEAX_PLAYER_OBSERVER, EE_SCREENS_SEAX_PLAYER_START_EPOCH, EE_SCREENS_SEAX_RTS_UNIT_PLAYER_ID,
};
use crate::screens::editor_sepl::{
    EE_SCREENS_SEPX_AI_GET, EE_SCREENS_SEPX_AI_SET, EE_SCREENS_SEPX_CITIZENS, EE_SCREENS_SEPX_CURRENT_EPOCH,
    EE_SCREENS_SEPX_END_EPOCH, EE_SCREENS_SEPX_LOS, EE_SCREENS_SEPX_START_EPOCH,
};
use crate::tech_tree::objects as to;
use ee_sim::cp::fields::EeCpFields;
use ee_sim::tech::nodes::{EeTechTreeFields, EeTechTreeOp};
use ee_sim::world::player_fields::{with_computer_fields_mut, with_player_fields};

/// Runs `f` on `player->GetTechTree()`'s record.
fn with_player_tree<R>(player: usize, f: impl FnOnce(&EeTechTreeFields) -> R) -> R {
    to::with_tree(to::player_tree(player as _), f)
}

/// Computer player `c`'s flag k of the editor's AI page (`EE_SCREENS_SEPX_AI_GET + k`).
fn ai_flag(c: &mut EeCpFields, k: u32) -> Option<&mut bool> {
    Some(match k {
        0 => &mut c.mActive,
        1 => &mut c.mIsCheating,
        2 => &mut c.mCanAttack,
        3 => &mut c.mCanDefend,
        4 => &mut c.mCanBuild,
        5 => &mut c.mCanExplore,
        6 => &mut c.mIgnoreOthers,
        7 => &mut c.mCanGather,
        _ => return None,
    })
}

/// The players' statement `op` of `ee_screenscpp_sepx` (player `i0`).
pub(crate) fn sepx(op: u32, i: &[i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    let player = || to::world_player(i64::from(i[0])) as usize;
    Some(match op {
        EE_SCREENS_SEPX_CURRENT_EPOCH => with_player_tree(player(), |t| t.mCurrentEpoch as i32),
        EE_SCREENS_SEPX_END_EPOCH => with_player_tree(player(), |t| t.mEndEpoch as i32),
        EE_SCREENS_SEPX_START_EPOCH => with_player_tree(player(), |t| t.mStartEpoch as i32),
        EE_SCREENS_SEPX_LOS => with_player_fields(player() as u64, |_, saved| i32::from(saved.mSharedLOS))?,
        EE_SCREENS_SEPX_CITIZENS => {
            f[0] = with_computer_fields_mut(player() as u64, |c| c.mCitizenPercentage)?;
            0
        }
        _ if (EE_SCREENS_SEPX_AI_GET..EE_SCREENS_SEPX_AI_GET + 8).contains(&op) => {
            with_computer_fields_mut(player() as u64, |c| {
                ai_flag(c, op - EE_SCREENS_SEPX_AI_GET).map(|flag| i32::from(*flag))
            })??
        }
        // SetActive (k = 0) also notifies the unit manager and stays with its own handler.
        _ if (EE_SCREENS_SEPX_AI_SET + 1..EE_SCREENS_SEPX_AI_SET + 8).contains(&op) => {
            with_computer_fields_mut(player() as u64, |c| {
                let flag = ai_flag(c, op - EE_SCREENS_SEPX_AI_SET)?;
                *flag = i[3] != 0;
                Some(i32::from(*flag))
            })??
        }
        _ => return None,
    })
}

/// The players' statement `op` of `ee_screenscpp_sepl`: player i0's epoch range reset to i1..i2.
pub(crate) fn sepl(op: u32, i: &[i32; 4]) -> Option<i32> {
    (op == EE_SCREENS_SEPL_OP_EPOCH_RANGE).then(|| {
        let player = to::world_player(i64::from(i[0]));
        to::tree_walk(to::player_tree(player), EeTechTreeOp::ResetEpochRange, i[1], i[2]);
        0
    })
}

/// The actions' statement `op` of `ee_screenscpp_seax` (`p` the player).
pub(crate) fn seax(op: u32, p: usize) -> Option<isize> {
    Some(match op {
        EE_SCREENS_SEAX_PLAYER_START_EPOCH => with_player_tree(p, |t| t.mStartEpoch as i32 as isize),
        EE_SCREENS_SEAX_PLAYER_OBSERVER => with_player_fields(p as u64, |rts, _| isize::from(rts.mObserverMode))?,
        // unit p's player's id
        EE_SCREENS_SEAX_RTS_UNIT_PLAYER_ID => {
            // SAFETY: the editor holds the world; p the live unit
            let t = crate::gamecpp::records::world_read();
            let player = crate::gamecpp::records::arena_unit_view(&t, p as u64).and_then(|u| u.player())?;
            player.id() as i32 as isize
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_flags_are_independent_and_follow_the_ai_page_order() {
        let mut ai = EeCpFields::default();
        for k in 0..8 {
            *ai_flag(&mut ai, k).unwrap() = true;
            let values = [
                ai.mActive,
                ai.mIsCheating,
                ai.mCanAttack,
                ai.mCanDefend,
                ai.mCanBuild,
                ai.mCanExplore,
                ai.mIgnoreOthers,
                ai.mCanGather,
            ];
            assert_eq!(values, std::array::from_fn(|i| i == k as usize));
            *ai_flag(&mut ai, k).unwrap() = false;
        }
        assert!(ai_flag(&mut ai, 8).is_none());
    }

    #[test]
    fn missing_player_has_no_observer_or_ai_record() {
        assert_eq!(seax(EE_SCREENS_SEAX_PLAYER_OBSERVER, 0), None);
        assert_eq!(with_computer_fields_mut(0, |_| true), None);
    }
}
