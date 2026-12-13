//! The interface's player calls Rust answers itself (player/tech lane, round 5): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= player_direct::name` in game_cpp.rs. Each was a one-statement C++
//! shim (EEUIFMGMainGroup.cpp, EEUserInterface.cpp, EECivilizationBuilder.cpp) reading or writing a plain member of
//! a player, whose records are Rust's (ee_sim world player_fields.rs): read and written here in place.

use super::civ_file_calls::CivFileContext;
use ee_sim::units::player_civ::EeGameCivFields;

impl CivFileContext {
    /// Each file operation resolves its player again. A context can outlive
    /// a player removed by an earlier upgrade callback.
    fn edit_civ<R: Default>(&self, edit: impl FnOnce(&mut EeGameCivFields) -> R) -> R {
        ee_sim::units::player_objects::with_player_civ_mut(self.player as u64, |_, civ| edit(civ)).unwrap_or_default()
    }
}

pub(crate) fn civf_civ_set_name(ctx: &mut CivFileContext) {
    let name = crate::gamecpp::wstr::bytes(ctx.name.0);
    ctx.edit_civ(|civ| {
        civ.mName.assign_bytes(&name);
        civ.mUnchanged = false;
    });
}

pub(crate) fn civf_civ_clear(ctx: &mut CivFileContext) {
    ctx.edit_civ(|civ| civ.mPurchasedUpgrades.clear());
}

pub(crate) fn civf_civ_points_to_max(ctx: &mut CivFileContext) {
    ctx.edit_civ(|civ| civ.mAvailablePoints = civ.mMaxPoints);
}

pub(crate) fn civf_civ_set_points_and_max(ctx: &mut CivFileContext, points: u64) {
    ctx.edit_civ(|civ| {
        civ.mMaxPoints = points as u32;
        civ.mAvailablePoints = points as u32;
    });
}

pub(crate) fn civf_civ_set_points(ctx: &mut CivFileContext) {
    ctx.edit_civ(|civ| civ.mAvailablePoints = 0);
}

pub(crate) fn civf_civ_max_points(ctx: &mut CivFileContext) -> u64 {
    ctx.edit_civ(|civ| u64::from(civ.mMaxPoints))
}

pub(crate) fn civf_civ_cost(ctx: &mut CivFileContext, upgrade: u32) -> u32 {
    crate::civilization::price(ctx.player as u64, upgrade).1
}

pub(crate) fn civf_civ_buy(ctx: &mut CivFileContext, upgrade: u32) {
    crate::civilization::buy_for_player(ctx.player as u64, upgrade);
}

/// `static_cast<EEUnit*>(rec->mPicked)->mPlayer->mEnemies[gWorld.GetCurrentPlayer()->mPlayerID] != 0` (`rec` the
/// main game form's call record, EEUIFMainGame.cpp).
pub(crate) fn picked_owner_hostile(rec: &crate::screens::hud_direct::FormCallHead) -> bool {
    let picked = rec.o.mPicked;
    // Resolve both players using the same world read held by the UI host.
    let token = crate::gamecpp::records::world_read();
    let me = ee_sim::world::WorldView::global(&token)
        .and_then(|world| world.current_player())
        .map_or(0, |player| player.id() as usize);
    picked
        .and_then(|id| ee_sim::world::UnitView::of_id(&token, id))
        .and_then(|unit| unit.player())
        .is_some_and(|owner| owner.enemy(me) != 0)
}
