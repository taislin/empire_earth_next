//! The player's tick and reset over its saved record: `EEPlayer::UpdatePlayer` (0x56be3f) and the record's part of
//! `EEPlayer::Reset` (0x565813).
//!
//! The player tick validates the selections, then processes the herds and
//! the end of a herd in state 0xb, the air traffic and the events (one operation), the queued improvements' timers
//! (each entry's count down, the instant build's cap, the improvement applied when it runs out, the next one
//! started or the entry erased) and the wonders' healing (the timer in the record, the heal amount from the world
//! table and the epoch, each healed unit's hit points capped at its maximum). The queued improvements are the
//! record's Rust queue (player.rs), walked here in key order; the improvement applied and `AdvanceImprovement` are
//! host calls.
//!
//! [`reset`] sets the record's fields as `Reset` did, in two parts around the events' clear (the trade, refunds and
//! vital buildings were zeroed after it).
//!
//! Determinism: the original's `float` operations in order (the timers less the tick as `float`, the heal product
//! `(epoch / step) * factor * amount` in `float`, truncated as `cvttss2si`), its `long` sums wrapping, no random
//! draw.

#![allow(non_snake_case)]
// `c_ulong` is 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast)]

use crate::units::player_save::EeUnitsPlayerSaved;
use std::ops::Bound::{Excluded, Unbounded};

/// `kPlayerHealInterval` (ms)
pub const EE_UNITS_PLAYER_HEAL_INTERVAL: f32 = 10000.0;

/// A list entry and its live area fields captured together. The index can
/// resolve to a different herd after an update, so re-read it before killing.
pub struct HerdTick<T> {
    pub due: Option<T>,
    /// Snapshot only the terminal roster. Killing any member can reenter the simulation.
    pub ended_members: Option<Vec<u64>>,
}

/// Snapshot only one phase at a time. Events and improvements may change
/// the queue, the active unit list, or the next operation's inputs.
pub trait PlayerTickHost {
    type Herd;
    /// Record the pre-update player and inspect both view references.
    fn begin_tick(&self) -> (bool, bool);
    fn selected_view_alone(&self) -> bool;
    fn unview(&mut self);
    fn unselect_viewed(&mut self);
    fn validate_groups(&mut self);
    fn herd_count(&self) -> i32;
    fn game_time(&self) -> u32;
    fn herd(&self, index: usize, time: Option<u32>) -> Option<HerdTick<Self::Herd>>;
    fn update_herd(&mut self, herd: Self::Herd, time: u32);
    fn kill_herd(&mut self, members: &[u64]);
    fn update_air_traffic(&mut self);
    fn tick_events(&mut self);
    fn apply_improvement(&mut self, key: u32, improvement: u32);
    fn advance_improvement(&mut self, key: u32) -> bool;
    fn tick_ms(&self) -> i32;
    fn healing(&self, ticks: i32) -> Option<(f32, i32)>;
    fn heal_amount(&self, epoch: i32) -> i32;
    fn next_healed(&self, previous: u64) -> Option<(u64, i32, i32)>;
    fn set_hit_points(&mut self, unit: u64, value: i32);
    fn set_heal_timer(&mut self, value: f32);
    fn queued_due(&mut self, after: Option<u32>) -> Option<(u32, QueuedStep)>;
    fn queued_finish(&mut self, key: u32, pop: bool);
    fn queued_remove(&mut self, key: u32);
}

/// x86's `cvttss2si`: the truncation, the integer indefinite (`i32::MIN`) for NaN and out of range.
fn truncate(value: f32) -> i32 {
    if value.is_nan() || !(-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        i32::MIN
    } else {
        value as i32
    }
}

/// The wonders' heal amount: `amount + (long)((epoch / step) * factor * amount)`.
pub fn heal_amount(amount: i32, epoch: i32, step: i32, factor: f32) -> i32 {
    let product = epoch.wrapping_div(step) as f32 * factor * amount as f32;
    amount.wrapping_add(truncate(product))
}

/// The herds from the last: each one due and active updated at the game time, each one in state 0xb ended.
fn tick_herds<H: PlayerTickHost + ?Sized>(h: &mut H) {
    for herd in (0..h.herd_count()).rev() {
        let index = herd as usize;
        let time = h.game_time();
        let Some(mut entry) = h.herd(index, Some(time)) else { continue };
        if let Some(herd) = entry.due {
            h.update_herd(herd, time);
            let Some(current) = h.herd(index, None) else { continue };
            entry = current;
        }
        if let Some(members) = entry.ended_members {
            h.kill_herd(&members);
        }
    }
}

pub enum QueuedStep {
    Advance,
    Finish(Option<u32>),
}

/// Count down in key order only as far as the first external call. Both
/// improvement callbacks can edit the queue or toggle instant build.
fn next_due(
    queue: &mut super::player::EeUnitsQueued,
    after: Option<u32>,
    elapsed: f32,
    instant: bool,
) -> Option<(u32, QueuedStep)> {
    for (&key, (timer, list)) in queue.map.range_mut((after.map_or(Unbounded, Excluded), Unbounded)) {
        if *timer == 0.0 {
            return Some((key, QueuedStep::Advance));
        }
        *timer -= elapsed;
        if instant && *timer > 1.0 {
            *timer = 1.0;
        }
        if *timer > 0.0 {
            continue;
        }
        return Some((key, QueuedStep::Finish(list.first().copied())));
    }
    None
}

fn tick_queued<H: PlayerTickHost + ?Sized>(h: &mut H) {
    let mut cursor = None;
    while let Some((key, step)) = h.queued_due(cursor) {
        cursor = Some(key);
        if let QueuedStep::Finish(front) = step {
            if let Some(front) = front {
                h.apply_improvement(key, front);
            }
            h.queued_finish(key, front.is_some());
        }
        if h.advance_improvement(key) {
            h.queued_remove(key);
        }
    }
}

/// The wonders' healing: when the heal timer runs out, every living unit of a healed type gains the heal amount up
/// to its maximum, and the timer restarts.
fn tick_heal<H: PlayerTickHost + ?Sized>(h: &mut H) {
    let ticks = h.tick_ms().max(0);
    let Some((mut time, epoch)) = h.healing(ticks) else { return };
    if time <= 0.0 {
        let heal = h.heal_amount(epoch);
        let mut previous = 0;
        while let Some((unit, hit_points, max)) = h.next_healed(previous) {
            previous = unit;
            let mut value = hit_points.wrapping_add(heal);
            if value > max {
                value = max;
            }
            if hit_points > 0 {
                h.set_hit_points(unit, value);
            }
        }
        time = EE_UNITS_PLAYER_HEAL_INTERVAL;
    }
    h.set_heal_timer(time);
}

/// `UpdatePlayer` over the host.
pub fn update_player<H: PlayerTickHost + ?Sized>(h: &mut H) {
    let (viewed, mut selected) = h.begin_tick();
    if viewed {
        h.unview();
        // Unview can release references to the selected unit.
        selected = h.selected_view_alone();
    }
    if selected {
        h.unselect_viewed();
    }
    h.validate_groups();
    tick_herds(h);
    h.update_air_traffic();
    h.tick_events();
    tick_queued(h);
    tick_heal(h);
}

/// The counters reset after clearing player events.
pub fn reset_trade_and_buildings(r: &mut EeUnitsPlayerSaved) {
    r.mResourceTrade = [0; 5];
    r.mInsuranceRefunds = [0; 5];
    r.mNumVitalBuildings = 0;
}
/// Initial reset before clearing player events. Every other player starts as an enemy.
pub fn reset(r: &mut EeUnitsPlayerSaved, player_id: u32) {
    // port (the player lane, round 2; a deliberate change): all seven words, where the original set 2..6 and left 0
    // and 1 (never written) holding the memory the player was made in, which `EEPlayer::GetChecksum` sums
    r.mResourceCaps = [0; 7];
    for (player, enemy) in r.mEnemies.iter_mut().enumerate() {
        *enemy = u32::from(player_id != player as u32);
    }
    r.mHighGroundBonus = 0.0;
    r.mPopulationCount = 0;
    r.mEndOfGameCount = 0;
    r.mPopLimit = 0;
    r.mNumCapitols = 0;
    r.mSharedLOS = true;
    r.mChatType = 1;
    r.mGameResult = 0;
    r.mHealTimer = 0.0;
    r.mDisconnected = false;
    r.mCivilizationLocked = false;
    r.mCivilizationChosen = false;
    r.mCivUpgradesPurchased = false;
    r.mFreeUnitCounter = 0;
    r.mFreeUnitInterval = 1;
    r.mTributes = [0; 10];
    r.mSendChatMessage = [true; 17];
    r.mCombatState = 0;
    r.mScenarioVariables = [0; 10];
}

/// Clock values fixed for one physics tick. No physics borrow spans a player callback.
#[derive(Clone, Copy)]
pub struct PlayerTick {
    pub game_time: u32,
    pub tick_ms: i32,
    pub elapsed: f32,
}

#[cfg(not(test))]
struct LivePlayer<'a> {
    owner: &'a dyn crate::world::game_hooks::GameWorld,
    initial_view: (bool, bool),
    player: u64,
    tick: PlayerTick,
}

#[derive(Clone, Copy)]
struct HealClock(i32);

impl super::player::PlayerQuery for HealClock {
    type Output = Option<(f32, i32)>;
    fn read(self, w: &crate::World, player: u64) -> Self::Output {
        let p = w.player(w.player_id_of_addr(player as usize)?)?;
        if !p.fields.mHealsUnits {
            return None;
        }
        let time = p.saved.mHealTimer - self.0 as f32;
        let epoch = if time <= 0.0 {
            // The timer belongs to the slot, but use the caller's tech tree
            // even while a replacement player is staged at the same slot.
            w.player_by_handle(player)
                .and_then(|owner| owner.objects.mTechnologies)
                .map_or(0, |tree| w.tech().tree_fields(tree).mCurrentEpoch as i32)
        } else {
            0
        };
        Some((time, epoch))
    }
}

/// Skip ineligible units in one read. Re-resolve the link after each hit-point
/// callback, which can change the player's list.
#[derive(Clone, Copy)]
struct NextHealed(u64);

impl super::player::PlayerQuery for NextHealed {
    type Output = Option<(u64, i32, i32)>;
    fn read(self, w: &crate::World, player: u64) -> Self::Output {
        let p = w.player_by_handle(player)?;
        let units = w.units();
        let mut link = if self.0 == 0 {
            units.id_of_handle(p.objects.mFirstUnit.raw() as u64)
        } else {
            units.get_by_handle(self.0)?.rts.mNext
        };
        while let Some(id) = link {
            let unit = units.get(id)?;
            link = unit.rts.mNext;
            let Some(c) = unit.unit.mUnitClass.and_then(|id| w.class(id)) else { continue };
            if !crate::app::unit_sets::contains_handle_in(
                w,
                p.objects.mHealedUnitSet.raw() as u64,
                c.fields.mUnitType as u32,
            ) {
                continue;
            }
            let max = w
                .upgrade(crate::ids::StatsHandle::opt_u64(unit.unit.mStats))
                .map_or(0, |s| s.fields.mMaxHitPoints as i32);
            return Some((unit.as_handle(), unit.unit.mHitPoints as i32, max));
        }
        None
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ViewedUnits {
    Begin(u32),
    AfterUnview,
}

impl super::player::PlayerQuery for ViewedUnits {
    type Output = (bool, bool);
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        let player = world.player_by_handle(player);
        if let Self::Begin(time) = self {
            crate::app::player_capture::capture_player_state(&world.shared.recording, player, time);
        }
        let Some(p) = player else { return (false, false) };
        let alone = |unit: usize| {
            crate::units::rec::unit_id_in(world, unit as u64).and_then(|id| world.units().holders(id)) == Some(1)
        };
        (alone(p.objects.mViewedUnit.raw()), alone(p.objects.mSelectedViewedUnit.raw()))
    }
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
struct HerdAt {
    index: usize,
    time: Option<u32>,
}

#[cfg(not(test))]
impl super::player::PlayerQuery for HerdAt {
    type Output = Option<HerdTick<crate::astar::objects::HerdSnapshot>>;
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        let lists = world.player_by_handle(player)?.lists.as_deref()?;
        let handle = *lists[super::player_lists::PlayerList::Herds].get(self.index)?;
        crate::astar::objects::HerdSnapshot::inspect(world, handle, self.time)
    }
}

#[cfg(not(test))]
impl LivePlayer<'_> {
    #[track_caller]
    fn observe<Q: super::player::PlayerQuery + Copy>(&self, query: Q) -> Q::Output {
        let mut result = None;
        self.owner.read(std::panic::Location::caller(), &mut |world| result = Some(query.read(world, self.player)));
        result.expect("player tick observation")
    }

    /// Timers and the build queue belong to the installed slot. Resolve it
    /// again after each improvement callback, even if the handle is staged.
    #[track_caller]
    fn edit_slot<R>(&self, edit: impl Fn(&mut crate::world::Player) -> R) -> Option<R> {
        let mut result = None;
        self.owner.write(std::panic::Location::caller(), &mut |world| {
            if let Some(id) = world.player_id_of_addr(self.player as usize) {
                result = world.player_mut(id).map(&edit);
            }
        });
        result
    }
}

#[cfg(not(test))]
impl PlayerTickHost for LivePlayer<'_> {
    type Herd = crate::astar::objects::HerdSnapshot;
    fn healing(&self, ticks: i32) -> Option<(f32, i32)> {
        self.observe(HealClock(ticks))
    }
    fn set_heal_timer(&mut self, value: f32) {
        self.edit_slot(|p| p.saved.mHealTimer = value);
    }
    fn queued_due(&mut self, after: Option<u32>) -> Option<(u32, QueuedStep)> {
        self.edit_slot(|p| next_due(&mut p.fields.mQueued, after, self.tick.elapsed, p.fields.mInstantBuild)).flatten()
    }
    fn queued_finish(&mut self, key: u32, pop: bool) {
        self.edit_slot(|p| {
            let q = &mut p.fields.mQueued;
            if let Some(e) = q.map.get_mut(&key) {
                if pop && !e.1.is_empty() {
                    e.1.remove(0);
                }
                e.0 = 0.0;
            }
        });
    }
    fn queued_remove(&mut self, key: u32) {
        self.edit_slot(|p| {
            let q = &mut p.fields.mQueued;
            q.map.remove(&key);
        });
    }
    fn begin_tick(&self) -> (bool, bool) {
        self.initial_view
    }
    fn selected_view_alone(&self) -> bool {
        self.observe(ViewedUnits::AfterUnview).1
    }
    fn unview(&mut self) {
        crate::units::selection::update_selection(&mut crate::units::group_host::GameGroups, self.player, 0, true);
    }
    fn unselect_viewed(&mut self) {
        crate::units::player_body::set_selected_viewed_unit(&mut crate::units::group_host::GameGroups, self.player, 0);
    }
    fn validate_groups(&mut self) {
        crate::units::group_obj::validate_player(&mut crate::units::group_host::GameGroups, self.player);
    }
    fn herd_count(&self) -> i32 {
        let mut count = 0;
        self.owner.read(std::panic::Location::caller(), &mut |world| {
            let lists =
                world.player_by_handle(self.player).and_then(|p| p.lists.as_deref()).expect("live player for mLists");
            count = lists[super::player_lists::PlayerList::Herds].len() as i32;
        });
        count
    }
    fn game_time(&self) -> u32 {
        self.tick.game_time
    }
    fn herd(&self, index: usize, time: Option<u32>) -> Option<HerdTick<Self::Herd>> {
        self.observe(HerdAt { index, time })
    }
    fn update_herd(&mut self, herd: Self::Herd, time: u32) {
        crate::cp::herd_game::update(self.owner, herd, time);
    }
    fn kill_herd(&mut self, members: &[u64]) {
        crate::units::player_rest::kill_herd_units(&mut crate::units::player_rest::game::Game, members, false);
    }
    fn update_air_traffic(&mut self) {
        crate::units::player_rest::update_air_traffic(&mut crate::units::player_rest::game::Game, self.player);
    }
    fn tick_events(&mut self) {
        crate::units::player_events::tick(self.player, self.tick.elapsed);
    }
    fn apply_improvement(&mut self, key: u32, improvement: u32) {
        if let Some(refs) = crate::units::player::refs_of(self.player) {
            refs.economy(|e| e.apply(key as i32, improvement as i32, false));
        }
    }
    fn advance_improvement(&mut self, key: u32) -> bool {
        crate::units::player::refs_of(self.player).is_some_and(|refs| refs.economy(|e| e.advance(key)))
    }
    fn tick_ms(&self) -> i32 {
        self.tick.tick_ms
    }
    fn heal_amount(&self, epoch: i32) -> i32 {
        use ee_data::{tables::ee_data_world_entry as entry, world_constants::EEWorldConstant as W};
        let amount = entry(W::kWorldWonderHealAmount as u32).mLongValue as i32;
        let step = entry(W::kWorldWonderHealEpochStep as u32).mLongValue as i32;
        let factor = entry(W::kWorldWonderHealEpochFactor as u32).mFloatValue;
        heal_amount(amount, epoch, step, factor)
    }
    fn next_healed(&self, previous: u64) -> Option<(u64, i32, i32)> {
        self.observe(NextHealed(previous))
    }
    fn set_hit_points(&mut self, unit: u64, value: i32) {
        crate::units::eu_body::game::set_hit_points(unit, i64::from(value));
    }
}

/// Start collision scheduling and observe the first occupied player before
/// any update callback. The tick still begins when the roster is empty.
#[derive(Clone, Copy)]
struct BeginTick {
    detection_unit: u32,
    game_time: u32,
    first: Option<u64>,
}

impl BeginTick {
    fn prepare(self, w: &mut crate::World) -> Option<(u64, (bool, bool))> {
        use super::player::PlayerQuery;
        super::tick::begin_unit_tick(w, self.detection_unit);
        let first = self.first?;
        Some((first, ViewedUnits::Begin(self.game_time).read(w, first)))
    }
}

#[cfg(not(test))]
impl PlayerTick {
    /// Only the player count is fixed at entry. A player callback can
    /// change both the next slot and the references on its viewed units.
    pub fn update_units(
        self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        view: crate::world::WorldView<'_>,
        detection_unit: u32,
        step: &mut dyn FnMut(u32, usize),
    ) {
        use super::player::PlayerQuery;
        let mut players = (0..view.num_players() as usize).filter_map(|i| view.player(i).map(|p| p.handle()));
        let begin = BeginTick { detection_unit, game_time: self.game_time, first: players.next() };
        let mut first = None;
        owner.write(std::panic::Location::caller(), &mut |world| first = begin.prepare(world));
        let later = players.map(|player| {
            let mut view = None;
            owner.read(std::panic::Location::caller(), &mut |world| {
                view = Some(ViewedUnits::Begin(self.game_time).read(world, player))
            });
            (player, view.expect("player view"))
        });
        super::tick::run_ordered_units(
            owner,
            first.into_iter().chain(later),
            |(player, initial_view)| update_player(&mut LivePlayer { owner, player, tick: self, initial_view }),
            step,
        );
    }
}

#[cfg(test)]
#[path = "player_tick_tests.rs"]
mod tests;
