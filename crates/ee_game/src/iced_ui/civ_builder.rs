//! The Civilization Builder screen (form 7 `civbuilder_main_form`) and its modal sub-dialogs
//! (form 15 `civbuilder_new_civilization_form`, form 16 `civbuilder_save_civilization_form`,
//! form 17 `civbuilder_load_civilization_form`) in iced.
//!
//! All state changes are dispatched through `screens::civ_builder` and `screens::civ_whole`
//! (`Action::Event`, `Action::BuyUpgrade`, `Action::ReturnUpgrade`, `Action::SetEditText`,
//! `Action::SelectFile`), never touching the simulation world directly. Layout coordinates follow
//! `dbuicontrols.csv` and `dbuiback.csv`, expressed as fractions of the 1024 x 768 design canvas
//! and scaled to the viewport.

use ee_iced::probe::ProbeTag;
use ee_iced::{ButtonSkin, Element, FlatButton, PanelSkin, ProbeWrap, Rgba, SkinnedButton, SkinnedPanel, UiRenderer};
use iced_core::layout::{self, Layout};
use iced_core::widget::tree::{self, Tree};
use iced_core::widget::{Operation, Widget};
use iced_core::{
    image as core_image, mouse, renderer, Background, Border, Color, ContentFit, Event, Length, Rectangle, Shell, Size,
};
use iced_widget::{button, column, container, image, row, text_input, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::{Align, ControlFont, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use crate::screens::civ_builder::{
    EE_SCREENS_CB_ACCEPT_CHANGES, EE_SCREENS_CB_ACCEPT_CHANGE_NAME, EE_SCREENS_CB_ACCEPT_LOAD,
    EE_SCREENS_CB_ACCEPT_SAVE, EE_SCREENS_CB_CANCEL_CHANGES, EE_SCREENS_CB_CANCEL_LOAD, EE_SCREENS_CB_CANCEL_NAME,
    EE_SCREENS_CB_CANCEL_SAVE, EE_SCREENS_CB_DELETE, EE_SCREENS_CB_SAVE_NAME_SELECTED, EE_SCREENS_CB_SHOW_CHANGE_NAME,
    EE_SCREENS_CB_SHOW_LOAD, EE_SCREENS_CB_SHOW_SAVE,
};
use crate::screens::civ_list::{self, TOKEN_CATEGORY, TOKEN_NAME, TOKEN_POINTS, TOKEN_UPGRADE, TOKEN_VALUE};
use crate::screens::civ_whole::IDS_SPECIAL_POWERS;

/// The help banner's delay (`dbuiforms.csv` civbuilder_main_form and its dialogs: `mHelpTextTimeDelay` 800).
pub const HELP_DELAY: theme::HelpDelay = theme::HelpDelay::ms(800);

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

// Form 15 rectangles (`civbuilder_new_civilization_form`, `dbuiforms.csv` row 15)
const RECT_NAME_BG: [f32; 4] = frac_rect(0.250_312_9, 0.333_889_8, 0.749_687_14, 0.666_110_16);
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

/// Returns the number of whole rows that fit in `list_height` (at least 1 when positive).
pub(crate) fn visible_row_count(list_height: f32, row_height: f32) -> usize {
    if row_height <= 0.0 || list_height <= 0.0 {
        return 0;
    }
    (list_height / row_height).floor().max(1.0) as usize
}

/// Returns whether a list of `item_count` rows overflows `list_height` and requires a toolkit scrollbar.
pub(crate) fn list_needs_scrollbar(item_count: usize, list_height: f32, row_height: f32) -> bool {
    let visible = visible_row_count(list_height, row_height);
    visible > 0 && item_count > visible
}

/// Which scrollable list in the Civilization Builder a scroll event targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollList {
    Available,
    Purchased,
    SaveFiles,
    LoadFiles,
}

impl ScrollList {
    /// The `(form_id, control_id)` of the list (its first line shown is the model's: `CivListBox::scroll`).
    pub const fn toolkit_target(self) -> (u32, u32) {
        match self {
            ScrollList::Available => (FORM_CIV_BUILDER, CTL_AVAILABLE_LIST),
            ScrollList::Purchased => (FORM_CIV_BUILDER, CTL_PURCHASED_LIST),
            ScrollList::SaveFiles => (FORM_CIV_SAVE, CTL_SAVE_FILE_LIST),
            ScrollList::LoadFiles => (FORM_CIV_LOAD, CTL_LOAD_FILE_LIST),
        }
    }
}

/// Per-list row scroll offsets (`UIListBox::mStartingDisplayLine` / `EeUiListCall::DisplayLine`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollOffsets {
    pub available: usize,
    pub purchased: usize,
    pub save_files: usize,
    pub load_files: usize,
}

impl ScrollOffsets {
    fn get(self, list: ScrollList) -> usize {
        match list {
            ScrollList::Available => self.available,
            ScrollList::Purchased => self.purchased,
            ScrollList::SaveFiles => self.save_files,
            ScrollList::LoadFiles => self.load_files,
        }
    }

    fn set(&mut self, list: ScrollList, offset: usize) {
        match list {
            ScrollList::Available => self.available = offset,
            ScrollList::Purchased => self.purchased = offset,
            ScrollList::SaveFiles => self.save_files = offset,
            ScrollList::LoadFiles => self.load_files = offset,
        }
    }
}

/// Pure geometry and step calculations for a toolkit vertical `UIScrollBar` / `UISlider`.
///
/// Matches `ee_ui::slider` (`UISlider::init` / `loc_from_range` / `range_from_loc`): the thumb is a square
/// `SCROLL_BUTTON_SIZE x SCROLL_BUTTON_SIZE` (`20 x 20` `DragBar` orb) clamped to the track height, positioned
/// along `0..=(track_height - thumb_height)` proportionally to `scroll_offset / max_scroll`.
/// Page step matches `ee_ui::list::check_scroll_bar`: `visible_rows.saturating_sub(1).max(1)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollGeometry {
    pub total_rows: usize,
    pub visible_rows: usize,
    pub max_scroll: usize,
    pub page_size: usize,
    pub scroll_offset: usize,
    pub track_top: f32,
    pub track_height: f32,
    pub thumb_height: f32,
    pub thumb_y: f32,
}

/// Row counts and current scroll offset for a scrollable list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScrollRange {
    pub total_rows: usize,
    pub visible_rows: usize,
    pub scroll_offset: usize,
}

impl ScrollGeometry {
    pub(crate) fn compute(bar_height: f32, range: ScrollRange) -> Self {
        let ScrollRange { total_rows, visible_rows, scroll_offset } = range;
        let visible = visible_rows.max(1);
        let max_scroll = total_rows.saturating_sub(visible);
        let offset = scroll_offset.min(max_scroll);
        let page_size = visible.saturating_sub(1).max(1);
        let track_top = SCROLL_BUTTON_SIZE;
        let track_height = (bar_height - 2.0 * SCROLL_BUTTON_SIZE).max(0.0);
        let thumb_height = SCROLL_BUTTON_SIZE.min(track_height);
        let max_thumb_y = (track_height - thumb_height).max(0.0);
        let thumb_y = if max_scroll == 0 || max_thumb_y <= 0.0 {
            0.0
        } else if offset == max_scroll {
            max_thumb_y
        } else {
            ((offset as f32 / max_scroll as f32) * max_thumb_y).floor()
        };
        ScrollGeometry {
            total_rows,
            visible_rows: visible,
            max_scroll,
            page_size,
            scroll_offset: offset,
            track_top,
            track_height,
            thumb_height,
            thumb_y,
        }
    }

    pub(crate) fn offset_for_thumb_y(&self, rel_y: f32) -> usize {
        let max_thumb_y = (self.track_height - self.thumb_height).max(0.0);
        if self.max_scroll == 0 || max_thumb_y <= 0.0 {
            return 0;
        }
        let y = rel_y.clamp(0.0, max_thumb_y);
        if y <= 0.0 {
            0
        } else if y >= max_thumb_y {
            self.max_scroll
        } else {
            ((y / max_thumb_y) * self.max_scroll as f32).round().clamp(0.0, self.max_scroll as f32) as usize
        }
    }

    pub(crate) fn step_up(&self) -> usize {
        self.scroll_offset.saturating_sub(1)
    }

    pub(crate) fn step_down(&self) -> usize {
        (self.scroll_offset + 1).min(self.max_scroll)
    }

    pub(crate) fn page_up(&self) -> usize {
        self.scroll_offset.saturating_sub(self.page_size)
    }

    pub(crate) fn page_down(&self) -> usize {
        (self.scroll_offset + self.page_size).min(self.max_scroll)
    }

    pub(crate) fn step_by(&self, delta: i32) -> usize {
        (self.scroll_offset as i64 + delta as i64).clamp(0, self.max_scroll as i64) as usize
    }
}

/// Toolkit wheel step per event (`ee_ui::manager::wheel_scroll_amount` -> `listobj.rs:1193` `BarIncrementBy`):
/// exact +/-1 row per wheel event regardless of delta magnitude.
pub(crate) const WHEEL_STEP_ROWS: i32 = 1;

pub(crate) fn wheel_delta_rows(delta: mouse::ScrollDelta, row_height: f32) -> i32 {
    match delta {
        mouse::ScrollDelta::Lines { y, .. } => {
            if y > 0.0 {
                -WHEEL_STEP_ROWS
            } else if y < 0.0 {
                WHEEL_STEP_ROWS
            } else {
                0
            }
        }
        mouse::ScrollDelta::Pixels { y, .. } => {
            if y == 0.0 || row_height <= 0.0 {
                0
            } else if y > 0.0 {
                -WHEEL_STEP_ROWS
            } else {
                WHEEL_STEP_ROWS
            }
        }
    }
}

#[derive(Default)]
struct ScrollbarState {
    dragging: bool,
    drag_offset: f32,
}

/// Interactive vertical `UIScrollBar` widget: up/down arrows (1-row step), track page-up/page-down,
/// thumb drag, and wheel scrolling.
struct ToolkitScrollbar {
    list: ScrollList,
    probe_key: &'static str,
    up_icon: core_image::Handle,
    down_icon: core_image::Handle,
    thumb_icon: core_image::Handle,
    track_bg: Color,
    track_border: Option<Color>,
    total_rows: usize,
    visible_rows: usize,
    scroll_offset: usize,
    row_height: f32,
    interactive: bool,
}

impl<R: UiRenderer> Widget<Message, iced_core::Theme, R> for ToolkitScrollbar {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<ScrollbarState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(ScrollbarState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(SCROLL_BAR_WIDTH), Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fixed(SCROLL_BAR_WIDTH), Length::Fill, Size::ZERO))
    }

    fn operate(&mut self, _tree: &mut Tree, layout: Layout<'_>, _renderer: &R, operation: &mut dyn Operation) {
        if self.interactive {
            let mut tag = ProbeTag { key: self.probe_key, label: String::new() };
            operation.custom(None, layout.bounds(), &mut tag);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if !self.interactive {
            return;
        }
        let state = tree.state.downcast_mut::<ScrollbarState>();
        let bounds = layout.bounds();
        let geom = ScrollGeometry::compute(
            bounds.height,
            ScrollRange {
                total_rows: self.total_rows,
                visible_rows: self.visible_rows,
                scroll_offset: self.scroll_offset,
            },
        );
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    if pos.y < SCROLL_BUTTON_SIZE {
                        let next = geom.step_up();
                        if next != geom.scroll_offset {
                            shell.publish(Message::ScrollSet { list: self.list, offset: next });
                        }
                        shell.capture_event();
                    } else if pos.y >= bounds.height - SCROLL_BUTTON_SIZE {
                        let next = geom.step_down();
                        if next != geom.scroll_offset {
                            shell.publish(Message::ScrollSet { list: self.list, offset: next });
                        }
                        shell.capture_event();
                    } else {
                        let rel_y = pos.y - geom.track_top;
                        if rel_y >= geom.thumb_y && rel_y < geom.thumb_y + geom.thumb_height {
                            state.dragging = true;
                            state.drag_offset = rel_y - geom.thumb_y;
                        } else {
                            let next = if rel_y < geom.thumb_y { geom.page_up() } else { geom.page_down() };
                            if next != geom.scroll_offset {
                                shell.publish(Message::ScrollSet { list: self.list, offset: next });
                            }
                        }
                        shell.capture_event();
                    }
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.dragging => {
                if let Some(pos) = cursor.position() {
                    let rel_y = (pos.y - bounds.y) - geom.track_top - state.drag_offset;
                    let next = geom.offset_for_thumb_y(rel_y);
                    if next != geom.scroll_offset {
                        shell.publish(Message::ScrollSet { list: self.list, offset: next });
                    }
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let d = wheel_delta_rows(*delta, self.row_height);
                if d != 0 {
                    let next = geom.step_by(d);
                    if next != geom.scroll_offset {
                        shell.publish(Message::ScrollSet { list: self.list, offset: next });
                    }
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &R,
    ) -> mouse::Interaction {
        if !self.interactive {
            return mouse::Interaction::None;
        }
        let state = tree.state.downcast_ref::<ScrollbarState>();
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let geom = ScrollGeometry::compute(
            bounds.height,
            ScrollRange {
                total_rows: self.total_rows,
                visible_rows: self.visible_rows,
                scroll_offset: self.scroll_offset,
            },
        );
        let bar_w = bounds.width;
        let btn_h = SCROLL_BUTTON_SIZE.min(bounds.height * 0.5);

        // Track background + optional border
        if geom.track_height > 0.0 {
            let track_rect =
                Rectangle { x: bounds.x, y: bounds.y + geom.track_top, width: bar_w, height: geom.track_height };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: track_rect,
                    border: self
                        .track_border
                        .map(|color| Border { color, width: 1.0, radius: 0.0.into() })
                        .unwrap_or_default(),
                    ..renderer::Quad::default()
                },
                Background::Color(self.track_bg),
            );
        }

        // Up arrow
        let up_rect = Rectangle { x: bounds.x, y: bounds.y, width: bar_w, height: btn_h };
        renderer.draw_image(core_image::Image::new(self.up_icon.clone()), up_rect, clip);

        // Down arrow
        let down_rect = Rectangle { x: bounds.x, y: bounds.y + bounds.height - btn_h, width: bar_w, height: btn_h };
        renderer.draw_image(core_image::Image::new(self.down_icon.clone()), down_rect, clip);

        // Thumb
        if geom.thumb_height > 0.0 {
            let thumb_rect = Rectangle {
                x: bounds.x,
                y: bounds.y + geom.track_top + geom.thumb_y,
                width: bar_w,
                height: geom.thumb_height,
            };
            renderer.draw_image(core_image::Image::new(self.thumb_icon.clone()), thumb_rect, clip);
        }
    }
}

impl<'a, R: UiRenderer + 'static> From<ToolkitScrollbar> for Element<'a, Message, R> {
    fn from(w: ToolkitScrollbar) -> Self {
        Element::new(w)
    }
}

/// Clipped list viewport that forwards mouse-wheel scrolling to the paired `ToolkitScrollbar`.
struct ScrollListViewport<'a, R: UiRenderer> {
    list: ScrollList,
    total_rows: usize,
    visible_rows: usize,
    scroll_offset: usize,
    row_height: f32,
    interactive: bool,
    child: Element<'a, Message, R>,
}

impl<'a, R: UiRenderer> Widget<Message, iced_core::Theme, R> for ScrollListViewport<'a, R> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &layout::Limits) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fill, Size::ZERO);
        let child_limits = layout::Limits::new(Size::new(size.width, 0.0), Size::new(size.width, f32::INFINITY));
        let child_node = self.child.as_widget_mut().layout(&mut tree.children[0], renderer, &child_limits);
        layout::Node::with_children(size, vec![child_node])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &R, operation: &mut dyn Operation) {
        if let Some(child_layout) = layout.children().next() {
            self.child.as_widget_mut().operate(&mut tree.children[0], child_layout, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &R,
        clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let child_viewport = bounds.intersection(viewport).unwrap_or(Rectangle::with_size(Size::ZERO));
        if let Some(child_layout) = layout.children().next() {
            let child_cursor = if cursor.is_over(bounds) { cursor } else { mouse::Cursor::Unavailable };
            self.child.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child_layout,
                child_cursor,
                renderer,
                clipboard,
                shell,
                &child_viewport,
            );
        }
        if !shell.is_event_captured() && self.interactive {
            if let Event::Mouse(mouse::Event::WheelScrolled { delta }) = event {
                if cursor.is_over(bounds) {
                    let geom = ScrollGeometry::compute(
                        bounds.height,
                        ScrollRange {
                            total_rows: self.total_rows,
                            visible_rows: self.visible_rows,
                            scroll_offset: self.scroll_offset,
                        },
                    );
                    let d = wheel_delta_rows(*delta, self.row_height);
                    if d != 0 && geom.max_scroll > 0 {
                        let next = geom.step_by(d);
                        if next != geom.scroll_offset {
                            shell.publish(Message::ScrollSet { list: self.list, offset: next });
                        }
                        shell.capture_event();
                    }
                }
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &R,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        if !cursor.is_over(bounds) {
            return mouse::Interaction::None;
        }
        if let Some(child_layout) = layout.children().next() {
            let child_viewport = bounds.intersection(viewport).unwrap_or(Rectangle::with_size(Size::ZERO));
            self.child.as_widget().mouse_interaction(&tree.children[0], child_layout, cursor, &child_viewport, renderer)
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        theme: &iced_core::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        if let Some(child_layout) = layout.children().next() {
            let child_cursor = if cursor.is_over(bounds) { cursor } else { mouse::Cursor::Unavailable };
            renderer.with_layer(clip, |renderer| {
                self.child.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    child_layout,
                    child_cursor,
                    &clip,
                );
            });
        }
    }
}

impl<'a, R: UiRenderer + 'static> From<ScrollListViewport<'a, R>> for Element<'a, Message, R> {
    fn from(w: ScrollListViewport<'a, R>) -> Self {
        Element::new(w)
    }
}

/// Draws a text child clipped out of `covering_rect` (matching toolkit `DrawClippedText`),
/// while leaving surrounding row highlight quads unclipped.
struct ClippedText<'a, R: UiRenderer> {
    covering_rect: Option<Rectangle>,
    child: Element<'a, Message, R>,
}

impl<'a, R: UiRenderer> Widget<Message, iced_core::Theme, R> for ClippedText<'a, R> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }

    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &layout::Limits) -> layout::Node {
        let child_node = self.child.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        let size = child_node.size();
        layout::Node::with_children(size, vec![child_node])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &R, operation: &mut dyn Operation) {
        if let Some(child_layout) = layout.children().next() {
            self.child.as_widget_mut().operate(&mut tree.children[0], child_layout, renderer, operation);
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        theme: &iced_core::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(child_layout) = layout.children().next() else {
            return;
        };
        if let Some(cover) = self.covering_rect {
            let Some(clip) = layout.bounds().intersection(viewport) else {
                return;
            };
            for strip in ee_iced::hud_widgets::subtract_rects(clip, &[cover]) {
                renderer.with_layer(strip, |renderer| {
                    self.child.as_widget().draw(
                        &tree.children[0],
                        renderer,
                        theme,
                        style,
                        child_layout,
                        cursor,
                        &strip,
                    );
                });
            }
        } else {
            self.child.as_widget().draw(&tree.children[0], renderer, theme, style, child_layout, cursor, viewport);
        }
    }
}

fn clip_text<'a, R: UiRenderer + 'static>(
    covering_rect: Option<Rectangle>,
    child: Element<'a, Message, R>,
) -> Element<'a, Message, R> {
    if covering_rect.is_some() {
        Element::new(ClippedText { covering_rect, child })
    } else {
        child
    }
}

/// Unconditionally isolates its child in a fresh renderer layer so modal dialogs draw strictly above
/// underlying form text (including text inside clipped list viewports).
struct ModalLayer<'a, R: UiRenderer> {
    child: Element<'a, Message, R>,
}

impl<'a, R: UiRenderer> Widget<Message, iced_core::Theme, R> for ModalLayer<'a, R> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &layout::Limits) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fill, Size::ZERO);
        let child_node = self.child.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(size, vec![child_node])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &R, operation: &mut dyn Operation) {
        if let Some(child_layout) = layout.children().next() {
            self.child.as_widget_mut().operate(&mut tree.children[0], child_layout, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &R,
        clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Some(child_layout) = layout.children().next() {
            self.child.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &R,
    ) -> mouse::Interaction {
        if let Some(child_layout) = layout.children().next() {
            self.child.as_widget().mouse_interaction(&tree.children[0], child_layout, cursor, viewport, renderer)
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        theme: &iced_core::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        if let Some(child_layout) = layout.children().next() {
            renderer.with_layer(clip, |renderer| {
                self.child.as_widget().draw(&tree.children[0], renderer, theme, style, child_layout, cursor, &clip);
            });
        }
    }
}

impl<'a, R: UiRenderer + 'static> From<ModalLayer<'a, R>> for Element<'a, Message, R> {
    fn from(w: ModalLayer<'a, R>) -> Self {
        Element::new(w)
    }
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
    /// Current toolkit scroll offset (`EeUiListCall::DisplayLine` / `Op::BarValue`) for a list box.
    fn list_scroll_offset(&mut self, _form: u32, _control: u32) -> usize {
        0
    }
}

/// One parsed row of an `EECBUIListBox` (`Available Bonuses` or `Purchased Bonuses`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpgradeRow {
    Header { category: String, is_special: bool },
    Upgrade { line: u32, upgrade_id: u32, label: String, points: String, selected: bool },
}

/// Parses raw `'/'`-separated `EECBUIListBox` lines into display rows (as the toolkit's `EECBUIListBox::DrawTextA`
/// drew them).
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
    /// Current toolkit scrollbar offsets (`EeUiListCall::DisplayLine`) for the four lists.
    pub scroll: ScrollOffsets,
}

impl Snapshot {
    pub fn read(host: &mut impl CivUiHost, active_form: u32) -> Self {
        let main = MainSnapshot::read(host);
        let dialog = DialogSnapshot::read(host, active_form);
        let scroll = ScrollOffsets {
            available: host.list_scroll_offset(FORM_CIV_BUILDER, CTL_AVAILABLE_LIST),
            purchased: host.list_scroll_offset(FORM_CIV_BUILDER, CTL_PURCHASED_LIST),
            save_files: if active_form == FORM_CIV_SAVE {
                host.list_scroll_offset(FORM_CIV_SAVE, CTL_SAVE_FILE_LIST)
            } else {
                0
            },
            load_files: if active_form == FORM_CIV_LOAD {
                host.list_scroll_offset(FORM_CIV_LOAD, CTL_LOAD_FILE_LIST)
            } else {
                0
            },
        };
        Snapshot { main, dialog, scroll }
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
    ScrollSet { list: ScrollList, offset: usize },
}

/// Actions returned to the UI thread for dispatch through `screens::civ_builder` / `screens::civ_whole`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Event(u32),
    BuyUpgrade {
        line: u32,
    },
    ReturnUpgrade {
        line: u32,
    },
    SetEditText {
        form: u32,
        control: u32,
        text: String,
    },
    SelectFile {
        form: u32,
        control: u32,
        line: u32,
        event: Option<u32>,
    },
    /// The list's first line shown (form, control) set (its scroll bar moved).
    Scroll {
        form: u32,
        control: u32,
        offset: usize,
    },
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
            fonts: fonts(&UiDb::repo()).expect("the civilization builder's fonts"),
        }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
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
            fonts: fonts(db)?,
        })
    }
}

/// The controls that draw text the toolkit's way (`dbuicontrols`): form 7's title, new-civilization button, column
/// headers, bonus lists and point totals; the name dialog's (form 15) title; the save dialog's (16) title, file list,
/// buttons and name label; the load dialog's (17) title and file list.
const MAIN_TEXT_CONTROLS: [u32; 12] = [0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 13, 14];
const NAME_TEXT_CONTROLS: [u32; 3] = [0, 2, 3];
const SAVE_TEXT_CONTROLS: [u32; 6] = [0, 1, 2, 3, 4, 6];
const LOAD_TEXT_CONTROLS: [u32; 5] = [0, 1, 2, 3, 4];
/// The bonus lists' form indexes (`kDbControlCBListBox`).
const INDEX_AVAILABLE_LIST: u32 = 7;
const INDEX_PURCHASED_LIST: u32 = 8;
/// A file dialog's file list's form index.
const INDEX_FILE_LIST: u32 = 1;

/// The fonts of the four forms' text controls, from their `dbuicontrols` records.
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    db.screen_fonts(&[
        (FORM_CIV_BUILDER, &MAIN_TEXT_CONTROLS),
        (FORM_CIV_NAME, &NAME_TEXT_CONTROLS),
        (FORM_CIV_SAVE, &SAVE_TEXT_CONTROLS),
        (FORM_CIV_LOAD, &LOAD_TEXT_CONTROLS),
    ])
}

/// The Civilization Builder screen state (form 7 + optional modal sub-dialog 15/16/17).
pub struct CivBuilderScreen {
    assets: Assets,
    snap: Snapshot,
    help: Option<HelpTarget>,
    /// the pointer's rest (the help banner's delay)
    pointer_rest: std::time::Duration,
    /// The four lists' first lines shown.
    scroll: ScrollOffsets,
    /// True while Form 15 (`DialogSnapshot::Name`) has its initial all-selected text (`UIEditBox` focus highlight).
    name_all_selected: bool,
    /// The toolkit's fonts for the labels (`toolkit_text`; every civ builder text control scales to its rectangle).
    fonts: FontCache,
}

/// A control's rectangle (`rect`: its `dbuicontrols.csv` fractions in 1024 x 768 design pixels) laid out as the
/// toolkit lays it out (`theme::scale_frac_rect`: whole inclusive pixels).
pub fn control_rect(rect: [f32; 4], size: Size) -> Rectangle {
    let [l, t, r, b] = rect;
    theme::scale_frac_rect([l / DESIGN.width, t / DESIGN.height, r / DESIGN.width, b / DESIGN.height], size)
}

/// The pixels a bottom medallion button's picture covers: the control's own inclusive rectangle. Unlike the
/// scenario intro's icons (`theme::bitmap_frac_rect`, a pixel more right and down), the toolkit draws these skinned
/// buttons' 128 x 128 cuts within the control (measured at 1024 x 768 on civ-builder / -load / -save / -name: the
/// picture one pixel wider and taller drew every medallion's right and bottom edges a pixel past the toolkit's).
fn bitmap_rect(rect: [f32; 4], size: Size) -> Rectangle {
    control_rect(rect, size)
}

/// A placed text as an element (nothing when there is no text).
fn placed<'a, R: UiRenderer + 'static>(text: Option<ee_iced::PlacedText>) -> Element<'a, Message, R> {
    match text {
        Some(t) => t.into(),
        None => Space::new().into(),
    }
}

impl CivBuilderScreen {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    /// How long the game's pointer has rested (the runtime's, each frame): the help banner waits for
    /// [`HELP_DELAY`].
    pub fn set_pointer_rest(&mut self, rested: std::time::Duration) {
        self.pointer_rest = rested;
    }

    /// The hovered medallion whose help waits (the runtime's help delay).
    pub fn help_key(&self) -> Option<theme::HelpKey> {
        self.help.map(|t| t as theme::HelpKey)
    }

    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    /// The font of form `form`'s control `control` (its `dbuicontrols` record).
    fn font(&self, form: u32, control: u32) -> ControlFont {
        self.assets.fonts.of(form, control)
    }

    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    pub fn new(assets: Assets, snap: Snapshot) -> Self {
        let scroll = snap.scroll;
        let name_all_selected = matches!(snap.dialog, DialogSnapshot::Name { .. });
        CivBuilderScreen {
            assets,
            snap,
            help: None,
            pointer_rest: std::time::Duration::ZERO,
            scroll,
            name_all_selected,
            fonts: FontCache::default(),
        }
    }

    /// Current scroll offset (first visible row index) for `list`.
    #[cfg(test)]
    pub(crate) fn scroll_offset(&self, list: ScrollList) -> usize {
        self.scroll.get(list)
    }

    /// The currently active form ID (7, 15, 16, or 17).
    pub fn active_form(&self) -> u32 {
        self.snap.dialog.form_id()
    }

    /// Rectangle of the covering modal form (Form 15 uses `RECT_NAME_BG`, Forms 16/17 use `RECT_DIALOG_BG`),
    /// matching toolkit `ResetClippedForms` (`ee_ui/manager.rs:226-235`).
    pub(crate) fn modal_covering_rect(&self, size: Size) -> Option<Rectangle> {
        match self.snap.dialog {
            DialogSnapshot::None => None,
            DialogSnapshot::Name { .. } => Some(control_rect(RECT_NAME_BG, size)),
            DialogSnapshot::Save { .. } | DialogSnapshot::Load { .. } => Some(control_rect(RECT_DIALOG_BG, size)),
        }
    }

    /// Replaces the snapshot when a form (re)opens.
    pub fn set_snapshot(&mut self, snap: Snapshot) {
        self.scroll = snap.scroll;
        self.name_all_selected = matches!(snap.dialog, DialogSnapshot::Name { .. });
        self.snap = snap;
        self.help = None;
    }

    /// Refreshes the snapshot on live state changes (e.g. after buying/returning an upgrade).
    pub fn refresh_snapshot(&mut self, snap: Snapshot) {
        if self.snap.dialog.form_id() != snap.dialog.form_id() {
            self.help = None;
            self.name_all_selected = matches!(snap.dialog, DialogSnapshot::Name { .. });
            self.scroll.save_files = snap.scroll.save_files;
            self.scroll.load_files = snap.scroll.load_files;
        }
        if snap.scroll.available != self.snap.scroll.available {
            self.scroll.available = snap.scroll.available;
        }
        if snap.scroll.purchased != self.snap.scroll.purchased {
            self.scroll.purchased = snap.scroll.purchased;
        }
        if snap.scroll.save_files != self.snap.scroll.save_files {
            self.scroll.save_files = snap.scroll.save_files;
        }
        if snap.scroll.load_files != self.snap.scroll.load_files {
            self.scroll.load_files = snap.scroll.load_files;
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
                self.name_all_selected = false;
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
            Message::ScrollSet { list, offset } => {
                self.scroll.set(list, offset);
                let (form, control) = list.toolkit_target();
                vec![Action::Scroll { form, control, offset }]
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

    /// Renders an interactive toolkit-matched vertical `UIScrollBar` (20px wide, up/down arrows, thumb, translucent track).
    #[allow(clippy::too_many_arguments)]
    fn view_scrollbar<'a, R: UiRenderer + 'static>(
        &'a self,
        list: ScrollList,
        probe_key: &'static str,
        track_bg: Color,
        track_border: Option<Color>,
        range: ScrollRange,
        row_height: f32,
        interactive: bool,
    ) -> Element<'a, Message, R> {
        ToolkitScrollbar {
            list,
            probe_key,
            up_icon: self.assets.scroll_up.clone(),
            down_icon: self.assets.scroll_down.clone(),
            thumb_icon: self.assets.scroll_thumb.clone(),
            track_bg,
            track_border,
            total_rows: range.total_rows,
            visible_rows: range.visible_rows,
            scroll_offset: range.scroll_offset,
            row_height,
            interactive,
        }
        .into()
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
        covering_rect: Option<Rectangle>,
        sx: f32,
        sy: f32,
    ) -> Element<'a, Message, R> {
        let list_id = if available { ScrollList::Available } else { ScrollList::Purchased };
        let list_height = list_rect.height;
        // `cb_available_bonuses_list_box` / `cb_purchased_bonuses_list_box`: their record's font, scaled to the
        // window (`CreateUserDefinedControl`); `EECBUIListBox` draws the special headers in its bold
        let window_height = sy * DESIGN.height;
        let list_font =
            self.font(FORM_CIV_BUILDER, if available { INDEX_AVAILABLE_LIST } else { INDEX_PURCHASED_LIST });
        let designed = self.assets.fonts.designed_height(FORM_CIV_BUILDER);
        let norm_font = self.fonts.control(list_font, list_rect, 0.0, window_height, designed);
        let bold_font =
            self.fonts.control(ControlFont { bold: true, ..list_font }, list_rect, 0.0, window_height, designed);
        // `EECBUIListBox` uses 1px inter-row leading over `tahoma_12` scaled to 13px (`line_height + 1 = 16px`
        // at 1024x768) and draws 1px inside the control's top edge (`border = 0` -> `inset = 1.0`).
        let row_h = norm_font.as_deref().map(|f| (f.line_height() + 1) as f32).unwrap_or(UPGRADE_ROW_HEIGHT * sy);
        // `ee_ui::list::List::set_rectangle` computes `floor(rect.h - 2 * border) / line_height` (border >= 1).
        let visible_rows = visible_row_count((list_height - 2.0).max(0.0), row_h).max(1);
        let needs_sb = list_needs_scrollbar(rows.len(), list_height, row_h);
        let max_scroll = rows.len().saturating_sub(visible_rows);
        let scroll_offset = self.scroll.get(list_id).min(max_scroll);
        let _ = sx;
        let text_w = (list_rect.width - if needs_sb { SCROLL_BAR_WIDTH } else { 0.0 }).max(1.0);
        let mut col = column![].spacing(0.0).width(Length::Fill);
        for row_item in rows.iter().skip(scroll_offset).take(visible_rows) {
            match row_item {
                UpgradeRow::Header { category, is_special } => {
                    let f = if *is_special { &bold_font } else { &norm_font };
                    let elem: Element<'_, Message, R> = match f {
                        Some(font) => {
                            let mut glyphs = Vec::new();
                            font.place(category, 2.0, 1.0 + font.ascent() as f32, &mut glyphs);
                            clip_text(
                                covering_rect,
                                font.text(glyphs, Color::BLACK).width(Length::Fill).height(Length::Fixed(row_h)).into(),
                            )
                        }
                        None => Space::new().height(Length::Fixed(row_h)).into(),
                    };
                    col = col.push(elem);
                }
                UpgradeRow::Upgrade { line, label, points, selected, .. } => {
                    let row_content: Element<'_, Message, R> = match &norm_font {
                        Some(font) => {
                            let mut glyphs = Vec::new();
                            let base_y = 1.0 + font.ascent() as f32;
                            // Match `screens::civ_list::INDENT` (7 spaces prepended before upgrade text).
                            let indent_x = 2.0 + font.measure("       ") as f32;
                            font.place(label, indent_x, base_y, &mut glyphs);
                            let name_el: Element<'_, Message, R> =
                                clip_text(covering_rect, font.text(glyphs, Color::BLACK).into());
                            if show_points {
                                let mut pt_glyphs = Vec::new();
                                // Match `screens::civ_list::SPACER` (two trailing spaces right-aligned to `text.right + 1`).
                                let pw = font.measure(points) as f32;
                                let spacer_w = font.measure("  ") as f32;
                                let px = (text_w - pw - spacer_w).max(0.0).floor();
                                font.place(points, px, base_y, &mut pt_glyphs);
                                let pt_el: Element<'_, Message, R> =
                                    clip_text(covering_rect, font.text(pt_glyphs, DARK_BLUE_TEXT).into());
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
        let scroll: Element<'_, Message, R> = ScrollListViewport {
            list: list_id,
            total_rows: rows.len(),
            visible_rows,
            scroll_offset,
            row_height: row_h,
            interactive,
            child: col.into(),
        }
        .into();
        if needs_sb {
            let probe_key = if available { "available_scrollbar" } else { "purchased_scrollbar" };
            let bar = self.view_scrollbar::<R>(
                list_id,
                probe_key,
                UPGRADE_SCROLL_BG,
                None,
                ScrollRange { total_rows: rows.len(), visible_rows, scroll_offset },
                row_h,
                interactive,
            );
            // Toolkit `List::check_scroll_bar` places the 20px scrollbar at `rect.right - 20` (inclusive `rect.right`
            // = `width - 1`, so 1px left of the right edge) with height `text.bottom - text.top` (`height - 1`).
            let bar_col =
                column![bar, Space::new().height(1.0)].width(Length::Fixed(SCROLL_BAR_WIDTH)).height(Length::Fill);
            row![scroll, bar_col, Space::new().width(1.0)].width(Length::Fill).height(Length::Fill).into()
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
        let designed_height = self.assets.fonts.designed_height(FORM_CIV_BUILDER);
        let tk = TextLayout { fonts: &self.fonts, window_height: size.height, designed_height };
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
            self.font(FORM_CIV_BUILDER, 0),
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
                    self.font(FORM_CIV_BUILDER, 1),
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
                self.font(FORM_CIV_BUILDER, 3),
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
                self.font(FORM_CIV_BUILDER, 4),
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
                self.font(FORM_CIV_BUILDER, 5),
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
                self.font(FORM_CIV_BUILDER, 6),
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

        // When a modal sub-dialog (Form 15/16/17) is open above Form 7, toolkit `ResetClippedForms`
        // (`ee_ui/manager.rs:226-235`) + `DrawClippedText` (`ee_ui/draw.rs:106`) clips underlying
        // `EECBUIListBox` text out of each covering form's own rectangle (leaving highlight quads unclipped).
        let covering_rect = self.modal_covering_rect(size);

        // Control 7 (203): Available Bonuses List Box (right column)
        let r = control_rect(RECT_AVAILABLE_LIST, size);
        let avail_list = self.view_upgrade_list::<R>(
            &main.available,
            main.available_show_points,
            true,
            interactive,
            r,
            covering_rect,
            sx,
            sy,
        );
        let avail_elem: Element<'_, Message, R> =
            if interactive { ProbeWrap::new("available_list", "", avail_list).into() } else { avail_list };
        layers.push(theme::place(avail_elem, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));

        // Control 8 (204): Purchased Bonuses List Box (left column)
        let r = control_rect(RECT_PURCHASED_LIST, size);
        let bought_list = self.view_upgrade_list::<R>(
            &main.purchased,
            main.purchased_show_points,
            false,
            interactive,
            r,
            covering_rect,
            sx,
            sy,
        );
        let bought_elem: Element<'_, Message, R> =
            if interactive { ProbeWrap::new("purchased_list", "", bought_list).into() } else { bought_list };
        layers.push(theme::place(bought_elem, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));

        // Controls 9..10 (205..206): Total Points Spent
        let r = control_rect(RECT_SPENT_LABEL, size);
        layers.push(theme::place(
            placed(tk.label(
                &main.points_spent_label,
                r,
                self.font(FORM_CIV_BUILDER, 9),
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
                self.font(FORM_CIV_BUILDER, 10),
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
                    self.font(FORM_CIV_BUILDER, 13),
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
                    self.font(FORM_CIV_BUILDER, 14),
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
            if let Some(help) = HELP_DELAY.shown(self.help_text(), self.pointer_rest) {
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
        form: u32,
        list_id: ScrollList,
        files: &'a [String],
        selected: Option<usize>,
        on_select: impl Fn(usize) -> Message + 'a,
        scrollbar_key: &'static str,
        list_rect: Rectangle,
        _sx: f32,
        sy: f32,
    ) -> Element<'a, Message, R> {
        let list_height = list_rect.height;
        // the list's record font, the table's size (not scaled)
        let file_font = self.fonts.control(
            self.font(form, INDEX_FILE_LIST),
            Rectangle::default(),
            2.0,
            sy * DESIGN.height,
            self.assets.fonts.designed_height(form),
        );
        let row_h = file_font.as_deref().map(|f| f.line_height() as f32 + 1.0).unwrap_or(FILE_ROW_HEIGHT * sy);
        let inner_h = (list_height - 4.0).max(0.0);
        let visible_rows = visible_row_count(inner_h, row_h).max(1);
        let needs_sb = list_needs_scrollbar(files.len(), inner_h, row_h);
        let max_scroll = files.len().saturating_sub(visible_rows);
        let scroll_offset = self.scroll.get(list_id).min(max_scroll);
        let mut col = column![].spacing(0.0).width(Length::Fill);
        for (idx, file) in files.iter().enumerate().skip(scroll_offset).take(visible_rows) {
            let is_sel = selected == Some(idx);
            let fg = if is_sel { theme::BUTTON_FOCUS_COLOR } else { Color::WHITE };
            let row_text: Element<'_, Message, R> = match &file_font {
                Some(font) => {
                    let mut glyphs = Vec::new();
                    font.place(file, 0.0, 1.0 + font.ascent() as f32, &mut glyphs);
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
        let viewport: Element<'_, Message, R> = ScrollListViewport {
            list: list_id,
            total_rows: files.len(),
            visible_rows,
            scroll_offset,
            row_height: row_h,
            interactive: true,
            child: col.into(),
        }
        .into();
        let scroll: Element<'_, Message, R> = container(viewport)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style { background: Some(FILE_LIST_BG.into()), ..Default::default() })
            .into();
        if needs_sb {
            let framed = theme::bevel_frame(
                row![scroll, Space::new().width(SCROLL_BAR_WIDTH - 1.0)]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into(),
                2.0,
                true,
            );
            let bar = self.view_scrollbar::<R>(
                list_id,
                scrollbar_key,
                Color::TRANSPARENT,
                None,
                ScrollRange { total_rows: files.len(), visible_rows, scroll_offset },
                row_h,
                true,
            );
            // Toolkit `List::check_scroll_bar` places the 20px scrollbar at `rect.right - 20` (`width - 21`),
            // `y = border` (2), `length = text.bottom - text.top` (`height - 5`).
            let bar_x = (list_rect.width - SCROLL_BAR_WIDTH - 1.0).max(0.0);
            let bar_h = (list_height - 5.0).max(0.0);
            let placed_bar = theme::place(bar, bar_x, 2.0, Length::Fixed(SCROLL_BAR_WIDTH), Length::Fixed(bar_h));
            Stack::with_children(vec![framed, placed_bar]).width(Length::Fill).height(Length::Fill).into()
        } else {
            theme::bevel_frame(scroll, 2.0, true)
        }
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

    /// Focused Form 15 edit box with solid black background and toolkit blue `(0, 0, 255)` all-text selection highlight.
    #[allow(clippy::too_many_arguments)]
    fn focused_selected_edit_box<'a, R: UiRenderer + 'static>(
        &'a self,
        value: &'a str,
        rect: Rectangle,
        tk: &TextLayout<'_>,
        on_input: impl Fn(String) -> Message + 'a,
        on_submit: Message,
        sx: f32,
        sy: f32,
    ) -> Element<'a, Message, R> {
        let mut inner_layers: Vec<Element<'a, Message, R>> = Vec::with_capacity(3);
        let edit_font = tk.font(ControlFont::tahoma(14, false, super::toolkit_text::FontScale::Control), rect, 2.0);
        if let Some(font) = &edit_font {
            let sel_w = font.measure(value) as f32;
            let sel_h = font.line_height() as f32;
            if sel_w > 0.0 {
                let highlight =
                    container(Space::new()).width(Length::Fixed(sel_w)).height(Length::Fixed(sel_h)).style(|_| {
                        container::Style { background: Some(Color::from_rgb8(0, 0, 255).into()), ..Default::default() }
                    });
                inner_layers.push(highlight.into());
            }
            let mut glyphs = Vec::new();
            font.place(value, 0.0, font.ascent() as f32, &mut glyphs);
            inner_layers.push(font.text(glyphs, Color::WHITE).width(Length::Fill).height(Length::Fill).into());
        }
        // Transparent interactive text_input overlay so keyboard/mouse editing works immediately.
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
                icon: Color::TRANSPARENT,
                placeholder: Color::TRANSPARENT,
                value: Color::TRANSPARENT,
                selection: Color::TRANSPARENT,
            });
        inner_layers.push(container(input).width(Length::Fill).height(Length::Fill).center_y(Length::Fill).into());
        let inner = container(Stack::with_children(inner_layers).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style { background: Some(Color::BLACK.into()), ..Default::default() });
        theme::bevel_frame(inner.into(), 2.0, true)
    }

    /// Renders an active modal sub-dialog (Form 15, 16, or 17) on top of Form 7.
    fn push_dialog_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
    ) {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        // the three dialogs are designed at the same size
        let designed_height = self.assets.fonts.designed_height(FORM_CIV_SAVE);
        let tk = TextLayout { fonts: &self.fonts, window_height: size.height, designed_height };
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
                    placed(tk.label(title, r, self.font(FORM_CIV_NAME, 0), 0.0, Align::Center, false, Color::WHITE)),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 1 (410): Edit box (opens focused with all text selected in blue on solid black)
                let r = control_rect(RECT_NAME_EDIT, size);
                let edit = if self.name_all_selected {
                    self.focused_selected_edit_box::<R>(
                        name,
                        r,
                        &tk,
                        Message::NameDialogInput,
                        Message::NameDialogSubmit,
                        sx,
                        sy,
                    )
                } else {
                    Self::edit_box::<R>(name, Message::NameDialogInput, Message::NameDialogSubmit, sx, sy)
                };
                layers.push(theme::place(
                    ProbeWrap::new("new_civ_name", name.clone(), edit),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 2 (411): OK
                let btn_font = |control: u32| self.font(FORM_CIV_NAME, control);
                let r = control_rect(RECT_NAME_OK, size);
                layers.push(theme::place(
                    FlatButton::new(flat.clone(), "new_civ_ok", ok_label.clone())
                        .placed_label(tk.button(ok_label, r, btn_font(2), 2.0, Color::WHITE))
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
                        .placed_label(tk.button(cancel_label, r, btn_font(3), 2.0, Color::WHITE))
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
                    placed(tk.label(title, r, self.font(FORM_CIV_SAVE, 0), 0.0, Align::Center, false, Color::WHITE)),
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
                        self.font(FORM_CIV_SAVE, 6),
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
                    FORM_CIV_SAVE,
                    ScrollList::SaveFiles,
                    files,
                    *selected,
                    Message::SelectSaveFile,
                    "save_file_scrollbar",
                    r,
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
                let btn_font = |control: u32| self.font(FORM_CIV_SAVE, control);
                // Control 2 (421): Delete
                let r = control_rect(RECT_SAVE_DELETE, size);
                layers.push(theme::place(
                    FlatButton::new(flat.clone(), "save_delete", delete_label.clone())
                        .placed_label(tk.button(delete_label, r, btn_font(2), 2.0, Color::WHITE))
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
                        .placed_label(tk.button(save_label, r, btn_font(3), 2.0, Color::WHITE))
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
                        .placed_label(tk.button(cancel_label, r, btn_font(4), 2.0, Color::WHITE))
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
                    placed(tk.label(title, r, self.font(FORM_CIV_LOAD, 0), 0.0, Align::Center, false, Color::WHITE)),
                    r.x,
                    r.y,
                    Length::Fixed(r.width),
                    Length::Fixed(r.height),
                ));
                // Control 1 (425): File list
                let r = control_rect(RECT_LOAD_LIST, size);
                let list = self.view_file_list::<R>(
                    FORM_CIV_LOAD,
                    ScrollList::LoadFiles,
                    files,
                    *selected,
                    Message::SelectLoadFile,
                    "load_file_scrollbar",
                    r,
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
                let btn_font = |control: u32| self.font(FORM_CIV_LOAD, control);
                // Control 2 (426): Delete
                let r = control_rect(RECT_LOAD_DELETE, size);
                layers.push(theme::place(
                    FlatButton::new(flat.clone(), "load_delete", delete_label.clone())
                        .placed_label(tk.button(delete_label, r, btn_font(2), 2.0, Color::WHITE))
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
                        .placed_label(tk.button(load_label, r, btn_font(3), 2.0, Color::WHITE))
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
                        .placed_label(tk.button(cancel_label, r, btn_font(3), 2.0, Color::WHITE))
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
        if !main_interactive {
            // Render modal sub-dialog in its own forced layer so its panel and buttons draw strictly above
            // Form 7's text (including text inside ScrollListViewport's layer).
            let mut dialog_layers: Vec<Element<'_, Message, R>> = Vec::with_capacity(12);
            self.push_dialog_layers::<R>(&mut dialog_layers, size);
            layers.push(
                ModalLayer {
                    child: Stack::with_children(dialog_layers).width(Length::Fill).height(Length::Fill).into(),
                }
                .into(),
            );
        }
        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "civ_builder_tests.rs"]
mod tests;
