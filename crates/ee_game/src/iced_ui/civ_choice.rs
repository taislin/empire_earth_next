//! The Predefined Civilization Choice screen (form 35, `predefined_civ_form`) in iced: the ornate gold panel
//! (`EEGenericBack_gold`), title, optional loading indicator, two-column civilization list and selected-civilization
//! statistics/upgrades list, and OK / Cancel buttons. All selections and actions dispatch through
//! `screens::civ_choice`.

use ee_iced::{Element, FlatButton, PanelSkin, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::{alignment, Border, Color, Length, Size};
use iced_widget::{button, column, container, image, scrollable, text, Stack};

use super::theme::{self, DESIGN};
use crate::screens::civ_choice::{EE_SCREENS_PDCS_CANCEL, EE_SCREENS_PDCS_OK, EE_SCREENS_PDCS_SELECT};

/// Form ID (`dbuiforms.csv`, `predefined_civ_form`).
pub const FORM_CIV_CHOICE: u32 = 35;
/// Toolkit control IDs (`dbuicontrols.csv`).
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
const RECT_TITLE: [f32; 4] = [0.0, 0.006677796, 1.0, 0.043405674];
const RECT_LOADING: [f32; 4] = [0.0, 0.050083473, 1.0, 0.07512521];
pub(crate) const RECT_CIV_LIST: [f32; 4] = [0.02503129, 0.081803, 0.48811013, 0.81803006];
const RECT_STATS_LIST: [f32; 4] = [0.51314145, 0.081803, 0.97622025, 0.81803006];

/// Colours (`dbuicontrols.csv`).
const LIST_SELECTED_BG: Color = Color::from_rgb8(0, 0, 255);
const LIST_HOVER_BG: Color = Color::from_rgba(0.15, 0.2, 0.45, 0.6);

/// Read-only host surface for building a [`Snapshot`] of form 35 on the UI thread (testable with a mock host).
pub trait CivChoiceUiHost {
    fn string(&mut self, id: u32) -> String;
    fn civ_list(&mut self) -> (Vec<String>, Option<usize>);
    fn stats_list(&mut self) -> Vec<String>;
    fn is_visible(&mut self, control: u32) -> bool;
    fn label_text(&mut self, control: u32) -> String;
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
    /// Select line `line` on form 35 control 3 and dispatch `EE_SCREENS_PDCS_SELECT`.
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
    pub civs: Vec<String>,
    pub selected: Option<usize>,
    pub stats: Vec<String>,
}

impl Snapshot {
    /// Reads localized labels, civilization entries, and stats list from `host`.
    pub fn read(host: &mut impl CivChoiceUiHost) -> Snapshot {
        let title = host.string(IDS_TITLE);
        let ok_label = host.string(IDS_OK);
        let cancel_label = host.string(IDS_CANCEL);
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
        let (civs, selected) = host.civ_list();
        let selected = selected.filter(|&i| i < civs.len());
        let stats = host.stats_list();

        Snapshot { title, ok_label, cancel_label, show_cancel, loading_text, civs, selected, stats }
    }
}

/// Graphics assets for the Civilization Choice screen (`camped` 4 x 3 tiles and `EEGenericBack_gold.png`).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { background: theme::synthetic_background(190), panel: theme::synthetic_panel_skin() }
    }

    pub fn load() -> Result<Assets, String> {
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
        Ok(Assets { background, panel })
    }
}

/// Civilization Choice screen state on the graphics thread.
pub struct CivChoiceScreen {
    assets: Assets,
    snapshot: Snapshot,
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
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        CivChoiceScreen { assets, snapshot }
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
                if idx < self.snapshot.civs.len() {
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
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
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
                .on_press(Message::Cancel);
            layers.push(theme::place(cancel_btn, cr.x, cr.y, Length::Fixed(cr.width), Length::Fixed(cr.height)));
        }

        // OK button (`predefined_civ_ok_button`, control 1)
        let or = theme::scale_frac_rect(RECT_BTN_OK, size);
        let ok_btn = FlatButton::new(btn_skin, "ok", self.snapshot.ok_label.clone()).on_press(Message::Ok);
        layers.push(theme::place(ok_btn, or.x, or.y, Length::Fixed(or.width), Length::Fixed(or.height)));

        // Title (`predefined_text_label`, control 2: `tahoma_30`, RGB 0,0,0)
        let tr = theme::scale_frac_rect(RECT_TITLE, size);
        let title = container(
            text(self.snapshot.title.clone())
                .size(20.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Normal))
                .color(Color::BLACK),
        )
        .center_x(Length::Fill)
        .align_y(alignment::Vertical::Top)
        .padding(iced_core::Padding { top: 1.0 * sy, right: 0.0, bottom: 0.0, left: 0.0 });
        layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));

        // Loading indicator (`predefined_loading_text_label`, control 5)
        if let Some(ref loading) = self.snapshot.loading_text {
            let lr = theme::scale_frac_rect(RECT_LOADING, size);
            let label = container(
                text(loading.clone())
                    .size(12.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Bold))
                    .color(theme::BUTTON_FOCUS_COLOR),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill);
            layers.push(theme::place(label, lr.x, lr.y, Length::Fixed(lr.width), Length::Fixed(lr.height)));
        }

        // Civilization list (`predefined_list_box`, control 3)
        let cl = theme::scale_frac_rect(RECT_CIV_LIST, size);
        let mut civ_rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .civs
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let selected = self.snapshot.selected == Some(i);
                let row_text = text(name.clone())
                    .size(13.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Bold))
                    .color(Color::WHITE)
                    .align_x(alignment::Horizontal::Left);
                button(row_text)
                    .width(Length::Fill)
                    .padding([3.0 * sy, 8.0 * sx])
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
                    .on_press(Message::SelectCiv(i))
                    .into()
            })
            .collect();
        // Toolkit `predefined_list_box` (`mStartChecked = 1`) draws an initial focus highlight bar when empty.
        if civ_rows.is_empty() {
            civ_rows.push(
                container(
                    container(iced_widget::Space::new()).width(Length::Fill).height(Length::Fixed(18.0 * sy)).style(
                        |_| container::Style {
                            background: Some(Color::WHITE.into()),
                            border: Border { color: Color::from_rgb8(200, 200, 0), width: 1.0, radius: 0.0.into() },
                            ..Default::default()
                        },
                    ),
                )
                .padding(iced_core::Padding { top: 16.0 * sy, right: 2.0 * sx, bottom: 0.0, left: 2.0 * sx })
                .width(Length::Fill)
                .into(),
            );
        }
        let civ_box = container(scrollable(column(civ_rows).spacing(1.0)).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Color::from_rgba(110.0 / 255.0, 125.0 / 255.0, 110.0 / 255.0, 0.4).into()),
                border: Border { color: Color::from_rgb8(89, 101, 100), width: 1.0, radius: 0.0.into() },
                ..Default::default()
            });
        layers.push(theme::place(
            ProbeWrap::new("civ_list", "", civ_box),
            cl.x,
            cl.y,
            Length::Fixed(cl.width),
            Length::Fixed(cl.height),
        ));

        // Selected civilization stats/upgrades list (`predefined_civ_stats_list_box`, control 4)
        let sl = theme::scale_frac_rect(RECT_STATS_LIST, size);
        let stat_rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .stats
            .iter()
            .map(|line| {
                text(line.clone())
                    .size(13.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(Color::WHITE)
                    .into()
            })
            .collect();
        let stats_box = container(
            scrollable(column(stat_rows).spacing(2.0 * sy).padding([6.0 * sy, 8.0 * sx]))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Color::from_rgba(110.0 / 255.0, 125.0 / 255.0, 110.0 / 255.0, 0.4).into()),
            border: Border { color: Color::from_rgb8(89, 101, 100), width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });
        layers.push(theme::place(
            ProbeWrap::new("stats_list", "", stats_box),
            sl.x,
            sl.y,
            Length::Fixed(sl.width),
            Length::Fixed(sl.height),
        ));

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

/// Civilization selection event (`EE_SCREENS_PDCS_SELECT`).
pub const EVENT_SELECT: u32 = EE_SCREENS_PDCS_SELECT;

#[cfg(test)]
#[path = "civ_choice_tests.rs"]
mod tests;
