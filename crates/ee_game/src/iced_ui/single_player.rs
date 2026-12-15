//! The single player menu (form 6) in iced: the Caesar battle background, the title, the six gold buttons,
//! the player name label and edit box, and the button help line. Its buttons send the menus' own screen events
//! (`screens::menus`), so what they do is unchanged; the layout follows the form's db rows (`dbuicontrols.csv`,
//! `single_player_menu`), made at 1024 x 768 and scaled to the menu's size as the toolkit scales its fraction offsets.

use ee_iced::{ButtonSkin, Element, SkinnedButton, UiRenderer};
use iced_core::{Border, Color, Length, Rectangle, Size};
use iced_widget::{container, text, text_input, Stack};

use super::theme::{self, DESIGN};
use crate::screens::menus::{
    MenuHost, EE_SCREENS_PC_LEARNING, EE_SCREENS_SP_CAMPAIGN, EE_SCREENS_SP_CIV_CAMPAIGN, EE_SCREENS_SP_LOAD_GAME,
    EE_SCREENS_SP_MAIN_MENU, EE_SCREENS_SP_RANDOM_MAP, EE_SCREENS_TEXT_PLAYER,
};

/// The help banner's delay (`dbuiforms.csv` single_player_menu: `mHelpTextTimeDelay` 1600).
pub const HELP_DELAY: theme::HelpDelay = theme::HelpDelay::ms(1600);

/// Control index of `sp_player_name_edit_box` on form 6 (`screens::menus::SP_NAME_BOX`).
pub const PLAYER_NAME_CONTROL: u32 = 8;

/// One button: the fixture's key, its label and help strings, its screen event and its rectangle at 1024 x 768.
struct Button {
    key: &'static str,
    label: u32,
    help: u32,
    event: u32,
    rect: [f32; 4],
}

/// The six gold buttons in the toolkit form's control order (controls 1..=6 of `single_player_menu`).
const BUTTONS: [Button; 6] = [
    Button {
        key: "random_map",
        label: 7058,
        help: 8583,
        event: EE_SCREENS_SP_RANDOM_MAP,
        rect: [550.0, 102.0, 950.0, 186.0],
    },
    Button {
        key: "campaign",
        label: 7056,
        help: 8584,
        event: EE_SCREENS_SP_CAMPAIGN,
        rect: [550.0, 205.0, 950.0, 289.0],
    },
    Button {
        key: "scenario",
        label: 7082,
        help: 8586,
        event: EE_SCREENS_SP_CIV_CAMPAIGN,
        rect: [550.0, 308.0, 950.0, 392.0],
    },
    Button {
        key: "load_game",
        label: 7059,
        help: 8585,
        event: EE_SCREENS_SP_LOAD_GAME,
        rect: [550.0, 411.0, 950.0, 495.0],
    },
    Button {
        key: "learning",
        label: 7062,
        help: 8587,
        event: EE_SCREENS_PC_LEARNING,
        rect: [550.0, 514.0, 950.0, 598.0],
    },
    Button { key: "back", label: 7061, help: 8576, event: EE_SCREENS_SP_MAIN_MENU, rect: [550.0, 617.0, 950.0, 701.0] },
];

/// String ids for the non-button labels (`single_player_menu_title`, `sp_player_name_label`).
const TITLE: u32 = 7055;
const PLAYER_NAME_LABEL: u32 = 30216;

/// Title text colour (`dbuicontrols.csv`: 130, 20, 0).
const TITLE_COLOR: Color = Color::from_rgb8(130, 20, 0);

/// The screen event of form 6's control `control` (the buttons are controls 1..=6; the fixture's `click 6 n`,
/// EE-SIM's), if it has one.
pub(crate) fn control_event(control: u32) -> Option<u32> {
    let n = control.checked_sub(1)?;
    BUTTONS.get(n as usize).map(|b| b.event)
}

/// The screen's messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A button's screen event.
    Press(u32),
    /// The pointer came over (true) or left (false) button `n`.
    Hover(usize, bool),
    /// The player name edit box text changed.
    PlayerNameChanged(String),
}

/// Actions sent from the graphics thread back to the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Dispatch a screen event (`screens::menus::dispatch`).
    Event(u32),
    /// The player name box's text into the screen's model (`MenuHost::set_edit_text`: iced_ui::nav's model).
    SetEditText { control: u32, text: String },
}

/// The screen's texts, in the game's language (read on the UI thread when the screen opens).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    pub title: String,
    pub labels: Vec<String>,
    pub helps: Vec<String>,
    pub player_name_label: String,
    pub player_name: String,
}

impl Texts {
    pub fn read(host: &mut impl MenuHost) -> Texts {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let title = string(TITLE);
        let labels = BUTTONS.iter().map(|b| string(b.label)).collect();
        let helps = BUTTONS.iter().map(|b| string(b.help)).collect();
        let player_name_label = string(PLAYER_NAME_LABEL);
        let player_name = String::from_utf8_lossy(&host.text(EE_SCREENS_TEXT_PLAYER, 0)).into_owned();
        Texts { title, labels, helps, player_name_label, player_name }
    }
}

/// The screen's pictures (`dbuiback.csv` `sp_selection_screen_background`: `textures\bkg_caesar_battle`, 4 x 3 tiles;
/// the gold button skin).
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

    /// Pictures for unit tests (the retail textures are not in git).
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { background: theme::synthetic_background(60), skin: theme::synthetic_gold_button_skin() }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_caesar_battle", 4, 3)?;
        let skin = theme::load_gold_button_skin()?;
        Ok(Assets { background, skin })
    }
}

/// The single player screen state: pictures, texts, editable player name and hovered button index.
pub struct SinglePlayer {
    assets: Assets,
    texts: Texts,
    player_name: String,
    help: Option<usize>,
    /// the pointer's rest (the help banner's delay)
    pointer_rest: std::time::Duration,
}

/// Button `b`'s rectangle in a screen of `size`.
fn button_rect(b: &Button, size: Size) -> Rectangle {
    theme::scale_rect(b.rect, size)
}

impl SinglePlayer {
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

    pub fn new(assets: Assets, texts: Texts) -> SinglePlayer {
        let player_name = texts.player_name.clone();
        SinglePlayer { assets, texts, player_name, help: None, pointer_rest: std::time::Duration::ZERO }
    }

    /// Refreshes texts when the screen (re)opens.
    pub fn set_texts(&mut self, texts: Texts) {
        self.player_name = texts.player_name.clone();
        self.texts = texts;
        self.help = None;
    }

    /// Processes a widget message; returns an [`Action`] when the UI thread needs to act.
    pub fn update(&mut self, message: Message) -> Option<Action> {
        match message {
            Message::Press(event) => Some(Action::Event(event)),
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
            Message::PlayerNameChanged(name) => {
                self.player_name = name.clone();
                Some(Action::SetEditText { control: PLAYER_NAME_CONTROL, text: name })
            }
        }
    }

    /// The screen laid out at `size` (`R`: the game's renderer, or a test's).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let mut layers: Vec<Element<'_, Message, R>> = vec![iced_widget::image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into()];

        // Title (`single_player_menu_title`, `times_new_roman36_bold`)
        let title_rect = theme::scale_rect([312.0, 17.0, 712.0, 61.0], size);
        let title = container(
            text(self.texts.title.clone())
                .size(36.0 * sy)
                .font(theme::serif(iced_core::font::Weight::Bold))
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

        // Six gold buttons in toolkit control order (controls 1..=6, `tahoma_22_bold`)
        let mut skin = self.assets.skin.clone();
        skin.text_size = 22.0 * sy;
        for (n, b) in BUTTONS.iter().enumerate() {
            let label = self.texts.labels.get(n).cloned().unwrap_or_default();
            let r = button_rect(b, size);
            let mut btn_skin = skin.clone();
            if n == 0 && self.help.is_none() {
                btn_skin.text_color = btn_skin.focus_color;
            }
            let button = SkinnedButton::new(btn_skin, b.key, label)
                .on_press(Message::Press(b.event))
                .on_hover(move |over| Message::Hover(n, over));
            layers.push(theme::place(button, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Player Name label (`sp_player_name_label`, control 7, `tahoma_16_bold`)
        let label_rect = theme::scale_rect([220.0, 125.0, 520.0, 145.0], size);
        let name_label = text(self.texts.player_name_label.clone())
            .size(16.0 * sy)
            .font(theme::sans(iced_core::font::Weight::Bold))
            .color(Color::BLACK);
        layers.push(theme::place(
            name_label,
            label_rect.x,
            label_rect.y,
            Length::Fixed(label_rect.width),
            Length::Fixed(label_rect.height),
        ));

        // Player Name edit box (`sp_player_name_edit_box`, control 8, `tahoma_14`)
        let edit_rect = theme::scale_rect([220.0, 145.0, 520.0, 171.0], size);
        let edit = theme::bevel_frame(
            container(
                text_input("", &self.player_name)
                    .on_input(Message::PlayerNameChanged)
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .size(14.0 * sy)
                    .padding([1.0 * sy, 2.0 * sx])
                    .width(Length::Fill)
                    .style(|_theme, status| {
                        let (border_color, border_width) = match status {
                            text_input::Status::Focused { .. } => (Color::from_rgb8(0, 0, 255), 1.0),
                            _ => (Color::BLACK, 0.0),
                        };
                        text_input::Style {
                            background: Color::BLACK.into(),
                            border: Border { color: border_color, width: border_width, radius: 0.0.into() },
                            icon: Color::WHITE,
                            placeholder: Color::from_rgb8(160, 160, 160),
                            value: Color::WHITE,
                            selection: Color::from_rgb8(50, 100, 200),
                        }
                    }),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style { background: Some(Color::BLACK.into()), ..Default::default() })
            .into(),
            2.0,
            true,
        );
        layers.push(theme::place(
            edit,
            edit_rect.x,
            edit_rect.y,
            Length::Fixed(edit_rect.width),
            Length::Fixed(edit_rect.height),
        ));

        // Tooltip banner (`single_player_menu_tool_tips`, control 9)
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
#[path = "single_player_tests.rs"]
mod tests;
