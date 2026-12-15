//! Unit tests (Levels 1–3) for the iced post-game summary screen (form 25, `post_game_summary_screen`).

use super::*;
use crate::iced_ui::{nav, ScreenId};
use crate::screens::menus::EE_SCREENS_OP_OPEN_FORM;
use crate::screens::post_game::{
    dispatch_model, event_for_control, EE_SCREENS_GAME_PGS_CAMPAIGN_CLEAR, EE_SCREENS_GAME_PGS_CAMPAIGN_SETUP,
    EE_SCREENS_GAME_PGS_PROTOCOL, EE_SCREENS_PGS_OPEN, EE_SCREENS_TEXT_PGS_CAMPAIGN, EE_SCREENS_TEXT_PGS_SEND,
    EE_SCREENS_TEXT_PGS_SERVER,
};
use crate::screens::settings_form::EE_SCREENS_OP_CLOSE_FORM;
use ee_sim::units::player_stats::EeUnitsStatPoint;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

#[derive(Debug, PartialEq)]
enum CampaignAction {
    Page(u32),
    Protocol,
    Send(u32, Vec<u8>),
    Cleanup,
    Save,
    Rejoin,
    Load,
    Setup,
    Open(ScreenId),
    Clear,
    Close,
}

#[derive(Default)]
struct FakePostGameHost {
    points: std::collections::BTreeMap<(u32, u32), Vec<EeUnitsStatPoint>>,
    history: EeScreensPgsHistory,
    records: Vec<EeScreensPgsRecord>,
    names: Vec<String>,
    saved_page: u32,
    server: Option<Vec<u8>>,
    series_reads: Vec<(u32, u32)>,
    campaign_loads: bool,
    actions: Vec<CampaignAction>,
}

impl PostGameHost for FakePostGameHost {
    fn call(&mut self, op: u32, a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
        self.actions.push(match op {
            EE_SCREENS_GAME_PGS_PAGE => return self.saved_page,
            EE_SCREENS_GAME_PGS_PROTOCOL => CampaignAction::Protocol,
            crate::screens::post_game::EE_SCREENS_GAME_PGS_SET_PAGE => CampaignAction::Page(a),
            crate::screens::post_game::EE_SCREENS_GAME_PGS_SCI_DELETE => CampaignAction::Cleanup,
            crate::screens::post_game::EE_SCREENS_GAME_PGS_SAVE => CampaignAction::Save,
            crate::screens::post_game::EE_SCREENS_GAME_PGS_REJOIN => CampaignAction::Rejoin,
            EE_SCREENS_GAME_PGS_CAMPAIGN_SETUP => CampaignAction::Setup,
            EE_SCREENS_GAME_PGS_CAMPAIGN_CLEAR => CampaignAction::Clear,
            EE_SCREENS_OP_CLOSE_FORM => CampaignAction::Close,
            EE_SCREENS_OP_OPEN_FORM => CampaignAction::Open(nav::model_backed(a).expect("a screen on the nav stack")),
            _ => panic!("unexpected form operation {op:#x}"),
        });
        0
    }

    fn text(&mut self, which: u32, arg: u32) -> Option<Vec<u8>> {
        match which {
            EE_SCREENS_TEXT_PGS_SERVER => self.server.clone(),
            EE_SCREENS_TEXT_PGS_CAMPAIGN => Some(b"Greek".to_vec()),
            EE_SCREENS_TEXT_STRING => Some(format!("S{arg}").into_bytes()),
            EE_SCREENS_TEXT_PGS_NAME => self.names.get(arg as usize).map(|s| s.as_bytes().to_vec()),
            _ => None,
        }
    }

    fn put_text(&mut self, which: u32, arg: u32, text: &[u8]) -> u32 {
        assert_eq!(which, EE_SCREENS_TEXT_PGS_SEND);
        self.actions.push(CampaignAction::Send(arg, text.to_vec()));
        0
    }

    fn reload_campaign(&mut self, campaign: &[u8]) -> bool {
        assert_eq!(campaign, b"Greek");
        self.actions.push(CampaignAction::Load);
        self.campaign_loads
    }

    fn history(&mut self) -> EeScreensPgsHistory {
        self.history
    }

    fn series(&mut self, record: u32, index: u32) -> Vec<EeUnitsStatPoint> {
        assert!(record > 0 && record < self.history.records);
        assert!(matches!(index, 3 | 4 | 12..=14));
        self.series_reads.push((record, index));
        self.points.get(&(record, index)).cloned().unwrap_or_default()
    }

    fn record(&mut self, index: u32) -> EeScreensPgsRecord {
        self.records.get(index as usize).copied().unwrap_or_default()
    }
}

fn sample_texts(victory: bool) -> Texts {
    let p1 = PlayerStats {
        name: "Caesar".into(),
        colour: [0.2, 0.45, 0.9],
        team: 1,
        result: 1,
        summary: [1200, 950, 400, 650],
        military: [48, 12, 9, 2, 3, 60],
        economy: [4500, 3200, 2100, 1400, 1800, 13000, 11200],
        epoch_reached: 6,
        epoch_times: vec![Some(0), Some(180_000)],
        society: [2, 3, 45, 500, 200, 18],
        misc: [84, 310, 1420, 92],
        series_values: [100; 31],
    };
    let p2 = PlayerStats {
        name: "Alexander".into(),
        colour: [0.85, 0.2, 0.2],
        team: 2,
        result: 2,
        summary: [900, 1100, 350, 500],
        military: [32, 25, 4, 7, 1, 40],
        economy: [5100, 2900, 2600, 1100, 1500, 13200, 10800],
        epoch_reached: 5,
        epoch_times: vec![Some(0), None],
        society: [1, 2, 38, 100, 400, 14],
        misc: [71, 240, 1180, 76],
        series_values: [75; 31],
    };
    Texts {
        victory,
        is_scenario: false,
        initial_tab: Tab::Summary,
        main_title_prefix: "Post Game Statistics".into(),
        spaced_dash: " - ".into(),
        exit_label: "Exit".into(),
        next_graph_label: "Next Graph".into(),
        checkbox_help: "Toggle player series".into(),
        over_time: "Over Time".into(),
        game_time_axis: "Game Time (minutes:seconds)".into(),
        na_label: "N/A".into(),
        tab_labels: [
            "Summary".into(),
            "Time Line".into(),
            "Military".into(),
            "Economy".into(),
            "Epoch".into(),
            "Society".into(),
            "Misc".into(),
        ],
        tab_helps: (0..7).map(|i| format!("Tab help {i}")).collect::<Vec<_>>().try_into().unwrap(),
        summary_cols: ["Military".into(), "Economy".into(), "Epoch".into(), "Society".into()],
        military_cols: [
            "Units Killed".into(),
            "Units Lost".into(),
            "Bldgs Razed".into(),
            "Bldgs Lost".into(),
            "Conversions".into(),
            "Largest Army".into(),
        ],
        economy_cols: [
            "Food".into(),
            "Wood".into(),
            "Gold".into(),
            "Stone".into(),
            "Iron".into(),
            "Collected".into(),
            "Spent".into(),
        ],
        society_cols: [
            "Wonders".into(),
            "Heroes".into(),
            "Villagers".into(),
            "Tribute Sent".into(),
            "Tribute Recv".into(),
            "Research".into(),
        ],
        misc_cols: ["Map Explored".into(), "Hot Keys".into(), "Clicks".into(), "Speed".into()],
        epoch_labels: vec!["I".into(), "II".into()],
        timeline_graphs: vec![
            TimelineGraph {
                title: "Total Population Over Time".into(),
                series: vec![vec![(0, 5), (60_000, 12)], vec![(0, 5), (60_000, 9)]],
            },
            TimelineGraph {
                title: "Military Units Over Time".into(),
                series: vec![vec![(0, 0), (60_000, 4)], vec![(0, 0), (60_000, 2)]],
            },
            TimelineGraph {
                title: "Citizens Over Time".into(),
                series: vec![vec![(0, 5), (60_000, 8)], vec![(0, 5), (60_000, 7)]],
            },
        ],
        players: vec![p1, p2],
    }
}

fn screen(victory: bool) -> PostGameScreen {
    theme::load_test_fonts();
    PostGameScreen::new(Assets::synthetic(), sample_texts(victory))
}

fn simulator(s: &PostGameScreen) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: Logic

#[test]
fn tab_exit_next_graph_and_checkbox_events_match_toolkit_control_events() {
    let mut s = screen(true);
    for (k, tab) in Tab::ALL.iter().enumerate() {
        let ev = s.update(Message::SelectTab(*tab));
        assert_eq!(ev, Some(event_for_control(144 + k as u32)), "{tab:?}");
        assert_eq!(s.active_tab(), *tab);
    }
    assert_eq!(s.update(Message::Exit), Some(event_for_control(151)));
    assert_eq!(s.update(Message::NextGraph), Some(event_for_control(184)));
    assert_eq!(s.graph_index(), 1);

    // Toggle player 0 off -> unchecked (168), then on -> checked (152)
    assert_eq!(s.update(Message::TogglePlayer(0)), Some(event_for_control(168)));
    assert_eq!(s.update(Message::TogglePlayer(0)), Some(event_for_control(152)));
    // Out of range player index is ignored
    assert_eq!(s.update(Message::TogglePlayer(99)), None);
}

#[test]
fn next_graph_wraps_around_three_graphs() {
    let mut s = screen(true);
    for _ in 0..TIMELINE_GRAPH_COUNT {
        s.update(Message::NextGraph);
    }
    assert_eq!(s.graph_index(), 0);
}

#[test]
fn texts_read_computes_stats_and_handles_victory_and_scenario_clamp() {
    let mut rec1 = EeScreensPgsRecord {
        colour: [0.1, 0.5, 0.9],
        result: 1,
        team: 1,
        end_time: 600_000, // 600s
        resources: [0, 0, 100, 50, 20, 30, 10],
        score: 2000,
        economy_score: 500,
        epoch_score: 300,
        military_score: 700,
        tech_score: 400,
        slot: 1,
        human: true,
        values: [0; 31],
        territory: 250,
        increases: 4,
        epoch_points: 2,
        epoch_second: 1,
    };
    rec1.values[3] = 25; // units killed
    rec1.values[7] = 1000; // food
    rec1.values[12] = 4; // epoch
    rec1.values[18] = 50; // tribute received
    rec1.values[20] = 60; // hot keys
    rec1.values[21] = 120; // clicks

    let mut host = FakePostGameHost {
        history: EeScreensPgsHistory {
            records: 2,
            current_record: 1,
            tile_count: 500,
            is_scenario: true,
            levels: [100, 100, 100, 100, 100],
            ..Default::default()
        },
        records: vec![EeScreensPgsRecord::default(), rec1],
        names: vec![String::new(), "Caesar".into()],
        saved_page: 4, // Economy -> clamped to Summary in scenario mode
        ..Default::default()
    };
    let t = Texts::read(&mut host);
    assert!(t.victory);
    assert_eq!(t.initial_tab, Tab::Summary);
    assert_eq!(t.players.len(), 1);
    let p = &t.players[0];
    assert_eq!(p.name, "Caesar");
    assert_eq!(p.summary, [700, 500, 300, 400]);
    assert_eq!(p.military[0], 25);
    assert_eq!(p.economy[5], 1050); // food 1000 + tribute 50
    assert_eq!(p.epoch_reached, 4);
    assert_eq!(p.society[1], 4);
    assert_eq!(p.misc[0], 50); // 250 / 500 = 50%
}

#[test]
fn epoch_and_timeline_points_come_from_record_histories_without_a_form() {
    let mut first = EeScreensPgsRecord::default();
    first.values[12] = 3;
    let mut host = FakePostGameHost {
        history: EeScreensPgsHistory { records: 3, ..Default::default() },
        records: vec![EeScreensPgsRecord::default(), first, EeScreensPgsRecord::default()],
        ..Default::default()
    };
    let mut put = |record, index, points: &[(u32, u32)]| {
        host.points
            .insert((record, index), points.iter().map(|&(time, value)| EeUnitsStatPoint { time, value }).collect());
    };
    // Repeated epochs use the last recorded time. A missing epoch has no timestamp.
    put(1, 12, &[(0, 0), (10, 1), (30, 1), (50, 3)]);
    // At the tail, a duplicate time replaces the previous sample. Earlier duplicates keep their maximum.
    put(1, 13, &[(10, 5), (10, 3), (30, 7), (10, 1)]);
    put(1, 14, &[(0, 4), (20, 9), (30, 2)]);
    put(2, 13, &[(5, 8)]);

    let t = Texts::read(&mut host);
    assert_eq!(t.players[0].epoch_times, [Some(0), Some(30), None, Some(50)]);
    assert_eq!(t.players[1].epoch_times, [None; 4]);
    let graphs = &t.timeline_graphs;
    assert_eq!(graphs[0].title, format!("S31223 S{IDS_OVER_TIME}"));
    assert_eq!(graphs[0].series, [vec![(0, 4), (10, 7), (20, 12), (30, 9)], vec![(5, 8)]]);
    assert_eq!(graphs[1].series, [vec![(10, 3), (30, 7)], vec![(5, 8)]]);
    assert_eq!(graphs[2].series, [vec![(0, 4), (20, 9), (30, 2)], vec![]]);
}

#[test]
fn campaign_exit_swaps_the_summary_for_scenario_selection_without_installing_form_events() {
    use CampaignAction::*;
    let mut host = FakePostGameHost {
        history: EeScreensPgsHistory { is_campaign: true, ..Default::default() },
        campaign_loads: true,
        ..Default::default()
    };
    let event = screen(true).update(Message::Exit).unwrap();
    assert_eq!(dispatch_model(&mut host, event), Some(0));
    assert_eq!(host.actions, [Load, Setup, Open(ScreenId::CampaignScenario)]);

    // The UI thread replaces form 25 with the requested screen, retaining the campaign menu below it.
    let mut stack = nav::Nav::default();
    stack.push(ScreenId::Campaign, &[]);
    stack.push(ScreenId::PostGame, &[]);
    assert_eq!(stack.merged(&[]), [8, 25]);
    assert_eq!(stack.pop(&[]), Some(ScreenId::PostGame));
    let Some(Open(destination)) = host.actions.pop() else { unreachable!() };
    stack.push(destination, &[]);
    assert_eq!(stack.top(&[]), Some(ScreenId::CampaignScenario));
    assert_eq!(stack.merged(&[]), [8, 33]);

    host.campaign_loads = false;
    host.actions.clear();
    assert_eq!(dispatch_model(&mut host, event), Some(0));
    assert_eq!(host.actions, [Load, Clear, Close]);
}

#[test]
fn summary_lifecycle_keeps_preferences_and_uses_no_form_controls() {
    use crate::screens::post_game::EE_SCREENS_PGS_CLOSE;
    use CampaignAction::*;
    let mut host = FakePostGameHost {
        history: EeScreensPgsHistory { records: 2, is_scenario: true, ..Default::default() },
        saved_page: 4,
        ..Default::default()
    };
    for ev in [
        EE_SCREENS_PGS_OPEN,
        EE_SCREENS_PGS_TAB + 1,
        EE_SCREENS_PGS_NEXT_GRAPH,
        EE_SCREENS_PGS_UNCHECKED,
        EE_SCREENS_PGS_CLOSE,
    ] {
        assert_eq!(dispatch_model(&mut host, ev), Some(0));
    }
    assert_eq!(host.actions, [Page(1), Cleanup, Page(2), Save, Rejoin]);
}

fn reporting_host() -> FakePostGameHost {
    let human = EeScreensPgsRecord { human: true, result: 1, ..Default::default() };
    let computer = EeScreensPgsRecord { result: 2, ..Default::default() };
    FakePostGameHost {
        history: EeScreensPgsHistory {
            records: 4,
            victory_enabled: true,
            current_slot: 0xfe,
            start_time: 100,
            end_time: 600,
            ..Default::default()
        },
        records: vec![EeScreensPgsRecord::default(), human, computer, human],
        names: ["Gaia", "Ann", "CPU", "Bob"].map(String::from).into(),
        server: Some(b"stats\x001234".to_vec()),
        ..Default::default()
    }
}

#[test]
fn summary_reports_finished_games_in_record_order_with_graph_maxima() {
    use CampaignAction::*;
    let mut host = reporting_host();
    for (record, kills, losses) in [(1, 7, 3), (2, 5, 6), (3, 4, 1)] {
        // The corrected sample replaces 99 at the same time. The peak precedes the final sample.
        host.points.insert(
            (record, 3),
            vec![
                EeUnitsStatPoint { time: 1, value: 99 },
                EeUnitsStatPoint { time: 1, value: kills },
                EeUnitsStatPoint { time: 2, value: 0 },
            ],
        );
        host.points.insert((record, 4), vec![EeUnitsStatPoint { time: 2, value: losses }]);
    }
    let packet = |fields: [i32; 5], tail: &[u8]| {
        let mut bytes = b"stats\0".to_vec();
        bytes.extend(fields.into_iter().flat_map(i32::to_le_bytes));
        bytes.extend_from_slice(tail);
        Send(1234, bytes)
    };
    assert_eq!(dispatch_model(&mut host, EE_SCREENS_PGS_OPEN), Some(0));
    assert_eq!(
        host.actions,
        [
            Protocol,
            packet([1000, 100, 600, 3, 2], b""),
            packet([1001, 100, 3, 7, 1], b"\x01Ann\0"),
            packet([1001, 100, 6, 5, 2], b"\x00CPU01\0"),
            packet([1001, 100, 1, 4, 1], b"\x01Bob\0"),
            Page(1),
            Cleanup,
        ]
    );
}

#[test]
fn summary_skips_report_graphs_when_no_report_will_be_sent() {
    use CampaignAction::*;
    let mut hosts = std::array::from_fn::<_, 5, _>(|_| reporting_host());
    hosts[0].history.victory_enabled = false;
    hosts[1].history.current_slot = 1;
    hosts[2].records[3].human = false;
    hosts[3].records[2].result = 0;
    hosts[4].server = None;
    for mut host in hosts {
        assert_eq!(dispatch_model(&mut host, EE_SCREENS_PGS_OPEN), Some(0));
        assert!(host.series_reads.is_empty());
        assert_eq!(host.actions, [Page(1), Cleanup]);
    }
}

// ---- Level 2: Interaction

#[test]
fn summary_navigation_uses_the_original_control_events() {
    let event = |control| nav::control_event(ScreenId::PostGame, control, nav::GameState::default());
    for index in 0..7 {
        assert_eq!(event(34 + index), Some(event_for_control(144 + index)));
    }
    assert_eq!(event(33), Some(event_for_control(151)));
    assert_eq!(event(42), Some(event_for_control(184)));
    for unrelated in [0, 32, 41, 43, u32::MAX] {
        assert_eq!(event(unrelated), None);
    }
}

#[test]
fn scenario_summary_aligns_the_six_remaining_tabs_and_ignores_hidden_economy() {
    let mut host = FakePostGameHost {
        history: EeScreensPgsHistory { is_scenario: true, ..Default::default() },
        saved_page: 4,
        ..Default::default()
    };
    let mut s = screen(true);
    s.set_texts(Texts::read(&mut host));
    assert_eq!(s.update(Message::SelectTab(Tab::Economy)), None);
    assert_eq!(s.active_tab(), Tab::Summary);
    assert_eq!(dispatch_model(&mut host, Tab::Economy.event()), Some(0));
    assert!(host.actions.is_empty());

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    for size in [SIZE, Size::new(1920.0, 1080.0)] {
        let found = ee_iced::probe::probe(s.view::<Cpu>(size), size, &mut renderer);
        assert!(!found.iter().any(|p| p.key == "tab_economy"));
        for (top, bottom) in [(Tab::Summary, Tab::TimeLine), (Tab::Military, Tab::Epoch), (Tab::Society, Tab::Misc)] {
            let bounds = |t: Tab| found.iter().find(|p| p.key == TABS[t.index()].key).unwrap().bounds;
            let upper = bounds(top);
            let lower = bounds(bottom);
            assert_eq!(lower, theme::scale_frac_rect(TABS[bottom.index()].rect, size));
            assert_eq!((upper.x, upper.width), (lower.x, lower.width));
            assert!(upper.y + upper.height <= lower.y);
            for tab in [top, bottom] {
                let mut ui = Simulator::with_size(Settings::default(), size, s.view::<Cpu>(size));
                let at = bounds(tab).center();
                ui.point_at(at);
                ui.simulate(ee_iced::events::click_at(at));
                assert!(ui.into_messages().any(|message| message == Message::SelectTab(tab)));
            }
        }
    }

    // Reopening after a random map restores the full tab layout and the saved Economy page.
    host.history.is_scenario = false;
    s.set_texts(Texts::read(&mut host));
    assert_eq!(s.active_tab(), Tab::Economy);
    assert_eq!(dispatch_model(&mut host, Tab::Economy.event()), Some(0));
    assert_eq!(host.actions, [CampaignAction::Page(4)]);
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    for def in TABS {
        assert_eq!(found.iter().find(|p| p.key == def.key).unwrap().bounds, theme::scale_frac_rect(def.rect, SIZE));
    }
}

#[test]
fn clicking_tabs_and_exit_produces_expected_messages() {
    let mut s = screen(true);
    for (idx, def) in TABS.iter().enumerate() {
        let mut ui = simulator(&s);
        ui.click(s.texts.tab_labels[idx].as_str()).unwrap_or_else(|e| panic!("{}: {e:?}", def.key));
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::SelectTab(def.tab)), "{}: {msgs:?}", def.key);
        s.update(Message::SelectTab(def.tab));
    }
    let mut ui = simulator(&s);
    ui.click("Exit").expect("Exit button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.contains(&Message::Exit));
}

#[test]
fn timeline_tab_next_graph_and_probe_order() {
    let mut s = screen(true);
    s.update(Message::SelectTab(Tab::TimeLine));
    {
        let mut ui = simulator(&s);
        ui.click("Next Graph").expect("Next Graph button");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::NextGraph));
    }

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(
        keys,
        [
            "player_1",
            "player_2",
            "exit",
            "tab_summary",
            "tab_timeline",
            "tab_military",
            "tab_economy",
            "tab_epoch",
            "tab_society",
            "tab_misc",
            "next_graph",
        ]
    );
    assert_eq!(found[0].bounds, player_checkbox_rect(0, SIZE));
    assert_eq!(found[1].bounds, player_checkbox_rect(1, SIZE));
    assert_eq!(found[2].bounds, theme::scale_frac_rect(EXIT_RECT, SIZE));
    assert_eq!(found[3].bounds, theme::scale_frac_rect(TABS[0].rect, SIZE));
    assert_eq!(found[10].bounds, theme::scale_frac_rect(NEXT_GRAPH_RECT, SIZE));
}

// ---- Level 3: Pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_victory_timeline_military_and_defeat() {
    let mut s = screen(true);
    let summary = {
        let mut ui = simulator(&s);
        check(&mut ui, "post_game_victory_summary")
    };

    s.update(Message::SelectTab(Tab::TimeLine));
    let timeline = {
        let mut ui = simulator(&s);
        check(&mut ui, "post_game_timeline")
    };
    assert_ne!(summary, timeline);

    s.update(Message::SelectTab(Tab::Military));
    let military = {
        let mut ui = simulator(&s);
        check(&mut ui, "post_game_military")
    };
    assert_ne!(summary, military);
    assert_ne!(timeline, military);

    let mut defeat = screen(false);
    defeat.update(Message::SelectTab(Tab::Economy));
    let defeat_econ = {
        let mut ui = simulator(&defeat);
        check(&mut ui, "post_game_defeat_economy")
    };
    assert_ne!(summary, defeat_econ);

    s.update(Message::SelectTab(Tab::Epoch));
    let epoch = {
        let mut ui = simulator(&s);
        check(&mut ui, "post_game_epoch")
    };
    s.update(Message::SelectTab(Tab::Society));
    let society = {
        let mut ui = simulator(&s);
        check(&mut ui, "post_game_society")
    };
    s.update(Message::SelectTab(Tab::Misc));
    let misc = {
        let mut ui = simulator(&s);
        check(&mut ui, "post_game_misc")
    };
    let all = [
        ("summary", &summary),
        ("timeline", &timeline),
        ("military", &military),
        ("economy", &defeat_econ),
        ("epoch", &epoch),
        ("society", &society),
        ("misc", &misc),
    ];
    for i in 0..all.len() {
        for j in (i + 1)..all.len() {
            assert_ne!(all[i].1, all[j].1, "{} and {} should differ", all[i].0, all[j].0);
        }
    }
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = screen(true);
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("post_game", |size| s.view::<Cpu>(size));
}

#[test]
fn the_help_key_follows_the_hovered_help_and_the_banner_waits_its_delay() {
    // the toolkit's post-game form shows a control's help after its mHelpTextTimeDelay (0.8 s); the runtime's wait
    // runs while the help key stays the same
    let mut s = screen(true);
    assert_eq!(s.help_key(), None);
    s.update(Message::Hover(Some("Help A".to_owned())));
    let a = s.help_key().expect("a key while a control is hovered");
    assert_eq!(s.help_key(), Some(a), "the same control keeps its key");
    s.update(Message::Hover(Some("Help B".to_owned())));
    assert_ne!(s.help_key(), Some(a), "another control starts the wait again");
    s.set_pointer_rest(std::time::Duration::from_millis(799));
    assert!(simulator(&s).find("Help B").is_err(), "no help before the delay");
    s.set_pointer_rest(std::time::Duration::from_millis(800));
    simulator(&s).find("Help B").expect("the banner after the delay");
    s.update(Message::Hover(None));
    assert_eq!(s.help_key(), None);
}
