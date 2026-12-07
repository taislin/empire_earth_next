//! Unit tests (Levels 1–3) for the iced in-game HUD (form 11, `scott_main_game_form`).

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use iced_core::{Point, Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

#[derive(Default)]
struct FakeHudHost {
    strings: BTreeMap<u32, String>,
    labels: BTreeMap<u32, String>,
    visible: BTreeSet<u32>,
    bars: BTreeMap<u32, (i32, i32)>,
    help_ids: BTreeMap<u32, u32>,
}

impl FakeHudHost {
    fn base_game() -> Self {
        let mut h = FakeHudHost::default();
        h.labels.insert(CTL_FOOD, "500".into());
        h.labels.insert(CTL_WOOD, "420".into());
        h.labels.insert(CTL_STONE, "310".into());
        h.labels.insert(CTL_GOLD, "250".into());
        h.labels.insert(CTL_IRON, "180".into());
        h.labels.insert(CTL_POPULATION, "24 / 100".into());
        h.labels.insert(CTL_TITLE, "Epoch 4: Bronze Age".into());
        h.labels.insert(CTL_GAME_CLOCK, "00:12:34".into());
        h.visible.insert(CTL_GAME_CLOCK);
        h.visible.insert(CTL_CIV_BUILDER);
        h.visible.insert(CTL_BRIEFING);
        h.visible.insert(CTL_PREV_MESSAGES);
        h.strings.insert(IDS_HELP_OPTIONS, "Game Options (F10)".into());
        h.strings.insert(IDS_HELP_DIPLOMACY, "Diplomacy".into());
        h.strings.insert(IDS_HELP_CIV_BUILDER, "Civilization / Tech Tree".into());
        h.strings.insert(IDS_HELP_BRIEFING, "Scenario Objectives".into());
        h.strings.insert(IDS_HELP_PREV_MESSAGES, "Previous Messages".into());
        h.strings.insert(IDS_HELP_CHAT, "In-Game Chat".into());
        h.strings.insert(IDS_HELP_CANCEL_MODE, "Cancel Current Mode".into());
        h
    }

    fn with_unit_selected() -> Self {
        let mut h = Self::base_game();
        h.visible.insert(CTL_CIV_NAME);
        h.visible.insert(CTL_UNIT_NAME);
        h.visible.insert(CTL_HP_BAR);
        h.visible.insert(CTL_SECONDARY_BAR);
        h.labels.insert(CTL_CIV_NAME, "Greece".into());
        h.labels.insert(CTL_UNIT_NAME, "Hoplite".into());
        h.bars.insert(CTL_HP_BAR, (165, 220));
        h.bars.insert(CTL_SECONDARY_BAR, (40, 100));
        for (i, text) in ["Atk 18+2", "Rng 1", "Spd 12", "Arm 4+1"].iter().enumerate() {
            let ctl = CTL_STAT_FIRST + i as u32;
            h.visible.insert(ctl);
            h.labels.insert(ctl, (*text).into());
        }
        // Command card slots 0..6 visible
        let cmd_helps = [
            (6001, "Stop (S)"),
            (6002, "Attack Move (A)"),
            (6003, "Patrol (P)"),
            (6004, "Guard (G)"),
            (6005, "Stand Ground"),
            (6006, "Formation"),
        ];
        for (i, &(sid, text)) in cmd_helps.iter().enumerate() {
            let ctl = CTL_ACTION_FIRST + i as u32;
            h.visible.insert(ctl);
            h.help_ids.insert(ctl, sid);
            h.strings.insert(sid, text.into());
        }
        h.visible.insert(CTL_CANCEL_UI_MODE);
        h.visible.insert(CTL_CONTROL_GROUP_FIRST);
        h.visible.insert(CTL_CONTROL_GROUP_FIRST + 1);
        h
    }
}

impl HudHost for FakeHudHost {
    fn string(&mut self, id: u32) -> String {
        self.strings.get(&id).cloned().unwrap_or_default()
    }

    fn label_text(&mut self, control: u32) -> String {
        self.labels.get(&control).cloned().unwrap_or_default()
    }

    fn is_visible(&mut self, control: u32) -> bool {
        self.visible.contains(&control)
    }

    fn status_bar(&mut self, control: u32) -> Option<(i32, i32)> {
        if self.visible.contains(&control) {
            self.bars.get(&control).copied()
        } else {
            None
        }
    }

    fn control_help_id(&mut self, control: u32) -> u32 {
        self.help_ids.get(&control).copied().unwrap_or(0)
    }
}

fn hud_idle() -> HudScreen {
    theme::load_test_fonts();
    let mut host = FakeHudHost::base_game();
    HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host))
}

fn hud_selected() -> HudScreen {
    theme::load_test_fonts();
    let mut host = FakeHudHost::with_unit_selected();
    HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host))
}

fn simulator(s: &HudScreen) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

fn click_point(s: &HudScreen, p: Point) -> Vec<Message> {
    let mut ui = simulator(s);
    ui.point_at(p);
    ui.simulate(ee_iced::events::click_at(p));
    ui.into_messages().collect()
}

// ---- Level 1: Logic

#[test]
fn snapshot_read_idle_and_resources() {
    let mut host = FakeHudHost::base_game();
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.resources.food, "500");
    assert_eq!(snap.resources.wood, "420");
    assert_eq!(snap.resources.stone, "310");
    assert_eq!(snap.resources.gold, "250");
    assert_eq!(snap.resources.iron, "180");
    assert_eq!(snap.resources.population, "24 / 100");
    assert_eq!(snap.epoch_title, "Epoch 4: Bronze Age");
    assert_eq!(snap.game_clock, "00:12:34");
    assert!(snap.show_civ_builder && snap.show_briefing && snap.show_prev_messages);
    assert!(snap.selection.is_none());
    assert!(!snap.has_command_card());
}

#[test]
fn snapshot_read_unit_selected_with_command_card() {
    let mut host = FakeHudHost::with_unit_selected();
    host.visible.insert(CTL_WIN_LOSE);
    host.labels.insert(CTL_WIN_LOSE, "GAME PAUSED".into());
    host.visible.insert(CTL_CHAT_LINE_FIRST);
    host.labels.insert(CTL_CHAT_LINE_FIRST, "Ally: Attack the western bridge!".into());

    let snap = Snapshot::read(&mut host);
    let sel = snap.selection.as_ref().expect("selection present");
    assert_eq!(sel.civ_name, "Greece");
    assert_eq!(sel.unit_name, "Hoplite");
    assert_eq!((sel.hp_current, sel.hp_max), (165, 220));
    assert_eq!(sel.secondary_bar, Some((40, 100)));
    assert_eq!(sel.stats, vec!["Atk 18+2", "Rng 1", "Spd 12", "Arm 4+1"]);
    assert!(snap.has_command_card());
    assert!(snap.commands[0].visible);
    assert_eq!(snap.commands[0].label, "Stop");
    assert_eq!(snap.commands[0].help, "Stop (S)");
    assert!(!snap.commands[7].visible);
    assert!(snap.cancel_mode_visible);
    assert!(snap.control_groups[0] && snap.control_groups[1] && !snap.control_groups[2]);
    assert_eq!(snap.win_lose, "GAME PAUSED");
    assert_eq!(snap.chat_lines, vec!["Ally: Attack the western bridge!"]);
}

#[test]
fn update_dispatches_top_bar_commands_groups_and_quick_buttons() {
    let mut s = hud_selected();
    assert_eq!(
        s.update(Message::TopBar(TopBarButton::Options)),
        Some(Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_OPTIONS))
    );
    assert_eq!(
        s.update(Message::TopBar(TopBarButton::Diplomacy)),
        Some(Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_DIPLOMACY))
    );
    assert_eq!(
        s.update(Message::TopBar(TopBarButton::CivBuilder)),
        Some(Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_CIV_BUILDER))
    );
    assert_eq!(s.update(Message::TopBar(TopBarButton::Clock)), Some(Action::MainGameEvent(EE_SCREENS_MG_TOGGLE_CLOCK)));
    assert_eq!(
        s.update(Message::TopBar(TopBarButton::Briefing)),
        Some(Action::OptionsEvent(EE_SCREENS_GO_DISPLAY_INTRO))
    );
    assert_eq!(
        s.update(Message::TopBar(TopBarButton::PrevMessages)),
        Some(Action::MainGameEvent(EE_SCREENS_MG_PREVIOUS_MESSAGES))
    );
    assert_eq!(s.update(Message::TopBar(TopBarButton::Chat)), Some(Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_CHAT)));

    // Visible vs hidden command card slot
    assert_eq!(s.update(Message::CommandSlot(0)), Some(Action::TriggerControl(CTL_ACTION_FIRST)));
    assert_eq!(s.update(Message::CommandSlot(5)), Some(Action::TriggerControl(CTL_ACTION_FIRST + 5)));
    assert_eq!(s.update(Message::CommandSlot(8)), None);
    assert_eq!(s.update(Message::CommandSlot(99)), None);

    // Cancel UI mode
    assert_eq!(s.update(Message::CancelUiMode), Some(Action::MainGameEvent(EE_SCREENS_MG_CANCEL_UI_MODE)));

    // Visible vs hidden control groups
    assert_eq!(s.update(Message::ControlGroup(0)), Some(Action::TriggerControl(CTL_CONTROL_GROUP_FIRST)));
    assert_eq!(s.update(Message::ControlGroup(1)), Some(Action::TriggerControl(CTL_CONTROL_GROUP_FIRST + 1)));
    assert_eq!(s.update(Message::ControlGroup(5)), None);

    // Minimap quick buttons
    assert_eq!(
        s.update(Message::QuickButton(QuickButton::IdleCitizen)),
        Some(Action::TriggerControl(CTL_IDLE_CITIZEN))
    );
    assert_eq!(
        s.update(Message::QuickButton(QuickButton::HiddenUnits)),
        Some(Action::MainGameEvent(EE_SCREENS_MG_TOGGLE_HIDDEN))
    );
    assert_eq!(s.update(Message::QuickButton(QuickButton::Flare)), Some(Action::MainGameEvent(EE_SCREENS_MG_FLARE)));

    // Hover state
    assert_eq!(s.hovered_help(), None);
    assert_eq!(s.update(Message::Hover(Some("Diplomacy".into()))), None);
    assert_eq!(s.hovered_help(), Some("Diplomacy"));
    assert_eq!(s.update(Message::Hover(None)), None);
    assert_eq!(s.hovered_help(), None);
}

#[test]
fn hit_rects_pass_through_transparent_center_viewport() {
    let idle = hud_idle();
    // Center of 3D world viewport must NOT be captured by the HUD
    assert!(!idle.is_over_hud(Point::new(512.0, 384.0), SIZE));
    assert!(!idle.is_over_hud(Point::new(250.0, 620.0), SIZE)); // command card area when idle
    assert!(!idle.is_over_hud(Point::new(80.0, 600.0), SIZE)); // upper status box when idle

    // HUD chrome panels MUST be captured
    assert!(idle.is_over_hud(theme::scale_frac_rect(RECT_BTN_OPTIONS, SIZE).center(), SIZE));
    assert!(idle.is_over_hud(theme::scale_frac_rect(RECT_RESOURCE_BAR, SIZE).center(), SIZE));
    assert!(idle.is_over_hud(theme::scale_frac_rect(RECT_MINIMAP_PANEL, SIZE).center(), SIZE));
    assert!(idle.is_over_hud(theme::scale_frac_rect(RECT_BTN_FLARE, SIZE).center(), SIZE));

    // When a unit is selected, status box and command card become active hit targets while center stays transparent
    let selected = hud_selected();
    assert!(!selected.is_over_hud(Point::new(512.0, 384.0), SIZE));
    assert!(!selected.is_over_hud(Point::new(512.0, 640.0), SIZE));
    assert!(selected.is_over_hud(theme::scale_frac_rect(RECT_UNIT_INFO_PANEL, SIZE).center(), SIZE));
    assert!(selected.is_over_hud(theme::scale_frac_rect(RECT_COMMAND_CARD, SIZE).center(), SIZE));
}

// ---- Level 2: Interaction & Probe Layout

#[test]
fn simulator_clicks_top_bar_and_quick_buttons() {
    let s = hud_idle();
    let cases = [
        (RECT_BTN_OPTIONS, Message::TopBar(TopBarButton::Options)),
        (RECT_BTN_DIPLOMACY, Message::TopBar(TopBarButton::Diplomacy)),
        (RECT_BTN_CIV_BUILDER, Message::TopBar(TopBarButton::CivBuilder)),
        (RECT_CLOCK, Message::TopBar(TopBarButton::Clock)),
        (RECT_BTN_BRIEFING, Message::TopBar(TopBarButton::Briefing)),
        (RECT_BTN_PREV_MESSAGES, Message::TopBar(TopBarButton::PrevMessages)),
        (RECT_BTN_CHAT, Message::TopBar(TopBarButton::Chat)),
        (RECT_BTN_IDLE_CITIZEN, Message::QuickButton(QuickButton::IdleCitizen)),
        (RECT_BTN_HIDDEN_UNITS, Message::QuickButton(QuickButton::HiddenUnits)),
        (RECT_BTN_FLARE, Message::QuickButton(QuickButton::Flare)),
    ];
    for (rect, expected) in cases {
        let msgs = click_point(&s, theme::scale_frac_rect(rect, SIZE).center());
        assert!(msgs.contains(&expected), "expected {expected:?} in {msgs:?}");
    }
}

#[test]
fn simulator_clicks_command_card_cancel_and_control_groups() {
    let s = hud_selected();
    let cmd0 = click_point(&s, theme::scale_frac_rect(COMMAND_SLOT_RECTS[0], SIZE).center());
    assert!(cmd0.contains(&Message::CommandSlot(0)), "cmd0: {cmd0:?}");

    let cmd3 = click_point(&s, theme::scale_frac_rect(COMMAND_SLOT_RECTS[3], SIZE).center());
    assert!(cmd3.contains(&Message::CommandSlot(3)), "cmd3: {cmd3:?}");

    let cancel = click_point(&s, theme::scale_frac_rect(RECT_CANCEL_UI_MODE, SIZE).center());
    assert!(cancel.contains(&Message::CancelUiMode), "cancel: {cancel:?}");

    let grp0_rect = theme::scale_frac_rect([0.5, 0.9517, 0.53875, 0.9983], SIZE);
    let grp0 = click_point(&s, grp0_rect.center());
    assert!(grp0.contains(&Message::ControlGroup(0)), "grp0: {grp0:?}");
}

#[test]
fn simulator_probe_keys_and_bounds_match_layout() {
    let s = hud_selected();
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(
        keys,
        vec![
            "hud_options",
            "hud_diplomacy",
            "hud_tech",
            "hud_clock",
            "hud_objectives",
            "hud_prev_msgs",
            "hud_chat",
            "hud_cmd_1",
            "hud_cmd_2",
            "hud_cmd_3",
            "hud_cmd_4",
            "hud_cmd_5",
            "hud_cmd_6",
            "hud_cancel_mode",
            "hud_grp_1",
            "hud_grp_2",
            "hud_idle_citizen",
            "hud_hidden_units",
            "hud_flare",
        ]
    );
    assert_eq!(found[0].bounds, theme::scale_frac_rect(RECT_BTN_OPTIONS, SIZE));
    assert_eq!(found[7].bounds, theme::scale_frac_rect(COMMAND_SLOT_RECTS[0], SIZE));
    assert_eq!(found[18].bounds, theme::scale_frac_rect(RECT_BTN_FLARE, SIZE));
}

#[test]
fn simulator_hover_emits_help_tooltip() {
    let mut s = hud_idle();
    let p = theme::scale_frac_rect(RECT_BTN_DIPLOMACY, SIZE).center();
    let msgs: Vec<Message> = {
        let mut ui = simulator(&s);
        ui.point_at(p);
        ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: p })]);
        ui.into_messages().collect()
    };
    for m in msgs {
        s.update(m);
    }
    assert_eq!(s.hovered_help(), Some("Diplomacy"));
}

// ---- Level 3: Pixels (CPU tiny-skia golden snapshot hashes)

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
}

#[test]
fn pixels_idle_selected_and_topbar_states() {
    // 1. Idle HUD (no unit selection, resource bar, top bar, minimap)
    let idle = hud_idle();
    let hash_idle = {
        let mut ui = simulator(&idle);
        check(&mut ui, "hud_idle")
    };

    // 2. Unit selected with HP bar, secondary bar, stats, 3x3 command card, cancel mode, control groups
    let selected = hud_selected();
    let hash_selected = {
        let mut ui = simulator(&selected);
        check(&mut ui, "hud_unit_selected")
    };
    assert_ne!(hash_idle, hash_selected);

    // 3. Top-bar overlays (chat lines, win/lose pause banner, hovered tooltip)
    let mut host = FakeHudHost::base_game();
    host.visible.insert(CTL_WIN_LOSE);
    host.labels.insert(CTL_WIN_LOSE, "GAME PAUSED".into());
    host.visible.insert(CTL_CHAT_LINE_FIRST);
    host.labels.insert(CTL_CHAT_LINE_FIRST, "Player 1: Advancing to Bronze Age!".into());
    host.visible.insert(CTL_CHAT_LINE_FIRST + 1);
    host.labels.insert(CTL_CHAT_LINE_FIRST + 1, "Player 2: Send wood please.".into());
    let mut overlays = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));
    overlays.update(Message::Hover(Some("Diplomacy".into())));
    let hash_overlays = {
        let mut ui = simulator(&overlays);
        check(&mut ui, "hud_topbar_overlays")
    };
    assert_ne!(hash_idle, hash_overlays);
    assert_ne!(hash_selected, hash_overlays);
}
