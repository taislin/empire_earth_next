//! The player effect types (`EESETSETPlayer` and its twelve actions: `EESETSETPlayerVictory` (victory, defeat),
//! `EESETSETPlayerView` (the script camera), `EESETSETPlayerDiplomacy`, `EESETSETPlayerResource`,
//! `EESETSETPlayerTechnology`, `EESETSETPlayerCivPoint`, the camera fades and visibility, `EESETSETMiniMapFlare`) over
//! the effect screen's controls (`editor_effects.rs`).

// the entry's `c_ulong`/`c_long` fields are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::screens::editor_effects::*;
use crate::screens::editor_players::SeplHost;
use std::sync::atomic::Ordering;

/// `kSMPlayerAction*`.
const SCRIPT_CAMERA: u32 = 1;
const DIPLOMACY: u32 = 3;
const ATTRIBUTE: u32 = 4;
const TECH_TREE: u32 = 5;
const CIV_POINTS: u32 = 6;
const MINI_MAP_FLARE: u32 = 11;

/// The player family: its action and the technology type's list (`mTechnologies`, built on its first Show).
#[derive(Debug, Default)]
pub struct PlayerTypes {
    pub family: Family,
    pub technologies: ChoiceIds,
}

impl PlayerTypes {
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
                    c.fields.mPlayerAction = s as u32;
                    self.family.current.store(s, Ordering::Relaxed);
                }
                let p = c.player(0);
                c.fields.mPlayer = p as u32;
                self.sub(c, cur(), EE_SCREENS_SEET_HIDE);
                self.sub(c, cur(), EE_SCREENS_SEET_STORE);
            }
            EE_SCREENS_SEET_HIDE => {
                c.hide(Caption, 0);
                c.hide(Caption, 1);
                c.hide(Caption, 2);
                c.display_player(0, false);
                c.hide_choice(0);
                self.sub(c, cur(), EE_SCREENS_SEET_HIDE);
            }
            EE_SCREENS_SEET_LOAD => {
                let action = c.fields.mPlayerAction;
                load_action(c, &self.family, action as u32);
                self.sub(c, cur(), EE_SCREENS_SEET_SHOW);
                let p = c.fields.mPlayer;
                c.set_player(0, p as u32);
                self.sub(c, cur(), EE_SCREENS_SEET_LOAD);
            }
            EE_SCREENS_SEET_SHOW => {
                show_actions(c, IDS_PLAYER_EFFECT, 210.0, IDS_TRIGGER_PLAYER_EFFECT_FIRST, IDS_MINI_MAP_FLARE);
                label(c, 2, IDS_SE_PLAYER, 220.0, 641.0, 175.0, 20.0);
                c.locate_player(0, 220.0, 666.0);
                c.player_flags(0, 0x80);
                c.display_player(0, true);
            }
            EE_SCREENS_SEET_UPDATE_NAME => self.update_name(c),
            _ => {}
        }
    }

    /// `UpdateName`: `<first word of the action> <player> <detail>` (the other player and stance, the attribute,
    /// the technology added or removed, the amount).
    fn update_name<H: SeplHost + ?Sized>(&self, c: &mut Fx<H>) {
        if !default_named(c) {
            return;
        }
        let p = c.player(0);
        let player = player_name(c, p);
        let cur = self.family.current.load(Ordering::Relaxed);
        let action = c.string(cur.wrapping_add(IDS_TRIGGER_PLAYER_EFFECT_FIRST));
        let mut detail = Vec::new();
        match cur {
            DIPLOMACY => {
                let other = c.player(1);
                detail = player_name(c, other);
                detail.push(b' ');
                detail.extend_from_slice(c.choice(5).text());
            }
            ATTRIBUTE => detail = c.choice(5).text().to_vec(),
            TECH_TREE => {
                detail.extend_from_slice(if c.radio_checked(2) { b" + " } else { b" - " });
                detail.extend_from_slice(c.choice(5).text());
            }
            CIV_POINTS => detail = c.amount().text.as_bytes().to_vec(),
            _ => {}
        }
        let mut name = b"<".to_vec();
        name.extend_from_slice(first_word(&action));
        name.push(b' ');
        name.extend_from_slice(&player);
        name.push(b' ');
        name.extend_from_slice(&detail);
        name.push(b'>');
        rename(c, &name);
    }

    fn sub<H: SeplHost + ?Sized>(&self, c: &mut Fx<H>, k: u32, slot: u32) {
        match k {
            SCRIPT_CAMERA => camera(c, slot),
            DIPLOMACY => diplomacy(c, slot),
            ATTRIBUTE => attribute(c, slot),
            TECH_TREE => self.technology(c, slot),
            CIV_POINTS => civ_points(c, slot),
            MINI_MAP_FLARE => flare(c, slot),
            // victory, defeat, the camera fades, visibility on and off
            0..=11 => match slot {
                EE_SCREENS_SEET_LOAD => {
                    let p = c.fields.mPlayer;
                    c.set_player(0, p as u32);
                }
                EE_SCREENS_SEET_SHOW => c.player_flags(0, 0xde),
                _ => {}
            },
            _ => {}
        }
    }

    /// `EESETSETPlayerTechnology`: add (`mRadioButtons[2]`) or remove (`[3]`) the technology (`mEffectComboBoxes[1]`).
    fn technology<H: SeplHost + ?Sized>(&self, c: &mut Fx<H>, slot: u32) {
        match slot {
            EE_SCREENS_SEET_STORE => {
                // the original indexes its list with an unset selection when there is none: nothing stored then
                if let Some(s) = c.choice(5).selected {
                    if let Some(t) = self.technologies.get(s as usize) {
                        c.fields.mTechnology = t as i32;
                    }
                }
                let add = c.radio_checked(2);
                c.fields.mIsAddTechnology = add;
            }
            EE_SCREENS_SEET_HIDE => {
                c.hide_radio(2);
                c.hide_radio(3);
                c.hide(Caption, 3);
                c.hide_choice(5);
            }
            EE_SCREENS_SEET_LOAD => {
                let p = c.fields.mPlayer;
                c.set_player(0, p as u32);
                let t = c.fields.mTechnology;
                let found = self.technologies.position(t as i32);
                c.select_choice(5, found.map_or(0, |p| p as u32));
                let add = c.fields.mIsAddTechnology;
                c.check(if add { 2 } else { 3 });
            }
            EE_SCREENS_SEET_SHOW => {
                if self.technologies.is_empty() {
                    let techs = c.techs();
                    self.technologies.replace(techs);
                }
                radio(c, 2, IDS_TRIGGER_EDITOR_ADD, 405.0, 616.0);
                let y = c.radio_edge(2, 3) + 1.0;
                radio(c, 3, IDS_SE_REMOVE, 405.0, y);
                label(c, 3, IDS_TECHNOLOGY, 405.0, 666.0, 254.0, 20.0);
                let y = c.bottom(Caption, 3) + 3.0;
                let mut lines = Vec::new();
                for t in self.technologies.snapshot() {
                    let line = c.tech_line(t);
                    lines.push(line);
                }
                c.show_choice(5, [405.0, y], 254, lines);
                c.player_flags(0, 0x98);
            }
            _ => {}
        }
    }
}

/// `EESETSETPlayerCivPoint`: the amount (`mEditBoxes[0]`).
fn civ_points<H: SeplHost + ?Sized>(c: &mut Fx<H>, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            let n = c.amount().value();
            c.fields.mCivPoints = n as u32;
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide(Caption, 3);
            c.hide_amount();
        }
        EE_SCREENS_SEET_LOAD => {
            let (p, n) = (c.fields.mPlayer, c.fields.mCivPoints);
            c.set_player(0, p as u32);
            c.set_amount(n as i32);
        }
        EE_SCREENS_SEET_SHOW => {
            label(c, 3, IDS_AMOUNT, 405.0, 641.0, 75.0, 20.0);
            let y = (f64::from(c.bottom(Caption, 3)) + 5.0) as f32;
            c.set_amount(1);
            c.show_amount(405.0, y);
            c.player_flags(0, 0x88);
        }
        _ => {}
    }
}

/// `EESETSETPlayerDiplomacy`: the other player (`mPlayers[1]`) and the stance (`mEffectComboBoxes[1]`).
fn diplomacy<H: SeplHost + ?Sized>(c: &mut Fx<H>, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            let other = c.player(1);
            c.fields.mDiplomacyPlayer = other as u32;
            if let Some(s) = c.choice(5).selected {
                c.fields.mDiplomacy = s as u32;
            }
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide(Caption, 3);
            c.hide(Caption, 4);
            c.display_player(1, false);
            c.hide(Caption, 5);
            c.hide_choice(5);
        }
        EE_SCREENS_SEET_LOAD => {
            let (p, other, stance) = (c.fields.mPlayer, c.fields.mDiplomacyPlayer, c.fields.mDiplomacy);
            c.set_player(0, p as u32);
            c.set_player(1, other as u32);
            c.select_choice(5, stance as u32);
        }
        EE_SCREENS_SEET_SHOW => {
            c.set_rect(Caption, 3, 405.0, 666.0, 20.0, 20.0);
            c.text_id(3, IDS_TO);
            c.align(3, AL_CENTER);
            c.show(Caption, 3);
            let x = c.right(Caption, 3) + 10.0;
            label(c, 4, IDS_SE_PLAYER, x, 641.0, 175.0, 20.0);
            c.locate_player(1, x, 666.0);
            c.player_flags(1, 0x99);
            c.display_player(1, true);
            let y = c.player_rect(1)[3] + 5.0;
            label(c, 5, IDS_TRIGGER_EDITOR_DIPLOMACY, x, y, 100.0, 20.0);
            let y = c.bottom(Caption, 5) + 3.0;
            c.show_choice_ids(5, [x, y], 100, IDS_ALLIED..=IDS_TRIGGER_ENEMY);
            c.player_flags(0, 0x99);
        }
        _ => {}
    }
}

/// The two statistics listed as "for future use" (`j - 0x79e0` 22 and 23).
const STAT_BASE: u32 = 0x79e0;

/// `EESETSETPlayerResource`: the attribute (`mEffectComboBoxes[1]`), the mode (`mComboBoxes[2]`), the amount
/// (`mEditBoxes[0]`).
fn attribute<H: SeplHost + ?Sized>(c: &mut Fx<H>, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            if let Some(s) = c.choice(5).selected {
                c.fields.mPlayerAttribute = s as u32;
            }
            if let Some(s) = c.choice(2).selected {
                c.fields.mPlayerAttributeMode = s as u32;
            }
            let n = c.amount().value();
            c.fields.mPlayerAttributeAmount = n as u32;
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide(Caption, 3);
            c.hide_choice(5);
            c.hide_choice(2);
            c.hide(Caption, 4);
            c.hide_amount();
        }
        EE_SCREENS_SEET_LOAD => {
            let p = c.fields.mPlayer;
            c.set_player(0, p as u32);
            let a = c.fields.mPlayerAttribute;
            if c.choice(5).selected != Some(a as u32) {
                c.select_choice(5, a as u32);
            }
            let mode = c.fields.mPlayerAttributeMode;
            if c.choice(2).selected != Some(mode as u32) {
                c.select_choice(2, mode as u32);
            }
            let n = c.fields.mPlayerAttributeAmount;
            c.set_amount(n as i32);
        }
        EE_SCREENS_SEET_SHOW => {
            label(c, 3, IDS_TRIGGER_EDITOR_ATTRIBUTE, 405.0, 641.0, 75.0, 20.0);
            let x = c.right(Caption, 3) + 5.0;
            let mut lines = Vec::new();
            for i in 0..=10 {
                lines.push(c.string(i + IDS_TRIGGER_RESOURCE_FIRST));
            }
            let variable = c.string(IDS_VARIABLE);
            for j in 0..10 {
                let mut line = variable.clone();
                line.extend_from_slice(j.to_string().as_bytes());
                lines.push(line);
            }
            for j in IDS_RESOURCE_NAME_FIRST..=IDS_RESOURCE_NAME_IRON {
                let first = c.string(j);
                for which in [IDS_SENT, IDS_RECEIVED] {
                    let second = c.string(which);
                    let mut line = first.clone();
                    line.push(b' ');
                    line.extend_from_slice(&second);
                    lines.push(line);
                }
            }
            for j in IDS_BUILDINGS_LOST..=IDS_STAT_FOR_FUTURE_USE6 {
                let future = matches!(j.wrapping_sub(STAT_BASE), 22 | 23);
                lines.push(c.string(if future { IDS_STAT_FOR_FUTURE_USE6 } else { j }));
            }
            for i in 0..=5 {
                lines.push(c.string(i + IDS_TRIGGER_PLAYER_SETTING_FIRST));
            }
            c.show_choice(5, [x, 641.0], 125, lines);
            let y = c.bottom(Caption, 3) + 3.0;
            c.show_choice_ids(2, [x, y], 165, IDS_TO_EXACTLY..=IDS_TO_DECREASE_BY);
            let y = c.choice_rect(2)[3] + 5.0;
            label(c, 4, IDS_AMOUNT, x, y, 75.0, 20.0);
            let x = c.choice_rect(2)[2] - 60.0;
            c.set_amount(0);
            c.show_amount(x, y);
            c.player_flags(0, 0x98);
        }
        _ => {}
    }
}

/// The area/object radios (`mRadioButtons[radio]`, `[radio + 1]`) and their label and scenario combo box set from
/// the effect: the area or the object `which` picked with the combo box's event held off.
fn load_area_object<H: SeplHost + ?Sized>(
    c: &mut Fx<H>,
    radio: u32,
    label: u32,
    scen: u32,
    area: bool,
    which: (u32, u32),
) {
    if area {
        c.check(radio);
    } else {
        c.check(radio + 1);
    }
    c.fill_area_object(label, scen, area);
    c.select_target(scen, if area { which.0 } else { which.1 });
}

/// "----" over an area/object combo box (`mLabels[k]`, 175 by 18).
fn dashes<H: SeplHost + ?Sized>(c: &mut Fx<H>, k: u32, x: f32, y: f32) {
    c.set_rect(Caption, k, x, y, 175.0, 18.0);
    c.text(k, b"----");
    c.show(Caption, k);
}

/// The player label and picker moved below (the camera and flare types).
fn player_below<H: SeplHost + ?Sized>(c: &mut Fx<H>, x: f32, label_y: f32, picker_y: f32) {
    c.player_flags(0, 0x88);
    c.locate(Caption, 2, x, label_y);
    c.locate_player(0, x, picker_y);
    c.player_flags(0, 0x88);
}

/// `EESETSETPlayerView` (the script camera): move to (`mRadioButtons[0..2]`, `mScenarioComboBoxes[1]`), face
/// (`[2..4]`, `[2]`), follow and track (`mCheckBoxes[1]`, `[0]`), the scroll speed and zoom sliders (`[0]`, `[1]`).
fn camera<H: SeplHost + ?Sized>(c: &mut Fx<H>, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            let area = c.radio_checked(0);
            c.fields.mUsesLocationArea = area;
            if let Some(s) = c.target(1).selected {
                if area {
                    c.fields.mLocationArea = s as u32;
                } else {
                    c.fields.mLocationObject = s as u32;
                }
            }
            let area = c.radio_checked(2);
            c.fields.mUsesTargetArea = area;
            if let Some(s) = c.target(2).selected {
                if area {
                    c.fields.mTargetArea = s as u32;
                } else {
                    c.fields.mTargetObject = s as u32;
                }
            }
            let follow = c.effect_check(1);
            c.fields.mIsAttack = follow;
            let track = c.effect_check(0);
            c.fields.mUsesFavorites = track;
            let v = c.slider(0);
            c.fields.mIntValue1 = v as i32;
            let v = c.slider(1);
            c.fields.mIntValue2 = v as i32;
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide(Caption, 3);
            c.hide_target(1);
            c.hide_radio(1);
            c.hide_radio(0);
            c.hide(Caption, 5);
            c.hide(Caption, 6);
            c.hide_check(1);
            c.hide_check(0);
            c.hide(Caption, 4);
            c.hide_target(2);
            c.hide_radio(3);
            c.hide_radio(2);
            c.hide(Slider, 0);
            c.hide(Slider, 1);
            c.set_role(0, SliderRole::None);
            c.set_role(1, SliderRole::None);
            for k in [7, 9, 8, 10] {
                c.hide(Caption, k);
            }
            c.locate(Caption, 2, 220.0, 641.0);
            c.locate_player(0, 220.0, 666.0);
        }
        EE_SCREENS_SEET_LOAD => {
            let p = c.fields.mPlayer;
            c.set_player(0, p as u32);
            let e = c.fields;
            load_area_object(c, 0, 3, 1, e.mUsesLocationArea, (e.mLocationArea as u32, e.mLocationObject as u32));
            load_area_object(c, 2, 4, 2, e.mUsesTargetArea, (e.mTargetArea as u32, e.mTargetObject as u32));
            c.set_checked(1, e.mIsAttack);
            c.set_checked(0, e.mUsesFavorites);
            c.set_slider(0, e.mIntValue1 as i32);
            c.fire_range(0);
            c.set_slider(1, e.mIntValue2 as i32);
            c.fire_range(1);
            c.bind_pair(0, RadioAction::Camera);
            c.bind_pair(2, RadioAction::Camera);
        }
        EE_SCREENS_SEET_SHOW => {
            radio(c, 0, IDS_USE_AREA, 220.0, 641.0);
            let y = c.radio_edge(0, 3) + 1.0;
            radio(c, 1, IDS_TRIGGER_EDITOR_USE_OBJECT_76AF, 220.0, y);
            let y = c.radio_edge(1, 3) + 3.0;
            dashes(c, 3, 220.0, y);
            let y = c.bottom(Caption, 3) + 1.0;
            c.show_target(1, [220.0, y], 0xaf, None);
            player_below(c, 10.0, 690.0, 713.0);
            label(c, 5, IDS_MOVE_CAMERA, 220.0, 616.0, 175.0, 20.0);
            let x = c.right(Caption, 5) + 5.0;
            radio(c, 2, IDS_USE_AREA, x, 641.0);
            let y = c.radio_edge(2, 3) + 1.0;
            radio(c, 3, IDS_TRIGGER_EDITOR_USE_OBJECT_76AF, x, y);
            let (x, y) = (c.right(Caption, 5) + 5.0, c.radio_edge(3, 3) + 3.0);
            dashes(c, 4, x, y);
            let y = c.bottom(Caption, 4) + 1.0;
            c.show_target(2, [x, y], 0xaf, None);
            player_below(c, 10.0, 690.0, 713.0);
            let x = c.right(Caption, 5) + 5.0;
            label(c, 6, IDS_FACE_CAMERA, x, 616.0, 175.0, 20.0);
            let x = c.right(Caption, 6) + 5.0;
            c.show_check(1, Some(IDS_FOLLOW), x, 616.0, 100);
            c.show_check(0, Some(IDS_TRACK), x + 109.0, 616.0, 100);
            let (x, y) = (c.right(Caption, 6) + 5.0, c.radio_edge(3, 3) + 3.0);
            label(c, 8, IDS_ZOOM_LEVEL, x, y, 140.0, 20.0);
            let x2 = c.right(Caption, 8) + 1.0;
            c.set_rect(Caption, 10, x2, y, 70.0, 20.0);
            c.show(Caption, 10);
            let y = c.bottom(Caption, 8) + 1.0;
            c.set_rect(Slider, 1, x, y, 210.0, 20.0);
            c.range(1, 0, 0x65);
            c.show(Slider, 1);
            c.set_role(1, SliderRole::Zoom);
            let v = c.slider(1);
            c.number(10, v.wrapping_sub(10));
            label(c, 7, IDS_SCROLL_SPEED, x, 641.0, 140.0, 20.0);
            let x2 = c.right(Caption, 7) + 1.0;
            c.set_rect(Caption, 9, x2, 641.0, 70.0, 20.0);
            c.show(Caption, 9);
            let y = c.bottom(Caption, 7) + 1.0;
            c.set_rect(Slider, 0, x, y, 210.0, 20.0);
            c.range(0, 0, 100);
            c.show(Slider, 0);
            c.set_role(0, SliderRole::Scroll);
            let v = c.slider(0);
            c.number(9, v);
        }
        _ => {}
    }
}

/// `EESETSETMiniMapFlare`: the flare's area or object (`mRadioButtons[0..2]`, `mScenarioComboBoxes[1]`).
fn flare<H: SeplHost + ?Sized>(c: &mut Fx<H>, slot: u32) {
    match slot {
        EE_SCREENS_SEET_STORE => {
            let area = c.radio_checked(0);
            c.fields.mUsesLocationArea = area;
            if let Some(s) = c.target(1).selected {
                if area {
                    c.fields.mLocationArea = s as u32;
                } else {
                    c.fields.mLocationObject = s as u32;
                }
            }
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide(Caption, 3);
            c.hide_target(1);
            c.hide_radio(1);
            c.hide_radio(0);
        }
        EE_SCREENS_SEET_LOAD => {
            let p = c.fields.mPlayer;
            c.set_player(0, p as u32);
            let e = c.fields;
            load_area_object(c, 0, 3, 1, e.mUsesLocationArea, (e.mLocationArea as u32, e.mLocationObject as u32));
            c.bind_pair(0, RadioAction::Camera);
        }
        EE_SCREENS_SEET_SHOW => {
            radio(c, 0, IDS_USE_AREA, 430.0, 641.0);
            let y = c.radio_edge(0, 3) + 1.0;
            radio(c, 1, IDS_TRIGGER_EDITOR_USE_OBJECT_76AF, 430.0, y);
            let x = c.radio_edge(1, 2) + 10.0;
            dashes(c, 3, x, 641.0);
            let y = c.bottom(Caption, 3) + 1.0;
            c.show_target(1, [x, y], 0xaf, None);
            player_below(c, 220.0, 641.0, 666.0);
        }
        _ => {}
    }
}
