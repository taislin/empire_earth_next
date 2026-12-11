//! The campaign scenario select and scenario intro forms' host over the C++ calls (`scenario_screens.rs`;
//! `UI Events/EEScreens.cpp`), their state and the intro's control-event table.
// `c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the host's `u32` stay
#![allow(clippy::unnecessary_cast)]

use core::ffi::c_void;
use std::sync::Mutex;

use crate::screens::menus::EE_SCREENS_TEXT_STRING;
use crate::screens::menus_ffi::Form;
use crate::screens::scenario_screens::*;

/// The manager's form of an id (`gUIManager->GetFormByID`, on the manager's Rust object: `ee_ui direct.rs`).
pub(crate) fn ee_screenscpp_form(id: u32) -> *mut c_void {
    ee_ui::direct::form_by_id(ee_ui::direct::manager_of(core::ptr::null_mut()), id as u32)
}

/// The intro's briefing sound (the UI thread's; locked only around its own reads and writes).
static SCENARIO_SCREENS: Mutex<ScenarioScreens> = Mutex::new(ScenarioScreens::new());

/// One of the two forms' events; false for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> bool {
    is_scenario_event(event) && crate::screens::scenario_screens::dispatch(host, &SCENARIO_SCREENS, event)
}

impl Form {
    /// The host on form `form` (the same entity).
    fn on(&self, form: u32) -> Form {
        Form(ee_screenscpp_form(form), self.1)
    }
}

/// A model-backed screen's form (`iced_ui::nav`): never created; its controls are its screen's model's.
fn model_backed(form: u32) -> bool {
    !crate::iced_ui::creates_toolkit_form(form)
}

impl ScenarioHost for Form {
    fn call(&mut self, form: u32, op: u32, a: u32, b: u32, c: u32, d: u32) -> u32 {
        if model_backed(form) {
            // a model-backed screen's controls whose op names the control (`a`), not the form: its model's
            use crate::screens::menus::EE_SCREENS_OP_SHOW;
            use crate::screens::menus_ffi::{control_call, model_set_backdrop, ControlCall};
            use crate::screens::settings_form::{EE_SCREENS_OP_COMBO_CLEAR, EE_SCREENS_OP_COMBO_SELECT};
            let call = match op {
                EE_SCREENS_OP_SHOW => Some(ControlCall::DisplayMode(b)),
                EE_SCREENS_OP_COMBO_CLEAR => Some(ControlCall::ComboClear),
                EE_SCREENS_OP_COMBO_SELECT => Some(ControlCall::ComboSelect(b)),
                // (the model keeps no background but the map backdrop, -2; the call names no control)
                EE_SCREENS_OP_REMOVE_BACKGROUND if a == SC_BACKGROUND_MAP => Some(ControlCall::RemoveBackdrop),
                EE_SCREENS_GAME_CS_MAP_BACKDROP => {
                    // the campaign's map into the screen's model (there is no form to hang a background on)
                    crate::screens::game_calls::campaign_backdrop(&mut crate::screens::game_cpp::Ffi, |_, file| {
                        model_set_backdrop(form, file)
                    });
                    return 0;
                }
                _ => None,
            };
            if let Some(call) = call {
                return control_call(form, a, call).value();
            }
        }
        self.on(form).op(op, a, b, c, d)
    }
    fn text(&mut self, form: u32, which: u32, arg: u32) -> Vec<u8> {
        self.on(form).get(which, arg)
    }
    fn put_text(&mut self, form: u32, which: u32, arg: u32, text: &[u8]) -> u32 {
        if model_backed(form) && which == crate::screens::settings_form::EE_SCREENS_TEXT_COMBO_APPEND {
            use crate::screens::menus_ffi::{control_call, ControlCall};
            return control_call(form, arg, ControlCall::ComboAppend(text)).value();
        }
        self.on(form).put(which, arg, text)
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        self.get(EE_SCREENS_TEXT_STRING, id)
    }
    fn combo_selection(&mut self, form: u32, control: u32) -> u32 {
        if model_backed(form) {
            use crate::screens::menus_ffi::{control_call, ControlCall};
            return control_call(form, control, ControlCall::ComboSelection).value();
        }
        crate::screens::screens_more_calls::selection(
            &mut crate::screens::game_cpp::Ffi,
            self.on(form).0 as usize,
            control,
            false,
        )
        .1
    }
}
