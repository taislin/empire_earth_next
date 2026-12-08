//! The Civilization Builder screen (form 7 `civbuilder_main_form`) and its modal sub-dialogs
//! (form 15 `civbuilder_new_civilization_form`, form 16 `civbuilder_save_civilization_form`,
//! form 17 `civbuilder_load_civilization_form`) in iced.
//!
//! All state changes are dispatched through `screens::civ_builder` and `screens::civ_whole`
//! (`Action::Event`, `Action::BuyUpgrade`, `Action::ReturnUpgrade`, `Action::SetEditText`,
//! `Action::SelectFile`), never touching the simulation world directly. Layout coordinates follow
//! `dbuicontrols.csv` and `dbuiback.csv`, expressed as fractions of the 1024 x 768 design canvas
//! and scaled to the viewport.

use ee_iced::{ButtonSkin, Element, FlatButton, PanelSkin, ProbeWrap, Rgba, SkinnedButton, SkinnedPanel, UiRenderer};
use iced_core::{Border, Color, ContentFit, Length, Rectangle, Size};
use iced_widget::{button, column, container, image, row, scrollable, text_input, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::{Align, ControlFont, Face, FontCache, FontScale, TextLayout};
use crate::screens::civ_builder::{
    EE_SCREENS_CB_ACCEPT_CHANGES, EE_SCREENS_CB_ACCEPT_CHANGE_NAME, EE_SCREENS_CB_ACCEPT_LOAD,
    EE_SCREENS_CB_ACCEPT_SAVE, EE_SCREENS_CB_CANCEL_CHANGES, EE_SCREENS_CB_CANCEL_LOAD, EE_SCREENS_CB_CANCEL_NAME,
    EE_SCREENS_CB_CANCEL_SAVE, EE_SCREENS_CB_DELETE, EE_SCREENS_CB_SAVE_NAME_SELECTED, EE_SCREENS_CB_SHOW_CHANGE_NAME,
    EE_SCREENS_CB_SHOW_LOAD, EE_SCREENS_CB_SHOW_SAVE,
};
use crate::screens::civ_list::{self, TOKEN_CATEGORY, TOKEN_NAME, TOKEN_POINTS, TOKEN_UPGRADE, TOKEN_VALUE};
use crate::screens::civ_whole::IDS_SPECIAL_POWERS;

/// Form IDs (`dbuiforms.csv`).
pub const FORM_CIV_BUILDER: u32 = 7;
pub const FORM_CIV_NAME: u32 = 15;
pub const FORM_CIV_SAVE: u32 = 16;
pub const FORM_CIV_LOAD: u32 = 17;

/// Toolkit control IDs on form 7 (`civbuilder_main_form`).
pub const CTL_NAME_TITLE: u32 = 196;
pub const CTL_NEW_CIV: u32 = 197;
pub const CTL_LOAD_CIV: u32 = 198;
pub const CTL_AVAILABLE_LIST: u32 = 203;
pub const CTL_PURCHASED_LIST: u32 = 204;
pub const CTL_POINTS_SPENT: u32 = 206;
pub const CTL_POINTS_LEFT_LABEL: u32 = 209;
pub const CTL_POINTS_LEFT: u32 = 210;
pub const CTL_SAVE_CIV: u32 = 211;
pub const CTL_EXIT_CIV: u32 = 212;
pub const CTL_ACCEPT_CIV: u32 = 448;

/// Toolkit control IDs on form 15 (`civbuilder_new_civilization_form`).
pub const CTL_NEW_NAME_EDIT: u32 = 410;
pub const CTL_NEW_NAME_OK: u32 = 411;
pub const CTL_NEW_NAME_CANCEL: u32 = 412;

/// Toolkit control IDs on form 16 (`civbuilder_save_civilization_form`).
pub const CTL_SAVE_FILE_LIST: u32 = 420;
pub const CTL_SAVE_DELETE: u32 = 421;
pub const CTL_SAVE_OK: u32 = 422;
pub const CTL_SAVE_CANCEL: u32 = 423;
pub const CTL_SAVE_NAME_EDIT: u32 = 562;

/// Toolkit control IDs on form 17 (`civbuilder_load_civilization_form`).
pub const CTL_LOAD_FILE_LIST: u32 = 425;
pub const CTL_LOAD_DELETE: u32 = 426;
pub const CTL_LOAD_OK: u32 = 427;
pub const CTL_LOAD_CANCEL: u32 = 428;

/// String IDs (`dbuicontrols.csv`).
const STR_LOAD: u32 = 7000;
const STR_SAVE: u32 = 7001;
const STR_SAVE_TITLE: u32 = 7002;
const STR_DELETE: u32 = 7003;
const STR_CANCEL: u32 = 7004;
const STR_OK: u32 = 7021;
const STR_COST: u32 = 7034;
const STR_PURCHASED_BONUSES: u32 = 7038;
const STR_AVAILABLE_BONUSES: u32 = 7039;
const STR_TOTAL_POINTS_SPENT: u32 = 7040;
const STR_POINTS_LEFT: u32 = 7041;
const STR_CIV_NAME: u32 = 7064;
const STR_NEW_CIV: u32 = 29785;
const STR_HELP_SAVE: u32 = 29788;
const STR_HELP_LOAD: u32 = 29789;
const STR_HELP_ACCEPT: u32 = 29790;
const STR_HELP_EXIT: u32 = 29791;

/// Converts fractional `dbuicontrols.csv` offsets into 1024 x 768 design coordinates.
const fn frac_rect(left: f32, top: f32, right: f32, bottom: f32) -> [f32; 4] {
    [left * DESIGN.width, top * DESIGN.height, right * DESIGN.width, bottom * DESIGN.height]
}

// Form 7 rectangles (`dbuicontrols.csv`)
const RECT_TITLE: [f32; 4] = frac_rect(0.287_859_83, 0.116_861_43, 0.674_593_27, 0.153_589_31);
const RECT_NEW_CIV: [f32; 4] = frac_rect(0.663_329_2, 0.136_894_82, 0.738_423_05, 0.168_614_36);
const RECT_LOAD_BTN: [f32; 4] = frac_rect(0.305_381_72, 0.881_469_13, 0.377_972_45, 0.978_297_2);
const RECT_PURCHASED_LABEL: [f32; 4] = frac_rect(0.150_187_73, 0.200_333_9, 0.386_733_4, 0.232_053_43);
const RECT_PURCHASED_COST: [f32; 4] = frac_rect(0.387_985, 0.200_333_9, 0.486_858_58, 0.232_053_43);
const RECT_AVAILABLE_LABEL: [f32; 4] = frac_rect(0.495_619_54, 0.200_333_9, 0.750_938_65, 0.232_053_43);
const RECT_AVAILABLE_COST: [f32; 4] = frac_rect(0.742_177_7, 0.200_333_9, 0.841_051_34, 0.232_053_43);
const RECT_AVAILABLE_LIST: [f32; 4] = frac_rect(0.500_625_8, 0.242_070_12, 0.844_806, 0.782_971_6);
const RECT_PURCHASED_LIST: [f32; 4] = frac_rect(0.168_961_2, 0.242_070_12, 0.486_858_58, 0.782_971_6);
const RECT_SPENT_LABEL: [f32; 4] = frac_rect(0.143_929_91, 0.792_988_3, 0.424_280_35, 0.824_707_87);
const RECT_SPENT_VALUE: [f32; 4] = frac_rect(0.431_789_73, 0.789_649_4, 0.505_632_04, 0.821_368_93);
const RECT_LEFT_LABEL: [f32; 4] = frac_rect(0.162_703_38, 0.818_030_06, 0.424_280_35, 0.849_749_57);
const RECT_LEFT_VALUE: [f32; 4] = frac_rect(0.431_789_73, 0.821_368_93, 0.505_632_04, 0.853_088_5);
const RECT_SAVE_BTN: [f32; 4] = frac_rect(0.415_519_4, 0.881_469_13, 0.488_110_13, 0.978_297_2);
const RECT_ACCEPT_BTN: [f32; 4] = frac_rect(0.525_657_06, 0.881_469_13, 0.598_247_8, 0.978_297_2);
const RECT_EXIT_BTN: [f32; 4] = frac_rect(0.635_794_76, 0.881_469_13, 0.708_385_47, 0.978_297_2);

// Form 15 rectangles (`civbuilder_new_civilization_form`)
const RECT_NAME_BG: [f32; 4] = frac_rect(0.250_312_9, 0.333_889_8, 0.750_938_65, 0.666_110_16);
const RECT_NAME_LABEL: [f32; 4] = frac_rect(0.275_344_2, 0.400_667_8, 0.724_655_8, 0.442_404);
const RECT_NAME_EDIT: [f32; 4] = frac_rect(0.350_438_06, 0.459_098_5, 0.649_561_94, 0.492_487_5);
const RECT_NAME_OK: [f32; 4] = frac_rect(0.350_438_06, 0.565_943_24, 0.493_116_4, 0.599_332_2);
const RECT_NAME_CANCEL: [f32; 4] = frac_rect(0.506_883_6, 0.565_943_24, 0.649_561_94, 0.599_332_2);

// Form 16 rectangles (`civbuilder_save_civilization_form`; background row 42 clipped to form rect `dbuiforms.csv`)
const RECT_DIALOG_BG: [f32; 4] = frac_rect(0.250_312_9, 0.250_417_35, 0.749_687_14, 0.749_582_65);
const RECT_SAVE_PANEL_BG: [f32; 4] = frac_rect(0.250_312_9, 0.250_417_35, 0.750_938_65, 0.751_252_1);
const RECT_SAVE_TITLE: [f32; 4] = frac_rect(0.275_344_2, 0.267_111_87, 0.724_655_8, 0.310_517_52);
const RECT_SAVE_NAME_LABEL: [f32; 4] = frac_rect(0.275_344_2, 0.317_195_33, 0.460_575_73, 0.348_914_86);
const RECT_SAVE_NAME_EDIT: [f32; 4] = frac_rect(0.463_078_86, 0.317_195_33, 0.724_655_8, 0.348_914_86);
const RECT_SAVE_LIST: [f32; 4] = frac_rect(0.275_344_2, 0.367_278_78, 0.724_655_8, 0.682_804_7);
const RECT_SAVE_DELETE: [f32; 4] = frac_rect(0.275_344_2, 0.701_168_6, 0.424_280_35, 0.732_888_16);
const RECT_SAVE_OK: [f32; 4] = frac_rect(0.425_531_92, 0.701_168_6, 0.574_468_1, 0.732_888_16);
const RECT_SAVE_CANCEL: [f32; 4] = frac_rect(0.575_719_65, 0.701_168_6, 0.724_655_8, 0.732_888_16);

// Form 17 rectangles (`civbuilder_load_civilization_form`)
const RECT_LOAD_TITLE: [f32; 4] = frac_rect(0.275_344_2, 0.273_789_64, 0.724_655_8, 0.323_873_13);
const RECT_LOAD_LIST: [f32; 4] = frac_rect(0.275_344_2, 0.333_889_8, 0.724_655_8, 0.666_110_16);
const RECT_LOAD_DELETE: [f32; 4] = frac_rect(0.275_344_2, 0.684_474_1, 0.424_280_35, 0.716_193_7);
const RECT_LOAD_OK: [f32; 4] = frac_rect(0.425_531_92, 0.684_474_1, 0.574_468_1, 0.716_193_7);
const RECT_LOAD_CANCEL: [f32; 4] = frac_rect(0.575_719_65, 0.684_474_1, 0.724_655_8, 0.716_193_7);

// Colours (`dbuicontrols.csv` & `civ_list.rs`)
const DARK_BLUE_TEXT: Color = Color::from_rgb8(0, 0, 100);
const UPGRADE_SELECTED_BG: Color = Color::from_rgba8(240, 245, 67, 0.72);
const UPGRADE_HOVER_BG: Color = Color::from_rgba8(240, 245, 67, 0.35);
const FILE_LIST_BG: Color = Color::from_rgba8(0, 0, 0, 0.5);
const FILE_SELECTED_BG: Color = Color::from_rgba8(50, 90, 150, 0.85);
const FILE_HOVER_BG: Color = Color::from_rgba8(40, 60, 95, 0.65);

/// Toolkit `UIScrollBar` metrics (`ee_ui::list::SCROLL_BAR_WIDTH`, `ee_ui::scrollbar::BUTTON`, `hud_bodies.rs`).
pub(crate) const SCROLL_BAR_WIDTH: f32 = 20.0;
const SCROLL_BUTTON_SIZE: f32 = 20.0;
const UPGRADE_SCROLL_BG: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.2);
const UPGRADE_ROW_HEIGHT: f32 = 15.0;
const FILE_ROW_HEIGHT: f32 = 16.0;

/// Returns whether a list of `item_count` rows overflows `list_height` and requires a toolkit scrollbar.
pub(crate) fn list_needs_scrollbar(item_count: usize, list_height: f32, row_height: f32) -> bool {
    if row_height <= 0.0 || list_height <= 0.0 {
        return false;
    }
    let visible = (list_height / row_height).floor().max(1.0) as usize;
    item_count > visible
}

/// Read-only host interface for snapshotting the Civilization Builder forms (7, 15, 16, 17).
pub trait CivUiHost {
    fn string(&mut self, id: u32) -> String;
    fn label_text(&mut self, form: u32, control: u32) -> String;
    fn edit_text(&mut self, form: u32, control: u32) -> String;
    fn is_visible(&mut self, form: u32, control: u32) -> bool;
    /// Returns `(raw_lines, selected_line, show_points)` for an `EECBUIListBox`.
    fn upgrade_list_lines(&mut self, form: u32, control: u32) -> (Vec<Vec<u8>>, Option<u32>, bool);
    fn is_power_level(&mut self, level: u32) -> bool;
    /// Returns `(file_names, selected_index)` for a file list box (forms 16 / 17).
    fn file_list(&mut self, form: u32, control: u32) -> (Vec<String>, Option<usize>);
    fn is_locked(&mut self) -> bool;
}

/// One parsed row of an `EECBUIListBox` (`Available Bonuses` or `Purchased Bonuses`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpgradeRow {
    Header { category: String, is_special: bool },
    Upgrade { line: u32, upgrade_id: u32, label: String, points: String, selected: bool },
}

/// Parses raw `'/'`-separated `EECBUIListBox` lines into display rows (matching `civ_list::draw_text`).
pub fn parse_upgrade_rows(
    host: &mut impl CivUiHost,
    raw_lines: &[Vec<u8>],
    selected: Option<u32>,
    special_powers: &str,
) -> Vec<UpgradeRow> {
    let mut rows = Vec::with_capacity(raw_lines.len());
    for (idx, line) in raw_lines.iter().enumerate() {
        if civ_list::is_upgrade_line(line) {
            let name =
                civ_list::token(line, TOKEN_NAME).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            let value = civ_list::token(line, TOKEN_VALUE)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            let points = civ_list::token(line, TOKEN_POINTS)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            let upgrade_id = civ_list::number(line, TOKEN_UPGRADE).unwrap_or(0);
            let is_power = host.is_power_level(upgrade_id & 0xffff);
            let label = if is_power || value.is_empty() { name } else { format!("{value} {name}") };
            rows.push(UpgradeRow::Upgrade {
                line: idx as u32,
                upgrade_id,
                label,
                points,
                selected: selected == Some(idx as u32),
            });
        } else if let Some(cat_bytes) = civ_list::token(line, TOKEN_CATEGORY) {
            let category = String::from_utf8_lossy(&cat_bytes).into_owned();
            let is_special = !special_powers.is_empty() && category == special_powers;
            rows.push(UpgradeRow::Header { category, is_special });
        }
    }
    rows
}

/// Snapshot of the main Civilization Builder form (form 7).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MainSnapshot {
    pub civ_name: String,
    pub purchased_label: String,
    pub cost_label: String,
    pub available_label: String,
    pub points_spent_label: String,
    pub points_spent: String,
    pub points_left_label: String,
    pub points_left: String,
    pub show_points_left: bool,
    pub new_civ_label: String,
    pub show_new_civ: bool,
    pub show_load: bool,
    pub show_save: bool,
    pub show_accept: bool,
    pub show_exit: bool,
    pub help_load: String,
    pub help_save: String,
    pub help_accept: String,
    pub help_exit: String,
    pub purchased: Vec<UpgradeRow>,
    pub purchased_show_points: bool,
    pub available: Vec<UpgradeRow>,
    pub available_show_points: bool,
    pub locked: bool,
}

impl MainSnapshot {
    pub fn read(host: &mut impl CivUiHost) -> Self {
        let special = host.string(IDS_SPECIAL_POWERS as u32);
        let (avail_lines, avail_sel, available_show_points) =
            host.upgrade_list_lines(FORM_CIV_BUILDER, CTL_AVAILABLE_LIST);
        let available = parse_upgrade_rows(host, &avail_lines, avail_sel, &special);
        let (bought_lines, bought_sel, purchased_show_points) =
            host.upgrade_list_lines(FORM_CIV_BUILDER, CTL_PURCHASED_LIST);
        let purchased = parse_upgrade_rows(host, &bought_lines, bought_sel, &special);

        MainSnapshot {
            civ_name: host.label_text(FORM_CIV_BUILDER, CTL_NAME_TITLE),
            purchased_label: host.string(STR_PURCHASED_BONUSES),
            cost_label: host.string(STR_COST),
            available_label: host.string(STR_AVAILABLE_BONUSES),
            points_spent_label: host.string(STR_TOTAL_POINTS_SPENT),
            points_spent: host.label_text(FORM_CIV_BUILDER, CTL_POINTS_SPENT),
            points_left_label: host.string(STR_POINTS_LEFT),
            points_left: host.label_text(FORM_CIV_BUILDER, CTL_POINTS_LEFT),
            show_points_left: host.is_visible(FORM_CIV_BUILDER, CTL_POINTS_LEFT),
            new_civ_label: host.string(STR_NEW_CIV),
            show_new_civ: host.is_visible(FORM_CIV_BUILDER, CTL_NEW_CIV),
            show_load: host.is_visible(FORM_CIV_BUILDER, CTL_LOAD_CIV),
            show_save: host.is_visible(FORM_CIV_BUILDER, CTL_SAVE_CIV),
            show_accept: host.is_visible(FORM_CIV_BUILDER, CTL_ACCEPT_CIV),
            show_exit: host.is_visible(FORM_CIV_BUILDER, CTL_EXIT_CIV),
            help_load: host.string(STR_HELP_LOAD),
            help_save: host.string(STR_HELP_SAVE),
            help_accept: host.string(STR_HELP_ACCEPT),
            help_exit: host.string(STR_HELP_EXIT),
            purchased,
            purchased_show_points,
            available,
            available_show_points,
            locked: host.is_locked(),
        }
    }
}

/// Snapshot of an active Civilization Builder sub-dialog (forms 15, 16, 17).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DialogSnapshot {
    #[default]
    None,
    Name {
        title: String,
        name: String,
        ok_label: String,
        cancel_label: String,
    },
    Save {
        title: String,
        name_label: String,
        name: String,
        files: Vec<String>,
        selected: Option<usize>,
        delete_label: String,
        save_label: String,
        cancel_label: String,
    },
    Load {
        title: String,
        files: Vec<String>,
        selected: Option<usize>,
        delete_label: String,
        load_label: String,
        cancel_label: String,
    },
}

impl DialogSnapshot {
    pub fn read(host: &mut impl CivUiHost, active_form: u32) -> Self {
        match active_form {
            FORM_CIV_NAME => DialogSnapshot::Name {
                title: host.string(STR_CIV_NAME),
                name: host.edit_text(FORM_CIV_NAME, CTL_NEW_NAME_EDIT),
                ok_label: host.string(STR_OK),
                cancel_label: host.string(STR_CANCEL),
            },
            FORM_CIV_SAVE => {
                let (files, selected) = host.file_list(FORM_CIV_SAVE, CTL_SAVE_FILE_LIST);
                DialogSnapshot::Save {
                    title: host.string(STR_SAVE_TITLE),
                    name_label: host.string(STR_CIV_NAME),
                    name: host.edit_text(FORM_CIV_SAVE, CTL_SAVE_NAME_EDIT),
                    files,
                    selected,
                    delete_label: host.string(STR_DELETE),
                    save_label: host.string(STR_SAVE),
                    cancel_label: host.string(STR_CANCEL),
                }
            }
            FORM_CIV_LOAD => {
                let (files, selected) = host.file_list(FORM_CIV_LOAD, CTL_LOAD_FILE_LIST);
                DialogSnapshot::Load {
                    title: host.string(STR_LOAD),
                    files,
                    selected,
                    delete_label: host.string(STR_DELETE),
                    load_label: host.string(STR_LOAD),
                    cancel_label: host.string(STR_CANCEL),
                }
            }
            _ => DialogSnapshot::None,
        }
    }

    pub fn form_id(&self) -> u32 {
        match self {
            DialogSnapshot::None => FORM_CIV_BUILDER,
            DialogSnapshot::Name { .. } => FORM_CIV_NAME,
            DialogSnapshot::Save { .. } => FORM_CIV_SAVE,
            DialogSnapshot::Load { .. } => FORM_CIV_LOAD,
        }
    }
}

/// Complete snapshot of the Civilization Builder and any active sub-dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub main: MainSnapshot,
    pub dialog: DialogSnapshot,
}

impl Snapshot {
    pub fn read(host: &mut impl CivUiHost, active_form: u32) -> Self {
        Snapshot { main: MainSnapshot::read(host), dialog: DialogSnapshot::read(host, active_form) }
    }
}

/// Which medallion button on Form 7 is hovered (for the tooltip banner).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpTarget {
    Load,
    Save,
    Accept,
    Exit,
}

/// Messages produced by Civilization Builder widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Press(u32),
    Hover(HelpTarget, bool),
    BuyUpgrade(u32),
    ReturnUpgrade(u32),
    NameDialogInput(String),
    NameDialogSubmit,
    SaveNameInput(String),
    SaveNameSubmit,
    SelectSaveFile(usize),
    SelectLoadFile(usize),
}

/// Actions returned to the UI thread for dispatch through `screens::civ_builder` / `screens::civ_whole`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Event(u32),
    BuyUpgrade { line: u32 },
    ReturnUpgrade { line: u32 },
    SetEditText { form: u32, control: u32, text: String },
    SelectFile { form: u32, control: u32, line: u32, event: Option<u32> },
}

/// Builds a single-image [`ButtonSkin`] from a 256 x 256 icon sheet row (`0..128` normal, `128..256` pressed).
fn icon_button_skin(sheet: &Rgba, row_y: u32) -> ButtonSkin {
    let normal_img = sheet.cut(0..128, row_y..row_y + 128);
    let pressed_img = sheet.cut(128..256, row_y..row_y + 128);
    ButtonSkin {
        normal: ee_iced::skin::Slices::cut(&normal_img, 0..normal_img.width, 0..normal_img.height),
        pressed: ee_iced::skin::Slices::cut(&pressed_img, 0..pressed_img.width, 0..pressed_img.height),
        font: theme::sans(iced_core::font::Weight::Normal),
        text_size: 14.0,
        text_color: Color::WHITE,
        focus_color: theme::BUTTON_FOCUS_COLOR,
    }
}

/// Textures for the Civilization Builder and its sub-dialogs.
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    load_skin: ButtonSkin,
    save_skin: ButtonSkin,
    accept_skin: ButtonSkin,
    exit_skin: ButtonSkin,
    panel: PanelSkin,
    scroll_up: iced_core::image::Handle,
    scroll_down: iced_core::image::Handle,
    scroll_thumb: iced_core::image::Handle,
}

impl Assets {
    /// The pictures the overlay uploads before the screen's first frame (the full-screen background: iced_wgpu
    /// would upload it on a worker and draw nothing in its place for a few frames).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        vec![self.background.clone()]
    }

    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        let make_sheet = |top_rgb: [u8; 3], bot_rgb: [u8; 3]| -> Rgba {
            let mut pixels = Vec::with_capacity(256 * 256 * 4);
            for y in 0..256u32 {
                for x in 0..256u32 {
                    let base = if y < 128 { top_rgb } else { bot_rgb };
                    let dim = if x >= 128 { 40u8 } else { 0u8 };
                    pixels.extend_from_slice(&[
                        base[0].saturating_sub(dim),
                        base[1].saturating_sub(dim),
                        base[2].saturating_sub(dim),
                        255,
                    ]);
                }
            }
            Rgba { width: 256, height: 256, pixels }
        };
        let make_icon = |rgb: [u8; 3]| -> iced_core::image::Handle {
            let mut pixels = Vec::with_capacity(20 * 20 * 4);
            for _ in 0..400 {
                pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
            Rgba { width: 20, height: 20, pixels }.handle()
        };
        let sheet1 = make_sheet([160, 130, 70], [70, 140, 170]);
        let sheet2 = make_sheet([70, 170, 90], [170, 70, 70]);
        Assets {
            background: theme::synthetic_background(95),
            load_skin: icon_button_skin(&sheet1, 0),
            save_skin: icon_button_skin(&sheet1, 128),
            accept_skin: icon_button_skin(&sheet2, 0),
            exit_skin: icon_button_skin(&sheet2, 128),
            panel: theme::synthetic_panel_skin(),
            scroll_up: make_icon([150, 160, 170]),
            scroll_down: make_icon([140, 150, 160]),
            scroll_thumb: make_icon([180, 190, 200]),
        }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("civbuilder_back", 4, 3)?;
        let buttons_01 = theme::texture("civ buttons_01")?;
        let buttons_02 = theme::texture("civ buttons_02")?;
        let panel = theme::load_panel_skin()?;
        let controls = theme::texture(&theme::active_theme().ui_controls_texture)?;
        let s = if controls.width >= 128 && controls.width.is_multiple_of(128) { controls.width / 128 } else { 1 };
        let cell = |x0: u32, x1: u32, y0: u32, y1: u32| controls.cut(x0 * s..x1 * s, y0 * s..y1 * s).handle();
        Ok(Assets {
            background,
            load_skin: icon_button_skin(&buttons_01, 0),
            save_skin: icon_button_skin(&buttons_01, 128),
            accept_skin: icon_button_skin(&buttons_02, 0),
            exit_skin: icon_button_skin(&buttons_02, 128),
            panel,
            // `ee_ui::managerobj::CUTS`: SbUpNormal, SbDownNormal, DragBar
            scroll_up: cell(40, 60, 20, 40),
            scroll_down: cell(100, 120, 20, 40),
            scroll_thumb: cell(80, 100, 40, 60),
        })
    }
}

/// The Civilization Builder screen state (form 7 + optional modal sub-dialog 15/16/17).
pub struct CivBuilderScreen {
    assets: Assets,
    snap: Snapshot,
    help: Option<HelpTarget>,
    /// The toolkit's fonts for the labels (`toolkit_text`; every civ builder text control scales to its rectangle).
    fonts: FontCache,
}

/// A control's rectangle (`rect`: its `dbuicontrols.csv` fractions in 1024 x 768 design pixels) laid out as the
/// toolkit lays it out (`theme::scale_frac_rect`: whole inclusive pixels).
pub fn control_rect(rect: [f32; 4], size: Size) -> Rectangle {
    let [l, t, r, b] = rect;
    theme::scale_frac_rect([l / DESIGN.width, t / DESIGN.height, r / DESIGN.width, b / DESIGN.height], size)
}

/// The pixels a bitmap button's picture covers (`theme::bitmap_frac_rect`: a pixel more right and down).
fn bitmap_rect(rect: [f32; 4], size: Size) -> Rectangle {
    let r = control_rect(rect, size);
    Rectangle { width: r.width + 1.0, height: r.height + 1.0, ..r }
}

/// A placed text as an element (nothing when there is no text).
fn placed<'a, R: UiRenderer + 'static>(text: Option<ee_iced::PlacedText>) -> Element<'a, Message, R> {
    match text {
        Some(t) => t.into(),
        None => Space::new().into(),
    }
}

impl CivBuilderScreen {
    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    pub fn new(assets: Assets, snap: Snapshot) -> Self {
        CivBuilderScreen { assets, snap, help: None, fonts: FontCache::default() }
    }

    /// The currently active form ID (7, 15, 16, or 17).
    pub fn active_form(&self) -> u32 {
        self.snap.dialog.form_id()
    }

    /// Replaces the snapshot when a form (re)opens.
    pub fn set_snapshot(&mut self, snap: Snapshot) {
        self.snap = snap;
        self.help = None;
    }

    /// Refreshes the snapshot on live state changes (e.g. after buying/returning an upgrade).
    pub fn refresh_snapshot(&mut self, snap: Snapshot) {
        if self.snap.dialog.form_id() != snap.dialog.form_id() {
            self.help = None;
        }
        self.snap = snap;
    }

    /// Processes a widget message and returns any UI-thread actions.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        match message {
            Message::Press(event) => vec![Action::Event(event)],
            Message::Hover(target, true) => {
                self.help = Some(target);
                Vec::new()
            }
            Message::Hover(target, false) => {
                if self.help == Some(target) {
                    self.help = None;
                }
                Vec::new()
            }
            Message::BuyUpgrade(line) => {
                if self.snap.main.locked {
                    Vec::new()
                } else {
                    vec![Action::BuyUpgrade { line }]
                }
            }
            Message::ReturnUpgrade(line) => {
                if self.snap.main.locked {
                    Vec::new()
                } else {
                    vec![Action::ReturnUpgrade { line }]
                }
            }
            Message::NameDialogInput(text) => {
                if let DialogSnapshot::Name { name, .. } = &mut self.snap.dialog {
                    *name = text.clone();
                }
                vec![Action::SetEditText { form: FORM_CIV_NAME, control: CTL_NEW_NAME_EDIT, text }]
            }
            Message::NameDialogSubmit => vec![Action::Event(EE_SCREENS_CB_ACCEPT_CHANGE_NAME)],
            Message::SaveNameInput(text) => {
                if let DialogSnapshot::Save { name, .. } = &mut self.snap.dialog {
                    *name = text.clone();
                }
                vec![Action::SetEditText { form: FORM_CIV_SAVE, control: CTL_SAVE_NAME_EDIT, text }]
            }
            Message::SaveNameSubmit => vec![Action::Event(EE_SCREENS_CB_ACCEPT_SAVE)],
            Message::SelectSaveFile(idx) => {
                if let DialogSnapshot::Save { files, selected, name, .. } = &mut self.snap.dialog {
                    *selected = Some(idx);
                    if let Some(f) = files.get(idx) {
                        *name = f.clone();
                    }
                }
                vec![Action::SelectFile {
                    form: FORM_CIV_SAVE,
                    control: CTL_SAVE_FILE_LIST,
                    line: idx as u32,
                    event: Some(EE_SCREENS_CB_SAVE_NAME_SELECTED),
                }]
            }
            Message::SelectLoadFile(idx) => {
                if let DialogSnapshot::Load { selected, .. } = &mut self.snap.dialog {
                    *selected = Some(idx);
                }
                vec![Action::SelectFile {
                    form: FORM_CIV_LOAD,
                    control: CTL_LOAD_FILE_LIST,
                    line: idx as u32,
                    event: None,
                }]
            }
        }
    }

    fn help_text(&self) -> Option<&str> {
        let s = match self.help? {
            HelpTarget::Load => &self.snap.main.help_load,
            HelpTarget::Save => &self.snap.main.help_save,
            HelpTarget::Accept => &self.snap.main.help_accept,
            HelpTarget::Exit => &self.snap.main.help_exit,
        };
        (!s.is_empty()).then_some(s.as_str())
    }

    /// Renders a toolkit-matched vertical `UIScrollBar` (20px wide, up/down arrows, thumb, translucent track).
    fn view_scrollbar<'a, R: UiRenderer + 'static>(
        &'a self,
        probe_key: &'static str,
        track_bg: Color,
        track_border: Option<Color>,
        interactive: bool,
        _sx: f32,
        _sy: f32,
    ) -> Element<'a, Message, R> {
        let bar_w = SCROLL_BAR_WIDTH;
        let btn_h = SCROLL_BUTTON_SIZE;
        let up_btn = image(self.assets.scroll_up.clone())
            .width(Length::Fixed(bar_w))
            .height(Length::Fixed(btn_h))
            .content_fit(ContentFit::Fill);
        let thumb = image(self.assets.scroll_thumb.clone())
            .width(Length::Fixed(bar_w))
            .height(Length::Fixed(btn_h))
            .content_fit(ContentFit::Fill);
        let down_btn = image(self.assets.scroll_down.clone())
            .width(Length::Fixed(bar_w))
            .height(Length::Fixed(btn_h))
            .content_fit(ContentFit::Fill);
        let track =
            container(column![thumb, Space::new().height(Length::Fill)].width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(track_bg.into()),
                    border: track_border
                        .map(|color| Border { color, width: 1.0, radius: 0.0.into() })
                        .unwrap_or_default(),
                    ..Default::default()
                });
        let bar: Element<'_, Message, R> =
            column![up_btn, track, down_btn].width(Length::Fixed(bar_w)).height(Length::Fill).into();
        if interactive {
            ProbeWrap::new(probe_key, "", bar).into()
        } else {
            bar
        }
    }

    /// Renders an `EECBUIListBox` (Available or Purchased upgrades).
    #[allow(clippy::too_many_arguments)]
    fn view_upgrade_list<'a, R: UiRenderer + 'static>(
        &'a self,
        rows: &'a [UpgradeRow],
        show_points: bool,
        available: bool,
        interactive: bool,
        list_rect: Rectangle,
        sx: f32,
        sy: f32,
    ) -> Element<'a, Message, R> {
        let list_height = list_rect.height;
        let row_px = 14;
        let norm_font = self.fonts.get(Face::Sans, row_px, false);
        let bold_font = self.fonts.get(Face::Sans, row_px, true);
        let row_h = norm_font.as_deref().map(|f| f.line_height() as f32).unwrap_or(UPGRADE_ROW_HEIGHT * sy);
        let needs_sb = list_needs_scrollbar(rows.len(), list_height, row_h);
        let text_w = (list_rect.width - if needs_sb { SCROLL_BAR_WIDTH } else { 0.0 }).max(1.0);
        let mut col = column![].spacing(0.0).width(Length::Fill);
        for row_item in rows {
            match row_item {
                UpgradeRow::Header { category, is_special } => {
                    let f = if *is_special { &bold_font } else { &norm_font };
                    let elem: Element<'_, Message, R> = match f {
                        Some(font) => {
                            let mut glyphs = Vec::new();
                            font.place(category, 2.0, font.ascent() as f32, &mut glyphs);
                            font.text(glyphs, Color::BLACK).width(Length::Fill).height(Length::Fixed(row_h)).into()
                        }
                        None => Space::new().height(Length::Fixed(row_h)).into(),
                    };
                    col = col.push(elem);
                }
                UpgradeRow::Upgrade { line, label, points, selected, .. } => {
                    let row_content: Element<'_, Message, R> = match &norm_font {
                        Some(font) => {
                            let mut glyphs = Vec::new();
                            let base_y = font.ascent() as f32;
                            font.place(label, 14.0 * sx, base_y, &mut glyphs);
                            let name_el: Element<'_, Message, R> = font.text(glyphs, Color::BLACK).into();
                            if show_points {
                                let mut pt_glyphs = Vec::new();
                                let pw = font.measure(points) as f32;
                                let px = (text_w - pw - 6.0 * sx).max(0.0).floor();
                                font.place(points, px, base_y, &mut pt_glyphs);
                                let pt_el: Element<'_, Message, R> = font.text(pt_glyphs, DARK_BLUE_TEXT).into();
                                Stack::with_children(vec![name_el, pt_el])
                                    .width(Length::Fill)
                                    .height(Length::Fixed(row_h))
                                    .into()
                            } else {
                                container(name_el).width(Length::Fill).height(Length::Fixed(row_h)).into()
                            }
                        }
                        None => Space::new().height(Length::Fixed(row_h)).into(),
                    };

                    let is_selected = *selected;
                    let mut btn =
                        button(row_content).padding(0).width(Length::Fill).height(Length::Fixed(row_h)).style(
                            move |_theme, status| {
                                let bg = if is_selected {
                                    Some(UPGRADE_SELECTED_BG.into())
                                } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                                    Some(UPGRADE_HOVER_BG.into())
                                } else {
                                    None
                                };
                                button::Style { background: bg, ..Default::default() }
                            },
                        );

                    if interactive && !self.snap.main.locked {
                        let msg = if available { Message::BuyUpgrade(*line) } else { Message::ReturnUpgrade(*line) };
                        btn = btn.on_press(msg);
                    }
                    col = col.push(btn);
                }
            }
        }
        let scroll: Element<'_, Message, R> = scrollable(col)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|theme, status| {
                let mut st = scrollable::default(theme, status);
                st.vertical_rail.background = None;
                st.vertical_rail.border = Border::default();
                st.vertical_rail.scroller.background = Color::TRANSPARENT.into();
                st
            })
            .into();
        if needs_sb {
            let probe_key = if available { "available_scrollbar" } else { "purchased_scrollbar" };
            let bar = self.view_scrollbar::<R>(probe_key, UPGRADE_SCROLL_BG, None, interactive, sx, sy);
            row![scroll, bar].width(Length::Fill).height(Length::Fill).into()
        } else {
            scroll
        }
    }

    /// Renders the main Civilization Builder form (form 7).
    fn push_main_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        interactive: bool,
    ) {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let tk = TextLayout { fonts: &self.fonts, window_height: size.height, designed_height: 600.0 };
        let main = &self.snap.main;

        // Background (`civbuilder_back`, 4 x 3 tiles)
        layers.push(
            image(self.assets.background.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill)
                .into(),
        );

        // Control 0 (196): Civ Name Title
        let r = control_rect(RECT_TITLE, size);
        let title = placed(tk.label(
            &main.civ_name,
            r,
            ControlFont::times(14, true, FontScale::Control),
            0.0,
            Align::Center,
            false,
            DARK_BLUE_TEXT,
        ));
        layers.push(theme::place(title, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));

        // Control 1 (197): New Civ / Rename Button (when visible)
        if main.show_new_civ {
            let r = control_rect(RECT_NEW_CIV, size);
            let elem: Element<'_, Message, R> = if interactive {
                let flat = theme::flat_button_skin(0.75, 13.0 * sy);
                FlatButton::new(flat, "new_civ", main.new_civ_label.clone())
                    .on_press(Message::Press(EE_SCREENS_CB_SHOW_CHANGE_NAME))
                    .into()
            } else {
                container(placed(tk.label(
                    &main.new_civ_label,
                    r,
                    ControlFont::tahoma(14, false, FontScale::Control),
                    0.0,
                    Align::Center,
                    false,
                    Color::WHITE,
                )))
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.75).into()),
                    border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                    ..Default::default()
                })
                .into()
            };
            layers.push(theme::place(elem, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Control 2 (198): Load Civ Button
        if main.show_load {
            let r = bitmap_rect(RECT_LOAD_BTN, size);
            let elem: Element<'_, Message, R> = if interactive {
                SkinnedButton::new(self.assets.load_skin.clone(), "load_civ", "")
                    .on_press(Message::Press(EE_SCREENS_CB_SHOW_LOAD))
                    .on_hover(|over| Message::Hover(HelpTarget::Load, over))
                    .into()
            } else {
                image(self.assets.load_skin.normal.middle.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(ContentFit::Fill)
                    .into()
            };
            layers.push(theme::place(elem, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Controls 3..6 (199..202): Column headers
        let r = control_rect(RECT_PURCHASED_LABEL, size);
        layers.push(theme::place(
            placed(tk.label(
                &main.purchased_label,
                r,
                ControlFont::tahoma(14, false, FontScale::Control),
                0.0,
                Align::Left,
                false,
                DARK_BLUE_TEXT,
            )),
            r.x,
            r.y,
            Length::Fixed(r.width),
            Length::Fixed(r.height),
        ));

        let r = control_rect(RECT_PURCHASED_COST, size);
        layers.push(theme::place(
            placed(tk.label(
                &main.cost_label,
                r,
                ControlFont::tahoma(14, false, FontScale::Control),
                0.0,
                Align::Right,
                false,
                Color::WHITE,
            )),
            r.x,
            r.y,
            Length::Fixed(r.width),
            Length::Fixed(r.height),
        ));

        let r = control_rect(RECT_AVAILABLE_LABEL, size);
        layers.push(theme::place(
            placed(tk.label(
                &main.available_label,
                r,
                ControlFont::tahoma(14, false, FontScale::Control),
                0.0,
                Align::Left,
                false,
                DARK_BLUE_TEXT,
            )),
            r.x,
            r.y,
            Length::Fixed(r.width),
            Length::Fixed(r.height),
        ));

        let r = control_rect(RECT_AVAILABLE_COST, size);
        layers.push(theme::place(
            placed(tk.label(
                &main.cost_label,
                r,
                ControlFont::tahoma(14, false, FontScale::Control),
                0.0,
                Align::Right,
                false,
                Color::WHITE,
            )),
            r.x,
            r.y,
            Length::Fixed(r.width),
            Length::Fixed(r.height),
        ));

        // Control 7 (203): Available Bonuses List Box (right column)
        let r = control_rect(RECT_AVAILABLE_LIST, size);
        let avail_list =
            self.view_upgrade_list::<R>(&main.available, main.available_show_points, true, interactive, r, sx, sy);
        let avail_elem: Element<'_, Message, R> =
            if interactive { ProbeWrap::new("available_list", "", avail_list).into() } else { avail_list };
        layers.push(theme::place(avail_elem, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));

        // Control 8 (204): Purchased Bonuses List Box (left column)
        let r = control_rect(RECT_PURCHASED_LIST, size);
        let bought_list =
            self.view_upgrade_list::<R>(&main.purchased, main.purchased_show_points, false, interactive, r, sx, sy);
        let bought_elem: Element<'_, Message, R> =
            if interactive { ProbeWrap::new("purchased_list", "", bought_list).into() } else { bought_list };
        layers.push(theme::place(bought_elem, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));

        // Controls 9..10 (205..206): Total Points Spent
        let r = control_rect(RECT_SPENT_LABEL, size);
        layers.push(theme::place(
            placed(tk.label(
                &main.points_spent_label,
                r,
                ControlFont::tahoma(14, false, FontScale::Control),
                0.0,
                Align::Right,
                false,
                DARK_BLUE_TEXT,
            )),
            r.x,
            r.y,
            Length::Fixed(r.width),
            Length::Fixed(r.height),
        ));
        let r = control_rect(RECT_SPENT_VALUE, size);
        layers.push(theme::place(
            placed(tk.label(
                &main.points_spent,
                r,
                ControlFont::tahoma(14, false, FontScale::Control),
                0.0,
                Align::Center,
                false,
                DARK_BLUE_TEXT,
            )),
            r.x,
            r.y,
            Length::Fixed(r.width),
            Length::Fixed(r.height),
        ));

        // Controls 13..14 (209..210): Points Left (hidden when unlimited creator)
        if main.show_points_left {
            let r = control_rect(RECT_LEFT_LABEL, size);
            layers.push(theme::place(
                placed(tk.label(
                    &main.points_left_label,
                    r,
                    ControlFont::tahoma(14, false, FontScale::Control),
                    0.0,
                    Align::Right,
                    false,
                    DARK_BLUE_TEXT,
                )),
                r.x,
                r.y,
                Length::Fixed(r.width),
                Length::Fixed(r.height),
            ));
            let r = control_rect(RECT_LEFT_VALUE, size);
            layers.push(theme::place(
                placed(tk.label(
                    &main.points_left,
                    r,
                    ControlFont::tahoma(14, false, FontScale::Control),
                    0.0,
                    Align::Center,
                    false,
                    DARK_BLUE_TEXT,
                )),
                r.x,
                r.y,
                Length::Fixed(r.width),
                Length::Fixed(r.height),
            ));
        }

        // Control 15 (211): Save Civ Button
        if main.show_save {
            let r = bitmap_rect(RECT_SAVE_BTN, size);
            let elem: Element<'_, Message, R> = if interactive {
                SkinnedButton::new(self.assets.save_skin.clone(), "save_civ", "")
                    .on_press(Message::Press(EE_SCREENS_CB_SHOW_SAVE))
                    .on_hover(|over| Message::Hover(HelpTarget::Save, over))
                    .into()
            } else {
                image(self.assets.save_skin.normal.middle.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(ContentFit::Fill)
                    .into()
            };
            layers.push(theme::place(elem, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Control 16 (212): Exit / Cancel Button
        if main.show_exit {
            let r = bitmap_rect(RECT_EXIT_BTN, size);
            let elem: Element<'_, Message, R> = if interactive {
                SkinnedButton::new(self.assets.exit_skin.clone(), "exit_civ", "")
                    .on_press(Message::Press(EE_SCREENS_CB_CANCEL_CHANGES))
                    .on_hover(|over| Message::Hover(HelpTarget::Exit, over))
                    .into()
            } else {
                image(self.assets.exit_skin.normal.middle.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(ContentFit::Fill)
                    .into()
            };
            layers.push(theme::place(elem, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Control 17 (448): Accept Changes Button
        if main.show_accept {
            let r = bitmap_rect(RECT_ACCEPT_BTN, size);
            let elem: Element<'_, Message, R> = if interactive {
                SkinnedButton::new(self.assets.accept_skin.clone(), "accept_civ", "")
                    .on_press(Message::Press(EE_SCREENS_CB_ACCEPT_CHANGES))
                    .on_hover(|over| Message::Hover(HelpTarget::Accept, over))
                    .into()
            } else {
                image(self.assets.accept_skin.normal.middle.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(ContentFit::Fill)
                    .into()
            };
            layers.push(theme::place(elem, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Control 20 (828): Tooltip banner
        if interactive {
            if let Some(help) = self.help_text() {
                layers.push(theme::place(
                    theme::help_banner(help, sx, sy),
                    0.0,
                    750.0 * sy,
                    Length::Shrink,
                    Length::Shrink,
                ));
            }
        }
    }

    /// Renders a file list box for Form 16 (Save) or Form 17 (Load).
    #[allow(clippy::too_many_arguments)]
    fn view_file_list<'a, R: UiRenderer + 'static>(
        &'a self,
        files: &'a [String],
        selected: Option<usize>,
        on_select: impl Fn(usize) -> Message + 'a,
        scrollbar_key: &'static str,
        list_height: f32,
        sx: f32,
        sy: f32,
    ) -> Element<'a, Message, R> {
        let file_font = self.fonts.get(Face::Sans, 14, false);
        let row_h = file_font.as_deref().map(|f| f.line_height() as f32).unwrap_or(FILE_ROW_HEIGHT * sy);
        let mut col = column![].spacing(0.0).width(Length::Fill);
        for (idx, file) in files.iter().enumerate() {
            let is_sel = selected == Some(idx);
            let fg = if is_sel { theme::BUTTON_FOCUS_COLOR } else { Color::WHITE };
            let row_text: Element<'_, Message, R> = match &file_font {
                Some(font) => {
                    let mut glyphs = Vec::new();
                    font.place(file, 1.0, font.ascent() as f32, &mut glyphs);
                    font.text(glyphs, fg).width(Length::Fill).height(Length::Fixed(row_h)).into()
                }
                None => Space::new().height(Length::Fixed(row_h)).into(),
            };
            let item = button(row_text)
                .on_press(on_select(idx))
                .padding(0)
                .width(Length::Fill)
                .height(Length::Fixed(row_h))
                .style(move |_theme, status| {
                    let bg = if is_sel {
                        Some(FILE_SELECTED_BG.into())
                    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        Some(FILE_HOVER_BG.into())
                    } else {
                        None
                    };
                    button::Style { background: bg, ..Default::default() }
                });
            col = col.push(item);
        }
        let scroll: Element<'_, Message, R> =
            container(scrollable(col).width(Length::Fill).height(Length::Fill).style(|theme, status| {
                let mut st = scrollable::default(theme, status);
                st.vertical_rail.background = None;
                st.vertical_rail.border = Border::default();
                st.vertical_rail.scroller.background = Color::TRANSPARENT.into();
                st
            }))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style { background: Some(FILE_LIST_BG.into()), ..Default::default() })
            .into();
        let body: Element<'_, Message, R> = if list_needs_scrollbar(files.len(), list_height - 4.0, row_h) {
            let bar = self.view_scrollbar::<R>(scrollbar_key, Color::TRANSPARENT, None, true, sx, sy);
            row![scroll, bar].width(Length::Fill).height(Length::Fill).into()
        } else {
            scroll
        };
        theme::bevel_frame(body, 2.0, true)
    }

    /// Styled dark edit box matching Forms 15 / 16.
    fn edit_box<'a, R: UiRenderer + 'static>(
        value: &'a str,
        on_input: impl Fn(String) -> Message + 'a,
        on_submit: Message,
        sx: f32,
        sy: f32,
    ) -> Element<'a, Message, R> {
        let input = text_input("", value)
            .on_input(on_input)
            .on_submit(on_submit)
            .font(theme::sans(iced_core::font::Weight::Normal))
            .size(13.0 * sy)
            .padding([2.0 * sy, 5.0 * sx])
            .width(Length::Fill)
            .style(|_theme, _status| text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: Border::default(),
                icon: Color::WHITE,
                placeholder: Color::from_rgb8(160, 160, 160),
                value: Color::WHITE,
                selection: Color::from_rgb8(50, 100, 200),
            });
        let inner = container(input).width(Length::Fill).height(Length::Fill).center_y(Length::Fill).style(|_| {
            container::Style { background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.5).into()), ..Default::default() }
        });
        theme::bevel_frame(inner.into(), 2.0, true)
    }

    /// Renders an active modal sub-dialog (Form 15, 16, or 17) on top of Form 7.
    fn push_dialog_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
    ) {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let tk = TextLayout { fonts: &self.fonts, window_height: size.height, designed_height: 600.0 };
        // Forms 15/16/17 are designed at 800x600 (`dbuiforms.csv`); `EEUIBGenericBackground` scales edges to 800x600.
        let (psx, psy) = (size.width / 800.0, size.height / 600.0);
        let flat = theme::flat_button_skin(0.5, 13.5 * sy);

        match &self.snap.dialog {
            DialogSnapshot::None => {}
            DialogSnapshot::Name { title, name, ok_label, cancel_label } => {
                // SkinnedPanel background (`attr=(1,0,0)` -> small corners, opacity 0.7)
                let bg = control_rect(RECT_NAME_BG, size);
                layers.push(theme::place(
                    SkinnedPanel::new(self.assets.panel.clone(), 0.7, false, psx, psy),
                    bg.x,
                    bg.y,
                    Length::Fixed(bg.width),
                    Length::Fixed(bg.height),
                ));
                // Title
                let r = control_rect(RECT_NAME_LABEL, size);
                layers.push(theme::place(
                    placed(tk.label(
                        title,
                        r,
                        ControlFont::tahoma(14, false, FontScale::Control),
                        0.0,
                        Align::Center,
                        false,
                        Color::WHITE,
                    )),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 1 (410): Edit box
                let r = control_rect(RECT_NAME_EDIT, size);
                let edit = Self::edit_box::<R>(name, Message::NameDialogInput, Message::NameDialogSubmit, sx, sy);
                layers.push(theme::place(
                    ProbeWrap::new("new_civ_name", name.clone(), edit),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 2 (411): OK
                let r = control_rect(RECT_NAME_OK, size);
                layers.push(theme::place(
                    FlatButton::new(flat.clone(), "new_civ_ok", ok_label.clone())
                        .on_press(Message::Press(EE_SCREENS_CB_ACCEPT_CHANGE_NAME)),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 3 (412): Cancel
                let r = control_rect(RECT_NAME_CANCEL, size);
                layers.push(theme::place(
                    FlatButton::new(flat, "new_civ_cancel", cancel_label.clone())
                        .on_press(Message::Press(EE_SCREENS_CB_CANCEL_NAME)),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
            }
            DialogSnapshot::Save {
                title,
                name_label,
                name,
                files,
                selected,
                delete_label,
                save_label,
                cancel_label,
            } => {
                // `dbuiback.csv` row 42: `EEGenericBack.sst`, `attr=(1,0,0)` (small corners), opacity 0.7,
                // clipped to form 16's `dbuiforms.csv` bounds (`RECT_DIALOG_BG`).
                let bg = control_rect(RECT_SAVE_PANEL_BG, size);
                let clip = control_rect(RECT_DIALOG_BG, size);
                layers.push(theme::place(
                    SkinnedPanel::new(self.assets.panel.clone(), 0.7, false, psx, psy).clip_to(clip),
                    bg.x,
                    bg.y,
                    Length::Fixed(bg.width),
                    Length::Fixed(bg.height),
                ));
                // Control 0 (419): Title (`tahoma_24`, centered)
                let r = control_rect(RECT_SAVE_TITLE, size);
                layers.push(theme::place(
                    placed(tk.label(
                        title,
                        r,
                        ControlFont::tahoma(14, false, FontScale::Control),
                        0.0,
                        Align::Center,
                        false,
                        Color::WHITE,
                    )),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 6 (3353): Name label (`tahoma_16`, right-aligned)
                let r = control_rect(RECT_SAVE_NAME_LABEL, size);
                layers.push(theme::place(
                    placed(tk.label(
                        name_label,
                        r,
                        ControlFont::tahoma(14, false, FontScale::Control),
                        0.0,
                        Align::Right,
                        false,
                        Color::WHITE,
                    )),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 1 (420): File list
                let r = control_rect(RECT_SAVE_LIST, size);
                let list = self.view_file_list::<R>(
                    files,
                    *selected,
                    Message::SelectSaveFile,
                    "save_file_scrollbar",
                    r.height,
                    sx,
                    sy,
                );
                layers.push(theme::place(
                    ProbeWrap::new("save_file_list", "", list),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                let btn_font = ControlFont::tahoma(14, false, FontScale::Control);
                // Control 2 (421): Delete
                let r = control_rect(RECT_SAVE_DELETE, size);
                layers.push(theme::place(
                    FlatButton::new(flat.clone(), "save_delete", delete_label.clone())
                        .placed_label(tk.button(delete_label, r, btn_font, 2.0, Color::WHITE))
                        .on_press(Message::Press(EE_SCREENS_CB_DELETE)),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 3 (422): Save
                let r = control_rect(RECT_SAVE_OK, size);
                layers.push(theme::place(
                    FlatButton::new(flat.clone(), "save_ok", save_label.clone())
                        .placed_label(tk.button(save_label, r, btn_font, 2.0, Color::WHITE))
                        .on_press(Message::Press(EE_SCREENS_CB_ACCEPT_SAVE)),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 4 (423): Cancel
                let r = control_rect(RECT_SAVE_CANCEL, size);
                layers.push(theme::place(
                    FlatButton::new(flat, "save_cancel", cancel_label.clone())
                        .placed_label(tk.button(cancel_label, r, btn_font, 2.0, Color::WHITE))
                        .on_press(Message::Press(EE_SCREENS_CB_CANCEL_SAVE)),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 5 (562): Save name edit box
                let r = control_rect(RECT_SAVE_NAME_EDIT, size);
                let edit = Self::edit_box::<R>(name, Message::SaveNameInput, Message::SaveNameSubmit, sx, sy);
                layers.push(theme::place(
                    ProbeWrap::new("save_civ_name", name.clone(), edit),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
            }
            DialogSnapshot::Load { title, files, selected, delete_label, load_label, cancel_label } => {
                let bg = control_rect(RECT_DIALOG_BG, size);
                layers.push(theme::place(
                    SkinnedPanel::new(self.assets.panel.clone(), 0.7, false, psx, psy),
                    bg.x,
                    bg.y,
                    Length::Fixed(bg.width),
                    Length::Fixed(bg.height),
                ));
                // Control 0 (424): Title
                let r = control_rect(RECT_LOAD_TITLE, size);
                layers.push(theme::place(
                    placed(tk.label(
                        title,
                        r,
                        ControlFont::tahoma(14, false, FontScale::Control),
                        0.0,
                        Align::Center,
                        false,
                        Color::WHITE,
                    )),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 1 (425): File list
                let r = control_rect(RECT_LOAD_LIST, size);
                let list = self.view_file_list::<R>(
                    files,
                    *selected,
                    Message::SelectLoadFile,
                    "load_file_scrollbar",
                    r.height,
                    sx,
                    sy,
                );
                layers.push(theme::place(
                    ProbeWrap::new("load_file_list", "", list),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 2 (426): Delete
                let r = control_rect(RECT_LOAD_DELETE, size);
                layers.push(theme::place(
                    FlatButton::new(flat.clone(), "load_delete", delete_label.clone())
                        .on_press(Message::Press(EE_SCREENS_CB_DELETE)),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 3 (427): Load
                let r = control_rect(RECT_LOAD_OK, size);
                layers.push(theme::place(
                    FlatButton::new(flat.clone(), "load_ok", load_label.clone())
                        .on_press(Message::Press(EE_SCREENS_CB_ACCEPT_LOAD)),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 4 (428): Cancel
                let r = control_rect(RECT_LOAD_CANCEL, size);
                layers.push(theme::place(
                    FlatButton::new(flat, "load_cancel", cancel_label.clone())
                        .on_press(Message::Press(EE_SCREENS_CB_CANCEL_LOAD)),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
            }
        }
    }

    /// The screen laid out at `size` (`R`: the game's renderer, or a test's).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let mut layers: Vec<Element<'_, Message, R>> = Vec::with_capacity(28);
        let main_interactive = matches!(self.snap.dialog, DialogSnapshot::None);
        self.push_main_layers::<R>(&mut layers, size, main_interactive);
        self.push_dialog_layers::<R>(&mut layers, size);
        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "civ_builder_tests.rs"]
mod tests;
