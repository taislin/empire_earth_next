//! AI command dispatch, borrowed player slots, building placement and improvement costs.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::ffi::c_void;

use super::more;
use super::*;

use crate::ai::units_command::{CommandSlot, BORROWED_SLOT};

/// The next level's cost of class `ty`'s improvement `imp`, as the improve verb pays it (ai.improve_cost): false for
/// no class, no tech tree, no available node now or no such improvement.
pub(super) fn improve_cost(g: &Game<'_>, ty: i32, imp: i32, out: &mut more::EeAiUnitsImproveCost) -> bool {
    let owner = crate::cp::Owner::Player(g.me_ptr.0);
    let Some((table, costs)) = owner
        .read(|world, player| {
            let class = ClassView::from_class(world.unit_classes().at(usize::try_from(ty).ok()?)?);
            let tech = world.tech();
            let node = tech.tree_get(player.objects.mTechnologies?, class.technology() as i32)?;
            let costs = tech.node_data(node)?.fields.mCosts;
            (tech.is_available(node) && !tech.is_obsolete(node)).then_some((class.links().mImprovements.raw(), costs))
        })
        .flatten()
    else {
        return false;
    };
    if !(0..16).contains(&imp) || table == 0 {
        return false;
    }
    let Some(upg) = ee_data::tables::upgrade_by_addr(table as usize) else {
        return false;
    };
    let upgrade = g.me.player().objects.upgrades.get(ty as usize).copied().unwrap_or(0);
    out.level =
        crate::units::player::refs_of(g.me_ptr.0).map_or(0, |refs| refs.economy(|e| e.level(ty as u32, imp as i32)));
    out.max = upg.mMaxLevel as i32;
    let cost_factor = upg.mFactors[imp as usize].mScale;
    let factor = cost_factor * out.level as f32;
    out.cost = crate::cp::Owner::Player(g.me_ptr.0)
        .read(|world, player| {
            let scale = world.upgrade(upgrade).map_or(0.0, |u| u.fields.mCostScale);
            let cp = player.computer();
            std::array::from_fn(|i| {
                let value = ee_base::math::um::lrintf(costs[2 + i] as f32 * scale * factor);
                cp.map_or(0, |p| p.fields.scale_cost(value as i32))
            })
        })
        .unwrap_or_default();
    true
}

pub(super) fn block_takes(me: *mut c_void, unit_type: i32, x: i32, y: i32, size: i32) -> bool {
    let me64 = me as usize as u64;
    let x = x.wrapping_sub(1);
    let y = y.wrapping_sub(1);
    let span = size.wrapping_add(2);
    crate::units::uu_ffi::ee_units_uu_block_takes(me64, unit_type, x, y, span, span, 0) != 0
}

/// A command: run as it is, or under the borrowed slot (the
/// player's own slot put back after; on the selection the selection is cleared after).
pub(super) fn exec(g: &Game<'_>, m: &EeAiUnitsMessage) {
    let (commands, owner) = g.commands.expect("orders originate from Lua command bindings");
    let me = g.me_ptr.0;
    let shared = owner.inspect(|w| w.shared.clone());

    if m.mode == Execution::AsIs {
        commands.execute(owner, m, 0, &shared);
        return;
    }

    let (restore, accepted) =
        owner.update(|w| CommandSlot { roster: Some(g.world), player: me, mode: m.mode }.borrow_in(w));
    if accepted {
        commands.execute(owner, m, BORROWED_SLOT, &shared);
    }
    if let Some(group) = owner.update(|w| restore.restore_in(w)) {
        clear_group(group);
    }
}

/// Snapshot just the current group before dispatch. Group updates may re-enter the game.
pub(super) fn clear_selection(player: &PlayerView<'_>) -> bool {
    clear_group(player.player().objects.mActiveGroup)
}

fn clear_group(group: crate::units::player_objects::SelectedGroupHandle) -> bool {
    if group.is_null() {
        return false;
    }
    crate::units::group_obj::clear(&mut crate::units::group_host::GameGroups, group.cast());
    true
}
