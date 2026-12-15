//! Dispatch thread messages on their receiving UI and handle window events.

use super::ui_objects::EeScreensUserInterfaceFields;

use crate::screens::ui_thread::{handle_event, handle_message, EventState, UiHost};

/// cbindgen:ignore
mod sys {
    extern "C" {}
}

struct MessageHost<'a>(&'a EeScreensUserInterfaceFields);

impl UiHost for MessageHost<'_> {
    fn take_chat(&mut self, entry: usize) -> Option<super::chat_log::ChatLogEntry> {
        self.0.session.ui.take_chat(entry)
    }

    fn show_chat(&mut self, line: &super::chat_log::ChatLogEntry) {
        if super::ui_message_calls::main_form(&mut super::game_cpp::Ffi) != 0 {
            let name = String::from_utf8_lossy(&line.name).into_owned();
            let text = String::from_utf8_lossy(&line.text).into_owned();
            crate::iced_ui::hud_model::chat::post(name, text, line.colour, line.time);
        }
    }

    fn log_chat(&mut self, line: super::chat_log::ChatLogEntry) {
        super::chat_log_ffi::add(line);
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
        crate::screens::ui_message_calls::ui_message(
            &mut crate::screens::game_cpp::Ffi,
            core::ptr::from_ref(self.0) as usize,
            op,
            a,
            b,
            c,
        )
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

/// `EEUserInterface::HandleMessage`: the thread message `posted` with its two parameters, on the UI object `ui`.
pub(super) fn ee_screens_ui_message(ui: &EeScreensUserInterfaceFields, posted: ee_base::ts::EeTsPosted) {
    handle_message(&mut MessageHost(ui), posted.message, posted.parameter1 as i64, posted.parameter2 as i64);
}

static SCREENS_UI_EVENT_STATE: EventState = EventState::new();

/// Iced receives characters and preedit text in the window pump. Only window
/// state changes need the game thread handler.
pub fn ee_screens_ui_event(kind: u32) {
    handle_event(&mut EventHost, &SCREENS_UI_EVENT_STATE, kind);
}
