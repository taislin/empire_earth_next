//! The iced main menu: its logic, its texts, its layout, every button through iced's headless simulator on the CPU
//! renderer (synthetic pictures: the retail textures are not in git; the game's own fonts), what the fixture lists,
//! and its pixels against the golden hashes in `crates/ee_game/snapshots/` (written by the first run; a change is a
//! deliberate re-baseline: delete the file, run, say why in the commit).

use super::*;
use crate::screens::menus::event_for_control;
use iced_core::{Point, Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

/// The toolkit form's control event ids (`dbuicontrolevents.csv`), in the form's control order: the button each of
/// [`BUTTONS`] replaces.
const TOOLKIT_EVENTS: [u32; 5] = [28, 30, 186, 32, 31];
const LABELS: [&str; 5] = ["Single Player", "Multiplayer", "Game Tools", "Game Settings", "Exit Game"];
const SIZE: Size = Size::new(1024.0, 768.0);

fn texts() -> Texts {
    Texts {
        labels: LABELS.iter().map(|s| s.to_string()).collect(),
        helps: (0..5).map(|n| format!("Help {n}")).collect(),
        copyright: "(c) test".into(),
        version: "v-test".into(),
    }
}

fn menu() -> MainMenu {
    theme::load_test_fonts();
    MainMenu::new(Assets::synthetic(), texts())
}

fn simulator(menu: &MainMenu) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, menu.view::<Cpu>(SIZE))
}

// ---- logic

const HELP_DELAY_JUST_SHORT: std::time::Duration = std::time::Duration::from_millis(1999);

#[test]
fn a_press_is_its_screen_event() {
    let mut m = menu();
    for b in &BUTTONS {
        assert_eq!(m.update(Message::Press(b.event)), Some(b.event));
    }
    assert_eq!(m.help, None);
}

#[test]
fn hover_shows_the_buttons_help_until_it_leaves() {
    let mut m = menu();
    assert_eq!(m.update(Message::Hover(1, true)), None);
    assert_eq!(m.help, Some(1));
    // another button's leave (the pointer went from 2 to 1 in one move) keeps 1's help
    m.update(Message::Hover(2, false));
    assert_eq!(m.help, Some(1));
    m.update(Message::Hover(1, false));
    assert_eq!(m.help, None);
}

#[test]
fn new_texts_drop_the_help() {
    let mut m = menu();
    m.update(Message::Hover(3, true));
    m.set_texts(texts());
    assert_eq!(m.help, None);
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
    assert_eq!(t.labels, ["S30200", "S30201", "S7108", "S7060", "S30203"]);
    assert_eq!(t.helps, ["S8550", "S8551", "S8553", "S8552", "S8599"]);
    assert_eq!(t.copyright, "S7209");
    assert_eq!(t.version, "T1.0");
    assert!(host.calls.is_empty(), "reading the texts changes nothing: {:?}", host.calls);
}

#[test]
fn the_buttons_scale_with_the_menu() {
    let first = button_rect(&BUTTONS[0], SIZE);
    assert_eq!(first, Rectangle { x: 312.0, y: 225.0, width: 400.0, height: 84.0 });
    // a wide menu: the toolkit's fraction offsets stretch the buttons with the width
    let wide = button_rect(&BUTTONS[4], Size::new(1366.0, 768.0));
    assert!((wide.x - 312.0 * 1366.0 / 1024.0).abs() < 1e-3 && (wide.width - 400.0 * 1366.0 / 1024.0).abs() < 1e-3);
    assert_eq!((wide.y, wide.height), (637.0, 84.0));
    let small = button_rect(&BUTTONS[2], Size::new(800.0, 600.0));
    assert!((small.y - 431.0 * 600.0 / 768.0).abs() < 1e-3);
}

// ---- interaction

#[test]
fn every_button_clicks_to_its_event() {
    let m = menu();
    for (b, label) in BUTTONS.iter().zip(LABELS) {
        let mut ui = simulator(&m);
        ui.click(label).unwrap_or_else(|e| panic!("{label}: {e:?}"));
        let messages: Vec<Message> = ui.into_messages().collect();
        let presses: Vec<u32> =
            messages.iter().filter_map(|m| if let Message::Press(e) = m { Some(*e) } else { None }).collect();
        assert_eq!(presses, vec![b.event], "{label}: {messages:?}");
    }
}

#[test]
fn hovering_a_button_shows_its_help_line() {
    let mut m = menu();
    let centre = button_rect(&BUTTONS[1], SIZE).center();
    let messages: Vec<Message> = {
        let mut ui = simulator(&m);
        ui.point_at(centre);
        ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: centre })]);
        ui.into_messages().collect()
    };
    for message in messages {
        m.update(message);
    }
    // not before the pointer has rested the form's help delay (2 s, as the toolkit's form)
    m.set_pointer_rest(HELP_DELAY_JUST_SHORT);
    assert!(simulator(&m).find("Help 1").is_err(), "no help before the delay");
    m.set_pointer_rest(std::time::Duration::from_millis(2000));
    let mut ui = simulator(&m);
    ui.find("Help 1").expect("the multiplayer button's help line");
    assert!(ui.find("Help 0").is_err());
}

#[test]
fn the_fixture_lists_the_buttons_in_the_forms_control_order() {
    let m = menu();
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(m.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(keys, ["single_player", "multiplayer", "game_tools", "game_settings", "exit"]);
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
    let mut m = menu();
    let plain = {
        let mut ui = simulator(&m);
        check(&mut ui, "main_menu_plain")
    };
    let centre: Point = button_rect(&BUTTONS[0], SIZE).center();
    m.update(Message::Hover(0, true));
    m.set_pointer_rest(std::time::Duration::from_secs(5));
    let mut ui = simulator(&m);
    ui.point_at(centre);
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: centre })]);
    let hovered = check(&mut ui, "main_menu_hovered");
    assert_ne!(plain, hovered);
}

#[test]
fn single_player_keeps_its_focus_colour_while_another_button_is_hovered() {
    let mut m = menu();
    assert!(m.shows_focus(0));
    assert!(!(1..BUTTONS.len()).any(|n| m.shows_focus(n)));
    // Multiplayer hovered, its help up: Single Player still in its focus colour (the toolkit's form)
    m.update(Message::Hover(1, true));
    assert!(m.shows_focus(0));
    assert!(!m.shows_focus(1));
    // Single Player hovered: drawn hovered
    m.update(Message::Hover(1, false));
    m.update(Message::Hover(0, true));
    assert!(!m.shows_focus(0));
}

#[test]
fn pixels_another_button_hovered() {
    // Multiplayer hovered with its help line, Single Player in its focus colour
    let mut m = menu();
    let centre: Point = button_rect(&BUTTONS[1], SIZE).center();
    m.update(Message::Hover(1, true));
    m.set_pointer_rest(HELP_DELAY_JUST_SHORT + std::time::Duration::from_millis(1)); // its help line: the delay passed
    let mut ui = simulator(&m);
    ui.point_at(centre);
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: centre })]);
    check(&mut ui, "main_menu_multiplayer_hovered");
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let m = menu();
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("main_menu", |size| m.view::<Cpu>(size));
}

#[test]
fn the_help_waits_for_the_pointer_to_rest_the_forms_delay() {
    // the toolkit's form shows a control's help after mHelpTextTimeDelay at rest: 2 s for the main menu
    assert_eq!(HELP_DELAY, crate::iced_ui::theme::HelpDelay::ms(2000));
    assert_eq!(HELP_DELAY.shown(Some(1), std::time::Duration::from_millis(1999)), None);
    assert_eq!(HELP_DELAY.shown(Some(1), std::time::Duration::from_millis(2000)), Some(1));
    assert_eq!(HELP_DELAY.shown(None::<usize>, std::time::Duration::from_secs(9)), None);
    // hovered but not yet at rest long enough: the button lights, no banner
    let mut m = menu();
    m.update(Message::Hover(2, true));
    m.set_pointer_rest(std::time::Duration::from_millis(500));
    assert!(simulator(&m).find("Help 2").is_err());
    m.set_pointer_rest(std::time::Duration::from_millis(2500));
    simulator(&m).find("Help 2").expect("the banner after the delay");
}

#[test]
fn the_help_key_names_the_hovered_button() {
    // the runtime's help wait runs while this key stays the same (PointerRest)
    let mut m = menu();
    assert_eq!(m.help_key(), None);
    m.update(Message::Hover(2, true));
    assert_eq!(m.help_key(), Some(2));
    m.update(Message::Hover(3, true));
    assert_eq!(m.help_key(), Some(3));
    m.update(Message::Hover(3, false));
    assert_eq!(m.help_key(), None);
}
