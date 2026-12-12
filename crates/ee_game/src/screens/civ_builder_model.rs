//! The civilization builder's four forms as a model (docs/progress/iced-phase3-plan.md, "The pattern"): the builder
//! (7), its name dialog (15), its save dialog (16) and its load dialog (17) are model-backed, so the toolkit creates
//! none of them. What their controls held is [`CivBuilderForms`]: the two upgrade lists (control ids 203 and 204,
//! which also name them as the lists' handle in the builder's host ops), the two file lists, the labels' and the edit
//! boxes' texts, the controls' display modes, the forms' open and close events and the builder's music.
//!
//! [`form_op`] answers the builder's host ops (`EE_SCREENS_CBW_*`, `civ_whole.rs`) on these forms from the model; the
//! ops that reach further (a push, a file list's fill or delete) come back as a [`FormOp`] for the host to run, and
//! every other op is the toolkit's or the game's (`civ_host.rs`). A form is named by its id where the toolkit's ops
//! took the form object (the events' form, a question's data).

use std::collections::{BTreeMap, BTreeSet};

use crate::screens::civ_list_state::{CivListBox, OwnList};
use crate::screens::civ_whole::*;

/// The builder's forms.
pub const BUILDER_FORMS: [i64; 4] = [FORM_BUILDER, FORM_NAME, FORM_SAVE, FORM_LOAD];

/// Whether `form` (an id) is one of the builder's forms.
pub fn is_builder_form(form: i64) -> bool {
    BUILDER_FORMS.contains(&form)
}

/// The builder form's control at table index `index` (`dbuicontrols`, `civbuilder_main_form`: ids 196.. in the
/// table's order, the accept button 448 at 17).
fn builder_control_of_index(index: i64) -> Option<i64> {
    match index {
        0..=16 => Some(196 + index),
        17 => Some(CTL_ACCEPT),
        _ => None,
    }
}

/// The forms' text labels (`dbuicontrols` types 15 and 20) and edit boxes (type 8), by (form, control id).
const LABELS: [(i64, i64); 13] = [
    (FORM_BUILDER, CTL_NAME_TITLE),
    (FORM_BUILDER, 199),
    (FORM_BUILDER, 200),
    (FORM_BUILDER, 201),
    (FORM_BUILDER, 202),
    (FORM_BUILDER, 205),
    (FORM_BUILDER, CTL_POINTS_SPENT),
    (FORM_BUILDER, CTL_POINTS_LEFT_LABEL),
    (FORM_BUILDER, CTL_POINTS_LEFT),
    (FORM_NAME, 409),
    (FORM_SAVE, 419),
    (FORM_SAVE, 563),
    (FORM_LOAD, 424),
];
const EDITS: [(i64, i64); 2] = [(FORM_NAME, CTL_NEW_NAME), (FORM_SAVE, CTL_SAVE_NAME)];
/// The controls hidden by their table rows (`mIsVisible` 0): the new civilization button, the add and remove
/// buttons.
const HIDDEN_AT_FIRST: [(i64, i64); 3] = [(FORM_BUILDER, 197), (FORM_BUILDER, 207), (FORM_BUILDER, 208)];

/// The builder form's music as its table row gives it (`dbuiforms`, `civbuilder_main_form`).
const BUILDER_MUSIC: &[u8] = b"none";

/// `GetCurrentSelection`'s error without a selection (`kErrorNotAllowed`).
const ERROR_NOT_ALLOWED: i64 = 0xd;

/// The four forms' controls' state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CivBuilderForms {
    /// Form 7's upgrade lists (203, 204).
    pub available: CivListBox,
    pub bought: CivListBox,
    /// The save and load dialogs' file lists (420, 425): `Users\default\Civilizations\*.civ`, the names without
    /// their extension, sorted.
    pub save_files: CivListBox,
    pub load_files: CivListBox,
    pub labels: BTreeMap<(i64, i64), Vec<u8>>,
    pub edits: BTreeMap<(i64, i64), Vec<u8>>,
    /// The hidden controls (display mode hidden), by (form, control id).
    pub hidden: BTreeSet<(i64, i64)>,
    /// The forms' open and close events (`EEScreenEvent` codes), set by the builder before its push.
    pub events: BTreeMap<i64, (i64, i64)>,
    /// The edit box last selected for typing (`SelectText` and the form's tab stop).
    pub focus: Option<(i64, i64)>,
    /// The builder form's music (its row's; the game clears it while the builder opens in game).
    pub music: Vec<u8>,
}

impl Default for CivBuilderForms {
    fn default() -> Self {
        CivBuilderForms {
            available: CivListBox::new(false),
            bought: CivListBox::new(false),
            save_files: CivListBox::default(),
            load_files: CivListBox::default(),
            labels: BTreeMap::new(),
            edits: BTreeMap::new(),
            hidden: HIDDEN_AT_FIRST.into_iter().collect(),
            events: BTreeMap::new(),
            focus: None,
            music: BUILDER_MUSIC.to_vec(),
        }
    }
}

/// What the host runs for an op [`form_op`] answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormOp {
    /// The op's answer.
    Answer(i64),
    /// The form pushed: its screen on the screen stack, then its open event.
    Push(i64),
    /// The timer requested the predefined civilization screen, which owns its own open event.
    PushChoice,
    /// The form's file list filled from the civilizations' directory.
    Fill(i64),
    /// The form's file list's selected file deleted (its answer the delete's).
    Delete(i64),
}

impl CivBuilderForms {
    /// The upgrade list named `list` (its control id), if it is one.
    pub fn upgrade_list(&mut self, list: usize) -> Option<&mut CivListBox> {
        match list as i64 {
            LIST_AVAILABLE => Some(&mut self.available),
            LIST_BOUGHT => Some(&mut self.bought),
            _ => None,
        }
    }

    /// The file list of dialog `form` (its control `control`), if it has it.
    pub fn file_list(&mut self, form: i64, control: i64) -> Option<&mut CivListBox> {
        match (form, control) {
            (FORM_SAVE, CTL_SAVE_LIST) => Some(&mut self.save_files),
            (FORM_LOAD, CTL_LOAD_LIST) => Some(&mut self.load_files),
            _ => None,
        }
    }

    /// A scrollable list identified by its form and control.
    pub fn list(&mut self, form: i64, control: i64) -> Option<&mut CivListBox> {
        if form == FORM_BUILDER {
            self.upgrade_list(control as usize)
        } else {
            self.file_list(form, control)
        }
    }

    /// Edits from iced and from the builder's events target the same two text boxes.
    pub fn set_edit_text(&mut self, form: i64, control: i64, text: &[u8]) {
        if EDITS.contains(&(form, control)) {
            self.edits.insert((form, control), text.to_vec());
        }
    }

    /// Whether the control `control` (an id) of `form` is shown.
    pub fn is_shown(&self, form: i64, control: i64) -> bool {
        !self.hidden.contains(&(form, control))
    }

    fn set_display(&mut self, form: i64, control: i64, shown: bool) {
        if shown {
            self.hidden.remove(&(form, control));
        } else {
            self.hidden.insert((form, control));
        }
    }

    /// A label's or an edit box's text (empty until set).
    pub fn text(&self, form: i64, control: i64) -> Vec<u8> {
        let key = (form, control);
        self.labels.get(&key).or_else(|| self.edits.get(&key)).cloned().unwrap_or_default()
    }
}

/// The builder's host op `op` on its forms (`EE_SCREENS_CBW_*`, with `civ_whole.rs`'s arguments), answered from `m`;
/// `None` for an op that is not on them. `current` is the form id of the top screen of all (`CURRENT_IS`).
#[allow(clippy::too_many_arguments)]
pub fn form_op(
    m: &mut CivBuilderForms,
    current: Option<i64>,
    op: u32,
    p: usize,
    a: i64,
    b: i64,
    c: i64,
    text: &[u8],
    out: &mut EeScreensCbOut,
) -> Option<FormOp> {
    if (EE_SCREENS_CBW_L_COUNT..=EE_SCREENS_CBW_L_SET_FLAG).contains(&op) {
        return m
            .upgrade_list(p)
            .map(|list| FormOp::Answer(OwnList::<dyn CbHost> { host: None, list }.op(op, p, a, b, c, text, out)));
    }
    // the event's form (the toolkit's form object, here its id) or the form `a`
    let event_form = p as i64;
    let answer = |r: i64| Some(FormOp::Answer(r));
    match op {
        EE_SCREENS_CBW_IS_FORM if is_builder_form(a) => answer((event_form == a) as i64),
        EE_SCREENS_CBW_FORM_ID if is_builder_form(event_form) => answer(event_form),
        EE_SCREENS_CBW_FILE_SELECTION | EE_SCREENS_CBW_FILE_LINE => {
            let form = if p != 0 { event_form } else { a };
            if !is_builder_form(form) {
                return None;
            }
            let Some(list) = m.file_list(form, b) else { return answer(-1) };
            if op == EE_SCREENS_CBW_FILE_LINE {
                out.text = list.lines.get(c as usize).cloned().unwrap_or_default();
                return answer(0);
            }
            out.values.push(list.selection as i64);
            answer(if list.current().is_some() { 0 } else { ERROR_NOT_ALLOWED })
        }
        EE_SCREENS_CBW_PUSH if a == FORM_CHOICE => Some(FormOp::PushChoice),
        EE_SCREENS_CBW_CURRENT_IS if a == FORM_CHOICE => answer((current == Some(a)) as i64),
        // The choice runs its open event on push and its close event has no effect.
        EE_SCREENS_CBW_FORM_EVENTS if a == FORM_CHOICE => answer(0),
        _ if !is_builder_form(a) => None,
        EE_SCREENS_CBW_FORM_EXISTS => answer(1),
        EE_SCREENS_CBW_EDIT_TEXT | EE_SCREENS_CBW_SET_EDIT_TEXT | EE_SCREENS_CBW_EDIT_SELECT => {
            if !EDITS.contains(&(a, b)) {
                return answer(ERROR_FAILED as i64);
            }
            match op {
                EE_SCREENS_CBW_EDIT_TEXT => out.text = m.edits.get(&(a, b)).cloned().unwrap_or_default(),
                EE_SCREENS_CBW_SET_EDIT_TEXT => {
                    m.set_edit_text(a, b, text);
                }
                _ => m.focus = Some((a, b)),
            }
            answer(0)
        }
        EE_SCREENS_CBW_LABEL_TEXT | EE_SCREENS_CBW_SET_LABEL_TEXT | EE_SCREENS_CBW_SET_LABEL_NUMBER => {
            if !LABELS.contains(&(a, b)) {
                return answer(ERROR_FAILED as i64);
            }
            match op {
                EE_SCREENS_CBW_LABEL_TEXT => out.text = m.labels.get(&(a, b)).cloned().unwrap_or_default(),
                EE_SCREENS_CBW_SET_LABEL_TEXT => {
                    m.labels.insert((a, b), text.to_vec());
                }
                _ => {
                    m.labels.insert((a, b), (c as i32).to_string().into_bytes());
                }
            }
            answer(0)
        }
        EE_SCREENS_CBW_DISPLAY => {
            m.set_display(a, b, c != 0);
            answer(0)
        }
        EE_SCREENS_CBW_DISPLAY_INDEX => {
            if let Some(control) = (a == FORM_BUILDER).then(|| builder_control_of_index(b)).flatten() {
                m.set_display(a, control, c != 0);
            }
            answer(0)
        }
        EE_SCREENS_CBW_PUSH => Some(FormOp::Push(a)),
        EE_SCREENS_CBW_CURRENT_IS => answer((current == Some(a)) as i64),
        EE_SCREENS_CBW_FILE_LIST_FILL => Some(FormOp::Fill(a)),
        EE_SCREENS_CBW_FILE_DELETE => Some(FormOp::Delete(a)),
        EE_SCREENS_CBW_LIST => {
            answer(if a == FORM_BUILDER && (b == LIST_AVAILABLE || b == LIST_BOUGHT) { b } else { 0 })
        }
        EE_SCREENS_CBW_FORM_EVENTS => {
            m.events.insert(a, (b, c));
            answer(0)
        }
        _ => None,
    }
}

/// The civilization files' names (`Users\default\Civilizations\*.civ` entries, `.civ` matched as the toolkit's file
/// list matched it) without their extension, sorted as the list inserts them (case folded, stable).
pub fn civilization_file_lines(mut names: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    names.retain(|n| n.len() >= 4 && &n[n.len() - 4..] == b".civ");
    let mut lines: Vec<Vec<u8>> = names.into_iter().map(|n| n[..n.len() - 4].to_vec()).collect();
    lines.sort_by(|l, r| crate::screens::civ_list::compare_no_case(l, r));
    lines
}

#[cfg(test)]
#[path = "civ_builder_model_tests.rs"]
mod tests;
