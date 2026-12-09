//! [`PlacedText`] on iced's CPU renderer: each glyph lands on its baseline and pen position.

use super::*;

type Cpu = iced_tiny_skia::Renderer;

const W: u32 = 96;
const H: u32 = 48;

fn sans() -> (&'static [u8], Font) {
    crate::load_test_fonts();
    let bytes = ee_base::plat_ui::font::builtin_sans()[0];
    (bytes, Font::with_name("Liberation Sans"))
}

/// The ink rows and columns (alpha over half) of `text` drawn alone.
fn ink(text: PlacedText) -> (Vec<u32>, Vec<u32>) {
    let mut renderer = Cpu::new(Font::DEFAULT, Pixels(16.0));
    let size = Size::new(W as f32, H as f32);
    let element: Element<'_, (), iced_core::Theme, Cpu> = text.into();
    let cache = iced_runtime::user_interface::Cache::default();
    let mut ui = iced_runtime::UserInterface::build(element, size, cache, &mut renderer);
    let style = renderer::Style { text_color: Color::WHITE };
    ui.draw(&mut renderer, &iced_core::Theme::Dark, &style, mouse::Cursor::Unavailable);
    let mut pixmap = tiny_skia::Pixmap::new(W, H).expect("pixmap");
    let mut mask = tiny_skia::Mask::new(W, H).expect("mask");
    let viewport = iced_graphics::Viewport::with_physical_size(Size::new(W, H), 1.0);
    renderer.draw(&mut pixmap.as_mut(), &mut mask, &viewport, &[Rectangle::with_size(size)], Color::TRANSPARENT);
    let (mut rows, mut cols) = (Vec::new(), Vec::new());
    for y in 0..H {
        for x in 0..W {
            if pixmap.pixel(x, y).expect("in the pixmap").alpha() > 128 {
                rows.push(y);
                cols.push(x);
            }
        }
    }
    rows.sort_unstable();
    rows.dedup();
    cols.sort_unstable();
    cols.dedup();
    (rows, cols)
}

#[test]
fn metrics_of_liberation_sans() {
    let (bytes, _) = sans();
    let m = LineMetrics::from_face(bytes).expect("a face");
    // hhea 1854 / -434 over 2048 units per em
    assert!((m.ascent_em - 1854.0 / 2048.0).abs() < 1e-4, "{m:?}");
    assert!((m.descent_em - 434.0 / 2048.0).abs() < 1e-4, "{m:?}");
    assert_eq!(LineMetrics::from_face(b"not a face"), None);
}

#[test]
fn a_glyph_stands_on_its_baseline_at_its_pen() {
    let (bytes, font) = sans();
    let m = LineMetrics::from_face(bytes).expect("a face");
    // 'H' (no descender, a flat foot, its left stem a pixel or two right of the pen) on the baseline row 30
    for size in [12.0, 16.0, 20.0, 24.0, 30.0] {
        let glyphs = vec![PlacedGlyph { ch: 'H', x: 10.0, baseline: 30.0 }];
        let (rows, _) = ink(PlacedText::new(glyphs, font, size, m, Color::WHITE));
        assert_eq!(rows.last(), Some(&29), "at {size} px the foot sits on the baseline: {rows:?}");
    }
    let glyphs = vec![PlacedGlyph { ch: 'H', x: 10.0, baseline: 30.0 }];
    let (rows, cols) = ink(PlacedText::new(glyphs, font, 20.0, m, Color::WHITE));
    // the cap height (1409 units: 13.8 px) above it
    assert!((15..=17).contains(&rows[0]), "{rows:?}");
    assert!((11..=13).contains(&cols[0]), "the stem after the pen's bearing: {cols:?}");
}

#[test]
fn glyphs_are_drawn_where_placed_and_spaces_skipped() {
    let (bytes, font) = sans();
    let m = LineMetrics::from_face(bytes).expect("a face");
    let one = ink(PlacedText::new(vec![PlacedGlyph { ch: 'l', x: 20.0, baseline: 30.0 }], font, 20.0, m, Color::WHITE));
    let moved = vec![PlacedGlyph { ch: ' ', x: 0.0, baseline: 40.0 }, PlacedGlyph { ch: 'l', x: 50.0, baseline: 40.0 }];
    let two = ink(PlacedText::new(moved, font, 20.0, m, Color::WHITE));
    assert_eq!(two.1.iter().map(|x| x - 30).collect::<Vec<_>>(), one.1, "the same glyph, 30 px right");
    assert_eq!(two.0.iter().map(|y| y - 10).collect::<Vec<_>>(), one.0, "and 10 px down");
}

#[test]
fn a_shadow_draws_the_text_again_offset() {
    let (bytes, font) = sans();
    let m = LineMetrics::from_face(bytes).expect("a face");
    let glyphs = vec![PlacedGlyph { ch: 'l', x: 20.0, baseline: 30.0 }];
    let plain = ink(PlacedText::new(glyphs.clone(), font, 20.0, m, Color::WHITE));
    let shadowed =
        ink(PlacedText::new(glyphs, font, 20.0, m, Color::WHITE).shadow(Color::BLACK, Vector::new(2.0, 2.0)));
    assert_eq!(shadowed.1.last().map(|x| x - 2), plain.1.last().copied());
    assert_eq!(shadowed.0.last().map(|y| y - 2), plain.0.last().copied());
}

fn render_pixmap(text: PlacedText, bg: Color) -> tiny_skia::Pixmap {
    let mut renderer = Cpu::new(Font::DEFAULT, Pixels(16.0));
    let size = Size::new(W as f32, H as f32);
    let element: Element<'_, (), iced_core::Theme, Cpu> = text.into();
    let cache = iced_runtime::user_interface::Cache::default();
    let mut ui = iced_runtime::UserInterface::build(element, size, cache, &mut renderer);
    let style = renderer::Style { text_color: Color::WHITE };
    ui.draw(&mut renderer, &iced_core::Theme::Dark, &style, mouse::Cursor::Unavailable);
    let mut pixmap = tiny_skia::Pixmap::new(W, H).expect("pixmap");
    let mut mask = tiny_skia::Mask::new(W, H).expect("mask");
    let viewport = iced_graphics::Viewport::with_physical_size(Size::new(W, H), 1.0);
    renderer.draw(&mut pixmap.as_mut(), &mut mask, &viewport, &[Rectangle::with_size(size)], bg);
    pixmap
}

#[test]
fn toolkit_one_px_shadow_draws_shadow_pixels_down_right() {
    let (bytes, font) = sans();
    let m = LineMetrics::from_face(bytes).expect("a face");
    let glyphs =
        vec![PlacedGlyph { ch: 'H', x: 16.0, baseline: 30.0 }, PlacedGlyph { ch: 'I', x: 32.0, baseline: 30.0 }];
    let bg = Color::from_rgb8(128, 128, 128);

    let plain_px = render_pixmap(PlacedText::new(glyphs.clone(), font, 16.0, m, Color::WHITE), bg);
    let shadowed_px = render_pixmap(
        PlacedText::new(glyphs.clone(), font, 16.0, m, Color::WHITE).shadow(Color::BLACK, Vector::new(1.0, 1.0)),
        bg,
    );

    let mut plain_dark = 0usize;
    let mut shadow_dark_at_offset = 0usize;
    let mut plain_white = 0usize;
    for y in 0..H {
        for x in 0..W {
            let p = plain_px.pixel(x, y).expect("pixel");
            if p.red() < 64 && p.green() < 64 && p.blue() < 64 {
                plain_dark += 1;
            }
            if p.red() > 200 && p.green() > 200 && p.blue() > 200 {
                plain_white += 1;
                if x + 1 < W && y + 1 < H {
                    let p_next = plain_px.pixel(x + 1, y + 1).expect("pixel");
                    let s_next = shadowed_px.pixel(x + 1, y + 1).expect("pixel");
                    if p_next.red() == 128 && s_next.red() < 64 && s_next.green() < 64 && s_next.blue() < 64 {
                        shadow_dark_at_offset += 1;
                    }
                }
            }
        }
    }
    assert!(plain_white > 10, "expected white foreground glyph pixels, got {plain_white}");
    assert_eq!(plain_dark, 0, "unshadowed white text must not draw black shadow pixels");
    assert!(
        shadow_dark_at_offset > 10,
        "shadowed white text must draw black shadow pixels at (+1, +1), got {shadow_dark_at_offset}"
    );

    let dark_shadowed_px = render_pixmap(
        PlacedText::new(glyphs, font, 16.0, m, Color::BLACK).shadow(Color::WHITE, Vector::new(1.0, 1.0)),
        bg,
    );
    let mut white_shadow_pixels = 0usize;
    for y in 0..H {
        for x in 0..W {
            let p = dark_shadowed_px.pixel(x, y).expect("pixel");
            if p.red() > 192 && p.green() > 192 && p.blue() > 192 {
                white_shadow_pixels += 1;
            }
        }
    }
    assert!(white_shadow_pixels > 10, "shadowed black text must draw white shadow pixels, got {white_shadow_pixels}");
}

#[test]
fn lines_are_reported_as_texts() {
    let (bytes, font) = sans();
    let m = LineMetrics::from_face(bytes).expect("a face");
    let mut glyphs = Vec::new();
    for (i, ch) in "ab ".chars().enumerate() {
        glyphs.push(PlacedGlyph { ch, x: i as f32 * 8.0, baseline: 12.0 });
    }
    glyphs.push(PlacedGlyph { ch: 'c', x: 0.0, baseline: 24.0 });
    let text = PlacedText::new(glyphs, font, 12.0, m, Color::WHITE);
    assert_eq!(text.lines(), vec!["ab".to_owned(), "c".to_owned()]);
    let mut ui = iced_test::simulator::Simulator::with_size(
        iced_core::Settings::default(),
        Size::new(W as f32, H as f32),
        Element::<'_, (), iced_core::Theme, Cpu>::from(text),
    );
    assert!(ui.find("ab").is_ok());
    assert!(ui.find("c").is_ok());
}
