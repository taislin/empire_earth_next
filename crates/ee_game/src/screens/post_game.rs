//! The post-game summary's history, match reports, saved page and exit navigation.
//! The iced screen owns its controls and builds graphs from the recorded statistics.
//! The original form events are compiled only for the C++ host replay.

use crate::screens::settings_form::EE_SCREENS_OP_CLOSE_FORM;
use ee_base::util::graph::{EeUtilGraph, EeUtilPoint, EeUtilSeries};
use ee_sim::units::player_stats::EeUnitsStatPoint;

#[cfg(test)]
mod legacy;

// ---- the events (EEScreenEvent::mEvent)

/// A tab: `EE_SCREENS_PGS_TAB + page - 1`, pages 1..7 (summary, time line, military, economy, epoch, society, misc).
pub const EE_SCREENS_PGS_TAB: u32 = 0x1901;
pub const EE_SCREENS_PGS_EXIT: u32 = 0x1908;
/// A player's check box checked / unchecked: `+ series` (0..15).
pub const EE_SCREENS_PGS_CHECKED: u32 = 0x1910;
pub const EE_SCREENS_PGS_UNCHECKED: u32 = 0x1920;
pub const EE_SCREENS_PGS_OPEN: u32 = 0x1930;
pub const EE_SCREENS_PGS_CLOSE: u32 = 0x1931;
pub const EE_SCREENS_PGS_NEXT_GRAPH: u32 = 0x1932;

pub fn is_post_game_event(event: u32) -> bool {
    (EE_SCREENS_PGS_TAB..=EE_SCREENS_PGS_EXIT).contains(&event)
        || (EE_SCREENS_PGS_CHECKED..EE_SCREENS_PGS_UNCHECKED + 16).contains(&event)
        || (EE_SCREENS_PGS_OPEN..=EE_SCREENS_PGS_NEXT_GRAPH).contains(&event)
}

/// The summary's event code for a control event id (144..150 the tabs, 151 Exit, 152..167 the check boxes checked,
/// 168..183 unchecked, 184 Next Graph), 0 for another form's.
pub fn event_for_control(id: u32) -> u32 {
    const TABS: [u32; 7] = [144, 145, 146, 147, 148, 149, 150];
    if let Some(k) = TABS.iter().position(|&t| t == id) {
        return EE_SCREENS_PGS_TAB + k as u32;
    }
    for (k, checked) in (152..168).enumerate() {
        if id == checked {
            return EE_SCREENS_PGS_CHECKED + k as u32;
        }
        if id == checked + 16 {
            return EE_SCREENS_PGS_UNCHECKED + k as u32;
        }
    }
    match id {
        151 => EE_SCREENS_PGS_EXIT,
        184 => EE_SCREENS_PGS_NEXT_GRAPH,
        _ => 0,
    }
}

// ---- the host's ops (ee_screenscpp_call on the summary's form; graphs are numbered PGS_GRAPH_*)

/// (page) `gGamePreferences.mSettings.mLastOpenPostGameStatsPage = page`; -> the page with `EE_SCREENS_GAME_PGS_PAGE`.
pub const EE_SCREENS_GAME_PGS_SET_PAGE: u32 = 0x2d0;
pub const EE_SCREENS_GAME_PGS_PAGE: u32 = 0x2d1;
/// `NEProtocol::GetProtocol(0)` for the reports.
pub const EE_SCREENS_GAME_PGS_PROTOCOL: u32 = 0x2f6;
/// Retained for the recorded C++ settings view and summary replay.
#[cfg(test)]
pub const EE_SCREENS_GAME_PGS_SCREENSHOTS: u32 = 0x2f7;
/// `EEUISCIFormManager::Get()->DeleteObjects()`.
pub const EE_SCREENS_GAME_PGS_SCI_DELETE: u32 = 0x2f9;
/// `gGamePreferences.Save()`; WON's `RejoinRoom(false)` when there is WON.
pub const EE_SCREENS_GAME_PGS_SAVE: u32 = 0x2fb;
pub const EE_SCREENS_GAME_PGS_REJOIN: u32 = 0x2fc;
/// The campaign manager's first scenario and description from its loaded campaign, and all its scenarios open for
/// the demo and learning campaigns; (none) its name, first scenario and description cleared.
pub const EE_SCREENS_GAME_PGS_CAMPAIGN_SETUP: u32 = 0x2fd;
pub const EE_SCREENS_GAME_PGS_CAMPAIGN_CLEAR: u32 = 0x2fe;
/// Texts in: record `i`'s name; the history's campaign name; the stats server's file ("host\0port"), missing when it
/// does not open or there are no communications.
pub const EE_SCREENS_TEXT_PGS_NAME: u32 = 0x88;
pub const EE_SCREENS_TEXT_PGS_CAMPAIGN: u32 = 0x89;
pub const EE_SCREENS_TEXT_PGS_SERVER: u32 = 0x8a;
/// Put (port): "host\0payload" sent with the protocol's `SendSingle`.
pub const EE_SCREENS_TEXT_PGS_SEND: u32 = 0x8f;
/// Put: the campaign `Campaigns\NAME.ext` loaded -> 1 when it loads; its name set on the campaign manager.
pub const EE_SCREENS_TEXT_PGS_CAMPAIGN_LOAD: u32 = 0x90;
pub const EE_SCREENS_TEXT_PGS_CAMPAIGN_NAME: u32 = 0x91;

const PGS_FORM_CAMPAIGN_SELECT: u32 = crate::iced_ui::FORM_CAMPAIGN_SCENARIO;
/// The statistics' history as the summary reads it (`gWorld.mStatistics`, `ee_screenscpp_pgs_history`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScreensPgsHistory {
    /// The number of records (the first is no player's).
    pub records: u32,
    pub start_time: i32,
    pub end_time: i32,
    pub current_record: i32,
    pub tile_count: i32,
    pub victory_enabled: bool,
    pub is_scenario: bool,
    pub is_campaign: bool,
    /// The current record's slot (`GetCurrentRecord().mSlot`).
    pub current_slot: u8,
    /// The starting resources' level amounts (`EEGetResourceLevel(gGameResources)->mAmounts[0..5]`).
    pub levels: [u32; 5],
}

impl EeScreensPgsHistory {
    /// Restore the last visible page. Scenario summaries have no Economy tab.
    pub(crate) fn summary_page(&self, saved: u32) -> u32 {
        if self.is_scenario && saved == 4 {
            1
        } else {
            saved.clamp(1, 7)
        }
    }
}

/// A player's statistics record (`ee_screenscpp_pgs_record`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeScreensPgsRecord {
    pub colour: [f32; 3],
    pub result: i32,
    pub team: u32,
    pub end_time: u32,
    pub resources: [u32; 7],
    pub score: u32,
    pub economy_score: u32,
    pub epoch_score: u32,
    pub military_score: u32,
    pub tech_score: u32,
    pub slot: u8,
    pub human: bool,
    /// `mStatistics.GetValue(j)` for the series 0..30.
    pub values: [u32; 31],
    /// `GetLastValue(0x18)`, `CountIncreases(0x0f)`.
    pub territory: u32,
    pub increases: u32,
    /// Series 12's point count and its second point's value (0 without one).
    pub epoch_points: u32,
    pub epoch_second: u32,
}

impl Default for EeScreensPgsRecord {
    fn default() -> Self {
        EeScreensPgsRecord {
            colour: [0.0; 3],
            result: 0,
            team: 0,
            end_time: 0,
            resources: [0; 7],
            score: 0,
            economy_score: 0,
            epoch_score: 0,
            military_score: 0,
            tech_score: 0,
            slot: 0,
            human: false,
            values: [0; 31],
            territory: 0,
            increases: 0,
            epoch_points: 0,
            epoch_second: 0,
        }
    }
}

/// A player's report to the stats server (`EEPGSPlayerReport`).
#[derive(Clone, Debug, Default, PartialEq)]
struct PlayerReport {
    name: Vec<u8>,
    start_time: i32,
    units_lost: i32,
    units_killed: i32,
    result: i32,
    human: bool,
}

/// The game's report (`EEPGSGameReport`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct GameReport {
    start_time: i32,
    end_time: i32,
    players: u32,
    humans: u32,
}

/// The calls of the post-game summary.
pub trait PostGameHost {
    /// `EE_SCREENS_OP_*` / `EE_SCREENS_GAME_*` with up to four arguments and an answer.
    fn call(&mut self, op: u32, a: u32, b: u32, c: u32, d: u32) -> u32;
    /// A text of the game; `None` when it is missing.
    fn text(&mut self, which: u32, arg: u32) -> Option<Vec<u8>>;
    /// A text into the game, and the host's answer.
    fn put_text(&mut self, which: u32, arg: u32, text: &[u8]) -> u32;
    /// The statistics' history.
    fn history(&mut self) -> EeScreensPgsHistory;
    /// Record `index`.
    fn record(&mut self, index: u32) -> EeScreensPgsRecord;
    /// Reload the campaign and preserve its name for the scenario selector only on success.
    fn reload_campaign(&mut self, campaign: &[u8]) -> bool {
        if self.put_text(EE_SCREENS_TEXT_PGS_CAMPAIGN_LOAD, 0, campaign) == 0 {
            return false;
        }
        self.put_text(EE_SCREENS_TEXT_PGS_CAMPAIGN_NAME, 0, campaign);
        true
    }
    /// Only a toolkit destination needs the summary to install its open and close handlers.
    #[cfg(test)]
    fn has_campaign_scenario_form(&self) -> bool {
        crate::iced_ui::creates_toolkit_form(PGS_FORM_CAMPAIGN_SELECT)
    }
    /// Raw statistics in recording order, before the summary prunes and combines the graphs.
    fn series(&mut self, record: u32, index: u32) -> Vec<EeUnitsStatPoint>;
}

const EPOCHS: u32 = 12;
const MILITARY: u32 = 13;
const CITIZENS: u32 = 14;
const POPULATION: u32 = 23;
pub(crate) const TIMELINE_GRAPH_IDS: [u32; 3] = [POPULATION, MILITARY, CITIZENS];

/// One slot per displayed player, including players with no samples.
type PlayerSeries = Vec<Vec<(i32, i32)>>;

/// The iced summary's graph data at open. Record zero is Gaia and has no row.
pub(crate) struct HistoryGraphs {
    pub epochs: PlayerSeries,
    pub timeline: [PlayerSeries; TIMELINE_GRAPH_IDS.len()],
}

fn history_series(host: &mut (impl PostGameHost + ?Sized), record: u32, index: u32) -> EeUtilSeries {
    let mut series = EeUtilSeries::default();
    for point in host.series(record, index) {
        series.add_point(EeUtilPoint { x: point.time as i32, y: point.value as i32 });
    }
    series
}

impl HistoryGraphs {
    pub fn read(host: &mut impl PostGameHost, players: u32) -> Self {
        // Use the same integer arithmetic as BuildGraphs. add_point replaces a duplicate at the tail,
        // then prune keeps the highest remaining value per time. Each series can be pruned just once.
        let mut graph = |index| {
            let mut data = EeUtilGraph::default();
            for record in 1..=players {
                data.add_series(&history_series(host, record, index));
            }
            data.prune();
            data
        };
        let epochs = graph(EPOCHS);
        let military = graph(MILITARY);
        let citizens = graph(CITIZENS);
        let mut population = EeUtilGraph::default();
        citizens.combine(&military, &mut population);

        let points = |g: EeUtilGraph| -> PlayerSeries {
            (0..g.len()).map(|i| g.series(i).points().iter().map(|p| (p.x, p.y)).collect()).collect()
        };
        Self { epochs: points(epochs), timeline: [population, military, citizens].map(points) }
    }
}

fn op<H: PostGameHost + ?Sized>(h: &mut H, op: u32, a: u32) -> u32 {
    h.call(op, a, 0, 0, 0)
}
#[cfg(test)]
fn op2<H: PostGameHost + ?Sized>(h: &mut H, op: u32, a: u32, b: u32) -> u32 {
    h.call(op, a, b, 0, 0)
}
/// `sprintf("%.2ld")`: at least two digits.
fn two_digits(value: i32) -> String {
    if value < 0 {
        format!("-{:02}", value.unsigned_abs())
    } else {
        format!("{value:02}")
    }
}
/// `atoi` as the UCRT's: leading blanks, a sign, digits; out of range clamps.
fn atoi(text: &[u8]) -> i32 {
    let mut i = 0;
    while i < text.len() && (text[i] == b' ' || (b'\t'..=b'\r').contains(&text[i])) {
        i += 1;
    }
    let negative = i < text.len() && text[i] == b'-';
    if i < text.len() && (text[i] == b'-' || text[i] == b'+') {
        i += 1;
    }
    let mut value: i64 = 0;
    while i < text.len() && text[i].is_ascii_digit() {
        value = (value * 10 + (text[i] - b'0') as i64).min(1 << 40);
        i += 1;
    }
    let value = if negative { -value } else { value };
    value.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// The game report's message (type 1000: start, end, players, humans; 20 bytes).
fn game_message(report: &GameReport) -> Vec<u8> {
    let mut out = Vec::with_capacity(20);
    out.extend_from_slice(&1000i32.to_le_bytes());
    out.extend_from_slice(&report.start_time.to_le_bytes());
    out.extend_from_slice(&report.end_time.to_le_bytes());
    out.extend_from_slice(&report.players.to_le_bytes());
    out.extend_from_slice(&report.humans.to_le_bytes());
    out
}

/// A player report's message (type 1001: start, lost, killed, result, the human flag, the name and its terminator).
fn player_message(report: &PlayerReport) -> Vec<u8> {
    let mut out = Vec::with_capacity(22 + report.name.len());
    out.extend_from_slice(&1001i32.to_le_bytes());
    out.extend_from_slice(&report.start_time.to_le_bytes());
    out.extend_from_slice(&report.units_lost.to_le_bytes());
    out.extend_from_slice(&report.units_killed.to_le_bytes());
    out.extend_from_slice(&report.result.to_le_bytes());
    out.push(report.human as u8);
    out.extend_from_slice(&report.name);
    out.push(0);
    out
}

impl GameReport {
    /// The server distinguishes computer players with the same name by their ordinal among computers.
    fn add_player(&mut self, record: &EeScreensPgsRecord, mut name: Vec<u8>) -> PlayerReport {
        self.players += 1;
        if record.human {
            self.humans += 1;
        } else {
            name.extend_from_slice(two_digits((self.players - self.humans) as i32).as_bytes());
        }
        PlayerReport {
            name,
            start_time: self.start_time,
            result: record.result,
            human: record.human,
            ..Default::default()
        }
    }
}

/// Only the server slot of a finished game with at least two humans reports the match.
/// Record zero is Gaia. The screen reads its own rows separately.
fn report_match(h: &mut impl PostGameHost, history: &EeScreensPgsHistory) {
    if !history.victory_enabled || history.current_slot != 0xfe || history.records <= 2 {
        return;
    }
    let mut game = GameReport { start_time: history.start_time, end_time: history.end_time, ..Default::default() };
    let mut reports = Vec::new();
    for i in 1..history.records {
        let record = h.record(i);
        if record.result == 0 {
            return;
        }
        let name = h.text(EE_SCREENS_TEXT_PGS_NAME, i).unwrap_or_default();
        reports.push(game.add_player(&record, name));
    }
    if game.humans < 2 {
        return;
    }
    let Some(server) = h.text(EE_SCREENS_TEXT_PGS_SERVER, 0) else {
        return;
    };
    for (record, report) in (1..history.records).zip(&mut reports) {
        report.units_killed = history_series(h, record, 3).range().max_y;
        report.units_lost = history_series(h, record, 4).range().max_y;
    }
    send_reports(h, &server, &game, &reports);
}

/// Send a complete match in record order, beginning with the game totals.
fn send_reports<H: PostGameHost + ?Sized>(h: &mut H, server: &[u8], game: &GameReport, reports: &[PlayerReport]) {
    let mut parts = server.splitn(2, |&c| c == 0);
    let mut host = parts.next().unwrap_or_default().to_vec();
    host.push(0);
    let port = atoi(parts.next().unwrap_or_default()) as u32;
    op(h, EE_SCREENS_GAME_PGS_PROTOCOL, 0);
    let mut send = |message: Vec<u8>| {
        let mut payload = host.clone();
        payload.extend_from_slice(&message);
        h.put_text(EE_SCREENS_TEXT_PGS_SEND, port, &payload);
    };
    send(game_message(game));
    for report in reports {
        send(player_message(report));
    }
}

/// `EEUIEPGSEExit`: after a campaign scenario its campaign reloaded and its scenario select screen opened; otherwise
/// (or when it does not load) the form closed.
fn exit<H: PostGameHost + ?Sized>(h: &mut H) {
    let campaign = h.text(EE_SCREENS_TEXT_PGS_CAMPAIGN, 0).unwrap_or_default();
    if h.history().is_campaign {
        if h.reload_campaign(&campaign) {
            op(h, EE_SCREENS_GAME_PGS_CAMPAIGN_SETUP, 0);
            // OpenForm queues a nav swap for the model-backed scenario selector. nav_opened runs CS_OPEN,
            // and CS_CLOSE has no side effects. Only the original form needs to have the events attached.
            #[cfg(test)]
            if h.has_campaign_scenario_form() {
                op2(
                    h,
                    crate::screens::menus::EE_SCREENS_OP_OPEN_EVENT,
                    PGS_FORM_CAMPAIGN_SELECT,
                    crate::screens::scenario_screens::EE_SCREENS_CS_OPEN,
                );
                op2(
                    h,
                    crate::screens::menus::EE_SCREENS_OP_CLOSE_EVENT,
                    PGS_FORM_CAMPAIGN_SELECT,
                    crate::screens::scenario_screens::EE_SCREENS_CS_CLOSE,
                );
            }
            op(h, crate::screens::menus::EE_SCREENS_OP_OPEN_FORM, PGS_FORM_CAMPAIGN_SELECT);
            return;
        }
        op(h, EE_SCREENS_GAME_PGS_CAMPAIGN_CLEAR, 0);
    }
    op(h, EE_SCREENS_OP_CLOSE_FORM, 0);
}

/// The screen stack owns the lifetime. Tab selection, player checkboxes and the graph index live in
/// PostGameScreen. Only preferences, reports and exit navigation need the game host.
pub(crate) fn dispatch_model(h: &mut impl PostGameHost, event: u32) -> Option<i32> {
    if !is_post_game_event(event) {
        return None;
    }
    match event {
        EE_SCREENS_PGS_OPEN => {
            let history = h.history();
            report_match(h, &history);
            let page = history.summary_page(op(h, EE_SCREENS_GAME_PGS_PAGE, 0));
            op(h, EE_SCREENS_GAME_PGS_SET_PAGE, page);
            op(h, EE_SCREENS_GAME_PGS_SCI_DELETE, 0);
        }
        EE_SCREENS_PGS_CLOSE => {
            op(h, EE_SCREENS_GAME_PGS_SAVE, 0);
            op(h, EE_SCREENS_GAME_PGS_REJOIN, 0);
        }
        EE_SCREENS_PGS_EXIT => exit(h),
        e if e < EE_SCREENS_PGS_CHECKED => {
            let page = e - EE_SCREENS_PGS_TAB + 1;
            // A fixture can also dispatch a tab by control id, bypassing the visible widgets.
            if page != 4 || !h.history().is_scenario {
                op(h, EE_SCREENS_GAME_PGS_SET_PAGE, page);
            }
        }
        _ => {}
    }
    Some(0)
}

#[cfg(test)]
mod golden;

#[cfg(test)]
mod tests {
    use super::*;
    use legacy::{format_x, format_y, truncate};

    /// The line graph's axis texts against the real C++ (`build/sc11/lg_driver.cpp` over the unmodified
    /// `EEUIPGSLineGraph.cpp`: 3,000 drawn floats, the conversions' edges, NaN and infinities, the physics' game time;
    /// `golden_pgs_axes.txt`). The driver relinked over the new unit prints the same, and on seeds 2-4 at 30,000.
    #[test]
    fn golden_axes() {
        let text = String::from_utf8(include_bytes!("golden_pgs_axes.txt").to_vec()).unwrap().replace("\r\n", "\n");
        let mut n = 0;
        for line in text.lines() {
            let q: Vec<&str> = line.split('\'').collect();
            let head: Vec<&str> = q[0].split_whitespace().collect();
            let value = f32::from_bits(u32::from_str_radix(head[0], 16).unwrap());
            let time: u32 = head[1].parse().unwrap();
            assert_eq!(String::from_utf8(format_y(value)).unwrap(), q[1], "{line}");
            assert_eq!(String::from_utf8(format_x(value, time)).unwrap(), q[3], "{line}");
            n += 1;
        }
        assert_eq!(n, 3000);
    }

    #[test]
    fn events_and_messages() {
        assert_eq!(event_for_control(144), EE_SCREENS_PGS_TAB);
        assert_eq!(event_for_control(150), EE_SCREENS_PGS_TAB + 6);
        assert_eq!(event_for_control(151), EE_SCREENS_PGS_EXIT);
        assert_eq!(event_for_control(152), EE_SCREENS_PGS_CHECKED);
        assert_eq!(event_for_control(167), EE_SCREENS_PGS_CHECKED + 15);
        assert_eq!(event_for_control(168), EE_SCREENS_PGS_UNCHECKED);
        assert_eq!(event_for_control(183), EE_SCREENS_PGS_UNCHECKED + 15);
        assert_eq!(event_for_control(184), EE_SCREENS_PGS_NEXT_GRAPH);
        assert_eq!(event_for_control(143), 0);
        assert_eq!(two_digits(3), "03");
        assert_eq!(two_digits(-3), "-03");
        assert_eq!(two_digits(123), "123");
        let report = PlayerReport {
            name: b"Ann".to_vec(),
            start_time: 1,
            units_lost: 2,
            units_killed: 3,
            result: 1,
            human: true,
        };
        let m = player_message(&report);
        assert_eq!(m.len(), 22 + 3);
        assert_eq!(&m[..8], &[0xe9, 3, 0, 0, 1, 0, 0, 0]);
        assert_eq!(game_message(&GameReport::default()).len(), 20);
        assert_eq!(atoi(b" 6667x"), 6667);
        assert_eq!(truncate(f32::NAN), i32::MIN);
    }
}
