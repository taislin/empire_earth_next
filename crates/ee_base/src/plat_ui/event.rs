//! Input records shared by the platform queue, game and lobby.
//! The event tag selects the active member of the fixed-size payload.

use std::ffi::c_void;

pub const PLAT_EVENT_NONE: u32 = 0;
pub const PLAT_EVENT_QUIT: u32 = 1;
pub const PLAT_EVENT_CLOSE: u32 = 2;
pub const PLAT_EVENT_RESIZED: u32 = 3;
pub const PLAT_EVENT_FOCUS_GAINED: u32 = 4;
pub const PLAT_EVENT_FOCUS_LOST: u32 = 5;
pub const PLAT_EVENT_MINIMIZED: u32 = 6;
pub const PLAT_EVENT_RESTORED: u32 = 7;
pub const PLAT_EVENT_EXPOSED: u32 = 8;
pub const PLAT_EVENT_KEY_DOWN: u32 = 9;
pub const PLAT_EVENT_KEY_UP: u32 = 10;
pub const PLAT_EVENT_TEXT: u32 = 11;
pub const PLAT_EVENT_TEXT_EDITING: u32 = 12;
pub const PLAT_EVENT_MOUSE_MOVE: u32 = 13;
pub const PLAT_EVENT_MOUSE_DOWN: u32 = 14;
pub const PLAT_EVENT_MOUSE_UP: u32 = 15;
pub const PLAT_EVENT_MOUSE_WHEEL: u32 = 16;
pub const PLAT_EVENT_WAKE: u32 = 17;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlatKeyData {
    pub scan_code: u32,
    pub virtual_key: u32,
    pub modifiers: u32,
    pub repeat: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlatMouseData {
    pub x: i32,
    pub y: i32,
    pub delta_x: i32,
    pub delta_y: i32,
    pub button: u32,
    pub clicks: u32,
    pub wheel: f32,
    pub modifiers: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlatTextData {
    /// NUL-terminated UTF-8, with room for 63 bytes of text.
    pub text: [u8; 64],
    /// Preedit selection start in bytes, or -1 when the cursor is hidden.
    pub cursor: i32,
    /// Preedit selection length in bytes.
    pub length: i32,
}

impl PlatTextData {
    /// Take one event's worth of whole UTF-8 characters and return the unconsumed suffix.
    /// A committed string can span multiple events. Each preedit replaces its predecessor.
    pub(crate) fn take_prefix(input: &str) -> (Self, &str) {
        let mut text = [0; 64];
        let n = input.floor_char_boundary(text.len() - 1);
        let (prefix, rest) = input.split_at(n);
        text[..n].copy_from_slice(prefix.as_bytes());
        (Self { text, cursor: 0, length: 0 }, rest)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlatSizeData {
    pub width: i32,
    pub height: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union PlatEventData {
    pub key: PlatKeyData,
    pub mouse: PlatMouseData,
    pub text: PlatTextData,
    pub size: PlatSizeData,
}

/// One input event. The window owner stamps the time and window on delivery.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlatInputEvent {
    pub event_type: u32,
    pub time: u32,
    pub window: *mut c_void,
    pub data: PlatEventData,
}

impl PlatInputEvent {
    /// An empty event with the entire payload initialized to zero.
    pub fn zeroed() -> Self {
        Self {
            event_type: PLAT_EVENT_NONE,
            time: 0,
            window: std::ptr::null_mut(),
            data: PlatEventData { text: PlatTextData { text: [0; 64], cursor: 0, length: 0 } },
        }
    }
}

#[cfg(test)]
#[path = "event_tests.rs"]
mod tests;
