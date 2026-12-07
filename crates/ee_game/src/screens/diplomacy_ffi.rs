//! The diplomacy form's host over the C++ calls (`diplomacy.rs`; `UI Events/EEScreens.cpp`).

use crate::screens::diplomacy::{DiplomacyHost, EeScreensDiplomacyPlayer};
use crate::screens::menus::EE_SCREENS_TEXT_STRING;
use crate::screens::menus_ffi::Form;

/// One of the diplomacy form's events and its result; `None` for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> Option<i32> {
    crate::screens::diplomacy::dispatch(host, event)
}

impl DiplomacyHost for Form {
    fn call(&mut self, op: u32, a: u32, b: u32, c: u32, d: u32) -> u32 {
        self.op(op, a, b, c, d)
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
    fn put_text(&mut self, which: u32, arg: u32, text: &[u8]) {
        self.put(which, arg, text);
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        self.get(EE_SCREENS_TEXT_STRING, id)
    }
    fn pay_tribute(&mut self, to: u32, amounts: [u32; 5]) {
        crate::screens::hud_sends::send(&crate::screens::hud_sends::tribute(to, &amounts));
    }
}
