//! The civilization builder's events' host (`civ_builder.rs`): the builder's ops over `civ_whole.rs`, the rest over
//! the screens' calls; the builder's forms' push and close (they are model-backed: `civ_builder_model.rs`).

use std::sync::Mutex;

use crate::screens::civ_builder::{CivBuilder, CivBuilderHost};
use crate::screens::civ_builder_model::is_builder_form;
use crate::screens::menus_ffi::Form;

static CIV_BUILDER: Mutex<CivBuilder> = Mutex::new(CivBuilder::new());

/// One of the builder's events and its result; `None` for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> Option<i32> {
    crate::screens::civ_builder::dispatch(host, &CIV_BUILDER, event)
}

/// The event's form: the builder's form on top of all (by its id: the builder's forms have no form object), else
/// the toolkit's form the event came from.
fn event_form(host: &Form) -> usize {
    crate::iced_ui::nav_top_form()
        .map(i64::from)
        .filter(|&f| is_builder_form(f))
        .map_or(host.0 as usize, |f| f as usize)
}

/// One of the builder's forms pushed (`CivBuilderPushForm`): its screen on the screen stack, its music, then its
/// open event (the builder's, set before the push).
pub(crate) fn push(form: i64) {
    crate::iced_ui::nav_push(form as u32);
    let open = crate::iced_ui::with_civ_builder(|m| m.events.get(&form).map(|&(open, _)| open));
    if let Some(event) = open.filter(|&e| e != 0) {
        dispatch(&mut Form(core::ptr::null_mut(), core::ptr::null_mut()), event as u32);
    }
}

/// One of the builder's forms closed (popped from the screen stack): its close event.
pub(crate) fn closed(form: u32) {
    let close = crate::iced_ui::with_civ_builder(|m| m.events.get(&i64::from(form)).map(|&(_, close)| close));
    if let Some(event) = close.filter(|&e| e != 0) {
        dispatch(&mut Form(core::ptr::null_mut(), core::ptr::null_mut()), event as u32);
    }
}

/// The builder's ops are Rust's (`civ_whole.rs`, over its host); the rest the screens' host's.
impl CivBuilderHost for Form {
    fn call(&mut self, op: u32, a: u32) -> u32 {
        let host = &mut crate::screens::civ_whole_ffi::Host;
        match crate::screens::civ_whole::event_call(host, event_form(self), self.1 as usize, op, a) {
            Some(value) => value,
            None => self.op(op, a, 0, 0, 0),
        }
    }
    fn text(&mut self, which: u32) -> Vec<u8> {
        crate::screens::civ_whole::event_text(which).unwrap_or_else(|| self.get(which, 0))
    }
    fn put_text(&mut self, which: u32, text: &[u8]) -> u32 {
        let host = &mut crate::screens::civ_whole_ffi::Host;
        crate::screens::civ_whole::event_put_text(host, which, text).unwrap_or_else(|| self.put(which, 0, text))
    }
}
