//! The scenario hosts' tech tree statements answered in Rust (player/tech lane, round 3): the trees, epochs and
//! nodes are Rust records (ee_sim tech tree_objects.rs), so the reads and writes of their members, the lookups and the
//! walks the event, read and effect-run hosts made in C++ (EEEvent.cpp, EEScenarioHost.cpp, EESMEffect.cpp) are made
//! here before the C++ is asked. None: the C++ answers.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::scenario::event::{
    EE_SCENARIO_EV_IS_LATEST, EE_SCENARIO_EV_NODE_DELAY, EE_SCENARIO_EV_NODE_KIND, EE_SCENARIO_EV_NODE_UNIT_CLASS,
    EE_SCENARIO_EV_RESEARCH_NODE, EE_SCENARIO_EV_TREE_NODE, EE_SCENARIO_EV_TREE_SET_MEDIA, EE_SCENARIO_EV_UPGRADE,
};
use crate::scenario::host::EE_SCENARIO_READ_EPOCH;
use crate::scenario::read_compose::{
    EE_SCENARIO_RX_NODE_AVAILABLE, EE_SCENARIO_RX_NODE_MAKES_UNIT, EE_SCENARIO_RX_NODE_RESEARCHED,
    EE_SCENARIO_RX_NODE_SET_RESEARCHED, EE_SCENARIO_RX_TECH_NODE,
};
use crate::scenario::world_compose::*;
use crate::tech::nodes::{EeTechNodeOp, EeTechTreeFields, EeTechTreeOp};
use crate::tech::tree_objects as to;

/// The event host's statement `op` (EEEvent.cpp; `a` its arguments).
pub fn event(op: u32, a: &[i64; 4]) -> Option<i64> {
    let p = a[0] as usize;
    // SAFETY: live tech tree/node/player handles from the event host on the simulation thread
    unsafe {
        let tree = |t: usize| &mut *core::ptr::with_exposed_provenance_mut::<EeTechTreeFields>(t);
        let node = |n: usize| &mut *to::node(n);
        let data_of = |n: usize| *node(n).mData;
        Some(match op {
            EE_SCENARIO_EV_TREE_NODE => {
                let t = to::player_tree(p);
                to::tree_get(core::ptr::with_exposed_provenance_mut(t), a[1] as i32) as usize as i64
            }
            EE_SCENARIO_EV_UPGRADE => crate::units::player_upgrades::at(p as u64, a[1] as usize) as i64,
            crate::scenario::event::EE_SCENARIO_EV_GET_UPGRADE => {
                crate::units::player_upgrades::at(p as u64, a[1] as i32 as usize) as i64
            }
            EE_SCENARIO_EV_NODE_UNIT_CLASS => data_of(p).mUnitClass as i64,
            EE_SCENARIO_EV_NODE_KIND => data_of(p).mKind as i64,
            EE_SCENARIO_EV_NODE_DELAY => {
                let n = node(p);
                let v = n.mResearchDelay;
                n.mResearchDelay = v.wrapping_add(1);
                v as i64
            }
            EE_SCENARIO_EV_RESEARCH_NODE => to::walk_node(p, EeTechNodeOp::Research, 0, false, 0) as i64,
            EE_SCENARIO_EV_TREE_SET_MEDIA => {
                let t = tree(to::player_tree(p));
                t.mMediaID = a[1] as i32;
                t.mMediaID as i64
            }
            EE_SCENARIO_EV_IS_LATEST => {
                let t = to::player_tree(p);
                let host = crate::world::game_hooks::tech_host()?;
                i64::from(crate::tech::nodes::ee_tech_is_latest_effect(
                    core::ptr::with_exposed_provenance_mut(t),
                    host,
                    core::ptr::with_exposed_provenance_mut(t),
                    a[1] as i32,
                    a[2] as i32,
                    a[3] as i32,
                ))
            }
            _ => return None,
        })
    }
}

/// The host read `op` of player `a` (EEScenarioHost.cpp's `ee_scenariocpp_host_read`).
pub fn read(op: u32, a: i32) -> Option<i64> {
    match op {
        EE_SCENARIO_READ_EPOCH => {
            let p = if (0..17).contains(&a) { to::world_player(a as i64) } else { 0 };
            // SAFETY: live player's tech tree on the simulation thread
            Some(unsafe { (*core::ptr::with_exposed_provenance::<EeTechTreeFields>(to::player_tree(p))).mCurrentEpoch }
                as i64)
        }
        _ => None,
    }
}

/// The world statement `op` (`args` its arguments; `effect_tech` the run's effect's technology) of the read and the
/// effect run hosts.
pub fn world(op: u32, args: &[i64], effect_tech: &mut dyn FnMut() -> i64) -> Option<i64> {
    let a0 = args.first().copied().unwrap_or(0);
    // SAFETY: live tech tree/node/player/class handles from the scenario host on the simulation thread
    unsafe {
        let tree = |t: usize| &mut *core::ptr::with_exposed_provenance_mut::<EeTechTreeFields>(t);
        let node = |n: usize| &mut *to::node(n);
        let data_of = |n: usize| *node(n).mData;
        let get = |t: usize, id: i64| to::tree_get(core::ptr::with_exposed_provenance_mut(t), id as i32) as usize;
        match op {
            EE_SCENARIO_RX_TECH_NODE => {
                let p = if (0..17).contains(&(a0 as i32)) { to::world_player(a0 as i32 as i64) } else { 0 };
                return Some(get(to::player_tree(p), args[1] as i32 as i64) as i64);
            }
            EE_SCENARIO_RX_NODE_MAKES_UNIT => return Some(i64::from(data_of(a0 as usize).mMakesUnit)),
            EE_SCENARIO_RX_NODE_RESEARCHED => return Some(i64::from(node(a0 as usize).mIsResearched)),
            EE_SCENARIO_RX_NODE_SET_RESEARCHED => {
                node(a0 as usize).mIsResearched = args[1] != 0;
                return Some(i64::from(args[1] != 0));
            }
            EE_SCENARIO_RX_NODE_AVAILABLE => {
                return Some(to::walk_node(a0 as usize, EeTechNodeOp::IsAvailable, 0, false, 0) as i64)
            }
            crate::scenario::ca_compose::EE_SCENARIO_WK_UPGRADE => {
                return Some(crate::units::player_upgrades::at(a0 as u64, args[1] as i32 as usize) as i64);
            }
            crate::scenario::ca_compose::EE_SCENARIO_WK_PLAYER_ID => {
                return Some((*crate::world::player_fields::rts_of(a0 as u64)).mPlayerID as i64);
            }
            crate::scenario::effect::EE_SCENARIO_WORLD_PLAYER_OBSERVER => {
                let p = to::world_player(a0 as u32 as i64) as u64;
                if p == 0 {
                    return Some(0);
                }
                return Some(i64::from((*crate::world::player_fields::rts_of(p)).mObserverMode));
            }
            EE_SCENARIO_WC_TECH_NODE | EE_SCENARIO_WC_TECH_KIND => {
                let tech = (*core::ptr::with_exposed_provenance::<crate::world::UnitClass>(args[1] as usize))
                    .fields
                    .mTechnology;
                let n = get(to::player_tree(to::world_player(a0 as i32 as i64)), tech as i64);
                return Some(if op == EE_SCENARIO_WC_TECH_NODE { n as i64 } else { data_of(n).mKind as i64 });
            }
            _ => {}
        }
        let tree_ops = [
            EE_SCENARIO_WX_TECH_MAKES_UNIT,
            EE_SCENARIO_WX_TECH_OBSOLETE,
            EE_SCENARIO_WX_TREE_END_EPOCH,
            EE_SCENARIO_WX_TREE_RESET_RANGE,
            EE_SCENARIO_WX_TECH_MAKE_AVAILABLE,
            EE_SCENARIO_WX_TECH_EPOCH_ZERO,
            EE_SCENARIO_WX_TECH_OBSOLETE_EPOCH,
            EE_SCENARIO_WX_TECH_SCEN_OBSOLETED,
            EE_SCENARIO_WX_TECH_SET_OBSOLETE,
            EE_SCENARIO_WX_TECH_MEDIA_LOADED,
            EE_SCENARIO_WX_TECH_KIND,
            EE_SCENARIO_WX_TREE_WONDERS_ZERO,
            EE_SCENARIO_WX_TECH_RESEARCH,
            EE_SCENARIO_WX_TECH_CLASS_EXISTS,
        ];
        if !tree_ops.contains(&op) {
            return None;
        }
        let t = to::player_tree(to::world_player(a0));
        match op {
            EE_SCENARIO_WX_TREE_END_EPOCH => return Some(tree(t).mEndEpoch as i64),
            EE_SCENARIO_WX_TREE_WONDERS_ZERO => {
                tree(t).mEpochsBeforeWonders = 0;
                return Some(0);
            }
            _ => {}
        }
        let tech = effect_tech() as i32;
        let n = || get(t, tech as i64);
        Some(match op {
            EE_SCENARIO_WX_TECH_MAKES_UNIT => i64::from(data_of(n()).mMakesUnit),
            EE_SCENARIO_WX_TECH_OBSOLETE => {
                to::walk_tree(t, EeTechTreeOp::MakeObsolete, tech, 0, 0);
                0
            }
            EE_SCENARIO_WX_TREE_RESET_RANGE => {
                let start = tree(t).mStartEpoch;
                to::walk_tree(t, EeTechTreeOp::ResetEpochRange, start, tech, 0);
                0
            }
            EE_SCENARIO_WX_TECH_MAKE_AVAILABLE => {
                to::walk_node(n(), EeTechNodeOp::MakeAvailable, 0, false, 0);
                0
            }
            EE_SCENARIO_WX_TECH_EPOCH_ZERO => {
                node(n()).mEpoch = 0;
                0
            }
            EE_SCENARIO_WX_TECH_OBSOLETE_EPOCH => {
                let count = crate::tech::tech_ids::epoch_count() as i32;
                node(n()).mObsoleteEpoch = count;
                count as i64
            }
            EE_SCENARIO_WX_TECH_SCEN_OBSOLETED => {
                to::walk_node(n(), EeTechNodeOp::SetEditorObsoleted, 0, false, 0);
                0
            }
            EE_SCENARIO_WX_TECH_SET_OBSOLETE => {
                to::walk_node(n(), EeTechNodeOp::SetObsolete, 0, false, 0);
                0
            }
            EE_SCENARIO_WX_TECH_MEDIA_LOADED => {
                node(n()).mIsUnitMediaLoaded = true;
                1
            }
            EE_SCENARIO_WX_TECH_KIND => data_of(n()).mKind as i64,
            EE_SCENARIO_WX_TECH_CLASS_EXISTS => {
                let i = usize::try_from(data_of(n()).mUnitClass as i64).ok();
                i64::from(i.and_then(crate::world::unit_class::class_handle_at).is_some())
            }
            _ => {
                to::walk_tree(t, EeTechTreeOp::Research, tech, 0, 0);
                0
            }
        })
    }
}
