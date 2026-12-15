//! The post-game summary reads statistics and dispatches game effects without a toolkit form.

use crate::screens::game_cpp::{Cpp, Ffi};
use crate::screens::menus::EE_SCREENS_OP_OPEN_FORM;
use crate::screens::post_game::{
    EeScreensPgsHistory, EeScreensPgsRecord, PostGameHost, EE_SCREENS_GAME_PGS_PAGE, EE_SCREENS_PGS_CLOSE,
    EE_SCREENS_PGS_OPEN, EE_SCREENS_TEXT_PGS_CAMPAIGN, EE_SCREENS_TEXT_PGS_NAME,
};
use crate::screens::settings_form::EE_SCREENS_OP_CLOSE_FORM;
use crate::screens::{game_calls, game_texts, post_game_calls, sgvw, texts_calls, ui_objects_ffi};

pub(crate) struct GameHost;

pub(crate) fn opened() {
    dispatch(EE_SCREENS_PGS_OPEN);
}
pub(crate) fn closed() {
    dispatch(EE_SCREENS_PGS_CLOSE);
}

/// One of the summary's events and its result; `None` for another screen's.
pub(crate) fn dispatch(event: u32) -> Option<i32> {
    crate::screens::post_game::dispatch_model(&mut GameHost, event)
}

impl PostGameHost for GameHost {
    fn call(&mut self, op: u32, a: u32, b: u32, c: u32, d: u32) -> u32 {
        match op {
            EE_SCREENS_OP_OPEN_FORM | EE_SCREENS_OP_CLOSE_FORM => ui_objects_ffi::screens(op, a, b).unwrap_or(0),
            EE_SCREENS_GAME_PGS_PAGE => {
                let begun = sgvw::begin();
                let page = Ffi.gv_pgs_page() as u32;
                if let Some(g) = begun {
                    sgvw::record(g, &format!("V {op} {a} {b} -> {page}"));
                }
                page
            }
            _ => game_calls::call(&mut Ffi, 0, op, a, b, c, d).unwrap_or(0),
        }
    }
    fn text(&mut self, which: u32, arg: u32) -> Option<Vec<u8>> {
        if matches!(which, EE_SCREENS_TEXT_PGS_CAMPAIGN | EE_SCREENS_TEXT_PGS_NAME) {
            let begun = sgvw::begin();
            let text = post_game_calls::history_text(&mut Ffi, which, arg);
            if let Some(g) = begun {
                sgvw::record(g, &format!("T {which} {arg} -> {}", sgvw::quote(&text)));
            }
            return Some(text);
        }
        game_texts::text(&mut Ffi, 0, which, arg).or_else(|| texts_calls::text(&mut Ffi, 0, which, arg)).flatten()
    }
    fn put_text(&mut self, which: u32, arg: u32, text: &[u8]) -> u32 {
        game_texts::put(&mut Ffi, 0, which, arg, text)
            .or_else(|| texts_calls::put(&mut Ffi, 0, which, arg, text))
            .unwrap_or(0)
    }
    fn history(&mut self) -> EeScreensPgsHistory {
        history()
    }
    fn record(&mut self, index: u32) -> EeScreensPgsRecord {
        record(index)
    }
    fn series(&mut self, record: u32, index: u32) -> Vec<ee_sim::units::player_stats::EeUnitsStatPoint> {
        crate::gamecpp::stats_history::with(|history| {
            history
                .records
                .get(record as usize)
                .and_then(|r| r.statistics.series.get(index as usize))
                .map(|series| series.points.clone())
                .unwrap_or_default()
        })
    }
}

/// `gWorld.mStatistics` (traced: SGVW `PH`).
fn history() -> EeScreensPgsHistory {
    let begun = sgvw::begin();
    let out = post_game_calls::history(&mut Ffi);
    if let Some(g) = begun {
        sgvw::record(g, &format!("PH {out:?}"));
    }
    out
}

/// Record `index` of the statistics (traced: SGVW `PR`).
fn record(index: u32) -> EeScreensPgsRecord {
    let begun = sgvw::begin();
    let out = post_game_calls::record(&mut Ffi, index);
    if let Some(g) = begun {
        sgvw::record(g, &format!("PR {index} {out:?}"));
    }
    out
}
