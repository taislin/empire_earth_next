//! The request lives with one dialog. Only the chosen answer crosses the UI thread's close queue.

use core::ffi::c_void;
use core::sync::atomic::AtomicPtr;

use super::{DLG_CALLBACK_EDIT_TEXT, DLG_CALLBACK_FIRST, DLG_CALLBACK_SECOND};
use crate::gamecpp::server_direct::Callback;
use crate::iced_ui::nav::DeleteFile;

pub(crate) enum Answer {
    // The request may cross from the game thread to the UI thread. Keep the opaque argument
    // intact until the receiving UI thread consumes it. Only that callback may dereference it.
    Call(Callback, AtomicPtr<c_void>),
    Edit(Callback, Vec<u8>),
    Delete(DeleteFile),
}

pub(crate) struct Request {
    pub(crate) message: Vec<u8>,
    answers: [Option<Answer>; 2],
    // The routes from dialog::show, in control order (label, OK/Yes, No, Cancel).
    buttons: [u32; 4],
}

impl Request {
    pub(crate) fn new(message: Vec<u8>, answers: [Option<Answer>; 2]) -> Self {
        Self { message, answers, buttons: [0; 4] }
    }

    pub(crate) fn button(&mut self, control: u32, packed: u32) {
        self.buttons[control as usize] = packed & 3;
    }

    /// Consume the request even on a programmatic close. An edit answer owns its NUL-terminated line
    /// until the posted callback has run, independently of the lifetime of the edit control.
    pub(crate) fn finish(mut self, pressed: Option<usize>, edit: impl FnOnce() -> Vec<u8>) -> Option<Answer> {
        match *self.buttons.get(pressed?)? {
            DLG_CALLBACK_FIRST => self.answers[0].take(),
            DLG_CALLBACK_SECOND => self.answers[1].take(),
            DLG_CALLBACK_EDIT_TEXT => match self.answers[0].take()? {
                Answer::Call(callback, _) => {
                    Some(Answer::Edit(callback, ee_base::plat_ui::font::c_terminated(&edit())))
                }
                _ => None,
            },
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::dialog::*;

    extern "C" fn callback(_: *mut c_void) {}

    impl DialogHost for Request {
        fn call(&mut self, op: u32, a: u32, b: u32) -> u32 {
            if op == EE_SCREENS_DLG_BUTTON {
                self.button(a, b);
            }
            0
        }
    }

    fn request(data: &mut [u8; 2]) -> Request {
        Request::new(
            b"test".to_vec(),
            data.each_mut().map(|v| Some(Answer::Call(callback, AtomicPtr::new(core::ptr::from_mut(v).cast())))),
        )
    }

    #[test]
    fn dialog_answers_belong_to_their_own_request() {
        let mut a = [1, 2];
        let mut b = [3, 4];
        let mut one = request(&mut a);
        let mut two = request(&mut b);
        show(&mut one, EE_SCREENS_DIALOG_QUESTION, 1, false);
        show(&mut two, EE_SCREENS_DIALOG_YES_NO_CANCEL, 1, false);
        let Some(Answer::Call(_, data)) = two.finish(Some(2), || unreachable!()) else { panic!() };
        assert_eq!(data.into_inner(), core::ptr::from_mut(&mut b[1]).cast());
        let Some(Answer::Call(_, data)) = one.finish(Some(1), || unreachable!()) else { panic!() };
        assert_eq!(data.into_inner(), core::ptr::from_mut(&mut a[0]).cast());
        for (kind, pressed, fires) in [
            (EE_SCREENS_DIALOG_YES_NO_CANCEL, Some(3), false),
            (EE_SCREENS_DIALOG_QUESTION, None, false),
            (EE_SCREENS_DIALOG_CANCEL, Some(3), true),
            (EE_SCREENS_DIALOG_MESSAGE, Some(1), true),
        ] {
            let mut r = request(&mut a);
            show(&mut r, kind, 1, true);
            assert_eq!(r.finish(pressed, || unreachable!()).is_some(), fires);
        }
    }

    #[test]
    fn dialog_password_answer_owns_the_line_at_close() {
        let mut data = [0; 2];
        let mut request = request(&mut data);
        show(&mut request, EE_SCREENS_DIALOG_PASSWORD, 1, true);
        assert_eq!(request.message, b"test");
        let Some(Answer::Edit(handler, line)) = request.finish(Some(1), || b"typed".to_vec()) else { panic!() };
        assert!(std::ptr::fn_addr_eq(handler, callback as Callback));
        assert_eq!(line, b"typed\0");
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
}
