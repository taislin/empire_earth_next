//! The screen stack of the model-backed screens (docs/progress/iced-phase3-plan.md, "The pattern", step 3).
//!
//! A model-backed screen has left its toolkit form: its state is a Rust model and its form is never created, so the
//! toolkit's form stack cannot hold it. [`Nav`] holds it instead, anchored to the toolkit's stack as it was when the
//! screen was pushed (the form ids under it, bottom first):
//! - while those forms are the toolkit's whole stack, the screen is **up**, over them (the top screen, if pushed last);
//! - while more forms lie over them (the game tools' civilization builder, scenario or campaign editor), the screen
//!   is **covered**: not drawn, and back up when they close; but a form that does not cover the screen (the modal
//!   dialog's box: [`covers`]) leaves it **drawn** under it, as the toolkit kept a form under the box visible;
//! - once they are no longer the bottom of the toolkit's stack (a form under the screen closed), the screen is
//!   **gone**.
//!
//! The stack identifies toolkit forms only by id. A modal owns a request with opaque callback data
//! for the UI thread. The stack is the mailbox's, written by the UI thread (the screen
//! events' push and pop, [`crate::iced_ui::nav_push`]) and read by its pump and the fixture's poll.

use crate::screens::dialog::model::Model as Modal;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};

use super::{
    ScreenId, FORM_CAMPAIGN, FORM_CAMPAIGN_EDITOR, FORM_CAMPAIGN_SCENARIO, FORM_CHAT_INPUT, FORM_CHAT_LOG,
    FORM_CIV_BUILDER, FORM_CIV_CHOICE, FORM_CIV_LOAD, FORM_CIV_NAME, FORM_CIV_SAVE, FORM_CUSTOM_CAMPAIGN,
    FORM_DIPLOMACY, FORM_GAME_TOOLS, FORM_IN_GAME_LOAD, FORM_MAIN_MENU, FORM_MODAL_DIALOG, FORM_PAUSE_MENU,
    FORM_POST_GAME, FORM_RANDOM_MAP, FORM_SAVE_GAME, FORM_SCENARIO_INTRO, FORM_SCENARIO_LOAD, FORM_SETTINGS,
    FORM_SINGLE_PLAYER, FORM_SPLASH, FORM_SP_LOAD,
};

/// One model-backed screen on the stack: the screen, the toolkit's form ids under it when it was pushed, and its
/// model.
pub(crate) struct NavEntry {
    // A question can refer to this push without keeping the screen alive.
    instance: Arc<()>,
    pub(super) modal: Option<Box<Modal>>,
    /// The lobby's return action arrived while this match summary was still up.
    pub(super) resume_lobby: bool,
    pub(crate) screen: ScreenId,
    pub(crate) under: Vec<u32>,
    pub(crate) model: Model,
}

/// What a model-backed screen keeps that its form's controls kept, read and written by its logic through its host
/// (`screens::menus_ffi::Form` without a form), by control: its edit boxes' texts (the single player screen's player
/// name, control 8), its list boxes' lines and selections and its text labels' texts (the custom campaign dialog's
/// campaigns and description), and the events its logic hung on its lists' selection changes (the custom campaign
/// list's; a button's trigger is the iced screen's own press), its combo boxes' lines and selections, its controls'
/// display modes and its map backdrop (the campaign scenario select screen's difficulty, progress line and campaign
/// map), its other backgrounds' and entity groups' visibility, its labels' first shown lines and its tab stop (the
/// scenario intro's text panel, buttons and pages), its text labels' alignment (the chat log's lines, or its centred
/// "no chat messages"), its buttons' release events, help strings and hot keys (the pause menu's; the lobby's load
/// screen hangs its own on form 4's), its multi-line edit boxes' bar values (the campaign editor's description), and
/// the folder its file lists were filled from (the load and save screens'). It lives and dies with the screen's entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Model {
    edits: BTreeMap<u32, Vec<u8>>,
    edit_tops: BTreeMap<u32, u32>,
    lists: BTreeMap<u32, ListModel>,
    labels: BTreeMap<u32, Vec<u8>>,
    label_start_lines: BTreeMap<u32, u32>,
    selection_events: BTreeMap<u32, u32>,
    combos: BTreeMap<u32, ListModel>,
    shown: BTreeMap<u32, bool>,
    /// the text labels centred (`SetAlignment(kTextAlignCenter)`; the others left aligned)
    centered: BTreeSet<u32>,
    /// the events its open hung on its controls' triggers (`SetTriggerEvent(trigger, event)`: the pause menu's
    /// buttons, which depend on the game; the chat input's radios; diplomacy's buttons and check boxes)
    triggers: BTreeMap<(u32, Trigger), u32>,
    /// its controls' help strings set by its open (`SetStringTableID`)
    string_ids: BTreeMap<u32, u32>,
    /// its form's hot keys (`AddHotKey(key, modifier, ..)`: a key with its modifier key, or none, and the event its
    /// press fires)
    hot_keys: Vec<HotKey>,
    /// its check boxes' checks (`SetChecked`: diplomacy's allied and custom chat boxes)
    checks: BTreeMap<u32, bool>,
    /// the pending tributes, by tribute button (diplomacy's: what the original kept in the buttons' texts)
    tributes: BTreeMap<u32, i32>,
    /// the control whose trigger fired the event that runs (`EEScreenEvent`'s entity: the tribute button clicked)
    entity: Option<u32>,
    /// its radio button checked (`UIRadioButton::Check`; one group per form: the chat input's recipients)
    radio: Option<u32>,
    /// The observer flag captured when opening chat, for the fixture polling outside the simulation lock.
    pub(super) chat_observer: Option<bool>,
    /// Form 22's numeric labels, set only for sounds the selected unit has.
    pub(crate) sound_values: crate::screens::debug_sound::Values,
    backgrounds: BTreeMap<u32, bool>,
    groups: BTreeMap<u32, bool>,
    tab_stop: Option<u32>,
    backdrop: Option<Backdrop>,
    files: BTreeMap<u32, FileSource>,
    bars: BTreeMap<u32, Bar>,
}

/// A status bar (`UIStatusBar`): its value and the colour set on it (none: its table row's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Bar {
    pub(crate) value: i32,
    pub(crate) colour: Option<[u8; 3]>,
}

/// Where a file list's lines came from (`UIFileListBox`'s search path and valid extension): the folder, in the game's
/// form, and the extension its files have and its lines lack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileSource {
    pub(crate) directory: Vec<u8>,
    pub(crate) extension: Vec<u8>,
}

/// A form's map backdrop (the toolkit's background -2, `EEUIBMapBackground`): its file and the picture decoded from
/// it (none when it did not decode).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Backdrop {
    file: Vec<u8>,
    picture: Option<super::theme::MapBackdrop>,
}

/// A model's list boxes as the fixture reports them: each control, its selection (when it has lines and one) and
/// its lines.
pub(crate) type ListView = Vec<(u32, Option<u32>, Vec<Vec<u8>>)>;

/// A form's hot key: a key (a DirectInput scan code), its modifier key ([`HotKey::NO_MODIFIER`]: none), and the
/// event its press fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HotKey {
    pub(crate) key: u32,
    pub(crate) modifier: u32,
    pub(crate) event: u32,
}

impl HotKey {
    /// No modifier key (the toolkit's `kKeyNone`).
    pub(crate) const NO_MODIFIER: u32 = 0x7fff;
    /// The keys the screens' hot keys name (`DIK_*` scan codes): Escape, Tab, Return, and Shift as a modifier (`lle_enums.h`).
    pub(crate) const KEY_ESCAPE: u32 = 0x01;
    pub(crate) const KEY_TAB: u32 = 0x0f;
    pub(crate) const KEY_RETURN: u32 = 0x1c;
    pub(crate) const KEY_SHIFT: u32 = 0xe1;
}

/// A control's trigger an event hangs on (`lle/UIControl.h`'s `kButton*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Trigger {
    /// a check box or radio button checked, or unchecked
    Checked,
    Unchecked,
    /// a button's left or right button released over it
    ButtonUp,
    RightButtonUp,
    /// a list double-clicked (the lobby's load screen's file list)
    DoubleClick,
}

impl Trigger {
    /// The toolkit's trigger code (`kButtonChecked` 0x3e9, ...), if it is one of these.
    pub(crate) const fn of(trigger: u32) -> Option<Trigger> {
        match trigger {
            0x3e9 => Some(Trigger::Checked),
            0x3ea => Some(Trigger::Unchecked),
            0x3f0 => Some(Trigger::ButtonUp),
            0x3f6 => Some(Trigger::RightButtonUp),
            0x3ec => Some(Trigger::DoubleClick),
            _ => None,
        }
    }
}

/// A list box's lines and its selection (none until one is chosen, as the toolkit's `mHasSelection`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ListModel {
    lines: Vec<Vec<u8>>,
    selection: Option<u32>,
}

impl Model {
    /// Edit box `control`'s text (empty when it was never set, as a new edit box's).
    pub(crate) fn edit_text(&self, control: u32) -> Vec<u8> {
        self.edits.get(&control).cloned().unwrap_or_default()
    }

    /// Edit box `control`'s text set (`SetText`: the caret at the start, so a multi-line box's bar back at the top).
    pub(crate) fn set_edit_text(&mut self, control: u32, text: &[u8]) {
        self.edits.insert(control, text.to_vec());
        self.edit_tops.remove(&control);
    }

    /// Multi-line edit box `control`'s bar value: its first line shown (0 until scrolled).
    pub(crate) fn edit_top(&self, control: u32) -> u32 {
        self.edit_tops.get(&control).copied().unwrap_or(0)
    }

    pub(crate) fn set_edit_top(&mut self, control: u32, top: u32) {
        self.edit_tops.insert(control, top);
    }

    /// List `control`'s lines deleted (`DeleteAllEntries`: the selection with them).
    pub(crate) fn list_clear(&mut self, control: u32) {
        self.lists.insert(control, ListModel::default());
    }

    pub(crate) fn list_append(&mut self, control: u32, line: &[u8]) {
        self.lists.entry(control).or_default().lines.push(line.to_vec());
    }

    pub(crate) fn list_count(&self, control: u32) -> u32 {
        self.lists.get(&control).map_or(0, |l| l.lines.len() as u32)
    }

    /// Line `line` of list `control` (empty past its end).
    pub(crate) fn list_line(&self, control: u32, line: u32) -> Vec<u8> {
        self.lists.get(&control).and_then(|l| l.lines.get(line as usize)).cloned().unwrap_or_default()
    }

    /// The selection (`GetCurrentSelection`; 0 before one).
    pub(crate) fn list_selection(&self, control: u32) -> u32 {
        self.lists.get(&control).and_then(|l| l.selection).unwrap_or(0)
    }

    /// `ChangeSelectionIndex(line, fire, ..)`: the line (the last one past the end) selected; the event hung on the
    /// list's selection change when it changed and `fire` (the caller queues it, as the trigger queued its event).
    pub(crate) fn list_select(&mut self, control: u32, line: u32, fire: bool) -> Option<u32> {
        let list = self.lists.entry(control).or_default();
        let count = list.lines.len() as u32;
        let line = if count > 0 && line >= count { count - 1 } else { line };
        if list.selection == Some(line) {
            return None;
        }
        list.selection = Some(line);
        fire.then(|| self.selection_events.get(&control).copied()).flatten()
    }

    /// A text label's lines replaced by `text` (`DeleteArray`, then `AppendText`).
    pub(crate) fn set_label(&mut self, control: u32, text: &[u8]) {
        self.labels.insert(control, text.to_vec());
    }

    pub(crate) fn label(&self, control: u32) -> Vec<u8> {
        self.labels.get(&control).cloned().unwrap_or_default()
    }

    /// A file list filled (`CreateEntries` over `source`): its lines, its source; its selection gone with its old
    /// lines.
    pub(crate) fn fill_files(&mut self, control: u32, lines: Vec<Vec<u8>>, source: FileSource) {
        self.lists.insert(control, ListModel { lines, selection: None });
        self.files.insert(control, source);
    }

    /// The first line of list `control` equal to `line` (`FindString`).
    pub(crate) fn list_find(&self, control: u32, line: &[u8]) -> Option<u32> {
        self.lists.get(&control)?.lines.iter().position(|l| l == line).map(|i| i as u32)
    }

    /// Line `line` of list `control` deleted (`UIListBox::DeleteLine`, `DeletedLine`): a selection after it, or on the
    /// line past the new end, moves up one.
    pub(crate) fn list_delete(&mut self, control: u32, line: u32) {
        let Some(list) = self.lists.get_mut(&control) else { return };
        if line as usize >= list.lines.len() {
            return;
        }
        list.lines.remove(line as usize);
        let count = list.lines.len() as u32;
        if let Some(selection) = list.selection.as_mut() {
            if *selection > line || count > 0 && *selection == count {
                *selection -= 1;
            }
        }
    }

    /// Status bar `control`'s `SetCurrentRangeValue(value)`.
    pub(crate) fn set_bar_value(&mut self, control: u32, value: i32) {
        self.bars.entry(control).or_default().value = value;
    }

    /// Status bar `control`'s `SetStatusBarColor(colour)`.
    pub(crate) fn set_bar_colour(&mut self, control: u32, colour: [f32; 3]) {
        let rgb = colour.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        self.bars.entry(control).or_default().colour = Some(rgb);
    }

    /// Status bar `control` (at 0, its row's colour, until set).
    pub(crate) fn bar(&self, control: u32) -> Bar {
        self.bars.get(&control).copied().unwrap_or_default()
    }

    /// `AppendText(text)` on text label `control`: its lines grow by the text's.
    pub(crate) fn label_append(&mut self, control: u32, text: &[u8]) {
        self.labels.entry(control).or_default().extend_from_slice(text);
    }

    /// `SetAlignment` of text label `control`: centred or left aligned.
    pub(crate) fn set_label_centered(&mut self, control: u32, centered: bool) {
        if centered {
            self.centered.insert(control);
        } else {
            self.centered.remove(&control);
        }
    }

    /// Whether text label `control` is centred.
    pub(crate) fn label_centered(&self, control: u32) -> bool {
        self.centered.contains(&control)
    }

    /// The selection when the list has one (`GetCurrentSelection` succeeded).
    pub(crate) fn list_selection_checked(&self, control: u32) -> Option<u32> {
        self.lists.get(&control).and_then(|l| l.selection)
    }

    /// Each list box's control, selection (when it has lines and one) and lines, by control (the fixture's view).
    pub(crate) fn list_view(&self) -> ListView {
        let selected = |l: &ListModel| l.selection.filter(|_| !l.lines.is_empty());
        self.lists.iter().map(|(&control, l)| (control, selected(l), l.lines.clone())).collect()
    }

    /// `ClearSelection`: the list has no selection.
    pub(crate) fn list_clear_selection(&mut self, control: u32) {
        if let Some(list) = self.lists.get_mut(&control) {
            list.selection = None;
        }
    }

    /// Whether control `control` is one of the screen's list boxes.
    pub(crate) fn has_list(&self, control: u32) -> bool {
        self.lists.contains_key(&control)
    }

    /// File names and the selected row for a single snapshot, without packing row numbers into a form op.
    pub(crate) fn file_list(&self, control: u32) -> (Vec<String>, Option<usize>) {
        let Some(list) = self.lists.get(&control) else { return Default::default() };
        let files = list.lines.iter().map(|line| String::from_utf8_lossy(line).into_owned()).collect();
        let selected = list.selection.map(|row| row as usize).filter(|&row| row < list.lines.len());
        (files, selected)
    }

    /// Campaign and scenario lists default to their first row when the list has just been populated.
    pub(crate) fn campaign_list(&self, control: u32) -> (Vec<String>, Option<usize>) {
        let (rows, selected) = self.file_list(control);
        let selected = (!rows.is_empty()).then_some(selected.unwrap_or(0));
        (rows, selected)
    }

    /// The lines of list `control`.
    pub(crate) fn list_lines(&self, control: u32) -> Vec<Vec<u8>> {
        self.lists.get(&control).map(|l| l.lines.clone()).unwrap_or_default()
    }

    /// `SetTriggerEvent(kListSelectionChanged, event)` on list or combo box `control`.
    pub(crate) fn set_selection_event(&mut self, control: u32, event: u32) {
        self.selection_events.insert(control, event);
    }

    /// Combo box `control`'s lines deleted (`DeleteAllEntries`).
    pub(crate) fn combo_clear(&mut self, control: u32) {
        self.combos.insert(control, ListModel::default());
    }

    pub(crate) fn combo_append(&mut self, control: u32, line: &[u8]) {
        self.combos.entry(control).or_default().lines.push(line.to_vec());
    }

    /// `UIComboBox::SetCurrentSelection(line)`: a line past the end is ignored; another is selected and the event hung
    /// on the box's selection change fires (`ChangeSelection`), whether or not the line changed.
    pub(crate) fn combo_select(&mut self, control: u32, line: u32) -> Option<u32> {
        let combo = self.combos.entry(control).or_default();
        if line as usize >= combo.lines.len() {
            return None;
        }
        combo.selection = Some(line);
        self.selection_events.get(&control).copied()
    }

    /// The combo box's selection (`GetCurrentSelection`; 0 before one).
    pub(crate) fn combo_selection(&self, control: u32) -> u32 {
        self.combos.get(&control).and_then(|c| c.selection).unwrap_or(0)
    }

    /// The combo box's selection when it has one.
    pub(crate) fn combo_selection_checked(&self, control: u32) -> Option<u32> {
        self.combos.get(&control).and_then(|c| c.selection)
    }

    /// The combo box's lines.
    pub(crate) fn combo_lines(&self, control: u32) -> Vec<Vec<u8>> {
        self.combos.get(&control).map(|c| c.lines.clone()).unwrap_or_default()
    }

    /// `InsertLine(line, index)` into combo box `control`'s list (at its end past the end).
    pub(crate) fn combo_insert(&mut self, control: u32, line: &[u8], index: u32) {
        let combo = self.combos.entry(control).or_default();
        let at = (index as usize).min(combo.lines.len());
        combo.lines.insert(at, line.to_vec());
    }

    /// Combo box `control`'s lines replaced by `lines` (`CreateEntries`: its list refilled, no selection).
    pub(crate) fn combo_fill(&mut self, control: u32, lines: Vec<Vec<u8>>) {
        self.combos.insert(control, ListModel { lines, selection: None });
    }

    /// `SetDisplayMode(mode)` on control `control` (1: shown).
    pub(crate) fn set_display_mode(&mut self, control: u32, mode: u32) {
        self.shown.insert(control, mode == 1);
    }

    /// Whether control `control` was shown or hidden (`None`: never set, as its form row designed it).
    pub(crate) fn shown(&self, control: u32) -> Option<bool> {
        self.shown.get(&control).copied()
    }

    /// `SetTriggerEvent(trigger, event)` on control `control`.
    pub(crate) fn set_trigger(&mut self, control: u32, trigger: Trigger, event: u32) {
        self.triggers.insert((control, trigger), event);
    }

    /// The event hung on control `control`'s `trigger`, if any.
    pub(crate) fn trigger(&self, control: u32, trigger: Trigger) -> Option<u32> {
        self.triggers.get(&(control, trigger)).copied()
    }

    /// The first button whose release fires `event`.
    pub(crate) fn control_of_trigger(&self, event: u32) -> Option<u32> {
        self.triggers.iter().find(|&(&(_, t), &e)| t == Trigger::ButtonUp && e == event).map(|(&(c, _), _)| c)
    }

    /// `SetStringTableID(id)` on control `control` (its help string).
    pub(crate) fn set_string_id(&mut self, control: u32, id: u32) {
        self.string_ids.insert(control, id);
    }

    /// Control `control`'s help string id, when its open set one.
    pub(crate) fn string_id(&self, control: u32) -> Option<u32> {
        self.string_ids.get(&control).copied()
    }

    /// `UIRadioButton::Check` on radio button `control`: the checked one unchecked, this one checked -> the event hung
    /// on its check (`kButtonChecked`: its trigger), when it was not checked already.
    pub(crate) fn check_radio(&mut self, control: u32) -> Option<u32> {
        if self.radio == Some(control) {
            return None;
        }
        self.radio = Some(control);
        self.trigger(control, Trigger::Checked)
    }

    /// Whether radio button `control` is checked.
    pub(crate) fn radio_checked(&self, control: u32) -> bool {
        self.radio == Some(control)
    }

    /// `UICheckBox::SetChecked(checked)` on check box `control` -> the event hung on its check or uncheck.
    pub(crate) fn set_checked(&mut self, control: u32, checked: bool) -> Option<u32> {
        self.checks.insert(control, checked);
        self.trigger(control, if checked { Trigger::Checked } else { Trigger::Unchecked })
    }

    /// Whether check box `control` is checked.
    pub(crate) fn checked(&self, control: u32) -> bool {
        self.checks.get(&control).copied().unwrap_or(false)
    }

    /// Tribute button `control`'s pending tribute set.
    pub(crate) fn set_tribute(&mut self, control: u32, amount: i32) {
        self.tributes.insert(control, amount);
    }

    /// Tribute button `control`'s pending tribute (0 before one).
    pub(crate) fn tribute(&self, control: u32) -> i32 {
        self.tributes.get(&control).copied().unwrap_or(0)
    }

    /// The control whose trigger fires the next event (the clicked tribute button).
    pub(crate) fn set_entity(&mut self, control: u32) {
        self.entity = Some(control);
    }

    /// The control whose trigger fired the running event (0 when none: a form's own event).
    pub(crate) fn entity(&self) -> u32 {
        self.entity.unwrap_or(0)
    }

    /// `RemoveAllHotKeys`.
    pub(crate) fn clear_hot_keys(&mut self) {
        self.hot_keys.clear();
    }

    /// `AddHotKey(key, modifier, ..)`: its event fires on the key's press.
    pub(crate) fn add_hot_key(&mut self, hot_key: HotKey) {
        self.hot_keys.push(hot_key);
    }

    /// The event of the first hot key on `key` with `modifier` (DirectInput scan codes; [`HotKey::NO_MODIFIER`]), if
    /// any.
    pub(crate) fn hot_key(&self, key: u32, modifier: u32) -> Option<u32> {
        self.hot_keys.iter().find(|h| h.key == key && h.modifier == modifier).map(|h| h.event)
    }

    /// A new map backdrop of `file`, with its decoded picture.
    pub(crate) fn set_backdrop(&mut self, file: &[u8], picture: Option<super::theme::MapBackdrop>) {
        self.backdrop = Some(Backdrop { file: file.to_vec(), picture });
    }

    /// The map backdrop's file (`None`: there is no backdrop): the intro keeps a backdrop of the same file.
    pub(crate) fn backdrop_file(&self) -> Option<&[u8]> {
        self.backdrop.as_ref().map(|b| b.file.as_slice())
    }

    /// The map backdrop removed (`RemoveBackground(GetBackgroundByID(-2))`).
    pub(crate) fn remove_backdrop(&mut self) {
        self.backdrop = None;
    }

    /// The map backdrop's picture, when there is one that decoded.
    pub(crate) fn backdrop(&self) -> Option<super::theme::MapBackdrop> {
        self.backdrop.as_ref().and_then(|b| b.picture.clone())
    }

    /// A text label's lines deleted (`DeleteArray`).
    pub(crate) fn label_clear(&mut self, control: u32) {
        self.labels.remove(&control);
        self.label_start_lines.remove(&control);
    }

    /// A text label's line count (`GetLineCount`): its text's lines (the toolkit counted them as wrapped to the
    /// label's width; the iced screen wraps and scrolls its own).
    pub(crate) fn label_line_count(&self, control: u32) -> u32 {
        self.labels.get(&control).filter(|t| !t.is_empty()).map_or(0, |t| t.split(|&b| b == b'\n').count() as u32)
    }

    /// `SetStartingDisplayLine(line)`.
    pub(crate) fn set_label_start_line(&mut self, control: u32, line: u32) {
        self.label_start_lines.insert(control, line);
    }

    #[cfg(test)]
    pub(crate) fn label_start_line(&self, control: u32) -> u32 {
        self.label_start_lines.get(&control).copied().unwrap_or(0)
    }

    /// Background `id`'s `SetVisibility(visible)`.
    pub(crate) fn set_background_visible(&mut self, id: u32, visible: bool) {
        self.backgrounds.insert(id, visible);
    }

    /// Whether background `id` was shown or hidden (`None`: never set, as its form row designed it).
    #[cfg(test)]
    pub(crate) fn background_visible(&self, id: u32) -> Option<bool> {
        self.backgrounds.get(&id).copied()
    }

    /// Entity group `group`'s `Enable` / `Disable`.
    pub(crate) fn set_group_enabled(&mut self, group: u32, enabled: bool) {
        self.groups.insert(group, enabled);
    }

    #[cfg(test)]
    pub(crate) fn group_enabled(&self, group: u32) -> Option<bool> {
        self.groups.get(&group).copied()
    }

    /// The form's `SetTabStop(stop)`.
    pub(crate) fn set_tab_stop(&mut self, stop: u32) {
        self.tab_stop = Some(stop);
    }

    #[cfg(test)]
    pub(crate) fn tab_stop(&self) -> Option<u32> {
        self.tab_stop
    }
}

/// `SwitchToForm` or `OpenForm` of a model-backed screen, which has no form for the UI thread's message to carry: the
/// request waits on the screen stack's queue ([`crate::iced_ui::request_screen`]) and the UI thread's message
/// (`EE_SCREENS_UI_MSG_SCREEN_REQUEST`) takes it, in order.
pub(crate) enum ScreenRequest {
    /// Display carries the callbacks and the complete state of this single prompt.
    Modal(Box<Modal>),
    /// pushed over the top screen (`SwitchToForm`: the UI thread's 0x414)
    SwitchTo(ScreenId),
    /// swapped in for the top screen (`OpenForm`: the UI thread's 0x40d)
    Open(ScreenId),
}

impl ScreenRequest {
    /// The screen's form id (the screens' push and swap name it so).
    pub(crate) fn form(&self) -> Option<u32> {
        match self {
            ScreenRequest::Modal(_) => Some(FORM_MODAL_DIALOG),
            ScreenRequest::SwitchTo(s) | ScreenRequest::Open(s) => s.toolkit_form(),
        }
    }
}

/// The subject of one delete question. The same form can be pushed twice, and the list can be
/// re-sorted or selected again before the UI thread receives the answer.
#[derive(Debug)]
pub(crate) struct DeleteFile {
    instance: Weak<()>,
    control: u32,
    source: FileSource,
    name: Vec<u8>,
}

impl DeleteFile {
    pub(crate) fn path(&self) -> Vec<u8> {
        [&self.source.directory[..], &self.name, &self.source.extension].concat()
    }
}

/// The model-backed screens up or covered, in push order, and the open events set on their forms.
#[derive(Default)]
pub(crate) struct Nav {
    entries: Vec<NavEntry>,
    /// the events set to run when a model-backed form opens (`SetEvent(kFormOpen, ..)` by its opener: the lobby's on
    /// the load screen), by form id; kept across its pushes, as the form kept its event
    open_events: BTreeMap<u32, u32>,
}

/// The model-backed screen of toolkit form id `form`: its form is never created, and pushing it pushes the screen
/// here.
pub(crate) const fn model_backed(form: u32) -> Option<ScreenId> {
    match form {
        FORM_MODAL_DIALOG => Some(ScreenId::ModalDialog),
        FORM_MAIN_MENU => Some(ScreenId::MainMenu),
        FORM_GAME_TOOLS => Some(ScreenId::GameTools),
        FORM_SINGLE_PLAYER => Some(ScreenId::SinglePlayer),
        FORM_CAMPAIGN => Some(ScreenId::Campaign),
        FORM_CUSTOM_CAMPAIGN => Some(ScreenId::CustomCampaign),
        FORM_CAMPAIGN_SCENARIO => Some(ScreenId::CampaignScenario),
        FORM_SCENARIO_INTRO => Some(ScreenId::ScenarioIntro),
        FORM_CIV_CHOICE => Some(ScreenId::CivChoice),
        FORM_RANDOM_MAP => Some(ScreenId::RandomMap),
        FORM_SETTINGS => Some(ScreenId::Settings),
        FORM_CHAT_LOG => Some(ScreenId::ChatLog),
        FORM_CHAT_INPUT => Some(ScreenId::ChatInput),
        super::FORM_DEBUG_SOUND => Some(ScreenId::DebugSound),
        FORM_DIPLOMACY => Some(ScreenId::Diplomacy),
        FORM_POST_GAME => Some(ScreenId::PostGame),
        FORM_PAUSE_MENU => Some(ScreenId::PauseMenu),
        FORM_CIV_BUILDER => Some(ScreenId::CivBuilder),
        FORM_CIV_NAME => Some(ScreenId::CivName),
        FORM_CIV_SAVE => Some(ScreenId::CivSave),
        FORM_CIV_LOAD => Some(ScreenId::CivLoad),
        FORM_CAMPAIGN_EDITOR => Some(ScreenId::CampaignEditor),
        FORM_SP_LOAD => Some(ScreenId::LoadSave),
        FORM_IN_GAME_LOAD => Some(ScreenId::InGameLoad),
        FORM_SCENARIO_LOAD => Some(ScreenId::ScenarioPicker),
        FORM_SAVE_GAME => Some(ScreenId::SaveGame),
        FORM_SPLASH => Some(ScreenId::Splash),
        _ => None,
    }
}

/// What a control's event depends on in the game when it is pressed (the load and save screens' factory made their
/// Load and Save events for the scenario editor's or the game's files).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct GameState {
    /// the game screen is up (`gGameScreenActive`)
    pub(crate) screen_active: bool,
    /// the scenario editor runs (the manager's `mInScenarioEditor`)
    pub(crate) in_editor: bool,
}

/// The screen event of a model-backed screen's toolkit control `control` (its form's control index: the fixture's
/// `click`, EE-SIM's), if the control has one, in the game's state `game`.
pub(crate) fn control_event(screen: ScreenId, control: u32, game: GameState) -> Option<u32> {
    use super::file_picker::FilePickerKind;
    match screen {
        ScreenId::MainMenu => super::main_menu::control_event(control),
        ScreenId::GameTools => super::game_tools::control_event(control),
        ScreenId::SinglePlayer => super::single_player::control_event(control),
        ScreenId::Campaign => super::campaign::control_event(control),
        ScreenId::CustomCampaign => super::custom_campaign::control_event(control),
        ScreenId::CampaignScenario => super::campaign_scenario::control_event(control),
        ScreenId::PostGame => super::post_game::control_event(control),
        ScreenId::ChatLog => super::chat_log::control_event(control),
        ScreenId::DebugSound => super::debug_sound::control_event(control),
        ScreenId::ScenarioIntro => super::scenario_intro::control_event(control),
        ScreenId::CampaignEditor => super::campaign_editor::control_event(control),
        ScreenId::LoadSave => FilePickerKind::LoadGame.control_event(control, game),
        ScreenId::InGameLoad => FilePickerKind::InGameLoad.control_event(control, game),
        ScreenId::ScenarioPicker => FilePickerKind::Scenario.control_event(control, game),
        ScreenId::SaveGame => super::save_game::control_event(control, game),
        _ => None,
    }
}

/// The first toolkit control of a model-backed screen whose event is `event` (the fixture's `clickevent`, EE-SIM's
/// control search), as `event_of` names a control's event.
pub(crate) fn event_control(event: u32, event_of: impl Fn(u32) -> Option<u32>) -> Option<u32> {
    (0..MAX_CONTROLS).find(|&c| event_of(c) == Some(event))
}

/// More controls than a model-backed screen's form had.
const MAX_CONTROLS: u32 = 64;

/// Whether toolkit form `form`, stacked over a model-backed screen, covers it (the toolkit's full-screen forms); the
/// modal dialog's box and the dialog forms (`dbuiforms.csv` rows whose offsets lie inside the screen: the civilization
/// builder's dialogs 15..17, chat 18, the debug sound screen 22, diplomacy 27, the in-game options 28, the chat log
/// 29, the custom campaign 34, the account and server forms 36..38, the test form 2) do not: the screen stays drawn
/// under them, as the toolkit kept a form under them visible.
pub(crate) const fn covers(form: u32) -> bool {
    !matches!(form, FORM_MODAL_DIALOG | 2 | 15..=18 | 22 | 27..=29 | 34 | 36..=38)
}

impl Nav {
    /// Forgets the screens whose forms under them are no longer the bottom of `toolkit` (the toolkit's stacked form
    /// ids, bottom first): a form under them closed, and they closed with it.
    pub(crate) fn prune(&mut self, toolkit: &[u32]) {
        self.entries.retain(|e| toolkit.starts_with(&e.under));
    }

    /// `screen` pushed over the toolkit's stack `toolkit` (and over the screens up on it).
    pub(crate) fn push(&mut self, screen: ScreenId, toolkit: &[u32]) {
        self.push_entry(screen, toolkit, None);
    }

    pub(super) fn push_entry(&mut self, screen: ScreenId, toolkit: &[u32], modal: Option<Box<Modal>>) {
        self.prune(toolkit);
        self.entries.push(NavEntry {
            instance: Arc::new(()),
            resume_lobby: false,
            modal,
            screen,
            under: toolkit.to_vec(),
            model: Model::default(),
        });
    }

    /// Keep the pending return on this particular summary. A dialog covering it
    /// must not release the lobby, and pruning it must not affect a future match.
    pub(super) fn defer_lobby_return(&mut self, toolkit: &[u32]) -> bool {
        let Some(summary) =
            self.entries.iter_mut().rev().find(|e| e.screen == ScreenId::PostGame && e.under == toolkit)
        else {
            return false;
        };
        summary.resume_lobby = true;
        true
    }

    /// The screens up over `toolkit`, bottom first (none while a toolkit form covers them).
    pub(crate) fn up(&self, toolkit: &[u32]) -> Vec<ScreenId> {
        self.entries.iter().filter(|e| e.under == toolkit).map(|e| e.screen).collect()
    }

    /// The screens drawn with `toolkit` stacked, bottom first, each with its depth (how many of the toolkit's forms
    /// lie under it): of those up and those under forms that do not cover them ([`covers`]), the last one pushed and,
    /// while that one is a dialog that does not cover the screen either (the custom campaign dialog), the ones under
    /// it down to the first that does (the campaign screen under the dialog; the main menu under the game tools is not).
    pub(crate) fn drawn(&self, toolkit: &[u32]) -> Vec<(ScreenId, usize)> {
        let mut drawn = Vec::new();
        let live = self
            .entries
            .iter()
            .rev()
            .filter(|e| toolkit.starts_with(&e.under) && toolkit[e.under.len()..].iter().all(|&f| !covers(f)));
        // Only the foremost screen in each graphics layer supplies its snapshot. In
        // particular, a builder dialog includes its own builder background. Publishing
        // both lets the renderer take the bare builder snapshot between the two writes.
        let mut visible = super::ScreenSet::default();
        for e in live {
            if !visible.contains(e.screen) {
                visible.insert(e.screen);
                drawn.push((e.screen, e.under.len()));
            }
            // A full-screen entry still covers lower layers even when its dialog
            // already supplied the snapshot for this layer.
            if e.screen.toolkit_form().is_none_or(covers) {
                break;
            }
        }
        drawn.reverse();
        drawn
    }

    /// The model of the screen pushed last (whose logic runs: the top screen's, or its open's at its push).
    pub(crate) fn model_mut(&mut self) -> Option<&mut Model> {
        self.entries.last_mut().map(|e| &mut e.model)
    }

    /// The open event set on form `form` (0: none).
    pub(crate) fn set_open_event(&mut self, form: u32, event: u32) {
        if event == 0 {
            self.open_events.remove(&form);
        } else {
            self.open_events.insert(form, event);
        }
    }

    /// The open event set on form `form`, if any.
    pub(crate) fn open_event(&self, form: u32) -> Option<u32> {
        self.open_events.get(&form).copied()
    }

    /// The form id of the screen pushed last: the "event's form" of the logic that runs with no form (its open, its
    /// controls' events).
    pub(crate) fn last_form(&self) -> Option<u32> {
        self.entries.last().and_then(|e| e.screen.toolkit_form())
    }

    /// Capture only the named list of the screen whose event is asking the question.
    pub(crate) fn delete_question(&self, form: u32, control: u32) -> Option<DeleteFile> {
        let entry = self.entries.iter().rev().find(|e| e.screen.toolkit_form() == Some(form))?;
        let model = &entry.model;
        let source = model.files.get(&control)?.clone();
        let line = model.list_selection_checked(control)?;
        let name = model.lists.get(&control)?.lines.get(line as usize)?.clone();
        Some(DeleteFile { instance: Arc::downgrade(&entry.instance), control, source, name })
    }

    /// Check the original list before touching disk. Find the row again after a successful deletion.
    pub(crate) fn delete_row(&mut self, target: &DeleteFile) -> Option<(&mut Model, u32)> {
        let instance = target.instance.upgrade()?;
        let model = &mut self.entries.iter_mut().find(|e| Arc::ptr_eq(&e.instance, &instance))?.model;
        if model.files.get(&target.control) != Some(&target.source) {
            return None;
        }
        let line = model.list_find(target.control, &target.name)?;
        Some((model, line))
    }

    pub(crate) fn file_deleted(&mut self, target: DeleteFile) {
        if let Some((model, line)) = self.delete_row(&target) {
            model.list_delete(target.control, line);
        }
    }

    /// The model of the screen of form `form` pushed last (the logic names its form's controls by the form's id).
    pub(crate) fn model_of(&mut self, form: u32) -> Option<&mut Model> {
        self.entries.iter_mut().rev().find(|e| e.screen.toolkit_form() == Some(form)).map(|e| &mut e.model)
    }

    /// The top screen of all, when it is a model-backed one.
    pub(crate) fn top(&self, toolkit: &[u32]) -> Option<ScreenId> {
        self.up(toolkit).last().copied()
    }

    /// A pop: the top screen of all closes when it is a model-backed one (its screen); else `None`, and the toolkit
    /// pops its own top form.
    #[cfg(test)]
    pub(crate) fn pop(&mut self, toolkit: &[u32]) -> Option<ScreenId> {
        self.pop_entry(toolkit).map(|e| e.screen)
    }

    pub(super) fn pop_entry(&mut self, toolkit: &[u32]) -> Option<NavEntry> {
        self.prune(toolkit);
        let at = self.entries.iter().rposition(|e| e.under == toolkit)?;
        Some(self.entries.remove(at))
    }

    pub(super) fn modal(&self) -> Option<&Modal> {
        self.entries.iter().rev().find_map(|entry| entry.modal.as_deref())
    }

    /// An action can only be answered by the topmost box, never a covered one.
    pub(super) fn modal_action(&mut self, toolkit: &[u32], action: super::modal_dialog::Action) -> bool {
        self.entries
            .last_mut()
            .filter(|e| e.under == toolkit)
            .and_then(|entry| entry.modal.as_deref_mut())
            .is_some_and(|model| model.apply(action))
    }

    /// The whole stack as form ids, bottom first: the toolkit's forms with each model-backed screen's form id at the
    /// depth it was pushed (the fixture's `stack` line, as the toolkit's stack read when the screen was a form).
    pub(crate) fn merged(&self, toolkit: &[u32]) -> Vec<u32> {
        let live: Vec<&NavEntry> = self.entries.iter().filter(|e| toolkit.starts_with(&e.under)).collect();
        let mut out = Vec::with_capacity(toolkit.len() + live.len());
        for depth in 0..=toolkit.len() {
            out.extend(live.iter().filter(|e| e.under.len() == depth).filter_map(|e| e.screen.toolkit_form()));
            if let Some(&id) = toolkit.get(depth) {
                out.push(id);
            }
        }
        out
    }
}

/// The screens to draw, bottom first: the toolkit's iced screens (`toolkit`: each with its form and its index in the
/// toolkit's stack) with the model-backed screens drawn (`drawn`, with their depths: [`Nav::drawn`]) at their places,
/// each under the toolkit's forms stacked over it (`none`: the form of a model-backed screen, which has none).
pub(crate) fn merge<T: Copy>(
    toolkit: &[(ScreenId, T, usize)],
    drawn: &[(ScreenId, usize)],
    none: T,
) -> Vec<(ScreenId, T)> {
    let mut out = Vec::with_capacity(toolkit.len() + drawn.len());
    let mut pending = drawn.iter().peekable();
    for &(screen, form, index) in toolkit {
        while let Some(&&(nav, _)) = pending.peek().filter(|(_, depth)| *depth <= index) {
            out.push((nav, none));
            pending.next();
        }
        out.push((screen, form));
    }
    out.extend(pending.map(|&(nav, _)| (nav, none)));
    out
}

#[cfg(test)]
#[path = "nav_tests.rs"]
mod tests;
