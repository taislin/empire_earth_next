//! The Campaign Editor screen (form 24, `campaign_editor_form`, `screens/campaign_editor.rs`) in iced:
//!
//! - Campaign metadata fields: Name, Civilization, Author, Email, Background Image, Password (+ OK/Unlock), and
//!   Description.
//! - Saved Campaigns list with `New`, `Save`, and `Delete`.
//! - Scenario list management: Available Scenarios, Scenarios in Campaign, Assets in Campaign, with `Add >>`,
//!   `<< Remove`, `Move Up`, and `Move Down`.
//! - Footer navigation: `Scenario Editor` and `Main Menu` (Close).
//!
//! The UI thread applies edits to the navigation model and dispatches events through the campaign editor host.

use ee_base::plat_ui::rect::{UiPoint, UiRect};
use ee_base::plat_ui::text_box::{self, BarInput, TextBoxGeometry};
use ee_iced::{ButtonSkin, Element, FlatButton, FlatButtonSkin, ProbeWrap, SkinnedButton, SkinnedCombo, UiRenderer};
use iced_core::{Background, Border, Color, ContentFit, Length, Rectangle, Size};
use iced_widget::{button, column, container, image, row, scrollable, text_input, Space, Stack};

use super::editor_subscreens::scroll::{self as edit_scroll, BarArt, EditScroll, ListScrollCall};
use super::theme;
use super::toolkit_text::{self, Align, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use crate::screens::campaign_editor::{
    AUTHOR_LABEL, BACKGROUND_LABEL, CIVILIZATION_LABEL, DESCRIPTION_LABEL, EE_SCREENS_CE_ADD_SCENARIO,
    EE_SCREENS_CE_DELETE, EE_SCREENS_CE_EDITOR, EE_SCREENS_CE_MAIN_SCREEN, EE_SCREENS_CE_MOVE_DOWN,
    EE_SCREENS_CE_MOVE_UP, EE_SCREENS_CE_NAME_CHANGED, EE_SCREENS_CE_NEW, EE_SCREENS_CE_PASSWORD,
    EE_SCREENS_CE_REMOVE_SCENARIO, EE_SCREENS_CE_SAVE, EMAIL_LABEL,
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

/// The screen event of the editor form's button `control` (its form index: the fixture's `click`, EE-SIM's), as the
/// button's trigger fired it (`dbuicontrolevents` 190..202).
pub(crate) fn control_event(control: u32) -> Option<u32> {
    match control {
        4 => Some(EE_SCREENS_CE_SAVE),
        5 => Some(EE_SCREENS_CE_DELETE),
        16 => Some(EE_SCREENS_CE_ADD_SCENARIO),
        17 => Some(EE_SCREENS_CE_REMOVE_SCENARIO),
        18 => Some(EE_SCREENS_CE_MOVE_UP),
        19 => Some(EE_SCREENS_CE_MOVE_DOWN),
        20 => Some(EE_SCREENS_CE_EDITOR),
        21 => Some(EE_SCREENS_CE_MAIN_SCREEN),
        37 => Some(EE_SCREENS_CE_NEW),
        39 => Some(EE_SCREENS_CE_PASSWORD),
        _ => None,
    }
}

// String table IDs (`dbuicontrols.csv`, `campaign_editor_form`).
const IDS_CAMPAIGN_NAME: u32 = 7084;
const IDS_CIV_NAME: u32 = 7064;
const IDS_AUTHOR_NAME: u32 = 7086;
const IDS_AUTHOR_EMAIL: u32 = 7087;
const IDS_BACKGROUND_IMAGE: u32 = 7169;
const IDS_PASSWORD: u32 = 30205;
const IDS_CAMPAIGNS: u32 = 7042;
const IDS_CAMPAIGN_DESCRIPTION: u32 = 7088;
const IDS_AVAILABLE_SCENARIOS: u32 = 7089;
const IDS_SCENARIOS_IN_CAMPAIGN: u32 = 7090;
const IDS_CUSTOM_ASSETS: u32 = 7128;

const IDS_NEW: u32 = 7033;
const IDS_SAVE: u32 = 7001;
const IDS_DELETE: u32 = 7003;
const IDS_OK: u32 = 7021;
const IDS_ADD: u32 = 7035;
const IDS_REMOVE: u32 = 7036;
const IDS_MOVE_UP: u32 = 7091;
const IDS_MOVE_DOWN: u32 = 7092;

const IDS_BACK: u32 = 7063;
const IDS_SCENARIO_EDITOR: u32 = 30202;
/// `IDS_SE_MAP_NONE` (`<NONE>`), the background combo box's first line (`ControlOp::FillBackgrounds`).
const IDS_NONE: u32 = 20009;

const LABEL_IDS: [u32; 11] = [
    IDS_CAMPAIGN_NAME,
    IDS_CIV_NAME,
    IDS_AUTHOR_NAME,
    IDS_AUTHOR_EMAIL,
    IDS_BACKGROUND_IMAGE,
    IDS_PASSWORD,
    IDS_CAMPAIGNS,
    IDS_CAMPAIGN_DESCRIPTION,
    IDS_AVAILABLE_SCENARIOS,
    IDS_SCENARIOS_IN_CAMPAIGN,
    IDS_CUSTOM_ASSETS,
];

const ACTION_IDS: [u32; 8] = [IDS_NEW, IDS_SAVE, IDS_DELETE, IDS_OK, IDS_ADD, IDS_REMOVE, IDS_MOVE_UP, IDS_MOVE_DOWN];

/// Read-only host interface for reading form 24's current campaign editor state.
pub trait CampaignEditorUiHost {
    fn string(&mut self, id: u32) -> String;
    fn edit_text(&mut self, control: u32) -> String;
    fn list_lines(&mut self, control: u32) -> Vec<String>;
    fn list_selected(&mut self, control: u32) -> Option<usize>;
    fn combo_lines(&mut self, control: u32) -> Vec<String>;
    fn combo_selected(&mut self, control: u32) -> Option<usize>;
    fn is_unlocked(&mut self) -> bool;
    /// Text of a read-only label on the locked campaign page.
    fn label(&mut self, _control: u32) -> String {
        String::new()
    }
    /// The description box's lines and scroll bar as given (a test's), else none.
    fn description_scroll(&mut self) -> Option<EditScroll> {
        None
    }
    /// The description box's bar value (its first line shown) when the screen lays the box out from its text, as the
    /// toolkit's box did (the model-backed screen's); none for a host without the box.
    fn description_top(&mut self) -> Option<u32> {
        None
    }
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
    /// The description box's lines and scroll bar as the toolkit's box held them (laid out by the screen from the
    /// text and [`Snapshot::description_top`], or given).
    pub description_scroll: Option<EditScroll>,
    /// The description box's bar value, when the screen lays the box out.
    pub description_top: Option<u32>,
    pub unlocked: bool,
    pub background_label: String,
    pub backgrounds: Vec<String>,
    pub selected_background: usize,
    pub campaigns: Vec<String>,
    pub selected_campaign: Option<usize>,
    pub available_scenarios: Vec<String>,
    pub selected_available: Option<usize>,
    pub campaign_scenarios: Vec<String>,
    pub selected_scenario: Option<usize>,
    pub assets: Vec<String>,
    pub none_label: String,
    pub labels: [String; 11],
    pub action_labels: [String; 8],
    pub scenario_editor_label: String,
    pub back_label: String,
}

fn tr(host: &mut impl CampaignEditorUiHost, id: u32) -> String {
    let s = host.string(id);
    if s.is_empty() {
        #[cfg(test)]
        panic!("missing string table entry for IDS {id}");
        #[cfg(not(test))]
        format!("<missing:{id}>")
    } else {
        s
    }
}

impl Snapshot {
    /// Reads the live Campaign Editor state from `host`, providing clean fallbacks when lists are empty.
    pub fn read(host: &mut impl CampaignEditorUiHost) -> Self {
        let name = host.edit_text(CTL_NAME_EDIT);
        let unlocked = host.is_unlocked();
        let password = host.edit_text(CTL_PASSWORD_EDIT);
        // RefreshForm sets the labels separately. For example, the background label is empty
        // if no file matches, and a label is not subject to the edit box's character limit.
        let mut field = |edit, label| if unlocked { host.edit_text(edit) } else { host.label(label) };
        let civilization = field(CTL_CIVILIZATION_EDIT, CIVILIZATION_LABEL);
        let author = field(CTL_AUTHOR_EDIT, AUTHOR_LABEL);
        let email = field(CTL_EMAIL_EDIT, EMAIL_LABEL);
        let description = field(CTL_DESCRIPTION_EDIT, DESCRIPTION_LABEL);
        let background_label = if unlocked { String::new() } else { host.label(BACKGROUND_LABEL) };
        let description_scroll = unlocked.then(|| host.description_scroll()).flatten();
        let description_top = unlocked.then(|| host.description_top()).flatten();

        let none_label = tr(host, IDS_NONE);
        let mut backgrounds = host.combo_lines(CTL_BACKGROUND_COMBO);
        if backgrounds.is_empty() {
            backgrounds.push(none_label.clone());
        }
        let selected_background = host.combo_selected(CTL_BACKGROUND_COMBO).unwrap_or(0).min(backgrounds.len() - 1);

        let campaigns = host.list_lines(CTL_FILE_LIST);
        let selected_campaign = host.list_selected(CTL_FILE_LIST).filter(|&i| i < campaigns.len());

        let available_scenarios = host.list_lines(CTL_AVAILABLE_LIST);
        let selected_available = host.list_selected(CTL_AVAILABLE_LIST).filter(|&i| i < available_scenarios.len());

        let campaign_scenarios = host.list_lines(CTL_SCENARIOS_LIST);
        let selected_scenario = host.list_selected(CTL_SCENARIOS_LIST).filter(|&i| i < campaign_scenarios.len());

        let assets = host.list_lines(CTL_ASSETS_LIST);
        let labels = LABEL_IDS.map(|id| tr(host, id));
        let action_labels = ACTION_IDS.map(|id| tr(host, id));
        let scenario_editor_label = tr(host, IDS_SCENARIO_EDITOR);
        let back_label = tr(host, IDS_BACK);

        Self {
            name,
            civilization,
            author,
            email,
            password,
            description,
            description_scroll,
            description_top,
            unlocked,
            background_label,
            backgrounds,
            selected_background,
            campaigns,
            selected_campaign,
            available_scenarios,
            selected_available,
            campaign_scenarios,
            selected_scenario,
            assets,
            none_label,
            labels,
            action_labels,
            scenario_editor_label,
            back_label,
        }
    }
}

/// GPU/CPU visual assets for [`CampaignEditorScreen`].
#[derive(Clone, Debug)]
pub struct Assets {
    pub background: iced_core::image::Handle,
    pub button: ButtonSkin,
    pub controls: theme::ControlSkins,
    /// The controls' fonts (their `dbuicontrols` records).
    pub fonts: ScreenFonts,
}

impl Assets {
    /// Loads the tiled `camped` backdrop (cropped to its 800x600 artwork region, scaled 1.28x to 1024x768 per
    /// `dbuiback.csv`), `eegenericbutton` skin, and `uicontrols` sprites.
    pub fn load(db: &UiDb) -> Result<Self, String> {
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
        Ok(Self { background, button, controls, fonts: fonts(db)? })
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
    /// Dispatch a campaign editor screen event through `screens::campaign_editor::dispatch`.
    Event(u32),
    /// The description box's bar moved: its new value (the first line shown).
    DescriptionTop(u32),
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
    /// The description box's scroll bar used.
    DescriptionScroll(ListScrollCall),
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
    /// A line of the assets list clicked: the list's selection (the toolkit's list highlights it; nothing reads it).
    SelectAsset(usize),
}

/// The iced Campaign Editor screen (form 24).
pub struct CampaignEditorScreen {
    assets: Assets,
    snapshot: Snapshot,
    fonts: FontCache,
    /// The assets list's selected line (the list's own: kept until the list's lines change).
    selected_asset: Option<usize>,
}

/// The static labels in the order of `LABEL_IDS` (`dbuicontrols` form 24: `tahoma_16_bold`, scaled to the control).
const LABEL_CONTROLS: [u32; 11] = [38, 46, 1, 6, 43, 34, 8, 9, 12, 13, 42];
/// The flat buttons in the order of `ACTION_IDS` (`tahoma_14`, the table's size).
const ACTION_CONTROLS: [u32; 8] = [37, 4, 5, 39, 16, 17, 18, 19];
/// Group 2's labels in place of group 1's buttons. Group 0's buttons stay live.
const LOCKED_ACTION_LABELS: [Option<u32>; 8] = [None, Some(23), None, None, Some(30), Some(31), Some(32), Some(33)];
/// The four list boxes: the campaigns, the scenarios available and in the campaign, its assets (`tahoma_14`).
const LIST_CONTROLS: [u32; 4] = [CTL_FILE_LIST, CTL_AVAILABLE_LIST, CTL_SCENARIOS_LIST, CTL_ASSETS_LIST];

/// The fonts of the form's controls that draw text the toolkit's way, from their `dbuicontrols` records.
pub(crate) fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    let mut controls: Vec<u32> = LABEL_CONTROLS.into_iter().chain(ACTION_CONTROLS).chain(LIST_CONTROLS).collect();
    controls.extend([CTL_BACKGROUND_COMBO, CTL_DESCRIPTION_EDIT]);
    controls.extend(LOCKED_ACTION_LABELS.into_iter().flatten());
    controls.extend([
        AUTHOR_LABEL,
        EMAIL_LABEL,
        DESCRIPTION_LABEL,
        BACKGROUND_LABEL,
        CIVILIZATION_LABEL,
        28,
        29,
        36,
        41,
    ]);
    db.screen_fonts(&[(FORM_CAMPAIGN_EDITOR, &controls)])
}

fn placed<'a, R: UiRenderer + 'static>(text: Option<ee_iced::PlacedText>) -> Element<'a, Message, R> {
    match text {
        Some(t) => t.into(),
        None => Space::new().into(),
    }
}

impl CampaignEditorScreen {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        let mut screen = Self { assets, snapshot, fonts: FontCache::default(), selected_asset: None };
        screen.lay_out_description();
        screen
    }

    /// The description box as the toolkit's multi-line box (`UIEditBox`) at 1024 x 768: its rectangle
    /// (`dbuicontrols` form 24 control 11, its offsets on the 1024 x 768 form, rounded), its border and its font's
    /// height; `None` when the font is not registered.
    fn description_geometry(&self) -> Option<(TextBoxGeometry, std::rc::Rc<toolkit_text::ToolkitFont>)> {
        let font = self.assets.fonts.of(FORM_CAMPAIGN_EDITOR, CTL_DESCRIPTION_EDIT);
        let rect = UiRect::new(573.0, 135.0, 1013.0, 385.0);
        let bounds = Rectangle { x: rect.left, y: rect.top, width: rect.width() + 1.0, height: rect.height() + 1.0 };
        let designed = self.assets.fonts.designed_height(FORM_CAMPAIGN_EDITOR);
        let font = self.fonts.control(font, bounds, 2.0, designed, designed)?;
        Some((TextBoxGeometry { rect, border: 2, font_height: font.line_height() }, font))
    }

    /// The description box's lines and bar laid out from its text and bar value as the toolkit's box wrapped and
    /// scrolled them, when the snapshot asks for it ([`Snapshot::description_top`]).
    fn lay_out_description(&mut self) {
        let Some(top) = self.snapshot.description_top else { return };
        let Some((geometry, font)) = self.description_geometry() else { return };
        let mut measure = |text: &[u8]| font.measure(&String::from_utf8_lossy(text)) as f32;
        let view = text_box::view(&geometry, self.snapshot.description.as_bytes(), top, &mut measure);
        let corners = |r: UiRect| [r.left, r.top, r.right, r.bottom].map(|v| v.round() as i32);
        let bar = view.bar.map(|b| (corners(b.rect), corners(b.thumb), b.track.top.round() as i32));
        self.snapshot.description_scroll = Some(EditScroll {
            lines: view.lines.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect(),
            scroll: edit_scroll::ListScroll {
                top: view.top as usize,
                shown: view.visible as usize,
                thumb: bar.map(|(_, thumb, _)| thumb),
                track_top: bar.map(|(_, _, track)| track),
            },
            bar: bar.map_or(corners(text_box::bar_rect(&geometry)), |(rect, _, _)| rect),
        });
    }

    /// The description box's bar after `call`: its new value, `None` when the box has no bar to move.
    fn description_scrolled(&mut self, call: &ListScrollCall) -> Option<u32> {
        let es = self.snapshot.description_scroll.as_ref()?;
        es.scroll.thumb?;
        let (geometry, _) = self.description_geometry()?;
        let input = match *call {
            ListScrollCall::Step { by, .. } => BarInput::Step(by),
            ListScrollCall::Drag { x, y, .. } => BarInput::DragTo(UiPoint { x: x as f32, y: y as f32 }),
            ListScrollCall::Release { x, y, .. } => BarInput::ReleaseAt(UiPoint { x: x as f32, y: y as f32 }),
            // (the toolkit's edit box took no wheel)
            ListScrollCall::Wheel { .. } => return None,
        };
        let top = text_box::scroll(&geometry, es.lines.len(), es.scroll.top as u32, input);
        if let Some(es) = self.snapshot.description_scroll.as_mut() {
            es.scroll.top = top as usize;
        }
        if self.snapshot.description_top.is_some() {
            self.snapshot.description_top = Some(top);
            self.lay_out_description();
        }
        Some(top)
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        if !snapshot.unlocked || snapshot.assets != self.snapshot.assets {
            self.selected_asset = None;
        }
        self.snapshot = snapshot;
        self.lay_out_description();
    }

    /// Processes a widget message, updating local state and returning UI-thread [`Action`]s.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        // Only group 0 remains interactive on the password page. A queued message can
        // outlive the editable page if the campaign selection changes in the same frame.
        if !self.snapshot.unlocked
            && !matches!(
                message,
                Message::PasswordChanged(_)
                    | Message::SubmitPassword
                    | Message::NewCampaign
                    | Message::DeleteCampaign
                    | Message::SelectCampaign(_)
                    | Message::OpenScenarioEditor
                    | Message::CloseToMainMenu
            )
        {
            return Vec::new();
        }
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
                // (`SetText`: the box's bar back at the top)
                if self.snapshot.description_top.is_some() {
                    self.snapshot.description_top = Some(0);
                    self.lay_out_description();
                }
                vec![Action::SetEditText { control: CTL_DESCRIPTION_EDIT, text }]
            }
            Message::DescriptionScroll(call) => {
                self.description_scrolled(&call).map(Action::DescriptionTop).into_iter().collect()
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
                // As in Model::list_select, the load trigger belongs to a selection
                // change. Clicking the current row again must not prompt for a save.
                if idx >= self.snapshot.campaigns.len() || self.snapshot.selected_campaign == Some(idx) {
                    return Vec::new();
                }
                self.snapshot.selected_campaign = Some(idx);
                vec![Action::SelectListLine { control: CTL_FILE_LIST, line: idx as u32 }]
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
            Message::SelectAsset(line) => {
                self.selected_asset = (line < self.snapshot.assets.len()).then_some(line);
                Vec::new()
            }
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
        let sy = size.height / theme::DESIGN.height;
        let input_font = theme::sans(iced_core::font::Weight::Normal);
        let flat = self.flat_skin(sy);
        let fonts = &self.assets.fonts;
        let font = |index: u32| fonts.of(FORM_CAMPAIGN_EDITOR, index);
        let tk = TextLayout {
            fonts: &self.fonts,
            window_height: size.height,
            designed_height: fonts.designed_height(FORM_CAMPAIGN_EDITOR),
        };
        let list_font = |index: u32| {
            let rect = Rectangle::new(iced_core::Point::ORIGIN, size);
            tk.font(font(index), rect, 2.0)
        };

        let place = |frac: [f32; 4], content: Element<'a, Message, R>| -> Element<'a, Message, R> {
            place_rect(theme::scale_frac_rect(frac, size), content)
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

        // Static black labels (`dbuicontrols.csv`, `tahoma_16_bold`, `mScaleToControl = 1`, RGB 0,0,0)
        for (idx, (frac, align)) in [
            ([0.011730205, 0.01303781, 0.2228739, 0.037809648], Align::Left),
            ([0.23167156, 0.01303781, 0.45454547, 0.037809648], Align::Left),
            ([0.5591398, 0.01303781, 0.7683284, 0.037809648], Align::Left),
            ([0.7790811, 0.01303781, 0.9892473, 0.037809648], Align::Left),
            ([0.5591398, 0.07822686, 0.7683284, 0.102998696], Align::Left),
            ([0.7790811, 0.07822686, 0.9178886, 0.102998696], Align::Left),
            ([0.011730205, 0.14341591, 0.44183773, 0.17470665], Align::Left),
            ([0.5591398, 0.14341591, 0.9892473, 0.17470665], Align::Left),
            ([0.011730205, 0.5149935, 0.44183773, 0.5462842], Align::Left),
            ([0.5493646, 0.5149935, 0.7781036, 0.5462842], Align::Center),
            ([0.7790811, 0.5149935, 0.9892473, 0.5462842], Align::Center),
        ]
        .into_iter()
        .enumerate()
        {
            let r = theme::scale_frac_rect(frac, size);
            if !self.snapshot.unlocked && matches!(LABEL_CONTROLS[idx], 12 | 13 | 42) {
                continue;
            }
            let caption = self.snapshot.labels[idx].as_str();
            let label_font = font(LABEL_CONTROLS[idx]);
            layers.push(place_rect(r, placed(tk.label(caption, r, label_font, 0.0, align, false, Color::BLACK))));
        }

        // Solid black edit boxes (`alpha = 1.0`, white text, `mScaleToControl = 1`, `bdr = 2`)
        let edit_size_for = |frac: [f32; 4]| -> f32 {
            let r = theme::scale_frac_rect(frac, size);
            (toolkit_text::closest_px((r.height - 1.0 - 4.0).floor() as i64) as f32).clamp(10.0, 26.0)
        };
        let pw_frac = [0.7790811, 0.10430248, 0.9178886, 0.13559322];
        layers.push(place(
            pw_frac,
            theme::bevel_frame(
                container(ProbeWrap::new(
                    "ce_input_password",
                    &self.snapshot.password,
                    text_input("", &self.snapshot.password)
                        .on_input(Message::PasswordChanged)
                        .on_submit(Message::SubmitPassword)
                        .font(input_font)
                        .size(edit_size_for(pw_frac))
                        .padding(0)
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

        // Flat action buttons (`alpha = 0.5`, `tahoma_14`)
        for (idx, (frac, key, msg)) in [
            ([0.011730205, 0.084745765, 0.109481916, 0.13559322], "ce_btn_new", Message::NewCampaign),
            ([0.17790811, 0.084745765, 0.27565983, 0.13559322], "ce_btn_save", Message::SaveCampaign),
            ([0.34408602, 0.084745765, 0.44183773, 0.13559322], "ce_btn_delete", Message::DeleteCampaign),
            ([0.92864126, 0.084745765, 0.9892473, 0.13559322], "ce_btn_password_ok", Message::SubmitPassword),
            ([0.4516129, 0.547588, 0.5493646, 0.59843546], "ce_btn_add", Message::AddScenario),
            ([0.4516129, 0.61277705, 0.5493646, 0.6636245], "ce_btn_remove", Message::RemoveScenario),
            ([0.4516129, 0.756193, 0.5493646, 0.8070404], "ce_btn_move_up", Message::MoveScenarioUp),
            ([0.4516129, 0.821382, 0.5493646, 0.87222946], "ce_btn_move_down", Message::MoveScenarioDown),
        ]
        .into_iter()
        .enumerate()
        {
            let r = theme::scale_frac_rect(frac, size);
            let label = self.snapshot.action_labels[idx].as_str();
            if !self.snapshot.unlocked {
                if let Some(id) = LOCKED_ACTION_LABELS[idx] {
                    let text = tk.label(label, r, font(id), 2.0, Align::Center, false, Color::WHITE);
                    layers.push(place_rect(r, read_only_label(text, 0.5)));
                    continue;
                }
            }
            let btn = FlatButton::new(flat.clone(), key, label)
                .placed_label(tk.button(label, r, font(ACTION_CONTROLS[idx]), 2.0, Color::WHITE))
                .on_press(msg);
            layers.push(place_rect(r, btn.into()));
        }

        // Translucent list boxes (`alpha = 0.5`, `tahoma_14`)
        layers.push(place(
            [0.011730205, 0.17601043, 0.44183773, 0.5006519],
            list_box(
                "ce_list_campaigns",
                &self.snapshot.campaigns,
                self.snapshot.selected_campaign,
                list_font(CTL_FILE_LIST).as_deref(),
                Message::SelectCampaign,
            ),
        ));
        // Bottom two laurel buttons (`eegenericbutton.png`, `tahoma_22_bold`)
        let mut btn_skin = self.assets.button.clone();
        btn_skin.text_size = 22.0 * sy;
        layers.push(place(
            [0.05083089, 0.88265973, 0.44183773, 0.9908735],
            SkinnedButton::new(btn_skin.clone(), "ce_btn_editor", self.snapshot.scenario_editor_label.as_str())
                .on_press(Message::OpenScenarioEditor)
                .into(),
        ));
        layers.push(place(
            [0.5591398, 0.88265973, 0.9501466, 0.9908735],
            SkinnedButton::new(btn_skin, "ce_btn_main_menu", self.snapshot.back_label.as_str())
                .on_press(Message::CloseToMainMenu)
                .into(),
        ));

        let stack = |layers| {
            Stack::with_children(layers).width(Length::Fixed(size.width)).height(Length::Fixed(size.height)).into()
        };
        if !self.snapshot.unlocked {
            self.locked_controls(size, &tk, &mut layers);
            return stack(layers);
        }

        // Group 1, available only for an unlocked campaign.
        let desc_size = (14.0 * sy).clamp(10.0, 24.0);
        let name_frac = [0.011730205, 0.03911343, 0.2228739, 0.07040417];
        layers.push(place(
            name_frac,
            black_input("ce_input_name", &self.snapshot.name, edit_size_for(name_frac), Message::NameChanged),
        ));
        let civ_frac = [0.23167156, 0.03911343, 0.44183773, 0.07040417];
        layers.push(place(
            civ_frac,
            black_input(
                "ce_input_civ",
                &self.snapshot.civilization,
                edit_size_for(civ_frac),
                Message::CivilizationChanged,
            ),
        ));
        let author_frac = [0.5591398, 0.03911343, 0.7683284, 0.07040417];
        layers.push(place(
            author_frac,
            black_input("ce_input_author", &self.snapshot.author, edit_size_for(author_frac), Message::AuthorChanged),
        ));
        let email_frac = [0.7790811, 0.03911343, 0.9892473, 0.07040417];
        layers.push(place(
            email_frac,
            black_input("ce_input_email", &self.snapshot.email, edit_size_for(email_frac), Message::EmailChanged),
        ));
        // Campaign Description: the toolkit's multi-line box (`UIEditBox`): its lines as it wrapped them, from its
        // bar's value, in a black box that leaves the bar's 20 pixels on the right; while the lines overflow the box
        // widens over them and shows its scroll bar there (`CheckScrollBar`). Typing goes to a transparent input.
        let desc_full = theme::scale_frac_rect([0.5591398, 0.17601043, 0.9892473, 0.5006519], size);
        let scroll = self.snapshot.description_scroll.as_ref();
        let bar_shown = scroll.is_some_and(|s| s.scroll.thumb.is_some());
        let desc_rect =
            if bar_shown { desc_full } else { Rectangle { width: (desc_full.width - 20.0).max(1.0), ..desc_full } };
        let black = |content: Element<'a, Message, R>| -> Element<'a, Message, R> {
            container(content)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::BLACK)),
                    ..container::Style::default()
                })
                .into()
        };
        let desc_box: Element<'a, Message, R> = match scroll {
            Some(es) => {
                // the toolkit's pitch: its visible lines fill the box's text rectangle (inside the 2-pixel border)
                let pitch = ((desc_rect.height - 4.0) / es.scroll.shown.max(1) as f32).max(1.0);
                let shown = es.scroll.window(es.lines.len());
                let lines = column(es.lines[shown].iter().map(|l| {
                    iced_widget::text(l.as_str())
                        .font(input_font)
                        .size(desc_size)
                        .line_height(iced_core::text::LineHeight::Absolute(iced_core::Pixels(pitch)))
                        .color(Color::WHITE)
                        .into()
                }));
                let lines: Element<'a, Message, R> =
                    container(lines).width(Length::Fill).height(Length::Fill).clip(true).into();
                let typing = super::editor_subscreens::typing_layer(
                    lines,
                    &self.snapshot.description,
                    desc_size,
                    desc_rect.height,
                    Message::DescriptionChanged,
                    None,
                );
                ProbeWrap::new("ce_input_description", &self.snapshot.description, black(typing)).into()
            }
            None => black(
                ProbeWrap::new(
                    "ce_input_description",
                    &self.snapshot.description,
                    text_input("", &self.snapshot.description)
                        .on_input(Message::DescriptionChanged)
                        .font(input_font)
                        .size(desc_size)
                        .padding(0)
                        .style(black_input_style_borderless),
                )
                .into(),
            ),
        };
        layers.push(place_rect(desc_rect, theme::bevel_frame(desc_box, 2.0, true)));
        if let Some(es) = scroll.filter(|_| bar_shown) {
            let (sx, sy) = (size.width / theme::DESIGN.width, sy);
            let [l, t, r, b] = es.bar.map(|v| v as f32);
            let art = BarArt {
                up: &self.assets.controls.scroll_up,
                thumb: &self.assets.controls.slider.thumb,
                down: &self.assets.controls.scroll_down,
            };
            let (w, h) = ((r - l + 1.0) * sx, (b - t + 1.0) * sy);
            let bar = edit_scroll::view_bar(
                art,
                CTL_DESCRIPTION_EDIT,
                Some(&es.scroll),
                (w, h),
                t,
                (sx, sy),
                Message::DescriptionScroll,
            );
            layers.push(place_rect(Rectangle { x: l * sx, y: t * sy, width: w, height: h }, bar));
        }

        // Background Image combo box (`alpha = 0.5`, white text, `SkinnedCombo`)
        let bg_rect = theme::scale_frac_rect([0.5591398, 0.10560626, 0.7683284, 0.1303385], size);
        let bg_name = self
            .snapshot
            .backgrounds
            .get(self.snapshot.selected_background)
            .map(String::as_str)
            .unwrap_or(self.snapshot.none_label.as_str());
        let mut combo_skin = self.assets.controls.combo.clone();
        combo_skin.background = Color::from_rgba(0.0, 0.0, 0.0, 0.5);
        combo_skin.text_size = desc_size;
        let cur_bg = self.snapshot.selected_background;
        let bg_combo =
            SkinnedCombo::new(combo_skin, "ce_bg_next", self.snapshot.backgrounds.clone(), cur_bg, move |idx| {
                Message::CycleBackground(idx as isize - cur_bg as isize)
            })
            .placed_label(tk.combo(bg_name, bg_rect, font(CTL_BACKGROUND_COMBO), 2.0, Color::WHITE));
        layers.push(place_rect(bg_rect, bg_combo.into()));

        layers.push(place(
            [0.011730205, 0.547588, 0.44183773, 0.87222946],
            list_box(
                "ce_list_available",
                &self.snapshot.available_scenarios,
                self.snapshot.selected_available,
                list_font(CTL_AVAILABLE_LIST).as_deref(),
                Message::SelectAvailable,
            ),
        ));
        layers.push(place(
            [0.5591398, 0.547588, 0.7683284, 0.87222946],
            list_box(
                "ce_list_scenarios",
                &self.snapshot.campaign_scenarios,
                self.snapshot.selected_scenario,
                list_font(CTL_SCENARIOS_LIST).as_deref(),
                Message::SelectCampaignScenario,
            ),
        ));
        layers.push(place(
            [0.7790811, 0.547588, 0.9892473, 0.87222946],
            list_box(
                "ce_list_assets",
                &self.snapshot.assets,
                self.selected_asset,
                list_font(CTL_ASSETS_LIST).as_deref(),
                Message::SelectAsset,
            ),
        ));

        stack(layers)
    }

    /// The password page (group 2 in dbuicontrols). The three scenario panels are empty
    /// labels, so only the campaigns list is available until the editor unlocks.
    fn locked_controls<'a, R: UiRenderer + 'static>(
        &'a self,
        size: Size,
        tk: &TextLayout<'_>,
        layers: &mut Vec<Element<'a, Message, R>>,
    ) {
        let snapshot = &self.snapshot;
        for (id, frac, caption, alpha) in [
            (36, [0.011730205, 0.03911343, 0.44183773, 0.07040417], snapshot.labels[0].as_str(), 1.0),
            (CIVILIZATION_LABEL, [0.23167156, 0.03911343, 0.44183773, 0.07040417], &snapshot.civilization, 0.75),
            (AUTHOR_LABEL, [0.5591398, 0.03911343, 0.7683284, 0.07040417], &snapshot.author, 0.75),
            (EMAIL_LABEL, [0.7790811, 0.03911343, 0.9892473, 0.07040417], &snapshot.email, 0.75),
            (BACKGROUND_LABEL, [0.5591398, 0.10560626, 0.7683284, 0.1303781], &snapshot.background_label, 0.5),
            (DESCRIPTION_LABEL, [0.5591398, 0.17601043, 0.9892473, 0.5006519], &snapshot.description, 0.5),
            (28, [0.011730205, 0.547588, 0.44183773, 0.87222946], "", 0.5),
            (29, [0.5591398, 0.547588, 0.76441836, 0.87222946], "", 0.5),
            (41, [0.7790811, 0.547588, 0.9892473, 0.87222946], "", 0.5),
        ] {
            let rect = theme::scale_frac_rect(frac, size);
            let font = self.assets.fonts.of(FORM_CAMPAIGN_EDITOR, id);
            let label = if id == DESCRIPTION_LABEL {
                tk.multi_line(caption, rect, font, 2.0, Color::WHITE)
            } else {
                tk.label(caption, rect, font, 2.0, Align::Left, false, Color::WHITE)
            };
            layers.push(place_rect(rect, read_only_label(label, alpha)));
        }
    }
}

fn read_only_label<'a, R: UiRenderer + 'static>(
    label: Option<ee_iced::PlacedText>,
    alpha: f32,
) -> Element<'a, Message, R> {
    let body =
        container(placed(label)).width(Length::Fill).height(Length::Fill).clip(true).style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, alpha))),
            ..container::Style::default()
        });
    theme::bevel_frame(body.into(), 2.0, true)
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
        container(ProbeWrap::new(
            probe_key,
            value,
            text_input("", value)
                .on_input(on_input)
                .font(body_font)
                .size(text_size)
                .padding(0)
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
    )
}

fn list_box<'a, R: UiRenderer + 'static>(
    probe_key: &'static str,
    items: &'a [String],
    selected: Option<usize>,
    font: Option<&super::toolkit_text::ToolkitFont>,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Element<'a, Message, R> {
    let mut rows: Vec<Element<'a, Message, R>> = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let is_sel = selected == Some(i);
        let fg = Color::WHITE;
        let bg = if is_sel { Color::from_rgba(0.10, 0.10, 0.10, 0.35) } else { Color::TRANSPARENT };
        let (row_text, row_h): (Element<'a, Message, R>, f32) = match font {
            Some(f) => {
                let mut glyphs = Vec::new();
                f.place(item, 1.0, f.ascent() as f32, &mut glyphs);
                (f.text(glyphs, fg).into(), f.line_height() as f32)
            }
            None => (Space::new().into(), 0.0),
        };
        let btn = button(row_text)
            .width(Length::Fill)
            .height(Length::Fixed(row_h))
            .padding(0)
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
    let box_el = container(scrollable(column(rows).spacing(0.0).width(Length::Fill)).height(Length::Fill).style(
        |theme, status| {
            let mut st = scrollable::default(theme, status);
            st.vertical_rail.background = None;
            st.vertical_rail.border = Border::default();
            st
        },
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(0)
    .style(|_| container::Style {
        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.5))),
        ..container::Style::default()
    });
    ProbeWrap::new(probe_key, probe_label, theme::bevel_frame(box_el.into(), 2.0, true)).into()
}

#[cfg(test)]
#[path = "campaign_editor_tests.rs"]
mod tests;
