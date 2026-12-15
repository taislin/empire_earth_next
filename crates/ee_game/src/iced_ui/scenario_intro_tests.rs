//! Unit tests (Levels 1–3) for the iced Scenario Intro / Briefing / Hints dialog (form 19).

use super::*;
use crate::screens::scenario_screens::scenario_intro_event_for;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

struct FakeScenarioHost {
    briefing: String,
    history: String,
    hints: String,
    has_map: bool,
    has_sound: bool,
    in_game: bool,
}

impl ScenarioHost for FakeScenarioHost {
    fn call(&mut self, _form: u32, op: u32, _a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
        match op {
            EE_SCREENS_GAME_SI_OPEN_MAP => self.has_map as u32,
            EE_SCREENS_GAME_SI_OPEN_SOUND => self.has_sound as u32,
            EE_SCREENS_GAME_SI_FLAGS if self.in_game => EE_SCREENS_SI_FLAG_IN_GAME,
            _ => 0,
        }
    }

    fn text(&mut self, _form: u32, which: u32, _arg: u32) -> Vec<u8> {
        match which {
            EE_SCREENS_TEXT_SI_BRIEFING => self.briefing.as_bytes().to_vec(),
            EE_SCREENS_TEXT_SI_HISTORY => self.history.as_bytes().to_vec(),
            EE_SCREENS_TEXT_SI_HINTS => self.hints.as_bytes().to_vec(),
            _ => Vec::new(),
        }
    }

    fn put_text(&mut self, _form: u32, _which: u32, _arg: u32, _text: &[u8]) -> u32 {
        0
    }

    fn string(&mut self, id: u32) -> Vec<u8> {
        format!("S{id}").into_bytes()
    }

    fn combo_selection(&mut self, _form: u32, _control: u32) -> u32 {
        0
    }
}

fn sample_snapshot(in_game: bool) -> Snapshot {
    Snapshot {
        button_labels: vec![
            "Map".into(),
            "Briefing".into(),
            "History".into(),
            "Hints".into(),
            "Audio".into(),
            "Start".into(),
            "Back".into(),
        ],
        no_description: "No description available.".into(),
        briefing: "Primary Objective: Conquer the fortress before dusk.".into(),
        history: "In 331 BC, Alexander marched east.".into(),
        hints: "Scout the northern pass early and secure iron deposits.".into(),
        has_map: true,
        has_sound: true,
        in_game,
        backdrop: None,
    }
}

fn simulator(s: &ScenarioIntroDialog) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: Logic

#[test]
fn snapshot_read_reads_texts_flags_and_strings() {
    let mut host = FakeScenarioHost {
        briefing: "Hold the bridge.".into(),
        history: "1944".into(),
        hints: "Build AA guns.".into(),
        has_map: true,
        has_sound: false,
        in_game: true,
    };
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.button_labels, vec!["S7074", "S7075", "S7076", "S7077", "S7078", "S7079", "S7063"]);
    assert_eq!(snap.no_description, "S7124");
    assert_eq!(snap.briefing, "Hold the bridge.");
    assert_eq!(snap.history, "1944");
    assert_eq!(snap.hints, "Build AA guns.");
    assert!(snap.has_map);
    assert!(!snap.has_sound);
    assert!(snap.in_game);
}

#[test]
fn button_events_match_toolkit_scenario_intro_events() {
    use crate::screens::factories::control_event_for;
    use crate::screens::scenario_screens::is_scenario_event;
    let mut dlg = ScenarioIntroDialog::new(Assets::synthetic(), sample_snapshot(false));
    let expected = [
        (0, 98),  // Map
        (1, 95),  // Briefing
        (2, 97),  // History
        (3, 96),  // Hints
        (4, 99),  // Movie/Audio
        (5, 100), // Start
        (6, 94),  // Back
    ];
    for (idx, control_id) in expected {
        let ev = dlg.update(Message::Press(idx)).expect("visible button emits event");
        assert_eq!(ev, BUTTONS[idx].event);
        assert_eq!(ev, scenario_intro_event_for(control_id));
        assert_eq!(ev, control_event_for(control_id, false, false));
        assert!(is_scenario_event(ev));
    }
}

#[test]
fn page_switching_and_in_game_hides_start_button() {
    theme::load_test_fonts();
    let mut dlg = ScenarioIntroDialog::new(Assets::synthetic(), sample_snapshot(true));
    assert_eq!(dlg.page(), Page::Briefing);
    assert_eq!(dlg.update(Message::Press(3)), Some(EE_SCREENS_SI_HINTS));
    assert_eq!(dlg.page(), Page::Hints);
    assert!(dlg.active_body().contains("northern pass"));

    assert_eq!(dlg.update(Message::Press(2)), Some(EE_SCREENS_SI_HISTORY));
    assert_eq!(dlg.page(), Page::History);

    assert_eq!(dlg.update(Message::Press(0)), Some(EE_SCREENS_SI_MAP));
    assert_eq!(dlg.page(), Page::Map);
    assert_eq!(dlg.active_title(), "");
    assert_eq!(dlg.active_body(), "");

    // Start button (index 5) is hidden when in_game is true.
    assert_eq!(dlg.update(Message::Press(5)), None);
    assert_eq!(dlg.update(Message::Press(6)), Some(EE_SCREENS_SI_BACK));
}

// ---- Level 2: Interaction

#[test]
fn leaving_a_button_removes_the_help_panel_after_a_redraw() {
    theme::load_test_fonts();
    let mut dialog = ScenarioIntroDialog::new(Assets::synthetic(), sample_snapshot(false));
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let mut session = ee_iced::overlay::Session::default();
    let mut frame = |dialog: &mut ScenarioIntroDialog, cursor| {
        let messages = session.run(
            &mut renderer,
            SIZE,
            cursor,
            vec![ee_iced::Layer { key: 19u32, element: dialog.view::<Cpu>(SIZE) }],
            &mut iced_core::clipboard::Null,
            |_, _| {},
        );
        for message in messages {
            dialog.update(message);
        }
    };
    for index in [3, 2, 0] {
        let button = button_rect(index, SIZE).center();
        frame(&mut dialog, button);
        assert_eq!(dialog.hovered, Some(index));
        frame(&mut dialog, button);
        frame(&mut dialog, iced_core::Point::new(512.0, 384.0));
        assert_eq!(dialog.hovered, None);
    }
}

#[test]
fn buttons_click_and_probe_respects_visibility() {
    theme::load_test_fonts();
    let dlg = ScenarioIntroDialog::new(Assets::synthetic(), sample_snapshot(false));
    let mut ui = simulator(&dlg);
    ui.find("Primary Objective: Conquer the fortress before dusk.").expect("briefing text");
    let p = button_rect(3, SIZE).center();
    ui.point_at(p);
    ui.simulate(ee_iced::events::click_at(p));
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.contains(&Message::Press(3)));

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(dlg.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(keys, vec!["map", "briefing", "history", "hints", "movie", "start", "back"]);
    for (i, p) in found.iter().enumerate() {
        assert_eq!(p.bounds, button_rect(i, SIZE));
    }

    // In-game mode omits "start".
    let in_game_dlg = ScenarioIntroDialog::new(Assets::synthetic(), sample_snapshot(true));
    let found_ig = ee_iced::probe::probe(in_game_dlg.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys_ig: Vec<&str> = found_ig.iter().map(|p| p.key).collect();
    assert_eq!(keys_ig, vec!["map", "briefing", "history", "hints", "movie", "back"]);
}

// ---- Level 3: Pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_briefing_and_hints_pages() {
    theme::load_test_fonts();
    let briefing = {
        let dlg = ScenarioIntroDialog::new(Assets::synthetic(), sample_snapshot(false));
        let mut ui = simulator(&dlg);
        check(&mut ui, "scenario_intro_briefing")
    };
    let hints = {
        let mut dlg = ScenarioIntroDialog::new(Assets::synthetic(), sample_snapshot(false));
        dlg.update(Message::Press(3));
        let mut ui = simulator(&dlg);
        check(&mut ui, "scenario_intro_hints")
    };
    let history = {
        let mut dlg = ScenarioIntroDialog::new(Assets::synthetic(), sample_snapshot(false));
        dlg.update(Message::Press(2));
        let mut ui = simulator(&dlg);
        check(&mut ui, "scenario_intro_history")
    };
    let map = {
        let mut dlg = ScenarioIntroDialog::new(Assets::synthetic(), sample_snapshot(false));
        dlg.update(Message::Press(0));
        let mut ui = simulator(&dlg);
        check(&mut ui, "scenario_intro_map")
    };
    let all = [("briefing", &briefing), ("hints", &hints), ("history", &history), ("map", &map)];
    for i in 0..all.len() {
        for j in (i + 1)..all.len() {
            assert_ne!(all[i].1, all[j].1, "{} and {} should differ", all[i].0, all[j].0);
        }
    }
}

#[test]
fn dynamic_backdrop_is_preloaded_and_overrides_default_background() {
    theme::load_test_fonts();
    let mut snap = sample_snapshot(false);
    let custom = theme::synthetic_background(210);
    snap.backdrop = Some(theme::MapBackdrop { handle: custom.clone(), width: 64, height: 48 });
    let dlg = ScenarioIntroDialog::new(Assets::synthetic(), snap);
    let preloaded = dlg.preload_images();
    assert_eq!(preloaded.len(), 2);
    assert!(preloaded.contains(&custom));
    assert!(decode_backdrop_bytes(b"not-an-image").is_none());
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let dlg = ScenarioIntroDialog::new(Assets::synthetic(), sample_snapshot(false));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("scenario_intro", |size| dlg.view::<Cpu>(size));
}

#[test]
fn map_backdrop_spans_the_window_as_ubfull_draws_it() {
    // UIBFull maps the texture rectangle 0..=w-1 onto the whole form: each picture pixel spans W / (w - 1)
    let s = theme::map_backdrop_size(800, 600, Size::new(1024.0, 768.0));
    assert!((s.width - 1024.0 * 800.0 / 799.0).abs() < 1e-3);
    assert!((s.height - 768.0 * 600.0 / 599.0).abs() < 1e-3);
    // a picture of one pixel (or none) covers the window exactly
    assert_eq!(theme::map_backdrop_size(1, 0, Size::new(1024.0, 768.0)), Size::new(1024.0, 768.0));
}

#[test]
fn overflowing_history_scrolls_and_resets_on_page_switch() {
    theme::load_test_fonts();
    let mut snap = sample_snapshot(false);
    snap.history = (0..45)
        .map(|i| format!("Paragraph line {i}: Roman legions marched across the Alps."))
        .collect::<Vec<_>>()
        .join("\n");
    let mut dlg = ScenarioIntroDialog::new(Assets::synthetic(), snap);
    dlg.update(Message::Press(2));
    assert_eq!(dlg.page(), Page::History);
    {
        let mut ui_top = simulator(&dlg);
        ui_top.find("Paragraph line 0: Roman legions marched across the Alps.").expect("line 0 visible at top");
        assert!(ui_top.find("Paragraph line 40: Roman legions marched across the Alps.").is_err());
    }

    // Scrolling advances the visible line window.
    assert_eq!(dlg.update(Message::ScrollSet(15)), None);
    {
        let mut ui_scrolled = simulator(&dlg);
        ui_scrolled
            .find("Paragraph line 15: Roman legions marched across the Alps.")
            .expect("line 15 visible after scroll");
        assert!(ui_scrolled.find("Paragraph line 0: Roman legions marched across the Alps.").is_err());
    }

    // Switching pages resets the scroll offset back to 0.
    dlg.update(Message::Press(1));
    assert_eq!(dlg.page(), Page::Briefing);
    dlg.update(Message::Press(2));
    let mut ui_reset = simulator(&dlg);
    ui_reset.find("Paragraph line 0: Roman legions marched across the Alps.").expect("line 0 visible after reset");
}
