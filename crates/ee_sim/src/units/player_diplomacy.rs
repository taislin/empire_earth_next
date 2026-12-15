//! The player's diplomacy and shared sight (`EEPlayer`, EEPlayer.cpp; the player lane, round 2): the C++ bodies in
//! their order over the player's host ([`PlayerHost`], the C++ `EEPlayerHost`'s operations 71 on):
//!
//! - `SetDiplomaticStance`: an alliance formed (both players' units and events out of sight, the allies' lists,
//!   the stance, back in sight; the wonder timers restarted; the enemy sight power's sharing ended) or broken (the
//!   mirror, the selection of the other's unit dropped), the local terrain's visibility, the store's diplomacy
//!   table, the world's share bonus and the mini-map;
//! - `AddSightSharer`, `RemoveSightSharer` (the land buildings' sight around the change), `SetSharedLOS`.
//!
//! Players are host arguments by address, 0 for this player. The stances are the records' (`mEnemies`), read
//! fresh at each test (a stance toward itself aliases as the original's reference did).

#![allow(clippy::unnecessary_cast)]

use crate::units::player::PlayerMutation;
use crate::units::player::{with_ref, EeUnitsPlayerRefs, Player, PlayerHost};

/// `mWonders`' count of power `i[0]` (the Rust list: player_units.rs)
const POWER_ENEMY_SIGHT: u64 = 5;

/// Save loading fills ally lists before the players occupy their slots.
/// The old game can still own those same player IDs. References are not
/// retained for the Allies list, so no callbacks interrupt this traversal.
struct RestoreSight<'a>(&'a [usize]);

impl RestoreSight<'_> {
    fn restore(self, w: &mut crate::World) {
        use super::player_lists::PlayerList;
        for (i, &other) in self.0.iter().enumerate() {
            for (j, &player) in self.0.iter().enumerate() {
                if i == j {
                    continue;
                }
                let shares = w
                    .player_by_handle(player as u64)
                    .zip(w.player_by_handle(other as u64))
                    .is_some_and(|(a, b)| a.saved.mSharedLOS && a.is_allied_with(b));
                if shares {
                    let lists = w
                        .player_by_handle_mut(player as u64)
                        .and_then(|p| p.lists.as_deref_mut())
                        .expect("live player for mLists");
                    lists[PlayerList::Allies].push(other as u64);
                }
            }
        }
    }
}

#[cfg(not(test))]
impl PlayerMutation for RestoreSight<'_> {
    type Output = ();
    fn apply_in(self, w: &mut crate::World) {
        self.restore(w);
    }
}

#[cfg(not(test))]
pub fn restore_shared_sight(players: &[usize]) {
    if players.len() > 1 {
        RestoreSight(players).apply();
    }
}

/// A player as the stance sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    id: usize,
    save_vis: bool,
    stance: u32,
}

/// The local stance just crossed the alliance boundary. Recheck the other
/// player's current stance before editing membership.
#[derive(Clone, Copy)]
pub enum TeamChange {
    Ally(u32, u32),
    Break(u32, u32),
}

impl TeamChange {
    fn toward(self) -> usize {
        match self {
            Self::Ally(a, _) | Self::Break(a, _) => a as usize,
        }
    }
}

struct Reconcile {
    other: u64,
    change: TeamChange,
}

impl PlayerMutation for Reconcile {
    type Output = bool;
    fn apply_in(self, world: &mut crate::World) -> bool {
        let stance = world
            .player_by_handle(self.other)
            .and_then(|other| other.saved.mEnemies.get(self.change.toward()))
            .copied()
            .unwrap_or(0);
        if stance != 0 {
            return false;
        }
        match self.change {
            TeamChange::Ally(a, b) => crate::app::teams_ffi::ally_in(world, (a, b)),
            TeamChange::Break(a, b) => crate::app::teams_ffi::break_alliance_in(world, (a, b)),
        }
        true
    }
}

/// A disconnect sets the flag before removing the seat. A completed game
/// records the player's end time after removal, before cinematic callbacks.
pub enum Departure {
    Disconnected,
    Finished { reveal: bool, time: u32 },
}

struct LeaveTeam {
    player: u64,
    slot: u32,
    reason: Departure,
}
impl PlayerMutation for LeaveTeam {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        if matches!(self.reason, Departure::Disconnected) {
            let player = world.player_by_handle_mut(self.player).expect("live disconnected player");
            if !player.rts.mObserverMode {
                player.saved.mDisconnected = true;
            }
        }
        crate::app::teams_ffi::remove_player_in(world, self.slot);
        if let Departure::Finished { reveal, time } = self.reason {
            let player = world.player_by_handle_mut(self.player).expect("live departing player");
            if reveal {
                player.rts.mSeesAll = true;
            }
            player.statistics.mEndTime = time;
        }
    }
}

impl Departure {
    pub fn record(self, player: u64, slot: u32) {
        LeaveTeam { player, slot, reason: self }.apply()
    }
}

/// Sight changes can issue unit actions, so each link is read only after the
/// previous action finishes. Ally lists and the stance are updated separately.
pub trait Diplomacy {
    fn view(&self, player: u64, toward: usize) -> View;
    fn reconcile(&self, other: u64, change: TeamChange) -> bool;
    fn ally(&mut self, player: u64, other: u64, add: bool);
    fn events(&mut self, player: u64, show: bool);
    fn sight(&mut self, player: u64, on: bool, land_only: bool);
    fn set_sharer(&mut self, other: u64, add: bool);
    fn reset_wonders(&mut self, other: u64);
    fn store_stance(&mut self, target: usize, stance: u32);
    fn viewing(&self, other: u64) -> bool;
    fn clear_view(&mut self);
    fn refresh_local(&mut self, other: u64);
}

#[cfg(not(test))]
struct Stance {
    player: u64,
    toward: usize,
}
#[cfg(not(test))]
impl super::player::PlayerQuery for Stance {
    type Output = View;
    fn read(self, w: &crate::World, p: u64) -> View {
        let other = if self.player == 0 { p } else { self.player };
        let Some(o) = w.player_by_handle(other) else { return View::default() };
        View {
            id: o.raw_id() as usize,
            save_vis: o.rts.mSaveVisMap,
            stance: o.saved.mEnemies.get(self.toward).copied().unwrap_or(0),
        }
    }
}

#[cfg(not(test))]
struct ViewedOwner;
#[cfg(not(test))]
impl super::player::PlayerQuery for ViewedOwner {
    type Output = Option<u64>;
    fn read(self, w: &crate::World, p: u64) -> Self::Output {
        let h = w.player_by_handle(p)?.objects.mViewedUnit.raw() as u64;
        let u = super::rec::unit_in(w, h)?;
        Some(w.player_handle(u.rts.mPlayer?))
    }
}

#[cfg(not(test))]
struct SightStep {
    owner: u64,
    previous: u64,
    land_only: bool,
}
#[cfg(not(test))]
impl super::player::PlayerQuery for SightStep {
    type Output = Option<(u64, bool)>;
    fn read(self, w: &crate::World, _: u64) -> Self::Output {
        let next = super::player_units::next_unit_in(w, self.owner, self.previous)?;
        if next == 0 {
            return None;
        }
        let affects = !self.land_only
            || crate::world::UnitView::from_world_handle(w, next)
                .and_then(|u| u.class_in(w))
                .is_some_and(|c| c.land_building());
        Some((next, affects))
    }
}

fn walk_sight(mut step: impl FnMut(u64) -> Option<(u64, bool)>, mut apply: impl FnMut(u64)) {
    let mut previous = 0;
    while let Some((unit, affects)) = step(previous) {
        if affects {
            apply(unit);
        }
        previous = unit;
    }
}

#[cfg(not(test))]
impl Diplomacy for super::player::EeUnitsPlayerRefs {
    fn reconcile(&self, other: u64, change: TeamChange) -> bool {
        Reconcile { other: self.resolve(other), change }.apply()
    }
    fn view(&self, player: u64, toward: usize) -> View {
        self.read(Stance { player, toward })
    }
    fn sight(&mut self, player: u64, on: bool, land_only: bool) {
        let owner = self.resolve(player);
        walk_sight(|previous| self.read(SightStep { owner, previous, land_only }), |unit| set_sight(unit, on));
    }
    fn events(&mut self, player: u64, show: bool) {
        super::player_events::show(self.resolve(player), show);
    }
    fn ally(&mut self, player: u64, other: u64, add: bool) {
        use super::player_lists::{player_op, ListOp, PlayerList};
        let a = self.resolve(player);
        let b = self.resolve(other);
        player_op(a, PlayerList::Allies, if add { ListOp::Add(b) } else { ListOp::Remove(b) });
    }
    fn set_sharer(&mut self, other: u64, add: bool) {
        use super::player_lists::{player_op, ListOp, PlayerList};
        let me = self.resolve(0);
        let other = self.resolve(other);
        if add {
            player_op(me, PlayerList::SightSharers, ListOp::Add(other));
        } else if player_op(me, PlayerList::SightSharers, ListOp::Has(other)) != 0 {
            player_op(me, PlayerList::SightSharers, ListOp::Remove(other));
        }
    }
    fn reset_wonders(&mut self, other: u64) {
        super::player_rest::reset_wonder_timers(
            &mut super::player_rest::game::Game,
            self.resolve(0),
            self.resolve(other),
        );
    }
    fn store_stance(&mut self, target: usize, stance: u32) {
        super::player_native::PlayerEdit::Stance { player: self.resolve(0), target, stance }.apply();
    }
    fn viewing(&self, other: u64) -> bool {
        self.read(ViewedOwner) == Some(self.resolve(other))
    }
    fn clear_view(&mut self) {
        crate::units::selection::update_selection(&mut crate::units::group_host::GameGroups, self.resolve(0), 0, true);
    }
    fn refresh_local(&mut self, other: u64) {
        if let Some(p) = super::player::local_player(self.resolve(0)) {
            if p == self.resolve(0) || p == self.resolve(other) {
                super::player_body::refresh_terrain_visibility(&mut super::group_host::GameGroups, p);
            }
        }
    }
}

#[cfg(not(test))]
pub(super) fn set_sight(unit: u64, on: bool) {
    if on {
        super::unit_calls::shims::sight_on_here(unit as usize);
    } else {
        super::unit_calls::shims::sight_off_here(unit as usize);
    }
}

impl<'a, H: PlayerHost + ?Sized> Player<'a, H> {
    fn stance(&mut self, id: usize) -> u32 {
        self.saved_ref(|s| s.mEnemies.get(id).copied().unwrap_or(0))
    }
    fn set_stance(&mut self, id: usize, stance: u32) {
        self.h.diplomacy().store_stance(id, stance);
    }
    fn enemy_sight_powers(&mut self) -> u32 {
        self.wonders(|w| w.powers.iter().filter(|&&p| p == POWER_ENEMY_SIGHT as _).count() as u32)
    }

    /// Recheck the reciprocal stance after sight and selection notifications.
    fn change_stance(
        &mut self,
        ids: [u32; 2],
        other: u64,
        stance: u32,
        map: bool,
        redraw: impl FnOnce(&mut H),
    ) -> Option<TeamChange> {
        let [a, b] = ids;
        let allied = self.stance(b as usize) == 0;
        self.set_diplomatic_stance(other, stance, map, redraw);
        if allied == (stance == 0) {
            return None;
        }
        let change = if stance == 0 { TeamChange::Ally(a, b) } else { TeamChange::Break(a, b) };
        self.h.diplomacy().reconcile(other, change).then_some(change)
    }

    /// `EEPlayer::SetDiplomaticStance(other, stance, map)`.
    fn set_diplomatic_stance(&mut self, other: u64, stance: u32, map: bool, redraw: impl FnOnce(&mut H)) {
        let me = self.h.diplomacy().view(0, 0);
        let o = self.h.diplomacy().view(other, me.id);
        if self.stance(o.id) == stance {
            return;
        }
        if me.save_vis && o.save_vis {
            if stance == 0 {
                if map {
                    for _ in 0..self.enemy_sight_powers() {
                        self.h.request_sharing(other, false);
                    }
                    if self.h.diplomacy().view(other, me.id).stance == 0 {
                        self.h.diplomacy().reset_wonders(other);
                        self.h.diplomacy().sight(0, false, false);
                        self.h.diplomacy().events(0, false);
                        self.h.diplomacy().sight(other, false, false);
                        self.h.diplomacy().events(other, false);
                        self.h.diplomacy().ally(0, other, true);
                        self.h.diplomacy().ally(other, 0, true);
                        self.set_stance(o.id, 0);
                        self.h.diplomacy().sight(0, true, false);
                        self.h.diplomacy().events(0, true);
                        self.h.diplomacy().sight(other, true, false);
                        self.h.diplomacy().events(other, true);
                    }
                } else {
                    self.h.diplomacy().ally(0, other, true);
                }
            } else if self.stance(o.id) == 0 {
                for _ in 0..self.enemy_sight_powers() {
                    self.h.request_sharing(other, true);
                }
                if self.h.diplomacy().view(other, me.id).stance == 0 {
                    self.h.diplomacy().sight(0, false, false);
                    self.h.diplomacy().sight(other, false, false);
                    self.h.diplomacy().ally(0, other, false);
                    self.h.diplomacy().ally(other, 0, false);
                    self.set_stance(o.id, stance);
                    self.h.diplomacy().sight(0, true, false);
                    self.h.diplomacy().sight(other, true, false);
                    if self.h.diplomacy().viewing(other) {
                        self.h.diplomacy().clear_view();
                    }
                }
            }
        }
        self.h.diplomacy().refresh_local(other);
        self.set_stance(o.id, stance);
        self.h.share_bonus(true);
        self.h.share_bonus(false);
        redraw(self.h);
    }

    /// `AddSightSharer` (`add`) / `RemoveSightSharer`: player `other` in or out of the sharers, the land
    /// buildings' sight off before and on after.
    pub fn sight_sharer(&mut self, other: u64, add: bool) {
        self.h.diplomacy().sight(0, false, true);
        self.h.diplomacy().set_sharer(other, add);
        self.h.diplomacy().sight(0, true, true);
    }

    /// `SetSharedLOS`: on a change, every unit's sight and the events off, the flag, then on again.
    pub fn set_shared_los(&mut self, flag: bool) {
        if self.saved_ref(|s| s.mSharedLOS) == flag {
            return;
        }
        self.h.diplomacy().sight(0, false, false);
        self.h.diplomacy().events(0, false);
        self.saved_mut(|s| s.mSharedLOS = flag);
        self.h.diplomacy().sight(0, true, false);
        self.h.diplomacy().events(0, true);
    }
}

/// A synchronous diplomacy order from the game, a script or a scenario.
/// The minimap must be redrawn before checking the reciprocal stance.
pub struct WorldStance {
    pub ids: [u32; 2],
    pub players: [u64; 2],
    pub stance: u32,
    pub map: bool,
}

impl WorldStance {
    pub fn apply(self, redraw: impl FnOnce()) {
        let Self { ids, players, stance, map } = self;
        let refs = crate::units::player::refs_of(players[0]).expect("live player");
        with_ref(&refs, |player| {
            player.change_stance(ids, players[1], stance, map, |_| redraw());
        });
    }
}

pub fn set_stance(refs: &EeUnitsPlayerRefs, other: u64, stance: u32, map: bool, redraw: impl FnOnce()) {
    with_ref(refs, |p| p.set_diplomatic_stance(other, stance, map, |_| redraw()))
}

pub fn set_shared_los(refs: &EeUnitsPlayerRefs, enabled: bool) {
    with_ref(refs, |p| p.set_shared_los(enabled))
}

#[cfg(test)]
#[path = "player_diplomacy_tests.rs"]
mod tests;
