//! The trigger detail page shares its visible statement, entry choices and draft values with iced.
//! The scenario receives edits on store, including before stepping or changing an operator.
//!
//! A host call can come back into the screen (an operator combo's selection changes the operator): it is only used
//! through `&self`; the rows' first indexes are atomic.

use std::sync::atomic::{AtomicI32, Ordering};

use crate::screens::editor_object::*;
use crate::screens::editor_players::*;

// ---- the trigger screen's host ops (`ee_screenscpp_setr`)

/// The triggers' list: i0 the operation (`EE_SCREENS_SEOB_SM_*`) on the trigger i1.
pub const EE_SCREENS_SETR_OP_SM: u32 = 200;
/// The trigger screen's description and alphabetical sort hidden / its description shown.
pub const EE_SCREENS_SETR_OP_HIDE_TEXT: u32 = 203;
pub const EE_SCREENS_SETR_OP_SHOW_TEXT: u32 = 204;
/// -> whether the trigger i0 exists.
pub const EE_SCREENS_SETR_OP_EXISTS: u32 = 205;
/// The trigger i0's value i1 (`EE_SCREENS_SETR_V_*`) -> / set to i2.
pub const EE_SCREENS_SETR_OP_GET: u32 = 206;
pub const EE_SCREENS_SETR_OP_SET: u32 = 207;
/// Copy the name and description between trigger i0 and the current draft.
pub const EE_SCREENS_SETR_OP_TEXTS_FROM_SCREEN: u32 = 208;
pub const EE_SCREENS_SETR_OP_TEXTS_TO_SCREEN: u32 = 209;
/// The trigger i0's condition (i1 = 0) or effect (1) i2: -> its field i3 (`EE_SCREENS_SETR_W_*`; -1 when there is
/// no such entry).
pub const EE_SCREENS_SETR_OP_ENTRY: u32 = 210;
/// The trigger i0's condition i1 set: not i2, the condition i3 (`SetCondition`) / its effect i1: delay f-less i2,
/// the effect i3 (`SetEffect`).
pub const EE_SCREENS_SETR_OP_SET_CONDITION: u32 = 211;
pub const EE_SCREENS_SETR_OP_SET_EFFECT: u32 = 212;
/// The trigger i0's condition (i1 = 0) or effect (1) i2's operator set to i3 (`SetConditionOperator`,
/// `SetEffectOperator`) / deleted.
pub const EE_SCREENS_SETR_OP_SET_OPERATOR: u32 = 213;
pub const EE_SCREENS_SETR_OP_DELETE: u32 = 214;
/// The trigger's values: on, the condition duration, looping, in cinematics; its condition and effect counts.
pub const EE_SCREENS_SETR_V_ON: i32 = 0;
pub const EE_SCREENS_SETR_V_DURATION: i32 = 1;
pub const EE_SCREENS_SETR_V_LOOPING: i32 = 2;
pub const EE_SCREENS_SETR_V_CINEMATIC: i32 = 3;
pub const EE_SCREENS_SETR_V_CONDITIONS: i32 = 4;
pub const EE_SCREENS_SETR_V_EFFECTS: i32 = 5;

/// An entry's fields: a condition's not, condition and operator; an effect's delay, effect and operator.
pub const EE_SCREENS_SETR_W_FIRST: i32 = 0;
pub const EE_SCREENS_SETR_W_VALUE: i32 = 1;
pub const EE_SCREENS_SETR_W_OPERATOR: i32 = 2;

/// `kSMTriggerOperatorEnd`, `And`, `Or`.
pub const EE_SCREENS_SETR_END: i32 = 0;
pub const EE_SCREENS_SETR_AND: i32 = 1;
pub const EE_SCREENS_SETR_OR: i32 = 2;

// ---- the language's strings (`ee/EEStringIDs.h`; the host `static_assert`s them)

pub const EE_SCREENS_SETR_IDS_SE_REMOVE: u32 = 20539;
pub const EE_SCREENS_SETR_IDS_CONDITION: u32 = 30300;
pub const EE_SCREENS_SETR_IDS_EFFECT: u32 = 30301;
pub const EE_SCREENS_SETR_IDS_SECONDS: u32 = 30379;
/// If, Then, not, Delay, And, Or, Trigger Statement, Trigger Is On, Conditions True For, Looping: 30386..30395.
pub const EE_SCREENS_SETR_IDS_IF: u32 = 30386;
pub const EE_SCREENS_SETR_IDS_INCLUDE_IN_CINEMATIC: u32 = 31701;

/// The control ids the events tell apart: the operators, the remove buttons.
pub const EE_SCREENS_SETR_FIRST_CONDITION_OPERATOR: u32 = 0x9d0;
pub const EE_SCREENS_SETR_SECOND_CONDITION_OPERATOR: u32 = 0x9d1;
pub const EE_SCREENS_SETR_FIRST_EFFECT_OPERATOR: u32 = 0x9d6;
pub const EE_SCREENS_SETR_SECOND_EFFECT_OPERATOR: u32 = 0x9d7;
pub const EE_SCREENS_SETR_REMOVE_FIRST_CONDITION: u32 = 0x9d8;
pub const EE_SCREENS_SETR_REMOVE_SECOND_CONDITION: u32 = 0x9d9;
pub const EE_SCREENS_SETR_REMOVE_FIRST_EFFECT: u32 = 0x9da;
pub const EE_SCREENS_SETR_REMOVE_SECOND_EFFECT: u32 = 0x9db;

/// One visible condition or effect.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TriggerRow {
    pub negated: bool,
    pub delay: std::sync::Arc<str>,
    pub target: u32,
    pub operator: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TriggerRows {
    pub conditions: [TriggerRow; 2],
    pub effects: [TriggerRow; 2],
    pub condition_names: std::sync::Arc<[String]>,
    pub effect_names: std::sync::Arc<[String]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClauseEdit {
    Negate(usize, bool),
    Delay(usize, String),
    Select(u32, u32),
    Operator(u32, i32),
}

impl TriggerRows {
    /// The entry lists include the scenario's default "Always True" and "Do Nothing" rows.
    /// Ignore out-of-range choices, just as the original combo did.
    pub fn edit(&mut self, edit: ClauseEdit) -> Option<StatementAction> {
        match edit {
            ClauseEdit::Negate(slot, value) => self.conditions.get_mut(slot)?.negated = value,
            ClauseEdit::Delay(slot, text) => self.effects.get_mut(slot)?.delay = text.into(),
            ClauseEdit::Operator(control, operator) => {
                let slot = (control & 1) as usize;
                let rows = match control {
                    0x9d0 | 0x9d1 => &mut self.conditions,
                    0x9d6 | 0x9d7 => &mut self.effects,
                    _ => return None,
                };
                rows[slot].operator = operator.clamp(0, 2);
                return Some(StatementAction::Operator(control));
            }
            ClauseEdit::Select(control, line) => {
                let slot = (control & 1) as usize;
                match control {
                    0x9ce | 0x9cf if (line as usize) < self.condition_names.len() => {
                        self.conditions[slot].target = line
                    }
                    0x9d4 | 0x9d5 if (line as usize) < self.effect_names.len() => self.effects[slot].target = line,
                    0x9d0 | 0x9d1 | 0x9d6 | 0x9d7 if line < 2 => {
                        return self.edit(ClauseEdit::Operator(control, line as i32 + 1));
                    }
                    _ => {}
                }
            }
        }
        None
    }
}

/// At most two consecutive clauses are shown for each side of a statement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClauseWindow {
    pub first: u32,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TriggerStatement {
    pub conditions: ClauseWindow,
    pub effects: ClauseWindow,
}

/// A button on the trigger statement. Both the scripted editor and iced use these commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatementAction {
    Operator(u32),
    Remove(u32),
    Step(u32),
}

impl StatementAction {
    pub fn from_control(id: u32) -> Option<Self> {
        match id {
            EE_SCREENS_SETR_REMOVE_FIRST_CONDITION..=EE_SCREENS_SETR_REMOVE_SECOND_EFFECT => Some(Self::Remove(id)),
            0x9dc..=0x9df => Some(Self::Step(id - 0x9dc)),
            _ => None,
        }
    }

    pub fn command(self) -> (u32, u32) {
        match self {
            Self::Operator(id) => (EE_SCREENS_SETR_CHANGE_OPERATOR, id),
            Self::Remove(id) => (EE_SCREENS_SETR_REMOVE_ENTRY, id),
            Self::Step(direction) => (EE_SCREENS_SETR_STEP, direction),
        }
    }
}

/// Trigger-level choices, shared with iced and the scripted editor. The duration remains
/// editable as text until Store so an empty input can be shown while typing.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TriggerOptions {
    pub on: bool,
    pub timer: bool,
    pub duration: std::sync::Arc<str>,
    pub looping: bool,
    pub cinematic: bool,
    pub visible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerFlag {
    On,
    Timer,
    Looping,
    Cinematic,
}

impl TriggerOptions {
    pub fn flag(&mut self, flag: TriggerFlag) -> &mut bool {
        match flag {
            TriggerFlag::On => &mut self.on,
            TriggerFlag::Timer => &mut self.timer,
            TriggerFlag::Looping => &mut self.looping,
            TriggerFlag::Cinematic => &mut self.cinematic,
        }
    }

    pub fn seconds(&self) -> i32 {
        crate::campaign::atoi(self.duration.as_bytes())
    }
}

/// The trigger screen (`EESETSTrigger`).
#[derive(Debug, Default)]
pub struct Trigger {
    model: crate::screens::editor_form::SharedEditorModel,
    /// the first condition and effect the rows show
    pub first_condition: AtomicI32,
    pub first_effect: AtomicI32,
}

fn trigger_get<H: SeplHost + ?Sized>(h: &mut H, t: u32, what: i32) -> i32 {
    call(h, EE_SCREENS_SETR_OP_GET, [0; 3], [t as i32, what, 0, 0])
}

fn trigger_set<H: SeplHost + ?Sized>(h: &mut H, t: u32, what: i32, to: i32) {
    call(h, EE_SCREENS_SETR_OP_SET, [0; 3], [t as i32, what, to, 0]);
}

/// An entry's field (`EE_SCREENS_SETR_W_*`) of the trigger `t`'s condition (`effect` false) or effect `k`; `None`
/// when there is no such entry.
fn entry<H: SeplHost + ?Sized>(h: &mut H, t: u32, effect: bool, k: i32, what: i32) -> Option<i32> {
    let exists = call(h, EE_SCREENS_SETR_OP_ENTRY, [0; 3], [t as i32, effect as i32, k, -1]) != 0;
    exists.then(|| call(h, EE_SCREENS_SETR_OP_ENTRY, [0; 3], [t as i32, effect as i32, k, what]))
}

impl Trigger {
    pub(crate) fn new(index: &mut u32, model: crate::screens::editor_form::SharedEditorModel) -> Trigger {
        *index += 37; // later pages still use the original logical indices
        Trigger { model, ..Default::default() }
    }

    /// The triggers' list operations (`Sort`, `MoveDown`, `MoveUp`, `Delete`, `Duplicate`, `New`) on the trigger
    /// `selection`; deleting, duplicating and adding show the rows from the start.
    pub fn list_op<H: SeplHost + ?Sized>(&self, h: &mut H, op: i32, selection: u32) {
        if op == EE_SCREENS_SEOB_SM_DELETE || op == EE_SCREENS_SEOB_SM_DUPLICATE || op == EE_SCREENS_SEOB_SM_NEW {
            self.first_condition.store(0, Ordering::Relaxed);
            self.first_effect.store(0, Ordering::Relaxed);
        }
        call(h, EE_SCREENS_SETR_OP_SM, [0; 3], [op, selection as i32, 0, 0]);
    }

    pub fn activate<H: SeplHost + ?Sized>(&self, h: &mut H, conditions: Vec<String>, effects: Vec<String>) {
        let rows =
            TriggerRows { condition_names: conditions.into(), effect_names: effects.into(), ..Default::default() };
        self.model.lock().trigger_rows = rows;
        call(h, EE_SCREENS_SETR_OP_HIDE_TEXT, [0; 3], [0; 4]);
    }

    /// Write the draft, flags and visible rows to the scenario. A disabled timer stores zero.
    pub fn store<H: SeplHost + ?Sized>(&self, h: &mut H, selection: u32) {
        let t = selection;
        if call(h, EE_SCREENS_SETR_OP_EXISTS, [0; 3], [t as i32, 0, 0, 0]) == 0 {
            return;
        }
        call(h, EE_SCREENS_SETR_OP_TEXTS_FROM_SCREEN, [0; 3], [t as i32, 0, 0, 0]);
        let options = self.model.lock().trigger_options.clone();
        trigger_set(h, t, EE_SCREENS_SETR_V_ON, options.on as i32);
        trigger_set(h, t, EE_SCREENS_SETR_V_DURATION, if options.timer { options.seconds() } else { 0 });
        trigger_set(h, t, EE_SCREENS_SETR_V_LOOPING, options.looping as i32);
        trigger_set(h, t, EE_SCREENS_SETR_V_CINEMATIC, options.cinematic as i32);
        let rows = self.model.lock().trigger_rows.clone();
        for (effect, visible, first) in [
            (false, rows.conditions, self.first_condition.load(Ordering::Relaxed)),
            (true, rows.effects, self.first_effect.load(Ordering::Relaxed)),
        ] {
            for (slot, row) in visible.iter().enumerate() {
                let k = first + slot as i32;
                if entry(h, t, effect, k, EE_SCREENS_SETR_W_VALUE).is_none() {
                    continue;
                }
                let (op, value) = if effect {
                    (EE_SCREENS_SETR_OP_SET_EFFECT, crate::campaign::atoi(row.delay.as_bytes()))
                } else {
                    (EE_SCREENS_SETR_OP_SET_CONDITION, row.negated as i32)
                };
                call(h, op, [0; 3], [t as i32, k, value, row.target as i32]);
            }
        }
    }

    /// `ChangeOperator`: the trigger stored, the changed row's operator set (the combo box's line + 1; a second
    /// row's change shows the rows one on), the trigger loaded.
    pub fn change_operator<H: SeplHost + ?Sized>(&self, h: &mut H, selection: u32, id: u32) {
        self.store(h, selection);
        let (effect, row, first) = match id {
            EE_SCREENS_SETR_FIRST_CONDITION_OPERATOR => (false, 0, &self.first_condition),
            EE_SCREENS_SETR_SECOND_CONDITION_OPERATOR => (false, 1, &self.first_condition),
            EE_SCREENS_SETR_FIRST_EFFECT_OPERATOR => (true, 0, &self.first_effect),
            EE_SCREENS_SETR_SECOND_EFFECT_OPERATOR => (true, 1, &self.first_effect),
            _ => {
                self.load(h, selection);
                return;
            }
        };
        let operator = {
            let model = self.model.lock();
            let rows = &model.trigger_rows;
            if effect {
                rows.effects[row].operator
            } else {
                rows.conditions[row].operator
            }
        };
        let k = first.load(Ordering::Relaxed) + row as i32;
        call(h, EE_SCREENS_SETR_OP_SET_OPERATOR, [0; 3], [selection as i32, effect as i32, k, operator]);
        if row == 1 {
            first.store(first.load(Ordering::Relaxed) + 1, Ordering::Relaxed);
        }
        self.load(h, selection);
    }

    /// The rows' steps (`EESEETriggerChangeIndex`: 0 conditions back, 1 on, 2 effects back, 3 on): stored, stepped,
    /// loaded.
    pub fn step<H: SeplHost + ?Sized>(&self, h: &mut H, selection: u32, step: u32) {
        self.store(h, selection);
        let first = if step < 2 { &self.first_condition } else { &self.first_effect };
        first.store(
            if step.is_multiple_of(2) { first.load(Ordering::Relaxed) - 1 } else { first.load(Ordering::Relaxed) + 1 },
            Ordering::Relaxed,
        );
        self.load(h, selection);
    }

    pub fn show_options(&self, visible: bool) {
        self.model.lock().trigger_options.visible = visible;
    }

    /// Reload both visible row pairs, resetting the window when it extends past the final clause.
    pub fn load<H: SeplHost + ?Sized>(&self, h: &mut H, selection: u32) {
        let t = selection;
        if call(h, EE_SCREENS_SETR_OP_EXISTS, [0; 3], [t as i32, 0, 0, 0]) == 0 {
            return;
        }
        call(h, EE_SCREENS_SETR_OP_SHOW_TEXT, [0; 3], [0; 4]);
        call(h, EE_SCREENS_SETR_OP_TEXTS_TO_SCREEN, [0; 3], [t as i32, 0, 0, 0]);
        // Read all host values before locking. Host calls may re-enter the editor.
        let on = trigger_get(h, t, EE_SCREENS_SETR_V_ON) != 0;
        let duration = trigger_get(h, t, EE_SCREENS_SETR_V_DURATION);
        let looping = trigger_get(h, t, EE_SCREENS_SETR_V_LOOPING) != 0;
        let cinematic = trigger_get(h, t, EE_SCREENS_SETR_V_CINEMATIC) != 0;
        {
            let mut model = self.model.lock();
            model.trigger_options = TriggerOptions {
                on,
                timer: duration != 0,
                duration: duration.to_string().into(),
                looping,
                cinematic,
                visible: model.trigger_options.visible,
            };
        }
        let conditions = trigger_get(h, t, EE_SCREENS_SETR_V_CONDITIONS) as u32;
        let effects = trigger_get(h, t, EE_SCREENS_SETR_V_EFFECTS) as u32;
        if self.first_condition.load(Ordering::Relaxed) as u32 >= conditions.wrapping_sub(1) {
            self.first_condition.store(0, Ordering::Relaxed);
        }
        if self.first_effect.load(Ordering::Relaxed) as u32 >= effects.wrapping_sub(1) {
            self.first_effect.store(0, Ordering::Relaxed);
        }
        let (fc, fe) = (self.first_condition.load(Ordering::Relaxed), self.first_effect.load(Ordering::Relaxed));
        let mut rows = self.model.lock().trigger_rows.clone();
        for (effect, visible, first, count) in
            [(false, &mut rows.conditions, fc, conditions), (true, &mut rows.effects, fe, effects)]
        {
            for (slot, row) in visible.iter_mut().enumerate() {
                let k = first + slot as i32;
                if k as u32 >= count {
                    *row = TriggerRow::default();
                    continue;
                }
                let Some(value) = entry(h, t, effect, k, EE_SCREENS_SETR_W_FIRST) else { continue };
                if effect {
                    row.delay = value.to_string().into();
                } else {
                    row.negated = value != 0;
                }
                row.target = entry(h, t, effect, k, EE_SCREENS_SETR_W_VALUE).unwrap_or(0) as u32;
                row.operator = entry(h, t, effect, k, EE_SCREENS_SETR_W_OPERATOR).unwrap_or(0);
            }
        }
        let mut model = self.model.lock();
        model.trigger_rows = rows;
        model.trigger_statement = Some(TriggerStatement {
            conditions: ClauseWindow { first: fc as u32, count: conditions },
            effects: ClauseWindow { first: fe as u32, count: effects },
        });
    }

    /// `RemoveEntry`: the trigger stored, the removed button's condition or effect deleted, the rows one back
    /// when the pair ran past the end, the trigger loaded.
    pub fn remove_entry<H: SeplHost + ?Sized>(&self, h: &mut H, selection: u32, id: u32) {
        self.store(h, selection);
        let (effect, row) = match id {
            EE_SCREENS_SETR_REMOVE_FIRST_CONDITION => (false, 0),
            EE_SCREENS_SETR_REMOVE_SECOND_CONDITION => (false, 1),
            EE_SCREENS_SETR_REMOVE_FIRST_EFFECT => (true, 0),
            EE_SCREENS_SETR_REMOVE_SECOND_EFFECT => (true, 1),
            _ => {
                self.load(h, selection);
                return;
            }
        };
        let first = if effect { &self.first_effect } else { &self.first_condition };
        call(
            h,
            EE_SCREENS_SETR_OP_DELETE,
            [0; 3],
            [selection as i32, effect as i32, first.load(Ordering::Relaxed) + row, 0],
        );
        let count =
            trigger_get(h, selection, if effect { EE_SCREENS_SETR_V_EFFECTS } else { EE_SCREENS_SETR_V_CONDITIONS });
        let index = first.load(Ordering::Relaxed) as u32;
        if index.wrapping_add(1) == count as u32 && index > 0 {
            first.store(index as i32 - 1, Ordering::Relaxed);
        }
        self.load(h, selection);
    }
}

// ---- the combo boxes' right click (`EESETSTriggerUIComboBox::MouseRButtonUp`, EESETSEScenarioComboBox's)

/// The tab a combo box of the trigger screen opens on a right click and the entry it selects there: `kind` the
/// combo's screen (0 trigger .. 4 area), `selection` its selected line (`u32::MAX`: none), `first_object` the index
/// of the scenario's first object condition (`count` when there is none). The condition list starts with a
/// leading line, the area list with two; object conditions (from the first object condition on) open the object tab.
/// None when nothing opens.
pub fn trigger_jump(kind: u64, selection: u64, first_object: u64, count: u64) -> Option<(u64, u64)> {
    if selection as u32 == u32::MAX {
        return None;
    }
    match kind {
        0 => Some((0, selection)),
        1 if first_object != count && first_object != 0 && selection >= first_object => {
            Some((3, selection - first_object))
        }
        1..=3 if selection > 0 => Some((kind, selection - 1)),
        4 if selection > 1 => Some((4, selection - 2)),
        _ => None,
    }
}

/// `EESETriggerJump`'s decision ([`trigger_jump`]): -1 for none, else the screen << 32 | the entry.
pub fn ee_screens_trigger_jump(kind: u32, selection: u32, first_object: u32, count: u32) -> i64 {
    trigger_jump(kind as u64, selection as u64, first_object as u64, count as u64)
        .map_or(-1, |(screen, entry)| ((screen as i64) << 32) | (entry as u32 as i64))
}

/// A list operation (`a`: `EE_SCREENS_SEOB_SM_*`), `Activate`, `Store`, `Load`, `Hide`, `Show`,
/// `ChangeOperator(a: the combo box's id)`, `RemoveEntry(a: the button's id)`, a rows' step (`a`: 0 conditions back,
/// 1 on, 2 effects back, 3 on).
pub const EE_SCREENS_SETR_LIST_OP: u32 = 1;
pub const EE_SCREENS_SETR_ACTIVATE: u32 = 2;
pub const EE_SCREENS_SETR_STORE: u32 = 3;
pub const EE_SCREENS_SETR_LOAD: u32 = 4;
pub const EE_SCREENS_SETR_HIDE: u32 = 5;
pub const EE_SCREENS_SETR_SHOW: u32 = 6;
pub const EE_SCREENS_SETR_CHANGE_OPERATOR: u32 = 7;
pub const EE_SCREENS_SETR_REMOVE_ENTRY: u32 = 8;
pub const EE_SCREENS_SETR_STEP: u32 = 9;

#[cfg(test)]
mod tests {
    #[test]
    fn the_combo_boxes_right_click_opens_the_entrys_tab() {
        use super::{ee_screens_trigger_jump, trigger_jump};
        let none = u32::MAX as u64;
        assert_eq!(trigger_jump(0, none, 0, 0), None);
        assert_eq!(trigger_jump(0, 0, 0, 0), Some((0, 0)));
        assert_eq!(trigger_jump(0, 7, 0, 0), Some((0, 7)));
        // conditions: the leading line, then the object conditions from the first one on
        assert_eq!(trigger_jump(1, 0, 3, 5), None);
        assert_eq!(trigger_jump(1, 2, 3, 5), Some((1, 1)));
        assert_eq!(trigger_jump(1, 3, 3, 5), Some((3, 0)));
        assert_eq!(trigger_jump(1, 4, 3, 5), Some((3, 1)));
        assert_eq!(trigger_jump(1, 4, 0, 5), Some((1, 3)));
        assert_eq!(trigger_jump(1, 4, 5, 5), Some((1, 3)));
        assert_eq!(trigger_jump(2, 0, 0, 0), None);
        assert_eq!(trigger_jump(2, 1, 0, 0), Some((2, 0)));
        assert_eq!(trigger_jump(3, 2, 0, 0), Some((3, 1)));
        assert_eq!(trigger_jump(4, 1, 0, 0), None);
        assert_eq!(trigger_jump(4, 3, 0, 0), Some((4, 1)));
        assert_eq!(trigger_jump(9, 3, 0, 0), None);
        assert_eq!(ee_screens_trigger_jump(4, 3, 0, 0), (4 << 32) | 1);
        assert_eq!(ee_screens_trigger_jump(4, 1, 0, 0), -1);
    }

    use super::*;
    use std::collections::HashMap;

    /// The scenario's two lists and trigger fields, without any control handles.
    #[derive(Default)]
    struct Rec {
        entries: [Vec<[i32; 3]>; 2],
        values: HashMap<i32, i32>,
        log: Vec<(u32, [usize; 3], [i32; 4])>,
    }

    impl SeplHost for Rec {
        fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
            match op {
                EE_SCREENS_SETR_OP_EXISTS => (i[0] == 0) as i32,
                EE_SCREENS_SETR_OP_GET => match i[1] {
                    EE_SCREENS_SETR_V_CONDITIONS => self.entries[0].len() as i32,
                    EE_SCREENS_SETR_V_EFFECTS => self.entries[1].len() as i32,
                    v => *self.values.get(&v).unwrap_or(&0),
                },
                EE_SCREENS_SETR_OP_SET => {
                    self.values.insert(i[1], i[2]);
                    0
                }
                EE_SCREENS_SETR_OP_ENTRY => match self.entries[i[1] as usize].get(i[2] as usize) {
                    None => 0,
                    Some(_) if i[3] < 0 => 1,
                    Some(e) => e[i[3] as usize],
                },
                EE_SCREENS_SETR_OP_SET_CONDITION | EE_SCREENS_SETR_OP_SET_EFFECT => {
                    let k = (op == EE_SCREENS_SETR_OP_SET_EFFECT) as usize;
                    self.entries[k][i[1] as usize][0] = i[2];
                    self.entries[k][i[1] as usize][1] = i[3];
                    0
                }
                EE_SCREENS_SETR_OP_SET_OPERATOR => {
                    let list = &mut self.entries[i[1] as usize];
                    list[i[2] as usize][2] = i[3];
                    if i[2] as usize + 1 == list.len() && i[3] != 0 {
                        list.push([0, 0, 0]);
                    }
                    0
                }
                EE_SCREENS_SETR_OP_DELETE => {
                    self.entries[i[1] as usize].remove(i[2] as usize);
                    0
                }
                _ => {
                    self.log.push((op, p, *i));
                    0
                }
            }
        }
    }

    fn made() -> (Rec, Trigger, u32) {
        let h = Rec::default();
        let mut index = 114;
        let t = Trigger::new(&mut index, Default::default());
        (h, t, index)
    }

    #[test]
    fn the_page_reserves_the_original_indices_and_validates_choices() {
        let (mut h, t, index) = made();
        assert_eq!(index, 151);
        t.activate(&mut h, vec!["Always True".into(), "A".into()], vec!["Do Nothing".into()]);
        let mut model = t.model.lock();
        let rows = &mut model.trigger_rows;
        rows.edit(ClauseEdit::Select(0x9ce, 1));
        rows.edit(ClauseEdit::Select(0x9ce, 9));
        assert_eq!(rows.conditions[0].target, 1);
        assert_eq!(rows.edit(ClauseEdit::Select(0x9d7, 1)), Some(StatementAction::Operator(0x9d7)));
        assert_eq!(rows.effects[1].operator, EE_SCREENS_SETR_OR);
    }

    #[test]
    fn timer_preserves_the_original_edit_integer_conversion() {
        let mut options = TriggerOptions::default();
        for (value, seconds) in [("", 0), (" +42s", 42), ("-1", -1), ("4294967296", 0)] {
            options.duration = value.into();
            assert_eq!(options.seconds(), seconds);
        }
    }

    #[test]
    fn load_shows_the_rows_and_store_writes_them_back() {
        let (mut h, t, _) = made();
        h.entries = [vec![[1, 4, 1], [0, 2, 0]], vec![[30, 7, 0]]];
        h.values.insert(EE_SCREENS_SETR_V_DURATION, 12);
        t.load(&mut h, 0);
        let rows = t.model.lock().trigger_rows.clone();
        assert!(rows.conditions[0].negated);
        assert_eq!(rows.conditions[0].target, 4);
        assert_eq!(rows.conditions[0].operator, EE_SCREENS_SETR_AND);
        assert_eq!(rows.conditions[1].operator, EE_SCREENS_SETR_END);
        assert_eq!(&*rows.effects[0].delay, "30");
        assert!(t.model.lock().trigger_options.timer);
        assert_eq!(t.model.lock().trigger_options.seconds(), 12);
        let statement = t.model.lock().trigger_statement.unwrap();
        assert_eq!(statement.conditions, ClauseWindow { first: 0, count: 2 });
        assert_eq!(statement.effects, ClauseWindow { first: 0, count: 1 });
        t.model.lock().trigger_rows.conditions[1].target = 9;
        t.model.lock().trigger_rows.edit(ClauseEdit::Negate(1, true));
        t.model.lock().trigger_rows.edit(ClauseEdit::Delay(0, "45".into()));
        t.model.lock().trigger_options.timer = false;
        t.model.lock().trigger_options.cinematic = true;
        t.store(&mut h, 0);
        assert_eq!(h.entries[0][1], [1, 9, 0]);
        assert_eq!(h.entries[1][0], [45, 7, 0]);
        assert_eq!(h.values[&EE_SCREENS_SETR_V_DURATION], 0);
        assert_eq!(h.values[&EE_SCREENS_SETR_V_CINEMATIC], 1);
    }

    #[test]
    fn a_second_rows_operator_steps_on_and_a_removal_steps_back() {
        let (mut h, t, _) = made();
        h.entries = [vec![[0, 1, 1], [0, 2, 0]], vec![[0, 3, 0]]];
        t.load(&mut h, 0);
        t.model.lock().trigger_rows.edit(ClauseEdit::Select(0x9d1, 1));
        t.change_operator(&mut h, 0, EE_SCREENS_SETR_SECOND_CONDITION_OPERATOR);
        assert_eq!(h.entries[0].len(), 3);
        assert_eq!(h.entries[0][1][2], 2);
        assert_eq!(t.first_condition.load(Ordering::Relaxed), 1);
        assert_eq!(t.model.lock().trigger_statement.unwrap().conditions, ClauseWindow { first: 1, count: 3 });
        t.remove_entry(&mut h, 0, EE_SCREENS_SETR_REMOVE_SECOND_CONDITION);
        assert_eq!(h.entries[0].len(), 2);
        assert_eq!(t.first_condition.load(Ordering::Relaxed), 0);
        t.step(&mut h, 0, 3);
        assert_eq!(t.first_effect.load(Ordering::Relaxed), 0); // a single effect: back at the start on the load
        t.list_op(&mut h, EE_SCREENS_SEOB_SM_NEW, 0);
        assert_eq!(h.log.last().unwrap().2[0], EE_SCREENS_SEOB_SM_NEW);
    }
}
