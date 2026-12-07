//! The post-game summary's host over the C++ calls (`post_game.rs`; `UI Events/EEScreens.cpp`).

use core::ffi::c_int;
use std::sync::Mutex;

use crate::screens::menus_ffi::Form;
use crate::screens::post_game::{EeScreensPgsHistory, EeScreensPgsRecord, PostGame, PostGameHost};

static POST_GAME: Mutex<PostGame> = Mutex::new(PostGame::new());

/// One of the summary's events and its result; `None` for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> Option<i32> {
    crate::screens::post_game::dispatch(host, &POST_GAME, event)
}

impl PostGameHost for Form {
    fn call(&mut self, op: u32, a: u32, b: u32, c: u32, d: u32) -> u32 {
        self.op(op, a, b, c, d)
    }
    fn text(&mut self, which: u32, arg: u32) -> Option<Vec<u8>> {
        self.get_checked(which, arg)
    }
    fn put_text(&mut self, which: u32, arg: u32, text: &[u8]) -> u32 {
        self.put(which, arg, text)
    }
    fn history(&mut self) -> EeScreensPgsHistory {
        history()
    }
    fn record(&mut self, index: u32) -> EeScreensPgsRecord {
        record(index)
    }
}

/// `gWorld.mStatistics` (traced: SGVW `PH`).
fn history() -> EeScreensPgsHistory {
    let begun = crate::screens::sgvw::begin();
    let out = crate::screens::post_game_calls::history(&mut crate::screens::game_cpp::Ffi);
    if let Some(g) = begun {
        crate::screens::sgvw::record(g, &format!("PH {out:?}"));
    }
    out
}

/// Record `index` of the statistics (traced: SGVW `PR`).
fn record(index: u32) -> EeScreensPgsRecord {
    let begun = crate::screens::sgvw::begin();
    let out = crate::screens::post_game_calls::record(&mut crate::screens::game_cpp::Ffi, index);
    if let Some(g) = begun {
        crate::screens::sgvw::record(g, &format!("PR {index} {out:?}"));
    }
    out
}

/// The colours of the statistics' records (toolkit.rs's combined graph).
pub(crate) fn record_colours() -> Vec<[f32; 3]> {
    (0..history().records).map(|i| record(i).colour).collect()
}

/// The summary's line graph's value format (`EEUIPGSLineGraph::FormatXValues` for `axis` 0, the game's time,
/// `FormatYValues` for 1) into `out` (`capacity` bytes); its length in bytes (ee_ui graphobj.rs's format).
pub unsafe extern "C" fn ee_screens_pgs_format(axis: c_int, value: f32, out: *mut u8, capacity: usize) -> usize {
    let text = if axis == 0 {
        crate::screens::post_game::format_x(value, crate::gamecpp::records::g_physics_saved().mGameTime as u32)
    } else {
        crate::screens::post_game::format_y(value)
    };
    core::ptr::copy_nonoverlapping(text.as_ptr(), out, text.len().min(capacity));
    text.len().min(capacity)
}
