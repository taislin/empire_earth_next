//! [`SkinnedButton`] on iced's CPU renderer (`iced_tiny_skia`: no device, the same pixels everywhere): clicks,
//! presses that end elsewhere, hover, the probe, and its pixels against the golden hashes in `snapshots/`
//! (written by the first run; a change is a deliberate re-baseline: delete the file, run, say why in the commit).

use super::*;
use crate::probe;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Go,
    Hover(bool),
}

/// A 256 x 170 button texture as the game's: the normal frame rows 0..84 (red), the pressed frame 85..169 (blue), the
/// caps (columns 0..84 and 147..256) darker than the middle.
fn texture() -> Rgba {
    let (width, height) = (256u32, 170u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (r, g, b) = if y < 85 { (200u8, 40u8, 40u8) } else { (40, 40, 200) };
            let k = if !(84..147).contains(&x) { 2 } else { 1 };
            pixels.extend_from_slice(&[r / k, g / k, b / k, 255]);
        }
    }
    Rgba { width, height, pixels }
}

fn skin() -> ButtonSkin {
    let t = texture();
    ButtonSkin {
        normal: Slices::cut(&t, 84..147, 0..84),
        pressed: Slices::cut(&t, 84..147, 85..169),
        font: iced_core::Font::with_name("Fira Sans"),
        text_size: 20.0,
        text_color: Color::WHITE,
        focus_color: Color::from_rgb8(236, 201, 8),
    }
}

fn button(pressable: bool) -> SkinnedButton<'static, Msg> {
    let button = SkinnedButton::new(skin(), "go", "Go").on_hover(Msg::Hover);
    if pressable {
        button.on_press(Msg::Go)
    } else {
        button
    }
}

const SIZE: Size = Size::new(200.0, 60.0);
const INSIDE: Point = Point::new(100.0, 30.0);
const OUTSIDE: Point = Point::new(100.0, 200.0);

fn simulator(button: SkinnedButton<'static, Msg>) -> Simulator<'static, Msg, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, button)
}

fn mouse_event(event: mouse::Event) -> Event {
    Event::Mouse(event)
}

fn press() -> Event {
    mouse_event(mouse::Event::ButtonPressed(mouse::Button::Left))
}

fn release() -> Event {
    mouse_event(mouse::Event::ButtonReleased(mouse::Button::Left))
}

fn moved(position: Point) -> Event {
    mouse_event(mouse::Event::CursorMoved { position })
}

fn messages(ui: Simulator<'static, Msg, Theme, Cpu>) -> Vec<Msg> {
    ui.into_messages().collect()
}

#[test]
fn a_click_on_the_label_presses() {
    let mut ui = simulator(button(true));
    ui.click("Go").expect("the button is found by its label");
    assert_eq!(messages(ui), vec![Msg::Hover(true), Msg::Go]);
}

#[test]
fn a_press_released_elsewhere_does_not_press() {
    let mut ui = simulator(button(true));
    ui.point_at(INSIDE);
    ui.simulate([press()]);
    ui.point_at(OUTSIDE);
    ui.simulate([moved(OUTSIDE), release()]);
    assert_eq!(messages(ui), vec![Msg::Hover(true), Msg::Hover(false)]);
}

#[test]
fn a_press_from_elsewhere_released_on_it_does_not_press() {
    let mut ui = simulator(button(true));
    ui.point_at(OUTSIDE);
    ui.simulate([press()]);
    ui.point_at(INSIDE);
    ui.simulate([moved(INSIDE), release()]);
    assert_eq!(messages(ui), vec![Msg::Hover(true)]);
}

#[test]
fn the_right_button_does_not_press() {
    let mut ui = simulator(button(true));
    ui.point_at(INSIDE);
    ui.simulate([
        mouse_event(mouse::Event::ButtonPressed(mouse::Button::Right)),
        mouse_event(mouse::Event::ButtonReleased(mouse::Button::Right)),
    ]);
    assert_eq!(messages(ui), vec![Msg::Hover(true)]);
}

#[test]
fn a_button_without_a_message_only_hovers() {
    let mut ui = simulator(button(false));
    ui.click("Go").expect("the button is found by its label");
    assert_eq!(messages(ui), vec![Msg::Hover(true)]);
}

#[test]
fn hover_comes_and_goes_once_each() {
    let mut ui = simulator(button(true));
    for position in [INSIDE, Point::new(110.0, 31.0), OUTSIDE, Point::new(0.0, 300.0)] {
        ui.point_at(position);
        ui.simulate([moved(position)]);
    }
    assert_eq!(messages(ui), vec![Msg::Hover(true), Msg::Hover(false)]);
}

#[test]
fn the_probe_lists_its_key_label_and_bounds() {
    let mut renderer = Cpu::new(iced_core::Font::with_name("Fira Sans"), Pixels(16.0));
    let found = probe::probe(button(true).into(), SIZE, &mut renderer);
    assert_eq!(found, vec![probe::Probed { key: "go", label: "Go".into(), bounds: Rectangle::with_size(SIZE) }]);
}

#[test]
fn the_slices_scale_the_caps_with_the_height() {
    let s = skin().normal;
    assert_eq!((s.left_width, s.right_width, s.height), (84.0, 109.0, 84.0));
}

/// The snapshot `name` against its golden hash in `snapshots/`.
fn check(ui: &mut Simulator<'static, Msg, Theme, Cpu>, name: &str) -> String {
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
}

#[test]
fn pixels_plain_hovered_pressed() {
    let mut ui = simulator(button(true));
    let plain = check(&mut ui, "skinned_button_plain");
    ui.point_at(INSIDE);
    ui.simulate([moved(INSIDE)]);
    let hovered = check(&mut ui, "skinned_button_hovered");
    ui.simulate([press()]);
    let pressed = check(&mut ui, "skinned_button_pressed");
    // three different pictures: the label's colour, then the pressed frame
    assert!(plain != hovered && hovered != pressed && plain != pressed);
}

fn key_press(named: keyboard::key::Named) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(named),
        modified_key: keyboard::Key::Named(named),
        physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

#[test]
fn focused_button_activates_on_enter_and_space_and_draws_focus_ring() {
    // Unfocused ignores Enter and Space
    let mut unfocused = simulator(button(true));
    unfocused.simulate([key_press(keyboard::key::Named::Enter), key_press(keyboard::key::Named::Space)]);
    assert_eq!(messages(unfocused), vec![]);

    // Focused activates on Enter and Space
    let mut focused = simulator(button(true).focused(true));
    focused.simulate([key_press(keyboard::key::Named::Enter), key_press(keyboard::key::Named::Space)]);
    assert_eq!(messages(focused), vec![Msg::Go, Msg::Go]);

    // Focused visual snapshot differs from plain and hovered
    let mut plain_ui = simulator(button(true));
    let plain = check(&mut plain_ui, "skinned_button_plain");
    let mut focused_ui = simulator(button(true).focused(true));
    let focused_hash = check(&mut focused_ui, "skinned_button_focused");
    assert_ne!(plain, focused_hash);
}
