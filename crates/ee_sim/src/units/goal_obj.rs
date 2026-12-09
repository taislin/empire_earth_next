//! The goal objects whole in Rust (units behaviour lane, round 3): a goal is a Rust allocation whose head is the
//! base goal's fields ([`EeUnitsGoalBase`], `EEUnitGoal`'s members in their order: ee/EEUnitGoal.h asserts the
//! offsets), its kind's state the kinds' tables by the goal's address (rust_goal.rs and the combat kinds). Rust makes
//! them ([`goal_new`]: `EEUnitGoal::EEUnitGoal` 0x23c375, the C++ `Make`), copies them (the kinds' Clone through
//! [`goal_new`]), runs their bodies with the C++ world host registered once ([`ee_units_goal_call`]) and deletes them
//! ([`goal_delete`]: the kind's destroy, then the allocation; the C++ `delete` is the same two steps). The goals'
//! counter (`sGoalCounter`, 0x564480: the next goal's id, saved by the player) is Rust's.
//!
//! The base fields' host operations (`BASE_FIELDS`, `GOAL_ARG`, `SET_ACTIVE`, `RESET_PATH_ATTEMPTS`, `NEW_GOAL`)
//! are answered here: [`ee_units_rust_goal`](crate::units::rust_goal::ee_units_rust_goal) wraps every host table in
//! [`base_host_op`], which forwards the rest.

// `c_long` and `c_ulong` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;
use std::sync::Mutex;

use crate::units::gather::GOAL_GATHER;
use crate::units::goals;
use crate::units::location::GOAL_LOCATION;
use crate::units::rust_goal::{
    EeUnitsGoalContext, EeUnitsGoalHost, EeUnitsGoalIo, EE_UNITS_GOAL_DESTROY, EE_UNITS_GOAL_HOST_BASE_FIELDS,
    EE_UNITS_GOAL_HOST_FILE_OPEN, EE_UNITS_GOAL_HOST_GOAL_ARG, EE_UNITS_GOAL_HOST_LOCATION_GOAL,
    EE_UNITS_GOAL_HOST_NEW_GATHER, EE_UNITS_GOAL_HOST_NEW_GOAL, EE_UNITS_GOAL_HOST_READ,
    EE_UNITS_GOAL_HOST_RESET_ACTIVE_PATH, EE_UNITS_GOAL_HOST_RESET_PATH_ATTEMPTS, EE_UNITS_GOAL_HOST_SET_ACTIVE,
    EE_UNITS_GOAL_HOST_SET_GOAL, EE_UNITS_GOAL_HOST_WRITE, EE_UNITS_GOAL_NEW_GATHER, EE_UNITS_GOAL_NEW_LOCATION,
    EE_UNITS_GOAL_SET_PATH_ATTEMPTS,
};
use crate::world::goal::Goals;
use crate::world::state::World;

/// Runs `f` with a shared borrow of the simulation's [`Goals`] arena.
pub(crate) fn with_goals<R>(f: impl FnOnce(&Goals) -> R) -> R {
    crate::world::game_hooks::with_world(|w| f(w.goals()))
}

/// Runs `f` with a mutable borrow of the simulation's [`Goals`] arena.
pub(crate) fn with_goals_mut<R>(f: impl FnOnce(&mut Goals) -> R) -> R {
    crate::world::game_hooks::with_world_mut(|w| f(w.goals_mut()))
}

/// Opaque handle marker for unit goals stored in [`crate::world::goal::Goals`].
///
/// Goal handles carry packed generational [`crate::ids::GoalId`] keys (`GoalId::to_raw()`);
/// they are never dereferenced as memory addresses.
pub struct EeUnitsGoalBase {
    _private: (),
}

/// A goal object's `mKind` in `w` (0 for none/stale).
pub fn goal_kind_at_in(w: &World, goal: usize) -> u8 {
    w.goals().get_raw(goal as u64).map_or(0, |x| x.kind)
}

/// A goal object's `mKind` (0 for none/stale).
pub fn goal_kind_at(goal: usize) -> u8 {
    with_goals(|g| g.get_raw(goal as u64).map_or(0, |x| x.kind))
}

/// A goal object's `mID` in `w` (0 for none/stale).
pub fn goal_id_at_in(w: &World, goal: usize) -> u32 {
    w.goals().get_raw(goal as u64).map_or(0, |x| x.id)
}

/// A goal object's `mID` (0 for none/stale).
pub fn goal_id_at(goal: usize) -> u32 {
    with_goals(|g| g.get_raw(goal as u64).map_or(0, |x| x.id))
}

/// A goal object's `mB1C` flag in `w` (false for none/stale).
pub fn goal_b1c_in(w: &World, goal: u64) -> bool {
    w.goals().get_raw(goal).is_some_and(|x| x.b1c)
}

/// A goal object's `mB1C` flag (false for none/stale).
pub fn goal_b1c(goal: u64) -> bool {
    with_goals(|g| g.get_raw(goal).is_some_and(|x| x.b1c))
}

/// A goal object's `mB1D` flag in `w` (false for none/stale).
pub fn goal_b1d_in(w: &World, goal: u64) -> bool {
    w.goals().get_raw(goal).is_some_and(|x| x.b1d)
}

/// A goal object's `mB1D` flag (false for none/stale).
pub fn goal_b1d(goal: u64) -> bool {
    with_goals(|g| g.get_raw(goal).is_some_and(|x| x.b1d))
}

/// Sets a goal object's `mB1D` flag in `w`.
pub fn goal_set_b1d_in(w: &mut World, goal: u64, value: bool) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.b1d = value;
    }
}

/// Sets a goal object's `mB1D` flag.
pub fn goal_set_b1d(goal: u64, value: bool) {
    with_goals_mut(|g| {
        if let Some(x) = g.get_raw_mut(goal) {
            x.b1d = value;
        }
    });
}

/// A goal object's `mPathAttempts` in `w` (0 for none/stale).
pub fn goal_path_attempts_in(w: &World, goal: u64) -> i32 {
    w.goals().get_raw(goal).map_or(0, |x| x.path_attempts)
}

/// A goal object's `mPathAttempts` (0 for none/stale).
pub fn goal_path_attempts(goal: u64) -> i32 {
    with_goals(|g| g.get_raw(goal).map_or(0, |x| x.path_attempts))
}

/// Sets a goal object's `mPathAttempts` in `w`.
pub fn goal_set_path_attempts_in(w: &mut World, goal: u64, value: i32) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.path_attempts = value;
    }
}

/// Sets a goal object's `mPathAttempts`.
pub fn goal_set_path_attempts(goal: u64, value: i32) {
    with_goals_mut(|g| {
        if let Some(x) = g.get_raw_mut(goal) {
            x.path_attempts = value;
        }
    });
}

/// Adds `delta` (wrapping) to a goal object's `mPathAttempts` in `w`.
pub fn goal_add_path_attempts_in(w: &mut World, goal: u64, delta: i32) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.path_attempts = x.path_attempts.wrapping_add(delta);
    }
}

/// Adds `delta` (wrapping) to a goal object's `mPathAttempts`.
pub fn goal_add_path_attempts(goal: u64, delta: i32) {
    with_goals_mut(|g| {
        if let Some(x) = g.get_raw_mut(goal) {
            x.path_attempts = x.path_attempts.wrapping_add(delta);
        }
    });
}

/// A goal object's `mIsActive` flag in `w` (false for none/stale).
pub fn goal_is_active_in(w: &World, goal: u64) -> bool {
    w.goals().get_raw(goal).is_some_and(|x| x.is_active)
}

/// A goal object's `mIsActive` flag (false for none/stale).
pub fn goal_is_active(goal: u64) -> bool {
    with_goals(|g| g.get_raw(goal).is_some_and(|x| x.is_active))
}

/// A goal object's `mStartTime` in `w` (0 for none/stale).
pub fn goal_start_time_in(w: &World, goal: u64) -> u32 {
    w.goals().get_raw(goal).map_or(0, |x| x.start_time)
}

/// A goal object's `mStartTime` (0 for none/stale).
pub fn goal_start_time(goal: u64) -> u32 {
    with_goals(|g| g.get_raw(goal).map_or(0, |x| x.start_time))
}

/// A goal object's `mCreationTime` in `w` (0 for none/stale).
pub fn goal_creation_time_in(w: &World, goal: u64) -> u32 {
    w.goals().get_raw(goal).map_or(0, |x| x.creation_time)
}

/// A goal object's `mCreationTime` (0 for none/stale).
pub fn goal_creation_time(goal: u64) -> u32 {
    with_goals(|g| g.get_raw(goal).map_or(0, |x| x.creation_time))
}

/// Sets a goal object's `mAction` in `w`.
pub fn goal_set_action_in(w: &mut World, goal: u64, value: u32) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.action = value;
    }
}

/// Sets a goal object's `mAction`.
pub fn goal_set_action(goal: u64, value: u32) {
    with_goals_mut(|g| {
        if let Some(x) = g.get_raw_mut(goal) {
            x.action = value;
        }
    });
}

/// Sets a goal object's `mStartTime` in `w`.
pub fn goal_set_start_time_in(w: &mut World, goal: u64, value: u32) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.start_time = value;
    }
}

/// Sets a goal object's `mStartTime`.
pub fn goal_set_start_time(goal: u64, value: u32) {
    with_goals_mut(|g| {
        if let Some(x) = g.get_raw_mut(goal) {
            x.start_time = value;
        }
    });
}

/// Sets a goal object's `mID` in `w`.
pub fn goal_set_id_in(w: &mut World, goal: u64, value: u32) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.id = value;
    }
}

/// Sets a goal object's `mID`.
pub fn goal_set_id(goal: u64, value: u32) {
    with_goals_mut(|g| {
        if let Some(x) = g.get_raw_mut(goal) {
            x.id = value;
        }
    });
}

/// Snapshot of a goal's base fields (for queries and tests).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GoalBaseSnapshot {
    pub is_active: bool,
    pub kind: u8,
    /// `mAction` (the action the goal starts: `kActionIdle` when made)
    pub action: u32,
    pub start_time: u32,
    pub creation_time: u32,
    /// `mID`: the goal's number (`sGoalCounter`'s value when made)
    pub id: u32,
    pub path_attempts: i32,
    pub b1c: bool,
    pub b1d: bool,
}

/// Returns a copy of a live goal's base fields from `w`, if present.
pub fn goal_base_in(w: &World, goal: u64) -> Option<GoalBaseSnapshot> {
    let x = w.goals().get_raw(goal)?;
    Some(GoalBaseSnapshot {
        is_active: x.is_active,
        kind: x.kind,
        action: x.action,
        start_time: x.start_time,
        creation_time: x.creation_time,
        id: x.id,
        path_attempts: x.path_attempts,
        b1c: x.b1c,
        b1d: x.b1d,
    })
}

/// Returns a copy of a live goal's base fields, if present.
pub fn goal_base(goal: u64) -> Option<GoalBaseSnapshot> {
    with_goals(|g| {
        let x = g.get_raw(goal)?;
        Some(GoalBaseSnapshot {
            is_active: x.is_active,
            kind: x.kind,
            action: x.action,
            start_time: x.start_time,
            creation_time: x.creation_time,
            id: x.id,
            path_attempts: x.path_attempts,
            b1c: x.b1c,
            b1d: x.b1d,
        })
    })
}

/// `kActionIdle`
#[cfg(test)]
const ACTION_IDLE: u32 = 5000;
/// Runs `f` with a scoped [`crate::world::WorldRead`] token on the simulation thread.
#[inline]
pub(crate) fn with_world_read<R>(f: impl FnOnce(&crate::world::WorldRead) -> R) -> R {
    // SAFETY: simulation calls run on the simulation thread while the world is held.
    let t = crate::units::rec::read_token();
    f(&t)
}

/// The game time a new goal is stamped with (`gPhysics->mGameTime`; 0 without a world).
pub(crate) fn game_time() -> u32 {
    #[cfg(not(test))]
    {
        with_world_read(|t| crate::world::WorldView::global(t).map_or(0, |w| w.game_time() as i32 as u32))
    }
    #[cfg(test)]
    {
        TEST_TIME.with(|t| t.get())
    }
}

#[cfg(test)]
thread_local! {
    static TEST_TIME: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Allocates a new goal in `w` stamped with `time`.
pub fn goal_new_in(w: &mut World, kind: u8, arg: bool, time: u32) -> u64 {
    w.goals_mut().alloc(kind, arg, time).to_raw()
}

/// `EEUnitGoal(inKind, inArg)` (0x23c375): an active, idle goal of `kind` with the next id, stamped with the game
/// time, its kind's state not made yet (the kinds' `NEW_*` operations make it). Its generational handle.
pub fn goal_new(kind: u8, arg: bool) -> u64 {
    let time = game_time() as u32;
    with_goals_mut(|g| g.alloc(kind, arg, time).to_raw())
}

/// The world host the context-free calls use (EEUGRust.cpp's operation callback, registered at start-up).
type EeUnitsGoalHostOp = fn(crate::units::rust_goal::GoalHostCtx, i32, [u64; 2], &mut EeUnitsGoalIo) -> i64;
static REGISTERED: Mutex<Option<EeUnitsGoalHostOp>> = Mutex::new(None);

fn registered() -> Option<EeUnitsGoalHostOp> {
    *REGISTERED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The base fields' host operations, then `inner`'s (`context` is the wrapped table).
pub fn base_host_op(
    context: crate::units::rust_goal::GoalHostCtx,
    op: i32,
    targets: [u64; 2],
    io: &mut EeUnitsGoalIo,
) -> i64 {
    let [a, b] = targets;
    let inner =
        // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
        unsafe { crate::world::view::Record::<EeUnitsGoalHost>::at_offset(context.as_ptr::<EeUnitsGoalHost>() as usize, 0) }.get();
    match op {
        EE_UNITS_GOAL_HOST_NEW_GOAL => goal_new(a as u8, b != 0) as i64,
        EE_UNITS_GOAL_HOST_GOAL_ARG => i64::from(goal_b1c(a)),
        EE_UNITS_GOAL_HOST_SET_ACTIVE => {
            with_goals_mut(|goals| {
                if let Some(g) = goals.get_raw_mut(a) {
                    g.is_active = io.i[0] != 0;
                }
            });
            0
        }
        EE_UNITS_GOAL_HOST_BASE_FIELDS => {
            with_goals_mut(|goals| {
                let Some(g) = goals.get_raw_mut(a) else { return };
                if b == 0 {
                    io.i[..6].copy_from_slice(&[
                        g.action as i64,
                        i64::from(g.b1c),
                        g.id as i64,
                        i64::from(g.b1d),
                        g.start_time as i64,
                        g.creation_time as i64,
                    ]);
                } else {
                    g.action = io.i[0] as u32;
                    g.b1c = io.i[1] != 0;
                    g.id = io.i[2] as u32;
                    g.b1d = io.i[3] != 0;
                    g.start_time = io.i[4] as u32;
                    g.creation_time = io.i[5] as u32;
                }
            });
            0
        }
        EE_UNITS_GOAL_HOST_RESET_PATH_ATTEMPTS => {
            // SetPathAttempts(0): the base goal's count, then the kind's
            let kind = with_goals_mut(|goals| {
                let Some(g) = goals.get_raw_mut(a) else { return 0 };
                g.path_attempts = 0;
                g.kind
            });
            let mut args = EeUnitsGoalIo::default();
            crate::units::rust_goal::run_goal((EE_UNITS_GOAL_SET_PATH_ATTEMPTS, kind), a, (0, 0), &mut args, inner);
            0
        }
        // the goal calls of a unit (goals.rs): `SetGoal(b, i[0], i[1])`, a new gather goal on resource `a` and
        // storage `b`, a forced move to the point (`SetGoal(NewLocation(&f, false, true, false, 0, false, 0), 0, 0)`),
        // the active goal's `SetPathAttempts(0)`
        EE_UNITS_GOAL_HOST_SET_GOAL => {
            let index = io.i[1] as i32;
            if index >= 0 {
                goals::set_goal(a, b, io.i[0] != 0, index as usize, &mut goals::Goals);
            }
            0
        }
        EE_UNITS_GOAL_HOST_NEW_GATHER => {
            let goal = goal_new(GOAL_GATHER, io.i[0] != 0);
            invoke(goal, EE_UNITS_GOAL_NEW_GATHER, (a, b));
            goal as i64
        }
        EE_UNITS_GOAL_HOST_LOCATION_GOAL => {
            let goal = goal_new(GOAL_LOCATION, false);
            let mut args = EeUnitsGoalIo { i: [1, 0, 0, 0, 0, 0, 0, 0], ..Default::default() };
            args.f[..3].copy_from_slice(&io.f[..3]);
            invoke_io(goal, EE_UNITS_GOAL_NEW_LOCATION, (0, 0), &mut args);
            goals::set_goal(a, goal, false, 0, &mut goals::Goals);
            0
        }
        EE_UNITS_GOAL_HOST_RESET_ACTIVE_PATH => {
            let active =
                crate::units::rec::with_unit(a, |u| u.complex.mActiveGoal.map_or(0, crate::ids::GoalId::to_raw))
                    .unwrap_or(0);
            if active != 0 {
                goal_set_path_attempts(active, 0);
                invoke(active, EE_UNITS_GOAL_SET_PATH_ATTEMPTS, (0, 0));
            }
            0
        }
        // the typed file calls on the context's C++ file (`GetIsOpen`, `Write`, `Read` of `i[0]`'s kind)
        EE_UNITS_GOAL_HOST_FILE_OPEN | EE_UNITS_GOAL_HOST_WRITE | EE_UNITS_GOAL_HOST_READ => {
            let file =
                // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
                unsafe { crate::world::view::Record::<EeUnitsGoalContext>::at_offset(inner.context as usize, 0) }.get().file;
            file_call(&mut ee_base::fs::cppfile::CppFile(file), op, io)
        }
        // the compound operations in their statements (goal_split.rs), the rest one statement of the wrapped table
        _ => {
            let mut h = crate::units::goal_split::FfiSplit(inner);
            crate::units::goal_split::split(&mut h, op, a, b, io)
                .unwrap_or_else(|| crate::units::goal_split::GoalSplitHost::raw(&mut h, op, a, b, io))
        }
    }
}

/// The goal file calls (the C++ `GoalOp`'s were `ReadInto<T>` and the typed `Write`s): `GetIsOpen()`; `Write` and
/// `Read` of kind `i[0]` (0 `uint32_t`, 1 `int32_t`, 3 a float's bits, else `bool`) with the value in `i[1]`. A read
/// starts from the old value and stores the value back whatever the status (a float as its bits, a bool as 0 or 1).
pub fn file_call<F: GoalFile>(f: &mut F, op: i32, io: &mut EeUnitsGoalIo) -> i64 {
    let v = io.i[1];
    if op == EE_UNITS_GOAL_HOST_FILE_OPEN {
        return i64::from(f.is_open());
    }
    if op == EE_UNITS_GOAL_HOST_WRITE {
        return i64::from(match io.i[0] {
            0 => f.write_u32(v as u32),
            1 => f.write_i32(v as i32),
            3 => f.write_f32(f32::from_bits(v as u32)),
            _ => f.write_bool(v != 0),
        });
    }
    let (status, value) = match io.i[0] {
        0 => {
            let mut x = v as u32;
            (f.read_u32(&mut x), i64::from(x))
        }
        1 => {
            let mut x = v as i32;
            (f.read_i32(&mut x), i64::from(x))
        }
        3 => {
            let mut x = f32::from_bits(v as u32);
            (f.read_f32(&mut x), i64::from(x.to_bits()))
        }
        _ => {
            let mut x = v != 0;
            (f.read_bool(&mut x), i64::from(x))
        }
    };
    io.i[1] = value;
    i64::from(status)
}

/// The typed calls of a C++ `FSFile` the goals make ([`ee_base::fs::cppfile::CppFile`]; a test file in the tests).
pub trait GoalFile {
    fn is_open(&mut self) -> bool;
    fn write_u32(&mut self, v: u32) -> i32;
    fn write_i32(&mut self, v: i32) -> i32;
    fn write_f32(&mut self, v: f32) -> i32;
    fn write_bool(&mut self, v: bool) -> i32;
    fn read_u32(&mut self, v: &mut u32) -> i32;
    fn read_i32(&mut self, v: &mut i32) -> i32;
    fn read_f32(&mut self, v: &mut f32) -> i32;
    fn read_bool(&mut self, v: &mut bool) -> i32;
}

impl GoalFile for ee_base::fs::cppfile::CppFile {
    fn is_open(&mut self) -> bool {
        ee_base::fs::cppfile::CppFile::is_open(self)
    }
    fn write_u32(&mut self, v: u32) -> i32 {
        ee_base::fs::FsWrite::write_u32(self, v)
    }
    fn write_i32(&mut self, v: i32) -> i32 {
        ee_base::fs::cppfile::CppFile::write_i32(self, v)
    }
    fn write_f32(&mut self, v: f32) -> i32 {
        ee_base::fs::cppfile::CppFile::write_f32(self, v)
    }
    fn write_bool(&mut self, v: bool) -> i32 {
        ee_base::fs::cppfile::CppFile::write_bool(self, v)
    }
    fn read_u32(&mut self, v: &mut u32) -> i32 {
        ee_base::fs::FsFile::read_u32(self, v)
    }
    fn read_i32(&mut self, v: &mut i32) -> i32 {
        ee_base::fs::cppfile::CppFile::read_i32(self, v)
    }
    fn read_f32(&mut self, v: &mut f32) -> i32 {
        ee_base::fs::cppfile::CppFile::read_f32(self, v)
    }
    fn read_bool(&mut self, v: &mut bool) -> i32 {
        ee_base::fs::cppfile::CppFile::read_bool(self, v)
    }
}

fn dispatch_goal(action: i32, goal: u64, targets: (u64, u64), io: &mut EeUnitsGoalIo, context: *mut c_void) -> i64 {
    let Some(f) = registered() else { return 0 };
    let host = EeUnitsGoalHost { context, op: f };
    crate::units::rust_goal::run_goal((action, goal_kind_at(goal as usize)), goal, targets, io, &host)
}

/// Runs one body of `goal` with the registered host and a default `EeUnitsGoalIo`.
pub(crate) fn invoke(goal: u64, action: i32, targets: (u64, u64)) -> i64 {
    let mut local = EeUnitsGoalIo::default();
    invoke_io(goal, action, targets, &mut local)
}

/// Runs one body of `goal` with the registered host and a caller-owned `EeUnitsGoalIo` (clearing any raw list
/// pointer so safe callers cannot supply an invalid pointer).
pub(crate) fn invoke_io(goal: u64, action: i32, targets: (u64, u64), io: &mut EeUnitsGoalIo) -> i64 {
    io.list = std::ptr::null();
    io.list_len = 0;
    dispatch_goal(action, goal, targets, io, std::ptr::null_mut())
}

/// Runs one body of `goal` with the registered host and a slice-backed `EeUnitsGoalIo::list`.
pub(crate) fn invoke_list(goal: u64, action: i32, targets: (u64, u64), list: &[u64]) -> i64 {
    let mut io = EeUnitsGoalIo { list: list.as_ptr(), list_len: list.len(), ..Default::default() };
    dispatch_goal(action, goal, targets, &mut io, std::ptr::null_mut())
}

/// Deletes `goal` safely: runs its kind's destroy, then removes it from the `Goals` arena.
pub(crate) fn delete_goal(goal: u64) {
    if goal == 0 {
        return;
    }
    invoke(goal, EE_UNITS_GOAL_DESTROY, (0, 0));
    dealloc(goal);
}

fn dispatch_goal_raw(op: i32, goal: u64, targets: (u64, u64), io: *mut EeUnitsGoalIo) -> i64 {
    let mut local = EeUnitsGoalIo::default();
    // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
    let io = if io.is_null() {
        &mut local
    } else {
        unsafe { crate::world::unit_arrays::mut_at::<EeUnitsGoalIo>(io as usize) }
    };
    dispatch_goal(op, goal, targets, io, std::ptr::null_mut())
}

/// One body of the goal `goal` with the registered host and no file or text context (0 when no host is
/// registered).
///
/// # Safety
/// `goal` is a live goal's handle, `io` null or a valid block.
pub fn call(op: i32, goal: u64, a: u64, b: u64, io: *mut EeUnitsGoalIo) -> i64 {
    dispatch_goal_raw(op, goal, (a, b), io)
}

/// One body (`EE_UNITS_GOAL_*`) of `goal` with the registered host over `context` (a file body's context: the
/// goal queue's record loads and saves, goals.rs): its result.
///
/// # Safety
/// `goal` is a live goal object; `context` is what the registered host's cases for `op` read.
pub(crate) fn call_in(op: i32, goal: u64, a: u64, b: u64, context: *mut c_void) -> i64 {
    let mut io = EeUnitsGoalIo::default();
    dispatch_goal(op, goal, (a, b), &mut io, context)
}

/// Deletes the goal `goal`: its kind's destroy (the references it holds dropped), then the object.
///
/// # Safety
/// `goal` is a live goal's handle, used by no one afterwards.
pub fn goal_delete(goal: u64) {
    delete_goal(goal);
}

/// Frees the goal object `goal` in `w` without its destroy.
pub fn dealloc_in(w: &mut World, goal: u64) {
    if goal != 0 {
        w.goals_mut().remove_raw(goal);
    }
}

/// Frees the goal object `goal` without its destroy.
pub fn dealloc(goal: u64) {
    if goal != 0 {
        with_goals_mut(|g| g.remove_raw(goal));
    }
}

/// `new EEUnitGoal(inKind, inArg)` (`EEUnitGoal::Make`): see [`goal_new`].
pub fn ee_units_goal_new(kind: u8, arg: bool) -> *mut EeUnitsGoalBase {
    goal_new(kind, arg) as usize as *mut EeUnitsGoalBase
}

/// `EEUnitGoal::CreateGoal`'s id hand-back: the counter one lower (a loaded goal's id is its record's).
pub fn ee_units_goal_counter_back() -> u32 {
    with_goals_mut(Goals::counter_back)
}

/// `sGoalCounter` (the player's save).
pub fn ee_units_goal_counter() -> u32 {
    with_goals(Goals::counter)
}

/// `sGoalCounter = value` (the player's load).
pub fn ee_units_goal_counter_set(value: u32) {
    with_goals_mut(|g| g.set_counter(value));
}

/// Removes a goal object from the arena without its destroy.
pub fn ee_units_goal_dealloc(goal: *mut EeUnitsGoalBase) {
    dealloc(goal as usize as u64)
}

/// Registers the world host the context-free calls use (EEUGRust.cpp's operation callback).
pub fn ee_units_goal_register_host(op: EeUnitsGoalHostOp) {
    *REGISTERED.lock().unwrap_or_else(|e| e.into_inner()) = Some(op);
}

/// One body (`EE_UNITS_GOAL_*`) of `goal` with the registered host (the goal's accessors and virtuals that write no
/// file or text): its result.
///
/// # Safety
/// `goal` is a live goal object, `io` null or a valid block.
pub fn ee_units_goal_call(op: i32, goal: *const EeUnitsGoalBase, a: u64, b: u64, io: *mut EeUnitsGoalIo) -> i64 {
    // SAFETY: the caller's contract
    call(op, goal as usize as u64, a, b, io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goal_in_world_helpers_work_without_global_world() {
        let mut world = World::new();
        let g = goal_new_in(&mut world, 9, true, 1234);
        assert_eq!(goal_kind_at_in(&world, g as usize), 9);
        assert!(goal_b1c_in(&world, g));
        assert!(!goal_b1d_in(&world, g));
        assert!(goal_is_active_in(&world, g));
        assert_eq!(goal_creation_time_in(&world, g), 1234);
        goal_set_b1d_in(&mut world, g, true);
        goal_set_path_attempts_in(&mut world, g, 2);
        goal_add_path_attempts_in(&mut world, g, 3);
        goal_set_action_in(&mut world, g, 42);
        goal_set_start_time_in(&mut world, g, 5678);
        goal_set_id_in(&mut world, g, 99);
        assert!(goal_b1d_in(&world, g));
        assert_eq!(goal_path_attempts_in(&world, g), 5);
        assert_eq!(goal_start_time_in(&world, g), 5678);
        assert_eq!(goal_id_at_in(&world, g as usize), 99);
        let snap = goal_base_in(&world, g).unwrap();
        assert_eq!((snap.action, snap.id, snap.path_attempts, snap.b1d), (42, 99, 5, true));
        dealloc_in(&mut world, g);
        assert!(goal_base_in(&world, g).is_none());
    }

    #[test]
    fn a_new_goal_is_active_idle_and_numbered() {
        TEST_TIME.with(|t| t.set(1234));
        let first = goal_new(9, true);
        let second = goal_new(1, false);
        let (f, s) = (goal_base(first).unwrap(), goal_base(second).unwrap());
        assert!(
            f.is_active && f.b1c && !f.b1d && f.kind == 9 && f.action == ACTION_IDLE as u32 && f.path_attempts == 0
        );
        assert_eq!(f.creation_time, 1234);
        assert_eq!(s.id, f.id.wrapping_add(1));
        assert!(!s.b1c && s.kind == 1);
        // (the one test that makes goals: the counter is the process's)
        assert_eq!(ee_units_goal_counter(), s.id);
        assert_eq!(ee_units_goal_counter_back(), f.id);
        ee_units_goal_counter_set(s.id);
        dealloc(first);
        dealloc(second);
        the_base_operations_are_answered_and_the_rest_forwarded();
    }

    fn inner_op(
        context: crate::units::rust_goal::GoalHostCtx,
        op: i32,
        targets: [u64; 2],
        _io: &mut EeUnitsGoalIo,
    ) -> i64 {
        let [a, _b] = targets;
        // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
        unsafe {
            crate::world::view::Record::<std::sync::atomic::AtomicI64>::from_ptr(
                context.as_ptr::<std::sync::atomic::AtomicI64>(),
            )
        }
        .get()
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        i64::from(op) * 1000 + a as i64
    }

    fn the_base_operations_are_answered_and_the_rest_forwarded() {
        let goal = goal_new(1, true);
        let calls = std::sync::atomic::AtomicI64::new(0);
        let inner = EeUnitsGoalHost { context: &calls as *const _ as *mut c_void, op: inner_op };
        let ctx = crate::units::rust_goal::GoalHostCtx(&inner as *const EeUnitsGoalHost as usize);
        let mut io = EeUnitsGoalIo::default();
        assert_eq!(base_host_op(ctx, EE_UNITS_GOAL_HOST_GOAL_ARG, [goal, 0], &mut io), 1);
        io.i[0] = 0;
        base_host_op(ctx, EE_UNITS_GOAL_HOST_SET_ACTIVE, [goal, 0], &mut io);
        assert!(!goal_base(goal).unwrap().is_active);
        io.i[..6].copy_from_slice(&[7, 0, 99, 1, 5, 6]);
        base_host_op(ctx, EE_UNITS_GOAL_HOST_BASE_FIELDS, [goal, 1], &mut io);
        let g = goal_base(goal).unwrap();
        assert_eq!((g.action, g.b1c, g.id, g.b1d, g.start_time, g.creation_time), (7, false, 99, true, 5, 6));
        io = EeUnitsGoalIo::default();
        base_host_op(ctx, EE_UNITS_GOAL_HOST_BASE_FIELDS, [goal, 0], &mut io);
        assert_eq!(&io.i[..6], &[7, 0, 99, 1, 5, 6]);
        assert_eq!(base_host_op(ctx, 3, [42, 0], &mut io), 3042);
        dealloc(goal);
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    /// A file of a byte buffer: each call logged, reads from the front, writes appended.
    #[derive(Default)]
    struct TestFile {
        data: Vec<u8>,
        log: Vec<String>,
    }

    impl TestFile {
        fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
            if self.data.len() < N {
                return None;
            }
            let bytes: [u8; N] = self.data[..N].try_into().ok()?;
            self.data.drain(..N);
            Some(bytes)
        }
    }

    impl GoalFile for TestFile {
        fn is_open(&mut self) -> bool {
            self.log.push("open".into());
            true
        }
        fn write_u32(&mut self, v: u32) -> i32 {
            self.log.push(format!("w u32 {v}"));
            0
        }
        fn write_i32(&mut self, v: i32) -> i32 {
            self.log.push(format!("w i32 {v}"));
            0
        }
        fn write_f32(&mut self, v: f32) -> i32 {
            self.log.push(format!("w f32 {v}"));
            0
        }
        fn write_bool(&mut self, v: bool) -> i32 {
            self.log.push(format!("w bool {v}"));
            0
        }
        fn read_u32(&mut self, v: &mut u32) -> i32 {
            self.log.push("r u32".into());
            self.take::<4>().map_or(0x12, |b| {
                *v = u32::from_le_bytes(b);
                0
            })
        }
        fn read_i32(&mut self, v: &mut i32) -> i32 {
            self.log.push("r i32".into());
            self.take::<4>().map_or(0x12, |b| {
                *v = i32::from_le_bytes(b);
                0
            })
        }
        fn read_f32(&mut self, v: &mut f32) -> i32 {
            self.log.push("r f32".into());
            self.take::<4>().map_or(0x12, |b| {
                *v = f32::from_le_bytes(b);
                0
            })
        }
        fn read_bool(&mut self, v: &mut bool) -> i32 {
            self.log.push("r bool".into());
            self.take::<1>().map_or(0x12, |b| {
                *v = b[0] != 0;
                0
            })
        }
    }

    fn io2(kind: i64, value: i64) -> EeUnitsGoalIo {
        let mut io = EeUnitsGoalIo::default();
        io.i[0] = kind;
        io.i[1] = value;
        io
    }

    #[test]
    fn the_file_calls_go_by_kind_and_store_the_read_value() {
        let mut f = TestFile::default();
        assert_eq!(file_call(&mut f, EE_UNITS_GOAL_HOST_FILE_OPEN, &mut io2(0, 0)), 1);
        for (kind, value) in [(0, -1), (1, -2), (3, i64::from(1.5f32.to_bits())), (2, 7)] {
            assert_eq!(file_call(&mut f, EE_UNITS_GOAL_HOST_WRITE, &mut io2(kind, value)), 0);
        }
        assert_eq!(f.log, ["open", "w u32 4294967295", "w i32 -2", "w f32 1.5", "w bool true"]);
        // reads: a u32 zero-extended, an i32 sign-extended, a float as its bits, a bool as 0 or 1
        f.data = [0xffu8, 0xff, 0xff, 0xff, 0xfe, 0xff, 0xff, 0xff].to_vec();
        f.data.extend_from_slice(&2.5f32.to_le_bytes());
        f.data.push(3);
        let mut io = io2(0, 9);
        assert_eq!(file_call(&mut f, EE_UNITS_GOAL_HOST_READ, &mut io), 0);
        assert_eq!(io.i[1], 0xffff_ffff);
        let mut io = io2(1, 9);
        file_call(&mut f, EE_UNITS_GOAL_HOST_READ, &mut io);
        assert_eq!(io.i[1], -2);
        let mut io = io2(3, 9);
        file_call(&mut f, EE_UNITS_GOAL_HOST_READ, &mut io);
        assert_eq!(io.i[1], i64::from(2.5f32.to_bits()));
        let mut io = io2(2, 0);
        file_call(&mut f, EE_UNITS_GOAL_HOST_READ, &mut io);
        assert_eq!(io.i[1], 1);
        // a short read keeps the old value and passes the status on
        let mut io = io2(1, -7);
        assert_eq!(file_call(&mut f, EE_UNITS_GOAL_HOST_READ, &mut io), 0x12);
        assert_eq!(io.i[1], -7);
        let mut io = io2(2, 5);
        file_call(&mut f, EE_UNITS_GOAL_HOST_READ, &mut io);
        assert_eq!(io.i[1], 1);
    }
}
