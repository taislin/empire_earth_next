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

use ee_iced::{Element, FlatButton, FlatButtonSkin, PanelSkin, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::{alignment, Background, Border, Color, Length, Size};
use iced_widget::{button, column, container, row, scrollable, text, text_input, Space, Stack};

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
    pub panel: PanelSkin,
}

impl Assets {
    /// Loads the shared silver panel skin from `Data/Textures/EEGenericBack.png`.
    pub fn load() -> Result<Self, String> {
        Ok(Self { panel: theme::load_panel_skin()? })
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

    fn flat_skin(&self, active: bool) -> FlatButtonSkin {
        let mut s = theme::flat_button_skin(if active { 0.85 } else { 0.55 }, 13.0);
        if active {
            s.background = Color::from_rgba(0.18, 0.34, 0.54, 0.92);
            s.border_color = theme::BUTTON_FOCUS_COLOR;
            s.text_color = Color::from_rgb8(255, 240, 180);
        }
        s
    }

    /// Builds the iced element tree for form 24 (`campaign_editor_form`).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sx = size.width / theme::DESIGN.width;
        let sy = size.height / theme::DESIGN.height;
        let title_font = theme::sans(iced_core::font::Weight::Bold);
        let body_font = theme::sans(iced_core::font::Weight::Normal);

        // Header
        let header = row![
            text("Campaign Editor").font(title_font).size(20.0).color(theme::BUTTON_FOCUS_COLOR),
            Space::new().width(Length::Fill),
            text(&self.snapshot.status_text).font(body_font).size(13.0).color(Color::from_rgb8(210, 220, 225)),
        ]
        .align_y(alignment::Vertical::Center);

        // Top metadata left column: Name, Civ, Campaign actions, Saved Campaigns list
        let name_civ_row = row![
            labeled_input("Campaign Name", "ce_input_name", &self.snapshot.name, Message::NameChanged),
            labeled_input("Civilization", "ce_input_civ", &self.snapshot.civilization, Message::CivilizationChanged,),
        ]
        .spacing(8.0);

        let file_actions = row![
            flat_btn::<R>(
                self.flat_skin(false),
                "ce_btn_new",
                "New",
                Message::NewCampaign,
                Length::Fill,
                Length::Fixed(28.0)
            ),
            flat_btn::<R>(
                self.flat_skin(true),
                "ce_btn_save",
                "Save",
                Message::SaveCampaign,
                Length::Fill,
                Length::Fixed(28.0)
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "ce_btn_delete",
                "Delete",
                Message::DeleteCampaign,
                Length::Fill,
                Length::Fixed(28.0),
            ),
        ]
        .spacing(6.0);

        let campaigns_box = list_panel(
            "Saved Campaigns",
            "ce_list_campaigns",
            &self.snapshot.campaigns,
            self.snapshot.selected_campaign,
            Message::SelectCampaign,
        );

        let top_left = column![name_civ_row, file_actions, campaigns_box]
            .spacing(8.0)
            .width(Length::FillPortion(5))
            .height(Length::Fill);

        // Top metadata right column: Author, Email, Background, Password, Description
        let author_email_row = row![
            labeled_input("Author", "ce_input_author", &self.snapshot.author, Message::AuthorChanged),
            labeled_input("Email", "ce_input_email", &self.snapshot.email, Message::EmailChanged),
        ]
        .spacing(8.0);

        let bg_name =
            self.snapshot.backgrounds.get(self.snapshot.selected_background).map(String::as_str).unwrap_or("(None)");
        let bg_picker = column![
            text("Background Image").font(title_font).size(12.0).color(theme::BUTTON_FOCUS_COLOR),
            row![
                flat_btn::<R>(
                    self.flat_skin(false),
                    "ce_bg_prev",
                    "<",
                    Message::CycleBackground(-1),
                    Length::Fixed(28.0),
                    Length::Fixed(28.0),
                ),
                container(text(bg_name).font(body_font).size(13.0).color(Color::WHITE))
                    .width(Length::Fill)
                    .height(Length::Fixed(28.0))
                    .padding([4.0, 8.0])
                    .align_y(alignment::Vertical::Center)
                    .style(|_| box_style()),
                flat_btn::<R>(
                    self.flat_skin(false),
                    "ce_bg_next",
                    ">",
                    Message::CycleBackground(1),
                    Length::Fixed(28.0),
                    Length::Fixed(28.0),
                ),
            ]
            .spacing(4.0),
        ]
        .spacing(3.0)
        .width(Length::Fill);

        let password_row = column![
            text("Password").font(title_font).size(12.0).color(theme::BUTTON_FOCUS_COLOR),
            row![
                ProbeWrap::new(
                    "ce_input_password",
                    &self.snapshot.password,
                    text_input("Password...", &self.snapshot.password)
                        .on_input(Message::PasswordChanged)
                        .on_submit(Message::SubmitPassword)
                        .size(13.0)
                        .padding([4.0, 6.0]),
                ),
                flat_btn::<R>(
                    self.flat_skin(false),
                    "ce_btn_password_ok",
                    "OK",
                    Message::SubmitPassword,
                    Length::Fixed(48.0),
                    Length::Fixed(28.0),
                ),
            ]
            .spacing(4.0),
        ]
        .spacing(3.0)
        .width(Length::Fill);

        let bg_pass_row = row![bg_picker, password_row].spacing(8.0);

        let desc_box = column![
            text("Campaign Description").font(title_font).size(12.0).color(theme::BUTTON_FOCUS_COLOR),
            ProbeWrap::new(
                "ce_input_description",
                &self.snapshot.description,
                text_input("Describe this campaign...", &self.snapshot.description)
                    .on_input(Message::DescriptionChanged)
                    .size(13.0)
                    .padding([6.0, 8.0]),
            ),
        ]
        .spacing(4.0)
        .width(Length::Fill);

        let top_right = column![author_email_row, bg_pass_row, desc_box]
            .spacing(8.0)
            .width(Length::FillPortion(5))
            .height(Length::Fill);

        let top_half = row![top_left, top_right].spacing(12.0).height(Length::FillPortion(5));

        // Bottom half: Available Scenarios | Transfer/Reorder Buttons | Scenarios in Campaign | Assets
        let avail_box = list_panel(
            "Available Scenarios",
            "ce_list_available",
            &self.snapshot.available_scenarios,
            self.snapshot.selected_available,
            Message::SelectAvailable,
        );

        let transfer_col = column![
            Space::new().height(Length::Fixed(20.0)),
            flat_btn::<R>(
                self.flat_skin(false),
                "ce_btn_add",
                "Add >>",
                Message::AddScenario,
                Length::Fixed(96.0),
                Length::Fixed(30.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "ce_btn_remove",
                "<< Remove",
                Message::RemoveScenario,
                Length::Fixed(96.0),
                Length::Fixed(30.0),
            ),
            Space::new().height(Length::Fixed(16.0)),
            flat_btn::<R>(
                self.flat_skin(false),
                "ce_btn_move_up",
                "Move Up",
                Message::MoveScenarioUp,
                Length::Fixed(96.0),
                Length::Fixed(30.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "ce_btn_move_down",
                "Move Down",
                Message::MoveScenarioDown,
                Length::Fixed(96.0),
                Length::Fixed(30.0),
            ),
        ]
        .spacing(6.0)
        .align_x(alignment::Horizontal::Center);

        let in_camp_box = list_panel(
            "Scenarios in Campaign",
            "ce_list_scenarios",
            &self.snapshot.campaign_scenarios,
            self.snapshot.selected_scenario,
            Message::SelectCampaignScenario,
        );

        let assets_box = readonly_list_panel("Assets in Campaign", "ce_list_assets", &self.snapshot.assets);

        let bottom_half = row![
            container(avail_box).width(Length::FillPortion(4)).height(Length::Fill),
            transfer_col,
            container(in_camp_box).width(Length::FillPortion(3)).height(Length::Fill),
            container(assets_box).width(Length::FillPortion(3)).height(Length::Fill),
        ]
        .spacing(10.0)
        .height(Length::FillPortion(5));

        // Footer navigation
        let footer = row![
            flat_btn::<R>(
                self.flat_skin(false),
                "ce_btn_editor",
                "Scenario Editor",
                Message::OpenScenarioEditor,
                Length::Fixed(150.0),
                Length::Fixed(32.0),
            ),
            Space::new().width(Length::Fill),
            flat_btn::<R>(
                self.flat_skin(true),
                "ce_btn_main_menu",
                "Main Menu",
                Message::CloseToMainMenu,
                Length::Fixed(150.0),
                Length::Fixed(32.0),
            ),
        ]
        .align_y(alignment::Vertical::Center);

        let content = container(
            column![header, top_half, bottom_half, footer].spacing(10.0).width(Length::Fill).height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(16.0);

        Stack::new()
            .push(SkinnedPanel::new(self.assets.panel.clone(), 0.90, false, sx, sy))
            .push(content)
            .width(Length::Fixed(size.width))
            .height(Length::Fixed(size.height))
            .into()
    }
}

fn flat_btn<'a, R: UiRenderer + 'a>(
    skin: FlatButtonSkin,
    key: &'static str,
    label: &'static str,
    msg: Message,
    width: Length,
    height: Length,
) -> Element<'a, Message, R> {
    container(FlatButton::new(skin, key, label).on_press(msg)).width(width).height(height).into()
}

fn box_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.05, 0.06, 0.08, 0.88))),
        border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
        ..container::Style::default()
    }
}

fn labeled_input<'a, R: UiRenderer + 'a>(
    label: &'static str,
    probe_key: &'static str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message, R> {
    let title_font = theme::sans(iced_core::font::Weight::Bold);
    column![
        text(label).font(title_font).size(12.0).color(theme::BUTTON_FOCUS_COLOR),
        ProbeWrap::new(probe_key, value, text_input("", value).on_input(on_input).size(13.0).padding([4.0, 6.0])),
    ]
    .spacing(3.0)
    .width(Length::Fill)
    .into()
}

fn list_panel<'a, R: UiRenderer + 'a>(
    title: &'static str,
    probe_key: &'static str,
    items: &'a [String],
    selected: Option<usize>,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Element<'a, Message, R> {
    let title_font = theme::sans(iced_core::font::Weight::Bold);
    let body_font = theme::sans(iced_core::font::Weight::Normal);
    let mut rows: Vec<Element<'a, Message, R>> = Vec::with_capacity(items.len().max(1));
    if items.is_empty() {
        rows.push(
            container(text("(none)").font(body_font).size(13.0).color(Color::from_rgb8(170, 175, 180)))
                .padding([4.0, 8.0])
                .into(),
        );
    } else {
        for (i, item) in items.iter().enumerate() {
            let is_sel = selected == Some(i);
            let bg = if is_sel {
                Color::from_rgba(0.18, 0.34, 0.54, 0.95)
            } else if i % 2 == 1 {
                Color::from_rgba(0.11, 0.13, 0.17, 0.85)
            } else {
                Color::from_rgba(0.08, 0.10, 0.13, 0.85)
            };
            let fg = if is_sel { Color::from_rgb8(255, 240, 180) } else { Color::WHITE };
            let btn = button(text(item.as_str()).font(body_font).size(13.0).color(fg))
                .width(Length::Fill)
                .padding([3.0, 6.0])
                .style(move |_theme, _status| button::Style {
                    background: Some(Background::Color(bg)),
                    text_color: fg,
                    border: Border::default(),
                    ..button::Style::default()
                })
                .on_press(on_select(i));
            rows.push(btn.into());
        }
    }
    let probe_label = selected.and_then(|i| items.get(i)).cloned().unwrap_or_else(|| format!("{} items", items.len()));
    let box_el = container(scrollable(column(rows).spacing(1.0).width(Length::Fill)).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(4.0)
        .style(|_| box_style());
    column![
        text(title).font(title_font).size(12.0).color(theme::BUTTON_FOCUS_COLOR),
        ProbeWrap::new(probe_key, probe_label, box_el),
    ]
    .spacing(3.0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn readonly_list_panel<'a, R: UiRenderer + 'a>(
    title: &'static str,
    probe_key: &'static str,
    items: &'a [String],
) -> Element<'a, Message, R> {
    let title_font = theme::sans(iced_core::font::Weight::Bold);
    let body_font = theme::sans(iced_core::font::Weight::Normal);
    let mut rows: Vec<Element<'a, Message, R>> = Vec::with_capacity(items.len().max(1));
    if items.is_empty() {
        rows.push(
            container(text("(none)").font(body_font).size(13.0).color(Color::from_rgb8(170, 175, 180)))
                .padding([4.0, 8.0])
                .into(),
        );
    } else {
        for item in items {
            rows.push(
                container(text(item.as_str()).font(body_font).size(13.0).color(Color::from_rgb8(215, 220, 225)))
                    .padding([3.0, 6.0])
                    .into(),
            );
        }
    }
    let box_el = container(scrollable(column(rows).spacing(1.0).width(Length::Fill)).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(4.0)
        .style(|_| box_style());
    column![
        text(title).font(title_font).size(12.0).color(theme::BUTTON_FOCUS_COLOR),
        ProbeWrap::new(probe_key, format!("{} assets", items.len()), box_el),
    ]
    .spacing(3.0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
#[path = "campaign_editor_tests.rs"]
mod tests;
