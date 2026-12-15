//! The units' goal queues whole in Rust (units behaviour lane, round 3; before it a mirror of the C++ containers):
//! each `EEGoalQueueContainer` (`EEUnitVectorItem`, one of a complex unit's `mGoalQueues`) is the handle of one
//! [`EeUnitsGoalQueue`]: its unit, its goals (goal objects, goal_obj.rs) in queue order and its timer (`mStartTime`,
//! `mTime`, `mStarted`). The C++ container's members are inline calls of the entry points below
//! (ee/EEUnitVectorItem.h); the goals' deletes and copies are goal_obj.rs's. A unit's queues are read through its
//! `mGoalQueues` vector (the layout's `complex_goal_queues`: one queue pointer per container).
//!
//! The container's save and load (`save`, `load`: its `EEGoalQueueContainer` record) and the per-tick update
//! (`update_unit`: the timer's expiry, then the goals' refresh) are Rust over a host ([`GoalQueueHost`]): the C++
//! file's typed reads and writes (ee_base's `CppFile`), the goals' own `Save`/`CreateGoal`+`Load` (goal_obj.rs over
//! the registered goal host) and the unit's refresh (units round 11: EEGoalQueueContainer.cpp deleted).

// `c_long` and `c_ulong` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::dop_records::RecordUpdate;
use crate::units::goal_obj;
use crate::units::rust_goal::GoalAction;
use crate::units::unit_queries::{Target, UnitQueries};

/// One goal queue: its unit (`mUnit`'s address), its goals' objects in queue order (0: a null entry) and its timer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsGoalQueue {
    pub unit: u64,
    pub goals: Vec<u64>,
    pub timer: GoalTimer,
}

/// A queue's timer (`mStartTime`, `mTime`, `mStarted`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GoalTimer {
    pub start: u32,
    pub time: u32,
    pub started: bool,
}

/// A pending goal associated with one of the unit's queues.
#[derive(Clone, Copy)]
pub struct QueueEntry {
    pub index: usize,
    pub goal: u64,
}

/// The goal world the queue calls (goal_obj.rs; a fake in the tests).
pub trait GoalWorld {
    /// Optional explicit simulation [`GameWorld`](crate::world::game_hooks::GameWorld) owner.
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        None
    }
    /// `inGoal->Clone()`: the copy's handle
    fn clone_goal(&mut self, goal: u64) -> u64;
    /// `inGoal->SetOwner(inUnit)`
    fn set_owner(&mut self, goal: u64, unit: u64);
    /// Insert before calling the owner, so even a reentrant callback sees the new front.
    fn insert_front(&mut self, unit: u64, QueueEntry { index, goal }: QueueEntry) {
        if let Some(owner) = (QueueChange::Insert { index, at: 0, goal }).commit(unit) {
            self.set_owner(goal, owner);
        }
    }
    /// The first slot and the original end were captured by the tick.
    fn expire(&mut self, unit: u64, clear: QueueClear) {
        for i in 0..clear.len {
            let goal =
                if i == 0 { clear.first } else { with_queue(unit, clear.index, |q| q.goal(i)).flatten().unwrap_or(0) };
            if goal != 0 {
                self.delete(goal);
            }
        }
        QueueChange::Empty(clear.index).commit(unit);
    }
    /// `delete inGoal`
    fn delete(&mut self, goal: u64);
}

/// The game's goals.
pub struct Goals;

/// Goal queue operations routed through an explicit [`GameWorld`] owner when present.
pub struct ScopedGoals<'a>(pub Option<&'a dyn crate::world::game_hooks::GameWorld>);

impl GoalWorld for Goals {
    fn clone_goal(&mut self, goal: u64) -> u64 {
        ScopedGoals(None).clone_goal(goal)
    }
    fn set_owner(&mut self, goal: u64, unit: u64) {
        ScopedGoals(None).set_owner(goal, unit);
    }
    fn insert_front(&mut self, unit: u64, entry: QueueEntry) {
        ScopedGoals(None).insert_front(unit, entry);
    }
    fn expire(&mut self, unit: u64, clear: QueueClear) {
        ScopedGoals(None).expire(unit, clear);
    }
    fn delete(&mut self, goal: u64) {
        ScopedGoals(None).delete(goal);
    }
}

impl GoalWorld for ScopedGoals<'_> {
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        self.0
    }
    fn clone_goal(&mut self, goal: u64) -> u64 {
        goal_obj::clone_goal_for_owner(self.0, goal)
    }
    fn set_owner(&mut self, goal: u64, unit: u64) {
        goal_obj::invoke_for_owner(self.0, goal, GoalAction::SetOwner, (unit, 0));
    }
    fn insert_front(&mut self, unit: u64, QueueEntry { index, goal }: QueueEntry) {
        InsertGoal { index, insertion: Insertion::At(0), goal }.run_for_owner(self.0, unit);
    }
    fn expire(&mut self, unit: u64, clear: QueueClear) {
        clear.run_for_owner(self.0, unit);
    }
    fn delete(&mut self, goal: u64) {
        goal_obj::delete_goal_for_owner(self.0, goal);
    }
}

impl EeUnitsGoalQueue {
    /// Clears an owned/unaliased queue: every goal deleted front to back, the timer stopped.
    pub fn clear_owned(&mut self, w: &mut dyn GoalWorld) {
        let goals = std::mem::take(&mut self.goals);
        for goal in goals {
            if goal != 0 {
                w.delete(goal);
            }
        }
        self.timer = GoalTimer::default();
    }

    /// Copies another queue into this owned/unaliased queue: its unit, its goals cloned last to first
    /// (the ids drawn in that order) and owned by the unit, and its timer; this queue cleared first.
    pub fn assign_from(&mut self, other: &EeUnitsGoalQueue, w: &mut dyn GoalWorld) {
        self.unit = other.unit;
        self.clear_owned(w);
        let n = other.goals.len();
        self.goals = vec![0; n];
        for i in (0..n).rev() {
            let src = other.goals[i];
            let copy = w.clone_goal(src);
            self.goals[i] = copy;
            w.set_owner(copy, self.unit);
        }
        self.timer = other.timer;
    }

    /// `mGoals.size()`.
    pub fn len(&self) -> usize {
        self.goals.len()
    }

    /// Whether the queue has no goal.
    pub fn is_empty(&self) -> bool {
        self.goals.is_empty()
    }

    /// `mGoals[index]` (None past the end; Some(0) for a null entry).
    pub fn goal(&self, index: usize) -> Option<u64> {
        self.goals.get(index).copied()
    }

    /// `ResetTimer()`: the timer stopped.
    pub fn reset_timer(&mut self) {
        self.timer = GoalTimer::default();
    }

    /// `Add` (`index` past the end), `AddFront` (0) or `Insert(index)` of a game goal, owned by the unit.
    pub fn add_goal(&mut self, index: usize, goal: u64) {
        self.insert_owned(index, goal, &mut Goals);
    }

    /// `GetTimeLeft()` (0x205807): the time left on the running timer, 0 when stopped.
    pub fn time_left(&self, now: u32) -> u32 {
        if self.timer.started {
            self.timer.time.wrapping_sub(now).wrapping_add(self.timer.start)
        } else {
            0
        }
    }

    /// `AddTime(inTime)` (0x205821): the timer started now the first time, then lengthened.
    pub fn add_time(&mut self, time: i32, now: u32) {
        if !self.timer.started {
            self.timer.started = true;
            self.timer.start = now;
        }
        self.timer.time = self.timer.time.wrapping_add(time as u32);
    }

    /// `Insert(inIndex, inGoal)` (0x205843): at the index (appended past the end), owned by the unit.
    pub fn insert_owned(&mut self, index: usize, goal: u64, w: &mut dyn GoalWorld) {
        if index < self.goals.len() {
            self.goals.insert(index, goal);
        } else {
            self.goals.push(goal);
        }
        w.set_owner(goal, self.unit);
    }

    /// `PopFront()` / `PopBack()` on an owned/unaliased queue: the goal deleted, then taken off.
    pub fn pop_delete_owned(&mut self, front: bool, w: &mut dyn GoalWorld) {
        let goal = if front { self.goals.first().copied() } else { self.goals.last().copied() };
        let Some(goal) = goal else { return };
        if goal != 0 {
            w.delete(goal);
        }
        if front {
            self.goals.remove(0);
        } else {
            self.goals.pop();
        }
    }
}

/// A unit's goal queues in index order (its `mGoalQueues`' queue pointers; none for another unit).
pub fn unit_queues(unit: u64) -> Vec<*mut EeUnitsGoalQueue> {
    crate::units::rec::with_unit(unit, |u| {
        u.goal_queues().iter().map(|&q| std::ptr::with_exposed_provenance_mut(q)).collect()
    })
    .unwrap_or_default()
}

/// Only borrow the selected queue for the read. All callbacks run after it.
pub fn with_queue<R>(unit: u64, index: usize, f: impl FnOnce(&EeUnitsGoalQueue) -> R) -> Option<R> {
    crate::units::rec::with_unit(unit, |u| u.owned_goal_queue(index).map(f)).flatten()
}

pub fn with_queue_in<R>(
    world: &crate::World,
    unit: u64,
    index: usize,
    f: impl FnOnce(&EeUnitsGoalQueue) -> R,
) -> Option<R> {
    crate::units::rec::unit_in(world, unit)?.owned_goal_queue(index).map(f)
}

pub(super) fn with_queue_for<R>(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    index: usize,
    f: impl FnOnce(&EeUnitsGoalQueue) -> R,
) -> Option<R> {
    match owner {
        Some(owner) => owner.inspect(|world| with_queue_in(world, unit, index, f)),
        None => with_queue(unit, index, f),
    }
}

pub enum TimerUpdate {
    Restart { delay: i32 },
    Extend { delay: i32 },
}

pub fn queue_time_left(world: &crate::World, unit: &crate::world::Unit, index: usize) -> u32 {
    unit.owned_goal_queue(index).map_or(0, |q| q.time_left(game_time(world)))
}

/// Queue edits resolve the current owner on every operation. Ownership and
/// destruction callbacks must run after the queue has been released.
pub(super) enum QueueChange {
    Insert { index: usize, at: usize, goal: u64 },
    Empty(usize),
    Timer { index: usize, update: TimerUpdate },
    Restore(usize, EeUnitsGoalQueue),
}

impl RecordUpdate for QueueChange {
    type Output = Option<u64>;
    fn apply(self, world: &mut crate::World, unit: u64) -> Option<u64> {
        let index = match &self {
            Self::Insert { index, .. } | Self::Empty(index) | Self::Timer { index, .. } | Self::Restore(index, _) => {
                *index
            }
        };
        let now = if matches!(self, Self::Timer { .. }) { game_time(world) } else { 0 };
        let queue = crate::units::rec::unit_mut_in(world, unit)?.owned_goal_queue_mut(index)?;
        match self {
            Self::Insert { at, goal, .. } => queue.goals.insert(at.min(queue.goals.len()), goal),
            Self::Empty(_) => {
                queue.goals.clear();
                queue.timer = GoalTimer::default();
            }
            Self::Timer { update, .. } => match update {
                TimerUpdate::Restart { delay } => {
                    queue.reset_timer();
                    queue.add_time(delay, now);
                }
                TimerUpdate::Extend { delay } => queue.add_time(delay, now),
            },
            Self::Restore(_, loaded) => *queue = loaded,
        }
        Some(queue.unit)
    }
}

pub fn change_timer(unit: u64, index: usize, update: TimerUpdate) -> bool {
    QueueChange::Timer { index, update }.commit(unit).is_some()
}

pub fn change_timer_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    unit: u64,
    index: usize,
    update: TimerUpdate,
) -> bool {
    owner.update(|world| QueueChange::Timer { index, update }.apply(world, unit)).is_some()
}

#[cfg(test)]
pub(super) fn fixture_queue<R>(unit: u64, index: usize, edit: impl FnOnce(&mut EeUnitsGoalQueue) -> R) -> Option<R> {
    crate::units::rec::with_unit_mut(unit, |u| u.owned_goal_queue_mut(index).map(edit)).flatten()
}

/// A copied queue used to follow its push with a separate SetOwner even
/// if cloning removed the queue. Preserve that exceptional zero owner.
#[derive(Clone, Copy)]
enum Insertion {
    At(usize),
    Copied,
}

struct InsertGoal {
    index: usize,
    insertion: Insertion,
    goal: u64,
}

impl RecordUpdate for InsertGoal {
    type Output = Option<(u64, Option<goal_obj::GoalCall>)>;

    fn apply(self, world: &mut crate::World, unit: u64) -> Self::Output {
        let Self { index, insertion, goal } = self;
        let at = match insertion {
            Insertion::At(at) => at,
            Insertion::Copied => usize::MAX,
        };
        let owner = QueueChange::Insert { index, at, goal }.apply(world, unit);
        let owner = match insertion {
            Insertion::At(_) => owner?,
            Insertion::Copied => owner.unwrap_or(0),
        };
        Some((owner, goal_obj::GoalCall::bind_owner(world.goals_mut(), goal, owner)))
    }
}

impl InsertGoal {
    fn run_for_owner(self, world_owner: Option<&dyn crate::world::game_hooks::GameWorld>, unit: u64) -> bool {
        let out = match world_owner {
            Some(owner) => owner.update(|world| self.apply(world, unit)),
            None => self.commit(unit),
        };
        let Some((owner, call)) = out else { return false };
        if let Some(call) = call {
            call.invoke_for_owner(world_owner, (owner, 0));
        }
        true
    }
}

#[cfg(not(test))]
pub(super) fn append_copy(unit: u64, QueueEntry { index, goal }: QueueEntry) {
    InsertGoal { index, insertion: Insertion::Copied, goal }.run_for_owner(None, unit);
}

/// Inserts `goal` at `at` (appending past the end) in `unit`'s goal queue `index` and sets its owner.
#[cfg(not(test))]
pub(crate) fn add_goal(unit: u64, index: usize, at: usize, goal: u64) {
    InsertGoal { index, insertion: Insertion::At(at), goal }.run_for_owner(None, unit);
}

pub fn add_goal_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    unit: u64,
    QueueEntry { index, goal }: QueueEntry,
    at: usize,
) {
    InsertGoal { index, insertion: Insertion::At(at), goal }.run_for_owner(Some(owner), unit);
}

fn game_time(world: &crate::World) -> u32 {
    world.shared.clock.snapshot().map_or(0, |p| p.mGameTime as u32)
}

/// Resizes `u`'s owned goal queues to `new_len` (deleting dropped queues' goals or allocating empty queues).
pub fn resize_unit_goal_queues(u: &mut crate::world::unit::Unit, new_len: usize) {
    let cur = u.goal_queues().len();
    if new_len < cur {
        for _ in new_len..cur {
            if let Some(mut q) = u.pop_owned_goal_queue() {
                q.clear_owned(&mut Goals);
            }
        }
    } else if new_len > cur {
        let unit = u.as_handle();
        for _ in cur..new_len {
            u.push_owned_goal_queue(Box::new(EeUnitsGoalQueue { unit, ..Default::default() }));
        }
    }
}

/// The number of deletions is fixed when the clear begins. Only the first
/// goal is safe to retain across the end of this borrow. Each delete can
/// change the contents of the remaining slots.
pub struct QueueClear {
    index: usize,
    len: usize,
    first: u64,
}

impl QueueClear {
    fn prepare(index: usize, queue: &EeUnitsGoalQueue) -> Self {
        Self { index, len: queue.goals.len(), first: queue.goals.first().copied().unwrap_or(0) }
    }

    fn run_for_owner(self, owner: Option<&dyn crate::world::game_hooks::GameWorld>, unit: u64) {
        let mut clear = ClearPass { index: self.index, initial: Some(self), next: 0 };
        clear.run_for_owner(owner, unit);
    }
}

/// Process consecutive callback-free deletions in one arena visit. Do
/// not keep the queue open across a release: the next slot may change.
struct ClearPass {
    index: usize,
    initial: Option<QueueClear>,
    next: usize,
}

impl RecordUpdate for &mut ClearPass {
    type Output = Option<goal_obj::PendingDelete>;
    fn apply(self, world: &mut crate::World, unit: u64) -> Self::Output {
        let index = self.index;
        let current = world.units().get_by_handle(unit)?.owned_goal_queue(index)?;
        let plan = self.initial.get_or_insert_with(|| QueueClear::prepare(index, current));
        while self.next < plan.len {
            let slot = self.next;
            self.next += 1;
            let goal = if slot == 0 {
                plan.first
            } else {
                let q = world.units().get_by_handle(unit)?.owned_goal_queue(index)?;
                let Some(goal) = q.goal(slot) else { break };
                goal
            };
            if goal == 0 {
                continue;
            }
            if let Some(delete) = goal_obj::PendingDelete::prepare(world, goal) {
                return Some(delete);
            }
        }
        QueueChange::Empty(index).apply(world, unit);
        None
    }
}

impl ClearPass {
    fn run_for_owner(&mut self, owner: Option<&dyn crate::world::game_hooks::GameWorld>, unit: u64) {
        while let Some(delete) = match owner {
            Some(owner) => owner.update(|world| RecordUpdate::apply(&mut *self, world, unit)),
            None => RecordUpdate::commit(&mut *self, unit),
        } {
            delete.finish_for_owner(owner);
        }
    }
}

/// Clears goal queue `index` on `unit` (`Clear()`).
#[cfg(not(test))]
pub(crate) fn clear_queue(unit: u64, index: usize) {
    ClearPass { index, initial: None, next: 0 }.run_for_owner(None, unit);
}

pub fn clear_queue_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, index: usize) {
    ClearPass { index, initial: None, next: 0 }.run_for_owner(Some(owner), unit);
}

/// Pops the front or back goal of goal queue `index` on `unit` (`PopFront()`/`PopBack()`).
#[cfg(not(test))]
pub(crate) fn pop_delete_queue(unit: u64, index: usize, front: bool) {
    pop_delete_unit_queue(unit, index, front, &mut Goals, QueueCheck::Done);
}

enum QueueEnd {
    Front(u64),
    Back(u64),
}

fn pop_delete_unit_queue(
    unit: u64,
    index: usize,
    front: bool,
    w: &mut dyn GoalWorld,
    then: QueueCheck,
) -> Option<Front> {
    let end = with_queue_for(w.world_owner(), unit, index, |q| {
        if front {
            q.goals.first().copied().map(QueueEnd::Front)
        } else {
            q.goals.last().copied().map(QueueEnd::Back)
        }
    })
    .flatten();
    delete_queued_goal(unit, index, end?, w, then)
}

/// Destroy the selected goal before removing its slot. The destructor may
/// change the queue. Resolve it anew, then take the next operation from that
/// same generation before allowing further callbacks.
fn delete_queued_goal(
    unit: u64,
    index: usize,
    end: QueueEnd,
    w: &mut dyn GoalWorld,
    then: QueueCheck,
) -> Option<Front> {
    let (QueueEnd::Front(goal) | QueueEnd::Back(goal)) = end;
    if goal != 0 {
        w.delete(goal);
    }
    QueueVisit { index, remove: Some(end), check: then }.commit_for(w.world_owner(), unit).flatten()
}

/// `GetQueueGoals(index).size()` of a unit, when it has the queue.
pub fn queue_len(unit: u64, index: usize) -> Option<usize> {
    with_queue(unit, index, |q| q.goals.len())
}

/// The queue codec's and update's host: typed `FSFile` writes and reads (the C++ `Write`/`Read` overloads), the
/// goals' own save and load, the unit's refresh; a status of 0 is `kErrorOK`.
pub trait GoalQueueHost {
    fn write_u32(&mut self, value: u32) -> i32;
    fn write_u8(&mut self, value: u8) -> i32;
    fn write_bool(&mut self, value: bool) -> i32;
    fn read_u32(&mut self, value: &mut u32) -> i32;
    fn read_u8(&mut self, value: &mut u8) -> i32;
    fn read_bool(&mut self, value: &mut bool) -> i32;
    /// `theGoal->Save(...)` of the goal object `goal`
    fn save_goal(&mut self, goal: u64) -> i32;
    /// `CreateGoal(kind)` and its `Load`: the status and the goal (deleted by the host on a failure: 0)
    fn load_goal(&mut self, kind: u8, goal: &mut u64) -> i32;
    /// the unit's `RefreshGoals()` and `RefreshActiveGoal()`
    fn refresh(&mut self);
    /// the goal's `mKind` (0 for none/stale)
    fn goal_kind(&mut self, goal: u64) -> u8 {
        goal_obj::goal_kind_at(goal as usize)
    }
}

/// `EEGoalQueueContainer::Save` (0x6059ea): the goal count, each goal's kind (a byte) and its own record, then the
/// timer. The first failing status ends it.
pub fn save(q: &EeUnitsGoalQueue, host: &mut dyn GoalQueueHost) -> i32 {
    let mut result = host.write_u32(q.goals.len() as u32);
    if result != 0 {
        return result;
    }
    for goal in &q.goals {
        if result != 0 {
            return result;
        }
        let kind = if *goal != 0 { host.goal_kind(*goal) } else { 0 };
        result = host.write_u8(kind);
        if result == 0 {
            result = host.save_goal(*goal);
        }
    }
    if result != 0 {
        return result;
    }
    result = host.write_u32(q.timer.start as u32);
    if result != 0 {
        return result;
    }
    result = host.write_u32(q.timer.time as u32);
    if result == 0 {
        result = host.write_bool(q.timer.started);
    }
    result
}

/// `EEGoalQueueContainer::Load` (0x60588b): the queue cleared, the count, each goal's kind and record (a failed
/// kind read skips to the next turn, which ends the loop), then the timer's three fields (each read gets the field's
/// value in).
pub fn load(q: &mut EeUnitsGoalQueue, host: &mut dyn GoalQueueHost, w: &mut dyn GoalWorld) -> i32 {
    q.clear_owned(w);
    let mut count = 0u32;
    let mut result = host.read_u32(&mut count);
    if result != 0 {
        return result;
    }
    for _ in 0..count {
        if result != 0 {
            return result;
        }
        let mut kind = 0u8;
        result = host.read_u8(&mut kind);
        if result != 0 {
            continue;
        }
        let mut goal = 0u64;
        result = host.load_goal(kind, &mut goal);
        if result == 0 {
            q.goals.push(goal);
        }
    }
    if result == 0 {
        let mut timer = q.timer;
        let mut start = timer.start as u32;
        result = host.read_u32(&mut start);
        timer.start = start as u32;
        if result == 0 {
            let mut time = timer.time as u32;
            result = host.read_u32(&mut time);
            timer.time = time as u32;
            if result == 0 {
                result = host.read_bool(&mut timer.started);
            }
        }
        q.timer = timer;
    }
    result
}

/// One clock sample for the entire pass. Re-resolve the unit and inspect
/// newly appended queues after each refresh, without retaining arena references.
#[derive(Default)]
struct QueueTick {
    now: Option<u32>,
    next: usize,
}

impl QueueTick {
    fn scan(&mut self, target: Target<'_>) -> Option<Option<QueueClear>> {
        let unit = target.unit()?;
        let now = *self.now.get_or_insert_with(|| game_time(target.world));
        while let Some(queue) = unit.owned_goal_queue(self.next) {
            let index = self.next;
            self.next += 1;
            if queue.timer.started && !queue.goals.is_empty() {
                let expired = now >= queue.timer.start.wrapping_add(queue.timer.time);
                return Some(expired.then(|| QueueClear::prepare(index, queue)));
            }
        }
        None
    }
}

/// EEGoalQueueContainer::Update (0x605780): clear expired queues, then
/// refresh each running nonempty queue, including those which just expired.
fn update_unit(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    queries: &UnitQueries,
    host: &mut dyn GoalQueueHost,
    w: &mut dyn GoalWorld,
) {
    let mut tick = QueueTick::default();
    while let Some(clear) = match owner {
        Some(owner) => owner.inspect(|world| tick.scan(queries.resolve(world))),
        None => queries.inspect_target(|target| tick.scan(target)),
    } {
        if let Some(clear) = clear {
            w.expire(queries.unit, clear);
        }
        host.refresh();
    }
}

/// The goals' own records in a queue's file (`theGoal->Save(...)`, `CreateGoal(kind)` and its `Load`, `delete
/// theGoal`): goal_obj.rs's bodies over the registered goal host, or a fake in the tests.
pub trait GoalRecords {
    /// `EEUnitGoal::CreateGoal(kind)`: an empty goal (0 for an unknown kind)
    fn create(&mut self, kind: u8) -> u64;
    /// `theGoal->Load(major, minor, file)`
    fn load(&mut self, goal: u64) -> i32;
    /// `theGoal->Save(major, minor, file)`
    fn save(&mut self, goal: u64) -> i32;
    /// `delete theGoal`
    fn delete(&mut self, goal: u64);
}

/// `QueueLoadGoal` (the old EEGoalQueueContainer.cpp): `CreateGoal` and its `Load`, the goal kept on success and
/// deleted otherwise (0 then). An unknown kind (no goal: the original read through NULL) fails the load.
pub fn load_goal_record(records: &mut dyn GoalRecords, kind: u8, goal: &mut u64) -> i32 {
    let made = records.create(kind);
    if made == 0 {
        *goal = 0;
        return ee_base::fs::status::FAILED;
    }
    let result = records.load(made);
    *goal = made;
    if result != ee_base::fs::status::OK {
        records.delete(made);
        *goal = 0;
    }
    result
}

/// The game's goal records over a C++ `FSFile*` and the save's version.
struct FileRecords<'a> {
    owner: Option<&'a dyn crate::world::game_hooks::GameWorld>,
    file: ee_base::fs::CppFile,
    version: (u32, u32),
}

impl FileRecords<'_> {
    fn body(&mut self, op: GoalAction, goal: u64) -> i32 {
        let context = crate::units::rust_goal::EeUnitsGoalContext { file: self.file.0, ..Default::default() };
        let (major, minor) = self.version;
        goal_obj::call_for_owner(self.owner, op, goal, (major as u64, minor as u64), context) as i32
    }
}

impl GoalRecords for FileRecords<'_> {
    fn create(&mut self, kind: u8) -> u64 {
        crate::units::goal_calls::goal_create_for_owner(self.owner, kind)
    }
    fn load(&mut self, goal: u64) -> i32 {
        self.body(GoalAction::Load, goal)
    }
    fn save(&mut self, goal: u64) -> i32 {
        self.body(GoalAction::Save, goal)
    }
    fn delete(&mut self, goal: u64) {
        goal_obj::delete_goal_for_owner(self.owner, goal);
    }
}

/// The codec's host over a C++ `FSFile*` (its virtual `Read`/`Write` overloads through ee_base's file calls; a
/// `bool` is its byte) and the goals' records; the update's refresh is the unit's.
struct FileQueueHost<'a, R: GoalRecords> {
    owner: Option<&'a dyn crate::world::game_hooks::GameWorld>,
    file: ee_base::fs::CppFile,
    records: R,
    unit: u64,
}

impl<R: GoalRecords> GoalQueueHost for FileQueueHost<'_, R> {
    fn write_u32(&mut self, value: u32) -> i32 {
        ee_base::fs::FsWrite::write_u32(&mut self.file, value)
    }
    fn write_u8(&mut self, value: u8) -> i32 {
        self.file.write_u8(value)
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.file.write_u8(u8::from(value))
    }
    fn read_u32(&mut self, value: &mut u32) -> i32 {
        ee_base::fs::FsFile::read_u32(&mut self.file, value)
    }
    fn read_u8(&mut self, value: &mut u8) -> i32 {
        self.file.read_u8(value)
    }
    fn read_bool(&mut self, value: &mut bool) -> i32 {
        let mut byte = u8::from(*value);
        let result = self.file.read_u8(&mut byte);
        *value = byte != 0;
        result
    }
    fn save_goal(&mut self, goal: u64) -> i32 {
        self.records.save(goal)
    }
    fn load_goal(&mut self, kind: u8, goal: &mut u64) -> i32 {
        load_goal_record(&mut self.records, kind, goal)
    }
    fn refresh(&mut self) {
        match self.owner {
            Some(owner) => {
                owner.update(|world| refresh_both_in(world, self.unit));
            }
            None => refresh_both(self.unit),
        }
    }
    fn goal_kind(&mut self, goal: u64) -> u8 {
        match self.owner {
            Some(owner) => owner.inspect(|world| goal_obj::goal_kind_at_in(world, goal as usize)),
            None => goal_obj::goal_kind_at(goal as usize),
        }
    }
}

fn file_host<'a>(
    owner: Option<&'a dyn crate::world::game_hooks::GameWorld>,
    file: ee_base::fs::CppFile,
    version: (u32, u32),
    unit: u64,
) -> FileQueueHost<'a, FileRecords<'a>> {
    FileQueueHost { owner, file: ee_base::fs::CppFile(file.0), records: FileRecords { owner, file, version }, unit }
}

// ---- the container's entry points (file I/O and tick)

/// `EEGoalQueueContainer::Save(major, minor, file)` (`save` over the C++ file): the status.
pub fn ee_units_gq_save_file(q: &EeUnitsGoalQueue, file: *mut std::ffi::c_void, major: u32, minor: u32) -> i32 {
    save(q, &mut file_host(None, ee_base::fs::CppFile(file), (major, minor), q.unit)) as i32
}

pub fn save_queue_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    q: &EeUnitsGoalQueue,
    file: ee_base::fs::CppFile,
    version: (u32, u32),
) -> i32 {
    save(q, &mut file_host(Some(owner), file, version, q.unit)) as i32
}

/// `EEGoalQueueContainer::Load(major, minor, file)` (`load` over the C++ file): the status.
pub fn ee_units_gq_load_file(q: &mut EeUnitsGoalQueue, file: *mut std::ffi::c_void, major: u32, minor: u32) -> i32 {
    let unit = q.unit;
    load(q, &mut file_host(None, ee_base::fs::CppFile(file), (major, minor), unit), &mut Goals) as i32
}

pub fn load_queue_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    q: &mut EeUnitsGoalQueue,
    file: ee_base::fs::CppFile,
    version: (u32, u32),
) -> i32 {
    let unit = q.unit;
    load(q, &mut file_host(Some(owner), file, version, unit), &mut ScopedGoals(Some(owner))) as i32
}

/// The unit's goal queues' per-tick update (`update_unit`, the refresh the unit's `RefreshGoals` and
/// `RefreshActiveGoal`).
#[cfg(not(test))]
pub(super) fn tick(owner: &dyn crate::world::game_hooks::GameWorld, queries: &UnitQueries) {
    update_unit(
        Some(owner),
        queries,
        &mut file_host(Some(owner), ee_base::fs::CppFile(std::ptr::null_mut()), (0, 0), queries.unit),
        &mut ScopedGoals(Some(owner)),
    );
}

// ---- the unit's goal calls (EEComplexUnit's GetQueuedGoal, RefreshGoals, RefreshActiveGoal, SetGoal,
// DropUnsuitedGoals over its queues and its mGoalState and mActiveGoal)

pub(crate) fn auto_waypoint_in(goals: &crate::world::goal::Goals, goal: u64) -> bool {
    goals.get_raw(goal).is_some_and(automatic_location)
}

fn automatic_location(record: &crate::world::Goal) -> bool {
    use crate::world::goal::GoalKind;
    record.kind == crate::units::location::GOAL_LOCATION
        && matches!(&record.state, GoalKind::Location(l) if l.auto_waypoint)
}

enum QueueCheck {
    Done,
    Keep,
    Replace { first: bool },
    Finished,
    CheckSuitability,
    Relink(LinkUpdate),
}

struct Front {
    goal: u64,
    automatic: bool,
    suits: goal_obj::GoalCall,
}

/// Prepare the front and its linked state together, before any callbacks.
/// Only the first replacement clears the active link. A destructor may
/// install a different link while the leading waypoints are removed.
fn prepare_front_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    index: usize,
    check: QueueCheck,
) -> Option<Option<Front>> {
    QueueVisit { index, remove: None, check }.commit_for(owner, unit)
}

struct QueueVisit {
    index: usize,
    remove: Option<QueueEnd>,
    check: QueueCheck,
}

impl RecordUpdate for QueueVisit {
    type Output = Option<Option<Front>>;
    fn apply(self, world: &mut crate::World, unit: u64) -> Self::Output {
        let Self { index, remove, check } = self;
        if let Some(end) = remove {
            if let Some(queue) = world.units_mut().get_by_handle_mut(unit)?.owned_goal_queue_mut(index) {
                match end {
                    QueueEnd::Front(_) if !queue.goals.is_empty() => {
                        queue.goals.remove(0);
                    }
                    QueueEnd::Back(_) => {
                        queue.goals.pop();
                    }
                    QueueEnd::Front(_) => {} // The destructor already emptied the queue.
                }
            }
        }
        if matches!(check, QueueCheck::Done) {
            return Some(None);
        }
        let candidate = |world: &crate::World, goal: u64| {
            let record = world.goals().get_raw(goal);
            Front {
                goal,
                automatic: record.is_some_and(automatic_location),
                suits: goal_obj::GoalCall::from_record(world.goals().service, goal, GoalAction::Suits, record),
            }
        };
        if let QueueCheck::Relink(links) = check {
            let goal = update_links_in(world, unit, links);
            return Some((matches!(links, LinkUpdate::Current) && goal != 0).then(|| candidate(world, goal)));
        }
        let u = crate::units::rec::unit_in(world, unit)?;
        let q = u.owned_goal_queue(index)?;
        let Some(&goal) = q.goals.first() else { return Some(None) };
        if matches!(check, QueueCheck::Keep) {
            let action = crate::world::UnitView::from_world_handle(world, unit).map_or(0, |u| u.command_type());
            let bound = world.goals().service.is_some();
            goal_obj::update_attempts(world.goals_mut(), goal, 0, Some(action), bound);
            return Some(None);
        }
        let mut front = candidate(world, goal);
        if matches!(check, QueueCheck::Finished) {
            // The current link can lag the front of the queue.
            front.automatic = u.complex.mGoalState.is_some_and(|id| auto_waypoint_in(world.goals(), id.to_raw()));
        } else if index == 0 && matches!(check, QueueCheck::Replace { first: true }) {
            crate::units::rec::unit_mut_in(world, unit)?.complex.mActiveGoal = None;
        }
        Some(Some(front))
    }
}

#[derive(Clone, Copy)]
enum LinkUpdate {
    Current,
    Both,
    Install { goal: u64, main: bool },
}

/// The queue and its location goals belong to the same world. Build the
/// two handles before taking the mutable unit, without cloning the queue.
fn update_links_in(world: &mut crate::World, unit: u64, change: LinkUpdate) -> u64 {
    let Some(record) = crate::units::rec::unit_in(world, unit) else { return 0 };
    let queue = record.owned_goal_queue(0).map_or(&[][..], |q| q.goals.as_slice());
    let first = queue.first().copied().unwrap_or(0);
    let active = || queue.iter().copied().find(|&g| !auto_waypoint_in(world.goals(), g)).unwrap_or(0);
    let (current, active) = match change {
        LinkUpdate::Current => (Some(first), None),
        LinkUpdate::Both => (Some(first), Some(active())),
        LinkUpdate::Install { goal, main } => {
            (main.then_some(goal), (main && !auto_waypoint_in(world.goals(), goal)).then_some(goal))
        }
    };
    let u = crate::units::rec::unit_mut_in(world, unit).expect("unit borrowed above");
    if matches!(change, LinkUpdate::Install { .. }) {
        u.complex.mIsFiringHigh = false;
    }
    if let Some(goal) = current {
        u.complex.mGoalState = crate::ids::GoalId::from_raw(goal);
    }
    if let Some(goal) = active {
        u.complex.mActiveGoal = crate::ids::GoalId::from_raw(goal);
    }
    first
}

fn update_links_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    change: LinkUpdate,
) -> Option<Front> {
    prepare_front_for(owner, unit, 0, QueueCheck::Relink(change)).flatten()
}

pub(crate) fn refresh_both_in(world: &mut crate::World, unit: u64) -> u64 {
    update_links_in(world, unit, LinkUpdate::Both)
}

pub(crate) fn refresh_both_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, unit: u64) {
    update_links_for(owner, unit, LinkUpdate::Both);
}

pub(crate) fn refresh_both(unit: u64) {
    refresh_both_for(None, unit);
}

/// `GetQueuedGoal(inIndex)`: the queue's first goal (0: no such queue or none).
pub fn queued_goal(unit: u64, index: usize) -> u64 {
    with_queue(unit, index, |q| q.goals.first().copied().unwrap_or(0)).unwrap_or(0)
}

/// `GetQueuedGoal(inIndex)` in `owner`.
pub fn queued_goal_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, index: usize) -> u64 {
    with_queue_for(Some(owner), unit, index, |q| q.goals.first().copied().unwrap_or(0)).unwrap_or(0)
}

/// `SetGoal(inGoal, inKeepCurrent, inIndex)` (0x1fa2f5): the goal at the queue's front, the front goal kept
/// (restarted at the unit's action) or else dropped with its leading automatic waypoints; on the main queue it is
/// the current goal and, unless an automatic waypoint, the active one.
pub fn set_goal(unit: u64, goal: u64, keep: bool, index: usize, w: &mut dyn GoalWorld) {
    let check = if keep { QueueCheck::Keep } else { QueueCheck::Replace { first: true } };
    let Some(front) = prepare_front_for(w.world_owner(), unit, index, check) else { return };
    if let Some(mut front) = front {
        loop {
            let then = if front.automatic { QueueCheck::Replace { first: false } } else { QueueCheck::Done };
            let Some(next) = delete_queued_goal(unit, index, QueueEnd::Front(front.goal), w, then) else {
                break;
            };
            front = next;
        }
    }
    w.insert_front(unit, QueueEntry { index, goal });
    update_links_for(w.world_owner(), unit, LinkUpdate::Install { goal, main: index == 0 });
}

/// `DropUnsuitedGoals(inIndex)` (0x1fbf66): the queue's front goals that no longer suit the unit deleted, then the
/// current goal and (when any went) the active one refreshed.
pub fn drop_unsuited_goals(unit: u64, index: usize, w: &mut dyn GoalWorld) {
    let Some(mut next) = prepare_front_for(w.world_owner(), unit, index, QueueCheck::CheckSuitability) else { return };
    let mut popped = false;
    while let Some(front) = next {
        if front.suits.invoke_for_owner(w.world_owner(), (unit, 0)) != 0 {
            break;
        }
        // Suits can re-enter the owner. Delete the actual head after it returns.
        next = pop_delete_unit_queue(unit, index, true, w, QueueCheck::CheckSuitability);
        popped = true;
    }
    update_links_for(w.world_owner(), unit, if popped { LinkUpdate::Both } else { LinkUpdate::Current });
}

/// `GetQueuedGoal(inIndex)`.
pub fn ee_units_unit_queued_goal(unit: u64, index: u32) -> u64 {
    queued_goal(unit, index as usize)
}

/// Completes ownership callbacks before the caller refreshes the live links.
#[cfg(not(test))]
pub(crate) fn append_and_set_owner(unit: u64, QueueEntry { index, goal }: QueueEntry) -> bool {
    InsertGoal { index, insertion: Insertion::At(usize::MAX), goal }.run_for_owner(None, unit)
}

pub fn append_and_set_owner_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    unit: u64,
    QueueEntry { index, goal }: QueueEntry,
) -> bool {
    InsertGoal { index, insertion: Insertion::At(usize::MAX), goal }.run_for_owner(Some(owner), unit)
}

/// `QueueGoal(goal, index)` in `owner`.
pub fn unit_queue_goal_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, entry: QueueEntry) {
    if append_and_set_owner_in(owner, unit, entry) {
        owner.update(|world| {
            refresh_both_in(world, unit);
        });
    }
}

/// `QueueGoal(goal, index)` (EEComplexUnit::QueueGoal 0x3d416; player/tech round 10, was EEComputerPlayer.cpp's):
/// the goal appended to queue `index`, its owner the queue's unit, the goals refreshed, then the active goal.
#[cfg(not(test))]
pub fn ee_units_unit_queue_goal(unit: u64, goal: u64, index: u32) {
    if append_and_set_owner(unit, QueueEntry { index: index as usize, goal }) {
        refresh_both(unit);
    }
}

/// `SetGoal(inGoal, inKeepCurrent, inIndex)` in `owner`.
pub fn unit_set_goal_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    unit: u64,
    QueueEntry { index, goal }: QueueEntry,
    keep: bool,
) {
    set_goal(unit, goal, keep, index, &mut ScopedGoals(Some(owner)));
}

/// `SetGoal(inGoal, inKeepCurrent, inIndex)`.
pub fn ee_units_unit_set_goal(unit: u64, goal: u64, keep: bool, index: i32) {
    if index >= 0 {
        set_goal(unit, goal, keep, index as usize, &mut Goals);
    }
}

/// `DropUnsuitedGoals(inIndex)` in `owner`.
pub fn unit_drop_unsuited_goals_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, index: usize) {
    drop_unsuited_goals(unit, index, &mut ScopedGoals(Some(owner)));
}

/// `DropUnsuitedGoals(inIndex)`.
pub fn ee_units_unit_drop_unsuited_goals(unit: u64, index: u32) {
    drop_unsuited_goals(unit, index as usize, &mut Goals);
}

/// `DropFinishedGoals(inStartAll)` (0x1fcb0e): while the current goal is an automatic waypoint, it is deleted off
/// the main queue and the next goal starts when it suits the unit (every next one with `start_all`, else the first
/// that is no automatic waypoint); then the current and active goals refreshed.
pub fn drop_finished_goals(unit: u64, start_all: bool, w: &mut dyn GoalWorld) {
    if let Some(Front { goal: mut front, automatic: true, .. }) =
        prepare_front_for(w.world_owner(), unit, 0, QueueCheck::Finished).flatten()
    {
        while let Some(next) =
            delete_queued_goal(unit, 0, QueueEnd::Front(front), w, QueueCheck::Relink(LinkUpdate::Current))
        {
            let auto = next.automatic;
            front = next.goal;
            if start_all || !auto {
                if next.suits.invoke_for_owner(w.world_owner(), (unit, 0)) != 0 {
                    goal_obj::invoke_for_owner(w.world_owner(), front, GoalAction::Start, (unit, 0));
                }
                if auto {
                    // Suits and Start may replace the queue.
                    let Some(actual) = with_queue_for(w.world_owner(), unit, 0, |q| q.goal(0)).flatten() else { break };
                    front = actual;
                }
            }
            if !auto {
                break;
            }
        }
    }
    refresh_both_for(w.world_owner(), unit);
}

/// `DropFinishedGoals(inStartAll)` in `owner`.
pub fn unit_drop_finished_goals_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, start_all: bool) {
    drop_finished_goals(unit, start_all, &mut ScopedGoals(Some(owner)));
}

/// `DropFinishedGoals(inStartAll)`.
pub fn ee_units_unit_drop_finished_goals(unit: u64, start_all: bool) {
    drop_finished_goals(unit, start_all, &mut Goals);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Goals as numbers: a clone is the goal + 100 (numbered in order), deletes and owners logged.
    #[derive(Default)]
    struct Fake {
        log: Vec<String>,
    }

    impl GoalWorld for Fake {
        fn clone_goal(&mut self, goal: u64) -> u64 {
            self.log.push(format!("clone {goal}"));
            goal + 100
        }
        fn set_owner(&mut self, goal: u64, unit: u64) {
            self.log.push(format!("owner {goal} {unit}"));
        }
        fn delete(&mut self, goal: u64) {
            self.log.push(format!("delete {goal}"));
        }
    }

    #[test]
    fn assigning_an_attack_goal_uses_the_queue_owner_without_changing_its_target() {
        use crate::world::GoalKind;
        let mut world = crate::World::new();
        let (id, unit) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        world.units_mut().get_mut(id).unwrap().push_owned_goal_queue(Box::new(queue(77, &[])));
        let goals = world.goals_mut();
        goals.set_service(|_| panic!("attack ownership must not call a service"));
        let goal = goals.alloc(crate::combat::goal_dispatch::GOAL_ATTACK_UNIT, false, 0).to_raw();
        goals.set_kind_state(
            goal,
            GoalKind::AttackUnit(crate::combat::goal_attack::EeCombatAttackGoal {
                target: 99,
                sidestep: 11,
                ..Default::default()
            }),
        );
        let insert = |index, insertion| InsertGoal { index, insertion, goal };
        let (owner, call) = insert(0, Insertion::Copied).apply(&mut world, unit).unwrap();
        assert_eq!(owner, 77);
        assert!(call.is_none());
        let check = |world: &crate::World, owner| {
            let Some(GoalKind::AttackUnit(a)) = world.goals().kind_state(goal) else { panic!() };
            assert_eq!((a.attacker, a.target, a.sidestep), (owner, 99, 11));
        };
        check(&world, 77);
        assert!(insert(1, Insertion::At(0)).apply(&mut world, unit).is_none());
        check(&world, 77);
        let (owner, _) = insert(1, Insertion::Copied).apply(&mut world, unit).unwrap();
        assert_eq!(owner, 0);
        check(&world, 0);
    }

    #[test]
    fn queue_changes_retain_owner_and_distinguish_timer_reset_from_extension() {
        let mut world = crate::World::new();
        let (id, unit) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        world.units_mut().get_mut(id).unwrap().push_owned_goal_queue(Box::default());
        assert_eq!(QueueChange::Restore(0, queue(7, &[8])).apply(&mut world, unit), Some(7));
        for (at, goal) in [(0, 6), (usize::MAX, 9)] {
            assert_eq!((QueueChange::Insert { index: 0, at, goal }).apply(&mut world, unit), Some(7));
        }
        for (reset, delay, now, remaining) in [(true, 11, 20, 11), (false, 5, 22, 14), (true, 2, 25, 2)] {
            world.shared.clock.update(|p| p.mGameTime = now as i32);
            world.shared.clock.publish();
            let update = if reset { TimerUpdate::Restart { delay } } else { TimerUpdate::Extend { delay } };
            QueueChange::Timer { index: 0, update }.apply(&mut world, unit);
            let current = world.units().get(id).unwrap().owned_goal_queue(0).unwrap();
            assert_eq!(current.time_left(now), remaining);
            let owner = world.units().get(id).unwrap();
            assert_eq!(queue_time_left(&world, owner, 0), remaining);
            assert_eq!(queue_time_left(&world, owner, 1), 0);
            assert_eq!(current.goals, [6, 8, 9]);
        }
        assert_eq!(QueueChange::Empty(1).apply(&mut world, unit), None);
        assert_eq!(QueueChange::Empty(0).apply(&mut world, unit), Some(7));
        assert_eq!(world.units().get(id).unwrap().owned_goal_queue(0), Some(&queue(7, &[])));
    }

    fn queue(unit: u64, goals: &[u64]) -> EeUnitsGoalQueue {
        EeUnitsGoalQueue { unit, goals: goals.to_vec(), timer: GoalTimer::default() }
    }

    #[test]
    fn the_copy_clears_then_clones_last_to_first() {
        let mut w = Fake::default();
        let mut q = queue(1, &[5]);
        let mut other = queue(7, &[2, 3]);
        other.timer = GoalTimer { start: 10, time: 20, started: true };
        q.assign_from(&other, &mut w);
        assert_eq!(w.log, ["delete 5", "clone 3", "owner 103 7", "clone 2", "owner 102 7"]);
        assert_eq!(q.goals, [102, 103]);
        assert_eq!((q.unit, q.timer), (7, other.timer));
    }

    #[test]
    fn the_timer_starts_once_and_counts_down() {
        let mut q = queue(1, &[]);
        assert_eq!(q.time_left(50), 0);
        q.add_time(60000, 1000);
        q.add_time(5, 2000);
        assert_eq!(q.timer, GoalTimer { start: 1000, time: 60005, started: true });
        assert_eq!(q.time_left(31000), 30005);
    }

    #[test]
    fn inserts_own_and_pops_delete() {
        let mut w = Fake::default();
        let mut q = queue(4, &[1, 2]);
        q.insert_owned(1, 9, &mut w);
        q.insert_owned(10, 8, &mut w);
        assert_eq!(q.goals, [1, 9, 2, 8]);
        q.pop_delete_owned(true, &mut w);
        q.pop_delete_owned(false, &mut w);
        assert_eq!(q.goals, [9, 2]);
        assert_eq!(w.log, ["owner 9 4", "owner 8 4", "delete 1", "delete 8"]);
        q.clear_owned(&mut w);
        assert!(q.goals.is_empty() && !q.timer.started);
    }

    #[test]
    fn the_reads_and_the_timer() {
        let mut q = queue(3, &[2, 0, 1]);
        assert_eq!((q.len(), q.is_empty(), q.goal(1), q.goal(2), q.goal(9)), (3, false, Some(0), Some(1), None));
        q.add_time(5, 100);
        assert_eq!(q.timer, GoalTimer { start: 100, time: 5, started: true });
        assert_eq!(q.time_left(102), 3);
        q.reset_timer();
        // The runtime entry points use the zero clock until physics is installed.
        let world = crate::World::new();
        q.add_time(5, game_time(&world));
        assert_eq!(q.timer, GoalTimer { start: 0, time: 5, started: true });
        assert_eq!(q.time_left(game_time(&world)), 5);
        q.reset_timer();
        assert_eq!(q.timer, GoalTimer::default());
        assert!(queue(3, &[]).is_empty());
    }

    /// A file of words and the goals' records as their kinds.
    #[derive(Default)]
    struct File {
        words: Vec<u32>,
        at: usize,
        append_on_refresh: Option<u64>,
        refreshes: usize,
    }

    impl GoalQueueHost for File {
        fn write_u32(&mut self, value: u32) -> i32 {
            self.words.push(value);
            0
        }
        fn write_u8(&mut self, value: u8) -> i32 {
            self.words.push(u32::from(value));
            0
        }
        fn write_bool(&mut self, value: bool) -> i32 {
            self.words.push(u32::from(value));
            0
        }
        fn read_u32(&mut self, value: &mut u32) -> i32 {
            *value = self.words[self.at];
            self.at += 1;
            0
        }
        fn read_u8(&mut self, value: &mut u8) -> i32 {
            *value = self.words[self.at] as u8;
            self.at += 1;
            0
        }
        fn read_bool(&mut self, value: &mut bool) -> i32 {
            *value = self.words[self.at] != 0;
            self.at += 1;
            0
        }
        fn save_goal(&mut self, goal: u64) -> i32 {
            self.words.push((goal as u32).wrapping_add(0x5000));
            0
        }
        fn load_goal(&mut self, kind: u8, goal: &mut u64) -> i32 {
            let record = self.words[self.at];
            self.at += 1;
            *goal = u64::from(record.wrapping_sub(0x5000)) + u64::from(kind) * 1000;
            0
        }
        fn refresh(&mut self) {
            self.refreshes += 1;
            if let Some(unit) = self.append_on_refresh.take() {
                crate::units::rec::with_unit_mut(unit, |u| {
                    let mut q = queue(unit, &[42]);
                    q.add_time(1, 0);
                    u.push_owned_goal_queue(Box::new(q));
                })
                .unwrap();
            }
        }
    }

    #[test]
    fn tick_rechecks_later_queues_after_a_refresh_resizes_them() {
        let unit = crate::world::game_hooks::with_world_mut(|w| {
            let (_, handle) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
            let u = w.units_mut().get_by_handle_mut(handle).unwrap();
            u.push_owned_goal_queue(Box::new(queue(handle, &[99])));
            let mut q = queue(handle, &[41]);
            q.add_time(100, 0);
            u.push_owned_goal_queue(Box::new(q));
            handle
        });
        let mut file = File { append_on_refresh: Some(unit), ..Default::default() };
        let mut fake = Fake::default();
        let clock = crate::world::game_hooks::with_world(|w| w.shared.clock.clone());
        let old = clock.saved();
        let running = clock.snapshot().is_some();
        clock.update(|p| p.mGameTime = 2);
        clock.publish();
        update_unit(None, &UnitQueries { unit, class: 0 }, &mut file, &mut fake);
        if !running {
            clock.retire();
        }
        clock.update(|p| *p = old);
        assert_eq!(file.refreshes, 2);
        assert_eq!(fake.log, ["delete 42"]);
        assert_eq!(queue_len(unit, 2), Some(0));
        crate::world::game_hooks::with_world_mut(|w| w.units_mut().remove_by_handle(unit)).unwrap();
    }

    #[test]
    fn a_clear_pass_releases_before_callbacks_then_reads_the_replaced_slot() {
        let mut world = crate::World::new();
        let (id, unit) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let goals = world.goals_mut();
        goals.set_service(|_| 0);
        let [first, removed, replacement, appended] =
            std::array::from_fn(|_| goals.alloc(crate::units::location::GOAL_LOCATION, false, 0).to_raw());
        let combat = goals.alloc(crate::combat::goal_dispatch::GOAL_ATTACK_UNIT, false, 0).to_raw();
        let mut list = queue(unit, &[first, combat, removed]);
        list.add_time(80, 3);
        world.units_mut().get_mut(id).unwrap().push_owned_goal_queue(Box::new(list));
        let mut clear = ClearPass { index: 0, initial: None, next: 0 };
        let pending = clear.apply(&mut world, unit);
        assert!(pending.is_some());
        assert_eq!(clear.next, 2);
        assert!(world.goals().get_raw(first).is_none());
        assert!(world.goals().get_raw(combat).is_some());
        // Model a destructor replacing slot 2 and appending a fourth goal.
        let q = world.units_mut().get_mut(id).unwrap().owned_goal_queue_mut(0).unwrap();
        q.goals[2] = replacement;
        q.goals.push(appended);
        world.goals_mut().remove_raw(combat);
        assert!(clear.apply(&mut world, unit).is_none());
        assert!(world.goals().get_raw(removed).is_some());
        assert!(world.goals().get_raw(replacement).is_none());
        assert!(world.goals().get_raw(appended).is_some());
        assert_eq!(world.units().get(id).unwrap().owned_goal_queue(0), Some(&queue(unit, &[])));
    }

    #[test]
    fn expired_queue_rereads_replaced_goals_but_keeps_its_initial_length() {
        struct Reentrant {
            unit: u64,
            deleted: Vec<u64>,
        }
        impl GoalWorld for Reentrant {
            fn clone_goal(&mut self, _: u64) -> u64 {
                unreachable!()
            }
            fn set_owner(&mut self, _: u64, _: u64) {
                unreachable!()
            }
            fn delete(&mut self, goal: u64) {
                self.deleted.push(goal);
                if goal == 10 {
                    fixture_queue(self.unit, 0, |q| {
                        q.goals[1] = 30;
                        q.goals.push(40);
                    })
                    .unwrap();
                }
            }
        }
        let unit = crate::world::game_hooks::with_world_mut(|world| {
            let (_, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
            let mut q = queue(handle, &[10, 20]);
            q.add_time(0, 0);
            world.units_mut().get_by_handle_mut(handle).unwrap().push_owned_goal_queue(Box::new(q));
            handle
        });
        let mut host = Reentrant { unit, deleted: Vec::new() };
        let mut file = File::default();
        update_unit(None, &UnitQueries { unit, class: 0 }, &mut file, &mut host);
        assert_eq!(host.deleted, [10, 30]);
        assert_eq!(file.refreshes, 1);
        let removed = crate::world::game_hooks::with_world_mut(|w| w.units_mut().remove_by_handle(unit)).unwrap();
        assert_eq!(removed.unit.owned_goal_queue(0), Some(&queue(unit, &[])));
    }

    #[test]
    fn replacement_rechecks_the_queue_after_each_delete() {
        use crate::units::location::{EeUnitsLocationGoal, GOAL_LOCATION};
        let (unit, auto, old, replacement) = crate::world::game_hooks::with_world_mut(|w| {
            let (_, unit) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
            let auto = w.goals_mut().alloc(GOAL_LOCATION, false, 0);
            w.goals_mut().get_mut(auto).unwrap().state = crate::world::goal::GoalKind::Location(EeUnitsLocationGoal {
                auto_waypoint: true,
                ..Default::default()
            });
            let old = w.goals_mut().alloc(GOAL_LOCATION, false, 0);
            let replacement = w.goals_mut().alloc(GOAL_LOCATION, false, 0);
            let u = w.units_mut().get_by_handle_mut(unit).unwrap();
            u.push_owned_goal_queue(Box::new(queue(unit, &[auto.to_raw(), old.to_raw()])));
            u.complex.mGoalState = Some(old);
            u.complex.mActiveGoal = Some(old);
            (unit, auto.to_raw(), old.to_raw(), replacement.to_raw())
        });
        // The linked goal is ordinary even though the front is automatic.
        let mut fake = Fake::default();
        drop_finished_goals(unit, false, &mut fake);
        assert!(fake.log.is_empty());
        struct Reentrant {
            unit: u64,
            deleted: Vec<u64>,
        }
        impl GoalWorld for Reentrant {
            fn clone_goal(&mut self, _: u64) -> u64 {
                unreachable!()
            }
            fn set_owner(&mut self, _: u64, unit: u64) {
                assert_eq!(unit, self.unit);
            }
            fn delete(&mut self, goal: u64) {
                assert!(crate::units::rec::with_unit(self.unit, |u| u.complex.mActiveGoal.is_none()).unwrap());
                self.deleted.push(goal);
                fixture_queue(self.unit, 0, |q| {
                    assert_eq!(q.goal(0), Some(goal));
                    if self.deleted.len() == 1 {
                        q.goals.insert(1, 0);
                    }
                })
                .unwrap();
            }
        }
        let mut host = Reentrant { unit, deleted: Vec::new() };
        set_goal(unit, replacement, false, 0, &mut host);
        assert_eq!(host.deleted, [auto]);
        crate::world::game_hooks::with_world_mut(|w| {
            let u = w.units_mut().remove_by_handle(unit).unwrap().unit;
            assert_eq!(u.owned_goal_queue(0).unwrap().goals, [replacement, old]);
            assert_eq!(u.complex.mActiveGoal.map(crate::ids::GoalId::to_raw), Some(replacement));
            for goal in [auto, old, replacement] {
                w.goals_mut().remove_raw(goal);
            }
        });
    }

    #[test]
    fn deletion_can_clear_the_queue_before_the_outer_pop() {
        struct ClearOnDelete(u64);
        impl GoalWorld for ClearOnDelete {
            fn clone_goal(&mut self, _: u64) -> u64 {
                unreachable!()
            }
            fn set_owner(&mut self, _: u64, _: u64) {
                unreachable!()
            }
            fn delete(&mut self, goal: u64) {
                assert_eq!(goal, crate::ids::GoalId::from_parts(17, 1).to_raw());
                fixture_queue(self.0, 0, |q| q.goals.clear()).unwrap();
            }
        }
        let unit = crate::world::game_hooks::with_world_mut(|w| {
            let (_, handle) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
            let u = w.units_mut().get_by_handle_mut(handle).unwrap();
            let first = crate::ids::GoalId::from_parts(17, 1);
            u.push_owned_goal_queue(Box::new(queue(handle, &[first.to_raw(), 18])));
            u.complex.mGoalState = Some(first);
            handle
        });
        let next =
            pop_delete_unit_queue(unit, 0, true, &mut ClearOnDelete(unit), QueueCheck::Relink(LinkUpdate::Current));
        assert!(next.is_none());
        let removed = crate::world::game_hooks::with_world_mut(|w| w.units_mut().remove_by_handle(unit)).unwrap().unit;
        assert!(removed.owned_goal_queue(0).unwrap().goals.is_empty());
        assert_eq!(removed.complex.mGoalState, None);
    }

    #[test]
    fn refresh_links_skips_only_leading_automatic_locations() {
        use crate::units::location::{EeUnitsLocationGoal, GOAL_LOCATION};
        let mut world = crate::World::new();
        let (_, unit) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let auto = world.goals_mut().alloc(GOAL_LOCATION, false, 0);
        world.goals_mut().get_mut(auto).unwrap().state =
            crate::world::goal::GoalKind::Location(EeUnitsLocationGoal { auto_waypoint: true, ..Default::default() });
        let normal = world.goals_mut().alloc(GOAL_LOCATION, false, 0);
        let u = world.units_mut().get_by_handle_mut(unit).unwrap();
        u.push_owned_goal_queue(Box::new(queue(unit, &[auto.to_raw(), normal.to_raw()])));
        assert_eq!(update_links_in(&mut world, unit, LinkUpdate::Both), auto.to_raw());
        let u = world.units_mut().get_by_handle_mut(unit).unwrap();
        assert_eq!(u.complex.mGoalState, Some(auto));
        assert_eq!(u.complex.mActiveGoal, Some(normal));
        u.complex.mIsFiringHigh = true;
        u.owned_goal_queue_mut(0).unwrap().goals.clear();
        update_links_in(&mut world, unit, LinkUpdate::Install { goal: auto.to_raw(), main: true });
        let u = world.units().get_by_handle(unit).unwrap();
        assert_eq!(u.complex.mActiveGoal, Some(normal));
        assert!(!u.complex.mIsFiringHigh);
        update_links_in(&mut world, unit, LinkUpdate::Both);
        let u = world.units().get_by_handle(unit).unwrap();
        assert_eq!((u.complex.mGoalState, u.complex.mActiveGoal), (None, None));
    }

    /// Goal records as numbers: a made goal is the kind + 500, a load fails for an odd kind, every call logged.
    #[derive(Default)]
    struct Records {
        log: Vec<String>,
    }

    impl GoalRecords for Records {
        fn create(&mut self, kind: u8) -> u64 {
            self.log.push(format!("create {kind}"));
            if kind == 0xff {
                0
            } else {
                u64::from(kind) + 500
            }
        }
        fn load(&mut self, goal: u64) -> i32 {
            self.log.push(format!("load {goal}"));
            if goal % 2 == 1 {
                0x12
            } else {
                0
            }
        }
        fn save(&mut self, goal: u64) -> i32 {
            self.log.push(format!("save {goal}"));
            0
        }
        fn delete(&mut self, goal: u64) {
            self.log.push(format!("delete {goal}"));
        }
    }

    #[test]
    fn a_goal_record_is_kept_on_a_good_load_and_deleted_on_a_failed_one() {
        let mut r = Records::default();
        let mut goal = 7;
        assert_eq!(load_goal_record(&mut r, 4, &mut goal), 0);
        assert_eq!(goal, 504);
        assert_eq!(load_goal_record(&mut r, 3, &mut goal), 0x12);
        assert_eq!(goal, 0);
        assert_eq!(load_goal_record(&mut r, 0xff, &mut goal), ee_base::fs::status::FAILED);
        assert_eq!(goal, 0);
        assert_eq!(r.log, ["create 4", "load 504", "create 3", "load 503", "delete 503", "create 255"]);
    }

    #[test]
    fn the_record_round_trips() {
        let made = |kind| goal_obj::goal_new(kind, false);
        let mut goals = [made(9), made(1)];
        let mut q = queue(1, &goals);
        q.timer = GoalTimer { start: 3, time: 4, started: true };
        let mut f = File::default();
        assert_eq!(save(&q, &mut f), 0);
        let g = |i: usize| (goals[i] as u32).wrapping_add(0x5000);
        assert_eq!(f.words, [2, 9, g(0), 1, g(1), 3, 4, 1]);
        let mut back = queue(1, &[]);
        let mut w = Fake::default();
        assert_eq!(load(&mut back, &mut f, &mut w), 0);
        assert_eq!(back.goals, [u64::from(goals[0] as u32) + 9000, u64::from(goals[1] as u32) + 1000]);
        assert_eq!(back.timer, q.timer);
        for goal in goals.iter_mut() {
            // SAFETY: the goals made above
            goal_obj::dealloc(*goal);
        }
    }
}
