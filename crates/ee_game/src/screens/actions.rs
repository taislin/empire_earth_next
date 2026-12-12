//! The UI thread's action queues (`EEUserInterface`'s action, undo and redo queues): the actions other threads and
//! the screens post, run by the UI thread under the UI copy lock and the world's write lock; the undoable ones kept
//! (at most 100) for the scenario editor's Undo and Redo. The actions are C++ objects (`EEAction`, reference
//! counted), held here as handles; the host ([`ActionHost`], `User Interface Thread/EEUserInterface.cpp`) references,
//! releases, runs and undoes them and takes the locks.

use ee_base::math::types::Ge2DPoint;
use std::collections::VecDeque;
use std::sync::Mutex;

/// The host's ops (`ee_screenscpp_action`): an action's reference taken, released, run (`Virtual4`), undone
/// (`Virtual8`), asked whether it is undoable; the UI copy lock and the world's write lock taken and released.
pub const EE_SCREENS_ACTION_REFERENCE: u32 = 0;
pub const EE_SCREENS_ACTION_DEREFERENCE: u32 = 1;
pub const EE_SCREENS_ACTION_RUN: u32 = 2;
pub const EE_SCREENS_ACTION_UNDO: u32 = 3;
pub const EE_SCREENS_ACTION_UNDOABLE: u32 = 4;
pub const EE_SCREENS_ACTION_LOCK: u32 = 5;
pub const EE_SCREENS_ACTION_UNLOCK: u32 = 6;

/// Undo and Redo's answer when there is nothing to undo or redo.
pub const EE_SCREENS_ACTION_NONE: i32 = 7;

/// The undo list's length.
const ACTIONS_UNDO_LIMIT: usize = 100;

/// An action (`EEAction*`).
pub type Action = usize;

/// An immutable minimap point, transformed with the game's map when the queue runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MinimapAction {
    Camera(Ge2DPoint),
    Order { point: Ge2DPoint, modifiers: u32 },
}

enum Pending {
    Referenced(Action),
    Minimap(MinimapAction),
}

/// The action's calls and the locks.
pub trait ActionHost {
    fn minimap(&mut self, action: MinimapAction);
    fn call(&mut self, op: u32, action: Action) -> u32;
}

/// The three queues, each locked only around its own push or pop (never across a host call: running or releasing an
/// action may post another).
#[derive(Default)]
pub struct Actions {
    queue: Mutex<VecDeque<Pending>>,
    undo: Mutex<VecDeque<Action>>,
    redo: Mutex<VecDeque<Action>>,
}

fn pop_front<T>(q: &Mutex<VecDeque<T>>) -> Option<T> {
    q.lock().unwrap().pop_front()
}

fn pop_back(q: &Mutex<VecDeque<Action>>) -> Option<Action> {
    q.lock().unwrap().pop_back()
}

fn push_back<T>(q: &Mutex<VecDeque<T>>, action: T) {
    q.lock().unwrap().push_back(action);
}

fn len<T>(q: &Mutex<VecDeque<T>>) -> usize {
    q.lock().unwrap().len()
}

/// Which queue `clear` empties.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Queue {
    Actions,
    Undo,
    Redo,
}

impl Actions {
    pub const fn new() -> Actions {
        Actions {
            queue: Mutex::new(VecDeque::new()),
            undo: Mutex::new(VecDeque::new()),
            redo: Mutex::new(VecDeque::new()),
        }
    }

    /// `PostAction`: the action queued with a reference of its own.
    pub fn post<H: ActionHost + ?Sized>(&self, h: &mut H, action: Action) {
        h.call(EE_SCREENS_ACTION_REFERENCE, action);
        push_back(&self.queue, Pending::Referenced(action));
    }

    /// Keep the event's point and modifiers by value. A later drag cannot overwrite a pending order.
    pub fn post_minimap(&self, action: MinimapAction) {
        push_back(&self.queue, Pending::Minimap(action));
    }

    /// `ProcessActions`: when actions wait, under the locks, each run in turn; one not undoable released; an undoable
    /// one clears the redo list and goes on the undo list (released instead when it is the undo list's last action
    /// already), the oldest released past 100.
    pub fn process<H: ActionHost + ?Sized>(&self, h: &mut H) {
        if len(&self.queue) == 0 {
            return;
        }
        h.call(EE_SCREENS_ACTION_LOCK, 0);
        let last = self.undo.lock().unwrap().back().copied();
        while let Some(pending) = pop_front(&self.queue) {
            let action = match pending {
                Pending::Referenced(action) => action,
                Pending::Minimap(action) => {
                    h.minimap(action);
                    continue;
                }
            };
            h.call(EE_SCREENS_ACTION_RUN, action);
            if h.call(EE_SCREENS_ACTION_UNDOABLE, action) == 0 {
                h.call(EE_SCREENS_ACTION_DEREFERENCE, action);
                continue;
            }
            while let Some(redo) = pop_front(&self.redo) {
                h.call(EE_SCREENS_ACTION_DEREFERENCE, redo);
            }
            if Some(action) == last {
                h.call(EE_SCREENS_ACTION_DEREFERENCE, action);
            } else {
                push_back(&self.undo, action);
                if len(&self.undo) > ACTIONS_UNDO_LIMIT {
                    if let Some(oldest) = pop_front(&self.undo) {
                        h.call(EE_SCREENS_ACTION_DEREFERENCE, oldest);
                    }
                }
            }
        }
        h.call(EE_SCREENS_ACTION_UNLOCK, 0);
    }

    /// `Undo`: the last undoable action undone onto the redo list; `EE_SCREENS_ACTION_NONE` when there is none.
    pub fn undo<H: ActionHost + ?Sized>(&self, h: &mut H) -> i32 {
        let Some(action) = pop_back(&self.undo) else { return EE_SCREENS_ACTION_NONE };
        h.call(EE_SCREENS_ACTION_UNDO, action);
        push_back(&self.redo, action);
        0
    }

    /// `Redo`: the last undone action run again onto the undo list; `EE_SCREENS_ACTION_NONE` when there is none.
    pub fn redo<H: ActionHost + ?Sized>(&self, h: &mut H) -> i32 {
        let Some(action) = pop_back(&self.redo) else { return EE_SCREENS_ACTION_NONE };
        h.call(EE_SCREENS_ACTION_RUN, action);
        push_back(&self.undo, action);
        0
    }

    /// `ClearQueue`: every action of the queue released, first to last.
    pub fn clear<H: ActionHost + ?Sized>(&self, h: &mut H, queue: Queue) {
        loop {
            let action = match queue {
                Queue::Actions => pop_front(&self.queue),
                Queue::Undo => pop_front(&self.undo).map(Pending::Referenced),
                Queue::Redo => pop_front(&self.redo).map(Pending::Referenced),
            };
            match action {
                None => break,
                Some(Pending::Referenced(action)) => {
                    h.call(EE_SCREENS_ACTION_DEREFERENCE, action);
                }
                Some(Pending::Minimap(_)) => {}
            }
        }
    }

    /// The queue's length.
    pub fn len(&self, queue: Queue) -> usize {
        match queue {
            Queue::Actions => len(&self.queue),
            Queue::Undo => len(&self.undo),
            Queue::Redo => len(&self.redo),
        }
    }
}

/// `UReferenceCounter` (lle/UReferenceCounter.h): its vtable pointer and count, a base whose size (padded) the
/// derived class's members start after.
#[repr(C)]
#[allow(non_snake_case)]
struct RefCounter {
    vptr: *const core::ffi::c_void,
    mReferenceCount: u32,
}

/// `EEAction`'s head (ee/EEAction.h): `UReferenceCounter`'s vtable pointer and count, the undo flag and the
/// port's class (the C++ asserts the layout in EEUserInterface.cpp); the class's members follow it.
#[repr(C)]
#[allow(non_snake_case)]
pub struct ActionHead {
    counter: RefCounter,
    pub mIsUndoable: bool,
    pub mClass: u8,
}

/// An `EEARust`: its record after the head.
#[repr(C)]
pub struct RustAction {
    pub head: ActionHead,
    pub ga: crate::screens::game_actions::EeScreensGaFields,
}

/// An action's record (an `EEARust`'s `EeScreensGaFields`: `action` a live `EEARust`).
pub(crate) fn ga_fields(action: usize) -> *mut crate::screens::game_actions::EeScreensGaFields {
    // SAFETY: only the place is taken
    unsafe { core::ptr::addr_of_mut!((*(action as *mut RustAction)).ga) }
}

#[cfg(test)]
mod golden;
