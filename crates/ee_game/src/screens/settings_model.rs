//! The game settings form (form 5: the video, audio and interface tabs) as a model (docs/progress/iced-phase3-plan.md,
//! "The pattern"): the form is model-backed, so the toolkit creates none of its controls. What they held is
//! [`SettingsControls`]: per control (by its form index, as `settings_form.rs` names them) its kind, display mode,
//! check, slider value, combo or list lines and selection, label text and trigger events; the tab groups' and the
//! video background's visibility; the slider labels; the form's open event; the trigger events fired and not yet run.
//!
//! The controls start as the toolkit made them from their table rows ([`ControlSpec`]: `dbuicontrols` and its control
//! events, the port's controls of `ui_manager.rs`). They behave as the toolkit's did where `settings_form.rs` relies on
//! it: a check box's set fires its checked or unchecked trigger; a radio button's check unchecks its checked neighbour
//! (the adjacent radio buttons, `RemoveOtherChecks`) and fires; a slider's set is clamped to its range and fires its
//! range trigger when it changes; a combo box's `SetCurrentSelection` fires its selection trigger (changed or not);
//! a list box's select does not. The fired events are queued and run after the call, as the manager ran them.
//!
//! The model lives in the iced runtime's mailbox (`iced_ui::with_settings`), each op a short leaf call on it.

use std::collections::{BTreeMap, VecDeque};

/// The form's row's music (`dbuiforms` row 5's `mMusicFile`).
pub const FORM_MUSIC: &[u8] = b"sounds\\EEIntro.mp3";

/// The toolkit's trigger kinds (lle/UIControl.h).
pub const TRIGGER_RANGE: u32 = 0x3e8;
pub const TRIGGER_CHECKED: u32 = 0x3e9;
pub const TRIGGER_UNCHECKED: u32 = 0x3ea;
pub const TRIGGER_SELECTION: u32 = 0x3eb;
pub const TRIGGER_BUTTON_UP: u32 = 0x3f0;

/// `GetCurrentSelection`'s failures: a combo box without a selection, a list box without lines or a selection.
pub const COMBO_NO_SELECTION: i32 = 9;
pub const LIST_NO_SELECTION: i32 = 0xd;

/// A control's class, as far as the form's ops tell them apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// A label, a button, a tab, the help display.
    #[default]
    Other,
    Check,
    Radio,
    Slider {
        min: i32,
        max: i32,
    },
    Combo,
    List,
}

/// A control as its table row makes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlSpec {
    pub index: u32,
    pub kind: Kind,
    pub visible: bool,
    pub checked: bool,
    /// A slider's start value.
    pub range: i32,
    /// A combo or list box's lines (its strings), a label's text.
    pub lines: Vec<Vec<u8>>,
    /// Its trigger events from the control events table: (trigger kind, event).
    pub events: Vec<(u32, u32)>,
}

/// One control of the form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsControl {
    pub kind: Kind,
    pub visible: bool,
    pub checked: bool,
    pub range: i32,
    pub lines: Vec<Vec<u8>>,
    /// The list's `mCurrentSelection`, `mHasSelection`.
    pub selection: u32,
    pub has_selection: bool,
    /// A label's text.
    pub text: Vec<u8>,
    /// Its trigger events by kind (0: none).
    pub triggers: BTreeMap<u32, u32>,
}

impl SettingsControl {
    /// `ChangeSelectionIndex(index)` without its event: past the end, the last line.
    fn select(&mut self, index: u32) {
        let count = self.lines.len() as u32;
        self.selection = if count > 0 && index >= count { count - 1 } else { index };
        self.has_selection = true;
    }

    /// `InsertLine(text, i)`: the selection kept on its line.
    pub fn insert(&mut self, i: u32, text: &[u8]) {
        let at = (i as usize).min(self.lines.len());
        self.lines.insert(at, text.to_vec());
        if self.has_selection && self.selection >= at as u32 && self.lines.len() > 1 {
            self.selection += 1;
        }
    }

    /// `AppendLine(text)`.
    pub fn append(&mut self, text: &[u8]) {
        self.lines.push(text.to_vec());
    }

    /// `DeleteAllEntries`.
    fn clear(&mut self) {
        self.lines.clear();
        self.selection = 0;
        self.has_selection = false;
    }
}

/// A slider's label (`UIESliderChange` on its range trigger): the value shown in `label`, `off` at 0 when set.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SliderLabel {
    label: u32,
    off: Option<Vec<u8>>,
}

/// The form's controls' state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsControls {
    pub controls: BTreeMap<u32, SettingsControl>,
    /// The tab groups' enabled state (1 video, 2 audio, 3 interface).
    pub groups: BTreeMap<u32, bool>,
    /// The backgrounds' visibility by id (the video tab's).
    pub backgrounds: BTreeMap<u32, bool>,
    slider_labels: BTreeMap<u32, SliderLabel>,
    /// The form's open event (`SetEvent`: from the main menu or from the game).
    pub open_event: u32,
    /// The trigger events fired (an event and the control it came from), run after the call that fired them.
    pub fired: VecDeque<(u32, u32)>,
    /// The control of the event being run (its entity), none for an event without one.
    pub entity: Option<u32>,
    /// The form's music (its row's `mMusicFile`; the form's events set it while it is open).
    pub music: Vec<u8>,
    /// Made from the table rows ([`SettingsControls::build`]).
    pub built: bool,
}

impl SettingsControls {
    /// The controls made from their rows (the toolkit made the form once, at the start).
    pub fn build(&mut self, specs: Vec<ControlSpec>) {
        for s in specs {
            let mut c = SettingsControl {
                kind: s.kind,
                visible: s.visible,
                checked: s.checked,
                range: s.range,
                ..SettingsControl::default()
            };
            match s.kind {
                Kind::Combo | Kind::List => c.lines = s.lines,
                _ => c.text = s.lines.into_iter().next().unwrap_or_default(),
            }
            c.triggers.extend(s.events);
            self.controls.insert(s.index, c);
        }
        self.music = FORM_MUSIC.to_vec();
        self.built = true;
    }

    pub fn control(&mut self, index: u32) -> &mut SettingsControl {
        self.controls.entry(index).or_default()
    }

    /// Control `index`'s trigger of kind `trigger` fired, when it has an event.
    fn fire(&mut self, index: u32, trigger: u32) {
        let event = self.control(index).triggers.get(&trigger).copied().unwrap_or(0);
        if event != 0 {
            self.fired.push_back((event, index));
        }
    }

    /// `SetTriggerEvent(trigger, event)`.
    pub fn set_trigger(&mut self, index: u32, trigger: Trigger) {
        self.control(index).triggers.insert(trigger.kind, trigger.event);
    }

    /// `UICheckBox::SetChecked`: set, its checked or unchecked trigger fired.
    pub fn set_checked(&mut self, index: u32, checked: bool) {
        self.control(index).checked = checked;
        self.fire(index, if checked { TRIGGER_CHECKED } else { TRIGGER_UNCHECKED });
    }

    /// `UIRadioButton::Check`: the checked neighbour among the adjacent radio buttons (before, then after) unchecked
    /// and its unchecked trigger fired, this one checked and its checked trigger fired; nothing when checked.
    pub fn check_radio(&mut self, index: u32) {
        if self.control(index).checked {
            return;
        }
        let is_radio = |m: &Self, i: u32| m.controls.get(&i).is_some_and(|c| c.kind == Kind::Radio);
        let checked = |m: &Self, i: u32| m.controls.get(&i).is_some_and(|c| c.checked);
        let before = (0..index).rev().take_while(|&i| is_radio(self, i)).find(|&i| checked(self, i));
        let neighbour = before.or_else(|| (index + 1..).take_while(|&i| is_radio(self, i)).find(|&i| checked(self, i)));
        if let Some(i) = neighbour {
            self.control(i).checked = false;
            self.fire(i, TRIGGER_UNCHECKED);
        }
        self.control(index).checked = true;
        self.fire(index, TRIGGER_CHECKED);
    }

    /// `SetCurrentRangeValue`: clamped to the slider's range; when it changed, its label and its range trigger.
    pub fn set_range(&mut self, index: u32, value: i32) {
        let c = self.control(index);
        let value = match c.kind {
            Kind::Slider { min, max } => value.clamp(min, max.max(min)),
            _ => value,
        };
        if c.range == value {
            return;
        }
        c.range = value;
        if let Some(label) = self.slider_labels.get(&index).cloned() {
            let text = match label.off {
                Some(off) if value == 0 => off,
                _ => value.to_string().into_bytes(),
            };
            self.control(label.label).text = text;
        }
        self.fire(index, TRIGGER_RANGE);
    }

    /// A `UIESliderChange` on slider `slider`'s range trigger: `label` shows its value (`off` at 0).
    pub fn set_slider_label(&mut self, slider: u32, label: u32, off: Option<Vec<u8>>) {
        self.slider_labels.insert(slider, SliderLabel { label, off });
    }

    /// `UIComboBox::SetCurrentSelection`: a line in range selected and the selection trigger fired (changed or not).
    pub fn pick(&mut self, index: u32, line: u32) {
        let c = self.control(index);
        if line as usize >= c.lines.len() {
            return;
        }
        c.select(line);
        self.fire(index, TRIGGER_SELECTION);
    }

    /// A list box's `ChangeSelectionIndex(line, false, true)`: no event.
    pub fn list_select(&mut self, index: u32, line: u32) {
        self.control(index).select(line);
    }

    pub fn clear(&mut self, index: u32) {
        self.control(index).clear();
    }

    /// `GetCurrentSelection`: its result and the selection (a combo box's or a list box's).
    pub fn selection(&mut self, index: u32, list: bool) -> (i32, u32) {
        let c = self.control(index);
        let ok = if list { !c.lines.is_empty() && c.has_selection } else { c.has_selection };
        let failure = if list { LIST_NO_SELECTION } else { COMBO_NO_SELECTION };
        (if ok { 0 } else { failure }, c.selection)
    }

    /// The event's entity's slider value (0 without one).
    pub fn entity_range(&mut self) -> i32 {
        self.entity.map_or(0, |i| self.control(i).range)
    }

    /// A person's act on a control (the screen's and the fixture's): set as the toolkit's mouse set it, its trigger
    /// fired.
    pub fn act(&mut self, index: u32, act: SettingsAct) {
        match act {
            SettingsAct::Check(checked) => {
                if self.control(index).checked != checked {
                    self.set_checked(index, checked);
                }
            }
            SettingsAct::Radio => self.check_radio(index),
            SettingsAct::Range(value) => self.set_range(index, value),
            SettingsAct::Pick(line) => self.pick(index, line),
            SettingsAct::Click => self.fire(index, TRIGGER_BUTTON_UP),
        }
    }

    /// What the fixture reports of the form: each combo or list box (index, selection when it has one, lines), each
    /// check box and radio button (index, checked), each slider (index, value).
    pub fn fixture_view(&self) -> FixtureView {
        let mut view = FixtureView::default();
        for (&i, c) in &self.controls {
            match c.kind {
                Kind::Combo | Kind::List => {
                    view.combos.push((i, c.has_selection.then_some(c.selection), c.lines.clone()))
                }
                Kind::Check | Kind::Radio => view.checks.push((i, c.checked)),
                Kind::Slider { .. } => view.ranges.push((i, c.range)),
                Kind::Other => {}
            }
        }
        view
    }
}

/// What a person does to a control (the screen's and the fixture's model-backed commands).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsAct {
    /// A check box set.
    Check(bool),
    /// A radio button clicked.
    Radio,
    /// A slider moved to a value.
    Range(i32),
    /// A combo box's line picked.
    Pick(u32),
    /// A button released.
    Click,
}

/// The fixture's view of the form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FixtureView {
    pub combos: Vec<(u32, Option<u32>, Vec<Vec<u8>>)>,
    pub checks: Vec<(u32, bool)>,
    pub ranges: Vec<(u32, i32)>,
}

/// A trigger and its event (`SetTriggerEvent`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trigger {
    pub kind: u32,
    pub event: u32,
}

/// A table row's control type (`mControlType`) as the model's kind; a slider's range from its row.
pub fn kind_of(control_type: u32, range: std::ops::RangeInclusive<i32>) -> Kind {
    let (min, max) = range.into_inner();
    match control_type {
        2 => Kind::Check,
        4 => Kind::Combo,
        9 => Kind::List,
        11 => Kind::Radio,
        17 => Kind::Slider { min, max },
        _ => Kind::Other,
    }
}

/// The form's controls as the toolkit made them: the table's rows of form `form` with their control events (each
/// event id as the form's event: `settings_form::event_for_control`), then the controls the port adds (a copy of
/// its template row, its own strings, no events). A combo or list box's strings are its lines, another control's
/// first string its text; `string` reads a string.
pub fn specs(db: &crate::iced_ui::ui_db::UiDb, form: u32, string: &mut dyn FnMut(u32) -> Vec<u8>) -> Vec<ControlSpec> {
    use crate::iced_ui::ui_db::ControlRecord;
    let make = |index: u32, row: &ControlRecord, strings: [i32; 2], string: &mut dyn FnMut(u32) -> Vec<u8>| {
        let kind = kind_of(row.control_type, row.range[0]..=row.range[1]);
        let lines = match (kind, strings) {
            (_, [first, _]) if first <= 0 => Vec::new(),
            (Kind::Combo | Kind::List, [first, last]) => {
                (first..=last.max(first)).map(|id| string(id as u32)).collect()
            }
            (_, [first, _]) => vec![string(first as u32)],
        };
        ControlSpec {
            index,
            kind,
            visible: row.visible,
            checked: row.start_checked,
            range: row.range[2],
            lines,
            events: Vec::new(),
        }
    };
    let mut out = Vec::new();
    for row in db.controls_of(form) {
        let mut spec = make(row.form_index, row, row.strings, string);
        // Battlefield ambients participates in the preset calculation but has no check or
        // uncheck event in dbuicontrolevents. Explicit table entries still take precedence.
        if row.form_index == crate::screens::settings::BATTLEFIELD_AMBIENTS {
            let event = crate::screens::settings_form::EE_SCREENS_GS_ADVANCED_CHANGED;
            spec.events.extend([(TRIGGER_CHECKED, event), (TRIGGER_UNCHECKED, event)]);
        }
        spec.events.extend(
            db.control_events_at(form, row.form_index)
                .map(|e| (e.trigger, crate::screens::settings_form::event_for_control(e.event_id)))
                .filter(|&(_, event)| event != 0),
        );
        out.push(spec);
    }
    for (index, template, strings) in crate::screens::ui_manager::settings_port_controls() {
        if let Some(row) = db.control_row(template) {
            out.push(make(index, row, strings, string));
        }
    }
    out
}

#[cfg(test)]
#[path = "settings_model_tests.rs"]
mod tests;
