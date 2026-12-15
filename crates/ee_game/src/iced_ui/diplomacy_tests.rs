//! Unit tests (Levels 1–3) for the iced Diplomacy & Tribute dialog (form 27, `diplomacy_screen`).

use super::*;
use crate::screens::diplomacy::{is_diplomacy_event, EeScreensDiplomacyPlayer};
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;
use std::collections::BTreeMap;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

struct FakeDiplomacyHost {
    current: u32,
    teams_locked: bool,
    players: Vec<Option<EeScreensDiplomacyPlayer>>,
    names: Vec<String>,
    civs: Vec<String>,
    checkboxes: BTreeMap<u32, bool>,
    tribute_buttons: BTreeMap<u32, u32>,
    label_numbers: BTreeMap<u32, i32>,
}

impl DiplomacyHost for FakeDiplomacyHost {
    fn call(&mut self, op: u32, a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
        match op {
            EE_SCREENS_GAME_DS_CURRENT => self.current,
            EE_SCREENS_GAME_DS_PLAYERS => self.players.len() as u32,
            EE_SCREENS_GAME_DS_TEAMS_LOCKED => self.teams_locked as u32,
            EE_SCREENS_OP_CHECKBOX => self.checkboxes.get(&a).copied().unwrap_or(false) as u32,
            _ => 0,
        }
    }

    fn player(&mut self, index: u32) -> Option<EeScreensDiplomacyPlayer> {
        self.players.get(index as usize).copied().flatten()
    }

    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        match which {
            EE_SCREENS_TEXT_DS_NAME => self.names.get(arg as usize).map_or(Vec::new(), |s| s.as_bytes().to_vec()),
            EE_SCREENS_TEXT_DS_CIVILIZATION => {
                self.civs.get(arg as usize).map_or(Vec::new(), |s| s.as_bytes().to_vec())
            }
            _ => Vec::new(),
        }
    }

    fn set_label(&mut self, _control: u32, _text: &[u8]) {}
    fn label_number(&mut self, a: u32) -> i32 {
        self.label_numbers.get(&a).copied().unwrap_or_default()
    }
    fn tribute(&mut self, a: u32) -> i32 {
        self.tribute_buttons.get(&a).copied().unwrap_or_default() as i32
    }
    fn set_tribute(&mut self, a: u32, amount: i32) {
        self.tribute_buttons.insert(a, amount as u32);
    }

    fn string(&mut self, id: u32) -> Vec<u8> {
        format!("S{id}").into_bytes()
    }

    fn pay_tribute(&mut self, _to: u32, _amounts: [u32; 5]) {}
}

fn sample_snapshot(teams_locked: bool) -> Snapshot {
    Snapshot {
        title: "Diplomacy".into(),
        chat_header: "Chat".into(),
        player_header: "Player".into(),
        civ_header: "Civilization".into(),
        stance_header: "Stance".into(),
        ally_header: "Ally".into(),
        ok_label: "OK".into(),
        clear_label: "Clear Tributes".into(),
        cancel_label: "Cancel".into(),
        friendly_label: "Friendly".into(),
        hostile_label: "Hostile".into(),
        local_name: "Caesar".into(),
        local_civ: "Roman Empire".into(),
        local_resources: [1200, 850, 400, 600, 300],
        teams_locked,
        rows: vec![
            OpponentRow {
                row_index: 0,
                row_control: 19,
                player_id: 2,
                name: "Alexander".into(),
                civilization: "Ancient Greece".into(),
                human: true,
                their_stance_friendly: true,
                allied: true,
                custom_chat: true,
                tributes: [100, 0, 0, 200, 0],
            },
            OpponentRow {
                row_index: 1,
                row_control: 30,
                player_id: 3,
                name: "Napoleon".into(),
                civilization: "France".into(),
                human: false,
                their_stance_friendly: false,
                allied: false,
                custom_chat: false,
                tributes: [0, 0, 0, 0, 0],
            },
        ],
    }
}

fn simulator(d: &DiplomacyDialog) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, d.view::<Cpu>(SIZE))
}

// ---- Level 1: Logic

#[test]
fn snapshot_read_skips_local_and_defeated_players() {
    let mut local = EeScreensDiplomacyPlayer {
        player_id: 1,
        human: true,
        slot: 0,
        resources: [500, 400, 300, 200, 100],
        ..Default::default()
    };
    local.enemies[2] = 0; // allied with player 2
    let mut opp2 = EeScreensDiplomacyPlayer { player_id: 2, human: false, slot: 1, ..Default::default() };
    opp2.enemies[1] = 0; // friendly to local
    let defeated =
        EeScreensDiplomacyPlayer { player_id: 3, game_result: 2, human: false, slot: 2, ..Default::default() };

    let mut host = FakeDiplomacyHost {
        current: 1,
        teams_locked: false,
        players: vec![None, Some(local), Some(opp2), Some(defeated)],
        names: vec!["".into(), "Caesar".into(), "Alexander".into(), "Hannibal".into()],
        civs: vec!["".into(), "Rome".into(), "Greece".into(), "Carthage".into()],
        checkboxes: BTreeMap::from([(20, true), (24, true)]),
        tribute_buttons: BTreeMap::from([(25, 100), (28, 300)]),
        label_numbers: BTreeMap::from([(14, 400), (15, 400), (16, 300), (17, 200), (18, 100)]),
    };

    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.title, "S11003");
    assert_eq!(snap.local_name, "Caesar");
    assert_eq!(snap.local_civ, "Rome");
    assert_eq!(snap.local_resources, [400, 400, 300, 200, 100]);
    assert_eq!(snap.rows.len(), 1);
    let r = &snap.rows[0];
    assert_eq!(r.player_id, 2);
    assert_eq!(r.row_control, 19);
    assert!(r.their_stance_friendly);
    assert!(r.allied);
    assert!(r.custom_chat);
    assert_eq!(r.tributes, [100, 0, 0, 300, 0]);
}

#[test]
fn update_actions_dispatch_valid_diplomacy_events() {
    theme::load_test_fonts();
    let mut d = DiplomacyDialog::new(Assets::synthetic(), sample_snapshot(false));

    let chat_act = d.update(Message::ToggleChat(1, true)).unwrap();
    assert_eq!(chat_act, Action::ToggleCheckbox { control: 31, checked: true });
    assert!(is_diplomacy_event(crate::screens::diplomacy::EE_SCREENS_DS_CUSTOM_CHAT));

    let ally_act = d.update(Message::ToggleAlly(1, true)).unwrap();
    assert_eq!(ally_act, Action::ToggleCheckbox { control: 35, checked: true });

    let raise_act = d.update(Message::RaiseTribute { row: 0, resource: 3 }).unwrap();
    assert_eq!(raise_act, Action::TributeClick { control: 28, event: EE_SCREENS_DS_TRIBUTE_RAISE });

    let lower_act = d.update(Message::LowerTribute { row: 0, resource: 3 }).unwrap();
    assert_eq!(lower_act, Action::TributeClick { control: 28, event: EE_SCREENS_DS_TRIBUTE_LOWER });

    assert_eq!(d.update(Message::ClearTributes), Some(Action::Event(EE_SCREENS_DS_CLEAR)));
    assert_eq!(d.snapshot().rows[0].tributes, [0; 5]);
    assert_eq!(d.update(Message::Ok), Some(Action::Event(EE_SCREENS_DS_OK)));
    assert_eq!(d.update(Message::Cancel), Some(Action::Event(EE_SCREENS_DS_CANCEL)));
}

#[test]
fn locked_teams_blocks_ally_toggle() {
    theme::load_test_fonts();
    let mut d = DiplomacyDialog::new(Assets::synthetic(), sample_snapshot(true));
    assert_eq!(d.update(Message::ToggleAlly(0, false)), None);
    assert!(d.snapshot().rows[0].allied);
}

// ---- Level 2: Interaction

#[test]
fn footer_and_tribute_buttons_click_and_probe_lists_controls() {
    theme::load_test_fonts();
    let d = DiplomacyDialog::new(Assets::synthetic(), sample_snapshot(false));

    let mut ui = simulator(&d);
    ui.find("Diplomacy").expect("title");
    ui.find("Caesar").expect("local player");
    ui.find("Alexander").expect("opponent 1");
    ui.find("Napoleon").expect("opponent 2");
    ui.click("OK").expect("OK button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::Ok]);

    let mut ui = simulator(&d);
    ui.click("Clear Tributes").expect("Clear Tributes button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::ClearTributes]);

    let mut ui = simulator(&d);
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::Cancel]);

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(d.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(
        keys,
        vec![
            "chat_0",
            "ally_0",
            "tribute_0_0",
            "tribute_0_1",
            "tribute_0_2",
            "tribute_0_3",
            "tribute_0_4",
            "chat_1",
            "ally_1",
            "tribute_1_0",
            "tribute_1_1",
            "tribute_1_2",
            "tribute_1_3",
            "tribute_1_4",
            "ok",
            "clear_tributes",
            "cancel",
        ]
    );
    let n = found.len();
    assert_eq!(found[n - 3].bounds, ok_button_rect(SIZE));
    assert_eq!(found[n - 2].bounds, clear_button_rect(SIZE));
    assert_eq!(found[n - 1].bounds, cancel_button_rect(SIZE));
}

// ---- Level 3: Pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_active_and_cleared_tributes() {
    theme::load_test_fonts();
    let active = {
        let d = DiplomacyDialog::new(Assets::synthetic(), sample_snapshot(false));
        let mut ui = simulator(&d);
        check(&mut ui, "diplomacy_active")
    };
    let cleared = {
        let mut d = DiplomacyDialog::new(Assets::synthetic(), sample_snapshot(false));
        d.update(Message::ClearTributes);
        let mut ui = simulator(&d);
        check(&mut ui, "diplomacy_cleared")
    };
    assert_ne!(active, cleared);
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let d = DiplomacyDialog::new(Assets::synthetic(), sample_snapshot(false));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("diplomacy", |size| d.view::<Cpu>(size));
}

#[test]
fn covered_diplomacy_keeps_its_own_ledger_and_checks() {
    use crate::iced_ui::{nav::Nav, ScreenId};
    let mut nav = Nav::default();
    nav.push(ScreenId::Diplomacy, &[]);
    let dialog = nav.model_mut().unwrap();
    dialog.set_tribute(25, 100);
    dialog.set_checked(20, true);
    nav.push(ScreenId::PauseMenu, &[]);
    nav.model_mut().unwrap().set_tribute(25, 300);
    let dialog = model(&mut nav).unwrap();
    assert_eq!(dialog.tribute(25), 100);
    assert!(dialog.checked(20));
    dialog.set_tribute(25, 0);
    assert_eq!(nav.model_mut().unwrap().tribute(25), 300);
}

/// The game's players and diplomacy model, including its typed tribute ledger.
struct ModelDiplomacyHost {
    players: Vec<Option<EeScreensDiplomacyPlayer>>,
    model: crate::iced_ui::nav::Model,
    fired: Vec<u32>,
    resources_posted: Vec<(u32, u32, u32, u32)>,
}

impl DiplomacyHost for ModelDiplomacyHost {
    fn call(&mut self, op: u32, a: u32, b: u32, c: u32, d: u32) -> u32 {
        use crate::iced_ui::nav::Trigger;
        use crate::screens::diplomacy::*;
        use crate::screens::settings_form::*;
        let m = &mut self.model;
        match op {
            EE_SCREENS_GAME_DS_CURRENT | crate::screens::main_game::EE_SCREENS_GAME_MG_HAS_PLAYER => return 1,
            EE_SCREENS_GAME_DS_PLAYERS => return self.players.len() as u32,
            EE_SCREENS_OP_SET_CHECKBOX => self.fired.extend(m.set_checked(a, b != 0)),
            EE_SCREENS_OP_CHECKBOX => return m.checked(a) as u32,
            crate::screens::menus::EE_SCREENS_OP_ENTITY_INDEX => return m.entity(),
            EE_SCREENS_OP_TRIGGER_HERE => m.set_trigger(a, Trigger::of(b).expect("a trigger"), c),
            EE_SCREENS_GAME_DS_RESOURCES => self.resources_posted.push((a, b, c, d)),
            _ => {}
        }
        0
    }

    fn player(&mut self, index: u32) -> Option<EeScreensDiplomacyPlayer> {
        self.players.get(index as usize).copied().flatten()
    }

    fn text(&mut self, _which: u32, arg: u32) -> Vec<u8> {
        format!("P{arg}").into_bytes()
    }

    fn set_label(&mut self, control: u32, text: &[u8]) {
        self.model.set_label(control, text);
    }
    fn label_number(&mut self, control: u32) -> i32 {
        crate::campaign::atoi(&self.model.label(control))
    }
    fn tribute(&mut self, control: u32) -> i32 {
        self.model.tribute(control)
    }
    fn set_tribute(&mut self, control: u32, amount: i32) {
        self.model.set_tribute(control, amount);
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        format!("S{id}").into_bytes()
    }

    fn pay_tribute(&mut self, _to: u32, _amounts: [u32; 5]) {}
}

#[test]
fn the_pending_tributes_are_the_models_numbers() {
    use crate::screens::diplomacy::*;
    let mut local = EeScreensDiplomacyPlayer { player_id: 1, human: true, slot: 0, ..Default::default() };
    local.resources = [1000, 1000, 1000, 1000, 1000];
    local.enemies[2] = 1;
    let other = EeScreensDiplomacyPlayer { player_id: 2, human: false, slot: 1, ..Default::default() };
    let mut host = ModelDiplomacyHost {
        players: vec![None, Some(local), Some(other)],
        model: Default::default(),
        fired: Vec::new(),
        resources_posted: Vec::new(),
    };
    assert_eq!(dispatch(&mut host, EE_SCREENS_DS_OPEN), Some(0));
    // the row's tribute buttons at 0, its events hung; the player's food on label 14
    assert_eq!(host.model.tribute(25), 0);
    assert_eq!(host.model.label(14), b"1000");
    assert_eq!(host.model.trigger(25, crate::iced_ui::nav::Trigger::ButtonUp), Some(EE_SCREENS_DS_TRIBUTE_RAISE));
    // a raise of the row's food: the button the event's entity, its tribute 100 on the model, the food shown less
    host.model.set_entity(25);
    dispatch(&mut host, EE_SCREENS_DS_TRIBUTE_RAISE);
    assert_eq!(host.model.tribute(25), 100);
    assert!(crate::campaign::atoi(&host.model.label(14)) < 1000);
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.rows[0].tributes, [100, 0, 0, 0, 0]);
    // Clear: the tributes given back, every button at 0
    dispatch(&mut host, EE_SCREENS_DS_CLEAR);
    assert_eq!(host.model.tribute(25), 0);
    assert_eq!(Snapshot::read(&mut host).rows[0].tributes, [0; 5]);
    // the allied box set by a click fires the event its open hung on the check
    host.call(crate::screens::settings_form::EE_SCREENS_OP_SET_CHECKBOX, 24, 1, 0, 0);
    assert!(host.model.checked(24));
    assert_eq!(host.fired, vec![EE_SCREENS_DS_ALLIED]);
}
