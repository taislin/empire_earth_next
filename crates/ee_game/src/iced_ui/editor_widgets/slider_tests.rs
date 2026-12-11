//! The editor slider's input layer: a drag from the thumb, a page from the track, the scale.

use super::*;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;
use iced_widget::container;

type Cpu = iced_tiny_skia::Renderer;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Drag(Point),
    Release(Point),
}

/// A slider at (570, 130), 116 x 20, its thumb at 600..619, on a window `scale` times 1024 x 768.
fn view<'a>(scale: f32) -> Element<'a, Msg, Theme, Cpu> {
    let input = EditorSliderInput::new("slider", "30", (600.0, 619.0), (scale, scale), Msg::Drag, Msg::Release);
    let placed =
        container(Element::from(input)).width(Length::Fixed(116.0 * scale)).height(Length::Fixed(20.0 * scale));
    container(placed)
        .padding(iced_core::Padding { top: 130.0 * scale, left: 570.0 * scale, ..Default::default() })
        .into()
}

fn sim<'a>(scale: f32) -> Simulator<'a, Msg, Theme, Cpu> {
    Simulator::with_size(Settings::default(), Size::new(1024.0 * scale, 768.0 * scale), view(scale))
}

fn press(ui: &mut Simulator<'_, Msg, Theme, Cpu>, at: Point) {
    ui.point_at(at);
    ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))]);
}

fn release(ui: &mut Simulator<'_, Msg, Theme, Cpu>) {
    ui.simulate([Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))]);
}

fn move_to(ui: &mut Simulator<'_, Msg, Theme, Cpu>, at: Point) {
    ui.point_at(at);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: at })]);
}

#[test]
fn a_drag_from_the_thumb_keeps_the_press_offset() {
    let mut ui = sim(1.0);
    // pressed 5 pixels into the thumb, moved to 650: the thumb's leading edge at 645
    press(&mut ui, Point::new(605.5, 140.0));
    move_to(&mut ui, Point::new(650.2, 141.0));
    move_to(&mut ui, Point::new(900.0, 300.0));
    release(&mut ui);
    let msgs: Vec<Msg> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Msg::Drag(Point::new(645.0, 141.0)), Msg::Drag(Point::new(895.0, 300.0))]);
}

#[test]
fn a_release_on_the_track_pages_and_a_drag_release_does_not() {
    let mut ui = sim(1.0);
    press(&mut ui, Point::new(660.0, 140.0));
    release(&mut ui);
    // a press outside the control, released over it: not its click
    press(&mut ui, Point::new(500.0, 140.0));
    move_to(&mut ui, Point::new(580.0, 140.0));
    release(&mut ui);
    // a press on the track released outside it: nothing
    press(&mut ui, Point::new(575.0, 140.0));
    move_to(&mut ui, Point::new(575.0, 200.0));
    release(&mut ui);
    let msgs: Vec<Msg> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Msg::Release(Point::new(660.0, 140.0))]);
}

#[test]
fn points_are_the_toolkits_design_pixels() {
    let mut ui = sim(1.5);
    // 1.5 x: the thumb's left edge at 900 logical pixels
    press(&mut ui, Point::new(902.0, 210.0));
    move_to(&mut ui, Point::new(1000.0, 210.0));
    release(&mut ui);
    press(&mut ui, Point::new(1010.0, 210.0));
    release(&mut ui);
    let msgs: Vec<Msg> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Msg::Drag(Point::new(665.0, 140.0)), Msg::Release(Point::new(673.0, 140.0))]);
}

#[test]
fn a_vertical_slider_drags_along_y() {
    let input = EditorSliderInput::new("slider", "8", (650.0, 669.0), (1.0, 1.0), Msg::Drag, Msg::Release).vertical();
    let placed = container(Element::from(input)).width(Length::Fixed(20.0)).height(Length::Fixed(80.0));
    let view: Element<'_, Msg, Theme, Cpu> =
        container(placed).padding(iced_core::Padding { top: 640.0, left: 297.0, ..Default::default() }).into();
    let mut ui: Simulator<'_, Msg, Theme, Cpu> =
        Simulator::with_size(Settings::default(), Size::new(1024.0, 768.0), view);
    press(&mut ui, Point::new(305.0, 652.0));
    move_to(&mut ui, Point::new(306.0, 690.0));
    release(&mut ui);
    press(&mut ui, Point::new(305.0, 645.0));
    release(&mut ui);
    let msgs: Vec<Msg> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Msg::Drag(Point::new(306.0, 688.0)), Msg::Release(Point::new(305.0, 645.0))]);
}
