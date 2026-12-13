//! A unit's AI step (RUST_PLAN R5b.4 leaf 6, "the updated plan" 2): `EEComplexUnit::AIStep` (0x5ff2e8) and the unit
//! AI script's decision (`EEUnitAction::Evaluate` 0x62cd8b, `EEUnitTrigger::Evaluate` 0x62b9a0) over the unit store
//! and the C++ statements of the calls they make (`ee_units_cls_cond_host`'s, EEUnitAI.cpp).
//!
//! The script (`Unit AI Scripts\*.tai`) is script.rs's (the twentieth round): an action is a handle, its triggers
//! are read one at a time as plain views (`EeUnitsTrigger`: the conditions, all of or any of, the true and false
//! actions). The conditions' answers are the classes' `EvaluateCondition` (virtual, C++; the attack goals' tests are
//! the combat lane's), the gather goal's activity (`IsActive`, virtual), `StartAction`, `ActionChanged`,
//! `DropFinishedGoals`, `UpdateCamouflage` and the command's write stay host calls. The command's type, the next
//! trigger time and the goal's kind are read from the unit's record, again after every host call that can change
//! them (the store's lock is never held across a host call: the holders write the store from inside them); the next
//! trigger time is written through its C++ holder.
//!
//! Determinism (RUST_PLAN 2.1): no float, no random draw; the next trigger time is compared as the Windows build's
//! 32-bit unsigned longs (`jb`).

use crate::units::store::EeUnitRecord;

/// `kActionIdle` (the idle action's id).
pub const EE_UNITS_ACTION_IDLE: u32 = 5000;
/// `kGoalGather` (`EEUnitGoal::mKind` of `EEUGGather`).
pub const EE_UNITS_GOAL_GATHER: i32 = 6;

/// A trigger of an action, read by the host: `conditions` points to `count` trigger ids (the C++ vector's data,
/// copied before any other host call).
#[derive(Clone, Copy, Debug)]
pub struct EeUnitsTrigger {
    pub conditions: *const i64,
    pub count: u32,
    pub all_of: u8,
    pub any_of: u8,
    pub true_id: i64,
    pub false_id: i64,
    pub true_action: u64,
    pub false_action: u64,
}

impl Default for EeUnitsTrigger {
    fn default() -> Self {
        EeUnitsTrigger {
            conditions: std::ptr::null(),
            count: 0,
            all_of: 0,
            any_of: 0,
            true_id: 0,
            false_id: 0,
            true_action: 0,
            false_action: 0,
        }
    }
}

/// What `AIStep` reads of the unit: from its record, or from the members when it has none (a killed unit still
/// stepped).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsAIState {
    /// `mCommand ? mCommand->mType : 0`
    pub command: i64,
    /// `mNextTriggerTime`
    pub next_trigger_time: i64,
    /// `mGoalState ? mGoalState->mKind : -1`
    pub goal_kind: i32,
}

impl EeUnitsAIState {
    pub fn of(r: &EeUnitRecord) -> Self {
        EeUnitsAIState { command: r.command, next_trigger_time: r.next_trigger_time, goal_kind: r.goal_kind }
    }
}

/// Unit fields consumed together before AIStep can invoke any game callbacks.
#[derive(Clone, Copy)]
pub struct AIUnit {
    pub id: u32,
    pub is_citizen: bool,
    pub state: EeUnitsAIState,
}

impl AIUnit {
    fn read(world: &crate::World, unit: crate::world::UnitView<'_>) -> Self {
        let cx = unit.complex_fields();
        Self {
            id: unit.id(),
            is_citizen: cx.mIsCitizen,
            state: EeUnitsAIState {
                command: i64::from(unit.command_type()),
                next_trigger_time: i64::from(cx.mNextTriggerTime),
                goal_kind: unit.goal_in(world).map_or(-1, |(kind, _)| i32::from(kind)),
            },
        }
    }
}

/// The live note words precede the store comparison. Only the state used
/// by the AI decision is replaced by a matching record.
pub struct StepRead {
    words: [u32; 3],
    unit: AIUnit,
    time: i64,
    action: Option<ActionStart>,
}

struct ActionStart {
    command: u64,
    first: TriggerRead,
}

/// Only the first condition is adjacent to the script lookup. All later
/// conditions must resolve the class again after the previous callback.
pub enum TriggerRead {
    Ready { view: EeUnitsTrigger, ids: Vec<i64>, class: Option<u64> },
    End(Option<EeUnitsAIState>),
}

fn recorded_state(
    store: &mut crate::units::store::StoreCtx<'_>,
    reads: &mut crate::units::step::Reads,
    id: u32,
    object: u64,
    live: EeUnitsAIState,
) -> EeUnitsAIState {
    if let Some(record) = store.get(id).filter(|r| r.object == object) {
        let value = EeUnitsAIState::of(record);
        reads.mismatches += u32::from(value != live);
        value
    } else {
        reads.unrecorded += 1;
        live
    }
}

/// Read live fields, reconcile with the store, then copy the first trigger
/// only if no gather callback can intervene before evaluating it.
fn read_step_in(world: &mut crate::World, object: u64, previous_id: Option<u32>, time: i64) -> StepRead {
    let (mut unit, command, class) = crate::world::UnitView::from_world_handle(world, object)
        .map(|u| (AIUnit::read(world, u), u.command_handle(), u.class_id()))
        .unwrap_or((
            AIUnit { id: 0, is_citizen: false, state: EeUnitsAIState { goal_kind: -1, ..Default::default() } },
            0,
            None,
        ));
    let words = [unit.state.command as u32, unit.state.next_trigger_time as u32, time as u32];
    let id = previous_id.unwrap_or(unit.id);
    unit.state = world.with_unit_store_ctx(|store, diagnostics| {
        recorded_state(store, &mut diagnostics.reads, id, object, unit.state)
    });
    let action = if previous_id.is_some() || (unit.is_citizen && unit.state.goal_kind == EE_UNITS_GOAL_GATHER) {
        None
    } else {
        let first = if command == 0 || unit.state.waiting(time) {
            TriggerRead::End(None)
        } else if let Some((view, ids)) = crate::units::script::trigger_view(world, command, 0) {
            let class = class.and_then(|id| world.class(id)).map_or(0, |c| c.as_handle());
            TriggerRead::Ready { view, ids, class: Some(class) }
        } else {
            TriggerRead::End(None)
        };
        Some(ActionStart { command, first })
    };
    StepRead { words, unit, time, action }
}

impl EeUnitsAIState {
    fn waiting(self, time: i64) -> bool {
        self.command as u32 == EE_UNITS_ACTION_IDLE && (self.next_trigger_time as u32) < (time as u32)
    }
}

/// The C++ statements of `AIStep`'s calls (`ee_units_cls_cond_host`'s, EEUnitAI.cpp: one statement a case; `a` an
/// object, `b` a value), the round 9 replacement of the host table: the operations below.
pub trait AIOps {
    fn ai(&mut self, op: i32, a: u64, b: i64) -> i64;

    /// Statement hosts supply their own state and condition calls. Only a
    /// host backed by this live unit can combine them with script reads.
    fn live_unit(&self) -> Option<u64> {
        None
    }

    fn condition_for(&mut self, trigger: i64, _class: Option<u64>) -> i64 {
        self.ai(EE_UNITS_AI_H_CONDITION, 0, trigger)
    }

    /// On entry the statement host retains its original note and clock
    /// reads. After callbacks use the original id to validate the record.
    fn read_step(&mut self, object: u64, previous_id: Option<u32>) -> StepRead {
        let (words, id, is_citizen, time) = if let Some(id) = previous_id {
            ([0; 3], id, false, 0)
        } else {
            let words = [
                self.ai(EE_UNITS_AI_H_COMMAND_TYPE, 0, 0) as u32,
                self.ai(EE_UNITS_AI_H_NEXT_TRIGGER_TIME, 0, 0) as u32,
                self.ai(EE_UNITS_AI_H_GAME_TIME, 0, 0) as u32,
            ];
            let id = self.ai(EE_UNITS_AI_H_UNIT_ID, 0, 0) as u32;
            let is_citizen = self.ai(EE_UNITS_AI_H_IS_CITIZEN, 0, 0) != 0;
            let time = self.ai(EE_UNITS_AI_H_GAME_TIME, 0, 0);
            (words, id, is_citizen, time)
        };
        let live = EeUnitsAIState {
            command: self.ai(EE_UNITS_AI_H_COMMAND_TYPE, 0, 0),
            next_trigger_time: self.ai(EE_UNITS_AI_H_NEXT_TRIGGER_TIME, 0, 0),
            goal_kind: self.ai(EE_UNITS_AI_H_GOAL_KIND, 0, 0) as i32,
        };
        let state = crate::units::step::with_step_store(|store, reads| recorded_state(store, reads, id, object, live));
        StepRead { words, unit: AIUnit { id, is_citizen, state }, time, action: None }
    }
}

/// `mCommand ? mCommand->mType : 0`
pub const EE_UNITS_AI_H_COMMAND_TYPE: i32 = 14200;
/// `mNextTriggerTime`
pub const EE_UNITS_AI_H_NEXT_TRIGGER_TIME: i32 = 14201;
/// `mGoalState ? mGoalState->mKind : -1`
pub const EE_UNITS_AI_H_GOAL_KIND: i32 = 14202;
/// `mCommand` as a handle (0: none)
pub const EE_UNITS_AI_H_COMMAND: i32 = 14203;
/// `mGoalState != NULL`
pub const EE_UNITS_AI_H_HAS_GOAL: i32 = 14204;
/// `theAction = 0` (the gather test's local)
pub const EE_UNITS_AI_H_GOAL_ACTION_RESET: i32 = 14205;
/// `mGoalState->IsActive(&theAction)`
pub const EE_UNITS_AI_H_GOAL_ACTIVE: i32 = 14206;
/// `theAction`
pub const EE_UNITS_AI_H_GOAL_ACTION: i32 = 14207;
/// `mUnitClass->EvaluateCondition(unit, b)`
pub const EE_UNITS_AI_H_CONDITION: i32 = 14208;
/// action `a`'s `mType`
pub const EE_UNITS_AI_H_ACTION_TYPE: i32 = 14209;
/// `StartAction(b)`
pub const EE_UNITS_AI_H_START_ACTION: i32 = 14210;
/// `GetUnitClass()->ActionChanged(unit)`
pub const EE_UNITS_AI_H_ACTION_CHANGED: i32 = 14211;
/// `DropFinishedGoals(false)`
pub const EE_UNITS_AI_H_DROP_FINISHED_GOALS: i32 = 14212;
/// `UpdateCamouflage(b)`
pub const EE_UNITS_AI_H_UPDATE_CAMOUFLAGE: i32 = 14213;
/// `mCommand = (EEUnitAction*)a`
pub const EE_UNITS_AI_H_SET_COMMAND: i32 = 14214;
/// `mNextTriggerTime = b`
pub const EE_UNITS_AI_H_SET_NEXT_TRIGGER_TIME: i32 = 14215;
/// `mUnitID`
pub const EE_UNITS_AI_H_UNIT_ID: i32 = 14216;
/// `mIsCitizen`
pub const EE_UNITS_AI_H_IS_CITIZEN: i32 = 14217;
/// `gPhysics->mGameTime`
pub const EE_UNITS_AI_H_GAME_TIME: i32 = 14218;

/// `kUnitStateAIStep`, `kUnitStateCondition` (ee/EEUnitStore.h: the USST kinds)
const STATE_AI_STEP: u32 = 1;
const STATE_CONDITION: u32 = 2;

/// The calls as a trait (the FFI table over the store, the tests' mock).
pub trait AIHost {
    /// the unit's state now (the record's, re-read; the store's lock not held after it returns)
    fn state(&mut self) -> EeUnitsAIState;
    fn command(&mut self) -> u64;
    fn gather_inactive(&mut self) -> Option<u32>;
    /// the trigger's view and its conditions (copied)
    fn trigger(&mut self, action: u64, index: u32) -> TriggerRead;
    fn condition(&mut self, trigger: i64, class: Option<u64>) -> i64;
    fn action_type(&mut self, action: u64) -> u32;
    fn start_action(&mut self, action: u32);
    fn drop_finished_goals(&mut self);
    fn set_command(&mut self, action: u64, action_type: u32);
    fn set_next_trigger_time(&mut self, value: u32);
}

/// `EEUnitTrigger::Evaluate`: the trigger's conditions, all of them (stopping at the first that answers 0) or any of
/// them (stopping at the first that does not), pick its true or false action when that action's id is set. 0 for no
/// action; else 1 and the action, or 2 when a condition answered 2 (a goal handled the event).
pub fn evaluate_trigger(host: &mut impl AIHost, t: &EeUnitsTrigger, ids: &[i64]) -> (i64, Option<u64>) {
    evaluate_conditions(host, t, ids, None)
}

fn evaluate_conditions(
    host: &mut impl AIHost,
    t: &EeUnitsTrigger,
    ids: &[i64],
    mut first_class: Option<u64>,
) -> (i64, Option<u64>) {
    let pick = |id: i64, action: u64, status: i64| -> (i64, Option<u64>) {
        if id != 0 {
            (if status == 0 { 1 } else { status }, Some(action))
        } else {
            (0, None)
        }
    };
    let count = ids.len();
    let mut status = 0i64;
    if t.all_of != 0 {
        let mut i = 0;
        while i < count {
            let e = host.condition(ids[i], first_class.take());
            if e == 0 {
                break;
            }
            if e == 2 {
                status = 2;
            }
            i += 1;
        }
        if i == count {
            pick(t.true_id, t.true_action, status)
        } else {
            pick(t.false_id, t.false_action, status)
        }
    } else if t.any_of != 0 {
        let mut i = 0;
        while i < count {
            let e = host.condition(ids[i], first_class.take());
            if e != 0 {
                if e == 2 {
                    status = 2;
                }
                break;
            }
            i += 1;
        }
        if i < count {
            pick(t.true_id, t.true_action, status)
        } else {
            pick(t.false_id, t.false_action, status)
        }
    } else {
        (0, None)
    }
}

/// `EEUnitAction::Evaluate`: the action's triggers in order; the first non-zero result and its action.
pub fn evaluate_action(host: &mut impl AIHost, action: u64) -> (i64, Option<u64>) {
    let (result, next, _) = evaluate_from(host, action, None);
    (result, next)
}

fn evaluate_from(
    host: &mut impl AIHost,
    command: u64,
    first: Option<TriggerRead>,
) -> (i64, Option<u64>, Option<EeUnitsAIState>) {
    let mut index = 0u32;
    let mut trigger = first.unwrap_or_else(|| host.trigger(command, 0));
    loop {
        match trigger {
            TriggerRead::End(state) => return (0, None, state),
            TriggerRead::Ready { view, ids, class } => {
                let (result, next) = evaluate_conditions(host, &view, &ids, class);
                if result != 0 {
                    return (result, next, None);
                }
            }
        }
        index += 1;
        trigger = host.trigger(command, index);
    }
}

/// What `AIStep` did (the USST words): the path (1 the gather goal restarted its action, 2 no command, 3 an idle
/// unit waiting, 4 evaluated), the gather's action, the two evaluations' results (`u32::MAX`: not evaluated).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EeUnitsAIStepOut {
    pub path: u32,
    pub action: u32,
    pub first: u32,
    pub second: u32,
}

/// `EEComplexUnit::AIStep`. `is_citizen`: `mIsCitizen`; `game_time`: `gPhysics->mGameTime`.
pub fn ai_step(host: &mut impl AIHost, is_citizen: bool, game_time: i64) -> EeUnitsAIStepOut {
    let s = host.state();
    ai_step_with_state(host, s, is_citizen, game_time, None)
}

fn ai_step_with_state(
    host: &mut impl AIHost,
    s: EeUnitsAIState,
    is_citizen: bool,
    game_time: i64,
    mut start: Option<ActionStart>,
) -> EeUnitsAIStepOut {
    let mut out = EeUnitsAIStepOut { path: 0, action: 0, first: u32::MAX, second: u32::MAX };
    if is_citizen && s.goal_kind == EE_UNITS_GOAL_GATHER {
        start = None;
        if let Some(action) = host.gather_inactive() {
            host.start_action(action);
            out.path = 1;
            out.action = action;
            return out;
        }
    }
    let command = start.as_ref().map_or_else(|| host.command(), |s| s.command);
    if command == 0 {
        out.path = 2;
        return out;
    }
    if s.waiting(game_time) {
        out.path = 3;
        return out;
    }
    out.path = 4;
    let (mut result, mut next, mut final_state) = evaluate_from(host, command, start.map(|s| s.first));
    out.first = result as u32;
    if result != 0 {
        if result == 2 {
            host.drop_finished_goals();
            if host.state().goal_kind >= 0 {
                let command = host.command();
                (result, next, final_state) = evaluate_from(host, command, None);
                out.second = result as u32;
            } else {
                host.start_action(EE_UNITS_ACTION_IDLE);
                result = 0;
            }
        }
        if result == 1 {
            // the C++ dereferences the action (a script's trigger always links its actions)
            let action = next.unwrap_or(0);
            let kind = host.action_type(action);
            host.set_command(action, kind);
        }
    }
    if final_state.unwrap_or_else(|| host.state()).command as u32 == EE_UNITS_ACTION_IDLE {
        host.set_next_trigger_time((game_time as u32).wrapping_add(350));
    }
    out
}

/// The host's statements over the store: `state` reads the members, then the record (under the store's lock,
/// released before it returns) and counts a record that differs in the world's step diagnostics.
struct StoreHost<'a, O: AIOps + ?Sized> {
    ops: &'a mut O,
    id: u32,
    object: u64,
}

impl<O: AIOps + ?Sized> StoreHost<'_, O> {
    fn next_trigger_in(&self, world: &mut crate::World, action: u64, index: u32, live: bool) -> TriggerRead {
        if let Some((view, ids)) = crate::units::script::trigger_view(world, action, index) {
            let class = live.then(|| {
                crate::units::rec::unit_in(world, self.object)
                    .and_then(|u| u.unit.mUnitClass)
                    .and_then(|id| world.class(id))
                    .map_or(0, |c| c.as_handle())
            });
            TriggerRead::Ready { view, ids, class }
        } else if live {
            // No callback lies between the end of the script and the final
            // idle check. Record that check here, including its diagnostics.
            TriggerRead::End(Some(read_step_in(world, self.object, Some(self.id), 0).unit.state))
        } else {
            TriggerRead::End(None)
        }
    }

    fn q(&mut self, op: i32) -> i64 {
        self.ops.ai(op, 0, 0)
    }
}

impl<O: AIOps + ?Sized> AIHost for StoreHost<'_, O> {
    fn state(&mut self) -> EeUnitsAIState {
        self.ops.read_step(self.object, Some(self.id)).unit.state
    }
    fn command(&mut self) -> u64 {
        self.q(EE_UNITS_AI_H_COMMAND) as u64
    }
    fn gather_inactive(&mut self) -> Option<u32> {
        self.q(EE_UNITS_AI_H_GOAL_ACTION_RESET);
        if self.q(EE_UNITS_AI_H_HAS_GOAL) == 0 || self.q(EE_UNITS_AI_H_GOAL_ACTIVE) != 0 {
            return None;
        }
        Some(self.q(EE_UNITS_AI_H_GOAL_ACTION) as u32)
    }
    fn trigger(&mut self, action: u64, index: u32) -> TriggerRead {
        if action == 0 {
            return TriggerRead::End(None);
        }
        let live = self.ops.live_unit() == Some(self.object);
        crate::world::game_hooks::with_world_mut(|world| self.next_trigger_in(world, action, index, live))
    }
    fn condition(&mut self, trigger: i64, class: Option<u64>) -> i64 {
        let event = self.ops.condition_for(trigger, class);
        if crate::units::notes::noting() {
            // TEST ONLY (USST): the condition and its event
            let id = self.q(EE_UNITS_AI_H_UNIT_ID) as u32;
            crate::units::notes::state(STATE_CONDITION, id, &[trigger as u32, event as u32]);
        }
        event
    }
    fn action_type(&mut self, action: u64) -> u32 {
        self.ops.ai(EE_UNITS_AI_H_ACTION_TYPE, action, 0) as u32
    }
    fn start_action(&mut self, action: u32) {
        self.ops.ai(EE_UNITS_AI_H_START_ACTION, 0, i64::from(action));
        self.q(EE_UNITS_AI_H_ACTION_CHANGED);
    }
    fn drop_finished_goals(&mut self) {
        self.q(EE_UNITS_AI_H_DROP_FINISHED_GOALS);
    }
    fn set_command(&mut self, action: u64, action_type: u32) {
        self.ops.ai(EE_UNITS_AI_H_UPDATE_CAMOUFLAGE, 0, i64::from(action_type));
        self.ops.ai(EE_UNITS_AI_H_SET_COMMAND, action, 0);
        self.q(EE_UNITS_AI_H_ACTION_CHANGED);
    }
    fn set_next_trigger_time(&mut self, value: u32) {
        self.ops.ai(EE_UNITS_AI_H_SET_NEXT_TRIGGER_TIME, 0, i64::from(value));
    }
}

/// `EEComplexUnit::AIStep()` of the unit at `object` over the store and the host's statements, with its USST note
/// (the command, the next trigger time and the game time before; the path, the gather's action and the two
/// evaluations; the command and the next trigger time after).
pub fn ai_step_noted<O: AIOps + ?Sized>(ops: &mut O, object: u64) -> EeUnitsAIStepOut {
    let noting = crate::units::notes::noting();
    let StepRead { words: [command, next, time], unit: AIUnit { id, is_citizen, state }, time: game_time, action } =
        ops.read_step(object, None);
    let mut host = StoreHost { ops, id, object };
    let out = ai_step_with_state(&mut host, state, is_citizen, game_time, action);
    if noting {
        let words = [
            command,
            next,
            time,
            out.path,
            out.action,
            out.first,
            out.second,
            ops.ai(EE_UNITS_AI_H_COMMAND_TYPE, 0, 0) as u32,
            ops.ai(EE_UNITS_AI_H_NEXT_TRIGGER_TIME, 0, 0) as u32,
        ];
        crate::units::notes::state(STATE_AI_STEP, id, &words);
    }
    out
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use std::ffi::c_void;

    use crate::units::cls_host::cond_host as ee_units_cls_cond_host;

    /// The unit stepped and `IsActive`'s action (the gather test's local; units round 14: was EEUnitAction.cpp's
    /// static)
    struct Game(*mut c_void, u32);

    impl AIOps for Game {
        fn live_unit(&self) -> Option<u64> {
            Some(self.0 as usize as u64)
        }
        fn read_step(&mut self, object: u64, previous_id: Option<u32>) -> StepRead {
            let time = if previous_id.is_none() { crate::units::cu_view::game_time() } else { 0 };
            crate::world::game_hooks::with_world_mut(|world| read_step_in(world, object, previous_id, time))
        }
        fn condition_for(&mut self, trigger: i64, class: Option<u64>) -> i64 {
            let class = class.unwrap_or_else(|| crate::units::uai_fwd_view::class_of(self.0 as usize as u64));
            let what = crate::units::uck_kinds::EE_UNITS_UCK_DO_EVALUATE_CONDITION;
            let event = trigger as i32 as u32 as i64;
            let result = crate::units::uck_kinds::game::ee_units_uck_call(
                what,
                class as usize as *mut c_void,
                self.0,
                0,
                event,
                0,
                0.0,
            );
            result as i32 as i64
        }
        fn ai(&mut self, op: i32, a: u64, b: i64) -> i64 {
            let unit = self.0 as usize as u64;
            // SAFETY: the unit stepped, live for the step (its C++ AIStep's; the plain record reads and stores
            // first: cu_view.rs; the calls are the trigger host's, EEUnitAI.cpp)
            match op {
                EE_UNITS_AI_H_GOAL_ACTION_RESET => {
                    self.1 = 0;
                    return 0;
                }
                EE_UNITS_AI_H_GOAL_ACTION => return self.1 as i64,
                // `theUnit->mGoalState->IsActive(&action)` (goal_calls.rs)
                EE_UNITS_AI_H_GOAL_ACTIVE => {
                    let active = crate::world::game_hooks::with_world(|w| {
                        let u = crate::units::rec::unit_in(w, unit)?;
                        let goal = u.complex.mGoalState?;
                        crate::units::goal_obj::goal_base_in(w, goal.to_raw())
                    });
                    return i64::from(active.is_some_and(|g| crate::units::goal_calls::is_active(&g, &mut self.1)));
                }
                _ => {}
            }
            if let Some(v) = crate::units::cu_view::ai_view(op, unit, a, b) {
                return v;
            }
            ee_units_cls_cond_host(op, unit, a, b, 0, None)
        }
    }

    /// `EEComplexUnit::AIStep()` on `unit` (see [`ai_step_noted`]).
    ///
    /// # Safety
    /// `unit` is a live `EEComplexUnit`, on the simulation thread.
    pub fn ee_units_cu_ai_step(unit: *mut c_void) {
        ai_step_noted(&mut Game(unit, 0), unit as usize as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_reads_the_current_goal_and_trigger_from_the_supplied_world() {
        let mut world = crate::World::new();
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.rts.mUnitID = 55;
        unit.complex.mIsCitizen = true;
        unit.complex.mNextTriggerTime = u32::MAX;
        let goal = crate::units::goal_obj::goal_new_in(&mut world, 6, false, 12);
        unit.complex.mGoalState = crate::ids::GoalId::from_raw(goal);
        let (id, _) = world.units_mut().insert(unit, true);
        let read = |w: &crate::World| AIUnit::read(w, crate::world::UnitView::from_world_id(w, id).unwrap());
        let first = read(&world);
        assert_eq!(first.id, 55);
        assert!(first.is_citizen);
        assert_eq!(first.state, EeUnitsAIState { command: 0, next_trigger_time: i64::from(u32::MAX), goal_kind: 6 });
        let cx = &mut world.units_mut().get_mut(id).unwrap().complex;
        cx.mGoalState = None;
        cx.mNextTriggerTime = 9;
        assert_eq!(read(&world).state, EeUnitsAIState { command: 0, next_trigger_time: 9, goal_kind: -1 });
    }

    #[test]
    fn live_words_precede_the_store_comparison_and_stale_ids_fall_back() {
        let mut world = crate::World::new();
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.rts.mUnitID = 17;
        unit.complex.mNextTriggerTime = 33;
        let (_, object) = world.units_mut().insert(unit, true);
        let saved = EeUnitRecord { id: 17, object, goal_kind: -1, next_trigger_time: 91, ..Default::default() };
        world.with_unit_store_ctx(|store, _| store.insert(saved));
        let start = read_step_in(&mut world, object, None, 81);
        assert_eq!(start.words, [0, 33, 81]);
        assert_eq!(start.unit.state.next_trigger_time, 91);
        assert_eq!(world.unit_diagnostics.reads.mismatches, 1);
        let (_, other) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        world.with_unit_store_ctx(|store, _| store.insert(EeUnitRecord { object: other, ..saved }));
        let next = read_step_in(&mut world, object, Some(17), 0);
        assert_eq!(next.unit.state.next_trigger_time, 33);
        assert_eq!(world.unit_diagnostics.reads.unrecorded, 1);
        assert!(next.action.is_none());
    }

    /// a trigger's view and its conditions
    type Trigger = (EeUnitsTrigger, Vec<i64>);

    /// A unit, its script (actions by handle: their triggers) and a log of the calls.
    #[derive(Default)]
    struct Mock {
        state: EeUnitsAIState,
        command: u64,
        classes: Vec<Option<u64>>,
        gather_inactive: Option<u32>,
        scripts: Vec<(u64, Vec<Trigger>)>,
        answers: Vec<(i64, i64)>,
        types: Vec<(u64, u32)>,
        /// DropFinishedGoals leaves a goal (its kind) or none (-1)
        goal_after_drop: i32,
        log: Vec<String>,
    }

    impl AIHost for Mock {
        fn state(&mut self) -> EeUnitsAIState {
            self.state
        }
        fn command(&mut self) -> u64 {
            self.command
        }
        fn gather_inactive(&mut self) -> Option<u32> {
            self.log.push("is-active".into());
            self.gather_inactive
        }
        fn trigger(&mut self, action: u64, index: u32) -> TriggerRead {
            self.scripts
                .iter()
                .find(|(a, _)| *a == action)
                .and_then(|s| s.1.get(index as usize))
                .cloned()
                .map_or(TriggerRead::End(None), |(view, ids)| TriggerRead::Ready { view, ids, class: None })
        }
        fn condition(&mut self, trigger: i64, class: Option<u64>) -> i64 {
            self.classes.push(class);
            self.log.push(format!("cond {trigger}"));
            self.answers.iter().find(|(t, _)| *t == trigger).map(|(_, a)| *a).unwrap_or(0)
        }
        fn action_type(&mut self, action: u64) -> u32 {
            self.types.iter().find(|(a, _)| *a == action).map(|(_, t)| *t).unwrap()
        }
        fn start_action(&mut self, action: u32) {
            self.log.push(format!("start {action}"));
            self.state.command = i64::from(action);
        }
        fn drop_finished_goals(&mut self) {
            self.log.push("drop".into());
            self.state.goal_kind = self.goal_after_drop;
        }
        fn set_command(&mut self, action: u64, action_type: u32) {
            self.log.push(format!("command {action:#x} {action_type}"));
            self.command = action;
            self.state.command = i64::from(action_type);
        }
        fn set_next_trigger_time(&mut self, value: u32) {
            self.log.push(format!("trigger time {value}"));
            self.state.next_trigger_time = i64::from(value);
        }
    }

    fn trig(all: bool, ids: &[i64], t: (i64, u64), f: (i64, u64)) -> (EeUnitsTrigger, Vec<i64>) {
        (
            EeUnitsTrigger {
                count: ids.len() as u32,
                all_of: u8::from(all),
                any_of: u8::from(!all),
                true_id: t.0,
                true_action: t.1,
                false_id: f.0,
                false_action: f.1,
                ..Default::default()
            },
            ids.to_vec(),
        )
    }

    #[test]
    fn all_of_stops_at_the_first_false_and_any_of_at_the_first_true() {
        let mut m = Mock { answers: vec![(1, 1), (2, 0), (3, 2)], ..Default::default() };
        let (t, ids) = trig(true, &[1, 2, 3], (7, 0x70), (8, 0x80));
        assert_eq!(evaluate_trigger(&mut m, &t, &ids), (1, Some(0x80)));
        assert_eq!(m.log, ["cond 1", "cond 2"]);
        m.log.clear();
        let (t, ids) = trig(true, &[1, 3], (7, 0x70), (8, 0x80));
        assert_eq!(evaluate_trigger(&mut m, &t, &ids), (2, Some(0x70)));
        m.log.clear();
        let (t, ids) = trig(false, &[2, 3, 1], (7, 0x70), (0, 0x80));
        assert_eq!(evaluate_trigger(&mut m, &t, &ids), (2, Some(0x70)));
        assert_eq!(m.log, ["cond 2", "cond 3"]);
        // none true and no false action: nothing
        let (t, ids) = trig(false, &[2], (7, 0x70), (0, 0x80));
        assert_eq!(evaluate_trigger(&mut m, &t, &ids), (0, None));
        // an all-of with no conditions is true
        let (t, ids) = trig(true, &[], (7, 0x70), (0, 0));
        assert_eq!(evaluate_trigger(&mut m, &t, &ids), (1, Some(0x70)));
        // neither flag: nothing evaluated
        let t = EeUnitsTrigger { true_id: 1, ..Default::default() };
        m.log.clear();
        assert_eq!(evaluate_trigger(&mut m, &t, &[1]), (0, None));
        assert!(m.log.is_empty());
    }

    #[test]
    fn class_only_lasts_until_the_first_condition_callback() {
        let mut m = Mock { answers: vec![(1, 1), (2, 1)], ..Default::default() };
        let (view, ids) = trig(true, &[1, 2], (3, 4), (0, 0));
        assert_eq!(evaluate_conditions(&mut m, &view, &ids, Some(61)), (1, Some(4)));
        assert_eq!(m.classes, [Some(61), None]);
        assert_eq!(m.log, ["cond 1", "cond 2"]);
    }

    #[test]
    fn exhausted_script_uses_the_end_state_for_the_idle_check() {
        let mut m = Mock::default();
        let idle = EeUnitsAIState { command: i64::from(EE_UNITS_ACTION_IDLE), ..Default::default() };
        let start = ActionStart { command: 1, first: TriggerRead::End(Some(idle)) };
        let out = ai_step_with_state(&mut m, EeUnitsAIState::default(), false, 42, Some(start));
        assert_eq!((out.path, out.first), (4, 0));
        assert_eq!(m.log, ["trigger time 392"]);
    }

    #[test]
    fn an_action_returns_its_first_trigger_that_picks() {
        let mut m = Mock {
            answers: vec![(1, 1)],
            scripts: vec![(0x10, vec![trig(true, &[2], (5, 0x50), (0, 0)), trig(false, &[1], (6, 0x60), (0, 0))])],
            ..Default::default()
        };
        assert_eq!(evaluate_action(&mut m, 0x10), (1, Some(0x60)));
        assert_eq!(evaluate_action(&mut m, 0x99), (0, None));
    }

    #[test]
    fn prepared_trigger_is_used_once_and_discarded_before_gather() {
        let mut m = Mock {
            command: 0x10,
            answers: vec![(1, 0), (2, 1)],
            scripts: vec![(0x10, vec![trig(true, &[2], (5, 0x50), (0, 0)), trig(true, &[2], (6, 0x60), (0, 0))])],
            types: vec![(0x50, 5), (0x60, 6)],
            ..Default::default()
        };
        let prepared = || {
            Some(ActionStart {
                command: 0x10,
                first: {
                    let (view, ids) = trig(true, &[1], (5, 0x50), (0, 0));
                    TriggerRead::Ready { view, ids, class: Some(99) }
                },
            })
        };
        ai_step_with_state(&mut m, EeUnitsAIState::default(), false, 0, prepared());
        assert_eq!(m.log, ["cond 1", "cond 2", "command 0x60 6"]);
        assert_eq!(m.classes, [Some(99), None]);
        m.log.clear();
        m.classes.clear();
        m.command = 0x10;
        let gather = EeUnitsAIState { goal_kind: EE_UNITS_GOAL_GATHER, ..Default::default() };
        ai_step_with_state(&mut m, gather, true, 0, prepared());
        assert_eq!(m.log, ["is-active", "cond 2", "command 0x50 5"]);
        assert_eq!(m.classes, [None]);
    }

    #[test]
    fn ai_step_paths() {
        // an inactive gather goal restarts its action
        let mut m = Mock {
            state: EeUnitsAIState { command: 3, next_trigger_time: 0, goal_kind: EE_UNITS_GOAL_GATHER },
            command: 0x10,
            gather_inactive: Some(5000),
            ..Default::default()
        };
        let o = ai_step(&mut m, true, 1000);
        assert_eq!((o.path, o.action), (1, 5000));
        assert_eq!(m.log, ["is-active", "start 5000"]);
        // not a citizen: no test; no command
        let mut m = Mock {
            state: EeUnitsAIState { goal_kind: EE_UNITS_GOAL_GATHER, ..Default::default() },
            ..Default::default()
        };
        assert_eq!(ai_step(&mut m, false, 1000).path, 2);
        assert!(m.log.is_empty());
        // idle and past its trigger time: waits
        let mut m = Mock {
            state: EeUnitsAIState { command: 5000, next_trigger_time: 999, goal_kind: -1 },
            command: 0x10,
            ..Default::default()
        };
        assert_eq!(ai_step(&mut m, false, 1000).path, 3);
        // idle, its time not reached: evaluated (nothing picks), the trigger time set again
        m.state.next_trigger_time = 1000;
        let o = ai_step(&mut m, false, 1000);
        assert_eq!((o.path, o.first, o.second), (4, 0, u32::MAX));
        assert_eq!(m.log, ["trigger time 1350"]);
    }

    #[test]
    fn ai_step_switches_and_drops_finished_goals() {
        let script = vec![
            (0x10, vec![trig(false, &[1], (6, 0x60), (0, 0))]),
            (0x60, vec![trig(false, &[2], (7, 0x70), (0, 0))]),
        ];
        let mut m = Mock {
            state: EeUnitsAIState { command: 12, next_trigger_time: 0, goal_kind: 1 },
            command: 0x10,
            answers: vec![(1, 1)],
            scripts: script.clone(),
            types: vec![(0x60, 5000), (0x70, 40)],
            ..Default::default()
        };
        let o = ai_step(&mut m, false, 2000);
        assert_eq!((o.path, o.first), (4, 1));
        assert_eq!(m.log, ["cond 1", "command 0x60 5000", "trigger time 2350"]);
        // a goal answered: its finished goals dropped, then evaluated again with the goal left
        let mut m = Mock {
            state: EeUnitsAIState { command: 12, next_trigger_time: 0, goal_kind: 1 },
            command: 0x10,
            answers: vec![(1, 2)],
            scripts: script.clone(),
            types: vec![(0x60, 40)],
            goal_after_drop: 1,
            ..Default::default()
        };
        let o = ai_step(&mut m, false, 2000);
        assert_eq!((o.first, o.second), (2, 2));
        assert_eq!(m.log, ["cond 1", "drop", "cond 1"]);
        // no goal left: idle
        let mut m = Mock {
            state: EeUnitsAIState { command: 12, next_trigger_time: 0, goal_kind: 1 },
            command: 0x10,
            answers: vec![(1, 2)],
            scripts: script,
            goal_after_drop: -1,
            ..Default::default()
        };
        let o = ai_step(&mut m, false, 2000);
        assert_eq!((o.first, o.second), (2, u32::MAX));
        assert_eq!(m.log, ["cond 1", "drop", "start 5000", "trigger time 2350"]);
    }
}

/// The host statements of the round 9 op host (`StoreHost` over `AIOps`), recorded.
#[cfg(test)]
mod ops_tests {
    use super::*;

    #[derive(Default)]
    struct Rec {
        log: Vec<(i32, u64, i64)>,
        answers: Vec<(i32, i64)>,
    }

    impl AIOps for Rec {
        fn ai(&mut self, op: i32, a: u64, b: i64) -> i64 {
            self.log.push((op, a, b));
            self.answers.iter().find(|e| e.0 == op).map_or(0, |e| e.1)
        }
    }

    fn host(r: &mut Rec) -> StoreHost<'_, Rec> {
        StoreHost { ops: r, id: 0xfff0_0001, object: 0x5555 }
    }

    #[test]
    fn the_members_are_read_when_the_store_has_no_record() {
        let mut r = Rec {
            answers: vec![
                (EE_UNITS_AI_H_COMMAND_TYPE, 5000),
                (EE_UNITS_AI_H_NEXT_TRIGGER_TIME, 7),
                (EE_UNITS_AI_H_GOAL_KIND, -1),
            ],
            ..Default::default()
        };
        let s = host(&mut r).state();
        assert_eq!(s, EeUnitsAIState { command: 5000, next_trigger_time: 7, goal_kind: -1 });
    }

    #[test]
    fn the_gather_test_resets_its_action_and_asks_activity_only_with_a_goal() {
        let mut r =
            Rec { answers: vec![(EE_UNITS_AI_H_HAS_GOAL, 1), (EE_UNITS_AI_H_GOAL_ACTION, 42)], ..Default::default() };
        assert_eq!(host(&mut r).gather_inactive(), Some(42));
        let ops: Vec<i32> = r.log.iter().map(|e| e.0).collect();
        assert_eq!(
            ops,
            [
                EE_UNITS_AI_H_GOAL_ACTION_RESET,
                EE_UNITS_AI_H_HAS_GOAL,
                EE_UNITS_AI_H_GOAL_ACTIVE,
                EE_UNITS_AI_H_GOAL_ACTION
            ]
        );
        let mut r = Rec::default();
        assert_eq!(host(&mut r).gather_inactive(), None);
        assert_eq!(r.log.len(), 2);
        let mut r =
            Rec { answers: vec![(EE_UNITS_AI_H_HAS_GOAL, 1), (EE_UNITS_AI_H_GOAL_ACTIVE, 1)], ..Default::default() };
        assert_eq!(host(&mut r).gather_inactive(), None);
    }

    #[test]
    fn a_command_is_set_after_the_camouflage_and_announced() {
        let mut r = Rec::default();
        host(&mut r).set_command(0x77, 2001);
        assert_eq!(
            r.log,
            [
                (EE_UNITS_AI_H_UPDATE_CAMOUFLAGE, 0, 2001),
                (EE_UNITS_AI_H_SET_COMMAND, 0x77, 0),
                (EE_UNITS_AI_H_ACTION_CHANGED, 0, 0)
            ]
        );
        let mut r = Rec::default();
        host(&mut r).start_action(5000);
        assert_eq!(r.log, [(EE_UNITS_AI_H_START_ACTION, 0, 5000), (EE_UNITS_AI_H_ACTION_CHANGED, 0, 0)]);
    }

    #[test]
    fn missing_trigger_uses_the_matching_record_and_counts_once() {
        let mut world = crate::World::new();
        let mut r = Rec::default();
        let h = host(&mut r);
        let record = EeUnitRecord { id: h.id, object: h.object, goal_kind: -1, command: 5000, ..Default::default() };
        world.with_unit_store_ctx(|store, _| store.insert(record));
        let TriggerRead::End(Some(state)) = h.next_trigger_in(&mut world, 0x9000, 1, true) else {
            panic!("expected terminal state")
        };
        assert_eq!(state.command, 5000);
        assert_eq!(world.unit_diagnostics.reads.mismatches, 1);
        assert_eq!(world.unit_diagnostics.reads.unrecorded, 0);
    }

    #[test]
    fn statement_host_reads_state_again_after_the_last_trigger() {
        let mut r = Rec {
            answers: vec![(EE_UNITS_AI_H_COMMAND, 0x9712), (EE_UNITS_AI_H_COMMAND_TYPE, EE_UNITS_ACTION_IDLE as i64)],
            ..Default::default()
        };
        let mut h = host(&mut r);
        let out = ai_step(&mut h, false, 0);
        assert_eq!(out.path, 4);
        assert_eq!(r.log.iter().filter(|(op, _, _)| *op == EE_UNITS_AI_H_GOAL_KIND).count(), 2);
        assert_eq!(r.log.last(), Some(&(EE_UNITS_AI_H_SET_NEXT_TRIGGER_TIME, 0, 350)));
    }

    #[test]
    fn a_condition_is_the_classes_answer() {
        let mut r = Rec { answers: vec![(EE_UNITS_AI_H_CONDITION, 2)], ..Default::default() };
        assert_eq!(host(&mut r).condition(13000, None), 2);
        assert_eq!(r.log[0], (EE_UNITS_AI_H_CONDITION, 0, 13000));
    }

    #[test]
    fn a_step_without_a_command_reads_its_words_and_stops() {
        let mut r =
            Rec { answers: vec![(EE_UNITS_AI_H_GAME_TIME, 900), (EE_UNITS_AI_H_GOAL_KIND, -1)], ..Default::default() };
        let out = ai_step_noted(&mut r, 0x5555);
        assert_eq!(out.path, 2);
        let ops: Vec<i32> = r.log.iter().map(|e| e.0).collect();
        assert_eq!(
            &ops[..6],
            [
                EE_UNITS_AI_H_COMMAND_TYPE,
                EE_UNITS_AI_H_NEXT_TRIGGER_TIME,
                EE_UNITS_AI_H_GAME_TIME,
                EE_UNITS_AI_H_UNIT_ID,
                EE_UNITS_AI_H_IS_CITIZEN,
                EE_UNITS_AI_H_GAME_TIME
            ]
        );
    }
}
