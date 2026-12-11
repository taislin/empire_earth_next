//! The Custom Campaign Picker dialog (form 34, `choose_custom_campaign_form`) in iced: the ornate silver panel
//! (`EEGenericBack`), centered title, custom campaign list with blue selection highlight, scrollable campaign
//! description pane, and OK / Cancel buttons. All selections and button presses dispatch through
//! `screens::custom_campaign`.

use ee_iced::{Element, FlatButton, PanelSkin, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::{Border, Color, Length, Size};
use iced_widget::{button, column, container, scrollable, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::{self, Align, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use crate::screens::custom_campaign::{
    CustomCampaignHost, CC_DESCRIPTION, EE_SCREENS_CC_CANCEL, EE_SCREENS_CC_OK, EE_SCREENS_CC_SELECT,
    EE_SCREENS_OP_FORM_LIST_COUNT, EE_SCREENS_OP_FORM_LIST_SELECTION, EE_SCREENS_TEXT_FORM_LABEL,
    EE_SCREENS_TEXT_FORM_LIST_DATA,
};

/// Form ID (`dbuiforms.csv`, `choose_custom_campaign_form`).
pub const FORM_CUSTOM_CAMPAIGN: u32 = 34;
/// Campaign list control ID (`dbuicontrols.csv`, `choose_custom_camp_camp_list_box`).
pub const CTL_CAMPAIGN_LIST: u32 = 2;

/// The screen event of form 34's control `control` (the fixture's `click 34 n`), if it has one.
pub(crate) fn control_event(control: u32) -> Option<u32> {
    match control {
        CTL_CANCEL => Some(EE_SCREENS_CC_CANCEL),
        CTL_OK => Some(EE_SCREENS_CC_OK),
        _ => None,
    }
}

/// String IDs (`dbuicontrols.csv`).
const IDS_TITLE: u32 = 7071;
const IDS_LIST_LABEL: u32 = 7043;
const IDS_DESCRIPTION_LABEL: u32 = 7088;
const IDS_OK: u32 = 7021;
const IDS_CANCEL: u32 = 6023;

/// Fractional rectangles from `dbuiback.csv` and `dbuicontrols.csv`.
const RECT_PANEL: [f32; 4] = [0.10012516, 0.08347245, 0.9011264, 0.6761269];
const RECT_TITLE: [f32; 4] = [0.10012516, 0.09015025, 0.9011264, 0.12687813];
const RECT_LIST_LABEL: [f32; 4] = [0.1376721, 0.13522537, 0.48185232, 0.16527545];
const RECT_DESC_LABEL: [f32; 4] = [0.5193992, 0.13522537, 0.86357945, 0.16527545];
const RECT_LIST_BOX: [f32; 4] = [0.1376721, 0.1669449, 0.48185232, 0.61101836];
const RECT_DESC_BOX: [f32; 4] = [0.5193992, 0.1669449, 0.86357945, 0.61101836];
pub(crate) const RECT_BTN_CANCEL: [f32; 4] = [0.563204, 0.624374, 0.8135169, 0.6611018];
pub(crate) const RECT_BTN_OK: [f32; 4] = [0.18773466, 0.624374, 0.43804756, 0.6611018];

/// Colours (`dbuicontrols.csv`).
const LIST_SELECTED_BG: Color = Color::from_rgb8(0, 0, 255);
const LIST_HOVER_BG: Color = Color::from_rgba(0.15, 0.2, 0.45, 0.6);

/// Messages produced by the Custom Campaign Picker widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A campaign row in the list was clicked.
    SelectCampaign(usize),
    /// OK button pressed (opens scenario select for the chosen custom campaign).
    Ok,
    /// Cancel button pressed (closes form 34).
    Cancel,
}

/// Actions sent from the graphics thread back to the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Update the toolkit list selection on form 34 control 2 and dispatch `EE_SCREENS_CC_SELECT`.
    SelectCampaign(u32),
    /// Dispatch a `screens::custom_campaign` event (`EE_SCREENS_CC_OK` / `EE_SCREENS_CC_CANCEL`).
    Event(u32),
}

/// Snapshot of localized strings, custom campaign entries, selection, and description (read on the UI thread).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub title: String,
    pub list_label: String,
    pub description_label: String,
    pub ok_label: String,
    pub cancel_label: String,
    pub campaigns: Vec<String>,
    pub selected: Option<usize>,
    pub description: String,
}

impl Snapshot {
    /// Reads labels, custom campaign list, active selection, and description from `host`.
    pub fn read(host: &mut impl CustomCampaignHost) -> Snapshot {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let title = string(IDS_TITLE);
        let list_label = string(IDS_LIST_LABEL);
        let description_label = string(IDS_DESCRIPTION_LABEL);
        let ok_label = string(IDS_OK);
        let cancel_label = string(IDS_CANCEL);

        let count = host.call(EE_SCREENS_OP_FORM_LIST_COUNT, FORM_CUSTOM_CAMPAIGN, CTL_CAMPAIGN_LIST, 0);
        let mut campaigns = Vec::with_capacity(count as usize);
        for line in 0..count {
            let arg = FORM_CUSTOM_CAMPAIGN << 24 | CTL_CAMPAIGN_LIST << 16 | (line & 0xffff);
            let raw = host.text(EE_SCREENS_TEXT_FORM_LIST_DATA, arg);
            campaigns.push(String::from_utf8_lossy(&raw).into_owned());
        }
        let selected = if count == 0 {
            None
        } else {
            let sel = host.call(EE_SCREENS_OP_FORM_LIST_SELECTION, FORM_CUSTOM_CAMPAIGN, CTL_CAMPAIGN_LIST, 0) as usize;
            Some(sel.min(campaigns.len().saturating_sub(1)))
        };
        // the description label as the dialog's logic set it (the chosen campaign's description, or its load error)
        let label = host.text(EE_SCREENS_TEXT_FORM_LABEL, FORM_CUSTOM_CAMPAIGN << 16 | CC_DESCRIPTION);
        let description = String::from_utf8_lossy(&label).into_owned();

        Snapshot { title, list_label, description_label, ok_label, cancel_label, campaigns, selected, description }
    }
}

/// Graphics assets for the Custom Campaign Picker (`camped` 4 x 3 tiles and `EEGenericBack.png`).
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
            fonts: fonts(&UiDb::repo()).expect("form 34's fonts"),
        }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
        // `dbuiback.csv` row 153: `camped.sst` is 4x3 tiles of 256x256 with active artwork in `0..800 x 0..600`.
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
        let panel = theme::load_panel_skin()?;
        Ok(Assets { background, panel, fonts: fonts(db)? })
    }
}

/// Custom Campaign Picker dialog state on the graphics thread.
pub struct CustomCampaignDialog {
    assets: Assets,
    snapshot: Snapshot,
    /// The toolkit's fonts for the labels (`toolkit_text`).
    fonts: FontCache,
}

/// The dialog's fonts (`dbuicontrols.csv` form 34): the title `tahoma_30`, the headings `tahoma_14` and the buttons
/// `tahoma_12_bold` scaled to the control; the list and the description `tahoma_12` at the table's size, each with a
/// 1 px border.
/// The dialog's text controls (`dbuicontrols` form 34).
const CTL_TITLE: u32 = 0;
const CTL_DESCRIPTION_BOX: u32 = 1;
const CTL_LIST_BOX: u32 = 2;
const CTL_CANCEL: u32 = 3;
const CTL_OK: u32 = 4;
const CTL_LIST_LABEL: u32 = 5;
const CTL_DESCRIPTION_LABEL: u32 = 6;

/// The fonts of the dialog's text controls, from their `dbuicontrols` records.
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    let controls =
        [CTL_TITLE, CTL_DESCRIPTION_BOX, CTL_LIST_BOX, CTL_CANCEL, CTL_OK, CTL_LIST_LABEL, CTL_DESCRIPTION_LABEL];
    db.screen_fonts(&[(FORM_CUSTOM_CAMPAIGN, &controls)])
}
const BOX_BORDER: f32 = 1.0;

/// A placed text as an element (nothing when there is no text).
fn placed<'a, R: UiRenderer + 'static>(text: Option<ee_iced::PlacedText>) -> Element<'a, Message, R> {
    match text {
        Some(t) => t.into(),
        None => Space::new().into(),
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
pub(crate) fn list_box_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_LIST_BOX, size)
}

impl CustomCampaignDialog {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        CustomCampaignDialog { assets, snapshot, fonts: FontCache::default() }
    }

    /// Replaces the snapshot when form 34 (re)opens or refreshes on selection change.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    pub fn selected(&self) -> Option<usize> {
        self.snapshot.selected
    }

    /// Processes a widget message and returns the action for the UI thread.
    pub fn update(&mut self, message: Message) -> Option<Action> {
        match message {
            Message::SelectCampaign(idx) => {
                if idx < self.snapshot.campaigns.len() {
                    self.snapshot.selected = Some(idx);
                    Some(Action::SelectCampaign(idx as u32))
                } else {
                    None
                }
            }
            Message::Ok => Some(Action::Event(EE_SCREENS_CC_OK)),
            Message::Cancel => Some(Action::Event(EE_SCREENS_CC_CANCEL)),
        }
    }

    /// Lays out form 34 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    /// Probed widgets are emitted in toolkit control order: list (2), cancel (3), ok (4).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sy = size.height / DESIGN.height;
        // Form 34 is designed at 800x600 (`dbuiforms.csv`); `EEUIBGenericBackground` scales edges to 800x600.
        let (psx, psy) = (size.width / 800.0, size.height / 600.0);
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();

        // Tiled parchment background (`dbuiback.csv` row 153: `camped.sst`, 4 x 3) + ornate silver frame (row 154, op 0.15)
        let pr = theme::scale_frac_rect(RECT_PANEL, size);
        let bg = iced_widget::image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill);
        layers.push(theme::place(bg, pr.x, pr.y, Length::Fixed(pr.width), Length::Fixed(pr.height)));
        let panel = SkinnedPanel::new(self.assets.panel.clone(), 0.15, true, psx, psy);
        layers.push(theme::place(panel, pr.x, pr.y, Length::Fixed(pr.width), Length::Fixed(pr.height)));

        // Title (`choose_custom_camp_label`, control 0: `tahoma_30`, black)
        let tr = theme::scale_frac_rect(RECT_TITLE, size);
        let fonts = &self.assets.fonts;
        let font = |control: u32| fonts.of(FORM_CUSTOM_CAMPAIGN, control);
        let designed_height = fonts.designed_height(FORM_CUSTOM_CAMPAIGN);
        let tk = TextLayout { fonts: &self.fonts, window_height: size.height, designed_height };
        let title =
            placed(tk.label(&self.snapshot.title, tr, font(CTL_TITLE), 0.0, Align::Center, false, Color::BLACK));
        layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));

        // Column headers (controls 5 & 6: `tahoma_14`, black)
        let llr = theme::scale_frac_rect(RECT_LIST_LABEL, size);
        let list_hdr = placed(tk.label(
            &self.snapshot.list_label,
            llr,
            font(CTL_LIST_LABEL),
            0.0,
            Align::Center,
            false,
            Color::BLACK,
        ));
        layers.push(theme::place(list_hdr, llr.x, llr.y, Length::Fixed(llr.width), Length::Fixed(llr.height)));

        let dlr = theme::scale_frac_rect(RECT_DESC_LABEL, size);
        let desc_hdr = placed(tk.label(
            &self.snapshot.description_label,
            dlr,
            font(CTL_DESCRIPTION_LABEL),
            0.0,
            Align::Center,
            false,
            Color::BLACK,
        ));
        layers.push(theme::place(desc_hdr, dlr.x, dlr.y, Length::Fixed(dlr.width), Length::Fixed(dlr.height)));

        // Description box (`choose_custom_camp_descrip_text_box`, control 1: `bgOp=0.4`)
        let dr = theme::scale_frac_rect(RECT_DESC_BOX, size);
        let box_font = self.fonts.control(font(CTL_DESCRIPTION_BOX), dr, BOX_BORDER, size.height, designed_height);
        // `UITextLabel` with `label_type == 1` (`ee_ui::labelobj::EeUiLabel::new`) always reserves
        // the 20 px scrollbar strip on the right (`text_rect.right = r.right - SCROLL_BAR_WIDTH - 1`).
        let inner = iced_core::Rectangle { width: dr.width - BOX_BORDER, height: dr.height - 2.0 * BOX_BORDER, ..dr };
        let desc_text: Element<'_, Message, R> = match &box_font {
            Some(font) => {
                let (glyphs, height) =
                    toolkit_text::multi_line_label(font, &self.snapshot.description, inner, 0.0, true);
                font.text(glyphs, Color::WHITE).width(Length::Fill).height(Length::Fixed(height)).into()
            }
            None => Space::new().into(),
        };
        let desc_scroll = scrollable(desc_text).width(Length::Fill).height(Length::Fill).style(|theme, status| {
            let mut st = scrollable::default(theme, status);
            st.vertical_rail.background = None;
            st.vertical_rail.border = Border::default();
            st
        });
        let desc_box = theme::bevel_frame(
            container(desc_scroll)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.4).into()),
                    border: Border::default(),
                    ..Default::default()
                })
                .into(),
            BOX_BORDER,
            true,
        );
        layers.push(theme::place(desc_box, dr.x, dr.y, Length::Fixed(dr.width), Length::Fixed(dr.height)));

        // Campaign list box (`choose_custom_camp_camp_list_box`, control 2: `bgOp=0.4`)
        let lr = theme::scale_frac_rect(RECT_LIST_BOX, size);
        let list_font = self.fonts.control(font(CTL_LIST_BOX), lr, BOX_BORDER, size.height, designed_height);
        let rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .campaigns
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let selected = self.snapshot.selected == Some(i);
                // the row's line at the text rectangle's left, a line height tall (`UILBString`)
                let (row_text, row_h): (Element<'_, Message, R>, f32) = match &list_font {
                    Some(font) => {
                        let mut glyphs = Vec::new();
                        font.place(name, 0.0, 1.0 + font.ascent() as f32, &mut glyphs);
                        (font.text(glyphs, Color::WHITE).into(), font.line_height() as f32 + 1.0)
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
                    .on_press(Message::SelectCampaign(i))
                    .into()
            })
            .collect();
        let list_box = theme::bevel_frame(
            container(scrollable(column(rows).spacing(0.0)).width(Length::Fill).height(Length::Fill).style(
                |theme, status| {
                    let mut st = scrollable::default(theme, status);
                    st.vertical_rail.background = None;
                    st.vertical_rail.border = Border::default();
                    st
                },
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.4).into()),
                border: Border::default(),
                ..Default::default()
            })
            .into(),
            BOX_BORDER,
            true,
        );
        let list_probed = ProbeWrap::new("campaign_list", "", list_box);
        layers.push(theme::place(list_probed, lr.x, lr.y, Length::Fixed(lr.width), Length::Fixed(lr.height)));

        // Cancel button (`choose_custom_camp_cancel_button`, control 3)
        let mut btn_skin = theme::flat_button_skin(0.5, 13.0 * sy);
        btn_skin.font = theme::sans(iced_core::font::Weight::Bold);
        let cr = theme::scale_frac_rect(RECT_BTN_CANCEL, size);
        let cancel_btn = FlatButton::new(btn_skin.clone(), "cancel", self.snapshot.cancel_label.clone())
            .placed_label(tk.button(&self.snapshot.cancel_label, cr, font(CTL_CANCEL), 2.0, Color::WHITE))
            .on_press(Message::Cancel);
        layers.push(theme::place(cancel_btn, cr.x, cr.y, Length::Fixed(cr.width), Length::Fixed(cr.height)));

        // OK button (`choose_custom_camp_ok_button`, control 4)
        let or = theme::scale_frac_rect(RECT_BTN_OK, size);
        let ok_btn = FlatButton::new(btn_skin, "ok", self.snapshot.ok_label.clone())
            .placed_label(tk.button(&self.snapshot.ok_label, or, font(CTL_OK), 2.0, Color::WHITE))
            .on_press(Message::Ok);
        layers.push(theme::place(ok_btn, or.x, or.y, Length::Fixed(or.width), Length::Fixed(or.height)));

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

/// The custom campaign selection event (`EE_SCREENS_CC_SELECT`).
pub const EVENT_SELECT: u32 = EE_SCREENS_CC_SELECT;

#[cfg(test)]
#[path = "custom_campaign_tests.rs"]
mod tests;
