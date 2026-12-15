//! Reconstruct the historical settings and lobby edits and virtual input calls for the C++ replay.

use super::*;

/// `gISKeyboard->GetEntity(key a)->JustPressed()` (a an `EE_SCREENS_UM_KEY_*`).
pub const EE_SCREENS_UM_OP_KEY_PRESSED: u32 = 20;
// (21, 22, 23: the playing movie's test, stop and wait, gone with the movies)
/// `GetCurrentForm() != NULL && !GetCurrentForm()->GetIsKeyboardCaptured() && !gLoadingSavedGame`.
pub const EE_SCREENS_UM_OP_KEYS_FREE: u32 = 24;
/// `EEPostF9Key()`.
pub const EE_SCREENS_UM_OP_POST_F9: u32 = 25;
/// `UIManager::UpdateKeyboard()`: its result.
pub const EE_SCREENS_UM_OP_BASE_KEYBOARD: u32 = 26;
// (27: the mouse press that stopped a movie)
/// `UIManager::UpdateMouse(the call's mouse location)`: its result.
pub const EE_SCREENS_UM_OP_BASE_MOUSE: u32 = 28;

/// The key `UpdateKeyboard` tests (EE_SCREENS_UM_OP_KEY_PRESSED's a; 0..2, Escape, Return and Space, stopped a movie).
pub const EE_SCREENS_UM_KEY_F9: i64 = 3;

/// `EEUIManager::UpdateKeyboard` (0x6750a9): F9 just pressed outside text entry (and not while a saved game loads)
/// posts the screenshot and ends the update (0); otherwise the base manager's keyboard update. (The original first
/// stopped a playing movie on Escape, Return or Space; no movie plays.)
pub fn update_keyboard(h: &mut impl UiHost) -> i64 {
    if h.op(EE_SCREENS_UM_OP_KEYS_FREE, 0, 0, 0) != 0
        && h.op(EE_SCREENS_UM_OP_KEY_PRESSED, EE_SCREENS_UM_KEY_F9, 0, 0) != 0
    {
        h.op(EE_SCREENS_UM_OP_POST_F9, 0, 0, 0);
        return 0;
    }
    h.op(EE_SCREENS_UM_OP_BASE_KEYBOARD, 0, 0, 0)
}

/// `EEUIManager::UpdateMouse` (0x6751ab): the base manager's mouse update. (The original first stopped a playing
/// movie on a left or right press; no movie plays.)
pub fn update_mouse(h: &mut impl UiHost) -> i64 {
    h.op(EE_SCREENS_UM_OP_BASE_MOUSE, 0, 0, 0)
}

/// `UIControlsTable::AddControlLike(this, ...)` of the [`EeScreensManagerControl`] at c.
pub const EE_SCREENS_UM_OP_ADD_LIKE: u32 = 3;
/// `UIControlsTable::MoveControlsHorizontally(...)`.
pub const EE_SCREENS_UM_OP_MOVE: u32 = 4;
/// `EECPEngineChoiceCount()`.
pub const EE_SCREENS_UM_OP_ENGINE_COUNT: u32 = 5;

/// One `UIControlsTable::AddControlLike`'s arguments.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScreensManagerControl {
    pub template_id: i32,
    pub id: i32,
    pub form_index: i32,
    pub group: u32,
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    pub string_begin: i32,
    pub string_end: i32,
    pub help: u32,
}

/// The lobby's player column narrowed by this much, the columns right of it moved left by as much.
const LOBBY_PLAYER_SHRINK: f32 = 0.022;
/// The engine column's open list: at most this many lines, each this tall.
const ENGINE_LIST_LINES_MAX: u32 = 8;
const ENGINE_LIST_LINE: f32 = 0.034;
/// The lobby's slot rows (the database's: 0.1043 + slot * 0.0391) and their height.
const ENGINE_ROW_TOP: f32 = 0.104_302_48;
const ENGINE_ROW_STEP: f32 = 0.039_113_43;
const ENGINE_ROW_HEIGHT: f32 = 0.024_771_84;

pub(super) trait RecordHost: UiHost {
    fn record(&mut self, op: u32, a: i64, b: i64, words: Vec<u32>) -> i64;
}

fn add_like(h: &mut impl RecordHost, c: EeScreensManagerControl) {
    h.record(
        EE_SCREENS_UM_OP_ADD_LIKE,
        0,
        0,
        vec![
            c.template_id as u32,
            c.id as u32,
            c.form_index as u32,
            c.group,
            c.left.to_bits(),
            c.right.to_bits(),
            c.top.to_bits(),
            c.bottom.to_bits(),
            c.string_begin as u32,
            c.string_end as u32,
            c.help,
        ],
    );
}

fn move_h(h: &mut impl RecordHost, first: i32, last: i32, left_delta: f32, right_delta: f32) {
    h.record(
        EE_SCREENS_UM_OP_MOVE,
        0,
        0,
        vec![EE_SCREENS_UM_FORM_LOBBY as u32, first as u32, last as u32, left_delta.to_bits(), right_delta.to_bits()],
    );
}

pub(super) fn add_port_controls(h: &mut impl RecordHost) {
    // the settings' texture resolution combo box, in the video tab's right column below the weather effects check
    // box: a copy of the video card combo box (151) with the strings 33100..33102
    add_like(
        h,
        EeScreensManagerControl {
            template_id: TEXTURE_RESOLUTION_TEMPLATE,
            id: EE_SCREENS_UM_TEXTURE_RESOLUTION_ID,
            form_index: EE_SCREENS_UM_TEXTURE_RESOLUTION_INDEX,
            group: 1,
            left: 0.2473,
            right: 0.4614,
            top: 0.325,
            bottom: 0.325 + 0.025 + 3.0 * 0.022,
            string_begin: EE_SCREENS_UM_TEXTURE_RESOLUTION_STRING,
            string_end: EE_SCREENS_UM_TEXTURE_RESOLUTION_STRING + 2,
            help: EE_SCREENS_UM_TEXTURE_RESOLUTION_HELP as u32,
        },
    );
    // the modern display settings, the zoom-out, the master volume, the output device, the background mute
    for (i, &(template_id, form_index, group, left, right, top, lines, begin, end, help)) in
        PORT_CONTROLS.iter().enumerate()
    {
        let bottom = if lines >= 0.0 { top + 0.025 + lines * 0.022 } else { top + 0.0245 };
        add_like(
            h,
            EeScreensManagerControl {
                template_id,
                id: EE_SCREENS_UM_TEXTURE_RESOLUTION_ID + 1 + i as i32,
                form_index,
                group,
                left,
                right,
                top,
                bottom,
                string_begin: begin,
                string_end: end,
                help,
            },
        );
    }
    // the lobby's player column narrower (the name combo boxes 30..45 and labels 46..61), the columns right of it
    // (the headers 3..6, the slots' controls 62..173) moved left by as much
    move_h(h, 30, 61, 0.0, -LOBBY_PLAYER_SHRINK);
    move_h(h, 3, 6, -LOBBY_PLAYER_SHRINK, -LOBBY_PLAYER_SHRINK);
    move_h(h, 62, 173, -LOBBY_PLAYER_SHRINK, -LOBBY_PLAYER_SHRINK);
    // the lobby's engine column where the ping column is: the header a copy of the ping label (2507), per slot a
    // combo box like the citizens combo (2629) and a label like the citizens label (2645)
    let left = 0.4282 - LOBBY_PLAYER_SHRINK;
    let right = 0.5200 - LOBBY_PLAYER_SHRINK;
    let lines = (h.op(EE_SCREENS_UM_OP_ENGINE_COUNT, 0, 0, 0) as u32).min(ENGINE_LIST_LINES_MAX);
    add_like(
        h,
        EeScreensManagerControl {
            template_id: 2507,
            id: EE_SCREENS_UM_ENGINE_ID,
            form_index: EE_SCREENS_UM_ENGINE_HEADER,
            group: 0,
            left,
            right,
            top: 0.058_670_145,
            bottom: 0.102_998_696,
            string_begin: EE_SCREENS_UM_ENGINE_HEADER_STRING,
            string_end: 0,
            help: EE_SCREENS_UM_ENGINE_HELP as u32,
        },
    );
    for slot in 0..16i32 {
        let top = ENGINE_ROW_TOP + slot as f32 * ENGINE_ROW_STEP;
        add_like(
            h,
            EeScreensManagerControl {
                template_id: 2629,
                id: EE_SCREENS_UM_ENGINE_ID + 1 + slot,
                form_index: EE_SCREENS_UM_ENGINE_COMBO + slot,
                group: 1,
                left,
                right,
                top,
                bottom: top + 0.025 + lines as f32 * ENGINE_LIST_LINE,
                string_begin: EE_SCREENS_UM_ENGINE_CLASSIC,
                string_end: EE_SCREENS_UM_ENGINE_RANDOM,
                help: EE_SCREENS_UM_ENGINE_HELP as u32,
            },
        );
        add_like(
            h,
            EeScreensManagerControl {
                template_id: 2645,
                id: EE_SCREENS_UM_ENGINE_ID + 17 + slot,
                form_index: EE_SCREENS_UM_ENGINE_LABEL + slot,
                group: 1,
                left,
                right,
                top,
                bottom: top + ENGINE_ROW_HEIGHT,
                string_begin: EE_SCREENS_UM_ENGINE_CLASSIC,
                string_end: 0,
                help: EE_SCREENS_UM_ENGINE_HELP as u32,
            },
        );
    }
}
