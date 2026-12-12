//! Unit tests (Levels 1–3) for the iced in-game pause/options menu (form 28, `in_game_options_form`).

use super::*;
use iced_core::{Point, Rectangle, Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

const LABELS: [&str; 11] = [
    "Return to Game",
    "Resign",
    "Pause",
    "Restart Game",
    "Previous Messages",
    "Play Saved Game",
    "Play Scenario",
    "Save Game",
    "Game Briefing",
    "Game Settings",
    "Exit Empire Earth",
];

/// The game as the menu's open asks it, and the screen's model its toolkit ops write, as the formless host
/// (`screens::menus_ffi::Form::op` / `put`) writes the top screen's.
#[derive(Default)]
struct FakeOptionsHost {
    user_paused: bool,
    is_server: bool,
    multiplayer: bool,
    in_editor: bool,
    hide_resign: bool,
    model: Model,
}

impl FakeOptionsHost {
    /// The menu's open run, then its texts read from the model.
    fn opened(mut self) -> (Texts, Model) {
        let state = std::sync::Mutex::new(crate::screens::main_game_options::MainGameOptions::new());
        let open = crate::screens::main_game_options::EE_SCREENS_GO_OPEN;
        assert_eq!(crate::screens::main_game_options::dispatch(&mut self, &state, open), Some(0));
        let model = self.model.clone();
        (Texts::read(&mut self, &model), model)
    }
}

impl OptionsHost for FakeOptionsHost {
    fn call(&mut self, op: u32, a: u32, b: u32, c: u32) -> u32 {
        use crate::iced_ui::nav::HotKey;
        use crate::screens::main_game_options::*;
        let m = &mut self.model;
        match op {
            crate::screens::menus::EE_SCREENS_OP_SHOW => m.set_display_mode(a, b),
            crate::screens::settings_form::EE_SCREENS_OP_TRIGGER_HERE => {
                m.set_trigger(a, crate::iced_ui::nav::Trigger::of(b).expect("a trigger"), c)
            }
            EE_SCREENS_OP_GO_STRING_ID => m.set_string_id(a, b),
            EE_SCREENS_OP_GO_HOT_KEY => m.add_hot_key(HotKey { key: a, modifier: HotKey::NO_MODIFIER, event: b }),
            EE_SCREENS_OP_GO_REMOVE_HOT_KEYS => m.clear_hot_keys(),
            _ => {}
        }
        match op {
            EE_SCREENS_GAME_GO_USER_PAUSED => self.user_paused as u32,
            crate::screens::settings_form::EE_SCREENS_GAME_IS_SERVER => self.is_server as u32,
            crate::screens::save_load::EE_SCREENS_GAME_MULTIPLAYER_SESSION => self.multiplayer as u32,
            crate::screens::save_load::EE_SCREENS_GAME_IN_EDITOR => self.in_editor as u32,
            EE_SCREENS_GAME_GO_HIDE_RESIGN => self.hide_resign as u32,
            _ => 0,
        }
    }

    fn put_text(&mut self, which: u32, arg: u32, text: &[u8]) {
        if which == crate::screens::main_game_options::EE_SCREENS_TEXT_GO_BUTTON {
            self.model.set_label(arg, text);
        }
    }

    fn string(&mut self, id: u32) -> Vec<u8> {
        format!("S{id}").into_bytes()
    }
}

fn texts_sp() -> Texts {
    let mut visible = BUTTONS.map(|b| b.default_visible);
    visible[7] = true; // host/server in SP
    Texts {
        labels: LABELS.iter().map(|s| (*s).to_string()).collect(),
        helps: (0..11).map(|n| format!("Pause Help {n}")).collect(),
        visible,
        in_editor: false,
        user_paused: false,
    }
}

fn screen_sp() -> PauseMenu {
    theme::load_test_fonts();
    PauseMenu::new(Assets::synthetic(), texts_sp())
}

fn simulator(s: &PauseMenu) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: Logic

#[test]
fn press_emits_screen_event_and_hover_tracks_help() {
    let mut s = screen_sp();
    for b in &BUTTONS {
        assert_eq!(s.update(Message::Press(b.event)), Some(b.event));
    }
    assert_eq!(s.help, None);
    assert_eq!(s.update(Message::Hover(0, true)), None);
    assert_eq!(s.help, Some(0));
    s.update(Message::Hover(1, false));
    assert_eq!(s.help, Some(0));
    s.update(Message::Hover(0, false));
    assert_eq!(s.help, None);
}

#[test]
fn set_texts_clears_hover_and_updates_mode() {
    let mut s = screen_sp();
    s.update(Message::Hover(2, true));
    let mut t = texts_sp();
    t.in_editor = true;
    t.labels[10] = "Return to Editor".into();
    s.set_texts(t);
    assert_eq!(s.help, None);
    assert_eq!(s.event_for_button(10), EE_SCREENS_GO_RETURN_TO_EDITOR);
}

#[test]
fn texts_read_single_player_host() {
    let (t, model) = FakeOptionsHost { is_server: true, ..Default::default() }.opened();
    assert_eq!(
        model.hot_key(1, crate::iced_ui::nav::HotKey::NO_MODIFIER),
        Some(EE_SCREENS_GO_RETURN_TO_GAME),
        "Escape returns to the game"
    );
    assert_eq!(model.trigger(10, crate::iced_ui::nav::Trigger::ButtonUp), Some(EE_SCREENS_GO_EXIT));
    assert_eq!(
        model.trigger(7, crate::iced_ui::nav::Trigger::ButtonUp),
        Some(EE_SCREENS_GO_SAVE_GAME),
        "the host saves"
    );
    assert_eq!(t.labels[0], "S7129");
    assert_eq!(t.labels[2], "S7131");
    assert_eq!(t.labels[10], "S7134");
    assert_eq!(t.helps[10], "S8549");
    assert!(t.visible[0] && t.visible[1] && t.visible[2] && t.visible[3]);
    assert!(!t.visible[4] && !t.visible[8]);
    assert!(t.visible[5] && t.visible[6] && t.visible[7] && t.visible[9] && t.visible[10]);
}

#[test]
fn texts_read_paused_multiplayer_client_and_editor() {
    let (t, _) = FakeOptionsHost { user_paused: true, multiplayer: true, ..Default::default() }.opened();
    assert!(t.user_paused);
    assert_eq!(t.labels[2], "S30666"); // Unpause
    assert!(!t.visible[3] && !t.visible[5] && !t.visible[6]); // SP-only buttons hidden
    assert!(!t.visible[7]); // Save hidden for non-server

    let editor = FakeOptionsHost { is_server: true, in_editor: true, hide_resign: true, ..Default::default() };
    let (te, model) = editor.opened();
    assert_eq!(model.trigger(10, crate::iced_ui::nav::Trigger::ButtonUp), Some(EE_SCREENS_GO_RETURN_TO_EDITOR));
    assert!(te.in_editor);
    assert!(!te.visible[1]); // Resign hidden
    assert_eq!(te.labels[10], "S31257"); // Return to Editor
    assert_eq!(te.helps[10], "S10046");
}

#[test]
fn button_rects_scale_proportionally() {
    let r1 = button_rect(&BUTTONS[0], Size::new(800.0, 600.0));
    let r2 = button_rect(&BUTTONS[0], Size::new(1600.0, 1200.0));
    assert!((r2.x - r1.x * 2.0).abs() <= 2.0);
    assert!((r2.y - r1.y * 2.0).abs() <= 2.0);
    assert!((r2.width - r1.width * 2.0).abs() <= 2.0);
    assert!((r2.height - r1.height * 2.0).abs() <= 2.0);
    assert_eq!(button_rect(&BUTTONS[10], SIZE), Rectangle { x: 384.0, y: 78.0, width: 256.0, height: 36.0 });
}

// ---- Level 2: Interaction

#[test]
fn every_visible_button_clicks_to_its_event() {
    let s = screen_sp();
    for (n, b) in BUTTONS.iter().enumerate() {
        if !s.texts.visible[n] {
            continue;
        }
        let label = LABELS[n];
        let mut ui = simulator(&s);
        ui.click(label).unwrap_or_else(|e| panic!("{label}: {e:?}"));
        let presses: Vec<u32> =
            ui.into_messages().filter_map(|m| if let Message::Press(e) = m { Some(e) } else { None }).collect();
        assert_eq!(presses, vec![b.event], "{label}");
    }
}

#[test]
fn editor_mode_exit_button_clicks_return_to_editor() {
    let mut t = texts_sp();
    t.in_editor = true;
    t.labels[10] = "Return to Editor".into();
    theme::load_test_fonts();
    let s = PauseMenu::new(Assets::synthetic(), t);
    let mut ui = simulator(&s);
    ui.click("Return to Editor").expect("Return to Editor button");
    let presses: Vec<u32> =
        ui.into_messages().filter_map(|m| if let Message::Press(e) = m { Some(e) } else { None }).collect();
    assert_eq!(presses, vec![EE_SCREENS_GO_RETURN_TO_EDITOR]);
}

#[test]
fn hovering_button_shows_tooltip() {
    let mut s = screen_sp();
    let centre = button_rect(&BUTTONS[0], SIZE).center();
    let messages: Vec<Message> = {
        let mut ui = simulator(&s);
        ui.point_at(centre);
        ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: centre })]);
        ui.into_messages().collect()
    };
    for msg in messages {
        s.update(msg);
    }
    let mut ui = simulator(&s);
    ui.find("Pause Help 0").expect("tooltip for Return to Game");
    assert!(ui.find("Pause Help 1").is_err());
}

#[test]
fn fixture_probe_lists_visible_buttons_in_control_order() {
    let s = screen_sp();
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(
        keys,
        [
            "return_to_game",
            "resign",
            "pause_unpause",
            "restart_game",
            "play_saved_game",
            "play_scenario",
            "save_game",
            "game_settings",
            "exit_game",
        ]
    );
    let visible_defs: Vec<&ButtonDef> =
        BUTTONS.iter().enumerate().filter(|(n, _)| s.texts.visible[*n]).map(|(_, b)| b).collect();
    for (p, b) in found.iter().zip(visible_defs) {
        assert_eq!(p.bounds, button_rect(b, SIZE), "{}", p.key);
    }
}

// ---- Level 3: Pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_plain_hovered_and_multiplayer() {
    let mut s = screen_sp();
    let plain = {
        let mut ui = simulator(&s);
        check(&mut ui, "pause_menu_plain")
    };

    let centre: Point = button_rect(&BUTTONS[0], SIZE).center();
    s.update(Message::Hover(0, true));
    let hovered = {
        let mut ui = simulator(&s);
        ui.point_at(centre);
        ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: centre })]);
        check(&mut ui, "pause_menu_hovered")
    };
    assert_ne!(plain, hovered);

    let mut t_mp = texts_sp();
    t_mp.visible[3] = false;
    t_mp.visible[5] = false;
    t_mp.visible[6] = false;
    t_mp.visible[7] = false;
    let s_mp = PauseMenu::new(Assets::synthetic(), t_mp);
    let mp = {
        let mut ui = simulator(&s_mp);
        check(&mut ui, "pause_menu_multiplayer")
    };
    assert_ne!(plain, mp);
}

#[test]
fn every_button_event_is_a_valid_toolkit_options_event() {
    use crate::screens::main_game_options::is_options_event;
    let s = screen_sp();
    for (i, button) in BUTTONS.iter().enumerate() {
        let ev = s.event_for_button(i);
        assert!(is_options_event(ev), "button {i} ({}): {ev:#x}", button.key);
    }
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = screen_sp();
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("pause_menu", |size| s.view::<Cpu>(size));
}
