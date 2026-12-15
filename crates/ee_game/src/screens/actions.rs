//! The UI thread's action queues (`EEUserInterface`'s action, undo and redo queues): the actions other threads and
//! the screens post, run by the UI thread under the UI copy lock and the world's write lock; the undoable ones kept
//! (at most 100) for the scenario editor's Undo and Redo. The host retains game actions by ID and dispatches
//! them without holding the queue lock. Lobby, minimap and simulation commands are owned by the queue directly.

use ee_base::math::types::Ge2DPoint;
use ee_sim::world::game_hooks::SharedWorld;
use std::collections::VecDeque;
use std::sync::Mutex;

/// The host's ops (`ee_screenscpp_action`): an action's reference taken, released, run (`Virtual4`), undone
/// (`Virtual8`), asked whether it is undoable; the UI copy lock and the world's write lock taken and released.
pub const EE_SCREENS_ACTION_REFERENCE: u32 = 0;
pub const EE_SCREENS_ACTION_DEREFERENCE: u32 = 1;
#[cfg(test)]
pub const EE_SCREENS_ACTION_RUN: u32 = 2;
pub const EE_SCREENS_ACTION_UNDO: u32 = 3;
pub const EE_SCREENS_ACTION_UNDOABLE: u32 = 4;
pub const EE_SCREENS_ACTION_LOCK: u32 = 5;
pub const EE_SCREENS_ACTION_UNLOCK: u32 = 6;

/// Undo and Redo's answer when there is nothing to undo or redo.
pub const EE_SCREENS_ACTION_NONE: i32 = 7;

/// The undo list's length.
const ACTIONS_UNDO_LIMIT: usize = 100;

/// A game action registry ID. Zero is reserved for lock operations.
pub type Action = usize;

/// An immutable minimap point, transformed with the game's map when the queue runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MinimapAction {
    Camera(Ge2DPoint),
    Order { point: Ge2DPoint, modifiers: u32 },
}

/// The single reference held while an action moves through the queues.
/// Copying the numeric identity never transfers this reference.
enum HeldAction {
    Referenced(Action),
    Owned(crate::gamecpp::game_actions_cpp_host::GameAction),
}

impl HeldAction {
    fn acquire(h: &mut (impl ActionHost + ?Sized), action: Action) -> Self {
        h.call(EE_SCREENS_ACTION_REFERENCE, action);
        Self::Referenced(action)
    }

    fn id(&self) -> Action {
        match self {
            Self::Referenced(action) => *action,
            Self::Owned(action) => action.handle(),
        }
    }

    fn release(self, h: &mut (impl ActionHost + ?Sized)) {
        if let Self::Referenced(action) = self {
            h.call(EE_SCREENS_ACTION_DEREFERENCE, action);
        }
        // Owned actions release their original reference on drop.
    }
}

/// Lobby transitions run in UI queue order and never enter the editor undo history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyTransition {
    Open,
    ReturnFromGame,
    StartHostedGame,
}

enum Pending {
    Sim(crate::sim_driver::sed_run::Act),
    Lobby(LobbyTransition),
    Action(HeldAction),
    Minimap(MinimapAction),
}

/// The action's calls and the locks.
pub trait ActionHost {
    fn lobby(&mut self, action: LobbyTransition);
    fn minimap(&mut self, action: MinimapAction, session: &SharedWorld);
    fn run(&mut self, action: Action, session: &SharedWorld);
    fn call(&mut self, op: u32, action: Action) -> u32;
}

/// The three queues, each locked only around its own push or pop (never across a host call: running or releasing an
/// action may post another).
#[derive(Default)]
pub struct Actions {
    queue: Mutex<VecDeque<Pending>>,
    undo: Mutex<VecDeque<HeldAction>>,
    redo: Mutex<VecDeque<HeldAction>>,
}

fn pop_front<T>(q: &Mutex<VecDeque<T>>) -> Option<T> {
    q.lock().unwrap().pop_front()
}

fn pop_back(q: &Mutex<VecDeque<HeldAction>>) -> Option<HeldAction> {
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
        push_back(&self.queue, Pending::Action(HeldAction::acquire(h, action)));
    }

    /// Transfer an initial reference directly to the queue.
    pub(crate) fn post_owned(&self, action: crate::gamecpp::game_actions_cpp_host::GameAction) {
        push_back(&self.queue, Pending::Action(HeldAction::Owned(action)));
    }

    pub(crate) fn post_lobby(&self, action: LobbyTransition) {
        push_back(&self.queue, Pending::Lobby(action));
    }

    pub(crate) fn post_sim(&self, action: crate::sim_driver::sed_run::Act) {
        push_back(&self.queue, Pending::Sim(action));
    }

    /// Keep the event's point and modifiers by value. A later drag cannot overwrite a pending order.
    pub fn post_minimap(&self, action: MinimapAction) {
        push_back(&self.queue, Pending::Minimap(action));
    }

    /// `ProcessActions`: when actions wait, under the locks, each run in turn; one not undoable released; an undoable
    /// one clears the redo list and goes on the undo list (released instead when it is the undo list's last action
    /// already), the oldest released past 100.
    pub fn process<H: ActionHost + ?Sized>(
        &self,
        h: &mut H,
        owner: &'static crate::sim_world::WorldCell,
        session: &SharedWorld,
    ) {
        if len(&self.queue) == 0 {
            return;
        }
        h.call(EE_SCREENS_ACTION_LOCK, 0);
        let last = self.undo.lock().unwrap().back().map(HeldAction::id);
        while let Some(pending) = pop_front(&self.queue) {
            let action = match pending {
                Pending::Action(action) => action,
                Pending::Sim(action) => {
                    action.run(owner, session);
                    continue;
                }
                Pending::Lobby(action) => {
                    h.lobby(action);
                    continue;
                }
                Pending::Minimap(action) => {
                    h.minimap(action, session);
                    continue;
                }
            };
            h.run(action.id(), session);
            if h.call(EE_SCREENS_ACTION_UNDOABLE, action.id()) == 0 {
                action.release(h);
                continue;
            }
            while let Some(redo) = pop_front(&self.redo) {
                redo.release(h);
            }
            if Some(action.id()) == last {
                action.release(h);
            } else {
                push_back(&self.undo, action);
                if len(&self.undo) > ACTIONS_UNDO_LIMIT {
                    if let Some(oldest) = pop_front(&self.undo) {
                        oldest.release(h);
                    }
                }
            }
        }
        h.call(EE_SCREENS_ACTION_UNLOCK, 0);
    }

    /// `Undo`: the last undoable action undone onto the redo list; `EE_SCREENS_ACTION_NONE` when there is none.
    pub fn undo<H: ActionHost + ?Sized>(&self, h: &mut H) -> i32 {
        let Some(action) = pop_back(&self.undo) else { return EE_SCREENS_ACTION_NONE };
        h.call(EE_SCREENS_ACTION_UNDO, action.id());
        push_back(&self.redo, action);
        0
    }

    /// `Redo`: the last undone action run again onto the undo list; `EE_SCREENS_ACTION_NONE` when there is none.
    pub fn redo<H: ActionHost + ?Sized>(&self, h: &mut H, session: &SharedWorld) -> i32 {
        let Some(action) = pop_back(&self.redo) else { return EE_SCREENS_ACTION_NONE };
        h.run(action.id(), session);
        push_back(&self.undo, action);
        0
    }

    /// `ClearQueue`: every action of the queue released, first to last.
    pub fn clear<H: ActionHost + ?Sized>(&self, h: &mut H, queue: Queue) {
        loop {
            let action = match queue {
                Queue::Actions => pop_front(&self.queue),
                Queue::Undo => pop_front(&self.undo).map(Pending::Action),
                Queue::Redo => pop_front(&self.redo).map(Pending::Action),
            };
            match action {
                None => break,
                Some(Pending::Action(action)) => {
                    action.release(h);
                }
                Some(Pending::Minimap(_) | Pending::Lobby(_) | Pending::Sim(_)) => {}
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

#[cfg(test)]
mod golden;
