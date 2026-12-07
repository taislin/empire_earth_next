//! `UIEntityGroup` whole in Rust (R6 ui round 21): a form's group of entities (controls and hot keys) enabled and
//! disabled together. The entities and the disable count are this object; the C++ class keeps one pointer to it and
//! every method forwards here: `Disable`/`Enable` (round 8's loops, `entity_group.rs`), `AddEntity`, `RemoveEntity`,
//! `GetEntity`, `GetEntityCount`, `GetIsEnabled`.
//!
//! Every call out is an [`EeUiOp`] (640..649) on an entity `a`, through the group's host (`UIEntityGroup::HostOp`,
//! `UIForm.cpp`): the questions (pure) and calls `Disable`/`Enable` make on a button or a hot key.

use core::ffi::c_void;
use std::sync::{Arc, Mutex};

use crate::entity_group::{self, GroupHost};
use crate::obj::{EeUiHostFn, EeUiOp as Op, Host};

const ERROR_OK: i32 = 0;
const ERROR_NOT_FOUND: i32 = 3;

/// UIEntityGroup's inward calls.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeUiEntityGroupCall {
    /// `Disable()`: the count 1, the shown buttons on the current form hidden (tabbing past them), the hot keys off.
    Disable = 1,
    /// `Enable()`: the count 0, the buttons redrawn, the hot keys on.
    Enable = 2,
    /// `AddEntity(a)` -> `kErrorOK`.
    Add = 3,
    /// `RemoveEntity(a)` -> `kErrorOK`, or `kErrorNotFound` when `a` is not a member.
    Remove = 4,
    /// `GetEntity(a)` (NULL past the end).
    Entity = 5,
    /// `GetEntityCount()`.
    Count = 6,
    /// `GetIsEnabled()`: the count is 0.
    IsEnabled = 7,
}

struct GroupState {
    entities: Vec<usize>,
    disable_count: u32,
}

/// The Rust UIEntityGroup.
pub struct EeUiEntityGroup {
    host: Host,
    state: Mutex<GroupState>,
}

/// Typed shared reference to a [`EeUiEntityGroup`].
pub type GroupRef = Arc<EeUiEntityGroup>;

struct Loop<'a>(&'a EeUiEntityGroup);

impl Loop<'_> {
    fn at(&self, i: usize) -> isize {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner()).entities.get(i).copied().unwrap_or(0) as isize
    }
    fn ask(&self, op: Op, i: usize) -> bool {
        self.0.host.op(op, self.at(i), 0, 0, 0) != 0
    }
    fn tell(&self, op: Op, i: usize, b: isize) {
        self.0.host.op(op, self.at(i), b, 0, 0);
    }
}

impl GroupHost for Loop<'_> {
    fn count(&self) -> usize {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner()).entities.len()
    }
    fn is_button(&mut self, i: usize) -> bool {
        self.ask(Op::GrpIsButton, i)
    }
    fn shown(&mut self, i: usize) -> bool {
        self.ask(Op::GrpShown, i)
    }
    fn on_current_form(&mut self, i: usize) -> bool {
        self.ask(Op::GrpOnCurrentForm, i)
    }
    fn add_dirty(&mut self, i: usize) {
        self.tell(Op::GrpAddDirty, i, 0)
    }
    fn hide(&mut self, i: usize) {
        self.tell(Op::GrpHide, i, 0)
    }
    fn set_dirty(&mut self, i: usize) {
        self.tell(Op::GrpSetDirty, i, 0)
    }
    fn tabbing(&mut self, i: usize) -> bool {
        self.ask(Op::GrpTabbing, i)
    }
    fn is_tab_stop(&mut self, i: usize) -> bool {
        self.ask(Op::GrpIsTabStop, i)
    }
    fn tab(&mut self, i: usize) {
        self.tell(Op::GrpTab, i, 0)
    }
    fn set_enabled(&mut self, i: usize, on: bool) {
        self.tell(Op::GrpSetEnabled, i, on as isize)
    }
}

impl EeUiEntityGroup {
    /// `UIEntityGroup()`: no entities, disabled (the count 1).
    pub fn new(host: Host) -> Self {
        EeUiEntityGroup { host, state: Mutex::new(GroupState { entities: Vec::new(), disable_count: 1 }) }
    }

    /// One inward call.
    pub fn call(&self, call: EeUiEntityGroupCall, a: isize) -> isize {
        type C = EeUiEntityGroupCall;
        match call {
            C::Disable => {
                self.state.lock().unwrap_or_else(|e| e.into_inner()).disable_count = 1;
                entity_group::disable(&mut Loop(self));
            }
            C::Enable => {
                self.state.lock().unwrap_or_else(|e| e.into_inner()).disable_count = 0;
                entity_group::enable(&mut Loop(self));
            }
            C::Add => {
                self.state.lock().unwrap_or_else(|e| e.into_inner()).entities.push(a as usize);
                return ERROR_OK as isize;
            }
            C::Remove => {
                let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
                return match s.entities.iter().position(|&x| x as isize == a) {
                    Some(i) => {
                        s.entities.remove(i);
                        ERROR_OK as isize
                    }
                    None => ERROR_NOT_FOUND as isize,
                };
            }
            C::Entity => return Loop(self).at(a as usize),
            C::Count => return self.state.lock().unwrap_or_else(|e| e.into_inner()).entities.len() as isize,
            C::IsEnabled => return (self.state.lock().unwrap_or_else(|e| e.into_inner()).disable_count == 0) as isize,
        }
        0
    }
}

// ---- the C ABI

/// A new Rust group for the C++ `group`.
pub(crate) fn ee_ui_entity_group_new(group: *mut c_void, host: EeUiHostFn) -> GroupRef {
    crate::direct::made_ref(crate::direct::Kind::Group, group, Arc::new(EeUiEntityGroup::new(Host::new(group, host))))
}

/// The destructor.
pub(crate) fn ee_ui_entity_group_free(group: &EeUiEntityGroup) {
    crate::direct::forget_cpp(crate::direct::Kind::Group, group.host.obj_ptr());
}

/// One of UIEntityGroup's methods ([`EeUiEntityGroupCall`]).
#[cfg(test)]
pub(crate) fn ee_ui_entity_group_call(group: &EeUiEntityGroup, call: EeUiEntityGroupCall, a: isize) -> isize {
    group.call(call, a)
}

#[cfg(test)]
#[path = "groupobj_tests.rs"]
mod tests;
