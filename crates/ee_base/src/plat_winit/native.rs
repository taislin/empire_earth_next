//! Legacy WON window messages are local to the Win32 event loop. AoC never
//! constructs the old EEWonNet object. Its lobby runs through the game pump.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::{Arc, Mutex, Weak};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, MSG};
use winit::{event_loop::EventLoopBuilder, platform::windows::EventLoopBuilderExtWindows, window::Window};

const WON_REQUEST: u32 = 0x433;
const WON_REPLY: u32 = 0x434;

// Publishing the window must neither prolong its lifetime nor leave a raw HWND
// behind for a subsequent session. Never hold this lock across a window call.
static WINDOW: Mutex<Weak<Window>> = Mutex::new(Weak::new());

pub(super) fn attach(window: &Arc<Window>) {
    *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(window);
}

pub(super) fn configure(builder: &mut EventLoopBuilder<super::UserEvent>) {
    builder.with_msg_hook(|raw| {
        // SAFETY: winit lends the MSG from PeekMessageW for this callback only.
        let Some(msg) = (unsafe { raw.cast::<MSG>().as_ref() }) else { return false };
        if !matches!(msg.message, WON_REQUEST | WON_REPLY) || msg.hwnd.is_null() {
            return false;
        }
        let window = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).upgrade();
        let Some(window) = window else { return false };
        let Ok(handle) = window.window_handle() else { return false };
        let RawWindowHandle::Win32(win) = handle.as_raw() else { return false };
        dispatch(msg.message, msg.hwnd as isize, win.hwnd.get(), |reply| {
            // SAFETY: the owner thread holds the live target window through
            // dispatch. The reply carries no pointers or borrowed data.
            unsafe { PostMessageW(msg.hwnd, reply, 0, 0) };
        })
    });
}

fn dispatch(message: u32, target: isize, game: isize, post: impl FnOnce(u32)) -> bool {
    if target != game {
        return false;
    }
    match message {
        WON_REQUEST => post(WON_REPLY),
        WON_REPLY => {}
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_game_requests_post_a_single_reply() {
        let mut replies = Vec::new();
        for (message, target, handled) in [
            (0x433, 7, true),
            (0x434, 7, true),
            (0x433, 8, false),
            (0x434, 8, false),
            (0x433, 0, false),
            (0x435, 7, false),
        ] {
            assert_eq!(dispatch(message, target, 7, |reply| replies.push(reply)), handled);
        }
        assert_eq!(replies, [0x434]);
    }
}
