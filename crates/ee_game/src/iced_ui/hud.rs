//! The in-game HUD (form 11, `scott_main_game_form`) in iced: top bar (menu, diplomacy, civ builder/tech tree,
//! epoch title, game clock, briefing/objectives, previous messages, chat), bottom-left unit status box (civ name,
//! unit name, portrait frame, HP bar, secondary bar, attribute stats), 3x3 command card grid (plus Cancel UI Mode),
//! bottom-center resource bar (Food, Wood, Stone, Gold, Iron, Population), bottom-right minimap frame, and bottom
//! strip (hover help/unit bar, control groups 1..10, idle citizen, hidden units toggle, minimap flare).
//!
//! The center 3D viewport stays completely transparent, and [`HudScreen::hit_rects`] / [`is_point_in_rects`] report
//! the exact logical rectangles occupied by HUD panels so `iced_ui::offer` passes all center-viewport mouse clicks
//! and wheel scrolls straight through to the 3D game world.
//!
//! All live HUD data is read through [`HudHost`] and all actions dispatch through `screens::main_game`,
//! `screens::main_game_options`, or toolkit control `ButtonUp` — never touching `with_world_mut` directly.

use ee_iced::{Element, FlatButton, FlatButtonSkin, PanelSkin, SkinnedPanel, UiRenderer};
use iced_core::{alignment, Border, Color, Length, Point, Rectangle, Size};
use iced_widget::{column, container, row, text, Space, Stack};

use super::theme::{self, DESIGN};
use crate::screens::main_game::{
    EE_SCREENS_MG_CANCEL_UI_MODE, EE_SCREENS_MG_DISPLAY_CHAT, EE_SCREENS_MG_DISPLAY_CIV_BUILDER,
    EE_SCREENS_MG_DISPLAY_DIPLOMACY, EE_SCREENS_MG_DISPLAY_OPTIONS, EE_SCREENS_MG_FLARE,
    EE_SCREENS_MG_PREVIOUS_MESSAGES, EE_SCREENS_MG_TOGGLE_CLOCK, EE_SCREENS_MG_TOGGLE_HIDDEN,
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
pub const CTL_WIN_LOSE: u32 = 13;
pub const CTL_POPULATION: u32 = 24;
pub const CTL_TITLE: u32 = 25;
pub const CTL_MINIMAP: u32 = 26;
pub const CTL_HP_BAR: u32 = 30;
pub const CTL_STAT_FIRST: u32 = 32;
pub const CTL_STAT_COUNT: usize = 6;
pub const CTL_PORTRAIT: u32 = 42;
pub const CTL_UNIT_NAME: u32 = 43;
pub const CTL_SECONDARY_BAR: u32 = 51;
pub const CTL_ACTION_FIRST: u32 = 78;
pub const CTL_ACTION_COUNT: usize = 9;
pub const CTL_CIV_NAME: u32 = 100;
pub const CTL_CHAT_LINE_FIRST: u32 = 101;
pub const CTL_CHAT_LINE_COUNT: usize = 7;
pub const CTL_GAME_CLOCK: u32 = 108;
pub const CTL_BRIEFING: u32 = 109;
pub const CTL_IDLE_CITIZEN: u32 = 206;
pub const CTL_CONTROL_GROUP_FIRST: u32 = 212;
pub const CTL_CONTROL_GROUP_COUNT: usize = 10;
pub const CTL_HIDDEN_UNITS: u32 = 225;
pub const CTL_MINIMAP_FLARE: u32 = 227;
pub const CTL_CANCEL_UI_MODE: u32 = 244;
pub const CTL_PREV_MESSAGES: u32 = 253;

// String IDs for hover help (`dbuicontrols.csv` `mStringTableID`).
pub const IDS_HELP_DIPLOMACY: u32 = 11003;
pub const IDS_HELP_CHAT: u32 = 30616;
pub const IDS_HELP_OPTIONS: u32 = 30257;
pub const IDS_HELP_CIV_BUILDER: u32 = 7196;
pub const IDS_HELP_BRIEFING: u32 = 30615;
pub const IDS_HELP_PREV_MESSAGES: u32 = 8621;
pub const IDS_HELP_CANCEL_MODE: u32 = 19509;

// Fractional panel rectangles (`dbuiback.csv` & `dbuicontrols.csv` on form 11).
pub const RECT_TOP_BAR: [f32; 4] = [0.0, 0.0, 1.0, 0.0292];
pub const RECT_BTN_OPTIONS: [f32; 4] = [0.0031, 0.0, 0.0419, 0.0283];
pub const RECT_BTN_DIPLOMACY: [f32; 4] = [0.0469, 0.0, 0.0856, 0.0283];
pub const RECT_BTN_CIV_BUILDER: [f32; 4] = [0.0906, 0.0, 0.1263, 0.0283];
pub const RECT_TITLE: [f32; 4] = [0.3125, 0.0025, 0.6881, 0.0267];
pub const RECT_CLOCK: [f32; 4] = [0.7625, 0.0, 0.8656, 0.0283];
pub const RECT_BTN_BRIEFING: [f32; 4] = [0.8719, 0.0, 0.9106, 0.0283];
pub const RECT_BTN_PREV_MESSAGES: [f32; 4] = [0.9144, 0.0, 0.9531, 0.0283];
pub const RECT_BTN_CHAT: [f32; 4] = [0.9581, 0.0, 0.9969, 0.0283];

pub const RECT_UNIT_INFO_PANEL: [f32; 4] = [0.0, 0.7208, 0.175, 0.9417];
pub const RECT_NO_UNIT_INFO_PANEL: [f32; 4] = [0.0, 0.9042, 0.175, 0.9417];
pub const RECT_COMMAND_CARD: [f32; 4] = [0.1806, 0.7442, 0.3006, 0.9042];
pub const RECT_RESOURCE_BAR: [f32; 4] = [0.175, 0.9042, 0.8256, 0.9417];
pub const RECT_MINIMAP_PANEL: [f32; 4] = [0.8313, 0.7233, 1.0, 0.9417];
pub const RECT_MINIMAP_INNER: [f32; 4] = [0.8387, 0.7258, 0.9988, 0.9392];
pub const RECT_BOTTOM_STRIP: [f32; 4] = [0.0, 0.9417, 1.0, 1.0];

pub const RECT_WIN_LOSE: [f32; 4] = [0.625, 0.0333, 0.9906, 0.0692];
pub const RECT_CHAT_LINES: [f32; 4] = [0.008, 0.035, 0.55, 0.22];

/// The 9 command card button rectangles (`dbuicontrols.csv` controls 78..=86, 3x3 grid bottom-to-top).
pub const COMMAND_SLOT_RECTS: [[f32; 4]; CTL_ACTION_COUNT] = [
    [0.1806, 0.8508, 0.2206, 0.9042], // 0: Action 1 (bottom-left)
    [0.2206, 0.8508, 0.2606, 0.9042], // 1: Action 2 (bottom-mid)
    [0.2606, 0.8508, 0.3006, 0.9042], // 2: Action 3 (bottom-right)
    [0.1806, 0.7975, 0.2206, 0.8508], // 3: Action 4 (mid-left)
    [0.2206, 0.7975, 0.2606, 0.8508], // 4: Action 5 (mid-mid)
    [0.2606, 0.7975, 0.3006, 0.8508], // 5: Action 6 (mid-right)
    [0.1806, 0.7442, 0.2206, 0.7975], // 6: Action 7 (top-left)
    [0.2206, 0.7442, 0.2606, 0.7975], // 7: Action 8 (top-mid)
    [0.2606, 0.7442, 0.3006, 0.7975], // 8: Action 9 (top-right)
];

pub const RECT_CANCEL_UI_MODE: [f32; 4] = [0.2606, 0.8492, 0.3006, 0.9008];

pub const RECT_BTN_IDLE_CITIZEN: [f32; 4] = [0.8888, 0.9517, 0.925, 0.9983];
pub const RECT_BTN_HIDDEN_UNITS: [f32; 4] = [0.9256, 0.9517, 0.9619, 0.9983];
pub const RECT_BTN_FLARE: [f32; 4] = [0.9625, 0.9517, 0.9988, 0.9983];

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

// HUD visual palette (dark bronze/stone/gold Empire Earth chrome).
const BAR_BG_COLOR: Color = Color::from_rgba(0.06, 0.05, 0.04, 0.88);
const BAR_BORDER_COLOR: Color = Color::from_rgb8(184, 154, 88);
const GOLD_TEXT_COLOR: Color = Color::from_rgb8(240, 212, 128);
const RESOURCE_LABEL_COLOR: Color = Color::from_rgb8(205, 190, 150);
const HP_BAR_FILL: Color = Color::from_rgb8(46, 186, 68);
const HP_BAR_LOW: Color = Color::from_rgb8(210, 56, 48);
const HP_BAR_TRACK: Color = Color::from_rgb8(28, 28, 28);
const SECONDARY_BAR_FILL: Color = Color::from_rgb8(76, 152, 224);
const CMD_BTN_BG: Color = Color::from_rgba(0.08, 0.08, 0.06, 0.92);
const CMD_BTN_PRESSED: Color = Color::from_rgba(0.24, 0.21, 0.10, 0.96);
const CMD_BTN_BORDER: Color = Color::from_rgb8(196, 168, 96);
const CANCEL_BTN_BG: Color = Color::from_rgba(0.36, 0.08, 0.08, 0.94);

/// Read-only host interface for form 11's live HUD controls on the UI thread.
pub trait HudHost {
    /// Localized string table entry (`gResource->GetString`).
    fn string(&mut self, id: u32) -> String;
    /// Current text of label control `control` (by `mFormIndex` on form 11).
    fn label_text(&mut self, control: u32) -> String;
    /// Whether control `control` is currently shown (`mDisplayMode != 0`).
    fn is_visible(&mut self, control: u32) -> bool;
    /// Status bar `(current, max)` for control `control`, if it is a status bar and visible.
    fn status_bar(&mut self, control: u32) -> Option<(i32, i32)>;
    /// Help string id (`mStringTableID`) of control `control`.
    fn control_help_id(&mut self, control: u32) -> u32;
}

/// Top-bar button identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopBarButton {
    Options,
    Diplomacy,
    CivBuilder,
    Clock,
    Briefing,
    PrevMessages,
    Chat,
}

/// Minimap quick-action button identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickButton {
    IdleCitizen,
    HiddenUnits,
    Flare,
}

/// Live resource stockpile and population cap readout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resources {
    pub food: String,
    pub wood: String,
    pub stone: String,
    pub gold: String,
    pub iron: String,
    pub population: String,
}

/// Live unit/building selection readout for the bottom-left status box.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionInfo {
    pub civ_name: String,
    pub unit_name: String,
    pub hp_current: i32,
    pub hp_max: i32,
    pub secondary_bar: Option<(i32, i32)>,
    pub stats: Vec<String>,
}

/// One slot in the 3x3 command card grid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandSlot {
    pub visible: bool,
    pub label: String,
    pub help: String,
}

/// Localized help tooltips for the static HUD buttons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HudHelps {
    pub options: String,
    pub diplomacy: String,
    pub civ_builder: String,
    pub briefing: String,
    pub prev_messages: String,
    pub chat: String,
    pub cancel_mode: String,
    pub idle_citizen: String,
    pub hidden_units: String,
    pub flare: String,
}

/// Complete immutable snapshot of live HUD state read on the UI thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub resources: Resources,
    pub epoch_title: String,
    pub game_clock: String,
    pub win_lose: String,
    pub chat_lines: Vec<String>,
    pub show_civ_builder: bool,
    pub show_briefing: bool,
    pub show_prev_messages: bool,
    pub selection: Option<SelectionInfo>,
    pub commands: [CommandSlot; CTL_ACTION_COUNT],
    pub cancel_mode_visible: bool,
    pub control_groups: [bool; CTL_CONTROL_GROUP_COUNT],
    pub helps: HudHelps,
}

impl Snapshot {
    /// Reads the current live HUD state from `host` on the UI thread.
    pub fn read(host: &mut impl HudHost) -> Snapshot {
        let resources = Resources {
            food: host.label_text(CTL_FOOD),
            wood: host.label_text(CTL_WOOD),
            stone: host.label_text(CTL_STONE),
            gold: host.label_text(CTL_GOLD),
            iron: host.label_text(CTL_IRON),
            population: host.label_text(CTL_POPULATION),
        };

        let epoch_title = host.label_text(CTL_TITLE);
        let game_clock = if host.is_visible(CTL_GAME_CLOCK) { host.label_text(CTL_GAME_CLOCK) } else { String::new() };
        let win_lose = if host.is_visible(CTL_WIN_LOSE) { host.label_text(CTL_WIN_LOSE) } else { String::new() };

        let mut chat_lines = Vec::new();
        for i in 0..CTL_CHAT_LINE_COUNT {
            let ctl = CTL_CHAT_LINE_FIRST + i as u32;
            if host.is_visible(ctl) {
                let line = host.label_text(ctl);
                if !line.is_empty() {
                    chat_lines.push(line);
                }
            }
        }

        let show_civ_builder = host.is_visible(CTL_CIV_BUILDER);
        let show_briefing = host.is_visible(CTL_BRIEFING);
        let show_prev_messages = host.is_visible(CTL_PREV_MESSAGES);

        let selection = if host.is_visible(CTL_UNIT_NAME) || host.is_visible(CTL_HP_BAR) {
            let civ_name = host.label_text(CTL_CIV_NAME);
            let unit_name = host.label_text(CTL_UNIT_NAME);
            let (hp_current, hp_max) = host.status_bar(CTL_HP_BAR).unwrap_or((0, 0));
            let secondary_bar = host.status_bar(CTL_SECONDARY_BAR).filter(|&(_, max)| max > 0);
            let mut stats = Vec::new();
            for i in 0..CTL_STAT_COUNT {
                let ctl = CTL_STAT_FIRST + i as u32;
                if host.is_visible(ctl) {
                    let s = host.label_text(ctl);
                    if !s.is_empty() {
                        stats.push(s);
                    }
                }
            }
            Some(SelectionInfo { civ_name, unit_name, hp_current, hp_max, secondary_bar, stats })
        } else {
            None
        };

        let mut commands: [CommandSlot; CTL_ACTION_COUNT] = Default::default();
        for (i, slot) in commands.iter_mut().enumerate() {
            let ctl = CTL_ACTION_FIRST + i as u32;
            let visible = host.is_visible(ctl);
            if visible {
                let help_id = host.control_help_id(ctl);
                let help = if help_id != 0 { host.string(help_id) } else { String::new() };
                let label = short_command_label(&help, i + 1);
                *slot = CommandSlot { visible: true, label, help };
            }
        }

        let cancel_mode_visible = host.is_visible(CTL_CANCEL_UI_MODE);

        let mut control_groups = [false; CTL_CONTROL_GROUP_COUNT];
        for (i, shown) in control_groups.iter_mut().enumerate() {
            *shown = host.is_visible(CTL_CONTROL_GROUP_FIRST + i as u32);
        }

        let help_or = |host: &mut dyn FnMut(u32) -> String, id: u32, fallback: &str| {
            let s = host(id);
            if s.is_empty() {
                fallback.to_owned()
            } else {
                s
            }
        };
        let mut get_str = |id: u32| host.string(id);
        let helps = HudHelps {
            options: help_or(&mut get_str, IDS_HELP_OPTIONS, "Game Options (F10)"),
            diplomacy: help_or(&mut get_str, IDS_HELP_DIPLOMACY, "Diplomacy"),
            civ_builder: help_or(&mut get_str, IDS_HELP_CIV_BUILDER, "Civilization / Tech"),
            briefing: help_or(&mut get_str, IDS_HELP_BRIEFING, "Objectives / Briefing"),
            prev_messages: help_or(&mut get_str, IDS_HELP_PREV_MESSAGES, "Previous Messages"),
            chat: help_or(&mut get_str, IDS_HELP_CHAT, "Chat (Enter)"),
            cancel_mode: help_or(&mut get_str, IDS_HELP_CANCEL_MODE, "Cancel (Esc)"),
            idle_citizen: "Select Idle Citizen".to_owned(),
            hidden_units: "Toggle Building Transparency".to_owned(),
            flare: "Minimap Flare (Alt+F)".to_owned(),
        };

        Snapshot {
            resources,
            epoch_title,
            game_clock,
            win_lose,
            chat_lines,
            show_civ_builder,
            show_briefing,
            show_prev_messages,
            selection,
            commands,
            cancel_mode_visible,
            control_groups,
            helps,
        }
    }

    /// Whether any button in the 3x3 command card grid (or Cancel UI Mode) is currently visible.
    pub fn has_command_card(&self) -> bool {
        self.cancel_mode_visible || self.commands.iter().any(|c| c.visible)
    }
}

/// Derives a concise button label from a command's tooltip text (or falls back to `"Cmd N"`).
fn short_command_label(help: &str, one_based: usize) -> String {
    let first = help.lines().next().unwrap_or("").trim();
    if first.is_empty() {
        return format!("Cmd {one_based}");
    }
    let word = first.split('(').next().unwrap_or(first).trim();
    let trimmed = if word.is_empty() { first } else { word };
    if trimmed.chars().count() <= 8 {
        trimmed.to_owned()
    } else {
        let mut out: String = trimmed.chars().take(7).collect();
        out.push('.');
        out
    }
}

/// Widget messages produced by the in-game HUD.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    TopBar(TopBarButton),
    CommandSlot(usize),
    CancelUiMode,
    ControlGroup(usize),
    QuickButton(QuickButton),
    Hover(Option<String>),
}

/// Actions sent from the graphics thread back to the UI thread for execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Dispatch a `screens::main_game` event (`EE_SCREENS_MG_*`).
    MainGameEvent(u32),
    /// Dispatch a `screens::main_game_options` event (`EE_SCREENS_GO_*`).
    OptionsEvent(u32),
    /// Trigger a toolkit control's `ButtonUp` on form 11 (command card buttons, control groups, idle citizen).
    TriggerControl(u32),
}

/// Graphics assets for the in-game HUD (`EEGenericBack` and `EEGenericBack_gold`).
#[derive(Clone)]
pub struct Assets {
    panel: PanelSkin,
    gold_panel: PanelSkin,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { panel: theme::synthetic_panel_skin(), gold_panel: theme::synthetic_gold_panel_skin() }
    }

    pub fn load() -> Result<Assets, String> {
        let panel = theme::load_panel_skin()?;
        let gold_panel = theme::load_gold_panel_skin()?;
        Ok(Assets { panel, gold_panel })
    }
}

/// In-game HUD state on the graphics thread.
pub struct HudScreen {
    assets: Assets,
    snapshot: Snapshot,
    hovered_help: Option<String>,
}

/// Returns `true` if `point` lies inside any rectangle in `rects`.
pub fn is_point_in_rects(point: Point, rects: &[Rectangle]) -> bool {
    rects.iter().any(|r| r.contains(point))
}

impl HudScreen {
    pub fn new(assets: Assets, snapshot: Snapshot) -> HudScreen {
        HudScreen { assets, snapshot, hovered_help: None }
    }

    /// Replaces the live snapshot (when form 11 opens or live HUD state changes).
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Currently active snapshot.
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// Currently displayed hover help text, if any.
    pub fn hovered_help(&self) -> Option<&str> {
        self.hovered_help.as_deref()
    }

    /// Logical bounding rectangles of all visible HUD panels at viewport `size`.
    /// Points outside these rectangles belong to the transparent 3D world viewport and pass through to the game.
    pub fn hit_rects(&self, size: Size) -> Vec<Rectangle> {
        let mut rects = Vec::with_capacity(6);
        rects.push(theme::scale_frac_rect(RECT_TOP_BAR, size));
        if self.snapshot.selection.is_some() {
            rects.push(theme::scale_frac_rect(RECT_UNIT_INFO_PANEL, size));
        } else {
            rects.push(theme::scale_frac_rect(RECT_NO_UNIT_INFO_PANEL, size));
        }
        if self.snapshot.has_command_card() {
            rects.push(theme::scale_frac_rect(RECT_COMMAND_CARD, size));
        }
        rects.push(theme::scale_frac_rect(RECT_RESOURCE_BAR, size));
        rects.push(theme::scale_frac_rect(RECT_MINIMAP_PANEL, size));
        rects.push(theme::scale_frac_rect(RECT_BOTTOM_STRIP, size));
        rects
    }

    /// Whether `point` hits an active HUD panel (returns `false` on the transparent 3D center viewport).
    pub fn is_over_hud(&self, point: Point, size: Size) -> bool {
        is_point_in_rects(point, &self.hit_rects(size))
    }

    /// Processes a widget message, returning an [`Action`] for the UI thread if one should run.
    pub fn update(&mut self, message: Message) -> Option<Action> {
        match message {
            Message::TopBar(btn) => Some(match btn {
                TopBarButton::Options => Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_OPTIONS),
                TopBarButton::Diplomacy => Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_DIPLOMACY),
                TopBarButton::CivBuilder => Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_CIV_BUILDER),
                TopBarButton::Clock => Action::MainGameEvent(EE_SCREENS_MG_TOGGLE_CLOCK),
                TopBarButton::Briefing => Action::OptionsEvent(EE_SCREENS_GO_DISPLAY_INTRO),
                TopBarButton::PrevMessages => Action::MainGameEvent(EE_SCREENS_MG_PREVIOUS_MESSAGES),
                TopBarButton::Chat => Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_CHAT),
            }),
            Message::CommandSlot(idx) if idx < CTL_ACTION_COUNT && self.snapshot.commands[idx].visible => {
                Some(Action::TriggerControl(CTL_ACTION_FIRST + idx as u32))
            }
            Message::CommandSlot(_) => None,
            Message::CancelUiMode if self.snapshot.cancel_mode_visible => {
                Some(Action::MainGameEvent(EE_SCREENS_MG_CANCEL_UI_MODE))
            }
            Message::CancelUiMode => None,
            Message::ControlGroup(idx) if idx < CTL_CONTROL_GROUP_COUNT && self.snapshot.control_groups[idx] => {
                Some(Action::TriggerControl(CTL_CONTROL_GROUP_FIRST + idx as u32))
            }
            Message::ControlGroup(_) => None,
            Message::QuickButton(btn) => Some(match btn {
                QuickButton::IdleCitizen => Action::TriggerControl(CTL_IDLE_CITIZEN),
                QuickButton::HiddenUnits => Action::MainGameEvent(EE_SCREENS_MG_TOGGLE_HIDDEN),
                QuickButton::Flare => Action::MainGameEvent(EE_SCREENS_MG_FLARE),
            }),
            Message::Hover(help) => {
                self.hovered_help = help;
                None
            }
        }
    }

    /// Lays out the entire in-game HUD at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sx = size.width / DESIGN.width;
        let sy = size.height / DESIGN.height;
        let mut layers: Vec<Element<'_, Message, R>> = Vec::with_capacity(32);

        // 1. Top bar chrome & controls
        self.push_top_bar(&mut layers, size, sx, sy);

        // 2. Optional top-right Win/Lose banner & top-left chat lines
        self.push_overlays(&mut layers, size, sx, sy);

        // 3. Bottom-left Unit Status Box (full when selected, compact bar when idle)
        self.push_status_box(&mut layers, size, sx, sy);

        // 4. Command Card 3x3 Grid (only when any command or Cancel UI Mode is visible)
        if self.snapshot.has_command_card() {
            self.push_command_card(&mut layers, size, sx, sy);
        }

        // 5. Bottom-center Resource Bar (Food, Wood, Stone, Gold, Iron, Pop Cap)
        self.push_resource_bar(&mut layers, size, sx, sy);

        // 6. Bottom-right Minimap Frame
        self.push_minimap_frame(&mut layers, size, sx, sy);

        // 7. Bottom Strip (Hover help / selection hint, Control Groups 1..10, Minimap Quick Buttons)
        self.push_bottom_strip(&mut layers, size, sx, sy);

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }

    fn hud_button_skin(sy: f32, font_pt: f32) -> FlatButtonSkin {
        FlatButtonSkin {
            background: CMD_BTN_BG,
            pressed_background: CMD_BTN_PRESSED,
            border_color: CMD_BTN_BORDER,
            font: theme::sans(iced_core::font::Weight::Bold),
            text_size: (font_pt * sy).max(9.0),
            text_color: Color::WHITE,
            focus_color: theme::BUTTON_FOCUS_COLOR,
        }
    }

    fn push_top_bar<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let bar_rect = theme::scale_frac_rect(RECT_TOP_BAR, size);
        let bar_bg = container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
            background: Some(BAR_BG_COLOR.into()),
            border: Border { color: BAR_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });
        layers.push(theme::place(
            bar_bg,
            bar_rect.x,
            bar_rect.y,
            Length::Fixed(bar_rect.width),
            Length::Fixed(bar_rect.height),
        ));

        let btn_skin = Self::hud_button_skin(sy, 10.0);

        let top_btn = |rect: [f32; 4], key: &'static str, label: &str, msg: Message, help: String| {
            let r = theme::scale_frac_rect(rect, size);
            let btn = FlatButton::new(btn_skin.clone(), key, label)
                .on_press(msg)
                .on_hover(move |over| Message::Hover(if over { Some(help.clone()) } else { None }));
            theme::place(btn, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height))
        };

        // Left top-bar buttons: Menu (Options), Diplomacy, Civ Builder / Tech Tree
        layers.push(top_btn(
            RECT_BTN_OPTIONS,
            "hud_options",
            "Menu",
            Message::TopBar(TopBarButton::Options),
            self.snapshot.helps.options.clone(),
        ));
        layers.push(top_btn(
            RECT_BTN_DIPLOMACY,
            "hud_diplomacy",
            "Dipl",
            Message::TopBar(TopBarButton::Diplomacy),
            self.snapshot.helps.diplomacy.clone(),
        ));
        if self.snapshot.show_civ_builder {
            layers.push(top_btn(
                RECT_BTN_CIV_BUILDER,
                "hud_tech",
                "Tech",
                Message::TopBar(TopBarButton::CivBuilder),
                self.snapshot.helps.civ_builder.clone(),
            ));
        }

        // Center epoch / scenario title
        let title_r = theme::scale_frac_rect(RECT_TITLE, size);
        let title_panel = container(
            text(self.snapshot.epoch_title.clone())
                .size((12.0 * sy).max(10.0))
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(GOLD_TEXT_COLOR),
        )
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.45).into()),
            border: Border { color: BAR_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });
        layers.push(theme::place(
            title_panel,
            title_r.x,
            title_r.y,
            Length::Fixed(title_r.width),
            Length::Fixed(title_r.height),
        ));

        // Game clock (clickable to cycle clock / FPS / hidden)
        let clock_label = if self.snapshot.game_clock.is_empty() { "--:--" } else { &self.snapshot.game_clock };
        layers.push(top_btn(
            RECT_CLOCK,
            "hud_clock",
            clock_label,
            Message::TopBar(TopBarButton::Clock),
            "Toggle Game Clock / FPS".to_owned(),
        ));

        // Right top-bar buttons: Objectives/Briefing, Previous Messages, Chat
        if self.snapshot.show_briefing {
            layers.push(top_btn(
                RECT_BTN_BRIEFING,
                "hud_objectives",
                "Obj",
                Message::TopBar(TopBarButton::Briefing),
                self.snapshot.helps.briefing.clone(),
            ));
        }
        if self.snapshot.show_prev_messages {
            layers.push(top_btn(
                RECT_BTN_PREV_MESSAGES,
                "hud_prev_msgs",
                "Log",
                Message::TopBar(TopBarButton::PrevMessages),
                self.snapshot.helps.prev_messages.clone(),
            ));
        }
        layers.push(top_btn(
            RECT_BTN_CHAT,
            "hud_chat",
            "Chat",
            Message::TopBar(TopBarButton::Chat),
            self.snapshot.helps.chat.clone(),
        ));

        let _ = sx;
    }

    fn push_overlays<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        if !self.snapshot.win_lose.is_empty() {
            let r = theme::scale_frac_rect(RECT_WIN_LOSE, size);
            let banner = container(
                text(self.snapshot.win_lose.clone())
                    .size((16.0 * sy).max(12.0))
                    .font(theme::sans(iced_core::font::Weight::Bold))
                    .color(GOLD_TEXT_COLOR),
            )
            .align_x(alignment::Horizontal::Right)
            .align_y(alignment::Vertical::Center)
            .width(Length::Fill)
            .height(Length::Fill);
            layers.push(theme::place(banner, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        if !self.snapshot.chat_lines.is_empty() {
            let r = theme::scale_frac_rect(RECT_CHAT_LINES, size);
            let mut col = column![].spacing((2.0 * sy).max(1.0));
            for line in &self.snapshot.chat_lines {
                col = col.push(
                    text(line.clone())
                        .size((11.0 * sy).max(9.0))
                        .font(theme::sans(iced_core::font::Weight::Normal))
                        .color(Color::WHITE),
                );
            }
            let chat_box = container(col).padding([2.0 * sy, 4.0 * sx]).width(Length::Fill).height(Length::Shrink);
            layers.push(theme::place(chat_box, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }
    }

    fn push_status_box<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let Some(sel) = &self.snapshot.selection else {
            let r = theme::scale_frac_rect(RECT_NO_UNIT_INFO_PANEL, size);
            let bg = SkinnedPanel::new(self.assets.panel.clone(), 0.78, false, sx, sy);
            layers.push(theme::place(bg, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
            return;
        };

        let r = theme::scale_frac_rect(RECT_UNIT_INFO_PANEL, size);
        let bg = SkinnedPanel::new(self.assets.gold_panel.clone(), 0.85, false, sx, sy);
        layers.push(theme::place(bg, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));

        let pad_x = (8.0 * sx).max(4.0);
        let pad_y = (6.0 * sy).max(4.0);

        let hp_frac = if sel.hp_max > 0 { (sel.hp_current as f32 / sel.hp_max as f32).clamp(0.0, 1.0) } else { 0.0 };
        let hp_color = if hp_frac <= 0.25 { HP_BAR_LOW } else { HP_BAR_FILL };
        let hp_label = if sel.hp_max > 0 { format!("HP: {} / {}", sel.hp_current, sel.hp_max) } else { String::new() };

        let bar_h = (10.0 * sy).max(6.0);
        let fill_w = ((r.width - 2.0 * pad_x) * hp_frac).max(0.0);
        let hp_bar = container(
            container(Space::new())
                .width(Length::Fixed(fill_w))
                .height(Length::Fixed(bar_h))
                .style(move |_| container::Style { background: Some(hp_color.into()), ..Default::default() }),
        )
        .width(Length::Fill)
        .height(Length::Fixed(bar_h))
        .style(|_| container::Style {
            background: Some(HP_BAR_TRACK.into()),
            border: Border { color: BAR_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });

        let mut content = column![
            text(sel.civ_name.clone())
                .size((10.0 * sy).max(8.0))
                .font(theme::sans(iced_core::font::Weight::Normal))
                .color(RESOURCE_LABEL_COLOR),
            text(sel.unit_name.clone())
                .size((12.0 * sy).max(10.0))
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(GOLD_TEXT_COLOR),
            hp_bar,
        ]
        .spacing((3.0 * sy).max(2.0));

        if !hp_label.is_empty() {
            content = content.push(
                text(hp_label)
                    .size((10.0 * sy).max(8.0))
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(Color::WHITE),
            );
        }

        if let Some((cur, max)) = sel.secondary_bar {
            let frac = (cur as f32 / max as f32).clamp(0.0, 1.0);
            let sec_w = ((r.width - 2.0 * pad_x) * frac).max(0.0);
            let sec_bar = container(
                container(Space::new())
                    .width(Length::Fixed(sec_w))
                    .height(Length::Fixed((8.0 * sy).max(5.0)))
                    .style(|_| container::Style { background: Some(SECONDARY_BAR_FILL.into()), ..Default::default() }),
            )
            .width(Length::Fill)
            .height(Length::Fixed((8.0 * sy).max(5.0)))
            .style(|_| container::Style {
                background: Some(HP_BAR_TRACK.into()),
                border: Border { color: BAR_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                ..Default::default()
            });
            content = content.push(sec_bar);
        }

        // Unit stats in a compact 2-column grid (up to 6 stats)
        for pair in sel.stats.chunks(2) {
            let mut stat_row = row![].spacing((6.0 * sx).max(3.0));
            for stat in pair {
                stat_row = stat_row.push(
                    text(stat.clone())
                        .size((10.0 * sy).max(8.0))
                        .font(theme::sans(iced_core::font::Weight::Normal))
                        .color(Color::WHITE)
                        .width(Length::FillPortion(1)),
                );
            }
            content = content.push(stat_row);
        }

        let box_el = container(content).padding([pad_y, pad_x]).width(Length::Fill).height(Length::Fill);
        layers.push(theme::place(box_el, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
    }

    fn push_command_card<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let card_r = theme::scale_frac_rect(RECT_COMMAND_CARD, size);
        let bg = SkinnedPanel::new(self.assets.panel.clone(), 0.72, false, sx, sy);
        layers.push(theme::place(bg, card_r.x, card_r.y, Length::Fixed(card_r.width), Length::Fixed(card_r.height)));

        let btn_skin = Self::hud_button_skin(sy, 10.0);
        for (i, slot) in self.snapshot.commands.iter().enumerate() {
            if !slot.visible {
                continue;
            }
            let r = theme::scale_frac_rect(COMMAND_SLOT_RECTS[i], size);
            let help = slot.help.clone();
            let btn = FlatButton::new(btn_skin.clone(), COMMAND_SLOT_KEYS[i], &slot.label)
                .on_press(Message::CommandSlot(i))
                .on_hover(move |over| Message::Hover(if over && !help.is_empty() { Some(help.clone()) } else { None }));
            layers.push(theme::place(btn, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        if self.snapshot.cancel_mode_visible {
            let r = theme::scale_frac_rect(RECT_CANCEL_UI_MODE, size);
            let mut cancel_skin = btn_skin;
            cancel_skin.background = CANCEL_BTN_BG;
            let help = self.snapshot.helps.cancel_mode.clone();
            let btn = FlatButton::new(cancel_skin, "hud_cancel_mode", "Cancel")
                .on_press(Message::CancelUiMode)
                .on_hover(move |over| Message::Hover(if over { Some(help.clone()) } else { None }));
            layers.push(theme::place(btn, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }
    }

    fn push_resource_bar<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let r = theme::scale_frac_rect(RECT_RESOURCE_BAR, size);
        let bg = SkinnedPanel::new(self.assets.panel.clone(), 0.85, false, sx, sy);
        layers.push(theme::place(bg, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));

        let res = &self.snapshot.resources;
        let items = [
            ("Food", res.food.as_str()),
            ("Wood", res.wood.as_str()),
            ("Stone", res.stone.as_str()),
            ("Gold", res.gold.as_str()),
            ("Iron", res.iron.as_str()),
            ("Pop", res.population.as_str()),
        ];

        let mut res_row = row![].spacing((8.0 * sx).max(4.0)).align_y(alignment::Vertical::Center);
        for (name, val) in items {
            let cell = row![
                text(format!("{name}:"))
                    .size((11.0 * sy).max(9.0))
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(RESOURCE_LABEL_COLOR),
                text(if val.is_empty() { "0".to_owned() } else { val.to_owned() })
                    .size((11.0 * sy).max(9.0))
                    .font(theme::sans(iced_core::font::Weight::Bold))
                    .color(Color::WHITE),
            ]
            .spacing((4.0 * sx).max(2.0))
            .width(Length::FillPortion(1));
            res_row = res_row.push(cell);
        }

        let bar_el = container(res_row)
            .padding([2.0 * sy, 10.0 * sx])
            .align_y(alignment::Vertical::Center)
            .width(Length::Fill)
            .height(Length::Fill);
        layers.push(theme::place(bar_el, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
    }

    fn push_minimap_frame<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let r = theme::scale_frac_rect(RECT_MINIMAP_PANEL, size);
        let frame = SkinnedPanel::new(self.assets.gold_panel.clone(), 0.72, false, sx, sy);
        layers.push(theme::place(frame, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));

        let inner_r = theme::scale_frac_rect(RECT_MINIMAP_INNER, size);
        let inner = container(
            text("Minimap")
                .size((11.0 * sy).max(9.0))
                .font(theme::sans(iced_core::font::Weight::Normal))
                .color(Color::from_rgba(0.85, 0.80, 0.65, 0.55)),
        )
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Color::from_rgba(0.04, 0.08, 0.05, 0.85).into()),
            border: Border { color: BAR_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });
        layers.push(theme::place(
            inner,
            inner_r.x,
            inner_r.y,
            Length::Fixed(inner_r.width),
            Length::Fixed(inner_r.height),
        ));
    }

    fn push_bottom_strip<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let r = theme::scale_frac_rect(RECT_BOTTOM_STRIP, size);
        let strip_bg = container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
            background: Some(BAR_BG_COLOR.into()),
            border: Border { color: BAR_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });
        layers.push(theme::place(strip_bg, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));

        // Left half of bottom strip: hover tooltip / help text
        if let Some(help) = &self.hovered_help {
            let help_r = theme::scale_frac_rect([0.005, 0.946, 0.495, 0.996], size);
            let help_el = container(
                text(help.clone())
                    .size((11.0 * sy).max(9.0))
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(GOLD_TEXT_COLOR),
            )
            .align_y(alignment::Vertical::Center)
            .padding([0.0, 6.0 * sx])
            .width(Length::Fill)
            .height(Length::Fill);
            layers.push(theme::place(
                help_el,
                help_r.x,
                help_r.y,
                Length::Fixed(help_r.width),
                Length::Fixed(help_r.height),
            ));
        }

        // Control groups 1..=10 (`[0.5 + i*0.03875, 0.9517, ..., 0.9983]`)
        let btn_skin = Self::hud_button_skin(sy, 10.0);
        for (i, &shown) in self.snapshot.control_groups.iter().enumerate() {
            if !shown {
                continue;
            }
            let x0 = 0.5 + i as f32 * 0.03875;
            let grp_r = theme::scale_frac_rect([x0, 0.9517, x0 + 0.03875, 0.9983], size);
            let label = ((i + 1) % 10).to_string();
            let help = format!("Control Group {}", (i + 1) % 10);
            let btn = FlatButton::new(btn_skin.clone(), CONTROL_GROUP_KEYS[i], &label)
                .on_press(Message::ControlGroup(i))
                .on_hover(move |over| Message::Hover(if over { Some(help.clone()) } else { None }));
            layers.push(theme::place(btn, grp_r.x, grp_r.y, Length::Fixed(grp_r.width), Length::Fixed(grp_r.height)));
        }

        // Minimap quick buttons: Idle Citizen, Hidden Units, Minimap Flare
        let quick = |rect: [f32; 4], key: &'static str, label: &str, which: QuickButton, help: String| {
            let qr = theme::scale_frac_rect(rect, size);
            let btn = FlatButton::new(btn_skin.clone(), key, label)
                .on_press(Message::QuickButton(which))
                .on_hover(move |over| Message::Hover(if over { Some(help.clone()) } else { None }));
            theme::place(btn, qr.x, qr.y, Length::Fixed(qr.width), Length::Fixed(qr.height))
        };

        layers.push(quick(
            RECT_BTN_IDLE_CITIZEN,
            "hud_idle_citizen",
            "Idle",
            QuickButton::IdleCitizen,
            self.snapshot.helps.idle_citizen.clone(),
        ));
        layers.push(quick(
            RECT_BTN_HIDDEN_UNITS,
            "hud_hidden_units",
            "Vis",
            QuickButton::HiddenUnits,
            self.snapshot.helps.hidden_units.clone(),
        ));
        layers.push(quick(RECT_BTN_FLARE, "hud_flare", "Flare", QuickButton::Flare, self.snapshot.helps.flare.clone()));
    }
}

#[cfg(test)]
#[path = "hud_tests.rs"]
mod tests;
