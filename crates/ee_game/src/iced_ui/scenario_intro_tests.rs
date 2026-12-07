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
    assert_eq!(BUTTONS[0].event, scenario_intro_event_for(98)); // Map
    assert_eq!(BUTTONS[1].event, scenario_intro_event_for(95)); // Briefing
    assert_eq!(BUTTONS[2].event, scenario_intro_event_for(97)); // History
    assert_eq!(BUTTONS[3].event, scenario_intro_event_for(96)); // Hints
    assert_eq!(BUTTONS[4].event, scenario_intro_event_for(99)); // Movie/Audio
    assert_eq!(BUTTONS[5].event, scenario_intro_event_for(100)); // Start
    assert_eq!(BUTTONS[6].event, scenario_intro_event_for(94)); // Back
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
fn buttons_click_and_probe_respects_visibility() {
    theme::load_test_fonts();
    let dlg = ScenarioIntroDialog::new(Assets::synthetic(), sample_snapshot(false));
    let mut ui = simulator(&dlg);
    ui.find("Primary Objective: Conquer the fortress before dusk.").expect("briefing text");
    ui.click("Hints").expect("Hints button");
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
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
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
    assert_ne!(briefing, hints);
}
