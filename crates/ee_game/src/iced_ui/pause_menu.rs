//! The in-game pause/options menu (form 28, `in_game_options_form`) in iced: the gold-framed panel
//! (`EEGenericBack_gold`), the context-sensitive buttons (Return to Game, Resign, Pause/Unpause, Restart Game,
//! Play Saved Game, Play Scenario, Save Game, Game Settings, Exit/Return to Editor), and the hover tooltip bar.
//!
//! All button presses dispatch through `screens::main_game_options::dispatch` over `OptionsHost`, so pause state,
//! confirmation dialogs, save/load transitions, settings, and editor return behave identically to the toolkit form.

use ee_iced::{Element, FlatButton, FlatButtonSkin, PanelSkin, SkinnedPanel, UiRenderer};
use iced_core::{Color, Length, Rectangle, Size};
use iced_widget::{container, text, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::{FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use crate::screens::main_game_options::{
    OptionsHost, EE_SCREENS_GAME_GO_HIDE_RESIGN, EE_SCREENS_GAME_GO_USER_PAUSED, EE_SCREENS_GO_BRIEFING,
    EE_SCREENS_GO_EXIT, EE_SCREENS_GO_LOAD_SAVED_GAME, EE_SCREENS_GO_LOAD_SCENARIO, EE_SCREENS_GO_PAUSE,
    EE_SCREENS_GO_PREVIOUS_MESSAGES, EE_SCREENS_GO_RESIGN, EE_SCREENS_GO_RESTART, EE_SCREENS_GO_RETURN_TO_EDITOR,
    EE_SCREENS_GO_RETURN_TO_GAME, EE_SCREENS_GO_SAVE_GAME, EE_SCREENS_GO_SETTINGS,
};
use crate::screens::save_load::{EE_SCREENS_GAME_IN_EDITOR, EE_SCREENS_GAME_MULTIPLAYER_SESSION};
use crate::screens::settings_form::EE_SCREENS_GAME_IS_SERVER;

/// Form 28 panel rectangle (`dbuiback.csv` `in_game_options_background`: fractional `[left, top, right, bottom]`).
const PANEL_RECT: [f32; 4] = [0.2252816, 0.08347245, 0.77597, 0.5175292];

/// Tooltip bar rectangle (`dbuicontrols.csv` control 11 `igo_tool_tips`).
const TOOLTIP_RECT: [f32; 4] = [0.2253, 0.5326, 0.7747, 0.5659];

/// Tooltip bar background colour (`dbuicontrols.csv` control 11: 233, 226, 211).
const TOOLTIP_BG_COLOR: Color = Color::from_rgb8(233, 226, 211);

/// Button fill colour (`dbuicontrols.csv` controls 0..=10: 20, 20, 0, opacity 0.9).
const BUTTON_BG_COLOR: Color = Color::from_rgba(20.0 / 255.0, 20.0 / 255.0, 0.0, 0.9);
const BUTTON_PRESSED_BG_COLOR: Color = Color::from_rgba(55.0 / 255.0, 50.0 / 255.0, 15.0 / 255.0, 0.95);
const BUTTON_BORDER_COLOR: Color = Color::from_rgba(40.0 / 255.0, 38.0 / 255.0, 18.0 / 255.0, 0.9);

/// Button focus colour (`dbuicontrols.csv` form 28 controls 0..=10: pure yellow 255, 255, 0).
const BUTTON_FOCUS_COLOR: Color = Color::from_rgb8(255, 255, 0);

/// String IDs for dynamic button text overrides (`screens::main_game_options`).
const IDS_UNPAUSE: u32 = 30666;
const IDS_RETURN_TO_EDITOR: u32 = 31257;
const IDS_HELP_TO_EDITOR: u32 = 10046;

/// One button definition on form 28 (`dbuicontrols.csv` `in_game_options_form`, controls 0..=10).
pub struct ButtonDef {
    pub control: u32,
    pub key: &'static str,
    pub label_id: u32,
    pub help_id: u32,
    pub event: u32,
    pub default_visible: bool,
    /// Fractional `[left, top, right, bottom]` in `0.0..=1.0`.
    pub rect: [f32; 4],
}

/// The eleven buttons in exact toolkit control order (controls 0..=10 of `in_game_options_form`).
pub const BUTTONS: [ButtonDef; 11] = [
    ButtonDef {
        control: 0,
        key: "return_to_game",
        label_id: 7129,
        help_id: 8539,
        event: EE_SCREENS_GO_RETURN_TO_GAME,
        default_visible: true,
        rect: [0.3755, 0.4524, 0.6245, 0.4975],
    },
    ButtonDef {
        control: 1,
        key: "resign",
        label_id: 7130,
        help_id: 8540,
        event: EE_SCREENS_GO_RESIGN,
        default_visible: true,
        rect: [0.2378, 0.3189, 0.4869, 0.3639],
    },
    ButtonDef {
        control: 2,
        key: "pause_unpause",
        label_id: 7131,
        help_id: 8541,
        event: EE_SCREENS_GO_PAUSE,
        default_visible: true,
        rect: [0.2378, 0.3856, 0.4869, 0.4307],
    },
    ButtonDef {
        control: 3,
        key: "restart_game",
        label_id: 7132,
        help_id: 8542,
        event: EE_SCREENS_GO_RESTART,
        default_visible: true,
        rect: [0.5131, 0.3189, 0.7622, 0.3639],
    },
    ButtonDef {
        control: 4,
        key: "prev_messages",
        label_id: 7133,
        help_id: 8543,
        event: EE_SCREENS_GO_PREVIOUS_MESSAGES,
        default_visible: false,
        rect: [0.5131, 0.2354, 0.7622, 0.2805],
    },
    ButtonDef {
        control: 5,
        key: "play_saved_game",
        label_id: 7059,
        help_id: 8544,
        event: EE_SCREENS_GO_LOAD_SAVED_GAME,
        default_visible: true,
        rect: [0.5131, 0.2521, 0.7622, 0.2972],
    },
    ButtonDef {
        control: 6,
        key: "play_scenario",
        label_id: 7082,
        help_id: 8545,
        event: EE_SCREENS_GO_LOAD_SCENARIO,
        default_visible: true,
        rect: [0.5131, 0.3856, 0.7622, 0.4307],
    },
    ButtonDef {
        control: 7,
        key: "save_game",
        label_id: 30618,
        help_id: 8546,
        event: EE_SCREENS_GO_SAVE_GAME,
        default_visible: true,
        rect: [0.2378, 0.2521, 0.4869, 0.2972],
    },
    ButtonDef {
        control: 8,
        key: "game_briefing",
        label_id: 7146,
        help_id: 8547,
        event: EE_SCREENS_GO_BRIEFING,
        default_visible: false,
        rect: [0.5131, 0.3689, 0.7622, 0.4140],
    },
    ButtonDef {
        control: 9,
        key: "game_settings",
        label_id: 7060,
        help_id: 8548,
        event: EE_SCREENS_GO_SETTINGS,
        default_visible: true,
        rect: [0.3755, 0.1853, 0.6245, 0.2304],
    },
    ButtonDef {
        control: 10,
        key: "exit_game",
        label_id: 7134,
        help_id: 8549,
        event: EE_SCREENS_GO_EXIT,
        default_visible: true,
        rect: [0.3755, 0.1018, 0.6245, 0.1469],
    },
];

/// Messages produced by the pause menu widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A button was pressed (carries its `screens::main_game_options` event code).
    Press(u32),
    /// Pointer entered (`true`) or left (`false`) button index `n`.
    Hover(usize, bool),
}

/// Snapshot of localized labels, tooltips, visibility and mode flags read when form 28 opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texts {
    pub labels: Vec<String>,
    pub helps: Vec<String>,
    pub visible: [bool; 11],
    pub in_editor: bool,
    pub user_paused: bool,
}

impl Default for Texts {
    fn default() -> Self {
        Texts {
            labels: Vec::new(),
            helps: Vec::new(),
            visible: BUTTONS.map(|b| b.default_visible),
            in_editor: false,
            user_paused: false,
        }
    }
}

impl Texts {
    /// Reads localized strings and live visibility/mode flags from `host` (`OptionsHost`) on the UI thread.
    pub fn read(host: &mut impl OptionsHost) -> Texts {
        let user_paused = host.call(EE_SCREENS_GAME_GO_USER_PAUSED, 0, 0, 0) != 0;
        let is_server = host.call(EE_SCREENS_GAME_IS_SERVER, 0, 0, 0) != 0;
        let multiplayer = host.call(EE_SCREENS_GAME_MULTIPLAYER_SESSION, 0, 0, 0) != 0;
        let in_editor = host.call(EE_SCREENS_GAME_IN_EDITOR, 0, 0, 0) != 0;
        let hide_resign = host.call(EE_SCREENS_GAME_GO_HIDE_RESIGN, 0, 0, 0) != 0;

        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();

        let mut labels: Vec<String> = BUTTONS.iter().map(|b| string(b.label_id)).collect();
        let mut helps: Vec<String> = BUTTONS.iter().map(|b| string(b.help_id)).collect();

        if user_paused {
            labels[2] = string(IDS_UNPAUSE);
        }
        if in_editor {
            labels[10] = string(IDS_RETURN_TO_EDITOR);
            helps[10] = string(IDS_HELP_TO_EDITOR);
        }

        let mut visible = BUTTONS.map(|b| b.default_visible);
        visible[1] = !hide_resign;
        visible[3] = !multiplayer;
        visible[5] = !multiplayer;
        visible[6] = !multiplayer;
        visible[7] = is_server;

        Texts { labels, helps, visible, in_editor, user_paused }
    }
}

/// Graphics assets for the pause menu (`eebackground` 3 x 2 parchment tiles and `EEGenericBack_gold.png`).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
    /// The controls' fonts (their `dbuicontrols` records).
    fonts: ScreenFonts,
}

impl Assets {
    /// The pictures the overlay uploads before the menu's first frame (its parchment: iced_wgpu would upload it on
    /// a worker and draw nothing of the menu for some frames, which in a halted multiplayer game, drawing a frame
    /// or two a second, lasted seconds; held while the menu is up, it is not uploaded again).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        vec![self.background.clone()]
    }

    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets {
            background: theme::synthetic_background(220),
            panel: theme::synthetic_gold_panel_skin(),
            fonts: fonts(&UiDb::repo()).expect("form 28's fonts"),
        }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
        // `dbuiback.csv` row 161: `EEBackground.sst` is 3x2 tiles of 256x256 with active artwork in `0..640 x 0..480`.
        let mut tiles = Vec::with_capacity(6);
        for row in 1..=2 {
            for col in 1..=3 {
                tiles.push(theme::texture(&format!("eebackground_{row}_{col}"))?);
            }
        }
        let tile_scale = (tiles[0].width / 256).max(1);
        let stitched = ee_iced::Rgba::tiles(&tiles, 3);
        let cw = (640 * tile_scale).min(stitched.width);
        let ch = (480 * tile_scale).min(stitched.height);
        let background = stitched.cut(0..cw, 0..ch).handle();
        let panel = theme::load_gold_panel_skin()?;
        Ok(Assets { background, panel, fonts: fonts(db)? })
    }
}

/// In-game pause/options menu state on the graphics thread.
pub struct PauseMenu {
    assets: Assets,
    texts: Texts,
    help: Option<usize>,
    /// The toolkit's fonts for the button texts (`toolkit_text`).
    fonts: FontCache,
}

/// The buttons' font (`dbuicontrols.csv` form 28: `tahoma_14`, scaled to the button) and border.
/// The form (`dbuiforms`).
pub const FORM_PAUSE_MENU: u32 = 28;

/// The fonts of the menu's buttons, from their `dbuicontrols` records.
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    db.screen_fonts(&[(FORM_PAUSE_MENU, &BUTTONS.map(|b| b.control))])
}
const BUTTON_BORDER: f32 = 2.0;

/// Scales a button's fractional rectangle to `size`.
pub(crate) fn button_rect(b: &ButtonDef, size: Size) -> Rectangle {
    theme::scale_frac_rect(b.rect, size)
}

impl PauseMenu {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    /// The menu's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    pub fn new(assets: Assets, texts: Texts) -> PauseMenu {
        PauseMenu { assets, texts, help: None, fonts: FontCache::default() }
    }

    /// Refreshes texts and visibility when form 28 (re)opens.
    pub fn set_texts(&mut self, texts: Texts) {
        self.texts = texts;
        self.help = None;
    }

    /// Handles a widget message; returns the `screens::main_game_options` event code when a button is pressed.
    pub fn update(&mut self, message: Message) -> Option<u32> {
        match message {
            Message::Press(event) => {
                self.help = None;
                Some(event)
            }
            Message::Hover(n, true) => {
                self.help = Some(n);
                None
            }
            Message::Hover(n, false) => {
                if self.help == Some(n) {
                    self.help = None;
                }
                None
            }
        }
    }

    /// Resolves the screen event for button index `n` (Exit becomes Return to Editor in editor test mode).
    pub(crate) fn event_for_button(&self, n: usize) -> u32 {
        if n == 10 && self.texts.in_editor {
            EE_SCREENS_GO_RETURN_TO_EDITOR
        } else {
            BUTTONS[n].event
        }
    }

    /// Lays out form 28 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        // Form 28 is designed at 800x600 (`dbuiforms.csv`); `EEUIBGenericBackground` scales edges to 800x600.
        let (psx, psy) = (size.width / 800.0, size.height / 600.0);
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();

        // Tiled parchment interior (`dbuiback.csv` row 161: `EEBackground.sst`, 3 x 2) + gold ornate frame (row 141, op 0.0)
        let pr = theme::scale_frac_rect(PANEL_RECT, size);
        let bg = iced_widget::image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill);
        layers.push(theme::place(bg, pr.x, pr.y, Length::Fixed(pr.width), Length::Fixed(pr.height)));
        let panel = SkinnedPanel::new(self.assets.panel.clone(), 0.0, true, psx, psy);
        layers.push(theme::place(panel, pr.x, pr.y, Length::Fixed(pr.width), Length::Fixed(pr.height)));

        // Visible buttons in exact toolkit control order (controls 0..=10)
        let base_btn_skin = FlatButtonSkin {
            background: BUTTON_BG_COLOR,
            pressed_background: BUTTON_PRESSED_BG_COLOR,
            border_color: BUTTON_BORDER_COLOR,
            font: theme::sans(iced_core::font::Weight::Normal),
            text_size: 18.0 * sy,
            text_color: Color::WHITE,
            focus_color: BUTTON_FOCUS_COLOR,
        };

        let designed_height = self.assets.fonts.designed_height(FORM_PAUSE_MENU);
        let tk = TextLayout { fonts: &self.fonts, window_height: size.height, designed_height };
        for (n, b) in BUTTONS.iter().enumerate() {
            if !self.texts.visible[n] {
                continue;
            }
            let label = self.texts.labels.get(n).cloned().unwrap_or_default();
            let r = button_rect(b, size);
            let event = self.event_for_button(n);
            let mut btn_skin = base_btn_skin.clone();
            if n == 0 && self.help.is_none() {
                btn_skin.text_color = BUTTON_FOCUS_COLOR;
            }
            let placed = tk.button(
                &label,
                r,
                self.assets.fonts.of(FORM_PAUSE_MENU, b.control),
                BUTTON_BORDER,
                btn_skin.text_color,
            );
            let button = FlatButton::new(btn_skin, b.key, label)
                .placed_label(placed)
                .on_press(Message::Press(event))
                .on_hover(move |over| Message::Hover(n, over));
            layers.push(theme::place(button, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Hover tooltip bar (`igo_tool_tips`, control 11)
        if let Some(help) = self.help.and_then(|n| self.texts.helps.get(n)).filter(|h| !h.is_empty()) {
            let tr = theme::scale_frac_rect(TOOLTIP_RECT, size);
            let tip = container(
                text(help.clone())
                    .size(12.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(Color::BLACK),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .padding([2.0 * sy, 6.0 * sx])
            .style(|_| container::Style { background: Some(TOOLTIP_BG_COLOR.into()), ..Default::default() });
            layers.push(theme::place(tip, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "pause_menu_tests.rs"]
mod tests;
