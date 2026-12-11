//! The game lobby's form (form 26, the random map setup) as a model (docs/progress/iced-phase3-plan.md, "The
//! pattern"): the form is model-backed, so the toolkit creates none of its controls. What they held is
//! [`LobbyControls`]: per control (by its index, as the lobby's code names them) its display mode, its check, its
//! text (a label's, the chat edit box's) and a combo box's lines and selection, its trigger events; the form's open
//! event; the trigger events fired and not yet run.
//!
//! The lobby's host (`lobby_form_ffi.rs`, [`LobbyHost`]) decodes the form's control ops ([`ControlOp`]) and texts
//! into the model; everything else (the game's calls, the load screen's form 4) goes to the screens' host. The
//! lobby's logic (`lobby_form.rs`) and its golden are unchanged.
//!
//! The model lives in the iced runtime's mailbox (`iced_ui::with_lobby`), each op a short leaf call on it, so the
//! fixture's poll may read it too.

use std::collections::{BTreeMap, VecDeque};

use crate::screens::lobby_form::*;
use crate::screens::menus::{EE_SCREENS_OP_SHOW, EE_SCREENS_OP_TRIGGER};
use crate::screens::settings_form::{
    EE_SCREENS_OP_BACKGROUND, EE_SCREENS_OP_CHECKBOX, EE_SCREENS_OP_COMBO_CLEAR, EE_SCREENS_OP_COMBO_SELECT,
    EE_SCREENS_OP_GROUP, EE_SCREENS_OP_SET_CHECKBOX, EE_SCREENS_OP_TRIGGER_HERE,
};

/// The toolkit's trigger kinds a control fires (lle/UIControl.h).
pub const TRIGGER_CHECKED: u32 = 0x3e9;
pub const TRIGGER_UNCHECKED: u32 = 0x3ea;
pub const TRIGGER_SELECTION: u32 = 0x3eb;
pub const TRIGGER_BUTTON_UP: u32 = 0x3f0;

/// The check boxes' label strings (their `dbuicontrols` rows' `mStringTableBegin`, by control index): the record
/// games, reveal map, custom civilizations, lock teams, lock speed, cheat codes and victory boxes.
const CHECK_LABELS: [(u32, u32); 7] =
    [(214, 7101), (215, 30283), (216, 7170), (217, 30282), (218, 7103), (219, 30284), (220, 30281)];

/// One control of the form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyControl {
    /// Its display mode as last set (`None`: as its table row has it).
    pub shown: Option<bool>,
    pub checked: bool,
    /// A label's or the edit box's text.
    pub text: Vec<u8>,
    /// A combo box's lines, its list's selection and whether it has one (`UIListBox`'s `mCurrentSelection`,
    /// `mHasSelection`).
    pub lines: Vec<Vec<u8>>,
    pub selection: u32,
    pub has_selection: bool,
    /// Its trigger events by kind (`SetTriggerEvent`; 0: none).
    pub triggers: BTreeMap<u32, u32>,
}

impl LobbyControl {
    /// The combo box's `GetCurrentSelection`: OK with lines and a selection; the selection written either way.
    pub fn current(&self) -> (bool, u32) {
        (!self.lines.is_empty() && self.has_selection, self.selection)
    }

    /// `UIListBox::ChangeSelectionIndex` (no event: the combo box fires its own).
    fn select(&mut self, index: u32) {
        let count = self.lines.len() as u32;
        self.selection = if count > 0 && index >= count { count - 1 } else { index };
        self.has_selection = true;
    }

    /// `UIComboBox::SetCurrentSelection`: a line in range selected -> whether it was (the combo box then fires its
    /// selection-changed trigger, changed or not).
    fn set_current(&mut self, index: u32) -> bool {
        if index as usize >= self.lines.len() {
            return false;
        }
        self.select(index);
        true
    }

    /// `InsertLine(text, i)`: the selection kept on its line.
    pub fn insert(&mut self, i: u32, text: &[u8]) {
        let at = (i as usize).min(self.lines.len());
        self.lines.insert(at, text.to_vec());
        if self.selection >= at as u32 && self.lines.len() > 1 {
            self.selection += 1;
        }
    }

    /// `UIComboBox::DeleteLine(i)`: the selection kept on its line, or none.
    fn delete(&mut self, i: u32) {
        if (i as usize) < self.lines.len() {
            self.lines.remove(i as usize);
        }
        let count = self.lines.len() as u32;
        if self.has_selection && (self.selection > i || count > 0 && self.selection == count) {
            self.selection -= 1;
        }
        if self.lines.is_empty() {
            self.has_selection = false;
        }
    }

    /// `UIComboBox::DeleteAllEntries`.
    fn clear(&mut self) {
        self.lines.clear();
        self.selection = 0;
        self.has_selection = false;
    }

    /// A text appended as the last line (`AddLine`).
    pub fn append(&mut self, text: &[u8]) {
        let at = self.lines.len() as u32;
        self.insert(at, text);
    }
}

/// The toolkit triggers a person's act fires (lle/UIControl.h).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fire {
    Checked,
    Unchecked,
    Selection,
    ButtonUp,
}

impl Fire {
    /// Its trigger kind.
    pub const fn trigger(self) -> u32 {
        match self {
            Fire::Checked => TRIGGER_CHECKED,
            Fire::Unchecked => TRIGGER_UNCHECKED,
            Fire::Selection => TRIGGER_SELECTION,
            Fire::ButtonUp => TRIGGER_BUTTON_UP,
        }
    }
}

/// A control op of the form's (`EE_SCREENS_OP_*` on a control), decoded from the host's call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlOp {
    /// `ShowControl`: shown or hidden.
    Show { control: u32, shown: bool },
    /// `SetTriggerEvent(trigger, event)`.
    SetTrigger { control: u32, trigger: u32, event: u32 },
    /// `GetTriggerEvent(trigger) != NULL`.
    HasTrigger { control: u32, trigger: u32 },
    /// The check box's check.
    Checked(u32),
    /// The check box set (no event).
    SetChecked { control: u32, checked: bool },
    /// `DeleteAllEntries`.
    Clear(u32),
    /// `SetCurrentSelection`: the line selected, the box's selection-changed trigger fired.
    Pick { control: u32, line: u32 },
    /// The line selected without the box's change event.
    Select { control: u32, line: u32 },
    /// The combo box's line count.
    Lines(u32),
    /// `DeleteLine`.
    DeleteLine { control: u32, line: u32 },
    /// The edit box emptied.
    EditDelete(u32),
    /// An op with nothing for the model to do: the keyboard's capture (no control of the screen captures it; its
    /// chat box is the screen's) and the drawing (colours, opacity, bitmaps, pings, blinking, the backgrounds, the
    /// groups (the controls enabled), the tab stop, the keyboard's event, a redraw), which is the screen's.
    None,
}

impl TryFrom<(u32, [u32; 4])> for ControlOp {
    type Error = ();

    /// The host's call `(op, [a, b, c, d])`; an error for an op that is not a control's.
    fn try_from((op, [a, b, c, d]): (u32, [u32; 4])) -> Result<Self, ()> {
        Ok(match op {
            EE_SCREENS_OP_SHOW => ControlOp::Show { control: a, shown: b != 0 },
            EE_SCREENS_OP_TRIGGER_HERE => ControlOp::SetTrigger { control: a, trigger: b, event: c },
            // (form, control, trigger, event)
            EE_SCREENS_OP_TRIGGER => ControlOp::SetTrigger { control: b, trigger: c, event: d },
            EE_SCREENS_OP_LE_HAS_TRIGGER => ControlOp::HasTrigger { control: a, trigger: b },
            EE_SCREENS_OP_CHECKBOX => ControlOp::Checked(a),
            EE_SCREENS_OP_SET_CHECKBOX => ControlOp::SetChecked { control: a, checked: b != 0 },
            EE_SCREENS_OP_COMBO_CLEAR => ControlOp::Clear(a),
            EE_SCREENS_OP_COMBO_SELECT => ControlOp::Pick { control: a, line: b },
            // (control, whether to select, line)
            EE_SCREENS_OP_LE_TYPE_SELECT if b != 0 => ControlOp::Select { control: a, line: c },
            EE_SCREENS_OP_LE_COMBO_LINES => ControlOp::Lines(a),
            EE_SCREENS_OP_LE_COMBO_DELETE_LINE => ControlOp::DeleteLine { control: a, line: b },
            EE_SCREENS_OP_LE_EDIT_DELETE => ControlOp::EditDelete(a),
            EE_SCREENS_OP_LE_TYPE_SELECT
            | EE_SCREENS_OP_LE_KEYBOARD_CAPTURED
            | EE_SCREENS_OP_LE_PLAYER_COLOUR
            | EE_SCREENS_OP_LE_OPACITY
            | EE_SCREENS_OP_LE_BITMAP
            | EE_SCREENS_OP_LE_NAME_COLOUR
            | EE_SCREENS_OP_LE_DIRTY
            | EE_SCREENS_OP_LE_PING
            | EE_SCREENS_OP_LE_BLINKING
            | EE_SCREENS_OP_LE_KEYBOARD_EVENT
            | EE_SCREENS_OP_BACKGROUND
            | EE_SCREENS_OP_GROUP
            | crate::screens::scenario_screens::EE_SCREENS_OP_TAB_STOP => ControlOp::None,
            _ => return Err(()),
        })
    }
}

/// What the fixture reports of the form: its combo boxes (index, selection when it has one, lines) and its check
/// boxes (index, checked).
pub type FixtureView = (Vec<(u32, Option<u32>, Vec<Vec<u8>>)>, Vec<(u32, bool)>);

/// What a person does to a control (the fixture's model-backed commands).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyAct {
    /// A combo box's line picked.
    Pick(u32),
    /// A check box set.
    Check(bool),
    /// A button released.
    Click,
}

/// The form's controls' state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyControls {
    pub controls: BTreeMap<u32, LobbyControl>,
    /// The form's open event (`SetEvent`: the single player's, the multiplayer host's or client's activation).
    pub open_event: u32,
    /// The trigger events fired (an event and the control it came from), run after the event that fired them, as
    /// the manager ran its queued events.
    pub fired: VecDeque<(u32, u32)>,
}

impl LobbyControls {
    pub fn control(&mut self, index: u32) -> &mut LobbyControl {
        self.controls.entry(index).or_default()
    }

    /// The control `index`'s trigger `fire` fired (when it has one).
    fn fire(&mut self, index: u32, fire: Fire) {
        let event = self.control(index).triggers.get(&fire.trigger()).copied().unwrap_or(0);
        if event != 0 {
            self.fired.push_back((event, index));
        }
    }

    /// The form opened anew: the controls as their table rows have them (the toolkit made the form once; a model
    /// starts each time the lobby opens from the same table).
    pub fn reset(&mut self) {
        let open_event = self.open_event;
        *self = LobbyControls { open_event, ..LobbyControls::default() };
    }

    /// A combo box's line picked as a person picks it: selected, its selection-changed trigger fired.
    pub fn pick(&mut self, index: u32, line: u32) -> bool {
        let picked = self.control(index).set_current(line);
        if picked {
            self.fire(index, Fire::Selection);
        }
        picked
    }

    /// A check box set as a person clicks it: its checked or unchecked trigger fired when it changed.
    pub fn check(&mut self, index: u32, checked: bool) {
        let c = self.control(index);
        if c.checked == checked {
            return;
        }
        c.checked = checked;
        self.fire(index, if checked { Fire::Checked } else { Fire::Unchecked });
    }

    /// A button released: its button-up trigger fired.
    pub fn click(&mut self, index: u32) {
        self.fire(index, Fire::ButtonUp);
    }

    /// A control op of the form's.
    pub fn apply(&mut self, control_op: ControlOp) -> u32 {
        match control_op {
            ControlOp::Show { control, shown } => self.control(control).shown = Some(shown),
            ControlOp::SetTrigger { control, trigger, event } => {
                self.control(control).triggers.insert(trigger, event);
            }
            ControlOp::HasTrigger { control, trigger } => {
                return self.control(control).triggers.get(&trigger).is_some_and(|&e| e != 0) as u32
            }
            ControlOp::Checked(control) => return self.control(control).checked as u32,
            ControlOp::SetChecked { control, checked } => self.control(control).checked = checked,
            ControlOp::Clear(control) => self.control(control).clear(),
            ControlOp::Pick { control, line } => {
                self.pick(control, line);
            }
            ControlOp::Select { control, line } => {
                self.control(control).set_current(line);
            }
            ControlOp::Lines(control) => return self.control(control).lines.len() as u32,
            ControlOp::DeleteLine { control, line } => self.control(control).delete(line),
            ControlOp::EditDelete(control) => self.control(control).text.clear(),
            ControlOp::None => {}
        }
        0
    }

    /// What the fixture reports of the form: each combo box (index, selection when it has one, lines) and each
    /// check box (index, checked), as it reported the toolkit's.
    pub fn fixture_view(&self) -> FixtureView {
        let combos = self
            .controls
            .iter()
            .filter(|(_, c)| !c.lines.is_empty() || c.triggers.contains_key(&TRIGGER_SELECTION))
            .map(|(&i, c)| (i, c.current().0.then_some(c.selection), c.lines.clone()))
            .collect();
        let checks = CHECK_LABELS.iter().map(|&(i, _)| (i, self.controls.get(&i).is_some_and(|c| c.checked))).collect();
        (combos, checks)
    }
}

/// A check box's label string id (its table row's), if `control` is one of the form's check boxes.
pub fn check_label(control: u32) -> Option<u32> {
    CHECK_LABELS.iter().find(|&&(c, _)| c == control).map(|&(_, id)| id)
}

/// Whether a host call on `form` is the model's: the lobby's form, or the event's when the event is the lobby's
/// (else the load screen's form 4, a toolkit form).
pub fn on_lobby(form: u32, event_is_lobby: bool) -> bool {
    form == LE_FORM_LOBBY || form == LE_FORM_EVENT && event_is_lobby
}

#[cfg(test)]
#[path = "lobby_model_tests.rs"]
mod tests;
