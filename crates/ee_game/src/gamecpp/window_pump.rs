//! The game window's event pump and the Win32 messages that are not window events (were Empire Earth.cpp's
//! EEPumpWindowEvent and EENativeMessageHook; game core lane, round 12, fork D).
//!
//! The pump (`TSThread::SetEventPump`, set by EERun: [`super::entry`]) takes one window event: the WON lobby's
//! wake-up (PlatWindowWake while the lobby does not run) only wakes; every other event goes to the Input System's
//! keyboard and mouse (`ISHandleEvent`: ee_base input) and to the user interface's window handler
//! (`EEUserInterface::HandleEvent`: ee_screens_ui_event). `EE_WINDOW_EVENT_LOG` (opt-in) writes each event as a debug
//! string. The hook (Windows) handles the WON lobby's two messages as the original's window procedure did.

#[cfg(all(not(test), windows))]
use std::ffi::{c_int, c_void};
#[cfg(not(test))]
use std::sync::OnceLock;

#[cfg(not(test))]
use ee_base::plat_ui::event::PLAT_EVENT_WAKE;
use ee_base::plat_ui::event::{PlatInputEvent, PLAT_EVENT_TEXT};

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {

    pub(crate) use ee_base::plat_sdl::exports::PlatWindowPollEvent;
    #[cfg(windows)]
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowSetNativeMessageHook;
}

/// The log line of an event (the C++'s `"EE-WINDOW-EVENT %u (key %u/%u, text '%s') ui %d window %lux%lu\n"`).
pub fn log_line(event: &PlatInputEvent, ui: bool, width: u64, height: u64) -> String {
    // SAFETY: reading union fields of `PlatInputEvent` (as the C++ did)
    let (key, text) = unsafe {
        let key = event.data.key;
        let text = if event.event_type == PLAT_EVENT_TEXT {
            let bytes = &event.data.text.text;
            let n = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
            String::from_utf8_lossy(&bytes[..n]).into_owned()
        } else {
            String::new()
        };
        (key, text)
    };
    format!(
        "EE-WINDOW-EVENT {} (key {}/{}, text '{}') ui {} window {}x{}\n",
        event.event_type,
        key.scan_code,
        key.virtual_key,
        text,
        i32::from(ui),
        width,
        height
    )
}

/// The pump: one window event handled (true), or none waiting (false).
#[cfg(not(test))]
pub fn pump() -> bool {
    crate::iced_ui::pump_begin();
    let mut event = PlatInputEvent::zeroed();
    // SAFETY: `event` is initialized by `PlatWindowPollEvent`; `gGameWindow` and UI event handling are live
    unsafe {
        if sys::PlatWindowPollEvent(&mut event) == 0 {
            return false;
        }
        if event.event_type == PLAT_EVENT_WAKE {
            return true;
        }
        static LOG: OnceLock<bool> = OnceLock::new();
        if *LOG.get_or_init(|| std::env::var_os("EE_WINDOW_EVENT_LOG").is_some()) {
            let ui = super::globals::have!(gUserInterface);
            let w = super::globals::get!(gGameWindow);
            let (width, height) = if w.is_null() {
                (0u64, 0u64)
            } else {
                let gw = ee_render::ge::cppobj::plain::<ee_render::ge::smallobj::EeGeWin>(w as usize);
                (
                    ee_render::ge::smallobj::ee_ge_win_size(gw, false) as u64,
                    ee_render::ge::smallobj::ee_ge_win_size(gw, true) as u64,
                )
            };
            let line = log_line(&event, ui, width, height).replace('\0', "");
            ee_base::error::debug_out(line.as_bytes());
        }
        let (key, mouse, text) = (event.data.key, event.data.mouse, event.data.text);
        if crate::iced_ui::offer(event.event_type, &key, &mouse, &text) {
            // an iced screen's (its buttons and wheel, and keys while one of its text inputs has the focus; the
            // pointer's moves stay the game's)
            return true;
        }
        ee_base::input::ffi::ee_input_handle_event(
            event.event_type,
            key.scan_code,
            mouse.delta_x,
            mouse.delta_y,
            mouse.button,
            mouse.wheel,
        );
        crate::screens::ui_thread_ffi::ee_screens_ui_event(
            event.event_type,
            key.virtual_key,
            event.data.text.text.as_ptr().cast(),
            text.cursor,
            text.length,
        );
    }
    true
}

/// The WON lobby's messages: 0x433 posts 0x434 back to the window and runs the lobby's FnCFFDD(0); 0x434 runs its
/// FnCFFF2; nonzero drops the message.
#[cfg(all(windows, not(test)))]
unsafe fn native_hook(window: *mut c_void, message: u32, _: u64, _: i64) -> c_int {
    // the WON front end's pointer (gamecpp globals.rs)
    let won = super::globals::get!(gWonNet) as super::P;
    match message {
        0x433 => {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageA(window, 0x434, 0, 0);
            if won != 0 {
                ee_won_lobby::wonnet::ee_won_wonnet_call(
                    won as *const _,
                    ee_won_lobby::wonnet::EeWonNetCall::FnCFFDD,
                    0,
                    0,
                    0,
                );
            }
            1
        }
        0x434 => {
            if won != 0 {
                ee_won_lobby::wonnet::ee_won_wonnet_call(
                    won as *const _,
                    ee_won_lobby::wonnet::EeWonNetCall::FnCFFF2,
                    0,
                    0,
                    0,
                );
            }
            1
        }
        _ => 0,
    }
}

/// EERun's set-up: the pump on this (the window's) thread, and on Windows the native message hook.
#[cfg(not(test))]
pub fn install() {
    ee_base::ts::ee_ts_set_event_pump(Some(pump), super::current_thread_id());
    #[cfg(windows)]
    sys::PlatWindowSetNativeMessageHook(Some(native_hook));
}

/// The tests' set-up: no window.
#[cfg(test)]
pub fn install() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_line_is_the_cs_format() {
        let mut e = PlatInputEvent::zeroed();
        e.event_type = 3;
        e.data.key = ee_base::plat_ui::event::PlatKeyData { scan_code: 30, virtual_key: 65, modifiers: 0, repeat: 0 };
        assert_eq!(log_line(&e, true, 1024, 768), "EE-WINDOW-EVENT 3 (key 30/65, text '') ui 1 window 1024x768\n");
        let mut t = PlatInputEvent::zeroed();
        t.event_type = PLAT_EVENT_TEXT;
        let mut text = [0u8; 64];
        text[..2].copy_from_slice(b"hi");
        t.data.text = ee_base::plat_ui::event::PlatTextData { text, cursor: 0, length: 2 };
        assert!(log_line(&t, false, 0, 0).contains("text 'hi') ui 0 window 0x0"));
    }
}
