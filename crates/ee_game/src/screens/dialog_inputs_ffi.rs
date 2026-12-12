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
    if ui_objects::ui().is_some() {
        let data = Box::into_raw(Box::new(Some(answer)));
        // No form to delete. The message takes ownership of its answer on success.
        if ui_objects::ui_post(0x417, null_mut(), data.cast()) != 0 {
            crate::screens::ui14a_direct::uim_delete_error_data(data as usize);
        }
    }
}
