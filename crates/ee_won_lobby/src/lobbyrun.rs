//! The lobby runs on the game pump. Closing a prompt, leaving the lobby or
//! starting a game requests an exit. The continuation runs after the current
//! dispatch pass so it can safely open the next screen.

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonRunOp {
    HasData = 5,
    /// `LOBBY_SOUND(LobbyGlobal_LobbyMusic_Sound)->Stop()`.
    MusicStop = 10,
    /// `LOBBY_SOUND(LobbyGlobal_SierraLogon_Sound)->Stop()`.
    LogonSoundStop,
    /// `LobbyGetNumPingsToDo()`.
    PingsToDo,
    /// `LobbyKillPings(1)`.
    KillPings,
    /// `LobbyNetSuspend()`.
    NetSuspend,
    /// `LobbyGetLobbyMusic()`.
    MusicOn,
    /// `LOBBY_SOUND(LobbyGlobal_LobbyMusic_Sound)->Resume()`.
    MusicResume,
    /// `LobbyNetResume()`.
    NetResume,
    /// `gLobbyData->mInitLogic->Init()`.
    InitLogicInit,
}

/// The calls in.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonRunCall {
    /// `LobbyExit(a)`.
    Exit = 2,
    /// `LobbySuspend()`.
    Suspend,
    /// `LobbyResume()`.
    Resume,
    /// `LobbyStart()`.
    Start,
}

use crate::lobbyprv::{ee_won_lobbyprv_get as get, ee_won_lobbyprv_set as set, EeWonLobbyPrvField as F};
use EeWonRunOp as Op;

fn call(call: EeWonRunCall, a: isize, op: &dyn Fn(Op) -> isize) -> isize {
    // The game dispatches music and logon sounds through the loaded lobby resources.
    let on = |o: Op| {
        use crate::resource::EeWonLobbyRes as R;
        use ee_won_core::sound::SoundCall as SC;
        let (row, call) = match o {
            Op::MusicStop => (R::LobbyGlobal_LobbyMusic_Sound, SC::Stop),
            Op::MusicResume => (R::LobbyGlobal_LobbyMusic_Sound, SC::Resume),
            Op::LogonSoundStop => (R::LobbyGlobal_SierraLogon_Sound, SC::Stop),
            _ => return op(o),
        };
        if !ee_won_core::game::is_game() {
            return op(o);
        }
        crate::eesound::res_sound(row, call, 0)
    };
    match call {
        EeWonRunCall::Exit => {
            if on(Op::HasData) == 0 {
                return 0;
            }
            set(F::LobbyStatus, a as i32 as i64);
            if get(F::RunMode) != 0 {
                exit();
            }
            0
        }
        EeWonRunCall::Suspend => {
            if on(Op::HasData) == 0 {
                return 0;
            }
            set(F::Suspended, 1);
            on(Op::MusicStop);
            on(Op::LogonSoundStop);
            if on(Op::PingsToDo) as i32 > 0 {
                on(Op::KillPings);
            }
            on(Op::NetSuspend);
            0
        }
        EeWonRunCall::Resume => {
            if on(Op::HasData) == 0 {
                return 0;
            }
            set(F::Suspended, 0);
            if on(Op::MusicOn) != 0 {
                on(Op::MusicResume);
            }
            on(Op::NetResume);
            0
        }
        EeWonRunCall::Start => {
            if on(Op::HasData) == 0 {
                return 0;
            }
            set(F::Suspended, 0);
            on(Op::InitLogicInit);
            0
        }
    }
}

/// The active lobby provides ping logic and session state.
fn game_run_op(o: Op) -> Option<isize> {
    use crate::lobbyprv::{logic_call, Logic};
    use crate::logics::EeWonLogicCall as LC;
    match o {
        Op::PingsToDo => logic_call(Logic::Ping, LC::PingNumToDo, 0, 0, 0).map(|r| r as i32 as isize),
        Op::KillPings => logic_call(Logic::Ping, LC::PingKill, 0, 0, 0).map(|_| 0),
        _ => crate::gameprv::run_op(o),
    }
}

pub(crate) fn exit_with_status(status: i32) {
    call(EeWonRunCall::Exit, status as isize, &|op| game_run_op(op).unwrap_or(0));
}

// Exit takes effect after the current callback. The continuation can start a new run.
struct Run {
    exiting: bool,
    ended: Box<dyn FnOnce(i32) + Send>,
}

static ACTIVE: std::sync::Mutex<Option<Run>> = std::sync::Mutex::new(None);

fn active() -> std::sync::MutexGuard<'static, Option<Run>> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the game pump should route input through the lobby, including the launch dialog.
pub fn driving() -> bool {
    active().is_some()
}

pub(crate) fn begin(ended: Box<dyn FnOnce(i32) + Send>) -> Result<(), Box<dyn FnOnce(i32) + Send>> {
    let mut slot = active();
    if slot.is_some() {
        return Err(ended);
    }
    *slot = Some(Run { exiting: false, ended });
    Ok(())
}

pub(crate) fn running() -> bool {
    active().as_ref().is_some_and(|run| !run.exiting)
}

pub(crate) fn exit() {
    if let Some(run) = active().as_mut() {
        run.exiting = true;
    }
}

/// Observe input before iced handles it, including input consumed by a prompt.
pub fn observe_input(event: &ee_base::plat_ui::event::PlatInputEvent, modifiers: u32) {
    use crate::lobbyqueue::{observe_input, Interaction};
    use ee_base::plat_ui::event::*;
    match event.event_type {
        PLAT_EVENT_QUIT | PLAT_EVENT_CLOSE => exit(),
        PLAT_EVENT_KEY_DOWN | PLAT_EVENT_KEY_UP => observe_input(Interaction::Key(modifiers)),
        PLAT_EVENT_FOCUS_LOST => observe_input(Interaction::FocusLost),
        PLAT_EVENT_MOUSE_MOVE
        | PLAT_EVENT_MOUSE_DOWN
        | PLAT_EVENT_MOUSE_UP
        | PLAT_EVENT_MOUSE_WHEEL
        | PLAT_EVENT_TEXT
        | PLAT_EVENT_TEXT_EDITING => observe_input(Interaction::PointerOrText),
        _ => {}
    }
}

/// The game pump calls this after routing platform events to the active screen.
pub fn dispatch() {
    crate::lobbyqueue::pump();
    finish_pass();
}

fn finish_pass() {
    let run = {
        let mut slot = active();
        if !slot.as_ref().is_some_and(|run| run.exiting) {
            return;
        }
        slot.take().unwrap()
    };
    (run.ended)(0);
}

/// Startup failed before a lobby singleton or resource-backed controls were available.
/// Closing this prompt exits the same dispatch queue as a normal lobby run.
fn show_startup_error(details: String) {
    use crate::lanview::{ask_prompt, LobbyDialog, LobbyDialogKind};
    let dialog = LobbyDialog { kind: LobbyDialogKind::StartupError, title: "Lobby Error".into(), details };
    ask_prompt(dialog, |_| exit());
}

/// Begin a driven lobby run. Initialization errors return zero after dismissal.
pub fn begin_game_run(then: Box<dyn FnOnce(isize) + Send>) {
    if driving() {
        // A rejected nested run must not reset the active lobby or cancel its dialog.
        return then(0);
    }
    if let Some(details) = crate::gameprv::init_error() {
        let ended = Box::new(move |_| {
            crate::lanview::cancel_input_dialogs();
            then(0);
        });
        match begin(ended) {
            Ok(()) => show_startup_error(details),
            Err(ended) => ended(0),
        }
        return;
    }
    if game_run_op(Op::HasData).unwrap_or(0) == 0 {
        return then(0);
    }
    set(F::LobbyStatus, 0);
    set(F::RunMode, 1);
    set(F::Suspended, 0);
    let ended = Box::new(move |_| {
        crate::lanview::cancel_input_dialogs();
        let has_data = game_run_op(Op::HasData).unwrap_or(0) != 0;
        then(if has_data { get(F::LobbyStatus) as i32 as isize } else { 0 });
    });
    if let Err(ended) = begin(ended) {
        // A nested run would replace the existing continuation.
        ended(-1);
    }
}

/// Start, suspend or resume the lobby from the game.
pub fn game_run(run: EeWonRunCall) -> isize {
    call(run, 0, &|op| game_run_op(op).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn startup_error_keeps_the_run_alive_until_dismissed() {
        use crate::lanview::{active_dialog, end_dialog, LobbyDialogKind};
        let _turn = crate::lobbyprv::tests::LOBBY.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(begin(Box::new(move |result| tx.send(result).unwrap())).is_ok());
        show_startup_error("Could not load the lobby".into());
        finish_pass();
        assert!(driving());
        let dialog = active_dialog().unwrap();
        assert_eq!(dialog.kind, LobbyDialogKind::StartupError);
        assert_eq!(dialog.title, "Lobby Error");
        assert_eq!(dialog.details, "Could not load the lobby");
        end_dialog(true);
        assert!(active_dialog().is_none());
        finish_pass();
        assert_eq!(rx.try_recv(), Ok(0));
        assert!(!driving());
    }

    #[test]
    fn the_lobby_releases_the_run_before_starting_the_launch_wait() {
        let _turn = crate::lobbyprv::tests::LOBBY.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(begin(Box::new(move |_| {
            assert!(!driving());
            assert!(begin(Box::new(move |result| tx.send(result).unwrap())).is_ok());
        }))
        .is_ok());
        assert!(begin(Box::new(|_| panic!())).is_err());
        finish_pass();
        assert!(running());
        exit();
        assert!(driving());
        assert!(!running());
        finish_pass();
        assert!(running());
        assert!(rx.try_recv().is_err());
        let mut close = ee_base::plat_ui::event::PlatInputEvent::zeroed();
        close.event_type = ee_base::plat_ui::event::PLAT_EVENT_CLOSE;
        observe_input(&close, 0);
        finish_pass();
        assert!(!driving());
        assert_eq!(rx.try_recv(), Ok(0));
    }

    fn run(c: EeWonRunCall, a: isize, answer: &dyn Fn(Op) -> isize) -> (isize, Vec<String>) {
        let log = RefCell::new(Vec::new());
        let op = |o: Op| {
            log.borrow_mut().push(format!("{o:?}"));
            answer(o)
        };
        // the run state is lobbyprv.rs's process-wide state: wait out its tests that make a lobby
        let _turn = crate::lobbyprv::tests::LOBBY.lock().unwrap_or_else(|e| e.into_inner());
        crate::lobbyprv::tests::no_lobby();
        let r = call(c, a, &op);
        (r, log.into_inner())
    }

    #[test]
    fn a_nested_start_does_not_cancel_the_active_dialog() {
        let _turn = crate::lobbyprv::tests::LOBBY.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(begin(Box::new(|_| {})).is_ok());
        show_startup_error("Load failed".into());
        begin_game_run(Box::new(move |status| tx.send(status).unwrap()));
        assert_eq!(rx.try_recv(), Ok(0));
        assert!(crate::lanview::active_dialog().is_some());
        assert!(running());
        crate::lanview::end_dialog(true);
        finish_pass();
        assert!(!driving());
    }

    #[test]
    fn exit_sets_the_status_before_the_active_run_ends() {
        let _turn = crate::lobbyprv::tests::LOBBY.lock().unwrap_or_else(|e| e.into_inner());
        crate::lobbyprv::tests::make_lobby();
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(begin(Box::new(move |_| tx.send(get(F::LobbyStatus)).unwrap())).is_ok());
        set(F::RunMode, 1);
        call(EeWonRunCall::Exit, 3, &|op| isize::from(op == Op::HasData));
        assert!(!running());
        assert!(rx.try_recv().is_err());
        finish_pass();
        assert_eq!(rx.try_recv(), Ok(3));
        crate::lobbyprv::tests::no_lobby();
    }

    #[test]
    fn exit_suspend_resume_start() {
        let (_, log) = run(EeWonRunCall::Exit, 3, &|o| (o == Op::HasData) as isize);
        assert_eq!(log, ["HasData"]);
        let (_, log) = run(EeWonRunCall::Suspend, 0, &|o| match o {
            Op::HasData => 1,
            Op::PingsToDo => 2,
            _ => 0,
        });
        assert_eq!(log[4..], ["KillPings", "NetSuspend"]);
        let (_, log) = run(EeWonRunCall::Resume, 0, &|o| matches!(o, Op::HasData | Op::MusicOn) as isize);
        assert_eq!(log[1..], ["MusicOn", "MusicResume", "NetResume"]);
        let (_, log) = run(EeWonRunCall::Start, 0, &|o| (o == Op::HasData) as isize);
        assert_eq!(log[1..], ["InitLogicInit"]);
        assert_eq!(run(EeWonRunCall::Start, 0, &|_| 0).1, ["HasData"]);
    }
}
