//! SDL events and `PlatInputEvent`: the `repr(C)` layouts (SDL3 3.4's and platform/PlatWindow.h's; the golden layout
//! table checks them against the C compilers' `offsetof`) and the translation, with the SDL calls behind [`Host`].

use std::ffi::{c_char, c_void, CStr};

use crate::plat_ui::keys::{find_scan_code, modifiers_of, virtual_key_of};

/// SDL's UTF-8 text into the event's fixed buffer: whole characters only, terminated (decision D6: the game's text
/// is UTF-8, so nothing is converted; a text longer than the buffer loses its tail).
pub fn text_into(bytes: &[u8], out: &mut [u8; 64]) {
    let mut n = 0;
    while n < bytes.len() {
        let next = crate::plat_core::utf8::next(bytes, n);
        if next >= out.len() {
            break;
        }
        n = next;
    }
    out[..n].copy_from_slice(&bytes[..n]);
    out[n] = 0;
}

pub const SDL_EVENT_QUIT: u32 = 0x100;
pub const SDL_EVENT_WINDOW_EXPOSED: u32 = 0x204;
pub const SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED: u32 = 0x207;
pub const SDL_EVENT_WINDOW_MINIMIZED: u32 = 0x209;
pub const SDL_EVENT_WINDOW_RESTORED: u32 = 0x20B;
pub const SDL_EVENT_WINDOW_FOCUS_GAINED: u32 = 0x20E;
pub const SDL_EVENT_WINDOW_FOCUS_LOST: u32 = 0x20F;
pub const SDL_EVENT_WINDOW_CLOSE_REQUESTED: u32 = 0x210;
pub const SDL_EVENT_KEY_DOWN: u32 = 0x300;
pub const SDL_EVENT_KEY_UP: u32 = 0x301;
pub const SDL_EVENT_TEXT_EDITING: u32 = 0x302;
pub const SDL_EVENT_TEXT_INPUT: u32 = 0x303;
pub const SDL_EVENT_MOUSE_MOTION: u32 = 0x400;
pub const SDL_EVENT_MOUSE_BUTTON_DOWN: u32 = 0x401;
pub const SDL_EVENT_MOUSE_BUTTON_UP: u32 = 0x402;
pub const SDL_EVENT_MOUSE_WHEEL: u32 = 0x403;
pub const SDL_MOUSEWHEEL_FLIPPED: i32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SdlWindowEvent {
    pub event_type: u32,
    pub reserved: u32,
    pub timestamp: u64,
    pub window_id: u32,
    pub data1: i32,
    pub data2: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SdlKeyboardEvent {
    pub event_type: u32,
    pub reserved: u32,
    pub timestamp: u64,
    pub window_id: u32,
    pub which: u32,
    pub scancode: i32,
    pub key: u32,
    pub modifiers: u16,
    pub raw: u16,
    pub down: bool,
    pub repeat: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SdlTextEditingEvent {
    pub event_type: u32,
    pub reserved: u32,
    pub timestamp: u64,
    pub window_id: u32,
    pub text: *const c_char,
    pub start: i32,
    pub length: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SdlTextInputEvent {
    pub event_type: u32,
    pub reserved: u32,
    pub timestamp: u64,
    pub window_id: u32,
    pub text: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SdlMouseMotionEvent {
    pub event_type: u32,
    pub reserved: u32,
    pub timestamp: u64,
    pub window_id: u32,
    pub which: u32,
    pub state: u32,
    pub x: f32,
    pub y: f32,
    pub xrel: f32,
    pub yrel: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SdlMouseButtonEvent {
    pub event_type: u32,
    pub reserved: u32,
    pub timestamp: u64,
    pub window_id: u32,
    pub which: u32,
    pub button: u8,
    pub down: bool,
    pub clicks: u8,
    pub padding: u8,
    pub x: f32,
    pub y: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SdlMouseWheelEvent {
    pub event_type: u32,
    pub reserved: u32,
    pub timestamp: u64,
    pub window_id: u32,
    pub which: u32,
    pub x: f32,
    pub y: f32,
    pub direction: i32,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub integer_x: i32,
    pub integer_y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SdlUserEvent {
    pub event_type: u32,
    pub reserved: u32,
    pub timestamp: u64,
    pub window_id: u32,
    pub code: i32,
    pub data1: *mut c_void,
    pub data2: *mut c_void,
}

/// `SDL_Event`
#[repr(C)]
#[derive(Clone, Copy)]
pub union SdlEvent {
    pub event_type: u32,
    pub window: SdlWindowEvent,
    pub key: SdlKeyboardEvent,
    pub edit: SdlTextEditingEvent,
    pub text: SdlTextInputEvent,
    pub motion: SdlMouseMotionEvent,
    pub button: SdlMouseButtonEvent,
    pub wheel: SdlMouseWheelEvent,
    pub user: SdlUserEvent,
    pub padding: [u8; 128],
}

impl SdlEvent {
    /// An all-zero event (`SDL_zero`).
    pub fn zeroed() -> Self {
        SdlEvent { padding: [0; 128] }
    }
}

/// `SDL_Rect`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SdlRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// `SDL_DisplayMode`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SdlDisplayMode {
    pub display_id: u32,
    pub format: u32,
    pub w: i32,
    pub h: i32,
    pub pixel_density: f32,
    pub refresh_rate: f32,
    pub refresh_rate_numerator: i32,
    pub refresh_rate_denominator: i32,
    pub internal: *mut c_void,
}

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
    pub text: [u8; 64],
    pub cursor: i32,
    pub length: i32,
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

/// `PlatInputEvent`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlatInputEvent {
    pub event_type: u32,
    pub time: u32,
    pub window: *mut c_void,
    pub data: PlatEventData,
}

impl PlatInputEvent {
    /// The C's `memset(out, 0, sizeof(*out))`.
    pub fn zeroed() -> Self {
        Self {
            event_type: 0,
            time: 0,
            window: std::ptr::null_mut(),
            data: PlatEventData { text: PlatTextData { text: [0; 64], cursor: 0, length: 0 } },
        }
    }
}

/// A platform event as its type reads it (the union's member for that type), for safe readers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlatInput<'a> {
    /// `PLAT_EVENT_MOUSE_*`: the button (SDL's numbering) and the wheel's notches.
    Mouse { event_type: u32, button: u32, wheel: f32 },
    /// `PLAT_EVENT_KEY_DOWN` / `_UP`.
    Key { event_type: u32, virtual_key: u32, modifiers: u32, repeat: bool },
    /// `PLAT_EVENT_TEXT` / `_TEXT_EDITING`: the NUL-terminated UTF-8 bytes, the composition's cursor and length.
    Text { event_type: u32, text: &'a [u8], cursor: i32, length: i32 },
    /// Every other event.
    Other { event_type: u32 },
}

/// What translation needs from SDL (the real one is `ee_plat_sdl`, compiled out of `cargo test`).
pub trait Host {
    /// `WindowOf`: the PlatWindow of an SDL window id, NULL when none.
    fn window_of(&self, id: u32) -> *mut c_void;
    fn mod_state(&self) -> u16;
    fn time_ms(&self) -> u32;
    /// The registered event numbers, 0 before they are registered.
    fn wake_event(&self) -> u32;
    fn activate_event(&self) -> u32;
    /// Windows: focus comes from the subclass's activation messages, SDL's focus events are dropped.
    fn focus_from_activation(&self) -> bool;
    /// Called for a window event once its window is known (macOS re-enters full screen on focus here).
    fn window_event(&self, _sdl_event_type: u32, _window: *mut c_void) {}
}

/// The C++ `Translate`: `false` for an event the game does not see.
///
/// # Safety
/// `e` holds a valid SDL event of its `event_type` (a text event's pointer is live and terminated).
pub unsafe fn translate(e: &SdlEvent, host: &impl Host, out: &mut PlatInputEvent) -> bool {
    *out = PlatInputEvent::zeroed();
    out.time = host.time_ms();
    let t = e.event_type;
    match t {
        SDL_EVENT_QUIT => {
            out.event_type = PLAT_EVENT_QUIT;
            true
        }
        SDL_EVENT_WINDOW_FOCUS_GAINED | SDL_EVENT_WINDOW_FOCUS_LOST if host.focus_from_activation() => false,
        SDL_EVENT_WINDOW_CLOSE_REQUESTED
        | SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED
        | SDL_EVENT_WINDOW_FOCUS_GAINED
        | SDL_EVENT_WINDOW_FOCUS_LOST
        | SDL_EVENT_WINDOW_MINIMIZED
        | SDL_EVENT_WINDOW_RESTORED
        | SDL_EVENT_WINDOW_EXPOSED => {
            out.window = host.window_of(e.window.window_id);
            host.window_event(t, out.window);
            out.event_type = match t {
                SDL_EVENT_WINDOW_CLOSE_REQUESTED => PLAT_EVENT_CLOSE,
                SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED => PLAT_EVENT_RESIZED,
                SDL_EVENT_WINDOW_FOCUS_GAINED => PLAT_EVENT_FOCUS_GAINED,
                SDL_EVENT_WINDOW_FOCUS_LOST => PLAT_EVENT_FOCUS_LOST,
                SDL_EVENT_WINDOW_MINIMIZED => PLAT_EVENT_MINIMIZED,
                SDL_EVENT_WINDOW_RESTORED => PLAT_EVENT_RESTORED,
                _ => PLAT_EVENT_EXPOSED,
            };
            out.data.size = PlatSizeData { width: e.window.data1, height: e.window.data2 };
            true
        }
        SDL_EVENT_KEY_DOWN | SDL_EVENT_KEY_UP => {
            out.event_type = if t == SDL_EVENT_KEY_DOWN { PLAT_EVENT_KEY_DOWN } else { PLAT_EVENT_KEY_UP };
            out.window = host.window_of(e.key.window_id);
            let row = find_scan_code(e.key.scancode);
            out.data.key = PlatKeyData {
                scan_code: row.map_or(0, |r| r.dik as u32),
                virtual_key: virtual_key_of(e.key.scancode, e.key.key),
                modifiers: modifiers_of(e.key.modifiers),
                repeat: i32::from(e.key.repeat),
            };
            true
        }
        SDL_EVENT_TEXT_INPUT => {
            out.event_type = PLAT_EVENT_TEXT;
            out.window = host.window_of(e.text.window_id);
            let bytes = CStr::from_ptr(e.text.text).to_bytes();
            text_into(bytes, &mut out.data.text.text);
            true
        }
        SDL_EVENT_TEXT_EDITING => {
            out.event_type = PLAT_EVENT_TEXT_EDITING;
            out.window = host.window_of(e.edit.window_id);
            let bytes = CStr::from_ptr(e.edit.text).to_bytes();
            text_into(bytes, &mut out.data.text.text);
            out.data.text.cursor = e.edit.start;
            out.data.text.length = e.edit.length;
            true
        }
        SDL_EVENT_MOUSE_MOTION => {
            out.event_type = PLAT_EVENT_MOUSE_MOVE;
            out.window = host.window_of(e.motion.window_id);
            out.data.mouse.x = e.motion.x as i32;
            out.data.mouse.y = e.motion.y as i32;
            out.data.mouse.delta_x = e.motion.xrel as i32;
            out.data.mouse.delta_y = e.motion.yrel as i32;
            out.data.mouse.modifiers = modifiers_of(host.mod_state());
            true
        }
        SDL_EVENT_MOUSE_BUTTON_DOWN | SDL_EVENT_MOUSE_BUTTON_UP => {
            out.event_type = if t == SDL_EVENT_MOUSE_BUTTON_DOWN { PLAT_EVENT_MOUSE_DOWN } else { PLAT_EVENT_MOUSE_UP };
            out.window = host.window_of(e.button.window_id);
            out.data.mouse.x = e.button.x as i32;
            out.data.mouse.y = e.button.y as i32;
            out.data.mouse.button = e.button.button as u32;
            out.data.mouse.clicks = e.button.clicks as u32;
            out.data.mouse.modifiers = modifiers_of(host.mod_state());
            true
        }
        SDL_EVENT_MOUSE_WHEEL => {
            out.event_type = PLAT_EVENT_MOUSE_WHEEL;
            out.window = host.window_of(e.wheel.window_id);
            out.data.mouse.wheel = if e.wheel.direction == SDL_MOUSEWHEEL_FLIPPED { -e.wheel.y } else { e.wheel.y };
            out.data.mouse.x = e.wheel.mouse_x as i32;
            out.data.mouse.y = e.wheel.mouse_y as i32;
            out.data.mouse.modifiers = modifiers_of(host.mod_state());
            true
        }
        _ => {
            if host.wake_event() != 0 && t == host.wake_event() {
                out.event_type = PLAT_EVENT_WAKE;
                return true;
            }
            if host.activate_event() != 0 && t == host.activate_event() {
                out.event_type = if e.user.code != 0 { PLAT_EVENT_FOCUS_GAINED } else { PLAT_EVENT_FOCUS_LOST };
                out.window = host.window_of(e.user.window_id);
                return true;
            }
            false
        }
    }
}

#[cfg(test)]
#[path = "event_tests.rs"]
mod tests;
