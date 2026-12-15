//! Dialog callbacks dispatch to their own screen. Overwrite requests carry the
//! pending save itself so only the selected answer can submit it.

use crate::screens::dialog::request::Question;

use crate::screens::campaign_editor::*;
#[cfg(not(test))]
use crate::screens::dialog::request::{PendingSave, SaveSlot};
use crate::screens::main_game_options::*;
#[cfg(not(test))]
use crate::screens::menus_ffi::Form;
#[cfg(not(test))]
use crate::screens::save_load::EE_SCREENS_SL_SAVED;

#[cfg(not(test))]
pub(crate) static SAVE: SaveSlot = SaveSlot::new();

/// Each queue takes the producer's reference before the save screen advances.
#[cfg(not(test))]
pub(crate) fn submit_save(save: PendingSave) {
    match save {
        PendingSave::Message(message) => super::es_direct::save_send_wait(message),
        PendingSave::Action(action) => super::actions_ffi::post_owned(action),
    }
    super::save_load_ffi::dispatch(&mut Form(core::ptr::null_mut(), core::ptr::null_mut()), EE_SCREENS_SL_SAVED);
}

/// Each table stores event ids only. Campaign deletion deliberately has no negative action.
pub(crate) fn options(index: u32) -> Option<Question> {
    [EE_SCREENS_GO_RESIGN_YES, EE_SCREENS_GO_RESTART_YES, EE_SCREENS_GO_RETURN_TO_EDITOR_YES, EE_SCREENS_GO_EXIT_YES]
        .get(index as usize)
        .copied()
        .map(Question::Options)
}

pub(crate) fn campaign(index: u32) -> [Option<Question>; 2] {
    let yes = [
        EE_SCREENS_CE_SAVE_BEFORE_OPEN,
        EE_SCREENS_CE_SAVE_BEFORE_NEW,
        EE_SCREENS_CE_SAVE_BEFORE_MAIN,
        EE_SCREENS_CE_SAVE_BEFORE_EDITOR,
        EE_SCREENS_CE_DELETE_YES,
    ];
    let no = [
        EE_SCREENS_CE_DISCARD_BEFORE_OPEN,
        EE_SCREENS_CE_DISCARD_BEFORE_NEW,
        EE_SCREENS_CE_SHOW_MAIN,
        EE_SCREENS_CE_SHOW_EDITOR,
    ];
    [yes.get(index as usize), no.get(index as usize)].map(|event| event.copied().map(Question::Campaign))
}

pub(crate) fn scenario_exit() -> [Option<Question>; 2] {
    use super::scenario_editor::{EE_SCREENS_SE_EXIT_WITHOUT_SAVING, EE_SCREENS_SE_SAVE_BEFORE_EXIT};
    [EE_SCREENS_SE_SAVE_BEFORE_EXIT, EE_SCREENS_SE_EXIT_WITHOUT_SAVING].map(|event| Some(Question::Scenario(event)))
}

#[cfg(not(test))]
pub(crate) fn dispatch(answer: Question) {
    match answer {
        Question::Options(event) => {
            let _ =
                super::main_game_options_ffi::dispatch(&mut Form(core::ptr::null_mut(), core::ptr::null_mut()), event);
        }
        Question::Campaign(event) => {
            let _ = super::campaign_editor_ffi::dispatch(event);
        }
        Question::Scenario(event) => {
            let _ = super::scenario_editor_ffi::dispatch(0, event);
        }
        Question::Civilization { which, form } => super::civ_whole_ffi::ee_screens_cb_answer(which, form),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_questions_keep_their_typed_answers() {
        assert_eq!(
            scenario_exit()[1],
            Some(Question::Scenario(super::super::scenario_editor::EE_SCREENS_SE_EXIT_WITHOUT_SAVING))
        );
        assert_eq!(campaign(4), [Some(Question::Campaign(EE_SCREENS_CE_DELETE_YES)), None]);
        assert_eq!(campaign(9), [None, None]);
        assert_eq!(options(1), Some(Question::Options(EE_SCREENS_GO_RESTART_YES)));
        assert_eq!(options(u32::MAX), None);
    }
}
