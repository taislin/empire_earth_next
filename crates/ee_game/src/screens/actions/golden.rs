//! The action queues against the real C++: a scratch driver (`build/sc13/act_driver.cpp`) ran the unmodified
//! `EEUserInterface.cpp`'s `PostAction`, `ProcessActions`, `Undo`, `Redo` and `ClearQueue` over fake actions (each
//! run, undo and delete printed; three in four undoable), the UI copy lock and the world's write lock, on 2,000 cases
//! of one operation each (a new action posted and the poster's reference released, a live action posted again,
//! process, undo, redo, a queue cleared), printing every live action's reference count after each. The driver
//! relinked over the new unit (this module over `ee_screenscpp_action`) printed the same on seeds 1-4 (2,000 cases;
//! 20,000 on seeds 2-4). Its host log is `golden_actions.txt`: per case the operation, then the host calls `op action
//! answer` (actions by the driver's numbers). The replay runs the operations on one `Actions` over a host that checks
//! every call against the log and gives its answer.

use super::*;

const GOLDEN: &str = include_str!("../golden_actions.txt");

/// A case: its operation, the host calls, Undo's or Redo's answer.
type Case = (&'static str, Vec<[u32; 3]>, Option<&'static str>);

struct Replay<'a> {
    calls: std::slice::Iter<'a, [u32; 3]>,
    case: &'a str,
}

impl ActionHost for Replay<'_> {
    fn lobby(&mut self, _: LobbyTransition) {
        panic!("unexpected lobby transition in the toolkit replay");
    }
    fn minimap(&mut self, _: MinimapAction, _: &SharedWorld) {
        panic!("unexpected HUD event in the toolkit replay");
    }
    fn run(&mut self, action: Action, _: &SharedWorld) {
        self.call(EE_SCREENS_ACTION_RUN, action);
    }
    fn call(&mut self, op: u32, action: Action) -> u32 {
        let want = self.calls.next().unwrap_or_else(|| panic!("{}: an extra call {op} {action}", self.case));
        assert_eq!([op, action as u32], want[..2], "{}", self.case);
        want[2]
    }
}

#[test]
fn replays_the_golden() {
    // (each case: its operation, the host calls, and for Undo and Redo a `result` line)
    let mut cases: Vec<Case> = Vec::new();
    for line in GOLDEN.lines() {
        if let Some(call) = line.strip_prefix(' ') {
            let v: Vec<u32> = call.split(' ').map(|x| x.parse().unwrap()).collect();
            cases.last_mut().unwrap().1.push([v[0], v[1], v[2]]);
        } else if let Some(result) = line.strip_prefix("result ") {
            cases.last_mut().unwrap().2 = Some(result);
        } else {
            cases.push((line, Vec::new(), None));
        }
    }
    assert_eq!(cases.len(), 2000);
    let actions = Actions::new();
    let (mut repeats, mut limits, mut most) = (0, 0, 0);
    for (header, calls, result) in &cases {
        let words: Vec<&str> = header.split(' ').collect();
        let mut h = Replay { calls: calls.iter(), case: header };
        match words[2] {
            "post" => actions.post(&mut h, words[3].parse().unwrap()),
            "none" => {}
            "process" => {
                // an action posted again while last on the undo list: released, not pushed
                let last = actions.undo.lock().unwrap().back().map(HeldAction::id);
                repeats += actions
                    .queue
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|a| matches!(a,Pending::Action(value) if Some(value.id())==last))
                    .count();
                actions.process(&mut h, crate::sim_world::cell(), &Default::default());
            }
            "undo" => assert_eq!(Some(actions.undo(&mut h).to_string().as_str()), *result, "{header}"),
            "redo" => {
                assert_eq!(Some(actions.redo(&mut h, &Default::default()).to_string().as_str()), *result, "{header}")
            }
            "clear" => {
                let queue = match words[3] {
                    "0" => Queue::Actions,
                    "1" => Queue::Undo,
                    _ => Queue::Redo,
                };
                actions.clear(&mut h, queue);
            }
            other => panic!("{other}"),
        }
        assert!(h.calls.next().is_none(), "{header}: calls left");
        limits += (actions.len(Queue::Undo) == ACTIONS_UNDO_LIMIT) as u32;
        most = most.max(actions.len(Queue::Undo));
    }
    assert!(repeats > 5 && limits > 20 && most == ACTIONS_UNDO_LIMIT, "{repeats} {limits} {most}");
}

/// A host that records the calls; every action undoable.
#[derive(Default)]
struct Record(Vec<(u32, Action)>, Vec<(usize, MinimapAction)>, Vec<(usize, LobbyTransition)>, Vec<f32>);

impl ActionHost for Record {
    fn lobby(&mut self, action: LobbyTransition) {
        self.2.push((self.0.len(), action));
    }
    fn minimap(&mut self, action: MinimapAction, session: &SharedWorld) {
        self.3.push(session.camera.zoom());
        self.1.push((self.0.len(), action));
    }
    fn run(&mut self, action: Action, session: &SharedWorld) {
        self.3.push(session.camera.zoom());
        self.call(EE_SCREENS_ACTION_RUN, action);
    }
    fn call(&mut self, op: u32, action: Action) -> u32 {
        self.0.push((op, action));
        (op == EE_SCREENS_ACTION_UNDOABLE) as u32
    }
}

#[test]
fn minimap_and_game_actions_read_the_dispatch_session_including_redo() {
    let actions = Actions::new();
    let mut host = Record::default();
    let first = SharedWorld::default();
    let second = SharedWorld::default();
    first.camera.set_zoom(0.25);
    second.camera.set_zoom(0.75);
    actions.post_minimap(MinimapAction::Camera(Ge2DPoint { x: 1., y: 2. }));
    actions.post(&mut host, 5);
    actions.process(&mut host, crate::sim_world::cell(), &first);
    assert_eq!(actions.undo(&mut host), 0);
    assert_eq!(actions.redo(&mut host, &second), 0);
    assert_eq!(host.3, [0.25, 0.25, 0.75]);
}

#[test]
fn undo_and_redo_move_an_action_between_the_lists() {
    let actions = Actions::new();
    let mut h = Record::default();
    assert_eq!(actions.undo(&mut h), EE_SCREENS_ACTION_NONE);
    actions.post(&mut h, 5);
    actions.process(&mut h, crate::sim_world::cell(), &Default::default());
    assert_eq!(actions.undo(&mut h), 0);
    assert_eq!((actions.len(Queue::Undo), actions.len(Queue::Redo)), (0, 1));
    assert_eq!(actions.redo(&mut h, &Default::default()), 0);
    assert_eq!((actions.len(Queue::Undo), actions.len(Queue::Redo)), (1, 0));
    assert_eq!(h.0.last(), Some(&(EE_SCREENS_ACTION_RUN, 5)));
}

#[test]
fn nothing_queued_takes_no_lock() {
    let actions = Actions::new();
    let mut h = Record::default();
    actions.process(&mut h, crate::sim_world::cell(), &Default::default());
    assert!(h.0.is_empty());
}

#[test]
fn minimap_input_keeps_each_point_in_queue_order_under_the_game_lock() {
    let actions = Actions::new();
    let mut h = Record::default();
    let order = MinimapAction::Order { point: Ge2DPoint { x: 5.0, y: 7.0 }, modifiers: 3 };
    let drag = MinimapAction::Camera(Ge2DPoint { x: 11.0, y: 19.0 });
    actions.post_minimap(order);
    actions.post(&mut h, 9);
    actions.post_minimap(drag);
    assert_eq!(actions.len(Queue::Actions), 3);
    actions.process(&mut h, crate::sim_world::cell(), &Default::default());
    assert_eq!(
        h.0,
        [
            (EE_SCREENS_ACTION_REFERENCE, 9),
            (EE_SCREENS_ACTION_LOCK, 0),
            (EE_SCREENS_ACTION_RUN, 9),
            (EE_SCREENS_ACTION_UNDOABLE, 9),
            (EE_SCREENS_ACTION_UNLOCK, 0)
        ]
    );
    assert_eq!(h.1, [(2, order), (4, drag)]);
    assert_eq!(actions.len(Queue::Undo), 1);
    actions.post_minimap(order);
    actions.clear(&mut h, Queue::Actions);
    actions.process(&mut h, crate::sim_world::cell(), &Default::default());
    assert_eq!(h.1.len(), 2);
    assert_eq!(h.0.len(), 5);
}

#[test]
fn transferred_save_action_is_released_once_even_if_never_run() {
    use crate::gamecpp::game_actions_cpp_host::{with_fields, GameAction};
    let actions = Actions::new();
    let mut host = Record::default();
    let save = || GameAction::new(crate::screens::game_actions::EE_SCREENS_GA_SAVE_GAME);
    let canceled = save();
    let canceled_id = canceled.handle();
    actions.post_owned(canceled);
    actions.clear(&mut host, Queue::Actions);
    assert!(host.0.is_empty());
    assert!(with_fields(canceled_id, |_| ()).is_none());
    let accepted = save();
    let accepted_id = accepted.handle();
    actions.post_owned(accepted);
    actions.process(&mut host, crate::sim_world::cell(), &Default::default());
    assert_eq!(actions.undo(&mut host), 0);
    assert!(with_fields(accepted_id, |_| ()).is_some());
    actions.clear(&mut host, Queue::Redo);
    assert!(with_fields(accepted_id, |_| ()).is_none());
    assert!(host.0.contains(&(EE_SCREENS_ACTION_RUN, accepted_id)));
    assert!(!host.0.iter().any(|(op, _)| matches!(*op, EE_SCREENS_ACTION_REFERENCE | EE_SCREENS_ACTION_DEREFERENCE)));
}

#[test]
fn lobby_transitions_run_in_order_and_are_cancellable_without_reference_counts() {
    let actions = Actions::new();
    let mut h = Record::default();
    actions.post_lobby(LobbyTransition::Open);
    actions.post_lobby(LobbyTransition::StartHostedGame);
    actions.process(&mut h, crate::sim_world::cell(), &Default::default());
    assert_eq!(h.0, [(EE_SCREENS_ACTION_LOCK, 0), (EE_SCREENS_ACTION_UNLOCK, 0)]);
    assert_eq!(h.2, [(1, LobbyTransition::Open), (1, LobbyTransition::StartHostedGame)]);
    assert_eq!(actions.len(Queue::Undo), 0);
    actions.post_lobby(LobbyTransition::ReturnFromGame);
    actions.clear(&mut h, Queue::Actions);
    actions.process(&mut h, crate::sim_world::cell(), &Default::default());
    assert_eq!(h.2.len(), 2);
    assert_eq!(h.0.len(), 2);
}

#[test]
fn clearing_a_pending_editor_step_disconnects_its_reply_without_dispatch() {
    use crate::sim_driver::sed_run::Act;
    use std::sync::{mpsc, Arc};
    let actions = Actions::new();
    let waiting = Arc::new(());
    let (reply, result) = mpsc::channel();
    actions.post_sim(Act::Step { words: vec!["form".into()], reply, waiting: Arc::downgrade(&waiting) });
    let mut h = Record::default();
    actions.clear(&mut h, Queue::Actions);
    assert_eq!(result.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    assert!(h.0.is_empty());
}

#[test]
fn posted_pause_survives_the_poster_until_run_or_cancellation() {
    use crate::gamecpp::game_actions_cpp_host::{ga_new, release, retain, with_fields};
    use crate::screens::game_actions::EE_SCREENS_GA_PAUSE;
    struct PauseHost {
        ran: bool,
    }
    impl ActionHost for PauseHost {
        fn lobby(&mut self, _: LobbyTransition) {
            unreachable!()
        }
        fn minimap(&mut self, _: MinimapAction, _: &SharedWorld) {
            unreachable!()
        }
        fn run(&mut self, action: Action, _: &SharedWorld) {
            self.call(EE_SCREENS_ACTION_RUN, action);
        }
        fn call(&mut self, op: u32, action: Action) -> u32 {
            match op {
                EE_SCREENS_ACTION_REFERENCE => retain(action),
                EE_SCREENS_ACTION_DEREFERENCE => release(action),
                EE_SCREENS_ACTION_RUN => {
                    assert_eq!(with_fields(action, |f| f.mKind), Some(EE_SCREENS_GA_PAUSE));
                    assert!(!self.ran);
                    self.ran = true;
                }
                EE_SCREENS_ACTION_LOCK | EE_SCREENS_ACTION_UNLOCK | EE_SCREENS_ACTION_UNDOABLE => (),
                _ => unreachable!(),
            }
            0
        }
    }
    for run in [false, true] {
        let actions = Actions::new();
        let mut host = PauseHost { ran: false };
        let pause = ga_new(EE_SCREENS_GA_PAUSE);
        actions.post(&mut host, pause);
        release(pause);
        assert!(with_fields(pause, |_| ()).is_some());
        if run {
            actions.process(&mut host, crate::sim_world::cell(), &Default::default());
        } else {
            actions.clear(&mut host, Queue::Actions);
        }
        assert_eq!(host.ran, run);
        assert!(with_fields(pause, |_| ()).is_none());
    }
}
