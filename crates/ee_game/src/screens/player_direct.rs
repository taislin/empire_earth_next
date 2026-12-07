//! The interface's player calls Rust answers itself (player/tech lane, round 5): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= player_direct::name` in game_cpp.rs. Each was a one-statement C++
//! shim (EEUIFMGMainGroup.cpp, EEUserInterface.cpp, EECivilizationBuilder.cpp) reading or writing a plain member of
//! a player, whose records are Rust's (ee_sim world player_fields.rs): read and written here in place.

/// `gWorld.GetCurrentPlayer()` (0: none).
fn current_player() -> u64 {
    // SAFETY: the interface's calls come from the game's thread inside a C++ host, which holds the world
    let t = crate::gamecpp::records::world_read();
    ee_sim::world::WorldView::global(&t).and_then(|w| w.current_player()).map_or(0, |p| p.handle())
}

/// `ctx->mPlayer->mCivilization.SetName(ctx->mName)`: `mName = the name`, `mUnchanged = false` (`ctx` the
/// civilization file host's context, civ_file_calls.rs).
pub(crate) fn civf_civ_set_name(ctx: usize) {
    let (_, civ) = civf_player(ctx);
    // SAFETY: the context player's live civilization; the context's live name
    unsafe {
        let name = crate::screens::civ_file_calls::context(ctx).name.rec;
        ee_base::ustring::ee_uwstring_assign((*civ).mName.as_ptr(), name);
        (*civ).mUnchanged = false;
    }
}

/// `ctx->mPlayer` (`ctx` the `CivFileContext*`: its second word) and its civilization (`&mPlayer->mCivilization`).
fn civf_player(ctx: usize) -> (u64, *mut ee_sim::units::player_civ::EeGameCivFields) {
    // SAFETY: the civilization file host's live context, its second word the player pointer
    let player = unsafe { *(ctx as *const usize).add(1) } as u64;
    (player, ee_sim::units::player_objects::civilization_of(player))
}

// The civilization file host's civilization calls (player/tech round 12: were EECivilizationBuilder.cpp's shims
// over the context player's `mCivilization`, whose record is Rust's)

/// `ee_civ_upgrades_clear(&mPurchasedUpgrades)`
pub(crate) fn civf_civ_clear(ctx: usize) {
    let (_, civ) = civf_player(ctx);
    // SAFETY: the context player's live civilization
    unsafe { ee_sim::units::player_civ::ee_civ_upgrades_clear(&mut (*civ).mPurchasedUpgrades) };
}

/// `mAvailablePoints = mMaxPoints`
pub(crate) fn civf_civ_points_to_max(ctx: usize) {
    let (_, civ) = civf_player(ctx);
    // SAFETY: as above
    unsafe { (*civ).mAvailablePoints = (*civ).mMaxPoints };
}

/// `SetPointsAndMax(points)`
pub(crate) fn civf_civ_set_points_and_max(ctx: usize, points: u64) {
    let (_, civ) = civf_player(ctx);
    // SAFETY: as above
    unsafe {
        (*civ).mMaxPoints = points as _;
        (*civ).mAvailablePoints = points as _;
    }
}

/// `SetPoints(0)`
pub(crate) fn civf_civ_set_points(ctx: usize) {
    let (_, civ) = civf_player(ctx);
    // SAFETY: as above
    unsafe { (*civ).mAvailablePoints = 0 };
}

/// `GetMaxPoints()`
pub(crate) fn civf_civ_max_points(ctx: usize) -> u64 {
    let (_, civ) = civf_player(ctx);
    // SAFETY: as above
    unsafe { (*civ).mMaxPoints as u64 }
}

/// the last `civf_civ_can_afford`'s cost (`civf_cost`)
static CIVF_COST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// `ee_gamecpp_civ_can_afford(civilization, upgrade, &cost)`, the cost kept for [`civf_cost`]
pub(crate) fn civf_civ_can_afford(ctx: usize, upgrade: u32) {
    let (_, civ) = civf_player(ctx);
    let mut cost: u32 = CIVF_COST.load(std::sync::atomic::Ordering::Relaxed) as _;
    crate::civilization::ee_gamecpp_civ_can_afford(civ.cast(), upgrade, &mut cost);
    CIVF_COST.store(cost as u64, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn civf_cost() -> u64 {
    CIVF_COST.load(std::sync::atomic::Ordering::Relaxed)
}

/// `ee_gamecpp_civ_buy(civilization, upgrade, mPlayerID, true)`
pub(crate) fn civf_civ_buy(ctx: usize, upgrade: u32) {
    let (player, civ) = civf_player(ctx);
    // SAFETY: the context's live player
    let id = unsafe { (*ee_sim::world::player_fields::rts_of(player)).mPlayerID };
    crate::civilization::ee_gamecpp_civ_buy(civ.cast(), upgrade, id as i32, true);
}

/// `static_cast<EEUnit*>(rec->mPicked)->mPlayer->mEnemies[gWorld.GetCurrentPlayer()->mPlayerID] != 0` (`rec` the
/// main game form's call record, EEUIFMainGame.cpp).
pub(crate) fn picked_owner_hostile(rec: usize) -> bool {
    // SAFETY: the host's live call record
    let (picked, _) = unsafe { crate::screens::hud_direct::picked_and_first(rec as *const _) };
    let current = current_player();
    // SAFETY: as current_player
    let t = crate::gamecpp::records::world_read();
    // SAFETY: the world's live current player
    let me = unsafe { ee_sim::world::PlayerView::of(&t, current) }.map_or(0, |p| p.id() as usize);
    crate::gamecpp::records::arena_unit_view(&t, picked).and_then(|u| u.player()).is_some_and(|p| p.enemy(me) != 0)
}
