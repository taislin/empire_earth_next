//! An editor list's scroll bar: the window, the arrows, the slider and the wheel reach the toolkit's bar.

use super::*;
use iced_core::{Event, Settings, Size, Theme};
use iced_test::simulator::Simulator;
use iced_widget::container;

type Cpu = iced_tiny_skia::Renderer;

fn art_images() -> (iced_core::image::Handle, iced_core::image::Handle, iced_core::image::Handle) {
    let px = |c: u8| iced_core::image::Handle::from_rgba(1, 1, vec![c, c, c, 255]);
    (px(200), px(150), px(100))
}

/// A bar 20 x 120 at (300, 100) for list 7: its thumb at rows 130..149.
fn view<'a>(
    images: &'a (iced_core::image::Handle, iced_core::image::Handle, iced_core::image::Handle),
) -> Element<'a, ListScrollCall, Cpu> {
    let scroll = ListScroll { top: 3, shown: 5, thumb: Some([300, 130, 319, 149]), track_top: None };
    let art = BarArt { up: &images.0, thumb: &images.1, down: &images.2 };
    let bar = view_bar(art, 7, Some(&scroll), (20.0, 120.0), 100.0, (1.0, 1.0), |c| c);
    let bar = with_wheel(bar, 7, |c| c);
    container(bar).padding(iced_core::Padding { top: 100.0, left: 300.0, ..Default::default() }).into()
}

#[test]
fn the_window_is_the_toolkits() {
    let s = ListScroll { top: 3, shown: 5, thumb: None, track_top: None };
    assert_eq!(s.window(20), 3..8);
    assert_eq!(s.window(6), 3..6);
    assert_eq!(s.window(2), 2..2);
    assert_eq!(ListScroll::default().window(4), 0..4, "nothing read: every line");
}

#[test]
fn arrows_the_slider_and_the_wheel_reach_the_bar() {
    let images = art_images();
    let mut ui: Simulator<'_, ListScrollCall, Theme, Cpu> =
        Simulator::with_size(Settings::default(), Size::new(1024.0, 768.0), view(&images));
    for at in [Point::new(310.0, 105.0), Point::new(310.0, 215.0)] {
        ui.point_at(at);
        ui.simulate(ee_iced::events::click_at(at));
    }
    // the thumb dragged 20 rows down, from 5 rows into it
    ui.point_at(Point::new(310.0, 135.0));
    ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))]);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: Point::new(311.0, 155.0) })]);
    ui.simulate([Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))]);
    ui.point_at(Point::new(310.0, 180.0));
    ui.simulate([Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 } })]);
    ui.simulate([Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 } })]);
    let msgs: Vec<ListScrollCall> = ui.into_messages().collect();
    assert_eq!(
        msgs,
        vec![
            ListScrollCall::Step { control: 7, by: -1 },
            ListScrollCall::Step { control: 7, by: 1 },
            ListScrollCall::Drag { control: 7, x: 311, y: 150 },
            ListScrollCall::Wheel { control: 7, by: -1 },
            ListScrollCall::Wheel { control: 7, by: 1 },
        ]
    );
}

#[test]
fn golden_snapshot_of_a_list_bar() {
    let images = art_images();
    let mut ui: Simulator<'_, ListScrollCall, Theme, Cpu> =
        Simulator::with_size(Settings::default(), Size::new(1024.0, 768.0), view(&images));
    crate::iced_ui::golden::check(&mut ui, "editor_widgets_list_scroll_bar");
}
