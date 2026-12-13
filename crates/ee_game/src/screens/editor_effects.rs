//! The scenario editor's effect types whole in Rust (`EESETSEffectType` and every `EESETSET*` class, once
//! `EESETSETAI.cpp`, `EESETSETGame.cpp`, `EESETSETLogObject.cpp`, `EESETSETMaintainObject.cpp`, `EESETSETMedia.cpp`,
//! `EESETSETMSDCameraScrollChange.cpp`, `EESETSETObject.cpp`, `EESETSETPlayer.cpp`, `EESETSETSAAAttributeChange.cpp`,
//! `EESETSETSetObjectStance.cpp`): what each effect type and action shows on the effect screen's shared controls
//! (`EESETSEffectControls`), stores into the effect, loads from it and names it.
//!
//! The editor draft retains positions, alignment and text for all thirteen captions.
//! Host calls still provide scenario resources and the underlying effect records.
//! A host call can come back into the types (a combo box's event changes the action, the effect combo boxes rename
//! the effect): the types are used through `&self`, with selections and ID lists read before each
//! host call.

// the entry's `c_ulong`/`c_long` fields are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::sync::{
    atomic::{AtomicU32, Ordering},
    Mutex,
};

use super::editor_trigx::Statement;
use ee_sim::scenario::fields::EeScenarioEffectFields;

use crate::screens::editor_players::SeplHost;
pub(crate) use crate::screens::editor_tscreen::sliders::Role as SliderRole;

pub(crate) use crate::screens::editor_tscreen::EffectText;

// The host takes the effect handle in args[1]. Text, object ids and the entry result
// use separate fields of Statement. Integer arguments retain their original indices.

/// The string i2 / the string i2 as a `sprintf` format of the number i3 into the output slice -> the length.
pub const EE_SCREENS_SEET_OP_STRING: u32 = 53;
pub const EE_SCREENS_SEET_OP_FORMAT_NUMBER: u32 = 54;
/// The trigger tab's name box set to the input text / its name (`GetName`) into the output slice.
pub const EE_SCREENS_SEET_OP_SET_NAME_BOX: u32 = 56;
pub const EE_SCREENS_SEET_OP_NAME_BOX: u32 = 57;
/// The effect p1's text i2 (`EE_SCREENS_SEET_S_*`) into the output slice / set to the input text.
pub const EE_SCREENS_SEET_OP_EFFECT_TEXT: u32 = 58;
pub const EE_SCREENS_SEET_OP_SET_EFFECT_TEXT: u32 = 59;
/// The effect p1's objects: -> their count / the object i2 / set to the borrowed id list.
pub const EE_SCREENS_SEET_OP_OBJECT_COUNT: u32 = 60;
pub const EE_SCREENS_SEET_OP_OBJECT: u32 = 61;
pub const EE_SCREENS_SEET_OP_SET_OBJECTS: u32 = 62;
/// The scenario's names of the kind i2 kept by the host -> their count / the kept name i2 into the output slice.
pub const EE_SCREENS_SEET_OP_NAMES: u32 = 63;
pub const EE_SCREENS_SEET_OP_NAME: u32 = 64;
/// The scenario object / trigger i2's name into the output slice -> its length, -1 when there is none.
pub const EE_SCREENS_SEET_OP_OBJECT_NAME: u32 = 65;
pub const EE_SCREENS_SEET_OP_TRIGGER_NAME: u32 = 66;
/// -> the calamity class count / whether the class i2 exists (its id into i2, its name into i3).
pub const EE_SCREENS_SEET_OP_CALAMITY_COUNT: u32 = 67;
pub const EE_SCREENS_SEET_OP_CALAMITY: u32 = 68;
/// -> the graphic effect count / whether the effect i2 exists and is listed for scenarios (id into i2, name i3).
pub const EE_SCREENS_SEET_OP_GRAPHIC_COUNT: u32 = 69;
pub const EE_SCREENS_SEET_OP_GRAPHIC: u32 = 70;
/// -> the computer player behaviours' count / the behaviour i2's value i3 (`EE_SCREENS_SEET_B_*`).
pub const EE_SCREENS_SEET_OP_BEHAVIOR_COUNT: u32 = 71;
pub const EE_SCREENS_SEET_OP_BEHAVIOR: u32 = 72;
/// -> the unit types' count / the type i2's: -1 not scenario selectable, else its domain (`EE_SCREENS_SEET_D_*`),
/// its unit type into i2 and its name string into i3.
pub const EE_SCREENS_SEET_OP_UNIT_TYPE_COUNT: u32 = 73;
pub const EE_SCREENS_SEET_OP_UNIT_TYPE: u32 = 74;
/// -> the unit type i2's name string.
pub const EE_SCREENS_SEET_OP_UNIT_NAME: u32 = 75;
/// The editor's technologies kept by the host (the tree's nodes shown in the editor and the epochs, sorted by
/// name; i2 = 1: only those making no unit, the condition types') -> their count / the kept technology i2 / the technology i2's line into the output slice.
pub const EE_SCREENS_SEET_OP_TECHS: u32 = 76;
pub const EE_SCREENS_SEET_OP_TECH: u32 = 77;
pub const EE_SCREENS_SEET_OP_TECH_LINE: u32 = 78;
/// The technology i2's name (the unit class's for a unit-making node, "" for none) into the output slice.
pub const EE_SCREENS_SEET_OP_TECH_NAME: u32 = 82;
/// Look up the scenario condition or effect at i2 and return its packed store id in Statement::object.
pub const EE_SCREENS_SEET_OP_ENTRY: u32 = 85;
/// The conditions' / effects' list operation i2 (`EE_SCREENS_SEOB_SM_*`) on the entry i3.
pub const EE_SCREENS_SEET_OP_LIST: u32 = 86;
/// The trigger tab's i2 (`EE_SCREENS_SEET_TS_*`).
pub const EE_SCREENS_SEET_OP_TSCREEN: u32 = 88;
/// The trigger tab's description box's whole text into the output slice / set to the input text.
pub const EE_SCREENS_SEET_OP_TEXT_BOX: u32 = 89;
pub const EE_SCREENS_SEET_OP_SET_TEXT_BOX: u32 = 90;
/// The player count from the player tab.
pub const EE_SCREENS_SEET_OP_PLAYER_COUNT: u32 = 91;
/// The trigger tab's description box (and alphabetical sort) hidden, its alphabetical sort shown, its description
/// box shown (`EE_SCREENS_SEET_OP_TSCREEN`).
pub const EE_SCREENS_SEET_TS_HIDE_TEXT: i32 = 0;
pub const EE_SCREENS_SEET_TS_SHOW_ALPHA_SORT: i32 = 1;
pub const EE_SCREENS_SEET_TS_SHOW_TEXT: i32 = 2;

/// The effect's texts: its name, new name, message, file name, description.
pub const EE_SCREENS_SEET_S_NAME: i32 = 0;
pub const EE_SCREENS_SEET_S_NEW_NAME: i32 = 1;
pub const EE_SCREENS_SEET_S_MESSAGE: i32 = 2;
pub const EE_SCREENS_SEET_S_FILE_NAME: i32 = 3;
pub const EE_SCREENS_SEET_S_DESCRIPTION: i32 = 4;
/// A condition's chat text; the entry's text (the trigger tab's description box).
pub const EE_SCREENS_SEET_S_CHAT: i32 = 5;
pub const EE_SCREENS_SEET_S_TEXT: i32 = 6;

/// A behaviour's values: settable, the first, second and float sliders' minimum and maximum, the float scale.
pub const EE_SCREENS_SEET_B_SETTABLE: i32 = 0;
pub const EE_SCREENS_SEET_B_INT1_MIN: i32 = 1;
pub const EE_SCREENS_SEET_B_INT1_MAX: i32 = 2;
pub const EE_SCREENS_SEET_B_INT2_MIN: i32 = 3;
pub const EE_SCREENS_SEET_B_INT2_MAX: i32 = 4;
pub const EE_SCREENS_SEET_B_FLOAT_MIN: i32 = 5;
pub const EE_SCREENS_SEET_B_FLOAT_MAX: i32 = 6;
pub const EE_SCREENS_SEET_B_FLOAT_SCALE: i32 = 7;

/// A unit type's domain: air, sea, land.
pub const EE_SCREENS_SEET_D_AIR: i32 = 0;
pub const EE_SCREENS_SEET_D_SEA: i32 = 1;
pub const EE_SCREENS_SEET_D_LAND: i32 = 2;

/// The type slots (`EESETSEffectType`'s virtuals): ChangeAction, Store, VirtualC (hide), Load, Show, UpdateName.
pub const EE_SCREENS_SEET_CHANGE_ACTION: u32 = 1;
pub const EE_SCREENS_SEET_STORE: u32 = 2;
pub const EE_SCREENS_SEET_HIDE: u32 = 3;
pub const EE_SCREENS_SEET_LOAD: u32 = 4;
pub const EE_SCREENS_SEET_SHOW: u32 = 5;
pub const EE_SCREENS_SEET_UPDATE_NAME: u32 = 6;

// ---- shared values

#[derive(Clone, Copy)]
pub(crate) enum LayoutItem {
    Caption,
    Slider,
}
pub(crate) use LayoutItem::{Caption, Slider};

/// `kTextAlignLeft`, `Center`, `Right`.
pub(crate) const AL_LEFT: i32 = 0;
pub(crate) const AL_CENTER: i32 = 1;
pub(crate) const AL_RIGHT: i32 = 2;

/// The scenario combo boxes' kinds (`kSETriggerScreenTrigger`, `Object`, `Area`).
pub(crate) const MODE_TRIGGER: i32 = 0;
pub(crate) const MODE_OBJECT: i32 = 3;
pub(crate) const MODE_AREA: i32 = 4;

/// The scenario's names (`EE_SCENARIO_NAMES_TRIGGERS`, `OBJECTS`, `AREAS`).
pub(crate) const NAMES_TRIGGERS: i32 = ee_sim::scenario::lists::EE_SCENARIO_NAMES_TRIGGERS as i32;
pub(crate) const NAMES_OBJECTS: i32 = ee_sim::scenario::lists::EE_SCENARIO_NAMES_OBJECTS as i32;
pub(crate) const NAMES_AREAS: i32 = ee_sim::scenario::lists::EE_SCENARIO_NAMES_AREAS as i32;

/// The screen events (`EE_SCREENS_SE_*`) and the editor events (`kSEE*`) the types make.
pub(crate) use crate::screens::editor_effects_ids::*;

// ---- the generic host

/// One call's context: the host, the entry (0 for a control-only slot) and its numbers
/// (`F`: an effect's `EeScenarioEffectFields`, a condition's `EeScenarioConditionFields`).
pub struct Fx<'a, H: SeplHost + ?Sized, F = EeScenarioEffectFields> {
    pub(crate) model: crate::screens::editor_form::SharedEditorModel,
    pub h: &'a mut H,
    pub effect: usize,
    pub fields: F,
}

impl<H: SeplHost + ?Sized, F> Fx<'_, H, F> {
    pub(crate) fn edit_text(&self, field: EffectText) -> std::sync::Arc<[u8]> {
        self.model.lock().trigger_draft.effect_text[field as usize].text.clone()
    }

    pub(crate) fn set_edit_text(&self, field: EffectText, text: &[u8]) {
        self.model.lock().trigger_draft.effect_text[field as usize].text = text.into();
    }

    pub(crate) fn show_text(&self, field: EffectText, x: f32, y: f32, width: i32) {
        let (x, y) = (x as i32, y as i32);
        let height = if field == EffectText::Line { 20 } else { 80 };
        let edit = &mut self.model.lock().trigger_draft.effect_text[field as usize];
        edit.rect = [x, y, x + width - 1, y + height - 1];
        edit.text = Default::default();
        edit.visible = true;
    }

    pub(crate) fn hide_text(&self, field: EffectText) {
        self.model.lock().trigger_draft.effect_text[field as usize].visible = false;
    }

    pub(crate) fn amount(&self) -> crate::screens::editor_tscreen::EffectAmount {
        self.model.lock().trigger_draft.effect_amount.clone()
    }

    pub(crate) fn set_amount(&self, value: i32) {
        self.model.lock().trigger_draft.effect_amount.text = value.to_string().into();
    }

    pub(crate) fn show_amount(&self, x: f32, y: f32) {
        let field = &mut self.model.lock().trigger_draft.effect_amount;
        field.origin = [x as i32, y as i32];
        field.visible = true;
    }

    pub(crate) fn hide_amount(&self) {
        self.model.lock().trigger_draft.effect_amount.visible = false;
    }

    fn call(&mut self, op: u32, entry: usize, i: [i32; 4], f: [f32; 4]) -> (i32, [i32; 4], [f32; 4]) {
        let (mut i, mut f) = (i, f);
        let r = self.h.op(op, [0, entry, 0], &mut i, &mut f);
        (r, i, f)
    }

    pub(crate) fn op(&mut self, op: u32, a: u32, k: u32, x: i32, y: i32) -> i32 {
        self.call(op, self.effect, [a as i32, k as i32, x, y], [0.0; 4]).0
    }

    /// A text the host writes into a buffer (capacity in `i[cap]`), grown and asked again when short.
    fn read(&mut self, op: u32, p1: usize, mut i: [i32; 4], cap: usize) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; 256];
        loop {
            i[cap] = buf.len() as i32;
            let mut request = Statement { args: [0, p1, 0], output: &mut buf, ..Default::default() };
            let n = self.h.trigger(op, &mut request, &mut i, &mut [0.0; 4]);
            if n < 0 {
                return None;
            }
            let n = n as usize;
            if n <= buf.len() {
                buf.truncate(n);
                return Some(buf);
            }
            buf = vec![0u8; n];
        }
    }

    // Captions and sliders share positioning in the effect layouts.
    pub(crate) fn display(&self, item: LayoutItem, k: u32, shown: bool) {
        let draft = &mut self.model.lock().trigger_draft;
        match item {
            Caption => draft.effect_captions[k as usize].visible = shown,
            Slider => draft.effect_sliders[k as usize].visible = shown,
        }
    }
    pub(crate) fn show(&self, item: LayoutItem, k: u32) {
        self.display(item, k, true);
    }
    pub(crate) fn hide(&self, item: LayoutItem, k: u32) {
        self.display(item, k, false);
    }
    pub(crate) fn rect(&self, item: LayoutItem, k: u32) -> [f32; 4] {
        let draft = &self.model.lock().trigger_draft;
        match item {
            Caption => draft.effect_captions[k as usize].rect,
            Slider => draft.effect_sliders[k as usize].track.rect,
        }
        .map(|v| v as f32)
    }
    pub(crate) fn left(&self, item: LayoutItem, k: u32) -> f32 {
        self.rect(item, k)[0]
    }
    pub(crate) fn right(&self, item: LayoutItem, k: u32) -> f32 {
        self.rect(item, k)[2]
    }
    pub(crate) fn bottom(&self, item: LayoutItem, k: u32) -> f32 {
        self.rect(item, k)[3]
    }
    pub(crate) fn set_rect(&self, item: LayoutItem, k: u32, x: f32, y: f32, w: f32, h: f32) {
        let draft = &mut self.model.lock().trigger_draft;
        match item {
            Caption => draft.effect_captions[k as usize].rect = [x, y, x + w, y + h].map(|v| v as i32),
            Slider => draft.effect_sliders[k as usize].resize(x, y, w, h),
        }
    }
    pub(crate) fn locate(&self, item: LayoutItem, k: u32, x: f32, y: f32) {
        let draft = &mut self.model.lock().trigger_draft;
        match item {
            Caption => {
                let rect = &mut draft.effect_captions[k as usize].rect;
                let [left, top, right, bottom] = *rect;
                let (x, y) = (x as i32, y as i32);
                *rect = [x, y, x + right - left, y + bottom - top];
            }
            Slider => draft.effect_sliders[k as usize].locate(x, y),
        }
    }
    pub(crate) fn align(&self, k: u32, align: i32) {
        self.model.lock().trigger_draft.effect_captions[k as usize].alignment = Some(align);
    }
    pub(crate) fn text_id(&mut self, k: u32, id: u32) {
        let title = self.string(id);
        self.text(k, &title);
    }
    pub(crate) fn text(&self, k: u32, text: &[u8]) {
        self.model.lock().trigger_draft.effect_captions[k as usize].text = text.into();
    }
    pub(crate) fn number(&self, k: u32, n: i32) {
        self.text(k, n.to_string().as_bytes());
    }
    pub(crate) fn text_int(&mut self, k: u32) -> i32 {
        crate::screens::hud_direct::atoi(&self.model.lock().trigger_draft.effect_captions[k as usize].text)
    }
    pub(crate) fn radio_checked(&self, k: usize) -> bool {
        self.model.lock().trigger_draft.effect_radios[k].checked
    }
    pub(crate) fn radio_edge(&self, k: usize, edge: usize) -> f32 {
        self.model.lock().trigger_draft.effect_radios[k].bounds[edge] as f32
    }
    pub(crate) fn hide_radio(&self, k: usize) {
        let field = &mut self.model.lock().trigger_draft.effect_radios[k];
        field.visible = false;
        field.action = RadioAction::None;
    }
    pub(crate) fn bind_pair(&self, k: usize, action: RadioAction) {
        for radio in &mut self.model.lock().trigger_draft.effect_radios[k..k + 2] {
            radio.action = action;
        }
    }
    pub(crate) fn choose_radio(&mut self, k: usize) {
        let Some(radio) = self.model.lock().trigger_draft.effect_radios.get(k).copied() else { return };
        if !radio.visible || radio.checked {
            return;
        }
        self.check(k as u32);
        let first = k.is_multiple_of(2);
        match radio.action {
            RadioAction::None => {}
            RadioAction::Message => {
                self.model.lock().trigger_draft.effect_text[EffectText::Line as usize].visible = !first;
                if first {
                    self.hide(Caption, 3)
                } else {
                    self.show(Caption, 3)
                }
            }
            RadioAction::Place => {
                self.fill_place(3, 2, first);
                self.select_choice(2, 0);
            }
            RadioAction::Scenario => {
                self.fill_scenario(3, 1, first);
                self.select_target(1, 0);
            }
            RadioAction::Camera => {
                let pair = (k / 2) as u32;
                self.fill_area_object(3 + pair, 1 + pair, first);
            }
        }
    }
    pub(crate) fn effect_check(&self, index: usize) -> bool {
        self.model.lock().trigger_draft.effect_checks[index].checked
    }

    pub(crate) fn set_checked(&self, index: usize, on: bool) {
        self.model.lock().trigger_draft.effect_checks[index].checked = on;
    }

    pub(crate) fn show_check(&self, index: usize, label: Option<u32>, x: f32, y: f32, width: i32) {
        let field = &mut self.model.lock().trigger_draft.effect_checks[index];
        let (x, y) = (x as i32, y as i32);
        field.bounds = Some([x, y, x + width - 1, y + 19]);
        field.label = label;
    }

    pub(crate) fn hide_check(&self, index: usize) {
        self.model.lock().trigger_draft.effect_checks[index].bounds = None;
    }

    pub(crate) fn check(&mut self, k: u32) {
        let radios = &mut self.model.lock().trigger_draft.effect_radios;
        radios[k as usize].checked = true;
        radios[(k ^ 1) as usize].checked = false;
    }
    pub(crate) fn slider(&self, k: u32) -> i32 {
        self.model.lock().trigger_draft.effect_sliders[k as usize].track.value
    }
    pub(crate) fn set_slider(&mut self, k: u32, value: i32) {
        let previous = self.slider(k);
        self.model.lock().trigger_draft.effect_sliders[k as usize].track.set(value);
        if self.slider(k) != previous {
            self.fire_range(k);
        }
    }
    pub(crate) fn range(&mut self, k: u32, lo: i32, hi: i32) {
        let previous = self.slider(k);
        self.model.lock().trigger_draft.effect_sliders[k as usize].range(lo, hi);
        if previous != self.slider(k) {
            self.fire_range(k);
        }
    }
    pub(crate) fn set_role(&self, k: u32, role: SliderRole) {
        self.model.lock().trigger_draft.effect_sliders[k as usize].role = role;
    }
    pub(crate) fn fire_range(&mut self, k: u32) {
        let slider = self.model.lock().trigger_draft.effect_sliders[k as usize];
        if let Some((label, text)) = slider.caption(|id| self.string(id)) {
            self.text(label, &text);
        }
    }
    pub(crate) fn show_choice(&self, k: u32, origin: [f32; 2], width: i32, lines: Vec<Vec<u8>>) {
        let [x, y] = origin.map(|v| v as i32);
        // ChangeWidth used the requested width and the combo's 18-unit text height.
        self.model.lock().trigger_draft.effect_choices[k as usize] = crate::screens::editor_tscreen::EffectChoice {
            lines: lines.into(),
            selected: None,
            bounds: Some([x, y, x + width, y + 18]),
        };
    }
    pub(crate) fn show_choice_ids(&mut self, k: u32, origin: [f32; 2], width: i32, ids: std::ops::RangeInclusive<u32>) {
        let lines = ids.map(|id| self.string(id)).collect();
        self.show_choice(k, origin, width, lines);
    }
    pub(crate) fn hide_choice(&self, k: u32) {
        self.model.lock().trigger_draft.effect_choices[k as usize].bounds = None;
    }
    pub(crate) fn choice(&self, k: u32) -> crate::screens::editor_tscreen::EffectChoice {
        self.model.lock().trigger_draft.effect_choices[k as usize].clone()
    }
    pub(crate) fn choice_rect(&self, k: u32) -> [f32; 4] {
        self.choice(k).bounds.unwrap_or_default().map(|v| v as f32)
    }
    pub(crate) fn select_choice(&self, k: u32, line: u32) {
        self.model.lock().trigger_draft.effect_choices[k as usize].select(line);
    }
    pub(crate) fn player(&self, k: usize) -> u32 {
        self.model.lock().trigger_draft.effect_players[k].player()
    }
    pub(crate) fn set_player(&self, k: usize, p: u32) {
        self.model.lock().trigger_draft.effect_players[k].set_player(p);
    }
    pub(crate) fn player_flags(&self, k: usize, flags: u32) {
        let picker = &mut self.model.lock().trigger_draft.effect_players[k];
        picker.flags = flags;
        picker.line = None;
    }
    pub(crate) fn locate_player(&self, k: usize, x: f32, y: f32) {
        self.model.lock().trigger_draft.effect_players[k].origin = [x as i32, y as i32];
    }
    pub(crate) fn display_player(&self, k: usize, visible: bool) {
        self.model.lock().trigger_draft.effect_players[k].visible = visible;
    }
    pub(crate) fn player_rect(&self, k: usize) -> [f32; 4] {
        self.model.lock().trigger_draft.effect_players[k].rect()
    }
    pub(crate) fn target(&self, k: u32) -> crate::screens::editor_tscreen::EffectChoice {
        self.model.lock().trigger_draft.effect_targets.choices[k as usize].clone()
    }
    pub(crate) fn target_rect(&self, k: u32) -> [f32; 4] {
        self.target(k).bounds.unwrap_or_default().map(|v| v as f32)
    }
    pub(crate) fn show_target(&mut self, k: u32, origin: [f32; 2], width: i32, source: Option<(i32, i32)>) {
        let [x, y] = origin.map(|v| v as i32);
        let lines = source.map_or_else(Vec::new, |(_, kind)| self.names(kind));
        let targets = &mut self.model.lock().trigger_draft.effect_targets;
        if let Some((mode, _)) = source {
            targets.pages[k as usize] = mode as u32;
        }
        targets.choices[k as usize] = crate::screens::editor_tscreen::EffectChoice {
            lines: lines.into(),
            selected: None,
            bounds: Some([x, y, x + width, y + 18]),
        };
    }
    pub(crate) fn hide_target(&self, k: u32) {
        self.model.lock().trigger_draft.effect_targets.choices[k as usize].bounds = None;
    }
    pub(crate) fn select_target(&self, k: u32, line: u32) {
        self.model.lock().trigger_draft.effect_targets.choices[k as usize].select(line);
    }
    pub(crate) fn fill_area_object(&mut self, label: u32, scen: u32, areas: bool) {
        self.fill_scenario(label, scen, areas);
        self.select_target(scen, 0);
    }
    pub(crate) fn fill_scenario(&mut self, label: u32, scen: u32, areas: bool) {
        let (title, mode, kind) = if areas {
            (IDS_AREA, MODE_AREA, NAMES_AREAS)
        } else {
            (IDS_TRIGGER_SCREEN_TAB_OBJECT, MODE_OBJECT, NAMES_OBJECTS)
        };
        self.text_id(label, title);
        let names = self.names(kind);
        let targets = &mut self.model.lock().trigger_draft.effect_targets;
        targets.pages[scen as usize] = mode as u32;
        let field = &mut targets.choices[scen as usize];
        field.lines = names.into();
        field.selected = None;
    }
    /// `FillPlaceComboBox(areas, mLabels[label], mComboBoxes[combo])`.
    pub(crate) fn fill_place(&mut self, label: u32, combo: u32, areas: bool) {
        let (title, kind) =
            if areas { (IDS_AREA, NAMES_AREAS) } else { (IDS_TRIGGER_SCREEN_TAB_OBJECT, NAMES_OBJECTS) };
        self.text_id(label, title);
        let names = self.names(kind);
        let field = &mut self.model.lock().trigger_draft.effect_choices[combo as usize];
        field.lines = names.into();
        field.selected = None;
    }
    // -- texts and the world

    pub(crate) fn string(&mut self, id: u32) -> Vec<u8> {
        self.read(EE_SCREENS_SEET_OP_STRING, 0, [0, 0, id as i32, 0], 1).unwrap_or_default()
    }
    /// `sprintf` of the string `id` as a format of the number `n`.
    pub(crate) fn format_number(&mut self, id: u32, n: i32) -> Vec<u8> {
        self.read(EE_SCREENS_SEET_OP_FORMAT_NUMBER, 0, [0, 0, id as i32, n], 1).unwrap_or_default()
    }
    pub(crate) fn set_name_box(&mut self, text: &[u8]) {
        let mut request = Statement { input: text, ..Default::default() };
        self.h.trigger(EE_SCREENS_SEET_OP_SET_NAME_BOX, &mut request, &mut [0, 0, text.len() as i32, 0], &mut [0.0; 4]);
    }
    pub(crate) fn name_box(&mut self) -> Vec<u8> {
        self.read(EE_SCREENS_SEET_OP_NAME_BOX, 0, [0; 4], 1).unwrap_or_default()
    }
    pub(crate) fn effect_text(&mut self, which: i32) -> Vec<u8> {
        self.read(EE_SCREENS_SEET_OP_EFFECT_TEXT, self.effect, [0, 0, which, 0], 1).unwrap_or_default()
    }
    pub(crate) fn set_effect_text(&mut self, which: i32, text: &[u8]) {
        let mut request = Statement { args: [0, self.effect, 0], input: text, ..Default::default() };
        self.h.trigger(
            EE_SCREENS_SEET_OP_SET_EFFECT_TEXT,
            &mut request,
            &mut [0, 0, which, text.len() as i32],
            &mut [0.0; 4],
        );
    }
    pub(crate) fn objects(&mut self) -> Vec<u32> {
        let n = self.op(EE_SCREENS_SEET_OP_OBJECT_COUNT, 0, 0, 0, 0).max(0) as u32;
        (0..n).map(|k| self.op(EE_SCREENS_SEET_OP_OBJECT, 0, 0, k as i32, 0) as u32).collect()
    }
    pub(crate) fn set_objects(&mut self, objects: &[u32]) {
        let mut request = Statement { args: [0, self.effect, 0], ids: objects, ..Default::default() };
        self.h.trigger(
            EE_SCREENS_SEET_OP_SET_OBJECTS,
            &mut request,
            &mut [0, 0, objects.len() as i32, 0],
            &mut [0.0; 4],
        );
    }
    pub(crate) fn names(&mut self, kind: i32) -> Vec<Vec<u8>> {
        let n = self.op(EE_SCREENS_SEET_OP_NAMES, 0, 0, kind, 0).max(0);
        (0..n).map(|k| self.read(EE_SCREENS_SEET_OP_NAME, 0, [0, 0, k, 0], 1).unwrap_or_default()).collect()
    }
    pub(crate) fn object_name(&mut self, k: u32) -> Option<Vec<u8>> {
        self.read(EE_SCREENS_SEET_OP_OBJECT_NAME, 0, [0, 0, k as i32, 0], 1)
    }
    pub(crate) fn trigger_name(&mut self, k: u32) -> Option<Vec<u8>> {
        self.read(EE_SCREENS_SEET_OP_TRIGGER_NAME, 0, [0, 0, k as i32, 0], 1)
    }
    /// The calamity classes 0..=count that exist: (id, name string).
    pub(crate) fn calamities(&mut self) -> Vec<(u32, u32)> {
        let n = self.op(EE_SCREENS_SEET_OP_CALAMITY_COUNT, 0, 0, 0, 0).max(0) as u32;
        let mut out = Vec::new();
        for k in 0..=n {
            let (r, i, _) = self.call(EE_SCREENS_SEET_OP_CALAMITY, 0, [0, 0, k as i32, 0], [0.0; 4]);
            if r != 0 {
                out.push((i[2] as u32, i[3] as u32));
            }
        }
        out
    }
    /// The graphic effects listed for scenarios: (id, name string).
    pub(crate) fn graphic_effects(&mut self) -> Vec<(u32, u32)> {
        let n = self.op(EE_SCREENS_SEET_OP_GRAPHIC_COUNT, 0, 0, 0, 0).max(0) as u32;
        let mut out = Vec::new();
        for k in 0..n {
            let (r, i, _) = self.call(EE_SCREENS_SEET_OP_GRAPHIC, 0, [0, 0, k as i32, 0], [0.0; 4]);
            if r != 0 {
                out.push((i[2] as u32, i[3] as u32));
            }
        }
        out
    }
    pub(crate) fn behavior(&mut self, k: u32, what: i32) -> i32 {
        self.op(EE_SCREENS_SEET_OP_BEHAVIOR, 0, 0, k as i32, what)
    }
    /// The unit type list's entry `k`: (its domain or -1 when it is not scenario selectable, its unit type).
    pub(crate) fn unit_type(&mut self, k: u32) -> (i32, i32) {
        let (r, i, _) = self.call(EE_SCREENS_SEET_OP_UNIT_TYPE, 0, [0, 0, k as i32, 0], [0.0; 4]);
        (r, i[2])
    }
    /// The editor's technologies (the host's sorted list).
    pub(crate) fn techs(&mut self) -> Vec<i32> {
        self.techs_of(false)
    }
    /// The editor's technologies; `no_units`: only those making no unit.
    pub(crate) fn techs_of(&mut self, no_units: bool) -> Vec<i32> {
        let n = self.op(EE_SCREENS_SEET_OP_TECHS, 0, 0, no_units as i32, 0).max(0);
        (0..n).map(|k| self.op(EE_SCREENS_SEET_OP_TECH, 0, 0, k, 0)).collect()
    }
    /// The technology `t`'s line in the technology combo box.
    pub(crate) fn tech_line(&mut self, t: i32) -> Vec<u8> {
        self.read(EE_SCREENS_SEET_OP_TECH_LINE, 0, [0, 0, t, 0], 1).unwrap_or_default()
    }
    /// The technology `t`'s name ("" for none).
    pub(crate) fn tech_name(&mut self, t: i32) -> Vec<u8> {
        self.read(EE_SCREENS_SEET_OP_TECH_NAME, 0, [0, 0, t, 0], 1).unwrap_or_default()
    }

    // -- the screens (`editor_subscreens.rs`)

    /// The scenario's entry `k`: its packed store id.
    pub(crate) fn entry(&mut self, k: i32) -> Option<usize> {
        let mut request = Statement::default();
        self.h.trigger(EE_SCREENS_SEET_OP_ENTRY, &mut request, &mut [0, 0, k, 0], &mut [0.0; 4]);
        (request.object != 0).then_some(request.object)
    }
    /// The list operation `op` (`EE_SCREENS_SEOB_SM_*`) on the entry `k`.
    pub(crate) fn list(&mut self, op: i32, k: i32) {
        self.op(EE_SCREENS_SEET_OP_LIST, 0, 0, op, k);
    }
    pub(crate) fn tscreen(&mut self, what: i32) {
        self.op(EE_SCREENS_SEET_OP_TSCREEN, 0, 0, what, 0);
    }
    pub(crate) fn text_box(&mut self) -> Vec<u8> {
        self.read(EE_SCREENS_SEET_OP_TEXT_BOX, 0, [0; 4], 1).unwrap_or_default()
    }
    pub(crate) fn set_text_box(&mut self, text: &[u8]) {
        let mut request = Statement { input: text, ..Default::default() };
        self.h.trigger(EE_SCREENS_SEET_OP_SET_TEXT_BOX, &mut request, &mut [0, 0, text.len() as i32, 0], &mut [0.0; 4]);
    }
    pub(crate) fn player_count(&mut self) -> i32 {
        self.op(EE_SCREENS_SEET_OP_PLAYER_COUNT, 0, 0, 0, 0)
    }
}

/// A yellow label of the effect screen: `mLabels[k]` at (x, y), w by h, the string `id`, shown.
pub(crate) fn label<H: SeplHost + ?Sized, F>(c: &mut Fx<H, F>, k: u32, id: u32, x: f32, y: f32, w: f32, h: f32) {
    c.set_rect(Caption, k, x, y, w, h);
    c.text_id(k, id);
    c.show(Caption, k);
}

pub(crate) use crate::screens::editor_tscreen::RadioAction;

/// A radio button of the effect screen at (x, y): its text, yellow, located, shown.
pub(crate) fn radio<H: SeplHost + ?Sized, F>(c: &mut Fx<H, F>, k: u32, id: u32, x: f32, y: f32) {
    let (x, y) = (x as i32, y as i32);
    let field = &mut c.model.lock().trigger_draft.effect_radios[k as usize];
    field.visible = true;
    field.label = id;
    field.bounds = [x, y, x + 124, y + 19];
}

/// The first word of a string (up to its first space when that is past the start), as the types' default names.
pub(crate) fn first_word(text: &[u8]) -> &[u8] {
    match text.iter().position(|&b| b == b' ') {
        Some(p) if p > 0 => &text[..p],
        _ => text,
    }
}

/// Whether the effect still has a default `<...>` name.
pub(crate) fn default_named<H: SeplHost + ?Sized, F>(c: &mut Fx<H, F>) -> bool {
    c.effect_text(EE_SCREENS_SEET_S_NAME).first() == Some(&b'<')
}

/// The new name into the effect and the trigger tab's name box.
pub(crate) fn rename<H: SeplHost + ?Sized, F>(c: &mut Fx<H, F>, name: &[u8]) {
    c.set_effect_text(EE_SCREENS_SEET_S_NAME, name);
    c.set_name_box(name);
}

/// `"<" + first word of the string id + ">"` (the media, game and AI types' names).
pub(crate) fn rename_by_action<H: SeplHost + ?Sized, F>(c: &mut Fx<H, F>, id: u32) {
    if default_named(c) {
        let s = c.string(id);
        let mut name = b"<".to_vec();
        name.extend_from_slice(first_word(&s));
        name.push(b'>');
        rename(c, &name);
    }
}

/// A player's name as the triggers write it: the string of players 0..=6, else the player format of `p - 6`.
pub(crate) fn player_name<H: SeplHost + ?Sized, F>(c: &mut Fx<H, F>, p: u32) -> Vec<u8> {
    if p <= 6 {
        c.string(p + IDS_TRIGGER_PLAYER_FIRST)
    } else {
        c.format_number(IDS_TRIGGER_PLAYER, p.wrapping_sub(6) as i32)
    }
}

// ---- the effect types

/// The currently loaded action within one family.
#[derive(Debug, Default)]
pub struct Family {
    pub current: AtomicU32,
}

/// Every effect type (`EESETSEffect::mTypes`): no effect, object, player, trigger, media, game, AI.
#[derive(Debug, Default)]
pub struct EffectTypes {
    pub(crate) model: crate::screens::editor_form::SharedEditorModel,
    pub object: crate::screens::editor_effects_object::ObjectTypes,
    pub player: crate::screens::editor_effects_player::PlayerTypes,
    pub media: crate::screens::editor_effects_more::MediaTypes,
    pub game: crate::screens::editor_effects_more::GameTypes,
    pub ai: crate::screens::editor_effects_more::AiTypes,
}

impl EffectTypes {
    pub fn new<H: SeplHost + ?Sized>(c: &mut Fx<H>) -> EffectTypes {
        EffectTypes { model: c.model.clone(), ..Default::default() }
    }

    /// The type `ty`'s slot (`EE_SCREENS_SEET_CHANGE_ACTION` ...).
    pub fn call<H: SeplHost + ?Sized>(&self, c: &mut Fx<H>, ty: u32, slot: u32) {
        match ty {
            0 => {} // The editor model hides the built-in entry controls.
            1 => self.object.call(c, slot),
            2 => self.player.call(c, slot),
            3 => trigger(c, slot),
            4 => self.media.call(c, slot),
            5 => self.game.call(c, slot),
            6 => self.ai.call(c, slot),
            _ => {}
        }
    }
}

/// `EESETSETTrigger`: a trigger switched to a state.
fn trigger<H: SeplHost + ?Sized>(c: &mut Fx<H>, slot: u32) {
    match slot {
        EE_SCREENS_SEET_CHANGE_ACTION => {
            trigger(c, EE_SCREENS_SEET_STORE);
            trigger(c, EE_SCREENS_SEET_UPDATE_NAME);
            let name = c.name_box();
            c.set_effect_text(EE_SCREENS_SEET_S_NAME, &name);
        }
        EE_SCREENS_SEET_STORE => {
            if let Some(s) = c.target(0).selected {
                c.fields.mTrigger = s as u32;
            }
            if let Some(s) = c.choice(5).selected {
                c.fields.mTriggerState = s as u32;
            }
        }
        EE_SCREENS_SEET_HIDE => {
            c.hide(Caption, 2);
            c.hide(Caption, 0);
            c.hide_target(0);
            c.hide(Caption, 1);
            c.hide_choice(5);
        }
        EE_SCREENS_SEET_LOAD => {
            let (t, s) = (c.fields.mTrigger, c.fields.mTriggerState);
            c.select_target(0, t as u32);
            c.select_choice(5, s as u32);
        }
        EE_SCREENS_SEET_SHOW => {
            label(c, 2, IDS_TRIGGER_EFFECT, 4.0, 616.0, 206.0, 20.0);
            label(c, 0, IDS_TRIGGER_SCREEN_TAB_TRIGGER, 10.0, 641.0, 200.0, 20.0);
            c.show_target(0, [10.0, 666.0], 200, Some((MODE_TRIGGER, NAMES_TRIGGERS)));
            let x = c.right(Caption, 0) + 10.0;
            label(c, 1, IDS_STATE, x, 641.0, 200.0, 20.0);
            c.show_choice_ids(5, [x, 666.0], 200, IDS_TRIGGER_SWITCH_STATE_FIRST..=IDS_NOT_FIRED);
        }
        EE_SCREENS_SEET_UPDATE_NAME if default_named(c) => {
            let t = c.fields.mTrigger;
            let name = match c.trigger_name(t as u32) {
                Some(n) => n,
                None => c.string(IDS_NONE),
            };
            // the original reads an unset selection when there is none: no state word then
            let state = match c.choice(5).selected {
                Some(s) => c.string(s.wrapping_add(IDS_TRIGGER_SWITCH_STATE_FIRST)),
                None => Vec::new(),
            };
            let mut text = b"<".to_vec();
            text.extend_from_slice(&name);
            text.push(b' ');
            text.extend_from_slice(&state);
            text.push(b'>');
            rename(c, &text);
        }
        _ => {}
    }
}

/// The family's title (`mLabels[0]` at (4, 616), `title_w` wide), its "Action" label and the action combo box
/// (10, 666) filled with the strings `first..=last`.
pub(crate) fn show_actions<H: SeplHost + ?Sized>(c: &mut Fx<H>, title: u32, title_w: f32, first: u32, last: u32) {
    label(c, 0, title, 4.0, 616.0, title_w, 20.0);
    label(c, 1, IDS_ACTION, 10.0, 641.0, 200.0, 20.0);
    c.show_choice_ids(0, [10.0, 666.0], 200, first..=last);
}

/// Loading a saved action changes the choice without dispatching another user action.
pub(crate) fn load_action<H: SeplHost + ?Sized>(c: &mut Fx<H>, family: &Family, action: u32) {
    family.current.store(action, Ordering::Relaxed);
    c.select_choice(0, action);
}

/// The combo row to scenario identifier mapping. Return copies so that a host
/// callback can rebuild a list even while a caller is using its previous value.
#[derive(Debug, Default)]
pub struct ChoiceIds(Mutex<Vec<i32>>);
impl ChoiceIds {
    fn ids(&self) -> std::sync::MutexGuard<'_, Vec<i32>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(crate) fn get(&self, row: usize) -> Option<i32> {
        self.ids().get(row).copied()
    }
    pub(crate) fn position(&self, id: i32) -> Option<usize> {
        self.ids().iter().position(|&value| value == id)
    }
    pub(crate) fn clear(&self) {
        self.ids().clear();
    }
    pub(crate) fn push(&self, id: i32) {
        self.ids().push(id);
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.ids().is_empty()
    }
    pub(crate) fn replace(&self, ids: Vec<i32>) {
        *self.ids() = ids;
    }
    pub(crate) fn snapshot(&self) -> Vec<i32> {
        self.ids().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_snapshot_survives_reentrant_repopulation() {
        let choices = ChoiceIds::default();
        choices.replace(vec![7, 5, 5]);
        let visible = choices.snapshot();
        assert_eq!(choices.position(5), Some(1));
        for id in visible.iter().copied() {
            choices.replace(vec![id]);
        }
        assert_eq!(visible, [7, 5, 5]);
        assert_eq!(choices.get(0), Some(5));
        assert_eq!(choices.get(1), None);
    }

    #[test]
    fn first_word_stops_at_a_space_past_the_start() {
        assert_eq!(first_word(b"Kill Object"), b"Kill");
        assert_eq!(first_word(b"Remove"), b"Remove");
        assert_eq!(first_word(b" lead"), b" lead");
        assert_eq!(first_word(b""), b"");
    }

    /// The private string ids equal the language table's (`ee_base::string_ids`).
    #[test]
    fn string_ids_match_the_header() {
        let ids = include_str!("editor_effects_ids.rs");
        let mut checked = 0;
        for line in ids.lines() {
            let Some(rest) = line.strip_prefix("pub(crate) const ") else { continue };
            let (name, value) = rest.split_once(": u32 = ").unwrap();
            let value = value.trim_end_matches(';');
            let want =
                ee_base::string_ids::by_name(name).unwrap_or_else(|| panic!("{name} not in the table")).to_string();
            assert_eq!(want, value, "{name}");
            checked += 1;
        }
        assert!(checked > 100);
    }
}
