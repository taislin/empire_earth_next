//! Unit tests (Levels 1–3) for the iced Scenario Editor Triggers, Conditions, Effects & Actions sub-dialogs
//! (`editor_triggers.rs`).

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use ee_iced::Rgba;
use iced_core::{Font, Pixels, Point, Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

#[derive(Default)]
struct FakeTriggersHost {
    strings: BTreeMap<u32, String>,
    labels: BTreeMap<u32, String>,
    lists: BTreeMap<u32, Vec<String>>,
    selections: BTreeMap<u32, usize>,
    visible: BTreeSet<u32>,
    checked: BTreeSet<u32>,
}

impl FakeTriggersHost {
    fn sample() -> Self {
        let mut h = Self::default();
        h.lists.insert(CTL_ENTRY_LIST, vec!["Intro Victory".into(), "Spawn Raiders".into(), "Camera Pan".into()]);
        h.selections.insert(CTL_ENTRY_LIST, 0);
        h.labels.insert(CTL_NAME_EDIT, "Intro Victory".into());
        h.labels.insert(CTL_TEXT_EDIT, "Checks victory resources".into());
        h.checked.insert(CTL_TRIGGER_IS_ON);
        h.checked.insert(CTL_TRIGGER_LOOPING);
        h.lists.insert(CTL_OBJECT_UNIT_LIST, vec!["Town Center #1".into(), "Citizen #2".into()]);
        h
    }
}

impl EditorTriggersHost for FakeTriggersHost {
    fn string(&mut self, id: u32) -> String {
        self.strings.get(&id).cloned().unwrap_or_default()
    }

    fn label_text(&mut self, control: u32) -> String {
        self.labels.get(&control).cloned().unwrap_or_default()
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        self.lists.get(&control).cloned().unwrap_or_default()
    }

    fn list_selection(&mut self, control: u32) -> Option<usize> {
        self.selections.get(&control).copied()
    }

    fn is_visible(&mut self, control: u32) -> bool {
        self.visible.contains(&control)
    }

    fn is_checked(&mut self, control: u32) -> bool {
        self.checked.contains(&control)
    }
}

fn synthetic_assets() -> Assets {
    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64u32 {
        for x in 0..64u32 {
            let color = if x >= 57 {
                [160, 185, 195, 255]
            } else if (49..56).contains(&x) && y < 7 {
                [210, 225, 230, 255]
            } else if x < 28 && y < 38 {
                [190, 190, 175, 255]
            } else {
                [0, 0, 0, 0]
            };
            pixels.extend_from_slice(&color);
        }
    }
    Assets { panel: PanelSkin::cut(&Rgba { width: 64, height: 64, pixels }) }
}

fn check_snapshot(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
}

// =====================================================================================================================
// Level 1: Logic, Host Reads, Sub-Screen Metadata, Action Dispatch & 3D Pass-Through Hit Rects
// =====================================================================================================================

#[test]
fn snapshot_reads_host_and_detects_active_sub_screen() {
    let mut host = FakeTriggersHost::sample();
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.active_sub, TriggerSubScreen::Triggers);
    assert_eq!(snap.entry_tree.len(), 3);
    assert_eq!(snap.selected_entry, Some(1));
    assert_eq!(snap.entry_name, "Intro Victory");
    assert_eq!(snap.entry_description, "Checks victory resources");
    assert_eq!(snap.trigger_props[2].value, PropertyValue::Toggle(true));
    assert_eq!(snap.trigger_props[5].value, PropertyValue::Toggle(true));
    assert_eq!(snap.selected_map_units, vec!["Town Center #1", "Citizen #2"]);

    // Sub-screen auto-detection via visible toolkit controls
    for (ctl, expected) in [
        (CTL_CONDITION_TYPE_COMBO, TriggerSubScreen::Conditions),
        (CTL_EFFECT_TYPE_COMBO, TriggerSubScreen::Effects),
        (CTL_OBJECT_UNITS_RADIO, TriggerSubScreen::Objects),
        (CTL_AREA_MODE_COMBO, TriggerSubScreen::Areas),
    ] {
        let mut h = FakeTriggersHost::default();
        h.visible.insert(ctl);
        let s = Snapshot::read(&mut h);
        assert_eq!(s.active_sub, expected);
        assert!(!s.entry_tree.is_empty());
    }
}

#[test]
fn sub_screen_metadata_matches_toolkit_ids() {
    assert_eq!(TriggerSubScreen::Triggers.tab_control_id(), 0x7d0);
    assert_eq!(TriggerSubScreen::Conditions.tab_control_id(), 0x7d1);
    assert_eq!(TriggerSubScreen::Effects.tab_control_id(), 0x7d2);
    assert_eq!(TriggerSubScreen::Objects.tab_control_id(), 0x7d3);
    assert_eq!(TriggerSubScreen::Areas.tab_control_id(), 0x7d4);

    assert_eq!(TriggerSubScreen::Triggers.screen_index(), 0);
    assert_eq!(TriggerSubScreen::Conditions.screen_index(), 1);
    assert_eq!(TriggerSubScreen::Effects.screen_index(), 2);
    assert_eq!(TriggerSubScreen::Objects.screen_index(), 3);
    assert_eq!(TriggerSubScreen::Areas.screen_index(), 4);

    assert_eq!(TriggerSubScreen::Triggers.entity_group(), 9);
    assert_eq!(TriggerSubScreen::Objects.entity_group(), 10);
    assert_eq!(TriggerSubScreen::Areas.entity_group(), 11);
    assert_eq!(TriggerSubScreen::Conditions.entity_group(), 12);
    assert_eq!(TriggerSubScreen::Effects.entity_group(), 13);

    assert_eq!(EntryToolbarOp::New.screen_event(), EE_SCREENS_SE_NEW_ENTRY);
    assert_eq!(EntryToolbarOp::Duplicate.screen_event(), EE_SCREENS_SE_DUPLICATE_ENTRY);
    assert_eq!(EntryToolbarOp::Delete.screen_event(), EE_SCREENS_SE_DELETE_ENTRY);
    assert_eq!(EntryToolbarOp::AlphaSort.screen_event(), EE_SCREENS_SE_ALPHA_SORT);
    assert_eq!(EntryToolbarOp::PriorityUp.screen_event(), EE_SCREENS_SE_INC_PRIORITY);
    assert_eq!(EntryToolbarOp::PriorityDown.screen_event(), EE_SCREENS_SE_DEC_PRIORITY);
    assert_eq!(EntryToolbarOp::ShowDebugIds.screen_event(), EE_SCREENS_SE_SHOW_DEBUG_IDS);
}

#[test]
fn update_dispatches_trigger_statement_and_toolbar_events() {
    let mut empty = FakeTriggersHost::default();
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut empty));

    // Entry toolbar operations
    for op in EntryToolbarOp::ALL {
        assert_eq!(screen.update(Message::EntryToolbar(op)), vec![Action::ScenarioEvent(op.screen_event())]);
    }
    assert!(screen.snapshot().show_debug_ids);

    // Tree selection and expand/collapse toggle
    assert_eq!(
        screen.update(Message::TreeSelect(2)),
        vec![Action::SelectListLine { control: CTL_ENTRY_LIST, line: 1, event: Some(EE_SCREENS_SE_SELECT_ENTRY) }]
    );
    assert_eq!(screen.snapshot().selected_entry, Some(2));
    assert!(screen.snapshot().entry_tree[0].expanded);
    assert!(screen.update(Message::TreeToggle(1)).is_empty());
    assert!(!screen.snapshot().entry_tree[0].expanded);

    // Trigger properties: name, description, timer toggle
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Text(1, "Siege Begin".into()))),
        vec![Action::SetEditText {
            control: CTL_NAME_EDIT,
            text: "Siege Begin".into(),
            commit_event: Some(EE_SCREENS_SE_SELECT_NAME),
        }]
    );
    assert_eq!(screen.snapshot().entry_name, "Siege Begin");
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Text(2, "Starts wave 1".into()))),
        vec![Action::SetEditText { control: CTL_TEXT_EDIT, text: "Starts wave 1".into(), commit_event: None }]
    );
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Toggle(4, true))),
        vec![Action::ScenarioControlEvent { control: CTL_TRIGGER_TIMER, event: EE_SCREENS_SE_TRIGGER_CONDITION_TIMER }]
    );

    // Trigger statement builder: NOT, operator cycle, step, remove
    assert_eq!(screen.update(Message::ToggleConditionNot(0)), vec![Action::TriggerControl(0x9cc)]);
    assert!(screen.snapshot().trigger_conditions[0].negated);
    assert_eq!(
        screen.update(Message::CycleConditionOperator(0)),
        vec![Action::ScenarioControlEvent {
            control: EE_SCREENS_SETR_FIRST_CONDITION_OPERATOR,
            event: EE_SCREENS_SE_TRIGGER_OPERATOR,
        }]
    );
    assert_eq!(screen.snapshot().trigger_conditions[0].operator, LogicalOp::Or);
    assert_eq!(
        screen.update(Message::StepConditions(1)),
        vec![Action::ScenarioControlEvent {
            control: CTL_TRIGGER_COND_NEXT,
            event: EE_SCREENS_SE_TRIGGER_CHANGE_INDEX,
        }]
    );
    assert_eq!(screen.snapshot().first_condition, 1);
    assert_eq!(
        screen.update(Message::StepConditions(-1)),
        vec![Action::ScenarioControlEvent {
            control: CTL_TRIGGER_COND_PREV,
            event: EE_SCREENS_SE_TRIGGER_CHANGE_INDEX,
        }]
    );
    assert_eq!(
        screen.update(Message::RemoveConditionClause(1)),
        vec![Action::ScenarioControlEvent {
            control: EE_SCREENS_SETR_REMOVE_SECOND_CONDITION,
            event: EE_SCREENS_SE_TRIGGER_REMOVE,
        }]
    );
    assert_eq!(screen.snapshot().trigger_conditions.len(), 1);

    assert_eq!(
        screen.update(Message::CycleEffectOperator(0)),
        vec![Action::ScenarioControlEvent {
            control: EE_SCREENS_SETR_FIRST_EFFECT_OPERATOR,
            event: EE_SCREENS_SE_TRIGGER_OPERATOR,
        }]
    );
    assert_eq!(
        screen.update(Message::StepEffects(1)),
        vec![Action::ScenarioControlEvent { control: CTL_TRIGGER_EFF_NEXT, event: EE_SCREENS_SE_TRIGGER_CHANGE_INDEX }]
    );
    assert_eq!(
        screen.update(Message::StepEffects(-1)),
        vec![Action::ScenarioControlEvent { control: CTL_TRIGGER_EFF_PREV, event: EE_SCREENS_SE_TRIGGER_CHANGE_INDEX }]
    );
    assert_eq!(
        screen.update(Message::RemoveEffectClause(0)),
        vec![Action::ScenarioControlEvent {
            control: EE_SCREENS_SETR_REMOVE_FIRST_EFFECT,
            event: EE_SCREENS_SE_TRIGGER_REMOVE,
        }]
    );
    assert_eq!(screen.snapshot().trigger_effects.len(), 1);

    // Back to editor & Hide UI toggle
    assert_eq!(screen.update(Message::BackToEditor), vec![Action::TriggerControl(CTL_TAB_BASE)]);
    assert!(screen.update(Message::ToggleHideUi).is_empty());
    assert!(screen.snapshot().ui_hidden);
    assert!(screen.update(Message::ToggleHideUi).is_empty());
    assert!(!screen.snapshot().ui_hidden);
}

#[test]
fn update_dispatches_condition_effect_object_and_area_events() {
    let mut empty = FakeTriggersHost::default();
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut empty));

    // Conditions sub-screen
    assert_eq!(
        screen.update(Message::SelectSubScreen(TriggerSubScreen::Conditions)),
        vec![Action::ScenarioControlEvent { control: CTL_TAB_CONDITION, event: EE_SCREENS_SE_SHOW_TAB }]
    );
    assert_eq!(
        screen.update(Message::SelectConditionType(ConditionType::PlayerTechnology)),
        vec![Action::SelectListLine {
            control: CTL_CONDITION_TYPE_COMBO,
            line: 1,
            event: Some(EE_SCREENS_SE_CHANGE_CONDITION_TYPE),
        }]
    );
    screen.update(Message::SelectConditionType(ConditionType::PlayerAttribute));
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Toggle(4, false))),
        vec![Action::ScenarioControlEvent {
            control: CTL_CONDITION_USE_ATTR,
            event: EE_SCREENS_SE_CONDITION_PLAYER_RESOURCE,
        }]
    );

    // Effects & Actions sub-screen
    assert_eq!(
        screen.update(Message::SelectSubScreen(TriggerSubScreen::Effects)),
        vec![Action::ScenarioControlEvent { control: CTL_TAB_EFFECT, event: EE_SCREENS_SE_SHOW_TAB }]
    );
    assert_eq!(
        screen.update(Message::SelectEffectType(EffectType::Object)),
        vec![Action::SelectListLine {
            control: CTL_EFFECT_TYPE_COMBO,
            line: 0,
            event: Some(EE_SCREENS_SE_CHANGE_EFFECT_TYPE),
        }]
    );
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Toggle(2, false))),
        vec![Action::ScenarioControlEvent { control: CTL_EFFECT_OBJECT_RADIO, event: EE_SCREENS_SE_PLACE }]
    );
    screen.update(Message::SelectEffectType(EffectType::Media));
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Toggle(2, true))),
        vec![Action::ScenarioControlEvent { control: CTL_EFFECT_AREA_RADIO, event: EE_SCREENS_SE_CLEAR_ADD_LINE }]
    );
    assert_eq!(
        screen.update(Message::SelectAction(9)),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_CHANGE_EFFECT_ACTION)]
    );
    assert_eq!(screen.snapshot().selected_action, Some(9));
    assert!(screen.update(Message::ActionCategory(Some("Media".into()))).is_empty());
    assert!(screen.update(Message::ActionFilter("Display".into())).is_empty());

    // Objects sub-screen
    assert_eq!(
        screen.update(Message::SelectSubScreen(TriggerSubScreen::Objects)),
        vec![Action::ScenarioControlEvent { control: CTL_TAB_OBJECT, event: EE_SCREENS_SE_SHOW_TAB }]
    );
    assert_eq!(
        screen.update(Message::SetObjectSelectOnMap(false)),
        vec![Action::ScenarioControlEvent { control: CTL_OBJECT_SPEC_RADIO, event: EE_SCREENS_SE_OBJECT_DETAIL }]
    );
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Toggle(4, true))),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_OBJECT_CHECK)]
    );
    assert_eq!(
        screen.update(Message::SelectMapUnit(1)),
        vec![Action::SelectListLine {
            control: CTL_OBJECT_UNIT_LIST,
            line: 1,
            event: Some(EE_SCREENS_SE_OBJECT_UNIT_SELECT),
        }]
    );

    // Areas sub-screen
    assert_eq!(
        screen.update(Message::SelectSubScreen(TriggerSubScreen::Areas)),
        vec![Action::ScenarioControlEvent { control: CTL_TAB_AREA, event: EE_SCREENS_SE_SHOW_TAB }]
    );
    assert_eq!(
        screen.update(Message::SetAreaMode(false)),
        vec![Action::SelectListLine { control: CTL_AREA_MODE_COMBO, line: 1, event: Some(EE_SCREENS_SE_AREA_CHECK) }]
    );
    assert_eq!(
        screen.update(Message::CenterCameraOnArea),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_CENTER_CAMERA_ON_AREA)]
    );
}

#[test]
fn upper_3d_viewport_is_transparent_in_hit_rects() {
    let mut empty = FakeTriggersHost::default();
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut empty));

    for size in [SIZE, Size::new(1920.0, 1080.0)] {
        let rects = screen.hit_rects(size);
        assert_eq!(rects.len(), 2);
        // Top bar and bottom workbench capture input
        assert!(is_point_over_triggers_ui(Point::new(size.width * 0.5, size.height * 0.02), &rects));
        assert!(is_point_over_triggers_ui(Point::new(size.width * 0.5, size.height * 0.70), &rects));
        // Upper 3D viewport is completely transparent for map unit/area picking
        assert!(!is_point_over_triggers_ui(Point::new(size.width * 0.5, size.height * 0.25), &rects));
        assert!(!is_point_over_triggers_ui(Point::new(size.width * 0.2, size.height * 0.35), &rects));
        assert!(!is_point_over_triggers_ui(Point::new(size.width * 0.85, size.height * 0.15), &rects));
    }

    screen.update(Message::ToggleHideUi);
    let hidden = screen.hit_rects(SIZE);
    assert_eq!(hidden.len(), 1);
    assert!(is_point_over_triggers_ui(Point::new(SIZE.width * 0.95, SIZE.height * 0.02), &hidden));
    assert!(!is_point_over_triggers_ui(Point::new(SIZE.width * 0.5, SIZE.height * 0.70), &hidden));
}

// =====================================================================================================================
// Level 2 & 3: Simulator Interaction, Probe Discovery & Golden CPU Snapshots
// =====================================================================================================================

#[test]
fn simulator_clicks_tabs_toolbar_and_probes_all_sub_screens() {
    theme::load_test_fonts();
    let mut empty = FakeTriggersHost::default();
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut empty));

    // Probe Triggers sub-screen
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = probed.iter().map(|p| p.key).collect();
    for expected in [
        "et_tab_triggers",
        "et_tab_conditions",
        "et_tab_effects",
        "et_tab_objects",
        "et_tab_areas",
        "et_btn_back",
        "et_btn_hide_ui",
        "et_entry_tree",
        "et_btn_new",
        "et_btn_duplicate",
        "et_btn_delete",
        "et_btn_sort",
        "et_btn_up",
        "et_btn_down",
        "et_btn_debug_ids",
        "et_trigger_props",
        "et_trigger_statement",
        "et_cond_op_0",
        "et_eff_op_0",
    ] {
        assert!(keys.contains(&expected), "missing probe key `{expected}` in {keys:?}");
    }

    // Click Conditions tab via Simulator
    {
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click("Conditions").expect("Conditions tab button");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::SelectSubScreen(TriggerSubScreen::Conditions)), "got {msgs:?}");
    }

    // Click New entry button via Simulator
    {
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click("New").expect("New button");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::EntryToolbar(EntryToolbarOp::New)), "got {msgs:?}");
    }

    // Switch to Conditions and click Chat Message type
    screen.update(Message::SelectSubScreen(TriggerSubScreen::Conditions));
    {
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click("Chat Message").expect("Chat Message button");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::SelectConditionType(ConditionType::ChatMessage)), "got {msgs:?}");
    }

    // Switch to Effects & Actions and verify palette + property grid probes
    screen.update(Message::SelectSubScreen(TriggerSubScreen::Effects));
    let probed_eff = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let eff_keys: Vec<&str> = probed_eff.iter().map(|p| p.key).collect();
    assert!(eff_keys.contains(&"et_action_palette"));
    assert!(eff_keys.contains(&"et_effect_props"));

    // Switch to Areas and click Center Camera
    screen.update(Message::SelectSubScreen(TriggerSubScreen::Areas));
    {
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click("Center Camera").expect("Center Camera button");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::CenterCameraOnArea), "got {msgs:?}");
    }
}

#[test]
fn golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs() {
    theme::load_test_fonts();
    let mut empty = FakeTriggersHost::default();
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut empty));

    let mut hashes = Vec::new();
    for (sub, name) in [
        (TriggerSubScreen::Triggers, "editor_triggers_triggers"),
        (TriggerSubScreen::Conditions, "editor_triggers_conditions"),
        (TriggerSubScreen::Effects, "editor_triggers_effects"),
        (TriggerSubScreen::Objects, "editor_triggers_objects"),
        (TriggerSubScreen::Areas, "editor_triggers_areas"),
    ] {
        screen.update(Message::SelectSubScreen(sub));
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        hashes.push(check_snapshot(&mut ui, name));
    }

    // All 5 sub-dialogs must produce visually distinct renders
    let unique: BTreeSet<&String> = hashes.iter().collect();
    assert_eq!(unique.len(), 5, "all 5 sub-dialog snapshots should be visually distinct");
}
