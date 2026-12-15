use super::*;

/// A trigger: its numbers, name, description, condition and effect wrappers.
type Trigger = (EeScenarioTriggerFields, &'static str, &'static str, Vec<[i32; 3]>, Vec<[i32; 3]>);

/// A scenario as plain records.
#[derive(Default)]
struct Scenario {
    triggers: Vec<Trigger>,
    conditions: Vec<(EeScenarioConditionFields, &'static str)>,
    effects: Vec<(EeScenarioEffectFields, &'static str, Vec<i32>)>,
    objects: Vec<(EeScenarioObjectFields, &'static str)>,
    areas: Vec<&'static str>,
}

impl ScenarioRecords for Scenario {
    fn count(&mut self, list: i32) -> usize {
        match list {
            EE_SCREENS_SEFM_LIST_TRIGGERS => self.triggers.len(),
            EE_SCREENS_SEFM_LIST_CONDITIONS => self.conditions.len(),
            EE_SCREENS_SEFM_LIST_EFFECTS => self.effects.len(),
            EE_SCREENS_SEFM_LIST_OBJECTS => self.objects.len(),
            _ => self.areas.len(),
        }
    }
    fn trigger(&mut self, index: usize) -> Option<EeScenarioTriggerFields> {
        self.triggers.get(index).map(|t| t.0)
    }
    fn condition(&mut self, index: usize) -> Option<EeScenarioConditionFields> {
        self.conditions.get(index).map(|t| t.0)
    }
    fn effect(&mut self, index: usize) -> Option<EeScenarioEffectFields> {
        self.effects.get(index).map(|t| t.0)
    }
    fn object(&mut self, index: usize) -> Option<EeScenarioObjectFields> {
        self.objects.get(index).map(|t| t.0)
    }
    fn text(&mut self, list: i32, index: usize, which: i32) -> Vec<u8> {
        let s = match list {
            EE_SCREENS_SEFM_LIST_TRIGGERS => self.triggers.get(index).map(|t| if which == 0 { t.1 } else { t.2 }),
            EE_SCREENS_SEFM_LIST_CONDITIONS => self.conditions.get(index).map(|t| t.1),
            EE_SCREENS_SEFM_LIST_EFFECTS => self.effects.get(index).map(|t| t.1),
            EE_SCREENS_SEFM_LIST_OBJECTS => self.objects.get(index).map(|t| t.1),
            _ => self.areas.get(index).copied(),
        };
        s.unwrap_or("").as_bytes().to_vec()
    }
    fn vec(&mut self, which: i32, index: usize) -> Vec<[i32; 3]> {
        match which {
            EE_SCREENS_SEFM_VEC_CONDITIONS => self.triggers[index].3.clone(),
            EE_SCREENS_SEFM_VEC_EFFECTS => self.triggers[index].4.clone(),
            _ => self.effects[index].2.iter().map(|&o| [o, 0, 0]).collect(),
        }
    }
}

fn trigger(on: bool, duration: u32, looping: bool) -> EeScenarioTriggerFields {
    EeScenarioTriggerFields { mIsOn: on, mConditionDuration: duration, mIsLooping: looping, ..Default::default() }
}

fn condition(ty: u32, object: u32) -> EeScenarioConditionFields {
    EeScenarioConditionFields { mType: ty, mObjectIndex: object, ..Default::default() }
}

fn effect(ty: u32, object_action: u32) -> EeScenarioEffectFields {
    EeScenarioEffectFields { mType: ty, mObjectAction: object_action, ..Default::default() }
}

fn object(parent: u32, area: u32) -> EeScenarioObjectFields {
    EeScenarioObjectFields { mParent: parent, mArea: area, ..Default::default() }
}

/// The original's report over a scenario with a described, off, timed and looping trigger (a NOT, an OR, a delay, an
/// AND, a condition and an effect past their lists), a plain trigger, an unused effect, condition, two objects and an
/// area, and a looping trigger's effect naming the class.
#[test]
fn trigger_report_matches_the_original() {
    let mut e3 = effect(2, 0);
    e3.mTaskArea = 3;
    let mut s = Scenario {
        triggers: vec![
            (trigger(false, 7, true), "Alpha", "Desc", vec![[1, 1, 2], [0, 9, 0]], vec![[4, 1, 1], [0, 9, 0]]),
            (trigger(true, 0, false), "Beta", "", vec![[0, 0, 0]], vec![[0, 2, 0]]),
        ],
        conditions: vec![
            (condition(0, 0), "Always"),
            (condition(2, 0), "C1"),
            (condition(2, 0), "C2"),
            (condition(1, 2), "C3"),
        ],
        effects: vec![
            (effect(0, 0), "None", vec![]),
            (effect(1, 10), "E1", vec![1]),
            (effect(0, 0), "E2", vec![]),
            (e3, "E3", vec![]),
        ],
        objects: vec![(object(0, 0), "O0"), (object(0, 2), "O1"), (object(0, 0), "O2"), (object(1, 0), "O3")],
        areas: vec!["Off", "Previous", "A2", "A3", "A4"],
    };
    let want = "Alpha\nDescription:\n\"Desc\"\n\tTrigger starts OFF\n\tConditions True for 7\n\tLooping\n\
                \tIf  NOT (C1)  OR (BAD CONDITION) \n\tThen  (Delay 4 sec)  (E1)  AND (BAD EFFECT) \n\n\
                Beta\n\tIf  (Always) \n\tThen  (E2) \n\n\
                Effect: (E3) is not used in any trigger\n\
                Condition: (C2) is not used in any trigger\n\
                Object: (O2) is not used in any condition, effect or other object\n\
                Object: (O3) is not used in any condition, effect or other object\n\
                Area: (A4) is not used in any condition, effect or Object\n\
                WARNING: Potential performance issue with looping Trigger (Alpha) calling effect (E1) which repeatedly \
                sets the objects name, class attribute or player tech\n";
    assert_eq!(String::from_utf8(trigger_report(&mut s)).unwrap(), want);
}

/// An object only a condition names is used when a trigger uses that condition; an empty scenario reports nothing.
#[test]
fn trigger_report_object_conditions_and_empty() {
    let mut s = Scenario::default();
    assert!(trigger_report(&mut s).is_empty());
    let mut s = Scenario {
        triggers: vec![(trigger(true, 0, false), "T", "", vec![[0, 1, 0]], vec![])],
        conditions: vec![(condition(0, 0), "Always"), (condition(1, 1), "Obj")],
        effects: vec![(effect(0, 0), "None", vec![])],
        objects: vec![(object(0, 0), "O0"), (object(0, 0), "O1")],
        areas: vec!["Off", "Previous"],
    };
    assert_eq!(String::from_utf8(trigger_report(&mut s)).unwrap(), "T\n\tIf  (Obj) \n\tThen \n\n");
}

/// A recording host: every op logged with its numbers; made objects are counted addresses; the units are
/// `0x1000 + id` with cargo for ids at least 100.
#[derive(Default)]
struct Rec {
    log: Vec<String>,
    next: usize,
    keys: Vec<(i32, i32)>,
    shortcuts: Vec<(u32, i32, [i32; 2], [usize; 3])>,
}

impl EditorFormHost for Rec {
    fn open_world(
        &mut self,
        _camera: &ee_sim::world::camera_targets::CameraTargets,
        _players: usize,
        _scroll: usize,
    ) -> [f32; 4] {
        [0.0, 25.0, 1382.0, 783.0]
    }
    fn new_scroll(&mut self) -> usize {
        self.log.push("basics".into());
        0x100
    }

    fn preview_placement(&mut self, _session: &ee_sim::world::game_hooks::SharedWorld) {
        self.log.push("preview placement".into());
    }
    fn load_thread(&mut self, _session: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>) -> usize {
        self.next += 1;
        self.log.push(format!("LoadThread {:?} -> {:#x}", [0; 4], 0x200 + self.next));
        0x200 + self.next
    }
    fn handle(&mut self, request: EditorHandle<'_>) -> usize {
        let (op, code) = match request {
            EditorHandle::Tab { group, index, .. } => {
                self.log.push(format!("Tab {group} at {}", *index));
                *index += 3;
                self.next += 1;
                return 0x200 + self.next;
            }
            EditorHandle::Unit(id) => return if id == u32::MAX { 0 } else { 0x1000 + id as usize },
            EditorHandle::QuickAction => ("QuickAction", 0),
            EditorHandle::ScreenEvent(code) => ("ScreenEvent", code as i32),
            EditorHandle::SaveTriggers => ("SeeEvent", EE_SCREENS_SEE_SAVE_TRIGGERS_ONLY as i32),
            EditorHandle::Record { .. } => return 0,
        };
        self.next += 1;
        self.log.push(format!("{op} {:?} -> {:#x}", [code, 0, 0, 0], 0x200 + self.next));
        0x200 + self.next
    }

    fn scenario_text(&mut self, _: i32, _: usize, _: bool) -> Vec<u8> {
        Vec::new()
    }

    fn write_trigger_report(&mut self, text: &[u8]) {
        self.log.push(String::from_utf8_lossy(text).into_owned());
    }

    fn post_initial_tab(&mut self, _tab: &EditorTab) -> bool {
        false
    }

    fn shortcut(&mut self, _form: &EditorForm, group: u32, key: i32, modifiers: [i32; 2], events: [usize; 3]) {
        self.shortcuts.push((group, key, modifiers, events));
    }

    fn quick_file(&mut self, save: bool) {
        self.log.push(if save { "QuickSave" } else { "QuickLoad" }.into());
    }
}

impl SeplHost for Rec {
    fn player_changed(&mut self) {
        self.log.push("PlayerChanged".into());
    }

    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        match op {
            EE_SCREENS_SEFM_OP_MOUSE => {
                *f = [71.0, 93.0, 0.0, 0.0];
                return 0;
            }
            EE_SCREENS_SEFM_OP_UNIT_ID => return (p[0] - 0x1000) as i32,
            EE_SCREENS_SEFM_OP_UNIT_CARGO => return i32::from(p[0] >= 0x1000 + 100),
            EE_SCREENS_SEFM_OP_KEY => return self.keys.iter().find(|k| k.0 == i[0]).map_or(0, |k| k.1),
            _ => {}
        }
        self.log.push(format!("{op} {:#x},{:#x},{:#x} {:?} {:?}", p[0], p[1], p[2], i, f));
        0
    }
}

/// The six logical brush rows precede the remaining controls. The fake tab groups take three indices each.
#[test]
fn build_makes_the_controls_in_order() {
    let form = EditorForm::new(0x50, Default::default());
    let mut h = Rec::default();
    form.build(&mut h);
    let log = h.log.join("\n");
    assert!(!form.snapshot().minimap_visible);
    assert!(!form.snapshot().player_selector.visible);
    assert!(!log.contains("803 ["));
    assert_eq!(form.snapshot().brush_start, Some(4));
    assert!(!h.log.iter().any(|entry| entry.starts_with("805 ")));
    assert!(log.contains("Tab 0 at 12") && log.contains("Tab 6 at 30"));
    let start = form.snapshot().toolbar_start.unwrap();
    assert_eq!(start, 33);
    let rows = (start..start + TOOLBAR_ROWS).map(|index| ToolbarRow::at(start, index).unwrap()).collect::<Vec<_>>();
    assert_eq!(
        rows.iter().map(|r| r.id()).collect::<Vec<_>>(),
        [220, 221, 222, 223, 224, 225, 226, 17, 12, 13, 11, 10, 14, 15, 18]
    );
    assert_eq!(rows[14], ToolbarRow::HideUi);
    assert!(!rows[14].visible(&form.snapshot()));
    assert_eq!(ToolbarRow::at(start, start + TOOLBAR_ROWS), None);
    assert_eq!(form.get(EE_SCREENS_SEFM_ENTITY_GROUP), 1);
    assert_eq!(form.get(EE_SCREENS_SEFM_CURRENT_TAB), 0);
    assert_ne!(form.quick_action.load(Ordering::Relaxed), 0);
    assert_eq!(form.get(EE_SCREENS_SEFM_EDGE_SCROLL), 0x100);
    assert!(form.snapshot().entity_group_enabled);
    assert!(h.log.last().unwrap().contains("[4, 0, 0, 0]"), "Map tab loaded");
    // Nine shortcuts, including Ctrl+S on release and the three-phase rotate gesture.
    assert_eq!(h.shortcuts.len(), 9);
    let none = EE_SCREENS_SEFM_KEY_NONE;
    let ctrl = EE_SCREENS_SEFM_KEY_CONTROL;
    assert_eq!(
        h.shortcuts[2],
        (
            0,
            EE_SCREENS_SEFM_KEY_GRAVE,
            [none; 2],
            [
                form.get(EE_SCREENS_SEFM_DISABLE_MOUSE_EVENT),
                form.get(EE_SCREENS_SEFM_ROTATE_EVENT),
                form.get(EE_SCREENS_SEFM_ENABLE_MOUSE_EVENT),
            ]
        )
    );
    let (group, key, mods, events) = h.shortcuts[4];
    assert_eq!((group, key, mods), (0, EE_SCREENS_SEFM_KEY_S, [ctrl, none]));
    assert_eq!(&events[..2], &[0, 0]);
    assert_ne!(events[2], 0);
    assert_eq!(h.shortcuts[8].0, 1);
    assert_eq!(h.shortcuts[8].2, [ctrl, EE_SCREENS_SEFM_KEY_SHIFT]);
    assert!(log.contains("SeeEvent [17, 0, 0, 0]"));
}

/// `SelectTab`: the full view entered for the player tab, the old group left and its controls disabled, the new
/// group enabled, entered and loaded; the brush highlight for the terrain tab.
#[test]
fn copying_editor_data_updates_the_page_before_scrolling_outside_full_view() {
    let form = EditorForm::new(0x50, Default::default());
    let mut host = Rec::default();
    form.model().ui_hidden = true;
    form.set(EE_SCREENS_SEFM_GROUP, 0x300);
    form.set(EE_SCREENS_SEFM_EDGE_SCROLL, 0x44);
    form.copy_data(&mut host);
    assert!(form.snapshot().was_ui_hidden);
    assert_eq!(host.log.len(), 3);
    assert_eq!(host.log[0], "preview placement");
    assert!(host.log[1].starts_with("821 0x300"));
    assert!(host.log[2].starts_with("842 0x44"));
    form.model().current_tab = 5;
    host.log.clear();
    form.copy_data(&mut host);
    assert_eq!(host.log.len(), 2);
    assert_eq!(host.log[0], "preview placement");
    assert!(host.log[1].starts_with("821 "));
}

#[test]
fn unknown_tab_leaves_the_active_page_and_host_untouched() {
    let form = EditorForm::new(0x50, Default::default());
    let mut host = Rec::default();
    form.select_tab(&mut host, 4, 5);
    let before = form.snapshot();
    host.log.clear();
    form.select_tab(&mut host, 1, EDITOR_TABS.len());
    assert_eq!(form.snapshot(), before);
    assert!(host.log.is_empty());
}

#[test]
fn select_tab_switches_groups() {
    let form = EditorForm::new(0x50, Default::default());
    for g in 0..7 {
        form.set(EE_SCREENS_SEFM_GROUP + g, 0x300 + g as usize);
    }
    form.model().brush.shown = true;
    form.model().minimap_visible = true;
    form.set(EE_SCREENS_SEFM_ENTITY_GROUP, 1);
    form.set(EE_SCREENS_SEFM_ENTITY_GROUP_ENABLED, 1);
    let mut h = Rec::default();
    form.select_tab(&mut h, 4, 5);
    let players = form.snapshot();
    assert!(!players.group_enabled(1));
    assert!(players.group_enabled(4));
    assert!(!players.minimap_visible);
    assert!(!form.snapshot().brush.shown);
    assert_eq!(
        h.log,
        [
            "822 0x0,0x0,0x0 [1, 0, 0, 0] [0.0, 0.0, 0.0, 0.0]",
            "823 0x0,0x0,0x0 [0, 0, 0, 0] [0.0, 0.0, 0.0, 0.0]",
            "821 0x300,0x0,0x0 [1, 0, 0, 0] [0.0, 0.0, 0.0, 0.0]",
            "821 0x305,0x0,0x0 [5, 0, 0, 0] [0.0, 0.0, 0.0, 0.0]",
            "821 0x305,0x0,0x0 [4, 0, 0, 0] [0.0, 0.0, 0.0, 0.0]",
        ]
    );
    assert_eq!((form.get(EE_SCREENS_SEFM_CURRENT_TAB), form.get(EE_SCREENS_SEFM_ENTITY_GROUP)), (5, 4));
    h.log.clear();
    form.set(EE_SCREENS_SEFM_SWITCHING, 1);
    form.select_tab(&mut h, 3, 2);
    let terrain = form.snapshot();
    assert!(!terrain.group_enabled(4));
    assert!(terrain.group_enabled(3));
    assert!(terrain.minimap_visible);
    assert_eq!(h.log[0], "822 0x0,0x0,0x0 [0, 0, 0, 0] [0.0, 0.0, 0.0, 0.0]");
    assert!(form.snapshot().brush.shown);
    assert!(!h.log.iter().any(|l| l.starts_with("821 0x305")), "switching: the old group not left");
}

/// The selection: carriers counted (the cargo panel shown with the first, hidden with the last), the status of the
/// first unit, duplicates kept, a removal of the first showing the next one's status.
#[test]
fn selection_counts_cargo() {
    let form = EditorForm::new(0x50, Default::default());
    form.set(EE_SCREENS_SEFM_GROUP + 3, 0x303);
    let mut h = Rec::default();
    let (carrier, citizen) = (0x1000 + 150, 0x1000 + 7);
    form.select_unit(&mut h, carrier);
    form.select_unit(&mut h, citizen);
    form.select_unit(&mut h, carrier);
    assert_eq!(form.get(EE_SCREENS_SEFM_NUM_CARGO_UNITS), 2);
    assert_eq!((0..3).map(|k| form.selected_id(k)).collect::<Vec<_>>(), [150, 7, 150]);
    assert_eq!(h.log.iter().filter(|l| l.starts_with("830 ")).count(), 1, "the status for the first only");
    h.log.clear();
    form.deselect_unit(&mut h, citizen);
    assert_eq!(form.selected_count(), 2);
    assert!(!h.log.iter().any(|l| l.starts_with("830 ")), "not the first: no status");
    form.deselect_first(&mut h);
    assert_eq!(form.get(EE_SCREENS_SEFM_NUM_CARGO_UNITS), 1);
    assert_eq!(h.log.last().unwrap(), "830 0x303,0x1096,0x0 [0, 0, 0, 0] [0.0, 0.0, 0.0, 0.0]");
    h.log.clear();
    form.deselect_unit(&mut h, carrier);
    assert_eq!(form.selected_count(), 0);
    assert!(h.log.iter().any(|l| l == "829 0x303,0x0,0x0 [0, 0, 0, 0] [0.0, 0.0, 0.0, 0.0]"), "{:?}", h.log);
    assert_eq!(h.log.last().unwrap(), "830 0x303,0x0,0x0 [0, 0, 0, 0] [0.0, 0.0, 0.0, 0.0]");
    form.select_unit(&mut h, citizen);
    form.deselect_unit(&mut h, carrier);
    assert_eq!(form.selected_count(), 1);
    form.clear_selection(&mut h);
    assert_eq!((form.selected_count(), form.get(EE_SCREENS_SEFM_NUM_CARGO_UNITS)), (0, 0));
}

#[test]
fn editor_pointers_reach_the_active_tab_and_stop_when_suspended() {
    let form = EditorForm::new(0x50, Default::default());
    form.set(EE_SCREENS_SEFM_GROUP, 0x300);
    let mut h = Rec::default();
    assert!(form.update_mouse(&mut h));
    assert_eq!(h.log, ["821 0x300,0x0,0x0 [8, 0, 0, 0] [71.0, 93.0, 0.0, 0.0]"]);
    h.log.clear();
    form.set(EE_SCREENS_SEFM_SUSPENDED, 1);
    assert!(!form.update_mouse(&mut h));
    assert!(h.log.is_empty());
}

/// The keys: `;` quick saves (control 13), Alt+3 picks player 11 when there are as many, the group's keys only
/// when nothing was handled; nothing while suspended.
#[test]
fn update_keyboard_keys() {
    let form = EditorForm::new(0x50, Default::default());
    form.model().player_selector.reset(11);
    form.model().player_selector.visible = true;
    let mut h = Rec { keys: vec![(EE_SCREENS_SEFM_KEY_SEMICOLON, 1)], ..Default::default() };
    assert!(!form.update_keyboard(&mut h));
    assert!(h.log.iter().any(|l| l == "QuickSave"));
    let mut h = Rec { keys: vec![(EE_SCREENS_SEFM_KEY_SLASH, 1)], ..Default::default() };
    assert!(!form.update_keyboard(&mut h));
    assert!(h.log.iter().any(|l| l == "QuickLoad"));
    let mut h = Rec { keys: vec![(EE_SCREENS_SEFM_KEY_1 + 2, 1), (EE_SCREENS_SEFM_KEY_ALT, 2)], ..Default::default() };
    assert!(!form.update_keyboard(&mut h));
    assert_eq!(form.snapshot().player_selector.selected, Some(10));
    assert!(h.log.iter().any(|l| l == "PlayerChanged"));
    form.model().player_selector.reset(2);
    h.log.clear();
    assert!(!form.update_keyboard(&mut h));
    assert_eq!(form.snapshot().player_selector.selected, None);
    assert!(!h.log.iter().any(|l| l == "PlayerChanged"));
    let mut h = Rec::default();
    assert!(form.update_keyboard(&mut h));
    assert!(h.log.iter().any(|l| l.starts_with("821 ") && l.ends_with("[9, 0, 0, 0] [0.0, 0.0, 0.0, 0.0]")));
    form.set(EE_SCREENS_SEFM_SUSPENDED, 1);
    let mut h = Rec { keys: vec![(EE_SCREENS_SEFM_KEY_SEMICOLON, 1)], ..Default::default() };
    assert!(!form.update_keyboard(&mut h));
    assert!(h.log.is_empty());
}

/// `ExitEditor`: the map button checked directly, the load thread asked to test from the editor (Post404) and
/// dropped, the form suspended.
#[test]
fn exit_editor_posts_and_suspends() {
    let form = EditorForm::new(0x50, Default::default());
    form.set(EE_SCREENS_SEFM_CURRENT_TAB, 2);
    form.set(EE_SCREENS_SEFM_LOAD_THREAD, 0x701);
    let mut h = Rec::default();
    form.exit_editor(&mut h, false);
    assert_eq!(form.snapshot().current_tab, 0);
    assert_eq!(form.snapshot().entity_group, EDITOR_TABS[0].flag);
    assert_eq!(h.log.last().unwrap(), "832 0x0,0x701,0x0 [1, 0, 0, 0] [0.0, 0.0, 0.0, 0.0]");
    assert_eq!((form.get(EE_SCREENS_SEFM_LOAD_THREAD), form.get(EE_SCREENS_SEFM_SUSPENDED)), (0, 1));
}

#[test]
fn the_trigger_toolbar_changes_the_viewport_only_on_a_toggle() {
    let form = EditorForm::new(0x50, Default::default());
    let mut h = Rec::default();
    assert_eq!(form.model().viewport.request(true), Some([0.0; 4]));
    form.select_tab(&mut h, EDITOR_TABS[4].flag, 4);
    assert!(ToolbarRow::HideUi.visible(&form.snapshot()));
    let mut view = form.snapshot().viewport;
    assert_eq!(view.request(false), None);
    assert_eq!(view.request(true), Some([0.0, 0.0, 1024.0, 606.0]));
    assert_eq!(view.request(true), None);
    assert_eq!(view.request(false), Some([0.0, 0.0, 1024.0, 447.0]));
    form.select_tab(&mut h, EDITOR_TABS[0].flag, 0);
    assert!(!ToolbarRow::HideUi.visible(&form.snapshot()));
}

#[test]
fn loading_status_retains_the_last_text_when_hidden() {
    let form = EditorForm::new(0, Default::default());
    assert!(!form.snapshot().status.visible);
    form.model().status.set("Loading terrain".as_bytes());
    let loaded = form.snapshot();
    form.model().status.set(b"");
    let hidden = form.snapshot();
    assert!(loaded.status.visible);
    assert!(!hidden.status.visible);
    assert_eq!(hidden.status.text, "Loading terrain");
    form.model().status.set(b"Ready");
    assert_eq!(form.snapshot().status.text, "Ready");
    assert_eq!(loaded.status.text, "Loading terrain");
}

/// The tables keep the original's values (0x4c46d0, 0x4c47b0).
#[test]
fn tables() {
    assert_eq!(EDITOR_TABS.iter().map(|t| t.flag).collect::<Vec<_>>(), [1, 2, 3, 6, 14, 4, 7]);
    assert_eq!(EDITOR_TABS.iter().filter(|t| t.full_view).count(), 2);
    assert_eq!(EDITOR_TABS.iter().filter(|t| t.brush).map(|t| t.group).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(TOOLBAR_BUTTONS.iter().map(|t| t.id).collect::<Vec<_>>(), [12, 13, 11, 10, 14, 15]);
}

/// Replay the form operations in tools/sim_editor/script.txt round 7. The fake host uses
/// local unit IDs. Selection IDs and display modes belong to the world and toolkit respectively.
#[test]
fn editor_model_matches_sim_form_states() {
    let golden =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/sim_editor/expected.txt")).unwrap();
    let mut rows = golden.lines().filter(|line| line.starts_with("  form tab="));
    let form = EditorForm::new(0x50, Default::default());
    let mut host = Rec::default();
    let mut check = || {
        let row = rows.next().unwrap();
        let state = form.snapshot();
        use crate::sim_driver::sed_digest::{form_header, rect_text};
        let (prefix, rest) = row.split_once(" sel=[").unwrap();
        let (units, flags) = rest.split_once("] ").unwrap();
        assert!(row.contains(&format!(" load={} ", u8::from(state.status.visible))));
        if state.status.visible {
            assert!(row.ends_with(&format!(" lines=1 '{}'", state.status.text)));
        }
        assert_eq!(form.selected_count(), units.split(',').filter(|id| !id.is_empty()).count());
        assert_eq!(form_header(&state, ""), format!("{prefix} sel=[] {}", flags.split_once(" mini=").unwrap().0));
        assert_eq!(
            row.split_once("view=").unwrap().1.split_once(" edges=").unwrap().0,
            format!("{} panel={}", rect_text(state.saved_view), rect_text(state.panel))
        );
    };
    form.build(&mut host);
    form.open(&mut host);
    for tab in [0, 2, 5, 1, 3] {
        form.select_tab(&mut host, EDITOR_TABS[tab].flag, tab);
        check();
    }
    for text in ["Loading the terrain", ""] {
        form.model().status.set(text.as_bytes());
        check();
    }
    for (bottom, hidden) in [(700.0, true), (606.0, false)] {
        form.set_game_view(&mut host, [0.0, 0.0, 1024.0, bottom], hidden);
        check();
    }
    form.store_group(&mut host);
    form.resume_group(&mut host);
    check();
    let (carrier, citizen, clubman) = (0x1000 + 150, 0x1000 + 7, 0x1000 + 8);
    form.select_unit(&mut host, carrier);
    check();
    for unit in [citizen, clubman, carrier] {
        form.select_unit(&mut host, unit);
    }
    check();
    form.deselect_unit(&mut host, citizen);
    check();
    form.deselect_first(&mut host);
    check();
    form.deselect_unit(&mut host, clubman);
    check();
    form.select_unit(&mut host, citizen);
    form.select_unit(&mut host, carrier);
    check();
    form.clear_selection(&mut host);
    check();
    form.select_tab(&mut host, EDITOR_TABS[0].flag, 0);
    check();
    assert_eq!(rows.next(), None);
}

#[test]
fn editor_model_legacy_slots_round_trip() {
    let form = EditorForm::new(0, Default::default());
    let values = [6, 7, usize::MAX, 1, 0, 1, 0, 1, 1, 0, 1, 0x80000000, 1, 0x7fc01234, 3, 4, 5, 6, 7];
    for (k, &value) in values.iter().enumerate() {
        form.set(EE_SCREENS_SEFM_CURRENT_TAB + k as u32, value);
    }
    let state = form.snapshot();
    assert_eq!((state.current_tab, state.entity_group, state.cargo_units), (6, 7, -1));
    assert!(state.entity_group_enabled && !state.b2b1 && state.b2b2 && !state.switching && state.suspended);
    assert!(state.ui_hidden && !state.was_ui_hidden && state.exit_after_save);
    assert_eq!(state.saved_view.map(f32::to_bits), [0x80000000, 1, 0x7fc01234, 3]);
    assert_eq!(state.panel.map(f32::to_bits), [4, 5, 6, 7]);
    for (k, &value) in values.iter().enumerate() {
        assert_eq!(form.get(EE_SCREENS_SEFM_CURRENT_TAB + k as u32), value);
    }
    form.set(u32::MAX, 1);
    assert_eq!(form.get(u32::MAX), 0);
}

#[test]
fn editing_instructions_keeps_the_previous_frame_unchanged() {
    use crate::screens::editor_instructions::HISTORY;

    let form = EditorForm::new(0x50, Default::default());
    form.model().instructions_mut().edit(HISTORY, b"Before".to_vec());
    let frame = form.snapshot();
    form.model().instructions_mut().edit(HISTORY, b"After".to_vec());
    assert_eq!(frame.instructions.field(HISTORY), Some(b"Before".as_slice()));
    assert_eq!(form.snapshot().instructions.field(HISTORY), Some(b"After".as_slice()));
}

#[test]
fn replay_groups_follow_editor_tabs_player_pages_and_trigger_visibility() {
    use crate::screens::editor_players::PlayerPage;
    let enabled = |state: &EditorModel| (0..EDITOR_GROUP_COUNT).filter(|&g| state.group_enabled(g)).collect::<Vec<_>>();
    let mut state = EditorModel::default();
    assert_eq!(enabled(&state), [0]);
    for tab in EDITOR_TABS {
        state.enable_group(tab.flag);
        assert_eq!(enabled(&state), [0, tab.flag]);
    }
    state.enable_group(4);
    for (page, group) in PlayerPage::ALL.into_iter().zip([4, 4, 4, 5, 8]) {
        state.player_page = page;
        assert_eq!(enabled(&state), [0, group]);
    }
    state.enable_group(14);
    state.trigger_screen = Some(2);
    state.trigger_screen_enabled = true;
    assert_eq!(enabled(&state), [0, 13, 14]);
    state.ui_hidden = true;
    assert_eq!(enabled(&state), [0, 13]);
    state.trigger_screen_enabled = false;
    assert_eq!(enabled(&state), [0]);
    assert!(!state.group_enabled(EDITOR_GROUP_COUNT));
}
