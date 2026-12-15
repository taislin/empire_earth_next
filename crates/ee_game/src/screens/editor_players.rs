//! Scenario editor player rows, resources, AI, technology lists and game options.
//! The form model owns every player control. The host reads and updates the world.
//! Host calls can reenter the tab, so drop model locks before invoking them.

pub mod civs;
pub(crate) mod engine;
pub(crate) mod epochs;
pub mod options;
mod player_list;
pub mod tech;
use options::GameOptions;
pub(crate) use player_list::PlayerList;

// ---- the host's ops (three handles, four integers and four floats)

/// The game options' rules: -> f-less i0 minimum, i1 maximum, i2 default of the unit limit.
pub const EE_SCREENS_SEPL_OP_UNIT_LIMIT_RULES: u32 = 30;
/// -> `gWorld.GetNumPlayers()` / whether player i0 exists / `gMaxPlayers`.
pub const EE_SCREENS_SEPL_OP_NUM_PLAYERS: u32 = 31;
pub const EE_SCREENS_SEPL_OP_PLAYER_EXISTS: u32 = 32;
pub const EE_SCREENS_SEPL_OP_MAX_PLAYERS: u32 = 33;
/// An `EESEAChangeWorldPlayerCount(i0)` posted.
pub const EE_SCREENS_SEPL_OP_POST_PLAYER_COUNT: u32 = 34;
/// -> whether player i0 has a computer player.
pub const EE_SCREENS_SEPL_OP_IS_COMPUTER: u32 = 35;
/// The tech type lists rebuilt from the tech tree (`BuildTechTypeLists`' sort into `EESEPSSetPlayers`' lists).
pub const EE_SCREENS_SEPL_OP_TECH_TYPES: u32 = 36;
/// The trace records the active filter and player when reading the technology lists.
pub const EE_SCREENS_SEPL_OP_FILL_TECHS: u32 = 37;
/// -> player i0's: resource cap i1 / tech tree's current epoch / end epoch / start epoch / shared line of sight /
/// the game options' colour / CPU-only flag; the computer player's flag i1 (`EE_SCREENS_SEPL_AI_*`); f0 its
/// citizen percentage.
pub const EE_SCREENS_SEPL_OP_PLAYER_GET: u32 = 39;
/// Player i0's value i1 (as above) set to i2 (the citizen percentage f0).
pub const EE_SCREENS_SEPL_OP_PLAYER_SET: u32 = 40;
/// Trace identifier for reading the player's civilization file.
pub const EE_SCREENS_SEPL_OP_CIV_SELECT: u32 = 42;
/// Trace identifier for updating the player's civilization.
pub const EE_SCREENS_SEPL_OP_CIV_APPLY: u32 = 43;
/// Player name read and write identifiers for the editor world trace.
pub const EE_SCREENS_SEPL_OP_NAME_TO_EDIT: u32 = 45;
pub const EE_SCREENS_SEPL_OP_NAME_FROM_EDIT: u32 = 46;
/// Trace identifier for reading a player name into the diplomacy grid.
pub const EE_SCREENS_SEPL_OP_DIPLOMACY_NAME: u32 = 47;
/// Player i0's tech tree's epoch range reset to i1..i2 (`ResetEpochRange`).
pub const EE_SCREENS_SEPL_OP_EPOCH_RANGE: u32 = 48;
/// Player i0's colour set from palette index i1 -> whether it differed.
pub const EE_SCREENS_SEPL_OP_APPLY_COLOR: u32 = 49;
/// -> player i0's `mEnemies[i1]`.
pub const EE_SCREENS_SEPL_OP_ENEMY: u32 = 50;
/// The stance of players i0 and i1 set to i2 (`SetDiplomaticStance`).
pub const EE_SCREENS_SEPL_OP_SET_STANCE: u32 = 51;
/// -> / set to i1 the world's value i0 (`EE_SCREENS_SEPL_WORLD_*`).
pub const EE_SCREENS_SEPL_OP_WORLD_GET: u32 = 52;
pub const EE_SCREENS_SEPL_OP_WORLD_SET: u32 = 53;
/// The load thread's message i0 (406, 403, 407) posted for player i1 with i2 (406, 407: the player's tech tree's
/// start epoch, read by the host).
pub const EE_SCREENS_SEPL_OP_LOAD_THREAD: u32 = 54;
/// The mini-map redrawn (if any) / recoloured.
pub const EE_SCREENS_SEPL_OP_MINIMAP_REDRAW: u32 = 55;
pub const EE_SCREENS_SEPL_OP_MINIMAP_RECOLOR: u32 = 56;
/// Player i0's engine choice i1 applied to its computer player (resolved from the seed and the slot when random;
/// its old state dropped).
pub const EE_SCREENS_SEPL_OP_APPLY_ENGINE: u32 = 65;

/// Player values (`EE_SCREENS_SEPL_OP_PLAYER_GET`/`SET`).
pub const EE_SCREENS_SEPL_PV_CAP: i32 = 1;
pub const EE_SCREENS_SEPL_PV_CURRENT_EPOCH: i32 = 2;
pub const EE_SCREENS_SEPL_PV_END_EPOCH: i32 = 3;
pub const EE_SCREENS_SEPL_PV_START_EPOCH: i32 = 4;
pub const EE_SCREENS_SEPL_PV_SHARED_LOS: i32 = 5;
pub const EE_SCREENS_SEPL_PV_OPTIONS_COLOR: i32 = 6;
pub const EE_SCREENS_SEPL_PV_OPTIONS_CPU: i32 = 7;
pub const EE_SCREENS_SEPL_PV_AI: i32 = 8;
pub const EE_SCREENS_SEPL_PV_CITIZENS: i32 = 9;
pub const EE_SCREENS_SEPL_PV_ID: i32 = 10;
/// the game options' engine choice (`EEGameOptionsPlayer::mEngine`)
pub const EE_SCREENS_SEPL_PV_OPTIONS_ENGINE: i32 = 11;

/// The computer player's flags (`EE_SCREENS_SEPL_PV_AI`'s third integer): active, cheating, attack, defend,
/// build, explore, ignore others, gather.
pub const EE_SCREENS_SEPL_AI_COUNT: usize = 8;

/// The world's values: the population limit, the wonders to win, victory, teams locked, cheats, unit
/// improvements, carbon; the game options' unit limit, wonders, victory, lock teams, cheat codes.
pub const EE_SCREENS_SEPL_WORLD_POPULATION: i32 = 1;
pub const EE_SCREENS_SEPL_WORLD_WONDERS: i32 = 2;
pub const EE_SCREENS_SEPL_WORLD_VICTORY: i32 = 3;
pub const EE_SCREENS_SEPL_WORLD_TEAMS: i32 = 4;
pub const EE_SCREENS_SEPL_WORLD_CHEATS: i32 = 5;
pub const EE_SCREENS_SEPL_WORLD_IMPROVEMENTS: i32 = 6;
pub const EE_SCREENS_SEPL_WORLD_CARBON: i32 = 7;
pub const EE_SCREENS_SEPL_WORLD_OPT_UNIT_LIMIT: i32 = 8;
pub const EE_SCREENS_SEPL_WORLD_OPT_WONDERS: i32 = 9;
pub const EE_SCREENS_SEPL_WORLD_OPT_VICTORY: i32 = 10;
pub const EE_SCREENS_SEPL_WORLD_OPT_TEAMS: i32 = 11;
pub const EE_SCREENS_SEPL_WORLD_OPT_CHEATS: i32 = 12;

/// The pages (`kPlayerScreen*`).
pub const EE_SCREENS_SEPL_PAGE1: u32 = 0;
pub const EE_SCREENS_SEPL_PAGE2: u32 = 1;
pub const EE_SCREENS_SEPL_AI_SETTINGS: u32 = 2;
pub const EE_SCREENS_SEPL_TECH_TREE: u32 = 3;
pub const EE_SCREENS_SEPL_OPTIONS: u32 = 4;

/// The editing player is shared by the Units tab and the Players technology page.
/// Human is the default owner. A freshly populated list has no highlighted row.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlayerSelector {
    count: usize,
    pub selected: Option<usize>,
    pub visible: bool,
    pub origin: [i32; 2],
}

impl PlayerSelector {
    pub(crate) fn reset(&mut self, count: u32) {
        self.count = count.min(16) as usize;
        self.selected = None;
    }

    pub(crate) fn select(&mut self, line: usize) -> bool {
        if line >= self.count {
            return false;
        }
        // Re-selecting Human before any other player keeps the initial list unhighlighted.
        if line != self.index() {
            self.selected = Some(line);
        }
        true
    }

    pub(crate) fn index(self) -> usize {
        self.selected.unwrap_or(0)
    }

    pub(crate) fn labels(self, mut string: impl FnMut(u32) -> String) -> Vec<String> {
        let prefix = string(EE_SCREENS_SEPL_IDS_SE_PLAYER);
        (1..=self.count)
            .map(|n| if n == 1 { string(EE_SCREENS_SEPL_IDS_SE_HUMAN) } else { format!("{prefix} {n}") })
            .collect()
    }
}

/// Player limits exclude Gaia. An untouched selector displays its first line without a highlight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerCounts {
    limit: u32,
    selected: Option<usize>,
}

impl Default for PlayerCounts {
    fn default() -> Self {
        Self { limit: 16, selected: None }
    }
}

impl PlayerCounts {
    pub(crate) fn labels(self, players: &str) -> Vec<String> {
        (2..=self.limit).map(|n| format!("{n} {players}")).collect()
    }

    pub(crate) fn selection(self) -> Option<usize> {
        self.selected
    }

    pub(crate) fn count(self) -> u32 {
        2 + self.selected.unwrap_or(0) as u32
    }
}

/// Source and range for a transfer between the two technology lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TechArrow {
    Right,
    Left,
    AllRight,
    AllLeft,
}

impl TechArrow {
    pub const ALL: [Self; 4] = [Self::Right, Self::Left, Self::AllRight, Self::AllLeft];

    pub(crate) fn from_id(id: u32) -> Option<Self> {
        Self::ALL.get(id.checked_sub(0x156)? as usize).copied()
    }

    pub(crate) fn caption(self) -> &'static str {
        [">", "<", ">>", "<<"][self as usize]
    }

    pub(crate) fn single(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }

    pub(crate) fn moves_from_enabled(self) -> bool {
        matches!(self, Self::Right | Self::AllRight)
    }

    /// The action's line range is inclusive. A stale selection must never move another entry.
    pub(crate) fn range(self, len: i32, selected: i32) -> Option<[i32; 2]> {
        if self.single() {
            (0..len).contains(&selected).then_some([selected, selected])
        } else if len > 0 {
            Some([0, len - 1])
        } else {
            None
        }
    }
}

/// Filter for both lists on the technology page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum TechFilter {
    #[default]
    Units,
    Buildings,
    Heroes,
    Technologies,
}

impl TechFilter {
    pub const ALL: [Self; 4] = [Self::Units, Self::Buildings, Self::Heroes, Self::Technologies];

    pub(crate) fn from_id(id: u32) -> Option<Self> {
        Self::ALL.get(id.checked_sub(0x14a)? as usize).copied()
    }

    pub(crate) fn string(self) -> u32 {
        EE_SCREENS_SEPL_IDS_SE_UNIT_GROUP_FIRST + self as u32
    }
}

/// The player pages in visual order, including the technology sub-screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum PlayerPage {
    #[default]
    Resources = EE_SCREENS_SEPL_PAGE1,
    Players = EE_SCREENS_SEPL_PAGE2,
    Ai = EE_SCREENS_SEPL_AI_SETTINGS,
    Tech = EE_SCREENS_SEPL_TECH_TREE,
    Options = EE_SCREENS_SEPL_OPTIONS,
}

impl PlayerPage {
    pub const ALL: [Self; 5] = [Self::Resources, Self::Players, Self::Ai, Self::Tech, Self::Options];

    pub(crate) fn id(self) -> u32 {
        [0x12c, 0x15d, 0x170, 0x12d, 0x15a][self as usize]
    }

    pub(crate) fn string(self) -> u32 {
        [20519, 20520, 20565, 20521, 20546][self as usize]
    }

    pub(crate) fn from_id(id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.id() == id)
    }
}

/// The form, its controls and the world.
pub trait SeplHost {
    fn civilizations(&mut self) -> civs::Catalog {
        Default::default()
    }
    fn civilization(&mut self, _player: u32) -> Vec<u8> {
        Vec::new()
    }
    fn apply_civilization(&mut self, _player: u32, _file: Option<&[u8]>) -> bool {
        false
    }

    fn engine_count(&mut self) -> u32 {
        crate::cp_engine::ee_cp_engine_choice_count() as u32
    }

    /// The two hosts that change the active player notify the unit and technology tabs.
    fn player_changed(&mut self) {}

    fn unit_handle(&mut self, _request: super::editor_unit::UnitHandle) -> usize {
        0
    }

    fn command_press(
        &mut self,
        _listener: usize,
        _at: ee_base::math::types::Ge2DPoint,
    ) -> Option<ee_base::math::types::Ge3DPoint> {
        None
    }
    fn command_target(
        &mut self,
        _at: ee_base::math::types::Ge2DPoint,
        _height: f32,
    ) -> (ee_base::math::types::Ge3DPoint, f32) {
        Default::default()
    }
    fn rotate_units(&mut self, _action: usize, _angle: f32) {}
    fn delete_at_mouse(&mut self) {}
    fn unit_view(&mut self) -> ee_base::math::types::GeRectangle {
        Default::default()
    }
    fn selection_bounds(&mut self, _rect: Option<ee_base::math::types::GeRectangle>) {}
    fn select_world(&mut self, _action: usize, _rect: Option<ee_base::math::types::GeRectangle>) {}
    fn unit_status(&mut self, _unit: usize) -> crate::screens::editor_unit::status::UnitStatus {
        Default::default()
    }

    fn cargo_row(&mut self, _carrier: i32, _index: i32) -> Option<(u32, Vec<u8>)> {
        None
    }

    fn class_row(
        &mut self,
        id: i32,
        _sort: crate::screens::editor_unit::UnitSort,
    ) -> crate::screens::editor_unit::classes::ClassRow {
        crate::screens::editor_unit::classes::ClassRow { id, ..Default::default() }
    }

    fn technology_lists(&mut self, request: tech::Request) -> tech::Lists {
        self.op(EE_SCREENS_SEPL_OP_FILL_TECHS, [0; 3], &mut request.query(), &mut [0.0; 4]);
        tech::Lists::default()
    }

    fn player_name(&mut self, _player: u32) -> Vec<u8> {
        Vec::new()
    }

    fn set_player_name(&mut self, _player: u32, _name: &[u8]) {}

    fn diplomacy_name(&mut self, _player: u32) -> String {
        String::new()
    }

    /// Sorted technologies on first show, titles for the retained IDs thereafter.
    fn technologies(&mut self, _kept: &[i32]) -> Vec<(i32, Vec<u8>)> {
        Vec::new()
    }

    fn scenario_graphics(&mut self) -> Vec<(u32, u32)> {
        Vec::new()
    }

    /// Selectable unit classes in the order shown by the AI effect editor.
    fn scenario_unit_types(&mut self) -> Vec<ee_sim::units::uc_rest::ScenarioUnitType> {
        Vec::new()
    }

    /// Owned labels for a trigger or effect selector, in scenario order.
    fn target_names(&mut self, _kind: ee_sim::scenario::lists::NameList) -> Vec<Vec<u8>> {
        Vec::new()
    }

    /// Trigger pages borrow text and object lists only during a synchronous request.
    fn trigger(
        &mut self,
        op: u32,
        call: &mut super::editor_trigx::Statement<'_>,
        i: &mut [i32; 4],
        f: &mut [f32; 4],
    ) -> i32 {
        self.op(op, call.args, i, f)
    }

    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32;
}

// ---- the language's strings (`ee/EEStringIDs.h`; the host `static_assert`s them)

pub const EE_SCREENS_SEPL_IDS_MAX_PLAYERS: u32 = 20512;
pub const EE_SCREENS_SEPL_IDS_START_EPOCH: u32 = 20515;
pub const EE_SCREENS_SEPL_IDS_ALL_PLAYERS: u32 = 20517;
pub const EE_SCREENS_SEPL_IDS_SE_PLAYERS: u32 = 20518;
pub const EE_SCREENS_SEPL_IDS_SE_PLAYER: u32 = 20523;
pub const EE_SCREENS_SEPL_IDS_SE_CIVILIZATION: u32 = 20524;
pub const EE_SCREENS_SEPL_IDS_ENABLE_TECHNOLOGIES: u32 = 20528;
pub const EE_SCREENS_SEPL_IDS_DISABLE_TECHNOLOGIES: u32 = 20529;
pub const EE_SCREENS_SEPL_IDS_UNIT_TYPES: u32 = 20530;
pub const EE_SCREENS_SEPL_IDS_SE_UNIT_GROUP_FIRST: u32 = 20531;
pub const EE_SCREENS_SEPL_IDS_DISPLAY_EPOCHS: u32 = 20547;
pub const EE_SCREENS_SEPL_IDS_END_EPOCH: u32 = 20548;
pub const EE_SCREENS_SEPL_IDS_SE_HUMAN: u32 = 20552;
/// Active, Cheat, Attack, Defend, Build/Repair, Explore, Ignore, Gather, Citizen Percentage: 20556..20564.
pub const EE_SCREENS_SEPL_IDS_SE_ACTIVE: u32 = 20556;
pub const EE_SCREENS_SEPL_IDS_RESOURCE_NAME_FIRST: u32 = 30116;
pub const EE_SCREENS_SEPL_IDS_GAME_OPTIONS: u32 = 30237;
pub const EE_SCREENS_SEPL_IDS_LOBBY_RESOURCES: u32 = 30252;
/// Game Unit Limit, Per Player, Wonders For Victory, Victory Allowed, Teams Locked, Cheat Codes, Unit Improvements,
/// CPU, Only, Shared, LOS: 30448..30458.
pub const EE_SCREENS_SEPL_IDS_GAME_GAME_UNIT_LIMIT: u32 = 30448;
pub const EE_SCREENS_SEPL_IDS_MUTUAL_DIPLOMACY_SETTINGS: u32 = 30480;
pub const EE_SCREENS_SEPL_IDS_USE_CARBON_RESOURCE: u32 = 30493;

const IDS_PER_PLAYER: u32 = EE_SCREENS_SEPL_IDS_GAME_GAME_UNIT_LIMIT + 1;
const IDS_WONDERS_FOR_VICTORY: u32 = EE_SCREENS_SEPL_IDS_GAME_GAME_UNIT_LIMIT + 2;
const IDS_GAME_VICTORY_ALLOWED: u32 = EE_SCREENS_SEPL_IDS_GAME_GAME_UNIT_LIMIT + 3;
const IDS_TEAMS_LOCKED: u32 = EE_SCREENS_SEPL_IDS_GAME_GAME_UNIT_LIMIT + 4;
const IDS_GAME_CHEAT_CODES: u32 = EE_SCREENS_SEPL_IDS_GAME_GAME_UNIT_LIMIT + 5;
const IDS_UNIT_IMPROVEMENTS: u32 = EE_SCREENS_SEPL_IDS_GAME_GAME_UNIT_LIMIT + 6;
const IDS_CPU: u32 = EE_SCREENS_SEPL_IDS_GAME_GAME_UNIT_LIMIT + 7;

// ---- the object

use crate::screens::editor_form::SharedEditorModel;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RowChecks {
    cpu_only: bool,
    shared_los: bool,
    ai: [bool; EE_SCREENS_SEPL_AI_COUNT],
    show_cpu: bool,
    show_los: bool,
    pub show_ai: bool,
    pub citizens: options::PlayerSlider,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlayerFlag {
    CpuOnly,
    SharedLos,
    Ai(usize),
}

/// The final two logical slots of each row hold the citizen percentage and its label.
pub(crate) fn citizens_row(id: u32) -> Option<usize> {
    let offset = id.checked_sub(416)?;
    (offset <= 16 * 24 && offset.is_multiple_of(24)).then_some((offset / 24) as usize)
}

/// A player checkbox's logical address. Row zero supplies only the eight AI defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlayerCheck {
    row: usize,
    flag: PlayerFlag,
}

impl PlayerCheck {
    pub(crate) fn by_id(id: u32) -> Option<Self> {
        if (408..416).contains(&id) {
            return Some(Self { row: 0, flag: PlayerFlag::Ai((id - 408) as usize) });
        }
        let offset = id.checked_sub(418)?;
        if offset >= 16 * 24 {
            return None;
        }
        let flag = match offset % 24 {
            11 => PlayerFlag::CpuOnly,
            12 => PlayerFlag::SharedLos,
            k @ 14..=21 => PlayerFlag::Ai((k - 14) as usize),
            _ => return None,
        };
        Some(Self { row: 1 + (offset / 24) as usize, flag })
    }

    pub(crate) fn state(self, rows: &[RowChecks; 17]) -> (bool, bool) {
        let row = &rows[self.row];
        match self.flag {
            PlayerFlag::CpuOnly => (row.show_cpu, row.cpu_only),
            PlayerFlag::SharedLos => (row.show_los, row.shared_los),
            PlayerFlag::Ai(i) => (row.show_ai, row.ai[i]),
        }
    }

    pub(crate) fn value(self, rows: &mut [RowChecks; 17]) -> &mut bool {
        let row = &mut rows[self.row];
        match self.flag {
            PlayerFlag::CpuOnly => &mut row.cpu_only,
            PlayerFlag::SharedLos => &mut row.shared_los,
            PlayerFlag::Ai(i) => &mut row.ai[i],
        }
    }

    pub(crate) fn origin(self) -> (usize, usize) {
        let left = match self.flag {
            PlayerFlag::CpuOnly => 519,
            PlayerFlag::SharedLos => 574,
            PlayerFlag::Ai(k) => 182 + 50 * k,
        };
        (left, if self.row == 0 { 74 } else { 130 + (self.row - 1) * 26 })
    }
}

/// Cap edits stay as text until the page is applied, including empty and leading-zero drafts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RowResources {
    caps: [std::sync::Arc<str>; 5],
    shown: bool,
}

impl Default for RowResources {
    fn default() -> Self {
        let initial = std::sync::Arc::<str>::from("1000");
        Self { caps: std::array::from_fn(|_| initial.clone()), shown: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlayerResource {
    row: usize,
    column: usize,
}

impl PlayerResource {
    // AddChar reads at most six input characters. Dropped non-digits still consume one position.
    fn text(input: &str) -> std::sync::Arc<str> {
        input.chars().take_while(|&c| c != '\0').take(6).filter(char::is_ascii_digit).collect::<String>().into()
    }

    pub(crate) fn by_id(id: u32) -> Option<Self> {
        if (400..405).contains(&id) {
            return Some(Self { row: 0, column: (id - 400) as usize });
        }
        let offset = id.checked_sub(419)?;
        (offset < 16 * 24 && offset % 24 < 5)
            .then_some(Self { row: 1 + (offset / 24) as usize, column: (offset % 24) as usize })
    }

    pub(crate) fn read(self, rows: &[RowResources; 17]) -> (bool, &str) {
        let row = &rows[self.row];
        (row.shown, &row.caps[self.column])
    }

    pub(crate) fn edit(self, rows: &mut [RowResources; 17], text: &str) {
        rows[self.row].caps[self.column] = Self::text(text);
    }

    pub(crate) fn origin(self) -> (usize, usize) {
        (145 + 55 * self.column, if self.row == 0 { 74 } else { 130 + (self.row - 1) * 26 })
    }
}

/// The title is localized independently from the editable name saved with the scenario.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PlayerIdentity {
    pub title_shown: bool,
    pub name_shown: bool,
    pub color: u32,
    name: std::sync::Arc<[u8]>,
}

impl PlayerIdentity {
    pub(crate) fn color_row(id: u32) -> Option<usize> {
        let offset = id.checked_sub(428)?;
        (offset < 16 * 24 && offset.is_multiple_of(24)).then_some(1 + (offset / 24) as usize)
    }

    fn set_color(&mut self, index: i32) {
        self.color = match index {
            -1 => 15,
            0..16 => index as u32,
            _ => 0,
        };
    }

    pub(crate) fn cycle_color(&mut self, back: bool) {
        self.set_color(self.color as i32 + if back { -1 } else { 1 });
    }

    pub(crate) fn rgb(&self) -> [f32; 3] {
        let mut rgb = [0.0; 3];
        ee_data::tables::ee_data_player_color(self.color as usize, 0, &mut rgb);
        rgb
    }

    pub(crate) fn name_row(id: u32) -> Option<usize> {
        let offset = id.checked_sub(427)?;
        (offset < 16 * 24 && offset.is_multiple_of(24)).then_some(1 + (offset / 24) as usize)
    }

    /// Each title occupies its own logical slot but shares the ID 0x13d. The last title wins by ID.
    pub(crate) fn title_row(logical_id: u32) -> Option<usize> {
        let offset = logical_id.checked_sub(418)?;
        (offset < 16 * 24 && offset.is_multiple_of(24)).then_some(1 + (offset / 24) as usize)
    }

    pub(crate) fn title(player: usize, mut string: impl FnMut(u32) -> String) -> String {
        if player == 1 {
            string(EE_SCREENS_SEPL_IDS_SE_HUMAN)
        } else {
            format!("{} {player}", string(EE_SCREENS_SEPL_IDS_SE_PLAYER))
        }
    }

    pub(crate) fn text(&self) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(&self.name)
    }

    pub(crate) fn edit(&mut self, name: &[u8]) {
        let name = name.split(|&b| b == 0).next().unwrap_or_default();
        let n = ee_base::plat_core::utf8::bytes_of_chars(name, 50);
        self.name = name[..n].into();
    }
}

/// A player row (`EESEPlayerRow`): row 0 edits all players (no title, name, colour, CPU-only or shared LOS).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Row {
    player: usize,
}

/// One shared stance per unordered pair. A cell stays blank until loaded or clicked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PairStance {
    pub allies: bool,
    pub drawn: bool,
}

impl PairStance {
    pub(crate) fn help(self) -> i32 {
        use crate::screens::editor_seplx::*;
        if self.allies {
            EE_SCREENS_SEPX_IDS_PLAYERS_CURRENTLY_ALLIES
        } else {
            EE_SCREENS_SEPX_IDS_PLAYERS_CURRENTLY_ENEMIES
        }
    }
}

pub(crate) const DIPLOMACY_FIRST: u32 = 1245;
const PAIRS: usize = 120;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiplomacyGrid {
    pub(crate) first_slot: Option<u32>,
    pub(crate) names: std::sync::Arc<[String; 15]>,
    pairs: [PairStance; PAIRS],
    pub(crate) hovered: Option<u32>,
}

impl Default for DiplomacyGrid {
    fn default() -> Self {
        Self { first_slot: None, names: Default::default(), pairs: [PairStance::default(); PAIRS], hovered: None }
    }
}

impl DiplomacyGrid {
    pub(crate) fn label_at(&self, slot: u32) -> Option<u32> {
        let index = slot.checked_sub(self.first_slot?.checked_sub(45)?)?;
        (index < 45).then(|| 1200 + index)
    }

    pub(crate) fn label(&self, id: u32, count: u32) -> Option<(String, bool, [u32; 4])> {
        match id {
            1200..=1214 => {
                let column = id - 1200;
                let x = 299 + 25 * column;
                Some(((column + 2).to_string(), column + 1 < count, [x, 100, x + 22, 122]))
            }
            1215..=1244 => {
                let row = (id - 1215) / 2;
                let y = 125 + 25 * row;
                let shown = row + 1 < count;
                Some(if id % 2 == 1 {
                    ((row + 1).to_string(), shown, [249, y, 271, y + 22])
                } else {
                    (self.names[row as usize].clone(), shown, [7, y, 131, y + 22])
                })
            }
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn hide_sprites_for_test(&mut self) {
        for pair in &mut self.pairs {
            pair.drawn = false;
        }
    }

    pub(crate) fn control_at(&self, slot: u32) -> Option<u32> {
        let index = slot.checked_sub(self.first_slot?)?;
        (index < PAIRS as u32).then(|| DIPLOMACY_FIRST + index)
    }

    pub(crate) fn stance(&self, control: u32) -> Option<PairStance> {
        self.pairs.get(control.checked_sub(DIPLOMACY_FIRST)? as usize).copied()
    }

    pub(crate) fn toggle(&mut self, control: u32) -> Option<PairStance> {
        let pair = self.pairs.get_mut(control.checked_sub(DIPLOMACY_FIRST)? as usize)?;
        pair.allies = !pair.allies;
        pair.drawn = true;
        Some(*pair)
    }

    pub(crate) fn position(control: u32) -> Option<(u32, u32)> {
        let k = control.checked_sub(DIPLOMACY_FIRST)?;
        let row = (1..16).find(|&r| k < pair_index(r + 1))?;
        Some((row, row + 1 + k - pair_index(row)))
    }

    pub(crate) fn hit(x: i32, y: i32, count: u32) -> Option<u32> {
        let x = (x as u32).checked_sub(274)?;
        let y = (y as u32).checked_sub(125)?;
        let (row, col) = (1 + y / 25, 1 + x / 25);
        (x % 25 < 23 && y % 25 < 23 && row < col && col <= count.min(16))
            .then(|| DIPLOMACY_FIRST + pair_index(row) + col - row - 1)
    }
}

/// The player tab (`EESEPlayerScreen`).
#[derive(Debug, Default)]
pub struct Players {
    model: crate::screens::editor_form::SharedEditorModel,
    pub rows: [Row; 17],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PlayerUpdates {
    // A change reloads epoch media. Some changes also require the entire tech tree.
    reloads: [Option<bool>; 17],
    redraw_minimap: bool,
}

pub(crate) fn call<H: SeplHost + ?Sized>(h: &mut H, op: u32, p: [usize; 3], ints: [i32; 4]) -> i32 {
    let (mut i, mut f) = (ints, [0.0f32; 4]);
    h.op(op, p, &mut i, &mut f)
}

pub(crate) fn player_get<H: SeplHost + ?Sized>(h: &mut H, player: u32, value: i32, arg: i32) -> i32 {
    call(h, EE_SCREENS_SEPL_OP_PLAYER_GET, [0; 3], [player as i32, value, arg, 0])
}

pub(crate) fn player_set<H: SeplHost + ?Sized>(h: &mut H, player: u32, value: i32, arg: i32, to: i32) {
    call(h, EE_SCREENS_SEPL_OP_PLAYER_SET, [0; 3], [player as i32, value, arg, to]);
}

pub(crate) fn num_players<H: SeplHost + ?Sized>(h: &mut H) -> u32 {
    call(h, EE_SCREENS_SEPL_OP_NUM_PLAYERS, [0; 3], [0; 4]) as u32
}

pub(crate) fn player_exists<H: SeplHost + ?Sized>(h: &mut H, player: u32) -> bool {
    call(h, EE_SCREENS_SEPL_OP_PLAYER_EXISTS, [0; 3], [player as i32, 0, 0, 0]) != 0
}

/// Iced draws the player and technology headings. Preserve their logical form positions
/// for scripts that address controls by index. Group changes leave the last player page intact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PlayerHeadings {
    players: Option<u32>,
    tech: Option<u32>,
    game: Option<u32>,
    page: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlayerHeading {
    pub id: u32,
    pub string: u32,
    pub group: i32,
    pub shown: bool,
    pub rect: [u32; 4],
    pub font_height: u32,
}

impl PlayerHeadings {
    const PLAYERS: u32 = 25;
    const ROW_SLOTS: u32 = 18 + 16 * 24;
    const TECH: u32 = 4;

    /// Row controls reserve an index for each ID, including the reused player title.
    pub(crate) fn player_row_id(self, slot: u32) -> Option<u32> {
        let offset = slot.checked_sub(self.players? + Self::PLAYERS + 2)?;
        (offset < Self::ROW_SLOTS).then(|| 400 + offset)
    }

    pub(crate) fn is_max_players(self, slot: u32) -> bool {
        self.players.is_some_and(|first| slot.checked_sub(first) == Some(Self::PLAYERS))
    }

    pub(crate) fn is_set_all(self, slot: u32) -> bool {
        self.players.is_some_and(|first| slot.checked_sub(first) == Some(Self::PLAYERS + 1))
    }

    pub(crate) fn is_display_epochs(self, slot: u32) -> bool {
        let offset = Self::TECH + TechFilter::ALL.len() as u32 + 2 + TechArrow::ALL.len() as u32;
        self.tech.is_some_and(|first| slot.checked_sub(first) == Some(offset))
    }

    pub(crate) fn tech_side_at(self, slot: u32) -> Option<tech::Side> {
        let first = self.tech? + Self::TECH + TechFilter::ALL.len() as u32;
        if first == slot {
            Some(tech::Side::Enabled)
        } else if first + 1 + TechArrow::ALL.len() as u32 == slot {
            Some(tech::Side::Disabled)
        } else {
            None
        }
    }

    pub(crate) fn tech_arrow_at(self, slot: u32) -> Option<TechArrow> {
        // The enabling list follows the four headings and four filters.
        let first = self.tech? + Self::TECH + TechFilter::ALL.len() as u32 + 1;
        TechArrow::ALL.get(slot.checked_sub(first)? as usize).copied()
    }

    pub(crate) fn tech_filter_at(self, slot: u32) -> Option<TechFilter> {
        let index = slot.checked_sub(self.tech?)?.checked_sub(Self::TECH)?;
        TechFilter::ALL.get(index as usize).copied()
    }

    pub(crate) fn tab_at(self, slot: u32) -> Option<PlayerPage> {
        let first = self.tech?.checked_sub(PlayerPage::ALL.len() as u32)?;
        PlayerPage::ALL.get(slot.checked_sub(first)? as usize).copied()
    }

    pub(crate) fn at(self, slot: u32) -> Option<PlayerHeading> {
        if let Some(offset @ 0..=1) = self.game.and_then(|first| slot.checked_sub(first)) {
            let (id, string, rect) = if offset == 0 {
                (0x17a, EE_SCREENS_SEPL_IDS_MUTUAL_DIPLOMACY_SETTINGS, [7, 50, 561, 74])
            } else {
                (0x17b, EE_SCREENS_SEPL_IDS_GAME_OPTIONS, [600, 50, 774, 74])
            };
            return Some(PlayerHeading { id, string, rect, group: 8, shown: true, font_height: 20 });
        }
        let (id, string, x, y, width, group, shown) = match slot.checked_sub(self.players?)? {
            0 => (0x12e, EE_SCREENS_SEPL_IDS_LOBBY_RESOURCES, 145, 25, 290, 4, self.page == EE_SCREENS_SEPL_PAGE1),
            1 => (0x15b, EE_SCREENS_SEPL_IDS_MAX_PLAYERS, 5, 25, 125, 4, true),
            n @ 2..=6 => {
                let i = n - 2;
                (
                    0x12f + i,
                    EE_SCREENS_SEPL_IDS_RESOURCE_NAME_FIRST + i,
                    145 + i * 55,
                    50,
                    55,
                    4,
                    self.page == EE_SCREENS_SEPL_PAGE1,
                )
            }
            7 => (0x13b, EE_SCREENS_SEPL_IDS_START_EPOCH, 440, 50, 175, 4, self.page == EE_SCREENS_SEPL_PAGE1),
            8 => (0x16b, EE_SCREENS_SEPL_IDS_END_EPOCH, 620, 50, 175, 4, self.page == EE_SCREENS_SEPL_PAGE1),
            n @ 9..=12 => {
                let i = n - 9;
                (0x16c + i, IDS_CPU + i, 505 + i / 2 * 55, 25 + i % 2 * 25, 48, 4, self.page == EE_SCREENS_SEPL_PAGE2)
            }
            13 => (0x13e, EE_SCREENS_SEPL_IDS_SE_CIVILIZATION, 325, 50, 175, 4, self.page == EE_SCREENS_SEPL_PAGE2),
            14 => (0x13f, EE_SCREENS_SEPL_IDS_SE_PLAYER, 145, 50, 175, 4, self.page == EE_SCREENS_SEPL_PAGE2),
            n @ 15..=23 => {
                let i = n - 15;
                let (x, y, width) = if i == 8 { (570, 50, 175) } else { (158 + 50 * i, 50 - i % 2 * 25, 75) };
                (0x171 + i, EE_SCREENS_SEPL_IDS_SE_ACTIVE + i, x, y, width, 4, self.page == EE_SCREENS_SEPL_AI_SETTINGS)
            }
            24 => (0x143, EE_SCREENS_SEPL_IDS_ALL_PLAYERS, 5, 74, 100, 4, true),
            _ => match slot.checked_sub(self.tech?)? {
                0 => (0x145, EE_SCREENS_SEPL_IDS_SE_PLAYER, 5, 50, 140, 5, true),
                1 => (0x146, EE_SCREENS_SEPL_IDS_UNIT_TYPES, 5, 200, 140, 5, true),
                2 => (0x147, EE_SCREENS_SEPL_IDS_ENABLE_TECHNOLOGIES, 245, 50, 250, 5, true),
                3 => (0x148, EE_SCREENS_SEPL_IDS_DISABLE_TECHNOLOGIES, 545, 50, 250, 5, true),
                _ => return None,
            },
        };
        // Build/Repair uses the small font inside the same 16px row.
        let font_height = if id == 0x175 { 11 } else { 16 };
        Some(PlayerHeading { id, string, group, shown, rect: [x, y, x + width - 1, y + 15], font_height })
    }

    pub(crate) fn by_id(self, id: u32) -> Option<PlayerHeading> {
        let first = self.players?;
        let tech = self.tech?;
        (first..first + Self::PLAYERS)
            .chain(tech..tech + Self::TECH)
            .chain(self.game.into_iter().flat_map(|i| i..i + 2))
            .filter_map(|slot| self.at(slot))
            .find(|h| h.id == id)
    }
}

/// The first diplomacy button of a player (the upper triangle packed row by row; `PairIndex`).
pub fn pair_index(player: u32) -> u32 {
    let remaining = 16u32.wrapping_sub(player);
    120u32.wrapping_sub((remaining.wrapping_add(1).wrapping_mul(remaining) as f32 * 0.5f32) as u32)
}

impl Players {
    /// `EESEPlayerScreen`'s constructor on the form: the player pages' controls, the tech tree page's, the game
    /// options page's (ids from 1200); `index` is the form's next control index (advanced).
    pub(crate) fn new<H: SeplHost + ?Sized>(
        h: &mut H,
        index: &mut u32,
        model: crate::screens::editor_form::SharedEditorModel,
    ) -> Players {
        let mut rules = [0i32; 4];
        h.op(EE_SCREENS_SEPL_OP_UNIT_LIMIT_RULES, [0; 3], &mut rules, &mut [0.0; 4]);
        {
            let mut state = model.lock();
            state.player_page = PlayerPage::Resources;
            state.player_epochs[0].load(0, 14);
            for (player, identity) in state.player_identities.iter_mut().enumerate() {
                identity.color = player as u32;
            }
            for (player, row) in state.player_checks.iter_mut().enumerate() {
                row.citizens = options::PlayerSlider::citizens(player);
            }
            // Preserve logical slots for the replay protocol. No native controls are made.
            let players = *index;
            let tech = players + PlayerHeadings::PLAYERS + 2 + PlayerHeadings::ROW_SLOTS + PlayerPage::ALL.len() as u32;
            let grid =
                tech + PlayerHeadings::TECH + TechFilter::ALL.len() as u32 + 2 + TechArrow::ALL.len() as u32 + 1 + 45;
            let game = grid + PAIRS as u32;
            state.player_headings =
                PlayerHeadings { players: Some(players), tech: Some(tech), game: Some(game), ..Default::default() };
            state.diplomacy.first_slot = Some(grid);
            state.game_options = GameOptions::new(game + 2, rules);
            *index = game + 2 + GameOptions::SLOTS;
        }
        Players { model, rows: std::array::from_fn(|player| Row { player }) }
    }
}

fn is_computer<H: SeplHost + ?Sized>(h: &mut H, player: u32) -> bool {
    call(h, EE_SCREENS_SEPL_OP_IS_COMPUTER, [0; 3], [player as i32, 0, 0, 0]) != 0
}

fn world_get<H: SeplHost + ?Sized>(h: &mut H, what: i32) -> i32 {
    call(h, EE_SCREENS_SEPL_OP_WORLD_GET, [0; 3], [what, 0, 0, 0])
}

fn world_set<H: SeplHost + ?Sized>(h: &mut H, what: i32, to: i32) {
    call(h, EE_SCREENS_SEPL_OP_WORLD_SET, [0; 3], [what, to, 0, 0]);
}

/// u32::MAX: a combo box with no selection (`UIsNone32`).
pub(crate) const NONE: u32 = u32::MAX;

impl Row {
    /// `Hide`: every control hidden.
    fn hide(&self, model: &SharedEditorModel) {
        {
            let mut state = model.lock();
            state.player_resources[self.player].shown = false;
            state.player_epochs[self.player].shown = false;
            state.player_engines[self.player].shown = false;
            state.player_civs[self.player].shown = false;
            state.player_identities[self.player].title_shown = false;
            state.player_identities[self.player].name_shown = false;
            let flags = &mut state.player_checks[self.player];
            flags.show_cpu = false;
            flags.show_los = false;
            flags.show_ai = false;
        }
    }

    /// `Show`: the controls of a page (epochs, colour, resource caps; civilization, name, shared LOS and computer
    /// players' CPU-only; computer players' AI settings).
    fn show<H: SeplHost + ?Sized>(&self, h: &mut H, page: u32, model: &SharedEditorModel) {
        let player = self.player as u32;
        let exists = player > 0 && player_exists(h, player);
        self.hide(model);
        if player > 0 {
            let identity = &mut model.lock().player_identities[self.player];
            identity.title_shown =
                matches!(page, EE_SCREENS_SEPL_PAGE1 | EE_SCREENS_SEPL_PAGE2 | EE_SCREENS_SEPL_AI_SETTINGS);
            identity.name_shown = page == EE_SCREENS_SEPL_PAGE2;
        }
        match page {
            EE_SCREENS_SEPL_PAGE1 => {
                let mut state = model.lock();
                state.player_resources[self.player].shown = true;
                state.player_epochs[self.player].shown = true;
            }
            EE_SCREENS_SEPL_PAGE2 => {
                model.lock().player_civs[self.player].shown = true;
                if !exists {
                    return;
                }
                model.lock().player_checks[self.player].show_los = true;
                if !is_computer(h, player) {
                    return;
                }
                model.lock().player_checks[self.player].show_cpu = true;
                model.lock().player_engines[self.player].shown = true;
            }
            EE_SCREENS_SEPL_AI_SETTINGS => {
                if exists && !is_computer(h, player) {
                    return;
                }
                model.lock().player_checks[self.player].show_ai = true;
            }
            _ => {}
        }
    }

    /// `CopyFrom`: another row's settings into this row's shown controls.
    fn copy_from(&self, from: &Row, model: &SharedEditorModel) {
        {
            let mut state = model.lock();
            if state.player_civs[self.player].shown {
                let source = &state.player_civs[from.player];
                if source.to_save().is_some() {
                    let index = source.index() as u32;
                    state.player_civs[self.player].select(index);
                }
            }
            if self.player != 0 && from.player != 0 {
                state.player_identities[self.player].name = state.player_identities[from.player].name.clone();
                if state.player_identities[self.player].title_shown {
                    state.player_identities[self.player].color = state.player_identities[from.player].color;
                }
                if state.player_engines[self.player].shown {
                    if let Some(choice) = state.player_engines[from.player].to_save() {
                        state.player_engines[self.player].select(choice);
                    }
                }
            }
            let source_epochs = state.player_epochs[from.player];
            state.player_epochs[self.player].copy_shown(source_epochs);
            if state.player_resources[self.player].shown {
                state.player_resources[self.player].caps = state.player_resources[from.player].caps.clone();
            }
            let rows = &mut state.player_checks;
            let source = rows[from.player];
            let target = &mut rows[self.player];
            if from.player != 0 && target.show_cpu {
                target.cpu_only = source.cpu_only;
            }
            if from.player != 0 && target.show_los {
                target.shared_los = source.shared_los;
            }
            if target.show_ai {
                target.ai = source.ai;
                target.citizens.set(source.citizens.value);
            }
        }
    }

    /// `Load`: the civilizations; for a player its caps, colour, flags, epochs, name, civilization and AI.
    fn load<H: SeplHost + ?Sized>(&self, h: &mut H, model: &SharedEditorModel) {
        let player = self.player as u32;
        if player == 0 {
            return;
        }
        let caps = std::array::from_fn(|i| {
            let cap = player_get(h, player, EE_SCREENS_SEPL_PV_CAP, i as i32 + 2);
            PlayerResource::text(&(cap as u32).to_string())
        });
        model.lock().player_resources[self.player].caps = caps;
        let c = player_get(h, player, EE_SCREENS_SEPL_PV_OPTIONS_COLOR, 0);
        model.lock().player_identities[self.player].set_color(c);
        let cpu = player_get(h, player, EE_SCREENS_SEPL_PV_OPTIONS_CPU, 0) != 0;
        model.lock().player_checks[self.player].cpu_only = cpu;
        let los = player_get(h, player, EE_SCREENS_SEPL_PV_SHARED_LOS, 0) != 0;
        model.lock().player_checks[self.player].shared_los = los;
        let start = player_get(h, player, EE_SCREENS_SEPL_PV_CURRENT_EPOCH, 0);
        let end = player_get(h, player, EE_SCREENS_SEPL_PV_END_EPOCH, 0);
        model.lock().player_epochs[self.player].load(start as u32, end as u32);
        let name = h.player_name(player);
        model.lock().player_identities[self.player].edit(&name);
        let count = h.engine_count();
        let engine = player_get(h, player, EE_SCREENS_SEPL_PV_OPTIONS_ENGINE, 0) as u32;
        model.lock().player_engines[self.player].load(engine, count);
        if !is_computer(h, player) {
            return;
        }
        for k in 0..EE_SCREENS_SEPL_AI_COUNT {
            let on = player_get(h, player, EE_SCREENS_SEPL_PV_AI, k as i32) != 0;
            model.lock().player_checks[self.player].ai[k] = on;
        }
        let (mut i, mut f) = ([player as i32, EE_SCREENS_SEPL_PV_CITIZENS, 0, 0], [0.0f32; 4]);
        h.op(EE_SCREENS_SEPL_OP_PLAYER_GET, [0; 3], &mut i, &mut f);
        // (long)(percentage * 100 + 0.0001): two f32 operations, truncated
        model.lock().player_checks[self.player].citizens.set((f[0] * 100.0f32 + 0.0001f32) as i32);
    }
}

impl Players {
    /// `Load`: the players' names and pairs' stances (enemies if either side is), the options.
    fn load_options<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let model = &self.model;
        let n = num_players(h).min(17);
        let mut pairs = [PairStance::default(); PAIRS];
        let mut names = core::array::from_fn(|_| String::new());
        for i in 1..n {
            let start = pair_index(i);
            if i + 1 < n {
                names[i as usize - 1] = h.diplomacy_name(i);
            }
            for j in i + 1..n {
                let index = start.wrapping_add(j).wrapping_sub(i).wrapping_sub(1) as usize;
                let a = call(h, EE_SCREENS_SEPL_OP_ENEMY, [0; 3], [i as i32, j as i32, 0, 0]);
                let b = call(h, EE_SCREENS_SEPL_OP_ENEMY, [0; 3], [j as i32, i as i32, 0, 0]);
                pairs[index] = PairStance { allies: a == 0 && b == 0, drawn: true };
            }
        }
        {
            let mut model = model.lock();
            model.diplomacy.pairs = pairs;
            model.diplomacy.names = std::sync::Arc::new(names);
        }
        let population = world_get(h, EE_SCREENS_SEPL_WORLD_POPULATION);
        let wonders = world_get(h, EE_SCREENS_SEPL_WORLD_WONDERS);
        let checks = [
            EE_SCREENS_SEPL_WORLD_VICTORY,
            EE_SCREENS_SEPL_WORLD_TEAMS,
            EE_SCREENS_SEPL_WORLD_CHEATS,
            EE_SCREENS_SEPL_WORLD_IMPROVEMENTS,
            EE_SCREENS_SEPL_WORLD_CARBON,
        ]
        .map(|what| world_get(h, what) != 0);
        let options = &mut model.lock().game_options;
        options.population.set(population);
        options.wonders.set(wonders);
        options.checks = checks;
    }

    /// `Save`: each existing pair's stance both ways; with a player 0, the options to the world (most also to its
    /// game options).
    fn save_options<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let (grid, options) = {
            let model = self.model.lock();
            (model.diplomacy.clone(), model.game_options)
        };
        for i in 1..=16u32 {
            if !player_exists(h, i) {
                continue;
            }
            let start = pair_index(i);
            for j in i + 1..=16u32 {
                if !player_exists(h, j) {
                    continue;
                }
                let state = i32::from(!grid.pairs[(start + j - i - 1) as usize].allies);
                call(h, EE_SCREENS_SEPL_OP_SET_STANCE, [0; 3], [i as i32, j as i32, state, 0]);
                call(h, EE_SCREENS_SEPL_OP_SET_STANCE, [0; 3], [j as i32, i as i32, state, 0]);
            }
        }
        if !player_exists(h, 0) {
            return;
        }
        let v = options.population.value;
        world_set(h, EE_SCREENS_SEPL_WORLD_POPULATION, v);
        world_set(h, EE_SCREENS_SEPL_WORLD_OPT_UNIT_LIMIT, v);
        let v = options.wonders.value;
        world_set(h, EE_SCREENS_SEPL_WORLD_WONDERS, v);
        world_set(h, EE_SCREENS_SEPL_WORLD_OPT_WONDERS, v);
        let pairs = [
            (EE_SCREENS_SEPL_WORLD_VICTORY, EE_SCREENS_SEPL_WORLD_OPT_VICTORY),
            (EE_SCREENS_SEPL_WORLD_TEAMS, EE_SCREENS_SEPL_WORLD_OPT_TEAMS),
            (EE_SCREENS_SEPL_WORLD_CHEATS, EE_SCREENS_SEPL_WORLD_OPT_CHEATS),
            (EE_SCREENS_SEPL_WORLD_IMPROVEMENTS, 0),
            (EE_SCREENS_SEPL_WORLD_CARBON, 0),
        ];
        for (k, (world, option)) in pairs.into_iter().enumerate() {
            let on = options.checks[k] as i32;
            world_set(h, world, on);
            if option != 0 {
                world_set(h, option, on);
            }
        }
    }

    /// `SetPlayerCount`: rows 1..count shown on the page and the rest hidden, the player combo refilled (Human,
    /// Player 2, ...), the diplomacy grid, and the world's player count posted as count + 1.
    pub fn set_player_count<H: SeplHost + ?Sized>(&self, h: &mut H, count: u32) {
        let page = self.model.lock().player_page as u32;
        for i in 1..=count.min(16) {
            self.rows[i as usize].show(h, page, &self.model);
        }
        self.model.lock().player_selector.reset(count);
        h.player_changed();
        for i in count.wrapping_add(1)..=16 {
            self.rows[i as usize].hide(&self.model);
        }
        call(h, EE_SCREENS_SEPL_OP_POST_PLAYER_COUNT, [0; 3], [count.wrapping_add(1) as i32, 0, 0, 0]);
    }

    /// The rows 0..=count shown on a page, the rest hidden.
    fn show_rows<H: SeplHost + ?Sized>(&self, h: &mut H, page: u32, count: u32) {
        let mut i = 0u32;
        loop {
            self.rows[i as usize].show(h, page, &self.model);
            i += 1;
            if i > count || i > 16 {
                break;
            }
        }
        for i in count.wrapping_add(1)..=16 {
            self.rows[i as usize].hide(&self.model);
        }
    }

    /// Refresh the first page, the player limit and the current number of active
    /// players, the tech type lists.
    pub fn refresh<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.model.lock().player_headings.page = EE_SCREENS_SEPL_PAGE1;
        let limit = num_players(h).saturating_sub(1).clamp(2, 16);
        let max = call(h, EE_SCREENS_SEPL_OP_MAX_PLAYERS, [0; 3], [0; 4]) as u32;
        let count = max.saturating_sub(1).clamp(2, limit);
        self.model.lock().player_counts = PlayerCounts { limit, selected: (count > 2).then_some((count - 2) as usize) };
        self.show_rows(h, EE_SCREENS_SEPL_PAGE1, 2);
        self.set_player_count(h, count);
        self.build_tech_type_lists(h);
    }

    /// `Load`: refreshed, every player's row and the game options page loaded from the world.
    pub fn load<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.refresh(h);
        let n = num_players(h);
        let catalog = h.civilizations();
        for i in 0..n.min(17) {
            let file = if i == 0 { Vec::new() } else { h.civilization(i) };
            self.model.lock().player_civs[i as usize].load(catalog.clone(), &file);
            self.rows[i as usize].load(h, &self.model);
        }
        self.load_options(h);
    }

    /// Reenter on the resources page, even when the previous visit ended on another page.
    pub fn enter<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.select_page(h, PlayerPage::Resources);
        self.model.lock().player_selector.origin = [5, 74];
    }

    /// Hide the player selector and store edits before leaving the tab.
    pub fn leave<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.model.lock().player_selector.visible = false;
        self.store(h);
    }

    pub(crate) fn choose_count<H: SeplHost + ?Sized>(&self, h: &mut H, count: u32) {
        {
            let mut model = self.model.lock();
            if !(2..=model.player_counts.limit).contains(&count) {
                return;
            }
            model.player_counts.selected = Some((count - 2) as usize);
        }
        self.set_player_count(h, count);
    }

    /// Current player count, excluding Gaia.
    pub fn player_count(&self) -> u32 {
        self.model.lock().player_counts.count()
    }

    /// `MarkPlayerChanged`: changed, and needing a full tech tree reload when `refresh`.
    pub fn mark_changed(&self, player: u32, refresh: bool) {
        let mut model = self.model.lock();
        if let Some(pending) = model.player_updates.reloads.get_mut(player as usize) {
            *pending = Some(refresh || pending.unwrap_or_default());
        }
    }

    /// `Store`: the rows' epochs saved, all settings applied, each changed player's epoch media and tech tree
    /// reloaded by the load thread, the mini-map redrawn after a colour change.
    pub fn store<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let count = self.player_count() + 1;
        for i in 1..count.min(17) {
            self.save_row(h, i);
        }
        self.apply_player_settings(h);
        let post = |h: &mut H, message: i32, player: usize, value: i32| {
            call(h, EE_SCREENS_SEPL_OP_LOAD_THREAD, [0; 3], [message, player as i32, value, 0]);
        };
        // A callback can mark another change while the work is being posted.
        // Take only this batch and never keep the model lock while calling the host.
        let updates = std::mem::take(&mut self.model.lock().player_updates);
        for message in [406, 403, 407] {
            for (i, &reload) in updates.reloads.iter().enumerate() {
                if let Some(full) = reload {
                    post(h, message, i, i32::from(message == 403 && full));
                }
            }
        }
        if updates.redraw_minimap {
            call(h, EE_SCREENS_SEPL_OP_MINIMAP_REDRAW, [0; 3], [0; 4]);
        }
    }

    /// `EESEPlayerRow::Save`: row `player`'s epochs to its tech tree, the player marked changed if the start moved.
    fn save_row<H: SeplHost + ?Sized>(&self, h: &mut H, player: u32) {
        let range = self.model.lock().player_epochs[player as usize];
        let (start, end) = (range.start, range.end);
        if start != player_get(h, player, EE_SCREENS_SEPL_PV_CURRENT_EPOCH, 0) as u32 {
            self.mark_changed(player, true);
        }
        call(h, EE_SCREENS_SEPL_OP_EPOCH_RANGE, [0; 3], [player as i32, start as i32, end as i32, 0]);
    }

    /// `EESEPlayerRow::ApplySettings`: row `player` to its player.
    fn apply_row<H: SeplHost + ?Sized>(&self, h: &mut H, player: u32) {
        let row = &self.rows[player as usize];
        let caps = self.model.lock().player_resources[row.player]
            .caps
            .each_ref()
            .map(|text| crate::screens::hud_direct::atoi(text.as_bytes()));
        for (i, v) in caps.into_iter().enumerate() {
            player_set(h, player, EE_SCREENS_SEPL_PV_CAP, i as i32 + 2, v);
        }
        let c = self.model.lock().player_identities[row.player].color as i32;
        if call(h, EE_SCREENS_SEPL_OP_APPLY_COLOR, [0; 3], [player as i32, c, 0, 0]) != 0 {
            self.model.lock().player_updates.redraw_minimap = true;
        }
        player_set(h, player, EE_SCREENS_SEPL_PV_OPTIONS_COLOR, 0, c);
        let flags = self.model.lock().player_checks[row.player];
        let cpu = i32::from(flags.cpu_only);
        player_set(h, player, EE_SCREENS_SEPL_PV_OPTIONS_CPU, 0, cpu);
        let engine = self.model.lock().player_engines[row.player].to_save();
        if let Some(engine) = engine {
            player_set(h, player, EE_SCREENS_SEPL_PV_OPTIONS_ENGINE, 0, engine as i32);
        }
        let name = self.model.lock().player_identities[row.player].name.clone();
        h.set_player_name(player, &name);
        let los = i32::from(flags.shared_los);
        player_set(h, player, EE_SCREENS_SEPL_PV_SHARED_LOS, 0, los);
        let civ = self.model.lock().player_civs[row.player].clone();
        let changed = h.apply_civilization(player, civ.to_save());
        if is_computer(h, player) {
            for k in 0..EE_SCREENS_SEPL_AI_COUNT {
                let on = i32::from(flags.ai[k]);
                player_set(h, player, EE_SCREENS_SEPL_PV_AI, k as i32, on);
            }
            let v = flags.citizens.value;
            player_set(h, player, EE_SCREENS_SEPL_PV_CITIZENS, 0, v);
            if let Some(engine) = engine {
                call(h, EE_SCREENS_SEPL_OP_APPLY_ENGINE, [0; 3], [player as i32, engine as i32, 0, 0]);
            }
        }
        if changed {
            let id = player_get(h, player, EE_SCREENS_SEPL_PV_ID, 0);
            self.mark_changed(id as u32, false);
        }
    }

    /// `CopyFirstPlayerToAll`: the all-players row into every player's row.
    pub fn copy_first_to_all<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let n = num_players(h);
        for i in 1..n.min(17) {
            self.rows[i as usize].copy_from(&self.rows[0], &self.model);
        }
    }

    /// `ApplyPlayerSettings`: every existing player's row and the game options page to the world, the mini-map
    /// recoloured.
    pub fn apply_player_settings<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let n = num_players(h);
        for i in 1..n.min(17) {
            if player_exists(h, i) {
                self.apply_row(h, i);
            }
        }
        self.save_options(h);
        call(h, EE_SCREENS_SEPL_OP_MINIMAP_RECOLOR, [0; 3], [0; 4]);
    }

    /// `BuildTechTypeLists`: the tech tree sorted into the four lists, the tech lists refilled.
    pub fn build_tech_type_lists<H: SeplHost + ?Sized>(&self, h: &mut H) {
        call(h, EE_SCREENS_SEPL_OP_TECH_TYPES, [0; 3], [0; 4]);
        self.fill_tech_lists(h);
    }

    /// `FillTechLists`: both tech lists for the chosen player and the checked unit type (units, buildings, heroes,
    /// else technologies).
    pub fn fill_tech_lists<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.update_lists(h, false);
    }

    pub fn rebuild_tech_lists<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.update_lists(h, true);
    }

    fn update_lists<H: SeplHost + ?Sized>(&self, h: &mut H, rebuild: bool) {
        let request = {
            let model = self.model.lock();
            tech::Request {
                filter: model.tech_filter,
                player: model.player_selector.index() as u32 + 1,
                by_epoch: model.display_epochs,
                rebuild: rebuild.then(|| model.tech_lists.clone()),
            }
        };
        let lists = h.technology_lists(request);
        self.model.lock().tech_lists = lists;
    }

    /// Keep the last player headings and rows while Tech or Options is visible.
    pub fn select_page<H: SeplHost + ?Sized>(&self, h: &mut H, page: PlayerPage) {
        let count = {
            let mut model = self.model.lock();
            if model.player_page == page {
                return;
            }
            model.player_page = page;
            model.player_selector.visible = page == PlayerPage::Tech;
            if matches!(page, PlayerPage::Tech | PlayerPage::Options) {
                return;
            }
            model.player_headings.page = page as u32;
            model.player_counts.count()
        };
        self.show_rows(h, page as u32, count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Rec {
        log: Vec<(u32, [usize; 3], [i32; 4])>,
        players: u32,
        computer: bool,
        current_epoch: i32,
        engines: [i32; 17],
        on_post: Option<std::sync::Arc<Players>>,
        names: std::collections::HashMap<u32, Vec<u8>>,
    }

    impl SeplHost for Rec {
        fn engine_count(&mut self) -> u32 {
            5
        }

        fn player_name(&mut self, player: u32) -> Vec<u8> {
            self.names.get(&player).cloned().unwrap_or_default()
        }

        fn set_player_name(&mut self, player: u32, name: &[u8]) {
            self.names.insert(player, name.to_vec());
        }

        fn diplomacy_name(&mut self, player: u32) -> String {
            format!("Player {player}")
        }

        fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
            match op {
                EE_SCREENS_SEPL_OP_UNIT_LIMIT_RULES => {
                    *i = [100, 1200, 500, 0];
                    0
                }
                EE_SCREENS_SEPL_OP_NUM_PLAYERS => self.players as i32,
                EE_SCREENS_SEPL_OP_PLAYER_EXISTS => ((i[0] as u32) < self.players) as i32,
                // Asymmetric on purpose, player 2 considers player 1 an enemy.
                EE_SCREENS_SEPL_OP_ENEMY => i32::from(i[0] == 2 && i[1] == 1),
                EE_SCREENS_SEPL_OP_IS_COMPUTER => self.computer as i32,
                EE_SCREENS_SEPL_OP_PLAYER_GET if i[1] == EE_SCREENS_SEPL_PV_OPTIONS_ENGINE => {
                    self.engines[i[0] as usize]
                }
                EE_SCREENS_SEPL_OP_PLAYER_SET if i[1] == EE_SCREENS_SEPL_PV_OPTIONS_ENGINE => {
                    self.engines[i[0] as usize] = i[3];
                    0
                }
                EE_SCREENS_SEPL_OP_PLAYER_GET if i[1] == EE_SCREENS_SEPL_PV_CURRENT_EPOCH => self.current_epoch,
                EE_SCREENS_SEPL_OP_MAX_PLAYERS => 4,
                EE_SCREENS_SEPL_OP_LOAD_THREAD => {
                    if let Some(tab) = self.on_post.take() {
                        tab.mark_changed(2, true);
                    }
                    self.log.push((op, p, *i));
                    0
                }
                _ => {
                    self.log.push((op, p, *i));
                    0
                }
            }
        }
    }

    fn made() -> (Rec, Players, u32) {
        let mut h = Rec { players: 5, ..Default::default() };
        let mut index = 270;
        let p = Players::new(&mut h, &mut index, Default::default());
        (h, p, index)
    }

    #[test]
    fn pair_index_packs_the_upper_triangle() {
        assert_eq!(pair_index(1), 0);
        assert_eq!(pair_index(2), 15);
        assert_eq!(pair_index(3), 29);
        assert_eq!(pair_index(15), 119);
        assert_eq!(pair_index(16), 120);
    }

    #[test]
    fn the_tab_reserves_the_original_ids_without_allocating_controls() {
        let (_, p, index) = made();
        // 25 headers, the combo, Set All Players, row 0 (18), rows 1..16 (24 each), 5 tabs; 4 tech labels, 4 type
        // buttons, 2 lists, 4 arrows, the check box; 15 + 30 grid labels, 120 buttons, 2 titles, 6 labels, 2
        // sliders, 5 boxes
        let player_controls = 1 + 1 + 18 + 16 * 24 + 5;
        let count = 25 + player_controls + 4 + 4 + 2 + 4 + 1 + 45 + 120 + 2 + 6 + 2 + 5;
        assert_eq!(index, 270 + count as u32);
        let headings = p.model.lock().player_headings;
        let slots: Vec<_> = (270..index)
            .filter(|&slot| {
                if let Some(id) = headings.player_row_id(slot) {
                    return civs::Civilization::row(id).is_none()
                        && engine::EngineChoice::row(id).is_none()
                        && epochs::EpochField::by_id(id).is_none()
                        && PlayerCheck::by_id(id).is_none()
                        && PlayerResource::by_id(id).is_none()
                        && PlayerIdentity::title_row(id).is_none()
                        && PlayerIdentity::name_row(id).is_none()
                        && PlayerIdentity::color_row(id).is_none()
                        && citizens_row(id).is_none()
                        && citizens_row(id - 1).is_none();
                }
                false
            })
            .collect();
        assert!(slots.is_empty(), "unmapped player slots {slots:?}");
        // the rows' ids from 400: row 0 takes 18, the others 24 (the title keeps 0x13d but takes an id)
        assert_eq!(PlayerResource::by_id(400).unwrap().row, 0);
        assert_eq!(PlayerResource::by_id(419).unwrap().row, 1);
        assert_eq!(PlayerIdentity::title_row(418), Some(1));
        assert_eq!(PlayerIdentity::name_row(427), Some(1));
        assert_eq!(PlayerResource::by_id(443).unwrap().row, 2);
        assert_eq!(citizens_row(418 + 16 * 24 - 2), Some(16));
        assert_eq!(citizens_row(418 + 16 * 24 - 1), None);
        // the game page's ids from 1200: 15 columns, 15 rows with names, then the grid
        let grid = p.model.lock().diplomacy.clone();
        let first = grid.first_slot.unwrap();
        assert_eq!(grid.label_at(first - 45), Some(1200));
        assert_eq!(grid.label_at(first - 1), Some(1244));
        assert_eq!(grid.label_at(first), None);
        assert_eq!(grid.control_at(first), Some(1245));
        assert_eq!(grid.control_at(first + 15), Some(1260));
        assert_eq!(grid.control_at(first + 119), Some(1364));
        assert_eq!(grid.control_at(first + 120), None);
        // Build/Repair's header is the one in gU531930
        let headings = p.model.lock().player_headings;
        assert_eq!(headings.by_id(0x17a).unwrap().font_height, 20);
        assert_eq!(headings.at(first + 121).unwrap().id, 0x17b);
        assert_eq!(headings.at(270 + 19).unwrap().font_height, 11);
        assert_eq!(headings.by_id(0x145).unwrap(), headings.at(270 + 25 + player_controls as u32).unwrap());
        assert!(headings.at(270 + 25).is_none());
        for (i, page) in PlayerPage::ALL.into_iter().enumerate() {
            assert_eq!(headings.tab_at(270 + 25 + player_controls as u32 - 5 + i as u32), Some(page));
            assert_eq!(PlayerPage::from_id(page.id()), Some(page));
        }
        assert_eq!(PlayerPage::Options.string(), 20546);
        assert_eq!(p.model.lock().player_epochs[0].end, 14);
    }

    #[test]
    fn max_players_uses_world_limit_updates_rows_and_posts_the_count_including_gaia() {
        let (mut h, tab, _) = made();
        assert!(tab.model.lock().player_headings.is_max_players(295));
        assert_eq!(tab.model.lock().player_counts.selection(), None);
        tab.refresh(&mut h);
        assert_eq!(tab.model.lock().player_counts.labels("Players"), ["2 Players", "3 Players", "4 Players"]);
        assert_eq!(tab.player_count(), 3);
        h.log.clear();
        tab.choose_count(&mut h, 4);
        tab.choose_count(&mut h, 5);
        assert_eq!(tab.model.lock().player_counts.selection(), Some(2));
        assert_eq!(tab.player_count(), 4);
        let posts: Vec<_> =
            h.log.iter().filter(|e| e.0 == EE_SCREENS_SEPL_OP_POST_PLAYER_COUNT).map(|e| e.2[0]).collect();
        assert_eq!(posts, [5]);
        tab.choose_count(&mut h, 2);
        assert_eq!(tab.model.lock().player_counts.selection(), Some(0));
    }

    #[test]
    fn switching_owner_updates_tech_lists_and_changing_player_count_resets_to_human() {
        let (mut host, tab, _) = made();
        tab.refresh(&mut host);
        let selector = tab.model.lock().player_selector;
        assert_eq!(
            selector.labels(|id| if id == EE_SCREENS_SEPL_IDS_SE_HUMAN { "Human".into() } else { "Player".into() }),
            ["Human", "Player 2", "Player 3"]
        );
        assert_eq!(selector.selected, None);
        assert!(tab.model.lock().player_selector.select(0));
        assert_eq!(tab.model.lock().player_selector.selected, None);
        assert!(tab.model.lock().player_selector.select(2));
        assert!(!tab.model.lock().player_selector.select(3));
        tab.fill_tech_lists(&mut host);
        assert_eq!(host.log.last().unwrap().2[1], 3);
        tab.choose_count(&mut host, 2);
        assert_eq!(tab.model.lock().player_selector.selected, None);
        tab.fill_tech_lists(&mut host);
        assert_eq!(host.log.last().unwrap().2[1], 1);
    }

    #[test]
    fn transfer_arrows_use_inclusive_ranges_and_skip_empty_lists() {
        let (_, tab, _) = made();
        let headers = tab.model.lock().player_headings;
        let first = headers.tech.unwrap() + 9;
        assert!(headers.is_display_epochs(first + 5));
        assert!(!headers.is_display_epochs(first + 4));
        for (i, arrow) in TechArrow::ALL.into_iter().enumerate() {
            assert_eq!(headers.tech_arrow_at(first + i as u32), Some(arrow));
            assert_eq!(TechArrow::from_id(0x156 + i as u32), Some(arrow));
            assert_eq!(arrow.moves_from_enabled(), i % 2 == 0);
            assert_eq!(arrow.range(0, 0), None);
            if i < 2 {
                assert_eq!(arrow.range(8, 7), Some([7, 7]));
                assert_eq!(arrow.range(8, -1), None);
                assert_eq!(arrow.range(8, 8), None);
            } else {
                assert_eq!(arrow.range(5, -1), Some([0, 4]));
            }
        }
        assert_eq!(headers.tech_arrow_at(first + 4), None);
    }

    #[test]
    fn technology_filters_fill_both_lists_for_the_active_player() {
        let (mut host, tab, _) = made();
        let first = tab.model.lock().player_headings.tech.unwrap() + PlayerHeadings::TECH;
        for (index, filter) in TechFilter::ALL.into_iter().enumerate() {
            assert_eq!(TechFilter::from_id(0x14a + index as u32), Some(filter));
            assert_eq!(tab.model.lock().player_headings.tech_filter_at(first + index as u32), Some(filter));
            tab.model.lock().tech_filter = filter;
            host.log.clear();
            tab.fill_tech_lists(&mut host);
            let call = host.log.last().unwrap();
            assert_eq!(call.0, EE_SCREENS_SEPL_OP_FILL_TECHS);
            assert_eq!(call.1, [0; 3]);
            assert_eq!(call.2[0], index as i32);
        }
        assert_eq!(TechFilter::from_id(0x14e), None);
    }

    #[test]
    fn select_page_switches_models_without_host_group_calls() {
        let (mut h, p, _) = made();
        h.log.clear();
        p.select_page(&mut h, PlayerPage::Resources);
        assert!(h.log.is_empty(), "already on page 1");
        p.select_page(&mut h, PlayerPage::Tech);
        assert!(h.log.is_empty());
        assert!(p.model.lock().player_selector.visible);
        p.select_page(&mut h, PlayerPage::Options);
        assert!(h.log.is_empty());
        assert!(!p.model.lock().player_selector.visible);
        p.select_page(&mut h, PlayerPage::Players);
        let headings = p.model.lock().player_headings;
        assert!(headings.by_id(0x13e).unwrap().shown);
        assert!(!headings.by_id(0x12e).unwrap().shown);
        assert!(headings.by_id(0x143).unwrap().shown);
        p.select_page(&mut h, PlayerPage::Ai);
        let headings = p.model.lock().player_headings;
        assert!(!headings.by_id(0x13e).unwrap().shown);
        assert!(headings.by_id(0x175).unwrap().shown);
        p.enter(&mut h);
        assert_eq!(p.model.lock().player_page, PlayerPage::Resources);
        assert!(p.model.lock().player_headings.by_id(0x12e).unwrap().shown);
        assert!(!p.model.lock().player_selector.visible);
    }

    #[test]
    fn rows_show_their_page_controls_by_player_kind() {
        let (mut h, p, _) = made();
        let r = p.rows[2];
        r.show(&mut h, EE_SCREENS_SEPL_PAGE2, &p.model);
        assert!(p.model.lock().player_checks[2].show_los);
        assert!(!p.model.lock().player_checks[2].show_cpu, "a human player has no CPU-only box");
        r.show(&mut h, EE_SCREENS_SEPL_AI_SETTINGS, &p.model);
        assert!(!p.model.lock().player_checks[2].show_ai);
        h.computer = true;
        r.show(&mut h, EE_SCREENS_SEPL_AI_SETTINGS, &p.model);
        assert!(p.model.lock().player_checks[2].show_ai);
        assert_eq!(p.model.lock().player_checks[2].citizens.rect, [570, 156, 685, 175]);
        // a row past the players: the AI settings shown (no player to ask)
        h.computer = false;
        p.rows[9].show(&mut h, EE_SCREENS_SEPL_AI_SETTINGS, &p.model);
        assert!(p.model.lock().player_checks[9].show_ai);
    }

    #[test]
    fn engine_selection_round_trips_without_resetting_unknown_or_hidden_choices() {
        let (mut h, tab, _) = made();
        let row = tab.rows[2];
        h.computer = true;
        h.engines[2] = 1;
        row.load(&mut h, &tab.model);
        row.show(&mut h, EE_SCREENS_SEPL_PAGE2, &tab.model);
        assert!(tab.model.lock().player_engines[2].shown);
        tab.model.lock().player_engines[2].select(3);
        tab.copy_first_to_all(&mut h);
        row.show(&mut h, EE_SCREENS_SEPL_PAGE1, &tab.model);
        assert!(!tab.model.lock().player_engines[2].shown);
        tab.apply_row(&mut h, 2);
        assert_eq!(h.engines[2], 3);
        assert!(h.log.contains(&(EE_SCREENS_SEPL_OP_APPLY_ENGINE, [0; 3], [2, 3, 0, 0])));
        row.load(&mut h, &tab.model);
        assert_eq!(tab.model.lock().player_engines[2].index(), 3);

        h.log.clear();
        h.engines[2] = 99;
        row.load(&mut h, &tab.model);
        tab.apply_row(&mut h, 2);
        assert_eq!(h.engines[2], 99);
        assert!(!h.log.iter().any(|e| e.0 == EE_SCREENS_SEPL_OP_APPLY_ENGINE));
        tab.model.lock().player_engines[2].select(0);
        tab.apply_row(&mut h, 2);
        assert_eq!(h.engines[2], 0);

        h.log.clear();
        h.computer = false;
        h.engines[2] = 4;
        row.load(&mut h, &tab.model);
        row.show(&mut h, EE_SCREENS_SEPL_PAGE2, &tab.model);
        assert!(!tab.model.lock().player_engines[2].shown);
        tab.apply_row(&mut h, 2);
        assert_eq!(h.engines[2], 4);
        assert!(!h.log.iter().any(|e| e.0 == EE_SCREENS_SEPL_OP_APPLY_ENGINE));
    }

    #[test]
    fn player_colors_wrap_both_ways_and_apply_the_selected_palette_index() {
        let (mut h, tab, _) = made();
        let row = tab.rows[2];
        row.load(&mut h, &tab.model);
        row.show(&mut h, EE_SCREENS_SEPL_PAGE2, &tab.model);
        {
            let identity = &mut tab.model.lock().player_identities[2];
            identity.set_color(15);
            identity.cycle_color(false);
            assert_eq!(identity.color, 0);
            identity.cycle_color(true);
            assert_eq!(identity.color, 15);
            identity.cycle_color(true);
        }
        tab.copy_first_to_all(&mut h);
        row.show(&mut h, EE_SCREENS_SEPL_AI_SETTINGS, &tab.model);
        tab.apply_row(&mut h, 2);
        assert!(h.log.contains(&(EE_SCREENS_SEPL_OP_APPLY_COLOR, [0; 3], [2, 14, 0, 0])));
        assert!(h.log.contains(&(EE_SCREENS_SEPL_OP_PLAYER_SET, [0; 3], [2, EE_SCREENS_SEPL_PV_OPTIONS_COLOR, 0, 14])));
        assert_eq!(PlayerIdentity::color_row(428), Some(1));
        assert_eq!(PlayerIdentity::color_row(788), Some(16));
        assert_eq!(PlayerIdentity::color_row(812), None);
    }

    #[test]
    fn player_names_survive_page_changes_and_set_all_without_replacing_row_titles() {
        let (mut h, tab, _) = made();
        let row = tab.rows[2];
        h.names.insert(2, vec![b'A', 0x81]);
        row.load(&mut h, &tab.model);
        row.show(&mut h, EE_SCREENS_SEPL_PAGE2, &tab.model);
        {
            let state = tab.model.lock();
            let identity = &state.player_identities[2];
            assert!(identity.title_shown && identity.name_shown);
            assert_eq!(&*identity.name, &[b'A', 0x81]);
        }
        tab.model.lock().player_identities[2].edit("é".repeat(51).as_bytes());
        row.show(&mut h, EE_SCREENS_SEPL_PAGE1, &tab.model);
        tab.copy_first_to_all(&mut h);
        tab.apply_row(&mut h, 2);
        assert_eq!(h.names[&2], "é".repeat(50).as_bytes());
        let state = tab.model.lock();
        assert!(state.player_identities[2].title_shown && !state.player_identities[2].name_shown);
        assert_eq!(PlayerIdentity::title(2, |_| "Player".into()), "Player 2");
        assert_eq!(PlayerIdentity::name_row(427 + 16 * 24), None);
    }

    #[test]
    fn all_players_copies_ai_only_to_visible_computer_rows() {
        let (mut host, tab, _) = made();
        let all = PlayerCheck::by_id(409).unwrap();
        let second = PlayerCheck::by_id(418 + 24 + 15).unwrap();
        let mut state = tab.model.lock();
        *all.value(&mut state.player_checks) = true;
        state.player_slider(416).unwrap().set(78);
        assert!(state.player_slider(417).is_none());
        assert_eq!(state.player_slider(464).unwrap().rect, [570, 156, 685, 175]);
        drop(state);
        host.computer = true;
        tab.rows[2].show(&mut host, EE_SCREENS_SEPL_AI_SETTINGS, &tab.model);
        tab.copy_first_to_all(&mut host);
        let state = tab.model.lock();
        assert_eq!(second.state(&state.player_checks), (true, true));
        assert!(!state.player_checks[1].ai[1]);
        assert_eq!(state.player_checks[1].citizens.value, 0);
        assert_eq!(state.player_checks[2].citizens.value, 78);
        assert_eq!(state.player_checks[2].citizens.thumb(), [645, 156, 664, 175]);
        assert_eq!(second.origin(), (232, 156));
        assert_eq!(PlayerCheck::by_id(418 + 24 + 13), None);
        assert_eq!(PlayerCheck::by_id(418 + 16 * 24 + 14), None);
    }

    #[test]
    fn set_all_players_copies_visible_resources_to_current_players_only() {
        let (mut host, tab, _) = made();
        let headings = tab.model.lock().player_headings;
        assert!(headings.is_set_all(270 + 26));
        assert!(!headings.is_set_all(270 + 25));
        let all = PlayerResource::by_id(400).unwrap();
        all.edit(&mut tab.model.lock().player_resources, "0034");
        for i in [1, 3, 4, 5] {
            tab.rows[i].show(&mut host, EE_SCREENS_SEPL_PAGE1, &tab.model);
        }
        tab.copy_first_to_all(&mut host);
        let state = tab.model.lock();
        let read = |id| PlayerResource::by_id(id).unwrap().read(&state.player_resources);
        assert_eq!(read(419), (true, "0034"));
        assert_eq!(read(443), (false, "1000"));
        assert_eq!(read(467), (true, "0034"));
        assert_eq!(read(491), (true, "0034"));
        assert_eq!(read(515), (true, "1000"));
        assert_eq!(&*PlayerResource::text("76d5c4a99"), "7654");
        assert_eq!(&*PlayerResource::text("12345678"), "123456");
        assert_eq!(PlayerResource::by_id(405), None);
        assert_eq!(PlayerResource::by_id(418), None);
        assert_eq!(PlayerResource::by_id(419 + 16 * 24), None);
    }

    #[test]
    fn copy_from_fills_only_shown_controls_and_shifts_the_end_epoch() {
        let (mut h, p, _) = made();
        let (src, dst) = (p.rows[0], p.rows[3]);
        p.model.lock().player_epochs[0].load(4, 10);
        p.model.lock().player_epochs[3].load(1, 8);
        p.model.lock().player_epochs[3].shown = true;
        p.model.lock().player_checks[0].ai[1] = true;
        p.model.lock().player_checks[0].citizens.set(40);
        p.model.lock().player_resources[0].caps = ["0", "", "27", "045", "900000"].map(Into::into);
        p.model.lock().player_resources[3].shown = true;
        p.model.lock().player_checks[3].show_ai = false;
        h.log.clear();
        dst.copy_from(&src, &p.model);
        // End index 6 in the source list starts at epoch 4. The destination's rebuilt list also starts at 4.
        let range = p.model.lock().player_epochs[3];
        assert_eq!((range.start, range.end, range.end_index()), (4, 10, 6));
        assert!(!p.model.lock().player_checks[3].ai[1], "hidden: not copied");
        assert_eq!(p.model.lock().player_checks[3].citizens.value, 0);
        let state = p.model.lock();
        assert_eq!(state.player_resources[3].caps, state.player_resources[0].caps);
    }

    #[test]
    fn store_posts_the_changed_players_then_clears_them() {
        let (mut h, p, _) = made();
        p.mark_changed(2, false);
        p.mark_changed(5, true);
        p.mark_changed(5, false);
        // Every player starts in the same epoch as its unchanged row.
        h.current_epoch = 0;
        h.log.clear();
        p.store(&mut h);
        let posts: Vec<[i32; 4]> =
            h.log.iter().filter(|e| e.0 == EE_SCREENS_SEPL_OP_LOAD_THREAD).map(|e| e.2).collect();
        assert_eq!(
            posts,
            vec![[406, 2, 0, 0], [406, 5, 0, 0], [403, 2, 0, 0], [403, 5, 1, 0], [407, 2, 0, 0], [407, 5, 0, 0]]
        );
        assert_eq!(p.model.lock().player_updates, PlayerUpdates::default());
    }

    #[test]
    fn player_changes_posted_during_store_are_saved_for_the_next_batch() {
        let (mut h, p, _) = made();
        let players = std::sync::Arc::new(p);
        players.mark_changed(2, false);
        h.on_post = Some(players.clone());
        players.store(&mut h);
        assert_eq!(players.model.lock().player_updates.reloads[2], Some(true));
        h.log.clear();
        players.store(&mut h);
        let posts: Vec<_> =
            h.log.iter().filter(|entry| entry.0 == EE_SCREENS_SEPL_OP_LOAD_THREAD).map(|entry| entry.2).collect();
        assert_eq!(posts, [[406, 2, 0, 0], [403, 2, 1, 0], [407, 2, 0, 0]]);
        assert_eq!(players.model.lock().player_updates, PlayerUpdates::default());
    }

    #[test]
    fn a_moved_start_epoch_marks_the_player_for_a_reload() {
        let (mut h, p, _) = made();
        p.model.lock().player_epochs[1].load(2, 5);
        p.model.lock().player_epochs[2].load(0, 0);
        h.current_epoch = 0;
        h.log.clear();
        p.save_row(&mut h, 1);
        p.save_row(&mut h, 2);
        assert_eq!(p.model.lock().player_updates.reloads[1], Some(true));
        assert_eq!(p.model.lock().player_updates.reloads[2], None);
        let range = h.log.iter().find(|e| e.0 == EE_SCREENS_SEPL_OP_EPOCH_RANGE).unwrap().2;
        assert_eq!(range, [1, 2, 5, 0]);
    }

    #[test]
    fn the_grid_shows_the_pairs_of_the_players_and_the_limit_per_player() {
        let (mut h, p, _) = made();
        h.log.clear();
        p.load_options(&mut h);
        let grid = p.model.lock().diplomacy.clone();
        assert_eq!(grid.label(1201, 3), Some(("3".into(), true, [324, 100, 346, 122])));
        assert_eq!(grid.label(1218, 3), Some(("Player 2".into(), true, [7, 150, 131, 172])));
        assert!(!grid.label(1202, 3).unwrap().1);
        assert!(!grid.label(1219, 3).unwrap().1);
        assert_eq!(grid.stance(1245), Some(PairStance { allies: false, drawn: true }));
        assert_eq!(grid.stance(1246), Some(PairStance { allies: true, drawn: true }));
        // (1, 2), (1, 3), (2, 3) shown; (1, 4), (2, 4), (3, 4) hidden
        for (k, shown) in [(0, true), (1, true), (2, false), (15, true), (16, false), (29, false)] {
            let (row, col) = DiplomacyGrid::position(DIPLOMACY_FIRST + k).unwrap();
            let hit = DiplomacyGrid::hit(274 + (col as i32 - 1) * 25, 125 + (row as i32 - 1) * 25, 3);
            assert_eq!(hit.is_some(), shown, "button {k}");
        }
        let mut model = p.model.lock();
        model.game_options.population.set(1000);
        assert_eq!(model.game_options.per_player(3), 333);
    }

    #[test]
    fn diplomacy_pairs_toggle_save_both_ways_and_skip_gaps() {
        let (mut h, tab, _) = made();
        let mut grid = tab.model.lock().diplomacy.clone();
        assert!(!grid.stance(1245).unwrap().drawn);
        assert_eq!(grid.toggle(1245).unwrap().help(), 8600);
        assert_eq!(grid.toggle(1245).unwrap().help(), 8601);
        assert!(grid.stance(1245).unwrap().drawn);
        assert!(grid.toggle(1365).is_none());
        assert_eq!(DiplomacyGrid::hit(322, 125, 16), None);
        assert_eq!(DiplomacyGrid::hit(299, 148, 16), None);
        assert_eq!(DiplomacyGrid::hit(299, 150, 16), None);
        for id in 1245..=1364 {
            let (row, col) = DiplomacyGrid::position(id).unwrap();
            assert_eq!(DiplomacyGrid::hit(274 + (col as i32 - 1) * 25, 125 + (row as i32 - 1) * 25, 16), Some(id));
        }
        grid.toggle(1260);
        tab.model.lock().diplomacy = grid;
        tab.save_options(&mut h);
        let pairs: Vec<_> = h.log.iter().filter(|e| e.0 == EE_SCREENS_SEPL_OP_SET_STANCE).map(|e| e.2).collect();
        assert_eq!(pairs.len(), 12);
        assert!(pairs.contains(&[2, 3, 0, 0]) && pairs.contains(&[3, 2, 0, 0]));
        assert!(pairs.contains(&[1, 2, 1, 0]) && pairs.contains(&[2, 1, 1, 0]));
    }

    #[test]
    fn game_options_save_the_world_and_mirrored_game_settings() {
        let (mut h, tab, index) = made();
        {
            let options = &mut tab.model.lock().game_options;
            assert_eq!(options.control_at(index - 13), Some(0x15f));
            assert_eq!(options.control_at(index - 1), Some(0x17c));
            assert_eq!(options.control_at(index), None);
            options.population.set(301);
            assert_eq!(options.per_player(2), 150);
            assert_eq!(options.per_player(0), 0);
            options.wonders.set(9);
            options.checks = [true, false, true, false, true];
        }
        h.log.clear();
        tab.save_options(&mut h);
        let writes: std::collections::BTreeMap<_, _> =
            h.log.iter().filter(|e| e.0 == EE_SCREENS_SEPL_OP_WORLD_SET).map(|e| (e.2[0], e.2[1])).collect();
        for (key, value) in [
            (EE_SCREENS_SEPL_WORLD_POPULATION, 301),
            (EE_SCREENS_SEPL_WORLD_OPT_UNIT_LIMIT, 301),
            (EE_SCREENS_SEPL_WORLD_WONDERS, 6),
            (EE_SCREENS_SEPL_WORLD_OPT_WONDERS, 6),
            (EE_SCREENS_SEPL_WORLD_VICTORY, 1),
            (EE_SCREENS_SEPL_WORLD_OPT_VICTORY, 1),
            (EE_SCREENS_SEPL_WORLD_TEAMS, 0),
            (EE_SCREENS_SEPL_WORLD_OPT_TEAMS, 0),
            (EE_SCREENS_SEPL_WORLD_CHEATS, 1),
            (EE_SCREENS_SEPL_WORLD_OPT_CHEATS, 1),
            (EE_SCREENS_SEPL_WORLD_IMPROVEMENTS, 0),
            (EE_SCREENS_SEPL_WORLD_CARBON, 1),
        ] {
            assert_eq!(writes[&key], value);
        }
    }

    #[test]
    fn all_players_copies_civilization_only_to_visible_rows() {
        let (mut h, p, _) = made();
        let catalog = civs::Catalog {
            entries: vec![("None".into(), vec![]), ("Greece".into(), b"greek".to_vec())].into(),
            unknown: "Unknown".into(),
        };
        {
            let mut state = p.model.lock();
            for row in &mut state.player_civs {
                row.load(catalog.clone(), b"");
            }
            state.player_civs[0].select(1);
        }
        p.rows[1].show(&mut h, EE_SCREENS_SEPL_PAGE2, &p.model);
        p.copy_first_to_all(&mut h);
        let state = p.model.lock();
        assert_eq!(state.player_civs[1].to_save(), Some(b"greek".as_slice()));
        assert_eq!(state.player_civs[2].to_save(), Some(b"".as_slice()));
    }
}
