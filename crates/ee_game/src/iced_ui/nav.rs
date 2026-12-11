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
//! The stack keeps no toolkit pointer: only form ids. It is the mailbox's, written by the UI thread (the screen
//! events' push and pop, [`crate::iced_ui::nav_push`]) and read by its pump and the fixture's poll.

use std::collections::BTreeMap;

use super::{
    ScreenId, FORM_CAMPAIGN, FORM_CAMPAIGN_SCENARIO, FORM_CIV_BUILDER, FORM_CIV_CHOICE, FORM_CIV_LOAD, FORM_CIV_NAME,
    FORM_CIV_SAVE, FORM_CUSTOM_CAMPAIGN, FORM_GAME_TOOLS, FORM_MAIN_MENU, FORM_MODAL_DIALOG, FORM_RANDOM_MAP,
    FORM_SINGLE_PLAYER,
};

/// One model-backed screen on the stack: the screen, the toolkit's form ids under it when it was pushed, and its
/// model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NavEntry {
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
/// map). It lives and dies with the screen's entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Model {
    edits: BTreeMap<u32, Vec<u8>>,
    lists: BTreeMap<u32, ListModel>,
    labels: BTreeMap<u32, Vec<u8>>,
    selection_events: BTreeMap<u32, u32>,
    combos: BTreeMap<u32, ListModel>,
    shown: BTreeMap<u32, bool>,
    /// the map backdrop's picture (the toolkit's background -2, `EEUIBMapBackground`; none: no backdrop, or one whose
    /// picture did not decode)
    backdrop: Option<super::theme::MapBackdrop>,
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

    pub(crate) fn set_edit_text(&mut self, control: u32, text: &[u8]) {
        self.edits.insert(control, text.to_vec());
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

    /// The selection when the list has one (`GetCurrentSelection` succeeded).
    pub(crate) fn list_selection_checked(&self, control: u32) -> Option<u32> {
        self.lists.get(&control).and_then(|l| l.selection)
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

    #[cfg(test)]
    pub(crate) fn combo_lines(&self, control: u32) -> Vec<Vec<u8>> {
        self.combos.get(&control).map(|c| c.lines.clone()).unwrap_or_default()
    }

    /// `SetDisplayMode(mode)` on control `control` (1: shown).
    pub(crate) fn set_display_mode(&mut self, control: u32, mode: u32) {
        self.shown.insert(control, mode == 1);
    }

    /// Whether control `control` was shown or hidden (`None`: never set, as its form row designed it).
    #[cfg(test)]
    pub(crate) fn shown(&self, control: u32) -> Option<bool> {
        self.shown.get(&control).copied()
    }

    /// A new map backdrop: its decoded picture.
    pub(crate) fn set_backdrop(&mut self, picture: Option<super::theme::MapBackdrop>) {
        self.backdrop = picture;
    }

    /// The map backdrop removed (`RemoveBackground(GetBackgroundByID(-2))`).
    pub(crate) fn remove_backdrop(&mut self) {
        self.backdrop = None;
    }

    /// The map backdrop's picture, when there is one that decoded.
    pub(crate) fn backdrop(&self) -> Option<super::theme::MapBackdrop> {
        self.backdrop.clone()
    }
}

/// `SwitchToForm` or `OpenForm` of a model-backed screen, which has no form for the UI thread's message to carry: the
/// request waits on the screen stack's queue ([`crate::iced_ui::request_screen`]) and the UI thread's message
/// (`EE_SCREENS_UI_MSG_SCREEN_REQUEST`) takes it, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScreenRequest {
    /// pushed over the top screen (`SwitchToForm`: the UI thread's 0x414)
    SwitchTo(ScreenId),
    /// swapped in for the top screen (`OpenForm`: the UI thread's 0x40d)
    Open(ScreenId),
}

impl ScreenRequest {
    /// The screen's form id (the screens' push and swap name it so).
    pub(crate) fn form(self) -> Option<u32> {
        match self {
            ScreenRequest::SwitchTo(s) | ScreenRequest::Open(s) => s.toolkit_form(),
        }
    }
}

/// The model-backed screens up or covered, in push order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Nav {
    entries: Vec<NavEntry>,
}

/// The model-backed screen of toolkit form id `form`: its form is never created, and pushing it pushes the screen
/// here.
pub(crate) const fn model_backed(form: u32) -> Option<ScreenId> {
    match form {
        FORM_MAIN_MENU => Some(ScreenId::MainMenu),
        FORM_GAME_TOOLS => Some(ScreenId::GameTools),
        FORM_SINGLE_PLAYER => Some(ScreenId::SinglePlayer),
        FORM_CAMPAIGN => Some(ScreenId::Campaign),
        FORM_CUSTOM_CAMPAIGN => Some(ScreenId::CustomCampaign),
        FORM_CAMPAIGN_SCENARIO => Some(ScreenId::CampaignScenario),
        FORM_CIV_CHOICE => Some(ScreenId::CivChoice),
        FORM_RANDOM_MAP => Some(ScreenId::RandomMap),
        FORM_CIV_BUILDER => Some(ScreenId::CivBuilder),
        FORM_CIV_NAME => Some(ScreenId::CivName),
        FORM_CIV_SAVE => Some(ScreenId::CivSave),
        FORM_CIV_LOAD => Some(ScreenId::CivLoad),
        _ => None,
    }
}

/// The screen event of a model-backed screen's toolkit control `control` (its form's control index: the fixture's
/// `click`, EE-SIM's), if the control has one.
pub(crate) fn control_event(screen: ScreenId, control: u32) -> Option<u32> {
    match screen {
        ScreenId::MainMenu => super::main_menu::control_event(control),
        ScreenId::GameTools => super::game_tools::control_event(control),
        ScreenId::SinglePlayer => super::single_player::control_event(control),
        ScreenId::Campaign => super::campaign::control_event(control),
        ScreenId::CustomCampaign => super::custom_campaign::control_event(control),
        ScreenId::CampaignScenario => super::campaign_scenario::control_event(control),
        _ => None,
    }
}

/// The first toolkit control of a model-backed screen whose event is `event` (the fixture's `clickevent`, EE-SIM's
/// control search).
pub(crate) fn event_control(screen: ScreenId, event: u32) -> Option<u32> {
    (0..MAX_CONTROLS).find(|&c| control_event(screen, c) == Some(event))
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
        self.prune(toolkit);
        self.entries.push(NavEntry { screen, under: toolkit.to_vec(), model: Model::default() });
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
        for e in live {
            drawn.push((e.screen, e.under.len()));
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
    pub(crate) fn pop(&mut self, toolkit: &[u32]) -> Option<ScreenId> {
        self.prune(toolkit);
        let at = self.entries.iter().rposition(|e| e.under == toolkit)?;
        Some(self.entries.remove(at).screen)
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
