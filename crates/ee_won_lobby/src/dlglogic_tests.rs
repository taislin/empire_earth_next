use super::*;
use std::cell::RefCell;

// ---- unit tests over a recording host

type Rec = (u32, isize, isize, isize, isize);

thread_local! {
    static OPS: RefCell<Vec<Rec>> = const { RefCell::new(Vec::new()) };
    static ANSWERS: RefCell<Vec<(u32, isize)>> = const { RefCell::new(Vec::new()) };
}

fn rec_host(_l: *mut c_void, op: EeWonDlgLogicOp, a: isize, b: isize, c: isize, d: isize) -> isize {
    OPS.with(|o| o.borrow_mut().push((op as u32, a, b, c, d)));
    ANSWERS.with(|x| x.borrow().iter().find(|(o, _)| *o == op as u32).map(|(_, r)| *r).unwrap_or(0))
}

fn with_answers(answers: &[(EeWonDlgLogicOp, isize)]) -> EeWonDlgLogic {
    OPS.with(|o| o.borrow_mut().clear());
    ANSWERS.with(|x| *x.borrow_mut() = answers.iter().map(|(o, r)| (*o as u32, *r)).collect());
    EeWonDlgLogic::new(std::ptr::null_mut(), Some(rec_host))
}

fn ops() -> Vec<u32> {
    OPS.with(|o| o.borrow().iter().map(|x| x.0).collect())
}
#[test]
fn model_notice_and_question_resume_in_order_without_a_toolkit_window() {
    use crate::lanview::{active_dialog, dialog_depth, end_dialog, model_dialog_active, LobbyDialog, LobbyDialogKind};
    let logic = Arc::new(with_answers(&[(Op::SoundEffects, 1)]));
    let (tx, rx) = std::sync::mpsc::channel();
    let resumed = tx.clone();
    let status = logic.clone();
    let notice = LobbyDialog { kind: LobbyDialogKind::MessageBox, title: "Join".into(), details: "Denied".into() };
    logic.begin_notice(
        notice.clone(),
        true,
        Box::new(move || {
            assert!(!status.status_visible.load(Ordering::Relaxed));
            resumed.send("closed").unwrap();
        }),
    );
    assert_eq!(active_dialog(), Some(notice.clone()));
    assert!(model_dialog_active());
    let skipped = tx.clone();
    logic.begin_notice(notice.clone(), true, Box::new(move || skipped.send("skipped").unwrap()));
    assert_eq!(rx.try_recv().unwrap(), "skipped");
    assert_eq!(dialog_depth(), 1);
    for accepted in [false, true] {
        let result = tx.clone();
        logic.begin_question(
            LobbyDialog { kind: LobbyDialogKind::YesNo, title: "Leave?".into(), details: String::new() },
            Box::new(move |yes| result.send(if yes { "yes" } else { "no" }).unwrap()),
        );
        assert_eq!(dialog_depth(), 2);
        end_dialog(accepted);
        assert_eq!(rx.try_recv().unwrap(), if accepted { "yes" } else { "no" });
        assert_eq!(active_dialog(), Some(notice.clone()));
    }
    end_dialog(false);
    assert_eq!(rx.try_recv().unwrap(), "closed");
    assert_eq!(dialog_depth(), 0);
    assert_eq!(ops().iter().filter(|&&o| o == Op::PlayErrorSound as u32).count(), 3);
}

#[test]
fn a_suspended_lobby_skips_its_model_notice() {
    let logic = Arc::new(with_answers(&[(Op::LobbySuspended, 1)]));
    let (tx, rx) = std::sync::mpsc::channel();
    let notice = crate::lanview::LobbyDialog::message(0, 0);
    logic.begin_notice(notice, false, Box::new(move || tx.send(()).unwrap()));
    rx.try_recv().unwrap();
    assert_eq!(crate::lanview::dialog_depth(), 0);
    assert_eq!(ops(), [Op::LobbySuspended as u32]);
}

fn wait_model() -> crate::lanview::LobbyDialog {
    crate::lanview::LobbyDialog {
        kind: crate::lanview::LobbyDialogKind::StatusWait { cancelable: true },
        title: "Joining".into(),
        details: "Waiting for reply".into(),
    }
}

#[test]
fn model_wait_cancel_releases_the_held_operation_once() {
    use crate::lanview::{active_dialog, end_dialog};
    let logic = Arc::new(with_answers(&[(Op::OpGetStatus, WS_PENDING as isize)]));
    let (tx, rx) = std::sync::mpsc::channel();
    let wait = ee_won_net::rc::WonObj::from_addr(0x4000);
    logic.begin_op_with_status(wait, wait_model(), 1, 500, Box::new(move || tx.send(()).unwrap()));
    assert_eq!(active_dialog(), Some(wait_model()));
    assert!(rx.try_recv().is_err());
    end_dialog(false);
    rx.try_recv().unwrap();
    assert!(logic.status_cancelled.load(Ordering::Relaxed));
    assert!(!logic.status_visible.load(Ordering::Relaxed));
    logic.status_op_complete(wait.addr() as isize);
    assert_eq!(active_dialog(), None);
    for op in [Op::RunOp, Op::OpKill, Op::ReleaseOp] {
        assert_eq!(ops().iter().filter(|&&o| o == op as u32).count(), 1);
    }
}

#[test]
fn model_wait_completion_does_not_close_a_covering_prompt() {
    use crate::lanview::{active_dialog, ask_input, dialog_depth, end_dialog, LobbyDialogKind};
    let logic = Arc::new(with_answers(&[(Op::OpGetStatus, WS_SUCCESS as isize)]));
    let (tx, rx) = std::sync::mpsc::channel();
    let wait = ee_won_net::rc::WonObj::from_addr(0x4000);
    logic.begin_op_with_status(wait, wait_model(), 1, 500, Box::new(move || tx.send(()).unwrap()));
    ask_input(LobbyDialogKind::LanName, |_| {});
    logic.status_op_complete(0x4010);
    assert_eq!(dialog_depth(), 2);
    logic.status_op_complete(wait.addr() as isize);
    rx.try_recv().unwrap();
    assert_eq!(dialog_depth(), 1);
    assert_eq!(active_dialog().unwrap().kind, LobbyDialogKind::LanName);
    assert!(!ops().contains(&(Op::OpKill as u32)));
    end_dialog(false);
}

#[test]
fn model_wait_obeys_auto_close_modes_and_keeps_error_results_for_acknowledgement() {
    use crate::lanview::{active_dialog, end_dialog, LobbyDialogKind};
    for (mode, status, closes) in [(0, 0, false), (1, -2811, false), (2, -2811, true)] {
        let logic = Arc::new(with_answers(&[(Op::OpGetStatus, status), (Op::SoundEffects, 1)]));
        let (tx, rx) = std::sync::mpsc::channel();
        let wait = ee_won_net::rc::WonObj::from_addr(0x4000);
        logic.begin_op_with_status(wait, wait_model(), mode, 500, Box::new(move || tx.send(()).unwrap()));
        logic.status_op_complete(wait.addr() as isize);
        if !closes {
            let dialog = active_dialog().unwrap();
            assert_eq!(dialog.kind, LobbyDialogKind::MessageBox);
            assert_eq!(dialog.title, "Joining");
            assert_ne!(dialog.details, wait_model().details);
            assert!(rx.try_recv().is_err());
            end_dialog(false);
        }
        rx.try_recv().unwrap();
        assert_eq!(active_dialog(), None);
        assert_eq!(ops().contains(&(Op::PlayErrorSound as u32)), !closes && status != 0);
    }
}
