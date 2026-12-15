//! The object effect types (`EESETSETObject` and its thirteen actions: create, freeze, unfreeze, kill, remove,
//! `EESETSETObjectToObject`, `EESETSETObjectToArea`, `EESETSETSetObjectStance`, `EESETSETSetObjectAttribute`,
//! `EESETSETSetObjectOwner`, `EESETSETSetObjectName`, `EESETSETLogObject`, `EESETSETSetObjectClassAttribute`) over
//! the effect screen's controls (`editor_effects.rs`).

// the entry's `c_ulong`/`c_long` fields are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::screens::editor_effects::*;
use crate::screens::editor_players::SeplHost;
use std::sync::atomic::Ordering;

/// `kSMObjectAction*`.
const TASK_OBJECT: u32 = 5;
const TASK_AREA: u32 = 6;
const STANCE: u32 = 7;
const UNIT_ATTRIBUTE: u32 = 8;
const OWNER: u32 = 9;
const CLASS_NAME: u32 = 10;
const FACE_OBJECT: u32 = 11;
const CLASS_ATTRIBUTE: u32 = 12;

/// The task actions' first string and the value its line stores (`theIndex - 0x72bf`).
const TASK_ACTION_BASE: u32 = 0x72bf;

/// The object family: its action, the two task types' action lists (`mActions`).
#[derive(Debug, Default)]
pub struct ObjectTypes {
    pub family: Family,
    pub to_object: ChoiceIds,
    pub to_area: ChoiceIds,
}

impl ObjectTypes {
    pub fn call<H: SeplHost + ?Sized>(&self, c: &mut Fx<H>, slot: u32) {
        let cur = || self.family.current.load(Ordering::Relaxed);
        match slot {
            EE_SCREENS_SEET_CHANGE_ACTION => {
                self.sub(c, cur(), EE_SCREENS_SEET_HIDE);
                if let Some(s) = c.choice(0).selected {
                    self.family.current.store(s, Ordering::Relaxed);
                }
                self.sub(c, cur(), EE_SCREENS_SEET_SHOW);
                self.sub(c, cur(), EE_SCREENS_SEET_LOAD);
                self.update_name(c);
            }
            EE_SCREENS_SEET_STORE => {
                if let Some(s) = c.choice(0).selected {
                    c.fields.mObjectAction = s as u32;
                    self.family.current.store(s, Ordering::Relaxed);
                }
                if let Some(s) = c.target(1).selected {
                    c.fields.mObject = s as u32;
                }
                self.sub(c, cur(), EE_SCREENS_SEET_HIDE);
                self.sub(c, cur(), EE_SCREENS_SEET_STORE);
            }
            EE_SCREENS_SEET_HIDE => {
                c.hide(Caption, 0);
                c.hide(Caption, 1);
                c.hide_choice(0);
                c.hide(Caption, 2);
                c.hide_target(1);
                self.sub(c, cur(), EE_SCREENS_SEET_HIDE);
            }
            EE_SCREENS_SEET_LOAD => {
                let action = c.fields.mObjectAction;
                self.family.current.store(action as u32, Ordering::Relaxed);
                c.select_choice(0, action as u32);
                self.sub(c, cur(), EE_SCREENS_SEET_SHOW);
                let o = c.fields.mObject;
                c.select_target(1, o as u32);
                self.sub(c, cur(), EE_SCREENS_SEET_LOAD);
            }
            EE_SCREENS_SEET_SHOW => {
                show_actions(c, IDS_OBJECT_EFFECT, 300.0, IDS_TRIGGER_OBJECT_EFFECT_FIRST, IDS_CLASS_ATTRIBUTE);
                label(c, 2, IDS_TRIGGER_SCREEN_TAB_OBJECT, 220.0, 641.0, 200.0, 20.0);
                c.show_target(1, [220.0, 666.0], 200, Some((MODE_OBJECT, NameList::Objects)));
            }
            EE_SCREENS_SEET_UPDATE_NAME => self.update_name(c),
            _ => {}
        }
    }

    /// `UpdateName`: `<first word of the action> <object>` and the stance or attribute picked.
    fn update_name<H: SeplHost + ?Sized>(&self, c: &mut Fx<H>) {
        if !default_named(c) {
            return;
        }
        let cur = self.family.current.load(Ordering::Relaxed);
        let text = c.string(cur.wrapping_add(IDS_TRIGGER_OBJECT_EFFECT_FIRST));
        let mut name = b"<".to_vec();
        name.extend_from_slice(first_word(&text));
        // the original reads an unset selection when there is none: no object then
        let object = match c.target(1).selected.and_then(|s| c.object_name(s)) {
            Some(n) => n,
            None => c.string(IDS_NONE),
        };
        let detail = |c: &mut Fx<H>, combo: u32, first: u32| match c.choice(combo + 4).selected {
            Some(s) => c.string(s.wrapping_add(first)),
            None => Vec::new(),
        };
        let detail = match cur {
            0..=6 | OWNER | CLASS_NAME | FACE_OBJECT => None,
            STANCE => Some(detail(c, 1, IDS_TRIGGER_UNIT_BEHAVIOR_FIRST)),
            UNIT_ATTRIBUTE => Some(detail(c, 0, IDS_TRIGGER_ATTRIBUTE_FIRST)),
            CLASS_ATTRIBUTE => Some(detail(c, 0, IDS_TRIGGER_ARMOR_ATTRIBUTE_FIRST)),
            _ => {
                rename(c, &name);
                return;
            }
        };
        name.push(b' ');
        name.extend_from_slice(&object);
        if let Some(d) = detail {
            name.push(b' ');
            name.extend_from_slice(&d);
        }
        name.push(b'>');
        rename(c, &name);
    }

    /// One action's slot (the empty actions 0..=4 have none).
    fn sub<H: SeplHost + ?Sized>(&self, c: &mut Fx<H>, k: u32, slot: u32) {
        match k {
            TASK_OBJECT => task(c, &self.to_object, false, slot),
            TASK_AREA => task(c, &self.to_area, true, slot),
            STANCE => stance(c, slot),
            UNIT_ATTRIBUTE => attribute(c, false, slot),
            OWNER => owner(c, slot),
            CLASS_NAME => class_name(c, slot),
            FACE_OBJECT => face_object(c, slot),
            CLASS_ATTRIBUTE => attribute(c, true, slot),
            _ => {}
        }
    }
}

/// "to" centred left of a column (`mLabels[k]` at (425, 641), 25 wide).
fn to_label<H: SeplHost + ?Sized>(c: &mut Fx<H>, k: u32) {
    c.set_rect(Caption, k, 425.0, 641.0, 25.0, 20.0);
    c.text_id(k, IDS_TO);
    c.align(k, AL_CENTER);
    c.show(Caption, k);
}

/// `EESETSETObjectToObject` (the target object `mScenarioComboBoxes[2]`, the actions `mEffectComboBoxes[1]`) and
/// `EESETSETObjectToArea` (the area `mScenarioComboBoxes[3]`, the actions `mEffectComboBoxes[0]`).
fn task<H: SeplHost + ?Sized>(c: &mut Fx<H>, actions: &ChoiceIds, area: bool, slot: u32) {
    let (scen, combo) = if area { (3, 0) } else { (2, 1) };
    match slot {
        EE_SCREENS_SEET_STORE => {
            if let Some(s) = c.target(scen).selected {
                if area {
                    c.fields.mTaskArea = s as u32;
                } else {
                    c.fields.mTaskObject = s as u32;
                }
            }
            // the original indexes its list with an unset selection when there is none: nothing stored then
            if let Some(s) = c.choice(combo + 4).selected {
                if let Some(a) = actions.get(s as usize) {
                    c.fields.mTaskAction = a as u32;
                }
            }
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide(Caption, 5);
            c.align(5, AL_LEFT);
            c.hide(Caption, 3);
            c.hide(Caption, 4);
            c.hide_target(scen);
            c.hide_choice(combo + 4);
        }
        EE_SCREENS_SEET_LOAD => {
            let target = if area { c.fields.mTaskArea } else { c.fields.mTaskObject };
            let value = c.fields.mTaskAction as i32;
            c.select_target(scen, target as u32);
            let found = actions.position(value);
            match found {
                Some(p) => c.select_choice(combo + 4, p as u32),
                None => {
                    if !c.choice(combo + 4).lines.is_empty() {
                        c.select_choice(combo + 4, 0);
                    }
                }
            }
        }
        EE_SCREENS_SEET_SHOW => {
            to_label(c, 5);
            let x = c.right(Caption, 5) + 5.0;
            let title = if area { IDS_AREA } else { IDS_TRIGGER_SCREEN_TAB_OBJECT };
            label(c, 3, title, x, 616.0, 200.0, 20.0);
            let y = c.bottom(Caption, 3) + 5.0;
            c.show_target(
                scen,
                [x, y],
                200,
                Some(if area { (MODE_AREA, NameList::Areas) } else { (MODE_OBJECT, NameList::Objects) }),
            );
            let y = c.target_rect(scen)[3] + 10.0;
            label(c, 4, IDS_ACTION, x, y, 200.0, 20.0);
            let y = c.bottom(Caption, 4) + 5.0;
            let mut lines = Vec::new();
            actions.clear();
            for id in IDS_NORMAL..=IDS_TRIGGER_GARRISON {
                lines.push(c.string(id));
                actions.push(id.wrapping_sub(TASK_ACTION_BASE) as i32);
            }
            for (id, name) in c.calamities() {
                actions.push(id.wrapping_add(6) as i32);
                lines.push(c.string(name));
            }
            c.show_choice(combo + 4, [x, y], 200, lines);
        }
        _ => {}
    }
}

/// `EESETSETSetObjectStance`: the stance (`mEffectComboBoxes[1]`).
fn stance<H: SeplHost + ?Sized>(c: &mut Fx<H>, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            if let Some(s) = c.choice(5).selected {
                c.fields.mStance = s as u32;
            }
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide(Caption, 3);
            c.hide(Caption, 4);
            c.hide_choice(5);
        }
        EE_SCREENS_SEET_LOAD => {
            let s = c.fields.mStance;
            c.select_choice(5, s as u32);
        }
        EE_SCREENS_SEET_SHOW => {
            to_label(c, 3);
            let x = c.right(Caption, 3) + 5.0;
            label(c, 4, IDS_TRIGGER_EDITOR_STANCE, x, 641.0, 200.0, 20.0);
            let y = c.bottom(Caption, 4) + 5.0;
            c.show_choice_ids(5, [x, y], 200, IDS_TRIGGER_UNIT_BEHAVIOR_FIRST..=IDS_AGGRESSIVE);
        }
        _ => {}
    }
}

/// `EESETSETSetObjectAttribute` and `EESETSETSetObjectClassAttribute` (`class`: the armour attributes from 20,
/// increase or decrease only): the attribute (`mEffectComboBoxes[0]`), the mode (`[1]`), percent (`mCheckBoxes[0]`),
/// the amount (`mEditBoxes[0]`).
fn attribute<H: SeplHost + ?Sized>(c: &mut Fx<H>, class: bool, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            let percent = c.effect_check(0);
            c.fields.mUsesPercent = percent;
            // the original stores an unset selection when there is none: kept then
            if let Some(s) = c.choice(5).selected {
                c.fields.mAttributeMode = s as u32;
            }
            if let Some(s) = c.choice(4).selected {
                c.fields.mAttribute = if class { s.wrapping_add(0x14) as u32 } else { s as u32 };
            }
            let amount = c.amount().value();
            c.fields.mAttributeAmount = amount as u32;
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide_choice(5);
            c.hide_choice(4);
            c.hide(Caption, 3);
            c.hide_check(0);
            c.hide_amount();
        }
        EE_SCREENS_SEET_LOAD => {
            let (a, mode, amount, percent) =
                (c.fields.mAttribute, c.fields.mAttributeMode, c.fields.mAttributeAmount, c.fields.mUsesPercent);
            if class {
                c.select_choice(4, a.wrapping_sub(0x14) as u32);
                if c.choice(4).selected.is_none() {
                    c.select_choice(4, 0);
                }
                c.select_choice(5, if mode < 2 { mode as u32 } else { 0 });
                c.set_amount(amount as i32);
                c.set_checked(0, percent);
            } else {
                c.select_choice(4, a as u32);
                c.select_choice(5, mode as u32);
                c.set_amount(amount as i32);
                c.set_checked(0, percent);
            }
        }
        EE_SCREENS_SEET_SHOW => {
            label(c, 3, IDS_TRIGGER_EDITOR_ATTRIBUTE_7695, 430.0, 616.0, 200.0, 20.0);
            let ids = if class {
                IDS_TRIGGER_ARMOR_ATTRIBUTE_FIRST..=IDS_CAMERA_FOCUS_PLUS
            } else {
                IDS_TRIGGER_ATTRIBUTE_FIRST..=0x71c0 - 1
            };
            c.show_choice_ids(4, [430.0, 641.0], 200, ids);
            let y = c.choice_rect(4)[3] + 10.0;
            c.show_choice_ids(5, [430.0, y], 100, IDS_INCREASE..=if class { IDS_DECREASE } else { IDS_EXACTLY });
            let y = c.choice_rect(5)[3] + 5.0;
            c.show_check(0, Some(IDS_USE_PERCENT), 430.0, y, 100);
            let (x, y) = (c.choice_rect(5)[2] + 5.0, c.choice_rect(5)[1]);
            c.set_amount(0);
            c.show_amount(x, y);
        }
        _ => {}
    }
}

/// `EESETSETSetObjectOwner`: the new owner (`mPlayers[0]`).
fn owner<H: SeplHost + ?Sized>(c: &mut Fx<H>, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            let p = c.player(0);
            c.fields.mNewOwner = p as u32;
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide(Caption, 3);
            c.align(3, AL_LEFT);
            c.hide(Caption, 4);
            c.display_player(0, false);
        }
        EE_SCREENS_SEET_LOAD => {
            let p = c.fields.mNewOwner;
            c.set_player(0, p as u32);
        }
        EE_SCREENS_SEET_SHOW => {
            to_label(c, 3);
            let x = c.right(Caption, 3) + 5.0;
            label(c, 4, IDS_TRIGGER_EDITOR_OWNER, x, 641.0, 175.0, 20.0);
            let y = c.bottom(Caption, 4) + 5.0;
            c.locate_player(0, x, y);
            c.player_flags(0, 0xe7);
            c.display_player(0, true);
        }
        _ => {}
    }
}

/// `EESETSETSetObjectName`: the class's new name (`mTextEditBox`).
fn class_name<H: SeplHost + ?Sized>(c: &mut Fx<H>, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            let name = c.edit_text(EffectText::Line);
            c.set_effect_text(EE_SCREENS_SEET_S_NEW_NAME, &name);
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide_text(EffectText::Line);
            c.hide(Caption, 3);
        }
        EE_SCREENS_SEET_LOAD => {
            let name = c.effect_text(EE_SCREENS_SEET_S_NEW_NAME);
            c.set_edit_text(EffectText::Line, &name);
        }
        EE_SCREENS_SEET_SHOW => {
            label(c, 3, IDS_TRIGGER_EDITOR_NAME, 430.0, 641.0, 150.0, 20.0);
            c.show_text(EffectText::Line, 430.0, 666.0, 150);
        }
        _ => {}
    }
}

/// `EESETSETLogObject` (face an object): the degrees (`mEditBoxes[0]`) and snap (`mCheckBoxes[0]`) beside the
/// object combo box.
fn face_object<H: SeplHost + ?Sized>(c: &mut Fx<H>, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            let degrees = c.amount().value();
            c.fields.mAttributeAmount = degrees as u32;
            let snap = c.effect_check(0);
            c.fields.mUsesPercent = snap;
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide(Caption, 3);
            c.hide(Caption, 4);
            c.hide_check(0);
            c.hide_amount();
        }
        EE_SCREENS_SEET_LOAD => {
            let (degrees, snap) = (c.fields.mAttributeAmount, c.fields.mUsesPercent);
            c.set_amount(degrees as i32);
            c.set_checked(0, snap);
        }
        EE_SCREENS_SEET_SHOW => {
            let x = c.target_rect(1)[2] + 5.0;
            label(c, 3, IDS_DEGREES, x, 641.0, 100.0, 20.0);
            let (x, y) = (c.target_rect(1)[2] + 5.0, c.target_rect(1)[1]);
            c.set_amount(0);
            c.show_amount(x, y);
            let x = c.amount().rect()[2] + 50.0;
            label(c, 4, IDS_SNAP, x, 641.0, 100.0, 20.0);
            let (x, y) = (c.amount().rect()[2] + 50.0, c.target_rect(1)[1]);
            c.show_check(0, None, x, y, 20);
        }
        _ => {}
    }
}
