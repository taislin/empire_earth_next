//! The iced Campaign Picker (form 8, `play_campaign_form`): logic, host texts, layout scaling, headless simulator
//! interaction on the CPU renderer, fixture probe order, and pixel snapshots in `crates/ee_game/snapshots/`.

use super::*;
use crate::screens::menus::event_for_control;
use iced_core::{Point, Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

/// The toolkit form's control event ids (`dbuicontrolevents.csv`), in toolkit control order (indices 3, 4, 5, 7, 8, 9).
const TOOLKIT_EVENTS: [u32; 6] = [86, 87, 88, 92, 90, 85];
const LABELS: [&str; 6] =
    ["Roman Campaign", "Pacific Campaign", "Asian Campaign", "Custom Campaign", "Load Saved Game", "Back"];
const SIZE: Size = Size::new(1024.0, 768.0);

fn texts() -> Texts {
    Texts {
        title: "Play Campaign".into(),
        description_header: "Campaign Description".into(),
        labels: LABELS.iter().map(|s| s.to_string()).collect(),
        descriptions: [
            "Lead the legions of Rome across the ancient world.".into(),
            "Command the Allied forces in the Pacific theater.".into(),
            "Guide the Asian dynasty into the Space Age.".into(),
        ],
    }
}

fn screen() -> CampaignPicker {
    theme::load_test_fonts();
    CampaignPicker::new(Assets::synthetic(), texts())
}

fn simulator(s: &CampaignPicker) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: logic

#[test]
fn a_press_is_its_screen_event() {
    let mut s = screen();
    for b in &BUTTONS {
        assert_eq!(s.update(Message::Press(b.event)), Some(b.event));
    }
    assert_eq!(s.hovered_campaign, None);
}

#[test]
fn hover_shows_description_only_for_built_in_campaigns() {
    let mut s = screen();
    assert_eq!(s.current_description(), "");
    assert_eq!(s.update(Message::Hover(1, true)), None);
    assert_eq!(s.hovered_campaign, Some(1));
    assert_eq!(s.current_description(), "Command the Allied forces in the Pacific theater.");
    // Leaving a different button keeps 1's description
    s.update(Message::Hover(2, false));
    assert_eq!(s.hovered_campaign, Some(1));
    // Hovering a non-campaign button (Custom Campaign / Load / Back) clears description
    s.update(Message::Hover(3, true));
    assert_eq!(s.hovered_campaign, None);
    assert_eq!(s.current_description(), "");
    // Hovering campaign 0 then leaving clears it
    s.update(Message::Hover(0, true));
    assert_eq!(s.hovered_campaign, Some(0));
    s.update(Message::Hover(0, false));
    assert_eq!(s.hovered_campaign, None);
}

#[test]
fn new_texts_drop_hovered_campaign() {
    let mut s = screen();
    s.update(Message::Hover(2, true));
    assert_eq!(s.hovered_campaign, Some(2));
    s.set_texts(texts());
    assert_eq!(s.hovered_campaign, None);
    assert_eq!(s.current_description(), "");
}

#[test]
fn the_buttons_send_the_toolkit_forms_events() {
    for (b, id) in BUTTONS.iter().zip(TOOLKIT_EVENTS) {
        assert_eq!(b.event, event_for_control(id), "{}", b.key);
    }
}

#[test]
fn texts_come_from_the_host_in_the_games_language() {
    // the descriptions as the screen's open loaded them (the Pacific campaign's file does not load)
    let mut host = crate::screens::menus::fake::Rec::default();
    let menus = std::sync::Mutex::default();
    crate::screens::menus::dispatch(&mut host, &menus, crate::screens::menus::EE_SCREENS_PC_OPEN);
    host.calls.clear();
    let t = Texts::read(&mut host, &menus.lock().unwrap());
    assert_eq!(t.title, "S7056");
    assert_eq!(t.description_header, "S7088");
    assert_eq!(t.labels, ["S7177", "S7178", "S7179", "S7071", "S7059", "S7063"]);
    assert_eq!(t.descriptions, ["DT8.0", "S7124", "DT8.2"]);
    assert!(host.calls.is_empty(), "reading the texts changes nothing: {:?}", host.calls);
}

#[test]
fn the_buttons_scale_with_the_screen() {
    let r_full = button_rect(&BUTTONS[0], SIZE);
    assert_eq!(r_full, Rectangle { x: 550.0, y: 102.0, width: 400.0, height: 84.0 });
    let r_small = button_rect(&BUTTONS[5], Size::new(800.0, 600.0));
    assert_eq!(r_small.x, (0.53763443 * 799.0_f32).round());
    assert_eq!(r_small.y, (0.88265973 * 599.0_f32).round());
}

// ---- Level 2: interaction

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
fn hovering_a_campaign_button_shows_its_description() {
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
    let mut ui = simulator(&s);
    ui.find("Lead the legions of Rome across the ancient world.").expect("campaign 1 description");
    assert!(ui.find("Command the Allied forces in the Pacific theater.").is_err());
}

#[test]
fn the_fixture_lists_the_buttons_in_the_forms_control_order() {
    let s = screen();
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(keys, ["campaign_1", "campaign_2", "campaign_3", "custom_campaign", "load_game", "back"]);
    for (p, b) in found.iter().zip(&BUTTONS) {
        let expected = button_rect(b, SIZE);
        assert!((p.bounds.x - expected.x).abs() < 1e-3 && (p.bounds.y - expected.y).abs() < 1e-3, "{}", p.key);
    }
    assert_eq!(found.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), LABELS);
}

// ---- Level 3: pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_plain_and_hovered() {
    let mut s = screen();
    let plain = {
        let mut ui = simulator(&s);
        check(&mut ui, "campaign_plain")
    };
    let centre: Point = button_rect(&BUTTONS[0], SIZE).center();
    s.update(Message::Hover(0, true));
    let mut ui = simulator(&s);
    ui.point_at(centre);
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: centre })]);
    let hovered = check(&mut ui, "campaign_hovered");
    assert_ne!(plain, hovered);
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = screen();
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("campaign", |size| s.view::<Cpu>(size));
}
