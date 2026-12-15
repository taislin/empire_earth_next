//! The iced Random Map Setup screen: its logic, snapshot reading over a fake `LobbyHost`, layout scaling,
//! interaction through iced's headless simulator on the CPU renderer, fixture probe ordering, and pixel
//! snapshots against the golden hashes in `crates/ee_game/snapshots/`.

use super::*;
use crate::screens::lobby_form::{EeScreensLobbyOptionsRecord, EeScreensLobbyPlayerRecord, LobbyPlayer};
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

fn sample_snapshot() -> Snapshot {
    let mut slots = Vec::with_capacity(VISIBLE_SLOTS);
    slots.push(PlayerSlot {
        slot: 0,
        kind: 1,
        is_local: true,
        name: "Unknown".into(),
        type_selected: 0,
        show_team: true,
        team: 0,
        show_color: true,
        color_rgb: [0, 0, 255],
        show_citizens: true,
        citizens: 4,
        show_engine: false,
        engine: 0,
    });
    slots.push(PlayerSlot {
        slot: 1,
        kind: 0,
        is_local: false,
        name: "Computer".into(),
        type_selected: 1,
        show_team: true,
        team: 0,
        show_color: false,
        color_rgb: [255, 0, 0],
        show_citizens: true,
        citizens: 4,
        show_engine: true,
        engine: 0,
    });
    for s in 2..VISIBLE_SLOTS {
        slots.push(PlayerSlot {
            slot: s,
            kind: 4,
            is_local: false,
            name: "Closed".into(),
            type_selected: 2,
            show_team: false,
            team: 0,
            show_color: false,
            color_rgb: [128, 128, 128],
            show_citizens: false,
            citizens: 4,
            show_engine: false,
            engine: 0,
        });
    }

    let combos = vec![
        OptionCombo {
            label: "Map Size".into(),
            options: ["Tiny", "Small", "Medium", "Large"].iter().map(|s| s.to_string()).collect(),
            selected: 1,
        },
        OptionCombo {
            label: "Map Type".into(),
            options: ["Continental", "Highlands", "Plains"].iter().map(|s| s.to_string()).collect(),
            selected: 0,
        },
        OptionCombo {
            label: "Resources".into(),
            options: ["Tournament - Low", "Standard - Low", "Deathmatch"].iter().map(|s| s.to_string()).collect(),
            selected: 0,
        },
        OptionCombo {
            label: "Starting Epoch".into(),
            options: ["Prehistoric Age", "Stone Age", "Space Age", "Random Epoch"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            selected: 0,
        },
        OptionCombo {
            label: "Ending Epoch".into(),
            options: ["Prehistoric Age", "Stone Age", "Space Age"].iter().map(|s| s.to_string()).collect(),
            selected: 2,
        },
        OptionCombo {
            label: "Game Unit Limit".into(),
            options: ["100", "200", "500", "1200"].iter().map(|s| s.to_string()).collect(),
            selected: 2,
        },
        OptionCombo {
            label: "# of Wonders for Victory".into(),
            options: ["Off", "1", "2", "3"].iter().map(|s| s.to_string()).collect(),
            selected: 3,
        },
        OptionCombo {
            label: "Game Variant".into(),
            options: ["Tournament", "Standard"].iter().map(|s| s.to_string()).collect(),
            selected: 1,
        },
        OptionCombo {
            label: "Difficulty Level".into(),
            options: ["Easy", "Medium", "Hard"].iter().map(|s| s.to_string()).collect(),
            selected: 1,
        },
        OptionCombo {
            label: "Game Speed".into(),
            options: ["Slow", "Standard", "Fast", "Very Fast"].iter().map(|s| s.to_string()).collect(),
            selected: 1,
        },
    ];

    let checks = vec![
        OptionCheck { label: "Reveal Map".into(), checked: false },
        OptionCheck { label: "Use Custom Civs".into(), checked: true },
        OptionCheck { label: "Lock Teams".into(), checked: false },
        OptionCheck { label: "Lock Speed".into(), checked: false },
        OptionCheck { label: "Cheat Codes".into(), checked: true },
    ];

    Snapshot {
        title: "Game Setup".into(),
        header_players: "Players".into(),
        header_team: "Team".into(),
        header_citizens: "Citizens".into(),
        header_ai: "AI".into(),
        header_game_options: "Game Options".into(),
        start_game_label: "Start Game".into(),
        cancel_label: "Cancel".into(),
        game_type_label: "Game Type".into(),
        game_type_value: "Random Map".into(),
        player_type_options: vec!["Open".into(), "Computer".into(), "Closed".into()],
        team_options: vec!["-".into(), "1".into(), "2".into(), "3".into(), "4".into()],
        citizens_options: (1..=20).map(|n| n.to_string()).collect(),
        engine_options: vec!["Classic".into(), "Random".into(), "Boom".into()],
        slots,
        combos,
        checks,
    }
}

fn screen() -> RandomMap {
    theme::load_test_fonts();
    RandomMap::new(Assets::synthetic(), sample_snapshot())
}

fn simulator(s: &RandomMap) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- fake LobbyHost for Snapshot::read

#[derive(Default)]
struct FakeLobbyHost {
    mutations: usize,
    random_start: bool,
    engine: u32,
}

impl LobbyHost for FakeLobbyHost {
    fn call(&mut self, _form: u32, op: u32, a: u32, b: u32, _c: u32, _d: u32) -> u32 {
        if op == EE_SCREENS_GAME_LE_FIND_GENERATOR {
            return 1;
        }
        if op != EE_SCREENS_GAME_LE_RULE {
            return 0;
        }
        let rules: &[(u32, u32)] = &[
            (EE_SCREENS_LE_RULE_ENGINES, 2),
            (EE_SCREENS_LE_RULE_MAP_SIZES, 3),
            (EE_SCREENS_LE_RULE_MAP_SIZE_NAME, 100 + b),
            (EE_SCREENS_LE_RULE_GENERATORS, 2),
            (EE_SCREENS_LE_RULE_RESOURCE_LEVELS, 2),
            (EE_SCREENS_LE_RULE_RESOURCE_LEVEL_NAME, 200 + b),
            (EE_SCREENS_LE_RULE_EPOCHS, 3),
            (EE_SCREENS_LE_RULE_EPOCH_TITLE, 300 + b),
            (EE_SCREENS_LE_RULE_UNIT_MINIMUM, 50),
            (EE_SCREENS_LE_RULE_UNIT_MAXIMUM, 200),
            (EE_SCREENS_LE_RULE_UNIT_STEP, 50),
            (EE_SCREENS_LE_RULE_WONDERS_MAXIMUM, 3),
            (EE_SCREENS_LE_RULE_VARIANTS, 3),
            (EE_SCREENS_LE_RULE_VARIANT_SELECTABLE, u32::from(b != 1)),
            (EE_SCREENS_LE_RULE_VARIANT_NAME, 400 + b),
            (EE_SCREENS_LE_RULE_DIFFICULTIES, 3),
            (EE_SCREENS_LE_RULE_DIFFICULTY_NAME, 500 + b),
            (EE_SCREENS_LE_RULE_SPEEDS, 2),
            (EE_SCREENS_LE_RULE_SPEED_NAME, 600 + b),
        ];
        rules.iter().find(|&&(k, _)| k == a).map_or(0, |&(_, v)| v)
    }

    fn text(&mut self, _form: u32, which: u32, arg: u32) -> Vec<u8> {
        match which {
            EE_SCREENS_TEXT_LE_ENGINE => format!("Eng{arg}").into_bytes(),
            EE_SCREENS_TEXT_LE_GENERATOR_DISPLAY => format!("Map{arg}").into_bytes(),
            _ => Vec::new(),
        }
    }

    fn text_checked(&mut self, form: u32, which: u32, arg: u32) -> Option<Vec<u8>> {
        Some(self.text(form, which, arg))
    }

    fn put_text(&mut self, _form: u32, _which: u32, _arg: u32, _text: &[u8]) -> u32 {
        self.mutations += 1;
        0
    }

    fn string(&mut self, id: u32) -> Vec<u8> {
        format!("S{id}").into_bytes()
    }

    fn selection(&mut self, _form: u32, _control: u32) -> (bool, u32) {
        (false, 0)
    }

    fn player(&mut self, _source: u32, index: u32) -> LobbyPlayer {
        if index == 0 {
            LobbyPlayer {
                r: EeScreensLobbyPlayerRecord {
                    kind: 1,
                    slot: 0,
                    color: 0,
                    team: 1,
                    citizens: 5,
                    is_local: true,
                    ..Default::default()
                },
                name: b"Caesar".to_vec(),
            }
        } else if index == 1 {
            LobbyPlayer {
                r: EeScreensLobbyPlayerRecord {
                    kind: 0,
                    slot: 1,
                    color: 1,
                    team: 2,
                    citizens: 7,
                    engine: self.engine,
                    ..Default::default()
                },
                name: b"Computer".to_vec(),
            }
        } else {
            LobbyPlayer {
                r: EeScreensLobbyPlayerRecord { kind: 4, slot: index, citizens: 5, ..Default::default() },
                name: Vec::new(),
            }
        }
    }

    fn put_player(&mut self, _source: u32, _index: u32, _player: &LobbyPlayer) {
        self.mutations += 1;
    }

    fn options(&mut self, _source: u32) -> EeScreensLobbyOptionsRecord {
        EeScreensLobbyOptionsRecord {
            map_size: 2,
            resources: 1,
            epoch_start: if self.random_start { 3 } else { 1 },
            epoch_end: 2,
            unit_limit: 150,
            wonders: 2,
            variant: 2,
            difficulty: 2,
            speed: 1,
            reveal_map: true,
            custom_civs: false,
            lock_teams: true,
            lock_speed: false,
            cheat_codes: true,
            ..Default::default()
        }
    }
}

// ---- Level 1: logic

#[test]
fn start_game_and_cancel_dispatch_lobby_events() {
    let mut s = screen();
    assert_eq!(
        s.update(Message::StartGame),
        Some(Action::LobbyEvent { control: CTL_START_GAME, event: EE_SCREENS_LE_START })
    );
    assert_eq!(
        s.update(Message::Cancel),
        Some(Action::LobbyEvent { control: CTL_CANCEL, event: EE_SCREENS_LE_CANCEL })
    );
}

#[test]
fn cycle_color_dispatches_color_up_for_slot() {
    let mut s = screen();
    assert_eq!(
        s.update(Message::CycleColor { slot: 0, back: false }),
        Some(Action::LobbyEvent { control: CTL_COLOR_BASE, event: EE_SCREENS_LE_COLOR_UP })
    );
}

#[test]
fn combo_toggle_and_select_updates_state_and_emits_lobby_combo() {
    let mut s = screen();
    assert_eq!(s.open_combo(), None);
    assert_eq!(s.update(Message::ToggleCombo(ComboId::Option(0))), None);
    assert_eq!(s.open_combo(), Some(ComboId::Option(0)));
    assert_eq!(s.update(Message::ToggleCombo(ComboId::Option(0))), None);
    assert_eq!(s.open_combo(), None);

    s.update(Message::ToggleCombo(ComboId::Option(0)));
    assert_eq!(
        s.update(Message::SelectCombo(ComboId::Option(0), 2)),
        Some(Action::LobbyCombo { control: CTL_MAP_SIZE, selection: 2, event: EE_SCREENS_LE_MAP_SIZE })
    );
    assert_eq!(s.open_combo(), None);
    assert_eq!(s.snapshot.combos[0].selected, 2);

    assert_eq!(
        s.update(Message::SelectCombo(ComboId::Engine(1), 2)),
        Some(Action::LobbyCombo { control: CTL_ENGINE_BASE + 1, selection: 2, event: EE_SCREENS_LE_ENGINE })
    );
    assert_eq!(s.snapshot.slots[1].engine, 2);
}

#[test]
fn checkbox_toggle_flips_state_and_emits_lobby_checkbox() {
    let mut s = screen();
    assert!(!s.snapshot.checks[0].checked);
    assert_eq!(
        s.update(Message::ToggleCheck(0)),
        Some(Action::LobbyCheckbox { control: CTL_CHECK_REVEAL, checked: true, event: EE_SCREENS_LE_REVEAL_MAP })
    );
    assert!(s.snapshot.checks[0].checked);
    assert_eq!(
        s.update(Message::ToggleCheck(0)),
        Some(Action::LobbyCheckbox { control: CTL_CHECK_REVEAL, checked: false, event: EE_SCREENS_LE_REVEAL_MAP })
    );
    assert!(!s.snapshot.checks[0].checked);
}

#[test]
fn set_snapshot_closes_open_combo_while_refresh_preserves_it() {
    let mut s = screen();
    s.update(Message::ToggleCombo(ComboId::Option(2)));
    assert_eq!(s.open_combo(), Some(ComboId::Option(2)));
    s.refresh_snapshot(sample_snapshot());
    assert_eq!(s.open_combo(), Some(ComboId::Option(2)));
    s.set_snapshot(sample_snapshot());
    assert_eq!(s.open_combo(), None);
}

#[test]
fn snapshot_reads_strings_options_and_slots_from_lobby_host() {
    let mut host = FakeLobbyHost { engine: 1, ..Default::default() };
    let snap = Snapshot::read(&mut host);
    assert_eq!(host.mutations, 0, "reading snapshot must not mutate host");
    assert_eq!(snap.title, "S30239");
    assert_eq!(snap.start_game_label, "S30238");
    assert_eq!(snap.cancel_label, "S7004");
    assert_eq!(snap.slots.len(), VISIBLE_SLOTS);
    assert_eq!(snap.slots[0].name, "Caesar");
    assert!(snap.slots[0].is_local && snap.slots[0].show_color && !snap.slots[0].show_engine);
    assert_eq!(snap.slots[1].kind, 0);
    assert!(!snap.slots[1].show_color && snap.slots[1].show_engine && snap.slots[1].engine == 1);
    assert!(!snap.slots[2].show_team && !snap.slots[2].show_citizens);

    // 10 option combos
    assert_eq!(snap.combos.len(), 10);
    assert_eq!(snap.combos[0].options, ["S100", "S101", "S102"]);
    assert_eq!(snap.combos[0].selected, 2);
    assert_eq!(snap.combos[1].options, ["Map0", "Map1"]);
    assert_eq!(snap.combos[1].selected, 1);
    assert_eq!(snap.combos[5].options, ["50", "100", "150", "200"]);
    assert_eq!(snap.combos[5].selected, 2);
    assert_eq!(snap.combos[6].options, ["S30280", "1", "2", "3"]);
    assert_eq!(snap.combos[6].selected, 2);
    // variant 1 skipped as non-selectable -> variant 2 is at index 1
    assert_eq!(snap.combos[7].options, ["S400", "S402"]);
    assert_eq!(snap.combos[7].selected, 1);

    // 5 checkboxes
    assert_eq!(snap.checks.iter().map(|c| c.checked).collect::<Vec<_>>(), [true, false, true, false, true]);
}

#[test]
fn unavailable_computer_engine_falls_back_to_classic_like_the_lobby() {
    let mut host = FakeLobbyHost { engine: 2, ..Default::default() };
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.engine_options.len(), 2);
    assert_eq!(snap.slots[1].engine, 0);
}

#[test]
fn end_epoch_lines_are_relative_to_the_start_unless_it_is_random() {
    let mut host = FakeLobbyHost::default();
    let mut s = screen();
    s.set_snapshot(Snapshot::read(&mut host));
    assert_eq!(s.snapshot.combos[3].options, ["S300", "S301", "S302", "S303"]);
    assert_eq!(s.snapshot.combos[4].options, ["S301", "S302"]);
    assert_eq!(s.snapshot.combos[4].selected, 1);

    let id = ComboId::Option(4);
    s.update(Message::ToggleCombo(id));
    let mut ui = simulator(&s);
    let rect = theme::scale_rect(OPTION_COMBOS[4].box_rect, SIZE);
    let first = iced_core::Point::new(rect.center().x, rect.y + rect.height + LIST_BEVEL + LIST_LINE_PITCH / 2.0);
    ui.point_at(first);
    ui.simulate(ee_iced::events::click_at(first));
    let messages: Vec<_> = ui.into_messages().collect();
    assert_eq!(messages, [Message::SelectCombo(id, 0)]);
    assert_eq!(
        s.update(messages.into_iter().next().unwrap()),
        Some(Action::LobbyCombo { control: CTL_EPOCH_END, selection: 0, event: EE_SCREENS_LE_EPOCH_END })
    );

    host.random_start = true;
    s.refresh_snapshot(Snapshot::read(&mut host));
    assert_eq!(s.snapshot.combos[4].options, ["S300", "S301", "S302"]);
    assert_eq!(s.snapshot.combos[4].selected, 2);
}

#[test]
fn layout_rects_scale_with_viewport() {
    let r = theme::scale_rect(START_GAME_RECT, SIZE);
    assert_eq!(r, Rectangle { x: 545.0, y: 710.0, width: 200.0, height: 40.0 });
    let wide = theme::scale_rect(START_GAME_RECT, Size::new(1366.0, 768.0));
    assert!((wide.x - 545.0 * 1366.0 / 1024.0).abs() < 1e-2);
    assert_eq!(wide.y, 710.0);
    let slot0 = player_type_rect(0, SIZE);
    let slot1 = player_type_rect(1, SIZE);
    assert!(slot1.y > slot0.y + slot0.height);
}

// ---- Level 2: interaction

#[test]
fn clicking_start_game_and_cancel_emits_messages() {
    let s = screen();
    let mut ui = simulator(&s);
    ui.click("Start Game").expect("Start Game button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::StartGame]);

    let mut ui = simulator(&s);
    ui.click("Cancel").expect("Cancel button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::Cancel]);
}

#[test]
fn clicking_checkbox_emits_toggle_check() {
    let s = screen();
    let mut ui = simulator(&s);
    ui.click("Reveal Map").expect("Reveal Map checkbox");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::ToggleCheck(0)]);
}

#[test]
fn opening_combo_and_selecting_option_emits_select_combo() {
    let mut s = screen();
    // Click Map Size ("Small") at its coordinates to open dropdown
    let map_size_centre = theme::scale_rect(OPTION_COMBOS[0].box_rect, SIZE).center();
    let msgs: Vec<Message> = {
        let mut ui = simulator(&s);
        ui.point_at(map_size_centre);
        ui.simulate(ee_iced::events::click_at(map_size_centre));
        ui.into_messages().collect()
    };
    assert_eq!(msgs, vec![Message::ToggleCombo(ComboId::Option(0))]);
    for m in msgs {
        s.update(m);
    }
    assert_eq!(s.open_combo(), Some(ComboId::Option(0)));

    // Click "Large" in the open popup
    let mut ui = simulator(&s);
    ui.click("Large").expect("Large option in open Map Size dropdown");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::SelectCombo(ComboId::Option(0), 3)]);
}

#[test]
fn scrolling_citizens_reaches_twenty_and_preserves_the_lobby_index() {
    use iced_core::{mouse, Event, Point};

    let mut s = screen();
    let id = ComboId::Citizens(1);
    s.update(Message::ToggleCombo(id));
    let rect = citizens_rect(1, SIZE);
    let last = Point::new(
        rect.center().x,
        rect.y + rect.height + LIST_BEVEL + (LIST_MAX_LINES as f32 - 0.5) * LIST_LINE_PITCH,
    );
    let mut ui = simulator(&s);
    ui.point_at(last);
    ui.simulate([Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: -20.0 } })]);
    ui.simulate(ee_iced::events::click_at(last));
    let messages: Vec<_> = ui.into_messages().collect();
    assert_eq!(messages, [Message::SelectCombo(id, 19)]);
    assert_eq!(
        s.update(messages.into_iter().next().unwrap()),
        Some(Action::LobbyCombo { control: CTL_CITIZENS_BASE + 1, selection: 19, event: EE_SCREENS_LE_CITIZENS })
    );
    assert_eq!(s.snapshot.slots[1].citizens, 19);
    assert_eq!(s.open_combo(), None);
}

#[test]
fn clicking_color_swatch_emits_cycle_color() {
    let s = screen();
    let centre = color_rect(0, SIZE).center();
    let mut ui = simulator(&s);
    ui.point_at(centre);
    ui.simulate(ee_iced::events::click_at(centre));
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::CycleColor { slot: 0, back: false }]);
}

#[test]
fn right_clicking_color_swatch_steps_back_on_release() {
    use iced_core::{mouse, Event};

    let mut s = screen();
    let mut ui = simulator(&s);
    ui.point_at(color_rect(0, SIZE).center());
    ui.simulate([
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
    ]);
    let messages: Vec<_> = ui.into_messages().collect();
    assert_eq!(messages, [Message::CycleColor { slot: 0, back: true }]);
    assert_eq!(
        s.update(messages.into_iter().next().unwrap()),
        Some(Action::LobbyEvent { control: CTL_COLOR_BASE, event: EE_SCREENS_LE_COLOR_DOWN })
    );
}

#[test]
fn fixture_probe_lists_controls_in_toolkit_order() {
    let s = screen();
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(
        keys,
        [
            "start_game",
            "cancel",
            "player_type_1",
            "player_type_2",
            "player_type_3",
            "player_type_4",
            "player_type_5",
            "player_type_6",
            "player_type_7",
            "team_0",
            "team_1",
            "color_0",
            "citizens_0",
            "citizens_1",
            "map_size",
            "map_type",
            "resources",
            "epoch_start",
            "epoch_end",
            "unit_limit",
            "wonders",
            "game_variant",
            "difficulty",
            "game_speed",
            "reveal_map",
            "custom_civs",
            "lock_teams",
            "lock_speed",
            "cheat_codes",
            "engine_1",
        ]
    );
    assert_eq!(found[0].bounds, theme::scale_rect(START_GAME_RECT, SIZE));
    assert_eq!(found[1].bounds, theme::scale_rect(CANCEL_RECT, SIZE));
}

// ---- Level 3: pixels

fn check_snapshot(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_plain_and_combo_open() {
    let mut s = screen();
    let plain = {
        let mut ui = simulator(&s);
        check_snapshot(&mut ui, "random_map_plain")
    };
    s.update(Message::ToggleCombo(ComboId::Option(0)));
    let combo_open = {
        let mut ui = simulator(&s);
        check_snapshot(&mut ui, "random_map_combo_open")
    };
    assert_ne!(plain, combo_open);
}

#[test]
fn emitted_events_are_valid_toolkit_lobby_events() {
    use crate::screens::lobby_form::is_lobby_event;
    let mut s = screen();
    for msg in [Message::StartGame, Message::Cancel, Message::ToggleCheck(0), Message::ToggleCheck(1)] {
        let action = s.update(msg).expect("lobby action");
        match action {
            Action::LobbyEvent { event, .. }
            | Action::LobbyCombo { event, .. }
            | Action::LobbyCheckbox { event, .. } => assert!(is_lobby_event(event), "invalid lobby event {event:#x}"),
        }
    }
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = screen();
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("random_map", |size| s.view::<Cpu>(size));
}
