//! The Custom Campaign Picker dialog (form 34, `choose_custom_campaign_form`) in iced: the ornate silver panel
//! (`EEGenericBack`), centered title, custom campaign list with blue selection highlight, scrollable campaign
//! description pane, and OK / Cancel buttons. All selections and button presses dispatch through
//! `screens::custom_campaign`.

use ee_iced::{Element, FlatButton, PanelSkin, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::{alignment, Border, Color, Length, Size};
use iced_widget::{button, column, container, scrollable, text, Stack};

use super::theme::{self, DESIGN};
use crate::screens::custom_campaign::{
    CustomCampaignHost, EE_SCREENS_CC_CANCEL, EE_SCREENS_CC_OK, EE_SCREENS_CC_SELECT, EE_SCREENS_OP_FORM_LIST_COUNT,
    EE_SCREENS_OP_FORM_LIST_SELECTION, EE_SCREENS_TEXT_FORM_LIST_DATA,
};
use crate::screens::menus::EE_SCREENS_TEXT_CAMPAIGN_DESCRIPTION;

/// Form ID (`dbuiforms.csv`, `choose_custom_campaign_form`).
pub const FORM_CUSTOM_CAMPAIGN: u32 = 34;
/// Campaign list control ID (`dbuicontrols.csv`, `choose_custom_camp_camp_list_box`).
pub const CTL_CAMPAIGN_LIST: u32 = 2;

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
        let description = String::from_utf8_lossy(&host.text(EE_SCREENS_TEXT_CAMPAIGN_DESCRIPTION, 0)).into_owned();

        Snapshot { title, list_label, description_label, ok_label, cancel_label, campaigns, selected, description }
    }
}

/// Graphics assets for the Custom Campaign Picker (`EEGenericBack.png`).
#[derive(Clone)]
pub struct Assets {
    panel: PanelSkin,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { panel: theme::synthetic_panel_skin() }
    }

    pub fn load() -> Result<Assets, String> {
        let panel = theme::load_panel_skin()?;
        Ok(Assets { panel })
    }
}

/// Custom Campaign Picker dialog state on the graphics thread.
pub struct CustomCampaignDialog {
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
pub(crate) fn list_box_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_LIST_BOX, size)
}

impl CustomCampaignDialog {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        CustomCampaignDialog { assets, snapshot }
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
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();

        // Ornate silver panel (`choose_custom_campaign_border_bg`, opacity 0.75)
        let pr = theme::scale_frac_rect(RECT_PANEL, size);
        let panel = SkinnedPanel::new(self.assets.panel.clone(), 0.75, true, sx, sy);
        layers.push(theme::place(panel, pr.x, pr.y, Length::Fixed(pr.width), Length::Fixed(pr.height)));

        // Title (`choose_custom_camp_label`, control 0)
        let tr = theme::scale_frac_rect(RECT_TITLE, size);
        let title = container(
            text(self.snapshot.title.clone())
                .size(22.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(Color::WHITE),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill);
        layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));

        // Column headers (controls 5 & 6)
        let llr = theme::scale_frac_rect(RECT_LIST_LABEL, size);
        let list_hdr = container(
            text(self.snapshot.list_label.clone())
                .size(14.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(Color::WHITE),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill);
        layers.push(theme::place(list_hdr, llr.x, llr.y, Length::Fixed(llr.width), Length::Fixed(llr.height)));

        let dlr = theme::scale_frac_rect(RECT_DESC_LABEL, size);
        let desc_hdr = container(
            text(self.snapshot.description_label.clone())
                .size(14.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(Color::WHITE),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill);
        layers.push(theme::place(desc_hdr, dlr.x, dlr.y, Length::Fixed(dlr.width), Length::Fixed(dlr.height)));

        // Description box (`choose_custom_camp_descrip_text_box`, control 1)
        let dr = theme::scale_frac_rect(RECT_DESC_BOX, size);
        let desc_scroll = scrollable(
            container(
                text(self.snapshot.description.clone())
                    .size(13.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(Color::WHITE),
            )
            .padding([6.0 * sy, 8.0 * sx])
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill);
        let desc_box = container(desc_scroll).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
            background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.4).into()),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });
        layers.push(theme::place(desc_box, dr.x, dr.y, Length::Fixed(dr.width), Length::Fixed(dr.height)));

        // Campaign list box (`choose_custom_camp_camp_list_box`, control 2)
        let lr = theme::scale_frac_rect(RECT_LIST_BOX, size);
        let rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .campaigns
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let selected = self.snapshot.selected == Some(i);
                let row_text = text(name.clone())
                    .size(13.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(Color::WHITE)
                    .align_x(alignment::Horizontal::Left);
                button(row_text)
                    .width(Length::Fill)
                    .padding([3.0 * sy, 6.0 * sx])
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
        let list_box = container(scrollable(column(rows).spacing(1.0)).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.4).into()),
                border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                ..Default::default()
            });
        let list_probed = ProbeWrap::new("campaign_list", "", list_box);
        layers.push(theme::place(list_probed, lr.x, lr.y, Length::Fixed(lr.width), Length::Fixed(lr.height)));

        // Cancel button (`choose_custom_camp_cancel_button`, control 3)
        let mut btn_skin = theme::flat_button_skin(0.5, 13.0 * sy);
        btn_skin.font = theme::sans(iced_core::font::Weight::Bold);
        let cr = theme::scale_frac_rect(RECT_BTN_CANCEL, size);
        let cancel_btn =
            FlatButton::new(btn_skin.clone(), "cancel", self.snapshot.cancel_label.clone()).on_press(Message::Cancel);
        layers.push(theme::place(cancel_btn, cr.x, cr.y, Length::Fixed(cr.width), Length::Fixed(cr.height)));

        // OK button (`choose_custom_camp_ok_button`, control 4)
        let or = theme::scale_frac_rect(RECT_BTN_OK, size);
        let ok_btn = FlatButton::new(btn_skin, "ok", self.snapshot.ok_label.clone()).on_press(Message::Ok);
        layers.push(theme::place(ok_btn, or.x, or.y, Length::Fixed(or.width), Length::Fixed(or.height)));

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

/// The custom campaign selection event (`EE_SCREENS_CC_SELECT`).
pub const EVENT_SELECT: u32 = EE_SCREENS_CC_SELECT;

#[cfg(test)]
#[path = "custom_campaign_tests.rs"]
mod tests;
