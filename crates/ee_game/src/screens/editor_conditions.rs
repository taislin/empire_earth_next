//! The scenario editor's condition pages. The trigger draft supplies every field to the iced
//! view. Loading and storing translate between the draft and the scenario entry. Release model
//! locks before host calls, which may re-enter the editor.

// the entry's `c_ulong`/`c_long` fields are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use core::cell::RefCell;

use ee_sim::scenario::fields::EeScenarioConditionFields;

use crate::screens::editor_effects::*;
use crate::screens::editor_form::SharedEditorModel;
use crate::screens::editor_players::SeplHost;
use crate::screens::editor_tscreen::ConditionChoice;

/// One call's context over a condition.
pub type Cx<'a, H> = Fx<'a, H, EeScenarioConditionFields>;

/// The condition types (`kSMCondition*`): always true, player attribute, player technology, trigger attribute,
/// player diplomacy, game attribute, chat message.
const ALWAYS_TRUE: u32 = 0;
const PLAYER_ATTRIBUTE: u32 = 2;
const PLAYER_TECHNOLOGY: u32 = 3;
const TRIGGER_ATTRIBUTE: u32 = 4;
const PLAYER_DIPLOMACY: u32 = 5;
pub(crate) const GAME_ATTRIBUTE: u32 = 6;
const CHAT_MESSAGE: u32 = 7;

/// The condition pages reuse caption positions. Hidden captions keep their last text and
/// alignment for the editor replay, but do not participate in layout.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConditionCaptions {
    pub items: [ConditionCaption; 4],
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConditionCaption {
    pub rect: [i32; 4],
    pub visible: bool,
    pub alignment: Option<i32>,
    text: CaptionText,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum CaptionText {
    #[default]
    Empty,
    Localized(u32),
    Hour,
}

impl ConditionCaption {
    pub fn text(&self, hour: i32, translate: impl FnOnce(u32) -> String) -> String {
        match self.text {
            CaptionText::Empty => String::new(),
            CaptionText::Localized(id) => translate(id),
            CaptionText::Hour => hour.to_string(),
        }
    }
}

impl ConditionCaptions {
    fn hide(&mut self, ty: u32) {
        for caption in &mut self.items {
            caption.visible = false;
        }
        if matches!(ty, PLAYER_DIPLOMACY | GAME_ATTRIBUTE) {
            self.items[1].alignment = Some(AL_LEFT);
            self.items[2].alignment = Some(AL_LEFT);
        }
    }

    fn show(&mut self, ty: u32) {
        use CaptionText::{Hour, Localized};
        let mut put = |index: usize, text, x: i32, y: i32, width: i32, center: bool| {
            let caption = &mut self.items[index];
            caption.rect = [x, y, x + width, y + 20];
            caption.visible = true;
            caption.text = text;
            if center {
                caption.alignment = Some(AL_CENTER);
            }
        };
        let title = match ty {
            PLAYER_ATTRIBUTE => {
                put(2, Localized(IDS_S), 155, 646, 10, true);
                IDS_PLAYER_ATTRIBUTE_CONDITION_DETAILS
            }
            PLAYER_TECHNOLOGY => {
                put(1, Localized(IDS_HAS_RESEARCHED), 163, 646, 200, false);
                IDS_PLAYER_CONDITION_DETAILS
            }
            TRIGGER_ATTRIBUTE => {
                put(1, Localized(IDS_TRIGGER_EDITOR_TRIGGER), 14, 641, 290, false);
                IDS_TRIGGER_CONDITION_ATTRIBUTES
            }
            PLAYER_DIPLOMACY => {
                put(1, Localized(IDS_DIPLOMACY_TOWARDS), 163, 644, 323, true);
                put(2, Localized(IDS_IS), 314, 666, 20, true);
                put(3, Localized(IDS_SE_PLAYER), 4, 644, 150, false);
                IDS_DIPLOMACY_CONDITION_DETAILS
            }
            GAME_ATTRIBUTE => {
                put(1, Localized(IDS_TRIGGER_EDITOR_MIN), 264, 668, 60, true);
                put(2, Localized(IDS_TRIGGER_EDITOR_MAX), 334, 668, 60, true);
                put(3, Hour, 594, 668, 20, true);
                IDS_GAME_CONDITION_DETAILS
            }
            CHAT_MESSAGE => IDS_GAME_CHAT,
            _ => return,
        };
        put(0, Localized(title), 4, 616, 300, false);
    }
}

/// The shared condition draft and the technologies listed on first display.
#[derive(Debug, Default)]
pub struct ConditionTypes {
    pub(crate) model: SharedEditorModel,
    pub techs: RefCell<Vec<i32>>,
}

impl ConditionTypes {
    pub(crate) fn new(model: SharedEditorModel) -> Self {
        Self { model, ..Default::default() }
    }

    /// The type `ty`'s slot (`EE_SCREENS_SEET_STORE`, `_HIDE`, `_LOAD`, `_SHOW`).
    pub fn call<H: SeplHost + ?Sized>(&self, c: &mut Cx<H>, ty: u32, slot: u32) {
        match slot {
            EE_SCREENS_SEET_SHOW => self.model.lock().trigger_draft.condition_captions.show(ty),
            EE_SCREENS_SEET_HIDE => {
                let mut model = self.model.lock();
                model.trigger_draft.condition_captions.hide(ty);
                model.trigger_draft.condition_players.lines = [None; 2];
                for choice in &mut model.trigger_draft.choices {
                    choice.visible = false;
                }
            }
            _ => {}
        }
        match ty {
            ALWAYS_TRUE => {} // The editor model hides the built-in entry controls.
            PLAYER_ATTRIBUTE => self.player_attribute(c, slot),
            PLAYER_TECHNOLOGY => self.player_technology(c, slot),
            TRIGGER_ATTRIBUTE => trigger_attribute(c, &self.model, slot),
            PLAYER_DIPLOMACY => diplomacy(c, &self.model, slot),
            GAME_ATTRIBUTE => game(c, &self.model, slot),
            CHAT_MESSAGE => chat(c, &self.model, slot),
            _ => {}
        }
    }

    /// `EESETSCTPlayerResearch`: a player has researched a technology.
    fn player_technology<H: SeplHost + ?Sized>(&self, c: &mut Cx<H>, slot: u32) {
        match slot {
            EE_SCREENS_SEET_STORE => {
                c.e().mPlayer = self.model.lock().trigger_draft.condition_players.player(0);
                // the original indexes its list with an unset selection when there is none: kept then
                if let Some(s) = self.model.lock().trigger_draft.choices[0].selected {
                    if let Some(&t) = self.techs.borrow().get(s as usize) {
                        c.e().mTechnology = t as i32;
                    }
                }
            }
            EE_SCREENS_SEET_LOAD => {
                let (p, t) = (c.e().mPlayer, c.e().mTechnology);
                self.model.lock().trigger_draft.condition_players.set_player(0, p);
                let line = self.techs.borrow().iter().position(|&x| x == t as i32).unwrap_or(0);
                self.model.lock().trigger_draft.choices[0].select(line);
            }
            EE_SCREENS_SEET_SHOW => {
                // listed on the first Show of this object (made with every scenario editor)
                if self.techs.borrow().is_empty() {
                    let techs = c.techs_of(true);
                    *self.techs.borrow_mut() = techs;
                }
                let techs = snapshot(&self.techs);
                let choice = ConditionChoice::new(techs.into_iter().map(|t| c.tech_name(t)), [163, 676, 413, 694]);
                self.model.lock().trigger_draft.choices[0] = choice;
            }
            _ => {}
        }
    }

    /// `EESETSCTPlayerResource`: a player's attribute against an amount or another player's attribute.
    fn player_attribute<H: SeplHost + ?Sized>(&self, c: &mut Cx<H>, slot: u32) {
        match slot {
            EE_SCREENS_SEET_STORE => {
                c.e().mPlayer = self.model.lock().trigger_draft.condition_players.player(0);
                if let Some(s) = self.model.lock().trigger_draft.choices[0].selected {
                    c.e().mAttribute = s as u32;
                }
                if let Some(s) = self.model.lock().trigger_draft.choices[1].selected {
                    c.e().mOperator = s as u32;
                }
                c.e().mAmount = self.model.lock().trigger_draft.number(0);
                c.e().mOtherPlayer = self.model.lock().trigger_draft.condition_players.player(1);
                if let Some(s) = self.model.lock().trigger_draft.choices[2].selected {
                    c.e().mOtherAttribute = s as u32;
                }
                c.e().mUsesPlayerAttribute = self.model.lock().trigger_draft.compare_player_attribute;
            }
            EE_SCREENS_SEET_LOAD => {
                let e = *c.e();
                self.model.lock().trigger_draft.condition_players.set_player(0, e.mPlayer);
                self.model.lock().trigger_draft.choices[0].select(e.mAttribute as usize);
                self.model.lock().trigger_draft.choices[1].select(e.mOperator as usize);
                self.model.lock().trigger_draft.set_number(0, &e.mAmount.to_string());
                self.model.lock().trigger_draft.condition_players.set_player(1, e.mOtherPlayer);
                self.model.lock().trigger_draft.choices[2].select(e.mOtherAttribute as usize);
                self.model.lock().trigger_draft.set_comparison(e.mUsesPlayerAttribute);
            }
            EE_SCREENS_SEET_SHOW => {
                let first = ConditionChoice::new(attribute_names(c), [167, 646, 292, 664]);
                let second = ConditionChoice { rect: [506, 670, 631, 688], ..first.clone() };
                let operators = ConditionChoice::new(
                    (0..5).map(|i| c.string(IDS_TRIGGER_COMPARISON_FIRST + i)),
                    [297, 646, 347, 664],
                );
                self.model.lock().trigger_draft.choices = [first, operators, second];
                self.model.lock().trigger_draft.set_number(0, "0");
                self.model.lock().trigger_draft.set_comparison(false);
            }
            _ => {}
        }
    }
}

/// The player attribute type's attributes: the resources, ten variables ("Variable0".."Variable9"), each resource
/// sent and received, the statistics (two of them under the last statistic's name), the player settings.
fn attribute_names<H: SeplHost + ?Sized>(c: &mut Cx<H>) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for id in IDS_TRIGGER_RESOURCE_FIRST..=IDS_TRIGGER_RESOURCE_FIRST + 10 {
        out.push(c.string(id));
    }
    let variable = c.string(IDS_VARIABLE);
    for i in 0..10 {
        let mut v = variable.clone();
        v.extend_from_slice(i.to_string().as_bytes());
        out.push(v);
    }
    for id in IDS_RESOURCE_NAME_FIRST..=IDS_RESOURCE_NAME_IRON {
        let name = c.string(id);
        for what in [IDS_SENT, IDS_RECEIVED] {
            let word = c.string(what);
            let mut v = name.clone();
            v.push(b' ');
            v.extend_from_slice(&word);
            out.push(v);
        }
    }
    for id in IDS_BUILDINGS_LOST..=IDS_STAT_FOR_FUTURE_USE6 {
        let k = id - IDS_VARIABLE;
        out.push(c.string(if k != 0x16 && k != 0x17 { id } else { IDS_STAT_FOR_FUTURE_USE6 }));
    }
    for id in IDS_TRIGGER_PLAYER_SETTING_FIRST..=IDS_TRIGGER_PLAYER_SETTING_FIRST + 5 {
        out.push(c.string(id));
    }
    out
}

/// `EESETSCTChatMessage`: a chat message contains a text.
fn chat<H: SeplHost + ?Sized>(c: &mut Cx<H>, model: &SharedEditorModel, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            let text = model.lock().trigger_draft.chat.clone();
            c.set_effect_text(EE_SCREENS_SEET_S_CHAT, &text);
        }
        EE_SCREENS_SEET_LOAD => {
            let text = c.effect_text(EE_SCREENS_SEET_S_CHAT);
            model.lock().trigger_draft.set_chat(&text);
        }
        EE_SCREENS_SEET_SHOW => {
            model.lock().trigger_draft.set_chat(b"");
        }
        _ => {}
    }
}

/// `EESETSCTDiplomacy`: a player's diplomacy towards another.
fn diplomacy<H: SeplHost + ?Sized>(c: &mut Cx<H>, model: &SharedEditorModel, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            c.e().mPlayer = model.lock().trigger_draft.condition_players.player(0);
            c.e().mOtherPlayer = model.lock().trigger_draft.condition_players.player(1);
            if let Some(s) = model.lock().trigger_draft.choices[0].selected {
                c.e().mDiplomacy = s as u32;
            }
        }
        EE_SCREENS_SEET_LOAD => {
            let e = *c.e();
            model.lock().trigger_draft.condition_players.set_player(0, e.mPlayer);
            model.lock().trigger_draft.condition_players.set_player(1, e.mOtherPlayer);
            model.lock().trigger_draft.choices[0].select(e.mDiplomacy as usize);
        }
        EE_SCREENS_SEET_SHOW => {
            let choice =
                ConditionChoice::new((IDS_ALLIED..=IDS_TRIGGER_ENEMY).map(|id| c.string(id)), [336, 666, 486, 684]);
            model.lock().trigger_draft.choices[0] = choice;
        }
        _ => {}
    }
}

/// `EESETSCTGame`: the difficulty, an elapsed time window and the hour.
fn game<H: SeplHost + ?Sized>(c: &mut Cx<H>, model: &SharedEditorModel, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            let [difficulty, elapsed, hour] = model.lock().trigger_draft.condition_checks;
            c.e().mUsesDifficulty = difficulty;
            if let Some(s) = model.lock().trigger_draft.choices[0].selected {
                c.e().mDifficulty = s as u32;
            }
            c.e().mUsesElapsedTime = elapsed;
            {
                let model = model.lock();
                c.e().mMinTime = model.trigger_draft.number(0);
                c.e().mMaxTime = model.trigger_draft.number(1);
            }
            // a typed minimum above the maximum raises the maximum
            if c.e().mMinTime > c.e().mMaxTime {
                c.e().mMaxTime = c.e().mMinTime;
            }
            c.e().mUsesHour = hour;
            c.e().mHour = model.lock().trigger_draft.hour.value() as u32;
        }
        EE_SCREENS_SEET_LOAD => {
            let e = *c.e();
            model.lock().trigger_draft.choices[0].select(e.mDifficulty as usize);
            {
                let mut model = model.lock();
                model.trigger_draft.condition_checks = [e.mUsesDifficulty, e.mUsesElapsedTime, e.mUsesHour];
                model.trigger_draft.hour.set(e.mHour as i32);
                model.trigger_draft.set_number(0, &e.mMinTime.to_string());
                model.trigger_draft.set_number(1, &e.mMaxTime.to_string());
            }
            model.lock().trigger_draft.show_game_fields();
        }
        EE_SCREENS_SEET_SHOW => {
            let choice =
                ConditionChoice::new((IDS_TRIGGER_EASY..=IDS_TRIGGER_HARD).map(|id| c.string(id)), [14, 668, 214, 686]);
            model.lock().trigger_draft.choices[0] = choice;
            model.lock().trigger_draft.condition_numbers = ["0".into(), "0".into()];
            model.lock().trigger_draft.show_game_fields();
        }
        _ => {}
    }
}

/// `EESETSCTTriggerAttribute`: a trigger is on or has fired.
fn trigger_attribute<H: SeplHost + ?Sized>(c: &mut Cx<H>, model: &SharedEditorModel, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            if let Some(s) = model.lock().trigger_draft.condition_trigger.selected {
                c.e().mTrigger = s as u32;
            }
            let [on, fired, _] = model.lock().trigger_draft.condition_checks;
            c.e().mIsTriggerOn = on;
            c.e().mHasTriggerFired = fired;
        }
        EE_SCREENS_SEET_LOAD => {
            let e = *c.e();
            model.lock().trigger_draft.condition_trigger.select(e.mTrigger as usize);
            model.lock().trigger_draft.condition_checks[..2].copy_from_slice(&[e.mIsTriggerOn, e.mHasTriggerFired]);
        }
        EE_SCREENS_SEET_SHOW => {
            let names = c.names(NAMES_TRIGGERS);
            model.lock().trigger_draft.condition_trigger =
                crate::screens::editor_tscreen::ConditionTrigger { names: names.into(), selected: None };
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host recording each op and answering fixed values.
    #[derive(Default)]
    struct Rec {
        ops: Vec<(u32, [i32; 4])>,
        texts: Vec<Vec<u8>>,
    }

    impl SeplHost for Rec {
        fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
            self.ops.push((op, *i));
            match op {
                EE_SCREENS_SEET_OP_TECHS => 3,
                EE_SCREENS_SEET_OP_TECH => 100 + i[2],
                EE_SCREENS_SEET_OP_STRING | EE_SCREENS_SEET_OP_TECH_NAME | EE_SCREENS_SEET_OP_EFFECT_TEXT => {
                    let s = if op == EE_SCREENS_SEET_OP_EFFECT_TEXT {
                        assert_eq!(i[2], EE_SCREENS_SEET_S_CHAT);
                        b"caf\xe9".to_vec()
                    } else {
                        format!("s{}", i[2]).into_bytes()
                    };
                    if (i[1] as usize) >= s.len() {
                        // SAFETY: the buffer p2 holds i1 bytes
                        unsafe { core::ptr::copy_nonoverlapping(s.as_ptr(), p[2] as *mut u8, s.len()) };
                    }
                    s.len() as i32
                }
                EE_SCREENS_SEET_OP_SET_EFFECT_TEXT => {
                    let n = i[3];
                    // SAFETY: p2 holds n bytes
                    let b = unsafe { core::slice::from_raw_parts(p[2] as *const u8, n as usize) };
                    self.texts.push(b.to_vec());
                    0
                }
                _ => 0,
            }
        }
    }

    fn run(ty: u32, slot: u32, fields: &mut EeScenarioConditionFields, types: &ConditionTypes) -> Rec {
        let mut h = Rec::default();
        let mut c = Cx { model: types.model.clone(), h: &mut h, effect: 2, fields };
        types.call(&mut c, ty, slot);
        h
    }

    #[test]
    fn changing_page_hides_previous_text_and_resets_alignments() {
        let mut captions = ConditionCaptions::default();
        captions.show(GAME_ATTRIBUTE);
        assert_eq!(captions.items[3].text(12, |_| unreachable!()), "12");
        captions.hide(GAME_ATTRIBUTE);
        captions.show(CHAT_MESSAGE);
        assert_eq!(captions.items.map(|c| c.visible), [true, false, false, false]);
        assert_eq!(captions.items[1].alignment, Some(AL_LEFT));
        assert_eq!(captions.items[3].alignment, Some(AL_CENTER));
        assert_eq!(captions.items[0].text(0, |id| id.to_string()), IDS_GAME_CHAT.to_string());
    }

    #[test]
    fn condition_trigger_preserves_source_bytes_and_ignores_missing_rows() {
        let types = ConditionTypes::default();
        let mut f = EeScenarioConditionFields { mTrigger: 1, ..Default::default() };
        types.model.lock().trigger_draft.condition_trigger.names = vec![b"<First>".to_vec(), vec![0xe9]].into();
        run(TRIGGER_ATTRIBUTE, EE_SCREENS_SEET_LOAD, &mut f, &types);
        {
            let mut model = types.model.lock();
            let target = &mut model.trigger_draft.condition_trigger;
            assert_eq!(target.name(), &[0xe9]);
            target.select(7);
            assert_eq!(target.selected, Some(1));
            target.select(0);
        }
        run(TRIGGER_ATTRIBUTE, EE_SCREENS_SEET_STORE, &mut f, &types);
        assert_eq!(f.mTrigger, 0);
    }

    #[test]
    fn game_and_trigger_checks_reload_independently() {
        let types = ConditionTypes::default();
        let mut f = EeScenarioConditionFields {
            mUsesDifficulty: true,
            mUsesHour: true,
            mHasTriggerFired: true,
            ..Default::default()
        };
        run(GAME_ATTRIBUTE, EE_SCREENS_SEET_LOAD, &mut f, &types);
        assert!(types.model.lock().trigger_draft.choices[0].visible);
        let captions = types.model.lock().trigger_draft.condition_captions;
        assert!(!captions.items[1].visible && !captions.items[2].visible && captions.items[3].visible);
        run(TRIGGER_ATTRIBUTE, EE_SCREENS_SEET_LOAD, &mut f, &types);
        assert_eq!(types.model.lock().trigger_draft.condition_checks, [false, true, true]);
        f.mHasTriggerFired = false;
        run(TRIGGER_ATTRIBUTE, EE_SCREENS_SEET_STORE, &mut f, &types);
        assert!(!f.mIsTriggerOn && f.mHasTriggerFired);
    }

    #[test]
    fn game_hour_drag_and_page_preserve_thumb_and_clamp_edges() {
        let types = ConditionTypes::default();
        let mut f = EeScenarioConditionFields { mHour: 14, ..Default::default() };
        run(GAME_ATTRIBUTE, EE_SCREENS_SEET_LOAD, &mut f, &types);
        {
            let mut m = types.model.lock();
            let hour = &mut m.trigger_draft.hour;
            assert_eq!(hour.thumb(), [542, 668, 561, 687]);
            hour.drag(544);
            assert_eq!(hour.value(), 14);
            assert_eq!(hour.thumb()[0], 544);
            hour.page(543, 670);
            assert_eq!(hour.value(), 13);
            hour.page(500, 600);
            assert_eq!(hour.value(), 13);
            hour.drag(1);
            assert_eq!(hour.value(), 0);
            hour.drag(600);
            assert_eq!(hour.value(), 23);
            hour.page(591, 680);
            assert_eq!(hour.value(), 23);
        }
        run(GAME_ATTRIBUTE, EE_SCREENS_SEET_STORE, &mut f, &types);
        assert_eq!(f.mHour, 23);
    }

    #[test]
    fn game_store_raises_the_maximum_and_reads_the_hour() {
        let mut f = EeScenarioConditionFields::default();
        let types = ConditionTypes::default();
        types.model.lock().trigger_draft.condition_checks = [true; 3];
        types.model.lock().trigger_draft.hour.set(9);
        types.model.lock().trigger_draft.choices[0].selected = Some(2);
        types.model.lock().trigger_draft.condition_numbers = ["7".into(), "3".into()];
        run(GAME_ATTRIBUTE, EE_SCREENS_SEET_STORE, &mut f, &types);
        assert!(f.mUsesDifficulty && f.mUsesElapsedTime && f.mUsesHour);
        assert_eq!((f.mDifficulty, f.mMinTime, f.mMaxTime, f.mHour), (2, 7, 7, 9));
    }

    #[test]
    fn research_lists_once_and_stores_the_picked_technology() {
        let types = ConditionTypes::default();
        let mut f = EeScenarioConditionFields::default();
        let h = run(PLAYER_TECHNOLOGY, EE_SCREENS_SEET_SHOW, &mut f, &types);
        assert_eq!(*types.techs.borrow(), vec![100, 101, 102]);
        assert!(h.ops.iter().any(|(op, i)| *op == EE_SCREENS_SEET_OP_TECHS && i[2] == 1));
        assert_eq!(&*types.model.lock().trigger_draft.choices[0].lines, &["s100", "s101", "s102"]);
        let h = run(PLAYER_TECHNOLOGY, EE_SCREENS_SEET_SHOW, &mut f, &types);
        assert!(!h.ops.iter().any(|(op, _)| *op == EE_SCREENS_SEET_OP_TECHS));
        types.model.lock().trigger_draft.choices[0].select(2);
        types.model.lock().trigger_draft.condition_players.count = Some(2);
        types.model.lock().trigger_draft.condition_players.set_player(0, 3);
        run(PLAYER_TECHNOLOGY, EE_SCREENS_SEET_STORE, &mut f, &types);
        assert_eq!((f.mPlayer, f.mTechnology), (3, 102));
        // a technology not in the list loads as the first line
        f.mTechnology = 5;
        run(PLAYER_TECHNOLOGY, EE_SCREENS_SEET_LOAD, &mut f, &types);
        assert_eq!(types.model.lock().trigger_draft.choices[0].selected, Some(0));
    }

    #[test]
    fn attribute_list_has_the_originals_entries() {
        let types = ConditionTypes::default();
        let mut f = EeScenarioConditionFields::default();
        run(PLAYER_ATTRIBUTE, EE_SCREENS_SEET_SHOW, &mut f, &types);
        let model = types.model.lock();
        let choices = &model.trigger_draft.choices;
        let lines = &choices[0].lines;
        assert!(std::sync::Arc::ptr_eq(lines, &choices[2].lines));
        // 11 resources, 10 variables, 5 resources sent and received, 30 statistics, 6 settings; both combo boxes
        let n = 11 + 10 + 10 + (IDS_STAT_FOR_FUTURE_USE6 - IDS_BUILDINGS_LOST + 1) as usize + 6;
        assert_eq!(lines.len(), n);
        assert_eq!(lines[11], format!("s{IDS_VARIABLE}0"));
        assert_eq!(lines[21], format!("s{IDS_RESOURCE_NAME_FIRST} s{IDS_SENT}"));
        // statistics 0x16 and 0x17 past the variable string read the last statistic's name
        let stat = |id: u32| lines[31 + (id - IDS_BUILDINGS_LOST) as usize].clone();
        assert_eq!(stat(IDS_VARIABLE + 0x16), format!("s{IDS_STAT_FOR_FUTURE_USE6}"));
        assert_eq!(stat(IDS_VARIABLE + 0x15), format!("s{}", IDS_VARIABLE + 0x15));
    }

    #[test]
    fn condition_player_selectors_round_trip_groups_and_numbered_players() {
        let types = ConditionTypes::default();
        types.model.lock().trigger_draft.condition_players.count = Some(2);
        let mut f = EeScenarioConditionFields { mPlayer: 2, mOtherPlayer: 8, ..Default::default() };
        run(PLAYER_DIPLOMACY, EE_SCREENS_SEET_LOAD, &mut f, &types);
        {
            let mut m = types.model.lock();
            let players = &mut m.trigger_draft.condition_players;
            assert_eq!(players.lines, [Some(1), Some(6)]);
            players.select(0, 5);
            players.select(1, 3);
            players.select(1, 7);
        }
        run(PLAYER_DIPLOMACY, EE_SCREENS_SEET_STORE, &mut f, &types);
        assert_eq!((f.mPlayer, f.mOtherPlayer), (7, 4));
    }

    #[test]
    fn player_attribute_load_and_store_follow_the_comparison_mode() {
        let types = ConditionTypes::default();
        let mut f = EeScenarioConditionFields { mUsesPlayerAttribute: true, ..Default::default() };
        for compare in [true, false] {
            f.mUsesPlayerAttribute = compare;
            run(PLAYER_ATTRIBUTE, EE_SCREENS_SEET_LOAD, &mut f, &types);
            assert_eq!(types.model.lock().trigger_draft.compare_player_attribute, compare);
            assert_eq!(types.model.lock().trigger_draft.choices[2].visible, compare);
            f.mUsesPlayerAttribute = !compare;
            run(PLAYER_ATTRIBUTE, EE_SCREENS_SEET_STORE, &mut f, &types);
            assert_eq!(f.mUsesPlayerAttribute, compare);
        }
    }

    #[test]
    fn attribute_edits_survive_a_switch_to_diplomacy_and_back() {
        let types = ConditionTypes::default();
        types.model.lock().trigger_draft.condition_players.count = Some(2);
        let mut attribute = EeScenarioConditionFields {
            mPlayer: 7,
            mOtherPlayer: 8,
            mAttribute: 23,
            mOperator: 3,
            mAmount: 150,
            mOtherAttribute: 40,
            mUsesPlayerAttribute: true,
            ..Default::default()
        };
        run(PLAYER_ATTRIBUTE, EE_SCREENS_SEET_SHOW, &mut attribute, &types);
        run(PLAYER_ATTRIBUTE, EE_SCREENS_SEET_LOAD, &mut attribute, &types);
        {
            let mut model = types.model.lock();
            let draft = &mut model.trigger_draft;
            assert_eq!(draft.condition_players.lines, [Some(5), Some(6)]);
            assert_eq!(draft.choices.each_ref().map(|c| c.selected), [Some(23), Some(3), Some(40)]);
            assert!(draft.choices.iter().all(|c| c.visible));
            draft.set_comparison(false);
            assert!(!draft.choices[2].visible);
            draft.choices[0].select(15);
            draft.choices[1].select(4);
            draft.set_number(0, "1234567");
        }
        run(PLAYER_ATTRIBUTE, EE_SCREENS_SEET_STORE, &mut attribute, &types);
        assert_eq!((attribute.mAttribute, attribute.mOperator, attribute.mAmount), (15, 4, 123456));
        assert!(!attribute.mUsesPlayerAttribute);
        assert_eq!(attribute.mOtherAttribute, 40);
        run(PLAYER_ATTRIBUTE, EE_SCREENS_SEET_HIDE, &mut attribute, &types);
        let mut diplomacy =
            EeScenarioConditionFields { mPlayer: 2, mOtherPlayer: 7, mDiplomacy: 1, ..Default::default() };
        run(PLAYER_DIPLOMACY, EE_SCREENS_SEET_SHOW, &mut diplomacy, &types);
        run(PLAYER_DIPLOMACY, EE_SCREENS_SEET_LOAD, &mut diplomacy, &types);
        {
            let mut model = types.model.lock();
            let draft = &mut model.trigger_draft;
            assert_eq!(draft.condition_players.lines, [Some(1), Some(5)]);
            assert_eq!(draft.choices.each_ref().map(|c| c.visible), [true, false, false]);
            assert_eq!(draft.choices[0].selected, Some(1));
            draft.choices[0].select(0);
            draft.choices[0].select(100);
        }
        run(PLAYER_DIPLOMACY, EE_SCREENS_SEET_STORE, &mut diplomacy, &types);
        assert_eq!((diplomacy.mPlayer, diplomacy.mOtherPlayer, diplomacy.mDiplomacy), (2, 7, 0));
        run(PLAYER_DIPLOMACY, EE_SCREENS_SEET_HIDE, &mut diplomacy, &types);
        run(PLAYER_ATTRIBUTE, EE_SCREENS_SEET_SHOW, &mut attribute, &types);
        run(PLAYER_ATTRIBUTE, EE_SCREENS_SEET_LOAD, &mut attribute, &types);
        let model = types.model.lock();
        let draft = &model.trigger_draft;
        assert_eq!(draft.condition_players.lines, [Some(5), Some(6)]);
        assert_eq!(draft.choices.each_ref().map(|c| c.selected), [Some(15), Some(4), Some(40)]);
        assert_eq!(draft.number(0), 123456);
        assert!(!draft.choices[2].visible);
    }

    #[test]
    fn chat_load_and_store_preserve_original_bytes_and_clear_new_entries() {
        let types = ConditionTypes::default();
        let mut fields = EeScenarioConditionFields::default();
        run(CHAT_MESSAGE, EE_SCREENS_SEET_SHOW, &mut fields, &types);
        run(CHAT_MESSAGE, EE_SCREENS_SEET_LOAD, &mut fields, &types);
        assert_eq!(&*types.model.lock().trigger_draft.chat, b"caf\xe9");
        let saved = run(CHAT_MESSAGE, EE_SCREENS_SEET_STORE, &mut fields, &types);
        assert_eq!(saved.texts, [b"caf\xe9".to_vec()]);
        types.model.lock().trigger_draft.set_chat(b"first\r\nsecond");
        let edited = run(CHAT_MESSAGE, EE_SCREENS_SEET_STORE, &mut fields, &types);
        assert_eq!(edited.texts, [b"first".to_vec()]);
        run(CHAT_MESSAGE, EE_SCREENS_SEET_HIDE, &mut fields, &types);
        run(CHAT_MESSAGE, EE_SCREENS_SEET_SHOW, &mut fields, &types);
        assert!(types.model.lock().trigger_draft.chat.is_empty());
    }

    #[test]
    fn always_true_never_touches_form_controls() {
        let mut f = EeScenarioConditionFields::default();
        let h = run(ALWAYS_TRUE, EE_SCREENS_SEET_SHOW, &mut f, &ConditionTypes::default());
        assert!(h.ops.is_empty());
        let h = run(ALWAYS_TRUE, EE_SCREENS_SEET_STORE, &mut f, &ConditionTypes::default());
        assert!(h.ops.is_empty());
    }
}
