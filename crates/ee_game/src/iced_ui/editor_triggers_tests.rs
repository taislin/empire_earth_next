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
    sliders: BTreeMap<u32, i32>,
    visible: BTreeSet<u32>,
    checked: BTreeSet<u32>,
    area_state: ([f32; 4], [f32; 2], u32),
    active_sub: Option<usize>,
}

impl FakeTriggersHost {
    /// Populates the string table entries read by [`Snapshot::read`] (matching `ee_base::string_ids`).
    fn with_strings() -> Self {
        let mut h = Self::default();
        for (id, text) in [
            (8538, "Hide UI"),
            (20523, "Player"),
            (20569, "Set Int Value 1"),
            (29300, "Player-Attribute"),
            (29301, "Player-Technology"),
            (29302, "Trigger- Attribute"),
            (29303, "Player-Diplomacy"),
            (29304, "Game-Attribute"),
            (29305, "Chat Message Contains"),
            (29321, "Object"),
            (29322, "Player"),
            (29323, "Trigger"),
            (29324, "Media"),
            (29325, "Game"),
            (29326, "AI"),
            (30299, "Trigger"),
            (30300, "Condition"),
            (30301, "Effect"),
            (30302, "Object"),
            (30303, "Area"),
            (30304, "New"),
            (30305, "Duplicate"),
            (30306, "Delete"),
            (30307, "Name"),
            (30308, "Select On Map"),
            (30309, "Object Specification"),
            (30310, "Owner"),
            (30313, "Min"),
            (30314, "Max"),
            (30321, "Object Details"),
            (30323, "Select Area Type"),
            (30325, "Center Camera On Area"),
            (30326, "No Area Selected"),
            (30328, "The Trigger"),
            (30329, "Is On"),
            (30330, "Has Fired"),
            (30332, "Attribute"),
            (30335, "Amount"),
            (30337, "Use Amount"),
            (30338, "Type Of Condition"),
            (30341, "Technology"),
            (30343, "Diplomacy Towards"),
            (30346, "Difficulty Level at"),
            (30347, "Elapsed Time is"),
            (30352, "Type Of Effect"),
            (30361, "Use Percent"),
            (30365, "Diplomacy"),
            (30368, "Message"),
            (30369, "Duration In Seconds"),
            (30371, "Clear"),
            (30376, "Description"),
            (30379, "seconds"),
            (30382, "Use Area"),
            (30384, "State"),
            (30386, "If"),
            (30387, "Then"),
            (30388, "not"),
            (30390, "And"),
            (30391, "Or"),
            (30392, "Trigger Statement"),
            (30393, "Trigger Is On"),
            (30394, "Conditions True For"),
            (30395, "Looping"),
            (30397, "End"),
            (30398, "Del"),
            (30399, "Hour is at least"),
            (30406, "Game Chat"),
            (30460, "AI Toggle"),
            (30700, "Select Rectangular Area"),
            (30702, "Select Town Tile"),
            (31231, "Active Ambient Weather"),
            (31700, "Game Speed"),
            (31701, "Include in Cinematic"),
        ] {
            h.strings.insert(id, text.into());
        }
        // the effect palette's chip, placeholder and no-match line: the game's own table
        for id in [IDS_ALL, IDS_FILTER, IDS_NONE] {
            let text = ee_base::util::strings::resource_string(id as u16).expect("palette string in Language.rc");
            h.strings.insert(id, text.into());
        }
        h
    }

    fn sample() -> Self {
        let mut h = Self::with_strings();
        h.lists.insert(CTL_ENTRY_LIST, vec!["Intro Victory".into(), "Spawn Raiders".into(), "Camera Pan".into()]);
        h.selections.insert(CTL_ENTRY_LIST, 0);
        h.labels.insert(CTL_NAME_EDIT, "Intro Victory".into());
        h.labels.insert(CTL_TEXT_EDIT, "Checks victory resources".into());
        h.labels.insert(CTL_TRIGGER_DURATION, "5".into());
        h.checked.insert(CTL_TRIGGER_IS_ON);
        h.checked.insert(CTL_TRIGGER_LOOPING);
        h.visible.insert(CTL_HIDE_UI_CHECKBOX);
        h.checked.insert(CTL_HIDE_UI_CHECKBOX);
        // Live trigger conditions & effects
        h.lists.insert(
            CTL_TRIGGER_COND_COMBO[0],
            vec!["<Player 1 Food >= 500>".into(), "<Player 1 Researched Bronze>".into()],
        );
        h.selections.insert(CTL_TRIGGER_COND_COMBO[0], 0);
        h.selections.insert(CTL_TRIGGER_COND_OP[0], 1); // AND
        h.lists.insert(
            CTL_TRIGGER_COND_COMBO[1],
            vec!["<Player 1 Food >= 500>".into(), "<Player 1 Researched Bronze>".into()],
        );
        h.selections.insert(CTL_TRIGGER_COND_COMBO[1], 1);
        h.selections.insert(CTL_TRIGGER_COND_OP[1], 0); // End
        h.lists.insert(
            CTL_TRIGGER_EFF_COMBO[0],
            vec!["<Give Player 1 250 Gold>".into(), "<Display Briefing Text>".into()],
        );
        h.selections.insert(CTL_TRIGGER_EFF_COMBO[0], 0);
        h.selections.insert(CTL_TRIGGER_EFF_OP[0], 1); // AND
        h.labels.insert(CTL_TRIGGER_EFF_DELAY[0], "0".into());
        h.lists.insert(
            CTL_TRIGGER_EFF_COMBO[1],
            vec!["<Give Player 1 250 Gold>".into(), "<Display Briefing Text>".into()],
        );
        h.selections.insert(CTL_TRIGGER_EFF_COMBO[1], 1);
        h.selections.insert(CTL_TRIGGER_EFF_OP[1], 0); // End
        h.labels.insert(CTL_TRIGGER_EFF_DELAY[1], "3".into());
        // Live effect actions & object units
        h.lists.insert(
            CTL_EFFECT_ACTION_COMBO,
            vec!["Create Object".into(), "Modify Resource".into(), "Display Text".into()],
        );
        h.selections.insert(CTL_EFFECT_ACTION_COMBO, 0);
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

    fn slider_value(&mut self, control: u32) -> Option<i32> {
        self.sliders.get(&control).copied()
    }

    fn area_state(&mut self) -> ([f32; 4], [f32; 2], u32) {
        self.area_state
    }

    fn active_sub_index(&mut self) -> Option<usize> {
        self.active_sub
    }
}

fn synthetic_assets() -> Assets {
    let panel_rgba = Rgba { width: 16, height: 16, pixels: [225, 210, 175, 255].repeat(16 * 16) };
    let buttons_rgba = Rgba { width: 256, height: 256, pixels: [120, 105, 80, 255].repeat(256 * 256) };
    let controls_sheet = Rgba { width: 128, height: 128, pixels: [180, 185, 190, 255].repeat(128 * 128) };
    Assets { chrome: EditorChromeAssets::from_textures(&panel_rgba, &buttons_rgba, &controls_sheet) }
}

fn check_snapshot(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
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

    // Sub-screen auto-detection via visible toolkit controls; empty host yields empty lists (no placeholders)
    for (ctl, expected) in [
        (CTL_CONDITION_TYPE_COMBO, TriggerSubScreen::Conditions),
        (CTL_EFFECT_TYPE_COMBO, TriggerSubScreen::Effects),
        (CTL_OBJECT_UNITS_RADIO, TriggerSubScreen::Objects),
        (CTL_AREA_MODE_COMBO, TriggerSubScreen::Areas),
    ] {
        let mut h = FakeTriggersHost::with_strings();
        h.visible.insert(ctl);
        let s = Snapshot::read(&mut h);
        assert_eq!(s.active_sub, expected);
        assert!(s.entry_tree.is_empty());
        assert_eq!(s.selected_entry, None);
        assert!(s.trigger_conditions.is_empty());
        assert!(s.trigger_effects.is_empty());
        assert!(s.action_palette.is_empty());
        assert_eq!(s.selected_action, None);
        assert!(s.selected_map_units.is_empty());
        assert!(s.entry_name.is_empty());
    }

    // Hide-UI checkbox reflects live visible + unchecked state
    let mut hidden_host = FakeTriggersHost::with_strings();
    hidden_host.visible.insert(CTL_HIDE_UI_CHECKBOX);
    assert!(Snapshot::read(&mut hidden_host).ui_hidden);
    hidden_host.checked.insert(CTL_HIDE_UI_CHECKBOX);
    assert!(!Snapshot::read(&mut hidden_host).ui_hidden);
}

#[test]
#[should_panic(expected = "missing string table entry")]
fn missing_string_table_entry_panics_in_tests() {
    let mut empty = FakeTriggersHost::default();
    let _ = Snapshot::read(&mut empty);
}

#[test]
fn snapshot_reads_live_area_coords_hour_slider_status_and_string_table_labels() {
    // 1. Live area rectangle coords (no hardcoded 0s)
    let mut h = FakeTriggersHost::with_strings();
    h.area_state = ([12.0, 24.0, 96.0, 128.0], [0.0, 0.0], 1 | 2);
    h.labels.insert(CTL_LOAD_TEXT, "Scenario Ready".into());
    let snap = Snapshot::read(&mut h);
    assert_eq!(snap.status_text, "Scenario Ready");
    assert_eq!(snap.area_props.len(), 4);
    assert_eq!(snap.area_props[0].value, PropertyValue::Number { value: 12, min: 0, max: 400, step: 2 });
    assert_eq!(snap.area_props[1].value, PropertyValue::Number { value: 24, min: 0, max: 400, step: 2 });
    assert_eq!(snap.area_props[2].value, PropertyValue::Number { value: 96, min: 0, max: 400, step: 2 });
    assert_eq!(snap.area_props[3].value, PropertyValue::Number { value: 128, min: 0, max: 400, step: 2 });

    // Town-tile anchor mode
    h.area_state = ([0.0; 4], [42.0, 84.0], 4);
    let snap_pt = Snapshot::read(&mut h);
    assert!(!snap_pt.area_is_rectangle);
    assert_eq!(snap_pt.area_props.len(), 2);
    assert_eq!(snap_pt.area_props[0].value, PropertyValue::Number { value: 42, min: 0, max: 400, step: 2 });
    assert_eq!(snap_pt.area_props[1].value, PropertyValue::Number { value: 84, min: 0, max: 400, step: 2 });

    // No area selected -> empty area_props and live status from no-area label
    let mut no_area = FakeTriggersHost::with_strings();
    no_area.active_sub = Some(4);
    no_area.visible.insert(CTL_AREA_NO_SELECTION_LABEL);
    no_area.labels.insert(CTL_AREA_NO_SELECTION_LABEL, "No Area Selected".into());
    let snap_empty = Snapshot::read(&mut no_area);
    assert!(snap_empty.area_props.is_empty());
    assert_eq!(snap_empty.status_text, "No Area Selected");

    // 2. GameAttribute condition reads live hour slider + min/max edits + string table labels
    let mut g = FakeTriggersHost::with_strings();
    g.visible.insert(CTL_CONDITION_TYPE_COMBO);
    g.selections.insert(CTL_CONDITION_TYPE_COMBO, 4); // GameAttribute
    g.checked.insert(CTL_CONDITION_CHECK_2);
    g.labels.insert(CTL_CONDITION_NUM_EDIT, "60".into());
    g.labels.insert(CTL_CONDITION_NUM_EDIT_1, "300".into());
    g.sliders.insert(CTL_CONDITION_HOUR_SLIDER, 14);
    g.strings.insert(30399, "Stunde mindestens".into());
    g.strings.insert(30304, "Neu".into());
    let gsnap = Snapshot::read(&mut g);
    assert_eq!(gsnap.condition_type, ConditionType::GameAttribute);
    assert_eq!(gsnap.new_label, "Neu");
    assert_eq!(gsnap.condition_props[3].value, PropertyValue::Number { value: 60, min: 0, max: 36000, step: 15 });
    assert_eq!(gsnap.condition_props[4].value, PropertyValue::Number { value: 300, min: 0, max: 36000, step: 15 });
    assert_eq!(gsnap.condition_props[6].label, "Stunde mindestens");
    assert_eq!(gsnap.condition_props[6].value, PropertyValue::Number { value: 14, min: 0, max: 23, step: 1 });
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
    let mut sample = FakeTriggersHost::sample();
    let mut snap = Snapshot::read(&mut sample);
    snap.entry_tree = vec![
        TreeNode::branch(1, "Intro Victory", true, vec![TreeNode::leaf(101, "IF: Food >= 500")]),
        TreeNode::leaf(2, "Spawn Raiders"),
    ];
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snap);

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
    assert_eq!(screen.update(Message::ToggleHideUi), vec![Action::TriggerControl(CTL_HIDE_UI_CHECKBOX)]);
    assert!(screen.snapshot().ui_hidden);
    assert_eq!(screen.update(Message::ToggleHideUi), vec![Action::TriggerControl(CTL_HIDE_UI_CHECKBOX)]);
    assert!(!screen.snapshot().ui_hidden);
}

#[test]
fn update_dispatches_condition_effect_object_and_area_events() {
    let mut sample = FakeTriggersHost::sample();
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut sample));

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
    let mut empty = FakeTriggersHost::with_strings();
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut empty));

    for size in [SIZE, Size::new(1920.0, 1080.0)] {
        let rects = screen.hit_rects(size);
        assert_eq!(rects.len(), 1);
        // Bottom workbench captures input
        assert!(is_point_over_triggers_ui(Point::new(size.width * 0.5, size.height * 0.70), &rects));
        // Entire upper 3D viewport (y < 447/768) is completely transparent for map unit/area picking
        assert!(!is_point_over_triggers_ui(Point::new(size.width * 0.5, size.height * 0.02), &rects));
        assert!(!is_point_over_triggers_ui(Point::new(size.width * 0.5, size.height * 0.25), &rects));
        assert!(!is_point_over_triggers_ui(Point::new(size.width * 0.2, size.height * 0.35), &rects));
        assert!(!is_point_over_triggers_ui(Point::new(size.width * 0.85, size.height * 0.15), &rects));
    }

    screen.update(Message::ToggleHideUi);
    let hidden = screen.hit_rects(SIZE);
    // `editor_events.rs:575`: unchecking Hide UI expands the 3D viewport to 0..606, hiding the upper trigger
    // workbench (447..606) while keeping the bottom panel (606..768) and minimap visible.
    assert_eq!(hidden.len(), 2);
    assert!(is_point_over_triggers_ui(Point::new(859.0, 728.0), &hidden));
    assert!(!is_point_over_triggers_ui(Point::new(SIZE.width * 0.95, SIZE.height * 0.02), &hidden));
    assert!(!is_point_over_triggers_ui(Point::new(SIZE.width * 0.5, 520.0), &hidden));
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let chk = probed.iter().find(|p| p.key == "et_chk_hide_ui").expect("hidden mode draws et_chk_hide_ui");
    assert_eq!(chk.label, "Hide UI");
    assert!(!probed.iter().any(|p| p.key == "et_entry_tree"), "upper trigger workbench must be hidden");
}

// =====================================================================================================================
// Level 2 & 3: Simulator Interaction, Probe Discovery & Golden CPU Snapshots
// =====================================================================================================================

#[test]
fn simulator_clicks_tabs_toolbar_and_probes_all_sub_screens() {
    theme::load_test_fonts();
    let mut sample = FakeTriggersHost::sample();
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut sample));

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
        "et_entry_tree",
        "et_btn_new",
        "et_trigger_props",
        "et_trigger_statement",
        "et_cond_op_0",
        "et_eff_op_0",
    ] {
        assert!(keys.contains(&expected), "missing probe key `{expected}` in {keys:?}");
    }

    // Click Condition tab via Simulator
    {
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click("Condition").expect("Condition tab button");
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

    // Switch to Conditions, open the Condition Type combo box, and click Chat Message Contains
    screen.update(Message::SelectSubScreen(TriggerSubScreen::Conditions));
    {
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click("Player-Attribute").expect("Condition Type combo box");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::ToggleCombo(CTL_CONDITION_TYPE_COMBO)), "got {msgs:?}");
    }
    screen.update(Message::ToggleCombo(CTL_CONDITION_TYPE_COMBO));
    {
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click("Chat Message Contains").expect("Chat Message Contains option");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::SelectConditionType(ConditionType::ChatMessage)), "got {msgs:?}");
    }

    // Switch to Effects & Actions and verify palette + property grid probes
    screen.update(Message::SelectSubScreen(TriggerSubScreen::Effects));
    let probed_eff = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let eff_keys: Vec<&str> = probed_eff.iter().map(|p| p.key).collect();
    assert!(eff_keys.contains(&"et_action_palette"));
    assert!(eff_keys.contains(&"et_effect_props"));

    // Switch to Areas and click Center Camera On Area
    screen.update(Message::SelectSubScreen(TriggerSubScreen::Areas));
    {
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click("Center Camera On Area").expect("Center Camera On Area button");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::CenterCameraOnArea), "got {msgs:?}");
    }
}

#[test]
fn golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs() {
    theme::load_test_fonts();
    let mut sample = FakeTriggersHost::sample();
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut sample));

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

#[test]
fn trigger_toolbar_events_match_toolkit_constants() {
    let mut sample = FakeTriggersHost::sample();
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut sample));
    let actions = screen.update(Message::EntryToolbar(EntryToolbarOp::New));
    assert!(actions.iter().any(
        |a| matches!(a, Action::ScenarioEvent(ev) if *ev == crate::screens::scenario_editor::EE_SCREENS_SE_NEW_ENTRY)
    ));
    let actions = screen.update(Message::EntryToolbar(EntryToolbarOp::Delete));
    assert!(actions.iter().any(
        |a| matches!(a, Action::ScenarioEvent(ev) if *ev == crate::screens::scenario_editor::EE_SCREENS_SE_DELETE_ENTRY)
    ));
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let mut sample = FakeTriggersHost::sample();
    let screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut sample));
    for viewport in crate::iced_ui::golden::LAYOUT_VIEWPORTS {
        let mut renderer = Cpu::new(Font::DEFAULT, Pixels(16.0));
        let probed = ee_iced::probe::probe(screen.view::<Cpu>(viewport), viewport, &mut renderer);
        assert!(!probed.is_empty());
        for p in &probed {
            let b = p.bounds;
            assert!(b.width > 0.0 && b.height > 0.0, "{} non-positive {b:?}", p.key);
            assert!(
                b.x >= -1.0
                    && b.y >= -1.0
                    && b.x + b.width <= viewport.width + 1.0
                    && b.y + b.height <= viewport.height + 1.0,
                "{} out of bounds {b:?} at {viewport:?}",
                p.key
            );
        }
    }
}

#[test]
fn hide_ui_checkbox_dispatches_roundtrips_and_matches_toolkit_checked_state() {
    use iced_core::renderer::Headless;
    theme::load_test_fonts();
    let render_rgba = |s: &EditorTriggersScreen| -> Vec<u8> {
        let mut r = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
        let mut elem = s.view::<Cpu>(SIZE);
        let mut tree = iced_core::widget::Tree::new(&elem);
        let node = elem.as_widget_mut().layout(&mut tree, &r, &iced_core::layout::Limits::new(Size::ZERO, SIZE));
        let viewport = Rectangle::with_size(SIZE);
        elem.as_widget().draw(
            &tree,
            &mut r,
            &Theme::Dark,
            &iced_core::renderer::Style { text_color: Color::WHITE },
            iced_core::Layout::new(&node),
            iced_core::mouse::Cursor::Unavailable,
            &viewport,
        );
        r.screenshot(iced_core::Size::new(SIZE.width as u32, SIZE.height as u32), 1.0, Color::BLACK)
    };

    let mut host = FakeTriggersHost::sample();
    let mut assets = synthetic_assets();
    assets.chrome.controls.checkbox.checked = iced_core::image::Handle::from_rgba(2, 2, [0, 220, 0, 255].repeat(4));
    assets.chrome.controls.checkbox.unchecked = iced_core::image::Handle::from_rgba(2, 2, [220, 0, 0, 255].repeat(4));

    let mut screen = EditorTriggersScreen::new(assets, Snapshot::read(&mut host));
    assert!(!screen.snapshot().ui_hidden);

    // 1. Visible mode: checked (green) sprite at (849, 718, 20x20), clicking emits ToggleHideUi.
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed_vis = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let chk_vis = probed_vis.iter().find(|p| p.key == "et_chk_hide_ui").expect("visible mode draws et_chk_hide_ui");
    assert!((chk_vis.bounds.x - 849.0).abs() < 1.0 && (chk_vis.bounds.y - 718.0).abs() < 1.0);
    assert!((chk_vis.bounds.width - 20.0).abs() < 1.0 && (chk_vis.bounds.height - 20.0).abs() < 1.0);

    let px_vis = render_rgba(&screen);
    let idx = (728 * 1024 + 859) * 4;
    assert!(px_vis[idx + 1] > 180 && px_vis[idx] < 50, "visible Hide UI should render checked (green) sprite");

    let mut ui_vis: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui_vis.point_at(chk_vis.bounds.center());
    ui_vis.simulate(ee_iced::events::click_at(chk_vis.bounds.center()));
    assert_eq!(ui_vis.into_messages().collect::<Vec<_>>(), vec![Message::ToggleHideUi]);

    // 2. ToggleHideUi emits Action::TriggerControl(CTL_HIDE_UI_CHECKBOX); host unchecks & refresh_snapshot keeps ui_hidden=true.
    assert_eq!(screen.update(Message::ToggleHideUi), vec![Action::TriggerControl(CTL_HIDE_UI_CHECKBOX)]);
    assert!(screen.snapshot().ui_hidden);
    host.checked.remove(&CTL_HIDE_UI_CHECKBOX);
    screen.refresh_snapshot(Snapshot::read(&mut host));
    assert!(screen.snapshot().ui_hidden, "refresh_snapshot must keep ui_hidden=true once host unchecks box");

    // 3. Hidden mode: unchecked (red) sprite at (849, 718, 20x20), upper trigger workbench hidden, clicking emits ToggleHideUi.
    let probed_hid = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let chk_hid = probed_hid.iter().find(|p| p.key == "et_chk_hide_ui").expect("hidden mode draws et_chk_hide_ui");
    assert!(!probed_hid.iter().any(|p| p.key == "et_entry_tree"));
    let px_hid = render_rgba(&screen);
    assert!(px_hid[idx] > 180 && px_hid[idx + 1] < 50, "hidden Hide UI should render unchecked (red) sprite");

    let mut ui_hid: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui_hid.point_at(chk_hid.bounds.center());
    ui_hid.simulate(ee_iced::events::click_at(chk_hid.bounds.center()));
    assert_eq!(ui_hid.into_messages().collect::<Vec<_>>(), vec![Message::ToggleHideUi]);

    assert_eq!(screen.update(Message::ToggleHideUi), vec![Action::TriggerControl(CTL_HIDE_UI_CHECKBOX)]);
    host.checked.insert(CTL_HIDE_UI_CHECKBOX);
    screen.refresh_snapshot(Snapshot::read(&mut host));
    assert!(!screen.snapshot().ui_hidden);
}

#[test]
fn effect_palette_all_chip_resets_the_category_and_reads_the_string_table() {
    theme::load_test_fonts();
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.palette_all_label, "All");
    assert_eq!(snap.palette_filter_placeholder, "Filter...");
    assert_eq!(snap.palette_empty_label, "<NONE>");
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snap);

    // choosing an effect type narrows the palette to that type's category
    let _ = screen.update(Message::SelectEffectType(EffectType::Object));
    assert!(screen.action_category.is_some());

    // the "All" chip is drawn and clears the category
    let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let _ = ui.click("All").expect("the palette's All chip");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::ActionCategory(None)]);
    for m in msgs {
        assert!(screen.update(m).is_empty());
    }
    assert_eq!(screen.action_category, None);

    // a filter that matches nothing shows the table's <NONE>
    let _ = screen.update(Message::ActionFilter("zzzz-no-such-action".into()));
    let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui.find("<NONE>").expect("the palette's no-match line");
}

#[test]
fn hide_ui_reads_the_box_as_the_scenario_editor_does() {
    // shown and checked: panels shown; shown and unchecked: hidden; a hidden box (a sub-screen's Leave): shown
    for (visible, checked) in [(true, true), (true, false), (false, false), (false, true)] {
        let mut host = FakeTriggersHost::with_strings();
        if visible {
            host.visible.insert(CTL_HIDE_UI_CHECKBOX);
        }
        if checked {
            host.checked.insert(CTL_HIDE_UI_CHECKBOX);
        }
        let snap = Snapshot::read(&mut host);
        assert_eq!(snap.ui_hidden, scenario_editor::ui_hidden(visible, checked), "visible {visible} checked {checked}");
        assert_eq!(snap.ui_hidden, visible && !checked);
    }
}

// ---- P3-5b: the edit boxes, the detail lists and sliders, the toolbar

fn detail(id: u32, kind: DetailControlKind, rect: [f32; 4]) -> DetailControl {
    DetailControl {
        id,
        kind,
        rect,
        text: String::new(),
        checked: false,
        centered: false,
        lines: Vec::new(),
        selected: None,
        thumb: None,
    }
}

/// The sample with a detail edit box, a list and the hour slider shown on the condition sub-screen.
fn screen_with_details() -> EditorTriggersScreen {
    let mut sample = FakeTriggersHost::sample();
    let mut snap = Snapshot::read(&mut sample);
    let mut list = detail(CTL_OBJECT_UNIT_LIST, DetailControlKind::List, [400.0, 620.0, 600.0, 700.0]);
    list.lines = vec!["Town Center #1".into(), "Citizen #2".into(), "Clubman #3".into()];
    let mut edit = detail(0x910, DetailControlKind::Edit, [100.0, 620.0, 160.0, 640.0]);
    edit.text = "12".into();
    let mut slider = detail(0x942, DetailControlKind::Slider, [100.0, 660.0, 300.0, 680.0]);
    slider.thumb = Some([150, 660, 165, 680]);
    snap.detail_controls = vec![list, edit, slider];
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snap.clone());
    screen.set_snapshot(snap);
    screen
}

#[test]
fn edit_boxes_lists_and_sliders_reach_the_toolkit() {
    let mut screen = screen_with_details();
    assert_eq!(
        screen.update(Message::EditText { control: CTL_NAME_EDIT, text: "Ambush".into() }),
        vec![Action::SetEditText {
            control: CTL_NAME_EDIT,
            text: "Ambush".into(),
            commit_event: Some(EE_SCREENS_SE_SELECT_NAME)
        }]
    );
    assert_eq!(screen.snapshot().entry_name, "Ambush");
    assert_eq!(
        screen.update(Message::EditText { control: CTL_TEXT_EDIT, text: "at dawn".into() }),
        vec![Action::SetEditText { control: CTL_TEXT_EDIT, text: "at dawn".into(), commit_event: None }]
    );
    assert_eq!(
        screen.update(Message::EditText { control: 0x910, text: "40".into() }),
        vec![Action::SetEditText { control: 0x910, text: "40".into(), commit_event: None }]
    );
    // not an edit box
    assert_eq!(screen.update(Message::EditText { control: CTL_OBJECT_UNIT_LIST, text: "x".into() }), vec![]);
    assert_eq!(
        screen.update(Message::SelectDetailListLine { control: CTL_OBJECT_UNIT_LIST, line: 2 }),
        vec![Action::ClickListLine { control: CTL_OBJECT_UNIT_LIST, line: 2 }]
    );
    assert_eq!(screen.update(Message::SelectDetailListLine { control: CTL_OBJECT_UNIT_LIST, line: 3 }), vec![]);
    assert_eq!(
        screen.update(Message::SliderDrag { control: 0x942, x: 200, y: 670 }),
        vec![Action::SliderDragTo { control: 0x942, x: 200, y: 670 }]
    );
    assert_eq!(
        screen.update(Message::Toolbar(ToolbarAction::Test)),
        vec![Action::ScenarioEvent(crate::screens::scenario_editor::EE_SCREENS_SE_TEST_SCENARIO)]
    );
}

#[test]
fn simulator_clicks_a_list_line_drags_the_slider_and_types_a_box() {
    theme::load_test_fonts();
    let screen = screen_with_details();
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui.point_at(Point::new(155.0, 670.0));
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::ButtonPressed(iced_core::mouse::Button::Left))]);
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: Point::new(205.0, 670.0) })]);
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::ButtonReleased(iced_core::mouse::Button::Left))]);
    ui.point_at(Point::new(155.0, 630.0));
    ui.simulate(ee_iced::events::click_at(Point::new(155.0, 630.0)));
    ui.typewrite("5");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.contains(&Message::SliderDrag { control: 0x942, x: 200, y: 670 }), "{msgs:?}");
    assert!(msgs.contains(&Message::EditText { control: 0x910, text: "125".into() }), "{msgs:?}");
    // a list's line is a button
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    assert!(probed.iter().any(|p| p.key == "et_detail_slider"));
}

#[test]
fn golden_snapshot_of_the_live_detail_controls() {
    theme::load_test_fonts();
    let screen = screen_with_details();
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    check_snapshot(&mut ui, "editor_triggers_live_details");
}
