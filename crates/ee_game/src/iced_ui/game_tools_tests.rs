//! Unit tests (Levels 1–3) for the iced Game Tools menu (form 9, `game_tools_menu`).

use super::*;
use crate::screens::menus::fake::Rec;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

fn sample_texts() -> Texts {
    Texts {
        title: "Game Tools".into(),
        labels: vec![
            "Civilization Builder".into(),
            "Scenario Editor".into(),
            "Campaign Editor".into(),
            "Return to Main Menu".into(),
        ],
        helps: vec![
            "Create or edit a custom civilization.".into(),
            "Design your own scenarios.".into(),
            "Assemble scenarios into campaigns.".into(),
            "Go back to the Main Menu.".into(),
        ],
    }
}

fn simulator(s: &GameTools) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: Logic

#[test]
fn update_press_emits_event_and_hover_tracks_help() {
    theme::load_test_fonts();
    let mut s = GameTools::new(Assets::synthetic(), sample_texts());
    assert_eq!(s.update(Message::Press(EE_SCREENS_EDITORS_CIV_BUILDER)), Some(EE_SCREENS_EDITORS_CIV_BUILDER));
    assert_eq!(s.update(Message::Press(EE_SCREENS_EDITORS_SCENARIO_EDITOR)), Some(EE_SCREENS_EDITORS_SCENARIO_EDITOR));
    assert_eq!(s.update(Message::Press(EE_SCREENS_EDITORS_CAMPAIGN_EDITOR)), Some(EE_SCREENS_EDITORS_CAMPAIGN_EDITOR));
    assert_eq!(s.update(Message::Press(EE_SCREENS_EDITORS_MAIN_MENU)), Some(EE_SCREENS_EDITORS_MAIN_MENU));

    assert_eq!(s.update(Message::Hover(1, true)), None);
    assert_eq!(s.help, Some(1));
    // Leaving a different button does not clear current help.
    assert_eq!(s.update(Message::Hover(2, false)), None);
    assert_eq!(s.help, Some(1));
    assert_eq!(s.update(Message::Hover(1, false)), None);
    assert_eq!(s.help, None);
}

#[test]
fn texts_read_asks_for_db_string_ids() {
    let mut host = Rec::default();
    let t = Texts::read(&mut host);
    assert_eq!(t.title, "S7108");
    assert_eq!(t.labels, vec!["S30617", "S30202", "S7046", "S7061"]);
    assert_eq!(t.helps, vec!["S8575", "S8573", "S8574", "S8576"]);
}

#[test]
fn button_events_match_toolkit_menu_control_events() {
    use crate::screens::menus::event_for_control;
    // Control event IDs from `dbuicontrolevents.csv` for `game_tools_menu`:
    // civ_builder (240), scenario_editor (187), campaign_editor (189), return_to_main (188).
    const TOOLKIT_EVENTS: [u32; 4] = [240, 187, 189, 188];
    for (b, id) in BUTTONS.iter().zip(TOOLKIT_EVENTS) {
        assert_eq!(b.event, event_for_control(id), "{}", b.key);
    }
}

// ---- Level 2: Interaction

#[test]
fn every_button_clicks_to_its_event_and_probe_matches_control_order() {
    theme::load_test_fonts();
    let s = GameTools::new(Assets::synthetic(), sample_texts());

    for (idx, b) in BUTTONS.iter().enumerate() {
        let mut ui = simulator(&s);
        ui.find("Game Tools").expect("title");
        ui.click(s.texts.labels[idx].as_str()).expect("button click");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::Press(b.event)), "button {} did not emit {:?}", b.key, b.event);
    }

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(keys, vec!["civ_builder", "scenario_editor", "campaign_editor", "return_to_main"]);
    for (i, p) in found.iter().enumerate() {
        assert_eq!(p.bounds, button_rect(i, SIZE));
    }
}

#[test]
fn hovering_button_displays_help_banner() {
    theme::load_test_fonts();
    let mut s = GameTools::new(Assets::synthetic(), sample_texts());
    s.update(Message::Hover(0, true));
    let mut ui = simulator(&s);
    ui.find("Create or edit a custom civilization.").expect("help banner");
}

// ---- Level 3: Pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_plain_and_hovered() {
    theme::load_test_fonts();
    let plain = {
        let s = GameTools::new(Assets::synthetic(), sample_texts());
        let mut ui = simulator(&s);
        check(&mut ui, "game_tools_plain")
    };
    let hovered = {
        let mut s = GameTools::new(Assets::synthetic(), sample_texts());
        s.update(Message::Hover(1, true));
        let mut ui = simulator(&s);
        check(&mut ui, "game_tools_hovered")
    };
    assert_ne!(plain, hovered);
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = GameTools::new(Assets::synthetic(), sample_texts());
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("game_tools", |size| s.view::<Cpu>(size));
}
