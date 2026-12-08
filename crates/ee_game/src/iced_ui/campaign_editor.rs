//! The Campaign Editor screen (form 24, `campaign_editor_form`, `screens/campaign_editor.rs`) in iced:
//!
//! - Campaign metadata fields: Name, Civilization, Author, Email, Background Image, Password (+ OK/Unlock), and
//!   Description.
//! - Saved Campaigns list with `New`, `Save`, and `Delete`.
//! - Scenario list management: Available Scenarios, Scenarios in Campaign, Assets in Campaign, with `Add >>`,
//!   `<< Remove`, `Move Up`, and `Move Down`.
//! - Footer navigation: `Scenario Editor` and `Main Menu` (Close).
//!
//! Pure safe Rust, generic over [`ee_iced::UiRenderer`], dispatching strictly through
//! `screens::campaign_editor_ffi::dispatch` and safe toolkit control helpers (never `with_world_mut`).

use ee_iced::{ButtonSkin, Element, FlatButton, FlatButtonSkin, ProbeWrap, SkinnedButton, UiRenderer};
use iced_core::{alignment, Background, Border, Color, ContentFit, Length, Rectangle, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, text_input, Space, Stack};

use super::theme;
use crate::screens::campaign_editor::{
    EE_SCREENS_CE_ADD_SCENARIO, EE_SCREENS_CE_DELETE, EE_SCREENS_CE_EDITOR, EE_SCREENS_CE_MAIN_SCREEN,
    EE_SCREENS_CE_MOVE_DOWN, EE_SCREENS_CE_MOVE_UP, EE_SCREENS_CE_NAME_CHANGED, EE_SCREENS_CE_NEW,
    EE_SCREENS_CE_PASSWORD, EE_SCREENS_CE_REMOVE_SCENARIO, EE_SCREENS_CE_SAVE, EE_SCREENS_CE_SELECTED,
};

/// The campaign editor's form id (`dbuiforms.csv`, `campaign_editor_form`).
pub const FORM_CAMPAIGN_EDITOR: u32 = 24;

// Control IDs on `campaign_editor_form` (`screens/campaign_editor.rs`, `dbuicontrols.csv`).
pub const CTL_NAME_EDIT: u32 = 2;
pub const CTL_AUTHOR_EDIT: u32 = 3;
pub const CTL_EMAIL_EDIT: u32 = 7;
pub const CTL_FILE_LIST: u32 = 10;
pub const CTL_DESCRIPTION_EDIT: u32 = 11;
pub const CTL_AVAILABLE_LIST: u32 = 14;
pub const CTL_ASSETS_LIST: u32 = 15;
pub const CTL_PASSWORD_EDIT: u32 = 35;
pub const CTL_SCENARIOS_LIST: u32 = 40;
pub const CTL_BACKGROUND_COMBO: u32 = 44;
pub const CTL_CIVILIZATION_EDIT: u32 = 47;

/// Read-only host interface for reading form 24's current campaign editor state.
pub trait CampaignEditorUiHost {
    fn string(&mut self, id: u32) -> String;
    fn edit_text(&mut self, control: u32) -> String;
    fn list_lines(&mut self, control: u32) -> Vec<String>;
    fn list_selected(&mut self, control: u32) -> Option<usize>;
    fn combo_lines(&mut self, control: u32) -> Vec<String>;
    fn combo_selected(&mut self, control: u32) -> Option<usize>;
    fn is_unlocked(&mut self) -> bool;
}

/// Immutable snapshot of the Campaign Editor form state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub name: String,
    pub civilization: String,
    pub author: String,
    pub email: String,
    pub password: String,
    pub description: String,
    pub unlocked: bool,
    pub backgrounds: Vec<String>,
    pub selected_background: usize,
    pub campaigns: Vec<String>,
    pub selected_campaign: Option<usize>,
    pub available_scenarios: Vec<String>,
    pub selected_available: Option<usize>,
    pub campaign_scenarios: Vec<String>,
    pub selected_scenario: Option<usize>,
    pub assets: Vec<String>,
    pub status_text: String,
}

impl Snapshot {
    /// Reads the live Campaign Editor state from `host`, providing clean fallbacks when lists are empty.
    pub fn read(host: &mut impl CampaignEditorUiHost) -> Self {
        let name = host.edit_text(CTL_NAME_EDIT);
        let civilization = host.edit_text(CTL_CIVILIZATION_EDIT);
        let author = host.edit_text(CTL_AUTHOR_EDIT);
        let email = host.edit_text(CTL_EMAIL_EDIT);
        let password = host.edit_text(CTL_PASSWORD_EDIT);
        let description = host.edit_text(CTL_DESCRIPTION_EDIT);
        let unlocked = host.is_unlocked();

        let mut backgrounds = host.combo_lines(CTL_BACKGROUND_COMBO);
        if backgrounds.is_empty() {
            backgrounds.push("(None)".into());
        }
        let selected_background = host.combo_selected(CTL_BACKGROUND_COMBO).unwrap_or(0).min(backgrounds.len() - 1);

        let campaigns = host.list_lines(CTL_FILE_LIST);
        let selected_campaign = host.list_selected(CTL_FILE_LIST).filter(|&i| i < campaigns.len());

        let available_scenarios = host.list_lines(CTL_AVAILABLE_LIST);
        let selected_available = host.list_selected(CTL_AVAILABLE_LIST).filter(|&i| i < available_scenarios.len());

        let campaign_scenarios = host.list_lines(CTL_SCENARIOS_LIST);
        let selected_scenario = host.list_selected(CTL_SCENARIOS_LIST).filter(|&i| i < campaign_scenarios.len());

        let assets = host.list_lines(CTL_ASSETS_LIST);
        let status_text =
            if unlocked { "Unlocked — Ready to edit".into() } else { "Locked — Enter password to unlock".into() };

        Self {
            name,
            civilization,
            author,
            email,
            password,
            description,
            unlocked,
            backgrounds,
            selected_background,
            campaigns,
            selected_campaign,
            available_scenarios,
            selected_available,
            campaign_scenarios,
            selected_scenario,
            assets,
            status_text,
        }
    }
}

/// GPU/CPU visual assets for [`CampaignEditorScreen`].
#[derive(Clone, Debug)]
pub struct Assets {
    pub background: iced_core::image::Handle,
    pub button: ButtonSkin,
    pub controls: theme::ControlSkins,
}

impl Assets {
    /// Loads the tiled `camped` backdrop (cropped to its 800x600 artwork region, scaled 1.28x to 1024x768 per
    /// `dbuiback.csv`), `eegenericbutton` skin, and `uicontrols` sprites.
    pub fn load() -> Result<Self, String> {
        let mut tiles = Vec::with_capacity(12);
        for row in 1..=3 {
            for col in 1..=4 {
                tiles.push(theme::texture(&format!("camped_{row}_{col}"))?);
            }
        }
        let stitched = ee_iced::Rgba::tiles(&tiles, 4);
        let background = if stitched.width >= 800 && stitched.height >= 600 {
            stitched.cut(0..800, 0..600).handle()
        } else {
            stitched.handle()
        };
        let btn_tex = theme::texture("eegenericbutton")?;
        let mut button = theme::gold_button_skin(&btn_tex);
        button.focus_color = Color::from_rgb8(255, 255, 0);
        let controls = theme::load_control_skins()?;
        Ok(Self { background, button, controls })
    }
}

/// Actions dispatched from [`CampaignEditorScreen::update`] to the UI thread (pure safe Rust, never `with_world_mut`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Write text into an edit box on form 24.
    SetEditText { control: u32, text: String },
    /// Select a line in a list box on form 24.
    SelectListLine { control: u32, line: u32 },
    /// Select a line in a combo box on form 24.
    SelectComboLine { control: u32, line: u32 },
    /// Dispatch a campaign editor screen event through `screens::campaign_editor_ffi::dispatch`.
    Event(u32),
}

/// Messages produced by [`CampaignEditorScreen`] widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    NameChanged(String),
    CivilizationChanged(String),
    AuthorChanged(String),
    EmailChanged(String),
    PasswordChanged(String),
    DescriptionChanged(String),
    CycleBackground(isize),
    SubmitPassword,
    SelectCampaign(usize),
    SelectAvailable(usize),
    SelectCampaignScenario(usize),
    NewCampaign,
    SaveCampaign,
    DeleteCampaign,
    AddScenario,
    RemoveScenario,
    MoveScenarioUp,
    MoveScenarioDown,
    OpenScenarioEditor,
    CloseToMainMenu,
}

/// The iced Campaign Editor screen (form 24).
pub struct CampaignEditorScreen {
    assets: Assets,
    snapshot: Snapshot,
}

impl CampaignEditorScreen {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        Self { assets, snapshot }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Processes a widget message, updating local state and returning UI-thread [`Action`]s.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        match message {
            Message::NameChanged(text) => {
                self.snapshot.name = text.clone();
                vec![Action::SetEditText { control: CTL_NAME_EDIT, text }, Action::Event(EE_SCREENS_CE_NAME_CHANGED)]
            }
            Message::CivilizationChanged(text) => {
                self.snapshot.civilization = text.clone();
                vec![Action::SetEditText { control: CTL_CIVILIZATION_EDIT, text }]
            }
            Message::AuthorChanged(text) => {
                self.snapshot.author = text.clone();
                vec![Action::SetEditText { control: CTL_AUTHOR_EDIT, text }]
            }
            Message::EmailChanged(text) => {
                self.snapshot.email = text.clone();
                vec![Action::SetEditText { control: CTL_EMAIL_EDIT, text }]
            }
            Message::PasswordChanged(text) => {
                self.snapshot.password = text.clone();
                vec![Action::SetEditText { control: CTL_PASSWORD_EDIT, text }]
            }
            Message::DescriptionChanged(text) => {
                self.snapshot.description = text.clone();
                vec![Action::SetEditText { control: CTL_DESCRIPTION_EDIT, text }]
            }
            Message::CycleBackground(delta) => {
                let len = self.snapshot.backgrounds.len();
                if len == 0 {
                    return Vec::new();
                }
                let next = (self.snapshot.selected_background as isize + delta).rem_euclid(len as isize) as usize;
                self.snapshot.selected_background = next;
                vec![Action::SelectComboLine { control: CTL_BACKGROUND_COMBO, line: next as u32 }]
            }
            Message::SubmitPassword => {
                vec![
                    Action::SetEditText { control: CTL_PASSWORD_EDIT, text: self.snapshot.password.clone() },
                    Action::Event(EE_SCREENS_CE_PASSWORD),
                ]
            }
            Message::SelectCampaign(idx) => {
                if idx >= self.snapshot.campaigns.len() {
                    return Vec::new();
                }
                self.snapshot.selected_campaign = Some(idx);
                vec![
                    Action::SelectListLine { control: CTL_FILE_LIST, line: idx as u32 },
                    Action::Event(EE_SCREENS_CE_SELECTED),
                ]
            }
            Message::SelectAvailable(idx) => {
                if idx >= self.snapshot.available_scenarios.len() {
                    return Vec::new();
                }
                self.snapshot.selected_available = Some(idx);
                vec![Action::SelectListLine { control: CTL_AVAILABLE_LIST, line: idx as u32 }]
            }
            Message::SelectCampaignScenario(idx) => {
                if idx >= self.snapshot.campaign_scenarios.len() {
                    return Vec::new();
                }
                self.snapshot.selected_scenario = Some(idx);
                vec![Action::SelectListLine { control: CTL_SCENARIOS_LIST, line: idx as u32 }]
            }
            Message::NewCampaign => vec![Action::Event(EE_SCREENS_CE_NEW)],
            Message::SaveCampaign => vec![Action::Event(EE_SCREENS_CE_SAVE)],
            Message::DeleteCampaign => vec![Action::Event(EE_SCREENS_CE_DELETE)],
            Message::AddScenario => {
                if let Some(idx) = self.snapshot.selected_available {
                    if let Some(name) = self.snapshot.available_scenarios.get(idx).cloned() {
                        if !self.snapshot.campaign_scenarios.contains(&name) {
                            self.snapshot.campaign_scenarios.push(name);
                            self.snapshot.selected_scenario = Some(self.snapshot.campaign_scenarios.len() - 1);
                        }
                    }
                }
                vec![Action::Event(EE_SCREENS_CE_ADD_SCENARIO)]
            }
            Message::RemoveScenario => {
                if let Some(idx) = self.snapshot.selected_scenario {
                    if idx < self.snapshot.campaign_scenarios.len() {
                        self.snapshot.campaign_scenarios.remove(idx);
                        self.snapshot.selected_scenario = if self.snapshot.campaign_scenarios.is_empty() {
                            None
                        } else {
                            Some(idx.min(self.snapshot.campaign_scenarios.len() - 1))
                        };
                    }
                }
                vec![Action::Event(EE_SCREENS_CE_REMOVE_SCENARIO)]
            }
            Message::MoveScenarioUp => {
                if let Some(idx) = self.snapshot.selected_scenario {
                    if idx > 0 && idx < self.snapshot.campaign_scenarios.len() {
                        self.snapshot.campaign_scenarios.swap(idx - 1, idx);
                        self.snapshot.selected_scenario = Some(idx - 1);
                    }
                }
                vec![Action::Event(EE_SCREENS_CE_MOVE_UP)]
            }
            Message::MoveScenarioDown => {
                if let Some(idx) = self.snapshot.selected_scenario {
                    if idx + 1 < self.snapshot.campaign_scenarios.len() {
                        self.snapshot.campaign_scenarios.swap(idx, idx + 1);
                        self.snapshot.selected_scenario = Some(idx + 1);
                    }
                }
                vec![Action::Event(EE_SCREENS_CE_MOVE_DOWN)]
            }
            Message::OpenScenarioEditor => vec![Action::Event(EE_SCREENS_CE_EDITOR)],
            Message::CloseToMainMenu => vec![Action::Event(EE_SCREENS_CE_MAIN_SCREEN)],
        }
    }

    fn flat_skin(&self, sy: f32) -> FlatButtonSkin {
        FlatButtonSkin {
            background: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
            pressed_background: Color::from_rgba(0.0, 0.0, 0.0, 0.7),
            border_color: Color::TRANSPARENT,
            font: theme::sans(iced_core::font::Weight::Normal),
            text_size: (14.0 * sy).clamp(10.0, 24.0),
            text_color: Color::WHITE,
            focus_color: Color::from_rgb8(255, 255, 0),
        }
    }

    /// Builds the iced element tree for form 24 (`campaign_editor_form`), matching `dbuicontrols.csv` geometry.
    pub fn view<'a, R: UiRenderer + 'static>(&'a self, size: Size) -> Element<'a, Message, R> {
        let sx = size.width / theme::DESIGN.width;
        let sy = size.height / theme::DESIGN.height;
        let label_font = theme::sans(iced_core::font::Weight::Bold);
        let body_font = theme::sans(iced_core::font::Weight::Normal);
        let label_size = (15.0 * sy).clamp(10.0, 26.0);
        let body_size = (13.0 * sy).clamp(9.0, 22.0);
        let flat = self.flat_skin(sy);

        let place = |px: [f32; 4], content: Element<'a, Message, R>| -> Element<'a, Message, R> {
            let rect =
                Rectangle { x: px[0] * sx, y: px[1] * sy, width: (px[2] - px[0]) * sx, height: (px[3] - px[1]) * sy };
            place_rect(rect, content)
        };

        let mut layers: Vec<Element<'_, Message, R>> = Vec::with_capacity(32);

        // Full-screen tiled parchment backdrop (`camped_1_1..3_4.png`)
        layers.push(
            image::Image::new(self.assets.background.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill)
                .into(),
        );

        // Static black labels (`dbuicontrols.csv`, `tahoma_16_bold`, RGB 0,0,0)
        for (px, caption, centered) in [
            ([12.0, 10.0, 228.2, 29.0], "Campaign Name", false),
            ([237.2, 10.0, 465.5, 29.0], "Civilization Name", false),
            ([572.6, 10.0, 786.8, 29.0], "Author's Name", false),
            ([797.8, 10.0, 1013.0, 29.0], "Author's E-mail", false),
            ([572.6, 60.1, 786.8, 79.1], "Background Image", false),
            ([797.8, 60.1, 939.9, 79.1], "Password:", false),
            ([12.0, 110.1, 452.4, 134.2], "Campaigns", false),
            ([572.6, 110.1, 1013.0, 134.2], "Campaign Description", false),
            ([12.0, 395.5, 452.4, 419.5], "Available Scenarios", false),
            ([562.5, 395.5, 796.8, 419.5], "Scenarios in Campaign", true),
            ([797.8, 395.5, 1013.0, 419.5], "Custom Assets", true),
        ] {
            let align_x = if centered { alignment::Horizontal::Center } else { alignment::Horizontal::Left };
            layers.push(place(
                px,
                container(text(caption).font(label_font).size(label_size).color(Color::BLACK))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(align_x)
                    .align_y(alignment::Vertical::Center)
                    .into(),
            ));
        }

        // Solid black edit boxes (`alpha = 1.0`, white text)
        layers.push(place(
            [12.0, 30.0, 228.2, 54.1],
            black_input("ce_input_name", &self.snapshot.name, body_size, Message::NameChanged),
        ));
        layers.push(place(
            [237.2, 30.0, 452.4, 54.1],
            black_input("ce_input_civ", &self.snapshot.civilization, body_size, Message::CivilizationChanged),
        ));
        layers.push(place(
            [572.6, 30.0, 786.8, 54.1],
            black_input("ce_input_author", &self.snapshot.author, body_size, Message::AuthorChanged),
        ));
        layers.push(place(
            [797.8, 30.0, 1013.0, 54.1],
            black_input("ce_input_email", &self.snapshot.email, body_size, Message::EmailChanged),
        ));
        layers.push(place(
            [797.8, 80.1, 939.9, 104.1],
            theme::bevel_frame(
                ProbeWrap::new(
                    "ce_input_password",
                    &self.snapshot.password,
                    text_input("", &self.snapshot.password)
                        .on_input(Message::PasswordChanged)
                        .on_submit(Message::SubmitPassword)
                        .font(body_font)
                        .size(body_size)
                        .padding([1.0 * sy, 3.0 * sx])
                        .style(black_input_style_borderless),
                )
                .into(),
                2.0,
                true,
            ),
        ));

        // Campaign Description multi-line black box (leaves 19px scrollbar gutter on right matching toolkit)
        layers.push(place(
            [572.6, 135.2, 994.0, 384.5],
            theme::bevel_frame(
                container(ProbeWrap::new(
                    "ce_input_description",
                    &self.snapshot.description,
                    text_input("", &self.snapshot.description)
                        .on_input(Message::DescriptionChanged)
                        .font(body_font)
                        .size(body_size)
                        .padding([2.0 * sy, 3.0 * sx])
                        .style(black_input_style_borderless),
                ))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::BLACK)),
                    ..container::Style::default()
                })
                .into(),
                2.0,
                true,
            ),
        ));

        // Background Image combo box (`alpha = 0.5`, white text, dropdown arrow from `uicontrols.png`)
        let bg_name =
            self.snapshot.backgrounds.get(self.snapshot.selected_background).map(String::as_str).unwrap_or("<NONE>");
        let arrow = image::Image::new(self.assets.controls.combo.arrow.clone())
            .width(Length::Fixed(18.0 * sx))
            .height(Length::Fixed(18.0 * sy))
            .content_fit(ContentFit::Fill);
        let bg_combo = button(
            row![text(bg_name).font(body_font).size(body_size).color(Color::WHITE).width(Length::Fill), arrow,]
                .align_y(alignment::Vertical::Center)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([1.0 * sy, 2.0 * sx])
        .style(|_, _| button::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.5))),
            text_color: Color::WHITE,
            border: Border::default(),
            ..button::Style::default()
        })
        .on_press(Message::CycleBackground(1));
        layers.push(place([572.6, 81.1, 786.8, 100.1], ProbeWrap::new("ce_bg_next", bg_name, bg_combo).into()));

        // Flat action buttons (`alpha = 0.5`)
        for (px, key, label, msg) in [
            ([12.0, 65.1, 112.1, 104.1], "ce_btn_new", "New", Message::NewCampaign),
            ([182.2, 65.1, 282.3, 104.1], "ce_btn_save", "Save", Message::SaveCampaign),
            ([352.3, 65.1, 452.4, 104.1], "ce_btn_delete", "Delete", Message::DeleteCampaign),
            ([950.9, 65.1, 1013.0, 104.1], "ce_btn_password_ok", "OK", Message::SubmitPassword),
            ([462.5, 420.5, 562.5, 459.6], "ce_btn_add", "Add", Message::AddScenario),
            ([462.5, 470.6, 562.5, 509.7], "ce_btn_remove", "Remove", Message::RemoveScenario),
            ([462.5, 580.8, 562.5, 619.8], "ce_btn_move_up", "Up", Message::MoveScenarioUp),
            ([462.5, 630.8, 562.5, 669.9], "ce_btn_move_down", "Down", Message::MoveScenarioDown),
        ] {
            layers.push(place(
                px,
                theme::bevel_frame(FlatButton::new(flat.clone(), key, label).on_press(msg).into(), 2.0, false),
            ));
        }

        // Translucent list boxes (`alpha = 0.5`)
        layers.push(place(
            [12.0, 135.2, 452.4, 384.5],
            list_box(
                "ce_list_campaigns",
                &self.snapshot.campaigns,
                self.snapshot.selected_campaign,
                body_size,
                Message::SelectCampaign,
            ),
        ));
        layers.push(place(
            [12.0, 420.5, 452.4, 669.9],
            list_box(
                "ce_list_available",
                &self.snapshot.available_scenarios,
                self.snapshot.selected_available,
                body_size,
                Message::SelectAvailable,
            ),
        ));
        layers.push(place(
            [572.6, 420.5, 786.8, 669.9],
            list_box(
                "ce_list_scenarios",
                &self.snapshot.campaign_scenarios,
                self.snapshot.selected_scenario,
                body_size,
                Message::SelectCampaignScenario,
            ),
        ));
        layers.push(place(
            [797.8, 420.5, 1013.0, 669.9],
            readonly_list_box("ce_list_assets", &self.snapshot.assets, body_size),
        ));

        // Bottom two laurel buttons (`eegenericbutton.png`)
        layers.push(place(
            [52.1, 677.9, 452.4, 761.0],
            SkinnedButton::new(self.assets.button.clone(), "ce_btn_editor", "Scenario Editor")
                .on_press(Message::OpenScenarioEditor)
                .into(),
        ));
        layers.push(place(
            [572.6, 677.9, 973.0, 761.0],
            SkinnedButton::new(self.assets.button.clone(), "ce_btn_main_menu", "Back")
                .on_press(Message::CloseToMainMenu)
                .into(),
        ));

        Stack::with_children(layers).width(Length::Fixed(size.width)).height(Length::Fixed(size.height)).into()
    }
}

fn place_rect<'a, M: 'a, R: UiRenderer + 'a>(rect: Rectangle, content: Element<'a, M, R>) -> Element<'a, M, R> {
    column![
        Space::new().height(Length::Fixed(rect.y)),
        row![
            Space::new().width(Length::Fixed(rect.x)),
            container(content).width(Length::Fixed(rect.width)).height(Length::Fixed(rect.height)),
        ],
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn black_input_style_borderless(_theme: &iced_core::Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(Color::BLACK),
        border: Border::default(),
        icon: Color::WHITE,
        placeholder: Color::from_rgb8(140, 140, 140),
        value: Color::WHITE,
        selection: Color::from_rgba(0.25, 0.45, 0.70, 0.8),
    }
}

fn black_input<'a, R: UiRenderer + 'a>(
    probe_key: &'static str,
    value: &'a str,
    text_size: f32,
    on_input: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message, R> {
    let body_font = theme::sans(iced_core::font::Weight::Normal);
    theme::bevel_frame(
        ProbeWrap::new(
            probe_key,
            value,
            text_input("", value)
                .on_input(on_input)
                .font(body_font)
                .size(text_size)
                .padding([1.0, 3.0])
                .style(black_input_style_borderless),
        )
        .into(),
        2.0,
        true,
    )
}

fn list_box<'a, R: UiRenderer + 'a>(
    probe_key: &'static str,
    items: &'a [String],
    selected: Option<usize>,
    text_size: f32,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Element<'a, Message, R> {
    let body_font = theme::sans(iced_core::font::Weight::Normal);
    let mut rows: Vec<Element<'a, Message, R>> = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let is_sel = selected == Some(i);
        let fg = if is_sel { Color::WHITE } else { Color::from_rgb8(230, 230, 230) };
        let bg = if is_sel { Color::from_rgba(0.10, 0.10, 0.10, 0.35) } else { Color::TRANSPARENT };
        let btn = button(text(item.as_str()).font(body_font).size(text_size).color(fg))
            .width(Length::Fill)
            .padding([1.0, 3.0])
            .style(move |_theme, _status| button::Style {
                background: Some(Background::Color(bg)),
                text_color: fg,
                border: Border::default(),
                ..button::Style::default()
            })
            .on_press(on_select(i));
        rows.push(btn.into());
    }
    let probe_label = selected.and_then(|i| items.get(i)).cloned().unwrap_or_else(|| format!("{} items", items.len()));
    let box_el = container(scrollable(column(rows).spacing(1.0).width(Length::Fill)).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([1.0, 2.0])
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.5))),
            ..container::Style::default()
        });
    ProbeWrap::new(probe_key, probe_label, theme::bevel_frame(box_el.into(), 2.0, true)).into()
}

fn readonly_list_box<'a, R: UiRenderer + 'a>(
    probe_key: &'static str,
    items: &'a [String],
    text_size: f32,
) -> Element<'a, Message, R> {
    let body_font = theme::sans(iced_core::font::Weight::Normal);
    let mut rows: Vec<Element<'a, Message, R>> = Vec::with_capacity(items.len());
    for item in items {
        rows.push(
            container(text(item.as_str()).font(body_font).size(text_size).color(Color::WHITE))
                .padding([1.0, 3.0])
                .into(),
        );
    }
    let box_el = container(scrollable(column(rows).spacing(1.0).width(Length::Fill)).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([1.0, 2.0])
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.5))),
            ..container::Style::default()
        });
    ProbeWrap::new(probe_key, format!("{} assets", items.len()), theme::bevel_frame(box_el.into(), 2.0, true)).into()
}

#[cfg(test)]
#[path = "campaign_editor_tests.rs"]
mod tests;
