//! Input records shared by the platform queue, game and lobby.
//! The event tag selects the interpretation of the fixed-size payload.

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

/// The historical event union is 18 native-endian words. Keep all of them
/// initialized even on short events: the log reads the first two words of
/// every event, and the game and lobby receive all three views together.
#[repr(transparent)]
#[derive(Clone, Copy, Default)]
pub struct PlatEventData([u32; 18]);

impl From<PlatKeyData> for PlatEventData {
    fn from(key: PlatKeyData) -> Self {
        let mut data = Self::default();
        data.0[..4].copy_from_slice(&[key.scan_code, key.virtual_key, key.modifiers, key.repeat as u32]);
        data
    }
}

impl From<PlatMouseData> for PlatEventData {
    fn from(mouse: PlatMouseData) -> Self {
        let mut data = Self::default();
        data.0[..8].copy_from_slice(&[
            mouse.x as u32,
            mouse.y as u32,
            mouse.delta_x as u32,
            mouse.delta_y as u32,
            mouse.button,
            mouse.clicks,
            mouse.wheel.to_bits(),
            mouse.modifiers,
        ]);
        data
    }
}

impl From<PlatSizeData> for PlatEventData {
    fn from(size: PlatSizeData) -> Self {
        let mut data = Self::default();
        data.0[..2].copy_from_slice(&[size.width as u32, size.height as u32]);
        data
    }
}

impl From<PlatTextData> for PlatEventData {
    fn from(text: PlatTextData) -> Self {
        let mut data = Self::default();
        for (word, chunk) in data.0[..16].iter_mut().zip(text.text.as_chunks::<4>().0) {
            *word = u32::from_ne_bytes(*chunk);
        }
        data.0[16] = text.cursor as u32;
        data.0[17] = text.length as u32;
        data
    }
}

impl PlatEventData {
    pub fn key(&self) -> PlatKeyData {
        PlatKeyData { scan_code: self.0[0], virtual_key: self.0[1], modifiers: self.0[2], repeat: self.0[3] as i32 }
    }

    pub fn mouse(&self) -> PlatMouseData {
        PlatMouseData {
            x: self.0[0] as i32,
            y: self.0[1] as i32,
            delta_x: self.0[2] as i32,
            delta_y: self.0[3] as i32,
            button: self.0[4],
            clicks: self.0[5],
            wheel: f32::from_bits(self.0[6]),
            modifiers: self.0[7],
        }
    }

    pub fn text(&self) -> PlatTextData {
        let mut text = [0; 64];
        for (chunk, word) in text.as_chunks_mut::<4>().0.iter_mut().zip(&self.0[..16]) {
            *chunk = word.to_ne_bytes();
        }
        PlatTextData { text, cursor: self.0[16] as i32, length: self.0[17] as i32 }
    }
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
        Self { event_type: PLAT_EVENT_NONE, time: 0, window: std::ptr::null_mut(), data: PlatEventData::default() }
    }
}

#[cfg(test)]
#[path = "event_tests.rs"]
mod tests;
