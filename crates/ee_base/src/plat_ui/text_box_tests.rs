use super::*;

/// The campaign editor's description box at 1024 x 768 (`dbuicontrols` form 24 control 11: its rectangle rounded,
/// border 2) with a 16-pixel font.
fn description() -> TextBoxGeometry {
    TextBoxGeometry { rect: UiRect::new(573.0, 135.0, 1013.0, 385.0), border: 2, font_height: 16 }
}

/// A font whose every character is 8 pixels wide.
fn eight(text: &[u8]) -> f32 {
    8.0 * text.len() as f32
}

fn lines(view: &TextBoxView) -> Vec<String> {
    view.lines.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect()
}

#[test]
fn the_lines_wrap_at_word_breaks_in_the_text_area() {
    let g = description();
    // the text area: 575..991 (the bar's 20 pixels and the border off the right), 416 pixels: 52 characters
    let word = "abcdefghi ";
    let text = word.repeat(12);
    let view = view(&g, text.as_bytes(), 0, &mut eight);
    let shown = lines(&view);
    assert!(shown.iter().all(|l| l.len() <= 52), "{shown:?}");
    assert_eq!(shown.concat(), text);
    assert_eq!(shown[0], word.repeat(5));
    // hard line ends break too, and are not drawn
    let view = super::view(&g, b"one\ntwo\n\nthree", 0, &mut eight);
    assert_eq!(lines(&view), ["one", "two", "", "three"]);
    assert_eq!(view.visible, 15);
    assert!(view.bar.is_none());
    assert_eq!(view.top, 0);
}

#[test]
fn the_bar_shows_while_the_lines_overflow_with_its_thumb_on_the_value() {
    let g = description();
    let text: Vec<u8> = (0..30).flat_map(|i| format!("line {i}\n").into_bytes()).collect();
    let top = view(&g, &text, 0, &mut eight);
    assert_eq!(top.lines.len(), 31);
    let bar = top.bar.expect("the bar");
    // at the text area's top right (19 x 245: `GERectangle`'s inclusive edges), as the toolkit laid its bar out
    assert_eq!([bar.rect.left, bar.rect.top, bar.rect.right, bar.rect.bottom], [993.0, 137.0, 1011.0, 381.0]);
    assert_eq!([bar.track.left, bar.track.top], [993.0, 157.0]);
    assert_eq!([bar.thumb.top, bar.thumb.bottom - bar.thumb.top], [157.0, 20.0]);
    // the last value puts the thumb at the track's end; a value past it is the last
    let end = view(&g, &text, 99, &mut eight);
    assert_eq!(end.top, 16);
    assert_eq!(view(&g, &text, u32::MAX, &mut eight), end);
    let thumb = end.bar.unwrap().thumb;
    assert_eq!(thumb.bottom, bar.track.bottom + 1.0);
    let middle = view(&g, &text, 8, &mut eight).bar.unwrap().thumb;
    assert!(middle.top > bar.thumb.top && middle.bottom < thumb.bottom, "{middle:?}");
}

#[test]
fn the_bar_steps_drags_and_pages_within_its_range() {
    let g = description();
    let n = 31;
    assert_eq!(scroll(&g, n, 0, BarInput::Step(-1)), 0);
    assert_eq!(scroll(&g, n, 0, BarInput::Step(1)), 1);
    assert_eq!(scroll(&g, n, 16, BarInput::Step(1)), 16);
    // a page is the visible lines less one
    assert_eq!(scroll(&g, n, 0, BarInput::ReleaseAt(UiPoint { x: 1000.0, y: 300.0 })), 14);
    assert_eq!(scroll(&g, n, 16, BarInput::ReleaseAt(UiPoint { x: 1000.0, y: 160.0 })), 2);
    // the thumb dragged to the track's end, to its start
    assert_eq!(scroll(&g, n, 0, BarInput::DragTo(UiPoint { x: 1000.0, y: 400.0 })), 16);
    assert_eq!(scroll(&g, n, 9, BarInput::DragTo(UiPoint { x: 1000.0, y: 100.0 })), 0);
    // no bar while the lines fit: nothing moves
    assert_eq!(scroll(&g, 3, 0, BarInput::Step(1)), 0);
}

#[test]
fn resizing_a_multilingual_description_wraps_at_complete_characters_and_resets_the_scroll_offset() {
    let mut g = description();
    let text = "春の海 Río ".repeat(28);
    let mut measure = |bytes: &[u8]| std::str::from_utf8(bytes).unwrap().chars().count() as f32 * 8.0;

    g.rect.right = g.rect.left + 120.0;
    let small = view(&g, text.as_bytes(), 8, &mut measure);
    assert!(small.bar.is_some());
    assert!(small.top > 0);
    assert_eq!(small.lines.concat(), text.as_bytes());

    let wide = view(&description(), text.as_bytes(), small.top, &mut measure);
    assert_eq!(wide.lines.concat(), text.as_bytes());
    assert!(wide.bar.is_none());
    assert_eq!(wide.top, 0);
}

#[test]
fn oversized_code_points_advance_even_when_the_text_area_collapses() {
    let mut g = description();
    let text = "A春é\n🍵\n";
    for width in [-1.0, 0.0, 4.0, 8.0] {
        g.rect.right = g.rect.left + 2.0 * g.border as f32 + SCROLL_BAR_WIDTH + width;
        assert_eq!(lines(&view(&g, text.as_bytes(), 0, &mut eight)), ["A", "春", "é", "🍵", ""]);
    }
    g.rect.bottom = g.rect.top;
    assert_eq!(g.visible(), 0);
}

#[test]
fn wrapping_preserves_overflow_spaces_and_stops_at_the_buffer_terminator() {
    let mut g = description();
    g.rect.right = g.rect.left + 2.0 * g.border as f32 + SCROLL_BAR_WIDTH + 4.0 * 8.0;
    let v = view(&g, b"a bb c\ncc\td\n\nend\0ignored", 0, &mut eight);
    assert_eq!(lines(&v), ["a bb", " c", "cc\td", "", "end"]);
    assert_eq!(lines(&view(&g, b"", 0, &mut eight)), [""]);
}

/// All multiline SetText results from the original UIEditBox C++ trace, with the recorded
/// text widths and fake font. Line terminators are excluded as they are when displayed.
#[test]
fn recorded_multiline_descriptions_match_the_original_wraps() {
    type Case = (f32, &'static [u8], &'static [&'static [u8]]);
    let cases: &[Case] = &[
        (49.0, b"1C\t8 bb BbAg ", &[b"1C\t8 bb", b" BbAg "]),
        (49.0, b" 5c5i2f.cjj547C", &[b" ", b"5c5i2f.c", b"jj547C"]),
        (113.0, b"\t190ecA\n", &[b"\t190ecA", b""]),
        (51.0, b"bf23 f0 h 1391d", &[b"bf23 f0 ", b"h 1391d"]),
        (43.0, b"536", &[b"536"]),
        (118.0, b"2c\n\xe99.507", &[b"2c", b"\xe99.507"]),
        (104.0, b"505c\ti\xe98", &[b"505c\ti\xe98"]),
        (132.0, b"7bjh298BbA4i\tA4 \n h", &[b"7bjh298BbA4i\tA4 ", b" h"]),
        (58.0, b"g124\xe9f12g15ajc", &[b"g124\xe9f12g", b"15ajc"]),
        (67.0, b".A22je\t b idd0j7c ", &[b".A22je\t b ", b"idd0j7c "]),
        (43.0, b"jgA32", &[b"jgA32"]),
    ];
    for &(width, input, expected) in cases {
        let mut measure = |ch: &[u8]| ch.iter().map(|&b| 4.0 + (b % 5) as f32).sum();
        assert_eq!(wrap(width, input, &mut measure), expected, "{input:?}");
    }
}
