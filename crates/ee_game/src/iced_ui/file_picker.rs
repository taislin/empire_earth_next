//! Single Player Load Game (form 13, `single_player_load_game_screen`) and Scenario Picker (form 20,
//! `scenario_load_screen`) in iced.
//!
//! Both toolkit forms share the exact same layout in `dbuiback.csv` and `dbuicontrols.csv`: the Caesar battle
//! background, an ornate silver-framed [`SkinnedPanel`] (`EEGenericBack`, opacity 0.7), a centered title, a file-list
//! label, a scrollable file list box (with toolkit blue selection highlight), and three framed [`FlatButton`]s
//! (Load, Cancel, Delete). All state changes and commands dispatch through `screens::save_load`.

use ee_iced::{Element, FlatButton, PanelSkin, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::{alignment, Color, Length, Size};
use iced_widget::{button, column, container, scrollable, text, Stack};

use super::theme::{self, DESIGN};
use crate::screens::custom_campaign::{
    EE_SCREENS_OP_FORM_LIST_COUNT, EE_SCREENS_OP_FORM_LIST_SELECT, EE_SCREENS_TEXT_FORM_LIST_DATA,
};
use crate::screens::save_load::{
    SaveLoadHost, EE_SCREENS_OP_FORM_LIST_SELECTED, EE_SCREENS_SCL_CANCEL, EE_SCREENS_SCL_DELETE, EE_SCREENS_SCL_LOAD,
    EE_SCREENS_SPL_CANCEL, EE_SCREENS_SPL_DELETE, EE_SCREENS_SPL_LOAD,
};

/// Which file picker form this screen represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilePickerKind {
    /// Form 13 (`single_player_load_game_screen`).
    LoadGame,
    /// Form 20 (`scenario_load_screen`).
    Scenario,
}

impl FilePickerKind {
    pub const fn form_id(self) -> u32 {
        match self {
            FilePickerKind::LoadGame => 13,
            FilePickerKind::Scenario => 20,
        }
    }

    pub const fn list_control(self) -> u32 {
        match self {
            FilePickerKind::LoadGame => 4,
            FilePickerKind::Scenario => 3,
        }
    }

    pub const fn title_string(self) -> u32 {
        match self {
            FilePickerKind::LoadGame => 7059,
            FilePickerKind::Scenario => 7082,
        }
    }

    pub const fn list_label_string(self) -> u32 {
        match self {
            FilePickerKind::LoadGame => 7005,
            FilePickerKind::Scenario => 7081,
        }
    }

    pub const fn load_event(self) -> u32 {
        match self {
            FilePickerKind::LoadGame => EE_SCREENS_SPL_LOAD,
            FilePickerKind::Scenario => EE_SCREENS_SCL_LOAD,
        }
    }

    pub const fn cancel_event(self) -> u32 {
        match self {
            FilePickerKind::LoadGame => EE_SCREENS_SPL_CANCEL,
            FilePickerKind::Scenario => EE_SCREENS_SCL_CANCEL,
        }
    }

    pub const fn delete_event(self) -> u32 {
        match self {
            FilePickerKind::LoadGame => EE_SCREENS_SPL_DELETE,
            FilePickerKind::Scenario => EE_SCREENS_SCL_DELETE,
        }
    }
}

/// Shared button string ids (`dbuicontrols.csv`).
const STR_LOAD: u32 = 7000;
const STR_DELETE: u32 = 7003;
const STR_CANCEL: u32 = 7004;

/// Colours (`dbuicontrols.csv`).
const TITLE_COLOR: Color = Color::from_rgb8(130, 20, 0);
const BUTTON_FOCUS_YELLOW: Color = Color::from_rgb8(255, 255, 0);
const LIST_SELECTED_BG: Color = Color::from_rgb8(0, 0, 255);
const LIST_HOVER_BG: Color = Color::from_rgba(0.15, 0.2, 0.45, 0.6);

/// Fractional rectangles from `dbuiback.csv` and `dbuicontrols.csv` (identical for forms 13 and 20).
const RECT_PANEL: [f32; 4] = [0.12515645, 0.12520868, 0.8760951, 0.9015025];
const RECT_TITLE: [f32; 4] = [0.31289113, 0.013355592, 0.68836045, 0.08347245];
const RECT_LIST_LABEL: [f32; 4] = [0.12515645, 0.09015025, 0.62578225, 0.12353923];
const RECT_LIST_BOX: [f32; 4] = [0.15894869, 0.13522537, 0.84230286, 0.8914858];
const RECT_BTN_LOAD: [f32; 4] = [0.37546933, 0.9282137, 0.6245307, 0.9682805];
const RECT_BTN_CANCEL: [f32; 4] = [0.72715896, 0.9282137, 0.97622025, 0.9682805];
const RECT_BTN_DELETE: [f32; 4] = [0.02503129, 0.9282137, 0.2740926, 0.9682805];

/// Messages produced by the File Picker widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Load,
    Cancel,
    Delete,
    SelectFile(usize),
}

/// Actions sent from the graphics thread back to the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Sync the selected file index to the toolkit list control (`EE_SCREENS_OP_FORM_LIST_SELECT`).
    SelectLine { form: u32, control: u32, line: u32 },
    /// Dispatch a `screens::save_load` event (`EE_SCREENS_SPL_*` / `EE_SCREENS_SCL_*`).
    Event(u32),
}

/// Snapshot of the file picker's labels and current file list (read on the UI thread).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub title: String,
    pub list_label: String,
    pub load_label: String,
    pub cancel_label: String,
    pub delete_label: String,
    pub files: Vec<String>,
    pub selected: Option<usize>,
}

impl Snapshot {
    pub fn read(host: &mut impl SaveLoadHost, kind: FilePickerKind) -> Snapshot {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let title = string(kind.title_string());
        let list_label = string(kind.list_label_string());
        let load_label = string(STR_LOAD);
        let cancel_label = string(STR_CANCEL);
        let delete_label = string(STR_DELETE);

        let form = kind.form_id();
        let control = kind.list_control();
        let count = host.call(EE_SCREENS_OP_FORM_LIST_COUNT, form, control, 0) as usize;
        let mut files = Vec::with_capacity(count);
        for i in 0..count {
            let raw = host.text(EE_SCREENS_TEXT_FORM_LIST_DATA, (form << 24) | (control << 16) | ((i as u32) & 0xffff));
            files.push(String::from_utf8_lossy(&raw).into_owned());
        }
        let sel_raw = host.call(EE_SCREENS_OP_FORM_LIST_SELECTED, form + 1, control, 0);
        let selected = (sel_raw != u32::MAX && (sel_raw as usize) < files.len()).then_some(sel_raw as usize);

        Snapshot { title, list_label, load_label, cancel_label, delete_label, files, selected }
    }
}

/// Shared graphics assets (`bkg_caesar_battle` 4 x 3 tiles and `EEGenericBack` panel skin).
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
        Assets { background: theme::synthetic_background(90), panel: theme::synthetic_panel_skin() }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_caesar_battle", 4, 3)?;
        let panel = theme::load_panel_skin()?;
        Ok(Assets { background, panel })
    }
}

/// The File Picker screen state.
pub struct FilePicker {
    kind: FilePickerKind,
    assets: Assets,
    snapshot: Snapshot,
}

impl FilePicker {
    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    pub fn new(kind: FilePickerKind, assets: Assets, snapshot: Snapshot) -> Self {
        FilePicker { kind, assets, snapshot }
    }

    /// Refreshes the full snapshot when the screen (re)opens or when the toolkit file list updates.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    pub fn kind(&self) -> FilePickerKind {
        self.kind
    }

    pub fn selected(&self) -> Option<usize> {
        self.snapshot.selected
    }

    pub fn files(&self) -> &[String] {
        &self.snapshot.files
    }

    /// Processes a widget message; returns actions for the UI thread.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        match message {
            Message::Load => vec![Action::Event(self.kind.load_event())],
            Message::Cancel => vec![Action::Event(self.kind.cancel_event())],
            Message::Delete => vec![Action::Event(self.kind.delete_event())],
            Message::SelectFile(idx) => {
                if idx >= self.snapshot.files.len() {
                    return Vec::new();
                }
                let form = self.kind.form_id();
                let control = self.kind.list_control();
                if self.snapshot.selected == Some(idx) {
                    // Second click on the already-selected file loads it (matching double-click).
                    vec![Action::SelectLine { form, control, line: idx as u32 }, Action::Event(self.kind.load_event())]
                } else {
                    self.snapshot.selected = Some(idx);
                    vec![Action::SelectLine { form, control, line: idx as u32 }]
                }
            }
        }
    }

    /// The screen laid out at `size` (`R`: the game's renderer, or a test's).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let sy800 = size.height / 600.0;
        let mut layers: Vec<Element<'_, Message, R>> = vec![iced_widget::image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into()];

        // Ornate silver-framed panel (`EEGenericBack`, opacity 0.7; forms 13 & 20 are designed at 800 x 600)
        let panel_rect = theme::scale_frac_rect(RECT_PANEL, size);
        layers.push(theme::place(
            SkinnedPanel::new(self.assets.panel.clone(), 0.7, true, size.width / 800.0, size.height / 600.0),
            panel_rect.x,
            panel_rect.y,
            Length::Fixed(panel_rect.width),
            Length::Fixed(panel_rect.height),
        ));

        // Title (`sp_load_screen_title` / `sl_load_screen_title`, `times_new_roman36_bold`)
        let title_rect = theme::scale_frac_rect(RECT_TITLE, size);
        let title = container(
            text(self.snapshot.title.clone())
                .size(41.2 * sy)
                .font(theme::serif(iced_core::font::Weight::Bold))
                .color(TITLE_COLOR),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill);
        layers.push(theme::place(
            title,
            title_rect.x,
            title_rect.y + 2.0 * sy,
            Length::Fixed(title_rect.width),
            Length::Fixed(title_rect.height),
        ));

        // List label (`sp_load_file_list_label` / `sl_load_file_label`, `tahoma_16_bold` scaled from 800 x 600)
        let label_rect = theme::scale_frac_rect(RECT_LIST_LABEL, size);
        let list_label = text(self.snapshot.list_label.clone())
            .size(16.0 * sy800)
            .font(theme::sans(iced_core::font::Weight::Bold))
            .color(Color::BLACK);
        layers.push(theme::place(
            list_label,
            label_rect.x,
            label_rect.y,
            Length::Fixed(label_rect.width),
            Length::Fixed(label_rect.height),
        ));

        // Three bottom FlatButtons in exact toolkit control order: Load, Cancel, Delete (`tahoma_14` scaled from 800 x 600)
        let mut btn_skin = theme::flat_button_skin(0.75, 14.0 * sy800);
        btn_skin.focus_color = BUTTON_FOCUS_YELLOW;

        let buttons: [(&'static str, &str, Message, [f32; 4], bool); 3] = [
            ("load", &self.snapshot.load_label, Message::Load, RECT_BTN_LOAD, true),
            ("cancel", &self.snapshot.cancel_label, Message::Cancel, RECT_BTN_CANCEL, false),
            ("delete", &self.snapshot.delete_label, Message::Delete, RECT_BTN_DELETE, false),
        ];
        for (key, label, msg, rect, focused) in buttons {
            let r = theme::scale_frac_rect(rect, size);
            let mut skin = btn_skin.clone();
            if focused {
                skin.text_color = BUTTON_FOCUS_YELLOW;
            }
            let btn = FlatButton::new(skin, key, label).on_press(msg);
            layers.push(theme::place(btn, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Scrollable file list box (`sp_load_file_list_box` / `sl_load_file_list`), probed in control order after buttons
        let list_rect = theme::scale_frac_rect(RECT_LIST_BOX, size);
        let font = theme::sans(iced_core::font::Weight::Normal);
        let row_size = 14.0 * sy800;
        let rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .files
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let is_selected = self.snapshot.selected == Some(i);
                let label = text(name.clone())
                    .size(row_size)
                    .font(font)
                    .color(Color::WHITE)
                    .align_y(alignment::Vertical::Center);
                button(label)
                    .width(Length::Fill)
                    .padding([3.0 * sy, 6.0 * sx])
                    .on_press(Message::SelectFile(i))
                    .style(move |_theme, status| {
                        let bg = if is_selected {
                            Some(LIST_SELECTED_BG.into())
                        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                            Some(LIST_HOVER_BG.into())
                        } else {
                            None
                        };
                        button::Style { background: bg, text_color: Color::WHITE, ..Default::default() }
                    })
                    .into()
            })
            .collect();

        let list_content: Element<'_, Message, R> =
            scrollable(column(rows).width(Length::Fill)).width(Length::Fill).height(Length::Fill).into();
        let selected_label =
            self.snapshot.selected.and_then(|i| self.snapshot.files.get(i)).cloned().unwrap_or_default();
        let probed_list = ProbeWrap::new("file_list", selected_label, list_content);
        layers.push(theme::place(
            probed_list,
            list_rect.x,
            list_rect.y,
            Length::Fixed(list_rect.width),
            Length::Fixed(list_rect.height),
        ));

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

/// Explicit re-export of the list selection op used by `iced_ui/mod.rs` when dispatching `Action::SelectLine`.
pub const OP_FORM_LIST_SELECT: u32 = EE_SCREENS_OP_FORM_LIST_SELECT;

#[cfg(test)]
#[path = "file_picker_tests.rs"]
mod tests;
