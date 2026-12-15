//! Unit tests of the effect types (`editor_effects*.rs`) over a recording host: no game, data or window.

use std::collections::HashMap;
use std::sync::atomic::Ordering;

use ee_sim::scenario::fields::EeScenarioEffectFields;

use crate::screens::editor_effects::*;
use crate::screens::editor_effects_more::AiTypes;
use crate::screens::editor_players::SeplHost;

/// A recording host: the controls' selections, checks, sliders and effect texts as maps; strings are
/// "S<id>", a formatted number "F<id>:<n>".
#[derive(Default)]
struct Mock {
    model: crate::screens::editor_form::SharedEditorModel,
    log: Vec<(u32, [i32; 4], Vec<u8>)>,
    requested_names: Vec<NameList>,
    unit_types: Vec<ee_sim::units::uc_rest::ScenarioUnitType>,
    name_count: Option<usize>,
    effect_texts: HashMap<i32, Vec<u8>>,
    objects: Vec<u32>,
    behaviors: Vec<[i32; 8]>,
}

impl SeplHost for Mock {
    fn scenario_unit_types(&mut self) -> Vec<ee_sim::units::uc_rest::ScenarioUnitType> {
        self.unit_types.clone()
    }

    fn target_names(&mut self, kind: NameList) -> Vec<Vec<u8>> {
        self.requested_names.push(kind);
        (0..self.name_count.unwrap_or(4)).map(|i| format!("Target {i}").into_bytes()).collect()
    }

    fn op(&mut self, op: u32, args: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        self.trigger(op, &mut crate::screens::editor_trigx::Statement { args, ..Default::default() }, i, f)
    }

    fn trigger(
        &mut self,
        op: u32,
        call: &mut crate::screens::editor_trigx::Statement<'_>,
        i: &mut [i32; 4],
        _f: &mut [f32; 4],
    ) -> i32 {
        let mut text = Vec::new();
        let r = match op {
            EE_SCREENS_SEET_OP_STRING => call.write(format!("S{}", i[2]).as_bytes()),
            EE_SCREENS_SEET_OP_FORMAT_NUMBER => call.write(format!("F{}:{}", i[2], i[3]).as_bytes()),
            EE_SCREENS_SEET_OP_EFFECT_TEXT => {
                let t = self.effect_texts.get(&i[2]).cloned().unwrap_or_default();
                call.write(&t)
            }
            EE_SCREENS_SEET_OP_SET_EFFECT_TEXT => {
                text = call.input.to_vec();
                self.effect_texts.insert(i[2], text.clone());
                0
            }
            EE_SCREENS_SEET_OP_SET_NAME_BOX => {
                text = call.input.to_vec();
                0
            }
            EE_SCREENS_SEET_OP_OBJECT_COUNT => self.objects.len() as i32,
            EE_SCREENS_SEET_OP_OBJECT => self.objects[i[2] as usize] as i32,
            EE_SCREENS_SEET_OP_SET_OBJECTS => {
                self.objects = call.ids.to_vec();
                0
            }
            EE_SCREENS_SEET_OP_CALAMITY_COUNT => 2,
            EE_SCREENS_SEET_OP_CALAMITY => {
                // class 1 missing
                if i[2] == 1 {
                    0
                } else {
                    i[3] = 900 + i[2];
                    i[2] += 10;
                    1
                }
            }
            EE_SCREENS_SEET_OP_BEHAVIOR_COUNT => self.behaviors.len() as i32,
            EE_SCREENS_SEET_OP_BEHAVIOR => self.behaviors[i[2] as usize][i[3] as usize],
            _ => 0,
        };
        self.log.push((op, *i, text));
        r
    }
}

fn run<R>(m: &mut Mock, e: &mut EeScenarioEffectFields, f: impl FnOnce(&mut Fx<Mock>) -> R) -> R {
    let mut c = Fx { model: m.model.clone(), h: m, effect: 2, fields: *e };
    let r = f(&mut c);
    *e = c.fields;
    r
}

fn ops(m: &Mock, op: u32) -> Vec<[i32; 4]> {
    m.log.iter().filter(|x| x.0 == op).map(|x| x.1).collect()
}

#[test]
fn target_names_follow_the_requested_scenario_list_and_return_owned_labels() {
    let mut m = Mock { name_count: Some(3), ..Mock::default() };
    let mut effect = EeScenarioEffectFields::default();
    let objects = run(&mut m, &mut effect, |fx| fx.names(NameList::Objects));
    m.name_count = Some(0);
    assert!(run(&mut m, &mut effect, |fx| fx.names(NameList::Areas)).is_empty());
    assert_eq!(objects, [b"Target 0".to_vec(), b"Target 1".to_vec(), b"Target 2".to_vec()]);
    assert_eq!(m.requested_names, [NameList::Objects, NameList::Areas]);
}

#[test]
fn no_effect_never_touches_form_controls() {
    let (mut m, mut e) = (Mock::default(), EeScenarioEffectFields::default());
    let types = run(&mut m, &mut e, EffectTypes::new);
    m.log.clear();
    run(&mut m, &mut e, |c| types.call(c, 0, EE_SCREENS_SEET_SHOW));
    assert!(m.log.is_empty());
}

#[test]
fn trigger_store_keeps_fields_without_a_selection() {
    let (mut m, mut e) =
        (Mock::default(), EeScenarioEffectFields { mTrigger: 7, mTriggerState: 2, ..Default::default() });
    let types = run(&mut m, &mut e, EffectTypes::new);
    run(&mut m, &mut e, |c| {
        types.call(c, 3, EE_SCREENS_SEET_SHOW);
        c.select_target(0, 4);
    });
    run(&mut m, &mut e, |c| types.call(c, 3, EE_SCREENS_SEET_STORE));
    // The mock has four entries, so line four is invalid and neither field should change.
    assert_eq!((e.mTrigger, e.mTriggerState), (7, 2));
    run(&mut m, &mut e, |c| {
        c.select_target(0, 3);
        types.call(c, 3, EE_SCREENS_SEET_STORE);
    });
    assert_eq!((e.mTrigger, e.mTriggerState), (3, 2));
}

#[test]
fn player_diplomacy_names_both_players_and_the_stance() {
    let (mut m, mut e) = (Mock::default(), EeScenarioEffectFields::default());
    let types = run(&mut m, &mut e, EffectTypes::new);
    m.effect_texts.insert(EE_SCREENS_SEET_S_NAME, b"<Effect1>".to_vec());
    run(&mut m, &mut e, |c| {
        for picker in &mut c.model.lock().trigger_draft.effect_players {
            picker.count = 2;
        }
        c.player_flags(0, 0xde);
        c.player_flags(1, 0x99);
        c.set_player(0, 2);
        c.set_player(1, 8);
        c.show_choice(5, [435.0, 713.0], 100, vec![b"Allied".to_vec(), b"Enemy".to_vec()]);
    });
    types.player.family.current.store(3, Ordering::Relaxed);
    run(&mut m, &mut e, |c| types.call(c, 2, EE_SCREENS_SEET_UPDATE_NAME));
    let first = IDS_TRIGGER_PLAYER_EFFECT_FIRST + 3;
    let want = format!("<S{first} S{} F{}:2 Allied>", 2 + IDS_TRIGGER_PLAYER_FIRST, IDS_TRIGGER_PLAYER);
    assert_eq!(m.effect_texts[&EE_SCREENS_SEET_S_NAME], want.as_bytes());
    let boxed = m.log.iter().rfind(|x| x.0 == EE_SCREENS_SEET_OP_SET_NAME_BOX).unwrap();
    assert_eq!(boxed.2, want.as_bytes());
}

#[test]
fn a_named_effect_is_not_renamed() {
    let (mut m, mut e) = (Mock::default(), EeScenarioEffectFields::default());
    let types = run(&mut m, &mut e, EffectTypes::new);
    m.effect_texts.insert(EE_SCREENS_SEET_S_NAME, b"Mine".to_vec());
    for ty in 1..=6 {
        run(&mut m, &mut e, |c| types.call(c, ty, EE_SCREENS_SEET_UPDATE_NAME));
    }
    assert_eq!(m.effect_texts[&EE_SCREENS_SEET_S_NAME], b"Mine");
    assert!(ops(&m, EE_SCREENS_SEET_OP_SET_NAME_BOX).is_empty());
}

#[test]
fn task_area_lists_the_actions_then_the_calamities() {
    let (mut m, mut e) =
        (Mock::default(), EeScenarioEffectFields { mObjectAction: 6, mTaskAction: 18, ..Default::default() });
    let types = run(&mut m, &mut e, EffectTypes::new);
    run(&mut m, &mut e, |c| types.call(c, 1, EE_SCREENS_SEET_LOAD));
    let mut want: Vec<i32> = (IDS_NORMAL..=IDS_TRIGGER_GARRISON).map(|id| (id - 0x72bf) as i32).collect();
    want.extend([16, 18]);
    assert_eq!(types.object.to_area.snapshot(), want);
    // the stored action 18 (the calamity class 2, id 12) is the last line
    assert_eq!(m.model.lock().trigger_draft.effect_choices[4].selected, Some(want.len() as u32 - 1));
    m.model.lock().trigger_draft.effect_choices[4].select(0);
    run(&mut m, &mut e, |c| types.call(c, 1, EE_SCREENS_SEET_STORE));
    assert_eq!(e.mTaskAction, want[0] as u32);
}

#[test]
fn attribute_ranges_hide_an_empty_range_and_scale_the_float() {
    let (mut m, mut e) = (Mock::default(), EeScenarioEffectFields::default());
    m.behaviors = vec![[1, 0, 10, 5, 5, 0, 50, 0]];
    let ai = AiTypes::default();
    ai.attributes.replace(vec![0]);
    for field in &mut m.model.lock().trigger_draft.effect_captions {
        field.visible = true;
    }
    run(&mut m, &mut e, |c| ai.show_ranges(c, 0));
    let captions = m.model.lock().trigger_draft.effect_captions.clone();
    assert_eq!(&*captions[5].text, b"0:10");
    assert_eq!(&*captions[11].text, b"0:50");
    let hidden: Vec<_> = captions.iter().enumerate().filter_map(|(index, c)| (!c.visible).then_some(index)).collect();
    assert_eq!(hidden, [7, 8, 9]);
    assert!(!m.model.lock().trigger_draft.effect_sliders[1].visible);
    // a scale of 0 reads as 1
    assert_eq!(m.model.lock().trigger_draft.effect_sliders[2].role, SliderRole::Attribute { label: 12, scale: 1 });
    let help = m.model.lock().trigger_draft.effect_help;
    assert_eq!(help.hit(10, 692), Some(0x96e));
    assert_eq!(help.hit(135, 713), Some(0x9a6));
    assert_eq!(help.hit(136, 712), Some(0x96f));
    assert_eq!(help.hit(185, 733), Some(0x970));
    assert_eq!(help.hit(186, 733), None);
    assert_eq!(help.hit(220, 692), None);
    assert_eq!(help.hit(405, 713), Some(0x9a8));
    assert_eq!(help.string_id(0x9a8), Some(28500));
    assert_eq!(help.string_id(0x976), Some(28500));
    assert_eq!(help.string_id(0x9a7), Some(0));
    // out of range: nothing
    let n = m.log.len();
    run(&mut m, &mut e, |c| ai.show_ranges(c, u32::MAX));
    assert_eq!(m.log.len(), n);
    ai.family.current.store(5, Ordering::Relaxed);
    run(&mut m, &mut e, |c| ai.call(c, EE_SCREENS_SEET_HIDE));
    assert_eq!(m.model.lock().trigger_draft.effect_help, Default::default());
}

#[test]
fn loading_stance_selects_the_line_without_a_toolkit_event() {
    let (mut m, mut e) =
        (Mock::default(), EeScenarioEffectFields { mStance: 2, mObjectAction: 7, ..Default::default() });
    let types = run(&mut m, &mut e, EffectTypes::new);
    m.log.clear();
    run(&mut m, &mut e, |c| types.call(c, 1, EE_SCREENS_SEET_LOAD));
    let draft = &m.model.lock().trigger_draft;
    assert_eq!(draft.effect_choices[5].selected, Some(2));
    assert_eq!(draft.effect_choices[5].lines.len(), (IDS_AGGRESSIVE - IDS_TRIGGER_UNIT_BEHAVIOR_FIRST + 1) as usize);
}

#[test]
fn the_action_menu_loads_and_stores_the_selected_family_action() {
    let (mut m, mut e) = (Mock::default(), EeScenarioEffectFields { mGameAction: 6, ..Default::default() });
    let types = run(&mut m, &mut e, EffectTypes::new);
    run(&mut m, &mut e, |c| types.call(c, 5, EE_SCREENS_SEET_SHOW));
    run(&mut m, &mut e, |c| types.call(c, 5, EE_SCREENS_SEET_LOAD));
    assert_eq!(types.game.family.current.load(Ordering::Relaxed), 6);
    assert_eq!(m.model.lock().trigger_draft.effect_choices[0].selected, Some(6));
    m.model.lock().trigger_draft.effect_choices[0].select(1);
    run(&mut m, &mut e, |c| types.call(c, 5, EE_SCREENS_SEET_STORE));
    assert_eq!((e.mGameAction, types.game.family.current.load(Ordering::Relaxed)), (1, 1));
}

#[test]
fn civilization_points_round_trip_through_the_effect_draft() {
    let (mut m, mut e) = (Mock::default(), EeScenarioEffectFields::default());
    let types = run(&mut m, &mut e, EffectTypes::new);
    e.mPlayerAction = 6;
    run(&mut m, &mut e, |c| types.call(c, 2, EE_SCREENS_SEET_SHOW));
    run(&mut m, &mut e, |c| types.call(c, 2, EE_SCREENS_SEET_LOAD));
    m.model.lock().trigger_draft.effect_amount.text = "300".into();
    run(&mut m, &mut e, |c| types.call(c, 2, EE_SCREENS_SEET_STORE));
    assert_eq!(e.mCivPoints, 300);
    m.model.lock().trigger_draft.effect_amount.text = "".into();
    run(&mut m, &mut e, |c| types.call(c, 2, EE_SCREENS_SEET_LOAD));
    assert_eq!(m.model.lock().trigger_draft.effect_amount.value(), 300);
}

#[test]
fn ambient_weather_uses_the_draft_through_store_hide_and_load() {
    let (mut m, mut e) = (Mock::default(), EeScenarioEffectFields::default());
    let types = run(&mut m, &mut e, EffectTypes::new);
    e.mGameAction = 6;
    run(&mut m, &mut e, |c| types.call(c, 5, EE_SCREENS_SEET_SHOW));
    run(&mut m, &mut e, |c| types.call(c, 5, EE_SCREENS_SEET_SHOW));
    run(&mut m, &mut e, |c| types.call(c, 5, EE_SCREENS_SEET_LOAD));
    assert_eq!(m.model.lock().trigger_draft.effect_checks[0].bounds, Some([220, 666, 419, 685]));
    m.model.lock().trigger_draft.effect_checks[0].checked = true;
    run(&mut m, &mut e, |c| types.call(c, 5, EE_SCREENS_SEET_STORE));
    assert!(e.mIsOn);
    run(&mut m, &mut e, |c| types.call(c, 5, EE_SCREENS_SEET_HIDE));
    assert!(m.model.lock().trigger_draft.effect_checks[0].bounds.is_none());
    m.model.lock().trigger_draft.effect_checks[0].checked = false;
    run(&mut m, &mut e, |c| types.call(c, 5, EE_SCREENS_SEET_SHOW));
    run(&mut m, &mut e, |c| types.call(c, 5, EE_SCREENS_SEET_LOAD));
    assert!(m.model.lock().trigger_draft.effect_checks[0].checked);
}

#[test]
fn media_dialogue_and_message_keep_independent_multiline_drafts() {
    let (mut m, mut e) = (Mock::default(), EeScenarioEffectFields { mMediaAction: 2, ..Default::default() });
    let media = crate::screens::editor_effects_more::MediaTypes::default();
    m.effect_texts.insert(EE_SCREENS_SEET_S_MESSAGE, b"first\nsecond".to_vec());
    m.effect_texts.insert(EE_SCREENS_SEET_S_FILE_NAME, b"voice.wav".to_vec());
    run(&mut m, &mut e, |c| {
        media.call(c, EE_SCREENS_SEET_LOAD);
        assert_eq!(&*c.edit_text(EffectText::Dialogue), b"first\nsecond");
        assert_eq!(&*c.edit_text(EffectText::Line), b"voice.wav");
        c.set_edit_text(EffectText::Dialogue, b"one\ntwo\nthree");
        media.call(c, EE_SCREENS_SEET_STORE);
    });
    assert_eq!(m.effect_texts[&EE_SCREENS_SEET_S_MESSAGE], b"one\ntwo\nthree");
    assert_eq!(m.effect_texts[&EE_SCREENS_SEET_S_FILE_NAME], b"voice.wav");
    assert!(m.model.lock().trigger_draft.effect_text.iter().all(|field| !field.visible));
    e.mMediaAction = 3;
    run(&mut m, &mut e, |c| {
        media.call(c, EE_SCREENS_SEET_LOAD);
        assert_eq!(&*c.edit_text(EffectText::Message), b"one\ntwo\nthree");
        c.set_edit_text(EffectText::Message, b"chat");
        assert_eq!(&*c.edit_text(EffectText::Dialogue), b"one\ntwo\nthree");
        media.call(c, EE_SCREENS_SEET_STORE);
    });
    assert_eq!(m.effect_texts[&EE_SCREENS_SEET_S_MESSAGE], b"chat");
}

#[test]
fn effect_pairs_refill_the_matching_selector_only_on_a_change() {
    let (mut m, mut e) = (Mock::default(), EeScenarioEffectFields::default());
    run(&mut m, &mut e, |c| {
        for k in 0..4 {
            radio(c, k, IDS_USE_AREA, 220.0, 641.0);
        }
        c.bind_pair(0, RadioAction::Camera);
        c.bind_pair(2, RadioAction::Camera);
        c.choose_radio(0);
        c.choose_radio(3);
        c.choose_radio(3);
        c.bind_pair(0, RadioAction::Scenario);
        c.choose_radio(1);
        c.choose_radio(0);
        c.hide_radio(1);
        c.choose_radio(1);
    });
    let kinds = m.requested_names;
    assert_eq!(kinds, [NameList::Areas, NameList::Objects, NameList::Objects, NameList::Areas]);
    let targets = m.model.lock().trigger_draft.effect_targets.clone();
    assert_eq!(targets.pages, [0, 4, 3, 4]);
    assert_eq!(targets.choices[1].selected, Some(0));
    assert_eq!(targets.choices[2].selected, Some(0));
    assert!(m.model.lock().trigger_draft.effect_radios[0].checked);
}

/// Replay the legacy form's two radio events through the current model and
/// return the display state or area/object flag that the control supplied.
pub(super) fn replay_effect_radio(action: RadioAction, first: bool) -> bool {
    let (mut m, mut e) = (Mock::default(), EeScenarioEffectFields::default());
    run(&mut m, &mut e, |c| {
        for k in 0..2 {
            radio(c, k, IDS_USE_AREA, 220.0, 641.0);
        }
        c.bind_pair(0, action);
        c.choose_radio(usize::from(!first));
    });
    match action {
        RadioAction::Message => m.model.lock().trigger_draft.effect_text[EffectText::Line as usize].visible,
        RadioAction::Place => m.requested_names[0] == NameList::Areas,
        _ => unreachable!(),
    }
}

#[test]
fn military_group_round_trips_object_ids_through_the_effect_host() {
    let mut m = Mock { objects: vec![2], ..Mock::default() };
    let mut e = EeScenarioEffectFields { mAIAction: 1, ..Default::default() };
    let types = run(&mut m, &mut e, EffectTypes::new);
    run(&mut m, &mut e, |c| types.call(c, 6, EE_SCREENS_SEET_SHOW));
    run(&mut m, &mut e, |c| types.call(c, 6, EE_SCREENS_SEET_LOAD));
    {
        let group = &mut m.model.lock().trigger_draft.military;
        assert_eq!(group.lines(0), ["Target 1", "Target 3"]);
        group.move_line(0, 1);
        group.move_line(1, 0);
    }
    run(&mut m, &mut e, |c| types.call(c, 6, EE_SCREENS_SEET_STORE));
    assert_eq!(m.objects, [3]);
    m.model.lock().trigger_draft.military = Default::default();
    run(&mut m, &mut e, |c| types.call(c, 6, EE_SCREENS_SEET_LOAD));
    assert_eq!(m.model.lock().trigger_draft.military.lines(1), ["Target 3"]);
}

#[test]
fn effect_caption_moves_and_keeps_alignment_and_value_when_hidden() {
    let (mut m, mut e) = (Mock::default(), EeScenarioEffectFields::default());
    run(&mut m, &mut e, |c| {
        label(c, 3, 20549, 100., 50., 150., 20.);
        c.align(3, AL_RIGHT);
        c.locate(Caption, 3, 220., 601.);
        assert_eq!(c.rect(Caption, 3), [220., 601., 370., 621.]);
        {
            let draft = &c.model.lock().trigger_draft;
            let field = &draft.effect_captions[3];
            assert_eq!(&*field.text, b"S20549");
            assert!(field.visible);
            assert_eq!(field.alignment, Some(AL_RIGHT));
        }
        c.number(3, -423);
        c.hide(Caption, 3);
        assert_eq!(c.text_int(3), -423);
        assert!(!c.model.lock().trigger_draft.effect_captions[3].visible);
    });
}

#[test]
fn favorite_unit_choices_keep_class_order_and_prefer_air_for_mixed_domains() {
    use ee_sim::units::uc_rest::ScenarioUnitType;
    let mut m = Mock {
        unit_types: [(17, 5), (13, 2), (8, 4), (9, 0x81)]
            .map(|(unit_type, domains)| ScenarioUnitType { unit_type, domains })
            .to_vec(),
        ..Default::default()
    };
    let mut e =
        EeScenarioEffectFields { mAIAction: 6, mObject: 9, mIntValue1: 13, mIntValue2: 8, ..Default::default() };
    let ai = AiTypes::default();
    run(&mut m, &mut e, |c| ai.call(c, EE_SCREENS_SEET_LOAD));
    let names = ops(&m, EE_SCREENS_SEET_OP_UNIT_NAME);
    assert_eq!(names.iter().map(|i| i[2]).collect::<Vec<_>>(), [17, 9, 13, 8]);
    let draft = &m.model.lock().trigger_draft;
    assert_eq!(draft.effect_choices[1].selected, Some(1));
    assert_eq!(draft.effect_choices[2].selected, Some(0));
    assert_eq!(draft.effect_choices[3].selected, Some(0));
}
