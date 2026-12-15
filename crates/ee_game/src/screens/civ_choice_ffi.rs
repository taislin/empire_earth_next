//! The civilization choice screen's events use its own model and the game's calls. A posted
//! civilization load can arrive while another screen is on top.

use crate::screens::civ_choice::{
    self, ChoiceCalls, CivChoiceGame, FormHost, EE_SCREENS_GAME_PDCS_CIVS, EE_SCREENS_GAME_PDCS_PAUSE,
    EE_SCREENS_GAME_PDCS_REQUEST, EE_SCREENS_PDCS_OPEN, EE_SCREENS_TEXT_PDCS_CIV_FILE, EE_SCREENS_TEXT_PDCS_CIV_NAME,
    EE_SCREENS_TEXT_PDCS_LOAD,
};
use crate::screens::civ_whole_ffi::Host;
use crate::screens::game_cpp::Ffi;
use crate::screens::menus::EE_SCREENS_TEXT_MESSAGE;
use crate::screens::save_load::EE_SCREENS_OP_POST_EVENT;
use crate::screens::{game_calls, game_texts, texts_calls};

/// Form 35 (`kFormPredefinedCiv`).
const FORM_CIV_CHOICE: u32 = 35;

impl CivChoiceGame for Host {
    fn civilizations(&mut self) -> (Vec<i32>, Vec<(i32, i32)>) {
        let tables = self.tables();
        (tables.eras.clone(), tables.civilizations.iter().map(|e| (e.mEraNameID, e.mNameID)).collect())
    }
    fn loaded_upgrades(&mut self) -> Vec<u32> {
        crate::screens::civ_direct2::pdcs_loaded_upgrades()
    }
}

/// One of the choice's events and its result, or `None` for a different screen.
pub(crate) fn dispatch(event: u32) -> Option<i32> {
    if !civ_choice::is_civ_choice_event(event) {
        return None;
    }
    crate::iced_ui::with_civ_choice(|state| {
        let mut form = FormHost { game: &mut Ffi, cb: &mut Host::default(), form: &mut state.form };
        civ_choice::dispatch(&mut form, &mut state.loads, event)
    })
}

/// The form pushed (`gUIManager->Push`): the screen on the screen stack, then its open event.
pub(crate) fn push() {
    crate::iced_ui::nav_push(FORM_CIV_CHOICE);
    dispatch(EE_SCREENS_PDCS_OPEN);
}

/// One of the form's events from its screen (a button).
pub(crate) fn event(event: u32) {
    dispatch(event);
}

/// A click on the civilization list's line `line`: its selection and button-down events.
pub(crate) fn click_line(line: u32) {
    let events =
        crate::iced_ui::with_civ_choice(|state| civ_choice::click_line(&mut Host::default(), &mut state.form, line));
    for event in events {
        dispatch(event);
    }
}

impl ChoiceCalls for Ffi {
    fn string(&mut self, id: u32) -> Option<Vec<u8>> {
        Some(game_calls::string(id))
    }
    fn civilizations(&mut self) -> u32 {
        game_calls::call(self, 0, EE_SCREENS_GAME_PDCS_CIVS, 0, 0, 0, 0).expect("civilization count")
    }
    fn civilization_name(&mut self, i: u32) -> Option<Vec<u8>> {
        texts_calls::text(self, 0, EE_SCREENS_TEXT_PDCS_CIV_NAME, i).flatten()
    }
    fn civilization_file(&mut self, i: u32) -> Option<Vec<u8>> {
        texts_calls::text(self, 0, EE_SCREENS_TEXT_PDCS_CIV_FILE, i).flatten()
    }
    fn load(&mut self, file: &[u8]) -> u32 {
        game_texts::put(self, 0, EE_SCREENS_TEXT_PDCS_LOAD, 0, file).expect("civilization load")
    }
    fn request(&mut self) {
        game_calls::call(self, 0, EE_SCREENS_GAME_PDCS_REQUEST, 0, 0, 0, 0);
    }
    fn pause(&mut self) {
        game_calls::call(self, 0, EE_SCREENS_GAME_PDCS_PAUSE, 0, 0, 0, 0);
    }
    fn post(&mut self, event: u32) {
        game_calls::call(self, 0, EE_SCREENS_OP_POST_EVENT, event, 0, 0, 0);
    }
    fn close(&mut self) {
        // OK closes asynchronously after sending the civilization request.
        crate::gamecpp::msg_direct::ui_close_form();
    }
    fn pop(&mut self) {
        // Cancel pops the choice immediately.
        if crate::iced_ui::nav_top_form() == Some(FORM_CIV_CHOICE) {
            crate::iced_ui::nav_pop();
        }
    }
    fn message(&mut self, arg: u32, text: &[u8]) {
        texts_calls::put(self, 0, EE_SCREENS_TEXT_MESSAGE, arg, text);
    }
}
