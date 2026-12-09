//! The scenario editor's tech tree statements answered in Rust (player/tech lane, round 4): the trees are Rust records
//! (ee_sim tech nodes.rs), so a player's current, start and end epochs and the epoch range reset the editor's hosts
//! asked of EESERBUnitTypes.cpp and EESEARust.cpp are read and walked here before the C++ is asked, and the player
//! records' members they asked (the shared line of sight, the observer flag, a unit's player id) read in place. None:
//! the C++ answers.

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
use ee_sim::world::player_fields::{objects_of, rts_of, saved_of};

/// Runs `f` on `player->GetTechTree()`'s record.
fn with_player_tree<R>(player: usize, f: impl FnOnce(&EeTechTreeFields) -> R) -> R {
    to::with_tree(to::player_tree(player as _), f)
}

/// Player i0's computer player's record (`gWorld.mPlayers[i0]->mComputerPlayer`, which the statement's caller holds).
fn computer<'a>(i: &[i32; 4]) -> &'a mut EeCpFields {
    let player = to::world_player(i64::from(i[0])) as u64;
    // SAFETY: the world's live player i0 and its computer player (the C++ statement dereferenced both)
    unsafe { &mut *crate::gamecpp::records::cp_fields((*objects_of(player)).mComputerPlayer.raw()) }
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
        EE_SCREENS_SEPX_LOS => {
            let p = saved_of(to::world_player(i64::from(i[0])) as u64);
            // SAFETY: the world's live player i0 (the C++ statement dereferenced it)
            i32::from(unsafe { (*p).mSharedLOS })
        }
        EE_SCREENS_SEPX_CITIZENS => {
            f[0] = computer(i).mCitizenPercentage;
            0
        }
        // the flags' reads; their writes but `SetActive` (k 0: the C++'s, which tells the unit manager)
        _ if (EE_SCREENS_SEPX_AI_GET..EE_SCREENS_SEPX_AI_GET + 8).contains(&op) => {
            i32::from(*ai_flag(computer(i), op - EE_SCREENS_SEPX_AI_GET)?)
        }
        _ if (EE_SCREENS_SEPX_AI_SET + 1..EE_SCREENS_SEPX_AI_SET + 8).contains(&op) => {
            let flag = ai_flag(computer(i), op - EE_SCREENS_SEPX_AI_SET)?;
            *flag = i[3] != 0;
            i32::from(*flag)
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
        // SAFETY: the live player p (the C++ statement dereferenced it)
        EE_SCREENS_SEAX_PLAYER_OBSERVER => isize::from(unsafe { (*rts_of(p as u64)).mObserverMode }),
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
