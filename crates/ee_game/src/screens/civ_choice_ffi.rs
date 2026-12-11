//! The civilization choice form's hosts (`civ_choice.rs`): the screens' host for the game's calls, the model-backed
//! form's controls ([`crate::screens::civ_choice::FormHost`] over the iced runtime's model), and the screen's open
//! and clicks.

use crate::screens::civ_choice::{
    self, ChoiceCalls, CivChoiceGame, FormHost, EE_SCREENS_GAME_PDCS_CIVS, EE_SCREENS_GAME_PDCS_PAUSE,
    EE_SCREENS_GAME_PDCS_REQUEST, EE_SCREENS_PDCS_OPEN, EE_SCREENS_TEXT_PDCS_CIV_FILE, EE_SCREENS_TEXT_PDCS_CIV_NAME,
    EE_SCREENS_TEXT_PDCS_LOAD,
};
use crate::screens::civ_whole_ffi::Host;
use crate::screens::menus::{EE_SCREENS_OP_POP, EE_SCREENS_TEXT_MESSAGE, EE_SCREENS_TEXT_STRING};
use crate::screens::menus_ffi::Form;
use crate::screens::save_load::EE_SCREENS_OP_POST_EVENT;
use crate::screens::settings_form::EE_SCREENS_OP_CLOSE_FORM;

/// Form 35 (`kFormPredefinedCiv`).
const FORM_CIV_CHOICE: u32 = 35;

impl CivChoiceGame for Host {
    fn civilizations(&mut self) -> (Vec<i32>, Vec<(i32, i32)>) {
        ee_sim::tech::civ::with_tables(|tables| {
            (tables.eras.clone(), tables.civilizations.iter().map(|e| (e.mEraNameID, e.mNameID)).collect())
        })
    }
    fn loaded_upgrades(&mut self) -> Vec<u32> {
        crate::screens::civ_direct2::pdcs_loaded_upgrades()
    }
}

/// One of the form's events and its result; `None` for another form's. Its controls are the model's; the game's
/// calls go to `host` (whose form, if any, is not the choice's: it has none).
pub(crate) fn dispatch(host: &mut Form, event: u32) -> Option<i32> {
    if !civ_choice::is_civ_choice_event(event) {
        return None;
    }
    crate::iced_ui::with_civ_choice(|state| {
        let mut form = FormHost { game: host, cb: &mut Host, form: &mut state.form };
        civ_choice::dispatch(&mut form, &mut state.loads, event)
    })
}

/// The screens' host for the game's calls (no form: the choice has none).
fn game() -> Form {
    Form(core::ptr::null_mut(), core::ptr::null_mut())
}

/// The form pushed (`gUIManager->Push`): the screen on the screen stack, then its open event.
pub(crate) fn push() {
    crate::iced_ui::nav_push(FORM_CIV_CHOICE);
    dispatch(&mut game(), EE_SCREENS_PDCS_OPEN);
}

/// One of the form's events from its screen (a button).
pub(crate) fn event(event: u32) {
    dispatch(&mut game(), event);
}

/// A click on the civilization list's line `line`: its selection and button-down events.
pub(crate) fn click_line(line: u32) {
    let events = crate::iced_ui::with_civ_choice(|state| civ_choice::click_line(&mut Host, &mut state.form, line));
    for event in events {
        dispatch(&mut game(), event);
    }
}

/// The game's calls of the form, on the screens' host.
impl ChoiceCalls for Form {
    fn string(&mut self, id: u32) -> Option<Vec<u8>> {
        self.get_checked(EE_SCREENS_TEXT_STRING, id)
    }
    fn civilizations(&mut self) -> u32 {
        self.op(EE_SCREENS_GAME_PDCS_CIVS, 0, 0, 0, 0)
    }
    fn civilization_name(&mut self, i: u32) -> Option<Vec<u8>> {
        self.get_checked(EE_SCREENS_TEXT_PDCS_CIV_NAME, i)
    }
    fn civilization_file(&mut self, i: u32) -> Option<Vec<u8>> {
        self.get_checked(EE_SCREENS_TEXT_PDCS_CIV_FILE, i)
    }
    fn load(&mut self, file: &[u8]) -> u32 {
        self.put(EE_SCREENS_TEXT_PDCS_LOAD, 0, file)
    }
    fn request(&mut self) {
        self.op(EE_SCREENS_GAME_PDCS_REQUEST, 0, 0, 0, 0);
    }
    fn pause(&mut self) {
        self.op(EE_SCREENS_GAME_PDCS_PAUSE, 0, 0, 0, 0);
    }
    fn post(&mut self, event: u32) {
        self.op(EE_SCREENS_OP_POST_EVENT, event, 0, 0, 0);
    }
    fn close(&mut self) {
        self.op(EE_SCREENS_OP_CLOSE_FORM, 0, 0, 0, 0);
    }
    fn pop(&mut self) {
        self.op(EE_SCREENS_OP_POP, 0, 0, 0, 0);
    }
    fn message(&mut self, arg: u32, text: &[u8]) {
        self.put(EE_SCREENS_TEXT_MESSAGE, arg, text);
    }
}
