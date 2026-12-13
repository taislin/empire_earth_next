//! The request lives with one dialog. Only the chosen answer crosses the UI thread's close queue.

use super::{DLG_CALLBACK_EDIT_TEXT, DLG_CALLBACK_FIRST, DLG_CALLBACK_SECOND};
use crate::iced_ui::nav::DeleteFile;
use crate::screens::lobby_form::LobbyPlayer;

/// A pending save owns its initial reference. Messages and editor actions have
/// distinct owners, each responsible for releasing its own payload.
pub(crate) enum PendingSave {
    Message(ee_net::net::server::OwnedMessage),
    Action(crate::gamecpp::game_actions_cpp_host::GameAction),
}

pub(crate) struct SaveSlot(std::sync::Mutex<Option<PendingSave>>);

impl SaveSlot {
    pub(crate) const fn new() -> Self {
        Self(std::sync::Mutex::new(None))
    }

    pub(crate) fn set(&self, save: PendingSave) {
        let previous = self.0.lock().unwrap().replace(save);
        drop(previous);
    }

    pub(crate) fn take(&self) -> Option<PendingSave> {
        self.0.lock().unwrap().take()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScreenAnswer {
    NoCustomCampaigns,
    CloseCampaign,
    RestoreDefaults,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Question {
    Options(u32),
    Campaign(u32),
    Scenario(u32),
    Civilization { which: i64, form: usize },
}

pub(crate) enum Answer {
    Screen(ScreenAnswer),
    Save(PendingSave),
    Localization(crate::screens::editor_selt::Localization),
    Question(Question),
    Boot { player: LobbyPlayer, accepted: bool },
    // Plain message handlers receive an empty slice. Edit answers own their line through delivery.
    Handler(fn(&[u8]), Vec<u8>),
    Delete(DeleteFile),
}

enum Choices {
    Buttons([Option<Answer>; 2]),
    Boot(LobbyPlayer),
}

pub(crate) struct Request {
    pub(crate) message: Vec<u8>,
    choices: Choices,
    // The routes from dialog::show, in control order (label, OK/Yes, No, Cancel).
    buttons: [u32; 4],
}

impl Request {
    pub(crate) fn new(message: Vec<u8>, answers: [Option<Answer>; 2]) -> Self {
        Self { message, choices: Choices::Buttons(answers), buttons: [0; 4] }
    }

    pub(crate) fn boot(message: &[u8], player: LobbyPlayer) -> Self {
        Self { message: message.to_vec(), choices: Choices::Boot(player), buttons: [0; 4] }
    }

    pub(crate) fn screen(message: &[u8], action: Option<ScreenAnswer>) -> Self {
        Self::new(message.to_vec(), [action.map(Answer::Screen), None])
    }

    pub(crate) fn button(&mut self, control: u32, packed: u32) {
        self.buttons[control as usize] = packed & 3;
    }

    /// Consume the request even on a programmatic close. An edit answer owns its NUL-terminated line
    /// until the posted callback has run, independently of the lifetime of the edit control.
    pub(crate) fn finish(self, pressed: Option<usize>, edit: impl FnOnce() -> Vec<u8>) -> Option<Answer> {
        let route = *self.buttons.get(pressed?)?;
        match (self.choices, route) {
            (Choices::Boot(player), DLG_CALLBACK_FIRST | DLG_CALLBACK_SECOND) => {
                Some(Answer::Boot { player, accepted: route == DLG_CALLBACK_FIRST })
            }
            (Choices::Buttons([yes, _]), DLG_CALLBACK_FIRST) => yes,
            (Choices::Buttons([_, no]), DLG_CALLBACK_SECOND) => no,
            (Choices::Buttons([Some(Answer::Handler(handler, _)), _]), DLG_CALLBACK_EDIT_TEXT) => {
                Some(Answer::Handler(handler, ee_base::plat_ui::font::c_terminated(&edit())))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::dialog::*;

    fn callback(_: &[u8]) {}

    impl DialogHost for Request {
        fn call(&mut self, op: u32, a: u32, b: u32) -> u32 {
            if op == EE_SCREENS_DLG_BUTTON {
                self.button(a, b);
            }
            0
        }
    }

    fn request(data: [u32; 2]) -> Request {
        Request::new(b"test".to_vec(), data.map(|event| Some(Answer::Question(Question::Campaign(event)))))
    }

    #[test]
    fn stacked_boot_questions_keep_their_own_player_even_when_closed_out_of_order() {
        let prompt = |slot, name: &[u8]| {
            let mut p = LobbyPlayer::default();
            p.r.slot = slot;
            p.name = name.to_vec();
            let mut r = Request::boot(b"Boot?", p);
            show(&mut r, EE_SCREENS_DIALOG_QUESTION, 1, false);
            r
        };
        let first = prompt(3, b"Alice");
        let second = prompt(7, b"Bob");
        assert!(prompt(1, b"cancel").finish(None, || unreachable!()).is_none());
        let Some(Answer::Boot { player, accepted: false }) = second.finish(Some(2), || unreachable!()) else {
            panic!()
        };
        assert_eq!((player.r.slot, player.name), (7, b"Bob".to_vec()));
        let Some(Answer::Boot { player, accepted: true }) = first.finish(Some(1), || unreachable!()) else { panic!() };
        assert_eq!((player.r.slot, player.name), (3, b"Alice".to_vec()));
    }

    #[test]
    fn civilization_question_retains_the_specific_form_only_on_yes() {
        let question = Question::Civilization { which: 1, form: 77 };
        for pressed in [Some(1), Some(2), None] {
            let mut r = Request::new(b"Delete?".to_vec(), [Some(Answer::Question(question)), None]);
            show(&mut r, EE_SCREENS_DIALOG_QUESTION, 1, false);
            let answer = r.finish(pressed, || unreachable!());
            if pressed == Some(1) {
                assert!(matches!(answer,Some(Answer::Question(q)) if q==question));
            } else {
                assert!(answer.is_none());
            }
        }
    }

    #[test]
    fn only_acknowledgment_or_yes_delivers_the_screen_action() {
        use ScreenAnswer::*;
        for (kind, action) in [
            (EE_SCREENS_DIALOG_MESSAGE, NoCustomCampaigns),
            (EE_SCREENS_DIALOG_MESSAGE, CloseCampaign),
            (EE_SCREENS_DIALOG_QUESTION, RestoreDefaults),
        ] {
            for pressed in [None, Some(1), Some(2)] {
                let mut r = Request::screen(b"prompt", Some(action));
                show(&mut r, kind, 1, kind == EE_SCREENS_DIALOG_MESSAGE);
                let result = r.finish(pressed, || unreachable!());
                if pressed == Some(1) {
                    assert!(matches!(result, Some(Answer::Screen(a)) if a == action));
                } else {
                    assert!(result.is_none());
                }
            }
        }
    }

    #[test]
    fn dialog_answers_belong_to_their_own_request() {
        let mut one = request([1, 2]);
        let mut two = request([3, 4]);
        show(&mut one, EE_SCREENS_DIALOG_QUESTION, 1, false);
        show(&mut two, EE_SCREENS_DIALOG_YES_NO_CANCEL, 1, false);
        assert!(matches!(two.finish(Some(2), || unreachable!()), Some(Answer::Question(Question::Campaign(4)))));
        assert!(matches!(one.finish(Some(1), || unreachable!()), Some(Answer::Question(Question::Campaign(1)))));
        for (kind, pressed, fires) in [
            (EE_SCREENS_DIALOG_YES_NO_CANCEL, Some(3), false),
            (EE_SCREENS_DIALOG_QUESTION, None, false),
            (EE_SCREENS_DIALOG_CANCEL, Some(3), true),
            (EE_SCREENS_DIALOG_MESSAGE, Some(1), true),
        ] {
            let mut r = request([1, 2]);
            show(&mut r, kind, 1, true);
            assert_eq!(r.finish(pressed, || unreachable!()).is_some(), fires);
        }
    }

    #[test]
    fn dialog_password_answer_owns_the_line_at_close() {
        let mut request = Request::new(b"test".to_vec(), [Some(Answer::Handler(callback, Vec::new())), None]);
        show(&mut request, EE_SCREENS_DIALOG_PASSWORD, 1, true);
        assert_eq!(request.message, b"test");
        let Some(Answer::Handler(handler, line)) = request.finish(Some(1), || b"typed".to_vec()) else { panic!() };
        assert!(std::ptr::fn_addr_eq(handler, callback as fn(&[u8])));
        assert_eq!(line, b"typed\0");
    }

    #[test]
    fn overwrite_owns_each_save_until_rejected_or_delivered() {
        use crate::gamecpp::game_actions_cpp_host::{with_fields, GameAction};
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

        static MESSAGES: AtomicUsize = AtomicUsize::new(0);
        let message = || {
            PendingSave::Message(ee_net::net::server::OwnedMessage::new(7, |p| {
                assert_eq!(p, 7);
                MESSAGES.fetch_add(1, SeqCst);
            }))
        };
        let action = || {
            let a = GameAction::new(crate::screens::game_actions::EE_SCREENS_GA_SAVE_GAME);
            (a.handle(), PendingSave::Action(a))
        };
        let slot = SaveSlot::new();
        let ask = || {
            let mut r = Request::new(Vec::new(), [slot.take().map(Answer::Save), None]);
            assert!(slot.take().is_none());
            show(&mut r, EE_SCREENS_DIALOG_QUESTION, 1, false);
            r
        };
        slot.set(message());
        let (rejected, pending) = action();
        slot.set(pending);
        assert_eq!(MESSAGES.load(SeqCst), 1);
        assert!(ask().finish(Some(2), || unreachable!()).is_none());
        assert!(with_fields(rejected, |_| ()).is_none());
        slot.set(message());
        assert!(ask().finish(None, || unreachable!()).is_none());
        assert_eq!(MESSAGES.load(SeqCst), 2);
        let (dismissed, pending) = action();
        slot.set(pending);
        drop(ask());
        assert!(with_fields(dismissed, |_| ()).is_none());
        slot.set(message());
        let first = ask();
        let (accepted, pending) = action();
        slot.set(pending);
        let second = ask();
        let Some(Answer::Save(PendingSave::Message(m))) = first.finish(Some(1), || unreachable!()) else { panic!() };
        let Some(Answer::Save(PendingSave::Action(a))) = second.finish(Some(1), || unreachable!()) else { panic!() };
        assert_eq!(a.handle(), accepted);
        assert_eq!(MESSAGES.load(SeqCst), 2);
        assert!(with_fields(accepted, |_| ()).is_some());
        drop((m, a));
        assert_eq!(MESSAGES.load(SeqCst), 3);
        assert!(with_fields(accepted, |_| ()).is_none());
    }

    #[test]
    fn dialog_file_deletion_only_on_yes() {
        use crate::iced_ui::{nav::FileSource, nav::Nav, ScreenId, FORM_SAVE_GAME};
        let mut nav = Nav::default();
        nav.push(ScreenId::SaveGame, &[]);
        let model = nav.model_mut().unwrap();
        model.fill_files(
            4,
            vec![b"game".to_vec()],
            FileSource { directory: b"save/".to_vec(), extension: b".ees".to_vec() },
        );
        model.list_select(4, 0, false);
        for button in [None, Some(2), Some(1)] {
            let file = nav.delete_question(FORM_SAVE_GAME, 4).unwrap();
            let mut r = Request::new(Vec::new(), [Some(Answer::Delete(file)), None]);
            show(&mut r, EE_SCREENS_DIALOG_QUESTION, 1, false);
            match r.finish(button, || unreachable!()) {
                Some(Answer::Delete(target)) => {
                    assert_eq!(button, Some(1));
                    assert_eq!(target.path(), b"save/game.ees");
                    nav.file_deleted(target);
                }
                None => assert_ne!(button, Some(1)),
                _ => panic!(),
            }
        }
        assert_eq!(nav.model_mut().unwrap().list_count(4), 0);
    }

    #[test]
    fn only_confirmation_returns_the_pending_localization() {
        use crate::screens::editor_selt::Localization;
        let job = Localization::Import { file: b"camp.lcl".to_vec(), validate: false };
        for pressed in [None, Some(2), Some(1)] {
            let mut request = Request::new(Vec::new(), [Some(Answer::Localization(job.clone())), None]);
            show(&mut request, EE_SCREENS_DIALOG_QUESTION, 1, false);
            let answer = request.finish(pressed, || unreachable!());
            if pressed == Some(1) {
                assert!(matches!(answer,Some(Answer::Localization(result)) if result == job));
            } else {
                assert!(answer.is_none());
            }
        }
    }
}
