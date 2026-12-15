//! Level 1-3 unit tests for [`SkinnedPanel`], [`SkinnedToggle`], [`FlatButton`], [`SkinnedSlider`], and
//! [`SkinnedCombo`] on iced's CPU renderer (`iced_tiny_skia`).

use super::*;
use crate::probe;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Press,
    Hover(bool),
    Slide(i32),
    Select(usize),
}

fn solid(w: u32, h: u32, rgba: [u8; 4]) -> Rgba {
    Rgba { width: w, height: h, pixels: (0..w * h).flat_map(|_| rgba).collect() }
}

fn synthetic_panel_texture() -> Rgba {
    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64u32 {
        for x in 0..64u32 {
            let color = if x >= 57 {
                [170, 195, 200, 255]
            } else if (49..56).contains(&x) && y < 7 {
                [210, 230, 235, 255]
            } else if x < 28 && y < 38 {
                [200, 200, 180, 255]
            } else {
                [0, 0, 0, 0]
            };
            pixels.extend_from_slice(&color);
        }
    }
    Rgba { width: 64, height: 64, pixels }
}

fn toggle_skin() -> ToggleSkin {
    ToggleSkin {
        checked: solid(20, 20, [40, 220, 60, 255]).handle(),
        checked_pressed: solid(20, 20, [20, 150, 40, 255]).handle(),
        unchecked: solid(20, 20, [140, 140, 140, 255]).handle(),
        unchecked_pressed: solid(20, 20, [90, 90, 90, 255]).handle(),
        font: Font::with_name("Fira Sans"),
        text_size: 14.0,
        text_color: Color::WHITE,
        focus_color: Color::from_rgb8(236, 201, 8),
        icon_size: 18.0,
        gap: 6.0,
    }
}

fn flat_button_skin() -> FlatButtonSkin {
    FlatButtonSkin {
        background: Color::from_rgba(0.0, 0.0, 0.0, 0.75),
        pressed_background: Color::from_rgba(0.15, 0.15, 0.15, 0.85),
        border_color: Color::from_rgb8(170, 185, 190),
        font: Font::with_name("Fira Sans"),
        text_size: 14.0,
        text_color: Color::WHITE,
        focus_color: Color::from_rgb8(236, 201, 8),
    }
}

fn slider_skin() -> SliderSkin {
    SliderSkin {
        thumb: solid(20, 20, [200, 210, 220, 255]).handle(),
        track_background: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
        border_color: Color::from_rgb8(170, 185, 190),
    }
}

fn combo_skin() -> ComboSkin {
    ComboSkin {
        arrow: solid(20, 20, [180, 190, 195, 255]).handle(),
        arrow_pressed: solid(20, 20, [120, 130, 135, 255]).handle(),
        background: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
        menu_background: Color::from_rgba(0.05, 0.05, 0.05, 0.92),
        hover_background: Color::from_rgba(0.25, 0.30, 0.35, 0.9),
        border_color: Color::from_rgb8(170, 185, 190),
        font: Font::with_name("Fira Sans"),
        text_size: 14.0,
        text_color: Color::WHITE,
        focus_color: Color::from_rgb8(236, 201, 8),
    }
}

fn press() -> Event {
    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
}

fn release() -> Event {
    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
}

fn moved(position: Point) -> Event {
    Event::Mouse(mouse::Event::CursorMoved { position })
}

fn check(ui: &mut Simulator<'_, Msg, Theme, Cpu>, name: &str) -> String {
    crate::golden::check(ui, name)
}

#[test]
fn panel_renders_plain_and_ornate() {
    let skin = PanelSkin::cut(&synthetic_panel_texture());
    let size = Size::new(240.0, 140.0);
    let mut plain_ui: Simulator<'_, Msg, Theme, Cpu> =
        Simulator::with_size(Settings::default(), size, SkinnedPanel::new(skin.clone(), 0.6, false, 1.0, 1.0));
    let plain = check(&mut plain_ui, "skinned_panel_plain");

    let mut ornate_ui: Simulator<'_, Msg, Theme, Cpu> =
        Simulator::with_size(Settings::default(), size, SkinnedPanel::new(skin, 0.6, true, 1.0, 1.0));
    let ornate = check(&mut ornate_ui, "skinned_panel_ornate");
    assert_ne!(plain, ornate);
}

#[test]
fn toggle_clicks_hovers_and_probes() {
    let size = Size::new(180.0, 24.0);
    let make = |checked| {
        SkinnedToggle::new(toggle_skin(), "shadows", "Shadows", checked).on_press(Msg::Press).on_hover(Msg::Hover)
    };
    let mut ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, make(false));
    ui.click("Shadows").expect("toggle found by label");
    let msgs: Vec<Msg> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Msg::Hover(true), Msg::Press]);

    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let found = probe::probe(make(true).into(), size, &mut renderer);
    assert_eq!(
        found,
        vec![probe::Probed { key: "shadows", label: "Shadows".into(), bounds: Rectangle::with_size(size) }]
    );

    let mut off_ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, make(false));
    let off_hash = check(&mut off_ui, "skinned_toggle_off");
    let mut on_ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, make(true));
    let on_hash = check(&mut on_ui, "skinned_toggle_on");
    assert_ne!(off_hash, on_hash);
}

#[test]
fn flat_button_clicks_hovers_and_probes() {
    let size = Size::new(200.0, 30.0);
    let make = || FlatButton::new(flat_button_skin(), "ok", "OK").on_press(Msg::Press).on_hover(Msg::Hover);
    let mut ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, make());
    ui.click("OK").expect("flat button found by label");
    let msgs: Vec<Msg> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Msg::Hover(true), Msg::Press]);

    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let found = probe::probe(make().into(), size, &mut renderer);
    assert_eq!(found, vec![probe::Probed { key: "ok", label: "OK".into(), bounds: Rectangle::with_size(size) }]);

    let mut ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, make());
    let plain = check(&mut ui, "flat_button_plain");
    let mid = Point::new(100.0, 15.0);
    ui.point_at(mid);
    ui.simulate([moved(mid), press()]);
    let pressed = check(&mut ui, "flat_button_pressed");
    assert_ne!(plain, pressed);

    // Keyboard focus ring and Enter/Space activation
    let key_press = |named: keyboard::key::Named| {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(named),
            modified_key: keyboard::Key::Named(named),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        })
    };
    let mut unfocused: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, make());
    unfocused.simulate([key_press(keyboard::key::Named::Enter)]);
    assert_eq!(unfocused.into_messages().collect::<Vec<_>>(), vec![]);

    let mut focused: Simulator<'_, Msg, Theme, Cpu> =
        Simulator::with_size(Settings::default(), size, make().focused(true));
    let focused_hash = check(&mut focused, "flat_button_focused");
    assert_ne!(plain, focused_hash);
    assert_ne!(pressed, focused_hash);
    focused.simulate([key_press(keyboard::key::Named::Enter), key_press(keyboard::key::Named::Space)]);
    assert_eq!(focused.into_messages().collect::<Vec<_>>(), vec![Msg::Press, Msg::Press]);
}

#[test]
fn slider_drags_probes_and_renders() {
    let size = Size::new(220.0, 20.0);
    let make = |val| SkinnedSlider::new(slider_skin(), "music_vol", 0..=100, val, Msg::Slide).on_hover(Msg::Hover);
    let mut ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, make(50));
    let right = Point::new(210.0, 10.0);
    ui.point_at(right);
    ui.simulate([moved(right), press(), release()]);
    let msgs: Vec<Msg> = ui.into_messages().collect();
    assert!(msgs.contains(&Msg::Hover(true)));
    assert!(msgs.contains(&Msg::Slide(100)), "expected slide to 100: {msgs:?}");

    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let found = probe::probe(make(50).into(), size, &mut renderer);
    assert_eq!(found, vec![probe::Probed { key: "music_vol", label: "50".into(), bounds: Rectangle::with_size(size) }]);

    let mut ui_low: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, make(10));
    let low = check(&mut ui_low, "skinned_slider_low");
    let mut ui_high: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, make(90));
    let high = check(&mut ui_high, "skinned_slider_high");
    assert_ne!(low, high);
}

#[test]
fn combo_opens_selects_probes_and_renders() {
    let size = Size::new(220.0, 22.0);
    let opts = || vec!["Display: Full Screen".into(), "Display: Windowed".into()];
    let make = |sel| SkinnedCombo::new(combo_skin(), "window_mode", opts(), sel, Msg::Select).on_hover(Msg::Hover);
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let found = probe::probe(make(0).into(), size, &mut renderer);
    assert_eq!(
        found,
        vec![probe::Probed {
            key: "window_mode",
            label: "Display: Full Screen".into(),
            bounds: Rectangle::with_size(size)
        }]
    );

    let mut ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), Size::new(220.0, 100.0), {
        iced_widget::container(make(0)).width(Length::Fixed(220.0)).height(Length::Fixed(22.0))
    });
    let closed = check(&mut ui, "skinned_combo_closed");
    let bar = Point::new(100.0, 11.0);
    ui.point_at(bar);
    ui.simulate([moved(bar), press(), release()]);
    let open = check(&mut ui, "skinned_combo_open");
    assert_ne!(closed, open);
    // Click second item (y = 22 + 22 + 11 = 55)
    let item1 = Point::new(100.0, 55.0);
    ui.point_at(item1);
    ui.simulate([moved(item1), press(), release()]);
    let msgs: Vec<Msg> = ui.into_messages().collect();
    assert!(msgs.contains(&Msg::Select(1)), "expected Select(1): {msgs:?}");
}

#[test]
fn panel_clip_to_matches_toolkit_edge_cropping() {
    // Build a 64x64 texture where each edge column x=57..64 has a distinct R value (30..=210 step 30).
    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for _y in 0..64u32 {
        for x in 0..64u32 {
            let color = if x >= 57 { [((x - 56) * 30) as u8, 128, 64, 255] } else { [0, 0, 0, 0] };
            pixels.extend_from_slice(&color);
        }
    }
    let skin = PanelSkin::cut(&Rgba { width: 64, height: 64, pixels });
    let (w, h) = (100u32, 80u32);
    let size = Size::new(w as f32, h as f32);
    // Clip 2px off left, top, and right (matching diplomacy's 2px form-clip overhang), 0px off bottom.
    let clip = Rectangle { x: 2.0, y: 2.0, width: 96.0, height: 78.0 };
    let mut renderer = Cpu::new(Font::DEFAULT, Pixels(16.0));
    let element: Element<'_, Msg, Theme, Cpu> = SkinnedPanel::new(skin, 0.0, false, 1.0, 1.0).clip_to(clip).into();
    let cache = iced_runtime::user_interface::Cache::default();
    let mut ui = iced_runtime::UserInterface::build(element, size, cache, &mut renderer);
    let style = renderer::Style { text_color: Color::WHITE };
    ui.draw(&mut renderer, &Theme::Dark, &style, mouse::Cursor::Unavailable);
    let mut pixmap = tiny_skia::Pixmap::new(w, h).expect("pixmap");
    let mut mask = tiny_skia::Mask::new(w, h).expect("mask");
    let viewport = iced_graphics::Viewport::with_physical_size(Size::new(w, h), 1.0);
    renderer.draw(&mut pixmap.as_mut(), &mut mask, &viewport, &[Rectangle::with_size(size)], Color::TRANSPARENT);
    let px = |x: u32, y: u32| -> [u8; 4] {
        // `iced_tiny_skia` writes BGRA into `tiny_skia::Pixmap`.
        let p = pixmap.pixel(x, y).expect("in pixmap");
        [p.blue(), p.green(), p.red(), p.alpha()]
    };

    // Cropped outer pixels on left (x=0,1), top (y=0,1), right (x=98,99) must remain background (alpha=0 or dark).
    for x in [0u32, 1, 98, 99] {
        assert_ne!(px(x, 40)[1], 128, "cropped column x={x} should not draw edge");
    }
    for y in [0u32, 1] {
        assert_ne!(px(50, y)[1], 128, "cropped row y={y} should not draw edge");
    }

    // Left edge (x=2..7): drops outer texels 57,58 -> shows 59..=63 (R = 90, 120, 150, 180, 210).
    let left_r: Vec<u8> = (2..7).map(|x| px(x, 40)[0]).collect();
    assert_eq!(left_r, vec![90, 120, 150, 180, 210], "left edge cropped texels");

    // Top edge (y=2..7): drops outer texels 63,62 -> shows 61..=57 (R = 150, 120, 90, 60, 30).
    let top_r: Vec<u8> = (2..7).map(|y| px(50, y)[0]).collect();
    assert_eq!(top_r, vec![150, 120, 90, 60, 30], "top edge cropped texels");

    // Right edge (x=93..98): FRAME_FLIP_H shifts inward by 2px -> shows 61..=57 (R = 150, 120, 90, 60, 30).
    let right_r: Vec<u8> = (93..98).map(|x| px(x, 40)[0]).collect();
    assert_eq!(right_r, vec![150, 120, 90, 60, 30], "right edge flipped+cropped texels");

    // Bottom edge (y=73..80): uncropped -> shows all 7 texels 57..=63 (R = 30..=210).
    let bottom_r: Vec<u8> = (73..80).map(|y| px(50, y)[0]).collect();
    assert_eq!(bottom_r, vec![30, 60, 90, 120, 150, 180, 210], "bottom edge uncropped texels");
}

#[test]
fn vertical_slider_tracks_y_and_clamps_outside_the_track() {
    let size = Size::new(20.0, 220.0);
    let slider = SkinnedSlider::new(slider_skin(), "level", 0..=100, 25, Msg::Slide).vertical();
    let mut ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, slider);
    let center = Point::new(10.0, 110.0);
    ui.point_at(center);
    ui.simulate([moved(center), press(), moved(Point::new(4.0, 250.0)), moved(Point::new(17.0, -2.0)), release()]);
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Msg::Slide(50), Msg::Slide(100), Msg::Slide(0)]);
}
