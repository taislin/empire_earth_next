//! Game-side host for the model-backed debug sound panel.

use crate::iced_ui::{debug_sound::Message, with_nav_model, FORM_DEBUG_SOUND};
use crate::screens::debug_sound::{self, DebugSoundHost, EE_SCREENS_GAME_DSU_SOUND, EE_SCREENS_GAME_DSU_VOLUME};
use crate::screens::menus_ffi::Form;

pub(crate) fn run(message: Message) {
    let Some((event, range)) = message.event() else { return };
    dispatch(&mut Form::model(), event, range);
}

/// A queued button event has no slider. A drag carries its own range so later drags cannot overwrite it.
pub(crate) fn dispatch(form: &mut Form, event: u32, range: Option<i32>) -> Option<i32> {
    debug_sound::dispatch(&mut Host { form, range }, event)
}

struct Host<'a> {
    form: &'a mut Form,
    range: Option<i32>,
}

impl DebugSoundHost for Host<'_> {
    fn select_sound(&mut self, kind: u32) -> bool {
        self.form.op(EE_SCREENS_GAME_DSU_SOUND, kind, 0, 0, 0) == 2
    }
    fn slider_value(&mut self) -> Option<i32> {
        self.range
    }
    fn set_volume(&mut self, volume: f32) {
        self.form.op(EE_SCREENS_GAME_DSU_VOLUME, volume.to_bits(), 0, 0, 0);
    }
    fn show_value(&mut self, id: u32, value: i32) {
        with_nav_model(FORM_DEBUG_SOUND, |m| m.sound_values.set(id, value));
    }
    fn close(&mut self) {
        self.form.op(crate::screens::menus::EE_SCREENS_OP_POP, 0, 0, 0, 0);
    }
}
