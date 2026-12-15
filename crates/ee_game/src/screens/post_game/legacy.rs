//! Original form events for the captured C++ host replay. The replay supplies every control and
//! graph response. No toolkit object is allocated, and this module is absent in game builds.

use super::*;
use crate::screens::menus::{EE_SCREENS_OP_SHOW, EE_SCREENS_TEXT_LABEL, EE_SCREENS_TEXT_STRING};
use crate::screens::scenario_screens::EE_SCREENS_OP_REMOVE_BACKGROUND;
use crate::screens::settings_form::{
    EE_SCREENS_OP_BACKGROUND, EE_SCREENS_OP_CHECK_RADIO, EE_SCREENS_OP_CONTROL_ID, EE_SCREENS_OP_GROUP,
    EE_SCREENS_OP_LABEL_NUMBER,
};
use std::sync::Mutex;

/// (control, coordinate 0 left, 1 top, 2 right, 3 bottom) -> its rectangle's coordinate (float bits).
pub const EE_SCREENS_OP_PGS_RECT: u32 = 0x2d2;
/// (coordinate, float bits) the host's rectangle register.
pub const EE_SCREENS_OP_PGS_SET_R: u32 = 0x2d3;
/// (control) `SetRectangle(the register)`.
pub const EE_SCREENS_OP_PGS_APPLY_R: u32 = 0x2d4;
/// (control, float bits) `SetBgOpacity` (virtual).
pub const EE_SCREENS_OP_PGS_BG_OPACITY: u32 = 0x2d5;
/// (control) `SetDirty(true)`.
pub const EE_SCREENS_OP_PGS_DIRTY: u32 = 0x2d6;
/// (graph, series, enabled) the graph's `SetIsSeriesEnabled`.
pub const EE_SCREENS_OP_PGS_SERIES_ENABLED: u32 = 0x2d7;
/// (graph) the line graph's `ShowGraph`.
pub const EE_SCREENS_OP_PGS_SHOW_GRAPH: u32 = 0x2d8;
/// (graph) `ClearAllSeries`.
pub const EE_SCREENS_OP_PGS_CLEAR_GRAPH: u32 = 0x2d9;
/// (record, series) the line graph's `AddGraphSeries` of the record's statistics series in its colour.
pub const EE_SCREENS_GAME_PGS_ADD_SERIES: u32 = 0x2da;
/// (graph) `PruneGraph`.
pub const EE_SCREENS_OP_PGS_PRUNE: u32 = 0x2db;
/// The host's series register: `ClearAllDataPoints`; (x, y) `AddDataPoint`; (graph) the graph's `AddSeries` of it.
pub const EE_SCREENS_OP_PGS_SERIES_CLEAR: u32 = 0x2dc;
pub const EE_SCREENS_OP_PGS_SERIES_POINT: u32 = 0x2dd;
pub const EE_SCREENS_OP_PGS_SERIES_ADD: u32 = 0x2de;
/// Graph 0x17 rebuilt as `CombineGraph` of 0x0e and 0x0d, each series in its record's colour.
pub const EE_SCREENS_GAME_PGS_COMBINE: u32 = 0x2df;
/// The line graph's axis labels: no y, x.
pub const EE_SCREENS_OP_PGS_AXES: u32 = 0x2e0;
/// (graph) -> its `GetMaxY` / `GetMinY`; (graph, series) -> the series' `GetMaxY`; (graph) -> `GetSeriesCount`;
/// (graph, series) -> its point count; (graph, series, point, axis 0 x 1 y) -> the point's coordinate.
pub const EE_SCREENS_OP_PGS_MAX_Y: u32 = 0x2e1;
pub const EE_SCREENS_OP_PGS_MIN_Y: u32 = 0x2e2;
pub const EE_SCREENS_OP_PGS_SERIES_MAX_Y: u32 = 0x2e3;
pub const EE_SCREENS_OP_PGS_SERIES_COUNT: u32 = 0x2e4;
pub const EE_SCREENS_OP_PGS_POINT_COUNT: u32 = 0x2e5;
pub const EE_SCREENS_OP_PGS_POINT: u32 = 0x2e6;
/// `SetFormManager(new EEPGSFormManager)` (its graphs empty).
pub const EE_SCREENS_GAME_PGS_NEW_MANAGER: u32 = 0x2e7;
/// (control, red, green, blue bits) `SetBgColor` (virtual).
pub const EE_SCREENS_OP_PGS_BG_COLOUR: u32 = 0x2e8;
/// (0 height, 1 width) -> the manager's screen's window size; the form's designed size.
pub const EE_SCREENS_GAME_PGS_WINDOW: u32 = 0x2e9;
pub const EE_SCREENS_OP_PGS_DESIGNED: u32 = 0x2ea;
/// (control) -> 1 when it is a status bar / a bitmap (`dynamic_cast`) / not NULL; -> its `GetIndex`.
pub const EE_SCREENS_OP_PGS_IS_BAR: u32 = 0x2eb;
pub const EE_SCREENS_OP_PGS_IS_BITMAP: u32 = 0x2ec;
pub const EE_SCREENS_OP_PGS_EXISTS: u32 = 0x2ed;
pub const EE_SCREENS_OP_PGS_INDEX: u32 = 0x2ee;
/// (template, player, group) a new status bar like the template's (id and index + player - 1, its border) at the
/// register, no text in Tahoma 8, added to the group -> its index.
pub const EE_SCREENS_OP_PGS_NEW_BAR: u32 = 0x2ef;
/// (template, bar) the bar's string id and text style the template's.
pub const EE_SCREENS_OP_PGS_TEXT_STYLE: u32 = 0x2f0;
/// (id, index, group) a new gold star bitmap (the template's rectangle, `textures\gold star`) added to the group.
pub const EE_SCREENS_OP_PGS_NEW_STAR: u32 = 0x2f1;
/// (bar, float bits) `SetStatusBarOpacity`; (bar, max, value) `SetRange(0, max)` and `SetCurrentRangeValue`;
/// (control) -> `GetBgOpacity` bits; (bar, red, green, blue bits) `SetStatusBarColor`.
pub const EE_SCREENS_OP_PGS_BAR_OPACITY: u32 = 0x2f2;
pub const EE_SCREENS_OP_PGS_BAR_RANGE: u32 = 0x2f3;
pub const EE_SCREENS_OP_PGS_GET_BG_OPACITY: u32 = 0x2f4;
pub const EE_SCREENS_OP_PGS_BAR_COLOUR: u32 = 0x2f5;
pub const EE_SCREENS_GAME_PGS_SCREENSHOT: u32 = 0x2f8;
/// (control, group) `RemoveControl` and delete it.
pub const EE_SCREENS_OP_PGS_REMOVE: u32 = 0x2fa;
/// Put (graph): its title, y label, x label.
pub const EE_SCREENS_TEXT_PGS_TITLE: u32 = 0x8b;
pub const EE_SCREENS_TEXT_PGS_Y_LABEL: u32 = 0x8c;
pub const EE_SCREENS_TEXT_PGS_X_LABEL: u32 = 0x8d;
/// Put (bar): `SetText(text, NULL)`.
pub const EE_SCREENS_TEXT_PGS_BAR: u32 = 0x8e;
/// The graphs: the line graph's stored 0..=30, its shown one, the form manager's.
pub const PGS_GRAPH_SHOWN: u32 = 31;
const PGS_GRAPH_ECONOMY_SCORE: u32 = 32;
const PGS_GRAPH_TOTAL_COLLECTED: u32 = 33;
const PGS_GRAPH_TOTAL_SPENT: u32 = 34;
const PGS_GRAPH_EPOCH_SCORE: u32 = 35;
const PGS_GRAPH_MILITARY_SCORE: u32 = 36;
const PGS_GRAPH_SPEED_RATING: u32 = 37;
const PGS_GRAPH_SOCIETY_SCORE: u32 = 38;
const PGS_GRAPH_SCORE: u32 = 39;

// the controls, groups, forms, strings
const PGS_LINE_GRAPH: u32 = 0;
const PGS_TAB_SUMMARY: u32 = 34;
const PGS_TAB_TIME_LINE: u32 = 35;
const PGS_TAB_MILITARY: u32 = 36;
const PGS_TAB_ECONOMY: u32 = 37;
const PGS_TAB_EPOCH: u32 = 38;
const PGS_TAB_SOCIETY: u32 = 39;
const PGS_TAB_MISC: u32 = 40;
const PGS_MAIN_TITLE: u32 = 43;
const PGS_GOLD_STAR: u32 = 790;
const PGS_IDS_POST_GAME_STATISTICS: u32 = 31232;
const PGS_IDS_SPACED_DASH: u32 = 31282;
const PGS_IDS_TABS: [u32; 7] = [31237, 31238, 31239, 31240, 31241, 31242, 31244];
const PGS_IDS_STATISTIC_SERIES_FIRST: u32 = 31200;
const PGS_IDS_OVER_TIME: u32 = 31233;
const PGS_IDS_GAME_TIME_MINUTES_SECONDS: u32 = 31234;
const PGS_IDS_N: u32 = 31281;
const PGS_HIDDEN: u32 = 0;
const PGS_SHOWN: u32 = 1;
/// The bars' opacity (`kBarOpacity`).
const PGS_BAR_OPACITY: f32 = 0.38;

/// The summary's state: the shown graph's cycle, the controls it added, the time line's epochs, the reports.
#[derive(Debug, Default)]
pub struct PostGame {
    graph_index: u32,
    /// The bars and stars added (control index, entity group), in order.
    controls: Vec<(u32, u32)>,
    first_time: u32,
    last_time: u32,
    reports: Vec<PlayerReport>,
    game: GameReport,
}

impl PostGame {
    pub const fn new() -> Self {
        PostGame {
            graph_index: 0,
            controls: Vec::new(),
            first_time: 0,
            last_time: 0,
            reports: Vec::new(),
            game: GameReport { start_time: 0, end_time: 0, players: 0, humans: 0 },
        }
    }
}

fn string<H: PostGameHost + ?Sized>(h: &mut H, id: u32) -> Vec<u8> {
    h.text(EE_SCREENS_TEXT_STRING, id).unwrap_or_default()
}
fn f(bits: u32) -> f32 {
    f32::from_bits(bits)
}
/// A float's truncation as x64's `cvttss2si` (the original's `(long)` casts): out of range or NaN gives `i32::MIN`.
pub(super) fn truncate(value: f32) -> i32 {
    if value.is_nan() || value >= 2147483648.0 || value < -2147483648.0 {
        i32::MIN
    } else {
        value as i32
    }
}
/// A control's rectangle (left, top, right, bottom).
fn rect<H: PostGameHost + ?Sized>(h: &mut H, control: u32) -> [f32; 4] {
    let mut r = [0.0; 4];
    for (k, v) in r.iter_mut().enumerate() {
        *v = f(op2(h, EE_SCREENS_OP_PGS_RECT, control, k as u32));
    }
    r
}
fn set_rect<H: PostGameHost + ?Sized>(h: &mut H, control: u32, r: [f32; 4]) {
    load_r(h, r);
    op(h, EE_SCREENS_OP_PGS_APPLY_R, control);
}
fn load_r<H: PostGameHost + ?Sized>(h: &mut H, r: [f32; 4]) {
    for (k, v) in r.iter().enumerate() {
        op2(h, EE_SCREENS_OP_PGS_SET_R, k as u32, v.to_bits());
    }
}
fn show<H: PostGameHost + ?Sized>(h: &mut H, control: u32, mode: u32) {
    op2(h, EE_SCREENS_OP_SHOW, control, mode);
}
fn colour_op<H: PostGameHost + ?Sized>(h: &mut H, op: u32, control: u32, c: [f32; 3]) {
    h.call(op, control, c[0].to_bits(), c[1].to_bits(), c[2].to_bits());
}

/// `SetTabOpacity`: the 16 player name labels' background opacity, each redrawn.
fn tab_opacity<H: PostGameHost + ?Sized>(h: &mut H, opacity: f32) {
    for i in 1..17 {
        op2(h, EE_SCREENS_OP_PGS_BG_OPACITY, i, opacity.to_bits());
        op(h, EE_SCREENS_OP_PGS_DIRTY, i);
    }
}

/// `HideTabs`: every tab's group hidden; in a scenario the Economy tab hidden and the Summary, Military and Society
/// tabs moved into the Time Line, Epoch and Misc tabs' columns; the name labels transparent.
fn hide_tabs<H: PostGameHost + ?Sized>(h: &mut H) {
    for i in 1..=7 {
        h.call(EE_SCREENS_OP_GROUP, i, 0, 0, 0);
    }
    if h.history().is_scenario {
        show(h, PGS_TAB_ECONOMY, PGS_HIDDEN);
        for (column, moved) in
            [(PGS_TAB_TIME_LINE, PGS_TAB_SUMMARY), (PGS_TAB_EPOCH, PGS_TAB_MILITARY), (PGS_TAB_MISC, PGS_TAB_SOCIETY)]
        {
            let mut r = rect(h, column);
            let m = rect(h, moved);
            r[1] = m[1];
            r[3] = m[3];
            set_rect(h, moved, r);
        }
    }
    tab_opacity(h, 0.0);
}

/// A tab's event: the page remembered, the title "Post Game Statistics - TAB", the tabs hidden, the page's group
/// shown (the time line's names tinted).
fn tab<H: PostGameHost + ?Sized>(h: &mut H, page: u32) {
    op(h, EE_SCREENS_GAME_PGS_SET_PAGE, page);
    let summary = string(h, PGS_IDS_POST_GAME_STATISTICS);
    let separator = string(h, PGS_IDS_SPACED_DASH);
    let name = string(h, PGS_IDS_TABS[page as usize - 1]);
    let mut title = summary;
    title.push(b' ');
    title.extend_from_slice(&separator);
    title.push(b' ');
    title.extend_from_slice(&name);
    h.put_text(EE_SCREENS_TEXT_LABEL, PGS_MAIN_TITLE, &title);
    hide_tabs(h);
    h.call(EE_SCREENS_OP_GROUP, page, 1, 0, 0);
    if page == 2 {
        tab_opacity(h, PGS_BAR_OPACITY);
    }
}

/// `SetSeriesEnabled`: one player's series shown or hidden on the shown graph and the 30 statistics graphs.
fn series_enabled<H: PostGameHost + ?Sized>(h: &mut H, series: u32, enabled: bool) {
    h.call(EE_SCREENS_OP_PGS_SERIES_ENABLED, PGS_GRAPH_SHOWN, series, enabled as u32, 0);
    for i in 1..31 {
        h.call(EE_SCREENS_OP_PGS_SERIES_ENABLED, i, series, enabled as u32, 0);
    }
    op(h, EE_SCREENS_OP_PGS_DIRTY, PGS_LINE_GRAPH);
}

/// `HideBars`: every name, check box and team number, every bar and star, the epoch labels hidden.
fn hide_bars<H: PostGameHost + ?Sized>(h: &mut H) {
    for i in 1..17 {
        show(h, i, PGS_HIDDEN);
        show(h, i + 16, PGS_HIDDEN);
        show(h, i + 0x5eb, PGS_HIDDEN);
    }
    for i in 0x32..=0x315 {
        let star = op(h, EE_SCREENS_OP_PGS_IS_BITMAP, i + 0x2e4) != 0;
        let bar = op(h, EE_SCREENS_OP_PGS_IS_BAR, i) != 0;
        if bar {
            show(h, i, PGS_HIDDEN);
        }
        if star {
            show(h, i + 0x2e4, PGS_HIDDEN);
        }
    }
    for i in 0x208..=0x216 {
        if op(h, EE_SCREENS_OP_PGS_EXISTS, i) != 0 {
            show(h, i, PGS_HIDDEN);
        }
    }
}

/// `BuildGraphs`: the 30 statistics graphs from each player's history and the totals (collected, net spent, the
/// speed rating, the scores); graph 0x17 as 0x0e combined with 0x0d, shown; the time line's first and last epochs.
fn build_graphs<H: PostGameHost + ?Sized>(h: &mut H, state: &mut PostGame) {
    let history = h.history();
    let mut last: u32 = 0;
    let mut first_time: u32 = 15;
    for i in 1..history.records {
        let record = h.record(i);
        let seconds = record.end_time as f32 * 0.001f32;
        let mut produced: u32 = 0;
        let mut gathered: u32 = 0;
        let mut spent: u32 = 0;
        let mut tribute: u32 = 0;
        let mut clicks: u32 = 0;
        let mut hot_keys: u32 = 0;
        for j in 1..31u32 {
            let value = record.values[j as usize];
            match j {
                12 => {
                    if value > last {
                        last = value;
                    }
                    let start = if record.epoch_points <= 1 { 0 } else { record.epoch_second };
                    if start < first_time {
                        first_time = start;
                    }
                }
                18 => tribute = value,
                20 => hot_keys = value,
                21 => clicks = value,
                _ => {}
            }
            // the resources' series 7..11: food, wood, gold, stone, iron
            let resource = match j {
                7 => Some((2, 0)),
                8 => Some((3, 1)),
                9 => Some((5, 3)),
                10 => Some((4, 2)),
                11 => Some((6, 4)),
                _ => None,
            };
            if let Some((kind, level)) = resource {
                gathered = gathered.wrapping_add(value);
                spent = spent.wrapping_add(record.resources[kind]);
                produced = produced.wrapping_add(history.levels[level]);
            }
            op2(h, EE_SCREENS_GAME_PGS_ADD_SERIES, i, j);
            let name = string(h, j + PGS_IDS_STATISTIC_SERIES_FIRST);
            let over = string(h, PGS_IDS_OVER_TIME);
            let mut title = name.clone();
            title.push(b' ');
            title.extend_from_slice(&over);
            h.put_text(EE_SCREENS_TEXT_PGS_TITLE, j, &title);
            let label = string(h, PGS_IDS_GAME_TIME_MINUTES_SECONDS);
            h.put_text(EE_SCREENS_TEXT_PGS_Y_LABEL, j, &name);
            h.put_text(EE_SCREENS_TEXT_PGS_X_LABEL, j, &label);
            op(h, EE_SCREENS_OP_PGS_PRUNE, j);
        }
        gathered = gathered.wrapping_add(tribute);
        let net = produced.wrapping_sub(spent).wrapping_add(gathered) as i32;
        let speed = truncate((hot_keys as f32 * 3.0f32 + clicks as f32) * 1000.0f32 / seconds + 0.5f32);
        for (graph, value) in [
            (PGS_GRAPH_TOTAL_COLLECTED, gathered),
            (PGS_GRAPH_TOTAL_SPENT, net.max(0) as u32),
            (PGS_GRAPH_SPEED_RATING, speed as u32),
            (PGS_GRAPH_SCORE, record.score),
            (PGS_GRAPH_ECONOMY_SCORE, record.economy_score),
            (PGS_GRAPH_EPOCH_SCORE, record.epoch_score),
            (PGS_GRAPH_MILITARY_SCORE, record.military_score),
            (PGS_GRAPH_SOCIETY_SCORE, record.tech_score),
        ] {
            op(h, EE_SCREENS_OP_PGS_SERIES_CLEAR, 0);
            op2(h, EE_SCREENS_OP_PGS_SERIES_POINT, 0, value);
            op(h, EE_SCREENS_OP_PGS_SERIES_ADD, graph);
        }
    }
    op(h, EE_SCREENS_GAME_PGS_COMBINE, 0);
    state.first_time = first_time;
    state.last_time = last;
    op(h, EE_SCREENS_OP_PGS_AXES, 0);
    op(h, EE_SCREENS_OP_PGS_SHOW_GRAPH, 0x17);
}

/// `AddStatusBar`: player `player`'s bar beside the template bar (made on first use, then moved), its value (or the
/// text) on it; the best value gets a gold star (the lowest for the losses' bars); a time line bar is full and flat.
#[allow(clippy::too_many_arguments)]
fn add_status_bar<H: PostGameHost + ?Sized>(
    h: &mut H,
    state: &mut PostGame,
    template: u32,
    graph: u32,
    colour: [f32; 3],
    player: u32,
    group: u32,
    text: &[u8],
) {
    let window_height = op(h, EE_SCREENS_GAME_PGS_WINDOW, 0);
    let designed_height = op(h, EE_SCREENS_OP_PGS_DESIGNED, 0);
    let template_index = op(h, EE_SCREENS_OP_PGS_INDEX, template);
    let bar = template_index.wrapping_add(player).wrapping_sub(1);
    let exists = op(h, EE_SCREENS_OP_PGS_IS_BAR, bar) != 0;
    let mut r = rect(h, template);
    let height = r[3] - r[1];
    let series = player.wrapping_sub(1);
    r[1] += (10.0f32 / designed_height as f32 * window_height as f32 + height) * series as f32;
    r[3] = r[1] + height;
    load_r(h, r);
    let bar = if !exists {
        let index = h.call(EE_SCREENS_OP_PGS_NEW_BAR, template, player, group, 0);
        state.controls.push((index, group));
        index
    } else {
        op(h, EE_SCREENS_OP_PGS_APPLY_R, bar);
        bar
    };
    let bar_index = op(h, EE_SCREENS_OP_PGS_INDEX, bar);
    let time_line = (0x226..=0x315).contains(&bar_index);
    let low_is_best = template_index == 0x42 || template_index == 0x62;
    op2(h, EE_SCREENS_OP_PGS_TEXT_STYLE, template, bar);
    let value = op2(h, EE_SCREENS_OP_PGS_SERIES_MAX_Y, graph, series) as i32;
    let shown = if !text.is_empty() { text.to_vec() } else { value.to_string().into_bytes() };
    h.put_text(EE_SCREENS_TEXT_PGS_BAR, bar, &shown);
    let star = bar_index.wrapping_add(0x2e5);
    let has_star = op(h, EE_SCREENS_OP_PGS_IS_BITMAP, star) != 0;
    if has_star {
        show(h, star, PGS_HIDDEN);
    }
    if !time_line {
        let max = op(h, EE_SCREENS_OP_PGS_MAX_Y, graph) as i32;
        let best = (!low_is_best && value == max && value != 0)
            || (low_is_best && value == op(h, EE_SCREENS_OP_PGS_MIN_Y, graph) as i32);
        if best && op(h, EE_SCREENS_OP_PGS_IS_BITMAP, PGS_GOLD_STAR) != 0 {
            let id = op(h, EE_SCREENS_OP_CONTROL_ID, PGS_GOLD_STAR).wrapping_add(bar_index).wrapping_sub(0x31);
            let bar_rect = rect(h, bar);
            let side = bar_rect[3] - bar_rect[1];
            let star_rect = [r[0], r[1], r[0] + side, r[1] + side];
            if !has_star {
                h.call(EE_SCREENS_OP_PGS_NEW_STAR, id, star, group, 0);
                state.controls.push((star, group));
            }
            set_rect(h, star, star_rect);
            show(h, star, PGS_SHOWN);
        }
        op2(h, EE_SCREENS_OP_PGS_BG_OPACITY, bar, PGS_BAR_OPACITY.to_bits());
        op2(h, EE_SCREENS_OP_PGS_BAR_OPACITY, bar, PGS_BAR_OPACITY.to_bits());
        h.call(EE_SCREENS_OP_PGS_BAR_RANGE, bar, max as u32, value as u32, 0);
    } else {
        let opacity = op(h, EE_SCREENS_OP_PGS_GET_BG_OPACITY, template);
        op2(h, EE_SCREENS_OP_PGS_BG_OPACITY, bar, opacity);
        op2(h, EE_SCREENS_OP_PGS_BAR_OPACITY, bar, opacity);
        h.call(EE_SCREENS_OP_PGS_BAR_RANGE, bar, 1, 1, 0);
    }
    colour_op(h, EE_SCREENS_OP_PGS_BAR_COLOUR, bar, colour);
    show(h, bar, PGS_SHOWN);
}

/// The bars of a tab: `count` templates from `first` 16 apart, each with its graph (`None`: skipped), in `group`.
#[allow(clippy::too_many_arguments)]
fn show_bars<H: PostGameHost + ?Sized>(
    h: &mut H,
    state: &mut PostGame,
    first: u32,
    graphs: &[u32],
    colour: [f32; 3],
    player: u32,
    group: u32,
    texts: &dyn Fn(&mut H, u32) -> Vec<u8>,
) {
    for (i, &graph) in graphs.iter().enumerate() {
        let template = first + i as u32 * 16;
        if op(h, EE_SCREENS_OP_PGS_EXISTS, template) == 0 {
            continue;
        }
        let text = texts(h, i as u32);
        add_status_bar(h, state, template, graph, colour, player, group, &text);
    }
}

/// `ShowMilitary`: the military tab's six bars; the units killed and lost into the player's report.
fn show_military<H: PostGameHost + ?Sized>(h: &mut H, state: &mut PostGame, colour: [f32; 3], player: u32) {
    let graphs = [3, 4, 2, 1, 5, 0x0d];
    for (i, &graph) in graphs.iter().enumerate() {
        let template = 0x32 + i as u32 * 16;
        if op(h, EE_SCREENS_OP_PGS_EXISTS, template) == 0 {
            continue;
        }
        if i < 2 {
            let value = op2(h, EE_SCREENS_OP_PGS_SERIES_MAX_Y, graph, player.wrapping_sub(1)) as i32;
            let report = &mut state.reports[player as usize - 1];
            if i == 0 {
                report.units_killed = value;
            } else {
                report.units_lost = value;
            }
        }
        add_status_bar(h, state, template, graph, colour, player, 3, b"");
    }
}

/// `ShowEpochs`: the epoch tab's bars and labels spread over the epochs reached, each bar labelled with when the
/// player reached that epoch ("N/A" when it did not).
fn show_epochs<H: PostGameHost + ?Sized>(h: &mut H, state: &mut PostGame, colour: [f32; 3], player: u32) {
    let window_width = op(h, EE_SCREENS_GAME_PGS_WINDOW, 1);
    let designed_width = op(h, EE_SCREENS_OP_PGS_DESIGNED, 1);
    let scale = window_width as f32 / designed_width as f32;
    let left = scale * 250.0f32;
    let right = scale * 945.0f32;
    let count = state.last_time.wrapping_sub(state.first_time).wrapping_add(1);
    let step = (right - left) / count as f32;
    let first = state.first_time;
    let series = player.wrapping_sub(1);
    let mut i: u32 = 0;
    while i < count {
        let epoch = first.wrapping_add(i);
        let bar = epoch.wrapping_mul(16).wrapping_add(0x226);
        let label = epoch.wrapping_add(0x208);
        let mut text = string(h, PGS_IDS_N);
        let x0 = i as f32 * step + left;
        let x1 = i.wrapping_add(1) as f32 * step + left;
        if op(h, EE_SCREENS_OP_PGS_EXISTS, bar) != 0 {
            if op(h, EE_SCREENS_OP_PGS_SERIES_COUNT, 0x0c) > series {
                let points = op2(h, EE_SCREENS_OP_PGS_POINT_COUNT, 0x0c, series);
                for j in 0..points {
                    if h.call(EE_SCREENS_OP_PGS_POINT, 0x0c, series, j, 1) != epoch {
                        continue;
                    }
                    let time = h.call(EE_SCREENS_OP_PGS_POINT, 0x0c, series, j, 0);
                    let hours = if time >= 3600000 { time / 3600000 } else { 0 };
                    let minutes =
                        if time >= 60000 { time.wrapping_sub(hours.wrapping_mul(3600000)) / 60000 } else { 0 };
                    let seconds =
                        time.wrapping_sub(hours.wrapping_mul(3600000)).wrapping_sub(minutes.wrapping_mul(60000)) / 1000;
                    text = format!("{}:{}:{}", hours as i32, two_digits(minutes as i32), two_digits(seconds as i32))
                        .into_bytes();
                }
            }
            let r = rect(h, bar);
            set_rect(h, bar, [x0, r[1], x1, r[3]]);
            add_status_bar(h, state, bar, 0x0c, colour, player, 5, &text);
        }
        if op(h, EE_SCREENS_OP_PGS_EXISTS, label) != 0 {
            let r = rect(h, label);
            set_rect(h, label, [x0, r[1], x1, r[3]]);
            show(h, label, PGS_SHOWN);
        }
        i = i.wrapping_add(1);
    }
}

/// `ShowName`: the player's name in its colour with its check box, its team number when it has one.
fn show_name<H: PostGameHost + ?Sized>(h: &mut H, record: &EeScreensPgsRecord, name: &[u8], player: u32) {
    h.put_text(EE_SCREENS_TEXT_LABEL, player, name);
    colour_op(h, EE_SCREENS_OP_PGS_BG_COLOUR, player, record.colour);
    if record.team > 0 {
        let value = player + 0x5eb;
        op2(h, EE_SCREENS_OP_LABEL_NUMBER, value, record.team);
        show(h, value, PGS_SHOWN);
        op(h, EE_SCREENS_OP_PGS_DIRTY, value);
    }
    show(h, player, PGS_SHOWN);
    show(h, player + 16, PGS_SHOWN);
    op(h, EE_SCREENS_OP_PGS_DIRTY, player);
    op(h, EE_SCREENS_OP_PGS_DIRTY, player + 16);
}

/// `EEUIEPGSEOpen`: the graphs built, each player's name and bars on every tab, the reports sent to the stats server
/// (a victory game with several humans, from the server's slot, every player with a result), the victory or defeat
/// backdrop, the end-game screenshot, the last page's tab checked.
fn open<H: PostGameHost + ?Sized>(h: &mut H, state: &Mutex<PostGame>) {
    let mut s = std::mem::take(&mut *state.lock().unwrap());
    s.graph_index = 0;
    s.controls.clear();
    op(h, EE_SCREENS_GAME_PGS_NEW_MANAGER, 0);
    hide_tabs(h);
    hide_bars(h);
    build_graphs(h, &mut s);
    let history = h.history();
    let players = history.records.saturating_sub(1);
    s.game = GameReport { start_time: history.start_time, end_time: history.end_time, ..Default::default() };
    s.reports.clear();
    for i in 1..=players {
        let record = h.record(i);
        let name = h.text(EE_SCREENS_TEXT_PGS_NAME, i).unwrap_or_default();
        s.reports.push(s.game.add_player(&record, name.clone()));
        show_name(h, &record, &name, i);
        show_military(h, &mut s, record.colour, i);
        show_bars(
            h,
            &mut s,
            0x99,
            &[7, 8, 9, 0x0a, 0x0b, PGS_GRAPH_TOTAL_COLLECTED, PGS_GRAPH_TOTAL_SPENT],
            record.colour,
            i,
            4,
            &|_, _| Vec::new(),
        );
        let increases = record.increases;
        show_bars(h, &mut s, 0x10f, &[0x10, 0x0f, 0x0e, 0x11, 0x12, 0x13], record.colour, i, 6, &|_, k| {
            if k == 1 {
                (increases as i32).to_string().into_bytes()
            } else {
                Vec::new()
            }
        });
        let percent = record.territory as f32 / history.tile_count as f32 * 100.0f32;
        show_bars(h, &mut s, 0x173, &[0x18, 0x14, 0x15, PGS_GRAPH_SPEED_RATING], record.colour, i, 7, &|_, k| {
            if k == 0 {
                format!("{}%", truncate(percent + 0.5f32)).into_bytes()
            } else {
                Vec::new()
            }
        });
        show_epochs(h, &mut s, record.colour, i);
        show_bars(
            h,
            &mut s,
            0x1b8,
            &[PGS_GRAPH_MILITARY_SCORE, PGS_GRAPH_ECONOMY_SCORE, PGS_GRAPH_EPOCH_SCORE, PGS_GRAPH_SOCIETY_SCORE],
            record.colour,
            i,
            1,
            &|_, _| Vec::new(),
        );
    }
    if history.victory_enabled && history.current_slot == 0xfe && s.game.humans > 1 {
        if let Some(server) = h.text(EE_SCREENS_TEXT_PGS_SERVER, 0) {
            if (1..=players).all(|i| h.record(i).result != 0) {
                send_reports(h, &server, &s.game, &s.reports);
            }
        }
    }
    // (back before the tab's radio button fires its tab event)
    *state.lock().unwrap() = s;
    let result = h.record(history.current_record as u32).result;
    h.call(EE_SCREENS_OP_BACKGROUND, 0x87, (result == 1) as u32, 0, 0);
    h.call(EE_SCREENS_OP_BACKGROUND, 0x8e, (result != 1) as u32, 0, 0);
    op(h, EE_SCREENS_OP_REMOVE_BACKGROUND, (-2i32) as u32);
    if op(h, EE_SCREENS_GAME_PGS_SCREENSHOTS, 0) != 0 && (result == 1 || result == 2) {
        op(h, EE_SCREENS_GAME_PGS_SCREENSHOT, 0);
    }
    let page = op(h, EE_SCREENS_GAME_PGS_PAGE, 0);
    let mut tab = page.wrapping_add(0x21);
    tab = tab.clamp(0x22, 0x28);
    if tab == 0x25 && h.history().is_scenario {
        tab = 0x22;
    }
    op(h, EE_SCREENS_OP_CHECK_RADIO, tab);
    op(h, EE_SCREENS_GAME_PGS_SCI_DELETE, 0);
}

/// `EEUIEPGSEClose`: the statistics graphs emptied, the bars and stars the summary added removed and deleted, the
/// preferences saved, WON's room rejoined.
fn close<H: PostGameHost + ?Sized>(h: &mut H, state: &Mutex<PostGame>) {
    for i in 1..31 {
        op(h, EE_SCREENS_OP_PGS_CLEAR_GRAPH, i);
    }
    let controls = std::mem::take(&mut state.lock().unwrap().controls);
    for (index, group) in controls {
        op2(h, EE_SCREENS_OP_PGS_REMOVE, index, group);
    }
    op(h, EE_SCREENS_GAME_PGS_SAVE, 0);
    op(h, EE_SCREENS_GAME_PGS_REJOIN, 0);
}

/// One of the summary's events; `None` for another form's, else its `ProcessEvent` result (always 0).
pub(super) fn dispatch<H: PostGameHost + ?Sized>(h: &mut H, state: &Mutex<PostGame>, event: u32) -> Option<i32> {
    if !is_post_game_event(event) {
        return None;
    }
    match event {
        EE_SCREENS_PGS_EXIT => exit(h),
        EE_SCREENS_PGS_OPEN => open(h, state),
        EE_SCREENS_PGS_CLOSE => close(h, state),
        EE_SCREENS_PGS_NEXT_GRAPH => {
            let index = state.lock().unwrap().graph_index;
            match index {
                0 => op(h, EE_SCREENS_OP_PGS_SHOW_GRAPH, 0x0d),
                1 => op(h, EE_SCREENS_OP_PGS_SHOW_GRAPH, 0x0e),
                2 => op(h, EE_SCREENS_OP_PGS_SHOW_GRAPH, 0x17),
                _ => 0,
            };
            state.lock().unwrap().graph_index = (index + 1) % 3;
        }
        e if e < EE_SCREENS_PGS_CHECKED => tab(h, e - EE_SCREENS_PGS_TAB + 1),
        e if e < EE_SCREENS_PGS_UNCHECKED => series_enabled(h, e - EE_SCREENS_PGS_CHECKED, true),
        e => series_enabled(h, e - EE_SCREENS_PGS_UNCHECKED, false),
    }
    Some(0)
}

/// `EEUIPGSLineGraph::FormatYValues`: a y axis value rounded (`(long)(value + 0.5f)`, x64's `cvttss2si`).
pub fn format_y(value: f32) -> Vec<u8> {
    truncate(value + 0.5f32).to_string().into_bytes()
}

/// `EEUIPGSLineGraph::FormatXValues`: a game time in milliseconds as "minutes:seconds", at least 1 ms; the time's
/// `(unsigned long)` conversion is x64's 64-bit `cvttss2si` kept to its low 32 bits (out of range or NaN: 0, which
/// `EEPhysics::GetMinutesAndSeconds` replaces with the game's time).
pub fn format_x(value: f32, game_time: u32) -> Vec<u8> {
    let value = if value < 1.0f32 { 1.0f32 } else { value };
    let mut time = if value.is_nan() || value >= 9.223372e18 { 0 } else { value as i64 as u32 };
    if time == 0 {
        time = game_time;
    }
    let minutes = time / 1000 / 60;
    let seconds = time.wrapping_sub(minutes.wrapping_mul(60000)) / 1000;
    format!("{}:{}", minutes as i32, two_digits(seconds as i32)).into_bytes()
}
