//! The In-Game Save Game dialog (form 3, `in_game_scenario_save_game_screen`) in iced: the Caesar battle background,
//! ornate silver-framed [`SkinnedPanel`] (`EEGenericBack`, opacity 0.7), title, "Save As" label & edit box, scrollable
//! saved-games list, and Delete / Save / Cancel [`FlatButton`]s. All state changes and commands dispatch through
//! `screens::save_load`.

use ee_iced::{Element, FlatButton, PanelSkin, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::{alignment, Border, Color, Length, Rectangle, Size};
use iced_widget::{button, column, container, scrollable, text, text_input, Stack};

use super::theme::{self, DESIGN};
use crate::screens::custom_campaign::{EE_SCREENS_OP_FORM_LIST_COUNT, EE_SCREENS_TEXT_FORM_LIST_DATA};
use crate::screens::menus::EE_SCREENS_TEXT_EDIT;
use crate::screens::save_load::{
    SaveLoadHost, EE_SCREENS_GAME_IN_EDITOR, EE_SCREENS_OP_FORM_LIST_SELECTED, EE_SCREENS_SL_CANCEL_SAVE,
    EE_SCREENS_SL_DELETE, EE_SCREENS_SL_DISPLAY_NEW_FILE, EE_SCREENS_SL_SAVE_GAME, EE_SCREENS_SL_SAVE_SCENARIO,
};

/// Form and control IDs (`dbuiforms.csv` / `dbuicontrols.csv`).
pub const FORM_SAVE_GAME: u32 = 3;
pub const CONTROL_FILE_LIST: u32 = 4;
pub const CONTROL_SAVE_NAME: u32 = 5;

/// String IDs (`dbuicontrols.csv`).
const STR_TITLE_SAVE: u32 = 7001;
const STR_SAVE_AS: u32 = 7002;
const STR_DELETE: u32 = 7003;
const STR_CANCEL: u32 = 7004;
const STR_FILE_LIST_LABEL: u32 = 7005;

/// Colours (`dbuicontrols.csv`).
const TITLE_COLOR: Color = Color::from_rgb8(130, 20, 0);
const BUTTON_FOCUS_YELLOW: Color = Color::from_rgb8(255, 255, 0);
const LIST_SELECTED_BG: Color = Color::from_rgb8(0, 0, 255);
const LIST_HOVER_BG: Color = Color::from_rgba(0.15, 0.2, 0.45, 0.6);

/// Fractional rectangles from `dbuiback.csv` and `dbuicontrols.csv` (form 3).
const RECT_PANEL: [f32; 4] = [0.12515645, 0.18363939, 0.8760951, 0.9015025];
const RECT_TITLE: [f32; 4] = [0.37546933, 0.013355592, 0.62578225, 0.08347245];
const RECT_SAVE_AS_LABEL: [f32; 4] = [0.02503129, 0.09682804, 0.21652065, 0.13188648];
const RECT_SAVE_AS_EDIT: [f32; 4] = [0.21902378, 0.091819696, 0.844806, 0.13188648];
const RECT_LIST_LABEL: [f32; 4] = [0.12515645, 0.15025042, 0.8760951, 0.18363939];
const RECT_LIST_BOX: [f32; 4] = [0.15894869, 0.19365609, 0.84230286, 0.8914858];
const RECT_BTN_DELETE: [f32; 4] = [0.02503129, 0.9282137, 0.2740926, 0.9682805];
const RECT_BTN_SAVE: [f32; 4] = [0.37546933, 0.9282137, 0.6245307, 0.9682805];
const RECT_BTN_CANCEL: [f32; 4] = [0.72715896, 0.9282137, 0.97622025, 0.9682805];

/// Messages produced by the Save Game dialog widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    NameChanged(String),
    SelectFile(usize),
    Delete,
    Save,
    Cancel,
}

/// Actions sent from the graphics thread back to the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Sync the typed file name to the toolkit edit box (`control 5`).
    SetEditText { control: u32, text: String },
    /// Sync the selected file index to the toolkit list control (`EE_SCREENS_OP_FORM_LIST_SELECT`).
    SelectLine { form: u32, control: u32, line: u32 },
    /// Dispatch a `screens::save_load` event (`EE_SCREENS_SL_*`).
    Event(u32),
}

/// Snapshot of the save dialog's labels, file list, and current edit text (read on the UI thread).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub title: String,
    pub save_as_label: String,
    pub list_label: String,
    pub delete_label: String,
    pub save_label: String,
    pub cancel_label: String,
    pub file_name: String,
    pub files: Vec<String>,
    pub selected: Option<usize>,
    pub in_editor: bool,
}

impl Snapshot {
    pub fn read(host: &mut impl SaveLoadHost) -> Snapshot {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let title = string(STR_TITLE_SAVE);
        let save_as_label = string(STR_SAVE_AS);
        let list_label = string(STR_FILE_LIST_LABEL);
        let delete_label = string(STR_DELETE);
        let save_label = string(STR_TITLE_SAVE);
        let cancel_label = string(STR_CANCEL);

        let file_name = String::from_utf8_lossy(&host.text(EE_SCREENS_TEXT_EDIT, CONTROL_SAVE_NAME)).into_owned();
        let count = host.call(EE_SCREENS_OP_FORM_LIST_COUNT, FORM_SAVE_GAME, CONTROL_FILE_LIST, 0) as usize;
        let mut files = Vec::with_capacity(count);
        for i in 0..count {
            let raw = host.text(
                EE_SCREENS_TEXT_FORM_LIST_DATA,
                (FORM_SAVE_GAME << 24) | (CONTROL_FILE_LIST << 16) | ((i as u32) & 0xffff),
            );
            files.push(String::from_utf8_lossy(&raw).into_owned());
        }
        let sel_raw = host.call(EE_SCREENS_OP_FORM_LIST_SELECTED, FORM_SAVE_GAME + 1, CONTROL_FILE_LIST, 0);
        let selected = (sel_raw != u32::MAX && (sel_raw as usize) < files.len()).then_some(sel_raw as usize);
        let in_editor = host.call(EE_SCREENS_GAME_IN_EDITOR, 0, 0, 0) != 0;

        Snapshot {
            title,
            save_as_label,
            list_label,
            delete_label,
            save_label,
            cancel_label,
            file_name,
            files,
            selected,
            in_editor,
        }
    }
}

/// Graphics assets (`bkg_caesar_battle` 4 x 3 tiles and `EEGenericBack` panel skin).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
}

impl Assets {
    /// The pictures the overlay uploads before the screen's first frame (the full-screen background: iced_wgpu
    /// would upload it on a worker and draw nothing in its place for a few frames).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        vec![self.background.clone()]
    }

    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { background: theme::synthetic_background(95), panel: theme::synthetic_panel_skin() }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_caesar_battle", 4, 3)?;
        let panel = theme::load_panel_skin()?;
        Ok(Assets { background, panel })
    }
}

/// Save Game dialog state on the graphics thread.
pub struct SaveGameDialog {
    assets: Assets,
    snapshot: Snapshot,
}

pub(crate) fn delete_button_rect(size: Size) -> Rectangle {
    theme::scale_frac_rect(RECT_BTN_DELETE, size)
}

pub(crate) fn save_button_rect(size: Size) -> Rectangle {
    theme::scale_frac_rect(RECT_BTN_SAVE, size)
}

pub(crate) fn cancel_button_rect(size: Size) -> Rectangle {
    theme::scale_frac_rect(RECT_BTN_CANCEL, size)
}

impl SaveGameDialog {
    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        SaveGameDialog { assets, snapshot }
    }

    /// Replaces the full snapshot when form 3 (re)opens.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Refreshes the file list & selection without clobbering the user's in-progress typed file name.
    pub fn refresh_list(&mut self, snapshot: Snapshot) {
        let current_name = self.snapshot.file_name.clone();
        self.snapshot = snapshot;
        if !current_name.is_empty() {
            self.snapshot.file_name = current_name;
        }
    }

    pub fn file_name(&self) -> &str {
        &self.snapshot.file_name
    }

    pub fn selected(&self) -> Option<usize> {
        self.snapshot.selected
    }

    fn save_event(&self) -> u32 {
        if self.snapshot.in_editor {
            EE_SCREENS_SL_SAVE_SCENARIO
        } else {
            EE_SCREENS_SL_SAVE_GAME
        }
    }

    /// Processes a widget message; returns actions for the UI thread.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        match message {
            Message::NameChanged(text) => {
                self.snapshot.file_name = text.clone();
                vec![Action::SetEditText { control: CONTROL_SAVE_NAME, text }]
            }
            Message::SelectFile(idx) => {
                let Some(name) = self.snapshot.files.get(idx).cloned() else {
                    return Vec::new();
                };
                let already_selected = self.snapshot.selected == Some(idx);
                self.snapshot.selected = Some(idx);
                self.snapshot.file_name = name.clone();
                let mut actions = vec![
                    Action::SelectLine { form: FORM_SAVE_GAME, control: CONTROL_FILE_LIST, line: idx as u32 },
                    Action::SetEditText { control: CONTROL_SAVE_NAME, text: name },
                    Action::Event(EE_SCREENS_SL_DISPLAY_NEW_FILE),
                ];
                if already_selected {
                    actions.push(Action::Event(self.save_event()));
                }
                actions
            }
            Message::Delete => vec![Action::Event(EE_SCREENS_SL_DELETE)],
            Message::Save => vec![Action::Event(self.save_event())],
            Message::Cancel => vec![Action::Event(EE_SCREENS_SL_CANCEL_SAVE)],
        }
    }

    /// Lays out form 3 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        // Form 3 is designed at 800x600 (`dbuiforms.csv`); `EEUIBGenericBackground` scales edges to 800x600.
        let (psx, psy) = (size.width / 800.0, size.height / 600.0);
        let mut layers: Vec<Element<'_, Message, R>> = vec![iced_widget::image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into()];

        // Ornate silver-framed panel (`file_background_for_save_screen`, opacity 0.7)
        let pr = theme::scale_frac_rect(RECT_PANEL, size);
        layers.push(theme::place(
            SkinnedPanel::new(self.assets.panel.clone(), 0.7, true, psx, psy),
            pr.x,
            pr.y,
            Length::Fixed(pr.width),
            Length::Fixed(pr.height),
        ));

        // Title (`save_screen_title`, control 2: `times_new_roman36_bold`)
        let tr = theme::scale_frac_rect(RECT_TITLE, size);
        let title = container(
            text(self.snapshot.title.clone())
                .size(34.0 * sy)
                .font(theme::serif(iced_core::font::Weight::Bold))
                .color(TITLE_COLOR),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill);
        layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));

        // Save As label (`save_as_game_box_label`, control 6: `tahoma_16_bold`, black, right-aligned)
        let salr = theme::scale_frac_rect(RECT_SAVE_AS_LABEL, size);
        let save_as_label = container(
            text(self.snapshot.save_as_label.clone())
                .size(16.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(Color::BLACK),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(alignment::Horizontal::Right)
        .center_y(Length::Fill);
        layers.push(theme::place(save_as_label, salr.x, salr.y, Length::Fixed(salr.width), Length::Fixed(salr.height)));

        // Save As edit box (`save_as_game_edit_box`, control 5: `bgOp=1.0`, opaque black)
        let er = theme::scale_frac_rect(RECT_SAVE_AS_EDIT, size);
        let edit = text_input("", &self.snapshot.file_name)
            .on_input(Message::NameChanged)
            .on_submit(Message::Save)
            .font(theme::sans(iced_core::font::Weight::Normal))
            .size(14.0 * sy)
            .padding([4.0 * sy, 6.0 * sx])
            .width(Length::Fill)
            .style(|_theme, status| {
                let border_color = match status {
                    text_input::Status::Focused { .. } => Color::from_rgb8(0, 0, 255),
                    _ => Color::BLACK,
                };
                text_input::Style {
                    background: Color::BLACK.into(),
                    border: Border { color: border_color, width: 1.0, radius: 0.0.into() },
                    icon: Color::WHITE,
                    placeholder: Color::from_rgb8(160, 160, 160),
                    value: Color::WHITE,
                    selection: Color::from_rgb8(50, 100, 200),
                }
            });
        let edit_box = theme::bevel_frame(
            container(edit)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_y(Length::Fill)
                .style(|_| container::Style { background: Some(Color::BLACK.into()), ..Default::default() })
                .into(),
            2.0,
            true,
        );
        layers.push(theme::place(
            ProbeWrap::new("save_name", self.snapshot.file_name.clone(), edit_box),
            er.x,
            er.y,
            Length::Fixed(er.width),
            Length::Fixed(er.height),
        ));

        // File list label (`save_file_list_label`, control 3: `tahoma_16_bold`, black, left-aligned)
        let llr = theme::scale_frac_rect(RECT_LIST_LABEL, size);
        let list_label = container(
            text(self.snapshot.list_label.clone())
                .size(16.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(Color::BLACK),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(alignment::Horizontal::Left)
        .center_y(Length::Fill);
        layers.push(theme::place(list_label, llr.x, llr.y, Length::Fixed(llr.width), Length::Fixed(llr.height)));

        // File list box (`save_file_list_box`, control 4)
        let lbr = theme::scale_frac_rect(RECT_LIST_BOX, size);
        let row_font = theme::sans(iced_core::font::Weight::Normal);
        let row_size = 15.0 * sy;
        let mut items: Vec<Element<'_, Message, R>> = Vec::with_capacity(self.snapshot.files.len());
        for (idx, file_name) in self.snapshot.files.iter().enumerate() {
            let is_selected = self.snapshot.selected == Some(idx);
            let row_btn = button(
                text(file_name.clone())
                    .size(row_size)
                    .font(row_font)
                    .color(Color::WHITE)
                    .width(Length::Fill)
                    .align_x(alignment::Horizontal::Left),
            )
            .width(Length::Fill)
            .padding([3.0 * sy, 6.0 * sx])
            .on_press(Message::SelectFile(idx))
            .style(move |_theme, status| {
                let bg = if is_selected {
                    Some(LIST_SELECTED_BG.into())
                } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    Some(LIST_HOVER_BG.into())
                } else {
                    None
                };
                button::Style { background: bg, text_color: Color::WHITE, ..Default::default() }
            });
            items.push(row_btn.into());
        }
        let list_widget =
            container(scrollable(column(items).spacing(1.0 * sy)).width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([4.0 * sy, 4.0 * sx]);
        let selected_label =
            self.snapshot.selected.and_then(|i| self.snapshot.files.get(i)).cloned().unwrap_or_default();
        layers.push(theme::place(
            ProbeWrap::new("file_list", selected_label, list_widget),
            lbr.x,
            lbr.y,
            Length::Fixed(lbr.width),
            Length::Fixed(lbr.height),
        ));

        // Bottom framed action buttons (controls 7, 8, 9: `bgOp=1.0`, `tahoma_14`): Delete, Save, Cancel
        let mut btn_skin = theme::flat_button_skin(1.0, 15.0 * sy);
        btn_skin.font = theme::sans(iced_core::font::Weight::Normal);
        btn_skin.focus_color = BUTTON_FOCUS_YELLOW;

        let dr = delete_button_rect(size);
        layers.push(theme::place(
            FlatButton::new(btn_skin.clone(), "delete", self.snapshot.delete_label.clone()).on_press(Message::Delete),
            dr.x,
            dr.y,
            Length::Fixed(dr.width),
            Length::Fixed(dr.height),
        ));

        let sr = save_button_rect(size);
        layers.push(theme::place(
            FlatButton::new(btn_skin.clone(), "save", self.snapshot.save_label.clone()).on_press(Message::Save),
            sr.x,
            sr.y,
            Length::Fixed(sr.width),
            Length::Fixed(sr.height),
        ));

        let cr = cancel_button_rect(size);
        layers.push(theme::place(
            FlatButton::new(btn_skin, "cancel", self.snapshot.cancel_label.clone()).on_press(Message::Cancel),
            cr.x,
            cr.y,
            Length::Fixed(cr.width),
            Length::Fixed(cr.height),
        ));

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "save_game_tests.rs"]
mod tests;
