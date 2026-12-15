//! The campaign scenario select and scenario intro forms' host over the C++ calls (`scenario_screens.rs`;
//! `UI Events/EEScreens.cpp`), their state and the intro's control-event table.
// `c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the host's `u32` stay
#![allow(clippy::unnecessary_cast)]

use std::sync::Mutex;

use crate::screens::menus::EE_SCREENS_TEXT_STRING;
use crate::screens::menus_ffi::Form;
use crate::screens::scenario_screens::*;

/// The intro's briefing sound (the UI thread's; locked only around its own reads and writes).
static SCENARIO_SCREENS: Mutex<ScenarioScreens> = Mutex::new(ScenarioScreens::new());

/// One of the two forms' events; false for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> bool {
    is_scenario_event(event)
        && crate::screens::scenario_screens::dispatch(
            &mut Form(core::ptr::null_mut(), host.1),
            &SCENARIO_SCREENS,
            event,
        )
}

impl ScenarioHost for Form {
    fn call(&mut self, form: u32, op: u32, a: u32, b: u32, c: u32, d: u32) -> u32 {
        // a model-backed screen's controls whose op names the control (`a`), not the form: its model's
        use crate::screens::menus::EE_SCREENS_OP_SHOW;
        use crate::screens::menus_ffi::{control_call, model_set_backdrop, ControlCall};
        use crate::screens::settings_form::{
            EE_SCREENS_OP_BACKGROUND, EE_SCREENS_OP_COMBO_CLEAR, EE_SCREENS_OP_COMBO_SELECT, EE_SCREENS_OP_GROUP,
        };
        let call = match op {
            EE_SCREENS_OP_ADD_TRIGGER => {
                crate::iced_ui::queue_nav_event(a);
                return 0;
            }
            EE_SCREENS_OP_SHOW => Some(ControlCall::DisplayMode(b)),
            EE_SCREENS_OP_COMBO_CLEAR => Some(ControlCall::ComboClear),
            EE_SCREENS_OP_COMBO_SELECT => Some(ControlCall::ComboSelect(b)),
            // (the model's backgrounds are by id: the map backdrop, -2, and the others' visibility; the backdrop's
            // removal names no control)
            EE_SCREENS_OP_REMOVE_BACKGROUND if a == SC_BACKGROUND_MAP => Some(ControlCall::RemoveBackdrop),
            EE_SCREENS_OP_BACKGROUND if c == 0 => Some(ControlCall::BackgroundVisible(b != 0)),
            EE_SCREENS_OP_GROUP if c == 0 => Some(ControlCall::GroupEnabled(b != 0)),
            EE_SCREENS_OP_TAB_STOP => Some(ControlCall::TabStop(a)),
            EE_SCREENS_OP_LABEL_CLEAR => Some(ControlCall::LabelClear),
            EE_SCREENS_OP_LABEL_LINE_COUNT => Some(ControlCall::LabelLineCount),
            EE_SCREENS_OP_LABEL_START_LINE => Some(ControlCall::LabelStartLine(b)),
            EE_SCREENS_GAME_CS_MAP_BACKDROP => {
                // the campaign's map into the screen's model (there is no form to hang a background on)
                crate::screens::game_calls::campaign_backdrop(&mut crate::screens::game_cpp::Ffi, |_, file| {
                    model_set_backdrop(form, file)
                });
                return 0;
            }
            EE_SCREENS_GAME_SI_MAP_BACKDROP => {
                // the scenario's map into the screen's model, unless its backdrop already is that file
                use crate::screens::game_cpp::Cpp;
                let mut c = crate::screens::game_cpp::Ffi;
                let file = crate::screens::game_calls::intro_map_file(&mut c);
                if crate::screens::menus_ffi::model_backdrop_file(form).as_deref() != Some(file.as_slice()) {
                    control_call(form, 0, ControlCall::RemoveBackdrop);
                    if c.intro_open_map() {
                        model_set_backdrop(form, &file);
                    }
                }
                return 0;
            }
            _ => None,
        };
        if let Some(call) = call {
            return control_call(form, a, call).value();
        }
        self.op(op, a, b, c, d)
    }
    fn text(&mut self, _form: u32, which: u32, arg: u32) -> Vec<u8> {
        self.get(which, arg)
    }
    fn put_text(&mut self, form: u32, which: u32, arg: u32, text: &[u8]) -> u32 {
        use crate::screens::menus_ffi::{control_call, ControlCall};
        let call = match which {
            crate::screens::settings_form::EE_SCREENS_TEXT_COMBO_APPEND => Some(ControlCall::ComboAppend(text)),
            // a one-line label's text (the intro's title)
            crate::screens::menus::EE_SCREENS_TEXT_LABEL => Some(ControlCall::SetLabel(text)),
            _ => None,
        };
        if let Some(call) = call {
            return control_call(form, arg, call).value();
        }
        self.put(which, arg, text)
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        self.get(EE_SCREENS_TEXT_STRING, id)
    }
    fn combo_selection(&mut self, form: u32, control: u32) -> u32 {
        crate::iced_ui::with_nav_model(form, |model| model.combo_selection(control)).unwrap_or(0)
    }
}
