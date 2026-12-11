//! Unit tests (Levels 1–3) for the iced post-game summary screen (form 25, `post_game_summary_screen`).

use super::*;
use crate::screens::post_game::event_for_control;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

struct FakePostGameHost {
    history: EeScreensPgsHistory,
    records: Vec<EeScreensPgsRecord>,
    names: Vec<String>,
    saved_page: u32,
}

impl PostGameHost for FakePostGameHost {
    fn call(&mut self, op: u32, _a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
        match op {
            EE_SCREENS_GAME_PGS_PAGE => self.saved_page,
            _ => 0,
        }
    }

    fn text(&mut self, which: u32, arg: u32) -> Option<Vec<u8>> {
        match which {
            EE_SCREENS_TEXT_STRING => Some(format!("S{arg}").into_bytes()),
            EE_SCREENS_TEXT_PGS_NAME => self.names.get(arg as usize).map(|s| s.as_bytes().to_vec()),
            _ => None,
        }
    }

    fn put_text(&mut self, _which: u32, _arg: u32, _text: &[u8]) -> u32 {
        0
    }

    fn history(&mut self) -> EeScreensPgsHistory {
        self.history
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

// ---- Level 2: Interaction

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
    assert_eq!(found[3].bounds, tab_rect(&TABS[0], SIZE));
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
