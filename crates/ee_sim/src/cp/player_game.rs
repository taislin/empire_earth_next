//! `EEComputerPlayer`'s members in the game (AI Thread cluster round 7; were EEComputerPlayer.cpp's bodies): the
//! events the player gets (units placed, completed, taken, swapped, stranded, done with a goal, damage, flares,
//! epochs, payments), the tick (`Update` with `EECPNextUpdate`'s bookkeeping), the start, `Clear`, the load's and
//! save's C++ parts with their after-load fixups, `RepairPointers` and the deferred `RestoreManagers`, the
//! experiment timers' and resource state's save blocks, the favourite screener and the hero count. The class keeps
//! its vtable: each member is one call here, and what only C++ holds (EEPlayer's own members, the goals, the
//! placement's file part, the tech tree's epochs) is one `ee_cp_player_host` case each (EE_CP_PLAYER_*). The CPEV
//! and PLCE scopes (TEST ONLY) open here in the original's places. The rules are [`super::player_ops`]. Absent from
//! a test binary.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast)]

use std::ffi::{c_void, CStr};

use super::fields::EeCpFields;
use super::lists::EeCpDangerZone;
use super::place_capture::{self as pc, EeCpPlaceScope};
use super::place_game::{self as pg, EeCpPlaceCtx, EeCpPlaceIo};
use super::player_ops::{self as ops, cpev, plce, FavoriteClass};
use super::save::{self, EeCpLoaded};
use super::timers::{EE_CP_STATE_PUSH_PLAYER, EE_CP_STATE_PUSH_ZONE, EE_CP_STATE_ZONE, EE_CP_STATE_ZONES};
use crate::app::capture_record;
use crate::units::player_kind as pk;
use crate::units::player_save::{
    EeUnitsPlayerSaveFn, EeUnitsPlayerSaveIo, EE_UNITS_PLAYER_SAVE_READ_LONG, EE_UNITS_PLAYER_SAVE_WRITE_LONG,
};
use crate::world::tech_view::NodeView;
use crate::world::unit_fields::EeUnitsComplexUnitFields;
use crate::world::view::{ClassView, PlayerView, UnitView, WorldRead, WorldView};

// ---- the player host's operations (EEComputerPlayer.cpp ee_cp_player_host; `a`, `b` units, players or C++ objects)
/// `IsAlly((EEPlayer*)a)`
pub const EE_CP_PLAYER_IS_ALLY: i32 = 353;
/// the epoch `v0`'s kind-7 media loaded (`v1` 1) or unloaded
pub const EE_CP_PLAYER_EPOCH_MEDIA: i32 = 354;
/// the epoch `v0`'s `ResearchKind(7, true)` (an epoch node)
pub const EE_CP_PLAYER_EPOCH_RESEARCH: i32 = 357;
/// the name `(const char*)a` applied (`EEApplyCivilizationFile`), then stored as `mCivilizationFile`
pub const EE_CP_PLAYER_CIV_APPLY: i32 = 360;
/// `gWorld.mMap->mTerrainMesh.GetIsSpaceMap()`
pub const EE_CP_PLAYER_SPACE_MAP: i32 = 362;
/// `gDeferComputerPlayerRestore`
pub const EE_CP_PLAYER_DEFER_RESTORE: i32 = 366;
/// unit `a`'s class `CanMoveOnTerrain(a, v0)`; `AddStrandedUnit(a)`
pub const EE_CP_PLAYER_CAN_MOVE_ON: i32 = 367;
pub const EE_CP_PLAYER_ADD_STRANDED: i32 = 368;
/// unit `a`'s `QueueGoal(NewLocation(f0, f1, f2, false, true, false, 0, false, false), 0)`
pub const EE_CP_PLAYER_QUEUE_LOCATION: i32 = 369;
/// the tech tree's current epoch's `mCurrentSOL = 0`
pub const EE_CP_PLAYER_RESET_SOL: i32 = 371;
/// `mEpochEnd - mEpochStart + 1`; `gPhysics->GetRandom(v0, v1)`
pub const EE_CP_PLAYER_EPOCH_SPAN: i32 = 373;
pub const EE_CP_PLAYER_RANDOM_RANGE: i32 = 374;
/// `EEPlayer::Load(v0, v1, *(FSFile*)a)`, `Save(..)`; `((FSFile*)a)->GetIsOpen()`
pub const EE_CP_PLAYER_BASE_LOAD: i32 = 375;
pub const EE_CP_PLAYER_BASE_SAVE: i32 = 376;
pub const EE_CP_PLAYER_FILE_OPEN: i32 = 377;
/// `&EESaveFilePrimitive`
pub const EE_CP_PLAYER_SAVE_PRIMITIVE: i32 = 379;
/// `EEEpochCount()`
pub const EE_CP_PLAYER_EPOCH_COUNT: i32 = 380;
/// class `a`'s `IsBuilding()`, `IsTransport()`, `IsDropSite()`, `IsPriest()`, `FliesOver()`
pub const EE_CP_PLAYER_CLASS_IS_BUILDING: i32 = 387;
pub const EE_CP_PLAYER_CLASS_IS_TRANSPORT: i32 = 388;
pub const EE_CP_PLAYER_CLASS_IS_DROP_SITE: i32 = 389;
pub const EE_CP_PLAYER_CLASS_IS_PRIEST: i32 = 390;
pub const EE_CP_PLAYER_CLASS_FLIES_OVER: i32 = 391;
/// `EEPlayer::GetPopulationLimit(v0)`, `EEPlayer::CanAfford((EETechTreeNode*)a, v0, v1)`
pub const EE_CP_PLAYER_BASE_POP_LIMIT_OF: i32 = 392;
pub const EE_CP_PLAYER_BASE_CAN_AFFORD: i32 = 393;
/// `gWorld.mMap->ExploreUnseen(player)`
pub const EE_CP_PLAYER_EXPLORE_UNSEEN: i32 = 397;
/// `gCPBehaviors`; `EEDifficultyAILevel(gWorld.mLobbyOptions.mDifficulty)`
pub const EE_CP_PLAYER_BEHAVIORS: i32 = 403;
pub const EE_CP_PLAYER_AI_LEVEL: i32 = 404;
/// unit `a`'s goal queue 0's size; `GetGoalState()`'s kind (-1: none); `IsRepairable()`
pub const EE_CP_PLAYER_GOAL_COUNT: i32 = 407;
pub const EE_CP_PLAYER_GOAL_STATE_KIND: i32 = 408;
pub const EE_CP_PLAYER_REPAIRABLE: i32 = 409;
/// unit `a`'s `ClearGoalQueue(0)`; `StartAction(v0)`; `mUnitClass->ActionChanged(a)`; `GetActiveGroup()->RemoveUnit(a)`
pub const EE_CP_PLAYER_CLEAR_GOALS: i32 = 410;
pub const EE_CP_PLAYER_START_ACTION: i32 = 411;
pub const EE_CP_PLAYER_ACTION_CHANGED: i32 = 412;
pub const EE_CP_PLAYER_GROUP_REMOVE: i32 = 413;
/// the load goal `b`'s `GetNumLoadUnits()`, `HasLoadUnit(a)`, `EvaluateCondition(a, v0)`, its container tile's x, y
pub const EE_CP_PLAYER_LOAD_UNITS: i32 = 414;
pub const EE_CP_PLAYER_HAS_LOAD_UNIT: i32 = 415;
pub const EE_CP_PLAYER_GOAL_CONDITION: i32 = 416;
pub const EE_CP_PLAYER_LOAD_TILE_X: i32 = 417;
pub const EE_CP_PLAYER_LOAD_TILE_Y: i32 = 418;
/// unit `a`'s `UnloadCargoAtTile(v0, v1, true)`
pub const EE_CP_PLAYER_UNLOAD_AT: i32 = 419;
/// a new unload goal of `a` to (v0, v1); the goal `b`'s `CanUnloadAtDestination()`; unit `a`'s `QueueGoal(b, 0)`
pub const EE_CP_PLAYER_NEW_UNLOAD: i32 = 422;
pub const EE_CP_PLAYER_CAN_UNLOAD: i32 = 423;
pub const EE_CP_PLAYER_QUEUE_GOAL: i32 = 424;
/// `gUnitSetManager.GetSet(v0)->IsEmpty()`, `->Contains(v1)`
pub const EE_CP_PLAYER_SET_EMPTY: i32 = 425;
pub const EE_CP_PLAYER_SET_HAS: i32 = 426;
/// node `v0`'s `GetIsObsolete()` (the virtual)
pub const EE_CP_PLAYER_NODE_OBSOLETE: i32 = 427;
/// `GetTotalPopulation(v0, v1)`
pub const EE_CP_PLAYER_TOTAL_POPULATION: i32 = 429;

/// One `EEPUnitSwap` (`mOld`, `mNew`).
pub struct EeCpUnitSwap {
    pub old: u64,
    pub new: u64,
}

/// The kind-of-host dispatch ([`pg`]'s): the player's operations from 300, the centres' from 100, the placement's.
fn call(ctx: &EeCpPlaceCtx, op: i32, a: u64, b: u64, io: &mut EeCpPlaceIo) -> i64 {
    pg::host_call(ctx, op, a, b, io)
}

fn world_read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
    crate::cp::cp_world_read(f)
}

fn with_player_view<R>(player: u64, f: impl FnOnce(PlayerView<'_>) -> R) -> Option<R> {
    world_read(|t| crate::cp::cp_player_view(t, player).map(f))
}

fn with_class_view<R>(class: u64, f: impl FnOnce(ClassView<'_>) -> R) -> Option<R> {
    world_read(|t| crate::cp::cp_class_view(t, class).map(f))
}

fn with_node_view<R>(node: u64, f: impl FnOnce(NodeView<'_>) -> R) -> Option<R> {
    world_read(|t| crate::units::rec::node_view(t, node).map(f))
}

fn node_data_unit_class(n: NodeView<'_>) -> i64 {
    n.data().map_or(0, |d| d.mUnitClass as i64)
}

fn ptr_mut<T>(h: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

fn ptr_const<T>(h: u64) -> *const T {
    std::ptr::with_exposed_provenance(h as usize)
}
fn io() -> EeCpPlaceIo {
    EeCpPlaceIo::default()
}

/// The game of one call: the player's context and its operations.
struct Cp {
    ctx: EeCpPlaceCtx,
}

impl Cp {
    fn of(player: u64) -> Cp {
        Cp { ctx: ctx_of(player) }
    }
    fn q(&self, op: i32, a: u64, b: u64, v: &[i64]) -> i64 {
        let mut io = io();
        io.v[..v.len()].copy_from_slice(v);
        call(&self.ctx, op, a, b, &mut io)
    }
    fn qf(&self, op: i32, a: u64, v: &[i64], f: &[f32]) -> i64 {
        let mut io = io();
        io.v[..v.len()].copy_from_slice(v);
        io.f[..f.len()].copy_from_slice(f);
        call(&self.ctx, op, a, 0, &mut io)
    }
    fn on(&self, op: i32) -> bool {
        self.q(op, 0, 0, &[]) != 0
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
    fn with_player<R>(&self, f: impl FnOnce(&crate::world::player::Player) -> R) -> R {
        crate::units::player::with_player(self.ctx.player, f).expect("ee_sim::cp: null player handle")
    }
    fn with_player_mut<R>(&self, f: impl FnOnce(&mut crate::world::player::Player) -> R) -> R {
        crate::units::player::with_player_mut(self.ctx.player, f).expect("ee_sim::cp: null player handle")
    }
    fn cp_objects(&self) -> super::objects::EeCpObjects {
        self.with_player(|p| p.computer().expect("ee_sim::cp: a computer player").objects.clone())
    }
    // the record is the C++ object's, not this context's: a short-lived `&mut` per access
    #[allow(clippy::mut_from_ref)]
    fn fields(&self) -> &mut EeCpFields {
        self.ctx.record()
    }
    fn observer(&self) -> bool {
        self.with_player(|p| p.rts.mObserverMode)
    }
    fn with_view<R>(&self, f: impl FnOnce(PlayerView<'_>) -> R) -> Option<R> {
        with_player_view(self.me(), f)
    }
    fn world_view<R>(&self, f: impl FnOnce(WorldView<'_>) -> R) -> Option<R> {
        world_read(|t| WorldView::global(t).map(f))
    }
    fn first_unit(&self) -> u64 {
        self.with_view(|p| p.first_unit().map_or(0, |u| u.handle())).unwrap_or(0)
    }
    fn own_units(&self) -> Vec<u64> {
        self.with_view(|p| p.units().map(|u| u.handle()).collect()).unwrap_or_default()
    }
    fn has_tree(&self) -> bool {
        self.with_player(|p| p.objects.mTechnologies.is_some())
    }
    fn current_epoch(&self) -> Option<i64> {
        self.with_view(|p| p.tech_tree().map(|tree| tree.current_epoch())).flatten()
    }
    fn now(&self) -> u32 {
        // gPhysics->mGameTime
        self.world_view(|w| w.game_time()).unwrap_or(0) as u32
    }
    fn loading(&self) -> bool {
        self.world_view(|w| w.loading_saved_game()).unwrap_or(false)
    }
    fn is_epoch(&self, id: i64) -> bool {
        self.q(pg::EE_CP_PLAYER_IS_EPOCH, 0, 0, &[id]) != 0
    }
    fn cheat_on(&self, cheat: i64) -> bool {
        crate::ai::personality::cheat_on(self.id(), cheat as i32)
    }
    fn id(&self) -> u64 {
        self.ctx.player_id as u64
    }
    fn experiment(&self, name: &str) -> bool {
        crate::ai::personality::experiment(self.id(), name)
    }
    fn next_state(&self) -> *mut c_void {
        self.cp_objects().mNextState.cast()
    }
    fn units_state(&self) -> Option<crate::ai::units_state::UnitsStateId> {
        self.cp_objects().mUnitsState
    }
    fn trace_on(&self) -> bool {
        crate::ai::personality::trace_on()
    }
    /// `EECPUnitsReflexOn(player, name)`
    fn reflex_on(&self, name: &CStr) -> bool {
        crate::ai::units_bind::reflex_on(self.cp_handle(), name)
    }
    /// `EECPUnitsHolds(player, unit)` (`uid` the resolved unit id).
    fn holds_id(&self, uid: Option<crate::ids::UnitId>) -> bool {
        let Some(uid) = uid else { return false };
        let id = unit_view_id(uid, |u| u.id()).unwrap_or(0);
        crate::ai::units_bind::holds_id(self.cp_handle(), id as i32)
    }
    /// `EECPUnitsHolds(player, unit)` (`unit` the complex unit; 0: none)
    fn holds(&self, unit: u64) -> bool {
        if unit == 0 || self.units_state().is_none() {
            return false;
        }
        self.holds_id(crate::cp::unit_id_of(unit))
    }
    fn scope(&self, method: u32) -> Scope {
        Scope::open(self.me(), method, true)
    }
    fn place_scope(&self, method: u32) -> Scope {
        Scope::open(self.me(), method, false)
    }
    fn placement(&self) -> Option<std::sync::Arc<super::placement::EeCpPlacementObj>> {
        self.cp_objects().placement
    }
}

/// The context `EECPPlaceContext` builds, from the player's layout.
pub fn ctx_of(player: u64) -> EeCpPlaceCtx {
    let (player_id, fields, placement) = crate::units::player::with_player_mut(player, |p| {
        let player_id = p.raw_id();
        let cp_state = p.computer_mut().expect("ee_sim::cp: player is not a computer player");
        (player_id, std::ptr::from_mut(&mut cp_state.fields), cp_state.objects.placement.clone())
    })
    .expect("ee_sim::cp: null player handle");
    EeCpPlaceCtx { player, player_id, fields, placement, capture: u8::from(capture_record::active()) }
}

/// A CPEV or PLCE scope (TEST ONLY), closed when dropped.
struct Scope {
    s: std::cell::RefCell<Option<EeCpPlaceScope>>,
    events: bool,
}

impl Scope {
    fn open(player: u64, method: u32, events: bool) -> Scope {
        Scope { s: std::cell::RefCell::new(pc::scope_begin(player, method, events)), events }
    }
    fn i(&self, w: i64) -> &Self {
        if let Some(s) = self.s.borrow_mut().as_mut() {
            s.word(w as u32);
        }
        self
    }
    fn u(&self, unit: u64) -> &Self {
        if let Some(s) = self.s.borrow_mut().as_mut() {
            s.record_unit(unit);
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

impl Drop for Scope {
    fn drop(&mut self) {
        pc::scope_end(self.s.get_mut().take(), self.events)
    }
}

fn unit_view_id<R>(id: crate::ids::UnitId, f: impl FnOnce(UnitView<'_>) -> R) -> Option<R> {
    world_read(|t| UnitView::of_id(t, id).map(f))
}

fn unit_view<R>(unit: u64, f: impl FnOnce(UnitView<'_>) -> R) -> Option<R> {
    let id = crate::cp::unit_id_of(unit)?;
    unit_view_id(id, f)
}

fn class_of_id<R>(id: crate::ids::UnitId, f: impl FnOnce(ClassView<'_>) -> R) -> Option<R> {
    unit_view_id(id, |u| u.class().map(f)).flatten()
}

fn class_of<R>(unit: u64, f: impl FnOnce(ClassView<'_>) -> R) -> Option<R> {
    let id = crate::cp::unit_id_of(unit)?;
    class_of_id(id, f)
}

fn with_complex_mut_id(id: crate::ids::UnitId, f: impl FnOnce(&mut EeUnitsComplexUnitFields)) {
    crate::cp::cp_world_mut(|w| {
        if let Some(u) = w.units_mut().get_mut(id) {
            if u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
                f(&mut u.complex);
            }
        }
    });
}

fn with_complex_mut(unit: u64, f: impl FnOnce(&mut EeUnitsComplexUnitFields)) {
    crate::cp::cp_world_mut(|w| {
        let Some(id) = crate::cp::unit_id_in(w, unit) else { return };
        if let Some(u) = w.units_mut().get_mut(id) {
            if u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
                f(&mut u.complex);
            }
        }
    });
}

fn land_building_id(id: crate::ids::UnitId) -> bool {
    class_of_id(id, |c| c.land_building()).unwrap_or(false)
}

fn land_building(unit: u64) -> bool {
    crate::cp::unit_id_of(unit).is_some_and(land_building_id)
}

// ---------------------------------------------------------------------------------------------------------------
// The construction and destruction

/// `Init` (both constructors): the record's tuning values, the lists, the placement, `mComputerPlayer`.
fn ee_cp_pl_init(pl: &mut crate::world::player::Player) {
    let player = pl.as_handle();
    let player_id = pl.raw_id();
    let fields_ptr = std::ptr::from_mut(&mut pl.computer_mut().expect("ee_sim::cp: computer player").fields);
    let ctx = EeCpPlaceCtx {
        player,
        player_id,
        fields: fields_ptr,
        placement: None,
        capture: u8::from(capture_record::active()),
    };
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
    let mut io_lvl = io();
    let level = call(&ctx, EE_CP_PLAYER_AI_LEVEL, 0, 0, &mut io_lvl) as i32;
    let cheat = crate::ai::personality::cheat_on(player_id as u64, ops::CHEAT_COST as i32);
    let cp_state = pl.computer_mut().expect("ee_sim::cp: computer player");
    super::init::init(&mut cp_state.fields, &behaviors, level, player_id as u32, cheat);
    cp_state.fields.mLists = Some(Box::default());
    cp_state.objects.placement = Some(std::sync::Arc::new(super::placement::EeCpPlacementObj::new(player)));
    // `mComputerPlayer = this` (the `EEPlayer` base is at offset 0: EEWorldLayout.cpp checks it)
    pl.objects.mComputerPlayer = crate::units::player_objects::ComputerPlayerHandle::from_ptr(ptr_mut(player));
}

/// The destructor: the units to kill dereferenced, the centres deleted, the lists dropped; the placement and the
/// engines' states deleted.
pub fn ee_cp_pl_destroy(pl: &mut crate::world::player::Player) {
    let player = pl.as_handle();
    let player_id = pl.raw_id();
    if let Some(cp_state) = pl.computer_mut() {
        let ctx = EeCpPlaceCtx {
            player,
            player_id,
            fields: std::ptr::from_mut(&mut cp_state.fields),
            placement: cp_state.objects.placement.clone(),
            capture: u8::from(capture_record::active()),
        };
        pg::lists_free(&ctx);
    }
    let handle = crate::ai::CpHandle(player);
    // the next engine's state and the per-unit state (EECPNextDeleteState, EECPUnitsDelete)
    crate::ai::units_bind::free_state(handle);
    crate::ai::next_game::free_next_state(handle);
    // Drop the owned ComputerPlayer state (including its Arc<EeCpPlacementObj>) on this Player
    pl.computer = None;
}

/// The computer player's own part of its construction: attaches `ComputerPlayer` state, sets the kind to Computer,
/// then runs `Init`.
pub fn ee_cp_pl_construct(pl: &mut crate::world::player::Player) {
    pl.kind.mKind = crate::units::player_kind::EeUnitsPlayerKindTag::Computer;
    pl.computer = Some(Box::new(crate::world::player::ComputerPlayer::new()));
    ee_cp_pl_init(pl);
}

/// A computer player's `EeCpFields` (the C++ reads its members in place).
pub fn ee_cp_pl_fields(player: u64) -> *mut EeCpFields {
    Cp::of(player).ctx.fields
}

// ---------------------------------------------------------------------------------------------------------------
// The small members

fn set_combat_state(cp: &Cp, state: u32) {
    if state != cp.with_player(|p| p.saved.mCombatState) {
        cp.fields().mNextEnableTime = 0;
    }
    cp.with_player_mut(|p| p.saved.mCombatState = state);
}

/// `SetCitizenPercentage`.
pub fn ee_cp_pl_set_citizen_percentage(player: u64, value: f32) {
    let cp = Cp::of(player);
    cp.fields().mCitizenPercentage = value;
    cp.fields().mIsCitizenPercentageSet = true;
}

fn set_next_island_expansion_time(cp: &Cp) {
    let now = cp.now();
    let timer = cp.fields().island_expansion_timer();
    cp.fields().mNextIslandExpansionTime = timer.wrapping_mul(60000).wrapping_add(now) as _;
}

/// `SetNextAttackTime`.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_set_next_attack_time(player: u64, time: u32) {
    let cp = Cp::of(player);
    let epochs = cp.q(EE_CP_PLAYER_EPOCH_SPAN, 0, 0, &[]) as i32;
    let deathmatch = is_deathmatch();
    let mut draw = |lo: i32, hi: i32| cp.q(EE_CP_PLAYER_RANDOM_RANGE, 0, 0, &[lo as i64, hi as i64]) as i32;
    cp.fields().set_next_attack_time(time, epochs, deathmatch, &mut draw);
}

/// `IsDeathmatch`: a deathmatch game (the world's game options: resources 4, not a scenario).
pub fn is_deathmatch() -> bool {
    let options = crate::world::view::world_options(false);
    options.mResources == 4 && !options.mIsScenarioGame
}

/// `DetachUnitFromAI`: the unit marked detached, its AI state 290008.
///
/// # Safety
/// `unit` is a live complex unit.
pub fn ee_cp_pl_detach_unit(unit: u64) {
    with_complex_mut(unit, |c| {
        if !c.mIsDetachedFromAI {
            c.mIsDetachedFromAI = true;
        }
        if c.mAIState != 290008 {
            c.mAIState = 290008;
        }
    });
}

/// `AddResource`: the player's, the trace's income line, the next engine's view.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_add_resource(player: u64, index: i32, amount: i32) {
    let cp = Cp::of(player);
    pk::own_add_resource(player, index, amount);
    if cp.trace_on() {
        crate::ai::next_game::trace::ee_ai_trace_income(cp.ctx.player_id as u32, index, amount);
    }
    crate::ai::next_game::next_income(cp.cp_handle(), index - ops::RESOURCE_FOOD, amount);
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
fn work_out_population(cp: &Cp) {
    let _s = cp.scope(cpev::WORK_OUT_POPULATION);
    // SAFETY: the player's context
    pg::work_out_population(&cp.ctx);
}

fn regroup(cp: &Cp) {
    let _s = cp.scope(cpev::REGROUP);
    // SAFETY: as above
    pg::regroup(&cp.ctx);
}

fn update_groups(cp: &Cp) {
    let _s = cp.scope(cpev::UPDATE_GROUPS);
    // SAFETY: as above
    pg::update_groups(&cp.ctx);
}

fn center_count(cp: &Cp) -> usize {
    cp.fields().lists().centers.len()
}

/// `RefreshResourceCenters`: a regroup when there is no centre, else the groups updated; a regroup again when none
/// is left (RefreshTownGroups is empty since stage 5).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_refresh_resource_centers(player: u64) {
    let cp = Cp::of(player);
    if center_count(&cp) == 0 {
        regroup(&cp);
    } else {
        update_groups(&cp);
    }
    if center_count(&cp) == 0 {
        regroup(&cp);
    }
}

/// `GetPopulationLimit`: EEPlayer's when ignoring the others, else the cap (worked out first when unset and
/// inactive).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_population_limit(player: u64, arg: i32) -> i32 {
    let (ignore_others, pop_cap, active) = crate::units::player::with_player(player, |p| {
        let f = &p.computer().expect("ee_sim::cp: player is not a computer player").fields;
        (f.mIgnoreOthers, f.mPopulationCap, f.mActive)
    })
    .expect("ee_sim::cp: null player handle");
    if ignore_others {
        let Some(refs) = crate::units::player::refs_of(player) else { return 0 };
        return crate::units::player_econ::ee_units_player_virtual(
            &refs,
            crate::units::player::EE_UNITS_PLAYER_POPULATION_LIMIT,
            std::ptr::null_mut(),
            arg as i64,
            0,
            true,
        ) as i32;
    }
    if pop_cap == 0 && !active {
        let cp = Cp::of(player);
        work_out_population(&cp);
        return cp.fields().mPopulationCap as i32;
    }
    pop_cap as i32
}

/// `EECPPendingEpoch` with its CPEV scope.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_pending_epoch(player: u64) -> i32 {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::PENDING_EPOCH);
    // SAFETY: the player's context
    let r = pg::pending_epoch(&cp.ctx) as i32;
    s.i(r as i64);
    r
}

/// `AvoidsEnemies` with its CPEV scope.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `unit` is a live complex unit.
pub fn ee_cp_pl_avoids_enemies(player: u64, unit: u64) -> bool {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::AVOIDS_ENEMIES);
    s.u(unit);
    // SAFETY: as above
    let r = pg::avoids_enemies(&cp.ctx, unit);
    s.i(r as i64);
    r
}

/// Tech node `node`'s `mData->mID` (-1: no data; the node is its Rust record).
fn tech_id(node: u64) -> i64 {
    with_node_view(node, |n| n.id()).unwrap_or(-1)
}

/// `CanAfford` (`EECPNextCanAfford`): an epoch is free with the epochs cheat, else EEPlayer's check.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `node` is 0 or a live tech node.
pub fn ee_cp_pl_can_afford(player: u64, node: u64, unit_type: i32, count: i32) -> bool {
    let (player_id, has_tree) =
        crate::units::player::with_player(player, |p| (p.raw_id() as u64, p.objects.mTechnologies.is_some()))
            .expect("ee_sim::cp: null player handle");
    let epoch = node != 0 && {
        let id = tech_id(node);
        id >= 0 && id < crate::tech::tech_ids::ee_tech_epoch_count() as i64
    };
    if epoch && has_tree && crate::ai::personality::cheat_on(player_id, ops::CHEAT_EPOCHS as i32) {
        return true;
    }
    let Some(refs) = crate::units::player::refs_of(player) else { return false };
    crate::units::player_econ::ee_units_player_virtual(
        &refs,
        crate::units::player::EE_UNITS_PLAYER_CAN_AFFORD,
        ptr_mut(node),
        unit_type as i64,
        count as i64,
        true,
    ) != 0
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
    reason: u64,
) -> bool {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::CAN_PRODUCE);
    s.i(tech as i64).i(class as i64).i(count as i64).i(check_cost as i64).i(wonder_mode as i64);
    let mut r = true;
    if !(0..15).contains(&tech) {
        r = pk::own_can_produce(player, tech, class, count, check_cost, wonder_mode, reason);
        if r {
            let mut io = io();
            io.v[0] = tech as i64;
            let found = call(&cp.ctx, pg::EE_CP_PLACE_TECH_KIND, 0, 0, &mut io) != 0;
            r = found && io.v[0] != 5;
        }
    }
    s.i(r as i64);
    r
}

// ---------------------------------------------------------------------------------------------------------------
// The units' events

fn on_unit(cp: &Cp, ev_kind: i32, unit: u64) {
    if unit != 0 {
        crate::ai::units_bind::on_unit(cp.cp_handle(), ev_kind, unit);
    }
}

fn unit_added(cp: &Cp, unit: u64) {
    let s = cp.place_scope(plce::UNIT_ADDED);
    s.u(unit);
    // SAFETY: the player's context; a live unit
    pg::unit_added(&cp.ctx, unit);
    s.state(cp.placement().as_deref());
}

/// `UnitPlaced`: the player's, the script's event, the placement while active.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `unit` is a live complex unit.
pub fn ee_cp_pl_unit_placed(player: u64, unit: u64) {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::UNIT_PLACED);
    s.u(unit);
    pk::own_unit(player, 1, unit, false);
    on_unit(&cp, 3, unit); // created
    if cp.fields().mActive {
        unit_added(&cp, unit);
    }
}

/// `UnitCompleted`: the player's, the script's event, a land building offered to the centres.
///
/// # Safety
/// As [`ee_cp_pl_unit_placed`].
pub fn ee_cp_pl_unit_completed(player: u64, unit: u64) {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::UNIT_COMPLETED);
    s.u(unit);
    pk::own_unit(player, 3, unit, false);
    on_unit(&cp, 4, unit); // built
    if land_building(unit) {
        // SAFETY: the player's context
        pg::centers_adopt(&cp.ctx, unit);
    }
}

/// `UnitTaken`: the player's, the script's, the traces, the next engine's losses, the centres' release.
///
/// # Safety
/// As [`ee_cp_pl_unit_placed`].
pub fn ee_cp_pl_unit_taken(player: u64, unit: u64, swapped: bool) {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::UNIT_TAKEN);
    s.u(unit).i(swapped as i64);
    pk::own_unit(player, 2, unit, swapped);
    if unit != 0 && !swapped {
        crate::ai::units_bind::on_taken(cp.cp_handle(), unit);
    }
    let trace = cp.trace_on();
    if trace && !swapped {
        crate::ai::next_game::trace::ee_ai_trace_unit_lost(cp.cp_handle(), unit);
    }
    let next = cp.next_state();
    if trace && !swapped && !next.is_null() {
        crate::ai::next_game::ee_ai_next_trace_death(cp.cp_handle(), unit);
    }
    let uid = crate::cp::unit_id_of(unit);
    if !swapped {
        if let Some(unit_type) = uid.and_then(|id| class_of_id(id, |c| c.unit_type())) {
            crate::ai::next_game::next_event_add(cp.cp_handle(), ops::NEXT_EVENT_UNIT_LOST, unit_type as i32, 1);
        }
    }
    if uid.is_some_and(land_building_id) {
        // SAFETY: the player's context
        pg::centers_release(&cp.ctx, unit);
    }
}

/// `UnitsSwapped`: the script's held set and ids follow the new units; a replacing drop site is offered to the
/// centres; then the player's.
pub fn ee_cp_pl_units_swapped(player: u64, swaps: &[EeCpUnitSwap], vector: u64) {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::UNITS_SWAPPED);
    s.i(swaps.len() as i64);
    if cp.units_state().is_some() {
        let now = cp.now() as i32;
        let resolved: Vec<(crate::ids::UnitId, crate::ids::UnitId)> = crate::cp::cp_world(|world| {
            swaps
                .iter()
                .filter(|w| w.old != 0 && w.new != 0)
                .filter_map(|w| Some((crate::cp::unit_id_in(world, w.old)?, crate::cp::unit_id_in(world, w.new)?)))
                .collect()
        });
        world_read(|t| {
            for (old_id, new_id) in resolved {
                let (Some(old), Some(new)) = (UnitView::of_id(t, old_id), UnitView::of_id(t, new_id)) else {
                    continue;
                };
                let (old_owner, new_owner) =
                    (old.player().map_or(0, |p| p.handle()), new.player().map_or(0, |p| p.handle()));
                if old_owner != player && new_owner != player {
                    continue;
                }
                let unit_type = new.class().map_or(0, |c| c.unit_type());
                crate::ai::units_bind::on_swap(
                    cp.cp_handle(),
                    old.id() as i32,
                    new.id() as i32,
                    new_owner == player,
                    unit_type as i32,
                    now,
                );
            }
        });
        crate::ai::units_bind::forward_expire(cp.cp_handle(), now);
    }
    for w in swaps {
        let class = class_of(w.new, |c| c.handle()).unwrap_or(0);
        if cp.q(EE_CP_PLAYER_CLASS_IS_DROP_SITE, class, 0, &[]) != 0 {
            // SAFETY: the player's context
            pg::centers_adopt(&cp.ctx, w.new);
        }
    }
    let pairs: Vec<[usize; 2]> = swaps.iter().map(|w| [w.old as usize, w.new as usize]).collect();
    pk::own_units_swapped(player, &pairs, vector);
}

/// `UnitStranded`: the unit referenced and queued to be killed at the next update.
///
/// # Safety
/// As [`ee_cp_pl_unit_placed`].
pub fn ee_cp_pl_unit_stranded(player: u64, unit: u64) {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::UNIT_STRANDED);
    s.u(unit);
    cp.q(pg::EE_CP_CENTER_UNIT_REFERENCE, unit, 0, &[]);
    let id = unit_view(unit, |u| u.id()).unwrap_or(0xffff_ffff);
    cp.fields().lists_mut().kill.push(id);
}

/// `FlareReceived`: the seat's Lua AI gets the flare (not in observer mode).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `from` is 0 or a live player.
pub fn ee_cp_pl_flare(player: u64, from: u64, x: i32, y: i32) {
    let cp = Cp::of(player);
    if cp.observer() {
        return;
    }
    if !cp.units_state().is_none() {
        let id = with_player_view(from, |p| p.id()).unwrap_or(0) as i32;
        crate::ai::units_bind::on_flare(cp.cp_handle(), id, (x, y));
    }
}

/// `DamageTaken`: the player's; the time; the script's event; the building and citizen flags; the naval flee and
/// the danger zones' reflexes.
///
/// # Safety
/// As [`ee_cp_pl_unit_placed`] (`unit` a live unit).
pub fn ee_cp_pl_damage_taken(player: u64, attacker: i32, amount: i32, unit: u64) {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::DAMAGE_TAKEN);
    s.i(attacker as i64).i(amount as i64).u(unit);
    let uid = crate::cp::unit_id_of(unit);
    let category = uid.and_then(|id| class_of_id(id, |c| c.category())).unwrap_or(0) as u32;
    pk::own_damage_taken(player, attacker, amount);
    cp.fields().mLastDamagedTime = cp.now() as _;
    if unit != 0 {
        crate::ai::units_bind::on_damage(cp.cp_handle(), attacker, amount, unit);
    }
    let building = uid.is_some_and(land_building_id);
    if building {
        cp.fields().mBuildingDamaged = true;
    }
    // the attacker's player when it is another, not allied one
    let enemy = || {
        cp.world_view(|w| {
            if attacker <= 0 || attacker as u64 >= w.num_players() {
                return None;
            }
            let p = w.player(attacker as usize)?.handle();
            (cp.q(EE_CP_PLAYER_IS_ALLY, p, 0, &[]) == 0).then_some(p)
        })
        .flatten()
    };
    let complex = uid.and_then(|id| unit_view_id(id, |u| u.complex_unit_handle())).unwrap_or(0);
    if attacker > 0
        && crate::ai::personality::naval_flee_on(cp.id())
        && !building
        && cp.reflex_on(c"naval_flee")
        && complex != 0
        && enemy().is_some()
    {
        let last = unit_view(complex, |u| u.last_attacker_handle()).unwrap_or(0);
        crate::ai::next_game::reflex::ee_ai_next_naval_flee(cp.cp_handle(), unit, last);
    }
    if category == ops::CATEGORY_NAVAL_CITIZEN || category == ops::CATEGORY_LAND_CITIZEN {
        cp.fields().mCitizenDamaged = true;
        if !cp.next_state().is_null() && cp.trace_on() {
            crate::ai::next_game::ee_ai_next_trace_hit(cp.cp_handle(), attacker, unit);
        }
        if attacker > 0
            && category == ops::CATEGORY_LAND_CITIZEN
            && enemy().is_some()
            && (cp.q(pg::EE_CP_PLAYER_HUMAN, 0, 0, &[attacker as i64]) == 1
                || cp.experiment("flee")
                || crate::ai::personality::militia_on(cp.id()))
            && cp.reflex_on(c"danger")
            && (!cp.holds(complex) || cp.reflex_on(c"held"))
        {
            crate::ai::next_game::reflex::ee_ai_next_note_danger(cp.cp_handle(), unit, attacker as u32);
        }
    }
}

/// `SetActive`: turning on hands the player's units to the placement.
pub fn ee_cp_pl_set_active(player: u64, active: bool) {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::SET_ACTIVE);
    s.i(active as i64);
    if active && !cp.fields().mActive {
        for unit in cp.own_units() {
            let complex = unit_view(unit, |u| u.complex_unit_handle()).unwrap_or(0);
            if complex != 0 {
                unit_added(&cp, complex);
            }
        }
    }
    cp.fields().mActive = active;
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

/// `Pay`: epoch advances are free with the epochs cheat; with the trace, what the payment bought (TEST ONLY).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`]; `tech` is a live technology.
pub fn ee_cp_pl_pay(player: u64, tech: u64, unit_type: i32, fraction: f32) {
    let cp = Cp::of(player);
    let epoch = cp.is_epoch(tech_id(tech));
    if epoch && cp.cheat_on(ops::CHEAT_EPOCHS) {
        return;
    }
    if !cp.trace_on() {
        pk::own_pay(player, tech, unit_type, fraction);
        return;
    }
    let caps = || {
        let c = cp.with_player(|p| p.saved.mResourceCaps);
        [c[2], c[3], c[4], c[5], c[6]]
    };
    let before = caps();
    pk::own_pay(player, tech, unit_type, fraction);
    let after = caps();
    let cost: [i32; 5] = std::array::from_fn(|r| before[r].wrapping_sub(after[r]));
    let made = with_node_view(tech, node_data_unit_class).unwrap_or(0);
    let facts = world_read(|t| {
        let class = if made > 0 { ClassView::by_index(t, made as usize) } else { None };
        class.map(|c| {
            let f = &c.unit_class().fields;
            let military = f.mIsAttackUnit || f.mIsDefenseUnit;
            (c.category() as u32, cp.q(EE_CP_PLAYER_CLASS_IS_BUILDING, c.handle(), 0, &[]) != 0, military)
        })
    });
    let kind = ops::pay_kind(epoch, facts);
    let id = cp.ctx.player_id as u32;
    if id < 64 && (0..=7).contains(&kind) && cp.experiment("spending") {
        crate::ai::next_game::trace::trace_spend(id, kind, &cost);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The goals

/// An idle transport not a script's (the resource manager's TransportIdle): the citizens it was loading stop, and it
/// unloads at its rendezvous; an unloading one that was detached tries its destination again.
fn transport_idle(cp: &Cp, unit: u64, uid: Option<crate::ids::UnitId>) {
    let goal = uid
        .and_then(|id| unit_view_id(id, |u| (u.active_goal_handle(), u.active_goal().map(|g| g.0))))
        .unwrap_or((0, None));
    let cargo = || uid.and_then(|id| unit_view_id(id, |u| u.cargo_len())).unwrap_or(0);
    match goal {
        (g, Some(ops::GOAL_LOAD_TRANSPORT)) => {
            if cp.q(EE_CP_PLAYER_LOAD_UNITS, 0, g, &[]) <= 0 {
                return;
            }
            let own = cp.own_units();
            let own_ids: Vec<crate::ids::UnitId> =
                crate::cp::cp_world(|w| own.into_iter().filter_map(|u| crate::cp::unit_id_in(w, u)).collect());
            let mut changed = false;
            for cid in own_ids {
                let Some((complex, unit_type)) =
                    unit_view_id(cid, |u| (u.complex_unit_handle(), u.class().map_or(0, |c| c.unit_type())))
                else {
                    continue;
                };
                if complex == 0 || (unit_type != 0x20 && unit_type != 0x1e0) {
                    continue;
                }
                if cp.q(EE_CP_PLAYER_HAS_LOAD_UNIT, complex, g, &[]) == 0 {
                    continue;
                }
                cp.q(EE_CP_PLAYER_CLEAR_GOALS, complex, 0, &[]);
                cp.q(EE_CP_PLAYER_START_ACTION, complex, 0, &[ops::ACTION_IDLE]);
                cp.q(EE_CP_PLAYER_ACTION_CHANGED, complex, 0, &[]);
                changed = true;
            }
            if changed {
                if cargo() > 0 && cp.q(EE_CP_PLAYER_GOAL_CONDITION, unit, g, &[ops::TRIGGER_AT_RENDEZVOUS]) != 0 {
                    let x = cp.q(EE_CP_PLAYER_LOAD_TILE_X, 0, g, &[]);
                    let y = cp.q(EE_CP_PLAYER_LOAD_TILE_Y, 0, g, &[]);
                    cp.q(EE_CP_PLAYER_UNLOAD_AT, unit, 0, &[x, y]);
                }
                cp.q(EE_CP_PLAYER_CLEAR_GOALS, unit, 0, &[]);
            }
        }
        (g, Some(ops::GOAL_UNLOAD_TRANSPORT)) => {
            let detached =
                uid.and_then(|id| unit_view_id(id, |u| u.complex_fields().mIsDetachedFromAI)).unwrap_or(false);
            if cargo() > 0 && detached {
                // GetUnloadTransport(&x, &y): the goal's own fields
                // SAFETY: a plain record the call fills
                let mut gio = crate::units::rust_goal::EeUnitsGoalIo::default();
                // SAFETY: the unit's live unload goal
                crate::units::goal_obj::ee_units_goal_call(
                    crate::units::rust_goal::EE_UNITS_GOAL_UNLOAD_FIELDS,
                    ptr_const::<crate::units::goal_obj::EeUnitsGoalBase>(g),
                    0,
                    0,
                    &mut gio,
                );
                let (x, y) = (gio.i[0] as i32 as i64, gio.i[1] as i32 as i64);
                let new = cp.q(EE_CP_PLAYER_NEW_UNLOAD, unit, 0, &[x, y]) as u64;
                if cp.q(EE_CP_PLAYER_CAN_UNLOAD, 0, new, &[]) != 0 {
                    cp.q(EE_CP_PLAYER_QUEUE_GOAL, unit, new, &[]);
                }
            }
        }
        _ => {}
    }
}

/// `SendToNearestBase`: an empty naval, helicopter or space transport to the berth of its nearest dock, airport or
/// space dock, detached from the AI.
fn send_to_nearest_base(cp: &Cp, unit: u64, uid: Option<crate::ids::UnitId>) {
    let (category, class, tile) = uid
        .and_then(|id| {
            unit_view_id(id, |u| {
                let (x, y) = u.tile_xy();
                (
                    u.class().map_or(0, |c| c.category()) as u32,
                    u.class().map_or(0, |c| c.handle()),
                    (x as i32, y as i32),
                )
            })
        })
        .unwrap_or((0, 0, (0, 0)));
    let base = match category {
        ops::CATEGORY_NAVAL_TRANSPORT => ops::TYPE_DOCK,
        ops::CATEGORY_HELICOPTER_TRANSPORT => ops::TYPE_AIRPORT,
        ops::CATEGORY_SPACE_TRANSPORT => ops::TYPE_SPACE_DOCK,
        _ => return,
    };
    let mut units = Vec::new();
    crate::units::uu_ffi::player_units_of_type(base, cp.ctx.player_id as i32, &mut units);
    if units.is_empty() {
        return;
    }
    let tiles: Vec<(u64, (i32, i32))> = crate::cp::cp_world(|w| {
        units
            .iter()
            .map(|&u| {
                let xy = crate::cp::unit_id_in(w, u)
                    .and_then(|id| w.units().get(id))
                    .map_or((0, 0), |v| (v.rts.mTileX, v.rts.mTileY));
                (u, xy)
            })
            .collect()
    });
    let mut sorted = tiles;
    crate::units::msvc_sort::sort_by(&mut sorted, |a, b| ops::tile_distance(tile, a.1) < ops::tile_distance(tile, b.1));
    let point = [0.0f32; 3];
    let mut m = [[0.0f32; 4]; 4];
    for (i, row) in m.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    let found = crate::units::uu_ffi::dock_ship_placement(point, class, sorted[0].0, false, true, &mut m);
    if found {
        cp.qf(EE_CP_PLAYER_QUEUE_LOCATION, unit, &[], &[m[0][3], m[1][3], m[2][3]]);
        ee_cp_pl_detach_unit(unit);
    }
}

/// `UnitGoalDone`: transports idled (empty damaged ones sent home), the script's event, a detached unit given back,
/// nearly idle units dropped from their group.
///
/// # Safety
/// As [`ee_cp_pl_unit_placed`].
pub fn ee_cp_pl_unit_goal_done(player: u64, unit: u64) {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::UNIT_GOAL_DONE);
    s.u(unit);
    let uid = crate::cp::unit_id_of(unit);
    let goals = || cp.q(EE_CP_PLAYER_GOAL_COUNT, unit, 0, &[]);
    let cargo = || uid.and_then(|id| unit_view_id(id, |u| u.cargo_len())).unwrap_or(0);
    let mut count = goals();
    let class = uid.and_then(|id| class_of_id(id, |c| c.handle())).unwrap_or(0);
    if cp.q(EE_CP_PLAYER_CLASS_IS_TRANSPORT, class, 0, &[]) != 0 && !cp.holds_id(uid) {
        transport_idle(&cp, unit, uid);
        if count == 1 && cp.q(EE_CP_PLAYER_REPAIRABLE, unit, 0, &[]) != 0 && cargo() == 0 {
            send_to_nearest_base(&cp, unit, uid);
        }
        if cp.q(EE_CP_PLAYER_GOAL_STATE_KIND, unit, 0, &[]) == ops::GOAL_LOAD_TRANSPORT as i64 && cargo() == 0 {
            cp.q(EE_CP_PLAYER_CLEAR_GOALS, unit, 0, &[]);
        }
    }
    count = goals();
    if count <= 1 {
        on_unit(&cp, 5, unit); // idle
    }
    let in_group = || uid.and_then(|id| unit_view_id(id, |u| u.active_group_handle())).unwrap_or(0) != 0;
    if cp.holds_id(uid) {
        if count <= 1 && in_group() {
            cp.q(EE_CP_PLAYER_GROUP_REMOVE, unit, 0, &[]);
        }
        return;
    }
    if count <= 1 {
        if let Some(id) = uid {
            with_complex_mut_id(id, |c| {
                if c.mIsDetachedFromAI {
                    c.mIsDetachedFromAI = false;
                }
            });
        }
    }
    if count <= 1 && in_group() {
        cp.q(EE_CP_PLAYER_GROUP_REMOVE, unit, 0, &[]);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The epochs and the civilization

fn enter_epoch(cp: &Cp, epoch: i32) {
    let s = cp.scope(cpev::ENTER_EPOCH);
    s.i(epoch as i64);
    if cp.has_tree() {
        cp.q(EE_CP_PLAYER_EPOCH_RESEARCH, 0, 0, &[epoch as i64]);
    }
    for kind in [
        super::events::EE_CP_FAVORITE_LAND,
        super::events::EE_CP_FAVORITE_SEA,
        super::events::EE_CP_FAVORITE_AIR,
        super::events::EE_CP_FAVORITE_SPACE,
    ] {
        // SAFETY: the player's context
        pg::choose_favorite(&cp.ctx, kind);
    }
    if !cp.loading() {
        // SAFETY: as above
        pg::retire_obsolete_units(&cp.ctx);
    }
}

/// `EpochReached`: the reached epoch's SOL count starts over, a real epoch entered, then the player's.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_epoch_reached(player: u64, epoch: i32) {
    let cp = Cp::of(player);
    let s = cp.scope(cpev::EPOCH_REACHED);
    s.i(epoch as i64);
    let real = cp.is_epoch(epoch as i64);
    if real && !cp.loading() && cp.has_tree() {
        cp.q(EE_CP_PLAYER_RESET_SOL, 0, 0, &[]);
    }
    if real {
        enter_epoch(&cp, epoch);
    }
}

/// `EpochMediaLoaded` (`loaded`) and `EpochMediaUnloaded`: a real epoch's kind-7 media, then the player's.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_epoch_media(player: u64, epoch: i32, loaded: bool) {
    let cp = Cp::of(player);
    if cp.is_epoch(epoch as i64) {
        cp.q(EE_CP_PLAYER_EPOCH_MEDIA, 0, 0, &[epoch as i64, loaded as i64]);
    }
}

fn civ_name(cp: &Cp) -> Vec<u8> {
    cp.with_player(|p| p.names.mCivilizationFile.as_obj().bytes().to_vec())
}

fn choose_civilization(cp: &Cp) {
    let s = cp.scope(cpev::CHOOSE_CIVILIZATION);
    let epoch = cp.current_epoch().unwrap_or(100000) as i32;
    let map = cp.q(pg::EE_CP_PLACE_HAS_MAP, 0, 0, &[]) != 0;
    let waterless = map && i64::from(pg::map_characteristics()) & ops::MAP_WATERLESS == ops::MAP_WATERLESS;
    let space = map && cp.on(EE_CP_PLAYER_SPACE_MAP);
    // SAFETY: the player's context
    let name = pg::choose_civilization(&cp.ctx, epoch, waterless, space);
    if !name.is_null() {
        cp.q(EE_CP_PLAYER_CIV_APPLY, name as u64, 0, &[]);
    }
    s.i(ops::civ_hash(&civ_name(cp)) as i32 as i64);
}

// ---------------------------------------------------------------------------------------------------------------
// The tick

fn trace_manager(name: &'static str) -> &'static str {
    crate::ai::trace_line::scope(name)
}

/// The start's trace line (the trace on): the difficulty, the personality, the cheats, the engine.
fn trace_start(cp: &Cp) {
    if !cp.trace_on() {
        return;
    }
    let id = cp.id();
    let f = cp.fields();
    let (difficulty, cheating, cost100, aggression) =
        (f.mDifficulty, i32::from(f.mIsCheating), f.scale_cost(100), f.mComputerAggression as i32);
    let extra = if crate::ai::personality::cheat_on(id, ops::CHEAT_EXTRA as i32) { f.mExtraResources } else { 0 };
    let me = cp.me_ptr();
    let engine = crate::ai::next_game::engine_name(me);
    let (sees_all, fills) =
        ((crate::host::game().ee_cp_engine_sees_all)(me), (crate::host::game().ee_cp_engine_fills_garrison)(me));
    let sees_all = if sees_all { " sees_all=1" } else { "" };
    let fills = if fills { " fills_garrison=1" } else { "" };
    // SAFETY: Rust's static experiment text
    let exp = crate::ai::personality::experiment_names(id);
    let mut text = format!(
        "difficulty={difficulty} personality={} cheats={} cheating={cheating} cost100={cost100} extra={extra} aggression={aggression} demand={} exp={} engine=",
        String::from_utf8_lossy(&crate::ai::personality::rule(id).id),
        crate::ai::personality::cheat_names(id),
        i32::from(crate::ai::personality::demand_split_on(id)),
        exp.to_string_lossy(),
    )
    .into_bytes();
    text.extend_from_slice(&engine);
    text.extend_from_slice(sees_all.as_bytes());
    text.extend_from_slice(fills.as_bytes());
    crate::ai::trace_line::trace_out(crate::ai::CpHandle(cp.me()), b"start", &text);
}

/// `EECPNextUpdate`: the bookkeeping the classic tick did first (a pending regroup, the combat state's decay, the
/// population cap), then the engine's tick.
fn next_update(cp: &Cp, time: u32) {
    crate::ai::next_game::next_state_get(cp.me_ptr());
    if cp.placement().is_none() || !cp.has_tree() {
        return;
    }
    if cp.fields().mRegroupPending {
        update_groups(cp);
        cp.fields().mRegroupPending = false;
    }
    let (combat, attacks) = cp.with_player(|p| (p.saved.mCombatState, p.fields.mNumAttacks));
    if combat == 2 && attacks == 0 && time.wrapping_sub(cp.fields().mLastDamagedTime as u32) > 60000 {
        set_combat_state(cp, 1);
        cp.fields().mBuildingDamaged = false;
        cp.fields().mCitizenDamaged = false;
    }
    if time >= cp.fields().mNextPopulationTime as u32 {
        work_out_population(cp);
        cp.fields().mNextPopulationTime = time.wrapping_add(60000) as _;
    }
    crate::ai::next_game::ee_ai_next_update(cp.cp_handle(), time);
}

/// `Update`: the start at the first call (the script, the reveal cheat, the trace line, the island timer, the
/// centres, the civilization, the extra resources), the next engine's tick, then the stranded units killed.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_update(player: u64, time: u32) {
    let cp = Cp::of(player);
    let saved = trace_manager("cp");
    pc::ee_cp_capture_thread();
    if !cp.fields().mIsStarted {
        if !cp.observer() {
            crate::ai::next_game::ee_ai_next_prepare(cp.cp_handle());
        }
        if cp.cheat_on(ops::CHEAT_REVEAL) {
            cp.q(EE_CP_PLAYER_EXPLORE_UNSEEN, 0, 0, &[]);
        }
        trace_start(&cp);
        set_next_island_expansion_time(&cp);
        if center_count(&cp) == 0 {
            regroup(&cp);
        }
        if crate::world::view::world_options(true).mLoadType == 0 {
            choose_civilization(&cp);
        }
        let bonus = if cp.cheat_on(ops::CHEAT_EXTRA) { cp.fields().mExtraResources as i32 } else { 0 };
        cp.with_player_mut(|p| {
            let caps = &mut p.saved.mResourceCaps;
            caps[ops::RESOURCE_GOLD] = caps[ops::RESOURCE_GOLD].wrapping_add(bonus);
            caps[ops::RESOURCE_IRON] = caps[ops::RESOURCE_IRON].wrapping_add(bonus);
        });
        cp.fields().mIsStarted = true;
    }
    if !cp.observer() && cp.first_unit() != 0 {
        let outer = trace_manager("next");
        next_update(&cp, time);
        trace_manager(outer);
    }
    // the list read again at every step: the host's kill reaches the player
    let kills = cp.fields().lists().kill.len();
    for i in (0..kills).rev() {
        let unit = resolve(cp.fields().lists().kill[i]);
        cp.q(pg::EE_CP_PLAYER_KILL, unit, 0, &[]);
        let unit = resolve(cp.fields().lists().kill[i]);
        cp.q(pg::EE_CP_CENTER_UNIT_DEREFERENCE, unit, 0, &[]);
    }
    cp.fields().lists_mut().kill.clear();
    trace_manager(saved);
}

/// `RTSResolveUnitID`: 0 for none (0xffffffff) or a freed unit.
fn resolve(id: u32) -> u64 {
    if id == 0xffff_ffff {
        0
    } else {
        crate::units::ffi::ee_units_resolve(id) as u64
    }
}

/// `Clear`: the player's, the centres deleted, not started, the placement reset, no danger zones.
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_clear(player: u64) {
    let cp = Cp::of(player);
    pk::own_clear(player);
    // SAFETY: the player's context
    pg::centers_delete(&cp.ctx);
    cp.fields().mIsStarted = false;
    {
        let s = cp.place_scope(plce::RESET);
        // SAFETY: as above
        pg::placement_reset(&cp.ctx);
        s.state(cp.placement().as_deref());
    }
    cp.fields().lists_mut().zones.clear();
}

// ---------------------------------------------------------------------------------------------------------------
// RepairPointers and the deferred restores

/// `RepairPointers`: the player's, then the managers' restore (deferred while EEWorld::CreatePlayers repairs every
/// player of a 0.260-or-later save).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_repair_pointers(player: u64, major: u32, minor: u32) -> i32 {
    let cp = Cp::of(player);
    let r = pk::own_repair_pointers(player, major, minor);
    if cp.on(EE_CP_PLAYER_DEFER_RESTORE) {
        crate::world::game_hooks::with_world_mut(|w| w.cp_deferred_restores.push((player, r)));
        return r;
    }
    restore_managers(&cp, major, minor, r)
}

/// `EECPRestoreDeferredManagers`: the deferred players' managers restored in their repair order.
///
/// # Safety
/// The deferred players are live.
pub fn ee_cp_pl_restore_deferred(major: u32, minor: u32) {
    let list = crate::world::game_hooks::with_world_mut(|w| std::mem::take(&mut w.cp_deferred_restores));
    for (player, r) in list {
        restore_managers(&Cp::of(player), major, minor, r);
    }
}

fn placement_restore(cp: &Cp) -> i32 {
    let s = cp.place_scope(plce::RESTORE);
    // SAFETY: the player's context
    let r = pg::placement_restore(&cp.ctx) as i32;
    s.i(r as i64).state(cp.placement().as_deref());
    r
}

/// The rest of RepairPointers: the placement, the centres, the timers, the favourites, the stranded units.
fn restore_managers(cp: &Cp, major: u32, minor: u32, result: i32) -> i32 {
    let s = cp.scope(cpev::RESTORE_MANAGERS);
    s.i(major as i64).i(minor as i64).i(result as i64);
    let mut r = result;
    if r == 0 {
        r = placement_restore(cp);
    }
    if r == 0 {
        cp.fields().rebase_attack_time(cp.now());
        r = pg::centers_restore(&cp.ctx, major as u32, minor as u32) as i32;
        if r == 0 {
            cp.fields().rebase_expansion_time(cp.now());
        }
    }
    cp.fields().after_restore(r == 0);
    pg::restore_favorites(&cp.ctx);
    cp.fields().mSeed = (cp.ctx.player_id % 10) as _;
    for unit in cp.own_units() {
        let facts = unit_view(unit, |u| {
            let c = u.class();
            (
                u.tile_xy().0 as i32,
                u.complex_unit_handle() != 0,
                u.tile().map(|t| t.terrain_type()),
                c.map_or(0, |c| c.unit_type()) as u32,
                c.map_or(0, |c| c.domains()),
                c.is_some_and(|c| c.unit_class().fields.mIsProjectile),
            )
        });
        let Some((x, complex, terrain, unit_type, domains, projectile)) = facts else { continue };
        if ops::stranded(x, complex, terrain, unit_type, domains, projectile, || {
            cp.q(EE_CP_PLAYER_CAN_MOVE_ON, unit, 0, &[ops::TERRAIN_CLIFF]) != 0
        }) {
            cp.q(EE_CP_PLAYER_ADD_STRANDED, unit, 0, &[]);
        }
    }
    cp.fields().old_expansion_timers(u32::from(major > 0), minor as u32);
    s.i(r as i64);
    r
}

// ---------------------------------------------------------------------------------------------------------------
// The load and the save

/// `new EECPPlacement(player)` into `placement`: no town centre tile, a new Rust placement.
/// `EECPPlacement::Load` and `Save`: the town centre tile (U2DPoint's own: x, then y while the result is 0; 4 when
/// the file is closed), in its PLCE scope (TEST ONLY: a load records the result and the state after, a save the state
/// before and the result).
fn placement_file(c: &SaveCtx, load: bool) -> i32 {
    let cp = &c.cp;
    let placement = cp.placement();
    let s = cp.place_scope(if load { plce::LOAD } else { plce::SAVE });
    if !load {
        s.state(placement.as_deref());
    }
    let mut result = 4;
    if cp.q(EE_CP_PLAYER_FILE_OPEN, c.file, 0, &[]) != 0 {
        let op = if load { EE_UNITS_PLAYER_SAVE_READ_LONG } else { EE_UNITS_PLAYER_SAVE_WRITE_LONG };
        let mut sf = super::file::SaveFile::new(ptr_mut(c.file), c.primitive);
        for k in 0..2 {
            let cur = cp.ctx.town_tile().map_or(0, |t| t[k]);
            let mut io = EeUnitsPlayerSaveIo { i: cur as i64, ..Default::default() };
            result = sf.call(op, &mut io);
            if load {
                cp.ctx.town_access(Some((k, io.i as i32)));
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
    result
}

/// The save's callback context: the player and its file.
struct SaveCtx {
    cp: Cp,
    file: u64,
    major: u32,
    minor: u32,
    primitive: EeUnitsPlayerSaveFn,
}

fn primitive() -> EeUnitsPlayerSaveFn {
    crate::units::player_save_members::file_primitive
}

fn make_save_file<'a>(c: &'a SaveCtx) -> super::file::SaveFile<'a> {
    super::file::SaveFile::from_fn(move |op, index, io| {
        let cp = &c.cp;
        let file = ptr_mut(c.file);
        match op {
            save::EE_CP_SAVE_PLACEMENT_LOAD => placement_file(c, true),
            save::EE_CP_SAVE_PLACEMENT_SAVE => placement_file(c, false),
            save::EE_CP_SAVE_TOWN_TILE => {
                io.i = cp.ctx.town_tile().map_or(0, |t| t[index as usize]) as i64;
                0
            }
            save::EE_CP_SAVE_SET_TOWN_TILE => {
                cp.ctx.town_access(Some((index as usize, io.i as i32)));
                0
            }
            save::EE_CP_SAVE_CENTER_LOAD => {
                let mut sf = super::file::SaveFile::new(file, c.primitive);
                pg::center_load(&cp.ctx, &mut sf, c.major, c.minor)
            }
            save::EE_CP_SAVE_CENTER_SAVE => {
                let mut sf = super::file::SaveFile::new(file, c.primitive);
                pg::center_save_at(&cp.ctx, index as usize, &mut sf, c.major, c.minor)
            }
            _ => super::file::SaveFile::new(file, c.primitive).call_at(op, index, io),
        }
    })
}

/// `Save`: the player's, then ee_sim::cp::save's block.
pub fn ee_cp_pl_save(player: u64, major: u32, minor: u32, file: u64) -> i32 {
    let cp = Cp::of(player);
    let r = cp.q(EE_CP_PLAYER_BASE_SAVE, file, 0, &[major as i64, minor as i64]) as i32;
    let now = cp.now();
    let primitive = primitive();
    let c = SaveCtx { cp, file, major, minor, primitive };
    let mut sf = make_save_file(&c);
    save::save(&mut sf, c.cp.fields(), major, minor, now, r)
}

/// `Load`: the player's, then ee_sim::cp::save's block; the favourites and their history and the running values
/// put back at the first tick (the load's EnterEpoch picks new favourites after this).
pub fn ee_cp_pl_load(player: u64, major: u32, minor: u32, file: u64) -> i32 {
    let cp = Cp::of(player);
    let r = cp.q(EE_CP_PLAYER_BASE_LOAD, file, 0, &[major as i64, minor as i64]) as i32;
    let primitive = primitive();
    let c = SaveCtx { cp, file, major, minor, primitive };
    let mut loaded = EeCpLoaded::default();
    let mut sf = make_save_file(&c);
    let r = save::load(&mut sf, c.cp.fields(), major, minor, r, &mut loaded);
    // the id the base Load read (the context was made before it)
    let cp = Cp::of(player);
    let id = cp.ctx.player_id;
    if loaded.favorites_ok && save::has_live_state(major as u32, minor as u32) {
        let f = cp.fields();
        let favorites = (f.mFavoriteLandType, f.mFavoriteSeaType, f.mFavoriteAirType, f.mFavoriteSpaceType);
        let history = f.lists().history.clone();
        world_after_load(Box::new(move |w| {
            let Some(pid) = crate::ids::PlayerId::new(id as u8) else { return };
            let Some(p) = w.player_mut(pid) else { return };
            if (std::ptr::from_ref(p) as usize as u64) != player {
                return;
            }
            let Some(cp) = p.computer_mut() else { return };
            let f = &mut cp.fields;
            (f.mFavoriteLandType, f.mFavoriteSeaType, f.mFavoriteAirType, f.mFavoriteSpaceType) = favorites;
            f.lists_mut().history = history;
        }));
    }
    if loaded.running {
        world_after_load(Box::new(move |w| {
            let Some(pid) = crate::ids::PlayerId::new(id as u8) else { return };
            let Some(p) = w.player_mut(pid) else { return };
            if (std::ptr::from_ref(p) as usize as u64) != player {
                return;
            }
            let Some(cp) = p.computer_mut() else { return };
            let f = &mut cp.fields;
            f.mPopulationCap = loaded.population_cap as _;
            f.mIsEnableTimeSet = loaded.enable_time_set;
            f.mRegroupPending = loaded.regroup_pending;
            f.mNextPopulationTime = loaded.next_population_time as _;
            f.mLastDamagedTime = loaded.last_damaged_time as _;
        }));
    }
    r
}

/// The experiments' timers' and the resource state's blocks (EECPSaveExperimentTimers .. EECPLoadResourceState):
/// `what` 0 saves the timers, 1 loads them, 2 saves the resource state, 3 loads it; `player` is any computer
/// Pending after-load work returned by [`cp_state_block`].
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

/// Computer-player experiment timers and resource-state save/load block.
///
/// # Safety
/// `file` is a live `FSFile`.
pub fn cp_state_block(
    world: &mut crate::World,
    file: u64,
    what: u32,
    primitive: EeUnitsPlayerSaveFn,
) -> (i32, Option<LoadedCpBlock>) {
    let f = ptr_mut(file);
    match what {
        0 => {
            let mut sf = super::file::SaveFile::new(f, primitive);
            let running = world.cp_timers.running;
            (super::timers::save_timers(&mut sf, &running), None)
        }
        1 => {
            let mut sf = super::file::SaveFile::new(f, primitive);
            let (r, t) = super::timers::load_timers(&mut sf);
            if let Some(t) = t {
                world.cp_timers.loaded = Some(t);
            }
            (r, (r == 0).then_some(LoadedCpBlock::Timers))
        }
        2 => {
            let running = world.cp_timers.running;
            let n = world_read(|t| WorldView::global(t).map_or(0, |w| w.num_players()) as u32);
            let mut c = StateCtx { world, file, primitive, zones: Vec::new(), x: 0, y: 0 };
            let mut sf = make_state_file(&mut c);
            (super::timers::save_resource_state(&mut sf, &running, n), None)
        }
        _ => {
            let mut c = StateCtx { world, file, primitive, zones: Vec::new(), x: 0, y: 0 };
            let mut sf = make_state_file(&mut c);
            let (r, claims) = super::timers::load_resource_state(&mut sf);
            drop(sf);
            let pending = (r == 0).then(|| LoadedCpBlock::Claims(std::mem::take(&mut c.zones)));
            if claims.is_some() {
                world.cp_timers.claims = claims;
            }
            (r, pending)
        }
    }
}

/// `gWorld.mPlayers[id]`'s `mComputerPlayer` (0: none or past the players; was EEComputerPlayer.cpp's)
fn computer_player_at(id: u32) -> u64 {
    world_read(|t| {
        crate::world::WorldView::global(t)
            .filter(|w| u64::from(id) < w.num_players())
            .and_then(|w| w.player(id as usize))
            .map_or(0, |p| p.computer_player_handle())
    })
}

/// `EEAfterLoad(f)` with `&mut World`: the game's first after-load list (ee_game physics.rs)
fn world_after_load(f: Box<dyn FnOnce(&mut crate::World) + Send>) {
    crate::world::game_hooks::after_load_world(f);
}

/// The world's computer player `id` (its `EEPlayer*`; 0: none or past the players).
///
/// # Safety
/// On the simulation thread.
pub fn computer_at(id: u32) -> u64 {
    computer_player_at(id)
}

struct StateCtx<'a> {
    world: &'a crate::World,
    file: u64,
    primitive: EeUnitsPlayerSaveFn,
    /// a load's zones, by player id
    zones: Vec<Vec<EeCpDangerZone>>,
    x: i32,
    y: i32,
}

fn make_state_file<'a>(c: &'a mut StateCtx<'_>) -> super::file::SaveFile<'a> {
    super::file::SaveFile::from_fn(move |op, index, io| match op {
        EE_CP_STATE_ZONES => {
            io.i = crate::ids::PlayerId::new(index as u8)
                .and_then(|pid| c.world.computer_player(pid))
                .map_or(0, |cp| cp.fields.lists().zones.len() as i64);
            0
        }
        EE_CP_STATE_ZONE => {
            let z = crate::ids::PlayerId::new(index as u8)
                .and_then(|pid| c.world.computer_player(pid))
                .expect("ee_sim::cp: computer player")
                .fields
                .lists()
                .zones[io.i as usize];
            io.i = match io.b {
                0 => z.x as i64,
                1 => z.y as i64,
                _ => z.time as i64,
            };
            0
        }
        EE_CP_STATE_PUSH_PLAYER => {
            c.zones.push(Vec::new());
            0
        }
        EE_CP_STATE_PUSH_ZONE => {
            match io.b {
                0 => c.x = io.i as i32,
                1 => c.y = io.i as i32,
                _ => {
                    let z = EeCpDangerZone { x: c.x, y: c.y, time: io.i as u32 };
                    if let Some(last) = c.zones.last_mut() {
                        last.push(z);
                    }
                }
            }
            0
        }
        _ => super::file::SaveFile::new(ptr_mut(c.file), c.primitive).call_at(op, index, io),
    })
}

// ---------------------------------------------------------------------------------------------------------------
// The favourite screener and the hero count

/// `EEAIFOFavoriteUnitScreener(player, kind, epoch, 0).Screen(class)` for an enabled class `class`.
pub(crate) fn favorite_screen(ctx: &EeCpPlaceCtx, class: u64, domain_kind: i32, epoch: i64) -> bool {
    let cp = Cp { ctx: ctx.clone() };
    let Some((facts, technology)) = with_class_view(class, |c| {
        let f = &c.unit_class().fields;
        let facts = FavoriteClass {
            epoch: f.mEpoch,
            max_velocity: f.mMaxVelocity,
            attack: f.mAttack,
            category: f.mCategory,
            domains: f.mDomains,
            ai_kind: f.mAIKind,
            calamity_powers: f.mHasCalamityPowers,
            conversion_rate: f.mConversionRate,
            priest: false,
            ammo_type: f.mAmmoType,
            medic: f.mIsMedic,
            transport: false,
            family: f.mFamily,
            flies_over: false,
            unit_type: f.mUnitType,
        };
        (facts, c.technology())
    }) else {
        return false;
    };
    let epoch = if (0..cp.q(EE_CP_PLAYER_EPOCH_COUNT, 0, 0, &[])).contains(&epoch) { epoch as i32 } else { 0 };
    if !ops::screen_class(&facts, epoch, 0) {
        return false;
    }
    let d = ops::domain(&facts);
    let allowed = match d {
        ops::Domain::Air => domain_kind == super::events::EE_CP_FAVORITE_AIR,
        ops::Domain::Sea => domain_kind == super::events::EE_CP_FAVORITE_SEA,
        ops::Domain::Space => domain_kind == super::events::EE_CP_FAVORITE_SPACE,
        ops::Domain::Land => domain_kind == super::events::EE_CP_FAVORITE_LAND,
    };
    if !allowed {
        return false;
    }
    // the class's node live, its builder's node live or the builder present
    let node_live = |id: i64| -> Option<(bool, i64)> {
        let (scen, first) = cp
            .with_view(|p| {
                let n = p.tech_tree()?.node(id)?;
                let scen = n.fields().mScenEditorObsoleted;
                Some((scen, n.unit_class(0)))
            })
            .flatten()?;
        let obsolete = cp.q(EE_CP_PLAYER_NODE_OBSOLETE, 0, 0, &[id]) != 0;
        Some((!obsolete && !scen, first))
    };
    let Some((true, first)) = node_live(technology) else { return false };
    let Some(builder_tech) =
        world_read(|t| (first >= 0).then(|| ClassView::by_index(t, first as usize)).flatten().map(|b| b.technology()))
    else {
        return false;
    };
    let Some((builder_live, _)) = node_live(builder_tech) else { return false };
    if !builder_live && count_own(&cp, first as i32) <= 0 {
        return false;
    }
    let class_test = |op: i32| cp.q(op, class, 0, &[]) != 0;
    let facts = FavoriteClass {
        priest: d != ops::Domain::Land && class_test(EE_CP_PLAYER_CLASS_IS_PRIEST),
        transport: class_test(EE_CP_PLAYER_CLASS_IS_TRANSPORT),
        flies_over: d == ops::Domain::Land && class_test(EE_CP_PLAYER_CLASS_FLIES_OVER),
        ..facts
    };
    ops::is_favorite(&facts, d, |set| {
        if cp.q(EE_CP_PLAYER_SET_EMPTY, 0, 0, &[set]) != 0 {
            None
        } else {
            Some(cp.q(EE_CP_PLAYER_SET_HAS, 0, 0, &[set, facts.unit_type as i64]) != 0)
        }
    })
}

/// `EECPCountOwn` with its PLCE scope.
fn count_own(cp: &Cp, unit_type: i32) -> i32 {
    let s = cp.place_scope(plce::COUNT_OWN);
    s.i(unit_type as i64);
    // SAFETY: the player's context
    let r = pg::count_own(&cp.ctx, unit_type);
    s.i(r as i64);
    r
}

/// `GetHeroCount`: the player's heroes by class (`by_class`) plus what its land buildings make (`requests`).
///
/// # Safety
/// As [`ee_cp_pl_set_combat_state`].
pub fn ee_cp_pl_hero_count(player: u64, by_class: bool, requests: bool) -> i32 {
    let own: Vec<u64> = with_player_view(player, |p| p.units().map(|u| u.handle()).collect()).unwrap_or_default();
    let unit_ids: Vec<crate::ids::UnitId> =
        crate::cp::cp_world(|w| own.into_iter().filter_map(|u| crate::cp::unit_id_in(w, u)).collect());
    world_read(|t| {
        let hero = |class: i64| {
            class > 0 && ClassView::by_index(t, class as usize).is_some_and(|c| c.ai_kind() as u32 == ops::AI_KIND_HERO)
        };
        let units: Vec<UnitView<'_>> = unit_ids.into_iter().filter_map(|id| UnitView::of_id(t, id)).collect();
        let mut count: i32 = 0;
        if by_class {
            let mut types: Vec<u32> = units
                .iter()
                .filter_map(|u| {
                    let c = u.class()?;
                    let hp = u.hit_points() as i32;
                    ops::hero_walk_counts(u.complex_unit_handle() != 0, hp, c.category() as u32, c.unit_type() as u32)
                        .then_some(c.unit_type() as u32)
                })
                .collect();
            types.sort();
            // each class's units counted as one list (CountUnits)
            let mut i = 0;
            while i < types.len() {
                let n = types[i..].iter().take_while(|&&k| k == types[i]).count();
                if hero(types[i] as i64) {
                    count = count.wrapping_add(n as i32);
                }
                i += n;
            }
        }
        let mut requested: i32 = 0;
        if requests {
            let made = |tech: i64| -> i64 {
                crate::cp::cp_player_view(t, player)
                    .and_then(|p| p.tech_tree()?.node(tech).map(node_data_unit_class))
                    .unwrap_or(0)
            };
            for u in &units {
                let Some(c) = u.complex_unit() else { continue };
                if !c.class().is_some_and(|k| k.land_building()) {
                    continue;
                }
                let research = c.current_research();
                if research != ops::TECH_NONE as i64 && hero(made(research)) {
                    requested += 1;
                }
                for k in (0..c.build_queue_len()).rev() {
                    if c.build_queue_technology(k).is_some_and(|tech| hero(made(tech))) {
                        requested += 1;
                    }
                }
            }
        }
        count.wrapping_add(requested)
    })
}
