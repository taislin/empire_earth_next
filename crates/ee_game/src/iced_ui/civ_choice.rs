//! The Predefined Civilization Choice screen (form 35, `predefined_civ_form`) in iced: the ornate gold panel
//! (`EEGenericBack_gold`), title, optional loading indicator, two-column civilization list and selected-civilization
//! statistics/upgrades list, and OK / Cancel buttons. All selections and actions dispatch through
//! `screens::civ_choice`, whose model (`CivChoiceForm`) the screen draws: the form is model-backed (no toolkit
//! form 35).

use ee_iced::{Element, FlatButton, KeyShortcuts, PanelSkin, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::keyboard::key::Named;
use iced_core::{Border, Color, Length, Size};
use iced_widget::{button, column, container, image, scrollable, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::{Align, ControlFont, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use crate::screens::civ_choice::{EE_SCREENS_PDCS_CANCEL, EE_SCREENS_PDCS_OK, EE_SCREENS_PDCS_SELECT};
use crate::screens::civ_list::{self, TOKEN_CATEGORY, TOKEN_NAME, TOKEN_UPGRADE, TOKEN_VALUE};
use crate::screens::civ_whole::IDS_SPECIAL_POWERS;

/// Form ID (`dbuiforms.csv`, `predefined_civ_form`).
pub const FORM_CIV_CHOICE: u32 = 35;
/// Toolkit control indices (`dbuicontrols.csv`, form 35).
pub const CTL_CANCEL: u32 = 0;
pub const CTL_OK: u32 = 1;
pub const CTL_CIV_LIST: u32 = 3;
pub const CTL_STATS_LIST: u32 = 4;
pub const CTL_LOADING_LABEL: u32 = 5;

/// String IDs (`dbuicontrols.csv`).
const IDS_CANCEL: u32 = 6023;
const IDS_OK: u32 = 7021;
const IDS_TITLE: u32 = 31841;

/// Fractional rectangles from `dbuicontrols.csv`.
pub(crate) const RECT_BTN_CANCEL: [f32; 4] = [0.46307886, 0.73288816, 0.8135169, 0.7679466];
pub(crate) const RECT_BTN_OK: [f32; 4] = [0.37546933, 0.85141903, 0.62578225, 0.884808];
const RECT_TITLE: [f32; 4] = [0.0, 0.006677796, 1.0012516, 0.043405674];
const RECT_LOADING: [f32; 4] = [0.0, 0.050083473, 1.0, 0.07512521];
pub(crate) const RECT_CIV_LIST: [f32; 4] = [0.02503129, 0.081803, 0.48811013, 0.81803006];
const RECT_STATS_LIST: [f32; 4] = [0.51314145, 0.081803, 0.97622025, 0.81803006];

/// The form's text controls (`dbuicontrols` form 35): the buttons, the title, the two lists and the loading line.
const CTL_TITLE: u32 = 2;
const CTL_LOADING: u32 = 5;

/// The fonts of the form's text controls, from their `dbuicontrols` records.
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    db.screen_fonts(&[(FORM_CIV_CHOICE, &[CTL_CANCEL, CTL_OK, CTL_TITLE, CTL_CIV_LIST, CTL_STATS_LIST, CTL_LOADING])])
}
const LIST_BORDER: f32 = 1.0;

/// Colours (`dbuicontrols.csv` & `screens::civ_choice` `EE_SCREENS_OP_PDCS_STYLE`).
const LOADING_COLOR: Color = Color::from_rgb8(20, 20, 20);
const LIST_BG: Color = Color::from_rgba(110.0 / 255.0, 125.0 / 255.0, 110.0 / 255.0, 0.4);
const CIV_HEADER_COLOR: Color = Color::from_rgb(0.0, 0.0, 0.39);
const STATS_HEADER_COLOR: Color = Color::from_rgb(0.18, 0.18, 0.28);
const LIST_FOCUS_BORDER: Color = Color::from_rgb8(255, 255, 0);
const LIST_HOVER_BG: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.45);
/// Leading indent for upgrade/civ rows (`civ_list::INDENT`, 7 spaces).
const ROW_INDENT: &str = "       ";

/// One parsed row of an `EECBUIListBox` on form 35 (civilizations list or stats/upgrades list).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListRow {
    /// Category / era header line (`<category>/0/Category` or `<category>/<cost>/Category`).
    Header { text: String, bold: bool },
    /// Indented item line (civilization name or upgrade/power bonus).
    Item { line: usize, text: String },
}

/// Read-only host surface for building a [`Snapshot`] of form 35 on the UI thread (testable with a mock host).
pub trait CivChoiceUiHost {
    fn string(&mut self, id: u32) -> String;
    /// Returns `(raw_lines, selected_index)` from `predefined_list_box` (control index 3).
    fn civ_list(&mut self) -> (Vec<Vec<u8>>, Option<usize>);
    /// Returns raw lines from `predefined_civ_stats_list_box` (control index 4).
    fn stats_list(&mut self) -> Vec<Vec<u8>>;
    /// Returns whether `level` (`upgrade_id & 0xffff`) is a Special Power (`EE_SCREENS_CBW_IS_POWER_LEVEL`).
    fn is_power_level(&mut self, level: u32) -> bool;
    fn is_visible(&mut self, control: u32) -> bool;
    fn label_text(&mut self, control: u32) -> String;
}

/// Parses raw `'/'`-separated `EECBUIListBox` lines into display rows as the toolkit's `EECBUIListBox::DrawTextA`
/// drew them.
pub fn parse_list_rows(host: &mut impl CivChoiceUiHost, raw_lines: &[Vec<u8>], special_powers: &str) -> Vec<ListRow> {
    let mut rows = Vec::with_capacity(raw_lines.len());
    for (idx, line) in raw_lines.iter().enumerate() {
        if civ_list::is_upgrade_line(line) {
            let name =
                civ_list::token(line, TOKEN_NAME).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            let mut value = civ_list::token(line, TOKEN_VALUE)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            if !value.is_empty() {
                value.push(' ');
            }
            if let Some(u) = civ_list::number(line, TOKEN_UPGRADE) {
                if host.is_power_level(u & 0xffff) {
                    value.clear();
                }
            }
            let text = format!("{ROW_INDENT}{value}{name}");
            rows.push(ListRow::Item { line: idx, text });
        } else if let Some(cat_bytes) = civ_list::token(line, TOKEN_CATEGORY) {
            let text = String::from_utf8_lossy(&cat_bytes).into_owned();
            let bold = !special_powers.is_empty() && text == special_powers;
            rows.push(ListRow::Header { text, bold });
        }
    }
    rows
}

/// Messages produced by the Civilization Choice widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A civilization row in the left list was clicked.
    SelectCiv(usize),
    /// OK button pressed.
    Ok,
    /// Cancel button pressed.
    Cancel,
}

/// Actions sent from the graphics thread back to the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// A click on the civilization list's line `line` (its selection, then its button-down event).
    SelectCiv(u32),
    /// Dispatch a `screens::civ_choice` event (`EE_SCREENS_PDCS_OK` / `EE_SCREENS_PDCS_CANCEL`).
    Event(u32),
}

/// Snapshot of form 35's labels, civilizations, selected index, and statistics/upgrades list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub title: String,
    pub ok_label: String,
    pub cancel_label: String,
    pub show_cancel: bool,
    pub loading_text: Option<String>,
    pub civs: Vec<ListRow>,
    pub selected: Option<usize>,
    pub stats: Vec<ListRow>,
}

impl Snapshot {
    /// Reads localized labels, civilization entries, and stats list from `host`.
    pub fn read(host: &mut impl CivChoiceUiHost) -> Snapshot {
        let title = host.string(IDS_TITLE);
        let ok_label = host.string(IDS_OK);
        let cancel_label = host.string(IDS_CANCEL);
        let special = host.string(IDS_SPECIAL_POWERS as u32);
        let show_cancel = host.is_visible(CTL_CANCEL);
        let loading_text = if host.is_visible(CTL_LOADING_LABEL) {
            let t = host.label_text(CTL_LOADING_LABEL);
            if t.is_empty() {
                None
            } else {
                Some(t)
            }
        } else {
            None
        };
        let (raw_civs, selected) = host.civ_list();
        let civs = parse_list_rows(host, &raw_civs, &special);
        let selected =
            selected.filter(|&sel| civs.iter().any(|r| matches!(r, ListRow::Item { line, .. } if *line == sel)));
        let raw_stats = host.stats_list();
        let stats = parse_list_rows(host, &raw_stats, &special);

        Snapshot { title, ok_label, cancel_label, show_cancel, loading_text, civs, selected, stats }
    }
}

/// Graphics assets for the Civilization Choice screen (`camped` 4 x 3 tiles and `EEGenericBack_gold.png`).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
    /// The controls' fonts (their `dbuicontrols` records).
    fonts: ScreenFonts,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets {
            background: theme::synthetic_background(190),
            panel: theme::synthetic_panel_skin(),
            fonts: fonts(&UiDb::repo()).expect("form 35's fonts"),
        }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
        // `dbuiback.csv` row 156: `camped.sst` is 4x3 tiles of 256x256 with active artwork in `0..800 x 0..600`.
        let mut tiles = Vec::with_capacity(12);
        for row in 1..=3 {
            for col in 1..=4 {
                tiles.push(theme::texture(&format!("camped_{row}_{col}"))?);
            }
        }
        let tile_scale = (tiles[0].width / 256).max(1);
        let stitched = ee_iced::Rgba::tiles(&tiles, 4);
        let cw = (800 * tile_scale).min(stitched.width);
        let ch = (600 * tile_scale).min(stitched.height);
        let background = stitched.cut(0..cw, 0..ch).handle();
        let panel = theme::load_gold_panel_skin()?;
        Ok(Assets { background, panel, fonts: fonts(db)? })
    }
}

/// Civilization Choice screen state on the graphics thread.
pub struct CivChoiceScreen {
    assets: Assets,
    snapshot: Snapshot,
    fonts: FontCache,
}

/// A placed text as an element (nothing when there is no text).
fn placed<'a, R: UiRenderer + 'static>(text: Option<ee_iced::PlacedText>) -> Element<'a, Message, R> {
    match text {
        Some(t) => t.into(),
        None => Space::new().into(),
    }
}

/// Renders one `EECBUIListBox` text line at `x = 2.0` (`civ_host.rs`: `left + 2.0`).
fn list_line<'a, R: UiRenderer + 'static>(
    font: Option<&super::toolkit_text::ToolkitFont>,
    text: &str,
    color: Color,
    row_h: f32,
) -> Element<'a, Message, R> {
    match font {
        Some(f) => {
            let mut glyphs = Vec::new();
            f.place(text, 2.0, f.ascent() as f32, &mut glyphs);
            f.text(glyphs, color).width(Length::Fill).height(Length::Fixed(row_h)).into()
        }
        None => Space::new().width(Length::Fill).height(Length::Fixed(row_h)).into(),
    }
}

#[cfg(test)]
pub(crate) fn ok_button_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_BTN_OK, size)
}

#[cfg(test)]
pub(crate) fn cancel_button_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_BTN_CANCEL, size)
}

#[cfg(test)]
pub(crate) fn civ_list_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_CIV_LIST, size)
}

impl CivChoiceScreen {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        CivChoiceScreen { assets, snapshot, fonts: FontCache::default() }
    }

    /// Replaces the snapshot when form 35 (re)opens or refreshes after a selection loads.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    pub fn selected(&self) -> Option<usize> {
        self.snapshot.selected
    }

    /// Processes a widget message and returns the action for the UI thread.
    pub fn update(&mut self, message: Message) -> Option<Action> {
        match message {
            Message::SelectCiv(idx) => {
                let selectable =
                    self.snapshot.civs.iter().any(|r| matches!(r, ListRow::Item { line, .. } if *line == idx));
                if selectable {
                    self.snapshot.selected = Some(idx);
                    Some(Action::SelectCiv(idx as u32))
                } else {
                    None
                }
            }
            Message::Ok => Some(Action::Event(EE_SCREENS_PDCS_OK)),
            Message::Cancel => Some(Action::Event(EE_SCREENS_PDCS_CANCEL)),
        }
    }

    /// Lays out form 35 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    /// Probed widgets in toolkit control order: cancel (0, if visible), ok (1), civ_list (3), stats_list (4).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sy = size.height / DESIGN.height;
        let fonts = &self.assets.fonts;
        let font = |control: u32| fonts.of(FORM_CIV_CHOICE, control);
        let designed_height = fonts.designed_height(FORM_CIV_CHOICE);
        let tk = TextLayout { fonts: &self.fonts, window_height: size.height, designed_height };
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();

        // Full-screen tiled parchment background (`predefined_civ_form_bg`, `camped.sst`)
        layers.push(
            image(self.assets.background.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(iced_core::ContentFit::Fill)
                .into(),
        );

        // Full-screen gold-bordered panel (`predefined_civ_form_border`, opacity 0.15, 800x600 design scale)
        let (panel_sx, panel_sy) = (size.width / 800.0, size.height / 600.0);
        let panel = SkinnedPanel::new(self.assets.panel.clone(), 0.15, true, panel_sx, panel_sy);
        layers.push(theme::place(panel, 0.0, 0.0, Length::Fixed(size.width), Length::Fixed(size.height)));

        let mut btn_skin = theme::flat_button_skin(0.5, 13.0 * sy);
        btn_skin.font = theme::sans(iced_core::font::Weight::Bold);

        // Cancel button (`predefined_civ_cancel_button`, control 0, hidden by default)
        if self.snapshot.show_cancel {
            let cr = theme::scale_frac_rect(RECT_BTN_CANCEL, size);
            let cancel_btn = FlatButton::new(btn_skin.clone(), "cancel", self.snapshot.cancel_label.clone())
                .placed_label(tk.button(&self.snapshot.cancel_label, cr, font(CTL_CANCEL), 2.0, Color::WHITE))
                .on_press(Message::Cancel);
            layers.push(theme::place(cancel_btn, cr.x, cr.y, Length::Fixed(cr.width), Length::Fixed(cr.height)));
        }

        // OK button (`predefined_civ_ok_button`, control 1)
        let or = theme::scale_frac_rect(RECT_BTN_OK, size);
        let ok_btn = FlatButton::new(btn_skin, "ok", self.snapshot.ok_label.clone())
            .placed_label(tk.button(&self.snapshot.ok_label, or, font(CTL_OK), 2.0, Color::WHITE))
            .on_press(Message::Ok);
        layers.push(theme::place(ok_btn, or.x, or.y, Length::Fixed(or.width), Length::Fixed(or.height)));

        // Title (`predefined_text_label`, control 2: `tahoma_30`, RGB 0,0,0)
        let tr = theme::scale_frac_rect(RECT_TITLE, size);
        let title =
            placed(tk.label(&self.snapshot.title, tr, font(CTL_TITLE), 0.0, Align::Center, false, Color::BLACK));
        layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));

        // Loading indicator (`predefined_loading_text_label`, control 5: `tahoma_10_bold`, RGB 20,20,20)
        if let Some(ref loading) = self.snapshot.loading_text {
            let lr = theme::scale_frac_rect(RECT_LOADING, size);
            let label = placed(tk.label(loading, lr, font(CTL_LOADING), 0.0, Align::Center, false, LOADING_COLOR));
            layers.push(theme::place(label, lr.x, lr.y, Length::Fixed(lr.width), Length::Fixed(lr.height)));
        }

        // Both `EECBUIListBox` controls are constructed with `tahoma_12_bold` (`mScaleToControl = 1` ->
        // `FontScale::Window`); the toolkit's `DrawHeader` left the left list bold (no "Special Powers" header) and
        // flips the right list to plain after drawing "Special Powers".
        let cl = theme::scale_frac_rect(RECT_CIV_LIST, size);
        let sl = theme::scale_frac_rect(RECT_STATS_LIST, size);
        let bold_font = self.fonts.control(font(CTL_CIV_LIST), cl, LIST_BORDER, size.height, designed_height);
        let plain = ControlFont { bold: false, ..font(CTL_STATS_LIST) };
        let plain_font = self.fonts.control(plain, sl, LIST_BORDER, size.height, designed_height);
        // `UILBString` / `EECBUIListBox` sets `mLineHeight = font.height() + 1` (`ee_ui/src/lle_make.rs`).
        let row_h = bold_font.as_deref().map(|f| (f.line_height() + 1) as f32).unwrap_or(16.0 * sy);

        // Civilization list (`predefined_list_box`, control 3)
        let civ_rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .civs
            .iter()
            .map(|row| match row {
                ListRow::Header { text, .. } => list_line(bold_font.as_deref(), text, CIV_HEADER_COLOR, row_h),
                ListRow::Item { line, text } => {
                    let selected = self.snapshot.selected == Some(*line);
                    let content = list_line(bold_font.as_deref(), text, Color::BLACK, row_h);
                    button(content)
                        .width(Length::Fill)
                        .height(Length::Fixed(row_h))
                        .padding(0)
                        .style(move |_theme, status| {
                            if selected {
                                button::Style {
                                    background: Some(Color::WHITE.into()),
                                    border: Border { color: LIST_FOCUS_BORDER, width: 1.0, radius: 0.0.into() },
                                    text_color: Color::BLACK,
                                    ..Default::default()
                                }
                            } else {
                                let bg = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                                    Some(LIST_HOVER_BG.into())
                                } else {
                                    None
                                };
                                button::Style { background: bg, text_color: Color::BLACK, ..Default::default() }
                            }
                        })
                        .on_press(Message::SelectCiv(*line))
                        .into()
                }
            })
            .collect();
        let civ_scroll = scrollable(column(civ_rows).spacing(0.0).width(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|theme, status| {
                let mut st = scrollable::default(theme, status);
                st.vertical_rail.background = None;
                st.vertical_rail.border = Border::default();
                st.vertical_rail.scroller.background = Color::TRANSPARENT.into();
                st
            });
        let civ_box = theme::bevel_frame(
            container(civ_scroll)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style { background: Some(LIST_BG.into()), ..Default::default() })
                .into(),
            LIST_BORDER,
            true,
        );
        layers.push(theme::place(
            ProbeWrap::new("civ_list", "", civ_box),
            cl.x,
            cl.y,
            Length::Fixed(cl.width),
            Length::Fixed(cl.height),
        ));

        // Selected civilization stats/upgrades list (`predefined_civ_stats_list_box`, control 4)
        let stat_rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .stats
            .iter()
            .map(|row| match row {
                ListRow::Header { text, bold } => {
                    let f = if *bold { bold_font.as_deref() } else { plain_font.as_deref() };
                    list_line(f, text, STATS_HEADER_COLOR, row_h)
                }
                ListRow::Item { text, .. } => list_line(plain_font.as_deref(), text, Color::BLACK, row_h),
            })
            .collect();
        let stats_scroll = scrollable(column(stat_rows).spacing(0.0).width(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|theme, status| {
                let mut st = scrollable::default(theme, status);
                st.vertical_rail.background = None;
                st.vertical_rail.border = Border::default();
                st.vertical_rail.scroller.background = Color::TRANSPARENT.into();
                st
            });
        let stats_box = theme::bevel_frame(
            container(stats_scroll)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style { background: Some(LIST_BG.into()), ..Default::default() })
                .into(),
            LIST_BORDER,
            true,
        );
        layers.push(theme::place(
            ProbeWrap::new("stats_list", "", stats_box),
            sl.x,
            sl.y,
            Length::Fixed(sl.width),
            Length::Fixed(sl.height),
        ));

        // the form's hot keys (its open event's `AddHotKey`s): Enter and the keypad's Enter are Ok
        KeyShortcuts::new(Stack::with_children(layers).width(Length::Fill).height(Length::Fill))
            .on_key(Named::Enter, Message::Ok)
            .into()
    }
}

/// Civilization selection event (`EE_SCREENS_PDCS_SELECT`).
pub const EVENT_SELECT: u32 = EE_SCREENS_PDCS_SELECT;

#[cfg(test)]
#[path = "civ_choice_tests.rs"]
mod tests;
