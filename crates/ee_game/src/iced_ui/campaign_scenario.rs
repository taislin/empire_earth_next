//! The Campaign Scenario Select screen (form 33, `campaign_scenario_select_form`) in iced: the tiled
//! `bkg_boats_planes` background, campaign title, scenario list box, scenario intro/description panel, difficulty
//! combo box, optional campaign progress line, and gold Start Game / Back buttons. All interactions dispatch
//! through `screens::scenario_screens`.

use ee_iced::{ButtonSkin, ComboSkin, Element, ProbeWrap, SkinnedButton, SkinnedCombo, UiRenderer};
use iced_core::{Border, Color, Length, Rectangle, Size};
use iced_widget::{button, column, container, image, scrollable, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::{self, Align, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use crate::screens::custom_campaign::{
    EE_SCREENS_OP_FORM_LIST_COUNT, EE_SCREENS_OP_FORM_LIST_SELECTION, EE_SCREENS_TEXT_FORM_LIST_DATA,
};
use crate::screens::scenario_screens::{
    ScenarioHost, EE_SCREENS_CS_BACK, EE_SCREENS_CS_DIFFICULTY, EE_SCREENS_CS_SELECT_SCENARIO, EE_SCREENS_CS_START,
    EE_SCREENS_GAME_CAMPAIGN_ALL_OPEN_GET, EE_SCREENS_GAME_DIFFICULTY, EE_SCREENS_TEXT_CS_COMPLETED,
    EE_SCREENS_TEXT_CS_DESCRIPTION, EE_SCREENS_TEXT_CS_PROGRESS, EE_SCREENS_TEXT_CS_SCENARIOS, SC_FORM_SELECT,
};

/// Form ID (`dbuiforms.csv`, `campaign_scenario_select_form`).
pub const FORM_CAMPAIGN_SCENARIO: u32 = SC_FORM_SELECT;
/// Scenario list control ID (`dbuicontrols.csv`, `cs_select_scenario_list_box`).
pub const CTL_SCENARIO_LIST: u32 = 2;
/// Difficulty combo box control ID (`dbuicontrols.csv`, `cs_difficulty_combo_box`).
pub const CTL_DIFFICULTY_COMBO: u32 = 6;
/// The Start Game and Back buttons (`cs_start_button`, `cs_back_button`).
const CTL_START: u32 = 7;
const CTL_BACK: u32 = 8;

/// The screen event of form 33's control `control` (the fixture's `click 33 n`, EE-SIM's), if it has one.
pub(crate) fn control_event(control: u32) -> Option<u32> {
    match control {
        CTL_START => Some(EE_SCREENS_CS_START),
        CTL_BACK => Some(EE_SCREENS_CS_BACK),
        _ => None,
    }
}

/// String IDs (`dbuicontrols.csv` & `screens::scenario_screens`).
const IDS_TITLE_FALLBACK: u32 = 7056;
const IDS_SELECT_SCENARIO: u32 = 7090;
const IDS_SCENARIO_INTRO: u32 = 7098;
const IDS_DIFFICULTY: u32 = 30279;
const IDS_DIFFICULTIES: [u32; 3] = [30269, 30248, 30270];
const IDS_START: u32 = 7079;
const IDS_BACK: u32 = 7063;
const IDS_NO_DESCRIPTION: u32 = 7124;
const IDS_CAMPAIGN_COMPLETED: u32 = 31806;

/// Fractional rectangles from `dbuicontrols.csv`.
const RECT_TITLE: [f32; 4] = [0.21309873, 0.02607562, 0.78299123, 0.0821382];
const RECT_SELECT_LABEL: [f32; 4] = [0.05083089, 0.12907432, 0.44183773, 0.15514994];
const RECT_PROGRESS_LABEL: [f32; 4] = [0.05083089, 0.15645371, 0.44183773, 0.178618];
const RECT_SCENARIO_LIST: [f32; 4] = [0.05083089, 0.18122555, 0.44183773, 0.5071708];
const RECT_INTRO_LABEL: [f32; 4] = [0.5591398, 0.12907432, 0.9501466, 0.15514994];
const RECT_INTRO_TEXT: [f32; 4] = [0.5591398, 0.18122555, 0.9501466, 0.5071708];
const RECT_DIFFICULTY_LABEL: [f32; 4] = [0.12903225, 0.5202086, 0.37341154, 0.5462842];
pub(crate) const RECT_DIFFICULTY_COMBO: [f32; 4] = [0.12903225, 0.547588, 0.37341154, 0.5723];
pub(crate) const RECT_BTN_START: [f32; 4] = [0.05083089, 0.88265973, 0.44183773, 0.9908735];
pub(crate) const RECT_BTN_BACK: [f32; 4] = [0.5591398, 0.88265973, 0.9501466, 0.9908735];

/// Colours (`dbuicontrols.csv`).
const TITLE_COLOR: Color = Color::from_rgb8(130, 20, 0);
const LIST_SELECTED_BG: Color = Color::from_rgb8(0, 0, 255);
const LIST_HOVER_BG: Color = Color::from_rgba(0.15, 0.2, 0.45, 0.6);

/// Messages produced by the Campaign Scenario Select widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A scenario row in the list was clicked.
    SelectScenario(usize),
    /// A difficulty option was chosen (0: Easy, 1: Medium, 2: Hard).
    SelectDifficulty(usize),
    /// Start Game button pressed.
    Start,
    /// Back button pressed.
    Back,
}

/// Actions sent from the graphics thread back to the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Select scenario `line` on form 33 control 2 and dispatch `EE_SCREENS_CS_SELECT_SCENARIO`.
    SelectScenario(u32),
    /// Select difficulty `level` on form 33 control 6 and dispatch `EE_SCREENS_CS_DIFFICULTY`.
    SelectDifficulty(u32),
    /// Dispatch a `screens::scenario_screens` event (`EE_SCREENS_CS_START` / `EE_SCREENS_CS_BACK`).
    Event(u32),
}

/// Snapshot of localized labels, scenarios, difficulty, and description (read on the UI thread).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub title: String,
    pub select_label: String,
    pub intro_label: String,
    pub difficulty_label: String,
    pub start_label: String,
    pub back_label: String,
    pub no_description: String,
    /// Optional campaign progress line (`cs_campaign_progress_label`, control 10 / ID 3118).
    pub progress_label: String,
    pub scenarios: Vec<String>,
    pub selected_scenario: Option<usize>,
    pub description: String,
    pub difficulties: Vec<String>,
    pub difficulty: usize,
    /// Dynamic campaign map backdrop loaded from the form's `-2` (`EEUIBMapBackground`), if present.
    pub backdrop: Option<theme::MapBackdrop>,
}

impl Snapshot {
    /// Reads campaign title, scenario list, description, difficulty, and labels from `host`.
    pub fn read(host: &mut impl ScenarioHost) -> Snapshot {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let title = string(IDS_TITLE_FALLBACK);
        let select_label = string(IDS_SELECT_SCENARIO);
        let intro_label = string(IDS_SCENARIO_INTRO);
        let difficulty_label = string(IDS_DIFFICULTY);
        let start_label = string(IDS_START);
        let back_label = string(IDS_BACK);
        let no_description = string(IDS_NO_DESCRIPTION);
        let difficulties: Vec<String> = IDS_DIFFICULTIES.iter().map(|&id| string(id)).collect();
        drop(string);

        let count = host.call(
            FORM_CAMPAIGN_SCENARIO,
            EE_SCREENS_OP_FORM_LIST_COUNT,
            FORM_CAMPAIGN_SCENARIO,
            CTL_SCENARIO_LIST,
            0,
            0,
        );
        let mut scenarios = Vec::with_capacity(count as usize);
        for line in 0..count {
            let arg = FORM_CAMPAIGN_SCENARIO << 24 | CTL_SCENARIO_LIST << 16 | (line & 0xffff);
            let raw = host.text(FORM_CAMPAIGN_SCENARIO, EE_SCREENS_TEXT_FORM_LIST_DATA, arg);
            scenarios.push(String::from_utf8_lossy(&raw).into_owned());
        }
        let selected_scenario = if count == 0 {
            None
        } else {
            let sel = host.call(
                FORM_CAMPAIGN_SCENARIO,
                EE_SCREENS_OP_FORM_LIST_SELECTION,
                FORM_CAMPAIGN_SCENARIO,
                CTL_SCENARIO_LIST,
                0,
                0,
            ) as usize;
            Some(sel.min(scenarios.len().saturating_sub(1)))
        };

        let description =
            String::from_utf8_lossy(&host.text(FORM_CAMPAIGN_SCENARIO, EE_SCREENS_TEXT_CS_DESCRIPTION, 0)).into_owned();
        let raw_diff = host.call(FORM_CAMPAIGN_SCENARIO, EE_SCREENS_GAME_DIFFICULTY, 0, 0, 0, 0) as usize;
        let difficulty = raw_diff.min(difficulties.len().saturating_sub(1));

        let all_open = host.call(FORM_CAMPAIGN_SCENARIO, EE_SCREENS_GAME_CAMPAIGN_ALL_OPEN_GET, 0, 0, 0, 0) != 0;
        let progress_label = if all_open {
            String::new()
        } else {
            let count_nul = |bytes: &[u8]| bytes.split(|&b| b == 0).filter(|s| !s.is_empty()).count();
            let total = count_nul(&host.text(FORM_CAMPAIGN_SCENARIO, EE_SCREENS_TEXT_CS_SCENARIOS, 0));
            let done = count_nul(&host.text(FORM_CAMPAIGN_SCENARIO, EE_SCREENS_TEXT_CS_COMPLETED, 0));
            if done == 0 || total == 0 {
                String::new()
            } else if done >= total {
                String::from_utf8_lossy(&host.string(IDS_CAMPAIGN_COMPLETED)).into_owned()
            } else {
                let arg = (done as u32) << 16 | (total as u32);
                String::from_utf8_lossy(&host.text(FORM_CAMPAIGN_SCENARIO, EE_SCREENS_TEXT_CS_PROGRESS, arg))
                    .into_owned()
            }
        };

        Snapshot {
            title,
            select_label,
            intro_label,
            difficulty_label,
            start_label,
            back_label,
            no_description,
            progress_label,
            scenarios,
            selected_scenario,
            description,
            difficulties,
            difficulty,
            backdrop: None,
        }
    }
}

/// Graphics assets for the Campaign Scenario Select screen (`bkg_boats_planes`, gold button, `uicontrols`).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    button: ButtonSkin,
    combo: ComboSkin,
    /// The controls' fonts (their `dbuicontrols` records).
    fonts: ScreenFonts,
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
            background: theme::synthetic_background(70),
            button: theme::synthetic_gold_button_skin(),
            combo: theme::synthetic_control_skins().combo,
            fonts: fonts(&UiDb::repo()).expect("form 33's fonts"),
        }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_boats_planes", 4, 3)?;
        let button_tex = theme::texture("eegenericbutton")?;
        let button = theme::gold_button_skin(&button_tex);
        let combo = theme::load_control_skins()?.combo;
        Ok(Assets { background, button, combo, fonts: fonts(db)? })
    }
}

/// Campaign Scenario Select screen state on the graphics thread.
pub struct CampaignScenarioScreen {
    assets: Assets,
    snapshot: Snapshot,
    fonts: FontCache,
}

/// The controls that draw text (`dbuicontrols` form 33): the white title, the three section labels and the
/// progress line, the scenario list, the intro text and the difficulty combo.
const CTL_TITLE: u32 = 0;
const CTL_SELECT_LABEL: u32 = 1;
const CTL_INTRO_LABEL: u32 = 3;
const CTL_INTRO_TEXT: u32 = 4;
const CTL_DIFFICULTY_LABEL: u32 = 5;
const CTL_PROGRESS_LABEL: u32 = 10;

/// The fonts of the form's text controls, from their `dbuicontrols` records.
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    db.screen_fonts(&[(
        FORM_CAMPAIGN_SCENARIO,
        &[
            CTL_TITLE,
            CTL_SELECT_LABEL,
            CTL_SCENARIO_LIST,
            CTL_INTRO_LABEL,
            CTL_INTRO_TEXT,
            CTL_DIFFICULTY_LABEL,
            CTL_DIFFICULTY_COMBO,
            CTL_PROGRESS_LABEL,
        ],
    )])
}
const BOX_BORDER: f32 = 2.0;

fn placed<'a, R: UiRenderer + 'static>(text: Option<ee_iced::PlacedText>) -> Element<'a, Message, R> {
    match text {
        Some(t) => t.into(),
        None => Space::new().into(),
    }
}

/// Inner rectangle passed to `toolkit_text::multi_line_label(..., 0.0, true)` so its wrap width
/// matches `EeUiLabel::new`'s `text_rect.width() = (r.right - r.left) - border - 22 = ir.width - 25`.
pub(crate) fn intro_inner_rect(ir: Rectangle) -> Rectangle {
    Rectangle { width: ir.width - BOX_BORDER + 1.0, height: ir.height - 2.0 * BOX_BORDER, ..ir }
}

#[cfg(test)]
pub(crate) fn start_button_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_BTN_START, size)
}

#[cfg(test)]
pub(crate) fn back_button_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_BTN_BACK, size)
}

#[cfg(test)]
pub(crate) fn scenario_list_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_SCENARIO_LIST, size)
}

#[cfg(test)]
pub(crate) fn difficulty_combo_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_DIFFICULTY_COMBO, size)
}

impl CampaignScenarioScreen {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`] plus any dynamic backdrop).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        let mut images = self.assets.preload_images();
        if let Some(bg) = &self.snapshot.backdrop {
            images.push(bg.handle.clone());
        }
        images
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        CampaignScenarioScreen { assets, snapshot, fonts: FontCache::default() }
    }

    /// Replaces the snapshot when form 33 (re)opens.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Live-refreshes scenario list / description.
    pub fn refresh_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    pub fn selected_scenario(&self) -> Option<usize> {
        self.snapshot.selected_scenario
    }

    pub fn difficulty(&self) -> usize {
        self.snapshot.difficulty
    }

    /// Processes a widget message and returns the action for the UI thread.
    pub fn update(&mut self, message: Message) -> Option<Action> {
        match message {
            Message::SelectScenario(idx) => {
                if idx < self.snapshot.scenarios.len() {
                    self.snapshot.selected_scenario = Some(idx);
                    Some(Action::SelectScenario(idx as u32))
                } else {
                    None
                }
            }
            Message::SelectDifficulty(idx) => {
                if idx < self.snapshot.difficulties.len() {
                    self.snapshot.difficulty = idx;
                    Some(Action::SelectDifficulty(idx as u32))
                } else {
                    None
                }
            }
            Message::Start => Some(Action::Event(EE_SCREENS_CS_START)),
            Message::Back => Some(Action::Event(EE_SCREENS_CS_BACK)),
        }
    }

    /// Lays out form 33 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    /// Probed widgets in toolkit control order: scenario_list (2), difficulty (6), start (7), back (8).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sy = size.height / DESIGN.height;
        let fonts = &self.assets.fonts;
        let font = |index: u32| fonts.of(FORM_CAMPAIGN_SCENARIO, index);
        let tk = TextLayout {
            fonts: &self.fonts,
            window_height: size.height,
            designed_height: fonts.designed_height(FORM_CAMPAIGN_SCENARIO),
        };
        let box_font = |index: u32, rect: Rectangle| {
            self.fonts.control(font(index), rect, BOX_BORDER, tk.window_height, tk.designed_height)
        };
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();

        // Dynamic campaign backdrop (`-2`) when loaded, else tiled full-screen background (`bkg_boats_planes`)
        layers.push(match &self.snapshot.backdrop {
            Some(backdrop) => theme::map_backdrop(backdrop, size),
            None => image(self.assets.background.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(iced_core::ContentFit::Fill)
                .into(),
        });

        // Title (`cs_campaign_title_label_white`, control 0: `times_new_roman36_bold`)
        let tr = theme::scale_frac_rect(RECT_TITLE, size);
        let title = placed(tk.label(&self.snapshot.title, tr, font(CTL_TITLE), 0.0, Align::Center, false, TITLE_COLOR));
        layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));

        // Select scenario label (`cs_select_scenario_label`, control 1)
        let slr = theme::scale_frac_rect(RECT_SELECT_LABEL, size);
        let select_hdr = placed(tk.label(
            &self.snapshot.select_label,
            slr,
            font(CTL_SELECT_LABEL),
            0.0,
            Align::Center,
            false,
            Color::WHITE,
        ));
        layers.push(theme::place(select_hdr, slr.x, slr.y, Length::Fixed(slr.width), Length::Fixed(slr.height)));

        // Optional campaign progress line (`cs_campaign_progress_label`, control 10 / ID 3118: `tahoma_12_bold_shadow`)
        if !self.snapshot.progress_label.is_empty() {
            let pr = theme::scale_frac_rect(RECT_PROGRESS_LABEL, size);
            let prog = placed(tk.label(
                &self.snapshot.progress_label,
                pr,
                font(CTL_PROGRESS_LABEL),
                0.0,
                Align::Center,
                false,
                Color::WHITE,
            ));
            layers.push(theme::place(prog, pr.x, pr.y, Length::Fixed(pr.width), Length::Fixed(pr.height)));
        }

        // Scenario list (`cs_select_scenario_list_box`, control 2: `op=0.5`, `bdr=2`, `tahoma_14`)
        let lr = theme::scale_frac_rect(RECT_SCENARIO_LIST, size);
        let list_font = box_font(CTL_SCENARIO_LIST, lr);
        let rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .scenarios
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let selected = self.snapshot.selected_scenario == Some(i);
                let (row_text, row_h): (Element<'_, Message, R>, f32) = match &list_font {
                    Some(font) => {
                        let mut glyphs = Vec::new();
                        font.place(name, 0.0, font.ascent() as f32, &mut glyphs);
                        (font.text(glyphs, Color::WHITE).into(), font.line_height() as f32)
                    }
                    None => (Space::new().into(), 0.0),
                };
                button(row_text)
                    .width(Length::Fill)
                    .height(Length::Fixed(row_h))
                    .padding(0)
                    .style(move |_theme, status| {
                        let bg = if selected {
                            Some(LIST_SELECTED_BG.into())
                        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                            Some(LIST_HOVER_BG.into())
                        } else {
                            None
                        };
                        button::Style { background: bg, text_color: Color::WHITE, ..Default::default() }
                    })
                    .on_press(Message::SelectScenario(i))
                    .into()
            })
            .collect();
        let list_scroll =
            scrollable(column(rows).spacing(0.0)).width(Length::Fill).height(Length::Fill).style(|theme, status| {
                let mut st = scrollable::default(theme, status);
                st.vertical_rail.background = None;
                st.vertical_rail.border = Border::default();
                st
            });
        let list_box = theme::bevel_frame(
            container(list_scroll)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.5).into()),
                    border: Border::default(),
                    ..Default::default()
                })
                .into(),
            BOX_BORDER,
            true,
        );
        layers.push(theme::place(
            ProbeWrap::new("scenario_list", "", list_box),
            lr.x,
            lr.y,
            Length::Fixed(lr.width),
            Length::Fixed(lr.height),
        ));

        // Scenario intro label (`cs_scenario_intro_label`, control 3)
        let ilr = theme::scale_frac_rect(RECT_INTRO_LABEL, size);
        let intro_hdr = placed(tk.label(
            &self.snapshot.intro_label,
            ilr,
            font(CTL_INTRO_LABEL),
            0.0,
            Align::Center,
            false,
            Color::WHITE,
        ));
        layers.push(theme::place(intro_hdr, ilr.x, ilr.y, Length::Fixed(ilr.width), Length::Fixed(ilr.height)));

        // Scenario intro multi-line box (`cs_scen_intro_text_multi_line_label`, control 4: `op=0.5`, `bdr=2`, `tahoma_14`)
        let ir = theme::scale_frac_rect(RECT_INTRO_TEXT, size);
        let intro_body = if self.snapshot.description.is_empty() {
            &self.snapshot.no_description
        } else {
            &self.snapshot.description
        };
        // `UITextLabel` with `label_type == 1` (`ee_ui::labelobj::EeUiLabel::new`) sets
        // `text_rect.left = r.left + border + 1`, `text_rect.right = r.right - SCROLL_BAR_WIDTH - 1`
        // (reserving the 20 px scrollbar strip even when no scrollbar is shown, with no right-side border
        // deduction), so `text_rect.width() = (r.right - r.left) - border - 22 = ir.width - border - 23`.
        // `multi_line_label(..., 0.0, true)` wraps to `rect.width - 1 - 2 - 21 = rect.width - 24`, so
        // passing `ir.width - BOX_BORDER + 1.0` gives the exact `EeUiLabel::new` wrap width (`ir.width - 25`).
        let intro_inner = intro_inner_rect(ir);
        let intro_text: Element<'_, Message, R> = match &box_font(CTL_INTRO_TEXT, ir) {
            Some(font) => {
                let (glyphs, height) = toolkit_text::multi_line_label(font, intro_body, intro_inner, 0.0, true);
                font.text(glyphs, Color::WHITE).width(Length::Fill).height(Length::Fixed(height)).into()
            }
            None => Space::new().into(),
        };
        let intro_scroll = scrollable(intro_text).width(Length::Fill).height(Length::Fill).style(|theme, status| {
            let mut st = scrollable::default(theme, status);
            st.vertical_rail.background = None;
            st.vertical_rail.border = Border::default();
            st
        });
        let intro_box = theme::bevel_frame(
            container(intro_scroll)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.5).into()),
                    border: Border::default(),
                    ..Default::default()
                })
                .into(),
            BOX_BORDER,
            true,
        );
        layers.push(theme::place(intro_box, ir.x, ir.y, Length::Fixed(ir.width), Length::Fixed(ir.height)));

        // Difficulty label (`cs_difficulty_label`, control 5)
        let dlr = theme::scale_frac_rect(RECT_DIFFICULTY_LABEL, size);
        let diff_hdr = placed(tk.label(
            &self.snapshot.difficulty_label,
            dlr,
            font(CTL_DIFFICULTY_LABEL),
            0.0,
            Align::Center,
            false,
            Color::WHITE,
        ));
        layers.push(theme::place(diff_hdr, dlr.x, dlr.y, Length::Fixed(dlr.width), Length::Fixed(dlr.height)));

        // Difficulty combo (`cs_difficulty_combo_box`, control 6: `mBackgroundOpacity: 1.0`, `bdr=2`, `tahoma_14`)
        let dr = theme::scale_frac_rect(RECT_DIFFICULTY_COMBO, size);
        let mut combo_skin = self.assets.combo.clone();
        combo_skin.background = Color::BLACK;
        combo_skin.text_size = 13.0 * sy;
        let selected_diff = self.snapshot.difficulties.get(self.snapshot.difficulty).map(String::as_str).unwrap_or("");
        let combo = SkinnedCombo::new(
            combo_skin,
            "difficulty",
            self.snapshot.difficulties.clone(),
            self.snapshot.difficulty,
            Message::SelectDifficulty,
        )
        .placed_label(tk.combo(selected_diff, dr, font(CTL_DIFFICULTY_COMBO), BOX_BORDER, Color::WHITE));
        layers.push(theme::place(combo, dr.x, dr.y, Length::Fixed(dr.width), Length::Fixed(dr.height)));

        // Start Game button (`cs_start_game_button`, control 7: `tahoma_22_bold`, `mScaleToControl = 0`)
        let mut btn_skin = self.assets.button.clone();
        btn_skin.text_size = 22.0 * sy;
        let sr = theme::scale_frac_rect(RECT_BTN_START, size);
        let start_btn =
            SkinnedButton::new(btn_skin.clone(), "start", self.snapshot.start_label.clone()).on_press(Message::Start);
        layers.push(theme::place(start_btn, sr.x, sr.y, Length::Fixed(sr.width), Length::Fixed(sr.height)));

        // Back button (`cs_back_button`, control 8)
        let br = theme::scale_frac_rect(RECT_BTN_BACK, size);
        let back_btn = SkinnedButton::new(btn_skin, "back", self.snapshot.back_label.clone()).on_press(Message::Back);
        layers.push(theme::place(back_btn, br.x, br.y, Length::Fixed(br.width), Length::Fixed(br.height)));

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

/// Scenario select and difficulty change events (`screens::scenario_screens`).
pub const EVENT_SELECT_SCENARIO: u32 = EE_SCREENS_CS_SELECT_SCENARIO;
pub const EVENT_DIFFICULTY: u32 = EE_SCREENS_CS_DIFFICULTY;

#[cfg(test)]
#[path = "campaign_scenario_tests.rs"]
mod tests;
