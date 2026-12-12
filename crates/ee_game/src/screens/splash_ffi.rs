//! The loading screen's host over the C++ calls (`splash.rs`; `UI Events/EEScreens.cpp`).

use crate::screens::menus_ffi::Form;
use crate::screens::splash::SplashHost;

/// The loading screen's event and its result; `None` for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> Option<i32> {
    crate::screens::splash::dispatch(host, event)
}

impl SplashHost for Form {
    fn call(&mut self, op: u32, a: u32, b: u32, c: u32, d: u32) -> u32 {
        self.op(op, a, b, c, d)
    }
    fn init_bar(&mut self, bar: u32, player_slot: Option<u32>) {
        if let Some(slot) = player_slot {
            self.op(crate::screens::splash::EE_SCREENS_OP_SS_BAR_PLAYER_COLOUR, bar, slot, 0, 0);
        }
        crate::iced_ui::with_nav_model(crate::iced_ui::FORM_SPLASH, |model| {
            if player_slot.is_none() {
                model.set_bar_colour(bar, [1.0; 3]);
            }
            model.set_bar_value(bar, 0);
        });
    }
    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        self.get(which, arg)
    }
    fn put_text(&mut self, which: u32, arg: u32, text: &[u8]) {
        self.put(which, arg, text);
    }
}
