//! The scroll bar of an editor list box as the toolkit's (`UIListBox`'s `UIScrollBar`: an up arrow, a slider, a down
//! arrow). The list's window and the bar's thumb are the toolkit's: the list shows its lines from its display line
//! (`GetDisplayLine`, the bar's value) for `GetNumberLinesDisplayed` lines, and the thumb is the bar's slider's.
//! Its input goes to the toolkit's bar: an arrow steps it a line (`IncrementBy(±1)`, as the arrow's press does), the
//! slider drags and pages ([`super::slider::EditorSliderInput`]), the wheel turns the list (`MouseWheelTurned`).

use ee_iced::{Element, ProbeWrap, UiRenderer};
use iced_core::{mouse, ContentFit, Length, Point};
use iced_widget::{button, column, image, mouse_area, Space, Stack};

use super::super::theme;
use super::slider::EditorSliderInput;

/// A list's scroll state as the toolkit holds it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListScroll {
    /// The first line shown (`GetDisplayLine`).
    pub top: usize,
    /// The lines the list shows at once (`GetNumberLinesDisplayed`).
    pub shown: usize,
    /// The bar's slider's thumb (left, top, right, bottom), while the bar is there.
    pub thumb: Option<[i32; 4]>,
    /// The top of the bar's slider (the thumb's track), when read: the thumb is drawn that far down the drawn
    /// track; unread, the track starts under the up arrow.
    pub track_top: Option<i32>,
}

impl ListScroll {
    /// The lines `0..total` the list shows: from its display line, at most `shown` (every line when the toolkit said
    /// nothing).
    pub fn window(&self, total: usize) -> std::ops::Range<usize> {
        let top = self.top.min(total);
        let shown = if self.shown == 0 { total } else { self.shown };
        top..(top + shown).min(total)
    }
}

/// A multi-line edit box's lines and scroll bar as the toolkit holds them (`UIEditBox`): its lines as it wrapped them,
/// its bar's value as the first line shown and its visible line count (`scroll`, the thumb while the bar shows: the
/// lines overflow the box), and the bar's rectangle (left, top, right, bottom, at 1024 x 768).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditScroll {
    pub lines: Vec<String>,
    pub scroll: ListScroll,
    pub bar: [i32; 4],
}

/// What the scroll bar's input asks of the toolkit's bar of list `control`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListScrollCall {
    /// An arrow clicked: a line up (-1) or down (1) (`UIScrollBar::IncrementBy`).
    Step { control: u32, by: i32 },
    /// The slider thumb was dragged to this design point.
    Drag { control: u32, x: i32, y: i32 },
    /// The user released a track click at this design point.
    Release { control: u32, x: i32, y: i32 },
    /// The wheel turned over the list: -1 forward, 1 back (`UIListBox::MouseWheelTurned`).
    Wheel { control: u32, by: i32 },
}

impl ListScrollCall {
    pub(crate) fn control(&self) -> u32 {
        match *self {
            Self::Step { control, .. }
            | Self::Wheel { control, .. }
            | Self::Drag { control, .. }
            | Self::Release { control, .. } => control,
        }
    }
}

/// List window and scrollbar geometry in editor design pixels. Each arrow and thumb uses 20 pixels.
#[derive(Clone, Copy)]
pub(crate) struct ListTrack {
    pub x: i32,
    pub y: i32,
    pub height: i32,
    pub shown: usize,
}

impl ListTrack {
    pub(crate) const CARGO: Self =
        Self { x: 461, y: 636, height: 93, shown: crate::screens::editor_unit::classes::Cargo::SHOWN };
    pub(crate) const CLASSES: Self =
        Self { x: 191, y: 128, height: 475, shown: crate::screens::editor_unit::classes::UnitClasses::SHOWN };

    pub(crate) fn window(self, top: usize, total: usize) -> ListScroll {
        let last = total.saturating_sub(self.shown);
        let top = top.min(last);
        let track = self.y + 20;
        let thumb = (last != 0).then(|| {
            let y = track + (top * (self.height - 60) as usize / last) as i32;
            [self.x, y, self.x + 20, y + 20]
        });
        ListScroll { top, shown: self.shown, thumb, track_top: Some(track) }
    }

    pub(crate) fn scroll(self, top: usize, total: usize, call: &ListScrollCall) -> usize {
        use ListScrollCall::*;
        let view = self.window(top, total);
        let Some([_, thumb, _, _]) = view.thumb else { return 0 };
        let last = total - self.shown;
        let track = self.y + 20;
        let travel = self.height - 60;
        match *call {
            Step { by, .. } | Wheel { by, .. } => view.top.saturating_add_signed(by as isize),
            Drag { y, .. } => (y.clamp(track, track + travel) - track) as usize * last / travel as usize,
            Release { y, .. } if y < thumb => view.top.saturating_sub(self.shown - 1),
            Release { .. } => view.top + self.shown - 1,
        }
        .min(last)
    }
}

#[test]
fn cargo_scroll_exposes_the_last_passenger_and_resets_after_removal() {
    use crate::screens::editor_unit::classes::Cargo;
    let mut cargo = Cargo::default();
    cargo.refill((0..7).map(|id| (id, b"Rider".to_vec())).collect());
    let track = ListTrack::CARGO;
    let control = 0x3f2;
    let call = ListScrollCall::Drag { control, x: 471, y: 710 };
    cargo.top = track.scroll(cargo.top, cargo.ids.len(), &call);
    assert_eq!(track.window(cargo.top, 7).window(7), 2..7);
    cargo.select(6);
    assert_eq!(cargo.selected_id(), Some(6));
    cargo.refill((0..5).map(|id| (id, b"Rider".to_vec())).collect());
    assert_eq!((cargo.top, cargo.selected_id()), (0, Some(4)));
    assert_eq!(track.window(cargo.top, 5).thumb, None);
}

#[test]
fn class_scroll_reaches_first_and_last_rows() {
    let track = ListTrack::CLASSES;
    let control = 0x3f1;
    assert_eq!(track.window(0, 39).thumb, None);
    assert_eq!(track.scroll(0, 80, &ListScrollCall::Drag { control, x: 200, y: 700 }), 41);
    assert_eq!(track.scroll(41, 80, &ListScrollCall::Release { control, x: 200, y: 148 }), 3);
}

/// The images of the bar's parts.
pub struct BarArt<'a> {
    pub up: &'a iced_core::image::Handle,
    pub thumb: &'a iced_core::image::Handle,
    pub down: &'a iced_core::image::Handle,
}

/// The bar of list `control`, `w` x `h` logical pixels whose top is at design row `top_design` (the arrows 20 high,
/// the slider between them), at the editor's scale; each input is `to_message(call)`. With the list's state read
/// (`scroll`), the bar is the toolkit's: hidden while the toolkit hides it (no thumb: the lines fit), else its thumb
/// where the toolkit's is; unread, the bar stands with its thumb at the top.
pub fn view_bar<'a, M: Clone + 'a, R: UiRenderer + 'static>(
    art: BarArt<'_>,
    control: u32,
    scroll: Option<&ListScroll>,
    (w, h): (f32, f32),
    top_design: f32,
    (sx, sy): (f32, f32),
    to_message: impl Fn(ListScrollCall) -> M + Clone + 'a,
) -> Element<'a, M, R> {
    let arrow = |handle: &iced_core::image::Handle, by: i32| -> Element<'a, M, R> {
        let picture = image::Image::new(handle.clone())
            .width(Length::Fixed(w))
            .height(Length::Fixed(20.0 * sy))
            .content_fit(ContentFit::Fill);
        let arrow = button(picture)
            .padding(0)
            .style(|_, _| button::Style { background: None, ..button::Style::default() })
            .on_press(to_message(ListScrollCall::Step { control, by }));
        let key = if by < 0 { "list_scroll_up" } else { "list_scroll_down" };
        ProbeWrap::new(key, control.to_string(), arrow).into()
    };
    let track_h = (h - 40.0 * sy).max(0.0);
    let mut track: Vec<Element<'a, M, R>> = vec![Space::new().width(Length::Fill).height(Length::Fill).into()];
    let thumb = match scroll {
        // the toolkit hides the bar while the lines fit
        Some(ListScroll { thumb: None, .. }) => {
            return Space::new().width(Length::Fixed(w)).height(Length::Fixed(h)).into()
        }
        Some(s) => s.thumb,
        None => {
            track.push(
                image::Image::new(art.thumb.clone())
                    .width(Length::Fixed(w))
                    .height(Length::Fixed(20.0 * sy))
                    .content_fit(ContentFit::Fill)
                    .into(),
            );
            None
        }
    };
    let scroll = scroll.copied().unwrap_or_default();
    if let Some([l, t, r, b]) = thumb {
        let slider_top = scroll.track_top.map_or(top_design + 20.0, |t| t as f32);
        let thumb_h = ((b - t + 1) as f32 * sy).max(1.0);
        track.push(theme::place(
            image::Image::new(art.thumb.clone()).width(Length::Fill).height(Length::Fill).content_fit(ContentFit::Fill),
            0.0,
            (t as f32 - slider_top) * sy,
            Length::Fixed(((r - l + 1) as f32 * sx).min(w)),
            Length::Fixed(thumb_h),
        ));
        let (drag, release) = (to_message.clone(), to_message.clone());
        let input = EditorSliderInput::new(
            "list_scroll_slider",
            scroll.top.to_string(),
            (t as f32, b as f32),
            (sx, sy),
            move |p: Point| drag(ListScrollCall::Drag { control, x: p.x as i32, y: p.y as i32 }),
            move |p: Point| release(ListScrollCall::Release { control, x: p.x as i32, y: p.y as i32 }),
        )
        .vertical();
        track.push(input.into());
    }
    let track = Stack::with_children(track).width(Length::Fixed(w)).height(Length::Fixed(track_h));
    column![arrow(art.up, -1), track, arrow(art.down, 1)].width(Length::Fixed(w)).height(Length::Fixed(h)).into()
}

/// `list` under the wheel: each notch turns the toolkit's list a line (forward up).
pub fn with_wheel<'a, M: Clone + 'a, R: UiRenderer + 'static>(
    list: Element<'a, M, R>,
    control: u32,
    to_message: impl Fn(ListScrollCall) -> M + 'a,
) -> Element<'a, M, R> {
    mouse_area(list)
        .on_scroll(move |delta| {
            let y = match delta {
                mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
            };
            to_message(ListScrollCall::Wheel { control, by: if y > 0.0 { -1 } else { 1 } })
        })
        .into()
}

#[cfg(test)]
#[path = "scroll_tests.rs"]
mod tests;
