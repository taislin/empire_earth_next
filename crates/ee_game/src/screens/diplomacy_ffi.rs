//! The diplomacy form's host over the C++ calls (`diplomacy.rs`; `UI Events/EEScreens.cpp`).

use crate::iced_ui::diplomacy::with_model;
use crate::screens::diplomacy::{DiplomacyHost, EeScreensDiplomacyPlayer};
use crate::screens::menus::EE_SCREENS_TEXT_STRING;
use crate::screens::menus_ffi::Form;

/// One of the diplomacy form's events and its result; `None` for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> Option<i32> {
    crate::screens::diplomacy::dispatch(host, event)
}

pub(crate) fn set_checked(control: u32, checked: bool) {
    let event = with_model(|m| m.set_checked(control, checked)).flatten();
    if let Some(event) = event {
        crate::iced_ui::queue_nav_event(event);
    }
}

impl DiplomacyHost for Form {
    fn call(&mut self, op: u32, a: u32, b: u32, c: u32, d: u32) -> u32 {
        use crate::screens::menus::{EE_SCREENS_OP_ENTITY_INDEX, EE_SCREENS_OP_SHOW};
        use crate::screens::settings_form::{
            EE_SCREENS_OP_CHECKBOX, EE_SCREENS_OP_SET_CHECKBOX, EE_SCREENS_OP_TRIGGER_HERE,
        };
        match op {
            EE_SCREENS_OP_SET_CHECKBOX => set_checked(a, b != 0),
            EE_SCREENS_OP_CHECKBOX => return with_model(|m| m.checked(a)).unwrap_or_default() as u32,
            EE_SCREENS_OP_ENTITY_INDEX => return with_model(|m| m.entity()).unwrap_or_default(),
            EE_SCREENS_OP_SHOW => {
                with_model(|m| m.set_display_mode(a, b));
            }
            EE_SCREENS_OP_TRIGGER_HERE => {
                if let Some(trigger) = crate::iced_ui::nav::Trigger::of(b) {
                    with_model(|m| m.set_trigger(a, trigger, c));
                }
            }
            _ => return self.op(op, a, b, c, d),
        }
        0
    }
    fn player(&mut self, index: u32) -> Option<EeScreensDiplomacyPlayer> {
        let begun = crate::screens::sgvw::begin();
        // SAFETY: a player of the world (the fill found it)
        let r =
            crate::screens::hud_views::diplomacy_player(index, || crate::screens::es_direct::player_is_human(index));
        if let Some(g) = begun {
            crate::screens::sgvw::record(g, &format!("DP {index} {r:?}"));
        }
        r
    }
    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        self.get(which, arg)
    }
    fn set_label(&mut self, control: u32, text: &[u8]) {
        with_model(|m| m.set_label(control, text));
    }
    fn label_number(&mut self, control: u32) -> i32 {
        with_model(|m| crate::campaign::atoi(&m.label(control))).unwrap_or_default()
    }
    fn tribute(&mut self, control: u32) -> i32 {
        with_model(|m| m.tribute(control)).unwrap_or_default()
    }
    fn set_tribute(&mut self, control: u32, amount: i32) {
        with_model(|m| m.set_tribute(control, amount));
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        self.get(EE_SCREENS_TEXT_STRING, id)
    }
    fn pay_tribute(&mut self, to: u32, amounts: [u32; 5]) {
        crate::screens::hud_sends::send(&crate::screens::hud_sends::tribute(to, &amounts));
    }
}
