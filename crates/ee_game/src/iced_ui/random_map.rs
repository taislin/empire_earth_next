//! The single-player Random Map Setup screen (form 26, `multi_single_setup_screen_lobby` when `!multiplayer`)
//! in iced: the Caesar battle background, title, 8 player rows (name/type, team, color swatch, citizens, AI engine),
//! the Game Options panel (Game Type, 10 option combo boxes, 5 checkboxes), and the Start Game / Cancel buttons.
//!
//! All state changes are dispatched through `screens::lobby_form` (`LobbyEvent`, `LobbyCombo`, `LobbyCheckbox`),
//! never touching the world directly. Layout coordinates follow `dbuicontrols.csv` and `ui_manager.rs`'s
//! `LOBBY_PLAYER_SHRINK` / engine column, designed at 1024 x 768 and scaled to the viewport.

use ee_iced::{Element, ProbeWrap, UiRenderer};
use iced_core::{alignment, Border, Color, ContentFit, Length, Rectangle, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, Space, Stack};

use super::theme::{self, DESIGN};
use crate::screens::lobby_form::{
    LobbyHost, EE_SCREENS_GAME_LE_FIND_GENERATOR, EE_SCREENS_GAME_LE_RULE, EE_SCREENS_LE_CANCEL,
    EE_SCREENS_LE_CHEAT_CODES, EE_SCREENS_LE_CITIZENS, EE_SCREENS_LE_COLOR_UP, EE_SCREENS_LE_CUSTOM_CIVS,
    EE_SCREENS_LE_DIFFICULTY, EE_SCREENS_LE_ENGINE, EE_SCREENS_LE_EPOCH_END, EE_SCREENS_LE_EPOCH_START,
    EE_SCREENS_LE_LOCK_SPEED, EE_SCREENS_LE_LOCK_TEAMS, EE_SCREENS_LE_MAP_SIZE, EE_SCREENS_LE_MAP_TYPE,
    EE_SCREENS_LE_PLAYER_TYPE, EE_SCREENS_LE_RESOURCES, EE_SCREENS_LE_REVEAL_MAP, EE_SCREENS_LE_RULE_DIFFICULTIES,
    EE_SCREENS_LE_RULE_DIFFICULTY_NAME, EE_SCREENS_LE_RULE_ENGINES, EE_SCREENS_LE_RULE_EPOCHS,
    EE_SCREENS_LE_RULE_EPOCH_TITLE, EE_SCREENS_LE_RULE_GENERATORS, EE_SCREENS_LE_RULE_MAP_SIZES,
    EE_SCREENS_LE_RULE_MAP_SIZE_NAME, EE_SCREENS_LE_RULE_RESOURCE_LEVELS, EE_SCREENS_LE_RULE_RESOURCE_LEVEL_NAME,
    EE_SCREENS_LE_RULE_SPEEDS, EE_SCREENS_LE_RULE_SPEED_NAME, EE_SCREENS_LE_RULE_UNIT_MAXIMUM,
    EE_SCREENS_LE_RULE_UNIT_MINIMUM, EE_SCREENS_LE_RULE_UNIT_STEP, EE_SCREENS_LE_RULE_VARIANTS,
    EE_SCREENS_LE_RULE_VARIANT_NAME, EE_SCREENS_LE_RULE_VARIANT_SELECTABLE, EE_SCREENS_LE_RULE_WONDERS_MAXIMUM,
    EE_SCREENS_LE_SOURCE_LOBBY, EE_SCREENS_LE_SPEED, EE_SCREENS_LE_START, EE_SCREENS_LE_TEAM, EE_SCREENS_LE_UNIT_LIMIT,
    EE_SCREENS_LE_VARIANT, EE_SCREENS_LE_WONDERS, EE_SCREENS_TEXT_LE_ENGINE, EE_SCREENS_TEXT_LE_GENERATOR_DISPLAY,
    LE_FORM_LOBBY,
};

/// Number of player rows shown on the Random Map Setup screen (`lobby.rs`: `slot < 8`).
pub const VISIBLE_SLOTS: usize = 8;

/// Toolkit control indices on form 26 (`dbuicontrols.csv` + `ui_manager.rs`).
pub const CTL_START_GAME: u32 = 10;
pub const CTL_CANCEL: u32 = 11;
pub const CTL_PLAYER_TYPE_BASE: u32 = 30;
pub const CTL_TEAM_BASE: u32 = 62;
pub const CTL_COLOR_BASE: u32 = 78;
pub const CTL_CITIZENS_BASE: u32 = 126;
pub const CTL_MAP_SIZE: u32 = 177;
pub const CTL_MAP_TYPE: u32 = 179;
pub const CTL_RESOURCES: u32 = 181;
pub const CTL_EPOCH_START: u32 = 183;
pub const CTL_EPOCH_END: u32 = 185;
pub const CTL_UNIT_LIMIT: u32 = 187;
pub const CTL_WONDERS: u32 = 189;
pub const CTL_VARIANT: u32 = 205;
pub const CTL_DIFFICULTY: u32 = 207;
pub const CTL_SPEED: u32 = 209;
pub const CTL_CHECK_REVEAL: u32 = 215;
pub const CTL_CHECK_CUSTOM: u32 = 216;
pub const CTL_CHECK_LOCK_TEAMS: u32 = 217;
pub const CTL_CHECK_LOCK_SPEED: u32 = 218;
pub const CTL_CHECK_CHEATS: u32 = 219;
pub const CTL_ENGINE_BASE: u32 = 275;

/// String IDs (`dbuicontrols.csv` & `lobby_form.rs`).
const STR_TITLE: u32 = 30239;
const STR_PLAYERS: u32 = 7009;
const STR_TEAM: u32 = 20514;
const STR_CITIZENS: u32 = 29764;
const STR_AI: u32 = 33173;
const STR_GAME_OPTIONS: u32 = 30237;
const STR_START_GAME: u32 = 30238;
const STR_CANCEL: u32 = 7004;
const STR_GAME_TYPE: u32 = 7097;
const STR_RANDOM_MAP: u32 = 31258;
const STR_OPEN: u32 = 30240;
const STR_COMPUTER: u32 = 30241;
const STR_CLOSED: u32 = 30242;
const STR_OFF: u32 = 30280;

const TITLE_COLOR: Color = Color::from_rgb8(130, 20, 0);
const PANEL_BG: Color = Color::from_rgba8(0, 0, 0, 0.5);
const PANEL_BORDER: Color = Color::from_rgb8(170, 185, 195);
const BOX_BG: Color = Color::BLACK;
const BOX_READONLY_BG: Color = Color::from_rgba8(0, 0, 0, 0.5);
const BOX_BORDER: Color = Color::from_rgb8(130, 130, 130);
const BOX_HOVER_BORDER: Color = Color::from_rgb8(236, 201, 8);
const BUTTON_BG: Color = Color::from_rgba8(0, 0, 0, 0.61);
const BUTTON_HOVER_BG: Color = Color::from_rgba8(30, 30, 30, 0.76);
const POPUP_BG: Color = Color::from_rgb8(18, 18, 18);
const POPUP_ITEM_HOVER: Color = Color::from_rgb8(50, 75, 120);

/// Probe keys for the 8 player slots (static strings for [`ProbeWrap`]).
const TYPE_KEYS: [&str; VISIBLE_SLOTS] = [
    "player_type_0",
    "player_type_1",
    "player_type_2",
    "player_type_3",
    "player_type_4",
    "player_type_5",
    "player_type_6",
    "player_type_7",
];
const TEAM_KEYS: [&str; VISIBLE_SLOTS] =
    ["team_0", "team_1", "team_2", "team_3", "team_4", "team_5", "team_6", "team_7"];
const COLOR_KEYS: [&str; VISIBLE_SLOTS] =
    ["color_0", "color_1", "color_2", "color_3", "color_4", "color_5", "color_6", "color_7"];
const CITIZENS_KEYS: [&str; VISIBLE_SLOTS] =
    ["citizens_0", "citizens_1", "citizens_2", "citizens_3", "citizens_4", "citizens_5", "citizens_6", "citizens_7"];
const ENGINE_KEYS: [&str; VISIBLE_SLOTS] =
    ["engine_0", "engine_1", "engine_2", "engine_3", "engine_4", "engine_5", "engine_6", "engine_7"];

/// Metadata for one Game Options combo box (in toolkit control order).
#[derive(Clone, Copy, Debug)]
pub struct ComboSpec {
    pub key: &'static str,
    pub control: u32,
    pub event: u32,
    pub label_str: u32,
    pub label_rect: [f32; 4],
    pub box_rect: [f32; 4],
}

pub const OPTION_COMBOS: [ComboSpec; 10] = [
    ComboSpec {
        key: "map_size",
        control: CTL_MAP_SIZE,
        event: EE_SCREENS_LE_MAP_SIZE,
        label_str: 30246,
        label_rect: [540.5, 140.2, 749.7, 159.2],
        box_rect: [540.5, 160.2, 749.7, 179.2],
    },
    ComboSpec {
        key: "map_type",
        control: CTL_MAP_TYPE,
        event: EE_SCREENS_LE_MAP_TYPE,
        label_str: 30251,
        label_rect: [540.5, 200.3, 749.7, 219.3],
        box_rect: [540.5, 220.3, 749.7, 239.3],
    },
    ComboSpec {
        key: "resources",
        control: CTL_RESOURCES,
        event: EE_SCREENS_LE_RESOURCES,
        label_str: 30252,
        label_rect: [540.5, 260.3, 749.7, 279.4],
        box_rect: [540.5, 280.4, 749.7, 299.4],
    },
    ComboSpec {
        key: "epoch_start",
        control: CTL_EPOCH_START,
        event: EE_SCREENS_LE_EPOCH_START,
        label_str: 30255,
        label_rect: [540.5, 320.4, 749.7, 339.4],
        box_rect: [540.5, 340.4, 749.7, 359.5],
    },
    ComboSpec {
        key: "epoch_end",
        control: CTL_EPOCH_END,
        event: EE_SCREENS_LE_EPOCH_END,
        label_str: 30256,
        label_rect: [540.5, 380.5, 749.7, 399.5],
        box_rect: [540.5, 400.5, 749.7, 419.5],
    },
    ComboSpec {
        key: "unit_limit",
        control: CTL_UNIT_LIMIT,
        event: EE_SCREENS_LE_UNIT_LIMIT,
        label_str: 30277,
        label_rect: [540.5, 440.6, 749.7, 459.6],
        box_rect: [540.5, 460.6, 749.7, 479.6],
    },
    ComboSpec {
        key: "wonders",
        control: CTL_WONDERS,
        event: EE_SCREENS_LE_WONDERS,
        label_str: 30278,
        label_rect: [785.8, 260.3, 995.0, 279.4],
        box_rect: [785.8, 280.4, 995.0, 299.4],
    },
    ComboSpec {
        key: "game_variant",
        control: CTL_VARIANT,
        event: EE_SCREENS_LE_VARIANT,
        label_str: 7099,
        label_rect: [785.8, 80.1, 995.0, 99.1],
        box_rect: [785.8, 100.1, 995.0, 119.2],
    },
    ComboSpec {
        key: "difficulty",
        control: CTL_DIFFICULTY,
        event: EE_SCREENS_LE_DIFFICULTY,
        label_str: 30279,
        label_rect: [785.8, 140.2, 995.0, 159.2],
        box_rect: [785.8, 160.2, 995.0, 179.2],
    },
    ComboSpec {
        key: "game_speed",
        control: CTL_SPEED,
        event: EE_SCREENS_LE_SPEED,
        label_str: 7100,
        label_rect: [785.8, 200.3, 995.0, 219.3],
        box_rect: [785.8, 220.3, 995.0, 239.3],
    },
];

/// Metadata for one Game Options checkbox (in toolkit control order).
#[derive(Clone, Copy, Debug)]
pub struct CheckSpec {
    pub key: &'static str,
    pub control: u32,
    pub event: u32,
    pub label_str: u32,
    pub rect: [f32; 4],
}

pub const OPTION_CHECKS: [CheckSpec; 5] = [
    CheckSpec {
        key: "reveal_map",
        control: CTL_CHECK_REVEAL,
        event: EE_SCREENS_LE_REVEAL_MAP,
        label_str: 30283,
        rect: [790.8, 340.4, 995.0, 359.5],
    },
    CheckSpec {
        key: "custom_civs",
        control: CTL_CHECK_CUSTOM,
        event: EE_SCREENS_LE_CUSTOM_CIVS,
        label_str: 7170,
        rect: [790.8, 380.5, 995.0, 399.5],
    },
    CheckSpec {
        key: "lock_teams",
        control: CTL_CHECK_LOCK_TEAMS,
        event: EE_SCREENS_LE_LOCK_TEAMS,
        label_str: 30282,
        rect: [790.8, 420.5, 995.0, 439.6],
    },
    CheckSpec {
        key: "lock_speed",
        control: CTL_CHECK_LOCK_SPEED,
        event: EE_SCREENS_LE_LOCK_SPEED,
        label_str: 7103,
        rect: [790.8, 460.6, 995.0, 479.6],
    },
    CheckSpec {
        key: "cheat_codes",
        control: CTL_CHECK_CHEATS,
        event: EE_SCREENS_LE_CHEAT_CODES,
        label_str: 30284,
        rect: [790.8, 500.7, 995.0, 519.7],
    },
];

/// Design rectangles for the two bottom buttons (in toolkit control order: 10, 11).
pub const START_GAME_RECT: [f32; 4] = [545.5, 710.9, 744.7, 750.0];
pub const CANCEL_RECT: [f32; 4] = [790.8, 710.9, 990.0, 750.0];

/// Design rectangle for a player row (`slot` in `0..8`).
pub fn row_y(slot: usize) -> (f32, f32) {
    let top = (0.104_302_48 + slot as f32 * 0.039_113_43) * DESIGN.height;
    let bottom = top + 0.024_771_84 * DESIGN.height;
    (top, bottom)
}

pub fn player_type_rect(slot: usize, size: Size) -> Rectangle {
    let (y0, y1) = row_y(slot);
    theme::scale_rect([60.1, y0, 236.8, y1], size)
}

pub fn team_rect(slot: usize, size: Size) -> Rectangle {
    let (y0, y1) = row_y(slot);
    theme::scale_rect([247.8, y0, 286.8, y1], size)
}

pub fn color_rect(slot: usize, size: Size) -> Rectangle {
    let (y0, y1) = row_y(slot);
    theme::scale_rect([297.8, y0, 316.8, y1], size)
}

pub fn citizens_rect(slot: usize, size: Size) -> Rectangle {
    let (y0, y1) = row_y(slot);
    theme::scale_rect([347.8, y0, 406.9, y1], size)
}

pub fn engine_rect(slot: usize, size: Size) -> Rectangle {
    let (y0, y1) = row_y(slot);
    theme::scale_rect([415.9, y0, 510.0, y1], size)
}

/// Identifies any combo box on the Random Map Setup screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComboId {
    PlayerType(usize),
    Team(usize),
    Citizens(usize),
    Engine(usize),
    Option(usize),
}

impl ComboId {
    pub fn control_and_event(self) -> (u32, u32) {
        match self {
            ComboId::PlayerType(s) => (CTL_PLAYER_TYPE_BASE + s as u32, EE_SCREENS_LE_PLAYER_TYPE),
            ComboId::Team(s) => (CTL_TEAM_BASE + s as u32, EE_SCREENS_LE_TEAM),
            ComboId::Citizens(s) => (CTL_CITIZENS_BASE + s as u32, EE_SCREENS_LE_CITIZENS),
            ComboId::Engine(s) => (CTL_ENGINE_BASE + s as u32, EE_SCREENS_LE_ENGINE),
            ComboId::Option(i) => (OPTION_COMBOS[i].control, OPTION_COMBOS[i].event),
        }
    }
}

/// One player slot's snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerSlot {
    pub slot: usize,
    pub kind: u32,
    pub is_local: bool,
    pub name: String,
    pub type_selected: usize,
    pub show_team: bool,
    pub team: usize,
    pub show_color: bool,
    pub color_rgb: [u8; 3],
    pub show_citizens: bool,
    pub citizens: usize,
    pub show_engine: bool,
    pub engine: usize,
}

/// One Game Options combo box's snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptionCombo {
    pub label: String,
    pub options: Vec<String>,
    pub selected: usize,
}

/// One Game Options checkbox's snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptionCheck {
    pub label: String,
    pub checked: bool,
}

/// Complete state snapshot read on the UI thread from [`LobbyHost`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub title: String,
    pub header_players: String,
    pub header_team: String,
    pub header_citizens: String,
    pub header_ai: String,
    pub header_game_options: String,
    pub start_game_label: String,
    pub cancel_label: String,
    pub game_type_label: String,
    pub game_type_value: String,
    pub player_type_options: Vec<String>,
    pub team_options: Vec<String>,
    pub citizens_options: Vec<String>,
    pub engine_options: Vec<String>,
    pub slots: Vec<PlayerSlot>,
    pub combos: Vec<OptionCombo>,
    pub checks: Vec<OptionCheck>,
}

fn utf8(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).into_owned()
}

fn rule(host: &mut impl LobbyHost, rule_id: u32, arg: u32) -> u32 {
    host.call(LE_FORM_LOBBY, EE_SCREENS_GAME_LE_RULE, rule_id, arg, 0, 0)
}

fn player_rgb(color_index: u32) -> [u8; 3] {
    #[cfg(not(test))]
    {
        let mut rgb = [0.0f32; 3];
        ee_data::tables::ee_data_player_color(color_index as usize, 0, &mut rgb);
        [
            (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    }
    #[cfg(test)]
    {
        let palette: [[u8; 3]; 8] = [
            [0, 0, 255],
            [255, 0, 0],
            [255, 255, 0],
            [0, 180, 0],
            [255, 128, 0],
            [0, 220, 220],
            [180, 0, 220],
            [180, 180, 180],
        ];
        palette[(color_index as usize) % palette.len()]
    }
}

impl Snapshot {
    /// Reads all localized strings, option lists, current option values, and the 8 player slots from `host`.
    pub fn read(host: &mut impl LobbyHost) -> Snapshot {
        let title = utf8(host.string(STR_TITLE));
        let header_players = utf8(host.string(STR_PLAYERS));
        let header_team = utf8(host.string(STR_TEAM));
        let header_citizens = utf8(host.string(STR_CITIZENS));
        let header_ai = utf8(host.string(STR_AI));
        let header_game_options = utf8(host.string(STR_GAME_OPTIONS));
        let start_game_label = utf8(host.string(STR_START_GAME));
        let cancel_label = utf8(host.string(STR_CANCEL));
        let game_type_label = utf8(host.string(STR_GAME_TYPE));
        let game_type_value = utf8(host.string(STR_RANDOM_MAP));

        let open_s = utf8(host.string(STR_OPEN));
        let computer_s = utf8(host.string(STR_COMPUTER));
        let closed_s = utf8(host.string(STR_CLOSED));
        let player_type_options = vec![open_s, computer_s, closed_s];
        let team_options: Vec<String> = ["-".to_string(), "1".into(), "2".into(), "3".into(), "4".into()].into();
        let citizens_options: Vec<String> = (1..=20).map(|n| n.to_string()).collect();

        let engine_count = rule(host, EE_SCREENS_LE_RULE_ENGINES, 0);
        let engine_options: Vec<String> =
            (0..engine_count).map(|i| utf8(host.text(LE_FORM_LOBBY, EE_SCREENS_TEXT_LE_ENGINE, i))).collect();

        let mut slots = Vec::with_capacity(VISIBLE_SLOTS);
        for slot in 0..VISIBLE_SLOTS {
            let p = host.player(EE_SCREENS_LE_SOURCE_LOBBY, slot as u32);
            let kind = p.r.kind;
            let type_selected = if kind == 3 {
                0 // Open
            } else if kind == 0 {
                1 // Computer
            } else {
                2 // Closed
            };
            let show_team = kind == 1 || kind == 0;
            let show_color = kind == 1;
            let show_citizens = kind == 1 || kind == 0;
            let show_engine = kind == 0;
            let name = if p.r.is_local || kind == 1 {
                utf8(p.name)
            } else {
                player_type_options.get(type_selected).cloned().unwrap_or_default()
            };
            let engine = if engine_count == 0 { 0 } else { (p.r.engine as usize).min(engine_count as usize - 1) };
            slots.push(PlayerSlot {
                slot,
                kind,
                is_local: p.r.is_local,
                name,
                type_selected,
                show_team,
                team: (p.r.team as usize).min(4),
                show_color,
                color_rgb: player_rgb(p.r.color),
                show_citizens,
                citizens: (p.r.citizens.saturating_sub(1) as usize).min(19),
                show_engine,
                engine,
            });
        }

        let o = host.options(EE_SCREENS_LE_SOURCE_LOBBY);

        let map_sizes: Vec<String> = (0..rule(host, EE_SCREENS_LE_RULE_MAP_SIZES, 0))
            .map(|i| {
                let id = rule(host, EE_SCREENS_LE_RULE_MAP_SIZE_NAME, i);
                utf8(host.string(id))
            })
            .collect();

        let map_types: Vec<String> = (0..rule(host, EE_SCREENS_LE_RULE_GENERATORS, 0))
            .map(|i| utf8(host.text(LE_FORM_LOBBY, EE_SCREENS_TEXT_LE_GENERATOR_DISPLAY, i)))
            .collect();
        let found_gen =
            host.call(LE_FORM_LOBBY, EE_SCREENS_GAME_LE_FIND_GENERATOR, EE_SCREENS_LE_SOURCE_LOBBY, 0, 0, 0);
        let map_type_sel = if found_gen & 0x8000_0000 == 0 { (found_gen & 0x7fff_ffff) as usize } else { 0 };

        let resources: Vec<String> = (0..rule(host, EE_SCREENS_LE_RULE_RESOURCE_LEVELS, 0))
            .map(|i| {
                let id = rule(host, EE_SCREENS_LE_RULE_RESOURCE_LEVEL_NAME, i);
                utf8(host.string(id))
            })
            .collect();

        let epoch_count = rule(host, EE_SCREENS_LE_RULE_EPOCHS, 0);
        let epoch_starts: Vec<String> = (0..=epoch_count)
            .map(|i| {
                let id = rule(host, EE_SCREENS_LE_RULE_EPOCH_TITLE, i);
                utf8(host.string(id))
            })
            .collect();
        let epoch_ends: Vec<String> = (0..epoch_count)
            .map(|i| {
                let id = rule(host, EE_SCREENS_LE_RULE_EPOCH_TITLE, i);
                utf8(host.string(id))
            })
            .collect();

        let unit_min = rule(host, EE_SCREENS_LE_RULE_UNIT_MINIMUM, 0);
        let unit_max = rule(host, EE_SCREENS_LE_RULE_UNIT_MAXIMUM, 0);
        let unit_step = rule(host, EE_SCREENS_LE_RULE_UNIT_STEP, 0).max(1);
        let mut unit_limits = Vec::new();
        let mut cur = unit_min;
        while cur <= unit_max {
            unit_limits.push(cur.to_string());
            match cur.checked_add(unit_step) {
                Some(next) => cur = next,
                None => break,
            }
        }
        let unit_sel = if o.unit_limit >= unit_min { ((o.unit_limit - unit_min) / unit_step) as usize } else { 0 };

        let wonders_max = rule(host, EE_SCREENS_LE_RULE_WONDERS_MAXIMUM, 0);
        let mut wonders = vec![utf8(host.string(STR_OFF))];
        for n in 1..=wonders_max {
            wonders.push(n.to_string());
        }

        let variant_count = rule(host, EE_SCREENS_LE_RULE_VARIANTS, 0);
        let mut variants = Vec::new();
        let mut variant_sel = 0usize;
        for i in 0..variant_count {
            if rule(host, EE_SCREENS_LE_RULE_VARIANT_SELECTABLE, i) != 0 {
                if i == o.variant {
                    variant_sel = variants.len();
                }
                let id = rule(host, EE_SCREENS_LE_RULE_VARIANT_NAME, i);
                variants.push(utf8(host.string(id)));
            }
        }

        let difficulties: Vec<String> = (0..rule(host, EE_SCREENS_LE_RULE_DIFFICULTIES, 0))
            .map(|i| {
                let id = rule(host, EE_SCREENS_LE_RULE_DIFFICULTY_NAME, i);
                utf8(host.string(id))
            })
            .collect();

        let speeds: Vec<String> = (0..rule(host, EE_SCREENS_LE_RULE_SPEEDS, 0))
            .map(|i| {
                let id = rule(host, EE_SCREENS_LE_RULE_SPEED_NAME, i);
                utf8(host.string(id))
            })
            .collect();

        let combo_data: [(Vec<String>, usize); 10] = [
            (map_sizes, o.map_size as usize),
            (map_types, map_type_sel),
            (resources, o.resources as usize),
            (epoch_starts, o.epoch_start.max(0) as usize),
            (epoch_ends, o.epoch_end.max(0) as usize),
            (unit_limits, unit_sel),
            (wonders, o.wonders as usize),
            (variants, variant_sel),
            (difficulties, o.difficulty as usize),
            (speeds, o.speed as usize),
        ];
        let combos: Vec<OptionCombo> = OPTION_COMBOS
            .iter()
            .zip(combo_data)
            .map(|(spec, (options, selected))| {
                let sel = if options.is_empty() { 0 } else { selected.min(options.len() - 1) };
                OptionCombo { label: utf8(host.string(spec.label_str)), options, selected: sel }
            })
            .collect();

        let check_values = [o.reveal_map, o.custom_civs, o.lock_teams, o.lock_speed, o.cheat_codes];
        let checks: Vec<OptionCheck> = OPTION_CHECKS
            .iter()
            .zip(check_values)
            .map(|(spec, checked)| OptionCheck { label: utf8(host.string(spec.label_str)), checked })
            .collect();

        Snapshot {
            title,
            header_players,
            header_team,
            header_citizens,
            header_ai,
            header_game_options,
            start_game_label,
            cancel_label,
            game_type_label,
            game_type_value,
            player_type_options,
            team_options,
            citizens_options,
            engine_options,
            slots,
            combos,
            checks,
        }
    }
}

/// Pictures for the Random Map Setup screen (`bkg_caesar_battle` 4x3 + `uicontrols` sprites).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    check_on: iced_core::image::Handle,
    check_off: iced_core::image::Handle,
    combo_arrow: iced_core::image::Handle,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        let solid =
            |r: u8, g: u8, b: u8| ee_iced::Rgba { width: 20, height: 20, pixels: [r, g, b, 255].repeat(400) }.handle();
        Assets {
            background: theme::synthetic_background(60),
            check_on: solid(40, 200, 40),
            check_off: solid(30, 30, 30),
            combo_arrow: solid(160, 160, 170),
        }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_caesar_battle", 4, 3)?;
        let controls = theme::texture("uicontrols")?;
        let check_on = controls.cut(0..20, 0..20).handle();
        let check_off = controls.cut(40..60, 0..20).handle();
        let combo_arrow = controls.cut(80..100, 20..40).handle();
        Ok(Assets { background, check_on, check_off, combo_arrow })
    }
}

/// Messages produced by Random Map Setup widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Start Game button clicked (control 10).
    StartGame,
    /// Cancel button clicked (control 11).
    Cancel,
    /// Player color swatch clicked (cycles color via `EE_SCREENS_LE_COLOR_UP`).
    CycleColor(usize),
    /// Open or close a combo box dropdown.
    ToggleCombo(ComboId),
    /// Select item `index` in a combo box dropdown.
    SelectCombo(ComboId, usize),
    /// Toggle a Game Options checkbox (`index` in `0..5`).
    ToggleCheck(usize),
}

/// Actions sent from the graphics thread back to the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Dispatch a lobby event on `control` (`lobby_form_ffi::dispatch`).
    LobbyEvent { control: u32, event: u32 },
    /// Select `selection` on toolkit combo `control` and dispatch `event`.
    LobbyCombo { control: u32, selection: u32, event: u32 },
    /// Set toolkit checkbox `control` to `checked` and dispatch `event`.
    LobbyCheckbox { control: u32, checked: bool, event: u32 },
}

/// The Random Map Setup screen state.
pub struct RandomMap {
    assets: Assets,
    snapshot: Snapshot,
    open_combo: Option<ComboId>,
}

impl RandomMap {
    pub fn new(assets: Assets, snapshot: Snapshot) -> RandomMap {
        RandomMap { assets, snapshot, open_combo: None }
    }

    /// Resets the screen with a fresh snapshot when (re)opened.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
        self.open_combo = None;
    }

    /// Updates live lobby data without disturbing an open dropdown.
    pub fn refresh_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    pub fn open_combo(&self) -> Option<ComboId> {
        self.open_combo
    }

    pub fn update(&mut self, message: Message) -> Option<Action> {
        match message {
            Message::StartGame => {
                self.open_combo = None;
                Some(Action::LobbyEvent { control: CTL_START_GAME, event: EE_SCREENS_LE_START })
            }
            Message::Cancel => {
                self.open_combo = None;
                Some(Action::LobbyEvent { control: CTL_CANCEL, event: EE_SCREENS_LE_CANCEL })
            }
            Message::CycleColor(slot) => {
                self.open_combo = None;
                Some(Action::LobbyEvent { control: CTL_COLOR_BASE + slot as u32, event: EE_SCREENS_LE_COLOR_UP })
            }
            Message::ToggleCombo(id) => {
                self.open_combo = if self.open_combo == Some(id) { None } else { Some(id) };
                None
            }
            Message::SelectCombo(id, index) => {
                self.open_combo = None;
                match id {
                    ComboId::PlayerType(s) => {
                        if let Some(slot) = self.snapshot.slots.get_mut(s) {
                            slot.type_selected = index;
                        }
                    }
                    ComboId::Team(s) => {
                        if let Some(slot) = self.snapshot.slots.get_mut(s) {
                            slot.team = index;
                        }
                    }
                    ComboId::Citizens(s) => {
                        if let Some(slot) = self.snapshot.slots.get_mut(s) {
                            slot.citizens = index;
                        }
                    }
                    ComboId::Engine(s) => {
                        if let Some(slot) = self.snapshot.slots.get_mut(s) {
                            slot.engine = index;
                        }
                    }
                    ComboId::Option(i) => {
                        if let Some(combo) = self.snapshot.combos.get_mut(i) {
                            combo.selected = index;
                        }
                    }
                }
                let (control, event) = id.control_and_event();
                Some(Action::LobbyCombo { control, selection: index as u32, event })
            }
            Message::ToggleCheck(i) => {
                self.open_combo = None;
                let spec = OPTION_CHECKS.get(i)?;
                let check = self.snapshot.checks.get_mut(i)?;
                check.checked = !check.checked;
                Some(Action::LobbyCheckbox { control: spec.control, checked: check.checked, event: spec.event })
            }
        }
    }

    fn combo_box<'a, R: UiRenderer + 'static>(
        &self,
        id: ComboId,
        key: &'static str,
        value: String,
        sy: f32,
        sx: f32,
    ) -> Element<'a, Message, R> {
        let is_open = self.open_combo == Some(id);
        let arrow = image(self.assets.combo_arrow.clone())
            .width(Length::Fixed(18.0 * sx))
            .height(Length::Fill)
            .content_fit(ContentFit::Fill);
        let label = text(value.clone())
            .size(13.0 * sy)
            .font(theme::sans(iced_core::font::Weight::Normal))
            .color(Color::WHITE)
            .align_y(alignment::Vertical::Center);
        let content = row![container(label).width(Length::Fill).height(Length::Fill).padding([0.0, 4.0 * sx]), arrow,]
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center);

        let btn = button(content)
            .on_press(Message::ToggleCombo(id))
            .padding(0)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_theme, status| {
                let border_color = match status {
                    button::Status::Hovered | button::Status::Pressed => BOX_HOVER_BORDER,
                    _ if is_open => BOX_HOVER_BORDER,
                    _ => BOX_BORDER,
                };
                button::Style {
                    background: Some(BOX_BG.into()),
                    text_color: Color::WHITE,
                    border: Border { color: border_color, width: 1.0, radius: 0.0.into() },
                    ..Default::default()
                }
            });
        ProbeWrap::new(key, value, btn).into()
    }

    fn dark_button<'a, R: UiRenderer + 'static>(
        &self,
        key: &'static str,
        label: String,
        msg: Message,
        sy: f32,
    ) -> Element<'a, Message, R> {
        let txt =
            text(label.clone()).size(16.0 * sy).font(theme::sans(iced_core::font::Weight::Bold)).color(Color::WHITE);
        let btn = button(container(txt).center_x(Length::Fill).center_y(Length::Fill))
            .on_press(msg)
            .padding(0)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_theme, status| {
                let (bg, border_color) = match status {
                    button::Status::Hovered | button::Status::Pressed => (BUTTON_HOVER_BG, BOX_HOVER_BORDER),
                    _ => (BUTTON_BG, BOX_BORDER),
                };
                button::Style {
                    background: Some(bg.into()),
                    text_color: Color::WHITE,
                    border: Border { color: border_color, width: 1.0, radius: 0.0.into() },
                    ..Default::default()
                }
            });
        ProbeWrap::new(key, label, btn).into()
    }

    fn open_combo_popup<'a, R: UiRenderer + 'static>(
        &self,
        id: ComboId,
        size: Size,
        sx: f32,
        sy: f32,
    ) -> Option<Element<'a, Message, R>> {
        let (rect, options, selected): (Rectangle, &[String], usize) = match id {
            ComboId::PlayerType(s) => (
                player_type_rect(s, size),
                &self.snapshot.player_type_options,
                self.snapshot.slots.get(s).map_or(0, |sl| sl.type_selected),
            ),
            ComboId::Team(s) => {
                (team_rect(s, size), &self.snapshot.team_options, self.snapshot.slots.get(s).map_or(0, |sl| sl.team))
            }
            ComboId::Citizens(s) => (
                citizens_rect(s, size),
                &self.snapshot.citizens_options,
                self.snapshot.slots.get(s).map_or(0, |sl| sl.citizens),
            ),
            ComboId::Engine(s) => (
                engine_rect(s, size),
                &self.snapshot.engine_options,
                self.snapshot.slots.get(s).map_or(0, |sl| sl.engine),
            ),
            ComboId::Option(i) => {
                let spec = OPTION_COMBOS.get(i)?;
                let combo = self.snapshot.combos.get(i)?;
                (theme::scale_rect(spec.box_rect, size), &combo.options, combo.selected)
            }
        };
        if options.is_empty() {
            return None;
        }
        let item_h = 20.0 * sy;
        let max_items = 10usize.min(options.len());
        let popup_h = (max_items as f32) * item_h + 2.0;
        let y = if rect.y + rect.height + popup_h <= size.height {
            rect.y + rect.height
        } else {
            (rect.y - popup_h).max(0.0)
        };
        let mut items: Vec<Element<'a, Message, R>> = Vec::with_capacity(options.len());
        for (idx, opt) in options.iter().enumerate() {
            let is_sel = idx == selected;
            let item = button(
                container(
                    text(opt.clone())
                        .size(13.0 * sy)
                        .font(theme::sans(iced_core::font::Weight::Normal))
                        .color(Color::WHITE),
                )
                .padding([1.0 * sy, 4.0 * sx])
                .width(Length::Fill)
                .height(Length::Fixed(item_h))
                .align_y(alignment::Vertical::Center),
            )
            .on_press(Message::SelectCombo(id, idx))
            .padding(0)
            .width(Length::Fill)
            .style(move |_theme, status| {
                let bg = match status {
                    button::Status::Hovered | button::Status::Pressed => POPUP_ITEM_HOVER,
                    _ if is_sel => Color::from_rgb8(40, 55, 85),
                    _ => POPUP_BG,
                };
                button::Style { background: Some(bg.into()), text_color: Color::WHITE, ..Default::default() }
            });
            items.push(item.into());
        }
        let list = container(scrollable(column(items)).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(POPUP_BG.into()),
                border: Border { color: BOX_HOVER_BORDER, width: 1.0, radius: 0.0.into() },
                ..Default::default()
            });
        Some(theme::place(list, rect.x, y, Length::Fixed(rect.width), Length::Fixed(popup_h)))
    }

    /// The screen laid out at `size` (`R`: the game's renderer, or a test's).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let mut layers: Vec<Element<'_, Message, R>> = vec![image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Fill)
            .into()];

        // Game Options panel background (`m_ss_options_background`)
        let panel_rect = theme::scale_rect([520.5, 46.1, 1016.0, 699.9], size);
        let panel = container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
            background: Some(PANEL_BG.into()),
            border: Border { color: PANEL_BORDER, width: 2.0, radius: 0.0.into() },
            ..Default::default()
        });
        layers.push(theme::place(
            panel,
            panel_rect.x,
            panel_rect.y,
            Length::Fixed(panel_rect.width),
            Length::Fixed(panel_rect.height),
        ));

        // Title (`m_ss_screen_title_label`)
        let title_rect = theme::scale_rect([310.3, 1.0, 709.7, 44.1], size);
        let title = container(
            text(self.snapshot.title.clone())
                .size(34.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(TITLE_COLOR),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill);
        layers.push(theme::place(
            title,
            title_rect.x,
            title_rect.y,
            Length::Fixed(title_rect.width),
            Length::Fixed(title_rect.height),
        ));

        // Column headers: Players, Team, Citizens, AI, Game Options
        let headers: [(&str, [f32; 4], Color, f32); 5] = [
            (&self.snapshot.header_players, [75.1, 45.1, 219.2, 79.1], Color::BLACK, 15.0),
            (&self.snapshot.header_team, [202.7, 45.1, 326.8, 79.1], Color::BLACK, 15.0),
            (&self.snapshot.header_citizens, [327.8, 45.1, 426.9, 79.1], Color::BLACK, 15.0),
            (&self.snapshot.header_ai, [415.9, 45.1, 510.0, 79.1], Color::BLACK, 15.0),
            (&self.snapshot.header_game_options, [512.5, 49.1, 1024.0, 79.1], Color::WHITE, 20.0),
        ];
        for (label, rect, color, pt) in headers {
            let r = theme::scale_rect(rect, size);
            let w = container(
                text(label.to_owned()).size(pt * sy).font(theme::sans(iced_core::font::Weight::Bold)).color(color),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill);
            layers.push(theme::place(w, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // ---- Probed controls in toolkit control order ----

        // Controls 10 & 11: Start Game, Cancel
        let start_r = theme::scale_rect(START_GAME_RECT, size);
        layers.push(theme::place(
            self.dark_button("start_game", self.snapshot.start_game_label.clone(), Message::StartGame, sy),
            start_r.x,
            start_r.y,
            Length::Fixed(start_r.width),
            Length::Fixed(start_r.height),
        ));
        let cancel_r = theme::scale_rect(CANCEL_RECT, size);
        layers.push(theme::place(
            self.dark_button("cancel", self.snapshot.cancel_label.clone(), Message::Cancel, sy),
            cancel_r.x,
            cancel_r.y,
            Length::Fixed(cancel_r.width),
            Length::Fixed(cancel_r.height),
        ));

        // Controls 30..37: Player Name / Type combos (slot 0 is read-only name box in SP)
        for slot in &self.snapshot.slots {
            let r = player_type_rect(slot.slot, size);
            if slot.is_local {
                let box_el = container(
                    text(slot.name.clone())
                        .size(13.0 * sy)
                        .font(theme::sans(iced_core::font::Weight::Normal))
                        .color(Color::WHITE),
                )
                .padding([0.0, 4.0 * sx])
                .align_y(alignment::Vertical::Center)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    background: Some(BOX_READONLY_BG.into()),
                    border: Border { color: BOX_BORDER, width: 1.0, radius: 0.0.into() },
                    ..Default::default()
                });
                layers.push(theme::place(box_el, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
            } else {
                let val = self.snapshot.player_type_options.get(slot.type_selected).cloned().unwrap_or_default();
                let combo = self.combo_box(ComboId::PlayerType(slot.slot), TYPE_KEYS[slot.slot], val, sy, sx);
                layers.push(theme::place(combo, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
            }
        }

        // Controls 62..69: Team combos
        for slot in &self.snapshot.slots {
            if !slot.show_team {
                continue;
            }
            let r = team_rect(slot.slot, size);
            let val = self.snapshot.team_options.get(slot.team).cloned().unwrap_or_else(|| "-".into());
            let combo = self.combo_box(ComboId::Team(slot.slot), TEAM_KEYS[slot.slot], val, sy, sx);
            layers.push(theme::place(combo, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Controls 78..85: Player color swatch buttons
        for slot in &self.snapshot.slots {
            if !slot.show_color {
                continue;
            }
            let r = color_rect(slot.slot, size);
            let [cr, cg, cb] = slot.color_rgb;
            let swatch = button(Space::new().width(Length::Fill).height(Length::Fill))
                .on_press(Message::CycleColor(slot.slot))
                .padding(0)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_theme, status| {
                    let border_color = match status {
                        button::Status::Hovered | button::Status::Pressed => BOX_HOVER_BORDER,
                        _ => Color::WHITE,
                    };
                    button::Style {
                        background: Some(Color::from_rgb8(cr, cg, cb).into()),
                        border: Border { color: border_color, width: 1.0, radius: 0.0.into() },
                        ..Default::default()
                    }
                });
            let probed = ProbeWrap::new(COLOR_KEYS[slot.slot], format!("Color {}", slot.slot + 1), swatch);
            layers.push(theme::place(probed, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Controls 126..133: Citizens combos
        for slot in &self.snapshot.slots {
            if !slot.show_citizens {
                continue;
            }
            let r = citizens_rect(slot.slot, size);
            let val = self.snapshot.citizens_options.get(slot.citizens).cloned().unwrap_or_else(|| "5".into());
            let combo = self.combo_box(ComboId::Citizens(slot.slot), CITIZENS_KEYS[slot.slot], val, sy, sx);
            layers.push(theme::place(combo, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Read-only Game Type row (controls 174 & 194)
        let gt_label_r = theme::scale_rect([540.5, 80.1, 749.7, 99.1], size);
        layers.push(theme::place(
            text(self.snapshot.game_type_label.clone())
                .size(13.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Normal))
                .color(Color::WHITE),
            gt_label_r.x,
            gt_label_r.y,
            Length::Fixed(gt_label_r.width),
            Length::Fixed(gt_label_r.height),
        ));
        let gt_val_r = theme::scale_rect([540.5, 100.1, 749.7, 119.2], size);
        let gt_box = container(
            text(self.snapshot.game_type_value.clone())
                .size(13.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Normal))
                .color(Color::WHITE),
        )
        .padding([0.0, 4.0 * sx])
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(BOX_READONLY_BG.into()),
            border: Border { color: BOX_BORDER, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });
        layers.push(theme::place(
            gt_box,
            gt_val_r.x,
            gt_val_r.y,
            Length::Fixed(gt_val_r.width),
            Length::Fixed(gt_val_r.height),
        ));

        // Controls 177..209: 10 Game Options combo boxes
        for (i, (spec, combo)) in OPTION_COMBOS.iter().zip(&self.snapshot.combos).enumerate() {
            let lr = theme::scale_rect(spec.label_rect, size);
            layers.push(theme::place(
                text(combo.label.clone())
                    .size(13.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(Color::WHITE),
                lr.x,
                lr.y,
                Length::Fixed(lr.width),
                Length::Fixed(lr.height),
            ));
            let br = theme::scale_rect(spec.box_rect, size);
            let val = combo.options.get(combo.selected).cloned().unwrap_or_default();
            let widget = self.combo_box(ComboId::Option(i), spec.key, val, sy, sx);
            layers.push(theme::place(widget, br.x, br.y, Length::Fixed(br.width), Length::Fixed(br.height)));
        }

        // Controls 215..219: 5 Game Options checkboxes
        for (i, (spec, check)) in OPTION_CHECKS.iter().zip(&self.snapshot.checks).enumerate() {
            let r = theme::scale_rect(spec.rect, size);
            let icon = if check.checked { self.assets.check_on.clone() } else { self.assets.check_off.clone() };
            let content = row![
                image(icon)
                    .width(Length::Fixed(19.0 * sx))
                    .height(Length::Fixed(19.0 * sy))
                    .content_fit(ContentFit::Fill),
                Space::new().width(6.0 * sx),
                text(check.label.clone())
                    .size(13.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(Color::WHITE),
            ]
            .align_y(alignment::Vertical::Center);
            let btn = button(content)
                .on_press(Message::ToggleCheck(i))
                .padding(0)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_theme, _status| button::Style {
                    background: None,
                    text_color: Color::WHITE,
                    ..Default::default()
                });
            let probed = ProbeWrap::new(spec.key, check.label.clone(), btn);
            layers.push(theme::place(probed, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Controls 275..282: AI Engine combos
        for slot in &self.snapshot.slots {
            if !slot.show_engine {
                continue;
            }
            let r = engine_rect(slot.slot, size);
            let val = self.snapshot.engine_options.get(slot.engine).cloned().unwrap_or_default();
            let combo = self.combo_box(ComboId::Engine(slot.slot), ENGINE_KEYS[slot.slot], val, sy, sx);
            layers.push(theme::place(combo, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Floating dropdown popup on top of everything when a combo box is open
        if let Some(open_id) = self.open_combo {
            if let Some(popup) = self.open_combo_popup(open_id, size, sx, sy) {
                layers.push(popup);
            }
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "random_map_tests.rs"]
mod tests;
