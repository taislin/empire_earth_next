//! The scroll bar against the real C++ (`golden_scrollbar.txt`): a scratch driver built over the original
//! `UIScrollBar.cpp` (fakes for the slider, the arrow buttons and `UIControl`'s out-of-line members) printed four
//! bars under 2,000 seeded operations. The replay below uses the same fakes; the same driver over the forwarders and
//! the new `ee_rust.lib` prints the same file.
#![allow(clippy::unnecessary_cast, clippy::manual_dangling_ptr, clippy::too_many_arguments)]

use super::*;

// The retired control is kept here solely to replay the original interaction trace.
#[derive(Clone, Copy, Debug)]
pub struct ScrollBarFields {
    pub slider: usize,
    pub increment_pressed: bool,
    pub decrement_pressed: bool,
    pub slider_pressed: bool,
}

/// A part of the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollPart {
    Increment = 0,
    Decrement = 1,
    Slider = 2,
}

/// The bar's way back into its C++ object.
pub trait ScrollBarHost {
    /// Reads the record.
    fn load(&self) -> ScrollBarFields;
    /// Writes the record.
    fn store(&mut self, f: &ScrollBarFields);
    /// `mRectangle`.
    fn rectangle(&self) -> UiRect;
    /// `GetMouseLocation()`.
    fn mouse_location(&self) -> UiPoint;
    /// A part's `GetRectangle()`.
    fn part_rect(&self, part: ScrollPart) -> UiRect;
    /// A part's virtual `MouseLButtonDown()`.
    fn part_mouse_down(&mut self, part: ScrollPart) -> i32;
    /// A part's virtual `MouseLButtonUp()`.
    fn part_mouse_up(&mut self, part: ScrollPart) -> i32;
    /// The slider's virtual `MouseMove(at)`.
    fn slider_mouse_move(&mut self, at: UiPoint) -> i32;
    /// An arrow button's virtual `ButtonDown()` (its step and repeat).
    fn button_down(&mut self, part: ScrollPart);
    /// The virtual `CaptureMouse()`.
    fn capture_mouse(&mut self);
    /// The virtual `ReleaseCapturedMouse()`.
    fn release_mouse(&mut self);
    /// `UIControl::SetLocation(at)`.
    fn base_set_location(&mut self, at: UiPoint);
    /// The slider's `GetSliderStyle()`.
    fn slider_style(&self) -> u32;
    /// An arrow button's virtual `SetLocation(at)`.
    fn part_set_location(&mut self, part: ScrollPart, at: UiPoint);
    /// The slider's virtual `SetRectangle(rect)`.
    fn slider_set_rectangle(&mut self, rect: UiRect);
    /// The slider's `GetCurrentRangeValue()`.
    fn slider_value(&self) -> i32;
    /// The slider's `SetCurrentRangeValue(value)`.
    fn set_slider_value(&mut self, value: i32);
}

/// The record across host calls.
struct Bar<'a, H: ScrollBarHost> {
    h: &'a mut H,
    f: ScrollBarFields,
}

impl<'a, H: ScrollBarHost> Bar<'a, H> {
    fn new(h: &'a mut H) -> Self {
        let f = h.load();
        Bar { h, f }
    }
    fn call<R>(&mut self, g: impl FnOnce(&mut H) -> R) -> R {
        self.h.store(&self.f);
        let r = g(self.h);
        self.f = self.h.load();
        r
    }
    fn finish(self) {
        self.h.store(&self.f);
    }
    fn over(&self, part: ScrollPart) -> bool {
        self.h.part_rect(part).contains(self.h.mouse_location())
    }
}

/// `UIScrollBar::MouseLButtonDown`: presses the arrow under the mouse, else the slider; captures the mouse.
pub fn mouse_l_button_down(h: &mut impl ScrollBarHost) -> i32 {
    let mut b = Bar::new(h);
    let r;
    if b.over(ScrollPart::Decrement) {
        r = b.call(|h| h.part_mouse_down(ScrollPart::Decrement));
        b.f.decrement_pressed = true;
    } else if b.over(ScrollPart::Increment) {
        r = b.call(|h| h.part_mouse_down(ScrollPart::Increment));
        b.f.increment_pressed = true;
    } else {
        r = b.call(|h| h.part_mouse_down(ScrollPart::Slider));
        b.f.slider_pressed = true;
    }
    b.call(|h| h.capture_mouse());
    b.finish();
    r
}

/// `UIScrollBar::MouseLButtonUp`: releases the pressed parts (slider, increment, decrement) and the capture.
pub fn mouse_l_button_up(h: &mut impl ScrollBarHost) -> i32 {
    let mut b = Bar::new(h);
    let mut r = 0;
    if b.f.slider_pressed {
        r = b.call(|h| h.part_mouse_up(ScrollPart::Slider));
    }
    if b.f.increment_pressed {
        r = b.call(|h| h.part_mouse_up(ScrollPart::Increment));
    }
    if b.f.decrement_pressed {
        r = b.call(|h| h.part_mouse_up(ScrollPart::Decrement));
    }
    b.f.slider_pressed = false;
    b.f.increment_pressed = false;
    b.f.decrement_pressed = false;
    b.call(|h| h.release_mouse());
    b.finish();
    r
}

/// `UIScrollBar::MouseMove`: drags the slider when held or under the mouse; a held arrow repeats while the mouse is
/// on it.
pub fn mouse_move(h: &mut impl ScrollBarHost, at: UiPoint) -> i32 {
    let mut b = Bar::new(h);
    let mut r = 0;
    if b.f.slider_pressed || b.over(ScrollPart::Slider) {
        r = b.call(|h| h.slider_mouse_move(at));
    }
    if b.f.increment_pressed && b.over(ScrollPart::Increment) {
        b.call(|h| h.button_down(ScrollPart::Increment));
    }
    if b.f.decrement_pressed && b.over(ScrollPart::Decrement) {
        b.call(|h| h.button_down(ScrollPart::Decrement));
    }
    b.finish();
    r
}

/// `UIScrollBar::SetLocation`: the control, then the increment button and the slider for the style, then the
/// decrement button at the new location.
pub fn set_location(h: &mut impl ScrollBarHost, at: UiPoint) {
    h.base_set_location(at);
    let rect = h.rectangle();
    if h.slider_style() == 1 {
        h.part_set_location(ScrollPart::Increment, UiPoint { x: at.x, y: rect.bottom - BUTTON });
        let rect = h.rectangle();
        h.slider_set_rectangle(UiRect::new(at.x, at.y + BUTTON, at.x + BUTTON - 1.0, rect.bottom - BUTTON - 1.0));
    } else {
        h.part_set_location(ScrollPart::Increment, UiPoint { x: rect.right - BUTTON, y: at.y });
        let rect = h.rectangle();
        h.slider_set_rectangle(UiRect::new(at.x + BUTTON, at.y, rect.right - BUTTON - 1.0, at.y + BUTTON - 1.0));
    }
    h.part_set_location(ScrollPart::Decrement, at);
}

/// `UIScrollBar::IncrementBy`: moves the slider's value (a bar without a slider does nothing).
pub fn increment_by(h: &mut impl ScrollBarHost, amount: i32) {
    if h.load().slider == 0 {
        return;
    }
    let v = h.slider_value().wrapping_add(amount);
    h.set_slider_value(v);
}

const GOLDEN: &str = include_str!("../golden_scrollbar.txt");

fn h(v: f32) -> String {
    format!("{:08x}", v.to_bits())
}
fn fx(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}
fn rs(r: &UiRect) -> String {
    format!(" {} {} {} {}", h(r.left), h(r.top), h(r.right), h(r.bottom))
}

struct Fake {
    f: ScrollBarFields,
    rect: UiRect,
    parts: [UiRect; 3],
    style: u32,
    value: i32,
    mouse: UiPoint,
    log: Vec<String>,
}

const NAMES: [&str; 3] = ["inc", "dec", "slider"];

fn moved(r: UiRect, at: UiPoint) -> UiRect {
    let (dx, dy) = (at.x - r.left, at.y - r.top);
    UiRect::new(r.left + dx, r.top + dy, r.right + dx, r.bottom + dy)
}

impl ScrollBarHost for Fake {
    fn load(&self) -> ScrollBarFields {
        self.f
    }
    fn store(&mut self, f: &ScrollBarFields) {
        self.f = *f;
    }
    fn rectangle(&self) -> UiRect {
        self.rect
    }
    fn mouse_location(&self) -> UiPoint {
        self.mouse
    }
    fn part_rect(&self, part: ScrollPart) -> UiRect {
        self.parts[part as usize]
    }
    fn part_mouse_down(&mut self, part: ScrollPart) -> i32 {
        self.log.push(format!("  ldown {}", NAMES[part as usize]));
        if part == ScrollPart::Slider {
            31
        } else {
            21
        }
    }
    fn part_mouse_up(&mut self, part: ScrollPart) -> i32 {
        self.log.push(format!("  lup {}", NAMES[part as usize]));
        if part == ScrollPart::Slider {
            32
        } else {
            22
        }
    }
    fn slider_mouse_move(&mut self, at: UiPoint) -> i32 {
        self.log.push(format!("  move slider {} {}", h(at.x), h(at.y)));
        33
    }
    fn button_down(&mut self, part: ScrollPart) {
        self.log.push(format!("  buttondown {}", NAMES[part as usize]));
    }
    fn capture_mouse(&mut self) {
        self.log.push("  capture-mouse bar".into());
    }
    fn release_mouse(&mut self) {
        self.log.push("  release-mouse bar".into());
    }
    fn base_set_location(&mut self, at: UiPoint) {
        self.rect = moved(self.rect, at);
        self.log.push(format!("  base-setlocation bar {} {}", h(at.x), h(at.y)));
        self.log.push("  dirty bar".into());
    }
    fn slider_style(&self) -> u32 {
        self.style
    }
    fn part_set_location(&mut self, part: ScrollPart, at: UiPoint) {
        self.log.push(format!("  setlocation {} {} {}", NAMES[part as usize], h(at.x), h(at.y)));
        self.parts[part as usize] = moved(self.parts[part as usize], at);
    }
    fn slider_set_rectangle(&mut self, rect: UiRect) {
        self.log.push(format!("  setrectangle slider{}", rs(&rect)));
        self.parts[2] = rect;
    }
    fn slider_value(&self) -> i32 {
        self.value
    }
    fn set_slider_value(&mut self, value: i32) {
        self.log.push(format!("  slider-set {value}"));
        self.value = value;
    }
}

fn dump(i: usize, b: &Fake) -> String {
    format!(
        "state {i}{} |{} |{} |{} | {} {} {} value {}",
        rs(&b.rect),
        rs(&b.parts[0]),
        rs(&b.parts[1]),
        rs(&b.parts[2]),
        b.f.increment_pressed as u8,
        b.f.decrement_pressed as u8,
        b.f.slider_pressed as u8,
        b.value
    )
}

fn bar(at: UiPoint, len: f32, style: u32, border: u32, log: &mut Vec<String>) -> Fake {
    let l = layout(at, len, style);
    log.push(format!("  slider-new style {style} border {border}{}", rs(&l.slider)));
    let (dn, dp, inn, ip) = if style == 1 { ("UN", "UP", "DN", "DP") } else { ("LN", "LP", "RN", "RP") };
    let button = |p: UiPoint| UiRect::new(p.x, p.y, p.x + 19.0, p.y + 19.0);
    log.push(format!("  button-new {} {} dec 1 bitmaps {dn} {dp}", h(at.x), h(at.y)));
    log.push(format!("  button-new {} {} dec 0 bitmaps {inn} {ip}", h(l.increment.x), h(l.increment.y)));
    let mark = 1usize;
    Fake {
        f: ScrollBarFields { slider: mark, increment_pressed: false, decrement_pressed: false, slider_pressed: false },
        rect: l.rect,
        parts: [button(l.increment), button(at), l.slider],
        style,
        value: 50,
        mouse: UiPoint::default(),
        log: Vec::new(),
    }
}

#[test]
fn replays_the_cpp_trace_line_for_line() {
    let golden: Vec<&str> = GOLDEN.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut bars: Vec<Fake> = Vec::new();
    let mut mouse = UiPoint::default();
    for line in &golden {
        let t: Vec<&str> = line.split(' ').collect();
        match t[0] {
            "new" => {
                out.push(line.to_string());
                let at = UiPoint { x: fx(t[2]), y: fx(t[3]) };
                let b = bar(at, fx(t[4]), t[5].parse().unwrap(), t[6].parse().unwrap(), &mut out);
                out.push(dump(bars.len(), &b));
                bars.push(b);
            }
            "env" => {
                out.push(line.to_string());
                mouse = UiPoint { x: fx(t[1]), y: fx(t[2]) };
            }
            "op" => {
                out.push(line.to_string());
                let i: usize = t[1].parse().unwrap();
                let b = &mut bars[i];
                b.mouse = mouse;
                let r = match t[2] {
                    "ldown" => mouse_l_button_down(b),
                    "lup" => mouse_l_button_up(b),
                    "move" => mouse_move(b, UiPoint { x: fx(t[3]), y: fx(t[4]) }),
                    "setlocation" => {
                        set_location(b, UiPoint { x: fx(t[3]), y: fx(t[4]) });
                        0
                    }
                    "incby" => {
                        increment_by(b, t[3].parse().unwrap());
                        0
                    }
                    other => panic!("op {other}"),
                };
                out.append(&mut b.log);
                out.push(format!("  = {r}"));
                out.push(dump(i, b));
            }
            _ => {}
        }
    }
    assert_eq!(out.len(), golden.len(), "line count");
    for (i, (a, b)) in out.iter().zip(golden.iter()).enumerate() {
        assert_eq!(a, b, "line {}", i + 1);
    }
}

#[test]
fn the_layout_matches_the_fixed_constructor() {
    let v = layout(UiPoint { x: 10.0, y: 10.0 }, 200.0, 1);
    assert_eq!(v.rect, UiRect::new(10.0, 10.0, 28.0, 208.0));
    assert_eq!(v.slider, UiRect::new(10.0, 30.0, 30.0, 190.0));
    assert_eq!(v.increment, UiPoint { x: 10.0, y: 190.0 });
    let hz = layout(UiPoint { x: 0.0, y: 5.0 }, 100.0, 0);
    assert_eq!(hz.rect, UiRect::new(0.0, 5.0, 98.0, 23.0), "the horizontal bar is (length - 1) x 19");
    assert_eq!(hz.slider, UiRect::new(20.0, 5.0, 80.0, 25.0));
    assert_eq!(hz.increment, UiPoint { x: 80.0, y: 5.0 });
}

#[test]
fn a_bar_without_a_slider_ignores_increments() {
    let mut log = Vec::new();
    let mut b = bar(UiPoint::default(), 100.0, 1, 0, &mut log);
    b.f.slider = 0;
    increment_by(&mut b, 3);
    assert_eq!(b.value, 50);
    assert!(b.log.is_empty());
    b.f.slider = 1;
    increment_by(&mut b, -3);
    assert_eq!(b.value, 47);
}

#[test]
fn the_press_goes_to_the_part_under_the_mouse_and_the_release_to_all_pressed() {
    let mut log = Vec::new();
    let mut b = bar(UiPoint { x: 10.0, y: 10.0 }, 200.0, 1, 0, &mut log);
    b.mouse = UiPoint { x: 15.0, y: 15.0 };
    assert_eq!(mouse_l_button_down(&mut b), 21);
    assert!(b.f.decrement_pressed && !b.f.slider_pressed);
    b.mouse = UiPoint { x: 15.0, y: 100.0 };
    assert_eq!(mouse_l_button_down(&mut b), 31);
    assert!(b.f.slider_pressed);
    b.log.clear();
    // slider, then the arrow: the arrow's result wins
    assert_eq!(mouse_l_button_up(&mut b), 22);
    assert_eq!(b.log, ["  lup slider", "  lup dec", "  release-mouse bar"]);
    assert!(!b.f.decrement_pressed && !b.f.slider_pressed && !b.f.increment_pressed);
}
