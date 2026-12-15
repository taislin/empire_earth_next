//! Launch wait owned by the lobby. Network updates change the seated players' rows.
//! Only the end of the dedicated dispatch run can resume the game.

use super::{DialogEntry, DialogOwner, LobbyDialog, LobbyDialogKind, Slot, SlotState, DIALOG_STACK};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectLine {
    Ready,
    Searching,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectRow {
    pub slot: u8,
    pub name: String,
    pub line: ConnectLine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Launch {
    Ready,
    Cancelled,
    HostAborted,
}

pub(super) struct Wait {
    host: bool,
    rows: Vec<ConnectRow>,
    outcome: Option<Launch>,
}

impl Wait {
    fn new(host: bool, seats: Vec<Slot>) -> Self {
        let rows = seats
            .into_iter()
            .filter(|s| s.state == SlotState::Client)
            .map(|s| ConnectRow {
                slot: s.index,
                name: s.name,
                line: if s.index == 0 { ConnectLine::Ready } else { ConnectLine::Searching },
            })
            .collect();
        Self { host, rows, outcome: None }
    }

    fn ready(&self) -> bool {
        self.rows.iter().all(|r| r.line == ConnectLine::Ready)
    }

    fn push(self) {
        let dialog = LobbyDialog { kind: LobbyDialogKind::ConnectWait, title: String::new(), details: String::new() };
        DIALOG_STACK.with(|s| s.borrow_mut().push(DialogEntry { dialog, owner: DialogOwner::Connect(self) }));
    }

    fn update(&mut self, slot: u8, connected: bool) -> Option<Launch> {
        let row = self.rows.iter_mut().find(|r| r.slot == slot)?;
        row.line = if connected { ConnectLine::Ready } else { ConnectLine::Failed };
        self.ready().then_some(Launch::Ready)
    }
}

/// The host sees Abort Launch and the other players see Leave Game.
pub fn connect_dialog() -> Option<(bool, Vec<ConnectRow>)> {
    DIALOG_STACK.with(|s| match &s.borrow().last()?.owner {
        DialogOwner::Connect(wait) => Some((wait.host, wait.rows.clone())),
        _ => None,
    })
}

pub(crate) fn running() -> bool {
    DIALOG_STACK.with(|s| s.borrow().iter().any(|entry| matches!(entry.owner, DialogOwner::Connect(_))))
}

pub(crate) fn begin(host: bool, then: impl FnOnce(Launch) + Send + 'static) {
    if running() {
        return then(Launch::Cancelled);
    }
    let wait = Wait::new(host, super::slots());
    if wait.ready() {
        return then(Launch::Ready);
    }
    let ended = Box::new(move |_| then(finish()));
    if let Err(ended) = crate::lobbyrun::begin(ended) {
        return ended(-1);
    }
    wait.push();
}

fn finish() -> Launch {
    DIALOG_STACK
        .with(|s| {
            let mut stack = s.borrow_mut();
            let idx = stack.iter().position(|e| matches!(e.owner, DialogOwner::Connect(_)))?;
            let DialogOwner::Connect(wait) = stack.remove(idx).owner else { unreachable!() };
            wait.outcome
        })
        .unwrap_or(Launch::Cancelled)
}

// An operation may cover the wait. Keep the first final result until dispatch ends,
// even if more status messages arrive in the same pass.
fn change(update: impl FnOnce(&mut Wait) -> Option<Launch>) {
    let done = DIALOG_STACK.with(|s| {
        let mut stack = s.borrow_mut();
        let Some(wait) = stack.iter_mut().find_map(|entry| match &mut entry.owner {
            DialogOwner::Connect(wait) if wait.outcome.is_none() => Some(wait),
            _ => None,
        }) else {
            return false;
        };
        wait.outcome = update(wait);
        wait.outcome.is_some()
    });
    if done {
        crate::lobbyrun::exit();
    }
}

pub(crate) fn set_connected(slot: u8, connected: bool) {
    change(|wait| wait.update(slot, connected));
}

pub(crate) fn host_aborted() {
    change(|wait| (!wait.host).then_some(Launch::HostAborted));
}

pub(super) fn cancel() {
    change(|_| Some(Launch::Cancelled));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seats() -> Vec<Slot> {
        vec![
            Slot { state: SlotState::Client, name: "Host".into(), ..Slot::default() },
            Slot { index: 1, state: SlotState::Computer, ..Slot::default() },
            Slot { index: 4, state: SlotState::Client, name: "Zoë".into(), ..Slot::default() },
        ]
    }

    #[test]
    fn only_seated_clients_wait_and_a_failed_slot_can_recover() {
        let mut wait = Wait::new(true, seats());
        assert_eq!(wait.rows.len(), 2);
        assert_eq!(wait.rows[0].line, ConnectLine::Ready);
        assert_eq!(wait.rows[1], ConnectRow { slot: 4, name: "Zoë".into(), line: ConnectLine::Searching });
        assert_eq!(wait.update(1, true), None);
        assert_eq!(wait.update(4, false), None);
        assert_eq!(wait.rows[1].line, ConnectLine::Failed);
        assert_eq!(wait.update(4, true), Some(Launch::Ready));
        assert!(Wait::new(true, vec![seats().remove(0)]).ready());
    }

    #[test]
    fn launch_retains_the_first_result_until_the_loop_ends() {
        let _turn = crate::lobbyprv::tests::LOBBY.lock().unwrap_or_else(|e| e.into_inner());
        Wait::new(false, seats()).push();
        assert!(super::super::model_dialog_active());
        assert!(!connect_dialog().unwrap().0);
        host_aborted();
        set_connected(4, true);
        assert!(running());
        assert_eq!(finish(), Launch::HostAborted);
        assert!(!running());
        Wait::new(true, seats()).push();
        host_aborted();
        set_connected(4, true);
        cancel();
        assert_eq!(finish(), Launch::Ready);
        Wait::new(false, seats()).push();
        super::super::end_dialog(false);
        assert_eq!(finish(), Launch::Cancelled);
        assert_eq!(connect_dialog(), None);
    }
}
