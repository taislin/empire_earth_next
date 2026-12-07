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
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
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
