//! Evaluate one unit AI script step. The live state is compared with its recorded
//! counterpart before evaluating triggers. A callback can replace the unit,
//! its goal or its command, so no script or World borrow survives a callback.
//! Trigger times use wrapping 32-bit arithmetic.

use crate::ids::ActionHandle;
use crate::units::step::UnitStep;
use crate::units::store::EeUnitRecord;

use crate::unit_ids::EEUnitActionID;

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
    command: u64,
    capture: bool,
    action: Option<TriggerRead>,
    gather_action: Option<u32>,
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

impl UnitStep<'_> {
    /// Keep the command handle together with its recorded state. The latter
    /// can disagree with the current unit, so the script always follows the
    /// live handle while the decision uses the reconciled command type.
    fn read_ai(&mut self, previous_id: Option<u32>, time: i64) -> StepRead {
        let object = self.handle;
        let world = &mut *self.world;
        let (mut unit, command, class, goal) = self
            .key
            .and_then(|key| crate::world::UnitView::from_world_id(world, key))
            .map(|u| (AIUnit::read(world, u), u.command_handle(), u.class_id(), u.goal_id()))
            .unwrap_or((
                AIUnit { id: 0, is_citizen: false, state: EeUnitsAIState { goal_kind: -1, ..Default::default() } },
                0,
                None,
                None,
            ));
        let words = [unit.state.command as u32, unit.state.next_trigger_time as u32, time as u32];
        let id = previous_id.unwrap_or(unit.id);
        unit.state = world.with_unit_store_ctx(|store, diagnostics| {
            recorded_state(store, &mut diagnostics.unit_notes().reads, id, object, unit.state)
        });
        // The store may supply a different goal kind, but IsActive always
        // consults the unit's current goal. No callback intervenes here.
        let gather = unit.is_citizen && unit.state.goal_kind == i32::from(crate::units::gather::GOAL_GATHER);
        let gather_action = if previous_id.is_none() && gather { inactive_action(world, goal) } else { None };
        let action = if previous_id.is_some() || gather {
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
            Some(first)
        };
        StepRead { words, unit, time, command, capture: self.capture, action, gather_action }
    }
}

impl EeUnitsAIState {
    fn waiting(self, time: i64) -> bool {
        self.command as u32 == EEUnitActionID::kActionIdle as u32 && (self.next_trigger_time as u32) < (time as u32)
    }
}

/// The condition belongs to the unit present after the callback. The step
/// belongs to the original unit, but its final fields come from the live one.
#[derive(Clone, Copy, Debug)]
enum AiNote {
    Condition { trigger: u32, event: u32 },
    Step { id: u32, before: [u32; 3], out: EeUnitsAIStepOut },
}

impl UnitStep<'_> {
    fn note_ai(self, note: AiNote) {
        if !self.capture {
            return;
        }
        match note {
            AiNote::Condition { trigger, event } => {
                self.world.shared.recording.unit_notes().state(STATE_CONDITION, self.id, &[trigger, event]);
            }
            AiNote::Step { id, before: [command, next, time], out } => {
                let [final_command, final_next] = self
                    .key
                    .and_then(|key| crate::world::UnitView::from_world_id(self.world, key))
                    .map(|unit| [unit.command_type(), unit.complex_fields().mNextTriggerTime])
                    .unwrap_or_default();
                let words =
                    [command, next, time, out.path, out.action, out.first, out.second, final_command, final_next];
                self.world.shared.recording.unit_notes().state(STATE_AI_STEP, id, &words);
            }
        }
    }
}

/// Unit-level operations used around trigger evaluation. Reads returning an
/// owned snapshot release the world before any action or class callback.
trait StepSource {
    fn next_trigger(&mut self, id: u32, action: ActionHandle, index: u32) -> TriggerRead;
    fn resume_step(&mut self, object: u64, id: u32) -> StepRead;
    fn read_step(&mut self, object: u64, previous_id: Option<u32>) -> StepRead;
    fn note(&mut self, note: AiNote);
    fn condition_for(&mut self, trigger: i64, class: Option<u64>) -> i64;
    fn start_action(&mut self, action: u32);
    fn action_changed(&mut self);
    fn drop_finished_goals(&mut self);
    fn update_camouflage(&mut self, action: u64);
    fn change_command(&mut self, action: u64);
    fn set_next_trigger_time(&mut self, time: u32);
}

/// A missing goal state skips this path. A stale key retains the original
/// zero action, while a live inactive gather goal supplies its idle action.
fn inactive_action(world: &crate::World, goal: Option<crate::ids::GoalId>) -> Option<u32> {
    let id = goal?;
    let mut action = 0;
    let active = crate::units::goal_obj::goal_base_in(world, id.to_raw())
        .is_some_and(|g| crate::units::goal_calls::is_active(&g, &mut action));
    (!active).then_some(action)
}

/// `kUnitStateAIStep`, `kUnitStateCondition` (ee/EEUnitStore.h: the USST kinds)
const STATE_AI_STEP: u32 = 1;
const STATE_CONDITION: u32 = 2;

/// The trigger evaluator runs against the simulation store or a test host.
pub trait AIHost {
    /// the unit's state now (the record's, re-read; the store's lock not held after it returns)
    fn state(&mut self) -> (EeUnitsAIState, u64);
    fn gather_inactive(&mut self) -> Option<u32>;
    /// The replacement command and its first trigger can be read together
    /// after dropping finished goals. A mock may supply them separately.
    fn resume(&mut self) -> (EeUnitsAIState, u64, Option<TriggerRead>) {
        let (state, command) = self.state();
        (state, command, None)
    }
    /// the trigger's view and its conditions (copied)
    fn trigger(&mut self, action: u64, index: u32) -> TriggerRead;
    fn condition(&mut self, trigger: i64, class: Option<u64>) -> i64;
    fn start_action(&mut self, action: u32);
    fn drop_finished_goals(&mut self);
    fn set_command(&mut self, action: u64);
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
    (s, command): (EeUnitsAIState, u64),
    is_citizen: bool,
    game_time: i64,
    mut start: Option<TriggerRead>,
) -> EeUnitsAIStepOut {
    let mut out = EeUnitsAIStepOut { path: 0, action: 0, first: u32::MAX, second: u32::MAX };
    if is_citizen && s.goal_kind == i32::from(crate::units::gather::GOAL_GATHER) {
        start = None;
        if let Some(action) = host.gather_inactive() {
            host.start_action(action);
            out.path = 1;
            out.action = action;
            return out;
        }
    }
    if command == 0 {
        out.path = 2;
        return out;
    }
    if s.waiting(game_time) {
        out.path = 3;
        return out;
    }
    out.path = 4;
    let (mut result, mut next, mut final_state) = evaluate_from(host, command, start);
    out.first = result as u32;
    if result != 0 {
        if result == 2 {
            host.drop_finished_goals();
            let (remaining, command, first) = host.resume();
            if remaining.goal_kind >= 0 {
                (result, next, final_state) = evaluate_from(host, command, first);
                out.second = result as u32;
            } else {
                host.start_action(EEUnitActionID::kActionIdle as u32);
                result = 0;
            }
        }
        if result == 1 {
            // the C++ dereferences the action (a script's trigger always links its actions)
            let action = next.unwrap_or(0);
            host.set_command(action);
        }
    }
    if final_state.unwrap_or_else(|| host.state().0).command as u32 == EEUnitActionID::kActionIdle as u32 {
        host.set_next_trigger_time((game_time as u32).wrapping_add(350));
    }
    out
}

/// The host's statements over the store: `state` reads the members, then the record (under the store's lock,
/// released before it returns) and counts a record that differs in the world's step diagnostics.
struct StoreHost<'a, O: StepSource + ?Sized> {
    ops: &'a mut O,
    capture: bool,
    gather_action: Option<u32>,
    id: u32,
    object: u64,
}

impl UnitStep<'_> {
    fn script_class(&self) -> u64 {
        self.key
            .and_then(|id| self.world.units().get(id))
            .and_then(|u| self.world.class(u.unit.mUnitClass?))
            .map_or(0, |c| c.as_handle())
    }
    fn next_trigger(mut self, id: u32, action: ActionHandle, index: u32) -> TriggerRead {
        if let Some((view, ids)) = crate::units::script::trigger_view(self.world, action.raw_u64(), index) {
            TriggerRead::Ready { view, ids, class: Some(self.script_class()) }
        } else {
            // No callback lies between the end of the script and the final
            // idle check. Record that check here, including its diagnostics.
            TriggerRead::End(Some(self.read_ai(Some(id), 0).unit.state))
        }
    }

    fn resume_step(mut self, id: u32) -> StepRead {
        let mut read = self.read_ai(Some(id), 0);
        if read.unit.state.goal_kind >= 0 {
            read.action = ActionHandle::from_u64(read.command).map(|action| self.next_trigger(id, action, 0));
        }
        read
    }

    fn change_command(self, action: u64) -> u64 {
        crate::units::eu_more::record::UnitEdit::Command(action).apply_in(self.world, self.handle);
        self.script_class()
    }
}

impl<O: StepSource + ?Sized> AIHost for StoreHost<'_, O> {
    fn state(&mut self) -> (EeUnitsAIState, u64) {
        let read = self.ops.read_step(self.object, Some(self.id));
        (read.unit.state, read.command)
    }
    fn gather_inactive(&mut self) -> Option<u32> {
        self.gather_action.take()
    }
    fn trigger(&mut self, action: u64, index: u32) -> TriggerRead {
        let Some(action) = ActionHandle::from_u64(action) else { return TriggerRead::End(None) };
        self.ops.next_trigger(self.id, action, index)
    }
    fn resume(&mut self) -> (EeUnitsAIState, u64, Option<TriggerRead>) {
        let read = self.ops.resume_step(self.object, self.id);
        (read.unit.state, read.command, read.action)
    }
    fn condition(&mut self, trigger: i64, class: Option<u64>) -> i64 {
        let event = self.ops.condition_for(trigger, class);
        if self.capture {
            // TEST ONLY (USST): the condition and its event
            self.ops.note(AiNote::Condition { trigger: trigger as u32, event: event as u32 });
        }
        event
    }
    fn start_action(&mut self, action: u32) {
        self.ops.start_action(action);
        self.ops.action_changed();
    }
    fn drop_finished_goals(&mut self) {
        self.ops.drop_finished_goals();
    }
    fn set_command(&mut self, action: u64) {
        self.ops.update_camouflage(action);
        self.ops.change_command(action);
    }
    fn set_next_trigger_time(&mut self, value: u32) {
        self.ops.set_next_trigger_time(value);
    }
}

/// `EEComplexUnit::AIStep()` of the unit at `object` over the store and the host's statements, with its USST note
/// (the command, the next trigger time and the game time before; the path, the gather's action and the two
/// evaluations; the command and the next trigger time after).
fn ai_step_noted<O: StepSource + ?Sized>(ops: &mut O, object: u64) -> EeUnitsAIStepOut {
    let StepRead {
        capture,
        command,
        words: before,
        unit: AIUnit { id, is_citizen, state },
        time: game_time,
        action,
        gather_action,
    } = ops.read_step(object, None);
    let mut host = StoreHost { ops, capture, id, object, gather_action };
    let out = ai_step_with_state(&mut host, (state, command), is_citizen, game_time, action);
    if capture {
        ops.note(AiNote::Step { id, before, out });
    }
    out
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::{cu_view::UnitEdit, uai_fwd_view};

    struct Game<'a> {
        unit: u64,
        owner: &'a dyn crate::world::game_hooks::GameWorld,
    }

    impl Game<'_> {
        fn current_class(&self) -> u64 {
            self.owner.inspect(|world| {
                crate::units::rec::unit_in(world, self.unit)
                    .and_then(|u| world.class(u.unit.mUnitClass?))
                    .map_or(0, crate::world::UnitClass::as_handle)
            })
        }
    }

    impl StepSource for Game<'_> {
        fn next_trigger(&mut self, id: u32, action: ActionHandle, index: u32) -> TriggerRead {
            self.owner.update(|w| UnitStep::for_tick(w, self.unit).next_trigger(id, action, index))
        }
        fn resume_step(&mut self, object: u64, id: u32) -> StepRead {
            self.owner.update(|w| UnitStep::for_tick(w, object).resume_step(id))
        }
        fn read_step(&mut self, object: u64, previous_id: Option<u32>) -> StepRead {
            self.owner.update(|w| {
                let mut step = UnitStep::for_tick(w, object);
                let time = if previous_id.is_none() {
                    crate::world::WorldView::from_world(step.world).map_or(0, |w| w.game_time())
                } else {
                    0
                };
                step.read_ai(previous_id, time)
            })
        }
        fn condition_for(&mut self, trigger: i64, class: Option<u64>) -> i64 {
            let class = class.unwrap_or_else(|| self.current_class());
            i64::from(crate::units::cls_host::ee_units_cls_condition(class, self.unit, trigger as u32))
        }
        fn note(&mut self, note: AiNote) {
            self.owner.update(|w| UnitStep::for_tick(w, self.unit).note_ai(note));
        }
        fn start_action(&mut self, action: u32) {
            uai_fwd_view::start_action(self.unit, i64::from(action));
        }
        fn action_changed(&mut self) {
            crate::units::uck_kinds::game::action_for_owner(self.owner, self.current_class(), self.unit);
        }
        fn drop_finished_goals(&mut self) {
            crate::units::goals::ee_units_unit_drop_finished_goals(self.unit, false);
        }
        fn update_camouflage(&mut self, action: u64) {
            crate::units::cu_misc::update_camouflage(
                &mut crate::units::cu_body::game::Game::default(),
                self.unit,
                crate::units::cu_misc::CamouflageCommand::Script(action),
            );
        }
        fn change_command(&mut self, action: u64) {
            let class = self.owner.update(|w| UnitStep::for_tick(w, self.unit).change_command(action));
            crate::units::uck_kinds::game::action_for_owner(self.owner, class, self.unit);
        }
        fn set_next_trigger_time(&mut self, time: u32) {
            self.owner.update(|w| UnitEdit::NextTriggerTime(time).apply_in(w, self.unit));
        }
    }

    /// Execute the step on the simulation thread.
    pub fn ee_units_cu_ai_step(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64) {
        ai_step_noted(&mut Game { unit, owner }, unit);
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
        let start = UnitStep::new(&mut world, object, true).read_ai(None, 81);
        assert!(start.capture);
        assert_eq!(start.words, [0, 33, 81]);
        assert_eq!(start.unit.state.next_trigger_time, 91);
        assert_eq!(world.shared.recording.unit_notes().reads.mismatches, 1);
        let (_, other) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        world.with_unit_store_ctx(|store, _| store.insert(EeUnitRecord { object: other, ..saved }));
        let next = UnitStep::new(&mut world, object, false).read_ai(Some(17), 0);
        assert_eq!(next.unit.state.next_trigger_time, 33);
        assert_eq!(world.shared.recording.unit_notes().reads.unrecorded, 1);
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
        command_after_drop: Option<u64>,
        log: Vec<String>,
    }

    impl AIHost for Mock {
        fn state(&mut self) -> (EeUnitsAIState, u64) {
            (self.state, self.command)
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
        fn start_action(&mut self, action: u32) {
            self.log.push(format!("start {action}"));
            self.state.command = i64::from(action);
        }
        fn drop_finished_goals(&mut self) {
            self.log.push("drop".into());
            self.state.goal_kind = self.goal_after_drop;
            if let Some(command) = self.command_after_drop {
                self.command = command;
            }
        }
        fn set_command(&mut self, action: u64) {
            let action_type = self.types.iter().find(|(a, _)| *a == action).map(|(_, t)| *t).unwrap();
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
        let idle = EeUnitsAIState { command: i64::from(EEUnitActionID::kActionIdle as u32), ..Default::default() };
        let start = TriggerRead::End(Some(idle));
        let out = ai_step_with_state(&mut m, (EeUnitsAIState::default(), 1), false, 42, Some(start));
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
            let (view, ids) = trig(true, &[1], (5, 0x50), (0, 0));
            Some(TriggerRead::Ready { view, ids, class: Some(99) })
        };
        ai_step_with_state(&mut m, (EeUnitsAIState::default(), 0x10), false, 0, prepared());
        assert_eq!(m.log, ["cond 1", "cond 2", "command 0x60 6"]);
        assert_eq!(m.classes, [Some(99), None]);
        m.log.clear();
        m.classes.clear();
        m.command = 0x10;
        let gather = EeUnitsAIState { goal_kind: i32::from(crate::units::gather::GOAL_GATHER), ..Default::default() };
        ai_step_with_state(&mut m, (gather, 0x10), true, 0, prepared());
        assert_eq!(m.log, ["is-active", "cond 2", "command 0x50 5"]);
        assert_eq!(m.classes, [None]);
    }

    #[test]
    fn ai_step_paths() {
        // an inactive gather goal restarts its action
        let mut m = Mock {
            state: EeUnitsAIState {
                command: 3,
                next_trigger_time: 0,
                goal_kind: i32::from(crate::units::gather::GOAL_GATHER),
            },
            command: 0x10,
            gather_inactive: Some(5000),
            ..Default::default()
        };
        let o = ai_step(&mut m, true, 1000);
        assert_eq!((o.path, o.action), (1, 5000));
        assert_eq!(m.log, ["is-active", "start 5000"]);
        // not a citizen: no test; no command
        let mut m = Mock {
            state: EeUnitsAIState { goal_kind: i32::from(crate::units::gather::GOAL_GATHER), ..Default::default() },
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
    fn dropping_a_goal_reloads_its_replacement_script_before_evaluation() {
        let mut m = Mock {
            state: EeUnitsAIState { command: 12, next_trigger_time: 0, goal_kind: 1 },
            command: 0x10,
            answers: vec![(1, 2), (2, 1)],
            scripts: vec![
                (0x10, vec![trig(true, &[1], (1, 0x60), (0, 0))]),
                (0x20, vec![trig(true, &[2], (1, 0x70), (0, 0))]),
            ],
            types: vec![(0x70, 40)],
            goal_after_drop: 1,
            command_after_drop: Some(0x20),
            ..Default::default()
        };
        let out = ai_step(&mut m, false, 2000);
        assert_eq!((out.first, out.second), (2, 1));
        assert_eq!(m.log, ["cond 1", "drop", "cond 2", "command 0x70 40"]);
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

#[cfg(test)]
mod ops_tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    enum Event {
        Read(Option<u32>),
        Condition(i64, Option<u64>),
        Start(u32),
        Changed,
        Drop,
        Camouflage(u64),
        Command(u64),
        Next(u32),
    }
    #[derive(Default)]
    struct Rec {
        notes: Vec<AiNote>,
        log: Vec<Event>,
        state: EeUnitsAIState,
        command: u64,
        answer: i64,
        time: i64,
    }
    impl StepSource for Rec {
        fn next_trigger(&mut self, _id: u32, action: ActionHandle, index: u32) -> TriggerRead {
            crate::world::game_hooks::with_world(|w| crate::units::script::trigger_view(w, action.raw_u64(), index))
                .map_or(TriggerRead::End(None), |(view, ids)| TriggerRead::Ready { view, ids, class: None })
        }
        fn resume_step(&mut self, object: u64, id: u32) -> StepRead {
            self.read_step(object, Some(id))
        }
        fn read_step(&mut self, _object: u64, previous_id: Option<u32>) -> StepRead {
            self.log.push(Event::Read(previous_id));
            StepRead {
                unit: AIUnit { id: previous_id.unwrap_or(0xfff0_0001), state: self.state, is_citizen: false },
                words: [self.state.command as u32, self.state.next_trigger_time as u32, self.time as u32],
                time: self.time,
                command: self.command,
                capture: false,
                action: None,
                gather_action: None,
            }
        }
        fn note(&mut self, note: AiNote) {
            self.notes.push(note);
        }
        fn condition_for(&mut self, trigger: i64, class: Option<u64>) -> i64 {
            self.log.push(Event::Condition(trigger, class));
            self.answer
        }
        fn start_action(&mut self, a: u32) {
            self.log.push(Event::Start(a))
        }
        fn action_changed(&mut self) {
            self.log.push(Event::Changed)
        }
        fn drop_finished_goals(&mut self) {
            self.log.push(Event::Drop)
        }
        fn update_camouflage(&mut self, a: u64) {
            self.log.push(Event::Camouflage(a))
        }
        fn change_command(&mut self, a: u64) {
            self.log.push(Event::Command(a));
            self.action_changed();
        }
        fn set_next_trigger_time(&mut self, t: u32) {
            self.log.push(Event::Next(t))
        }
    }
    fn host(r: &mut Rec) -> StoreHost<'_, Rec> {
        StoreHost { ops: r, capture: false, id: 0xfff0_0001, object: 0x5555, gather_action: None }
    }
    #[test]
    fn the_members_are_read_when_the_store_has_no_record() {
        let mut world = crate::World::new();
        let mut u = Box::new(crate::world::Unit::new(true));
        u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        u.complex.mNextTriggerTime = 7;
        let (_, object) = world.units_mut().insert(u, true);
        let read = UnitStep::new(&mut world, object, false).read_ai(None, 900);
        assert_eq!(read.unit.state, EeUnitsAIState { command: 0, next_trigger_time: 7, goal_kind: -1 });
        assert_eq!(read.words, [0, 7, 900]);
        assert_eq!(world.shared.recording.unit_notes().reads.unrecorded, 1);
    }
    #[test]
    fn gather_inactivity_does_not_reuse_a_previous_action() {
        let mut world = crate::World::new();
        let (id, object) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        world.units_mut().get_mut(id).unwrap().rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        assert_eq!(inactive_action(&world, world.units().get(id).unwrap().complex.mGoalState), None);
        let goal = crate::units::goal_obj::goal_new_in(&mut world, crate::units::gather::GOAL_GATHER, false, 0);
        world.units_mut().get_mut(id).unwrap().complex.mGoalState = crate::ids::GoalId::from_raw(goal);
        assert_eq!(inactive_action(&world, world.units().get(id).unwrap().complex.mGoalState), None);
        world.goals_mut().get_raw_mut(goal).unwrap().is_active = false;
        assert_eq!(
            inactive_action(&world, world.units().get(id).unwrap().complex.mGoalState),
            Some(EEUnitActionID::kActionIdle as u32)
        );
        assert_eq!(UnitStep::new(&mut world, object, false).read_ai(None, 0).gather_action, None);
        world.units_mut().get_mut(id).unwrap().complex.mIsCitizen = true;
        let first = UnitStep::new(&mut world, object, false).read_ai(None, 0);
        assert_eq!(first.gather_action, Some(EEUnitActionID::kActionIdle as u32));
        assert!(first.action.is_none());
        assert_eq!(UnitStep::new(&mut world, object, false).read_ai(Some(0), 0).gather_action, None);
        crate::units::goal_obj::dealloc_in(&mut world, goal);
        assert_eq!(inactive_action(&world, world.units().get(id).unwrap().complex.mGoalState), Some(0));
        world.units_mut().get_mut(id).unwrap().complex.mGoalState = None;
        assert_eq!(inactive_action(&world, world.units().get(id).unwrap().complex.mGoalState), None);
    }

    #[test]
    fn a_command_is_set_after_the_camouflage_and_announced() {
        let mut r = Rec::default();
        host(&mut r).set_command(0x77);
        assert_eq!(r.log, [Event::Camouflage(0x77), Event::Command(0x77), Event::Changed]);
        r.log.clear();
        host(&mut r).start_action(5000);
        assert_eq!(r.log, [Event::Start(5000), Event::Changed]);
    }

    #[test]
    fn resumed_command_uses_the_live_class_and_preserves_final_read_counts() {
        use crate::units::script::{Action, Script, Trigger};
        let mut w = crate::World::new();
        let mut script = Script::default();
        let mut action = Box::new(Action::new(7));
        action.triggers.push(Trigger { conditions: vec![12], all_of: true, ..Default::default() });
        let command = std::ptr::from_ref(action.as_ref()) as u64;
        script.actions.insert(7, action);
        w.scripts.get_or_publish(b"resume", Some(Box::new(script))).unwrap();
        let key = crate::ids::ClassId::new(2);
        let class = w.unit_classes_mut().insert(key, crate::world::UnitClass::new());
        let mut u = Box::new(crate::world::Unit::new(true));
        u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        u.unit.mUnitClass = Some(key);
        u.complex.mGoalState = Some(w.goals_mut().alloc(6, false, 0));
        let (_, handle) = w.units_mut().insert(u, true);
        assert_eq!(UnitStep::new(&mut w, handle, false).change_command(command), class);
        let read = UnitStep::new(&mut w, handle, false).resume_step(55);
        assert_eq!(read.command, command);
        let Some(TriggerRead::Ready { ids, class: resolved, .. }) = read.action else {
            panic!("missing resumed trigger")
        };
        assert_eq!((ids, resolved), (vec![12], Some(class)));
        assert_eq!(w.shared.recording.unit_notes().reads.unrecorded, 1);
        assert!(matches!(
            UnitStep::new(&mut w, handle, false).next_trigger(55, ActionHandle::from_u64(command).unwrap(), 1),
            TriggerRead::End(Some(_))
        ));
        assert_eq!(w.shared.recording.unit_notes().reads.unrecorded, 2);
    }

    #[test]
    fn missing_trigger_uses_the_matching_record_and_counts_once() {
        let mut world = crate::World::new();
        let mut r = Rec::default();
        let h = host(&mut r);
        let record = EeUnitRecord { id: h.id, object: h.object, goal_kind: -1, command: 5000, ..Default::default() };
        world.with_unit_store_ctx(|store, _| store.insert(record));
        let TriggerRead::End(Some(state)) =
            UnitStep::new(&mut world, h.object, false).next_trigger(h.id, ActionHandle::from_u64(0x9000).unwrap(), 1)
        else {
            panic!("expected terminal state")
        };
        assert_eq!(state.command, 5000);
        assert_eq!(world.shared.recording.unit_notes().reads.mismatches, 1);
        assert_eq!(world.shared.recording.unit_notes().reads.unrecorded, 0);
    }

    #[test]
    fn statement_host_reads_state_again_after_the_last_trigger() {
        let mut r = Rec {
            command: 0x9712,
            state: EeUnitsAIState { command: i64::from(EEUnitActionID::kActionIdle as u32), ..Default::default() },
            ..Default::default()
        };
        let out = ai_step(&mut host(&mut r), false, 0);
        assert_eq!(out.path, 4);
        assert_eq!(r.log, [Event::Read(Some(0xfff0_0001)), Event::Read(Some(0xfff0_0001)), Event::Next(350)]);
    }
    #[test]
    fn condition_uses_live_id_but_step_keeps_initial_id_even_after_removal() {
        let mut world = crate::World::new();
        let (key, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        let unit = world.units_mut().get_mut(key).unwrap();
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.rts.mUnitID = 25;
        unit.complex.mNextTriggerTime = 123;
        let mut expected = crate::units::notes::Notes::default();
        let condition = AiNote::Condition { trigger: 3, event: 7 };
        let step = AiNote::Step {
            id: 17,
            before: [42, 100, 101],
            out: EeUnitsAIStepOut { path: 4, action: 0, first: 1, second: u32::MAX },
        };
        UnitStep::new(&mut world, handle, false).note_ai(condition);
        UnitStep::new(&mut world, handle, true).note_ai(condition);
        UnitStep::new(&mut world, handle, true).note_ai(step);
        expected.state(STATE_CONDITION, 25, &[3, 7]);
        expected.state(STATE_AI_STEP, 17, &[42, 100, 101, 4, 0, 1, u32::MAX, 0, 123]);
        world.units_mut().remove(key);
        UnitStep::new(&mut world, handle, true).note_ai(condition);
        UnitStep::new(&mut world, handle, true).note_ai(step);
        expected.state(STATE_CONDITION, 0, &[3, 7]);
        expected.state(STATE_AI_STEP, 17, &[42, 100, 101, 4, 0, 1, u32::MAX, 0, 0]);
        assert_eq!(world.shared.recording.unit_notes().commit(77), expected.commit(77));
    }

    #[test]
    fn a_condition_is_the_classes_answer() {
        let mut r = Rec { answer: 2, ..Default::default() };
        assert_eq!(host(&mut r).condition(13000, None), 2);
        assert_eq!(r.log, [Event::Condition(13000, None)]);
    }
    #[test]
    fn a_step_without_a_command_reads_its_words_and_stops() {
        let mut r = Rec { time: 900, ..Default::default() };
        let out = ai_step_noted(&mut r, 0x5555);
        assert_eq!(out.path, 2);
        assert_eq!(r.log, [Event::Read(None)]);
    }
}
