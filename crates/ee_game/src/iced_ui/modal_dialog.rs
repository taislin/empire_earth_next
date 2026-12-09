//! Generic modal dialog (`EEUIFError`, `screens/dialog.rs` / `screens/shells_dialog.rs`) in iced.
//!
//! Renders all five `EEUIFError` modes (`Message`, `Question`, `YesNoCancel`, `Password`, `Cancel`) over the active
//! game or menu screen using the toolkit's exact gold-framed parchment panel (`EEGenericBack_Gold`, fill
//! `(0.91, 0.85, 0.73)`), 1024x768 fractional layout coordinates, Tahoma 16 window-scaled typography (`toolkit_text`),
//! translucent white 1-pixel beveled buttons (`kMessageButtonColor` / `kMessageFocusedColor`), and white/black/gold
//! edit box for text/password prompts.
//!
//! State is read from the live `EEUIFError` toolkit form controls via [`ModalDialogHost`]; button clicks, edit-box
//! changes, and Enter submissions route back through `bridge::dialogs` (`ButtonUp` on controls 1..=3 and `SetEditText`
//! on control 4).

use ee_iced::{Element, FlatButton, FlatButtonSkin, PanelSkin, PlacedGlyph, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::{Border, Color, Length, Rectangle, Size};
use iced_widget::{container, scrollable, text_input, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::{Align, ControlFont, FontCache, FontScale, TextLayout};
use super::ui_db::UiDb;

/// Synthetic toolkit form ID assigned to `EEUIFError` shell forms (`screens/dialog_inputs_ffi.rs`).
/// Distinct from `dbuiforms.csv` IDs (`0..40`) and `FORM_SCENARIO_EDITOR` (`u32::MAX`).
pub const FORM_MODAL_DIALOG: u32 = u32::MAX - 1;

/// Toolkit control indices on `EEUIFError` (matching `screens/dialog.rs::construct` add order).
pub const CTL_LABEL: u32 = 0;
pub const CTL_OK: u32 = 1;
pub const CTL_NO: u32 = 2;
pub const CTL_CANCEL: u32 = 3;
pub const CTL_EDIT: u32 = 4;

/// Fractional rectangles from `screens/dialog.rs` (1024 x 768 design).
const RECT_PANEL: [f32; 4] = [295.0 / 1024.0, 262.0 / 768.0, 730.0 / 1024.0, 506.0 / 768.0];
const RECT_LABEL: [f32; 4] = [325.0 / 1024.0, 300.0 / 768.0, 699.0 / 1024.0, 460.0 / 768.0];
const RECT_LABEL_PASSWORD: [f32; 4] = [325.0 / 1024.0, 300.0 / 768.0, 699.0 / 1024.0, 420.0 / 768.0];
const RECT_EDIT: [f32; 4] = [325.0 / 1024.0, 430.0 / 768.0, 699.0 / 1024.0, 460.0 / 768.0];

const RECT_BTN_CENTER: [f32; 4] = [451.0 / 1024.0, 465.0 / 768.0, 573.0 / 1024.0, 491.0 / 768.0];
const RECT_BTN_Q_YES: [f32; 4] = [388.0 / 1024.0, 465.0 / 768.0, 510.0 / 1024.0, 491.0 / 768.0];
const RECT_BTN_Q_NO: [f32; 4] = [514.0 / 1024.0, 465.0 / 768.0, 636.0 / 1024.0, 491.0 / 768.0];
const RECT_BTN_YNC_YES: [f32; 4] = [325.0 / 1024.0, 465.0 / 768.0, 447.0 / 1024.0, 491.0 / 768.0];
const RECT_BTN_YNC_NO: [f32; 4] = RECT_BTN_CENTER;
const RECT_BTN_YNC_CANCEL: [f32; 4] = [577.0 / 1024.0, 465.0 / 768.0, 699.0 / 1024.0, 491.0 / 768.0];

/// Exact toolkit colours (`screens/dialog.rs` & `screens/shells_dialog.rs`).
const PARCHMENT_BG: Color = Color::from_rgb(0.91, 0.85, 0.73);
const TEXT_COLOR: Color = Color::BLACK;
const BUTTON_BG_COLOR: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.4);
const BUTTON_PRESSED_BG: Color = Color::from_rgba(0.85, 0.85, 0.85, 0.55);
const BUTTON_FOCUS_COLOR: Color = Color::from_rgb(0.61, 0.46, 0.0);
const EDIT_BG_COLOR: Color = Color::WHITE;
const EDIT_SELECTION_COLOR: Color = Color::from_rgb(0.61, 0.46, 0.0);

/// The `dbuifonts` row `EEUIFError` draws with (`EE_SCREENS_DLG_FONT`: `UIFontTable::CreateClosestFont(0x1c, ...)`,
/// `tahoma_16`), scaled to the window's height over 768.
const DIALOG_FONT_ROW: u32 = 0x1c;

/// The dialog's font: its `dbuifonts` record, scaled to the window.
fn dialog_font(db: &UiDb) -> Result<ControlFont, String> {
    let spec = db.font_row(DIALOG_FONT_ROW).ok_or_else(|| format!("dbuifonts: no row {DIALOG_FONT_ROW}"))?;
    Ok(ControlFont { face: spec.face, px: spec.px, bold: spec.bold, scale: FontScale::Window, shadow: spec.shadow })
}
const BUTTON_BORDER: f32 = 1.0;

/// Scales an `EEUIFError` button rectangle (`EE_SCREENS_DLG_CALC`: fractional sides of `size.width`/`size.height`
/// with exclusive right/bottom edges, e.g. `[388, 465, 510, 491]` -> `x=388, y=465, w=122, h=26` at 1024x768).
fn dlg_button_rect(frac: [f32; 4], size: Size) -> Rectangle {
    let [x0, y0, x1, y1] = frac;
    let l = (x0 * size.width).round();
    let t = (y0 * size.height).round();
    let r = (x1 * size.width).round();
    let b = (y1 * size.height).round();
    Rectangle { x: l, y: t, width: (r - l).max(0.0), height: (b - t).max(0.0) }
}

/// Which of the 5 `EEUIFError` modes is active (`screens/dialog.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogMode {
    /// Informational message with optional OK button (`EE_SCREENS_DIALOG_MESSAGE`).
    Message { show_ok: bool },
    /// Two-button Yes / No confirmation (`EE_SCREENS_DIALOG_QUESTION`).
    Question,
    /// Three-button Yes / No / Cancel prompt (`EE_SCREENS_DIALOG_YES_NO_CANCEL`).
    YesNoCancel,
    /// Single-line text or password entry with OK button (`EE_SCREENS_DIALOG_PASSWORD`).
    Password,
    /// Single Cancel button (`EE_SCREENS_DIALOG_CANCEL`).
    Cancel,
}

impl Default for DialogMode {
    fn default() -> Self {
        DialogMode::Message { show_ok: true }
    }
}

/// Horizontal text alignment of the message label (`UITextLabel::mAlignment`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

impl TextAlign {
    pub const fn from_raw(raw: u32) -> Self {
        match raw {
            0 => TextAlign::Left,
            1 => TextAlign::Center,
            _ => TextAlign::Right,
        }
    }

    const fn to_toolkit(self) -> Align {
        match self {
            TextAlign::Left => Align::Left,
            TextAlign::Center => Align::Center,
            TextAlign::Right => Align::Right,
        }
    }
}

/// Safe read-only host trait for inspecting a live `EEUIFError` toolkit form.
pub trait ModalDialogHost {
    /// Returns the message label text (control 0).
    fn label_text(&mut self) -> String;
    /// Returns the message label alignment (`0` left, `1` center, `2` right).
    fn label_alignment(&mut self) -> u32;
    /// Returns `(visible, caption)` for button `control` (`CTL_OK`, `CTL_NO`, or `CTL_CANCEL`).
    fn button_state(&mut self, control: u32) -> (bool, String);
    /// Returns `(visible, text, is_password)` for the edit box (`CTL_EDIT`).
    fn edit_state(&mut self) -> (bool, String, bool);
}

/// Snapshot of the live `EEUIFError` dialog state (read on the UI thread).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub mode: DialogMode,
    pub message: String,
    pub align: TextAlign,
    pub ok_label: String,
    pub no_label: String,
    pub cancel_label: String,
    pub edit_text: String,
    pub is_password: bool,
}

impl Snapshot {
    /// Reads all live dialog controls from `host` and derives the active [`DialogMode`].
    pub fn read(host: &mut impl ModalDialogHost) -> Snapshot {
        let message = host.label_text();
        let align = TextAlign::from_raw(host.label_alignment());
        let (ok_vis, ok_label) = host.button_state(CTL_OK);
        let (no_vis, no_label) = host.button_state(CTL_NO);
        let (cancel_vis, cancel_label) = host.button_state(CTL_CANCEL);
        let (edit_vis, edit_text, is_password) = host.edit_state();

        let mode = if edit_vis {
            DialogMode::Password
        } else if ok_vis && no_vis && cancel_vis {
            DialogMode::YesNoCancel
        } else if ok_vis && no_vis {
            DialogMode::Question
        } else if !ok_vis && !no_vis && cancel_vis {
            DialogMode::Cancel
        } else {
            DialogMode::Message { show_ok: ok_vis }
        };

        Snapshot { mode, message, align, ok_label, no_label, cancel_label, edit_text, is_password }
    }
}

/// Messages produced by the modal dialog widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    PressOk,
    PressNo,
    PressCancel,
    EditChanged(String),
    Submit,
}

/// Actions sent from the graphics thread back to the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Sync typed text into toolkit edit box control 4.
    SetEditText(String),
    /// Trigger `ButtonUp` on toolkit button control (`CTL_OK`, `CTL_NO`, or `CTL_CANCEL`).
    TriggerButton(u32),
}

/// Graphics assets for the modal dialog (`EEGenericBack_Gold` panel skin).
#[derive(Clone)]
pub struct Assets {
    panel: PanelSkin,
    /// The dialog's font (its `dbuifonts` record).
    font: ControlFont,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { panel: theme::synthetic_panel_skin(), font: dialog_font(&UiDb::repo()).expect("the dialog's font") }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
        let panel = theme::load_gold_panel_skin()?;
        Ok(Assets { panel, font: dialog_font(db)? })
    }
}

/// Generic modal dialog state on the graphics thread.
pub struct ModalDialogScreen {
    assets: Assets,
    snapshot: Snapshot,
    fonts: FontCache,
}

impl ModalDialogScreen {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        ModalDialogScreen { assets, snapshot, fonts: FontCache::default() }
    }

    /// Replaces the full snapshot when a new modal dialog opens.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Refreshes live dialog state without clobbering the user's in-progress typed text in Password mode.
    pub fn refresh_snapshot(&mut self, mut snapshot: Snapshot) {
        if self.snapshot.mode == DialogMode::Password
            && snapshot.mode == DialogMode::Password
            && !self.snapshot.edit_text.is_empty()
            && snapshot.edit_text.is_empty()
        {
            snapshot.edit_text = self.snapshot.edit_text.clone();
        }
        self.snapshot = snapshot;
    }

    pub fn mode(&self) -> DialogMode {
        self.snapshot.mode
    }

    pub fn edit_text(&self) -> &str {
        &self.snapshot.edit_text
    }

    /// Processes a widget message and returns actions for the UI thread.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        match message {
            Message::PressOk => match self.snapshot.mode {
                DialogMode::Password => {
                    vec![Action::SetEditText(self.snapshot.edit_text.clone()), Action::TriggerButton(CTL_OK)]
                }
                DialogMode::Message { show_ok: false } | DialogMode::Cancel => Vec::new(),
                _ => vec![Action::TriggerButton(CTL_OK)],
            },
            Message::PressNo => match self.snapshot.mode {
                DialogMode::Question | DialogMode::YesNoCancel => vec![Action::TriggerButton(CTL_NO)],
                _ => Vec::new(),
            },
            Message::PressCancel => match self.snapshot.mode {
                DialogMode::Cancel | DialogMode::YesNoCancel => vec![Action::TriggerButton(CTL_CANCEL)],
                _ => Vec::new(),
            },
            Message::EditChanged(text) => {
                self.snapshot.edit_text = text.clone();
                vec![Action::SetEditText(text)]
            }
            Message::Submit => match self.snapshot.mode {
                DialogMode::Password => {
                    vec![Action::SetEditText(self.snapshot.edit_text.clone()), Action::TriggerButton(CTL_OK)]
                }
                DialogMode::Message { show_ok: true } | DialogMode::Question | DialogMode::YesNoCancel => {
                    vec![Action::TriggerButton(CTL_OK)]
                }
                DialogMode::Message { show_ok: false } | DialogMode::Cancel => Vec::new(),
            },
        }
    }

    /// Lays out the modal dialog at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();

        // Gold-framed parchment background (`EEGenericBack_Gold`, color [0.91, 0.85, 0.73], opacity 1.0, ornate corners).
        let pr = theme::scale_frac_rect(RECT_PANEL, size);
        layers.push(theme::place(
            SkinnedPanel::new(self.assets.panel.clone(), 1.0, true, sx, sy).with_fill(PARCHMENT_BG),
            pr.x,
            pr.y,
            Length::Fixed(pr.width),
            Length::Fixed(pr.height),
        ));

        let tk = TextLayout { fonts: &self.fonts, window_height: size.height, designed_height: DESIGN.height };

        // Message label (control 0): Tahoma 16 window-scaled, black, wrapped, vertically centered in Message mode.
        let label_frac = if self.snapshot.mode == DialogMode::Password { RECT_LABEL_PASSWORD } else { RECT_LABEL };
        let lr = theme::scale_frac_rect(label_frac, size);
        let center_v = matches!(self.snapshot.mode, DialogMode::Message { .. });
        let label_widget = self.build_message_label::<R>(&tk, lr, center_v);
        layers.push(theme::place(label_widget, lr.x, lr.y, Length::Fixed(lr.width), Length::Fixed(lr.height)));

        // Optional edit box (control 4, Password/Text prompt mode).
        if self.snapshot.mode == DialogMode::Password {
            let er = theme::scale_frac_rect(RECT_EDIT, size);
            let input = text_input("", &self.snapshot.edit_text)
                .secure(self.snapshot.is_password)
                .on_input(Message::EditChanged)
                .on_submit(Message::Submit)
                .font(theme::sans(iced_core::font::Weight::Normal))
                .size(16.0 * sy)
                .padding([4.0 * sy, 6.0 * sx])
                .width(Length::Fill)
                .style(|_theme, _status| text_input::Style {
                    background: EDIT_BG_COLOR.into(),
                    border: Border::default(),
                    icon: TEXT_COLOR,
                    placeholder: Color::from_rgb8(120, 120, 120),
                    value: TEXT_COLOR,
                    selection: EDIT_SELECTION_COLOR,
                });
            let edit_inner = container(input)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_y(Length::Fill)
                .style(|_| container::Style { background: Some(EDIT_BG_COLOR.into()), ..Default::default() });
            let edit_box = theme::bevel_frame(edit_inner.into(), 2.0, true);
            layers.push(theme::place(
                ProbeWrap::new("input", self.snapshot.edit_text.clone(), edit_box),
                er.x,
                er.y,
                Length::Fixed(er.width),
                Length::Fixed(er.height),
            ));
        }

        // Mode-specific buttons (controls 1..=3): translucent white fill (0.4), 1px bevel border, black text, gold hover.
        let btn_skin = FlatButtonSkin {
            background: BUTTON_BG_COLOR,
            pressed_background: BUTTON_PRESSED_BG,
            border_color: Color::BLACK,
            font: theme::sans(iced_core::font::Weight::Normal),
            text_size: 16.0 * sy,
            text_color: TEXT_COLOR,
            focus_color: BUTTON_FOCUS_COLOR,
        };

        let mut push_btn = |key: &'static str, label: &str, frac: [f32; 4], msg: Message| {
            let r = dlg_button_rect(frac, size);
            let placed = tk.button(label, r, self.assets.font, BUTTON_BORDER, TEXT_COLOR);
            let btn = FlatButton::new(btn_skin.clone(), key, label)
                .border_width(BUTTON_BORDER)
                .placed_label(placed)
                .on_press(msg);
            layers.push(theme::place(btn, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        };

        match self.snapshot.mode {
            DialogMode::Message { show_ok: true } | DialogMode::Password => {
                push_btn("ok", &self.snapshot.ok_label, RECT_BTN_CENTER, Message::PressOk);
            }
            DialogMode::Message { show_ok: false } => {}
            DialogMode::Question => {
                push_btn("ok", &self.snapshot.ok_label, RECT_BTN_Q_YES, Message::PressOk);
                push_btn("no", &self.snapshot.no_label, RECT_BTN_Q_NO, Message::PressNo);
            }
            DialogMode::YesNoCancel => {
                push_btn("ok", &self.snapshot.ok_label, RECT_BTN_YNC_YES, Message::PressOk);
                push_btn("no", &self.snapshot.no_label, RECT_BTN_YNC_NO, Message::PressNo);
                push_btn("cancel", &self.snapshot.cancel_label, RECT_BTN_YNC_CANCEL, Message::PressCancel);
            }
            DialogMode::Cancel => {
                push_btn("cancel", &self.snapshot.cancel_label, RECT_BTN_CENTER, Message::PressCancel);
            }
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }

    fn build_message_label<R: UiRenderer + 'static>(
        &self,
        tk: &TextLayout<'_>,
        rect: Rectangle,
        center_vertically: bool,
    ) -> Element<'_, Message, R> {
        if self.snapshot.message.is_empty() {
            return Space::new().into();
        }
        let Some(font) = tk.font(self.assets.font, rect, 0.0) else {
            return Space::new().into();
        };
        let inset = 1.0;
        let scroll_bar_span = 21.0;
        let full_w = (rect.width - 1.0 - 2.0 * inset).max(1.0);
        let avail_h = (rect.height - 1.0 - 2.0 * inset).max(1.0);
        let line_h = font.line_height().max(1) as f32;

        let mut lines = font.wrap(&self.snapshot.message, full_w);
        let needs_scroll = lines.len() as f32 * line_h > avail_h;
        let wrap_w = if needs_scroll { (full_w - scroll_bar_span).max(1.0) } else { full_w };
        if needs_scroll {
            lines = font.wrap(&self.snapshot.message, wrap_w);
        }

        // Vertical centering matches `dialog.rs::open` for `EE_SCREENS_DIALOG_MESSAGE`.
        let y_offset = if center_vertically && !needs_scroll {
            let lines_fit = ((rect.height / line_h).floor() as i32 - 2).max(0) as usize;
            if lines_fit > lines.len() {
                (lines_fit - lines.len()) as f32 * line_h * 0.5
            } else {
                0.0
            }
        } else {
            0.0
        };

        let mut glyphs: Vec<PlacedGlyph> = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let line_w = font.measure(line) as f32;
            let x = match self.snapshot.align.to_toolkit() {
                Align::Left => inset,
                Align::Center => (inset + (wrap_w - line_w) * 0.5).floor().max(inset),
                Align::Right => (inset + wrap_w - line_w).floor().max(inset),
            };
            let baseline = (inset + y_offset + i as f32 * line_h).floor() + font.ascent() as f32;
            font.place(line, x, baseline, &mut glyphs);
        }

        let total_h = (inset + y_offset + lines.len() as f32 * line_h + inset).max(rect.height);
        let placed = font.text(glyphs, TEXT_COLOR);
        if needs_scroll {
            scrollable(container(placed).width(Length::Fill).height(Length::Fixed(total_h)))
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            placed.into()
        }
    }
}

#[cfg(test)]
#[path = "modal_dialog_tests.rs"]
mod tests;
