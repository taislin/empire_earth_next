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
    load_status: String,
    visible: BTreeSet<u32>,
    checked: BTreeSet<u32>,
    object_mode: Option<ObjectMode>,
    options: TriggerOptions,
    rows: TriggerRows,
    statement: Option<TriggerStatement>,
    draft: crate::screens::editor_tscreen::TriggerDraft,
    entries: crate::screens::editor_tscreen::TriggerEntries,
    area_state: TriggerArea,
    active_sub: Option<usize>,
    object_fields: ObjectFields,
    trigger_types: TriggerTypes,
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
            (30375, "Use Object"),
            (20538, "Family"),
            (30311, "Class"),
            (30313, "Min"),
            (30314, "Max"),
            (30315, "Dynamic"),
            (30316, "In Area"),
            (30317, "Visible By"),
            (30318, "Has State"),
            (30319, "Selected By"),
            (30320, "Has Attribute"),
            (30321, "Object Details"),
            (30322, "Selected Units"),
            (30323, "Select Area Type"),
            (30325, "Center Camera On Area"),
            (30326, "No Area Selected"),
            (30328, "The Trigger"),
            (30329, "Is On"),
            (30330, "Has Fired"),
            (30332, "Attribute"),
            (30335, "Amount"),
            (30337, "Use Amount"),
            (30336, "Use Player Attribute"),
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
            (30389, "Delay"),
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
            (30701, "Select Continent Tile"),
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
        h.entries.names = vec!["Intro Victory".into(), "Spawn Raiders".into(), "Camera Pan".into()].into();
        h.entries.selected = Some(0);
        h.draft.set(false, b"Intro Victory");
        h.draft.set(true, b"Checks victory resources");
        h.draft.compare_player_attribute = true; // The sample leaves Use Amount unchecked.
        h.options = TriggerOptions { duration: "5".into(), on: true, looping: true, ..Default::default() };
        h.visible.insert(CTL_HIDE_UI_CHECKBOX);
        h.checked.insert(CTL_HIDE_UI_CHECKBOX);
        h.rows.condition_names = vec!["<Player 1 Food >= 500>".into(), "<Player 1 Researched Bronze>".into()].into();
        h.rows.effect_names = vec!["<Give Player 1 250 Gold>".into(), "<Display Briefing Text>".into()].into();
        h.rows.conditions[0].operator = 1;
        h.rows.conditions[1].target = 1;
        h.rows.effects[0].operator = 1;
        h.rows.effects[1].target = 1;
        h.rows.effects[0].delay = "0".into();
        h.rows.effects[1].delay = "3".into();
        // Live effect actions & object units
        h.draft.effect_choices[0].lines =
            vec![b"Create Object".to_vec(), b"Modify Resource".to_vec(), b"Display Text".to_vec()].into();
        h.draft.effect_choices[0].select(0);
        h.object_fields.unit_labels = vec!["Town Center #1".into(), "Citizen #2".into()].into();
        h
    }
}

impl EditorTriggersHost for FakeTriggersHost {
    fn string(&mut self, id: u32) -> String {
        self.strings.get(&id).cloned().unwrap_or_default()
    }

    fn load_status(&mut self) -> String {
        self.load_status.clone()
    }

    fn object_mode(&mut self) -> Option<ObjectMode> {
        self.object_mode
    }
    fn ui_hidden(&mut self) -> bool {
        scenario_editor::ui_hidden(
            self.visible.contains(&CTL_HIDE_UI_CHECKBOX),
            self.checked.contains(&CTL_HIDE_UI_CHECKBOX),
        )
    }

    fn trigger_rows(&mut self) -> TriggerRows {
        self.rows.clone()
    }
    fn trigger_statement(&mut self) -> Option<TriggerStatement> {
        self.statement
    }
    fn trigger_options(&mut self) -> TriggerOptions {
        self.options.clone()
    }
    fn trigger_draft(&mut self) -> crate::screens::editor_tscreen::TriggerDraft {
        self.draft.clone()
    }
    fn trigger_entries(&mut self) -> crate::screens::editor_tscreen::TriggerEntries {
        self.entries.clone()
    }
    fn area_state(&mut self) -> TriggerArea {
        self.area_state
    }

    fn trigger_types(&mut self) -> TriggerTypes {
        self.trigger_types
    }
    fn object_fields(&mut self) -> ObjectFields {
        self.object_fields.clone()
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
fn effect_area_target_routes_both_selection_and_jump_to_its_own_page() {
    let mut h = FakeTriggersHost::sample();
    h.active_sub = Some(2);
    let targets = &mut h.draft.effect_targets;
    targets.pages[1] = 4;
    let target = &mut targets.choices[1];
    target.lines = vec![b"Town".to_vec(), b"Harbor".to_vec()].into();
    target.bounds = Some([405, 713, 580, 731]);
    target.select(1);
    let snapshot = Snapshot::read(&mut h);
    let control = CTL_EFFECT_SCEN_COMBO + 1;
    let field = snapshot.detail_controls.iter().find(|d| d.id == control).unwrap();
    assert_eq!(field.text, "Harbor");
    assert_eq!(field.selected, Some(1));
    assert_eq!(snapshot.effect_target_pages, [0, 4, 3, 4]);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snapshot);
    assert_eq!(screen.update(Message::SelectDetailCombo { control, line: 0 }), vec![Action::SetEffectTarget(1, 0)]);
}

#[test]
fn effect_choice_defaults_to_the_first_caption_without_storing_a_selection() {
    let mut h = FakeTriggersHost::sample();
    h.active_sub = Some(2);
    let choice = &mut h.draft.effect_choices[5];
    choice.lines = vec![b"Allied".to_vec(), b"Enemy".to_vec()].into();
    choice.bounds = Some([435, 713, 535, 731]);
    choice.select(u32::MAX);
    let snapshot = Snapshot::read(&mut h);
    let control = CTL_EFFECT_CHOICE + 1;
    let target = snapshot.detail_controls.iter().find(|d| d.id == control).unwrap();
    assert_eq!(target.lines, ["Allied", "Enemy"]);
    assert_eq!(target.text, "Allied");
    assert_eq!(target.selected, None);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snapshot);
    assert_eq!(screen.update(Message::SelectDetailCombo { control, line: 1 }), vec![Action::SetEffectChoice(5, 1)]);
}

#[test]
fn effect_player_picker_uses_its_own_groups_and_updates_the_other_player() {
    let mut h = FakeTriggersHost::sample();
    h.active_sub = Some(2);
    let picker = &mut h.draft.effect_players[1];
    picker.visible = true;
    picker.count = 2;
    picker.flags = 0x99;
    picker.origin = [405, 666];
    picker.set_player(8);
    picker.select(5);
    assert_eq!(picker.player(), 8);
    let snapshot = Snapshot::read(&mut h);
    let control = CTL_EFFECT_PLAYER_COMBO + 1;
    let target = snapshot.detail_controls.iter().find(|d| d.id == control).unwrap();
    assert_eq!(target.lines.len(), 5);
    assert_eq!(target.selected, Some(4));
    assert_eq!(target.rect, [405.0, 666.0, 579.0, 685.0]);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snapshot);
    assert_eq!(
        screen.update(Message::SelectDetailCombo { control, line: 2 }),
        vec![Action::SetEffectPlayer(TriggerPlayer::Other, 2)]
    );
}

#[test]
fn diplomacy_uses_both_player_lists_and_their_separate_selections() {
    let mut h = FakeTriggersHost::sample();
    h.active_sub = Some(1);
    h.trigger_types.condition = 5;
    h.draft.condition_players.count = Some(2);
    h.draft.condition_players.set_player(0, 1);
    h.draft.condition_players.set_player(1, 8);
    let snapshot = Snapshot::read(&mut h);
    let target = snapshot.detail_controls.iter().find(|d| d.id == CTL_CONDITION_PLAYER2_COMBO).unwrap();
    assert_eq!(target.lines.len(), 7);
    assert_eq!(target.selected, Some(6));
    assert_eq!(target.rect, [163.0, 666.0, 312.0, 685.0]);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snapshot);
    assert_eq!(
        screen.update(Message::SelectDetailCombo { control: CTL_CONDITION_PLAYER2_COMBO, line: 2 }),
        vec![Action::SetConditionPlayer(TriggerPlayer::Other, 2)]
    );
}

#[test]
fn trigger_attribute_dropdown_uses_the_draft_for_display_and_selection() {
    let mut h = FakeTriggersHost::sample();
    h.active_sub = Some(1);
    h.trigger_types.condition = 4;
    h.draft.condition_trigger.names = vec![b"Intro".to_vec(), b"Next".to_vec()].into();
    h.draft.condition_trigger.select(1);
    let snapshot = Snapshot::read(&mut h);
    let target = snapshot.detail_controls.iter().find(|d| d.id == CTL_CONDITION_SCEN_COMBO).unwrap();
    assert_eq!(target.text, "Next");
    assert_eq!(target.lines, ["Intro", "Next"]);
    assert_eq!(target.selected, Some(1));
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snapshot);
    assert_eq!(
        screen.update(Message::SelectDetailCombo { control: CTL_CONDITION_SCEN_COMBO, line: 0 }),
        vec![Action::SetConditionTrigger(0)]
    );
}

#[test]
fn the_amount_and_elapsed_time_controls_follow_the_selected_condition() {
    let mut h = FakeTriggersHost::sample();
    h.active_sub = Some(1);
    h.trigger_types.condition = 2;
    h.draft.set_number(0, "456");
    h.draft.choices[1] =
        crate::screens::editor_tscreen::ConditionChoice::new([b"=".to_vec(), b">".to_vec()], [297, 646, 347, 664]);
    h.draft.choices[1].select(0);
    h.draft.compare_player_attribute = false;
    let snapshot = Snapshot::read(&mut h);
    let field = snapshot.detail_controls.iter().find(|d| d.id == CTL_CONDITION_NUM_EDIT).unwrap();
    assert_eq!(field.rect, [506.0, 646.0, 565.0, 665.0]);
    assert_eq!(field.text, "456");
    let mut radio = EditorTriggersScreen::new(synthetic_assets(), snapshot);
    assert_eq!(
        radio.update(Message::SelectDetailCombo { control: CTL_CONDITION_COMBO_1, line: 1 }),
        vec![Action::SetConditionChoice(1, 1)]
    );
    assert_eq!(
        radio.update(Message::ClickDetailControl(CTL_CONDITION_USE_ATTR)),
        vec![Action::CompareConditionPlayer(true)]
    );
    h.draft.compare_player_attribute = true;
    let details = Snapshot::read(&mut h).detail_controls;
    assert!(details.iter().any(|d| d.id == CTL_CONDITION_USE_ATTR && d.checked));
    assert!(details.iter().any(|d| d.id == CTL_CONDITION_USE_AMOUNT && !d.checked));
    assert!(!Snapshot::read(&mut h).detail_controls.iter().any(|d| d.id == CTL_CONDITION_NUM_EDIT));
    h.trigger_types.condition = 6;
    let mut game = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut h));
    assert_eq!(
        game.update(Message::ClickDetailControl(CTL_CONDITION_CHECK_1)),
        vec![Action::SetConditionCheck(1, true)]
    );
    assert!(!game.snapshot.detail_controls.iter().any(|d| d.id == CTL_CONDITION_NUM_EDIT));
    h.draft.condition_checks[1] = true;
    h.draft.condition_checks[2] = true;
    h.draft.hour.set(23);
    let snapshot = Snapshot::read(&mut h);
    let hour = snapshot.detail_controls.iter().find(|c| c.id == CTL_CONDITION_HOUR_SLIDER).unwrap();
    assert_eq!(hour.thumb, Some([574, 668, 593, 687]));
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut h));
    assert_eq!(
        screen.update(Message::EditText { control: CTL_CONDITION_NUM_EDIT_1, text: "1234567".into() }),
        vec![Action::SetConditionNumber(1, "123456".into())]
    );
    assert_eq!(
        screen.update(Message::EditText { control: CTL_CONDITION_NUM_EDIT, text: "".into() }),
        vec![Action::SetConditionNumber(0, String::new())]
    );
}

#[test]
fn condition_chat_uses_the_draft_and_commits_only_on_enter() {
    let mut h = FakeTriggersHost::sample();
    h.active_sub = Some(1);
    h.trigger_types.condition = 7;
    h.draft.set_chat(b"hello\nignored");
    let snap = Snapshot::read(&mut h);
    let field = snap.detail_controls.iter().find(|d| d.id == CTL_CONDITION_CHAT_EDIT).unwrap();
    assert_eq!(field.text, "hello");
    assert_eq!(field.rect, [14.0, 641.0, 304.0, 661.0]);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snap);
    assert_eq!(
        screen.update(Message::EditText { control: CTL_CONDITION_CHAT_EDIT, text: "a".repeat(256) }),
        vec![Action::SetConditionChat("a".repeat(255))]
    );
    assert_eq!(screen.update(Message::CommitConditionChat), vec![Action::ScenarioEvent(EE_SCREENS_SE_SELECT_NAME)]);
}

#[test]
fn the_condition_preview_ends_when_the_host_publishes_the_selected_page() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    host.draft.effect_sliders[0].visible = true;
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert!(screen.snapshot().detail_controls.iter().any(|control| control.id == 0x9a6));
    screen.update(Message::SelectSubScreen(TriggerSubScreen::Conditions));
    assert!(screen.snapshot().detail_controls.is_empty());
    assert!(screen.snapshot().condition_preview.is_some());
    assert!(screen.update(Message::PropertyChanged(PropertyChange::Toggle(4, false))).is_empty());
    host.active_sub = Some(1);
    host.trigger_types.condition = 6;
    host.draft.condition_checks[2] = true;
    host.draft.hour.set(14);
    screen.refresh_snapshot(Snapshot::read(&mut host));
    assert!(screen.snapshot().condition_preview.is_none());
    assert!(screen.snapshot().detail_controls.iter().any(|c| c.id == CTL_CONDITION_HOUR_SLIDER));
    host.entries.selected = None;
    screen.refresh_snapshot(Snapshot::read(&mut host));
    assert!(screen.snapshot().detail_controls.is_empty());
    assert!(screen.snapshot().condition_preview.is_none());
}

#[test]
fn built_in_types_hide_the_entry_controls_only_on_their_own_page() {
    let mut h = FakeTriggersHost::sample();
    h.trigger_types = TriggerTypes { condition: 0, effect: 0 };
    for page in [1, 2] {
        h.active_sub = Some(page);
        let snap = Snapshot::read(&mut h);
        assert!(snap.built_in_entry);
        assert!(!snap.duplicate_visible && !snap.delete_visible);
    }
    h.active_sub = Some(3);
    assert!(!Snapshot::read(&mut h).built_in_entry);
}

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

    for (page, expected) in [(1, TriggerSubScreen::Conditions), (2, TriggerSubScreen::Effects)] {
        let mut h = FakeTriggersHost::with_strings();
        h.active_sub = Some(page);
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
    hidden_host.load_status = "unrelated status".into();
    assert_eq!(Snapshot::read(&mut hidden_host).hide_ui_label, "Hide UI");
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
    h.area_state = TriggerArea { rectangle: [12.0, 24.0, 96.0, 128.0], has_rectangle: true, ..Default::default() };
    h.load_status = "Scenario Ready".into();
    let snap = Snapshot::read(&mut h);
    assert_eq!(snap.status_text, "Scenario Ready");
    assert_eq!(snap.area_props.len(), 4);
    assert_eq!(snap.area_props[0].value, PropertyValue::Number { value: 12, min: 0, max: 400, step: 2 });
    assert_eq!(snap.area_props[1].value, PropertyValue::Number { value: 24, min: 0, max: 400, step: 2 });
    assert_eq!(snap.area_props[2].value, PropertyValue::Number { value: 96, min: 0, max: 400, step: 2 });
    assert_eq!(snap.area_props[3].value, PropertyValue::Number { value: 128, min: 0, max: 400, step: 2 });

    // Selecting point mode before placing an anchor clears every flag. A stale combo must not override it.
    h.area_state = TriggerArea { mode: AreaMode::ContinentTile, ..Default::default() };
    assert_eq!(Snapshot::read(&mut h).area_mode, AreaMode::ContinentTile);

    // Town-tile anchor mode
    h.area_state = TriggerArea { mode: AreaMode::TownTile, point: [42.0, 84.0], has_point: true, ..Default::default() };
    let snap_pt = Snapshot::read(&mut h);
    assert_eq!(snap_pt.area_mode, AreaMode::TownTile);
    assert_eq!(snap_pt.area_mode_labels, ["Select Rectangular Area", "Select Continent Tile", "Select Town Tile"]);
    assert_eq!(snap_pt.area_props.len(), 2);
    assert_eq!(snap_pt.area_props[0].value, PropertyValue::Number { value: 42, min: 0, max: 400, step: 2 });
    assert_eq!(snap_pt.area_props[1].value, PropertyValue::Number { value: 84, min: 0, max: 400, step: 2 });

    // No area selected -> empty area_props and live status from no-area label
    let mut no_area = FakeTriggersHost::with_strings();
    no_area.active_sub = Some(4);
    no_area.area_state.no_selection_visible = true;
    let snap_empty = Snapshot::read(&mut no_area);
    assert!(snap_empty.area_props.is_empty());
    assert_eq!(snap_empty.status_text, "No Area Selected");

    // 2. GameAttribute condition reads live hour slider + min/max edits + string table labels
    let mut g = FakeTriggersHost::sample();
    g.active_sub = Some(1);
    g.trigger_types.condition = 6; // GameAttribute
    g.draft.condition_checks[1] = true;
    g.draft.condition_checks[2] = true;
    g.draft.condition_numbers = ["60".into(), "300".into()];
    g.draft.hour.set(14);
    g.strings.insert(30399, "Stunde mindestens".into());
    g.strings.insert(30304, "Neu".into());
    let gsnap = Snapshot::read(&mut g);
    assert_eq!(gsnap.condition_type, ConditionType::GameAttribute);
    assert_eq!(gsnap.new_label, "Neu");
    let field = |id| gsnap.detail_controls.iter().find(|c| c.id == id).unwrap();
    assert_eq!(field(CTL_CONDITION_NUM_EDIT).text, "60");
    assert_eq!(field(CTL_CONDITION_NUM_EDIT_1).text, "300");
    assert_eq!(field(CTL_CONDITION_CHECK_2).text, "Stunde mindestens");
    assert_eq!(field(CTL_CONDITION_HOUR_SLIDER).thumb, Some([542, 668, 561, 687]));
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
    assert_eq!(screen.update(Message::TreeSelect(2)), vec![Action::ChooseEntry(1)]);
    assert_eq!(screen.snapshot().selected_entry, Some(2));
    assert!(screen.snapshot().entry_tree[0].expanded);
    assert!(screen.update(Message::TreeToggle(1)).is_empty());
    assert!(!screen.snapshot().entry_tree[0].expanded);

    // Trigger properties: name, description, timer toggle
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Text(1, "Siege Begin".into()))),
        vec![Action::SetTriggerName("Siege Begin".into())]
    );
    assert_eq!(screen.snapshot().entry_name, "Siege Begin");
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Text(2, "Starts wave 1".into()))),
        vec![Action::SetTriggerDescription("Starts wave 1".into())]
    );
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Toggle(4, true))),
        vec![Action::SetTriggerFlag(TriggerFlag::Timer, true)]
    );

    // Trigger statement builder: NOT, operator cycle, step, remove
    assert_eq!(screen.update(Message::ToggleConditionNot(0)), vec![Action::EditClause(ClauseEdit::Negate(0, true))]);
    assert!(screen.snapshot().trigger_conditions[0].negated);
    assert_eq!(
        screen.update(Message::CycleConditionOperator(0)),
        vec![Action::EditClause(ClauseEdit::Operator(EE_SCREENS_SETR_FIRST_CONDITION_OPERATOR, 2))]
    );
    assert_eq!(screen.snapshot().trigger_conditions[0].operator, LogicalOp::Or);
    assert_eq!(screen.update(Message::StepConditions(1)), vec![Action::Statement(StatementAction::Step(1))]);
    assert_eq!(screen.snapshot().first_condition, 1);
    assert_eq!(screen.update(Message::StepConditions(-1)), vec![Action::Statement(StatementAction::Step(0))]);
    assert_eq!(
        screen.update(Message::RemoveConditionClause(1)),
        vec![Action::Statement(StatementAction::Remove(EE_SCREENS_SETR_REMOVE_SECOND_CONDITION))]
    );
    assert_eq!(screen.snapshot().trigger_conditions.len(), 1);

    assert_eq!(
        screen.update(Message::CycleEffectOperator(0)),
        vec![Action::EditClause(ClauseEdit::Operator(EE_SCREENS_SETR_FIRST_EFFECT_OPERATOR, 2))]
    );
    assert_eq!(screen.update(Message::StepEffects(1)), vec![Action::Statement(StatementAction::Step(3))]);
    assert_eq!(screen.update(Message::StepEffects(-1)), vec![Action::Statement(StatementAction::Step(2))]);
    assert_eq!(
        screen.update(Message::RemoveEffectClause(0)),
        vec![Action::Statement(StatementAction::Remove(EE_SCREENS_SETR_REMOVE_FIRST_EFFECT))]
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
        vec![Action::ShowTab(TriggerSubScreen::Conditions)]
    );
    assert_eq!(
        screen.update(Message::SelectConditionType(ConditionType::PlayerTechnology)),
        vec![Action::SelectTriggerType(TypeChoice::Condition(3))]
    );
    screen.update(Message::SelectConditionType(ConditionType::PlayerAttribute));
    assert_eq!(
        screen.update(Message::ClickDetailControl(CTL_CONDITION_USE_ATTR)),
        vec![Action::CompareConditionPlayer(true)]
    );

    // Effects & Actions sub-screen
    assert_eq!(
        screen.update(Message::SelectSubScreen(TriggerSubScreen::Effects)),
        vec![Action::ShowTab(TriggerSubScreen::Effects)]
    );
    assert_eq!(
        screen.update(Message::SelectEffectType(EffectType::Object)),
        vec![Action::SelectTriggerType(TypeChoice::Effect(1))]
    );
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Toggle(2, false))),
        vec![Action::ChooseEffectRadio(1)]
    );
    screen.update(Message::SelectEffectType(EffectType::Media));
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Toggle(2, true))),
        vec![Action::ChooseEffectRadio(0)]
    );
    assert_eq!(screen.update(Message::SelectAction(9)), vec![Action::SetEffectChoice(0, 9)]);
    assert_eq!(screen.snapshot().selected_action, Some(9));
    assert!(screen.update(Message::ActionCategory(Some("Media".into()))).is_empty());
    assert!(screen.update(Message::ActionFilter("Display".into())).is_empty());

    // Objects sub-screen
    assert_eq!(
        screen.update(Message::SelectSubScreen(TriggerSubScreen::Objects)),
        vec![Action::ShowTab(TriggerSubScreen::Objects)]
    );
    assert_eq!(
        screen.update(Message::SetObjectSelectOnMap(false)),
        vec![Action::SetObjectMode(ObjectMode::Specification)]
    );
    assert_eq!(
        screen.update(Message::PropertyChanged(PropertyChange::Toggle(4, true))),
        vec![Action::CycleObjectFilter(ObjectFilter::Area)]
    );
    assert_eq!(screen.update(Message::SelectMapUnit(1)), vec![Action::SelectObjectUnit(1)]);
    assert_eq!(screen.update(Message::SelectMapUnit(2)), vec![]);

    // Areas sub-screen
    assert_eq!(
        screen.update(Message::SelectSubScreen(TriggerSubScreen::Areas)),
        vec![Action::ShowTab(TriggerSubScreen::Areas)]
    );
    for mode in AreaMode::ALL {
        assert_eq!(screen.update(Message::SetAreaMode(mode)), vec![Action::SetAreaMode(mode)]);
        assert_eq!(screen.snapshot.area_mode, mode);
    }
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
        let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
        assert!(msgs.contains(&Message::SelectSubScreen(TriggerSubScreen::Conditions)), "got {msgs:?}");
    }

    // Click New entry button via Simulator
    {
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click("New").expect("New button");
        let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
        assert!(msgs.contains(&Message::EntryToolbar(EntryToolbarOp::New)), "got {msgs:?}");
    }

    // Switch to Conditions, open the Condition Type combo box, and click Chat Message Contains
    screen.update(Message::SelectSubScreen(TriggerSubScreen::Conditions));
    {
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click("Player-Attribute").expect("Condition Type combo box");
        let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
        assert!(msgs.contains(&Message::ToggleCombo(CTL_CONDITION_TYPE_COMBO)), "got {msgs:?}");
    }
    screen.update(Message::ToggleCombo(CTL_CONDITION_TYPE_COMBO));
    {
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click("Chat Message Contains").expect("Chat Message Contains option");
        let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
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
        let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
        assert!(msgs.contains(&Message::CenterCameraOnArea), "got {msgs:?}");
    }
    for (mode, text) in [(AreaMode::ContinentTile, "Select Continent Tile"), (AreaMode::TownTile, "Select Town Tile")] {
        screen.update(Message::ToggleCombo(CTL_AREA_MODE_COMBO));
        let mut ui = Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let _ = ui.click(text).expect("area anchor mode");
        let msgs: Vec<_> = ui.into_messages().collect();
        assert!(msgs.contains(&Message::SetAreaMode(mode)), "got {msgs:?}");
        screen.update(Message::SetAreaMode(mode));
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
    assert_eq!(
        ui_vis.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect::<Vec<_>>(),
        vec![Message::ToggleHideUi]
    );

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
    assert_eq!(
        ui_hid.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect::<Vec<_>>(),
        vec![Message::ToggleHideUi]
    );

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
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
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
fn edit_boxes_lists_and_sliders_dispatch_their_actions() {
    let mut screen = screen_with_details();
    assert_eq!(
        screen.update(Message::EditText { control: CTL_NAME_EDIT, text: "Ambush".into() }),
        vec![Action::SetTriggerName("Ambush".into())]
    );
    assert_eq!(screen.snapshot().entry_name, "Ambush");
    assert_eq!(
        screen.update(Message::EditText { control: CTL_TEXT_EDIT, text: "at dawn".into() }),
        vec![Action::SetTriggerDescription("at dawn".into())]
    );
    assert_eq!(
        screen.update(Message::EditText { control: 0x910, text: "40".into() }),
        vec![Action::SetConditionNumber(0, "40".into())]
    );
    // not an edit box
    assert_eq!(screen.update(Message::EditText { control: CTL_OBJECT_UNIT_LIST, text: "x".into() }), vec![]);
    assert_eq!(
        screen.update(Message::SelectDetailListLine { control: CTL_OBJECT_UNIT_LIST, line: 2 }),
        vec![Action::SelectObjectUnit(2)]
    );
    assert_eq!(
        screen.update(Message::SelectDetailListLine { control: CTL_OBJECT_UNIT_LIST, line: 2 }),
        vec![Action::SelectObjectUnit(2)]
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
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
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

#[test]
fn trigger_flags_and_timer_are_driven_by_the_draft() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(0);
    host.options.visible = true;
    host.checked.insert(CTL_TRIGGER_TIMER);
    let snapshot = Snapshot::read(&mut host);
    assert!(snapshot.detail_controls.iter().all(|dc| dc.id != CTL_TRIGGER_DURATION));
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snapshot);
    assert_eq!(
        screen.update(Message::ClickDetailControl(CTL_TRIGGER_TIMER)),
        vec![Action::SetTriggerFlag(TriggerFlag::Timer, true)]
    );
    host.options.timer = true;
    let snapshot = Snapshot::read(&mut host);
    let duration = snapshot.detail_controls.iter().find(|dc| dc.id == CTL_TRIGGER_DURATION).unwrap();
    assert_eq!(duration.text, "5");
    assert_eq!(duration.rect, [349.0, 557.0, 408.0, 576.0]);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snapshot);
    assert_eq!(
        screen.update(Message::EditText { control: CTL_TRIGGER_DURATION, text: "12".into() }),
        vec![Action::SetTriggerDuration("12".into())]
    );
    for (control, flag, value) in [
        (CTL_TRIGGER_TIMER, TriggerFlag::Timer, false),
        (CTL_TRIGGER_LOOPING, TriggerFlag::Looping, false),
        (CTL_TRIGGER_IS_ON, TriggerFlag::On, false),
        (CTL_TRIGGER_CINEMATIC, TriggerFlag::Cinematic, true),
    ] {
        assert_eq!(screen.update(Message::ClickDetailControl(control)), vec![Action::SetTriggerFlag(flag, value)]);
    }
    host.active_sub = Some(1);
    let snapshot = Snapshot::read(&mut host);
    assert!(snapshot.detail_controls.iter().all(|dc| dc.id != CTL_TRIGGER_TIMER));
}

#[test]
fn statement_buttons_and_row_names_follow_the_visible_clause_window() {
    use crate::screens::editor_trigger::ClauseWindow;
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(0);
    host.statement = Some(TriggerStatement {
        conditions: ClauseWindow { first: 1, count: 4 },
        effects: ClauseWindow { first: 0, count: 1 },
    });
    let snap = Snapshot::read(&mut host);
    let item = |id| snap.detail_controls.iter().find(|d| d.id == id);
    assert_eq!(item(0x9e4).unwrap().text, "Condition 1");
    assert_eq!(item(0x9e5).unwrap().text, "Condition 2");
    assert_eq!(item(0x9e6).unwrap().text, "Effect 0");
    assert!(item(0x9e7).is_none());
    assert!(item(0x9da).is_none());
    assert_eq!(item(0x9d9).unwrap().text, "Del Condition 2");
    assert_eq!(item(0x9d9).unwrap().rect, [296.0, 616.0, 410.0, 635.0]);
    assert_eq!(item(CTL_TRIGGER_COND_NEXT).unwrap().text, ">");
    assert_eq!(item(CTL_TRIGGER_COND_PREV).unwrap().text, "<");
    assert!(item(CTL_TRIGGER_EFF_NEXT).is_none());
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snap);
    assert_eq!(
        screen.update(Message::ClickDetailControl(0x9d9)),
        vec![Action::Statement(StatementAction::Remove(0x9d9))]
    );
    assert_eq!(
        screen.update(Message::ClickDetailControl(CTL_TRIGGER_COND_PREV)),
        vec![Action::Statement(StatementAction::Step(0))]
    );
}

#[test]
fn statement_edits_use_the_visible_operators_and_targets() {
    use crate::screens::editor_trigger::ClauseWindow;
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(0);
    host.statement = Some(TriggerStatement {
        conditions: ClauseWindow { first: 1, count: 3 },
        effects: ClauseWindow { first: 0, count: 1 },
    });
    let snap = Snapshot::read(&mut host);
    let item = |id| snap.detail_controls.iter().find(|d| d.id == id);
    assert_eq!(item(0x9cf).unwrap().selected, Some(1));
    assert_eq!(item(0x9d0).unwrap().selected, Some(0));
    assert_eq!(item(0x9d1).unwrap().selected, None);
    assert_eq!(item(0x9d1).unwrap().text, "End");
    assert_eq!(item(0x9d2).unwrap().text, "0");
    assert!(item(0x9d3).is_none());
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snap);
    assert_eq!(
        screen.update(Message::SelectDetailCombo { control: 0x9d1, line: 1 }),
        vec![Action::EditClause(ClauseEdit::Select(0x9d1, 1))]
    );
    assert_eq!(
        screen.update(Message::ClickDetailControl(0x9cd)),
        vec![Action::EditClause(ClauseEdit::Negate(1, true))]
    );
    assert_eq!(
        screen.update(Message::EditText { control: 0x9d2, text: "8".into() }),
        vec![Action::EditClause(ClauseEdit::Delay(0, "8".into()))]
    );
    assert_eq!(screen.update(Message::JumpToEntry(1, 2)), vec![Action::JumpToEntry(1, 2)]);
}

#[test]
fn object_mode_radios_follow_selection_and_share_the_model_action() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(3);
    host.object_mode = Some(ObjectMode::Specification);
    let snap = Snapshot::read(&mut host);
    let radios = &snap.detail_controls;
    assert_eq!(radios[0].rect, [329.0, 504.0, 528.0, 523.0]);
    assert_eq!(radios[1].text, "Object Specification");
    assert!(!radios[0].checked && radios[1].checked);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snap);
    assert_eq!(
        screen.update(Message::ClickDetailControl(CTL_OBJECT_UNITS_RADIO)),
        vec![Action::SetObjectMode(ObjectMode::Map)]
    );
    assert!(screen.snapshot.detail_controls[0].checked);
    assert!(!screen.snapshot.detail_controls[1].checked);
    host.entries.selected = None;
    assert!(Snapshot::read(&mut host).detail_controls.is_empty());
}

#[test]
fn object_category_fields_have_distinct_targets_and_captions() {
    let mut h = FakeTriggersHost::sample();
    let mut controls = Vec::new();
    for (id, y) in [(CTL_OBJECT_OWNER_COMBO, 474.0), (CTL_OBJECT_FAMILY, 512.0), (CTL_OBJECT_CLASS, 550.0)] {
        controls.push(DetailControl {
            id,
            rect: [589.0, y, 788.0, y + 19.0],
            kind: DetailControlKind::Combo,
            text: String::new(),
            checked: false,
            centered: false,
            lines: Vec::new(),
            selected: None,
            thumb: None,
        });
    }
    append_object_labels(&mut h, &mut controls);
    assert_eq!(controls.len(), 6);
    assert_eq!(controls[4].text, "Family");
    assert_eq!(controls[4].rect, [589.0, 496.0, 788.0, 511.0]);
    assert_eq!(controls[5].text, "Class");
    assert_eq!(controls[5].rect, [589.0, 534.0, 788.0, 549.0]);
    h.active_sub = Some(3);
    let mut snap = Snapshot::read(&mut h);
    snap.detail_controls = controls;
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snap);
    assert_eq!(
        screen.update(Message::SelectDetailCombo { control: CTL_OBJECT_FAMILY, line: 3 }),
        vec![Action::SetObjectCategory(ObjectCategory::Family, 3)]
    );
    assert_eq!(screen.snapshot.detail_controls[0].selected, None);
    assert_eq!(screen.snapshot.detail_controls[1].selected, Some(3));
}

#[test]
fn object_numeric_edits_and_flags_follow_the_model_and_are_visible_by_mode() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(3);
    host.object_mode = Some(ObjectMode::Map);
    assert!(!Snapshot::read(&mut host).detail_controls.iter().any(|d| d.id == CTL_OBJECT_MIN_EDIT));
    host.object_mode = Some(ObjectMode::Specification);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let item = screen.snapshot.detail_controls.iter().find(|d| d.id == CTL_OBJECT_MIN_EDIT).unwrap();
    assert_eq!(item.rect, [341.0, 583.0, 390.0, 604.0]);
    assert_eq!(
        screen.update(Message::EditText { control: CTL_OBJECT_MIN_EDIT, text: "123456".into() }),
        vec![Action::SetObjectNumber(ObjectNumber::Minimum, "12345".into())]
    );
    assert_eq!(
        screen.update(Message::ClickDetailControl(0x844)),
        vec![Action::SetObjectFlag(ObjectFlag::Dynamic, true)]
    );
    assert_eq!(screen.update(Message::CommitObjectCounts), vec![Action::CommitObjectCounts]);
}

#[test]
fn negated_filter_has_a_distinct_visual_state_and_cycles_to_off() {
    let mut h = FakeTriggersHost::sample();
    h.active_sub = Some(3);
    h.object_mode = Some(ObjectMode::Map);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut h));
    for filter in ObjectFilter::ALL {
        for next in [FilterState::On, FilterState::Negated, FilterState::Off] {
            assert_eq!(
                screen.update(Message::ClickDetailControl(filter.id())),
                vec![Action::CycleObjectFilter(filter)]
            );
            let c = screen.snapshot.detail_controls.iter().find(|c| c.id == filter.id()).unwrap();
            assert_eq!(c.kind, DetailControlKind::Filter(next));
            assert_eq!(c.checked, next != FilterState::Off);
        }
    }
}

#[test]
fn proximity_is_always_available_and_attribute_choices_follow_the_filter() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(3);
    host.object_mode = Some(ObjectMode::Map);
    host.strings.insert(29003, "Near".into());
    host.strings.insert(29104, "Wood".into());
    let mut snapshot = Snapshot::read(&mut host);
    let units = snapshot.detail_controls.iter().find(|c| c.id == CTL_OBJECT_UNIT_LIST).unwrap();
    assert_eq!(units.rect, [589.0, 474.0, 788.0, 603.0]);
    assert_eq!(units.lines, ["Town Center #1", "Citizen #2"]);
    assert!(!snapshot.detail_controls.iter().any(|c| c.id == 0x84b));
    let mut fields = ObjectFields { proximity: 2, attribute: 4, ..Default::default() };
    fields.filters[ObjectFilter::Attribute as usize] = FilterState::Negated;
    fields.filters[ObjectFilter::HasState as usize] = FilterState::On;
    fields.state_line = Some(3);
    snapshot.detail_controls.clear();
    append_object_fields(&mut host, &mut snapshot.detail_controls, true, &fields);
    for (id, label, count) in [(CTL_OBJECT_NEAR_MODE, "Near", 3), (0x84b, "Wood", 75), (0x851, "Fly", 24)] {
        let combo = snapshot.detail_controls.iter().find(|c| c.id == id).unwrap();
        assert_eq!(combo.text, label);
        assert_eq!(combo.lines.len(), count);
    }
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snapshot);
    assert_eq!(
        screen.update(Message::SelectDetailCombo { control: 0x84b, line: 2 }),
        vec![Action::SetObjectChoice(ObjectChoice::Attribute, 2)]
    );
}

#[test]
fn object_filters_preserve_the_two_directly_drawn_control_bounds() {
    let mut host = FakeTriggersHost::sample();
    let mut controls = Vec::new();
    append_object_fields(&mut host, &mut controls, true, &ObjectFields::default());
    let rect = |id| controls.iter().find(|control| control.id == id).unwrap().rect;
    assert_eq!(rect(CTL_OBJECT_NEAR_MODE), [27.0, 652.0, 107.0, 671.0]);
    assert_eq!(rect(ObjectFilter::Attribute.id()), [4.0, 688.0, 114.0, 708.0]);
    assert_eq!(rect(ObjectFilter::Near.id()), [4.0, 652.0, 25.0, 671.0]);
}

#[test]
fn player_selectors_use_their_own_categories_and_follow_mode_and_filter_visibility() {
    let mut h = FakeTriggersHost::sample();
    h.active_sub = Some(3);
    h.object_mode = Some(ObjectMode::Specification);
    h.strings.insert(29057, "Player %d".into());
    let mut snap = Snapshot::read(&mut h);
    assert!(!snap.detail_controls.iter().any(|c| matches!(c.id, 0x84f | 0x853)));
    let mut fields = ObjectFields { player_count: 2, player_lines: [Some(5), Some(3), Some(1)], ..Default::default() };
    fields.filters[ObjectFilter::VisibleBy as usize] = FilterState::On;
    fields.filters[ObjectFilter::SelectedBy as usize] = FilterState::Negated;
    snap.detail_controls.clear();
    append_object_fields(&mut h, &mut snap.detail_controls, false, &fields);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snap);
    for (control, role, count) in
        [(0x841, ObjectPlayer::Owner, 7), (0x84f, ObjectPlayer::VisibleBy, 5), (0x853, ObjectPlayer::SelectedBy, 3)]
    {
        let c = screen.snapshot.detail_controls.iter().find(|c| c.id == control).unwrap();
        assert_eq!(c.text, "Player 1");
        assert_eq!(c.lines.len(), count);
        assert_eq!(
            screen.update(Message::SelectDetailCombo { control, line: 2 }),
            vec![Action::SetObjectPlayer(role, 2)]
        );
    }
}

#[test]
fn reference_dropdowns_share_names_but_have_distinct_selections() {
    let mut h = FakeTriggersHost::sample();
    h.active_sub = Some(3);
    h.object_mode = Some(ObjectMode::Specification);
    let mut snap = Snapshot::read(&mut h);
    snap.detail_controls.clear();
    let mut fields = ObjectFields {
        object_names: vec!["None".into(), "caravan".into()].into(),
        area_names: vec!["off map".into(), "port".into()].into(),
        references: [Some(1), Some(0), Some(1)],
        ..Default::default()
    };
    fields.filters[ObjectFilter::Area as usize] = FilterState::On;
    fields.filters[ObjectFilter::Near as usize] = FilterState::Negated;
    append_object_fields(&mut h, &mut snap.detail_controls, false, &fields);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snap);
    for (control, role, label) in [
        (0x847, ObjectReference::Area, "port"),
        (CTL_OBJECT_NEAR_OBJECT, ObjectReference::Near, "None"),
        (CTL_OBJECT_PARENT, ObjectReference::Parent, "caravan"),
    ] {
        let c = screen.snapshot.detail_controls.iter().find(|c| c.id == control).unwrap();
        assert_eq!(c.text, label);
        assert_eq!(
            screen.update(Message::SelectDetailCombo { control, line: 0 }),
            vec![Action::SetObjectReference(role, 0)]
        );
    }
}

#[test]
fn effect_amount_tracks_the_selected_action_and_accepts_six_digits() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    let amount = &mut host.draft.effect_amount;
    amount.visible = true;
    amount.origin = [405, 667];
    amount.text = "15".into();
    let snapshot = Snapshot::read(&mut host);
    let field = snapshot.detail_controls.iter().find(|d| d.id == CTL_EFFECT_NUM_EDIT).unwrap();
    assert_eq!(field.rect, [405.0, 667.0, 464.0, 686.0]);
    assert_eq!(field.text, "15");
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snapshot);
    assert_eq!(
        screen.update(Message::EditText { control: CTL_EFFECT_NUM_EDIT, text: "1234567".into() }),
        vec![Action::SetEffectAmount("123456".into())]
    );
    host.draft.effect_amount.visible = false;
    assert!(Snapshot::read(&mut host).detail_controls.iter().all(|d| d.id != CTL_EFFECT_NUM_EDIT));
}

#[test]
fn only_visible_effect_flags_accept_clicks() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    host.draft.effect_checks[0].bounds = Some([430, 692, 529, 711]);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert_eq!(screen.update(Message::ClickDetailControl(CTL_EFFECT_CHECK_0)), vec![Action::SetEffectCheck(0, true)]);
    assert!(screen.update(Message::ClickDetailControl(CTL_EFFECT_CHECK_0 + 1)).is_empty());
}

#[test]
fn effect_text_drafts_keep_line_breaks_only_for_message_boxes() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    for field in [EffectText::Dialogue, EffectText::Line] {
        let edit = &mut host.draft.effect_text[field as usize];
        edit.visible = true;
        edit.rect = [405, 639, 629, 718];
        edit.text = b"sample".as_slice().into();
    }
    let snapshot = Snapshot::read(&mut host);
    let edit = snapshot.detail_controls.iter().find(|dc| dc.id == 0x97f).unwrap();
    assert_eq!(edit.text, "sample");
    assert_eq!(edit.rect, [405.0, 639.0, 629.0, 718.0]);
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), snapshot);
    for (id, text, expected) in [(0x97f, "a\nb", "a\nb"), (0x983, "abc\r\nnext", "abc")] {
        assert_eq!(
            screen.update(Message::EditText { control: id, text: text.into() }),
            vec![Action::SetEffectText(EffectText::from_id(id).unwrap(), expected.into())]
        );
    }
    assert!(screen.update(Message::EditText { control: 0x97e, text: "hidden".into() }).is_empty());
    assert_eq!(EffectText::Line.edit(&"é".repeat(128)), "é".repeat(127));
}

#[test]
fn simulator_edits_media_message_lines_and_reveals_the_last_row() {
    use iced_core::keyboard::key::Named;
    theme::load_test_fonts();
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    let edit = &mut host.draft.effect_text[EffectText::Dialogue as usize];
    edit.visible = true;
    edit.rect = [404, 639, 628, 718];
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let p = Point::new(420.0, 648.0);
    ui.point_at(p);
    ui.simulate(ee_iced::events::click_at(p));
    ui.typewrite("///123");
    ui.tap_key(Named::Enter);
    ui.typewrite("two");
    ui.tap_key(Named::ArrowUp);
    ui.tap_key(Named::Home);
    ui.typewrite("A");
    ui.tap_key(Named::ArrowDown);
    ui.tap_key(Named::End);
    for _ in 0..9 {
        ui.tap_key(Named::Enter);
        ui.typewrite("more");
    }
    let msgs = ui.into_messages().collect::<Vec<_>>();
    let mut actions = Vec::new();
    for msg in msgs {
        actions.extend(screen.update(msg));
    }
    let expected = format!("A///123\ntwo{}", "\nmore".repeat(9));
    assert_eq!(actions.last(), Some(&Action::SetEffectText(EffectText::Dialogue, expected)));
    assert!(screen.effect_top > 0);
}

#[test]
fn only_visible_effect_sliders_supply_their_model_thumb() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    let slider = &mut host.draft.effect_sliders[0];
    slider.resize(634.0, 637.0, 110.0, 20.0);
    slider.range(0, 11);
    slider.track.set(11);
    slider.visible = true;
    let snapshot = Snapshot::read(&mut host);
    let detail = snapshot.detail_controls.iter().find(|d| d.id == 0x9a6).unwrap();
    assert_eq!(detail.rect, [634.0, 637.0, 744.0, 657.0]);
    assert_eq!(detail.thumb, Some([725, 637, 745, 657]));
    host.draft.effect_sliders[0].visible = false;
    assert!(Snapshot::read(&mut host).detail_controls.iter().all(|d| d.id != 0x9a6));
}

#[test]
fn description_cursor_selects_the_clicked_line_and_scrolls_independently() {
    use iced_core::keyboard::key::Named;
    theme::load_test_fonts();
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    host.draft.set(true, b"first\nsecond");
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert!(screen.snapshot.description_visible);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let p = Point::new(595.0, 502.0);
    ui.point_at(p);
    ui.simulate(ee_iced::events::click_at(p));
    ui.tap_key(Named::Home);
    ui.typewrite("new ");
    ui.tap_key(Named::End);
    for _ in 0..8 {
        ui.tap_key(Named::Enter);
        ui.typewrite("row");
    }
    let msgs = ui.into_messages().collect::<Vec<_>>();
    let actions: Vec<_> = msgs.into_iter().flat_map(|msg| screen.update(msg)).collect();
    let text = format!("first\nnew second{}", "\nrow".repeat(8));
    assert_eq!(screen.snapshot.entry_description, text);
    assert_eq!(actions.last(), Some(&Action::SetTriggerDescription(text)));
    assert!(screen.description_top > 0);
    assert_eq!(screen.effect_top, 0);
}

#[test]
fn visible_effect_radio_pairs_toggle_independently() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    for (index, field) in host.draft.effect_radios.iter_mut().enumerate() {
        field.visible = index < 4;
        field.checked = index % 2 == 0;
        field.label = IDS_USE_AREA;
    }
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert!(screen.update(Message::ClickDetailControl(0x98d)).is_empty());
    assert_eq!(screen.update(Message::ClickDetailControl(0x989)), vec![Action::ChooseEffectRadio(1)]);
    assert!(screen.update(Message::ClickDetailControl(0x989)).is_empty());
    let checked = |id| screen.snapshot.detail_controls.iter().find(|field| field.id == id).unwrap().checked;
    assert!(!checked(0x988) && checked(0x989) && checked(0x98a));
}

#[test]
fn military_lists_move_the_clicked_line_and_hide_on_page_change() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    host.draft.military.load(vec![vec![], b"Scout".to_vec(), b"Officer".to_vec()], vec![2]);
    host.draft.military.visible = true;
    let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert_eq!(
        screen.update(Message::SelectDetailListLine { control: 0x9bf, line: 0 }),
        vec![Action::MoveMilitaryObject { side: 0, line: 0 }]
    );
    host.draft.military.move_line(0, 0);
    screen.refresh_snapshot(Snapshot::read(&mut host));
    let added = screen.snapshot().detail_controls.iter().find(|d| d.id == 0x9c0).unwrap();
    assert_eq!(added.lines, ["Scout", "Officer"]);
    assert_eq!(added.rect, [601.0, 641.0, 796.0, 731.0]);
    assert_eq!(
        screen.update(Message::SelectDetailListLine { control: 0x9c0, line: 1 }),
        vec![Action::MoveMilitaryObject { side: 1, line: 1 }]
    );
    host.draft.military.visible = false;
    screen.refresh_snapshot(Snapshot::read(&mut host));
    assert!(screen.update(Message::SelectDetailListLine { control: 0x9bf, line: 0 }).is_empty());
}

#[test]
fn effect_captions_follow_action_visibility_and_alignment() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    let caption = &mut host.draft.effect_captions[5];
    caption.visible = true;
    caption.rect = [142, 688, 191, 708];
    caption.text = b"10:50".as_slice().into();
    caption.alignment = Some(crate::screens::editor_effects::AL_RIGHT);
    let snap = Snapshot::read(&mut host);
    let field = snap.detail_controls.iter().find(|d| d.id == 0x96f).unwrap();
    assert_eq!(field.rect, [142., 688., 191., 708.]);
    assert_eq!(field.kind, DetailControlKind::RightLabel);
    assert_eq!(field.text, "10:50");
    host.draft.effect_captions[5].visible = false;
    assert!(Snapshot::read(&mut host).detail_controls.iter().all(|d| d.id != 0x96f));
}

#[test]
fn military_list_rows_receive_pointer_clicks_on_both_sides() {
    let mut host = FakeTriggersHost::sample();
    host.active_sub = Some(2);
    host.trigger_types.effect = 6;
    host.draft.effect_choices[0].lines =
        vec![b"Modify AI Military Target".to_vec(), b"Create AI Military Group".to_vec()].into();
    host.draft.effect_choices[0].select(1);
    host.draft.military.load(vec![vec![], b"Scout".to_vec(), b"Officer".to_vec(), b"Scout".to_vec()], vec![2]);
    host.draft.military.visible = true;
    for viewport in crate::iced_ui::golden::LAYOUT_VIEWPORTS {
        let mut screen = EditorTriggersScreen::new(synthetic_assets(), Snapshot::read(&mut host));
        let mut renderer = Cpu::new(Font::DEFAULT, Pixels(16.0));
        let probes = ee_iced::probe::probe(screen.view::<Cpu>(viewport), viewport, &mut renderer);
        for (side, key, line) in [(0, "et_military_available", 1), (1, "et_military_added", 0)] {
            let row = probes.iter().filter(|p| p.key == key).nth(line).expect("visible military object");
            let at = row.bounds.center();
            let mut ui: Simulator<'_, Message, Theme, Cpu> =
                Simulator::with_size(Settings::default(), viewport, screen.view::<Cpu>(viewport));
            ui.point_at(at);
            ui.simulate(ee_iced::events::click_at(at));
            let clicks: Vec<_> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
            assert_eq!(clicks, [Message::SelectDetailListLine { control: 0x9bf + side as u32, line }], "{viewport:?}");
            assert_eq!(screen.update(clicks[0].clone()), [Action::MoveMilitaryObject { side, line }]);
        }
    }
}
