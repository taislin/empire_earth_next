//! The iced single player menu: its logic, its texts, its layout, every button through iced's headless simulator
//! on the CPU renderer (synthetic pictures; the game's own fonts), what the fixture lists, and its pixels against
//! the golden hashes in `crates/ee_game/snapshots/`.

use super::*;
use crate::screens::menus::event_for_control;
use iced_core::{Point, Rectangle, Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

/// The toolkit form's control event ids (`dbuicontrolevents.csv`), in the form's control order (controls 1..=6).
const TOOLKIT_EVENTS: [u32; 6] = [40, 35, 36, 38, 93, 39];
const LABELS: [&str; 6] =
    ["Random Map", "Play Campaign", "Play Scenario", "Load Saved Game", "Learning Campaign", "Main Menu"];
const SIZE: Size = Size::new(1024.0, 768.0);

fn texts() -> Texts {
    Texts {
        title: "Single Player".into(),
        labels: LABELS.iter().map(|s| s.to_string()).collect(),
        helps: (0..6).map(|n| format!("SP Help {n}")).collect(),
        player_name_label: "Player Name".into(),
        player_name: "Unknown".into(),
    }
}

fn screen() -> SinglePlayer {
    theme::load_test_fonts();
    SinglePlayer::new(Assets::synthetic(), texts())
}

fn simulator(s: &SinglePlayer) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- logic

#[test]
fn a_press_is_its_screen_event() {
    let mut s = screen();
    for b in &BUTTONS {
        assert_eq!(s.update(Message::Press(b.event)), Some(Action::Event(b.event)));
    }
    assert_eq!(s.help, None);
}

#[test]
fn hover_shows_the_buttons_help_until_it_leaves() {
    let mut s = screen();
    assert_eq!(s.update(Message::Hover(2, true)), None);
    assert_eq!(s.help, Some(2));
    // another button's leave keeps 2's help
    s.update(Message::Hover(3, false));
    assert_eq!(s.help, Some(2));
    s.update(Message::Hover(2, false));
    assert_eq!(s.help, None);
}

#[test]
fn player_name_change_updates_state_and_emits_set_edit_text() {
    let mut s = screen();
    assert_eq!(s.player_name, "Unknown");
    assert_eq!(
        s.update(Message::PlayerNameChanged("Caesar".into())),
        Some(Action::SetEditText { control: PLAYER_NAME_CONTROL, text: "Caesar".into() })
    );
    assert_eq!(s.player_name, "Caesar");
}

#[test]
fn new_texts_drop_the_help_and_refresh_player_name() {
    let mut s = screen();
    s.update(Message::Hover(4, true));
    s.update(Message::PlayerNameChanged("Edited".into()));
    let mut fresh = texts();
    fresh.player_name = "Restored".into();
    s.set_texts(fresh);
    assert_eq!(s.help, None);
    assert_eq!(s.player_name, "Restored");
}

#[test]
fn the_buttons_send_the_toolkit_forms_events() {
    for (b, id) in BUTTONS.iter().zip(TOOLKIT_EVENTS) {
        assert_eq!(b.event, event_for_control(id), "{}", b.key);
    }
}

#[test]
fn texts_come_from_the_host_in_the_games_language() {
    let mut host = crate::screens::menus::fake::Rec::default();
    let t = Texts::read(&mut host);
    assert_eq!(t.title, "S7055");
    assert_eq!(t.labels, ["S7058", "S7056", "S7082", "S7059", "S7062", "S7061"]);
    assert_eq!(t.helps, ["S8583", "S8584", "S8586", "S8585", "S8587", "S8576"]);
    assert_eq!(t.player_name_label, "S30216");
    assert_eq!(t.player_name, "T2.0");
    assert!(host.calls.is_empty(), "reading the texts changes nothing: {:?}", host.calls);
}

#[test]
fn the_buttons_scale_with_the_screen() {
    assert_eq!(button_rect(&BUTTONS[0], SIZE), Rectangle { x: 550.0, y: 102.0, width: 400.0, height: 84.0 });
    let wide = button_rect(&BUTTONS[5], Size::new(1366.0, 768.0));
    assert!((wide.x - 550.0 * 1366.0 / 1024.0).abs() < 1e-3 && (wide.width - 400.0 * 1366.0 / 1024.0).abs() < 1e-3);
    assert_eq!((wide.y, wide.height), (617.0, 84.0));
    let small = button_rect(&BUTTONS[3], Size::new(800.0, 600.0));
    assert!((small.y - 411.0 * 600.0 / 768.0).abs() < 1e-3);
}

// ---- interaction

#[test]
fn every_button_clicks_to_its_event() {
    let s = screen();
    for (b, label) in BUTTONS.iter().zip(LABELS) {
        let mut ui = simulator(&s);
        ui.click(label).unwrap_or_else(|e| panic!("{label}: {e:?}"));
        let messages: Vec<Message> = ui.into_messages().collect();
        let presses: Vec<u32> =
            messages.iter().filter_map(|m| if let Message::Press(e) = m { Some(*e) } else { None }).collect();
        assert_eq!(presses, vec![b.event], "{label}: {messages:?}");
    }
}

#[test]
fn hovering_a_button_shows_its_help_line() {
    let mut s = screen();
    let centre = button_rect(&BUTTONS[0], SIZE).center();
    let messages: Vec<Message> = {
        let mut ui = simulator(&s);
        ui.point_at(centre);
        ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: centre })]);
        ui.into_messages().collect()
    };
    for message in messages {
        s.update(message);
    }
    // not before the pointer has rested the form's help delay (1.6 s)
    assert!(simulator(&s).find("SP Help 0").is_err(), "no help before the delay");
    s.set_pointer_rest(std::time::Duration::from_millis(1600));
    let mut ui = simulator(&s);
    ui.find("SP Help 0").expect("the random map button's help line");
    assert!(ui.find("SP Help 1").is_err());
}

#[test]
fn the_fixture_lists_the_buttons_in_the_forms_control_order() {
    let s = screen();
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(keys, ["random_map", "campaign", "scenario", "load_game", "learning", "back"]);
    for (p, b) in found.iter().zip(&BUTTONS) {
        assert_eq!(p.bounds, button_rect(b, SIZE), "{}", p.key);
    }
    assert_eq!(found.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), LABELS);
}

// ---- pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_plain_and_hovered() {
    let mut s = screen();
    let plain = {
        let mut ui = simulator(&s);
        check(&mut ui, "single_player_plain")
    };
    let centre: Point = button_rect(&BUTTONS[0], SIZE).center();
    s.update(Message::Hover(0, true));
    s.set_pointer_rest(std::time::Duration::from_secs(5));
    let mut ui = simulator(&s);
    ui.point_at(centre);
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: centre })]);
    let hovered = check(&mut ui, "single_player_hovered");
    assert_ne!(plain, hovered);
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = screen();
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("single_player", |size| s.view::<Cpu>(size));
}
