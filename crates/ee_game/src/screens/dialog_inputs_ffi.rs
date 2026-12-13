//! A message box is queued like other model-backed screens. Its answer still runs on
//! the UI thread after the closing pop, via the original 0x417 message.

use crate::screens::dialog::{
    model::Model,
    request::{Answer, Request},
    Display,
};
use crate::screens::ui_objects;
use core::ptr::null_mut;

pub(crate) fn show(kind: u32, request: Request, flag: bool) {
    let mut model = Model::new(request, Display { mode: kind, flag }, |id| {
        String::from_utf8_lossy(crate::screens::hud_direct::resource_string(id.into()).unwrap_or_default()).into_owned()
    });
    model.wrap_message();
    crate::iced_ui::request_modal(model);
}

pub(crate) fn post_answer(answer: Answer) {
    let Some(ui) = ui_objects::ui().filter(|ui| ui.mThread.is_some()) else { return };
    let key = ui.queue_answer(answer);
    if ui.post(0x417, null_mut(), core::ptr::without_provenance_mut(key), true) != 0 {
        drop(ui.take_answer(key));
    }
}
