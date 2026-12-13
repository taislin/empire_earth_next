//! `extern "C"` for the UI thread's message switch and the game window's events (`ui_thread.rs`). The message host
//! is Rust's (`ui_message_calls.rs` last); the events' is `ee_screenscpp_ui_event` (`User Interface Thread/EEUserInterface.cpp`).

use core::ffi::c_void;

use crate::screens::ui_thread::{handle_event, handle_message, EventState, UiHost};

/// cbindgen:ignore
mod sys {
    extern "C" {}
}

struct MessageHost(*mut c_void);

impl UiHost for MessageHost {
    fn discard_chat(&mut self, entry: usize) {
        super::chat_log_ffi::ee_screens_chat_entry_free(entry);
    }

    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        if let Ok(by_id) = crate::screens::hud_views::ById::try_from((op, [a, b, c])) {
            return crate::screens::hud_views::ui_message_by_id(by_id);
        }
        if let Some(r) = crate::screens::ui_objects_ffi::ui_message(self.0, op, a, b, c) {
            return r;
        }
        if let Some(r) = crate::screens::ui_direct::ui_message(op, a) {
            return r;
        }
        if let Some(r) = crate::screens::hud_views::ui_message_manager(op, a) {
            return r;
        }
        if let Some(r) = crate::screens::ui_calls::ui_message(&mut crate::screens::game_cpp::Ffi, op, a) {
            return r;
        }
        crate::screens::ui_message_calls::ui_message(&mut crate::screens::game_cpp::Ffi, self.0 as usize, op, a, b, c)
    }
}

struct EventHost;

impl UiHost for EventHost {
    fn op(&mut self, op: u32, a: i64, _b: i64, _c: i64) -> i64 {
        if let Some(r) = crate::screens::ui_objects_ffi::ui_event(op, a) {
            return r;
        }
        crate::screens::ui_calls::ui_event(&mut crate::screens::game_cpp::Ffi, op, a).unwrap_or(0)
    }
}

/// `EEUserInterface::HandleMessage`: the thread message `message` with its two parameters, on the UI object `ui`.
pub fn ee_screens_ui_message(ui: *mut c_void, message: u32, p1: i64, p2: i64) {
    handle_message(&mut MessageHost(ui), message, p1, p2);
}

static SCREENS_UI_EVENT_STATE: EventState = EventState::new();

/// Iced receives characters and preedit text in the window pump. Only window
/// state changes need the game thread handler.
pub fn ee_screens_ui_event(kind: u32) {
    handle_event(&mut EventHost, &SCREENS_UI_EVENT_STATE, kind);
}
