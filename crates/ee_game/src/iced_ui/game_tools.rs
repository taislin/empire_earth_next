//! The Game Tools menu (form 9, `game_tools_menu`) in iced: the boats/planes background, title label, four gold
//! buttons (Civilization Builder, Scenario Editor, Campaign Editor, Return to Main Menu) and hover help banner.
//! All button presses dispatch through `screens::menus::dispatch`.

use ee_iced::{ButtonSkin, Element, SkinnedButton, UiRenderer};
use iced_core::{Color, Length, Size};
use iced_widget::{container, text, Stack};

use super::theme::{self, DESIGN};
use crate::screens::menus::{
    MenuHost, EE_SCREENS_EDITORS_CAMPAIGN_EDITOR, EE_SCREENS_EDITORS_CIV_BUILDER, EE_SCREENS_EDITORS_MAIN_MENU,
    EE_SCREENS_EDITORS_SCENARIO_EDITOR,
};

/// The help banner's delay (`dbuiforms.csv` game_tools_menu: `mHelpTextTimeDelay` 800).
pub const HELP_DELAY: theme::HelpDelay = theme::HelpDelay::ms(800);

/// One menu button: probe key, label string ID, help string ID, screen event, and fractional rectangle (`dbuicontrols.csv`).
struct ButtonDef {
    key: &'static str,
    label: u32,
    help: u32,
    event: u32,
    rect: [f32; 4],
}

/// Title label (`eee_game_tools_label`, control 0, `dbuicontrols.csv`).
const TITLE_STRING: u32 = 7108;
const TITLE_RECT: [f32; 4] = [0.30498534, 0.02607562, 0.69501466, 0.0821382];
const TITLE_COLOR: Color = Color::from_rgb8(130, 20, 0);

/// Four gold buttons in toolkit control order (controls 1..=4, `dbuicontrols.csv`).
const BUTTONS: [ButtonDef; 4] = [
    ButtonDef {
        key: "civ_builder",
        label: 30617,
        help: 8575,
        event: EE_SCREENS_EDITORS_CIV_BUILDER,
        rect: [0.30498534, 0.29335073, 0.69501466, 0.40156454],
    },
    ButtonDef {
        key: "scenario_editor",
        label: 30202,
        help: 8573,
        event: EE_SCREENS_EDITORS_SCENARIO_EDITOR,
        rect: [0.30498534, 0.42764017, 0.69501466, 0.535854],
    },
    ButtonDef {
        key: "campaign_editor",
        label: 7046,
        help: 8574,
        event: EE_SCREENS_EDITORS_CAMPAIGN_EDITOR,
        rect: [0.30498534, 0.5619296, 0.69501466, 0.6701434],
    },
    ButtonDef {
        key: "return_to_main",
        label: 7061,
        help: 8576,
        event: EE_SCREENS_EDITORS_MAIN_MENU,
        rect: [0.30498534, 0.8305085, 0.69501466, 0.9387223],
    },
];

/// The screen event of form 9's control `control` (the buttons are controls 1..=4; the fixture's `click 9 n`,
/// EE-SIM's), if it has one.
pub(crate) fn control_event(control: u32) -> Option<u32> {
    let n = control.checked_sub(1)?;
    BUTTONS.get(n as usize).map(|b| b.event)
}

/// Messages produced by the Game Tools menu widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A menu button's screen event (`EE_SCREENS_EDITORS_*`).
    Press(u32),
    /// Pointer entered (`true`) or left (`false`) button `n`.
    Hover(usize, bool),
}

/// Localized strings read on the UI thread when form 9 opens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    pub title: String,
    pub labels: Vec<String>,
    pub helps: Vec<String>,
}

impl Texts {
    pub fn read(host: &mut impl MenuHost) -> Texts {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let title = string(TITLE_STRING);
        let labels = BUTTONS.iter().map(|b| string(b.label)).collect();
        let helps = BUTTONS.iter().map(|b| string(b.help)).collect();
        Texts { title, labels, helps }
    }
}

/// Graphics assets (`bkg_boats_planes` 4 x 3 tiles and `eegenericbutton_gold` button skin).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    skin: ButtonSkin,
}

impl Assets {
    /// The pictures the overlay uploads before the screen's first frame (the full-screen background: iced_wgpu
    /// would upload it on a worker and draw nothing in its place for a few frames).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        vec![self.background.clone()]
    }

    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { background: theme::synthetic_background(115), skin: theme::synthetic_gold_button_skin() }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_boats_planes", 4, 3)?;
        let skin = theme::load_gold_button_skin()?;
        Ok(Assets { background, skin })
    }
}

/// Game Tools menu state on the graphics thread.
pub struct GameTools {
    assets: Assets,
    texts: Texts,
    help: Option<usize>,
    /// the pointer's rest (the help banner's delay)
    pointer_rest: std::time::Duration,
}

#[cfg(test)]
pub(crate) fn button_rect(index: usize, size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(BUTTONS[index].rect, size)
}

impl GameTools {
    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    /// How long the game's pointer has rested (the runtime's, each frame): the help banner waits for
    /// [`HELP_DELAY`].
    pub fn set_pointer_rest(&mut self, rested: std::time::Duration) {
        self.pointer_rest = rested;
    }

    /// The hovered button whose help waits (the runtime's help delay).
    pub fn help_key(&self) -> Option<theme::HelpKey> {
        self.help.map(|n| n as theme::HelpKey)
    }

    pub fn new(assets: Assets, texts: Texts) -> GameTools {
        GameTools { assets, texts, help: None, pointer_rest: std::time::Duration::ZERO }
    }

    /// Refreshes localized texts when form 9 (re)opens.
    pub fn set_texts(&mut self, texts: Texts) {
        self.texts = texts;
        self.help = None;
    }

    /// Processes a widget message; returns `Some(event)` when a button is pressed.
    pub fn update(&mut self, message: Message) -> Option<u32> {
        match message {
            Message::Press(event) => Some(event),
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

    /// The runtime's glue: a message's actions (the buttons are menu events, `screens::menus::dispatch`).
    pub(super) fn actions(&mut self, message: Message) -> Vec<super::actions::ScreenAction> {
        super::actions::sent(self.update(message).map(super::actions::MenuAction::Event))
    }

    /// Lays out form 9 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let mut layers: Vec<Element<'_, Message, R>> = vec![iced_widget::image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into()];

        // Title (`eee_game_tools_label`, control 0, `times_new_roman36_bold`)
        let tr = theme::scale_frac_rect(TITLE_RECT, size);
        let title = container(
            text(self.texts.title.clone())
                .size(36.0 * sy)
                .font(theme::serif(iced_core::font::Weight::Bold))
                .color(TITLE_COLOR),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill);
        layers.push(theme::place(title, tr.x, tr.y - 3.0 * sy, Length::Fixed(tr.width), Length::Fixed(tr.height)));

        // Four gold buttons in toolkit control order (controls 1..=4, `tahoma_22_bold`)
        let mut skin = self.assets.skin.clone();
        skin.text_size = 22.0 * sy;
        for (n, b) in BUTTONS.iter().enumerate() {
            let label = self.texts.labels.get(n).cloned().unwrap_or_default();
            let r = theme::scale_frac_rect(b.rect, size);
            let mut btn_skin = skin.clone();
            if n == 0 && self.help.is_none() {
                btn_skin.text_color = btn_skin.focus_color;
            }
            let button = SkinnedButton::new(btn_skin, b.key, label)
                .on_press(Message::Press(b.event))
                .on_hover(move |over| Message::Hover(n, over));
            layers.push(theme::place(button, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Tooltip banner (`game_tools_menu_tool_tips`, control 5)
        let help = HELP_DELAY.shown(self.help, self.pointer_rest);
        if let Some(help) = help.and_then(|n| self.texts.helps.get(n)).filter(|h| !h.is_empty()) {
            layers.push(theme::place(
                theme::help_banner(help, sx, sy),
                0.0,
                750.0 * sy,
                Length::Shrink,
                Length::Shrink,
            ));
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "game_tools_tests.rs"]
mod tests;
