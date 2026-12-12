//! `extern "C"` for the UI thread's action queues (`actions.rs`): `EEUserInterface`'s `PostAction`,
//! `ProcessActions`, `Undo`, `Redo` and the queues' clears call these; the host is `ee_screenscpp_action`
//! (`User Interface Thread/EEUserInterface.cpp`).

use core::ffi::c_void;

use crate::screens::actions::{Action, ActionHead, ActionHost, Actions, MinimapAction, Queue, RustAction};

/// `EEAction::kEEActionRust`, `kEEActionLobbyCall`, `kEEActionSimStep`.
const CLASS_RUST: u8 = 0;
const CLASS_LOBBY_CALL: u8 = 1;
const CLASS_SIM_STEP: u8 = 2;

/// The WON lobby's `EEALobbyAction`: one function to call.
#[repr(C)]
#[allow(non_snake_case)]
struct LobbyAction {
    head: ActionHead,
    mFunc: unsafe extern "C" fn(),
}

/// EE-SIM's editor step (`EESimEditorAction`, TEST ONLY): its run's state.
#[repr(C)]
#[allow(non_snake_case)]
struct StepAction {
    head: ActionHead,
    mState: *mut c_void,
}

/// The run (the original's slot +0x04) by the action's class.
///
/// # Safety
/// `a` is a live `EEAction`.
unsafe fn run(a: *mut c_void) {
    // SAFETY (each arm): the class's members after the head
    unsafe {
        match (*a.cast::<ActionHead>()).mClass {
            CLASS_RUST => crate::screens::game_actions_ffi::ee_screens_ga_run(core::ptr::addr_of_mut!(
                (*a.cast::<RustAction>()).ga
            )),
            CLASS_LOBBY_CALL => ((*a.cast::<LobbyAction>()).mFunc)(),
            CLASS_SIM_STEP => crate::sim_driver::sed_run::ee_sim_driver_sed_action(a, (*a.cast::<StepAction>()).mState),
            c => panic!("an action of no class ({c})"),
        }
    }
}

/// The UI thread's queues (one user interface).
static ACTIONS: Actions = Actions::new();

struct Host;

impl ActionHost for Host {
    fn minimap(&mut self, action: MinimapAction) {
        crate::screens::game_actions_ffi::run_minimap(action);
    }

    fn call(&mut self, op: u32, action: Action) -> u32 {
        if let Some(r) = crate::screens::ui_calls::action(&mut crate::screens::game_cpp::Ffi, op) {
            return r;
        }
        use crate::screens::actions::{
            EE_SCREENS_ACTION_DEREFERENCE, EE_SCREENS_ACTION_REFERENCE, EE_SCREENS_ACTION_RUN, EE_SCREENS_ACTION_UNDO,
            EE_SCREENS_ACTION_UNDOABLE,
        };
        let a = action as *mut c_void;
        // SAFETY: the queues' live action
        unsafe {
            match op {
                EE_SCREENS_ACTION_REFERENCE => crate::screens::obj_direct::ref_reference(a as usize),
                EE_SCREENS_ACTION_DEREFERENCE => crate::screens::obj_direct::ref_release(a as usize),
                EE_SCREENS_ACTION_RUN => run(a),
                // (+0x08, the undo: empty in every action)
                EE_SCREENS_ACTION_UNDO => {}
                EE_SCREENS_ACTION_UNDOABLE => return u32::from((*a.cast::<ActionHead>()).mIsUndoable),
                _ => {}
            }
        }
        0
    }
}

/// `EEUserInterface::PostAction`: queues the action (`EEAction*`) with a reference of its own.
pub fn ee_screens_actions_post(action: *mut c_void) {
    ACTIONS.post(&mut Host, action as Action);
}

pub(crate) fn post_minimap(action: MinimapAction) {
    ACTIONS.post_minimap(action);
}

/// `EEUserInterface::ProcessActions`: runs the queued actions under the UI copy lock and the world's write lock.
pub fn ee_screens_actions_process() {
    ACTIONS.process(&mut Host);
}

/// `EEUserInterface::Undo`: 0, or 7 when there is nothing to undo.
pub fn ee_screens_actions_undo() -> i32 {
    ACTIONS.undo(&mut Host)
}

/// `EEUserInterface::Redo`: 0, or 7 when there is nothing to redo.
pub fn ee_screens_actions_redo() -> i32 {
    ACTIONS.redo(&mut Host)
}

/// `EEUserInterface::ClearQueue`: releases every action of a queue (0 the action queue, 1 the undo list, 2 the redo
/// list).
pub fn ee_screens_actions_clear(queue: u32) {
    let queue = match queue {
        0 => Queue::Actions,
        1 => Queue::Undo,
        _ => Queue::Redo,
    };
    ACTIONS.clear(&mut Host, queue);
}
