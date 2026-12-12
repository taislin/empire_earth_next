//! Unit tests (Levels 1–3) for the iced Campaign Scenario Select screen (form 33, `campaign_scenario_select_form`).

use super::*;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

struct FakeScenarioHost {
    description: String,
    difficulty: u32,
}

impl ScenarioHost for FakeScenarioHost {
    fn call(&mut self, _form: u32, op: u32, _a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
        match op {
            EE_SCREENS_GAME_DIFFICULTY => self.difficulty,
            _ => 0,
        }
    }

    fn text(&mut self, _form: u32, which: u32, _arg: u32) -> Vec<u8> {
        match which {
            EE_SCREENS_TEXT_CS_DESCRIPTION => self.description.as_bytes().to_vec(),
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
        self.difficulty
    }
}

fn sample_snapshot(selected: Option<usize>, difficulty: usize) -> Snapshot {
    Snapshot {
        title: "Greek Campaign".into(),
        select_label: "Select Scenario".into(),
        intro_label: "Scenario Intro".into(),
        difficulty_label: "Difficulty".into(),
        start_label: "Start Game".into(),
        back_label: "Back".into(),
        no_description: "No description available.".into(),
        progress_label: String::new(),
        scenarios: vec!["1. Early Hellas (Completed)".into(), "2. The Trojan War".into(), "3. Rise of Athens".into()],
        selected_scenario: selected,
        description: "Sail across the Aegean and besiege Troy.".into(),
        difficulties: vec!["Easy".into(), "Medium".into(), "Hard".into()],
        difficulty,
        backdrop: None,
    }
}

fn simulator(s: &CampaignScenarioScreen) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: Logic

#[test]
fn selection_fires_once_before_confirmation() {
    let mut model = super::super::nav::Model::default();
    let list = CTL_SCENARIO_LIST;
    model.list_append(list, b"First");
    model.list_append(list, b"Second");
    model.set_selection_event(list, EVENT_SELECT_SCENARIO);
    model.list_select(list, 0, false);
    let actions = [Action::SelectScenario(1), Action::SelectScenario(1), Action::Event(EE_SCREENS_CS_START)];
    let events: Vec<_> = actions.into_iter().filter_map(|action| action.apply(&mut model)).collect();
    assert_eq!(events, [EVENT_SELECT_SCENARIO, EE_SCREENS_CS_START]);
    assert_eq!(model.list_selection(list), 1);
}

#[test]
fn difficulty_uses_the_combo_trigger_only_for_valid_choices() {
    let mut model = super::super::nav::Model::default();
    let combo = CTL_DIFFICULTY_COMBO;
    model.combo_append(combo, b"Easy");
    model.combo_append(combo, b"Medium");
    model.set_selection_event(combo, EVENT_DIFFICULTY);
    assert_eq!(Action::SelectDifficulty(1).apply(&mut model), Some(EVENT_DIFFICULTY));
    // Unlike a list, the combo fires on a repeated choice.
    assert_eq!(Action::SelectDifficulty(1).apply(&mut model), Some(EVENT_DIFFICULTY));
    assert_eq!(Action::SelectDifficulty(2).apply(&mut model), None);
    assert_eq!(model.combo_selection(combo), 1);
}

#[test]
fn update_handles_scenario_difficulty_start_and_back() {
    theme::load_test_fonts();
    let mut s = CampaignScenarioScreen::new(Assets::synthetic(), sample_snapshot(Some(0), 1));
    assert_eq!(s.update(Message::SelectScenario(2)), Some(Action::SelectScenario(2)));
    assert_eq!(s.selected_scenario(), Some(2));
    assert_eq!(s.update(Message::SelectScenario(10)), None);

    assert_eq!(s.update(Message::SelectDifficulty(2)), Some(Action::SelectDifficulty(2)));
    assert_eq!(s.difficulty(), 2);

    assert_eq!(s.update(Message::Start), Some(Action::Event(EE_SCREENS_CS_START)));
    assert_eq!(s.update(Message::Back), Some(Action::Event(EE_SCREENS_CS_BACK)));
}

#[test]
fn snapshot_read_populates_scenarios_and_difficulty() {
    let mut host = FakeScenarioHost { description: "Hold the channel.".into(), difficulty: 2 };
    let mut model = crate::iced_ui::nav::Model::default();
    model.list_append(CTL_SCENARIO_LIST, b"Mission 1");
    model.list_append(CTL_SCENARIO_LIST, b"Mission 2");
    let mut snap = Snapshot::read(&mut host);
    snap.read_model(&model);
    assert_eq!(snap.selected_scenario, Some(0));
    model.list_select(CTL_SCENARIO_LIST, 1, false);
    snap.read_model(&model);
    assert_eq!(snap.title, "S7056");
    assert_eq!(snap.select_label, "S7090");
    assert_eq!(snap.intro_label, "S7098");
    assert_eq!(snap.difficulty_label, "S30279");
    assert_eq!(snap.start_label, "S7079");
    assert_eq!(snap.back_label, "S7063");
    assert_eq!(snap.scenarios, vec!["Mission 1", "Mission 2"]);
    assert_eq!(snap.selected_scenario, Some(1));
    assert_eq!(snap.description, "Hold the channel.");
    assert_eq!(snap.difficulties, vec!["S30269", "S30248", "S30270"]);
    assert_eq!(snap.difficulty, 2);
}

#[test]
fn snapshot_read_uses_title_fallback_when_campaign_name_empty() {
    let mut host = FakeScenarioHost { description: String::new(), difficulty: 0 };
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.title, "S7056");
    assert_eq!(snap.selected_scenario, None);
}

// ---- Level 2: Interaction

#[test]
fn scenario_click_buttons_and_probe_order_match_toolkit() {
    theme::load_test_fonts();
    let s = CampaignScenarioScreen::new(Assets::synthetic(), sample_snapshot(Some(1), 1));
    let mut ui = simulator(&s);
    ui.find("Greek Campaign").expect("title");
    ui.find("Sail across the Aegean and besiege Troy.").expect("description");
    ui.click("3. Rise of Athens").expect("scenario row");
    ui.click("Start Game").expect("Start button");
    ui.click("Back").expect("Back button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::SelectScenario(2), Message::Start, Message::Back]);

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(keys, vec!["scenario_list", "difficulty", "start", "back"]);
    assert_eq!(found[0].bounds, scenario_list_rect(SIZE));
    assert_eq!(found[1].bounds, difficulty_combo_rect(SIZE));
    assert_eq!(found[2].bounds, start_button_rect(SIZE));
    assert_eq!(found[3].bounds, back_button_rect(SIZE));
}

// ---- Level 3: Pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_default_and_hard_difficulty() {
    theme::load_test_fonts();
    let default = {
        let s = CampaignScenarioScreen::new(Assets::synthetic(), sample_snapshot(Some(1), 1));
        let mut ui = simulator(&s);
        check(&mut ui, "campaign_scenario_default")
    };
    let hard = {
        let s = CampaignScenarioScreen::new(Assets::synthetic(), sample_snapshot(Some(2), 2));
        let mut ui = simulator(&s);
        check(&mut ui, "campaign_scenario_hard")
    };
    assert_ne!(default, hard, "changing selection and difficulty should change pixels");
}

#[test]
fn emitted_events_are_valid_toolkit_scenario_events() {
    use crate::screens::scenario_screens::is_scenario_event;
    let mut s = CampaignScenarioScreen::new(Assets::synthetic(), sample_snapshot(Some(0), 1));
    assert!(is_scenario_event(EVENT_SELECT_SCENARIO));
    assert!(is_scenario_event(EVENT_DIFFICULTY));
    assert!(matches!(s.update(Message::Start), Some(Action::Event(ev)) if is_scenario_event(ev)));
    assert!(matches!(s.update(Message::Back), Some(Action::Event(ev)) if is_scenario_event(ev)));
}

#[test]
fn dynamic_backdrop_is_preloaded_and_overrides_default_background() {
    theme::load_test_fonts();
    let mut snap = sample_snapshot(Some(0), 1);
    let custom = theme::synthetic_background(210);
    snap.backdrop = Some(theme::MapBackdrop { handle: custom.clone(), width: 64, height: 48 });
    let screen = CampaignScenarioScreen::new(Assets::synthetic(), snap);
    let preloaded = screen.preload_images();
    assert_eq!(preloaded.len(), 2);
    assert!(preloaded.contains(&custom));
}

#[test]
fn intro_inner_rect_matches_ee_ui_label_wrap_width() {
    let ir = theme::scale_frac_rect(RECT_INTRO_TEXT, SIZE);
    let inner = intro_inner_rect(ir);
    // `multi_line_label(..., border=0.0, scroll_strip=true)` wraps to `inner.width - 1 - 2 - 21 = inner.width - 24`.
    let wrap_w = inner.width - 1.0 - 2.0 - 21.0;
    // `EeUiLabel::new` sets `text_rect.left = r.left + 2 + 1`, `text_rect.right = r.right - 20 - 1`,
    // so `text_rect.width() = (r.right - r.left) - 24 = (ir.width - 1) - 24 = ir.width - 25 = 376.0` at 1024x768.
    let expected = (ir.width - 1.0) - BOX_BORDER - 22.0;
    assert_eq!(wrap_w, expected);
    assert_eq!(wrap_w, 376.0);
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = CampaignScenarioScreen::new(Assets::synthetic(), sample_snapshot(Some(0), 1));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("campaign_scenario", |size| s.view::<Cpu>(size));
}

#[test]
fn progress_label_draws_when_present_and_omits_when_empty() {
    theme::load_test_fonts();
    let empty_screen = CampaignScenarioScreen::new(Assets::synthetic(), sample_snapshot(Some(0), 1));
    let mut ui_empty: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, empty_screen.view::<Cpu>(SIZE));
    assert!(ui_empty.find("(Campaign in progress; 1 of 3 completed.)").is_err());

    let mut snap = sample_snapshot(Some(0), 1);
    snap.progress_label = "(Campaign in progress; 1 of 3 completed.)".into();
    let prog_screen = CampaignScenarioScreen::new(Assets::synthetic(), snap);
    let mut ui_prog: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, prog_screen.view::<Cpu>(SIZE));
    assert!(ui_prog.find("(Campaign in progress; 1 of 3 completed.)").is_ok());
}
