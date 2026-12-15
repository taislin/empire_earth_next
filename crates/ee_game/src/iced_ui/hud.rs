//! The in-game HUD (form 11, `scott_main_game_form`) in iced, built from the form database and gameplay state.
//!
//! - Walks form 11's visible backgrounds in `mDrawPriority` order (stone top bar, epoch plaque & bookends,
//!   stone resource bar with icons, carved-stone bottom strip, unit-info & minimap spear frames, translucent
//!   sub-panel backdrops) and renders each from its exact texture cut (`ingamebackground_01a/b`, etc.) with
//!   proper horizontal/vertical flips and stretched tiling.
//! - Walks form 11's visible controls in draw order (top-bar icon buttons `topbuttons.png`, epoch title,
//!   game clock, resource/population labels, unit status box with portrait/HP/secondary bars/stats/upgrades,
//!   3x3 command grid `78..=86` + Cancel UI Mode `244`, control-group bevel buttons `212..=221`, idle-citizen /
//!   hidden-units / flare buttons `mgbevels.png`, hover help strip, chat/win-lose overlays).
//! - Renders the real minimap (control `26`) behind [`MinimapSource`] — currently fed from `EEMiniMap`'s CPU
//!   cells/terrain shadow (`MinimapSource::CpuPixels`) with 4 camera viewport trapezoid lines, ready for
//!   Renderer R3.8 to plug in a GPU texture via `MinimapSource::GpuTexture` without changing `hud.rs`.
//! - Preserves transparent 3D center-viewport pass-through: [`HudScreen::hit_rects`] / [`is_point_in_rects`]
//!   report only visible HUD panels and opaque interactive controls (never `SelectUnits` `28`, `CommandUnits`
//!   `29`, or floating chat/status overlays).
//! - Pure safe Rust with no global mutable state.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use ee_iced::hud_widgets::{ButtonClick, HudUnitIconBar, MinimapEvent, UnitIconClick, UnitIconSlot};
use ee_iced::wgpu;
use ee_iced::{
    ClippedLabel, Element, FixedCanvas, HudMinimap, HudStatusBar, LayeredQuad, PortraitProgressOverlay, Rgba,
    SpriteButton, TiledSprite, UiRenderer,
};
use iced_core::{alignment, image, text as iced_text, Border, Color, Font, Length, Point, Rectangle, Size};
use iced_widget::{container, text, Space};

use super::theme::{self, DESIGN};
use super::toolkit_text::{ControlFont, FontCache, FontScale};
use super::ui_db::UiDb;
use crate::screens::hot_keys::IdleUnit;
use crate::screens::main_game::{
    EE_SCREENS_MG_BEHAVIOR_AGGRESSIVE, EE_SCREENS_MG_BEHAVIOR_GUARD, EE_SCREENS_MG_BEHAVIOR_SCOUT,
    EE_SCREENS_MG_BEHAVIOR_STAND_GROUND, EE_SCREENS_MG_CANCEL_UI_MODE, EE_SCREENS_MG_DISPLAY_CHAT,
    EE_SCREENS_MG_DISPLAY_CIV_BUILDER, EE_SCREENS_MG_DISPLAY_DIPLOMACY, EE_SCREENS_MG_DISPLAY_OPTIONS,
    EE_SCREENS_MG_FLARE, EE_SCREENS_MG_FORMATION, EE_SCREENS_MG_PREVIOUS_MESSAGES, EE_SCREENS_MG_RALLY_ATOMIC,
    EE_SCREENS_MG_RALLY_BOMBER, EE_SCREENS_MG_RALLY_FIGHTER, EE_SCREENS_MG_TOGGLE_CLOCK, EE_SCREENS_MG_TOGGLE_HIDDEN,
};
use crate::screens::main_game_options::EE_SCREENS_GO_DISPLAY_INTRO;

/// The main game form id (`dbuiforms.csv`, `scott_main_game_form`).
pub const FORM_MAIN_GAME: u32 = 11;

// Toolkit control indices (`dbuicontrols.csv` `mFormIndex` on form 11 / `EEMainGameControl`).
pub const CTL_DIPLOMACY: u32 = 0;
pub const CTL_CHAT: u32 = 2;
pub const CTL_OPTIONS: u32 = 3;
pub const CTL_CIV_BUILDER: u32 = 5;
pub const CTL_FOOD: u32 = 6;
pub const CTL_WOOD: u32 = 7;
pub const CTL_STONE: u32 = 8;
pub const CTL_GOLD: u32 = 9;
pub const CTL_IRON: u32 = 10;
pub const CTL_HELP_INFO: u32 = 12;
pub const CTL_WIN_LOSE: u32 = 13;
pub const CTL_POPULATION: u32 = 24;
pub const CTL_TITLE: u32 = 25;
pub const CTL_MINIMAP: u32 = 26;
pub const CTL_ERROR_LOG: u32 = 27;
pub const CTL_SELECT_UNITS: u32 = 28;
pub const CTL_COMMAND_UNITS: u32 = 29;
pub const CTL_HP_BAR: u32 = 30;
pub const CTL_MIDDLE_STATUS: u32 = 31;
pub const CTL_STAT_FIRST: u32 = 32;
pub const CTL_STAT_COUNT: usize = 9;
pub const CTL_ARMOR_TITLE: u32 = 41;
pub const CTL_PORTRAIT: u32 = 42;
pub const CTL_UNIT_NAME: u32 = 43;
pub const CTL_SMALL_STATUS_BAR: u32 = 50;
pub const CTL_SECONDARY_BAR: u32 = 51;
pub const CTL_UPGRADE_FIRST: u32 = 69;
pub const CTL_UPGRADE_COUNT: usize = 9;
pub const CTL_ACTION_FIRST: u32 = 78;
pub const CTL_ACTION_COUNT: usize = 9;
pub const CTL_CIV_NAME: u32 = 100;
pub use super::hud_model::chat::Line as ChatLine;
pub const CTL_CHAT_LINE_FIRST: u32 = 101;
pub const CTL_CHAT_LINE_COUNT: usize = 7;
pub const CTL_GAME_CLOCK: u32 = 108;
pub const CTL_BRIEFING: u32 = 109;
pub const CTL_IDLE_CITIZEN: u32 = 206;
pub const CTL_IDLE_MILITARY: u32 = 207;
const CTL_RALLY_FIGHTER: u32 = 208;
const CTL_RALLY_BOMBER: u32 = 209;
const CTL_RALLY_ATOMIC: u32 = 210;
pub const CTL_CONTROL_GROUP_FIRST: u32 = 212;
pub const CTL_CONTROL_GROUP_COUNT: usize = 10;
pub const CTL_UNIT_ICON_BAR: u32 = 222;
pub const CTL_DIALOG_MESSAGE: u32 = crate::screens::main_form::EE_SCREENS_MF_CTL_DIALOG_MESSAGE as u32;
pub use super::hud_model::dialog::Frame as DialogFrame;
pub const CTL_DIALOG_PORTRAIT: u32 = crate::screens::main_form::EE_SCREENS_MF_CTL_DIALOG_PORTRAIT as u32;
pub const CTL_HIDDEN_UNITS: u32 = 225;
pub const CTL_MINIMAP_FLARE: u32 = 227;
const CTL_BEHAVIOR_STAND_GROUND: u32 = 228;
const CTL_BEHAVIOR_AGGRESSIVE: u32 = 229;
const CTL_BEHAVIOR_SCOUT: u32 = 232;
const CTL_BEHAVIOR_GUARD: u32 = 233;
const CTL_FORMATION_FIRST: u32 = 236;
const CTL_FORMATION_LAST: u32 = 243;
pub const CTL_LARGE_CIV_BUILDER_ALERT: u32 = 234;
pub const CTL_LARGE_SCEN_BRIEFING_ALERT: u32 = 235;
pub const CTL_CANCEL_UI_MODE: u32 = 244;
pub const CTL_PREV_MESSAGES: u32 = 253;

// Background IDs (`dbuiback.csv` `mBackgroundID` on form 11).
pub const BG_UNIT_INFO_TRANSLUCENT: u32 = 100;
pub const BG_MINIMAP_LEFT: u32 = 101;
pub const BG_EPOCH_TRANSLUCENT: u32 = 102;
pub const BG_UNIT_ICONS_LEFT: u32 = 103;
pub const BG_UNIT_ICONS_MIDDLE: u32 = 104;
pub const BG_UNIT_ICONS_RIGHT: u32 = 105;
pub const BG_SAVED_GROUPS_END: u32 = 106;
pub const BG_SAVED_GROUPS: u32 = 107;
pub const BG_TOP_BAR_TILEABLE: u32 = 108;
pub const BG_EPOCH_LEFT_BOOKEND: u32 = 109;
pub const BG_EPOCH_RIGHT_BOOKEND: u32 = 110;
pub const BG_UNIT_INFO_TOP_EDGE: u32 = 111;
pub const BG_UNIT_INFO_TOP_RIGHT: u32 = 112;
pub const BG_UNIT_INFO_BOTTOM_RIGHT: u32 = 113;
pub const BG_MINIMAP_BOTTOM_LEFT: u32 = 114;
pub const BG_MINIMAP_TOP_LEFT: u32 = 115;
pub const BG_MINIMAP_TOP_EDGE: u32 = 116;
pub const BG_RESOURCE_BAR: u32 = 117;
pub const BG_ICON_STONE: u32 = 118;
pub const BG_ICON_GOLD: u32 = 119;
pub const BG_ICON_WOOD: u32 = 120;
pub const BG_ICON_FOOD: u32 = 121;
pub const BG_ICON_IRON: u32 = 122;
pub const BG_ICON_POPULATION: u32 = 123;
pub const BG_NO_UNIT_INFO: u32 = 124;
pub const BG_MINIMAP_TOP: u32 = 143;
pub const BG_MINIMAP_RIGHT: u32 = 144;
pub const BG_MINIMAP_BOTTOM: u32 = 145;
pub const BG_UNIT_BEHAVIOR: u32 = 151;
pub const BG_FORMATION: u32 = 152;

// String IDs for hover help (`dbuicontrols.csv` `mStringTableID`).
pub const IDS_HELP_DIPLOMACY: u32 = 11003;
pub const IDS_HELP_CHAT: u32 = 30616;
pub const IDS_HELP_OPTIONS: u32 = 30257;
pub const IDS_HELP_CIV_BUILDER: u32 = 7196;
pub const IDS_HELP_BRIEFING: u32 = 30615;
pub const IDS_HELP_PREV_MESSAGES: u32 = 8621;
pub const IDS_HELP_CANCEL_MODE: u32 = 19509;

/// Probe keys for the 9 command card slots in control order (`78..=86`).
pub const COMMAND_SLOT_KEYS: [&str; CTL_ACTION_COUNT] = [
    "hud_cmd_1",
    "hud_cmd_2",
    "hud_cmd_3",
    "hud_cmd_4",
    "hud_cmd_5",
    "hud_cmd_6",
    "hud_cmd_7",
    "hud_cmd_8",
    "hud_cmd_9",
];

/// Probe keys for the 10 control group buttons (`212..=221`).
pub const CONTROL_GROUP_KEYS: [&str; CTL_CONTROL_GROUP_COUNT] = [
    "hud_grp_1",
    "hud_grp_2",
    "hud_grp_3",
    "hud_grp_4",
    "hud_grp_5",
    "hud_grp_6",
    "hud_grp_7",
    "hud_grp_8",
    "hud_grp_9",
    "hud_grp_10",
];

/// Probe key for a known form 11 control index (used by `iclick` and `iced_test::Simulator`).
pub fn probe_key_for_control(index: u32) -> &'static str {
    match index {
        CTL_OPTIONS => "hud_options",
        CTL_DIPLOMACY => "hud_diplomacy",
        CTL_CIV_BUILDER => "hud_civ_builder",
        CTL_GAME_CLOCK => "hud_clock",
        CTL_BRIEFING => "hud_briefing",
        CTL_PREV_MESSAGES => "hud_prev_messages",
        CTL_CHAT => "hud_chat",
        CTL_IDLE_CITIZEN => "hud_idle_citizen",
        CTL_HIDDEN_UNITS => "hud_hidden_units",
        CTL_MINIMAP_FLARE => "hud_flare",
        CTL_CANCEL_UI_MODE => "hud_cancel_mode",
        CTL_MINIMAP => "hud_minimap",
        CTL_HP_BAR => "hud_hp_bar",
        CTL_MIDDLE_STATUS => "hud_middle_status",
        CTL_SMALL_STATUS_BAR => "hud_small_status",
        CTL_SECONDARY_BAR => "hud_secondary_bar",
        i if (CTL_ACTION_FIRST..CTL_ACTION_FIRST + CTL_ACTION_COUNT as u32).contains(&i) => {
            COMMAND_SLOT_KEYS[(i - CTL_ACTION_FIRST) as usize]
        }
        i if (CTL_CONTROL_GROUP_FIRST..CTL_CONTROL_GROUP_FIRST + CTL_CONTROL_GROUP_COUNT as u32).contains(&i) => {
            CONTROL_GROUP_KEYS[(i - CTL_CONTROL_GROUP_FIRST) as usize]
        }
        _ => "",
    }
}

/// Normalizes a database texture path like `textures\ingamebackground_01a.sst` into a lowercase stem
/// (`ingamebackground_01a`) suitable for [`theme::texture`].
pub fn normalize_texture_stem(raw: &str) -> String {
    let s = raw.trim().replace('\\', "/");
    let file = s.rsplit('/').next().unwrap_or(&s);
    let stem = file
        .strip_suffix(".sst")
        .or_else(|| file.strip_suffix(".SST"))
        .or_else(|| file.strip_suffix(".png"))
        .unwrap_or(file);
    stem.to_ascii_lowercase()
}

/// Cuts a sprite out of `tex` using toolkit texel coordinates `[left, top, right, bottom]`.
/// When `left > right`, mirrors horizontally (matching `dbuiback.csv` inclusive reversed bounds e.g. `(199,70,-1,140)`
/// which mirrors `0..200`, `(185,129,58,164)` which mirrors `59..186`).
/// When `top > bottom`, mirrors vertically (matching `dbuicontrols.csv` e.g. `(40,40,0,0)`).
pub fn cut_sprite(tex: &Rgba, uv: [i32; 4]) -> Rgba {
    let [l, t, r, b] = uv;
    let (flip_h, x0, x1) =
        if l > r { (true, r.max(0) as u32, l.max(0) as u32) } else { (false, l.max(0) as u32, r.max(0) as u32) };
    let (flip_v, y0, y1) =
        if t > b { (true, b.max(0) as u32, t.max(0) as u32) } else { (false, t.max(0) as u32, b.max(0) as u32) };
    let mut img = tex.cut(x0..x1, y0..y1);
    if flip_h {
        img = img.flip_h();
    }
    if flip_v {
        img = img.flip_v();
    }
    img
}

// =====================================================================================================================
// Form 11 Database Schema (dbuiback.csv + dbuicontrols.csv)
// =====================================================================================================================

/// A sprite cut specification (texture stem + texel `[left, top, right, bottom]`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SpriteCut {
    pub texture: String,
    pub uv: [i32; 4],
}

/// How a form 11 background draws.
#[derive(Clone, Debug, PartialEq)]
pub enum BgFillSpec {
    /// Single stretched bitmap cut (`mBackgroundType == 0`).
    Bitmap(SpriteCut),
    /// Stretched tiled bitmap cut (`mBackgroundType == 5`).
    Tiled { cut: SpriteCut, across: f32, down: f32 },
    /// Solid / translucent color fill (`mBackgroundType == 101`, `EEUIBGenericBackground`).
    Solid([u8; 4]),
}

/// Static definition of one form 11 background (`dbuiback.csv`).
#[derive(Clone, Debug, PartialEq)]
pub struct BgDef {
    pub id: u32,
    pub priority: u32,
    pub rect_frac: [f32; 4],
    pub fill: BgFillSpec,
    pub default_visible: bool,
}

/// Horizontal text alignment (`dbuicontrols.csv` `mTextAlignment`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    fn from_db(v: i32) -> Self {
        match v {
            1 => Self::Center,
            2 => Self::Right,
            _ => Self::Left,
        }
    }

    fn to_iced(self) -> iced_text::Alignment {
        match self {
            Self::Left => iced_text::Alignment::Left,
            Self::Center => iced_text::Alignment::Center,
            Self::Right => iced_text::Alignment::Right,
        }
    }
}

/// High-level visual category of a form 11 control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlRole {
    /// Clickable button (top bar, quick buttons, command card, control groups, upgrades, cancel mode).
    Button,
    /// Text readout (resources, epoch title, game clock, unit name, civ name, stats, chat, win/lose, help).
    Label,
    /// Status bar (`30, 31, 50, 51`).
    StatusBar,
    /// Unit portrait (`42`).
    Portrait,
    /// Minimap (`26`).
    MiniMap,
    /// Selected-units icon strip (`222`, `EEUICUnitIconBar`).
    UnitIconBar,
    /// Static/dynamic bitmap (`223, 245..=252`).
    Bitmap,
}

/// Static definition of one form 11 control (`dbuicontrols.csv`).
#[derive(Clone, Debug, PartialEq)]
pub struct ControlDef {
    pub index: u32,
    pub role: ControlRole,
    pub rect_frac: [f32; 4],
    pub normal: Option<SpriteCut>,
    pub pressed: Option<SpriteCut>,
    pub backdrop: Option<[u8; 4]>,
    pub border_width: f32,
    /// The control's font (its `dbuicontrols` record's `dbuifonts` row, sized as `SetupFont` sizes it), resolved
    /// from the UI database when the HUD's assets load ([`Form11Db::resolve_fonts`]); `None` without one.
    pub font: Option<ControlFont>,
    pub text_color: [u8; 4],
    pub align: TextAlign,
    pub group: u32,
    pub default_visible: bool,
    /// Initial hover-help string from the form's database row.
    pub help_id: u32,
    pub fit_text: bool,
    pub blocks_world_clicks: bool,
}

/// Complete form 11 layout definition (30 backgrounds + tracked controls).
#[derive(Clone, Debug)]
pub struct Form11Db {
    pub backgrounds: Vec<BgDef>,
    pub controls: Vec<ControlDef>,
    initial_labels: HashMap<u32, InitialLabel>,
    blink_rates: HashMap<u32, u64>,
}

#[derive(Clone, Copy, Debug)]
enum InitialLabel {
    Number(i32),
    StringId(u32),
}

fn control_role_for_type(index: u32, control_type: u32) -> Option<ControlRole> {
    // Skip transparent 3D world click-catchers and debug overlays.
    if matches!(index, CTL_SELECT_UNITS | CTL_COMMAND_UNITS | CTL_ERROR_LOG | 224 | 254 | 98 | 99 | 1) {
        return None;
    }
    match control_type {
        0 => Some(ControlRole::Bitmap),
        1 | 27 | 31 | 1000 | 1005 | 1015 => Some(ControlRole::Button),
        15 | 20 | 24 | 26 | 1010 => Some(ControlRole::Label),
        1001 => Some(ControlRole::MiniMap),
        1006 => Some(ControlRole::StatusBar),
        1009 => Some(ControlRole::Portrait),
        1014 => Some(ControlRole::UnitIconBar),
        _ => None,
    }
}

fn blocks_world_clicks(index: u32, role: ControlRole) -> bool {
    match role {
        ControlRole::Label => {
            // Floating overlays over the 3D world (win/lose, countdowns, chat lines) must NOT block clicks.
            !matches!(index, CTL_WIN_LOSE | 14..=23 | CTL_CHAT_LINE_FIRST..=107 | CTL_DIALOG_MESSAGE | 95..=97)
        }
        _ => true,
    }
}

type CsvTable = (HashMap<String, usize>, Vec<Vec<String>>);

fn parse_eedata_csv(bytes: &[u8], label: &str) -> Result<CsvTable, String> {
    let csv = ee_data::text::parse_csv(bytes).map_err(|e| format!("{label}: {}", String::from_utf8_lossy(&e.text)))?;
    let mut header = HashMap::with_capacity(csv.header.len());
    for (i, col) in csv.header.iter().enumerate() {
        header.insert(String::from_utf8_lossy(col).trim().to_owned(), i);
    }
    let rows = csv
        .rows
        .iter()
        .map(|row| row.iter().map(|cell| String::from_utf8_lossy(cell).trim().to_owned()).collect())
        .collect();
    Ok((header, rows))
}

fn csv_col<'a>(hdr: &HashMap<String, usize>, row: &'a [String], name: &str) -> &'a str {
    hdr.get(name).and_then(|&i| row.get(i)).map(String::as_str).unwrap_or("")
}

impl Form11Db {
    pub(crate) fn initial_label(&self, index: u32, string: impl FnOnce(u32) -> String) -> String {
        match self.initial_labels.get(&index) {
            Some(InitialLabel::Number(value)) => value.to_string(),
            Some(InitialLabel::StringId(id)) => string(*id),
            None => String::new(),
        }
    }

    /// Gives each control its font from its `dbuicontrols` record (form 11, by `mFormIndex`); a control without a
    /// font keeps none.
    pub fn resolve_fonts(&mut self, db: &UiDb) {
        for c in &mut self.controls {
            c.font = db.control_at(FORM_MAIN_GAME, c.index).ok().and_then(|r| db.record_font(r));
        }
    }

    /// Loads form 11's backgrounds and controls from `Data/db/{dbuiback.csv, dbuicontrols.csv}` under `root`
    /// using the game's `ee_data::text::parse_csv` loader. Fails loudly on missing or corrupt tables.
    pub fn load_from_root(root: &Path) -> Result<Self, String> {
        let back_path = root.join("Data/db/dbuiback.csv");
        let ctl_path = root.join("Data/db/dbuicontrols.csv");
        let back_bytes =
            std::fs::read(&back_path).map_err(|e| format!("failed to read {}: {e}", back_path.display()))?;
        let ctl_bytes = std::fs::read(&ctl_path).map_err(|e| format!("failed to read {}: {e}", ctl_path.display()))?;
        Self::parse_bytes(&back_bytes, &ctl_bytes)
    }

    pub fn parse_bytes(back_csv: &[u8], ctl_csv: &[u8]) -> Result<Self, String> {
        let (bh, brows) = parse_eedata_csv(back_csv, "dbuiback.csv")?;
        let mut backgrounds = Vec::new();
        for row in &brows {
            if csv_col(&bh, row, "mFormID") != "scott_main_game_form" {
                continue;
            }
            let id_raw = csv_col(&bh, row, "mBackgroundID");
            let id: u32 = id_raw.parse().map_err(|e| format!("dbuiback.csv: bad mBackgroundID {id_raw:?}: {e}"))?;
            let priority: u32 = csv_col(&bh, row, "mDrawPriority").parse().unwrap_or(0);
            let btype: u32 = csv_col(&bh, row, "mBackgroundType").parse().unwrap_or(0);
            let rect_frac = [
                csv_col(&bh, row, "mLeftOffset").parse().unwrap_or(0.0),
                csv_col(&bh, row, "mTopOffset").parse().unwrap_or(0.0),
                csv_col(&bh, row, "mRightOffset").parse().unwrap_or(0.0),
                csv_col(&bh, row, "mBottomOffset").parse().unwrap_or(0.0),
            ];
            let default_visible = csv_col(&bh, row, "mVisible").parse::<i32>().unwrap_or(0) != 0;
            let fill = if btype == 101 {
                let r = csv_col(&bh, row, "mRed").parse::<u8>().unwrap_or(0);
                let g = csv_col(&bh, row, "mGreen").parse::<u8>().unwrap_or(0);
                let b = csv_col(&bh, row, "mBlue").parse::<u8>().unwrap_or(0);
                let op = csv_col(&bh, row, "mOpacity").parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0);
                BgFillSpec::Solid([r, g, b, (op * 255.0).round() as u8])
            } else {
                let cut = SpriteCut {
                    texture: normalize_texture_stem(csv_col(&bh, row, "mTextureFile")),
                    uv: [
                        csv_col(&bh, row, "mTextureLeft").parse().unwrap_or(0),
                        csv_col(&bh, row, "mTextureTop").parse().unwrap_or(0),
                        csv_col(&bh, row, "mTextureRight").parse().unwrap_or(0),
                        csv_col(&bh, row, "mTextureBottom").parse().unwrap_or(0),
                    ],
                };
                if btype == 5 {
                    let across = csv_col(&bh, row, "mTileWidthPercent").parse::<f32>().unwrap_or(1.0);
                    let down = csv_col(&bh, row, "mTileHeightPercent").parse::<f32>().unwrap_or(1.0);
                    BgFillSpec::Tiled { cut, across, down }
                } else {
                    BgFillSpec::Bitmap(cut)
                }
            };
            backgrounds.push(BgDef { id, priority, rect_frac, fill, default_visible });
        }
        backgrounds.sort_by_key(|b| (b.priority, b.id));

        let (ch, crows) = parse_eedata_csv(ctl_csv, "dbuicontrols.csv")?;
        let mut controls = Vec::new();
        let mut initial_labels = HashMap::new();
        let mut blink_rates = HashMap::new();
        for row in &crows {
            if csv_col(&ch, row, "mFormID") != "scott_main_game_form" {
                continue;
            }
            let index: u32 = match csv_col(&ch, row, "mFormIndex").parse() {
                Ok(i) => i,
                Err(_) => continue,
            };
            let control_type: u32 = csv_col(&ch, row, "mControlType").parse().unwrap_or(0);
            let Some(role) = control_role_for_type(index, control_type) else {
                continue;
            };
            let rect_frac = [
                csv_col(&ch, row, "mLeftOffset").parse().unwrap_or(0.0),
                csv_col(&ch, row, "mTopOffset").parse().unwrap_or(0.0),
                csv_col(&ch, row, "mRightOffset").parse().unwrap_or(0.0),
                csv_col(&ch, row, "mBottomOffset").parse().unwrap_or(0.0),
            ];
            if control_type == 27 {
                let rate = csv_col(&ch, row, "mBlinkRate").parse::<u32>().unwrap_or_default();
                blink_rates.insert(index, if rate == 0 { 250 } else { rate.clamp(50, 5000) as u64 });
            }
            if control_type == 20 {
                let value = csv_col(&ch, row, "mCurrentRange").parse().unwrap_or(0);
                initial_labels.insert(index, InitialLabel::Number(value));
            } else if control_type == 15 {
                let id = csv_col(&ch, row, "mStringTableBegin").parse().unwrap_or(0);
                if id != 0 {
                    initial_labels.insert(index, InitialLabel::StringId(id));
                }
            }
            let norm_raw = csv_col(&ch, row, "mNormalFileName");
            let normal = if norm_raw.is_empty() {
                None
            } else {
                Some(SpriteCut {
                    texture: normalize_texture_stem(norm_raw),
                    uv: [
                        csv_col(&ch, row, "mNormalLeft").parse().unwrap_or(0),
                        csv_col(&ch, row, "mNormalTop").parse().unwrap_or(0),
                        csv_col(&ch, row, "mNormalRight").parse().unwrap_or(0),
                        csv_col(&ch, row, "mNormalBottom").parse().unwrap_or(0),
                    ],
                })
            };
            let press_raw = csv_col(&ch, row, "mPressedFileName");
            let pressed = if press_raw.is_empty() {
                None
            } else {
                Some(SpriteCut {
                    texture: normalize_texture_stem(press_raw),
                    uv: [
                        csv_col(&ch, row, "mPressedLeft").parse().unwrap_or(0),
                        csv_col(&ch, row, "mPressedTop").parse().unwrap_or(0),
                        csv_col(&ch, row, "mPressedRight").parse().unwrap_or(0),
                        csv_col(&ch, row, "mPressedBottom").parse().unwrap_or(0),
                    ],
                })
            };
            let bg_op = csv_col(&ch, row, "mBackgroundOpacity").parse::<f32>().unwrap_or(0.0).clamp(0.0, 1.0);
            // Help info (`12`) only shows a dark strip when it actually has text, handled in `view`.
            let backdrop = if bg_op > 0.001 && index != CTL_HELP_INFO {
                Some([
                    csv_col(&ch, row, "mBackgroundRed").parse().unwrap_or(0),
                    csv_col(&ch, row, "mBackgroundGreen").parse().unwrap_or(0),
                    csv_col(&ch, row, "mBackgroundBlue").parse().unwrap_or(0),
                    (bg_op * 255.0).round() as u8,
                ])
            } else {
                None
            };
            let border_width = csv_col(&ch, row, "mBorderThickness").parse::<f32>().unwrap_or(0.0);
            let text_color = [
                csv_col(&ch, row, "mTextForegroundRed").parse().unwrap_or(255),
                csv_col(&ch, row, "mTextForegroundGreen").parse().unwrap_or(255),
                csv_col(&ch, row, "mTextForegroundBlue").parse().unwrap_or(255),
                255,
            ];
            let align = TextAlign::from_db(csv_col(&ch, row, "mTextAlignment").parse().unwrap_or(0));
            controls.push(ControlDef {
                index,
                role,
                rect_frac,
                normal,
                pressed,
                backdrop,
                border_width,
                font: None,
                text_color,
                align,
                group: csv_col(&ch, row, "mGroup").parse().unwrap_or(0),
                // The form installs its help label hidden, even when the row is visible.
                default_visible: index != CTL_HELP_INFO && csv_col(&ch, row, "mIsVisible") == "1",
                help_id: csv_col(&ch, row, "mStringTableID").parse().unwrap_or(0),
                fit_text: csv_col(&ch, row, "mFitRectToText") == "1",
                blocks_world_clicks: blocks_world_clicks(index, role),
            });
        }
        controls.sort_by_key(|c| c.index);
        if backgrounds.is_empty() || controls.is_empty() {
            return Err("form 11 tables contain no scott_main_game_form backgrounds or controls".to_owned());
        }
        Ok(Form11Db { backgrounds, controls, initial_labels, blink_rates })
    }

    /// Faithful built-in form 11 definition for unit tests when `Data/db/` is not on disk.
    pub fn builtin() -> Self {
        let cut = |tex: &str, uv: [i32; 4]| SpriteCut { texture: tex.to_owned(), uv };
        let bg_bmp = |id, priority, rect_frac, tex, uv, default_visible| BgDef {
            id,
            priority,
            rect_frac,
            fill: BgFillSpec::Bitmap(cut(tex, uv)),
            default_visible,
        };
        let bg_tile = |id, priority, rect_frac, tex, uv, across, down, default_visible| BgDef {
            id,
            priority,
            rect_frac,
            fill: BgFillSpec::Tiled { cut: cut(tex, uv), across, down },
            default_visible,
        };
        let bg_solid = |id, priority, rect_frac, color, default_visible| BgDef {
            id,
            priority,
            rect_frac,
            fill: BgFillSpec::Solid(color),
            default_visible,
        };

        let mut backgrounds = vec![
            bg_tile(
                BG_UNIT_INFO_TRANSLUCENT,
                1,
                [0.0, 0.7208, 0.17, 0.9417],
                "ingamebackground_01b",
                [168, 142, 256, 212],
                3.0909,
                3.7857,
                false,
            ),
            bg_solid(BG_MINIMAP_LEFT, 1, [0.83125, 0.7233, 0.83875, 0.9417], [0, 0, 0, 255], true),
            bg_tile(
                BG_NO_UNIT_INFO,
                1,
                [0.0, 0.9042, 0.175, 0.9417],
                "ingamebackground_01a",
                [96, 84, 256, 128],
                1.75,
                1.0227,
                true,
            ),
            bg_solid(BG_MINIMAP_TOP, 1, [0.8381, 0.7233, 1.0, 0.7258], [0, 0, 0, 255], true),
            bg_solid(BG_MINIMAP_RIGHT, 1, [0.99875, 0.7258, 1.0, 0.9392], [0, 0, 0, 255], true),
            bg_solid(BG_MINIMAP_BOTTOM, 1, [0.8381, 0.9383, 1.0, 0.9417], [0, 0, 0, 255], true),
            bg_bmp(BG_UNIT_ICONS_LEFT, 2, [0.0, 0.9417, 0.125, 1.0], "ingamebackground_01b", [0, 70, 200, 140], true),
            bg_tile(
                BG_UNIT_ICONS_MIDDLE,
                2,
                [0.125, 0.9417, 0.375, 1.0],
                "ingamebackground_01b",
                [0, 0, 200, 70],
                2.0,
                1.0,
                true,
            ),
            bg_bmp(BG_UNIT_ICONS_RIGHT, 2, [0.375, 0.9417, 0.5, 1.0], "ingamebackground_01b", [199, 70, -1, 140], true),
            bg_tile(
                BG_SAVED_GROUPS_END,
                2,
                [0.5, 0.9417, 1.0, 1.0],
                "ingamebackground_01b",
                [0, 0, 200, 70],
                4.0,
                1.0,
                true,
            ),
            bg_tile(
                BG_TOP_BAR_TILEABLE,
                2,
                [0.0, 0.0, 1.0, 0.0292],
                "ingamebackground_01a",
                [60, 164, 186, 199],
                12.6984,
                1.0,
                true,
            ),
            bg_bmp(
                BG_UNIT_INFO_TOP_EDGE,
                2,
                [0.0, 0.715, 0.16, 0.7233],
                "ingamebackground_01a",
                [0, 199, 256, 209],
                false,
            ),
            bg_bmp(
                BG_UNIT_INFO_TOP_RIGHT,
                2,
                [0.16, 0.715, 0.18625, 0.8492],
                "ingamebackground_01a",
                [3, 0, 43, 161],
                false,
            ),
            bg_bmp(
                BG_MINIMAP_TOP_LEFT,
                2,
                [0.81375, 0.715, 0.84, 0.8492],
                "ingamebackground_01a",
                [42, 0, 2, 161],
                true,
            ),
            bg_bmp(
                BG_MINIMAP_TOP_EDGE,
                2,
                [0.84, 0.715, 1.0, 0.7233],
                "ingamebackground_01a",
                [255, 199, -1, 209],
                true,
            ),
            bg_tile(
                BG_RESOURCE_BAR,
                2,
                [0.175, 0.9042, 0.8256, 0.9417],
                "ingamebackground_01a",
                [87, 211, 256, 256],
                6.1598,
                1.0,
                true,
            ),
            bg_solid(BG_EPOCH_TRANSLUCENT, 3, [0.3125, 0.0025, 0.6881, 0.0267], [0, 0, 0, 89], true),
            bg_tile(
                BG_SAVED_GROUPS,
                3,
                [0.5, 0.9417, 0.8756, 1.0],
                "ingamebackground_01a",
                [186, 129, 255, 199],
                8.7101,
                1.0,
                false,
            ),
            bg_bmp(
                BG_EPOCH_LEFT_BOOKEND,
                3,
                [0.2356, 0.0, 0.3125, 0.0292],
                "ingamebackground_01a",
                [59, 129, 186, 164],
                true,
            ),
            bg_bmp(
                BG_EPOCH_RIGHT_BOOKEND,
                3,
                [0.6881, 0.0, 0.765, 0.0292],
                "ingamebackground_01a",
                [185, 129, 58, 164],
                true,
            ),
            bg_bmp(
                BG_UNIT_INFO_BOTTOM_RIGHT,
                3,
                [0.16, 0.8492, 0.18625, 0.9417],
                "ingamebackground_01a",
                [53, 0, 93, 112],
                false,
            ),
            bg_bmp(
                BG_MINIMAP_BOTTOM_LEFT,
                3,
                [0.81375, 0.8492, 0.84, 0.9417],
                "ingamebackground_01a",
                [92, 0, 52, 112],
                true,
            ),
            bg_bmp(BG_ICON_STONE, 4, [0.3956, 0.9125, 0.4288, 0.9417], "ingamebackground_01a", [95, 0, 147, 35], true),
            bg_bmp(BG_ICON_GOLD, 4, [0.5056, 0.9125, 0.5388, 0.9417], "ingamebackground_01a", [147, 0, 199, 35], true),
            bg_bmp(BG_ICON_WOOD, 4, [0.2913, 0.9125, 0.3244, 0.9417], "ingamebackground_01a", [199, 0, 251, 35], true),
            bg_bmp(BG_ICON_FOOD, 4, [0.1875, 0.9125, 0.2206, 0.9417], "ingamebackground_01a", [95, 35, 147, 70], true),
            bg_bmp(BG_ICON_IRON, 4, [0.6113, 0.9125, 0.6444, 0.9417], "ingamebackground_01a", [147, 35, 199, 70], true),
            bg_bmp(
                BG_ICON_POPULATION,
                4,
                [0.72, 0.9125, 0.7531, 0.9417],
                "ingamebackground_01a",
                [199, 35, 251, 70],
                true,
            ),
            bg_solid(BG_UNIT_BEHAVIOR, 5, [0.1806, 0.7442, 0.3406, 0.7975], [0, 0, 0, 153], false),
            bg_solid(BG_FORMATION, 5, [0.2206, 0.7442, 0.5406, 0.7975], [0, 0, 0, 153], false),
        ];
        backgrounds.sort_by_key(|b| (b.priority, b.id));

        let btn = |index, rect_frac, tex: &str, norm_uv, press_uv| ControlDef {
            index,
            role: ControlRole::Button,
            rect_frac,
            normal: Some(cut(tex, norm_uv)),
            pressed: Some(cut(tex, press_uv)),
            backdrop: None,
            border_width: 0.0,
            font: None,
            text_color: [255, 255, 255, 255],
            align: TextAlign::Center,
            group: 0,
            default_visible: false,
            help_id: 0,
            fit_text: false,
            blocks_world_clicks: true,
        };
        let lbl = |index, rect_frac, align, backdrop, blocks| ControlDef {
            index,
            role: ControlRole::Label,
            rect_frac,
            normal: None,
            pressed: None,
            backdrop,
            border_width: 0.0,
            font: None,
            text_color: [255, 255, 255, 255],
            align,
            group: 0,
            default_visible: false,
            help_id: 0,
            fit_text: false,
            blocks_world_clicks: blocks,
        };

        let mut controls = vec![
            btn(CTL_DIPLOMACY, [0.0469, 0.0, 0.0856, 0.0283], "topbuttons", [14, 1, 76, 35], [103, 1, 165, 35]),
            btn(CTL_CHAT, [0.9581, 0.0, 0.9969, 0.0283], "topbuttons", [14, 176, 76, 210], [103, 176, 165, 210]),
            btn(CTL_OPTIONS, [0.0031, 0.0, 0.0419, 0.0283], "topbuttons", [14, 71, 76, 105], [103, 71, 165, 105]),
            btn(CTL_CIV_BUILDER, [0.0906, 0.0, 0.1263, 0.0283], "topbuttons", [14, 36, 76, 70], [103, 36, 165, 70]),
            lbl(CTL_FOOD, [0.2238, 0.9142, 0.275, 0.9375], TextAlign::Left, None, true),
            lbl(CTL_WOOD, [0.33, 0.9142, 0.3813, 0.9375], TextAlign::Left, None, true),
            lbl(CTL_STONE, [0.4369, 0.9142, 0.4881, 0.9375], TextAlign::Left, None, true),
            lbl(CTL_GOLD, [0.5438, 0.9142, 0.595, 0.9375], TextAlign::Left, None, true),
            lbl(CTL_IRON, [0.65, 0.9142, 0.7013, 0.9375], TextAlign::Left, None, true),
            lbl(CTL_HELP_INFO, [0.0, 0.9733, 1.0, 1.0], TextAlign::Left, None, true),
            lbl(CTL_WIN_LOSE, [0.625, 0.0333, 0.9906, 0.0692], TextAlign::Right, Some([0, 0, 0, 77]), false),
            lbl(CTL_POPULATION, [0.755, 0.9142, 0.8075, 0.9375], TextAlign::Center, None, true),
            lbl(CTL_TITLE, [0.3125, 0.0, 0.6875, 0.0283], TextAlign::Center, None, true),
            ControlDef {
                index: CTL_MINIMAP,
                role: ControlRole::MiniMap,
                rect_frac: [0.8388, 0.7258, 0.9988, 0.9392],
                normal: None,
                pressed: None,
                backdrop: None,
                border_width: 0.0,
                font: None,
                text_color: [255, 255, 255, 255],
                align: TextAlign::Left,
                group: 0,
                default_visible: false,
                help_id: 0,
                fit_text: false,
                blocks_world_clicks: true,
            },
            ControlDef {
                index: CTL_HP_BAR,
                role: ControlRole::StatusBar,
                rect_frac: [0.0544, 0.775, 0.1506, 0.8292],
                normal: None,
                pressed: None,
                backdrop: Some([255, 255, 255, 38]),
                border_width: 1.0,
                font: None,
                text_color: [255, 255, 255, 255],
                align: TextAlign::Center,
                group: 0,
                default_visible: false,
                help_id: 0,
                fit_text: false,
                blocks_world_clicks: true,
            },
            ControlDef {
                index: CTL_PORTRAIT,
                role: ControlRole::Portrait,
                rect_frac: [0.0056, 0.7742, 0.0525, 0.8283],
                normal: None,
                pressed: None,
                backdrop: Some([18, 16, 12, 230]),
                border_width: 1.0,
                font: None,
                text_color: [255, 255, 255, 255],
                align: TextAlign::Center,
                group: 0,
                default_visible: false,
                help_id: 0,
                fit_text: false,
                blocks_world_clicks: true,
            },
            lbl(CTL_UNIT_NAME, [0.0, 0.7508, 0.16, 0.7733], TextAlign::Left, None, true),
            ControlDef {
                index: CTL_SECONDARY_BAR,
                role: ControlRole::StatusBar,
                rect_frac: [0.0544, 0.8308, 0.1506, 0.8858],
                normal: None,
                pressed: None,
                backdrop: Some([255, 255, 255, 38]),
                border_width: 1.0,
                font: None,
                text_color: [255, 255, 255, 255],
                align: TextAlign::Center,
                group: 0,
                default_visible: false,
                help_id: 0,
                fit_text: false,
                blocks_world_clicks: true,
            },
            lbl(CTL_CIV_NAME, [0.0, 0.725, 0.16, 0.748], TextAlign::Center, None, true),
            lbl(CTL_GAME_CLOCK, [0.7625, 0.0, 0.8656, 0.0283], TextAlign::Center, Some([0, 0, 0, 255]), true),
            btn(CTL_BRIEFING, [0.8719, 0.0, 0.9106, 0.0283], "topbuttons", [14, 141, 76, 175], [103, 141, 165, 175]),
            btn(CTL_IDLE_CITIZEN, [0.8888, 0.9517, 0.925, 0.9983], "mgbevels", [95, 0, 152, 57], [153, 0, 210, 57]),
            btn(CTL_HIDDEN_UNITS, [0.9256, 0.9517, 0.9619, 0.9983], "mgbevels", [0, 67, 57, 124], [58, 67, 115, 124]),
            btn(
                CTL_MINIMAP_FLARE,
                [0.9625, 0.9517, 0.9988, 0.9983],
                "mgbevels",
                [116, 67, 173, 124],
                [174, 67, 231, 124],
            ),
            btn(
                CTL_LARGE_CIV_BUILDER_ALERT,
                [0.9125, 0.6542, 0.9531, 0.7167],
                "mgbevels",
                [0, 158, 32, 190],
                [0, 158, 32, 190],
            ),
            btn(
                CTL_LARGE_SCEN_BRIEFING_ALERT,
                [0.9588, 0.6567, 0.9994, 0.7167],
                "mgbevels",
                [0, 193, 32, 222],
                [0, 193, 32, 222],
            ),
            btn(
                CTL_CANCEL_UI_MODE,
                [0.2606, 0.8492, 0.3006, 0.9008],
                "but_cancel input",
                [1, 1, 64, 64],
                [1, 1, 64, 64],
            ),
            btn(
                CTL_PREV_MESSAGES,
                [0.9144, 0.0, 0.9531, 0.0283],
                "topbuttons",
                [14, 211, 76, 245],
                [103, 211, 165, 245],
            ),
        ];

        // 3x3 command card slots (78..=86, bottom-to-top).
        let cmd_rects: [[f32; 4]; CTL_ACTION_COUNT] = [
            [0.1806, 0.8508, 0.2206, 0.9042],
            [0.2206, 0.8508, 0.2606, 0.9042],
            [0.2606, 0.8508, 0.3006, 0.9042],
            [0.1806, 0.7975, 0.2206, 0.8508],
            [0.2206, 0.7975, 0.2606, 0.8508],
            [0.2606, 0.7975, 0.3006, 0.8508],
            [0.1806, 0.7442, 0.2206, 0.7975],
            [0.2206, 0.7442, 0.2606, 0.7975],
            [0.2606, 0.7442, 0.3006, 0.7975],
        ];
        for (i, r) in cmd_rects.into_iter().enumerate() {
            controls.push(ControlDef {
                index: CTL_ACTION_FIRST + i as u32,
                role: ControlRole::Button,
                rect_frac: r,
                normal: Some(cut("act_borderup", [0, 0, 63, 63])),
                pressed: Some(cut("act_borderdown", [0, 0, 63, 63])),
                backdrop: None,
                border_width: 0.0,
                font: None,
                text_color: [255, 255, 255, 255],
                align: TextAlign::Center,
                group: 0,
                default_visible: false,
                help_id: 0,
                fit_text: false,
                blocks_world_clicks: true,
            });
        }

        // 10 control group buttons (212..=221).
        for i in 0..CTL_CONTROL_GROUP_COUNT {
            let x0 = 0.5 + i as f32 * 0.03875;
            controls.push(btn(
                CTL_CONTROL_GROUP_FIRST + i as u32,
                [x0, 0.9517, x0 + 0.03875, 0.9983],
                "mgbevels",
                [0, 0, 40, 40],
                [40, 40, 0, 0],
            ));
        }

        // 7 chat lines (101..=107).
        for i in 0..CTL_CHAT_LINE_COUNT {
            let y0 = 0.0292 + i as f32 * 0.0283;
            controls.push(lbl(
                CTL_CHAT_LINE_FIRST + i as u32,
                [0.0, y0, 0.925, y0 + 0.0283],
                TextAlign::Left,
                Some([0, 0, 0, 115]),
                false,
            ));
        }

        controls.sort_by_key(|c| c.index);
        Form11Db { backgrounds, controls, initial_labels: HashMap::new(), blink_rates: HashMap::new() }
    }
}

// =====================================================================================================================
// Minimap Seam (CPU pixels now, Renderer R3.8 GPU texture later)
// =====================================================================================================================

/// Clean seam between the HUD minimap widget and its pixel/texture producer.
///
/// In live wgpu rendering, [`MinimapSource::GpuView`] binds `Renderer::minimap()`'s persistent
/// `wgpu::TextureView` directly into `iced_wgpu`'s render pass with zero GPU readback.
/// In CPU `iced_tiny_skia` golden tests (and software fallbacks), [`MinimapSource::CpuPixels`] or
/// [`MinimapSource::GpuTexture`] provides an `image::Handle`.
#[derive(Clone, Debug, Default)]
pub enum MinimapSource {
    /// No map pixels yet (draws black fog-of-war).
    #[default]
    Empty,
    /// CPU-composited top-down RGBA8 pixels (`width * height * 4` bytes).
    CpuPixels { width: u32, height: u32, pixels: Vec<u8> },
    /// Pre-built iced `image::Handle` (used by unit tests / CPU fallback).
    GpuTexture(image::Handle),
    /// Shared `wgpu::TextureView` from `Renderer::minimap()` (zero GPU readback under `iced_wgpu`).
    GpuView { view: Arc<wgpu::TextureView>, revision: u64 },
}

impl PartialEq for MinimapSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Empty, Self::Empty) => true,
            (
                Self::CpuPixels { width: w1, height: h1, pixels: p1 },
                Self::CpuPixels { width: w2, height: h2, pixels: p2 },
            ) => w1 == w2 && h1 == h2 && p1 == p2,
            (Self::GpuTexture(a), Self::GpuTexture(b)) => a == b,
            (Self::GpuView { revision: r1, .. }, Self::GpuView { revision: r2, .. }) => r1 == r2,
            _ => false,
        }
    }
}

impl MinimapSource {
    /// Converts this source into an iced [`image::Handle`] for CPU/fallback rendering.
    pub fn to_handle(&self) -> Option<image::Handle> {
        match self {
            Self::Empty | Self::GpuView { .. } => None,
            Self::CpuPixels { width, height, pixels }
                if *width > 0 && *height > 0 && pixels.len() == (*width as usize) * (*height as usize) * 4 =>
            {
                Some(image::Handle::from_rgba(*width, *height, pixels.clone()))
            }
            Self::CpuPixels { .. } => None,
            Self::GpuTexture(h) => Some(h.clone()),
        }
    }

    /// Returns the shared `wgpu::TextureView` and revision when backed by a zero-readback GPU texture.
    pub fn gpu_view(&self) -> Option<(&wgpu::TextureView, u64)> {
        match self {
            Self::GpuView { view, revision } => Some((view.as_ref(), *revision)),
            _ => None,
        }
    }
}

/// Live minimap frame snapshot (pixels/texture + 4 normalized camera viewport trapezoid lines).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MinimapSnapshot {
    pub source: MinimapSource,
    /// Four line segments `[x0, y0, x1, y1]` in normalized `[0..1]` minimap coordinates.
    pub camera_lines: [[f32; 4]; 4],
    pub show_camera_lines: bool,
    /// The current ping is independent of the cached terrain and units texture.
    pub flare: Option<ee_iced::hud_widgets::MinimapFlare>,
}

impl MinimapSnapshot {
    /// GPU textures arrive on a separate channel. Keep the previous image and camera
    /// while still advancing or clearing the UI ping on every editor update.
    pub(super) fn refresh(&mut self, next: Self) {
        if next.source.to_handle().is_some() || next.source.gpu_view().is_some() {
            *self = next;
        } else {
            self.flare = next.flare;
        }
    }

    /// Builds a zero-readback minimap snapshot directly from `Renderer::minimap()`'s persistent `wgpu::TextureView`.
    /// When `gpu_composited_lines` is `true`, the GPU shader already drew the camera trapezoid into the texture, so
    /// CPU line drawing is disabled to avoid double-drawing.
    pub fn from_gpu_view(
        view: wgpu::TextureView,
        revision: u64,
        camera_lines: [[f32; 4]; 4],
        gpu_composited_lines: bool,
    ) -> Self {
        Self {
            source: MinimapSource::GpuView { view: Arc::new(view), revision },
            camera_lines,
            show_camera_lines: !gpu_composited_lines,
            flare: None,
        }
    }

    /// Builds a minimap snapshot from RGBA8 pixels (used by CPU/golden tests).
    pub fn from_gpu_readback(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        camera_lines: [[f32; 4]; 4],
        gpu_composited_lines: bool,
    ) -> Self {
        if width == 0 || height == 0 || rgba.len() != (width as usize) * (height as usize) * 4 {
            return Self::default();
        }
        Self {
            source: MinimapSource::GpuTexture(image::Handle::from_rgba(width, height, rgba)),
            camera_lines,
            show_camera_lines: !gpu_composited_lines,
            flare: None,
        }
    }
}

/// The visible face of one action or research button on the main form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommandFace {
    pub icon_id: Option<i32>,
    pub disabled: bool,
    pub queue_count: i32,
}

/// Detailed live state of a toolkit `EEUIFMGStatusBar` (`30, 31, 50, 51`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusBarDetail {
    pub cur: i32,
    pub max: i32,
    pub value_top: String,
    pub value_bottom: String,
    /// Unit-improvement icon cell index (`0..50` in `status_box::icon_cell_spec`).
    pub icon_index: Option<usize>,
    /// `1` blue, `2` yellow, `3` green.
    pub color_code: u8,
    /// `mEnabled`: whether the upgradeable button backdrop/border is shown.
    pub enabled: bool,
}

/// One slot in the selected-units icon bar (`CTL_UNIT_ICON_BAR` = 222).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveUnitIcon {
    pub button_id: i32,
    pub health: f32,
    pub marked: bool,
}

/// Live snapshot of the selected-units icon bar (`CTL_UNIT_ICON_BAR` = 222).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnitIconBarSnapshot {
    pub icon_w: f32,
    pub icon_h: f32,
    pub spacing: f32,
    pub slots: Vec<LiveUnitIcon>,
}

// =====================================================================================================================
// Live Snapshot & Host Trait
// =====================================================================================================================

/// Read-only host interface for form 11's live HUD controls and backgrounds on the UI thread.
pub trait HudHost {
    /// Live form size `(width, height)` in pixels (`UIForm::GetRectangle`).
    fn form_size(&mut self) -> (f32, f32);
    /// Live `(visible, [left, top, right, bottom])` of background `bg_id` in form pixels, if present.
    fn background_state(&mut self, bg: &BgDef) -> Option<(bool, [f32; 4])>;
    /// Localized string table entry (`gResource->GetString`).
    fn string(&mut self, id: u32) -> String;
    /// Current text of label control `control` (by `mFormIndex` on form 11).
    fn label_text(&mut self, control: u32) -> String;
    /// Player colour for a wonder countdown or the corresponding network lag indicator.
    fn player_color(&self, _control: u32) -> Option<[f32; 3]> {
        None
    }
    /// Whether control `control` is currently shown (`mDisplayMode != 0`).
    fn is_visible(&mut self, control: &ControlDef) -> bool;
    /// Live `[left, top, right, bottom]` rectangle of control `control` in form pixels, if present.
    fn control_rect(&mut self, control: &ControlDef) -> Option<[f32; 4]>;
    /// Status bar `(current, max)` for control `control`, if it is a status bar and visible.
    fn status_bar(&mut self, control: u32) -> Option<(i32, i32)>;
    /// Detailed status bar state (`EEUIFMGStatusBar`: icon, values, color, enabled) if available.
    fn status_bar_detail(&mut self, _control: u32) -> Option<StatusBarDetail> {
        None
    }
    fn blink_start(&self, _control: u32) -> Option<u64> {
        None
    }
    fn command_sprite(&self, _control: u32) -> Option<u32> {
        None
    }
    fn command_face(&mut self, _control: u32) -> CommandFace {
        CommandFace::default()
    }
    /// Dynamic `(normal, pressed)` unit-improvement icon indices (`0..50`) for attribute/upgrade buttons (`69..=77`).
    fn attr_icon_indices(&mut self, _control: u32) -> (Option<usize>, Option<usize>) {
        (None, None)
    }
    /// Live selected-units icon bar (`CTL_UNIT_ICON_BAR` = 222).
    fn unit_icon_bar(&mut self) -> UnitIconBarSnapshot {
        UnitIconBarSnapshot::default()
    }
    /// Selected unit or building, with both progress bars from the same update.
    fn portrait(&mut self, _width: f32) -> PortraitFace {
        PortraitFace::default()
    }
    fn portrait_help(&mut self) -> [String; 2] {
        Default::default()
    }
    fn dialog(&mut self) -> DialogFrame {
        DialogFrame::default()
    }

    fn chat_line(&mut self, _control: u32) -> Option<ChatLine> {
        None
    }
    fn improvement_help(&mut self, _ctl: &ControlDef) -> Option<String> {
        None
    }
    /// Dynamic help override. Zero keeps the database string.
    fn control_help_id(&mut self, control: u32) -> u32;
    /// Live minimap pixels/texture and camera viewport trapezoid lines.
    fn minimap(&mut self, rect_w: f32, rect_h: f32) -> MinimapSnapshot;
    /// Rectangles `[left, top, right, bottom]` (in form pixels) of visible forms stacked above form 11,
    /// used to clip HUD text underneath translucent dialogs (`UIForm::DrawClippedText`).
    fn covering_rects(&mut self) -> Vec<[f32; 4]> {
        Vec::new()
    }
}

/// Live state of one visible form 11 background.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveBackground {
    pub id: u32,
    /// Normalized `[x0, y0, x1, y1]` in `[0..1]` form coordinates.
    pub rect_frac: [f32; 4],
}

/// Live state of one visible form 11 control.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveControl {
    pub index: u32,
    /// Normalized `[x0, y0, x1, y1]` in `[0..1]` form coordinates.
    pub rect_frac: [f32; 4],
    pub text: String,
    pub player_color: Option<[f32; 3]>,
    pub disabled: bool,
    pub queue_count: i32,
    pub button_icon_id: Option<i32>,
    /// Behavior/formation button owning the normal and pressed sprites, even with its menu hidden.
    pub sprite_source: Option<u32>,
    pub blink_start: Option<u64>,
    pub attr_icons: (Option<usize>, Option<usize>),
    pub status: Option<(i32, i32)>,
    pub status_detail: Option<StatusBarDetail>,
    pub help: String,
}

/// The selected unit's icon and progress on control 42.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PortraitFace {
    pub icon_id: Option<i32>,
    pub progress: PortraitProgress,
}

/// Active training/research (green) and unit-improvement (yellow) progress bars on the HUD portrait (`CTL_PORTRAIT`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PortraitProgress {
    pub training: Option<f32>,
    pub improvement: Option<f32>,
}

/// Complete immutable snapshot of live form 11 HUD state read on the UI thread.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub backgrounds: Vec<LiveBackground>,
    pub controls: Vec<LiveControl>,
    pub minimap: MinimapSnapshot,
    pub unit_icon_bar: UnitIconBarSnapshot,
    pub portrait_progress: PortraitProgress,
    pub dialog: DialogFrame,
    pub chat: [Option<ChatLine>; CTL_CHAT_LINE_COUNT],
    pub portrait_help: [String; 2],
    /// Normalized `[x0, y0, x1, y1]` rectangles of visible dialogs stacked above form 11 (`DrawClippedText`).
    pub text_clip_rects: Vec<[f32; 4]>,
}

/// Form 11 uses proportional offsets throughout. Its bounds are inclusive and its controls
/// round each edge before pulling the right and bottom edges in by one pixel.
pub(crate) fn layout_pixels(rect: [f32; 4], size: (f32, f32)) -> [f32; 4] {
    let (w, h) = (size.0 + 1.0, size.1 + 1.0);
    let edge = |fraction: f32, span: f32| (fraction * span + 0.5).floor();
    [edge(rect[0], w), edge(rect[1], h), edge(rect[2], w) - 1.0, edge(rect[3], h) - 1.0]
}

impl ControlDef {
    pub(crate) fn layout_pixels(&self, size: (f32, f32)) -> [f32; 4] {
        let mut rect = layout_pixels(self.rect_frac, size);
        // The status box constructs these from the rounded rectangle's width and height.
        if self.role == ControlRole::StatusBar
            || (CTL_UPGRADE_FIRST..CTL_UPGRADE_FIRST + CTL_UPGRADE_COUNT as u32).contains(&self.index)
        {
            rect[2] -= 1.0;
            rect[3] -= 1.0;
        }
        rect
    }
}

fn normalize_rect(px: [f32; 4], w: f32, h: f32, fallback: [f32; 4]) -> [f32; 4] {
    if w > 1.0 && h > 1.0 && px[2] > px[0] && px[3] > px[1] {
        [px[0] / w, px[1] / h, px[2] / w, px[3] / h]
    } else {
        fallback
    }
}

impl Snapshot {
    /// Reads the current live HUD state from `host` using form 11's `db` definitions.
    pub fn read_with_db(host: &mut impl HudHost, db: &Form11Db) -> Snapshot {
        let (fw, fh) = host.form_size();
        let mut backgrounds = Vec::with_capacity(db.backgrounds.len());
        for bg in &db.backgrounds {
            if let Some((vis, px)) = host.background_state(bg) {
                if vis {
                    backgrounds.push(LiveBackground { id: bg.id, rect_frac: normalize_rect(px, fw, fh, bg.rect_frac) });
                }
            }
        }

        let mut controls = Vec::new();
        let mut minimap = MinimapSnapshot::default();
        let mut unit_icon_bar = UnitIconBarSnapshot::default();
        let mut portrait_progress = PortraitProgress::default();
        for ctl in &db.controls {
            if !host.is_visible(ctl) {
                continue;
            }
            let rect_frac =
                host.control_rect(ctl).map(|px| normalize_rect(px, fw, fh, ctl.rect_frac)).unwrap_or(ctl.rect_frac);

            if ctl.role == ControlRole::MiniMap {
                let rw = (rect_frac[2] - rect_frac[0]) * if fw > 1.0 { fw } else { DESIGN.width };
                let rh = (rect_frac[3] - rect_frac[1]) * if fh > 1.0 { fh } else { DESIGN.height };
                minimap = host.minimap(rw, rh);
            }
            if ctl.role == ControlRole::UnitIconBar {
                unit_icon_bar = host.unit_icon_bar();
            }

            let text = match ctl.role {
                ControlRole::Label | ControlRole::Button => host.label_text(ctl.index),
                _ => String::new(),
            };
            let CommandFace { icon_id: button_icon_id, disabled, queue_count } = match ctl.role {
                ControlRole::Button => host.command_face(ctl.index),
                ControlRole::Bitmap if ctl.index == CTL_DIALOG_PORTRAIT => host.command_face(ctl.index),
                ControlRole::Portrait => {
                    let portrait = host.portrait((rect_frac[2] - rect_frac[0]) * fw);
                    portrait_progress = portrait.progress;
                    CommandFace { icon_id: portrait.icon_id, ..Default::default() }
                }
                _ => CommandFace::default(),
            };
            let attr_icons = if ctl.role == ControlRole::Button
                && (CTL_UPGRADE_FIRST..CTL_UPGRADE_FIRST + CTL_UPGRADE_COUNT as u32).contains(&ctl.index)
            {
                host.attr_icon_indices(ctl.index)
            } else {
                (None, None)
            };
            let (status, status_detail) = if ctl.role == ControlRole::StatusBar {
                let detail = host.status_bar_detail(ctl.index);
                let values = detail.as_ref().map(|d| (d.cur, d.max)).or_else(|| host.status_bar(ctl.index));
                (values, detail)
            } else {
                (None, None)
            };
            let help_id = match host.control_help_id(ctl.index) {
                0 => ctl.help_id,
                id => id,
            };
            let help = host.improvement_help(ctl).unwrap_or_else(|| {
                if help_id != 0 {
                    host.string(help_id)
                } else {
                    String::new()
                }
            });

            controls.push(LiveControl {
                index: ctl.index,
                rect_frac,
                text,
                player_color: host.player_color(ctl.index),
                disabled,
                queue_count,
                button_icon_id,
                sprite_source: host.command_sprite(ctl.index),
                blink_start: host.blink_start(ctl.index),
                attr_icons,
                status,
                status_detail,
                help,
            });
        }

        let text_clip_rects = host
            .covering_rects()
            .into_iter()
            .filter_map(|px| {
                (fw > 1.0 && fh > 1.0 && px[2] > px[0] && px[3] > px[1]).then_some([
                    px[0] / fw,
                    px[1] / fh,
                    px[2] / fw,
                    px[3] / fh,
                ])
            })
            .collect();

        Snapshot {
            backgrounds,
            controls,
            minimap,
            unit_icon_bar,
            portrait_progress,
            dialog: host.dialog(),
            chat: std::array::from_fn(|i| host.chat_line(CTL_CHAT_LINE_FIRST + i as u32)),
            portrait_help: host.portrait_help(),
            text_clip_rects,
        }
    }

    /// Reads the current live HUD state using the built-in form 11 table (convenience for callers/tests).
    pub fn read(host: &mut impl HudHost) -> Snapshot {
        Self::read_with_db(host, &Form11Db::builtin())
    }
}

// =====================================================================================================================
// Assets & Pre-cut Sprite Atlas
// =====================================================================================================================

/// One row of `Data/db/dbbuttons.csv` (texture stem + 41-texel grid cell).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ButtonIconSpec {
    pub texture: String,
    pub col: i32,
    pub row: i32,
}

/// Lazy on-demand cache of decoded button textures and cut `image::Handle`s keyed by `dbbuttons` row ID.
#[derive(Debug, Default)]
struct ButtonIconCache {
    textures: HashMap<String, Option<Rgba>>,
    handles: HashMap<i32, Option<image::Handle>>,
    /// One current colour per static network icon, so changing a team frees its old texture.
    network: HashMap<u32, ([u8; 3], image::Handle)>,
}

fn load_button_specs(root: &Path) -> Result<HashMap<i32, ButtonIconSpec>, String> {
    let path = root.join("Data/db/dbbuttons.csv");
    let bytes = std::fs::read(&path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let (hdr, rows) = parse_eedata_csv(&bytes, "dbbuttons.csv")?;
    let mut out = HashMap::with_capacity(rows.len());
    for row in &rows {
        let Ok(id) = csv_col(&hdr, row, "row").parse::<i32>() else {
            continue;
        };
        let texture = normalize_texture_stem(csv_col(&hdr, row, "mFileName"));
        if texture.is_empty() {
            continue;
        }
        let col = csv_col(&hdr, row, "mColumn").parse::<i32>().unwrap_or(0);
        let r = csv_col(&hdr, row, "mRow").parse::<i32>().unwrap_or(0);
        out.insert(id, ButtonIconSpec { texture, col, row: r });
    }
    Ok(out)
}

/// Cuts one `EEButtonObject` face out of `tex` matching `ee_data::tables::button_cell`:
/// 40x40 texels at `(col*41 + 1, row*41 + 1)` on atlases `>= 256` wide, or `[1..w, 1..h]` for standalone icons.
fn cut_button_cell(tex: &Rgba, col: i32, row: i32) -> Rgba {
    if tex.width >= 256 {
        let x0 = (col.saturating_mul(41) + 1).max(0) as u32;
        let y0 = (row.saturating_mul(41) + 1).max(0) as u32;
        let x1 = (x0 + 40).min(tex.width);
        let y1 = (y0 + 40).min(tex.height);
        if x1 > x0 && y1 > y0 {
            return tex.cut(x0..x1, y0..y1);
        }
    } else if tex.width > 1 && tex.height > 1 {
        return tex.cut(1..tex.width, 1..tex.height);
    }
    tex.clone()
}

/// The editor only needs portraits and improvement cells from the HUD atlases.
#[derive(Clone, Debug, Default)]
pub(crate) struct UnitArt {
    pub icons: HashMap<usize, image::Handle>,
    specs: HashMap<i32, ButtonIconSpec>,
    cache: Arc<Mutex<ButtonIconCache>>,
}

impl UnitArt {
    pub(crate) fn load() -> Self {
        Self {
            icons: status_icons(&mut HashMap::new()),
            specs: load_button_specs(Path::new(".")).unwrap_or_default(),
            ..Default::default()
        }
    }

    pub(crate) fn portrait(&self, id: i32) -> Option<image::Handle> {
        button_icon(&self.cache, &self.specs, id)
    }
}

fn button_icon(cache: &Mutex<ButtonIconCache>, specs: &HashMap<i32, ButtonIconSpec>, id: i32) -> Option<image::Handle> {
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(cached) = cache.handles.get(&id) {
        return cached.clone();
    }
    let spec = specs.get(&id)?;
    if !cache.textures.contains_key(&spec.texture) {
        let loaded = theme::texture(&spec.texture).ok();
        cache.textures.insert(spec.texture.clone(), loaded);
    }
    let handle = cache.textures.get(&spec.texture).and_then(|opt| opt.as_ref()).and_then(|tex| {
        let cut = cut_button_cell(tex, spec.col, spec.row);
        (cut.width > 0 && cut.height > 0).then(|| cut.handle())
    });
    cache.handles.insert(id, handle.clone());
    handle
}

fn status_icons(raw_textures: &mut HashMap<String, Rgba>) -> HashMap<usize, image::Handle> {
    let mut status_icons = HashMap::new();
    for i in 0..50 {
        if let Some((stem, uv)) = crate::screens::status_box::icon_cell_spec(i) {
            if !raw_textures.contains_key(stem) {
                if let Ok(img) = theme::texture(stem) {
                    raw_textures.insert(stem.to_owned(), img);
                }
            }
            if let Some(tex) = raw_textures.get(stem) {
                let cut_img = cut_sprite(tex, uv);
                if cut_img.width > 0 && cut_img.height > 0 {
                    status_icons.insert(i, cut_img.handle());
                }
            }
        }
    }

    status_icons
}

impl StatusBarDetail {
    pub(crate) fn widget(
        &self,
        icons: &HashMap<usize, image::Handle>,
        font: Font,
        scale_y: f32,
        track_color: Color,
        text_color: Color,
    ) -> HudStatusBar {
        let frac = if self.max > 0 { (self.cur as f32 / self.max as f32).clamp(0.0, 1.0) } else { 0.0 };
        let fill_color = match self.color_code {
            1 => Color::from_rgb8(56, 132, 224),
            2 => Color::from_rgb8(224, 196, 48),
            _ => Color::from_rgb8(0, 255, 0),
        };
        let icon = self.icon_index.and_then(|i| icons.get(&i).cloned());
        let bar_text_size = (11.5 * scale_y).round().max(9.0);
        HudStatusBar::new(frac, fill_color, track_color, Color::from_rgb8(140, 130, 100))
            .icon(icon)
            .show_backdrop(false)
            .values(self.value_top.clone(), self.value_bottom.clone(), font, bar_text_size, text_color)
    }
}

/// Preloaded form 11 database definitions, fonts, and pre-cut HUD sprite handles.
#[derive(Clone, Debug)]
pub struct Assets {
    pub db: Form11Db,
    /// Form 11's designed height (`dbuiforms` `mDesignedHeight`: its window-scaled fonts scale by it).
    pub designed_height: f32,
    pub font_regular: Font,
    pub font_bold: Font,
    /// Pre-cut sprite handles keyed by [`SpriteCut`] (avoids per-frame PNG cutting).
    pub sprites: HashMap<SpriteCut, image::Handle>,
    /// Pre-cut unit-improvement / status-box icons (`0..50`, from `status_box::icon_cell_spec`).
    pub status_icons: HashMap<usize, image::Handle>,
    /// Disabled command button dither overlay (`textures\dither.png`).
    pub dither: Option<image::Handle>,
    /// `Data/db/dbbuttons.csv` row ID -> `(texture, col, row)`.
    pub button_specs: HashMap<i32, ButtonIconSpec>,
    button_cache: Arc<Mutex<ButtonIconCache>>,
}

impl Assets {
    /// Multiply the database sprite's RGB by the player's colour and retain its alpha.
    fn network_icon(&self, slot: u32, source: image::Handle, rgb: [f32; 3]) -> image::Handle {
        let image::Handle::Rgba { width, height, pixels, .. } = &source else { return source };
        let tint = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        let mut cache = self.button_cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, handle)) = cache.network.get(&slot).filter(|(color, _)| *color == tint) {
            return handle.clone();
        }
        let mut rgba = pixels.to_vec();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            for (channel, multiplier) in pixel.iter_mut().zip(tint) {
                *channel = ((u16::from(*channel) * u16::from(multiplier) + 127) / 255) as u8;
            }
        }
        let handle = image::Handle::from_rgba(*width, *height, rgba);
        cache.network.insert(slot, (tint, handle.clone()));
        handle
    }

    /// Resolves a `dbbuttons.csv` row ID to a cached `image::Handle` (lazy-cutting on first access).
    pub fn button_icon(&self, id: i32) -> Option<image::Handle> {
        button_icon(&self.button_cache, &self.button_specs, id)
    }

    /// Loads form 11's db definitions and preloads + cuts every referenced HUD texture from `Data/Textures/`.
    pub fn load(ui_db: &UiDb) -> Result<Self, String> {
        let mut db = Form11Db::load_from_root(Path::new("."))?;
        db.resolve_fonts(ui_db);
        let designed_height = ui_db.form(FORM_MAIN_GAME).ok_or("dbuiforms: no form 11")?.designed_height;
        let mut raw_textures: HashMap<String, Rgba> = HashMap::new();
        let mut cuts: Vec<SpriteCut> = Vec::new();

        for bg in &db.backgrounds {
            match &bg.fill {
                BgFillSpec::Bitmap(c) | BgFillSpec::Tiled { cut: c, .. } => cuts.push(c.clone()),
                BgFillSpec::Solid(_) => {}
            }
        }
        for ctl in &db.controls {
            if let Some(c) = &ctl.normal {
                cuts.push(c.clone());
            }
            if let Some(c) = &ctl.pressed {
                cuts.push(c.clone());
            }
        }

        let mut sprites = HashMap::new();
        for c in cuts {
            if sprites.contains_key(&c) || c.texture.is_empty() {
                continue;
            }
            if !raw_textures.contains_key(&c.texture) {
                if let Ok(img) = theme::texture(&c.texture) {
                    raw_textures.insert(c.texture.clone(), img);
                }
            }
            if let Some(tex) = raw_textures.get(&c.texture) {
                let cut_img = cut_sprite(tex, c.uv);
                if cut_img.width > 0 && cut_img.height > 0 {
                    sprites.insert(c, cut_img.handle());
                }
            }
        }

        let status_icons = status_icons(&mut raw_textures);
        let dither = theme::texture("dither").ok().map(|img| img.handle());
        let button_specs = load_button_specs(Path::new("."))?;

        Ok(Assets {
            db,
            designed_height,
            font_regular: theme::sans(iced_core::font::Weight::Normal),
            font_bold: theme::sans(iced_core::font::Weight::Bold),
            sprites,
            status_icons,
            dither,
            button_specs,
            button_cache: Arc::new(Mutex::new(ButtonIconCache::default())),
        })
    }

    /// Synthetic HUD assets for unit & `iced_tiny_skia` golden tests (no `Data/` files required).
    #[cfg(test)]
    pub fn synthetic() -> Self {
        let mut db = Form11Db::builtin();
        let ui_db = UiDb::repo();
        db.resolve_fonts(&ui_db);
        let mut sprites = HashMap::new();

        let make_solid = |w: u32, h: u32, rgba: [u8; 4]| -> image::Handle {
            let mut pixels = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    let edge = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
                    let c = if edge {
                        [rgba[0].saturating_sub(36), rgba[1].saturating_sub(36), rgba[2].saturating_sub(36), rgba[3]]
                    } else {
                        rgba
                    };
                    pixels.extend_from_slice(&c);
                }
            }
            Rgba { width: w, height: h, pixels }.handle()
        };

        let stone = make_solid(16, 16, [132, 128, 118, 255]);
        let stone_dark = make_solid(16, 16, [92, 90, 84, 255]);
        let icon_gold = make_solid(16, 16, [196, 168, 92, 255]);
        let bevel = make_solid(16, 16, [118, 120, 116, 255]);
        let bevel_down = make_solid(16, 16, [84, 86, 82, 255]);
        let cancel_red = make_solid(16, 16, [148, 44, 40, 255]);

        for bg in &db.backgrounds {
            match &bg.fill {
                BgFillSpec::Bitmap(c) | BgFillSpec::Tiled { cut: c, .. } => {
                    let handle = if c.texture.contains("01b") { stone_dark.clone() } else { stone.clone() };
                    sprites.entry(c.clone()).or_insert(handle);
                }
                BgFillSpec::Solid(_) => {}
            }
        }
        for ctl in &db.controls {
            if let Some(c) = &ctl.normal {
                let h = if c.texture.contains("cancel") {
                    cancel_red.clone()
                } else if c.texture.contains("topbuttons") {
                    icon_gold.clone()
                } else {
                    bevel.clone()
                };
                sprites.entry(c.clone()).or_insert(h);
            }
            if let Some(c) = &ctl.pressed {
                sprites.entry(c.clone()).or_insert_with(|| bevel_down.clone());
            }
        }

        Assets {
            db,
            designed_height: ui_db.form(FORM_MAIN_GAME).map_or(1200.0, |f| f.designed_height),
            font_regular: theme::sans(iced_core::font::Weight::Normal),
            font_bold: theme::sans(iced_core::font::Weight::Bold),
            sprites,
            status_icons: HashMap::new(),
            dither: None,
            button_specs: HashMap::new(),
            button_cache: Arc::new(Mutex::new(ButtonIconCache::default())),
        }
    }
}

// =====================================================================================================================
// Messages, Actions & State Machine
// =====================================================================================================================

/// Events produced by interacting with the HUD widgets.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// Clicked toolkit control `index` (`mFormIndex` on form 11) with mouse button + modifiers.
    ControlClicked(u32, ButtonClick),
    PortraitClicked {
        top: bool,
    },
    /// Left/right click or left-drag on the minimap (`CTL_MINIMAP`, normalized `[0..1]` coords).
    Minimap(MinimapEvent),
    /// Left/right click on a unit slot in the selected-units icon bar (`CTL_UNIT_ICON_BAR`).
    UnitIconClicked(UnitIconClick),
    /// Finish selecting marked units when Shift is released.
    FinishIconSelection,
}

/// Actions dispatched back to the game on the UI thread.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Dispatch a `screens::main_game` event (`EE_SCREENS_MG_*`).
    MainGameEvent(u32),
    /// Dispatch a `screens::main_game_options` event (`EE_SCREENS_GO_*`).
    OptionsEvent(u32),
    /// Invoke the action or research slot with the modifiers captured by the HUD.
    Command { control: u32, right_button: bool, shift: bool },
    /// Select the next idle citizen or military unit, adding it to the selection with Shift.
    SelectIdle { unit: IdleUnit, shift: bool },
    /// Group number in the saved-group table (0..10), with the HUD's captured modifiers.
    SavedGroup { group: u32, click: ButtonClick },
    /// Cancel training or an improvement in the indicated half of the portrait.
    CancelPortrait { top: bool },
    /// Buy (left) or sell (right) the selected unit's improvement.
    Upgrade { control: u32, right_button: bool },
    /// The clicked point and layout of the minimap that received the event.
    Minimap { event: MinimapEvent, size_fraction: (f32, f32), border: f32 },
    /// Forward a unit-icon-bar left/right click (select / type-select / Shift-collect / right-deselect / unload).
    UnitIconClick(UnitIconClick),
    /// Finish selecting marked units when Shift is released.
    FinishIconSelection,
}

/// The left-click action of a form 11 control, if bound.
pub fn action_for_control(control: u32) -> Option<Action> {
    action_for_control_click(control, ButtonClick::default())
}

/// Commands, improvements, saved groups and cancel handle both buttons. Other form 11 events
/// bind only to a left release. A right click on them must not trigger their left action.
pub fn action_for_control_click(control: u32, click: ButtonClick) -> Option<Action> {
    if let Some(control) = super::hud_model::command_slot(FORM_MAIN_GAME, control) {
        return Some(Action::Command { control, right_button: click.right_button, shift: click.shift });
    }
    if (CTL_CONTROL_GROUP_FIRST..CTL_CONTROL_GROUP_FIRST + CTL_CONTROL_GROUP_COUNT as u32).contains(&control) {
        return Some(Action::SavedGroup { group: control - CTL_CONTROL_GROUP_FIRST, click });
    }
    if status_bar_slot(control).is_some()
        || (CTL_UPGRADE_FIRST..CTL_UPGRADE_FIRST + CTL_UPGRADE_COUNT as u32).contains(&control)
    {
        return Some(Action::Upgrade { control, right_button: click.right_button });
    }
    if control == CTL_CANCEL_UI_MODE {
        // The original main form explicitly bound both releases when it opened.
        return Some(Action::MainGameEvent(EE_SCREENS_MG_CANCEL_UI_MODE));
    }
    if click.right_button {
        return None;
    }
    Some(match control {
        CTL_IDLE_CITIZEN => Action::SelectIdle { unit: IdleUnit::Citizen, shift: click.shift },
        CTL_IDLE_MILITARY => Action::SelectIdle { unit: IdleUnit::Military, shift: click.shift },
        CTL_RALLY_FIGHTER => Action::MainGameEvent(EE_SCREENS_MG_RALLY_FIGHTER),
        CTL_RALLY_BOMBER => Action::MainGameEvent(EE_SCREENS_MG_RALLY_BOMBER),
        CTL_RALLY_ATOMIC => Action::MainGameEvent(EE_SCREENS_MG_RALLY_ATOMIC),
        CTL_BEHAVIOR_SCOUT => Action::MainGameEvent(EE_SCREENS_MG_BEHAVIOR_SCOUT),
        CTL_BEHAVIOR_GUARD => Action::MainGameEvent(EE_SCREENS_MG_BEHAVIOR_GUARD),
        CTL_BEHAVIOR_AGGRESSIVE => Action::MainGameEvent(EE_SCREENS_MG_BEHAVIOR_AGGRESSIVE),
        CTL_BEHAVIOR_STAND_GROUND => Action::MainGameEvent(EE_SCREENS_MG_BEHAVIOR_STAND_GROUND),
        CTL_FORMATION_FIRST..=CTL_FORMATION_LAST => {
            Action::MainGameEvent(EE_SCREENS_MG_FORMATION + (control - CTL_FORMATION_FIRST))
        }
        CTL_OPTIONS => Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_OPTIONS),
        CTL_DIPLOMACY => Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_DIPLOMACY),
        CTL_CIV_BUILDER | CTL_LARGE_CIV_BUILDER_ALERT => Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_CIV_BUILDER),
        CTL_GAME_CLOCK => Action::MainGameEvent(EE_SCREENS_MG_TOGGLE_CLOCK),
        CTL_BRIEFING | CTL_LARGE_SCEN_BRIEFING_ALERT => Action::OptionsEvent(EE_SCREENS_GO_DISPLAY_INTRO),
        CTL_PREV_MESSAGES => Action::MainGameEvent(EE_SCREENS_MG_PREVIOUS_MESSAGES),
        CTL_CHAT => Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_CHAT),
        CTL_HIDDEN_UNITS => Action::MainGameEvent(EE_SCREENS_MG_TOGGLE_HIDDEN),
        CTL_MINIMAP_FLARE => Action::MainGameEvent(EE_SCREENS_MG_FLARE),
        _ => return None,
    })
}

/// Live state of the iced in-game HUD overlay.
pub struct HudScreen {
    assets: Assets,
    snapshot: Snapshot,
    /// Optional GPU-composited minimap override from Renderer R3.8 (`Renderer::minimap()`), cached by revision.
    gpu_minimap: Option<(u64, MinimapSnapshot)>,
    /// The pointer can leave a panel for the world without sending iced a mouse event.
    now_ms: u64,
    last_pointer: Option<Point>,
    button_hover: Option<(u32, u64)>,
    button_help: Option<LiveControl>,
    bg_by_id: HashMap<u32, usize>,
    ctl_by_index: HashMap<u32, usize>,
    /// The toolkit's fonts, for the sizes `SetupFont` gives the controls' fonts (`toolkit_text`).
    fonts: FontCache,
}

/// Returns `true` when `point` falls inside any HUD panel rectangle (used for 3D world click pass-through).
pub fn is_point_in_rects(point: Point, rects: &[Rectangle]) -> bool {
    rects.iter().any(|r| r.contains(point))
}

fn frac_to_rect(frac: [f32; 4], viewport: Size) -> Rectangle {
    theme::scale_frac_rect(frac, viewport)
}

/// The behavior and formation menus supply both faces of the corresponding command button.
pub(crate) fn command_sprite_source(slot: u32) -> bool {
    matches!(
        slot,
        CTL_BEHAVIOR_STAND_GROUND
            | CTL_BEHAVIOR_AGGRESSIVE
            | CTL_BEHAVIOR_SCOUT
            | CTL_BEHAVIOR_GUARD
            | CTL_FORMATION_FIRST..=CTL_FORMATION_LAST
    )
}

pub(crate) fn status_bar_slot(index: u32) -> Option<usize> {
    [CTL_HP_BAR, CTL_MIDDLE_STATUS, CTL_SMALL_STATUS_BAR, CTL_SECONDARY_BAR].iter().position(|slot| *slot == index)
}

/// Buttons whose actions, help and visibility no longer need a toolkit widget.
pub(crate) fn model_button(slot: u32) -> bool {
    if super::hud_model::command_slot(FORM_MAIN_GAME, slot).is_some()
        || slot == CTL_PORTRAIT
        || status_bar_slot(slot).is_some()
        || (CTL_UPGRADE_FIRST..CTL_UPGRADE_FIRST + CTL_UPGRADE_COUNT as u32).contains(&slot)
    {
        return true;
    }
    if (CTL_CONTROL_GROUP_FIRST..CTL_CONTROL_GROUP_FIRST + CTL_CONTROL_GROUP_COUNT as u32).contains(&slot) {
        return true;
    }
    matches!(
        slot,
        CTL_OPTIONS | CTL_CIV_BUILDER | CTL_BRIEFING | CTL_LARGE_CIV_BUILDER_ALERT | CTL_LARGE_SCEN_BRIEFING_ALERT
    ) || command_sprite_source(slot)
        || matches!(slot, CTL_DIPLOMACY..=CTL_CHAT | CTL_IDLE_CITIZEN..=CTL_RALLY_ATOMIC
        | CTL_HIDDEN_UNITS | CTL_MINIMAP_FLARE | CTL_CANCEL_UI_MODE | CTL_PREV_MESSAGES)
}

/// RefreshStatus visits player 1 through 8 in descending slot order.
pub(crate) fn is_lag_icon(slot: u32) -> bool {
    let first = crate::screens::main_form::EE_SCREENS_MF_CTL_LAG_LAST as u32;
    (first..first + 8).contains(&slot)
}

/// Form 11's help, countdowns, result and clock use the database's mFitRectToText.
pub(crate) fn fits_text(index: u32) -> bool {
    matches!(index, CTL_HELP_INFO..=23 | CTL_GAME_CLOCK)
}

/// Size the font from the original row and then fit the text, as label_fit::fit_line does.
/// MainGame's SetHelpTextPopupLocation leaves the help strip on its database row.
fn fitted_label(
    fonts: &FontCache,
    def: &ControlDef,
    text: &str,
    size: (f32, f32),
    designed_height: f32,
) -> Option<[f32; 4]> {
    let [left, top, right, bottom] = def.layout_pixels(size);
    // Form 11 uses exclusive coordinates. SetupFont adds a pixel back to the
    // lower and right edges (controls_table::font_rect) before computing the size.
    let rect = Rectangle { x: left, y: top, width: right - left + 2.0, height: bottom - top + 2.0 };
    let font = fonts.control(def.font?, rect, def.border_width, size.1 + 1.0, designed_height)?;
    use ee_base::plat_ui::label_fit::{fit_line, Align};
    let align = match def.align {
        TextAlign::Left => Align::Left,
        TextAlign::Center => Align::Center,
        TextAlign::Right => Align::Right,
    };
    let row = ee_base::plat_ui::rect::UiRect::new(left, top, right, bottom);
    let r = fit_line(row, align, font.measure(text) as f32, font.line_height() as f32);
    Some([r.left, r.top, r.right, r.bottom])
}

fn rgba_color(c: [u8; 4]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], c[3] as f32 / 255.0)
}

impl HudScreen {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        let bg_by_id = assets.db.backgrounds.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
        let ctl_by_index = assets.db.controls.iter().enumerate().map(|(i, c)| (c.index, i)).collect();
        HudScreen {
            assets,
            snapshot,
            gpu_minimap: None,
            now_ms: 0,
            last_pointer: None,
            button_hover: None,
            button_help: None,
            bg_by_id,
            ctl_by_index,
            fonts: FontCache::default(),
        }
    }

    /// Cached revision of the Renderer R3.8 GPU minimap (`0` when using CPU fallback).
    pub fn gpu_minimap_revision(&self) -> u64 {
        self.gpu_minimap.as_ref().map(|(rev, _)| *rev).unwrap_or(0)
    }

    /// Fractional `(width, height)` of the HUD minimap control (`CTL_MINIMAP`) relative to the form.
    pub fn minimap_rect_frac(&self) -> (f32, f32) {
        self.snapshot
            .controls
            .iter()
            .find(|c| c.index == CTL_MINIMAP)
            .map(|c| (c.rect_frac[2] - c.rect_frac[0], c.rect_frac[3] - c.rect_frac[1]))
            .unwrap_or((128.0 / DESIGN.width, 128.0 / DESIGN.height))
    }

    /// Installs a GPU-composited minimap snapshot from Renderer R3.8.
    pub fn set_gpu_minimap(&mut self, revision: u64, snapshot: MinimapSnapshot) {
        self.gpu_minimap = Some((revision, snapshot));
    }

    /// Clears the Renderer R3.8 GPU minimap override, falling back to `snapshot.minimap` (`classic`).
    pub fn clear_gpu_minimap(&mut self) {
        self.gpu_minimap = None;
    }

    /// Returns the active minimap snapshot (Renderer R3.8 GPU texture when present, else CPU fallback).
    pub fn active_minimap(&self) -> &MinimapSnapshot {
        self.gpu_minimap.as_ref().map(|(_, m)| m).unwrap_or(&self.snapshot.minimap)
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn assets(&self) -> &Assets {
        &self.assets
    }

    /// Hit-test at draw time, including after a stationary pointer's control disappears.
    /// Show Form 11 help after one millisecond at rest, matching its minimum delay.
    pub(super) fn set_pointer(&mut self, point: Point, active: bool, size: Size, now: u64) {
        self.now_ms = now;
        // Reactivating the HUD does not synthesize a mouse move over the old button.
        let moved = self.last_pointer.replace(point) != Some(point);
        if !moved && self.button_hover.is_none() {
            return;
        }
        let hovered = active.then_some(point).and_then(|point| {
            self.snapshot.controls.iter().rev().find_map(|ctl| {
                let rect = frac_to_rect(ctl.rect_frac, size);
                if !model_button(ctl.index) || !rect.contains(point) {
                    return None;
                }
                let help = if ctl.index == CTL_PORTRAIT {
                    &self.snapshot.portrait_help[usize::from(point.y >= rect.y + rect.height * 0.5)]
                } else {
                    &ctl.help
                };
                (!help.is_empty()).then_some((ctl, help))
            })
        });
        let Some((ctl, help)) = hovered else {
            self.button_hover = None;
            self.button_help = None;
            return;
        };
        if self.button_hover.map(|(slot, _)| slot) != Some(ctl.index) {
            self.button_hover = moved.then_some((ctl.index, now));
            self.button_help = None;
            return;
        }
        if self.button_hover.is_some_and(|(_, start)| now > start)
            && self.button_help.as_ref().is_none_or(|label| label.text != *help)
        {
            self.button_help = self.ctl_by_index.get(&CTL_HELP_INFO).map(|&i| LiveControl {
                index: CTL_HELP_INFO,
                rect_frac: self.assets.db.controls[i].rect_frac,
                text: help.clone(),
                ..Default::default()
            });
        }
    }

    /// A blink fades up over one poll period and back down over the next.
    fn button_opacity(&self, ctl: &LiveControl) -> f32 {
        let Some(start) = ctl.blink_start else { return 1.0 };
        let Some(&rate) = self.assets.db.blink_rates.get(&ctl.index) else { return 1.0 };
        let phase = self.now_ms.saturating_sub(start) % (2 * rate);
        let elapsed = phase.min(2 * rate - phase);
        ee_base::math::um::um_sin(elapsed as f32 / rate as f32 * std::f32::consts::FRAC_PI_2)
    }

    fn button_sprites<'a>(&'a self, ctl: &LiveControl, def: &'a ControlDef) -> &'a ControlDef {
        ctl.sprite_source
            .and_then(|source| self.ctl_by_index.get(&source))
            .map(|&i| &self.assets.db.controls[i])
            .unwrap_or(def)
    }

    fn controls(&self) -> impl Iterator<Item = &LiveControl> {
        self.snapshot.controls.iter().chain(self.button_help.iter())
    }

    /// Replaces the live snapshot read from form 11 on the UI thread.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Handles a HUD message and returns any game action to dispatch on the UI thread.
    pub fn update(&mut self, message: Message) -> Option<Action> {
        match message {
            Message::PortraitClicked { top } => Some(Action::CancelPortrait { top }),
            Message::ControlClicked(index, click) => action_for_control_click(index, click),
            Message::Minimap(event) => {
                let def = self.assets.db.controls.get(*self.ctl_by_index.get(&CTL_MINIMAP)?)?;
                Some(Action::Minimap { event, size_fraction: self.minimap_rect_frac(), border: def.border_width })
            }
            Message::UnitIconClicked(click) => Some(Action::UnitIconClick(click)),
            Message::FinishIconSelection => Some(Action::FinishIconSelection),
        }
    }

    fn control_rect(&self, def: &ControlDef, ctl: &LiveControl, viewport: Size) -> Rectangle {
        if def.fit_text && fits_text(ctl.index) && !ctl.text.is_empty() && viewport.width > 1.0 && viewport.height > 1.0
        {
            let size = (viewport.width - 1.0, viewport.height - 1.0);
            if let Some(px) = fitted_label(&self.fonts, def, &ctl.text, size, self.assets.designed_height) {
                return frac_to_rect(normalize_rect(px, size.0, size.1, ctl.rect_frac), viewport);
            }
        }
        frac_to_rect(ctl.rect_frac, viewport)
    }

    /// Logical screen rectangles currently occupied by opaque/interactive HUD panels at `viewport`.
    /// Points outside these rectangles pass straight through to the 3D game world.
    pub fn hit_rects(&self, viewport: Size) -> Vec<Rectangle> {
        let mut rects = Vec::with_capacity(self.snapshot.backgrounds.len() + 16);
        for bg in &self.snapshot.backgrounds {
            let r = frac_to_rect(bg.rect_frac, viewport);
            if r.width > 0.0 && r.height > 0.0 {
                rects.push(r);
            }
        }
        for ctl in self.controls() {
            let Some(&def_i) = self.ctl_by_index.get(&ctl.index) else { continue };
            let def = &self.assets.db.controls[def_i];
            if !def.blocks_world_clicks {
                continue;
            }
            let r = self.control_rect(def, ctl, viewport);
            if r.width > 0.0 && r.height > 0.0 {
                rects.push(r);
            }
        }
        rects
    }

    /// Builds the iced widget tree for the HUD at `viewport`, mirroring form 11's live backgrounds & controls.
    pub fn view<R: UiRenderer + 'static>(&self, viewport: Size) -> Element<'_, Message, R> {
        let scale_y = (viewport.height / DESIGN.height).clamp(0.75, 2.0);
        let mut items: Vec<(Rectangle, Element<'_, Message, R>)> =
            Vec::with_capacity(self.snapshot.backgrounds.len() + self.snapshot.controls.len() + 6);
        let mut panel_underlay = Vec::with_capacity(6);

        // 1. Visible backgrounds in exact `mDrawPriority` order.
        let unit_info_open = self.snapshot.backgrounds.iter().any(|b| b.id == BG_UNIT_INFO_TRANSLUCENT);
        for live_bg in &self.snapshot.backgrounds {
            if unit_info_open && live_bg.id == BG_NO_UNIT_INFO {
                continue;
            }
            let Some(&def_i) = self.bg_by_id.get(&live_bg.id) else { continue };
            let def = &self.assets.db.backgrounds[def_i];
            let rect = frac_to_rect(live_bg.rect_frac, viewport);
            if rect.width <= 0.0 || rect.height <= 0.0 {
                continue;
            }
            match &def.fill {
                BgFillSpec::Solid(rgba) => {
                    let color = rgba_color(*rgba);
                    if def.priority >= 3 {
                        items.push((rect, LayeredQuad::new(color).into()));
                    } else {
                        // Priority 1..2 solid fills (e.g. minimap inner border) stay in the base layer UNDER prio-2 sprites.
                        let panel = container(Space::new().width(Length::Fill).height(Length::Fill))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .style(move |_| container::Style {
                                background: Some(iced_core::Background::Color(color)),
                                ..Default::default()
                            });
                        items.push((rect, panel.into()));
                    }
                }
                BgFillSpec::Bitmap(cut) => {
                    if let Some(handle) = self.assets.sprites.get(cut) {
                        // The original form drew these frames over the world before iced
                        // drew the resource bar and frames. Where the opaque bar covers a
                        // shadow, only the second pass should be visible.
                        if matches!(
                            live_bg.id,
                            BG_UNIT_INFO_TOP_EDGE
                                | BG_UNIT_INFO_TOP_RIGHT
                                | BG_UNIT_INFO_BOTTOM_RIGHT
                                | BG_MINIMAP_BOTTOM_LEFT
                                | BG_MINIMAP_TOP_LEFT
                                | BG_MINIMAP_TOP_EDGE
                        ) {
                            panel_underlay.push((rect, TiledSprite::single(handle.clone()).into()));
                        }
                        items.push((rect, TiledSprite::single(handle.clone()).into()));
                    }
                }
                BgFillSpec::Tiled { cut, across, down } => {
                    if let Some(handle) = self.assets.sprites.get(cut) {
                        items.push((rect, TiledSprite::tiled(handle.clone(), *across, *down).into()));
                    }
                }
            }
        }

        items.splice(..0, panel_underlay);

        // 2. Visible controls in draw order (in a fresh layer so controls render ON TOP of `LayeredQuad` backgrounds).
        let text_clips: Vec<Rectangle> =
            self.snapshot.text_clip_rects.iter().map(|&r| frac_to_rect(r, viewport)).collect();
        let controls_start = items.len();
        for live_ctl in self.controls() {
            let Some(&def_i) = self.ctl_by_index.get(&live_ctl.index) else { continue };
            let def = &self.assets.db.controls[def_i];
            let rect = self.control_rect(def, live_ctl, viewport);
            if rect.width <= 0.0 || rect.height <= 0.0 {
                continue;
            }

            // the control's record font at the size `SetupFont` gives it in this window
            let ctl_font = def.font.unwrap_or(ControlFont::tahoma(12, false, FontScale::Table));
            let font = if ctl_font.bold { self.assets.font_bold } else { self.assets.font_regular };
            let text_size = self
                .fonts
                .control_px(ctl_font, rect, def.border_width, viewport.height, self.assets.designed_height)
                .unwrap_or(ctl_font.px) as f32;
            let text_color = live_ctl
                .player_color
                .map(|[r, g, b]| Color::from_rgb(r, g, b))
                .unwrap_or_else(|| rgba_color(def.text_color));

            match def.role {
                ControlRole::MiniMap => {
                    let active_mm = self.active_minimap();
                    let handle = active_mm.source.to_handle();
                    let mut mm = HudMinimap::new(handle, active_mm.camera_lines, active_mm.show_camera_lines)
                        .flare(self.snapshot.minimap.flare.clone())
                        .on_event(Message::Minimap);
                    if let Some((view, revision)) = active_mm.source.gpu_view() {
                        mm = mm.gpu_texture(view.clone(), revision);
                    }
                    items.push((rect, mm.into()));
                }
                ControlRole::UnitIconBar => {
                    let bar = &self.snapshot.unit_icon_bar;
                    if !bar.slots.is_empty() {
                        let frame = def.normal.as_ref().and_then(|c| self.assets.sprites.get(c)).cloned();
                        let slots = bar
                            .slots
                            .iter()
                            .map(|s| UnitIconSlot {
                                icon: self.assets.button_icon(s.button_id),
                                health: s.health,
                                marked: s.marked,
                            })
                            .collect();
                        let icon_h = if bar.icon_h > 1.0 { bar.icon_h } else { rect.height };
                        let icon_w = if bar.icon_w > 1.0 { bar.icon_w } else { icon_h };
                        let widget = HudUnitIconBar::new(slots, frame, (icon_w, icon_h), bar.spacing)
                            .on_click(Message::UnitIconClicked)
                            .on_shift_release(|| Message::FinishIconSelection);
                        items.push((rect, widget.into()));
                    }
                }
                ControlRole::Button => {
                    let faces = self.button_sprites(live_ctl, def);
                    let (normal, pressed) = if let Some(norm_idx) = live_ctl.attr_icons.0 {
                        let n = self.assets.status_icons.get(&norm_idx).cloned();
                        let p = live_ctl.attr_icons.1.and_then(|i| self.assets.status_icons.get(&i)).cloned();
                        (n, p)
                    } else {
                        (
                            faces.normal.as_ref().and_then(|c| self.assets.sprites.get(c)).cloned(),
                            faces.pressed.as_ref().and_then(|c| self.assets.sprites.get(c)).cloned(),
                        )
                    };
                    let underlay = live_ctl.button_icon_id.and_then(|id| self.assets.button_icon(id));
                    let key = probe_key_for_control(live_ctl.index);
                    let backdrop = if live_ctl.attr_icons.0.is_some() { None } else { def.backdrop.map(rgba_color) };
                    let ctl_index = live_ctl.index;
                    let mut btn = SpriteButton::new(key)
                        .face_opacity(self.button_opacity(live_ctl))
                        .underlay(underlay)
                        .dither(self.assets.dither.clone())
                        .normal(normal)
                        .pressed(pressed)
                        .backdrop(backdrop)
                        .disabled(live_ctl.disabled)
                        .allow_cancel(live_ctl.queue_count > 0)
                        .on_click(move |click| Message::ControlClicked(ctl_index, click));
                    if live_ctl.queue_count > 0 {
                        btn = btn.count_label(format!("{}", live_ctl.queue_count), font, text_size);
                    }
                    if !live_ctl.text.is_empty() {
                        btn =
                            btn.label(live_ctl.text.clone(), font, text_size, text_color).align_x(def.align.to_iced());
                    }
                    if ctl_font.shadow {
                        btn = btn.text_shadow(Some(ee_iced::shadow_offset_logical(self.fonts.render_scale())));
                    }
                    items.push((rect, btn.into()));
                }
                ControlRole::StatusBar => {
                    let track_color = def.backdrop.map(rgba_color).unwrap_or(Color::from_rgba8(28, 28, 28, 0.8));
                    if let Some(d) = &live_ctl.status_detail {
                        let mut bar = d.widget(
                            &self.assets.status_icons,
                            self.assets.font_regular,
                            scale_y,
                            track_color,
                            text_color,
                        );
                        if !text_clips.is_empty() {
                            bar = bar.clip_text_outside(text_clips.clone());
                        }
                        items.push((rect, bar.into()));
                        // The full bar, including its icon, accepts improvement purchases and cancellations.
                        if d.enabled {
                            let index = live_ctl.index;
                            let hit = SpriteButton::new(probe_key_for_control(index))
                                .on_click(move |click| Message::ControlClicked(index, click));
                            items.push((rect, hit.into()));
                        }
                    } else {
                        let (cur, max) = live_ctl.status.unwrap_or((0, 0));
                        let frac = if max > 0 { (cur as f32 / max as f32).clamp(0.0, 1.0) } else { 0.0 };
                        let fill_color = if live_ctl.index == CTL_HP_BAR {
                            if frac > 0.35 {
                                Color::from_rgb8(46, 186, 68)
                            } else {
                                Color::from_rgb8(210, 56, 48)
                            }
                        } else {
                            Color::from_rgb8(76, 152, 224)
                        };
                        let mut bar = HudStatusBar::new(frac, fill_color, track_color, Color::from_rgb8(140, 130, 100))
                            .text(
                                if max > 0 { format!("{cur}/{max}") } else { String::new() },
                                font,
                                text_size,
                                text_color,
                            );
                        if !text_clips.is_empty() {
                            bar = bar.clip_text_outside(text_clips.clone());
                        }
                        items.push((rect, bar.into()));
                    }
                }
                ControlRole::Portrait | ControlRole::Bitmap => {
                    let from_button = live_ctl.button_icon_id.and_then(|id| self.assets.button_icon(id));
                    let is_button_icon = from_button.is_some();
                    let sprite =
                        from_button.or_else(|| def.normal.as_ref().and_then(|c| self.assets.sprites.get(c)).cloned());
                    if let Some(h) = sprite {
                        let h = match live_ctl.player_color {
                            Some(rgb) if is_lag_icon(live_ctl.index) => {
                                self.assets.network_icon(live_ctl.index, h, rgb)
                            }
                            _ => h,
                        };
                        let mut widget = TiledSprite::single(h);
                        if is_button_icon {
                            widget = widget.filter_method(image::FilterMethod::Nearest);
                        }
                        items.push((rect, widget.into()));
                    } else {
                        let bg_color = def.backdrop.map(rgba_color).unwrap_or(Color::from_rgba8(18, 16, 12, 0.9));
                        let frame = container(
                            text(live_ctl.text.as_str())
                                .font(font)
                                .size(text_size)
                                .color(text_color)
                                .align_x(alignment::Horizontal::Center)
                                .align_y(alignment::Vertical::Center),
                        )
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(alignment::Horizontal::Center)
                        .align_y(alignment::Vertical::Center)
                        .style(move |_| container::Style {
                            background: Some(iced_core::Background::Color(bg_color)),
                            border: Border { color: Color::from_rgb8(160, 140, 96), width: 1.0, radius: 0.0.into() },
                            ..Default::default()
                        });
                        items.push((rect, frame.into()));
                    }
                    if def.role == ControlRole::Portrait
                        && (self.snapshot.portrait_progress.training.is_some()
                            || self.snapshot.portrait_progress.improvement.is_some())
                    {
                        items.push((
                            rect,
                            PortraitProgressOverlay::new(
                                self.snapshot.portrait_progress.training,
                                self.snapshot.portrait_progress.improvement,
                            )
                            .into(),
                        ));
                        for top in [true, false] {
                            let mut half = rect;
                            half.height *= 0.5;
                            if !top {
                                half.y += half.height;
                            }
                            let hit = SpriteButton::new(if top { "hud_portrait_top" } else { "hud_portrait_bottom" })
                                .on_click(move |_| Message::PortraitClicked { top });
                            items.push((half, hit.into()));
                        }
                    }
                }
                ControlRole::Label => {
                    if live_ctl.index == CTL_DIALOG_MESSAGE && self.snapshot.dialog.line_height > 0 {
                        let panel = ClippedLabel::new("", font, text_size, text_color, def.align.to_iced(), Vec::new())
                            .background(def.backdrop.map(rgba_color))
                            .border(Color::from_rgb8(120, 112, 92), def.border_width);
                        items.push((rect, panel.into()));
                        let frame = &self.snapshot.dialog;
                        let height = frame.line_height as f32;
                        let inset = def.border_width + 1.0;
                        let top = rect.y + inset;
                        let bottom = rect.y + rect.height - inset;
                        let mut clips = text_clips.clone();
                        clips.push(Rectangle { x: rect.x, y: top - height, width: rect.width, height });
                        clips.push(Rectangle { x: rect.x, y: bottom, width: rect.width, height });
                        let first = frame.offset / frame.line_height;
                        let mut y = top - (frame.offset % frame.line_height) as f32;
                        for line in frame.lines.iter().skip(first as usize) {
                            if y >= bottom {
                                break;
                            }
                            let bounds =
                                Rectangle { x: rect.x + inset, y, width: (rect.width - inset * 2.0).max(1.0), height };
                            let label = ClippedLabel::new(
                                line,
                                font,
                                text_size,
                                text_color,
                                def.align.to_iced(),
                                clips.clone(),
                            );
                            items.push((bounds, label.into()));
                            y += height;
                        }
                        continue;
                    }
                    if let Some(line) =
                        super::hud_model::chat::slot(live_ctl.index).and_then(|i| self.snapshot.chat[i].as_ref())
                    {
                        let measure = |s: &str, bold: bool| {
                            let spec = ControlFont { bold, ..ctl_font };
                            self.fonts
                                .control(spec, rect, def.border_width, viewport.height, self.assets.designed_height)
                                .map_or_else(|| s.chars().count() as f32 * text_size * 0.5, |f| f.measure(s) as f32)
                        };
                        let start = if line.name.is_empty() { 0.0 } else { measure(&line.name, true) + 5.0 };
                        let name = Rectangle { width: start.min(rect.width), ..rect };
                        let body = Rectangle {
                            x: rect.x + name.width,
                            width: (rect.width - name.width).min(measure(&line.text, ctl_font.bold) + 1.0),
                            ..rect
                        };
                        let bg = def.backdrop.map(rgba_color);
                        if name.width > 0.0 {
                            let [r, g, b] = line.color;
                            let label = ClippedLabel::new(
                                &line.name,
                                self.assets.font_bold,
                                text_size,
                                Color::from_rgb(r, g, b),
                                TextAlign::Left.to_iced(),
                                text_clips.clone(),
                            )
                            .background(bg);
                            items.push((name, label.into()));
                        }
                        if body.width > 0.0 {
                            let label = ClippedLabel::new(
                                &line.text,
                                font,
                                text_size,
                                text_color,
                                TextAlign::Left.to_iced(),
                                text_clips.clone(),
                            )
                            .background(bg);
                            items.push((body, label.into()));
                        }
                        continue;
                    }
                    let content = live_ctl.text.as_str();
                    if content.is_empty() {
                        continue;
                    }
                    let bg_opt = if live_ctl.index == CTL_HELP_INFO {
                        Some(Color::from_rgba8(0, 0, 0, 0.78))
                    } else {
                        def.backdrop.map(rgba_color)
                    };
                    let border_w = def.border_width;
                    let pad_x = if def.align == TextAlign::Left { 4.0 } else { 0.0 };
                    if !text_clips.is_empty() {
                        let mut cl = ClippedLabel::new(
                            content,
                            font,
                            text_size,
                            text_color,
                            def.align.to_iced(),
                            text_clips.clone(),
                        )
                        .pad_x(pad_x)
                        .background(bg_opt);
                        if border_w > 0.0 {
                            cl = cl.border(Color::from_rgb8(120, 112, 92), border_w);
                        }
                        items.push((rect, cl.into()));
                    } else {
                        let h_align = match def.align {
                            TextAlign::Left => alignment::Horizontal::Left,
                            TextAlign::Center => alignment::Horizontal::Center,
                            TextAlign::Right => alignment::Horizontal::Right,
                        };
                        let lbl = text(content)
                            .font(font)
                            .size(text_size)
                            .color(text_color)
                            .align_x(h_align)
                            .align_y(alignment::Vertical::Center);
                        let mut c = container(lbl)
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .align_x(h_align)
                            .align_y(alignment::Vertical::Center)
                            .padding(iced_core::Padding { top: 0.0, right: pad_x, bottom: 0.0, left: pad_x });
                        if bg_opt.is_some() || border_w > 0.0 {
                            c = c.style(move |_| container::Style {
                                background: bg_opt.map(iced_core::Background::Color),
                                border: Border {
                                    color: Color::from_rgb8(120, 112, 92),
                                    width: border_w,
                                    radius: 0.0.into(),
                                },
                                ..Default::default()
                            });
                        }
                        items.push((rect, c.into()));
                    }
                }
            }
        }

        FixedCanvas::with_layer_split(items, controls_start).into()
    }
}

#[cfg(test)]
#[path = "hud_tests.rs"]
mod tests;
