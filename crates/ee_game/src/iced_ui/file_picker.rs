//! Single Player Load Game (form 13, `single_player_load_game_screen`), In-Game Load Game (form 4,
//! `in_game_scenario_load_game_screen`), and Scenario Picker (form 20, `scenario_load_screen`) in iced.
//!
//! All three toolkit forms share the exact same layout in `dbuiback.csv` and `dbuicontrols.csv`: the Caesar battle
//! background, an ornate silver-framed [`SkinnedPanel`] (`EEGenericBack`, opacity 0.7), a centered title, a file-list
//! label, a scrollable file list box (with toolkit blue selection highlight), and three framed [`FlatButton`]s
//! (Load, Cancel, Delete — opacity 0.75 on forms 13 & 20, 1.0 on form 4). State changes and commands dispatch through
//! `screens::save_load` (and form 4's Cancel triggers its toolkit control 2 `EEUIECancel` event).

use ee_iced::{Element, FlatButton, PanelSkin, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::{Color, Length, Size};
use iced_widget::{button, column, scrollable, Space, Stack};

use super::theme;
use super::toolkit_text::{Align, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use crate::screens::custom_campaign::{
    EE_SCREENS_OP_FORM_LIST_COUNT, EE_SCREENS_OP_FORM_LIST_SELECT, EE_SCREENS_TEXT_FORM_LIST_DATA,
};
use crate::screens::save_load::{
    SaveLoadHost, EE_SCREENS_GAME_IN_EDITOR, EE_SCREENS_GAME_SCREEN_ACTIVE, EE_SCREENS_OP_FORM_LIST_SELECTED,
    EE_SCREENS_SCL_CANCEL, EE_SCREENS_SCL_DELETE, EE_SCREENS_SCL_LOAD, EE_SCREENS_SL_DELETE, EE_SCREENS_SL_LOAD_GAME,
    EE_SCREENS_SL_LOAD_SCENARIO, EE_SCREENS_SPL_CANCEL, EE_SCREENS_SPL_DELETE, EE_SCREENS_SPL_LOAD,
};

/// Form 4 (`in_game_scenario_load_game_screen`) Cancel button control index (`mFormIndex = 2`, `loads_cancel_button`).
pub const IN_GAME_LOAD_CANCEL_CONTROL: u32 = 2;

/// Which file picker form this screen represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilePickerKind {
    /// Form 13 (`single_player_load_game_screen`).
    LoadGame,
    /// Form 4 (`in_game_scenario_load_game_screen`).
    InGameLoad,
    /// Form 20 (`scenario_load_screen`).
    Scenario,
}

impl FilePickerKind {
    pub const fn form_id(self) -> u32 {
        match self {
            FilePickerKind::LoadGame => 13,
            FilePickerKind::InGameLoad => 4,
            FilePickerKind::Scenario => 20,
        }
    }

    pub const fn list_control(self) -> u32 {
        match self {
            FilePickerKind::LoadGame | FilePickerKind::InGameLoad => 4,
            FilePickerKind::Scenario => 3,
        }
    }

    pub const fn title_string(self) -> u32 {
        match self {
            FilePickerKind::LoadGame | FilePickerKind::InGameLoad => 7059,
            FilePickerKind::Scenario => 7082,
        }
    }

    pub const fn list_label_string(self) -> u32 {
        match self {
            FilePickerKind::LoadGame | FilePickerKind::InGameLoad => 7005,
            FilePickerKind::Scenario => 7081,
        }
    }

    /// The form's text controls (`mFormIndex`): the title, the list's label, the list, Load, Cancel, Delete.
    pub const fn text_controls(self) -> [u32; 6] {
        match self {
            FilePickerKind::LoadGame | FilePickerKind::InGameLoad => [6, 5, 4, 1, 2, 3],
            FilePickerKind::Scenario => [5, 4, 3, 0, 1, 2],
        }
    }

    /// Button background opacity from `dbuicontrols.csv` (1.0 on form 4, 0.75 on forms 13 & 20).
    pub const fn button_opacity(self) -> f32 {
        match self {
            FilePickerKind::InGameLoad => 1.0,
            FilePickerKind::LoadGame | FilePickerKind::Scenario => 0.75,
        }
    }

    pub const fn load_event(self) -> u32 {
        match self {
            FilePickerKind::LoadGame => EE_SCREENS_SPL_LOAD,
            FilePickerKind::InGameLoad => EE_SCREENS_SL_LOAD_GAME,
            FilePickerKind::Scenario => EE_SCREENS_SCL_LOAD,
        }
    }

    pub const fn cancel_event(self) -> u32 {
        match self {
            FilePickerKind::LoadGame => EE_SCREENS_SPL_CANCEL,
            // Form 4's Cancel is `EEUIECancel` attached to toolkit control 2 (`IN_GAME_LOAD_CANCEL_CONTROL`).
            FilePickerKind::InGameLoad => 0,
            FilePickerKind::Scenario => EE_SCREENS_SCL_CANCEL,
        }
    }

    pub const fn delete_event(self) -> u32 {
        match self {
            FilePickerKind::LoadGame => EE_SCREENS_SPL_DELETE,
            FilePickerKind::InGameLoad => EE_SCREENS_SL_DELETE,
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
    /// Dispatch a `screens::save_load` event (`EE_SCREENS_SPL_*` / `EE_SCREENS_SCL_*` / `EE_SCREENS_SL_*`).
    Event(u32),
    /// Trigger a toolkit button control (`ButtonUp`) on the active form (used for form 4's `EEUIECancel`).
    TriggerControl(u32),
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
    pub in_editor: bool,
    pub screen_active: bool,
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
        let in_editor = kind == FilePickerKind::InGameLoad && host.call(EE_SCREENS_GAME_IN_EDITOR, 0, 0, 0) != 0;
        let screen_active =
            kind == FilePickerKind::InGameLoad && host.call(EE_SCREENS_GAME_SCREEN_ACTIVE, 0, 0, 0) != 0;

        Snapshot {
            title,
            list_label,
            load_label,
            cancel_label,
            delete_label,
            files,
            selected,
            in_editor,
            screen_active,
        }
    }
}

/// Shared graphics assets (`bkg_caesar_battle` 4 x 3 tiles and `EEGenericBack` panel skin).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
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
            background: theme::synthetic_background(90),
            panel: theme::synthetic_panel_skin(),
            fonts: fonts(&UiDb::repo()).expect("forms 4, 13 and 20's fonts"),
        }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_caesar_battle", 4, 3)?;
        let panel = theme::load_panel_skin()?;
        Ok(Assets { background, panel, fonts: fonts(db)? })
    }
}

/// The File Picker screen state.
pub struct FilePicker {
    kind: FilePickerKind,
    assets: Assets,
    snapshot: Snapshot,
    /// The toolkit's fonts for the texts (`toolkit_text`).
    fonts: FontCache,
}

/// The fonts of the three forms' text controls, from their `dbuicontrols` records.
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    let kinds = [FilePickerKind::LoadGame, FilePickerKind::InGameLoad, FilePickerKind::Scenario];
    let controls = kinds.map(|k| (k.form_id(), k.text_controls()));
    db.screen_fonts(&controls.iter().map(|(form, c)| (*form, &c[..])).collect::<Vec<_>>())
}

impl FilePicker {
    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    pub fn new(kind: FilePickerKind, assets: Assets, snapshot: Snapshot) -> Self {
        FilePicker { kind, assets, snapshot, fonts: FontCache::default() }
    }

    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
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

    fn active_load_event(&self) -> u32 {
        if self.kind == FilePickerKind::InGameLoad && !self.snapshot.screen_active && self.snapshot.in_editor {
            EE_SCREENS_SL_LOAD_SCENARIO
        } else {
            self.kind.load_event()
        }
    }

    /// Processes a widget message; returns actions for the UI thread.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        match message {
            Message::Load => vec![Action::Event(self.active_load_event())],
            Message::Cancel => match self.kind {
                FilePickerKind::InGameLoad => vec![Action::TriggerControl(IN_GAME_LOAD_CANCEL_CONTROL)],
                _ => vec![Action::Event(self.kind.cancel_event())],
            },
            Message::Delete => vec![Action::Event(self.kind.delete_event())],
            Message::SelectFile(idx) => {
                if idx >= self.snapshot.files.len() {
                    return Vec::new();
                }
                let form = self.kind.form_id();
                let control = self.kind.list_control();
                if self.snapshot.selected == Some(idx) {
                    // Second click on the already-selected file loads it (matching double-click).
                    vec![
                        Action::SelectLine { form, control, line: idx as u32 },
                        Action::Event(self.active_load_event()),
                    ]
                } else {
                    self.snapshot.selected = Some(idx);
                    vec![Action::SelectLine { form, control, line: idx as u32 }]
                }
            }
        }
    }

    /// The screen laid out at `size` (`R`: the game's renderer, or a test's).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sy800 = size.height / 600.0;
        let form = self.kind.form_id();
        let [ctl_title, ctl_label, ctl_list, ctl_load, ctl_cancel, ctl_delete] = self.kind.text_controls();
        let font = |control: u32| self.assets.fonts.of(form, control);
        let designed_height = self.assets.fonts.designed_height(form);
        let tk = TextLayout { fonts: &self.fonts, window_height: size.height, designed_height };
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
        let title =
            placed(tk.label(&self.snapshot.title, title_rect, font(ctl_title), 0.0, Align::Center, false, TITLE_COLOR));
        layers.push(theme::place(
            title,
            title_rect.x,
            title_rect.y,
            Length::Fixed(title_rect.width),
            Length::Fixed(title_rect.height),
        ));

        // List label (`sp_load_file_list_label` / `sl_load_file_label`, `tahoma_16_bold` scaled from 800 x 600)
        let label_rect = theme::scale_frac_rect(RECT_LIST_LABEL, size);
        let list_label = placed(tk.label(
            &self.snapshot.list_label,
            label_rect,
            font(ctl_label),
            0.0,
            Align::Left,
            false,
            Color::BLACK,
        ));
        layers.push(theme::place(
            list_label,
            label_rect.x,
            label_rect.y,
            Length::Fixed(label_rect.width),
            Length::Fixed(label_rect.height),
        ));

        // Three bottom FlatButtons in exact toolkit control order: Load, Cancel, Delete (`tahoma_14` scaled from 800 x 600)
        let mut btn_skin = theme::flat_button_skin(self.kind.button_opacity(), 14.0 * sy800);
        btn_skin.focus_color = BUTTON_FOCUS_YELLOW;

        let buttons: [ButtonRow<'_>; 3] = [
            ("load", &self.snapshot.load_label, Message::Load, RECT_BTN_LOAD, true, ctl_load),
            ("cancel", &self.snapshot.cancel_label, Message::Cancel, RECT_BTN_CANCEL, false, ctl_cancel),
            ("delete", &self.snapshot.delete_label, Message::Delete, RECT_BTN_DELETE, false, ctl_delete),
        ];
        for (key, label, msg, rect, focused, control) in buttons {
            let r = theme::scale_frac_rect(rect, size);
            let mut skin = btn_skin.clone();
            if focused {
                skin.text_color = BUTTON_FOCUS_YELLOW;
            }
            let placed_label = tk.button(label, r, font(control), BUTTON_BORDER, skin.text_color);
            let btn = FlatButton::new(skin, key, label).placed_label(placed_label).on_press(msg);
            layers.push(theme::place(btn, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Scrollable file list box (`sp_load_file_list_box` / `sl_load_file_list`), probed in control order after buttons
        let list_rect = theme::scale_frac_rect(RECT_LIST_BOX, size);
        // the list's rows: its record's font (a file list scales it to the window), a line height each (`UILBString`)
        let list_font = self.fonts.control(font(ctl_list), list_rect, 0.0, size.height, designed_height);
        let rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .files
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let is_selected = self.snapshot.selected == Some(i);
                let (label, row_h): (Element<'_, Message, R>, f32) = match &list_font {
                    Some(f) => {
                        let mut glyphs = Vec::new();
                        f.place(name, 1.0, f.ascent() as f32, &mut glyphs);
                        (f.text(glyphs, Color::WHITE).into(), f.line_height() as f32)
                    }
                    None => (Space::new().into(), 0.0),
                };
                button(label)
                    .width(Length::Fill)
                    .height(Length::Fixed(row_h))
                    .padding(0)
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

/// A placed text as an element (nothing when there is no text).
fn placed<'a, R: UiRenderer + 'static>(text: Option<ee_iced::PlacedText>) -> Element<'a, Message, R> {
    match text {
        Some(t) => t.into(),
        None => Space::new().into(),
    }
}

/// A bottom button: its probe key, label, message, rectangle, whether it has the focus colour, its control.
type ButtonRow<'a> = (&'static str, &'a str, Message, [f32; 4], bool, u32);

/// The buttons' border (`dbuicontrols`: 2).
const BUTTON_BORDER: f32 = 2.0;

/// Explicit re-export of the list selection op used by `iced_ui/mod.rs` when dispatching `Action::SelectLine`.
pub const OP_FORM_LIST_SELECT: u32 = EE_SCREENS_OP_FORM_LIST_SELECT;

#[cfg(test)]
#[path = "file_picker_tests.rs"]
mod tests;
