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
use crate::units::rust_goal::{EE_UNITS_GOAL_CLONE, EE_UNITS_GOAL_SET_OWNER, EE_UNITS_GOAL_START, EE_UNITS_GOAL_SUITS};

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

/// The game time (`gPhysics->mGameTime`; 0 without a world).
fn game_time() -> u32 {
    #[cfg(not(test))]
    {
        goal_obj::game_time()
    }
    #[cfg(test)]
    {
        tests::NOW.with(|t| t.get())
    }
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
        goal_obj::invoke(goal, EE_UNITS_GOAL_CLONE, (0, u64::from(goal_obj::goal_b1c(goal)))) as u64
    }
    fn set_owner(&mut self, goal: u64, unit: u64) {
        goal_obj::invoke(goal, EE_UNITS_GOAL_SET_OWNER, (unit, 0));
    }
    fn delete(&mut self, goal: u64) {
        goal_obj::delete_goal(goal);
    }
}

impl EeUnitsGoalQueue {
    /// `Clear()` (0x2057a7): every goal deleted (front to back, the list kept until all are), the timer stopped.
    ///
    /// # Safety
    /// `q` (and `other`) are live queues.
    pub unsafe fn clear(q: *mut EeUnitsGoalQueue, w: &mut dyn GoalWorld) {
        // SAFETY: the live queue; no reference is held across `w.delete` (a goal's destroy may read the queue)
        unsafe {
            let n = (*q).goals.len();
            for i in 0..n {
                let goals = &(*q).goals;
                let goal = goals.get(i).copied().unwrap_or(0);
                if goal != 0 {
                    w.delete(goal);
                }
            }
            (*q).goals.clear();
            (*q).timer = GoalTimer::default();
        }
    }

    /// The copy (the copy constructor 0x20569d and `operator=`): the other queue's unit, its goals cloned last to
    /// first (the ids drawn in that order) and owned by the unit, its timer; this queue cleared first.
    ///
    /// # Safety
    /// `q` (and `other`) are live queues.
    pub unsafe fn assign(q: *mut EeUnitsGoalQueue, other: *const EeUnitsGoalQueue, w: &mut dyn GoalWorld) {
        if std::ptr::eq(q, other) {
            return;
        }
        // SAFETY: two live queues; no reference is held across `w.*` calls
        unsafe {
            let unit = (*other).unit;
            (*q).unit = unit;
            Self::clear(q, w);
            let n = (*other).goals.len();
            (*q).goals = vec![0; n];
            for i in (0..n).rev() {
                let src = (&(*other).goals)[i];
                let copy = w.clone_goal(src);
                (&mut (*q).goals)[i] = copy;
                w.set_owner(copy, unit);
            }
            (*q).timer = (*other).timer;
        }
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
        self.time_left(game_time())
    }

    /// `AddTime(inTime)` at the game time.
    pub fn add_time_now(&mut self, time: i32) {
        self.add_time(time, game_time());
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

    /// `PopFront()` / `PopBack()`: the goal deleted, then taken off.
    ///
    /// # Safety
    /// `q` (and `other`) are live queues.
    pub unsafe fn pop_delete(q: *mut EeUnitsGoalQueue, front: bool, w: &mut dyn GoalWorld) {
        // SAFETY: the live queue; no reference is held across `w.delete`
        unsafe {
            let goal = if front { (*q).goals.first().copied() } else { (*q).goals.last().copied() };
            let Some(goal) = goal else { return };
            if goal != 0 {
                w.delete(goal);
            }
            if front {
                (*q).goals.remove(0);
            } else {
                (*q).goals.pop();
            }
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

pub(crate) fn with_queue<R>(unit: u64, index: usize, f: impl FnOnce(&mut EeUnitsGoalQueue) -> R) -> Option<R> {
    // SAFETY: a live queue of the unit
    unit_queues(unit).get(index).map(|q| f(unsafe { &mut **q }))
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
    #[cfg(test)]
    {
        tests::FAKE_LENS.with(|m| m.borrow().get(&unit).and_then(|v| v.get(index).copied()))
    }
    #[cfg(not(test))]
    {
        with_queue(unit, index, |q| q.goals.len())
    }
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
///
/// # Safety
/// `q` is a live queue.
pub unsafe fn load(q: *mut EeUnitsGoalQueue, host: &mut dyn GoalQueueHost, w: &mut dyn GoalWorld) -> i32 {
    EeUnitsGoalQueue::clear(q, w);
    let mut count = 0u32;
    let mut result = host.read_u32(&mut count);
    if result != 0 {
        return result;
    }
    // SAFETY: live queue; no reference is held across `host.*` calls
    unsafe {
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
                (*q).goals.push(goal);
            }
        }
        if result == 0 {
            let mut timer = (*q).timer;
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
            (*q).timer = timer;
        }
    }
    result
}

/// The unit's goal queues' per-tick update (the classes' `Update`'s goal-queue part, `EEGoalQueueContainer::Update`
/// 0x605780 inlined): every started, non-empty queue in index order expires (cleared, its timer stopped) when the
/// game time reaches its start plus its time (wrapping `unsigned long`s), then the unit's goals are refreshed. The
/// queues are read again for each index (the refresh may change them).
pub fn update_unit(unit: u64, now: u32, host: &mut dyn GoalQueueHost, w: &mut dyn GoalWorld) {
    let mut index = 0usize;
    while let Some((timer, len)) = with_queue(unit, index, |q| (q.timer, q.goals.len())) {
        let current = index;
        index += 1;
        if !timer.started || len == 0 {
            continue;
        }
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
        let mut context = crate::units::rust_goal::EeUnitsGoalContext {
            file: self.file,
            text: std::ptr::null_mut(),
            dump: std::ptr::null_mut(),
        };
        // SAFETY: a live goal; the context lives across the call (EEUGRust::Load/Save's `Goal(op, this, major, minor,
        // NULL, &file)`)
        {
            goal_obj::call_in(op, goal, self.major as u64, self.minor as u64, std::ptr::addr_of_mut!(context).cast())
                as i32
        }
    }
}

impl GoalRecords for FileRecords {
    fn create(&mut self, kind: u8) -> u64 {
        crate::units::goal_calls::ee_units_goal_create(kind) as usize as u64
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
        refresh_goals(self.unit);
        refresh_active_goal(self.unit);
    }
}

fn file_host(file: *mut std::ffi::c_void, major: u32, minor: u32, unit: u64) -> FileQueueHost<FileRecords> {
    FileQueueHost { file: ee_base::fs::CppFile(file), records: FileRecords { file, major, minor }, unit }
}

// ---- the container's entry points (ee/EEUnitVectorItem.h's inline members; `q` a live queue throughout)

/// `EEUnitVectorItem(inUnit)`: an empty queue of the unit, its timer stopped.
pub fn ee_units_gq_new(unit: u64) -> *mut EeUnitsGoalQueue {
    Box::into_raw(Box::new(EeUnitsGoalQueue { unit, ..Default::default() }))
}

/// `EEUnitVectorItem(const EEUnitVectorItem&)` (0x20569d): a copy of another queue: its goals cloned (last to first)
/// for the same unit, its timer.
///
/// # Safety
/// `other` is a live queue.
pub unsafe fn ee_units_gq_copy(other: *const EeUnitsGoalQueue) -> *mut EeUnitsGoalQueue {
    let q = ee_units_gq_new(0);
    EeUnitsGoalQueue::assign(q, other, &mut Goals);
    q
}

/// `~EEUnitVectorItem()`: the queue cleared (its goals deleted), then freed.
///
/// # Safety
/// `q` is a queue made by [`ee_units_gq_new`] or null, used by no one afterwards.
pub unsafe fn ee_units_gq_free(q: *mut EeUnitsGoalQueue) {
    if q.is_null() {
        return;
    }
    EeUnitsGoalQueue::clear(q, &mut Goals);
    // SAFETY: the caller's contract
    drop(unsafe { Box::from_raw(q) });
}

/// `EEGoalQueueContainer::Save(major, minor, file)` (`save` over the C++ file): the status.
pub fn ee_units_gq_save_file(q: &EeUnitsGoalQueue, file: *mut std::ffi::c_void, major: u32, minor: u32) -> i32 {
    save(q, &mut file_host(file, major, minor, q.unit)) as i32
}

/// `EEGoalQueueContainer::Load(major, minor, file)` (`load` over the C++ file): the status.
///
/// # Safety
/// The pointer arguments are live (the caller's contract).
pub unsafe fn ee_units_gq_load_file(
    q: *mut EeUnitsGoalQueue,
    file: *mut std::ffi::c_void,
    major: u32,
    minor: u32,
) -> i32 {
    // SAFETY: live queue and file
    unsafe {
        let unit = (*q).unit;
        load(q, &mut file_host(file, major, minor, unit), &mut Goals) as i32
    }
}

/// The unit's goal queues' per-tick update (`update_unit`, the refresh the unit's `RefreshGoals` and
/// `RefreshActiveGoal`).
pub fn ee_units_goal_queues_tick(unit: u64) {
    update_unit(unit, game_time(), &mut file_host(std::ptr::null_mut(), 0, 0, unit), &mut Goals);
}

// ---- the unit's goal calls (EEComplexUnit's GetQueuedGoal, RefreshGoals, RefreshActiveGoal, SetGoal,
// DropUnsuitedGoals over its queues and its mGoalState and mActiveGoal)

fn set_goal_state(unit: u64, goal: u64) {
    crate::units::rec::with_unit_mut(unit, |u| {
        u.complex.mGoalState = crate::ids::GoalId::from_raw(goal);
    });
}

fn set_active_goal(unit: u64, goal: u64) {
    crate::units::rec::with_unit_mut(unit, |u| {
        u.complex.mActiveGoal = crate::ids::GoalId::from_raw(goal);
    });
}

/// Whether a goal is an automatic waypoint (a location goal with `mIsAutoWaypoint`).
fn is_auto_waypoint(goal: u64) -> bool {
    goal != 0
        && goal_obj::goal_kind_at(goal as usize) == crate::units::location::GOAL_LOCATION
        && crate::units::location::get(goal).auto_waypoint
}

/// `GetQueuedGoal(inIndex)`: the queue's first goal (0: no such queue or none).
pub fn queued_goal(unit: u64, index: usize) -> u64 {
    with_queue(unit, index, |q| q.goals.first().copied().unwrap_or(0)).unwrap_or(0)
}

/// `RefreshGoals()`: the current goal is the main queue's first; it.
pub fn refresh_goals(unit: u64) -> u64 {
    let goal = queued_goal(unit, 0);
    set_goal_state(unit, goal);
    goal
}

/// `RefreshActiveGoal()`: the active goal is the main queue's first goal that is no automatic waypoint.
pub fn refresh_active_goal(unit: u64) {
    let goals = with_queue(unit, 0, |q| q.goals.clone()).unwrap_or_default();
    let active = goals.into_iter().find(|g| !is_auto_waypoint(*g)).unwrap_or(0);
    set_active_goal(unit, active);
}

/// `SetGoal(inGoal, inKeepCurrent, inIndex)` (0x1fa2f5): the goal at the queue's front, the front goal kept
/// (restarted at the unit's action) or else dropped with its leading automatic waypoints; on the main queue it is
/// the current goal and, unless an automatic waypoint, the active one.
pub fn set_goal(unit: u64, goal: u64, keep: bool, index: usize, w: &mut dyn GoalWorld) {
    let Some(non_empty) = with_queue(unit, index, |q| !q.goals.is_empty()) else { return };
    if non_empty {
        if keep {
            if let Some(front) = with_queue(unit, index, |q| q.goals.first().copied()).flatten() {
                let action = goal_obj::with_world_read(|t| {
                    crate::units::rec::unit_view(t, unit).map_or(0, |u| u.command_type())
                });
                goal_obj::goal_set_action(front, action);
                goal_obj::goal_set_path_attempts(front, 0);
                goal_obj::invoke(front, crate::units::rust_goal::EE_UNITS_GOAL_SET_PATH_ATTEMPTS, (0, 0));
            }
        } else {
            if index < 1 {
                set_active_goal(unit, 0);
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
    // SetIsFiringHigh(false)
    crate::units::rec::with_unit_mut(unit, |u| u.complex.mIsFiringHigh = false);
    if index != 0 {
        return;
    }
    if !is_auto_waypoint(goal) {
        set_active_goal(unit, goal);
    }
    set_goal_state(unit, goal);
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
    refresh_goals(unit);
    if popped {
        refresh_active_goal(unit);
    }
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
    refresh_goals(unit);
    refresh_active_goal(unit);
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
    refresh_goals(unit);
    refresh_active_goal(unit);
}

/// `DropFinishedGoals(inStartAll)`.
pub fn ee_units_unit_drop_finished_goals(unit: u64, start_all: bool) {
    drop_finished_goals(unit, start_all, &mut Goals);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    thread_local! {
        pub(crate) static NOW: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
        /// the queue lengths `queue_len` answers in the tests, by unit
        pub(crate) static FAKE_LENS: std::cell::RefCell<std::collections::BTreeMap<u64, Vec<usize>>> =
            const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
    }

    /// The test units' queue lengths (`queue_len`), none for an empty list.
    pub(crate) fn fake_lens(unit: u64, lens: &[usize]) {
        FAKE_LENS.with(|m| m.borrow_mut().insert(unit, lens.to_vec()));
    }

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
        unsafe { EeUnitsGoalQueue::assign(&mut q, &other, &mut w) };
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
        // SAFETY: local queue `q`
        unsafe {
            EeUnitsGoalQueue::pop_delete(&mut q, true, &mut w);
            EeUnitsGoalQueue::pop_delete(&mut q, false, &mut w);
            assert_eq!(q.goals, [9, 2]);
            assert_eq!(w.log, ["owner 9 4", "owner 8 4", "delete 1", "delete 8"]);
            EeUnitsGoalQueue::clear(&mut q, &mut w);
        }
        assert!(q.goals.is_empty() && !q.timer.started);
    }

    #[test]
    fn the_reads_and_the_timer() {
        let mut q = queue(3, &[2, 0, 1]);
        assert_eq!((q.len(), q.is_empty(), q.goal(1), q.goal(2), q.goal(9)), (3, false, Some(0), Some(1), None));
        NOW.with(|t| t.set(100));
        q.add_time_now(5);
        assert_eq!(q.timer, GoalTimer { start: 100, time: 5, started: true });
        NOW.with(|t| t.set(102));
        assert_eq!(q.time_left_now(), 3);
        q.reset_timer();
        assert_eq!(q.timer, GoalTimer::default());
        assert!(queue(3, &[]).is_empty());
    }

    /// A file of words and the goals' records as their kinds.
    #[derive(Default)]
    struct File {
        words: Vec<u32>,
        at: usize,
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
        fn refresh(&mut self) {}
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
        assert_eq!(unsafe { load(&mut back, &mut f, &mut w) }, 0);
        assert_eq!(back.goals, [u64::from(goals[0] as u32) + 9000, u64::from(goals[1] as u32) + 1000]);
        assert_eq!(back.timer, q.timer);
        for goal in goals.iter_mut() {
            // SAFETY: the goals made above
            goal_obj::dealloc(*goal);
        }
    }
}
