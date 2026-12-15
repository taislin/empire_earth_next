//! The Campaign Picker screen (form 8, `play_campaign_form`) in iced: the Caesar battle background, the title,
//! the gold-framed campaign description box, and the six gold campaign/navigation buttons.
//!
//! All button presses send the menus' own screen events (`screens::menus`), and hovering over the three built-in
//! campaign buttons displays that campaign's description in the description box (matching `EE_SCREENS_PC_MOUSE_OVER`).
//! Layout rectangles follow `dbuiback.csv` and `dbuicontrols.csv` fractional offsets.

use ee_iced::{ButtonSkin, Element, PanelSkin, SkinnedButton, SkinnedPanel, UiRenderer};
use iced_core::{Color, Length, Rectangle, Size};
use iced_widget::{container, text, Stack};

use super::theme::{self, DESIGN};
use crate::screens::menus::{
    campaign_description, MenuHost, Menus, EE_SCREENS_PC_BACK, EE_SCREENS_PC_CAMPAIGN_1, EE_SCREENS_PC_CAMPAIGN_2,
    EE_SCREENS_PC_CAMPAIGN_3, EE_SCREENS_PC_CUSTOM, EE_SCREENS_SP_LOAD_GAME,
};

/// One button on `play_campaign_form`: fixture probe key, label string id, screen event, and fractional rect.
struct Button {
    key: &'static str,
    label: u32,
    event: u32,
    rect: [f32; 4],
}

/// The six gold buttons in toolkit control order (`dbuicontrols.csv` indices 3, 4, 5, 7, 8, 9).
const BUTTONS: [Button; 6] = [
    Button {
        key: "campaign_1",
        label: 7177,
        event: EE_SCREENS_PC_CAMPAIGN_1,
        rect: [0.53763443, 0.13298565, 0.92766374, 0.24119948],
    },
    Button {
        key: "campaign_2",
        label: 7178,
        event: EE_SCREENS_PC_CAMPAIGN_2,
        rect: [0.53763443, 0.2672751, 0.92766374, 0.3754889],
    },
    Button {
        key: "campaign_3",
        label: 7179,
        event: EE_SCREENS_PC_CAMPAIGN_3,
        rect: [0.53763443, 0.40156454, 0.92766374, 0.5097784],
    },
    Button {
        key: "custom_campaign",
        label: 7071,
        event: EE_SCREENS_PC_CUSTOM,
        rect: [0.53763443, 0.61408085, 0.92766374, 0.7222946],
    },
    Button {
        key: "load_game",
        label: 7059,
        event: EE_SCREENS_SP_LOAD_GAME,
        rect: [0.53763443, 0.7483703, 0.92766374, 0.8565841],
    },
    Button {
        key: "back",
        label: 7063,
        event: EE_SCREENS_PC_BACK,
        rect: [0.53763443, 0.88265973, 0.92766374, 0.9908735],
    },
];

/// The buttons' controls on form 8, in [`BUTTONS`]' order.
const CONTROLS: [u32; 6] = [3, 4, 5, 7, 8, 9];

/// The screen event of form 8's control `control` (the fixture's `click 8 n`, EE-SIM's), if it has one.
pub(crate) fn control_event(control: u32) -> Option<u32> {
    CONTROLS.iter().position(|&c| c == control).map(|n| BUTTONS[n].event)
}

/// String ids for non-button labels (`pc_play_campaign_label`, `pc_campaign_descrip_label`).
const STR_TITLE: u32 = 7056;
const STR_DESCRIPTION_HEADER: u32 = 7088;

/// Title text colour (`dbuicontrols.csv`: 130, 20, 0).
const TITLE_COLOR: Color = Color::from_rgb8(130, 20, 0);

/// Fractional rectangles from `dbuiback.csv` and `dbuicontrols.csv`.
const RECT_TITLE: [f32; 4] = [0.30498534, 0.02607562, 0.69501466, 0.0821382];
const RECT_DESC_PANEL: [f32; 4] = [0.04398827, 0.60365057, 0.44965786, 0.988266];
const RECT_DESC_HEADER: [f32; 4] = [0.05083089, 0.57366365, 0.44183773, 0.60495436];
const RECT_DESC_BODY: [f32; 4] = [0.051808406, 0.6101695, 0.4408602, 0.9804433];

/// The screen's messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A button's screen event.
    Press(u32),
    /// The pointer came over (true) or left (false) button `n`.
    Hover(usize, bool),
}

/// The screen's texts, in the game's language (read on the UI thread when the screen opens).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    pub title: String,
    pub description_header: String,
    pub labels: Vec<String>,
    /// Descriptions for the three built-in campaigns (`0..3`, shown on hover: `menus::campaign_description`, as the
    /// screen's open loaded them).
    pub descriptions: [String; 3],
}

impl Texts {
    pub fn read(host: &mut impl MenuHost, menus: &Menus) -> Texts {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let title = string(STR_TITLE);
        let description_header = string(STR_DESCRIPTION_HEADER);
        let labels = BUTTONS.iter().map(|b| string(b.label)).collect();
        let descriptions =
            std::array::from_fn(|n| String::from_utf8_lossy(&campaign_description(menus, n)).into_owned());
        Texts { title, description_header, labels, descriptions }
    }
}

/// The screen's pictures (`bkg_caesar_battle` 4 x 3 tiles, `EEGenericBack_gold` panel skin, gold button skin).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
    button: ButtonSkin,
}

impl Assets {
    /// The pictures the overlay uploads before the screen's first frame (the full-screen background: iced_wgpu
    /// would upload it on a worker and draw nothing in its place for a few frames).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        vec![self.background.clone()]
    }

    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets {
            background: theme::synthetic_background(75),
            panel: theme::synthetic_gold_panel_skin(),
            button: theme::synthetic_gold_button_skin(),
        }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_caesar_battle", 4, 3)?;
        let panel = theme::load_gold_panel_skin()?;
        let button = theme::load_gold_button_skin()?;
        Ok(Assets { background, panel, button })
    }
}

/// The Campaign Picker screen state.
pub struct CampaignPicker {
    assets: Assets,
    texts: Texts,
    hovered_campaign: Option<usize>,
}

fn button_rect(b: &Button, size: Size) -> Rectangle {
    theme::scale_frac_rect(b.rect, size)
}

impl CampaignPicker {
    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    pub fn new(assets: Assets, texts: Texts) -> Self {
        CampaignPicker { assets, texts, hovered_campaign: None }
    }

    /// Refreshes texts when the screen (re)opens.
    pub fn set_texts(&mut self, texts: Texts) {
        self.texts = texts;
        self.hovered_campaign = None;
    }

    /// Processes a widget message; returns a screen event (`screens::menus`) when a button is clicked.
    pub fn update(&mut self, message: Message) -> Option<u32> {
        match message {
            Message::Press(event) => Some(event),
            Message::Hover(n, true) => {
                self.hovered_campaign = (n < 3).then_some(n);
                None
            }
            Message::Hover(n, false) => {
                if self.hovered_campaign == Some(n) {
                    self.hovered_campaign = None;
                }
                None
            }
        }
    }

    /// The currently displayed campaign description (empty unless hovering over one of the three campaigns).
    pub fn current_description(&self) -> &str {
        self.hovered_campaign.and_then(|n| self.texts.descriptions.get(n)).map(String::as_str).unwrap_or("")
    }

    /// The screen laid out at `size` (`R`: the game's renderer, or a test's).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let mut layers: Vec<Element<'_, Message, R>> = vec![iced_widget::image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into()];

        // Gold-framed campaign description background (`campaign_description_bg`, opacity 0.5, small corners)
        let panel_rect = theme::scale_frac_rect(RECT_DESC_PANEL, size);
        layers.push(theme::place(
            SkinnedPanel::new(self.assets.panel.clone(), 0.5, false, sx, sy),
            panel_rect.x,
            panel_rect.y,
            Length::Fixed(panel_rect.width),
            Length::Fixed(panel_rect.height),
        ));

        // Title (`pc_play_campaign_label`, `times_new_roman36_bold`)
        let title_rect = theme::scale_frac_rect(RECT_TITLE, size);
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
            title_rect.y - 3.0 * sy,
            Length::Fixed(title_rect.width),
            Length::Fixed(title_rect.height),
        ));

        // Description header (`pc_campaign_descrip_label`, `tahoma_16_bold`)
        let desc_hdr_rect = theme::scale_frac_rect(RECT_DESC_HEADER, size);
        let desc_hdr = text(self.texts.description_header.clone())
            .size(16.0 * sy)
            .font(theme::sans(iced_core::font::Weight::Bold))
            .color(Color::WHITE);
        layers.push(theme::place(
            desc_hdr,
            desc_hdr_rect.x,
            desc_hdr_rect.y - 2.0 * sy,
            Length::Fixed(desc_hdr_rect.width),
            Length::Fixed(desc_hdr_rect.height),
        ));

        // Description body (`pc_campaign_intro_multi_line_text`, `tahoma_14`)
        let body = self.current_description();
        if !body.is_empty() {
            let desc_body_rect = theme::scale_frac_rect(RECT_DESC_BODY, size);
            let desc_body = container(
                text(body.to_owned())
                    .size(14.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(Color::WHITE),
            )
            .padding([4.0 * sy, 6.0 * sx]);
            layers.push(theme::place(
                desc_body,
                desc_body_rect.x,
                desc_body_rect.y,
                Length::Fixed(desc_body_rect.width),
                Length::Fixed(desc_body_rect.height),
            ));
        }

        // Six gold buttons in toolkit control order (`tahoma_22_bold`)
        let mut skin = self.assets.button.clone();
        skin.text_size = 22.0 * sy;
        for (n, b) in BUTTONS.iter().enumerate() {
            let label = self.texts.labels.get(n).cloned().unwrap_or_default();
            let r = button_rect(b, size);
            let mut btn_skin = skin.clone();
            if n == 0 && self.hovered_campaign.is_none() {
                btn_skin.text_color = btn_skin.focus_color;
            }
            let button = SkinnedButton::new(btn_skin, b.key, label)
                .on_press(Message::Press(b.event))
                .on_hover(move |over| Message::Hover(n, over));
            layers.push(theme::place(button, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "campaign_tests.rs"]
mod tests;
