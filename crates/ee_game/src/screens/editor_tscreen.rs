//! Scenario editor trigger pages. Iced owns the tabs, toolbar, entry list and text editors.
//! The shared model holds entry names, the current row and any changes awaiting a store.
//!
//! A host call can come back into the tab (a sub-screen's store or load refreshes it, the editor's events call its
//! members). Read the selected screen from the editor model and release the lock before calling the host.

use crate::screens::editor_form::SharedEditorModel;

// ---- the trigger tab's host ops (`ee_screenscpp_sets`)

/// The current sub-screen i0: its member i1 (`EE_SCREENS_SETS_SCREEN_*`; `MouseMove` at f0, f1).
pub const EE_SCREENS_SETS_OP_SCREEN: u32 = 404;
/// The current sub-screen i0's selection -> it; i1 -> whether it has one.
pub const EE_SCREENS_SETS_OP_SELECTION: u32 = 405;
/// The current sub-screen i0's selection set to i1 (unless negative), whether it has one to i2 (unless negative).
pub const EE_SCREENS_SETS_OP_SET_SELECTION: u32 = 406;
/// Leaving (i0 = 0) or entering (1) the tab: the hide-UI box, the game view, the camera flags, the mini map's view,
/// the manager redrawn and the current form's controls dirty (entering: the hide-UI event's views set, the box
/// checked, the tab's group 14 enabled by id).
pub const EE_SCREENS_SETS_OP_VIEW: u32 = 408;
/// The shell p0's panel background drawn where it overlaps the rectangle p1, unless the editor's UI is hidden.
/// -> the scenario's show debug ids flag.
pub const EE_SCREENS_SETS_OP_DEBUG_IDS: u32 = 410;
/// The UI manager redrawn.
pub const EE_SCREENS_SETS_OP_REDRAW: u32 = 415;
/// The writing-back flag (`gB4C3220`) set to i0.
pub const EE_SCREENS_SETS_OP_STORING: u32 = 416;
/// The sub-screens' members (`EESETSBaseObject`'s slots).
pub const EE_SCREENS_SETS_SCREEN_SORT: i32 = 0;
pub const EE_SCREENS_SETS_SCREEN_MOVE_DOWN: i32 = 1;
pub const EE_SCREENS_SETS_SCREEN_DELETE: i32 = 2;
pub const EE_SCREENS_SETS_SCREEN_DEACTIVATE: i32 = 3;
pub const EE_SCREENS_SETS_SCREEN_DUPLICATE: i32 = 4;
pub const EE_SCREENS_SETS_SCREEN_ACTIVATE: i32 = 5;
pub const EE_SCREENS_SETS_SCREEN_STORE: i32 = 6;
pub const EE_SCREENS_SETS_SCREEN_HIDE: i32 = 7;
pub const EE_SCREENS_SETS_SCREEN_LOAD: i32 = 8;
pub const EE_SCREENS_SETS_SCREEN_MOVE_UP: i32 = 9;
pub const EE_SCREENS_SETS_SCREEN_NEW: i32 = 10;
pub const EE_SCREENS_SETS_SCREEN_SHOW: i32 = 11;
pub const EE_SCREENS_SETS_SCREEN_UPDATE: i32 = 12;
pub const EE_SCREENS_SETS_SCREEN_UPDATE_KEYS: i32 = 13;
pub const EE_SCREENS_SETS_SCREEN_MOUSE_MOVE: i32 = 14;
pub const EE_SCREENS_SETS_SCREEN_REFRESH: i32 = 15;

/// First trigger tab button ID.
pub const EE_SCREENS_SETS_TAB_FIRST: u32 = 0x7d0;
/// Each sub-screen's control group (`kEntityGroup*`: the trigger 9, the condition 12, the effect 13, the object 10,
/// the area 11).
pub const EE_SCREENS_SETS_GROUPS: [i32; 5] = [9, 12, 13, 10, 11];

/// Language resource IDs (New, Duplicate, Delete, Name are consecutive).
pub const EE_SCREENS_SETS_IDS_NEW: u32 = 30304;
pub const EE_SCREENS_SETS_IDS_DESCRIPTION: u32 = 30376;

/// The trigger tab (`EESETriggerScreen`).
#[derive(Debug, Default)]
pub struct TriggerTab {
    form: usize,
    model: SharedEditorModel,
}

fn op<H: TriggerHost + ?Sized>(h: &mut H, op: u32, p: [usize; 3], ints: [i32; 4], floats: [f32; 4]) -> i32 {
    let (mut i, mut f) = (ints, floats);
    h.op(op, p, &mut i, &mut f)
}

/// The hour slider has 81 pixels of travel. Preserve the exact drag position between
/// steps even when consecutive pixels map to the same hour.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConditionHour {
    value: i32,
    offset: i32,
}

impl ConditionHour {
    pub fn value(self) -> i32 {
        self.value
    }

    pub fn set(&mut self, value: i32) {
        self.value = value.clamp(0, 23);
        self.offset = self.value * 81 / 23;
    }

    pub fn thumb(self) -> [i32; 4] {
        let left = 493 + self.offset;
        [left, 668, left + 19, 687]
    }

    pub fn drag(&mut self, x: i32) {
        self.offset = x.clamp(493, 574) - 493;
        self.value = self.offset * 23 / 81;
    }

    pub fn page(&mut self, x: i32, y: i32) {
        if (493..=592).contains(&x) && (668..=687).contains(&y) {
            self.set(self.value + if x < self.thumb()[0] { -1 } else { 1 });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerPlayer {
    Primary,
    Other,
}

/// The four named scenario references on the effects page. Several actions
/// switch the same picker between an area and an object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectTargets {
    pub choices: [EffectChoice; 4],
    pub pages: [u32; 4],
}

impl Default for EffectTargets {
    fn default() -> Self {
        Self { choices: Default::default(), pages: [0, 3, 3, 4] }
    }
}

/// The effect detail selectors display the first option until a line is selected.
/// Only an explicit selection is written to the scenario. Automatic effect names
/// use the original bytes even when the UI needs a lossy conversion.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct EffectChoice {
    pub lines: std::sync::Arc<[Vec<u8>]>,
    pub selected: Option<u32>,
    pub bounds: Option<[i32; 4]>,
}

impl EffectChoice {
    pub fn select(&mut self, line: u32) {
        if (line as usize) < self.lines.len() {
            self.selected = Some(line);
        }
    }
    pub fn text(&self) -> &[u8] {
        self.lines.get(self.selected.unwrap_or_default() as usize).map_or(&[], Vec::as_slice)
    }
}

/// Each effect player picker can offer different player groups, including in diplomacy.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectPlayer {
    pub count: u32,
    pub flags: u32,
    pub line: Option<u32>,
    pub origin: [i32; 2],
    pub visible: bool,
}

impl EffectPlayer {
    pub(crate) fn list(self) -> crate::screens::editor_players::PlayerList {
        crate::screens::editor_players::PlayerList { count: self.count, flags: self.flags }
    }

    pub fn rect(self) -> [f32; 4] {
        let [x, y] = self.origin.map(|v| v as f32);
        [x, y, x + 174.0, y + 19.0]
    }

    pub fn select(&mut self, line: u32) {
        if line < self.list().len() {
            self.line = Some(line);
        }
    }

    pub fn player(self) -> u32 {
        self.list().player_of(self.line.unwrap_or(u32::MAX))
    }

    pub fn set_player(&mut self, player: u32) {
        self.select(self.list().line_of(player));
    }
}

/// Conditions offer the same player groups for each of their two selectors.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConditionPlayers {
    /// The player list is empty until the condition screen is activated.
    pub count: Option<u32>,
    pub lines: [Option<u32>; 2],
}

impl ConditionPlayers {
    pub(crate) fn list(self) -> crate::screens::editor_players::PlayerList {
        crate::screens::editor_players::PlayerList {
            count: self.count.unwrap_or_default(),
            flags: if self.count.is_some() { 0xde } else { 0 },
        }
    }

    pub fn select(&mut self, index: usize, line: u32) {
        if line < self.list().len() {
            if let Some(slot) = self.lines.get_mut(index) {
                *slot = Some(line);
            }
        }
    }

    pub fn player(self, index: usize) -> u32 {
        self.list().player_of(self.lines[index].unwrap_or(u32::MAX))
    }

    pub fn set_player(&mut self, index: usize, player: u32) {
        self.select(index, self.list().line_of(player));
    }
}

/// A condition dropdown retains its options when hidden. The two player attributes share
/// the same list, with independent selections.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct ConditionChoice {
    pub lines: std::sync::Arc<[String]>,
    pub rect: [i32; 4],
    pub selected: Option<usize>,
    pub visible: bool,
}

impl ConditionChoice {
    pub(crate) fn new(lines: impl IntoIterator<Item = Vec<u8>>, rect: [i32; 4]) -> Self {
        Self {
            lines: lines.into_iter().map(|s| String::from_utf8_lossy(&s).into_owned()).collect(),
            rect,
            selected: None,
            visible: true,
        }
    }

    pub fn select(&mut self, index: usize) {
        if index < self.lines.len() {
            self.selected = Some(index);
        }
    }
}

/// Trigger references preserve the original name bytes used by generated condition names.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct ConditionTrigger {
    pub names: std::sync::Arc<[Vec<u8>]>,
    pub selected: Option<usize>,
}

impl ConditionTrigger {
    /// A selection outside the list leaves the previous selection intact.
    pub fn select(&mut self, index: usize) {
        if index < self.names.len() {
            self.selected = Some(index);
        }
    }

    pub fn name(&self) -> &[u8] {
        self.selected.and_then(|i| self.names.get(i)).map_or(&[], Vec::as_slice)
    }

    pub fn lines(&self) -> Vec<String> {
        self.names.iter().map(|line| String::from_utf8_lossy(line).into_owned()).collect()
    }
}

/// The media message and dialogue editors keep independent drafts. File names,
/// object names and change-text actions use the single-line field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectText {
    Message,
    Dialogue,
    Line,
}

impl EffectText {
    pub const ALL: [Self; 3] = [Self::Message, Self::Dialogue, Self::Line];

    pub fn id(self) -> u32 {
        match self {
            Self::Message => 0x97e,
            Self::Dialogue => 0x97f,
            Self::Line => 0x983,
        }
    }

    pub fn from_id(id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|field| field.id() == id)
    }

    pub fn edit(self, text: &str) -> &str {
        if self == Self::Line {
            let line = text.split(['\r', '\n']).next().unwrap_or_default();
            &line[..line.floor_char_boundary(255)]
        } else {
            text
        }
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct EffectField {
    pub text: std::sync::Arc<[u8]>,
    pub rect: [i32; 4],
    pub visible: bool,
}

pub(crate) mod military;
pub(crate) mod sliders;

/// The shared trigger entry editors. Keep source bytes intact when an unmodified entry is stored again.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct TriggerDraft {
    pub(crate) military: military::MilitaryGroup,
    pub effect_captions: [EffectCaption; 13],
    pub effect_radios: [EffectRadio; 6],
    pub effect_checks: [EffectCheck; 2],
    pub effect_amount: EffectAmount,
    pub effect_text: [EffectField; 3],
    pub(crate) effect_help: EffectHelp,
    pub(crate) effect_sliders: [sliders::EffectSlider; sliders::COUNT],
    pub(crate) effect_slider_start: Option<u32>,
    pub chat: std::sync::Arc<[u8]>,
    /// Action, three plain parameters and two parameters that also refresh the generated name.
    pub effect_choices: [EffectChoice; 6],
    pub effect_targets: EffectTargets,
    pub effect_players: [EffectPlayer; 2],
    pub condition_players: ConditionPlayers,
    pub choices: [ConditionChoice; 3],
    pub condition_trigger: ConditionTrigger,
    pub condition_captions: crate::screens::editor_conditions::ConditionCaptions,
    pub hour: ConditionHour,
    pub condition_checks: [bool; 3],
    pub compare_player_attribute: bool,
    pub condition_numbers: [std::sync::Arc<str>; 2],
    pub name: std::sync::Arc<[u8]>,
    pub description: std::sync::Arc<[u8]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RadioAction {
    #[default]
    None,
    Message,
    Place,
    Scenario,
    Camera,
}

/// Actions reuse the same captions. Hiding a caption keeps its text and alignment
/// because Store can still read the value after the action leaves the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectCaption {
    pub rect: [i32; 4],
    pub visible: bool,
    pub alignment: Option<i32>,
    pub text: std::sync::Arc<[u8]>,
}

impl Default for EffectCaption {
    fn default() -> Self {
        Self { rect: [0, 0, 149, 19], visible: false, alignment: None, text: Default::default() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectRadio {
    pub label: u32,
    pub bounds: [i32; 4],
    pub visible: bool,
    pub checked: bool,
    pub action: RadioAction,
}

/// Effects reuse the same values when switching between actions. The active
/// action supplies its caption and location, or hides the field.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectCheck {
    pub checked: bool,
    pub label: Option<u32>,
    pub bounds: Option<[i32; 4]>,
}

/// Each AI attribute row shares one help string across the caption, range, slider and value.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EffectHelp {
    strings: [u32; 3],
    visible: [bool; 3],
}

impl EffectHelp {
    pub(crate) const LEFT: [i32; 3] = [10, 220, 405];
    pub(crate) const TOP: i32 = 692;

    pub(crate) fn show(&mut self, row: usize, help: u32, visible: bool) {
        self.visible[row] = visible;
        // The scripted editor also inspects hidden fields. Their previous string
        // remains assigned until the entire attribute page is dismissed.
        if visible {
            self.strings[row] = help;
        }
    }

    pub(crate) fn string_id(&self, control: u32) -> Option<u32> {
        let row = match control {
            0x96e..=0x976 => (control - 0x96e) / 3,
            0x9a6..=0x9a8 => control - 0x9a6,
            _ => return None,
        };
        Some(self.strings[row as usize])
    }

    pub(crate) fn hit(&self, x: i32, y: i32) -> Option<u32> {
        let row = Self::LEFT.iter().position(|&left| (left..left + 176).contains(&x))?;
        if !self.visible[row] || !(Self::TOP..Self::TOP + 42).contains(&y) {
            return None;
        }
        let title = 0x96e + 3 * row as u32;
        Some(match (x - Self::LEFT[row] < 126, y - Self::TOP < 21) {
            (true, true) => title,
            (false, true) => title + 1,
            (true, false) => 0x9a6 + row as u32,
            (false, false) => title + 2,
        })
    }
}

/// The selected effect reuses one numeric field for amounts, angles and durations.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct EffectAmount {
    pub text: std::sync::Arc<str>,
    pub visible: bool,
    pub origin: [i32; 2],
}

impl EffectAmount {
    pub fn value(&self) -> i32 {
        self.text.parse().unwrap_or(0)
    }

    pub fn rect(&self) -> [f32; 4] {
        let [x, y] = self.origin.map(|v| v as f32);
        [x, y, x + 59.0, y + 19.0]
    }
}

impl TriggerDraft {
    pub fn set_comparison(&mut self, compare: bool) {
        self.compare_player_attribute = compare;
        self.choices[2].visible = compare;
    }

    pub(crate) fn show_game_fields(&mut self) {
        let [difficulty, elapsed, hour] = self.condition_checks;
        self.choices[0].visible = difficulty;
        self.condition_captions.items[1].visible = elapsed;
        self.condition_captions.items[2].visible = elapsed;
        self.condition_captions.items[3].visible = hour;
    }

    /// The player amount and elapsed times use the same two six-digit fields.
    pub fn set_number(&mut self, index: usize, text: &str) {
        if let Some(field) = self.condition_numbers.get_mut(index) {
            *field = Self::number_text(text).into();
        }
    }

    pub fn number_text(text: &str) -> String {
        text.chars().take(6).filter(char::is_ascii_digit).collect()
    }

    pub fn number(&self, index: usize) -> u32 {
        self.condition_numbers[index].parse().unwrap_or(0)
    }

    /// The chat condition uses a single-line edit with a 255-character limit.
    pub fn set_chat(&mut self, text: &[u8]) {
        self.chat = Self::chat_line(text).into();
    }

    pub fn chat_line(text: &[u8]) -> &[u8] {
        let line = text.split(|b| matches!(b, 0 | b'\r' | b'\n')).next().unwrap_or_default();
        &line[..ee_base::plat_core::utf8::bytes_of_chars(line, 255)]
    }

    pub fn set(&mut self, description: bool, text: &[u8]) {
        let text = text.split(|&b| b == 0).next().unwrap_or_default();
        if description {
            self.description = text.into();
        } else {
            // The shared name box (0x7db) accepted 0x1c characters, including for generated names.
            let line = text.split(|&b| b == b'\r' || b == b'\n').next().unwrap_or_default();
            self.name = line[..ee_base::plat_core::utf8::bytes_of_chars(line, 0x1c)].into();
        }
    }
}

/// The visible row and the sub-screen's persisted selection differ while a row change stores the old entry.
/// Share the name array across frame snapshots. Only the current selection changes between refreshes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TriggerEntries {
    pub names: std::sync::Arc<[String]>,
    pub selected: Option<u32>,
}

impl TriggerEntries {
    fn select(&mut self, row: u32) {
        if (row as usize) < self.names.len() {
            self.selected = Some(row);
        }
    }
}

pub trait TriggerHost {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32;
    fn entry_names(&mut self, page: i32) -> Vec<String>;
}

/// State shared by the entry toolbar on the five trigger pages.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TriggerToolbar {
    pub show_debug_ids: bool,
    pub alpha_sort_visible: bool,
    pub description_visible: bool,
}

impl TriggerTab {
    pub(crate) fn screen(&self) -> i32 {
        self.model.lock().trigger_screen.unwrap_or(0) as i32
    }

    #[cfg(test)]
    fn group(&self) -> i32 {
        self.model.lock().trigger_screen.map_or(0, |index| EE_SCREENS_SETS_GROUPS[index])
    }

    /// Reserve the seventeen retired control indices for compatibility with later indexed controls.
    pub(crate) fn new(form: usize, index: &mut u32, model: SharedEditorModel) -> TriggerTab {
        *index += 17;
        TriggerTab { form, model }
    }

    /// The constructor's end, after the sub-screens: their groups disabled, the trigger sub-screen open.
    pub(crate) fn finish(&self) {
        let mut state = self.model.lock();
        state.trigger_screen_enabled = false;
        state.trigger_screen = Some(0);
    }

    fn screen_call<H: TriggerHost + ?Sized>(&self, h: &mut H, what: i32) {
        op(h, EE_SCREENS_SETS_OP_SCREEN, [0; 3], [self.screen(), what, 0, 0], [0.0; 4]);
    }

    /// The open sub-screen's selection and whether it has one.
    fn selection_of<H: TriggerHost + ?Sized>(&self, h: &mut H) -> (u32, bool) {
        let (mut i, mut f) = ([self.screen(), 0, 0, 0], [0.0f32; 4]);
        let s = h.op(EE_SCREENS_SETS_OP_SELECTION, [0; 3], &mut i, &mut f);
        (s as u32, i[1] != 0)
    }

    fn set_selection<H: TriggerHost + ?Sized>(&self, h: &mut H, selection: Option<u32>, has: Option<bool>) {
        let s = selection.map_or(-1, |s| s as i32);
        let b = has.map_or(-1, |b| b as i32);
        op(h, EE_SCREENS_SETS_OP_SET_SELECTION, [0; 3], [self.screen(), s, b, 0], [0.0; 4]);
    }

    fn list_selection(&self) -> Option<u32> {
        self.model.lock().trigger_entries.selected
    }

    fn line_count(&self) -> u32 {
        self.model.lock().trigger_entries.names.len() as u32
    }

    fn select_line(&self, row: u32) {
        self.model.lock().trigger_entries.select(row);
    }

    /// A user click selects the next list row before storing and leaving the previous sub-screen entry.
    pub fn choose_entry<H: TriggerHost + ?Sized>(&self, h: &mut H, row: u32) {
        if row < self.line_count() {
            self.select_line(row);
            self.select_entry(h);
        }
    }

    /// `AlphaSort`: with a selection, the entries sorted and the first one selected.
    pub fn alpha_sort<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        if self.list_selection().is_none() {
            return;
        }
        self.store_entry(h);
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_SORT);
        self.set_selection(h, Some(0), None);
        self.fill_list(h);
        self.select_line(0);
        self.show_selection(h);
    }

    /// `SelectEntry`: the open entry stored and the list's selected one loaded (the last one without a selection).
    pub fn select_entry<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        let line = match self.list_selection() {
            Some(s) => s,
            None => {
                let count = self.line_count();
                if count == 0 {
                    self.set_selection(h, Some(0), Some(false));
                    return;
                }
                count - 1
            }
        };
        self.store_entry(h);
        self.set_selection(h, Some(line), None);
        self.fill_list(h);
        self.select_line(line);
        self.show_selection(h);
    }

    /// `Leave`: the hide-UI box hidden, the full game view, the sub-screens' groups disabled, the open entry stored,
    /// the sub-screen deactivated.
    pub fn leave<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        op(h, EE_SCREENS_SETS_OP_VIEW, [self.form, 0, 0], [0; 4], [0.0; 4]);
        self.model.lock().trigger_screen_enabled = false;
        self.store_entry(h);
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_DEACTIVATE);
    }

    /// `Update`: the open sub-screen's.
    pub fn update<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_UPDATE);
    }

    /// `DecPriority`: the selected entry one place down, still selected.
    pub fn dec_priority<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        let Some(s) = self.list_selection() else { return };
        if s >= self.line_count().wrapping_sub(1) {
            return;
        }
        self.store_entry(h);
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_MOVE_DOWN);
        self.set_selection(h, Some(s + 1), None);
        self.fill_list(h);
        self.select_line(s + 1);
        self.show_selection(h);
    }

    /// `DeleteEntry`: the selected entry deleted, the entry now in its place selected (or the last one).
    pub fn delete_entry<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        let Some(s) = self.list_selection() else { return };
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_DELETE);
        self.fill_list(h);
        self.set_selection(h, None, Some(false));
        let count = self.line_count();
        let line = if s < count { s } else { count.wrapping_sub(1) };
        self.select_line(line);
        self.show_selection(h);
    }

    /// `DuplicateEntry`: the selected entry copied, the copy at the end selected.
    pub fn duplicate_entry<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        if self.list_selection().is_none() {
            return;
        }
        self.store_entry(h);
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_DUPLICATE);
        self.fill_list(h);
        let line = self.line_count().wrapping_sub(1);
        self.select_line(line);
        self.show_selection(h);
    }

    /// `ShowTab`: the sub-screen of the tab button `id` opened: the open entry stored, the list refilled, the
    /// sub-screen's entry selected again (the last one when out of range), the sub-screen activated.
    pub fn show_tab<H: TriggerHost + ?Sized>(&self, h: &mut H, id: u32) {
        self.store_entry(h);
        self.model.lock().trigger_screen_enabled = false;
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_DEACTIVATE);
        self.show_text(false);
        let k = id.wrapping_sub(EE_SCREENS_SETS_TAB_FIRST);
        if k < 5 {
            self.model.lock().trigger_screen = Some(k as usize);
        }
        self.fill_list(h);
        let (s, has) = self.selection_of(h);
        let count = self.line_count();
        if has && count > s {
            self.select_line(s);
        } else if count > 0 {
            self.set_selection(h, Some(count - 1), None);
            self.select_line(count - 1);
        } else {
            self.set_selection(h, None, Some(false));
            self.set_selection(h, Some(0), None);
        }
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_ACTIVATE);
        self.show_selection(h);
        op(h, EE_SCREENS_SETS_OP_REDRAW, [0; 3], [0; 4], [0.0; 4]);
    }

    /// `StoreEntry`: the controls written back into the open entry when there is one (the writing-back flag set).
    pub fn store_entry<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        op(h, EE_SCREENS_SETS_OP_STORING, [0; 3], [1, 0, 0, 0], [0.0; 4]);
        if self.selection_of(h).1 {
            self.screen_call(h, EE_SCREENS_SETS_SCREEN_STORE);
        }
    }

    /// Hide the current detail page along with the editor UI.
    pub fn disable<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_HIDE);
    }

    /// The selected page decides whether the entry description is visible.
    pub fn show_text(&self, show: bool) {
        self.model.lock().trigger_toolbar.description_visible = show;
    }

    /// `HideAlphaSort` / `ShowAlphaSort`.
    pub fn show_alpha_sort(&self, show: bool) {
        self.model.lock().trigger_toolbar.alpha_sort_visible = show;
    }

    /// `ShowSelection`: the list's selected entry loaded and the name, duplicate and delete controls shown; without
    /// a selection they and the description are hidden.
    pub fn show_selection<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        op(h, EE_SCREENS_SETS_OP_STORING, [0; 3], [0; 4], [0.0; 4]);
        let ids = op(h, EE_SCREENS_SETS_OP_DEBUG_IDS, [0; 3], [0; 4], [0.0; 4]) != 0;
        self.model.lock().trigger_toolbar.show_debug_ids = ids;
        let shown = self.list_selection();
        if let Some(s) = shown {
            self.set_selection(h, Some(s), Some(true));
        } else {
            self.set_selection(h, None, Some(false));
        }
        self.model.lock().trigger_screen_enabled = shown.is_some();
        if shown.is_some() {
            self.screen_call(h, EE_SCREENS_SETS_SCREEN_LOAD);
        } else {
            self.show_text(false);
        }
    }

    /// `IncPriority`: the selected entry one place up, still selected.
    pub fn inc_priority<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        let Some(s) = self.list_selection() else { return };
        if s == 0 {
            return;
        }
        self.store_entry(h);
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_MOVE_UP);
        self.set_selection(h, Some(s - 1), None);
        self.fill_list(h);
        self.select_line(s - 1);
        self.show_selection(h);
    }

    /// `NewEntry`: the open entry stored, a new one added and selected.
    pub fn new_entry<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        self.store_entry(h);
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_NEW);
        self.fill_list(h);
        let line = self.line_count().wrapping_sub(1);
        self.select_line(line);
        self.show_selection(h);
    }

    /// `Enter`: the game view above the panel, the hide-UI box shown and checked, the list refilled, the
    /// sub-screen's entry selected again when still valid, the sub-screen activated.
    pub fn enter<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        op(h, EE_SCREENS_SETS_OP_VIEW, [self.form, 0, 0], [1, 0, 0, 0], [0.0; 4]);
        self.model.lock().trigger_screen_enabled = true;
        self.fill_list(h);
        let (s, has) = self.selection_of(h);
        if has {
            if s < self.line_count() {
                self.select_line(s);
            } else {
                self.set_selection(h, None, Some(false));
            }
        }
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_ACTIVATE);
    }

    /// Store the name and refresh its row. Iced manages the text cursor.
    pub fn select_name<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        let Some(s) = self.list_selection() else { return };
        self.store_entry(h);
        self.show_selection(h);
        self.fill_list(h);
        self.select_line(s);
    }

    /// `FillList`: the list refilled from the open sub-screen; its group enabled only with entries.
    pub fn fill_list<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        self.set_selection(h, None, Some(false));
        let names = h.entry_names(self.screen());
        let any = !names.is_empty();
        {
            let mut state = self.model.lock();
            state.trigger_entries = TriggerEntries { names: names.into(), selected: None };
            state.trigger_screen_enabled = any;
        }
        if any {
            self.set_selection(h, None, Some(true));
        }
    }

    /// Show the current detail page after restoring the editor UI.
    pub fn enable<H: TriggerHost + ?Sized>(&self, h: &mut H) {
        self.screen_call(h, EE_SCREENS_SETS_SCREEN_SHOW);
    }

    /// `UpdateKeys`, `MouseMove`, `RefreshScreen`: the open sub-screen's, when it has a selection.
    pub fn when_selected<H: TriggerHost + ?Sized>(&self, h: &mut H, what: i32, x: f32, y: f32) {
        if self.selection_of(h).1 {
            op(h, EE_SCREENS_SETS_OP_SCREEN, [0; 3], [self.screen(), what, 0, 0], [x, y, 0.0, 0.0]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording host: the list's lines and selection, the sub-screens' selections, the calls.
    #[derive(Default)]
    struct Rec {
        debug_ids: bool,
        screens: [(u32, bool); 5],
        names: [u32; 5],
        log: Vec<(u32, [i32; 4])>,
    }

    impl TriggerHost for Rec {
        fn entry_names(&mut self, page: i32) -> Vec<String> {
            (0..self.names[page as usize]).map(|row| format!("{page}-{row}")).collect()
        }

        fn op(&mut self, op: u32, _p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
            match op {
                EE_SCREENS_SETS_OP_DEBUG_IDS => return self.debug_ids as i32,
                EE_SCREENS_SETS_OP_SELECTION => {
                    let (s, b) = self.screens[i[0] as usize];
                    i[1] = b as i32;
                    return s as i32;
                }
                EE_SCREENS_SETS_OP_SET_SELECTION => {
                    let e = &mut self.screens[i[0] as usize];
                    if i[1] >= 0 {
                        e.0 = i[1] as u32;
                    }
                    if i[2] >= 0 {
                        e.1 = i[2] != 0;
                    }
                }
                EE_SCREENS_SETS_OP_SCREEN => match i[1] {
                    EE_SCREENS_SETS_SCREEN_NEW | EE_SCREENS_SETS_SCREEN_DUPLICATE => self.names[i[0] as usize] += 1,
                    EE_SCREENS_SETS_SCREEN_DELETE => self.names[i[0] as usize] -= 1,
                    _ => {}
                },
                _ => {}
            }
            self.log.push((op, *i));
            0
        }
    }

    fn screen_calls(r: &Rec) -> Vec<i32> {
        r.log.iter().filter(|(o, _)| *o == EE_SCREENS_SETS_OP_SCREEN).map(|(_, i)| i[1]).collect()
    }

    fn tab() -> TriggerTab {
        let mut index = 100;
        let t = TriggerTab::new(8, &mut index, SharedEditorModel::default());
        t.finish();
        t
    }

    #[test]
    fn draft_names_match_the_single_line_editor_character_limit() {
        let mut draft = TriggerDraft::default();
        draft.set(false, b"<Class-Attribute <NONE> PierceArmor+>");
        assert_eq!(&*draft.name, b"<Class-Attribute <NONE> Pier");
        let name = format!("{}日本", "A".repeat(27));
        draft.set(false, name.as_bytes());
        assert_eq!(&*draft.name, name.strip_suffix('本').unwrap().as_bytes());
        draft.set(true, name.as_bytes());
        assert_eq!(&*draft.description, name.as_bytes());
    }

    #[test]
    fn drafts_preserve_source_bytes_and_multiline_descriptions() {
        let mut draft = TriggerDraft::default();
        draft.set(false, b"scenario\xff\r\nignored");
        draft.set(true, b"line one\nline two\0ignored");
        let before = draft.clone();
        draft.set(false, b"changed");
        assert_eq!(&*before.name, b"scenario\xff");
        assert_eq!(&*draft.description, b"line one\nline two");
    }

    #[test]
    fn the_constructor_reserves_the_retired_control_indices() {
        let mut index = 100;
        let t = TriggerTab::new(8, &mut index, SharedEditorModel::default());
        assert_eq!(index, 117);
        t.finish();
        assert_eq!((t.screen(), t.group()), (0, 9));
    }

    #[test]
    fn toolbar_tracks_sort_description_and_debug_ids_without_widgets() {
        let mut host = Rec { debug_ids: true, ..Rec::default() };
        let tab = tab();
        tab.new_entry(&mut host);
        tab.show_alpha_sort(true);
        tab.show_text(true);
        assert_eq!(
            tab.model.lock().trigger_toolbar,
            TriggerToolbar { alpha_sort_visible: true, description_visible: true, show_debug_ids: true }
        );
        tab.show_alpha_sort(false);
        host.debug_ids = false;
        tab.delete_entry(&mut host);
        assert_eq!(tab.model.lock().trigger_toolbar, TriggerToolbar::default());
    }

    #[test]
    fn new_duplicate_and_delete_keep_the_selection_in_range() {
        let mut r = Rec::default();
        let t = tab();
        t.new_entry(&mut r);
        t.new_entry(&mut r);
        assert_eq!((t.line_count(), t.list_selection()), (2, Some(1)));
        assert_eq!(r.screens[0], (1, true));
        t.duplicate_entry(&mut r);
        assert_eq!(t.list_selection(), Some(2));
        t.delete_entry(&mut r);
        assert_eq!((t.line_count(), t.list_selection()), (2, Some(1)));
        t.select_line(0);
        t.delete_entry(&mut r);
        assert_eq!((t.line_count(), t.list_selection()), (1, Some(0)));
        // the description hidden with no selection
        t.delete_entry(&mut r);
        assert_eq!(t.line_count(), 0);
        assert!(!t.model.lock().trigger_toolbar.description_visible);
    }

    #[test]
    fn priorities_move_within_the_list() {
        let mut r = Rec::default();
        let t = tab();
        for _ in 0..3 {
            t.new_entry(&mut r);
        }
        r.log.clear();
        t.dec_priority(&mut r);
        assert!(screen_calls(&r).is_empty());
        t.select_line(0);
        t.inc_priority(&mut r);
        assert!(screen_calls(&r).is_empty());
        t.dec_priority(&mut r);
        assert_eq!(
            screen_calls(&r),
            [EE_SCREENS_SETS_SCREEN_STORE, EE_SCREENS_SETS_SCREEN_MOVE_DOWN, EE_SCREENS_SETS_SCREEN_LOAD]
        );
        assert_eq!(t.list_selection(), Some(1));
        t.inc_priority(&mut r);
        assert_eq!(t.list_selection(), Some(0));
    }

    #[test]
    fn all_trigger_pages_share_one_screen_with_the_editor() {
        let model = SharedEditorModel::default();
        let mut host = Rec::default();
        let mut index = 100;
        let tab = TriggerTab::new(8, &mut index, model.clone());
        assert_eq!(model.lock().trigger_screen, None);
        tab.finish();
        for (index, group) in EE_SCREENS_SETS_GROUPS.into_iter().enumerate() {
            tab.show_tab(&mut host, EE_SCREENS_SETS_TAB_FIRST + index as u32);
            assert_eq!(model.lock().trigger_screen, Some(index));
            assert_eq!(tab.group(), group);
        }
        tab.show_tab(&mut host, EE_SCREENS_SETS_TAB_FIRST - 1);
        assert_eq!(model.lock().trigger_screen, Some(4));
    }

    #[test]
    fn show_tab_switches_screens_and_groups() {
        let mut r = Rec::default();
        let t = tab();
        r.names[2] = 3;
        r.screens[2] = (7, true);
        r.log.clear();
        t.show_tab(&mut r, EE_SCREENS_SETS_TAB_FIRST + 2);
        assert_eq!((t.screen(), t.group()), (2, 13));
        // out of range: the last entry
        assert_eq!(t.list_selection(), Some(2));
        assert_eq!(r.screens[2], (2, true));
        let effect = t.model.lock().clone();
        assert!(effect.group_enabled(13));
        assert!(!effect.group_enabled(9));
        // an empty sub-screen
        t.show_tab(&mut r, EE_SCREENS_SETS_TAB_FIRST + 4);
        assert_eq!(r.screens[4], (0, false));
        assert!(!(9..=13).any(|group| t.model.lock().group_enabled(group)));
        assert!(effect.group_enabled(13));
        assert_eq!(t.list_selection(), None);
    }

    #[test]
    fn choose_entry_keeps_prior_snapshots_and_ignores_stale_rows() {
        let mut host = Rec::default();
        let tab = tab();
        tab.new_entry(&mut host);
        tab.new_entry(&mut host);
        let before = tab.model.lock().trigger_entries.clone();
        assert_eq!(&*before.names, ["0-0", "0-1"]);
        tab.choose_entry(&mut host, 0);
        assert_eq!(before.selected, Some(1));
        assert_eq!(host.screens[0], (0, true));
        host.log.clear();
        tab.choose_entry(&mut host, 2);
        assert_eq!(tab.list_selection(), Some(0));
        assert!(host.log.is_empty());
    }

    #[test]
    fn select_entry_without_selection_takes_the_last_or_clears() {
        let mut r = Rec::default();
        let t = tab();
        t.select_entry(&mut r);
        assert_eq!(r.screens[0], (0, false));
        r.names[0] = 2;
        t.fill_list(&mut r);
        t.select_entry(&mut r);
        assert_eq!(t.list_selection(), Some(1));
        assert_eq!(r.screens[0], (1, true));
    }
}
