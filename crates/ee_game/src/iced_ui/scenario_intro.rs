//! The Scenario Intro / Briefing / Objectives / Hints dialog (form 19, `scenario_intro_screen_briefing_screen`) in
//! iced: the cyber-ninja background, upper and lower ornate silver panels (`EEGenericBack`), page title, scrollable
//! briefing/hints/history text, hover help banner, and up to seven action buttons (Map, Briefing, History, Hints,
//! Movie/Audio, Start Game, Back). All button presses dispatch through `screens::scenario_screens`.

use ee_iced::{Element, FlatButton, PanelSkin, SkinnedPanel, UiRenderer};
use iced_core::{alignment, Border, Color, Length, Size};
use iced_widget::{container, scrollable, text, Stack};

use super::theme::{self, DESIGN};
use crate::screens::scenario_screens::{
    ScenarioHost, EE_SCREENS_GAME_SI_FLAGS, EE_SCREENS_GAME_SI_OPEN_MAP, EE_SCREENS_GAME_SI_OPEN_SOUND,
    EE_SCREENS_SI_BACK, EE_SCREENS_SI_BRIEFING, EE_SCREENS_SI_FLAG_IN_GAME, EE_SCREENS_SI_HINTS, EE_SCREENS_SI_HISTORY,
    EE_SCREENS_SI_MAP, EE_SCREENS_SI_MOVIE, EE_SCREENS_SI_START, EE_SCREENS_TEXT_SI_BRIEFING, EE_SCREENS_TEXT_SI_HINTS,
    EE_SCREENS_TEXT_SI_HISTORY, SC_FORM_INTRO,
};

/// Form ID (`dbuiforms.csv`).
pub const FORM_SCENARIO_INTRO: u32 = SC_FORM_INTRO;

/// Active text/map page on form 19.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Briefing,
    History,
    Hints,
    Map,
}

/// String IDs (`dbuicontrols.csv` & `screens::scenario_screens`).
const IDS_MAP: u32 = 7074;
const IDS_BRIEFING: u32 = 7075;
const IDS_HISTORY: u32 = 7076;
const IDS_HINTS: u32 = 7077;
const IDS_MOVIE: u32 = 7078;
const IDS_START: u32 = 7079;
const IDS_BACK: u32 = 7063;
const IDS_NO_DESCRIPTION: u32 = 7124;

/// Panel rectangles (`dbuiback.csv`).
const RECT_UPPER_PANEL: [f32; 4] = [0.0, 0.0, 1.0, 0.79632723];
const RECT_LOWER_PANEL: [f32; 4] = [0.0, 0.79799664, 1.0, 1.0];
const RECT_HELP_PANEL: [f32; 4] = [0.37421778, 0.7462437, 0.62578225, 0.79632723];

/// Content rectangles (`dbuicontrols.csv`).
const RECT_TITLE: [f32; 4] = [0.018773466, 0.011686143, 0.94242805, 0.061769616];
const RECT_TEXT: [f32; 4] = [0.03128911, 0.06677797, 0.9687109, 0.7295492];

/// Button metadata in toolkit control order (controls 0..=6).
struct ButtonDef {
    key: &'static str,
    string_id: u32,
    event: u32,
    rect: [f32; 4],
    page: Option<Page>,
}

const BUTTONS: [ButtonDef; 7] = [
    ButtonDef {
        key: "map",
        string_id: IDS_MAP,
        event: EE_SCREENS_SI_MAP,
        rect: [0.02503129, 0.8297162, 0.12891114, 0.9682805],
        page: Some(Page::Map),
    },
    ButtonDef {
        key: "briefing",
        string_id: IDS_BRIEFING,
        event: EE_SCREENS_SI_BRIEFING,
        rect: [0.15394242, 0.8297162, 0.25782228, 0.9682805],
        page: Some(Page::Briefing),
    },
    ButtonDef {
        key: "history",
        string_id: IDS_HISTORY,
        event: EE_SCREENS_SI_HISTORY,
        rect: [0.28285357, 0.8297162, 0.3867334, 0.9682805],
        page: Some(Page::History),
    },
    ButtonDef {
        key: "hints",
        string_id: IDS_HINTS,
        event: EE_SCREENS_SI_HINTS,
        rect: [0.4117647, 0.8297162, 0.51564455, 0.9682805],
        page: Some(Page::Hints),
    },
    ButtonDef {
        key: "movie",
        string_id: IDS_MOVIE,
        event: EE_SCREENS_SI_MOVIE,
        rect: [0.5406758, 0.8297162, 0.6445557, 0.9682805],
        page: None,
    },
    ButtonDef {
        key: "start",
        string_id: IDS_START,
        event: EE_SCREENS_SI_START,
        rect: [0.7434293, 0.8297162, 0.8473091, 0.9682805],
        page: None,
    },
    ButtonDef {
        key: "back",
        string_id: IDS_BACK,
        event: EE_SCREENS_SI_BACK,
        rect: [0.87234044, 0.8297162, 0.97622025, 0.9682805],
        page: None,
    },
];

/// Messages produced by the Scenario Intro dialog widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Bottom bar button index (0..7) pressed.
    Press(usize),
    /// Pointer hovered (`true`) or left (`false`) button index (0..7).
    Hover(usize, bool),
}

/// Snapshot of localized labels, scenario texts, and button visibility (read on the UI thread).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub button_labels: Vec<String>,
    pub no_description: String,
    pub briefing: String,
    pub history: String,
    pub hints: String,
    pub has_map: bool,
    pub has_sound: bool,
    pub in_game: bool,
}

impl Snapshot {
    pub fn read(host: &mut impl ScenarioHost) -> Snapshot {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let button_labels = BUTTONS.iter().map(|b| string(b.string_id)).collect();
        let no_description = string(IDS_NO_DESCRIPTION);

        let briefing =
            String::from_utf8_lossy(&host.text(FORM_SCENARIO_INTRO, EE_SCREENS_TEXT_SI_BRIEFING, 0)).into_owned();
        let history =
            String::from_utf8_lossy(&host.text(FORM_SCENARIO_INTRO, EE_SCREENS_TEXT_SI_HISTORY, 0)).into_owned();
        let hints = String::from_utf8_lossy(&host.text(FORM_SCENARIO_INTRO, EE_SCREENS_TEXT_SI_HINTS, 0)).into_owned();

        let has_map = host.call(FORM_SCENARIO_INTRO, EE_SCREENS_GAME_SI_OPEN_MAP, 0, 0, 0, 0) != 0;
        let has_sound = host.call(FORM_SCENARIO_INTRO, EE_SCREENS_GAME_SI_OPEN_SOUND, 0, 0, 0, 0) != 0;
        let flags = host.call(FORM_SCENARIO_INTRO, EE_SCREENS_GAME_SI_FLAGS, 0, 0, 0, 0);
        let in_game = (flags & EE_SCREENS_SI_FLAG_IN_GAME) != 0;

        Snapshot { button_labels, no_description, briefing, history, hints, has_map, has_sound, in_game }
    }
}

/// Graphics assets (`bkg_cyber_ninja` 4 x 3 tiles and `EEGenericBack` panel skin).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { background: theme::synthetic_background(80), panel: theme::synthetic_panel_skin() }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_cyber_ninja", 4, 3)?;
        let panel = theme::load_panel_skin()?;
        Ok(Assets { background, panel })
    }
}

/// Scenario Intro / Briefing dialog state on the graphics thread.
pub struct ScenarioIntroDialog {
    assets: Assets,
    snapshot: Snapshot,
    page: Page,
    hovered: Option<usize>,
}

#[cfg(test)]
pub(crate) fn button_rect(index: usize, size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(BUTTONS[index].rect, size)
}

impl ScenarioIntroDialog {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        ScenarioIntroDialog { assets, snapshot, page: Page::Briefing, hovered: None }
    }

    /// Replaces the snapshot when form 19 (re)opens.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
        self.page = Page::Briefing;
        self.hovered = None;
    }

    pub fn page(&self) -> Page {
        self.page
    }

    fn is_button_visible(&self, index: usize) -> bool {
        match index {
            0 => self.snapshot.has_map,
            4 => self.snapshot.has_sound,
            5 => !self.snapshot.in_game,
            _ => true,
        }
    }

    /// Active page title (or empty on Map view, matching `screens::scenario_screens::dispatch`).
    pub fn active_title(&self) -> &str {
        match self.page {
            Page::Briefing => self.snapshot.button_labels.get(1).map_or("", String::as_str),
            Page::History => self.snapshot.button_labels.get(2).map_or("", String::as_str),
            Page::Hints => self.snapshot.button_labels.get(3).map_or("", String::as_str),
            Page::Map => "",
        }
    }

    /// Active page body text (falls back to `no_description` when a text page is empty).
    pub fn active_body(&self) -> &str {
        let raw = match self.page {
            Page::Briefing => self.snapshot.briefing.as_str(),
            Page::History => self.snapshot.history.as_str(),
            Page::Hints => self.snapshot.hints.as_str(),
            Page::Map => return "",
        };
        if raw.is_empty() {
            self.snapshot.no_description.as_str()
        } else {
            raw
        }
    }

    /// Processes a widget message; returns `Some(event)` when a button is pressed.
    pub fn update(&mut self, message: Message) -> Option<u32> {
        match message {
            Message::Press(index) => {
                let def = BUTTONS.get(index)?;
                if !self.is_button_visible(index) {
                    return None;
                }
                if let Some(p) = def.page {
                    self.page = p;
                } else if index == 4 {
                    // Movie / briefing audio returns to briefing page after triggering.
                    self.page = Page::Briefing;
                }
                Some(def.event)
            }
            Message::Hover(index, true) => {
                self.hovered = Some(index);
                None
            }
            Message::Hover(index, false) => {
                if self.hovered == Some(index) {
                    self.hovered = None;
                }
                None
            }
        }
    }

    /// Lays out form 19 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let mut layers: Vec<Element<'_, Message, R>> = vec![iced_widget::image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into()];

        // Upper panel (`si_screen_upper_background`, opacity 0.5) — shown on text pages
        if self.page != Page::Map {
            let ur = theme::scale_frac_rect(RECT_UPPER_PANEL, size);
            layers.push(theme::place(
                SkinnedPanel::new(self.assets.panel.clone(), 0.5, true, sx, sy),
                ur.x,
                ur.y,
                Length::Fixed(ur.width),
                Length::Fixed(ur.height),
            ));
        }

        // Lower button bar panel (`si_screen_lower_background`, opacity 0.6)
        let lr = theme::scale_frac_rect(RECT_LOWER_PANEL, size);
        layers.push(theme::place(
            SkinnedPanel::new(self.assets.panel.clone(), 0.6, true, sx, sy),
            lr.x,
            lr.y,
            Length::Fixed(lr.width),
            Length::Fixed(lr.height),
        ));

        // Active page title (`si_title`, control 8)
        let title_str = self.active_title();
        if !title_str.is_empty() {
            let tr = theme::scale_frac_rect(RECT_TITLE, size);
            let title = container(
                text(title_str.to_owned())
                    .size(22.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Bold))
                    .color(theme::BUTTON_FOCUS_COLOR),
            )
            .align_x(alignment::Horizontal::Left)
            .center_y(Length::Fill);
            layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));
        }

        // Scrollable briefing / history / hints body (`si_text_label`, control 7)
        let body_str = self.active_body();
        if !body_str.is_empty() {
            let br = theme::scale_frac_rect(RECT_TEXT, size);
            let body = container(
                scrollable(
                    text(body_str.to_owned())
                        .size(15.0 * sy)
                        .font(theme::sans(iced_core::font::Weight::Normal))
                        .color(Color::WHITE),
                )
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([8.0 * sy, 10.0 * sx])
            .style(|_| container::Style {
                background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.35).into()),
                border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                ..Default::default()
            });
            layers.push(theme::place(body, br.x, br.y, Length::Fixed(br.width), Length::Fixed(br.height)));
        }

        // Hover help box (`si_screen_help_text_border` + `si_help_text`, control 9)
        if let Some(label) = self.hovered.and_then(|i| self.snapshot.button_labels.get(i)).filter(|s| !s.is_empty()) {
            let hr = theme::scale_frac_rect(RECT_HELP_PANEL, size);
            layers.push(theme::place(
                SkinnedPanel::new(self.assets.panel.clone(), 0.6, true, sx, sy),
                hr.x,
                hr.y,
                Length::Fixed(hr.width),
                Length::Fixed(hr.height),
            ));
            let help = container(
                text(label.clone())
                    .size(14.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Bold))
                    .color(theme::BUTTON_FOCUS_COLOR),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill);
            layers.push(theme::place(help, hr.x, hr.y, Length::Fixed(hr.width), Length::Fixed(hr.height)));
        }

        // Bottom bar buttons in toolkit control order (controls 0..=6)
        for (idx, def) in BUTTONS.iter().enumerate() {
            if !self.is_button_visible(idx) {
                continue;
            }
            let is_active = def.page == Some(self.page);
            let mut skin = theme::flat_button_skin(if is_active { 0.8 } else { 0.55 }, 14.0 * sy);
            skin.font = theme::sans(iced_core::font::Weight::Bold);
            if is_active {
                skin.text_color = theme::BUTTON_FOCUS_COLOR;
                skin.border_color = theme::BUTTON_FOCUS_COLOR;
            }
            let label = self.snapshot.button_labels.get(idx).cloned().unwrap_or_default();
            let r = theme::scale_frac_rect(def.rect, size);
            let btn = FlatButton::new(skin, def.key, label)
                .on_press(Message::Press(idx))
                .on_hover(move |over| Message::Hover(idx, over));
            layers.push(theme::place(btn, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "scenario_intro_tests.rs"]
mod tests;
