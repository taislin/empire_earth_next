//! The overlay's frame on iced's CPU renderer over a back buffer that keeps its pixels between frames, as the game's
//! does: a screen change shows only the new screen when it is drawn over [`Backdrop::Clear`].

use super::*;
use iced_core::{Length, Rectangle};
use iced_widget::container;

type Cpu = iced_tiny_skia::Renderer;

const W: u32 = 64;
const H: u32 = 48;

/// The game's back buffer: kept between frames; each present composites the frame's drawing over it (or over the
/// clear colour), as `Renderer::present` does with a load or a clear pass.
struct BackBuffer(tiny_skia::Pixmap);

impl BackBuffer {
    fn new() -> Self {
        BackBuffer(tiny_skia::Pixmap::new(W, H).expect("pixmap"))
    }

    fn present(&mut self, renderer: &mut Cpu, backdrop: Backdrop) {
        let mut drawn = tiny_skia::Pixmap::new(W, H).expect("pixmap");
        let mut mask = tiny_skia::Mask::new(W, H).expect("mask");
        let viewport = iced_graphics::Viewport::with_physical_size(Size::new(W, H), 1.0);
        let all = Rectangle::with_size(Size::new(W as f32, H as f32));
        renderer.draw(&mut drawn.as_mut(), &mut mask, &viewport, &[all], Color::TRANSPARENT);
        if let Some(c) = backdrop.clear_color() {
            self.0.fill(tiny_skia::Color::from_rgba(c.b, c.g, c.r, c.a).expect("colour"));
        }
        self.0.draw_pixmap(
            0,
            0,
            drawn.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            tiny_skia::Transform::identity(),
            None,
        );
    }

    fn rgb(&self, x: u32, y: u32) -> (u8, u8, u8) {
        // iced_tiny_skia draws BGRA
        let p = self.0.pixel(x, y).expect("in the buffer").demultiply();
        (p.blue(), p.green(), p.red())
    }
}

/// A menu that paints the whole frame red.
fn full_red(_: Size) -> Element<'static, (), Cpu> {
    container(iced_widget::Space::new())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style { background: Some(Color::from_rgb8(255, 0, 0).into()), ..Default::default() })
        .into()
}

/// A screen that paints only a 16 x 16 green square in its top-left corner (the rest transparent, as a screen whose
/// background is not uploaded yet).
fn green_corner(_: Size) -> Element<'static, (), Cpu> {
    container(
        container(iced_widget::Space::new())
            .width(16)
            .height(16)
            .style(|_| container::Style { background: Some(Color::from_rgb8(0, 255, 0).into()), ..Default::default() }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

type View<M> = fn(Size) -> Element<'static, M, Cpu>;

/// One frame of `layers` (bottom first, with their keys), presented layer by layer as the overlay does.
fn frame_layers<M>(
    buffer: &mut BackBuffer,
    session: &mut Session,
    backdrop: Backdrop,
    layers: &[(u32, View<M>)],
) -> Vec<M> {
    let size = Size::new(W as f32, H as f32);
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let layers = layers.iter().map(|&(key, view)| Layer { key, element: view(size) }).collect();
    let mut clipboard = iced_core::clipboard::Null;
    session.run(&mut renderer, size, Point::new(1.0, 1.0), layers, &mut clipboard, |renderer, index| {
        buffer.present(renderer, if index == 0 { backdrop } else { Backdrop::Keep })
    })
}

fn frame(buffer: &mut BackBuffer, session: &mut Session, backdrop: Backdrop, view: View<()>) {
    frame_layers(buffer, session, backdrop, &[(1, view)]);
}

#[test]
fn a_screen_change_over_a_clear_backdrop_shows_only_the_new_screen() {
    let mut buffer = BackBuffer::new();
    let mut session = Session::default();
    frame(&mut buffer, &mut session, Backdrop::Clear(Color::BLACK), full_red);
    assert_eq!(buffer.rgb(40, 40), (255, 0, 0));

    session.reset();
    frame(&mut buffer, &mut session, Backdrop::Clear(Color::BLACK), green_corner);
    assert_eq!(buffer.rgb(5, 5), (0, 255, 0), "the new screen draws");
    assert_eq!(buffer.rgb(40, 40), (0, 0, 0), "nothing of the old screen is left");
}

#[test]
fn a_kept_backdrop_shows_what_was_there() {
    // what the game had before: an in-game screen keeps the world under it (and a menu used to keep the last menu)
    let mut buffer = BackBuffer::new();
    let mut session = Session::default();
    frame(&mut buffer, &mut session, Backdrop::Keep, full_red);
    session.reset();
    frame(&mut buffer, &mut session, Backdrop::Keep, green_corner);
    assert_eq!(buffer.rgb(5, 5), (0, 255, 0));
    assert_eq!(buffer.rgb(40, 40), (255, 0, 0));
}

#[test]
fn a_stack_draws_every_layer_the_top_one_last() {
    // the HUD (red, the whole frame) with a dialog (the green corner) over it: both show, the dialog on top
    let mut buffer = BackBuffer::new();
    let mut session = Session::default();
    frame_layers(&mut buffer, &mut session, Backdrop::Clear(Color::BLACK), &[(11, full_red), (28, green_corner)]);
    assert_eq!(buffer.rgb(5, 5), (0, 255, 0), "the dialog over the HUD");
    assert_eq!(buffer.rgb(40, 40), (255, 0, 0), "the HUD around the dialog");
}

#[derive(Clone, Debug, PartialEq)]
enum Hit {
    Bottom,
    Top,
}

fn bottom_button(_: Size) -> Element<'static, Hit, Cpu> {
    iced_widget::button(iced_widget::Space::new()).width(Length::Fill).height(Length::Fill).on_press(Hit::Bottom).into()
}

fn top_button(_: Size) -> Element<'static, Hit, Cpu> {
    container(iced_widget::button(iced_widget::Space::new()).width(16).height(16).on_press(Hit::Top))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[test]
fn only_the_top_layer_gets_the_input() {
    let mut buffer = BackBuffer::new();
    let mut session = Session::default();
    let stack: [(u32, View<Hit>); 2] = [(11, bottom_button), (28, top_button)];
    frame_layers(&mut buffer, &mut session, Backdrop::Keep, &stack);
    let click = |at: Point| {
        [
            Event::Mouse(mouse::Event::CursorMoved { position: at }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]
    };
    session.push_at(click(Point::new(40.0, 40.0)), Point::new(40.0, 40.0));
    let missed = frame_layers(&mut buffer, &mut session, Backdrop::Keep, &stack);
    assert!(missed.is_empty(), "a click outside the top layer's button does not reach the layer under it");
    session.push_at(click(Point::new(5.0, 5.0)), Point::new(5.0, 5.0));
    assert_eq!(frame_layers(&mut buffer, &mut session, Backdrop::Keep, &stack), vec![Hit::Top]);
}

#[test]
fn backdrops_give_the_render_pass_its_clear() {
    assert_eq!(Backdrop::Keep.clear_color(), None);
    assert_eq!(Backdrop::Clear(Color::BLACK).clear_color(), Some(Color::BLACK));
}

#[test]
fn preloads_wait_for_the_next_frame_and_a_reset_drops_them() {
    let mut overlay = Overlay::<()>::new(iced_core::Font::DEFAULT, 16.0);
    let picture = crate::Rgba { width: 2, height: 2, pixels: vec![255; 16] }.handle();
    overlay.preload(11, [picture.clone()]);
    overlay.preload(28, [picture.clone(), picture]);
    assert_eq!(overlay.pending_preloads().len(), 3);
    overlay.reset_layer(28);
    assert_eq!(overlay.pending_preloads().iter().map(|(k, _)| *k).collect::<Vec<_>>(), vec![11]);
    overlay.reset();
    assert!(overlay.pending_preloads().is_empty());
}

#[test]
fn a_session_reset_forgets_queued_events_and_probes() {
    let mut session = Session::default();
    session.push(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)));
    session.reset();
    let mut buffer = BackBuffer::new();
    let messages = frame_layers(&mut buffer, &mut session, Backdrop::Keep, &[(1, green_corner)]);
    assert!(messages.is_empty());
    assert!(session.probed().is_empty());
}

#[test]
fn an_empty_stack_draws_nothing() {
    let mut buffer = BackBuffer::new();
    let mut session = Session::default();
    frame(&mut buffer, &mut session, Backdrop::Keep, full_red);
    let none: [(u32, View<()>); 0] = [];
    frame_layers(&mut buffer, &mut session, Backdrop::Clear(Color::BLACK), &none);
    assert_eq!(buffer.rgb(40, 40), (255, 0, 0), "no layer, no present: the frame is the game's");
}

#[derive(Clone, Debug, PartialEq)]
enum Typed {
    Input(String),
    Submit,
}

fn name_input(_: Size) -> Element<'static, Typed, Cpu> {
    container(iced_widget::text_input("", "").on_input(Typed::Input).on_submit(Typed::Submit).width(40))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[test]
fn a_text_input_takes_the_focus_the_platforms_text_and_enter_and_escape_lets_go() {
    use crate::events::{self, KeyInput, TextInput, PLAT_EVENT_KEY_DOWN, PLAT_EVENT_TEXT};
    let mut buffer = BackBuffer::new();
    let mut session = Session::default();
    let stack: [(u32, View<Typed>); 1] = [(18, name_input)];
    frame_layers(&mut buffer, &mut session, Backdrop::Keep, &stack);
    assert!(!session.text_focused(), "nothing focused before a click");

    let at = Point::new(5.0, 5.0);
    session.push_at(events::click_at(at), at);
    frame_layers(&mut buffer, &mut session, Backdrop::Keep, &stack);
    assert!(session.text_focused(), "a click on the input focuses it");

    // what the game's pump hands over: the platform text event, then the Enter key
    let mut text = [0u8; 64];
    text[..2].copy_from_slice(b"Ab");
    session.push(
        events::text_event(TextInput { event_type: PLAT_EVENT_TEXT, bytes: &text, cursor: 0, length: 0 }).unwrap(),
    );
    let key = |vk| {
        events::key_event(KeyInput { event_type: PLAT_EVENT_KEY_DOWN, virtual_key: vk, modifiers: 0, repeat: false })
            .unwrap()
    };
    session.push(key(0x0D));
    assert_eq!(
        frame_layers(&mut buffer, &mut session, Backdrop::Keep, &stack),
        vec![Typed::Input("Ab".into()), Typed::Submit]
    );

    session.push(key(0x1B));
    frame_layers(&mut buffer, &mut session, Backdrop::Keep, &stack);
    assert!(!session.text_focused(), "Escape lets the input go");
}

#[test]
fn synthetic_click_does_not_leave_the_hover_at_the_widget() {
    fn target(_: Size) -> Element<'static, Point, Cpu> {
        iced_widget::mouse_area(iced_widget::Space::new().width(Length::Fill).height(Length::Fill))
            .on_move(|point| point)
            .into()
    }

    let mut buffer = BackBuffer::new();
    let mut session = Session::default();
    let stack: [(u32, View<Point>); 1] = [(9, target)];
    let mut draw = |session: &mut Session| frame_layers(&mut buffer, session, Backdrop::Keep, &stack);
    let pointer = Point::new(1.0, 1.0);
    let tab = Point::new(37.0, 30.0);
    assert_eq!(draw(&mut session), [pointer]);
    session.push_at(crate::events::click_at(tab), tab);
    assert_eq!(draw(&mut session), [tab]);
    assert_eq!(draw(&mut session), [pointer]);
    assert!(draw(&mut session).is_empty(), "an unchanged pointer should stay at rest");
}

fn has_preedit(buffer: &BackBuffer) -> bool {
    // The gold underline distinguishes a pending composition from committed text and the blinking caret.
    (0..H).any(|y| (0..W).any(|x| buffer.rgb(x, y) == (255, 219, 113)))
}

#[test]
fn composition_draws_until_cancel_or_commit_without_publishing_partial_input() {
    use iced_core::input_method::Event::{Commit, Preedit};
    let mut buffer = BackBuffer::new();
    let mut session = Session::default();
    let stack: [(u32, View<Typed>); 1] = [(18, name_input)];
    let run = |session: &mut Session, buffer: &mut BackBuffer| {
        frame_layers(buffer, session, Backdrop::Clear(Color::BLACK), &stack)
    };
    let at = Point::new(5.0, 5.0);
    session.push_at(crate::events::click_at(at), at);
    assert!(run(&mut session, &mut buffer).is_empty());
    assert!(!has_preedit(&buffer));
    session.push(Event::InputMethod(Preedit("éA".into(), Some(2..3))));
    for _ in 0..2 {
        assert!(run(&mut session, &mut buffer).is_empty());
        assert!(has_preedit(&buffer));
    }
    session.push(Event::InputMethod(Preedit(String::new(), None)));
    assert!(run(&mut session, &mut buffer).is_empty());
    assert!(!has_preedit(&buffer));
    session.push(Event::InputMethod(Preedit("é".into(), Some(2..2))));
    assert!(run(&mut session, &mut buffer).is_empty());
    assert!(has_preedit(&buffer));
    session.push(Event::InputMethod(Commit("é".into())));
    assert_eq!(run(&mut session, &mut buffer), vec![Typed::Input("é".into())]);
    assert!(!has_preedit(&buffer));
}

#[test]
fn password_fields_never_draw_pending_composition_in_plain_text() {
    let mut buffer = BackBuffer::new();
    let mut session = Session::default();
    let stack: [(u32, View<Typed>); 1] =
        [(18, |_| iced_widget::text_input("", "").on_input(Typed::Input).secure(true).into())];
    let at = Point::new(5.0, 5.0);
    session.push_at(crate::events::click_at(at), at);
    session.push(Event::InputMethod(iced_core::input_method::Event::Preedit("secret".into(), None)));
    assert!(frame_layers(&mut buffer, &mut session, Backdrop::Clear(Color::BLACK), &stack).is_empty());
    assert!(session.text_focused());
    assert!(!has_preedit(&buffer));
}
