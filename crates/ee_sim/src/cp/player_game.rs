//! `EEComputerPlayer`'s members in the game (AI Thread cluster round 7; were EEComputerPlayer.cpp's bodies): the
//! events the player gets (units placed, completed, taken, swapped, stranded, done with a goal, damage, flares,
//! epochs, payments), the tick (`Update` with `EECPNextUpdate`'s bookkeeping), the start, `Clear`, the load's and
//! save's C++ parts with their after-load fixups, `RepairPointers` and the deferred `RestoreManagers`, the
//! experiment timers' and resource state's save blocks, the favourite screener and the hero count. Game-owned
//! operations such as sight capture are typed callbacks. The CPEV
//! and PLCE scopes (TEST ONLY) open here in the original's places. The rules are [`super::player_ops`]. Absent from
//! a test binary.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast)]

use crate::cp::{Change, Selection};
use std::ffi::c_void;

use super::fields::EeCpFields;
use super::file::SaveFile;
use super::lists::EeCpDangerZone;
use super::place_capture::{self as pc, EeCpPlaceScope};
use super::place_game::{self as pg, EeCpPlaceCtx};
use super::player_ops::{self as ops, cpev, plce, FavoriteClass};
use super::save::{self, EeCpLoaded};
use super::{read_unit_in, UnitKey};
use crate::units::player_kind as pk;
use crate::units::player_native::PlayerMutation;
use crate::units::player_save::SaveCtx as Stream;
use crate::world::view::{ClassView, PlayerView, RecordRead, UnitView, WorldView};

use super::player_world as pw;

fn with_player_view<R>(player: u64, f: impl FnOnce(PlayerView<'_>) -> R) -> Option<R> {
    RecordRead::scope(|t| crate::cp::cp_player_view(t, player).map(f))
}

fn with_class_view<R>(class: u64, f: impl FnOnce(ClassView<'_>) -> R) -> Option<R> {
    RecordRead::scope(|t| crate::cp::cp_class_view(t, class).map(f))
}

fn is_node_epoch(world: &crate::World, node: u64) -> bool {
    crate::ids::TechNodeId::from_raw(node)
        .and_then(|n| world.tech().node_data(n))
        .is_some_and(|d| (0..world.tech().epoch_count()).contains(&d.fields.mID))
}

fn ptr_mut<T>(h: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

/// The game of one call: the player's context and its operations.
struct Cp<'a> {
    owner: &'a dyn crate::world::game_hooks::GameWorld,
    ctx: EeCpPlaceCtx,
}

impl<'a> Cp<'a> {
    fn in_world(owner: &'a dyn crate::world::game_hooks::GameWorld, player: u64) -> Cp<'a> {
        Cp { owner, ctx: ctx_of_in(owner, player) }
    }
    fn of(player: u64) -> Cp<'static> {
        Cp::in_world(&crate::astar::world_view::RegisteredWorld, player)
    }
    fn me(&self) -> u64 {
        self.ctx.player
    }
    fn cp_handle(&self) -> crate::ai::CpHandle {
        crate::ai::CpHandle(self.ctx.player)
    }
    fn me_ptr(&self) -> *mut c_void {
        ptr_mut(self.ctx.player)
    }
    fn select<S: Selection, R>(
        &self,
        sel: S,
        read: impl for<'w> FnOnce(&'w crate::World, S::Matched<'w>) -> R,
    ) -> Option<R> {
        self.owner.inspect(|world| sel.select_in(world).map(|matched| read(world, matched)))
    }
    fn read_unit<R>(&self, key: impl Into<UnitKey>, read: impl FnOnce(&crate::World, UnitView<'_>) -> R) -> Option<R> {
        self.owner.inspect(|world| read_unit_in(world, key, read))
    }
    fn read_fields<R>(&self, read: impl FnOnce(&EeCpFields) -> R) -> R {
        self.ctx.read_fields_in(self.owner, read)
    }
    fn edit_fields<R>(&self, edit: impl FnOnce(&mut EeCpFields) -> R) -> R {
        self.ctx.edit_fields_in(self.owner, edit)
    }
    fn with_player<R>(&self, f: impl FnOnce(&crate::world::player::Player) -> R) -> R {
        self.owner
            .inspect(|world| crate::units::player::with_player_in(world, self.ctx.player, f))
            .expect("ee_sim::cp: null player handle")
    }
    #[allow(dead_code)]
    fn with_player_mut<R>(&self, f: impl FnOnce(&mut crate::world::player::Player) -> R) -> R {
        self.owner
            .update(|world| crate::units::player::with_player_mut_in(world, self.ctx.player, f))
            .expect("ee_sim::cp: null player handle")
    }
    fn cp_objects(&self) -> super::objects::EeCpObjects {
        self.with_player(|p| p.computer().expect("ee_sim::cp: a computer player").objects.clone())
    }
    fn observer(&self) -> bool {
        self.with_player(|p| p.rts.mObserverMode)
    }
    /// Collect the list in owner order. Subsequent callbacks can change units,
    /// so keep only generational keys and refresh facts as each key is visited.
    fn own_units(&self) -> Vec<crate::ids::UnitId> {
        self.select(super::Owner::Player(self.me()), |w, owner| {
            PlayerView::from_player(owner).units_in(w).filter_map(|u| u.unit_id()).collect()
        })
        .unwrap_or_default()
    }
    fn cheat_on(&self, cheat: i64) -> bool {
        self.session().switches().cheat_on(self.id(), self.ctx.lobby_options().mDifficulty, cheat as i32)
    }
    fn id(&self) -> u64 {
        self.ctx.player_id as u64
    }
    fn experiment(&self, name: &str) -> bool {
        self.session().switches().experiment(self.id(), name)
    }
    fn next_state(&self) -> *mut c_void {
        self.cp_objects().mNextState.cast()
    }
    fn units_state(&self) -> Option<crate::ai::units_state::UnitsStateId> {
        self.cp_objects().mUnitsState
    }
    fn session(&self) -> &std::sync::Arc<crate::ai::Session> {
        &self.ctx.session
    }
    fn trace_on(&self) -> bool {
        crate::ai::personality::trace_on(self.session())
    }
    /// `EECPUnitsHolds(player, unit)` (`uid` the resolved unit id).
    fn holds_id(&self, uid: Option<crate::ids::UnitId>) -> bool {
        let Some(uid) = uid else { return false };
        self.select(super::Owner::Player(self.me()), |world, player| held_in(world, player, uid)).unwrap_or(false)
    }
    /// Resolve the published attacker and our current reflex settings together.
    /// Naval orders can run callbacks, so a later citizen response reads afresh.
    fn enemy_damage<R>(&self, attacker: i32, read: impl FnOnce(&crate::World, bool) -> R) -> Option<R> {
        self.select(super::Owner::Player(self.me()), |world, owner| {
            let view = WorldView::from_world(world)?;
            if attacker <= 0 || attacker as u64 >= view.num_players() {
                return None;
            }
            let other = view.player(attacker as usize)?;
            if other.handle() == self.me() || PlayerView::from_player(owner).enemy(other.id() as usize) == 0 {
                return None;
            }
            Some(read(world, other.player().is_human()))
        })
        .flatten()
    }
    fn scope(&self, method: u32) -> Scope<'a> {
        Scope::open_in(&self.ctx, self.owner, method, true)
    }
    fn scope_in<'o>(&self, owner: &'o dyn crate::world::game_hooks::GameWorld, method: u32) -> Scope<'o> {
        Scope::open_in(&self.ctx, owner, method, true)
    }
    fn place_scope(&self, method: u32) -> Scope<'a> {
        Scope::open_in(&self.ctx, self.owner, method, false)
    }
    fn place_scope_in<'o>(&self, owner: &'o dyn crate::world::game_hooks::GameWorld, method: u32) -> Scope<'o> {
        Scope::open_in(&self.ctx, owner, method, false)
    }
    fn placement(&self) -> Option<std::sync::Arc<super::placement::EeCpPlacementObj>> {
        self.cp_objects().placement
    }
}

pub fn ctx_of_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) -> EeCpPlaceCtx {
    try_context_in(owner, player).expect("ee_sim::cp: expected a registered computer player")
}

/// The context `EECPPlaceContext` builds, from the player's layout.
pub fn ctx_of(player: u64) -> EeCpPlaceCtx {
    ctx_of_in(&crate::astar::world_view::RegisteredWorld, player)
}

fn try_context_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) -> Option<EeCpPlaceCtx> {
    let mut ctx =
        owner.inspect(|world| super::Owner::Player(player).select_in(world).and_then(|p| context_in(world, p)))?;
    ctx.capture = ctx.session.shared.recording.active();
    Some(ctx)
}

fn context_in(world: &crate::World, player: &crate::world::Player) -> Option<EeCpPlaceCtx> {
    let cp = player.computer()?;
    Some(EeCpPlaceCtx {
        publication: crate::world::view::WorldPublication::from_world(world),
        session: player.ai_session().clone(),
        player: player.as_handle(),
        player_id: player.raw_id(),
        placement: cp.objects.placement.clone(),
        // Capture is queried only after the world borrow ends.
        capture: false,
    })
}

/// A CPEV or PLCE scope (TEST ONLY), closed when dropped.
struct Scope<'a> {
    owner: &'a dyn crate::world::game_hooks::GameWorld,
    s: std::cell::RefCell<Option<EeCpPlaceScope>>,
    events: bool,
}

impl<'a> Scope<'a> {
    fn open_in(
        ctx: &EeCpPlaceCtx,
        owner: &'a dyn crate::world::game_hooks::GameWorld,
        method: u32,
        events: bool,
    ) -> Scope<'a> {
        Scope {
            owner,
            s: std::cell::RefCell::new(pc::scope_begin_in(
                owner,
                &ctx.session.shared.recording,
                ctx.player,
                method,
                events,
            )),
            events,
        }
    }
    fn close_in(mut self, owner: &dyn crate::world::game_hooks::GameWorld) {
        pc::scope_end_in(owner, self.s.get_mut().take(), self.events);
    }
    fn i(&self, w: i64) -> &Self {
        if let Some(s) = self.s.borrow_mut().as_mut() {
            s.word(w as u32);
        }
        self
    }
    fn u(&self, unit: u64) -> &Self {
        if let Some(s) = self.s.borrow_mut().as_mut() {
            s.record_unit_in(self.owner, unit);
        }
        self
    }
    fn state(&self, placement: Option<&super::placement::EeCpPlacementObj>) -> &Self {
        if let Some(s) = self.s.borrow_mut().as_mut() {
            s.record_state(placement);
        }
        self
    }
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        pc::scope_end_in(self.owner, self.s.get_mut().take(), self.events)
    }
}

fn class_of_in<R>(
    owner: &dyn crate::world::game_hooks::GameWorld,
    key: impl Into<UnitKey>,
    f: impl FnOnce(ClassView<'_>) -> R,
) -> Option<R> {
    owner.inspect(|world| read_unit_in(world, key, |world, u| u.class_in(world).map(f))).flatten()
}

fn held_in(world: &crate::World, player: &crate::world::Player, uid: crate::ids::UnitId) -> bool {
    let id = world.units().get(uid).map_or(0, |u| u.rts.mUnitID as i32);
    let Some(key) = player.computer().and_then(|cp| cp.objects.mUnitsState) else { return false };
    world.ai_units_states().get(key).is_some_and(|state| state.held.contains(&id))
}

fn land_building_in(owner: &dyn crate::world::game_hooks::GameWorld, key: impl Into<UnitKey>) -> bool {
    class_of_in(owner, key, |c| c.land_building()).unwrap_or(false)
}

// ---------------------------------------------------------------------------------------------------------------
// The construction and destruction

/// `Init` (both constructors): the record's tuning values, the lists, the placement, `mComputerPlayer`.
fn init_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) {
    let ctx = ctx_of_in(owner, player);
    let player_id = ctx.player_id;
    let behaviors_guard = ee_data::tables::cp_behaviors();
    let behaviors: [super::init::EeCpBehavior; super::init::EE_CP_BEHAVIORS] = std::array::from_fn(|i| {
        let b = behaviors_guard[i];
        super::init::EeCpBehavior {
            unused1: b.mUnused1,
            index: b.mIndex,
            i1_min: b.mIntValue1Min,
            i1_max: b.mIntValue1Max,
            i1: b.mIntValue1,
            i2_min: b.mIntValue2Min,
            i2_max: b.mIntValue2Max,
            i2: b.mIntValue2,
            unused2: b.mUnused2,
            float_min: b.mFloatSliderMin,
            float_max: b.mFloatSliderMax,
            float_scale: b.mFloatSliderScale,
            fv: b.mFloatValue,
            settable: b.mIsSettable,
        }
    });
    drop(behaviors_guard);
    let difficulty = ctx.lobby_options().mDifficulty;
    let level = crate::tech::civ::rules()
        .game_options
        .difficulties
        .get(difficulty as usize)
        .map_or(difficulty as i32, |d| d.ai_level as i32);
    crate::ai::personality::initialize_trace(&ctx.session);
    let cheat = ctx.session.switches().cheat_on(player_id as u64, difficulty, ops::CHEAT_COST as i32);
    // The settings and cheat lookups above may access the World.
    owner
        .update(|world| {
            crate::units::player::with_player_mut_in(world, player, |pl| {
                let cp_state = pl.computer_mut().expect("ee_sim::cp: computer player");
                super::init::init(&mut cp_state.fields, &behaviors, level, player_id as u32, cheat);
                cp_state.fields.mLists = Some(Box::default());
                cp_state.objects.placement = Some(std::sync::Arc::new(super::placement::EeCpPlacementObj::new(player)));
                // `mComputerPlayer = this` (the `EEPlayer` base is at offset 0: EEWorldLayout.cpp checks it)
                pl.objects.mComputerPlayer =
                    crate::units::player_objects::ComputerPlayerHandle::from_ptr(ptr_mut(player));
            })
        })
        .expect("registered computer player");
}

pub fn destroy_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) {
    if let Some(ctx) = try_context_in(owner, player) {
        pg::release_list_entries_in(owner, &ctx);
    }
    let handle = crate::ai::CpHandle(player);
    // the next engine's state and the per-unit state (EECPNextDeleteState, EECPUnitsDelete)
    crate::ai::next_game::retire_scripts_in(owner, handle, crate::ai::units_state::Retirement::Destroy);
}

/// The destructor: the units to kill dereferenced, the centres deleted, the lists dropped; the placement and the
/// engines' states deleted.
pub fn ee_cp_pl_destroy(player: u64) {
    destroy_in(&crate::astar::world_view::RegisteredWorld, player);
}

pub fn construct_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) {
    let computer = Box::new(crate::world::player::ComputerPlayer::new());
    owner
        .update(|world| {
            crate::units::player::with_player_mut_in(world, player, |pl| {
                pl.kind.mKind = crate::units::player_kind::EeUnitsPlayerKindTag::Computer;
                pl.computer = Some(computer);
            })
        })
        .expect("registered player");
    init_in(owner, player);
}

/// Attach computer state to the registered player before invoking its initialization callbacks.
pub fn ee_cp_pl_construct(player: u64) {
    construct_in(&crate::astar::world_view::RegisteredWorld, player);
}

// ---------------------------------------------------------------------------------------------------------------
// The small members

fn set_combat_state_on(p: &mut crate::world::player::Player, state: u32) {
    if state != p.saved.mCombatState {
        p.computer_mut().expect("computer player").fields.mNextEnableTime = 0;
    }
    p.saved.mCombatState = state;
}

pub fn set_citizen_percentage_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, value: f32) {
    let cp = Cp::in_world(owner, player);
    cp.edit_fields(|f| {
        f.mCitizenPercentage = value;
        f.mIsCitizenPercentageSet = true;
    });
}

/// `SetCitizenPercentage`.
pub fn ee_cp_pl_set_citizen_percentage(player: u64, value: f32) {
    set_citizen_percentage_in(&crate::astar::world_view::RegisteredWorld, player, value);
}

fn clock(w: &crate::World) -> u32 {
    WorldView::from_world(w).map_or(0, |v| v.game_time() as u32)
}

/// The world clock is sampled on each side of the centre restore callback.
enum PlayerTimers {
    StartIslandExpansion(u64),
    RestoreAttack(u64),
    FinishRestore(u64, bool),
}

impl PlayerMutation for PlayerTimers {
    type Output = bool;
    fn apply_in(self, world: &mut crate::World) -> bool {
        let player = match self {
            Self::StartIslandExpansion(p) | Self::RestoreAttack(p) | Self::FinishRestore(p, _) => p,
        };
        let now = if matches!(self, Self::FinishRestore(_, false)) { 0 } else { clock(world) };
        let fields = &mut world
            .player_by_handle_mut(player)
            .expect("registered player")
            .computer_mut()
            .expect("computer player")
            .fields;
        match self {
            Self::StartIslandExpansion(_) => {
                fields.mNextIslandExpansionTime = fields.island_expansion_timer().wrapping_mul(60000).wrapping_add(now);
                return fields.lists().centers.is_empty();
            }
            Self::RestoreAttack(_) => fields.rebase_attack_time(now),
            Self::FinishRestore(_, ok) => {
                if ok {
                    fields.rebase_expansion_time(now);
                }
                fields.after_restore(ok);
            }
        }
        false
    }
}

pub fn set_next_attack_time_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, time: u32) {
    let cp = Cp::in_world(owner, player);
    let options = cp.ctx.game_options();
    let epochs = (options.mEpochEnd - options.mEpochStart + 1) as i32;
    let deathmatch = is_deathmatch(&options);
    let (lo, hi) = cp.read_fields(EeCpFields::attack_interval);
    let draw = cp.ctx.session.shared.random.generate_int(lo, hi);
    cp.edit_fields(|f| f.apply_attack_time(time, epochs, deathmatch, draw));
}

/// `SetNextAttackTime`.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_set_next_attack_time(player: u64, time: u32) {
    set_next_attack_time_in(&crate::astar::world_view::RegisteredWorld, player, time);
}

/// `IsDeathmatch`: a deathmatch game (the world's game options: resources 4, not a scenario).
pub fn is_deathmatch(options: &crate::app::options_fields::EeAppOptionsFields) -> bool {
    options.mResources == 4 && !options.mIsScenarioGame
}

pub fn add_resource_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, resource: (i32, i32)) {
    let (index, amount) = resource;
    let cp = Cp::in_world(owner, player);
    pk::own_add_resource(player, index, amount);
    if cp.trace_on() {
        crate::ai::next_game::trace::ee_ai_trace_income(cp.session(), cp.ctx.player_id as u32, index, amount);
    }
    crate::ai::next_game::next_income_in(owner, cp.cp_handle(), index - ops::RESOURCE_FOOD, amount);
}

/// `AddResource`: the player's, the trace's income line, the next engine's view.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_add_resource(player: u64, index: i32, amount: i32) {
    add_resource_in(&crate::astar::world_view::RegisteredWorld, player, (index, amount));
}

/// `TakeResource`: positive amounts only.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_take_resource(player: u64, index: i32, amount: i32) {
    if amount > 0 {
        pk::own_take_resource(player, index, amount);
    }
}

/// `WorkOutPopulation` with its CPEV scope.
fn work_out_population(cp: &Cp<'_>) {
    work_out_population_in(cp, cp.owner);
}

fn work_out_population_in(cp: &Cp<'_>, owner: &dyn crate::world::game_hooks::GameWorld) {
    let s = cp.scope_in(owner, cpev::WORK_OUT_POPULATION);
    pg::work_out_population_in(owner, &cp.ctx);
    s.close_in(owner);
}

fn regroup(cp: &Cp<'_>) {
    regroup_in(cp, cp.owner);
}

fn regroup_in(cp: &Cp<'_>, owner: &dyn crate::world::game_hooks::GameWorld) {
    let s = cp.scope_in(owner, cpev::REGROUP);
    pg::regroup_in(owner, &cp.ctx);
    s.close_in(owner);
}

fn update_groups(cp: &Cp<'_>) {
    update_groups_in(cp, cp.owner);
}

fn update_groups_in(cp: &Cp<'_>, owner: &dyn crate::world::game_hooks::GameWorld) {
    let s = cp.scope_in(owner, cpev::UPDATE_GROUPS);
    pg::update_groups_in(owner, &cp.ctx);
    s.close_in(owner);
}

fn center_count(cp: &Cp<'_>) -> usize {
    cp.read_fields(|f| f.lists().centers.len())
}

pub fn refresh_resource_centers_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) {
    let cp = Cp::in_world(owner, player);
    if center_count(&cp) == 0 {
        regroup(&cp);
    } else {
        update_groups(&cp);
    }
    if center_count(&cp) == 0 {
        regroup(&cp);
    }
}

/// `RefreshResourceCenters`: a regroup when there is no centre, else the groups updated; a regroup again when none
/// is left (RefreshTownGroups is empty since stage 5).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_refresh_resource_centers(player: u64) {
    refresh_resource_centers_in(&crate::astar::world_view::RegisteredWorld, player);
}

pub fn population_limit_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) -> i32 {
    let (ignore_others, pop_cap, active) = owner
        .inspect(|world| {
            crate::units::player::with_player_in(world, player, |p| {
                let f = &p.computer().expect("ee_sim::cp: player is not a computer player").fields;
                (f.mIgnoreOthers, f.mPopulationCap, f.mActive)
            })
        })
        .expect("ee_sim::cp: null player handle");
    if ignore_others {
        let Some(refs) = crate::units::player::refs_of(player) else { return 0 };
        return refs.base_population_limit();
    }
    if pop_cap == 0 && !active {
        let cp = Cp::in_world(owner, player);
        work_out_population(&cp);
        return cp.read_fields(|f| f.mPopulationCap) as i32;
    }
    pop_cap as i32
}

/// `GetPopulationLimit`: EEPlayer's when ignoring the others, else the cap (worked out first when unset and
/// inactive).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_population_limit(player: u64, _arg: i32) -> i32 {
    population_limit_in(&crate::astar::world_view::RegisteredWorld, player)
}

pub fn pending_epoch_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) -> i32 {
    let cp = Cp::in_world(owner, player);
    let s = cp.scope(cpev::PENDING_EPOCH);
    let r = pg::pending_epoch_in(owner, &cp.ctx) as i32;
    s.i(r as i64);
    r
}

/// `EECPPendingEpoch` with its CPEV scope.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_pending_epoch(player: u64) -> i32 {
    pending_epoch_in(&crate::astar::world_view::RegisteredWorld, player)
}

pub fn avoids_enemies_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, unit: u64) -> bool {
    let cp = Cp::in_world(owner, player);
    let s = cp.scope(cpev::AVOIDS_ENEMIES);
    s.u(unit);
    let r = pg::avoids_enemies_in(owner, &cp.ctx, unit);
    s.i(r as i64);
    r
}

/// `AvoidsEnemies` with its CPEV scope.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `unit` is a live complex unit.
pub fn ee_cp_pl_avoids_enemies(player: u64, unit: u64) -> bool {
    avoids_enemies_in(&crate::astar::world_view::RegisteredWorld, player, unit)
}

/// Affordability query parameters for [`can_afford_in`].
pub struct AffordQuery {
    pub node: u64,
    pub unit_type: i32,
    pub count: i32,
}

pub fn can_afford_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, query: AffordQuery) -> bool {
    let (player_id, has_tree, difficulty, session, epoch) = owner
        .inspect(|world| {
            super::Owner::Player(player).select_in(world).map(|p| {
                let difficulty =
                    crate::world::WorldView::from_world(world).map_or(0, |w| w.lobby_options().get().mDifficulty);
                (
                    p.raw_id() as u64,
                    p.objects.mTechnologies.is_some(),
                    difficulty,
                    p.ai_session().clone(),
                    is_node_epoch(world, query.node),
                )
            })
        })
        .expect("ee_sim::cp: null player handle");
    if epoch && has_tree && session.switches().cheat_on(player_id, difficulty, ops::CHEAT_EPOCHS as i32) {
        return true;
    }
    let Some(refs) = crate::units::player::refs_of(player) else { return false };
    refs.base_can_afford(query.node, query.unit_type, query.count)
}

/// `CanAfford` (`EECPNextCanAfford`): an epoch is free with the epochs cheat, else EEPlayer's check.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `node` is 0 or a live tech node.
pub fn ee_cp_pl_can_afford(player: u64, node: u64, unit_type: i32, count: i32) -> bool {
    can_afford_in(&crate::astar::world_view::RegisteredWorld, player, AffordQuery { node, unit_type, count })
}

/// `CanProduce`: an epoch technology always; else EEPlayer's answer, refusing a missing node or one of kind 5.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `reason` is null or a live `UWideString`.
pub fn ee_cp_pl_can_produce(
    player: u64,
    tech: i32,
    class: i32,
    count: i32,
    check_cost: bool,
    wonder_mode: i32,
    reason: Option<&mut ee_base::ustring::EeUWideStringObj>,
) -> bool {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::CAN_PRODUCE);
    s.i(tech as i64).i(class as i64).i(count as i64).i(check_cost as i64).i(wonder_mode as i64);
    let mut r = true;
    if !(0..15).contains(&tech) {
        r = pk::own_can_produce(player, tech, class, count, check_cost, wonder_mode, reason);
        if r {
            r = pw::tech_kind(player, tech).is_some_and(|kind| kind != 5);
        }
    }
    s.i(r as i64);
    r
}

// ---------------------------------------------------------------------------------------------------------------
// The units' events

fn on_unit(cp: &Cp<'_>, ev_kind: i32, unit: u64) {
    if unit != 0 {
        cp.owner.update(|world| crate::ai::units_bind::unit_notice(cp.cp_handle(), ev_kind, unit).apply_in(world));
    }
}

fn unit_added(cp: &Cp<'_>, unit: u64) {
    let s = cp.place_scope(plce::UNIT_ADDED);
    s.u(unit);
    pg::unit_added_in(cp.owner, &cp.ctx, unit);
    s.state(cp.placement().as_deref());
}

pub fn unit_placed_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, unit: u64) {
    let cp = Cp::in_world(owner, player);
    let s = cp.scope(cpev::UNIT_PLACED);
    s.u(unit);
    pk::own_unit_placed(player, unit);
    on_unit(&cp, 3, unit); // created
    if cp.read_fields(|f| f.mActive) {
        unit_added(&cp, unit);
    }
}

/// `UnitPlaced`: the player's, the script's event, the placement while active.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `unit` is a live complex unit.
pub fn ee_cp_pl_unit_placed(player: u64, unit: u64) {
    unit_placed_in(&crate::astar::world_view::RegisteredWorld, player, unit);
}

pub fn unit_completed_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, unit: u64) {
    let cp = Cp::in_world(owner, player);
    let s = cp.scope(cpev::UNIT_COMPLETED);
    s.u(unit);
    pk::own_unit_completed(player, unit);
    on_unit(&cp, 4, unit); // built
    if land_building_in(owner, unit) {
        pg::centers_adopt_in(owner, &cp.ctx, unit);
    }
}

/// `UnitCompleted`: the player's, the script's event, a land building offered to the centres.
///
/// # Safety
/// As [`ee_cp_pl_unit_placed`].
pub fn ee_cp_pl_unit_completed(player: u64, unit: u64) {
    unit_completed_in(&crate::astar::world_view::RegisteredWorld, player, unit);
}

pub fn unit_taken_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, unit: u64, swapped: bool) {
    let cp = Cp::in_world(owner, player);
    let s = cp.scope(cpev::UNIT_TAKEN);
    s.u(unit).i(swapped as i64);
    pk::own_unit_taken(player, unit, swapped);
    if unit != 0 && !swapped {
        crate::ai::units_bind::on_taken_in(owner, cp.cp_handle(), unit);
    }
    let trace = cp.trace_on();
    if trace && !swapped {
        crate::ai::next_game::trace::ee_ai_trace_unit_lost(cp.cp_handle(), unit);
    }
    let next = cp.next_state();
    if trace && !swapped && !next.is_null() {
        crate::ai::next_game::trace_death_in(owner, cp.cp_handle(), unit);
    }
    let Some((uid, ty)) =
        cp.read_unit(unit, |w, u| (u.unit_id(), (!swapped).then(|| u.class_in(w).map(|c| c.unit_type())).flatten()))
    else {
        return;
    };
    if let Some(unit_type) = ty {
        crate::ai::next_game::next_event_add_in(
            owner,
            cp.cp_handle(),
            crate::ai::next_value::ViewEvent { kind: ops::NEXT_EVENT_UNIT_LOST, unit_type: unit_type as i32, count: 1 },
        );
    }
    if uid.is_some_and(|id| land_building_in(owner, id)) {
        pg::centers_release_in(owner, &cp.ctx, unit);
    }
}

/// `UnitTaken`: the player's, the script's, the traces, the next engine's losses, the centres' release.
///
/// # Safety
/// As [`ee_cp_pl_unit_placed`].
pub fn ee_cp_pl_unit_taken(player: u64, unit: u64, swapped: bool) {
    unit_taken_in(&crate::astar::world_view::RegisteredWorld, player, unit, swapped);
}

pub fn units_swapped_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, swaps: &[(u64, u64)]) {
    let cp = Cp::in_world(owner, player);
    let s = cp.scope(cpev::UNITS_SWAPPED);
    s.i(swaps.len() as i64);
    crate::ai::units_bind::on_swaps_in(owner, cp.cp_handle(), swaps);
    for &(_, new) in swaps {
        let class = class_of_in(owner, new, |c| c.handle()).unwrap_or(0);
        if crate::units::uc_is::is_drop_site(class) {
            pg::centers_adopt_in(owner, &cp.ctx, new);
        }
    }
    pk::own_units_swapped(player, swaps);
}

/// `UnitsSwapped`: the script's held set and ids follow the new units; a replacing drop site is offered to the
/// centres; then the player's.
pub fn ee_cp_pl_units_swapped(player: u64, swaps: &[(u64, u64)]) {
    units_swapped_in(&crate::astar::world_view::RegisteredWorld, player, swaps);
}

pub fn unit_stranded_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, unit: u64) {
    let cp = Cp::in_world(owner, player);
    let s = cp.scope(cpev::UNIT_STRANDED);
    s.u(unit);
    crate::units::unit_calls::shims::reference(unit as usize);
    let id = cp.read_unit(unit, |_, u| u.id()).unwrap_or(0xffff_ffff);
    cp.edit_fields(|f| f.lists_mut().kill.push(id));
}

/// `UnitStranded`: the unit referenced and queued to be killed at the next update.
///
/// # Safety
/// As [`ee_cp_pl_unit_placed`].
pub fn ee_cp_pl_unit_stranded(player: u64, unit: u64) {
    unit_stranded_in(&crate::astar::world_view::RegisteredWorld, player, unit);
}

pub fn flare_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, from: u64, pos: (i32, i32)) {
    let cp = Cp::in_world(owner, player);
    if cp.observer() {
        return;
    }
    if cp.units_state().is_some() {
        let id = with_player_view(from, |p| p.id()).unwrap_or(0) as i32;
        crate::ai::units_bind::on_flare_in(owner, cp.cp_handle(), id, pos);
    }
}

/// `FlareReceived`: the seat's Lua AI gets the flare (not in observer mode).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `from` is 0 or a live player.
pub fn ee_cp_pl_flare(player: u64, from: u64, x: i32, y: i32) {
    flare_in(&crate::astar::world_view::RegisteredWorld, player, from, (x, y));
}

pub fn damage_taken_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, hit: (i32, i32), unit: u64) {
    let (attacker, amount) = hit;
    let cp = Cp::in_world(owner, player);
    let s = cp.scope(cpev::DAMAGE_TAKEN);
    s.i(attacker as i64).i(amount as i64).u(unit);
    let (uid, category) =
        cp.read_unit(unit, |w, u| (u.unit_id(), u.class_in(w).map_or(0, |c| c.category() as u32))).unwrap_or_default();
    pk::own_damage_taken(player, attacker, amount);
    crate::ai::units_bind::on_damage_in(
        owner,
        cp.cp_handle(),
        crate::ai::units_bind::DamageNotice { attacker_player: attacker, amount, unit },
    );
    let building = uid.is_some_and(|id| land_building_in(owner, id));
    if building {
        cp.edit_fields(|f| f.mBuildingDamaged = true);
    }
    let complex = uid.and_then(|id| cp.read_unit(id, |w, u| u.complex_unit_handle_in(w))).unwrap_or(0);
    if attacker > 0 && cp.session().switches().naval_flee_on(cp.id()) && !building && complex != 0 {
        let last = cp
            .enemy_damage(attacker, |world, _| {
                if cp.cp_handle().units_in(world).is_some_and(|s| !s.reflex_naval_flee) {
                    return None;
                }
                Some(
                    UnitView::from_world_handle(world, complex)
                        .map_or(0, |u| world.units().handle_of_opt(u.last_attacker_id())),
                )
            })
            .flatten();
        if let Some(last) = last {
            crate::ai::next_game::reflex::ee_ai_next_naval_flee(cp.cp_handle(), unit, last);
        }
    }
    if category == ops::CATEGORY_NAVAL_CITIZEN || category == ops::CATEGORY_LAND_CITIZEN {
        cp.edit_fields(|f| f.mCitizenDamaged = true);
        if !cp.next_state().is_null() && cp.trace_on() {
            crate::ai::next_game::trace_hit_in(owner, cp.cp_handle(), attacker, unit);
        }
        if attacker > 0 && category == ops::CATEGORY_LAND_CITIZEN {
            let response = cp.enemy_damage(attacker, |world, human| {
                let id = UnitView::from_world_handle(world, complex).map(|u| u.id() as i32);
                (human, cp.cp_handle().danger_response(world, id))
            });
            if let Some((human, Some(militia))) = response {
                if human || cp.experiment("flee") || cp.session().switches().militia_on(cp.id()) {
                    crate::ai::next_game::reflex::ee_ai_next_note_danger(
                        cp.cp_handle(),
                        unit,
                        attacker as u32,
                        militia,
                    );
                }
            }
        }
    }
}

/// `DamageTaken`: the player's; the time; the script's event; the building and citizen flags; the naval flee and
/// the danger zones' reflexes.
///
/// # Safety
/// As [`ee_cp_pl_unit_placed`] (`unit` a live unit).
pub fn ee_cp_pl_damage_taken(player: u64, attacker: i32, amount: i32, unit: u64) {
    damage_taken_in(&crate::astar::world_view::RegisteredWorld, player, (attacker, amount), unit);
}

pub fn set_active_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, active: bool) {
    let cp = Cp::in_world(owner, player);
    let s = cp.scope(cpev::SET_ACTIVE);
    s.i(active as i64);
    if active && !cp.read_fields(|f| f.mActive) {
        for unit in cp.own_units() {
            let complex = cp.read_unit(unit, |w, u| u.complex_unit_handle_in(w)).unwrap_or(0);
            if complex != 0 {
                unit_added(&cp, complex);
            }
        }
    }
    cp.edit_fields(|f| f.mActive = active);
}

/// `SetActive`: turning on hands the player's units to the placement.
pub fn ee_cp_pl_set_active(player: u64, active: bool) {
    set_active_in(&crate::astar::world_view::RegisteredWorld, player, active);
}

/// `PayImprovement`: EEPlayer's (the classic's ledger is gone since stage 6).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `class` is 0 or a live class.
pub fn ee_cp_pl_pay_improvement(player: u64, class: u64, improvement: i32) {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::PAY_IMPROVEMENT);
    let unit_type = with_class_view(class, |c| c.unit_type() as i32).unwrap_or(-1);
    s.i(unit_type as i64).i(improvement as i64);
    pk::own_pay_improvement(player, class, improvement);
}

pub fn pay_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, payment: (u64, i32, f32)) {
    let (tech, unit_type, fraction) = payment;
    let cp = Cp::in_world(owner, player);
    let (epoch, before) = cp
        .select(super::Owner::Player(player), |world, p| (is_node_epoch(world, tech), p.saved.mResourceCaps))
        .expect("ee_sim::cp: null player handle");
    if epoch && cp.cheat_on(ops::CHEAT_EPOCHS) {
        return;
    }
    if !cp.trace_on() {
        pk::own_pay(player, tech, unit_type, fraction);
        return;
    }
    pk::own_pay(player, tech, unit_type, fraction);
    let (cost, facts) = cp
        .select(super::Owner::Player(player), |world, owner| {
            let after = owner.saved.mResourceCaps;
            let cost: [i32; 5] = std::array::from_fn(|r| before[r + 2].wrapping_sub(after[r + 2]));
            let facts = crate::tech::tree_objects::from_handle(tech as i64)
                .and_then(|id| world.tech().node_data(id))
                .map(|data| data.fields.mUnitClass)
                .filter(|&made| made > 0)
                .and_then(|made| world.unit_classes().at(made as usize))
                .map(|class| {
                    let f = &class.fields;
                    let military = f.mIsAttackUnit || f.mIsDefenseUnit;
                    (f.mCategory, super::player_world::building(f.mCategory), military)
                });
            (cost, facts)
        })
        .expect("ee_sim::cp: null player handle");
    let kind = ops::pay_kind(epoch, facts);
    let id = cp.ctx.player_id as u32;
    if id < 64 && (0..=7).contains(&kind) && cp.experiment("spending") {
        crate::ai::next_game::trace::trace_spend(cp.session(), id, kind, &cost);
    }
}

/// `Pay`: epoch advances are free with the epochs cheat; with the trace, what the payment bought (TEST ONLY).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `tech` is a live technology.
pub fn ee_cp_pl_pay(player: u64, tech: u64, unit_type: i32, fraction: f32) {
    pay_in(&crate::astar::world_view::RegisteredWorld, player, (tech, unit_type, fraction));
}

// ---------------------------------------------------------------------------------------------------------------
// The goals

/// An idle transport not a script's (the resource manager's TransportIdle): the citizens it was loading stop, and it
/// unloads at its rendezvous; an unloading one that was detached tries its destination again.
fn transport_idle(cp: &Cp<'_>, unit: u64, uid: Option<crate::ids::UnitId>) {
    let goal = uid
        .and_then(|id| cp.read_unit(id, |w, u| (u.active_goal_handle(), u.active_goal_in(w).map(|g| g.0))))
        .unwrap_or((0, None));
    let cargo = || uid.and_then(|id| cp.read_unit(id, |_, u| u.cargo_len())).unwrap_or(0);
    match goal {
        (g, Some(ops::GOAL_LOAD_TRANSPORT)) => {
            if crate::units::goal_obj::invoke(g, crate::units::rust_goal::GoalAction::LoadUnitCount, (0, 0)) as u32 == 0
            {
                return;
            }
            let mut changed = false;
            for cid in cp.own_units() {
                let Some((complex, unit_type)) =
                    cp.read_unit(cid, |w, u| (u.complex_unit_handle_in(w), u.class_in(w).map_or(0, |c| c.unit_type())))
                else {
                    continue;
                };
                if complex == 0 || (unit_type != 0x20 && unit_type != 0x1e0) {
                    continue;
                }
                if crate::units::goal_obj::invoke(g, crate::units::rust_goal::GoalAction::LoadHasUnit, (complex, 0))
                    == 0
                {
                    continue;
                }
                pw::clear_goals(complex);
                pw::start_action(complex, ops::ACTION_IDLE);
                changed = true;
            }
            if changed {
                if cargo() > 0
                    && crate::units::goal_obj::invoke(
                        g,
                        crate::units::rust_goal::GoalAction::Evaluate,
                        (unit, ops::TRIGGER_AT_RENDEZVOUS as u32 as u64),
                    ) != 0
                {
                    let mut data = crate::units::rust_goal::EeUnitsGoalIo::default();
                    crate::units::goal_obj::invoke_io(
                        g,
                        crate::units::rust_goal::GoalAction::LoadFields,
                        (0, 0),
                        &mut data,
                    );
                    let (x, y) = (data.i[0] as i32 as i64, data.i[1] as i32 as i64);
                    crate::units::cu_cargo::unload_cargo_at_tile(
                        &mut crate::units::cu_body::game::Game::default(),
                        unit,
                        x,
                        y,
                        true,
                    );
                }
                pw::clear_goals(unit);
            }
        }
        (g, Some(ops::GOAL_UNLOAD_TRANSPORT)) => {
            let detached =
                uid.and_then(|id| cp.read_unit(id, |_, u| u.complex_fields().mIsDetachedFromAI)).unwrap_or(false);
            if cargo() > 0 && detached {
                // GetUnloadTransport(&x, &y): the goal's own fields
                let mut gio = crate::units::rust_goal::EeUnitsGoalIo::default();
                crate::units::goal_obj::invoke_io(
                    g,
                    crate::units::rust_goal::GoalAction::UnloadFields,
                    (0, 0),
                    &mut gio,
                );
                let new = crate::units::goal_calls::unload(true, unit, [gio.i[0] as i32, gio.i[1] as i32]);
                if crate::units::goal_obj::invoke(new, crate::units::rust_goal::GoalAction::UnloadCanUnload, (0, 0))
                    != 0
                {
                    crate::units::goals::ee_units_unit_queue_goal(unit, new, 0);
                }
            }
        }
        _ => {}
    }
}

/// `SendToNearestBase`: an empty naval, helicopter or space transport to the berth of its nearest dock, airport or
/// space dock, detached from the AI.
fn send_to_nearest_base(cp: &Cp<'_>, unit: u64, uid: Option<crate::ids::UnitId>) {
    let Some(uid) = uid else { return };
    let slot = cp.ctx.player_id as i32;
    let Some((base, class, tile, mut sorted, session)) = cp
        .read_unit(uid, |world, u| {
            let class = u.class_in(world)?;
            let base = match class.category() as u32 {
                ops::CATEGORY_NAVAL_TRANSPORT => ops::TYPE_DOCK,
                ops::CATEGORY_HELICOPTER_TRANSPORT => ops::TYPE_AIRPORT,
                ops::CATEGORY_SPACE_TRANSPORT => ops::TYPE_SPACE_DOCK,
                _ => return None,
            };
            // Like Roster::Slot use the published player list even during loading.
            let tiles = WorldView::from_world(world)
                .and_then(|header| header.player(slot as usize))
                .map(|owner| ops::base_tiles(world, owner, base))
                .unwrap_or_default();
            Some((
                base,
                class.handle(),
                (u.rts_fields().mTileX, u.rts_fields().mTileY),
                tiles,
                crate::units::uu_note::Session::from_world(world),
            ))
        })
        .flatten()
    else {
        return;
    };
    // PlayerUnitsOfType records the unsorted ids, including an empty result.
    {
        let note = crate::units::uu_note::Note::for_session(40, Some(session));
        note.i(base.into()).i(slot.into()).us(&[]);
        note.i(i64::from(sorted.len() as i32)).ids(sorted.iter().map(|u| u.id));
    }
    if sorted.is_empty() {
        return;
    }
    crate::units::msvc_sort::sort_by(&mut sorted, |a, b| {
        ops::tile_distance(tile, a.tile) < ops::tile_distance(tile, b.tile)
    });
    let point = [0.0f32; 3];
    let mut m = [[0.0f32; 4]; 4];
    for (i, row) in m.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    let found = crate::units::uu_ffi::dock_ship_placement(point, class, sorted[0].handle, false, true, &mut m);
    if found {
        let goal = crate::units::goal_calls::ee_units_goal_new_location(
            false, m[0][3], m[1][3], m[2][3], true, false, 0.0, false, 0,
        );
        let queued =
            crate::units::goals::append_and_set_owner(unit, crate::units::goals::QueueEntry { index: 0, goal });
        cp.owner.update(|world| ops::ReturnToBase { unit, queued }.apply_in(world));
    }
}

pub fn unit_goal_done_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, unit: u64) {
    let cp = Cp::in_world(owner, player);
    let s = cp.scope(cpev::UNIT_GOAL_DONE);
    s.u(unit);
    let uid = cp.read_unit(unit, |_, u| u.unit_id()).flatten();
    let goals = || crate::units::goals::queue_len(unit, 0).unwrap_or(0);
    let cargo = || uid.and_then(|id| cp.read_unit(id, |_, u| u.cargo_len())).unwrap_or(0);
    let count = goals();
    let class = uid.and_then(|id| class_of_in(owner, id, |c| c.handle())).unwrap_or(0);
    if crate::units::uc_is::is_transport(class) && !cp.holds_id(uid) {
        transport_idle(&cp, unit, uid);
        if count == 1 && pw::repairable(unit) && cargo() == 0 {
            send_to_nearest_base(&cp, unit, uid);
        }
        if cp.read_unit(unit, |w, u| u.goal_in(w).map(|g| g.0)).flatten() == Some(ops::GOAL_LOAD_TRANSPORT)
            && cargo() == 0
        {
            pw::clear_goals(unit);
        }
    }
    if goals() <= 1 {
        if let Some(group) = owner.update(|world| (IdleUnit { player: cp.cp_handle(), unit, uid }).apply_in(world)) {
            crate::units::group_obj::remove_unit(
                &mut crate::units::group_host::GameGroups,
                ptr_mut(group.to_raw()),
                unit,
            );
        }
    }
}

/// `UnitGoalDone`: transports idled (empty damaged ones sent home), the script's event, a detached unit given back,
/// nearly idle units dropped from their group.
///
/// # Safety
/// As [`ee_cp_pl_unit_placed`].
pub fn ee_cp_pl_unit_goal_done(player: u64, unit: u64) {
    unit_goal_done_in(&crate::astar::world_view::RegisteredWorld, player, unit);
}

struct IdleUnit {
    player: crate::ai::CpHandle,
    unit: u64,
    uid: Option<crate::ids::UnitId>,
}

impl PlayerMutation for IdleUnit {
    type Output = Option<crate::ids::GroupId>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        if self.unit != 0 {
            crate::ai::units_bind::unit_notice(self.player, 5, self.unit).apply_in(world);
        }
        let id = self.uid?;
        let held = world.player_by_handle(self.player.0).is_some_and(|p| held_in(world, p, id));
        ops::finish_idle(world, id, held)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The epochs and the civilization

/// Reset the current epoch's SOL and resolve the reached node on the
/// same tree. The epoch walk itself calls the host outside this edit.
struct ReachEpoch {
    player: u64,
    epoch: i32,
}
struct EpochWalk {
    tree: crate::tech::nodes::BoundTree,
    node: crate::ids::TechNodeId,
}

impl PlayerMutation for ReachEpoch {
    type Output = (bool, Option<EpochWalk>);
    fn apply_in(self, w: &mut crate::World) -> Self::Output {
        if !(0..w.tech().epoch_count()).contains(&self.epoch) {
            return (false, None);
        }
        let walk = (|| {
            let tree = w.player_by_handle(self.player)?.objects.mTechnologies?;
            let loading = WorldView::from_world(w).is_some_and(|v| v.loading_saved_game());
            let tech = w.tech_mut();
            if !loading {
                let epoch = tech.tree_fields(tree).mCurrentEpoch;
                if let Some(node) = tech.tree_get(tree, epoch) {
                    tech.fields_mut(node).mCurrentSOL = 0;
                }
            }
            let id = tech.tree_get(tree, self.epoch)?;
            if !tech.node(id)?.is_epoch() {
                return None;
            }
            Some(EpochWalk { tree: crate::tech::nodes::BoundTree::of_node(w, id)?, node: id })
        })();
        (true, walk)
    }
}

fn enter_epoch_in(cp: &Cp<'_>, owner: &dyn crate::world::game_hooks::GameWorld, epoch: i32, node: Option<EpochWalk>) {
    let s = cp.scope_in(owner, cpev::ENTER_EPOCH);
    s.i(epoch as i64);
    if let Some(node) = node {
        node.tree.walk_in(owner).research_epoch_kind(node.node, 7);
    }
    for kind in [
        super::events::EE_CP_FAVORITE_LAND,
        super::events::EE_CP_FAVORITE_SEA,
        super::events::EE_CP_FAVORITE_AIR,
        super::events::EE_CP_FAVORITE_SPACE,
    ] {
        pg::choose_favorite_in(owner, &cp.ctx, kind);
    }
    pg::retire_obsolete_units_in(owner, &cp.ctx);
    s.close_in(owner);
}

pub fn epoch_reached_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, epoch: i32) {
    let cp = file_player(owner, player);
    let s = cp.scope_in(owner, cpev::EPOCH_REACHED);
    s.i(epoch as i64);
    let (real, node) = owner.update(|w| (ReachEpoch { player, epoch }).apply_in(w));
    if real {
        enter_epoch_in(&cp, owner, epoch, node);
    }
    s.close_in(owner);
}

/// `EpochReached`: the reached epoch's SOL count starts over, a real epoch entered, then the player's.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_epoch_reached(player: u64, epoch: i32) {
    epoch_reached_in(&crate::astar::world_view::RegisteredWorld, player, epoch);
}

struct MediaEpoch(i32);
impl crate::units::player::PlayerQuery for MediaEpoch {
    type Output = Option<(EpochWalk, usize)>;
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        if !(0..world.tech().epoch_count()).contains(&self.0) {
            return None;
        }
        let id = world.player_by_handle(player)?.objects.mTechnologies?;
        let node = world.tech().tree_get(id, self.0).expect("the epoch's node");
        let owner = crate::tech::tree_objects::tree_owner_in(world, id);
        let tree = crate::tech::nodes::BoundTree::of_node(world, node)?;
        Some((EpochWalk { tree, node }, owner as usize))
    }
}

pub fn epoch_media_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, epoch: i32, loaded: bool) {
    use crate::units::player::PlayerQuery;
    let cp = file_player(owner, player);
    let resolved = owner.inspect(|world| MediaEpoch(epoch).read(world, cp.ctx.player));
    if let Some((walk, tree_owner)) = resolved {
        walk.tree.walk_in(owner).epoch_media(walk.node, 7, loaded, tree_owner);
    }
}

/// `EpochMediaLoaded` (`loaded`) and `EpochMediaUnloaded`: a real epoch's kind-7 media, then the player's.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_epoch_media(player: u64, epoch: i32, loaded: bool) {
    epoch_media_in(&crate::astar::world_view::RegisteredWorld, player, epoch, loaded);
}

struct CivilizationChoice {
    scope: Scope<'static>,
    file: Option<&'static [u8]>,
}

fn choose_civilization(cp: &Cp<'_>, owner: &'static dyn crate::world::game_hooks::GameWorld) -> CivilizationChoice {
    let s = cp.scope_in(owner, cpev::CHOOSE_CIVILIZATION);
    let (epoch, waterless, space) = owner
        .inspect(|world| {
            let player = super::Owner::Player(cp.me()).select_in(world)?;
            let epoch = player.objects.mTechnologies.map_or(100000, |id| world.tech().tree_fields(id).mCurrentEpoch);
            let map = WorldView::from_world(world).and_then(|header| header.map());
            let (waterless, space) = map
                .map(|view| {
                    let map = view.as_map();
                    let flags = i64::from(map.fields.mMapCharacteristics);
                    (flags & ops::MAP_WATERLESS == ops::MAP_WATERLESS, map.terrain.is_space_map())
                })
                .unwrap_or_default();
            Some((epoch, waterless, space))
        })
        .expect("registered player");
    let file = pg::choose_civilization_in(owner, &cp.ctx, epoch, waterless, space);
    CivilizationChoice { scope: s, file }
}

// ---------------------------------------------------------------------------------------------------------------
// The tick

fn trace_manager(cp: &Cp<'_>, name: &'static str) -> &'static str {
    crate::ai::trace_line::scope(cp.session(), name)
}

/// The start's trace line (the trace on): the difficulty, the personality, the cheats, the engine.
fn trace_start(cp: &Cp<'_>, owner: &dyn crate::world::game_hooks::GameWorld, entries: &[crate::ai::manifest::Entry]) {
    if !cp.trace_on() {
        return;
    }
    let id = cp.id();
    let (difficulty, cheating, cost100, aggression, extra) = owner.inspect(|w| {
        let f = &w.player_by_handle(cp.me()).expect("registered player").computer().expect("computer player").fields;
        (f.mDifficulty, i32::from(f.mIsCheating), f.scale_cost(100), f.mComputerAggression as i32, f.mExtraResources)
    });
    let cheats = cp.session().switches().cheats(id, cp.ctx.lobby_options().mDifficulty);
    let extra = if cheats & ops::CHEAT_EXTRA as i32 != 0 { extra } else { 0 };
    let engine = crate::ai::next_game::engine_name_in(owner, cp.cp_handle());
    let entry = crate::ai::manifest::find_id(entries, &engine).map(|index| &entries[index]);
    let sees_all = entry.is_some_and(|e| e.sees_all);
    let fills = entry.is_some_and(|e| e.fills_garrison);
    let sees_all = if sees_all { " sees_all=1" } else { "" };
    let fills = if fills { " fills_garrison=1" } else { "" };
    let exp = cp.session().switches().experiment_names(id);
    let mut text = format!(
        "difficulty={difficulty} personality={} cheats={} cheating={cheating} cost100={cost100} extra={extra} aggression={aggression} demand={} exp={} engine=",
        String::from_utf8_lossy(&cp.session().switches().rule(id).id),
        crate::ai::switches::cheat_names(cheats),
        i32::from(cp.session().switches().demand_split_on(id)),
        exp.to_string_lossy(),
    )
    .into_bytes();
    text.extend_from_slice(&engine);
    text.extend_from_slice(sees_all.as_bytes());
    text.extend_from_slice(fills.as_bytes());
    crate::ai::trace_line::trace_out(crate::ai::CpHandle(cp.me()), None, b"start", &text);
}

/// `EECPNextUpdate`: the bookkeeping the classic tick did first (a pending regroup, the combat state's decay, the
/// population cap), then the engine's tick.
fn next_update(cp: &Cp<'_>, time: u32, scripts: crate::ai::next_game::ScriptInputs<'_>) {
    crate::ai::next_game::next_state_get(cp.me_ptr());
    let (ready, regroup_pending) = scripts.owner.inspect(|w| {
        let p = w.player_by_handle(cp.me()).expect("registered player");
        let computer = p.computer().expect("computer player");
        (computer.objects.placement.is_some() && p.objects.mTechnologies.is_some(), computer.fields.mRegroupPending)
    });
    if !ready {
        return;
    }
    if regroup_pending {
        update_groups_in(cp, scripts.owner);
        scripts.owner.update(|w| {
            w.player_by_handle_mut(cp.me())
                .expect("registered player")
                .computer_mut()
                .expect("computer player")
                .fields
                .mRegroupPending = false;
        });
    }
    let (combat, attacks, damaged) = scripts.owner.inspect(|w| {
        let p = w.player_by_handle(cp.me()).expect("registered player");
        (p.saved.mCombatState, p.fields.mNumAttacks, p.computer().expect("computer player").fields.mLastDamagedTime)
    });
    if combat == 2 && attacks == 0 && time.wrapping_sub(damaged as u32) > 60000 {
        scripts.owner.update(|w| {
            let p = w.player_by_handle_mut(cp.me()).expect("registered player");
            set_combat_state_on(p, 1);
            let f = &mut p.computer_mut().expect("computer player").fields;
            f.mBuildingDamaged = false;
            f.mCitizenDamaged = false;
        });
    }
    let due_population = scripts.owner.inspect(|w| {
        let f = &w.player_by_handle(cp.me()).expect("registered player").computer().expect("computer player").fields;
        time >= f.mNextPopulationTime as u32
    });
    if due_population {
        work_out_population_in(cp, scripts.owner);
        scripts.owner.update(|w| {
            w.player_by_handle_mut(cp.me())
                .expect("registered player")
                .computer_mut()
                .expect("computer player")
                .fields
                .mNextPopulationTime = time.wrapping_add(60000) as _;
        });
    }
    crate::ai::next_game::ee_ai_next_update(cp.session(), cp.cp_handle(), time, scripts);
}

/// Owned facts captured when the schedule selects an active seat.
pub(crate) struct ScheduledPlayer {
    ctx: EeCpPlaceCtx,
    starting: bool,
    observer: bool,
}

impl ScheduledPlayer {
    pub(crate) fn active_in(world: &crate::World, player: u64) -> Option<Self> {
        if player == 0 {
            return None;
        }
        let p = world.player_by_handle(player).expect("registered player");
        let fields = &p.computer().expect("computer player").fields;
        fields.mActive.then(|| Self {
            ctx: context_in(world, p).expect("computer player"),
            starting: !fields.mIsStarted,
            observer: p.rts.mObserverMode,
        })
    }
}

/// The first update may need a game or user file. Keep the capture scope
/// open across that load, without retaining any World references.
pub(crate) struct Update {
    cp: Cp<'static>,
    saved: &'static str,
    starting: bool,
    choice: Option<CivilizationChoice>,
}

impl Update {
    pub(crate) fn prepare(seat: ScheduledPlayer, scripts: crate::ai::next_game::ScriptInputs<'_>) -> Self {
        let ScheduledPlayer { mut ctx, starting, observer } = seat;
        let player = ctx.player;
        ctx.capture = ctx.session.shared.recording.active();
        let cp = Cp { owner: scripts.owner, ctx };
        let saved = trace_manager(&cp, "cp");
        pc::ee_cp_capture_thread(&cp.ctx.session.shared.recording);
        let mut choice = None;
        if starting {
            if !observer {
                crate::ai::next_game::ee_ai_next_prepare(cp.session(), cp.cp_handle(), scripts);
            }
            if cp.cheat_on(ops::CHEAT_REVEAL) {
                crate::units::tile_sight_host::explore_unseen(player);
            }
            trace_start(&cp, scripts.owner, scripts.catalog);
            let regroup_islands =
                scripts.owner.update(|world| PlayerTimers::StartIslandExpansion(player).apply_in(world));
            if regroup_islands {
                regroup_in(&cp, scripts.owner);
            }
            if cp.ctx.lobby_options().mLoadType == 0 {
                choice = Some(choose_civilization(&cp, scripts.owner));
            }
        }
        Self { cp, saved, starting, choice }
    }

    pub(crate) fn civilization_file(&self) -> Option<(u64, &'static [u8])> {
        Some((self.cp.me(), self.choice.as_ref()?.file?))
    }

    pub(crate) fn finish(self, time: u32, scripts: crate::ai::next_game::ScriptInputs<'_>, profiled: bool) {
        let Self { cp, saved, starting, choice } = self;
        let player = cp.me();
        if starting {
            if let Some(CivilizationChoice { scope, file }) = choice {
                let civ_bytes = scripts.owner.update(|w| {
                    let p = w.player_by_handle_mut(player).expect("registered player");
                    if let Some(name) = file {
                        // As before, remember the selection even if the file couldn't be loaded.
                        p.names.mCivilizationFile.assign_bytes(name);
                    }
                    p.names.mCivilizationFile.bytes_vec()
                });
                scope.i(ops::civ_hash(&civ_bytes) as i32 as i64);
                scope.close_in(scripts.owner);
            }
            let extra = cp.cheat_on(ops::CHEAT_EXTRA);
            scripts.owner.update(|w| {
                let p = w.player_by_handle_mut(player).expect("registered player");
                let bonus =
                    if extra { p.computer().expect("computer player").fields.mExtraResources as i32 } else { 0 };
                let caps = &mut p.saved.mResourceCaps;
                caps[ops::RESOURCE_GOLD] = caps[ops::RESOURCE_GOLD].wrapping_add(bonus);
                caps[ops::RESOURCE_IRON] = caps[ops::RESOURCE_IRON].wrapping_add(bonus);
                p.computer_mut().expect("computer player").fields.mIsStarted = true;
            });
        }
        let can_update = scripts.owner.inspect(|w| {
            w.player_by_handle(player).is_some_and(|owner| {
                !owner.rts.mObserverMode && PlayerView::from_player(owner).first_unit_in(w).is_some()
            })
        });
        if can_update {
            let outer = trace_manager(&cp, "next");
            next_update(&cp, time, scripts);
            trace_manager(&cp, outer);
        }
        // the list read again at every step: the host's kill reaches the player
        let kills = scripts.owner.inspect(|world| kill_list(world, player).len());
        let resolve = |i: usize| {
            scripts.owner.inspect(|world| {
                let id = kill_list(world, player)[i];
                crate::units::ffi::UnitLookup::Live.resolve_in(world, id) as u64
            })
        };
        for i in (0..kills).rev() {
            let unit = resolve(i);
            crate::units::unit_calls::game::kill(unit, true, false, false);
            let unit = resolve(i);
            crate::units::unit_calls::shims::dereference(unit as usize);
        }
        if profiled {
            // A debug handler may observe the schedule. Keep its old cursor
            // until the caller has restored the trace and emitted the line.
            scripts.owner.update(|w| {
                w.player_by_handle_mut(player)
                    .expect("registered player")
                    .computer_mut()
                    .expect("computer player")
                    .fields
                    .lists_mut()
                    .kill
                    .clear()
            });
        } else {
            scripts.owner.write(std::panic::Location::caller(), &mut |world| {
                crate::ai::next_game::schedule::FinishSeat { clear_kills: Some(player), time }.apply_in(world);
            });
        }
        trace_manager(&cp, saved);
    }
}

fn kill_list(world: &crate::World, player: u64) -> &[u32] {
    &world.player_by_handle(player).expect("registered player").computer().expect("computer player").fields.lists().kill
}

pub fn clear_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) {
    let cp = Cp::in_world(owner, player);
    pk::own_clear(player);
    pg::centers_delete_in(owner, &cp.ctx);
    cp.edit_fields(|f| f.mIsStarted = false);
    {
        let s = cp.place_scope(plce::RESET);
        pg::placement_reset_in(owner, &cp.ctx);
        s.state(cp.placement().as_deref());
    }
    cp.edit_fields(|f| f.lists_mut().zones.clear());
}

/// `Clear`: the player's, the centres deleted, not started, the placement reset, no danger zones.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_clear(player: u64) {
    clear_in(&crate::astar::world_view::RegisteredWorld, player);
}

// ---------------------------------------------------------------------------------------------------------------
// RepairPointers and the deferred restores

/// A load's pending computer managers. The pass owns the queue and consumes
/// it before any of the corresponding players can be released.
#[derive(Default)]
pub struct DeferredManagers(Vec<(u64, i32)>);

impl DeferredManagers {
    pub fn restore_in(self, owner: &dyn crate::world::game_hooks::GameWorld, version: (u32, u32)) {
        for (player, result) in self.0 {
            restore_managers(&Cp::in_world(owner, player), version, result);
        }
    }

    pub fn restore(self, version: (u32, u32)) {
        self.restore_in(&crate::astar::world_view::RegisteredWorld, version);
    }
}

pub fn repair_managers_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    ctx: EeCpPlaceCtx,
    version: (u32, u32),
    result: i32,
    deferred: Option<&mut DeferredManagers>,
) -> i32 {
    let player = ctx.player;
    let cp = Cp { owner, ctx };
    if let Some(queue) = deferred {
        queue.0.push((player, result));
        result
    } else {
        restore_managers(&cp, version, result)
    }
}

/// Use the pre-repair placement context when restoring immediately. A deferred
/// restore resolves the player again after every player's towns are available.
pub fn repair_managers(
    ctx: EeCpPlaceCtx,
    version: (u32, u32),
    result: i32,
    deferred: Option<&mut DeferredManagers>,
) -> i32 {
    repair_managers_in(&crate::astar::world_view::RegisteredWorld, ctx, version, result, deferred)
}

fn placement_restore(cp: &Cp<'_>) -> i32 {
    let s = cp.place_scope(plce::RESTORE);
    let r = pg::placement_restore_in(cp.owner, &cp.ctx) as i32;
    s.i(r as i64).state(cp.placement().as_deref());
    r
}

/// The rest of RepairPointers: the placement, the centres, the timers, the favourites, the stranded units.
fn restore_managers(cp: &Cp<'_>, (major, minor): (u32, u32), result: i32) -> i32 {
    let s = cp.scope(cpev::RESTORE_MANAGERS);
    s.i(major as i64).i(minor as i64).i(result as i64);
    let mut r = result;
    if r == 0 {
        r = placement_restore(cp);
    }
    if r == 0 {
        cp.owner.update(|world| {
            PlayerTimers::RestoreAttack(cp.me()).apply_in(world);
        });
        r = pg::centers_restore_in(cp.owner, &cp.ctx, (major as u32, minor as u32)) as i32;
    }
    cp.owner.update(|world| {
        PlayerTimers::FinishRestore(cp.me(), r == 0).apply_in(world);
    });
    pg::restore_favorites_in(cp.owner, &cp.ctx);
    cp.edit_fields(|f| f.mSeed = (cp.ctx.player_id % 10) as _);
    for unit in cp.own_units() {
        let facts = cp.read_unit(unit, |w, u| {
            let c = u.class_in(w);
            (
                u.handle(),
                u.tile_xy().0 as i32,
                u.complex_unit_handle_in(w) != 0,
                u.tile_in(w).map(|t| t.terrain_type()),
                c.map_or(0, |c| c.unit_type()) as u32,
                c.map_or(0, |c| c.domains()),
                c.is_some_and(|c| c.unit_class().fields.mIsProjectile),
            )
        });
        let Some((unit, x, complex, terrain, unit_type, domains, projectile)) = facts else { continue };
        if ops::stranded(x, complex, terrain, unit_type, domains, projectile, || {
            pw::can_move_on(unit, ops::TERRAIN_CLIFF as i32)
        }) {
            use crate::units::player_lists::{player_op, ListOp, PlayerList};
            player_op(cp.me(), PlayerList::Stranded, ListOp::Add(unit));
        }
    }
    cp.edit_fields(|f| f.old_expansion_timers(u32::from(major > 0), minor as u32));
    s.i(r as i64);
    r
}

// ---------------------------------------------------------------------------------------------------------------
// The load and the save

/// `new EECPPlacement(player)` into `placement`: no town centre tile, a new Rust placement.
/// `EECPPlacement::Load` and `Save`: the town centre tile (U2DPoint's own: x, then y while the result is 0; 4 when
/// the file is closed), in its PLCE scope (TEST ONLY: a load records the result and the state after, a save the state
/// before and the result).
fn placement_file(c: &SaveCtx<'_>, load: bool) -> i32 {
    let cp = &c.cp;
    let placement = cp.ctx.placement.clone();
    let s = cp.place_scope_in(c.owner, if load { plce::LOAD } else { plce::SAVE });
    if !load {
        s.state(placement.as_deref());
    }
    let mut result = 4;
    if ee_base::fs::CppFile(ptr_mut(c.file)).is_open() {
        let mut file = Stream(c.file as usize);
        let mut sf = super::file::SaveFile::new(&mut file);
        for k in 0..2 {
            let cur = cp.ctx.town_tile().map_or(0, |t| t[k]);
            if load {
                let (r, v) = sf.read_long(cur);
                result = r;
                cp.ctx.town_access(Some((k, v)));
            } else {
                result = sf.write_long(cur);
            }
            if result != 0 {
                break;
            }
        }
    }
    s.i(i64::from(result));
    if load {
        s.state(placement.as_deref());
    }
    s.close_in(c.owner);
    result
}

/// The save's callback context: the player and its file.
struct SaveCtx<'a> {
    owner: &'a dyn crate::world::game_hooks::GameWorld,
    cp: Cp<'a>,
    file: u64,
    major: u32,
    minor: u32,
}

impl save::Sections for SaveCtx<'_> {
    fn load_placement(&mut self, _: &mut SaveFile) -> i32 {
        placement_file(self, true)
    }
    fn save_placement(&mut self, _: &mut SaveFile) -> i32 {
        placement_file(self, false)
    }
    fn town_tile(&self) -> [i32; 2] {
        self.cp.ctx.town_tile().unwrap_or_default()
    }
    fn set_town_tile(&mut self, tile: [i32; 2]) {
        self.cp.ctx.set_town_tile(tile);
    }
    fn load_center(&mut self, file: &mut SaveFile) -> i32 {
        pg::center_load_in(self.owner, &self.cp.ctx, file, (self.major, self.minor))
    }
    fn save_center(&mut self, file: &mut SaveFile, index: usize) -> i32 {
        pg::center_save_at_in(self.owner, &self.cp.ctx, index, file, (self.major, self.minor))
    }
}

/// Reacquire the player from the chunk's owner before each file phase.
/// The player callbacks between phases may have changed its fields.
fn file_player<'a>(owner: &'a dyn crate::world::game_hooks::GameWorld, player: u64) -> Cp<'a> {
    let mut ctx = None;
    owner.read(std::panic::Location::caller(), &mut |world| {
        ctx = world.player_by_handle(player).and_then(|p| context_in(world, p));
    });
    let mut ctx = ctx.expect("registered computer player");
    ctx.capture = ctx.session.shared.recording.active();
    Cp { owner, ctx }
}

fn file_snapshot(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) -> (u32, EeCpFields) {
    let mut snapshot = None;
    owner.read(std::panic::Location::caller(), &mut |world| {
        let p = world.player_by_handle(player).expect("registered player");
        snapshot = Some((clock(world), p.computer().expect("computer player").fields.clone()));
    });
    snapshot.expect("player file snapshot")
}

/// `Save`: the player's, then ee_sim::cp::save's block.
pub fn ee_cp_pl_save(
    owner: &dyn crate::world::game_hooks::GameWorld,
    player: u64,
    major: u32,
    minor: u32,
    file: u64,
) -> i32 {
    let cp = file_player(owner, player);
    let r = crate::units::player_save::player_save(
        owner,
        player,
        crate::units::player_save::SaveFile { file: file as usize, major, minor },
    );
    let (now, snapshot) = file_snapshot(owner, player);
    let mut stream = Stream(file as usize);
    let mut c = SaveCtx { owner, cp, file, major, minor };
    let mut sf = SaveFile::new(&mut stream);
    save::save(&mut c, &mut sf, &snapshot, major, minor, now, r)
}

/// `Load`: the player's, then ee_sim::cp::save's block; the favourites and their history and the running values
/// put back at the first tick (the load's EnterEpoch picks new favourites after this).
pub fn ee_cp_pl_load(
    owner: &dyn crate::world::game_hooks::GameWorld,
    player: u64,
    major: u32,
    minor: u32,
    file: u64,
    game: impl crate::tech::nodes::TechGame + 'static,
) -> i32 {
    let cp = file_player(owner, player);
    let r = crate::units::player_save::player_load(
        owner,
        player,
        crate::units::player_save::SaveFile { file: file as usize, major, minor },
        game,
    );
    let mut stream = Stream(file as usize);
    let mut c = SaveCtx { owner, cp, file, major, minor };
    let mut loaded = EeCpLoaded::default();
    let mut sf = SaveFile::new(&mut stream);
    // File operations call the live placement and centre handlers. Never borrow
    // the world across them, and retain their changes even on a partial load.
    let (_, mut snapshot) = file_snapshot(owner, player);
    let r = save::load(&mut c, &mut sf, &mut snapshot, major, minor, r, &mut loaded);
    let mut change = Some(save::LoadedPlayer { player, snapshot, loaded, live: save::has_live_state(major, minor) });
    let mut pending = None;
    owner.write(std::panic::Location::caller(), &mut |world| {
        pending = Some(change.take().expect("one player load").apply_in(world));
    });
    pending.expect("loaded player").enqueue();
    r
}

/// Pending work to apply on the first tick after loading a computer player's state.
pub enum LoadedCpBlock {
    Timers,
    Claims(Vec<Vec<EeCpDangerZone>>),
}

/// Applies loaded danger zones to live computer players on the first tick after load.
pub fn apply_loaded_zones(w: &mut crate::World, zones: Vec<Vec<EeCpDangerZone>>) {
    for (p, z) in zones.into_iter().enumerate() {
        if let Some(pid) = crate::ids::PlayerId::from_index(p) {
            if let Some(cp) = w.computer_player_mut(pid) {
                cp.fields.lists_mut().zones = z;
            }
        }
    }
}

/// Persist experiment timers without changing the active timers on load.
pub fn experiment_timers(world: &mut crate::World, file: u64, load: bool) -> (i32, Option<LoadedCpBlock>) {
    let mut stream = Stream(file as usize);
    let mut sf = SaveFile::new(&mut stream);
    if !load {
        return (super::timers::save_timers(&mut sf, &world.cp_timers.running), None);
    }
    let (r, t) = super::timers::load_timers(&mut sf);
    if let Some(t) = t {
        world.cp_timers.loaded = Some(t);
    }
    (r, (r == 0).then_some(LoadedCpBlock::Timers))
}

/// Resource claims and danger zones share a block and are applied together.
pub fn resource_state(world: &mut crate::World, file: u64, load: bool) -> (i32, Option<LoadedCpBlock>) {
    let mut stream = Stream(file as usize);
    let mut sf = SaveFile::new(&mut stream);
    if !load {
        let running = world.cp_timers.running;
        let n = player_count(world);
        let r = super::timers::save_resource_state(&mut sf, &running, n, |index| {
            crate::ids::PlayerId::new(index as u8)
                .and_then(|pid| world.computer_player(pid))
                .map_or(&[], |cp| cp.fields.lists().zones.as_slice())
        });
        return (r, None);
    }
    let mut zones = Vec::new();
    let (r, claims) = super::timers::load_resource_state(&mut sf, &mut zones);
    if claims.is_some() {
        world.cp_timers.claims = claims;
    }
    (r, (r == 0).then_some(LoadedCpBlock::Claims(zones)))
}

/// The runtime RTS player count, which may differ from occupied simulation slots during load.
pub(super) fn player_count(world: &crate::World) -> u32 {
    WorldView::from_world(world).map_or(0, |w| w.num_players() as u32)
}

// ---------------------------------------------------------------------------------------------------------------
// The favourite screener and the hero count

/// `EEAIFOFavoriteUnitScreener`: resolve the player's class and builder
/// technologies in slot order. Only the subsequent obsolescence walks and
/// the recorded count of existing builders need to re-enter the game.
pub(super) fn favorite_candidates_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    ctx: &EeCpPlaceCtx,
    domain_kind: i32,
    epoch: i32,
) -> Vec<(i32, i32)> {
    struct Candidate {
        kind: i32,
        unit_type: i32,
        node_obsolete: bool,
        first: i32,
        builder: Option<bool>,
        eligible: bool,
    }

    let candidates = owner
        .inspect(|w| {
            super::Owner::Player(ctx.player).select_in(w).map(|player| {
                let mut candidates = Vec::new();
                let Some(tree) = player.objects.mTechnologies else { return candidates };
                let tech = w.tech();
                let epoch = if (0..tech.epoch_count()).contains(&epoch) { epoch } else { 0 };
                for (_, class) in w.classes() {
                    let f = &class.fields;
                    if !f.mIsEnabled {
                        continue;
                    }
                    let facts = FavoriteClass {
                        epoch: f.mEpoch,
                        max_velocity: f.mMaxVelocity,
                        attack: f.mAttack,
                        category: f.mCategory,
                        domains: f.mDomains,
                        ai_kind: f.mAIKind,
                        calamity_powers: f.mHasCalamityPowers,
                        conversion_rate: f.mConversionRate,
                        priest: f.is_priest(),
                        ammo_type: f.mAmmoType,
                        medic: f.mIsMedic,
                        transport: f.is_transport(),
                        family: f.mFamily,
                        flies_over: crate::units::cls_dispatch::flies_over(f.mCategory as usize, f.mDomains),
                        unit_type: f.mUnitType,
                    };
                    if !ops::screen_class(&facts, epoch, 0) {
                        continue;
                    }
                    let domain = ops::domain(&facts);
                    let kind = match domain {
                        ops::Domain::Air => super::events::EE_CP_FAVORITE_AIR,
                        ops::Domain::Sea => super::events::EE_CP_FAVORITE_SEA,
                        ops::Domain::Space => super::events::EE_CP_FAVORITE_SPACE,
                        ops::Domain::Land => super::events::EE_CP_FAVORITE_LAND,
                    };
                    if domain_kind != kind {
                        continue;
                    }
                    let Some(node) = tech.tree_get(tree, f.mTechnology as i32) else { continue };
                    let first = tech.node_data(node).map_or(0, |data| data.unit_class(0));
                    let builder = usize::try_from(first)
                        .ok()
                        .and_then(|index| w.unit_classes().at(index))
                        .and_then(|b| tech.tree_get(tree, b.fields.mTechnology as i32))
                        .map(|id| tech.is_obsolete(id) || tech.fields(id).mScenEditorObsoleted);
                    let eligible = ops::is_favorite(&facts, domain, |set| {
                        let set = set as i32 as usize;
                        (!crate::app::unit_sets::is_empty_in(w, set))
                            .then(|| crate::app::unit_sets::contains_in(w, set, facts.unit_type))
                    });
                    candidates.push(Candidate {
                        kind: f.mAIKind as i32,
                        unit_type: f.mUnitType as i32,
                        node_obsolete: tech.is_obsolete(node) || tech.fields(node).mScenEditorObsoleted,
                        first,
                        builder,
                        eligible,
                    });
                }
                candidates
            })
        })
        .unwrap_or_default();

    let cp = Cp { owner, ctx: ctx.clone() };
    candidates
        .into_iter()
        .filter_map(|c| {
            // Even a class excluded by its unit set still performs the original
            // technology checks and, if applicable, the PLCE count.
            if c.node_obsolete {
                return None;
            }
            let builder_obsolete = c.builder?;
            if builder_obsolete && count_own(&cp, c.first) <= 0 {
                return None;
            }
            c.eligible.then_some((c.kind, c.unit_type))
        })
        .collect()
}

/// `EECPCountOwn` with its PLCE scope.
fn count_own(cp: &Cp<'_>, unit_type: i32) -> i32 {
    let s = cp.place_scope(plce::COUNT_OWN);
    s.i(unit_type as i64);
    let r = pg::count_own_in(cp.owner, &cp.ctx, unit_type);
    s.i(r as i64);
    r
}

pub fn hero_count_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    player: u64,
    by_class: bool,
    requests: bool,
) -> i32 {
    owner
        .inspect(|w| {
            super::Owner::Player(player).select_in(w).map(|owner| count_heroes_in(w, owner, by_class, requests))
        })
        .unwrap_or(0)
}

/// `GetHeroCount`: the player's heroes by class (`by_class`) plus what its land buildings make (`requests`).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_hero_count(player: u64, by_class: bool, requests: bool) -> i32 {
    hero_count_in(&crate::astar::world_view::RegisteredWorld, player, by_class, requests)
}

fn count_heroes_in(w: &crate::World, owner: &crate::world::Player, by_class: bool, requests: bool) -> i32 {
    let hero = |class: i64| {
        class > 0
            && u16::try_from(class)
                .ok()
                .and_then(|id| w.class(crate::ids::ClassId::new(id)))
                .is_some_and(|c| c.fields.mAIKind == ops::AI_KIND_HERO)
    };
    let makes_hero = |tech: i64| {
        owner
            .objects
            .mTechnologies
            .and_then(|tree| w.tech().tree_get(tree, tech as i32))
            .and_then(|id| w.tech().node_data(id))
            .is_some_and(|d| hero(i64::from(d.fields.mUnitClass)))
    };
    // The total is additive. Count each matching class once per live unit
    // while walking the list, and query only the buildings' actual queues.
    let mut count = 0i32;
    for unit in PlayerView::from_player(owner).units_in(w) {
        if by_class
            && unit.class_in(w).is_some_and(|c| {
                ops::hero_walk_counts(
                    unit.complex_unit_handle_in(w) != 0,
                    unit.hit_points() as i32,
                    c.category() as u32,
                    c.unit_type() as u32,
                ) && hero(c.unit_type() as i64)
            })
        {
            count = count.wrapping_add(1);
        }
        if !requests {
            continue;
        }
        let Some(builder) = unit.complex_unit_in(w) else { continue };
        if !builder.class_in(w).is_some_and(|k| k.land_building()) {
            continue;
        }
        let current = builder.current_research();
        if current != ops::TECH_NONE as i64 && makes_hero(current) {
            count = count.wrapping_add(1);
        }
        for i in (0..builder.build_queue_len()).rev() {
            if builder.build_queue_technology(i).is_some_and(makes_hero) {
                count = count.wrapping_add(1);
            }
        }
    }
    count
}
