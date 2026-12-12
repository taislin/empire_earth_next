//! The scenario editor's help label (logical control 0x10): a white
//! label fitted to the hovered control's help string in `gU531934`, black text, shown by the form's tool tips after
//! the pointer rests 600 ms on a control with help (`UIForm::UpdateHelpText`) at the popup location
//! (`label_fit::help_popup_location`: 32 pixels below the pointer, kept inside the form), with the tool tip's
//! shadow (`kToolTipShadowOpacity` black, 3 pixels right and down). The editor model owns the delay and fitted rectangle.

use ee_iced::{Element, ProbeWrap, UiRenderer};
use iced_core::{Background, Color, Length, Rectangle};
use iced_widget::{container, Space, Stack};

use super::super::theme;
use super::super::toolkit_text::{Align, ControlFont, FontCache, TextLayout};
use crate::gamecpp::startup::FONT_U531934;

/// `kToolTipShadowOpacity` and `TOOL_TIP_SHADOW_OFFSET`.
const SHADOW_OPACITY: f32 = 0.4;
const SHADOW_OFFSET: f32 = 3.0;

/// The help label as the toolkit form shows it: its rectangle (left, top, right, bottom: the toolkit's, inclusive,
/// at 1024 x 768) and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpPopup {
    pub rect: [i32; 4],
    pub text: String,
}

impl HelpPopup {
    /// The shown label `rect` with `text`; none for an empty text.
    pub fn new(rect: [i32; 4], text: impl Into<String>) -> Option<Self> {
        let text = text.into();
        (!text.is_empty() && rect[2] > rect[0] && rect[3] > rect[1]).then_some(Self { rect, text })
    }

    /// The label and its shadow at the editor's scale (`sx`, `sy`), placed in a full-window layer.
    pub fn view<'a, M: 'a, R: UiRenderer + 'static>(
        &self,
        fonts: &FontCache,
        (sx, sy): (f32, f32),
    ) -> Element<'a, M, R> {
        let [l, t, r, b] = self.rect.map(|v| v as f32);
        // the toolkit's inclusive rectangle covers one pixel more than its difference
        let (w, h) = ((r - l + 1.0) * sx, (b - t + 1.0) * sy);
        let text_layout =
            TextLayout { fonts, window_height: sy * theme::DESIGN.height, designed_height: theme::DESIGN.height };
        let rect = Rectangle { x: 0.0, y: 0.0, width: w, height: h };
        let font = ControlFont::global(FONT_U531934);
        let inner: Element<'a, M, R> =
            match text_layout.label(&self.text, rect, font, 0.0, Align::Left, true, Color::BLACK) {
                Some(placed) => placed.width(Length::Fill).height(Length::Fill).into(),
                None => Space::new().into(),
            };
        let label = container(inner)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style { background: Some(Background::Color(Color::WHITE)), ..Default::default() });
        let shadow = container(Space::new().width(Length::Fill).height(Length::Fill)).style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, SHADOW_OPACITY))),
            ..Default::default()
        });
        Stack::with_children(vec![
            theme::place(
                shadow,
                (l + SHADOW_OFFSET) * sx,
                (t + SHADOW_OFFSET) * sy,
                Length::Fixed(w),
                Length::Fixed(h),
            ),
            theme::place(
                ProbeWrap::new("editor_help_label", self.text.clone(), label),
                l * sx,
                t * sy,
                Length::Fixed(w),
                Length::Fixed(h),
            ),
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

#[cfg(test)]
#[path = "help_tests.rs"]
mod tests;
