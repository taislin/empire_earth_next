//! UI-thread dispatch for game action IDs and owned lobby, minimap and simulation commands.

use crate::gamecpp::game_actions_cpp_host as game;
use ee_sim::world::game_hooks::SharedWorld;

use crate::screens::actions::{Action, ActionHost, Actions, LobbyTransition, MinimapAction, Queue};

/// The UI thread's queues (one user interface).
static ACTIONS: Actions = Actions::new();

struct Host;

impl ActionHost for Host {
    fn lobby(&mut self, action: LobbyTransition) {
        crate::won_glue::run_lobby_transition(action);
    }

    fn minimap(&mut self, action: MinimapAction, session: &SharedWorld) {
        crate::screens::game_actions_ffi::run_minimap(action, session);
    }

    fn run(&mut self, action: Action, session: &SharedWorld) {
        game::with_fields(action, |r| crate::screens::game_actions_ffi::ee_screens_ga_run(r, session))
            .expect("running an unavailable game action");
    }

    fn call(&mut self, op: u32, action: Action) -> u32 {
        if let Some(r) = crate::screens::ui_calls::action(&mut crate::screens::game_cpp::Ffi, op) {
            return r;
        }
        use crate::screens::actions::{
            EE_SCREENS_ACTION_DEREFERENCE, EE_SCREENS_ACTION_REFERENCE, EE_SCREENS_ACTION_UNDO,
            EE_SCREENS_ACTION_UNDOABLE,
        };
        match op {
            EE_SCREENS_ACTION_REFERENCE => game::retain(action),
            EE_SCREENS_ACTION_DEREFERENCE => game::release(action),
            // Game actions are constructed non-undoable. Editor undo and redo
            // commands are separate queued actions, never history entries.
            EE_SCREENS_ACTION_UNDO | EE_SCREENS_ACTION_UNDOABLE => {}
            _ => {}
        }
        0
    }
}

/// Queue an action with a reference independent of the posting thread.
pub fn ee_screens_actions_post(action: usize) {
    ACTIONS.post(&mut Host, action);
}

pub(crate) fn post_owned(action: crate::gamecpp::game_actions_cpp_host::GameAction) {
    ACTIONS.post_owned(action);
}

pub(crate) fn post_sim(action: crate::sim_driver::sed_run::Act) {
    ACTIONS.post_sim(action);
}

pub(crate) fn post_lobby(action: LobbyTransition) {
    ACTIONS.post_lobby(action);
}

pub(crate) fn post_minimap(action: MinimapAction) {
    ACTIONS.post_minimap(action);
}

/// `EEUserInterface::ProcessActions`: runs the queued actions under the UI copy lock and the world's write lock.
pub fn ee_screens_actions_process(owner: &'static crate::sim_world::WorldCell, session: &SharedWorld) {
    ACTIONS.process(&mut Host, owner, session);
}

/// `EEUserInterface::Undo`: 0, or 7 when there is nothing to undo.
pub fn ee_screens_actions_undo() -> i32 {
    ACTIONS.undo(&mut Host)
}

/// `EEUserInterface::Redo`: 0, or 7 when there is nothing to redo.
pub fn ee_screens_actions_redo(session: &SharedWorld) -> i32 {
    ACTIONS.redo(&mut Host, session)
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
