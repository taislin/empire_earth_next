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

use crate::units::goal_obj;
use crate::units::rust_goal::{EE_UNITS_GOAL_SET_OWNER, EE_UNITS_GOAL_START, EE_UNITS_GOAL_SUITS};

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

/// The goal world the queue calls (goal_obj.rs; a fake in the tests).
pub trait GoalWorld {
    /// `inGoal->Clone()`: the copy's handle
    fn clone_goal(&mut self, goal: u64) -> u64;
    /// `inGoal->SetOwner(inUnit)`
    fn set_owner(&mut self, goal: u64, unit: u64);
    /// `delete inGoal`
    fn delete(&mut self, goal: u64);
}

/// The game's goals.
pub struct Goals;

impl GoalWorld for Goals {
    fn clone_goal(&mut self, goal: u64) -> u64 {
        goal_obj::clone_goal(goal)
    }
    fn set_owner(&mut self, goal: u64, unit: u64) {
        goal_obj::invoke(goal, EE_UNITS_GOAL_SET_OWNER, (unit, 0));
    }
    fn delete(&mut self, goal: u64) {
        goal_obj::delete_goal(goal);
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

    /// `GetTimeLeft()` at the game time.
    pub fn time_left_now(&self) -> u32 {
        self.time_left(game_time_now())
    }

    /// `AddTime(inTime)` at the game time.
    pub fn add_time_now(&mut self, time: i32) {
        self.add_time(time, game_time_now());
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

/// Runs `f` on `unit`'s owned goal queue `index` inside a short `with_world_mut` borrow.
/// Callers must NOT call host callbacks or re-enter `with_world` inside `f`.
pub fn with_queue<R>(unit: u64, index: usize, f: impl FnOnce(&mut EeUnitsGoalQueue) -> R) -> Option<R> {
    crate::units::rec::with_unit_mut(unit, |u| u.owned_goal_queue_mut(index).map(f)).flatten()
}

/// Inserts `goal` at `at` (appending past the end) in `unit`'s goal queue `index` and sets its owner.
#[cfg(not(test))]
pub(crate) fn add_goal(unit: u64, index: usize, at: usize, goal: u64) {
    let Some(owner) = with_queue(unit, index, |q| {
        if at < q.goals.len() {
            q.goals.insert(at, goal);
        } else {
            q.goals.push(goal);
        }
        q.unit
    }) else {
        return;
    };
    Goals.set_owner(goal, owner);
}

/// The current game time (`gPhysics->mGameTime`; 0 without a world), read outside `with_queue`.
pub fn game_time_now() -> u32 {
    goal_obj::game_time()
}

/// Clears and drops every owned goal queue on `u` (deleting its goals first).
pub fn clear_unit_goal_queues(u: &mut crate::world::unit::Unit) {
    for mut q in u.drain_owned_goal_queues() {
        q.clear_owned(&mut Goals);
    }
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

fn clear_unit_queue(unit: u64, index: usize, w: &mut dyn GoalWorld) {
    let Some(n) = with_queue(unit, index, |q| q.goals.len()) else { return };
    for i in 0..n {
        let goal = with_queue(unit, index, |q| q.goals.get(i).copied().unwrap_or(0)).unwrap_or(0);
        if goal != 0 {
            w.delete(goal);
        }
    }
    with_queue(unit, index, |q| {
        q.goals.clear();
        q.timer = GoalTimer::default();
    });
}

/// Clears goal queue `index` on `unit` (`Clear()`).
#[cfg(not(test))]
pub(crate) fn clear_queue(unit: u64, index: usize) {
    clear_unit_queue(unit, index, &mut Goals);
}

/// Pops the front or back goal of goal queue `index` on `unit` (`PopFront()`/`PopBack()`).
#[cfg(not(test))]
pub(crate) fn pop_delete_queue(unit: u64, index: usize, front: bool) {
    pop_delete_unit_queue(unit, index, front, &mut Goals);
}

fn pop_delete_unit_queue(unit: u64, index: usize, front: bool, w: &mut dyn GoalWorld) {
    let goal =
        with_queue(unit, index, |q| if front { q.goals.first().copied() } else { q.goals.last().copied() }).flatten();
    let Some(goal) = goal else { return };
    if goal != 0 {
        w.delete(goal);
    }
    with_queue(unit, index, |q| {
        if front {
            q.goals.remove(0);
        } else {
            q.goals.pop();
        }
    });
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
        let kind = if *goal != 0 { goal_obj::goal_kind_at(*goal as usize) } else { 0 };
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

/// Scan inactive queues without reacquiring the world at every index. Only
/// the current index and timer survive a refresh, which can resize the queues.
fn next_running_queue(unit: &crate::world::Unit, mut index: usize) -> Option<(usize, GoalTimer)> {
    while let Some(queue) = unit.owned_goal_queue(index) {
        if queue.timer.started && !queue.goals.is_empty() {
            return Some((index, queue.timer));
        }
        index += 1;
    }
    None
}

/// The unit's goal queues' per-tick update (the classes' `Update`'s goal-queue part, `EEGoalQueueContainer::Update`
/// 0x605780 inlined): every started, non-empty queue in index order expires (cleared, its timer stopped) when the
/// game time reaches its start plus its time (wrapping `unsigned long`s), then the unit's goals are refreshed. The
/// queues are read again for each index (the refresh may change them).
pub fn update_unit(unit: u64, now: u32, host: &mut dyn GoalQueueHost, w: &mut dyn GoalWorld) {
    let mut index = 0usize;
    while let Some((current, timer)) = crate::units::rec::with_unit(unit, |u| next_running_queue(u, index)).flatten() {
        index = current + 1;
        if now >= timer.start.wrapping_add(timer.time) {
            clear_unit_queue(unit, current, w);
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
struct FileRecords {
    file: *mut std::ffi::c_void,
    major: u32,
    minor: u32,
}

impl FileRecords {
    fn body(&mut self, op: i32, goal: u64) -> i32 {
        let context = crate::units::rust_goal::EeUnitsGoalContext { file: self.file, ..Default::default() };
        goal_obj::call_in(op, goal, self.major as u64, self.minor as u64, context) as i32
    }
}

impl GoalRecords for FileRecords {
    fn create(&mut self, kind: u8) -> u64 {
        crate::units::goal_calls::ee_units_goal_create(kind)
    }
    fn load(&mut self, goal: u64) -> i32 {
        self.body(crate::units::rust_goal::EE_UNITS_GOAL_LOAD, goal)
    }
    fn save(&mut self, goal: u64) -> i32 {
        self.body(crate::units::rust_goal::EE_UNITS_GOAL_SAVE, goal)
    }
    fn delete(&mut self, goal: u64) {
        goal_obj::delete_goal(goal);
    }
}

/// The codec's host over a C++ `FSFile*` (its virtual `Read`/`Write` overloads through ee_base's file calls; a
/// `bool` is its byte) and the goals' records; the update's refresh is the unit's.
struct FileQueueHost<R: GoalRecords> {
    file: ee_base::fs::CppFile,
    records: R,
    unit: u64,
}

impl<R: GoalRecords> GoalQueueHost for FileQueueHost<R> {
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
        refresh_both(self.unit);
    }
}

fn file_host(file: *mut std::ffi::c_void, major: u32, minor: u32, unit: u64) -> FileQueueHost<FileRecords> {
    FileQueueHost { file: ee_base::fs::CppFile(file), records: FileRecords { file, major, minor }, unit }
}

// ---- the container's entry points (file I/O and tick)

/// `EEGoalQueueContainer::Save(major, minor, file)` (`save` over the C++ file): the status.
pub fn ee_units_gq_save_file(q: &EeUnitsGoalQueue, file: *mut std::ffi::c_void, major: u32, minor: u32) -> i32 {
    save(q, &mut file_host(file, major, minor, q.unit)) as i32
}

/// `EEGoalQueueContainer::Load(major, minor, file)` (`load` over the C++ file): the status.
pub fn ee_units_gq_load_file(q: &mut EeUnitsGoalQueue, file: *mut std::ffi::c_void, major: u32, minor: u32) -> i32 {
    let unit = q.unit;
    load(q, &mut file_host(file, major, minor, unit), &mut Goals) as i32
}

/// The unit's goal queues' per-tick update (`update_unit`, the refresh the unit's `RefreshGoals` and
/// `RefreshActiveGoal`).
pub fn ee_units_goal_queues_tick(unit: u64) {
    update_unit(unit, game_time_now(), &mut file_host(std::ptr::null_mut(), 0, 0, unit), &mut Goals);
}

// ---- the unit's goal calls (EEComplexUnit's GetQueuedGoal, RefreshGoals, RefreshActiveGoal, SetGoal,
// DropUnsuitedGoals over its queues and its mGoalState and mActiveGoal)

pub(super) fn auto_waypoint_in(goals: &crate::world::goal::Goals, goal: u64) -> bool {
    use crate::world::goal::GoalKind;
    goals.get_raw(goal).is_some_and(|record| {
        record.kind == crate::units::location::GOAL_LOCATION
            && matches!(&record.state, GoalKind::Location(l) if l.auto_waypoint)
    })
}

fn is_auto_waypoint(goal: u64) -> bool {
    goal != 0 && goal_obj::with_goals(|goals| auto_waypoint_in(goals, goal))
}

#[derive(Clone, Copy)]
enum LinkUpdate {
    Current,
    Active,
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
        LinkUpdate::Active => (None, Some(active())),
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

fn update_links(unit: u64, change: LinkUpdate) -> u64 {
    crate::world::game_hooks::with_world_mut(|world| update_links_in(world, unit, change))
}

pub(super) fn refresh_both(unit: u64) {
    update_links(unit, LinkUpdate::Both);
}

/// `GetQueuedGoal(inIndex)`: the queue's first goal (0: no such queue or none).
pub fn queued_goal(unit: u64, index: usize) -> u64 {
    with_queue(unit, index, |q| q.goals.first().copied().unwrap_or(0)).unwrap_or(0)
}

/// `RefreshGoals()`: the current goal is the main queue's first; it.
pub fn refresh_goals(unit: u64) -> u64 {
    update_links(unit, LinkUpdate::Current)
}

/// `RefreshActiveGoal()`: the active goal is the main queue's first goal that is no automatic waypoint.
pub fn refresh_active_goal(unit: u64) {
    update_links(unit, LinkUpdate::Active);
}

/// `SetGoal(inGoal, inKeepCurrent, inIndex)` (0x1fa2f5): the goal at the queue's front, the front goal kept
/// (restarted at the unit's action) or else dropped with its leading automatic waypoints; on the main queue it is
/// the current goal and, unless an automatic waypoint, the active one.
pub fn set_goal(unit: u64, goal: u64, keep: bool, index: usize, w: &mut dyn GoalWorld) {
    let Some(front) = with_queue(unit, index, |q| q.goals.first().copied()) else { return };
    if let Some(front) = front {
        if keep {
            let action =
                goal_obj::with_world_read(|t| crate::units::rec::unit_view(t, unit).map_or(0, |u| u.command_type()));
            goal_obj::set_path_attempts(front, 0, Some(action), None);
        } else {
            if index < 1 {
                crate::units::rec::with_unit_mut(unit, |u| u.complex.mActiveGoal = None);
            }
            while is_auto_waypoint(queued_goal(unit, index)) {
                pop_delete_unit_queue(unit, index, true, w);
            }
            if with_queue(unit, index, |q| !q.goals.is_empty()).unwrap_or(false) {
                pop_delete_unit_queue(unit, index, true, w);
            }
        }
    }
    if let Some(owner) = with_queue(unit, index, |q| {
        q.goals.insert(0, goal);
        q.unit
    }) {
        w.set_owner(goal, owner);
    }
    update_links(unit, LinkUpdate::Install { goal, main: index == 0 });
}

/// `DropUnsuitedGoals(inIndex)` (0x1fbf66): the queue's front goals that no longer suit the unit deleted, then the
/// current goal and (when any went) the active one refreshed.
pub fn drop_unsuited_goals(unit: u64, index: usize, w: &mut dyn GoalWorld) {
    if with_queue(unit, index, |_| ()).is_none() {
        return;
    }
    let mut popped = false;
    while let Some(front) = with_queue(unit, index, |q| q.goals.first().copied()).flatten() {
        if goal_obj::invoke(front, crate::units::rust_goal::EE_UNITS_GOAL_SUITS, (unit, 0)) != 0 {
            break;
        }
        pop_delete_unit_queue(unit, index, true, w);
        popped = true;
    }
    update_links(unit, if popped { LinkUpdate::Both } else { LinkUpdate::Current });
}

/// `GetQueuedGoal(inIndex)`.
pub fn ee_units_unit_queued_goal(unit: u64, index: u32) -> u64 {
    queued_goal(unit, index as usize)
}

/// `RefreshGoals()`: the new current goal.
pub fn ee_units_unit_refresh_goals(unit: u64) -> u64 {
    refresh_goals(unit)
}

/// `RefreshActiveGoal()`.
pub fn ee_units_unit_refresh_active_goal(unit: u64) {
    refresh_active_goal(unit);
}

/// `QueueGoal(goal, index)` (EEComplexUnit::QueueGoal 0x3d416; player/tech round 10, was EEComputerPlayer.cpp's):
/// the goal appended to queue `index`, its owner the queue's unit, the goals refreshed, then the active goal.
#[cfg(not(test))]
pub fn ee_units_unit_queue_goal(unit: u64, goal: u64, index: u32) {
    let Some(owner) = with_queue(unit, index as usize, |q| {
        q.goals.push(goal);
        q.unit
    }) else {
        return;
    };
    goal_obj::invoke(goal, crate::units::rust_goal::EE_UNITS_GOAL_SET_OWNER, (owner, 0));
    refresh_both(unit);
}

/// `SetGoal(inGoal, inKeepCurrent, inIndex)`.
pub fn ee_units_unit_set_goal(unit: u64, goal: u64, keep: bool, index: i32) {
    if index >= 0 {
        set_goal(unit, goal, keep, index as usize, &mut Goals);
    }
}

/// `DropUnsuitedGoals(inIndex)`.
pub fn ee_units_unit_drop_unsuited_goals(unit: u64, index: u32) {
    drop_unsuited_goals(unit, index as usize, &mut Goals);
}

/// `DropFinishedGoals(inStartAll)` (0x1fcb0e): while the current goal is an automatic waypoint, it is deleted off
/// the main queue and the next goal starts when it suits the unit (every next one with `start_all`, else the first
/// that is no automatic waypoint); then the current and active goals refreshed.
pub fn drop_finished_goals(unit: u64, start_all: bool, w: &mut dyn GoalWorld) {
    let current =
        crate::units::rec::with_unit(unit, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw)).unwrap_or(0);
    if is_auto_waypoint(current) && with_queue(unit, 0, |_| ()).is_some() {
        loop {
            pop_delete_unit_queue(unit, 0, true, w);
            let next = refresh_goals(unit);
            if next == 0 {
                break;
            }
            let auto = is_auto_waypoint(next);
            if start_all || !auto {
                let suits = goal_obj::invoke(next, EE_UNITS_GOAL_SUITS, (unit, 0));
                if suits != 0 {
                    goal_obj::invoke(next, EE_UNITS_GOAL_START, (unit, 0));
                }
            }
            if !auto {
                break;
            }
        }
    }
    refresh_both(unit);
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
        q.add_time_now(5);
        assert_eq!(q.timer, GoalTimer { start: 0, time: 5, started: true });
        assert_eq!(q.time_left_now(), 5);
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
        update_unit(unit, 2, &mut file, &mut fake);
        assert_eq!(file.refreshes, 2);
        assert_eq!(fake.log, ["delete 42"]);
        assert_eq!(queue_len(unit, 2), Some(0));
        crate::world::game_hooks::with_world_mut(|w| w.units_mut().remove_by_handle(unit)).unwrap();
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
