//! The per-unit Lua interface's state (`EECPUnitsState`, EECPNextUnits.cpp before; docs/AI_LUA_UNITS.md): the
//! held set, the events, the swap forwarding, the enemy memory, the reflex switches, the per-step limits, the danger
//! layers (threat, lost, influence) and the route over their cells, and the save block's state. The world owns
//! each state. The computer player holds a generational key in `EEComputerPlayer::mUnitsState`.
//!
//! Everything here is plain data and arithmetic: the game's reads come in as arguments (`units_game.rs` reads them
//! through the world views). Values keep the C++'s `long` (`c_long`: 32 bits on Windows), and the containers keep the
//! C++'s orders: `std::set`/`std::map` are `BTreeSet`/`BTreeMap` (the same key order), the vectors stay vectors.
//! The route's open list pops its distinct (cost, cell) pairs in ascending order whatever the heap, so a
//! `MinQueue` (crate::order) pops them as `std::pop_heap` with `std::greater` did.

// c_long is i32 on Windows and i64 on LP64: the casts to i32 are the save's, needed on the one
#![allow(clippy::unnecessary_cast)]

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;

use crate::ai::units_lua::EeAiUnitsSortEntry;
use crate::ai::units_save::{self, EeAiUnitsEvent, EeAiUnitsLimits, EeAiUnitsMark, EeAiUnitsRemembered, UnitsSave};
use crate::cp::{Change, Selection};

pub const EV_ATTACKED: i32 = 1;
pub const EV_DIED: i32 = 2;
pub const EV_CREATED: i32 = 3;
pub const EV_BUILT: i32 = 4;
pub const EV_IDLE: i32 = 5;
pub const EV_SWAPPED: i32 = 6;
pub const EV_CONVERTED: i32 = 7;
pub const EV_ATTACK_PLAYER: i32 = 8;
pub const EV_DEFEND_PLAYER: i32 = 9;
pub const EV_FLARE: i32 = 10;
/// The events' names by kind (`kEventNames`).
pub const EVENT_NAMES: [&std::ffi::CStr; 11] = [
    c"",
    c"attacked",
    c"died",
    c"created",
    c"built",
    c"idle",
    c"swapped",
    c"converted",
    c"attack_player",
    c"defend_player",
    c"flare",
];

/// The danger layers' and the route's cell (tiles).
pub const DANGER_CELL: i32 = 4;
/// The "looked at" layer's cell and grid (upstream intel.c: `INTEL_CELL` 6, the map up to 600 tiles).
pub const LOOKED_CELL: i32 = 6;
pub const LOOKED_NC: i32 = 600 / LOOKED_CELL + 1;
/// The "looked at" layer's reach (tiles from the cell's middle).
pub const LOOKED_REACH: i32 = 8;
/// The lost layer remembers a bad trade this long (Age of AI's 20 minutes).
pub const LOST_MS: i32 = 1_200_000;
/// (minute, cell) records of the lost layer.
pub const MAX_TRADES: usize = 1024;
/// The influence layer's spread (cells).
pub const INFLUENCE_SPREAD: i32 = 3;
pub const MAX_EVENTS: usize = 512;
pub const MAX_REMEMBERED: usize = 4000;
/// The micro step's period (game ms).
pub const MICRO_MS: i32 = 250;
pub const MICRO_BUDGET: i64 = 300_000;
pub const MICRO_NONE: i32 = i32::MAX;

/// A changed micro deadline and whether to run the script on this tick.
/// Preserve the original cadence across a late tick without replaying missed calls.
pub(super) fn micro_step(previous: i32, now: i32) -> Option<(i32, bool)> {
    if previous == MICRO_NONE {
        return None;
    }
    let mut deadline = if previous < 0 { now.wrapping_add(MICRO_MS) } else { previous };
    if now < deadline {
        return (deadline != previous).then_some((deadline, false));
    }
    while deadline <= now {
        deadline += MICRO_MS;
    }
    Some((deadline, true))
}

/// The VM may restore or replace its per-unit state during script entry.
/// Carry only the player and pending deadline between scheduler borrows.
pub(super) struct MicroDeadline {
    pub player: super::CpHandle,
    pub time: i32,
    pub due: bool,
}

impl MicroDeadline {
    /// Commit before invoking a due script. When it isn't due, or the VM
    /// has no micro entry, the scheduler can keep scanning the same World.
    pub fn apply(self, world: &mut crate::World) -> Option<super::CpHandle> {
        if let Some(key) = self.player.units_key(world) {
            if let Some(state) = world.ai_units_states_mut().get_mut(key) {
                state.micro_next = self.time;
            }
        }
        self.due.then_some(self.player)
    }
}

/// A swap's forwarding entry lives 10 minutes.
pub const FORWARD_MS: i32 = 600_000;

/// One queued event (`UnitsEvent`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnitsEvent {
    pub kind: i32,
    pub unit: i32,
    pub other: i32,
    pub unit_type: i32,
    pub amount: i32,
    pub time: i32,
}

/// The enemy memory's entry (`Remembered`, AI_LUA_UNITS §2.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Remembered {
    pub player: i32,
    pub unit_type: i32,
    pub x: i32,
    pub y: i32,
    pub hp: i32,
    pub seen: i32,
    pub building: i32,
}

/// `ai.mark`: the script's own danger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DangerMark {
    pub x: i32,
    pub y: i32,
    pub r: i32,
    pub value: i32,
    pub until: i32,
}

/// Generational arena key for a computer player's [`UnitsState`] (`EEComputerPlayer::mUnitsState`).
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub struct UnitsStateId {
    index: u32,
    gen: u32,
}

impl Selection for UnitsStateId {
    type Matched<'w> = &'w UnitsState;

    fn select_in(self, world: &crate::World) -> Option<&UnitsState> {
        world.ai_units_states().get(self)
    }
}

/// Editing Lua scratch data never grants the caller a mutable World.
pub(super) struct EditState<F>(pub UnitsStateId, pub F);

impl<F: FnOnce(&mut UnitsState) -> R, R> Change for EditState<F> {
    type Output = R;

    fn apply_in(self, w: &mut crate::World) -> R {
        (self.1)(w.ai_units_states_mut().get_mut(self.0).expect("live UnitsState"))
    }
}

/// Collect into the script's buffers while following immutable world links.
/// The state is restored before any Lua operations or host calls.
pub(super) struct ScanState<F>(pub UnitsStateId, pub F);

impl<F: FnOnce(&crate::World, &mut UnitsState) -> R, R> Change for ScanState<F> {
    type Output = R;

    fn apply_in(self, w: &mut crate::World) -> R {
        self.0.scan(w, self.1)
    }
}

pub(super) enum RouteChange {
    Clear(UnitsStateId),
    Take(UnitsStateId, i64),
}

impl Change for RouteChange {
    type Output = ();

    fn apply_in(self, w: &mut crate::World) {
        match self {
            Self::Clear(key) => key.clear_routes(w),
            Self::Take(key, handle) => key.take_route(w, handle),
        }
    }
}

pub(super) struct UpdateHeld<F> {
    pub key: UnitsStateId,
    pub count: usize,
    pub take: bool,
    pub select: F,
}

impl<F: Fn(&crate::World, &UnitsState, usize) -> Option<crate::ids::UnitId>> Change for UpdateHeld<F> {
    type Output = i32;

    fn apply_in(self, w: &mut crate::World) -> i32 {
        let mut handled = 0;
        for i in 0..self.count {
            let state = self.key.select_in(w).expect("live UnitsState");
            let Some(unit) = (self.select)(w, state, i) else { continue };
            self.key.set_held(w, unit, self.take);
            handled += 1;
        }
        handled
    }
}

impl crate::cp::objects::EeCpObjects {
    /// Resolve the script's generation alongside the player's next-engine state.
    pub(super) fn units_state<'w>(&self, world: &'w crate::World) -> Option<&'w UnitsState> {
        self.mUnitsState?.select_in(world)
    }
}

/// A player reset must retain its units until the old interpreter closes.
/// Destruction releases list contents, then units, before closing the interpreter.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Retirement {
    Reset,
    Destroy,
}

pub(super) const ENGINE_NEXT: u8 = 1;

impl Retirement {
    pub(super) fn detach(self, me: super::CpHandle, world: &mut crate::World) -> crate::cp::objects::CpNextStateHandle {
        fn computer(world: &mut crate::World, me: super::CpHandle) -> &mut crate::world::ComputerPlayer {
            world.player_by_handle_mut(me.0).expect("registered player").computer_mut().expect("computer player")
        }
        match self {
            Self::Reset => computer(world, me).objects.mEngine = ENGINE_NEXT,
            Self::Destroy => {
                computer(world, me).fields.mLists = None;
                me.remove_units(world);
            }
        }
        std::mem::replace(&mut computer(world, me).objects.mNextState, crate::cp::objects::CpNextStateHandle::NONE)
    }
}

/// Keep the player registered while Lua closes: finalizers can inspect it.
/// Without a VM the same edit can detach the remaining player data.
pub(super) struct RetirePlayer {
    pub player: super::CpHandle,
    pub reason: Retirement,
}

#[derive(Default)]
pub(super) struct Released {
    pub computer: Option<Box<crate::world::ComputerPlayer>>,
    pub units: Option<UnitsState>,
}

impl RetirePlayer {
    fn close_in(&self, world: &mut crate::World) -> (crate::cp::objects::CpNextStateHandle, Released) {
        let interpreter = self.reason.detach(self.player, world);
        if interpreter.is_null() {
            (interpreter, self.finish_in(world))
        } else {
            (interpreter, Released::default())
        }
    }

    fn finish_in(&self, world: &mut crate::World) -> Released {
        let mut released = Released::default();
        match self.reason {
            Retirement::Reset => released.units = self.player.remove_units(world),
            Retirement::Destroy => {
                released.computer = world.player_by_handle_mut(self.player.0).and_then(|p| p.computer.take())
            }
        }
        released
    }
}

#[cfg(not(test))]
pub(super) struct DetachInterpreter<'a>(pub &'a RetirePlayer);

#[cfg(not(test))]
impl crate::units::player_native::PlayerMutation for DetachInterpreter<'_> {
    type Output = (crate::cp::objects::CpNextStateHandle, Released);
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        self.0.close_in(world)
    }
}

#[cfg(not(test))]
impl crate::units::player_native::PlayerMutation for RetirePlayer {
    type Output = Released;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        self.finish_in(world)
    }
}

impl super::CpHandle {
    /// State lookup, including players under construction before slot assignment.
    pub(super) fn units_key(self, world: &crate::World) -> Option<UnitsStateId> {
        world
            .player_by_handle(self.0)
            .expect("ee_sim::cp: null player handle")
            .computer()
            .expect("ee_sim::cp: player is not a computer player")
            .objects
            .mUnitsState
    }

    /// Resolve the player's generation in the same world as the queried unit.
    pub(crate) fn units_in(self, world: &crate::World) -> Option<&UnitsState> {
        world.ai_units_states().get(self.units_key(world)?)
    }

    pub(super) fn held_for_reflex(self, world: &crate::World, id: i32) -> bool {
        self.units_in(world).is_some_and(|s| s.reflex_held && s.held.contains(&id))
    }

    /// None suppresses the response. Otherwise the flag says whether the
    /// personality may choose militia instead of a danger zone.
    pub(crate) fn danger_response(self, world: &crate::World, unit: Option<i32>) -> Option<bool> {
        let Some(state) = self.units_in(world) else { return Some(true) };
        let held = unit.is_some_and(|id| state.held.contains(&id));
        (state.reflex_danger && (!held || state.reflex_held)).then_some(state.reflex_militia)
    }

    /// Install the arena entry and its key in the same exclusive world borrow.
    pub(super) fn ensure_units(self, world: &mut crate::World) -> UnitsStateId {
        if let Some(key) = self.units_key(world) {
            return key;
        }
        let key = world.ai_units_states_mut().insert(UnitsState::default());
        world.player_by_handle_mut(self.0).unwrap().computer_mut().unwrap().objects.mUnitsState = Some(key);
        key
    }

    /// Drop this script’s route references in the same world as its generational state.
    pub(super) fn remove_units(self, world: &mut crate::World) -> Option<UnitsState> {
        let key = world
            .player_by_handle_mut(self.0)
            .expect("ee_sim::cp: null player handle")
            .computer_mut()
            .expect("ee_sim::cp: player is not a computer player")
            .objects
            .mUnitsState
            .take()?;
        let mut state = world.ai_units_states_mut().remove(key)?;
        release_routes(world, std::mem::take(&mut state.routes));
        Some(state)
    }
}

/// Take a plain-data copy for Lua before charging the script budget. The
/// live queue must remain untouched if charging or writing the table raises.
pub(super) struct BindingEntry<'a> {
    pub player: super::CpHandle,
    pub used: bool,
    pub events: Option<&'a mut [UnitsEvent; MAX_EVENTS]>,
}

impl BindingEntry<'_> {
    pub(super) fn begin_in(self, w: &mut crate::World) -> (UnitsStateId, usize) {
        let key = self.player.ensure_units(w);
        let state = w.ai_units_states_mut().get_mut(key).expect("live UnitsState");
        state.used |= self.used;
        let n = state.events.len();
        if let Some(out) = self.events {
            out[..n].copy_from_slice(&state.events);
        }
        (key, n)
    }
}

#[cfg(not(test))]
pub(super) struct LoadUnits<'a>(pub super::CpHandle, pub &'a [u8]);

#[cfg(not(test))]
impl crate::units::player_native::PlayerMutation for LoadUnits<'_> {
    type Output = bool;
    fn apply_in(self, w: &mut crate::World) -> bool {
        let key = self.0.ensure_units(w);
        w.ai_units_states_mut().get_mut(key).expect("live UnitsState").load(self.1)
    }
}

/// Find the next active seat without caching references across a script.
pub(super) fn next_seat(
    world: &crate::World,
    slots: &mut std::ops::Range<u8>,
) -> Option<(super::CpHandle, UnitsStateId)> {
    slots.find_map(|slot| {
        let player = world.player(crate::ids::PlayerId::new(slot)?)?;
        let cp = player.computer()?;
        if cp.objects.mNextState.is_null() || !cp.fields.mActive {
            return None;
        }
        let key = cp.objects.mUnitsState?;
        world.ai_units_states().get(key)?;
        Some((super::CpHandle(player.as_handle()), key))
    })
}

fn remembered_alive(world: &crate::World, id: i32) -> bool {
    if id <= 0 {
        return false;
    }
    let handle = crate::units::uu_cases::world_unit_in(world, id as u32);
    crate::world::UnitView::from_world_handle(world, handle)
        .is_some_and(|u| u.valid() && u.hit_points() > 0 && u.class_in(world).is_some())
}

fn release_routes(world: &mut crate::World, routes: BTreeMap<i64, u64>) {
    for handle in routes.into_values() {
        crate::astar::request::release_in(world, handle);
    }
}

impl UnitsState {
    pub(super) fn route_length(&self, world: &crate::World, handle: i64) -> i64 {
        let Some(request) = self.routes.get(&handle) else { return -2 };
        crate::ids::PathRequestId::from_raw(*request)
            .and_then(|id| world.path_requests.get(id))
            .filter(|q| q.r.done)
            .map_or(-1, |q| q.path.len() as i64)
    }
}

impl UnitsStateId {
    /// Keep this generation reserved during a pure world query. The closure
    /// can inspect the unit and class arenas, but cannot replace the slot.
    pub(super) fn scan<R>(self, world: &mut crate::World, f: impl FnOnce(&crate::World, &mut UnitsState) -> R) -> R {
        let mut state = std::mem::take(world.ai_units_states_mut().get_mut(self).expect("live UnitsState"));
        let value = f(world, &mut state);
        *world.ai_units_states_mut().get_mut(self).expect("reserved UnitsState") = state;
        value
    }

    pub(super) fn clear_routes(self, world: &mut crate::World) {
        let state = world.ai_units_states_mut().get_mut(self).expect("live UnitsState");
        let old = std::mem::take(&mut state.routes);
        release_routes(world, old);
    }

    pub(super) fn take_route(self, world: &mut crate::World, handle: i64) {
        let state = world.ai_units_states_mut().get_mut(self).expect("live UnitsState");
        state.tiles.clear();
        let Some(request) = state.routes.remove(&handle) else { return };
        self.scan(world, |world, state| {
            if let Some(q) = crate::ids::PathRequestId::from_raw(request).and_then(|id| world.path_requests.get(id)) {
                state.tiles.extend(q.path.iter().map(|&[x, y]| (x, y)));
            }
        });
        crate::astar::request::release_in(world, request);
    }

    /// Update the script's held set and the engine's detachment together.
    /// Buildings change ownership in the script only.
    pub(super) fn set_held(self, world: &mut crate::World, id: crate::ids::UnitId, take: bool) {
        let Some(unit) = world.units().get(id) else { return };
        let saved = unit.rts.mUnitID as i32;
        let class = unit.unit.mUnitClass;
        let held = &mut world.ai_units_states_mut().get_mut(self).expect("live UnitsState").held;
        let changed = if take { held.insert(saved) } else { held.remove(&saved) };
        if !changed
            || class
                .and_then(|k| world.class(k))
                .is_some_and(|c| crate::units::cls_dispatch::is_building(c.fields.mCategory as usize))
        {
            return;
        }
        let Some(unit) = world.units_mut().get_mut(id) else { return };
        if unit.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
            if take {
                crate::cp::player_ops::detach_unit(&mut unit.complex);
            } else {
                unit.complex.mIsDetachedFromAI = false;
            }
        }
    }

    pub const fn to_raw(self) -> u64 {
        ((self.gen as u64) << 32) | (self.index as u64)
    }

    pub const fn from_raw(raw: u64) -> Option<Self> {
        let gen = (raw >> 32) as u32;
        if gen == 0 {
            None
        } else {
            Some(Self { index: raw as u32, gen })
        }
    }
}

impl crate::ids::ArenaKey for UnitsStateId {
    fn from_parts(index: u32, gen: u32) -> Self {
        Self { index, gen }
    }

    fn index(self) -> u32 {
        self.index
    }

    fn gen(self) -> u32 {
        self.gen
    }
}

/// The state (`EECPUnitsState`).
#[derive(Debug)]
pub struct UnitsState {
    pub held: BTreeSet<i32>,
    pub events: Vec<UnitsEvent>,
    pub dropped: i32,
    /// unit -> its index in `events` (one attacked event per delivery)
    pub attacked_at: BTreeMap<i32, i32>,
    /// old id -> (new id, game ms)
    pub forward: BTreeMap<i32, (i32, i32)>,
    pub memory: BTreeMap<i32, Remembered>,
    pub memory_ms: i32,
    pub memory_next: i32,
    pub reflex_naval_flee: bool,
    pub reflex_danger: bool,
    /// the engine's citizen militia (EECPRMMilitia); off when the script fights its own
    pub reflex_militia: bool,
    /// the militia and the danger zones act on the script's held citizens too (lib/verbs.lua)
    pub reflex_held: bool,
    /// a binding was called (the save's shadow step cannot replay commands)
    pub used: bool,
    /// -1: not started; 0x7fffffff: the script has no micro
    pub micro_next: i32,
    pub orders_this_step: i32,
    pub unit_orders_this_step: i32,
    /// the game ms of the counters above
    pub step_stamp: i32,
    /// the threat layer (AI_LUA_UNITS §4.4): DANGER_CELL cells, rebuilt every game second
    pub threat: Vec<i32>,
    pub danger_w: i32,
    pub danger_h: i32,
    /// own citizens hurt: (x + y * 65536, game ms), 2 minutes
    pub hurt: Vec<(i32, i32)>,
    pub marks: Vec<DangerMark>,
    /// the "looked at" layer (intel.c): (cell x, cell y) -> the game ms a unit of the player or an ally was near
    pub looked: BTreeMap<(i32, i32), i32>,
    /// the lost layer (§4.4): (minute, cell) -> (lost, dealt), 20 minutes
    pub trades: BTreeMap<(i32, i32), (i32, i32)>,
    pub lost: Vec<i32>,
    /// own strength less the remembered enemies', spread over INFLUENCE_SPREAD cells
    pub influence: Vec<i32>,
    // the route's scratch
    pub g: Vec<i32>,
    pub from: Vec<i32>,
    pub open: Vec<u8>,
    // the bindings' scratch (members: a Lua error never skips a destructor)
    pub ids: Vec<i32>,
    pub ids2: Vec<i32>,
    pub sorted: Vec<EeAiUnitsSortEntry>,
    pub names: BTreeMap<i32, CString>,
    /// tiles as (x, y) (the continent and wall bindings: units_more.rs), the water sites (distance, y, x)
    pub tiles: Vec<(i32, i32)>,
    pub sites: Vec<(i32, i32, i32)>,
    /// ai.wall_route's path requests by handle (ee_sim::astar request.rs; held until read, not saved: a loaded game
    /// forgets them), the last handle given
    pub routes: BTreeMap<i64, u64>,
    pub next_route: i32,
}

impl Default for UnitsState {
    fn default() -> Self {
        UnitsState {
            held: BTreeSet::new(),
            events: Vec::new(),
            dropped: 0,
            attacked_at: BTreeMap::new(),
            forward: BTreeMap::new(),
            memory: BTreeMap::new(),
            memory_ms: 180_000,
            memory_next: 0,
            reflex_naval_flee: true,
            reflex_danger: true,
            reflex_militia: true,
            reflex_held: false,
            used: false,
            micro_next: -1,
            orders_this_step: 0,
            unit_orders_this_step: 0,
            step_stamp: -1,
            threat: Vec::new(),
            danger_w: 0,
            danger_h: 0,
            hurt: Vec::new(),
            marks: Vec::new(),
            looked: BTreeMap::new(),
            trades: BTreeMap::new(),
            lost: Vec::new(),
            influence: Vec::new(),
            g: Vec::new(),
            from: Vec::new(),
            open: Vec::new(),
            ids: Vec::new(),
            ids2: Vec::new(),
            sorted: Vec::new(),
            names: BTreeMap::new(),
            tiles: Vec::new(),
            sites: Vec::new(),
            routes: BTreeMap::new(),
            next_route: 0,
        }
    }
}

/// The squared distance (`EECPUnitsD2`).
pub fn d2(x1: i32, y1: i32, x2: i32, y2: i32) -> i32 {
    let dx = x1.wrapping_sub(x2);
    let dy = y1.wrapping_sub(y2);
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
}

/// The integer square root as the C++ counted it up (`while ((d + 1) * (d + 1) <= q) d++`).
pub fn isqrt_up(q: i32) -> i32 {
    let mut d: i32 = 0;
    while (d + 1) * (d + 1) <= q {
        d += 1;
    }
    d
}

/// A layer as an optional string argument names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Threat,
    Lost,
    Influence,
}

impl UnitsState {
    /// Expire mobile contacts or remove a visible empty site. A building
    /// remains known until its tile is seen again, regardless of its age.
    pub(super) fn forget(&mut self, world: &crate::World, now: i32, mut seen: impl FnMut(i32, i32) -> bool) {
        let ttl = self.memory_ms;
        self.memory.retain(|&id, r| {
            if r.seen == now {
                return true;
            }
            let visible = seen(r.x, r.y);
            if r.building != 0 {
                !visible
            } else {
                now - r.seen <= ttl && (!visible || remembered_alive(world, id))
            }
        });
    }

    /// Sort by distance and then id. A negative limit returns every match.
    pub fn sort_results(&mut self, limit: i32) -> usize {
        self.sorted.sort();
        let n = self.sorted.len();
        usize::try_from(limit).map_or(n, |cap| n.min(cap))
    }

    /// Copy just the ids for the next Lua writes so no borrow spans the calls.
    pub fn copy_result_ids(&self, start: usize, ids: &mut [i32]) {
        let end = start + ids.len();
        for (dst, entry) in ids.iter_mut().zip(&self.sorted[start..end]) {
            *dst = entry.id;
        }
    }

    /// `EECPUnitsForward`: a swapped unit's id followed (8 steps at most).
    pub fn forward_id(&self, mut id: i32) -> i32 {
        for _ in 0..8 {
            match self.forward.get(&id) {
                Some(&(new, _)) => id = new,
                None => break,
            }
        }
        id
    }

    /// `EECPUnitsEventAdd`.
    pub fn event_add(&mut self, kind: i32, unit: i32, other: i32, unit_type: i32, amount: i32, now: i32) {
        if self.events.len() >= MAX_EVENTS {
            self.dropped += 1;
            return;
        }
        self.events.push(UnitsEvent { kind, unit, other, unit_type, amount, time: now });
    }

    /// `EECPUnitsTrade` with the unit's tile (`on_map`: `EECPUnitsOnMap`).
    pub fn trade(&mut self, on_map: bool, x: i32, y: i32, lost: i32, dealt: i32, now: i32) {
        if self.danger_w <= 0 || !on_map || (lost <= 0 && dealt <= 0) {
            return;
        }
        let cx = x / DANGER_CELL;
        let cy = y / DANGER_CELL;
        if cx < 0 || cy < 0 || cx >= self.danger_w || cy >= self.danger_h {
            return;
        }
        let key = (now / 60000, cy * self.danger_w + cx);
        if !self.trades.contains_key(&key) && self.trades.len() >= MAX_TRADES {
            self.trades.pop_first(); // the oldest minute goes first
        }
        let e = self.trades.entry(key).or_insert((0, 0));
        e.0 = e.0.wrapping_add(lost);
        e.1 = e.1.wrapping_add(dealt);
    }

    /// `EECPUnitsOnDamage`'s bookkeeping once its reads are made: `lost` the trade's own loss (0 for an animal's or
    /// an ally's hit), `attacker` the seen attacker's id (0 none), `citizen` whether the unit is a citizen or a
    /// fishing boat, `(x, y)` its tile when `on_map`.
    #[allow(clippy::too_many_arguments)]
    pub fn on_damage(
        &mut self,
        id: i32,
        attacker_player: i32,
        amount: i32,
        lost: i32,
        attacker: i32,
        citizen: bool,
        on_map: bool,
        x: i32,
        y: i32,
        now: i32,
    ) {
        if let Some(&at) = self.attacked_at.get(&id) {
            if at < self.events.len() as i32
                && self.events[at as usize].unit == id
                && self.events[at as usize].kind == EV_ATTACKED
            {
                let e = &mut self.events[at as usize];
                e.amount = e.amount.wrapping_add(amount);
                if attacker != 0 {
                    e.other = attacker;
                }
                e.unit_type = attacker_player;
                e.time = now;
                self.trade(on_map, x, y, lost, 0, now);
                return;
            }
        }
        self.attacked_at.insert(id, self.events.len() as i32);
        self.event_add(EV_ATTACKED, id, attacker, attacker_player, amount, now);
        self.trade(on_map, x, y, lost, 0, now);
        if citizen && attacker_player > 0 && on_map && self.hurt.len() < 256 {
            self.hurt.push((x + y * 65536, now));
        }
    }

    /// Apply swaps that involve this seat in notification order, then expire stale forwards.
    pub(crate) fn on_swaps(&mut self, swaps: Vec<(i32, i32, bool, i32)>, now: i32) {
        for (old, new, new_mine, new_type) in swaps {
            self.forward.insert(old, (new, now));
            if self.held.remove(&old) && new_mine {
                self.held.insert(new);
            }
            self.event_add(EV_SWAPPED, old, new, new_type, 0, now);
        }
        self.forward.retain(|_, v| now.wrapping_sub(v.1) <= FORWARD_MS);
    }

    /// `EECPUnitsWithinLimits` (AI_LUA_UNITS §3.4).
    pub fn within_limits(&mut self, units: i32, now: i32) -> bool {
        if self.step_stamp != now {
            self.step_stamp = now;
            self.orders_this_step = 0;
            self.unit_orders_this_step = 0;
        }
        if self.orders_this_step + 1 > 400 || self.unit_orders_this_step + units > 4000 {
            return false;
        }
        self.orders_this_step += 1;
        self.unit_orders_this_step += units;
        true
    }

    /// The layer's vector.
    pub fn layer(&self, layer: Layer) -> &Vec<i32> {
        match layer {
            Layer::Threat => &self.threat,
            Layer::Lost => &self.lost,
            Layer::Influence => &self.influence,
        }
    }

    /// `EECPUnitsLayerAt`.
    pub fn layer_at(&self, layer: Layer, x: i32, y: i32) -> i32 {
        let v = self.layer(layer);
        if x < 0 || y < 0 || v.is_empty() {
            return 0;
        }
        let cx = x / DANGER_CELL;
        let cy = y / DANGER_CELL;
        if cx >= self.danger_w || cy >= self.danger_h {
            return 0;
        }
        v[(cy * self.danger_w + cx) as usize]
    }

    /// `EECPUnitsDangerAdd`: `value` added to every cell whose centre is within `range` tiles of (x, y).
    pub fn danger_add(&mut self, x: i32, y: i32, range: i32, value: i32) {
        let c = DANGER_CELL;
        let (x0, x1, y0, y1) = ((x - range) / c, (x + range) / c, (y - range) / c, (y + range) / c);
        let mut cy = if y0 < 0 { 0 } else { y0 };
        while cy <= y1 && cy < self.danger_h {
            let mut cx = if x0 < 0 { 0 } else { x0 };
            while cx <= x1 && cx < self.danger_w {
                let dx = cx * c + c / 2 - x;
                let dy = cy * c + c / 2 - y;
                let r = range + c / 2;
                if dx * dx + dy * dy <= r * r {
                    let v = &mut self.threat[(cy * self.danger_w + cx) as usize];
                    *v = if *v + value > 30000 { 30000 } else { *v + value };
                }
                cx += 1;
            }
            cy += 1;
        }
    }

    /// `EECPUnitsInfluenceAdd`.
    pub fn influence_add(&mut self, x: i32, y: i32, value: i32) {
        let cx0 = x / DANGER_CELL;
        let cy0 = y / DANGER_CELL;
        let r = INFLUENCE_SPREAD;
        for cy in cy0 - r..=cy0 + r {
            for cx in cx0 - r..=cx0 + r {
                if cx < 0 || cy < 0 || cx >= self.danger_w || cy >= self.danger_h {
                    continue;
                }
                let dx = if cx > cx0 { cx - cx0 } else { cx0 - cx };
                let dy = if cy > cy0 { cy - cy0 } else { cy0 - cy };
                let d = if dx > dy { dx } else { dy };
                let v = value as i64 * (r + 1 - d) as i64 / (r + 1) as i64;
                let at = (cy * self.danger_w + cx) as usize;
                let sum = self.influence[at] as i64 + v;
                self.influence[at] = if sum > 1_000_000_000 {
                    1_000_000_000
                } else if sum < -1_000_000_000 {
                    -1_000_000_000
                } else {
                    sum as i32
                };
            }
        }
    }

    /// `EECPUnitsDangerBuild`'s start: the layers sized for the map and the threat cleared.
    pub fn danger_begin(&mut self, map_w: i32, map_h: i32) {
        self.danger_w = (map_w + DANGER_CELL - 1) / DANGER_CELL;
        self.danger_h = (map_h + DANGER_CELL - 1) / DANGER_CELL;
        self.threat.clear();
        self.threat.resize((self.danger_w * self.danger_h) as usize, 0);
    }

    /// A remembered enemy's threat (`attack`: its owner's class upgrade's attack, `range` its floored range).
    pub fn danger_remembered(&mut self, r: &Remembered, attack: i32, range: i32, now: i32) {
        if attack <= 0 {
            return;
        }
        let range = range + if r.building != 0 { 2 } else { 1 };
        let age = now - r.seen;
        let mut value = attack;
        if r.building == 0 && age > 0 {
            // a soldier seen a while ago counts less (none after memory_ms)
            let ms = self.memory_ms;
            value = attack * (ms - if age < ms { age } else { ms }) / if ms > 0 { ms } else { 1 };
        }
        if value > 0 {
            self.danger_add(r.x, r.y, if range < 2 { 2 } else { range }, value);
        }
    }

    /// The hurt spots and the marks into the threat layer (the old ones go), then the lost layer.
    pub fn danger_spots_and_lost(&mut self, now: i32) {
        let mut k = 0;
        while k < self.hurt.len() {
            if now - self.hurt[k].1 > 120_000 {
                self.hurt.remove(k);
                continue;
            }
            let (place, _) = self.hurt[k];
            self.danger_add(place % 65536, place / 65536, 6, 5);
            k += 1;
        }
        let mut k = 0;
        while k < self.marks.len() {
            if now >= self.marks[k].until {
                self.marks.remove(k);
                continue;
            }
            let m = self.marks[k];
            self.danger_add(m.x, m.y, m.r, m.value);
            k += 1;
        }
        // the lost layer: where own units lost more hit points than they dealt in the last LOST_MS, the difference
        // over 10 on the cell and half of it on the cells round it (Age of AI's DANGER_LOST, cover.c)
        let n = (self.danger_w * self.danger_h) as usize;
        self.lost.clear();
        self.lost.resize(n, 0);
        let minute = now / 60000 - LOST_MS / 60000;
        while let Some((&(m, _), _)) = self.trades.first_key_value() {
            if m >= minute {
                break;
            }
            self.trades.pop_first();
        }
        for (&(_, c), &(lost, dealt)) in &self.trades {
            let net = lost - dealt;
            if net <= 0 || c < 0 || c >= self.danger_w * self.danger_h {
                continue;
            }
            let v = net / 10;
            let v = if v > 30000 { 30000 } else { v };
            let cx = c % self.danger_w;
            let cy = c / self.danger_w;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let nx = cx + dx;
                    let ny = cy + dy;
                    if nx < 0 || ny < 0 || nx >= self.danger_w || ny >= self.danger_h {
                        continue;
                    }
                    let cell = &mut self.lost[(ny * self.danger_w + nx) as usize];
                    let add = if dx == 0 && dy == 0 { v } else { v / 2 };
                    *cell = if *cell + add > 30000 { 30000 } else { *cell + add };
                }
            }
        }
        self.influence.clear();
        self.influence.resize(n, 0);
    }

    /// A remembered enemy's weight on the influence layer (`attack` as in `danger_remembered`).
    pub fn influence_remembered(&mut self, r: &Remembered, attack: i32, now: i32) {
        if attack <= 0 {
            return;
        }
        let age = now - r.seen;
        let mut v = r.hp.wrapping_mul(attack);
        if r.building == 0 && age > 0 {
            let ms = self.memory_ms;
            v = (v as i64 * (ms - if age < ms { age } else { ms }) as i64 / if ms > 0 { ms } else { 1 } as i64) as i32;
        }
        if v > 0 {
            self.influence_add(r.x, r.y, -v);
        }
    }

    /// `ai.mark`'s add (the mark is kept; at once in the threat layer when there is one).
    pub fn mark(&mut self, m: DangerMark) {
        self.marks.push(m);
        if self.danger_w > 0 {
            self.danger_add(m.x, m.y, m.r, m.value);
        }
    }

    /// `ai.danger_box`: the highest and the summed value of the cells over the box (in tiles) and the cells read.
    pub fn danger_box(&self, layer: Layer, x1: i32, y1: i32, x2: i32, y2: i32) -> (i32, i32, i32) {
        let v = self.layer(layer);
        let (mut x1, mut y1, mut x2, mut y2) = (x1 / DANGER_CELL, y1 / DANGER_CELL, x2 / DANGER_CELL, y2 / DANGER_CELL);
        if x1 > x2 {
            std::mem::swap(&mut x1, &mut x2);
        }
        if y1 > y2 {
            std::mem::swap(&mut y1, &mut y2);
        }
        x1 = x1.max(0);
        y1 = y1.max(0);
        if x2 >= self.danger_w {
            x2 = self.danger_w - 1;
        }
        if y2 >= self.danger_h {
            y2 = self.danger_h - 1;
        }
        let (mut max, mut sum, mut cells) = (0 as i32, 0 as i32, 0 as i32);
        for cy in y1..=y2 {
            for cx in x1..=x2 {
                let c = v[(cy * self.danger_w + cx) as usize];
                if c > max {
                    max = c;
                }
                sum = sum.wrapping_add(c);
                cells += 1;
            }
        }
        (max, sum, cells)
    }

    /// `EECPUnitsCellRoute`'s A* over the cells, from (x1, y1) to (x2, y2): 10 a straight step, 14 a diagonal, plus
    /// `avoid` x the threat and `avoid_lost` x the lost layer of the cell entered; `open(cx, cy)` whether a cell is
    /// on the start's area (the goal cell always is). The cells of the way end in `ids` (start to goal) -> the cells
    /// closed, or None: no way.
    #[allow(clippy::too_many_arguments)]
    pub fn cell_route(
        &mut self,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        avoid: i32,
        avoid_lost: i32,
        mut cell_open: impl FnMut(i32, i32) -> bool,
    ) -> (bool, i32) {
        let mut expanded: i32 = 0;
        let w = self.danger_w;
        let h = self.danger_h;
        let n = w * h;
        let start = (y1 / DANGER_CELL) * w + x1 / DANGER_CELL;
        let goal = (y2 / DANGER_CELL) * w + x2 / DANGER_CELL;
        if start < 0 || start >= n || goal < 0 || goal >= n {
            return (false, 0);
        }
        if self.lost.len() as i32 != n {
            self.lost.clear();
            self.lost.resize(n as usize, 0);
        }
        self.g.clear();
        self.g.resize(n as usize, -1);
        self.from.clear();
        self.from.resize(n as usize, -1);
        self.open.clear();
        self.open.resize(n as usize, 0); // 2 closed, 3 blocked
        let mut heap: crate::order::MinQueue<(i32, i32)> = crate::order::MinQueue::new();
        self.g[start as usize] = 0;
        let gx = goal % w;
        let gy = goal / w;
        heap.push((0, start));
        const STEP: [[i32; 3]; 8] =
            [[1, 0, 10], [-1, 0, 10], [0, 1, 10], [0, -1, 10], [1, 1, 14], [1, -1, 14], [-1, 1, 14], [-1, -1, 14]];
        let mut found = false;
        while let Some((_, c)) = heap.pop() {
            if self.open[c as usize] == 2 {
                continue;
            }
            self.open[c as usize] = 2;
            expanded += 1;
            if c == goal {
                found = true;
                break;
            }
            let cx = c % w;
            let cy = c / w;
            for s in &STEP {
                let nx = cx + s[0];
                let ny = cy + s[1];
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let d = ny * w + nx;
                if self.open[d as usize] >= 2 {
                    continue;
                }
                if d != goal && !cell_open(nx, ny) {
                    self.open[d as usize] = 3;
                    continue;
                }
                let g = self.g[c as usize]
                    .wrapping_add(s[2])
                    .wrapping_add(avoid.wrapping_mul(self.threat_or_zero(d)))
                    .wrapping_add(avoid_lost.wrapping_mul(self.lost[d as usize]));
                if self.g[d as usize] >= 0 && self.g[d as usize] <= g {
                    continue;
                }
                self.g[d as usize] = g;
                self.from[d as usize] = c;
                let dx = if nx > gx { nx - gx } else { gx - nx };
                let dy = if ny > gy { ny - gy } else { gy - ny };
                let hh = 10 * if dx > dy { dx } else { dy } + 4 * if dx < dy { dx } else { dy };
                heap.push((g + hh, d));
            }
        }
        if !found {
            return (false, expanded);
        }
        self.ids.clear();
        let mut c = goal;
        while c >= 0 {
            self.ids.push(c);
            c = self.from[c as usize];
        }
        self.ids.reverse();
        (true, expanded)
    }

    // the C++ indexed mThreat[d] directly: the layer always has the cells when the route runs (DangerBuild before)
    fn threat_or_zero(&self, d: i32) -> i32 {
        self.threat.get(d as usize).copied().unwrap_or(0)
    }

    /// `ai.route`'s waypoints from `ids` (the cells of the way): where the direction changes, at most 15 (every
    /// second corner goes), into `ids2`.
    pub fn route_corners(&mut self) {
        self.ids2.clear();
        let mut k = 1;
        while k + 1 < self.ids.len() {
            let (a, b, c) = (self.ids[k - 1], self.ids[k], self.ids[k + 1]);
            if b - a != c - b {
                self.ids2.push(b);
            }
            k += 1;
        }
        while self.ids2.len() > 15 {
            let mut k = 1;
            while k < self.ids2.len() {
                self.ids2.remove(k);
                k += 1;
            }
        }
    }

    /// `intel_looked_ago`: game ms since a unit of the player or an ally was near (x, y), 0xffffffff when never (and
    /// off the 600-tile grid).
    pub fn looked_ago(&self, x: i32, y: i32, now: i32) -> u32 {
        if x < 0 || y < 0 {
            return u32::MAX;
        }
        let (cx, cy) = (x / LOOKED_CELL, y / LOOKED_CELL);
        if cx >= LOOKED_NC || cy >= LOOKED_NC {
            return u32::MAX;
        }
        match self.looked.get(&(cx, cy)) {
            Some(&t) if t != 0 => now.wrapping_sub(t) as u32,
            _ => u32::MAX,
        }
    }

    /// `intel_looked`: the cells within [`LOOKED_REACH`] of the eye at `(x, y)` marked at `now`.
    pub fn looked_mark(&mut self, x: i32, y: i32, now: i32) {
        let first = |v: i32| (v - LOOKED_REACH) / LOOKED_CELL;
        let last = |v: i32| (v + LOOKED_REACH) / LOOKED_CELL;
        for cx in first(x)..=last(x) {
            for cy in first(y)..=last(y) {
                if cx < 0 || cy < 0 || cx >= LOOKED_NC || cy >= LOOKED_NC {
                    continue;
                }
                let mx = cx * LOOKED_CELL + LOOKED_CELL / 2;
                let my = cy * LOOKED_CELL + LOOKED_CELL / 2;
                let (dx, dy) = (i64::from(mx - x), i64::from(my - y));
                if dx * dx + dy * dy <= i64::from(LOOKED_REACH * LOOKED_REACH) {
                    self.looked.insert((cx, cy), now);
                }
            }
        }
    }

    /// The block's state (`EECPUnitsSaveState`).
    pub fn to_save(&self) -> UnitsSave {
        UnitsSave {
            version: 0,
            held: self.held.iter().map(|&v| v as i32).collect(),
            events: self
                .events
                .iter()
                .map(|e| EeAiUnitsEvent {
                    kind: e.kind as i32,
                    unit: e.unit as i32,
                    other: e.other as i32,
                    unit_type: e.unit_type as i32,
                    amount: e.amount as i32,
                    time: e.time as i32,
                })
                .collect(),
            forward: self.forward.iter().map(|(&k, &(a, b))| [k as i32, a as i32, b as i32]).collect(),
            memory: self
                .memory
                .iter()
                .map(|(&id, r)| EeAiUnitsRemembered {
                    id: id as i32,
                    player: r.player as i32,
                    unit_type: r.unit_type as i32,
                    x: r.x as i32,
                    y: r.y as i32,
                    hit_points: r.hp as i32,
                    seen: r.seen as i32,
                    building: r.building as i32,
                })
                .collect(),
            memory_ms: self.memory_ms as i32,
            memory_next: self.memory_next as i32,
            reflex_naval_flee: self.reflex_naval_flee,
            reflex_danger: self.reflex_danger,
            micro_next: self.micro_next as i32,
            hurt: self.hurt.iter().map(|&(a, b)| [a as i32, b as i32]).collect(),
            marks: self
                .marks
                .iter()
                .map(|m| EeAiUnitsMark {
                    x: m.x as i32,
                    y: m.y as i32,
                    r: m.r as i32,
                    value: m.value as i32,
                    until: m.until as i32,
                })
                .collect(),
            trades: self.trades.iter().map(|(&(m, c), &(l, d))| [m as i32, c as i32, l as i32, d as i32]).collect(),
            reflex_militia: self.reflex_militia,
            reflex_held: self.reflex_held,
        }
    }

    /// The "EENU" block (`EECPUnitsSaveState`).
    pub fn save(&self) -> Vec<u8> {
        units_save::encode(&self.to_save())
    }

    /// The state from a block (`EECPUnitsLoadState`; false: not one, the state is then as it was): the counts past
    /// the limits, or an event of no kind, refuse it. The layers rebuild at the next game second.
    pub fn load(&mut self, bytes: &[u8]) -> bool {
        let limits = EeAiUnitsLimits {
            max_events: MAX_EVENTS as i32,
            max_remembered: MAX_REMEMBERED as i32,
            max_trades: MAX_TRADES as i32,
            event_kind_min: EV_ATTACKED as i32,
            event_kind_max: EV_CONVERTED as i32,
        };
        let Some(v) = units_save::decode(bytes, &limits) else {
            return false;
        };
        self.held = v.held.iter().map(|&h| h as i32).collect();
        self.events.clear();
        self.attacked_at.clear();
        for e in &v.events {
            let e = UnitsEvent {
                kind: e.kind as i32,
                unit: e.unit as i32,
                other: e.other as i32,
                unit_type: e.unit_type as i32,
                amount: e.amount as i32,
                time: e.time as i32,
            };
            if e.kind == EV_ATTACKED {
                self.attacked_at.insert(e.unit, self.events.len() as i32); // a later hit adds to it
            }
            self.events.push(e);
        }
        self.forward = v.forward.iter().map(|f| (f[0] as i32, (f[1] as i32, f[2] as i32))).collect();
        self.memory = v
            .memory
            .iter()
            .map(|m| {
                (
                    m.id as i32,
                    Remembered {
                        player: m.player as i32,
                        unit_type: m.unit_type as i32,
                        x: m.x as i32,
                        y: m.y as i32,
                        hp: m.hit_points as i32,
                        seen: m.seen as i32,
                        building: m.building as i32,
                    },
                )
            })
            .collect();
        self.memory_ms = v.memory_ms as i32;
        self.memory_next = v.memory_next as i32;
        self.reflex_naval_flee = v.reflex_naval_flee;
        self.reflex_danger = v.reflex_danger;
        self.reflex_militia = v.reflex_militia; // (a version 1-3 block: the defaults, militia on and held off)
        self.reflex_held = v.reflex_held;
        self.micro_next = v.micro_next as i32;
        self.hurt = v.hurt.iter().map(|h| (h[0] as i32, h[1] as i32)).collect();
        self.marks = v
            .marks
            .iter()
            .map(|m| DangerMark {
                x: m.x as i32,
                y: m.y as i32,
                r: m.r as i32,
                value: m.value as i32,
                until: m.until as i32,
            })
            .collect();
        self.trades = v.trades.iter().map(|t| ((t[0] as i32, t[1] as i32), (t[2] as i32, t[3] as i32))).collect();
        self.lost.clear();
        self.influence.clear();
        self.threat.clear();
        self.danger_w = 0;
        self.danger_h = 0; // rebuilt at the next game second
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_state_follows_player_placement_and_rejects_freed_keys() {
        let mut world = crate::World::new();
        let cp = crate::ai::CpHandle(world.register_unplaced_player(Box::new(crate::world::Player::new_computer())));
        assert!(cp.units_key(&world).is_none());
        let key = cp.ensure_units(&mut world);
        let old = world.player_by_handle(cp.0).unwrap().computer().unwrap().objects.clone();
        assert!(old.units_state(&world).is_some());
        world.ai_units_states_mut().get_mut(key).unwrap().held.insert(42);
        assert!(!cp.held_for_reflex(&world, 42));
        world.ai_units_states_mut().get_mut(key).unwrap().reflex_held = true;
        world.install_player_from_handle(crate::ids::PlayerId::new(1).unwrap(), cp.0);
        assert!(cp.held_for_reflex(&world, 42));
        assert!(!cp.held_for_reflex(&world, 41));
        assert_eq!(cp.ensure_units(&mut world), key);
        assert!(cp.remove_units(&mut world).unwrap().held.contains(&42));
        assert!(cp.units_key(&world).is_none());
        assert!(cp.remove_units(&mut world).is_none());
        assert_ne!(cp.ensure_units(&mut world), key);
        assert!(world.ai_units_states().get(key).is_none());
        assert!(old.units_state(&world).is_none());
        assert!(!cp.held_for_reflex(&world, 42));
    }

    #[test]
    fn scanning_keeps_the_same_script_generation_and_reuses_its_sort_buffer() {
        let mut world = crate::World::new();
        let cp = crate::ai::CpHandle(world.register_unplaced_player(Box::new(crate::world::Player::new_computer())));
        let key = cp.ensure_units(&mut world);
        EditState(key, |st: &mut UnitsState| st.held.insert(42)).apply_in(&mut world);
        let count = ScanState(key, |w: &crate::World, st: &mut UnitsState| {
            assert!(w.player_by_handle(cp.0).is_some());
            st.sorted.extend(st.held.iter().map(|&id| EeAiUnitsSortEntry { key: 0, id }));
            st.sorted.len()
        })
        .apply_in(&mut world);
        assert_eq!(count, 1);
        assert_eq!(key.select_in(&world).unwrap().sorted[0].id, 42);
        cp.remove_units(&mut world);
        assert!(key.select_in(&world).is_none());
    }

    #[test]
    fn entering_events_keeps_the_live_queue_until_lua_succeeds() {
        let mut world = crate::World::new();
        let player =
            crate::ai::CpHandle(world.register_unplaced_player(Box::new(crate::world::Player::new_computer())));
        let (key, n) = BindingEntry { player, used: false, events: None }.begin_in(&mut world);
        assert_eq!(n, 0);
        let state = world.ai_units_states_mut().get_mut(key).unwrap();
        state.event_add(EV_IDLE, 123, 0, 0, 0, 100);
        let mut events = [UnitsEvent::default(); MAX_EVENTS];
        let (same, n) = BindingEntry { player, used: true, events: Some(&mut events) }.begin_in(&mut world);
        assert_eq!((same, n), (key, 1));
        let state = player.units_in(&world).unwrap();
        assert!(state.used);
        assert_eq!(state.events, events[..n]);
        assert_eq!(events[0].unit, 123);
    }

    #[test]
    fn retiring_without_an_interpreter_finishes_immediately() {
        let mut world = crate::World::new();
        let player =
            crate::ai::CpHandle(world.register_unplaced_player(Box::new(crate::world::Player::new_computer())));
        let key = player.ensure_units(&mut world);
        let (vm, reset) = RetirePlayer { player, reason: Retirement::Reset }.close_in(&mut world);
        assert!(vm.is_null() && reset.units.is_some() && reset.computer.is_none());
        assert!(world.ai_units_states().get(key).is_none());
        let (vm, destroy) = RetirePlayer { player, reason: Retirement::Destroy }.close_in(&mut world);
        assert!(vm.is_null() && destroy.units.is_none() && destroy.computer.is_some());
        assert!(world.player_by_handle(player.0).unwrap().computer().is_none());
    }

    #[test]
    fn reset_preserves_units_until_lua_closes_but_destruction_drops_them_first() {
        let mut world = crate::World::new();
        let me = crate::ai::CpHandle(world.register_unplaced_player(Box::new(crate::world::Player::new_computer())));
        let key = me.ensure_units(&mut world);
        let cp = world.player_by_handle_mut(me.0).unwrap().computer_mut().unwrap();
        cp.fields.mLists = Some(Box::default());
        cp.objects.mEngine = 0;
        assert!(Retirement::Reset.detach(me, &mut world).is_null());
        assert_eq!(me.units_key(&world), Some(key));
        let cp = world.player_by_handle(me.0).unwrap().computer().unwrap();
        assert_eq!(cp.objects.mEngine, ENGINE_NEXT);
        assert!(cp.fields.mLists.is_some());
        assert!(Retirement::Destroy.detach(me, &mut world).is_null());
        assert!(me.units_key(&world).is_none());
        assert!(world.ai_units_states().get(key).is_none());
        assert!(world.player_by_handle(me.0).unwrap().computer().unwrap().fields.mLists.is_none());
    }

    #[test]
    fn missing_and_stale_route_requests_clear_old_tiles_without_losing_other_state() {
        let mut world = crate::World::new();
        let me = crate::ai::CpHandle(world.register_unplaced_player(Box::new(crate::world::Player::new_computer())));
        let key = me.ensure_units(&mut world);
        let state = world.ai_units_states_mut().get_mut(key).unwrap();
        state.tiles.push((5, 6));
        state.routes.insert(10, 0);
        state.routes.insert(11, 0);
        state.held.insert(57);
        assert_eq!(me.units_in(&world).unwrap().route_length(&world, 12), -2);
        assert_eq!(me.units_in(&world).unwrap().route_length(&world, 10), -1);
        RouteChange::Take(key, 10).apply_in(&mut world);
        assert!(me.units_in(&world).unwrap().tiles.is_empty());
        assert_eq!(me.units_in(&world).unwrap().route_length(&world, 10), -2);
        RouteChange::Clear(key).apply_in(&mut world);
        assert!(me.units_in(&world).unwrap().routes.is_empty());
        assert!(me.units_in(&world).unwrap().held.contains(&57));
    }

    #[test]
    fn citizen_response_respects_held_militia_and_danger_switches() {
        let mut world = crate::World::new();
        let cp = crate::ai::CpHandle(world.register_unplaced_player(Box::new(crate::world::Player::new_computer())));
        assert_eq!(cp.danger_response(&world, Some(42)), Some(true));
        let key = cp.ensure_units(&mut world);
        let s = world.ai_units_states_mut().get_mut(key).unwrap();
        s.held.insert(42);
        s.reflex_militia = false;
        assert_eq!(cp.danger_response(&world, Some(42)), None);
        assert_eq!(cp.danger_response(&world, None), Some(false));
        world.ai_units_states_mut().get_mut(key).unwrap().reflex_held = true;
        assert_eq!(cp.danger_response(&world, Some(42)), Some(false));
        world.ai_units_states_mut().get_mut(key).unwrap().reflex_danger = false;
        assert_eq!(cp.danger_response(&world, Some(43)), None);
    }

    #[test]
    fn holding_detaches_once_and_release_preserves_the_current_ai_state() {
        let mut world = crate::World::new();
        let cp = crate::ai::CpHandle(world.register_unplaced_player(Box::new(crate::world::Player::new_computer())));
        let key = cp.ensure_units(&mut world);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mUnitID = 42;
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        let (id, _) = world.units_mut().insert(unit, false);
        let update = UpdateHeld {
            key,
            count: 3,
            take: true,
            select: |_: &crate::World, _: &UnitsState, index: usize| (index != 1).then_some(id),
        };
        assert_eq!(update.apply_in(&mut world), 2);
        assert!(cp.units_in(&world).unwrap().held.contains(&42));
        let unit = world.units_mut().get_mut(id).unwrap();
        assert!(unit.complex.mIsDetachedFromAI);
        assert_eq!(unit.complex.mAIState, 290008);
        unit.complex.mAIState = 17;
        key.set_held(&mut world, id, true);
        key.set_held(&mut world, id, false);
        assert!(!cp.units_in(&world).unwrap().held.contains(&42));
        let unit = world.units().get(id).unwrap();
        assert!(!unit.complex.mIsDetachedFromAI);
        assert_eq!(unit.complex.mAIState, 17);
        world.units_mut().remove(id);
        key.set_held(&mut world, id, true);
        assert!(cp.units_in(&world).unwrap().held.is_empty());
    }

    #[test]
    fn micro_walk_checks_active_players_again_after_each_script() {
        use crate::ai::CpHandle;
        use crate::ids::PlayerId;
        let mut world = crate::World::new();
        let mut handles = Vec::new();
        for i in 1..=4 {
            let mut player = Box::new(crate::world::Player::new_computer());
            let cp = player.computer_mut().unwrap();
            cp.fields.mActive = i != 2;
            cp.objects.mNextState = crate::cp::objects::CpNextStateHandle::from_raw(1);
            let handle = CpHandle(player.as_handle());
            world.set_player(PlayerId::new(i).unwrap(), player);
            handles.push((handle, handle.ensure_units(&mut world)));
        }
        let mut slots = 1..5;
        assert_eq!(next_seat(&world, &mut slots), Some(handles[0]));
        world.player_mut(PlayerId::new(2).unwrap()).unwrap().computer_mut().unwrap().fields.mActive = true;
        assert_eq!(next_seat(&world, &mut slots), Some(handles[1]));
        world.ai_units_states_mut().remove(handles[2].1);
        assert_eq!(next_seat(&world, &mut slots), Some(handles[3]));
        assert!(next_seat(&world, &mut slots).is_none());
    }

    #[test]
    fn memory_refresh_distinguishes_expired_hidden_and_fresh_contacts() {
        let world = crate::World::new();
        let mut state = UnitsState { memory_ms: 100, ..Default::default() };
        for (id, x, seen, building) in
            [(1, 1, 0, 1), (2, 2, 0, 1), (3, 1, 100, 0), (4, 1, 99, 0), (5, 2, 200, 0), (6, 2, 199, 0)]
        {
            state.memory.insert(id, Remembered { x, seen, building, ..Default::default() });
        }
        state.forget(&world, 200, |x, _| x == 2);
        assert_eq!(state.memory.keys().copied().collect::<Vec<_>>(), [1, 3, 5]);
    }

    #[test]
    fn sorted_ids_keep_ties_and_limits_across_lua_batches() {
        let mut state = UnitsState {
            sorted: (1..=140).rev().map(|id| EeAiUnitsSortEntry { key: i64::from(id % 2), id }).collect(),
            ..Default::default()
        };
        let expected: Vec<i32> = (2..=140).step_by(2).chain((1..=140).step_by(2)).collect();
        for (limit, count) in [(-1, 140), (0, 0), (63, 63), (64, 64), (65, 65), (131, 131), (200, 140)] {
            assert_eq!(state.sort_results(limit), count);
            let mut ids = vec![0; count];
            for (k, chunk) in ids.chunks_mut(64).enumerate() {
                state.copy_result_ids(k * 64, chunk);
            }
            assert_eq!(ids, expected[..count]);
        }
    }

    #[test]
    fn micro_deadline_targets_the_state_after_restore_and_skips_an_absent_entry() {
        let mut world = crate::World::new();
        let player =
            crate::ai::CpHandle(world.register_unplaced_player(Box::new(crate::world::Player::new_computer())));
        let key = player.ensure_units(&mut world);
        let deadline = MicroDeadline { player, time: 1200, due: true };
        player.remove_units(&mut world);
        assert_ne!(key, player.ensure_units(&mut world));
        assert_eq!(deadline.apply(&mut world), Some(player));
        assert_eq!(player.units_in(&world).unwrap().micro_next, 1200);
        let disabled = MicroDeadline { player, time: MICRO_NONE, due: false };
        assert_eq!(disabled.apply(&mut world), None);
        assert_eq!(player.units_in(&world).unwrap().micro_next, MICRO_NONE);
    }

    #[test]
    fn micro_clock_waits_for_first_deadline_and_keeps_the_original_phase() {
        assert_eq!(micro_step(-1, 17), Some((267, false)));
        assert_eq!(micro_step(267, 266), None);
        assert_eq!(micro_step(267, 267), Some((517, true)));
        assert_eq!(micro_step(517, 1031), Some((1267, true)));
        assert_eq!(micro_step(MICRO_NONE, 1031), None);
    }

    #[test]
    fn micro_clock_resumes_on_the_saved_deadline() {
        let state = UnitsState { micro_next: 911, ..UnitsState::default() };
        let mut resumed = UnitsState::default();
        assert!(resumed.load(&state.save()));
        assert_eq!(micro_step(resumed.micro_next, 910), None);
        assert_eq!(micro_step(resumed.micro_next, 911), Some((1161, true)));
    }

    #[test]
    fn swaps_transfer_held_ids_in_order_and_expire_even_without_notifications() {
        let mut s = UnitsState::default();
        s.held.insert(7);
        s.on_swaps(vec![(7, 8, true, 12), (8, 9, true, 13)], 1);
        assert!(s.held.contains(&9));
        assert_eq!(s.forward_id(7), 9);
        assert_eq!(s.events.iter().map(|e| (e.unit, e.other)).collect::<Vec<_>>(), [(7, 8), (8, 9)]);
        s.on_swaps(vec![(9, 10, false, 14)], 2);
        assert!(s.held.is_empty());
        s.on_swaps(Vec::new(), FORWARD_MS + 2);
        assert_eq!(s.forward_id(7), 7);
        assert_eq!(s.forward_id(9), 10);
    }

    #[test]
    fn forward_follows_eight_steps() {
        let mut s = UnitsState::default();
        for k in 1..20 {
            s.forward.insert(k, (k + 1, 0));
        }
        assert_eq!(s.forward_id(1), 9);
        assert_eq!(s.forward_id(100), 100);
    }

    #[test]
    fn events_stop_at_the_cap_and_count_the_dropped() {
        let mut s = UnitsState::default();
        for k in 0..(MAX_EVENTS + 3) {
            s.event_add(EV_CREATED, k as i32, 0, 5, 0, 7);
        }
        assert_eq!(s.events.len(), MAX_EVENTS);
        assert_eq!(s.dropped, 3);
    }

    #[test]
    fn a_second_hit_adds_to_the_pending_attacked_event() {
        let mut s = UnitsState::default();
        s.danger_begin(40, 40);
        s.on_damage(5, 2, 10, 10, 77, true, true, 9, 9, 1000);
        s.on_damage(5, 3, 4, 4, 0, true, true, 9, 9, 1500);
        assert_eq!(s.events.len(), 1);
        let e = s.events[0];
        assert_eq!((e.kind, e.unit, e.other, e.unit_type, e.amount, e.time), (EV_ATTACKED, 5, 77, 3, 14, 1500));
        assert_eq!(s.hurt, vec![(9 + 9 * 65536, 1000)]);
        assert_eq!(s.trades.get(&(0, 2 * 10 + 2)), Some(&(14, 0)));
    }

    #[test]
    fn trades_drop_the_oldest_minute_at_the_cap() {
        let mut s = UnitsState::default();
        s.danger_begin(40, 40);
        for k in 0..(MAX_TRADES as i32 + 1) {
            s.trade(true, 0, 0, 1, 0, k * 60000);
        }
        assert_eq!(s.trades.len(), MAX_TRADES);
        assert!(!s.trades.contains_key(&(0, 0)));
    }

    #[test]
    fn danger_adds_saturate_and_cover_a_disc() {
        let mut s = UnitsState::default();
        s.danger_begin(40, 40);
        s.danger_add(20, 20, 4, 20000);
        s.danger_add(20, 20, 4, 20000);
        assert_eq!(s.layer_at(Layer::Threat, 20, 20), 30000);
        assert_eq!(s.layer_at(Layer::Threat, 0, 0), 0);
        let (max, _, cells) = s.danger_box(Layer::Threat, 0, 0, 39, 39);
        assert_eq!((max, cells), (30000, 100));
    }

    #[test]
    fn the_route_goes_round_a_closed_wall() {
        let mut s = UnitsState::default();
        s.danger_begin(40, 40);
        // a wall of closed cells at cx = 5 for cy 0..8
        let (found, expanded) = s.cell_route(2, 20, 38, 20, 0, 0, |cx, cy| !(cx == 5 && cy < 9));
        assert!(found);
        assert!(expanded > 0);
        assert_eq!(*s.ids.first().unwrap(), 5 * 10);
        assert_eq!(*s.ids.last().unwrap(), 5 * 10 + 9);
        assert!(s.ids.contains(&(9 * 10 + 5)));
        s.route_corners();
        assert!(!s.ids2.is_empty());
    }

    #[test]
    fn save_and_load_round_trip() {
        let mut s = UnitsState::default();
        s.held.insert(3);
        s.held.insert(9);
        s.event_add(EV_ATTACKED, 3, 4, 2, 10, 500);
        s.event_add(EV_DIED, 9, 0, 7, 0, 600);
        s.forward.insert(1, (2, 300));
        s.memory.insert(40, Remembered { player: 2, unit_type: 12, x: 5, y: 6, hp: 80, seen: 700, building: 1 });
        s.hurt.push((7, 800));
        s.marks.push(DangerMark { x: 1, y: 2, r: 3, value: 4, until: 5000 });
        s.trades.insert((1, 2), (30, 4));
        s.looked.insert((0, 0), 900); // not saved (upstream intel.c's layer is not in its save either)
        s.reflex_militia = false;
        let bytes = s.save();
        let mut t = UnitsState::default();
        assert!(t.load(&bytes));
        assert_eq!(t.save(), bytes);
        assert_eq!(t.attacked_at.get(&3), Some(&0));
        assert!(!t.reflex_militia);
        assert!(!UnitsState::default().load(b"nope"));
    }

    #[test]
    fn looked_at_layer_marks_and_ages() {
        let mut s = UnitsState::default();
        assert_eq!(s.looked_ago(5, 5, 1000), u32::MAX);
        s.looked_mark(5, 5, 1000);
        assert_eq!(s.looked_ago(5, 5, 6000), 5000);
        // a cell whose middle (3, 3) is within 8 tiles of the eye is looked at too
        assert_eq!(s.looked_ago(0, 0, 2000), 1000);
        // a far cell is never looked at, and the map's edge is a never
        assert_eq!(s.looked_ago(200, 200, 6000), u32::MAX);
        assert_eq!(s.looked_ago(-1, 0, 6000), u32::MAX);
        s.looked_mark(2, 2, 7000);
        assert_eq!(s.looked_ago(2, 2, 7000), 0);
    }
}
