use super::*;

fn bold16() -> ToolkitFont {
    theme::load_test_fonts();
    ToolkitFont::new(Face::Sans, 16, true).expect("the built-in faces")
}

#[test]
fn the_toolkit_font_metrics() {
    let f = bold16();
    // Liberation Sans Bold at 16 px: win ascent 1854, descent 434 of 2048, rounded
    assert_eq!((f.ascent(), f.line_height()), (14, 17));
    assert_eq!(f.measure(""), 0);
    // whole-pixel advances, no kerning: a word is the sum of its letters
    assert_eq!(f.measure("AV"), f.measure("A") + f.measure("V"));
    assert!(ToolkitFont::new(Face::Serif, 24, false).is_some());
}

#[test]
fn glyphs_advance_by_whole_pixels() {
    let f = bold16();
    let mut g = Vec::new();
    f.place("Hi!", 3.0, 20.0, &mut g);
    assert_eq!(g.len(), 3);
    assert_eq!(g[0], PlacedGlyph { ch: 'H', x: 3.0, baseline: 20.0 });
    assert_eq!(g[1].x, 3.0 + f.measure("H") as f32);
    assert_eq!(g[2].x, 3.0 + f.measure("Hi") as f32);
    assert!(g.iter().all(|p| p.x.fract() == 0.0 && p.baseline == 20.0));
}

#[test]
fn a_label_wraps_by_words_at_its_text_width() {
    let f = bold16();
    let words = "alpha beta gamma delta epsilon zeta eta theta";
    // a 1000 px control: one line
    let rect = Rectangle { x: 0.0, y: 0.0, width: 1000.0, height: 300.0 };
    let (glyphs, height) = multi_line_label(&f, words, rect, 0.0, false);
    assert_eq!(height, 17.0);
    assert_eq!(glyphs[0], PlacedGlyph { ch: 'a', x: 1.0, baseline: 15.0 });
    // narrower than the text: whole words per line, each line 17 px below the last, every pen from the left
    let width = f.measure("alpha beta gamma ") as f32 + 3.0;
    let rect = Rectangle { width, ..rect };
    let (glyphs, height) = multi_line_label(&f, words, rect, 0.0, false);
    assert_eq!(f.wrap(words, width - 3.0)[0], "alpha beta gamma ");
    assert!(height >= 3.0 * 17.0);
    let second = glyphs.iter().find(|g| g.ch == 'd').expect("delta");
    assert_eq!((second.x, second.baseline), (1.0, 15.0 + 17.0));
}

#[test]
fn an_overflowing_label_wraps_narrower_for_its_scroll_bar() {
    let f = bold16();
    let text = "word ".repeat(60);
    let rect = Rectangle { x: 0.0, y: 0.0, width: 200.0, height: 40.0 };
    let (_, height) = multi_line_label(&f, &text, rect, 0.0, false);
    let narrow = f.wrap(&text, 200.0 - 3.0 - SCROLL_BAR_SPAN).len() as f32 * 17.0;
    assert_eq!(height, narrow);
}

#[test]
fn a_centered_label() {
    let f = bold16();
    let rect = Rectangle { x: 0.0, y: 0.0, width: 101.0, height: 31.0 };
    let g = centered_label(&f, "Hi", rect);
    let w = f.measure("Hi") as f32;
    assert_eq!(g[0].x, ((100.0 - w) * 0.5).floor());
    // (31 - 1 - 17) / 2 = 6.5: six rows down, the baseline the ascent below
    assert_eq!(g[0].baseline, 6.0 + 14.0);
}

#[test]
fn window_scaled_sizes_follow_the_toolkit() {
    let f = bold16();
    // Tahoma 16 bold (17 px lines) on an 800 x 600 form: 16 px at 768 rows, 13 at 600, 23 at 1080
    assert_eq!(window_scaled_px(&f, 768.0, 600.0), 16);
    assert_eq!(window_scaled_px(&f, 600.0, 600.0), 13);
    assert_eq!(window_scaled_px(&f, 1080.0, 600.0), 23);
}

#[test]
fn the_cache_makes_each_font_once() {
    theme::load_test_fonts();
    let cache = FontCache::default();
    let a = cache.get(Face::Sans, 16, true).expect("a font");
    let b = cache.get(Face::Sans, 16, true).expect("a font");
    assert!(std::rc::Rc::ptr_eq(&a, &b));
    assert!(!std::rc::Rc::ptr_eq(&a, &cache.get(Face::Sans, 16, false).expect("a font")));
}

#[test]
fn a_kept_scroll_strip_narrows_the_lines() {
    let f = bold16();
    let text = "word ".repeat(12);
    let rect = Rectangle { x: 0.0, y: 0.0, width: 200.0, height: 400.0 };
    let (_, plain) = multi_line_label(&f, &text, rect, 0.0, false);
    let (_, kept) = multi_line_label(&f, &text, rect, 0.0, true);
    assert_eq!(plain, f.wrap(&text, 197.0).len() as f32 * 17.0);
    assert_eq!(kept, f.wrap(&text, 197.0 - SCROLL_BAR_SPAN).len() as f32 * 17.0);
}

fn plain14() -> ToolkitFont {
    theme::load_test_fonts();
    ToolkitFont::new(Face::Sans, 14, false).expect("the built-in faces")
}

/// The settings screen's "Model Detail" label: `[320, 465, 539, 488]` (inclusive), 220 x 24 pixels.
const LABEL: Rectangle = Rectangle { x: 320.0, y: 465.0, width: 220.0, height: 24.0 };

#[test]
fn a_one_line_label_aligns_in_its_text_rectangle() {
    let f = plain14();
    let (w, h, a) = (f.measure("Model") as f32, f.line_height() as f32, f.ascent() as f32);
    let top = ((23.0 - 2.0) * 0.5 + 1.0 - h * 0.5).floor();
    // left: the text rectangle's left (the border and a pixel in)
    let g = label_line(&f, "Model", LABEL, 0.0, Align::Left, false);
    assert_eq!((g[0].x, g[0].baseline), (1.0, top + a));
    assert_eq!(label_line(&f, "Model", LABEL, 2.0, Align::Left, false)[0].x, 3.0);
    // right: ending at the text rectangle's right
    let g = label_line(&f, "Model", LABEL, 0.0, Align::Right, false);
    assert_eq!(g[0].x, (218.0 - w).floor());
    // centred: the same place as the centred label
    let g = label_line(&f, "Model", LABEL, 0.0, Align::Center, false);
    assert_eq!(g, centered_label(&f, "Model", LABEL));
    assert_eq!(g[0].x, ((219.0 - w) * 0.5).floor());
    // fitted to the text: half the margin in from the left
    let g = label_line(&f, "Model", LABEL, 0.0, Align::Left, true);
    assert_eq!(g[0].x, 1.0 + 3.0);
}

#[test]
fn fitted_labels_round_negative_half_pixels_toward_the_positive_edge() {
    let font = plain14();
    let width = font.measure("Model") as f32;
    let height = font.line_height() as f32;
    // Inclusive right and bottom edges leave the centred line half a pixel outside the row.
    let row = Rectangle { width, height, ..LABEL };
    let glyphs = label_line(&font, "Model", row, 0.0, Align::Center, true);
    assert_eq!((glyphs[0].x, glyphs[0].baseline), (3.0, font.ascent() as f32));
}

#[test]
fn a_button_centres_its_text_inside_the_border() {
    let f = plain14();
    let rect = Rectangle { x: 20.0, y: 730.0, width: 230.0, height: 31.0 };
    let (w, h) = (f.measure("OK") as f32, f.line_height() as f32);
    let g = button_line(&f, "OK", rect, 2.0);
    assert_eq!(g[0].x, ((229.0 - 4.0) * 0.5 + 2.0 - w * 0.5).floor());
    assert_eq!(g[0].baseline, ((30.0 - 4.0) * 0.5 + 2.0 - h * 0.5).floor() + f.ascent() as f32);
    // wider than the button: from the text rectangle's left
    let narrow = Rectangle { width: 10.0, ..rect };
    assert_eq!(button_line(&f, "a long label", narrow, 2.0)[0].x, 2.0);
}

#[test]
fn a_check_box_label_starts_past_the_bitmap_column() {
    let f = plain14();
    let rect = Rectangle { x: 590.0, y: 341.0, width: 210.0, height: 20.0 };
    // past the 20 px column (measured on the settings screen: no inset pixel)
    assert_eq!(toggle_line(&f, "Blood", rect, 0.0, false)[0].x, 20.0);
    // a radio tab's bitmap scales to its height (25): the label at 25, its text a pixel in
    let tab = Rectangle { x: 229.0, y: 20.0, width: 189.0, height: 26.0 };
    assert_eq!(toggle_line(&f, "Video", tab, 0.0, true)[0].x, 26.0);
    let g = toggle_line(&f, "Blood", rect, 0.0, false);
    assert_eq!(g[0].baseline, label_line(&f, "Blood", rect, 0.0, Align::Left, false)[0].baseline);
}

#[test]
fn control_fonts_are_sized_as_setup_font_sizes_them() {
    theme::load_test_fonts();
    let cache = FontCache::default();
    let rect = Rectangle { x: 0.0, y: 0.0, width: 220.0, height: 20.0 };
    let px = |font, border| cache.control(font, rect, border, 768.0, 768.0).expect("font").size as u32;
    // the table's size
    assert_eq!(px(ControlFont::tahoma(16, true, FontScale::Table), 0.0), 16);
    // the control's height (19) less the border: 19 * 72 / 96 + 1
    assert_eq!(px(ControlFont::tahoma(16, true, FontScale::Control), 0.0), 15);
    assert_eq!(px(ControlFont::tahoma(14, false, FontScale::Control), 2.0), 12);
    assert_eq!(closest_px(34), 26);
    // the window's: the table font's line height scaled to the window
    let table = cache.get(Face::Sans, 16, false).expect("font");
    let window = cache.control(ControlFont::tahoma(16, false, FontScale::Window), rect, 0.0, 600.0, 768.0);
    assert_eq!(window.expect("font").size as u32, window_scaled_px(&table, 600.0, 768.0));
}

#[test]
fn list_rows_stand_a_line_height_apart_inside_the_border() {
    let f = plain14();
    let (h, a) = (f.line_height() as f32, f.ascent() as f32);
    assert_eq!(list_row(&f, "One", 1.0, 0)[0], PlacedGlyph { ch: 'O', x: 2.0, baseline: 2.0 + a });
    assert_eq!(list_row(&f, "Two", 1.0, 2)[0].baseline, 2.0 + 2.0 * h + a);
}

#[test]
fn shadow_color_matches_toolkit_rule() {
    assert_eq!(shadow_color(Color::WHITE), Color::BLACK);
    assert_eq!(shadow_color(Color::from_rgb(0.5, 0.0, 0.0)), Color::BLACK);
    assert_eq!(shadow_color(Color::BLACK), Color::WHITE);
    assert_eq!(shadow_color(Color::from_rgb(0.03, 0.03, 0.03)), Color::WHITE);
}

#[test]
fn shadowed_control_font_applies_toolkit_shadow_to_placed_text() {
    theme::load_test_fonts();
    let cache = FontCache::default();
    let tk = TextLayout { fonts: &cache, window_height: 768.0, designed_height: 768.0 };
    let rect = Rectangle { x: 0.0, y: 0.0, width: 200.0, height: 32.0 };
    let plain_font = ControlFont::tahoma(16, true, FontScale::Table);
    let shadow_font = plain_font.with_shadow();

    let plain = tk.label("Scenarios", rect, plain_font, 0.0, Align::Center, false, Color::WHITE).expect("plain");
    assert_eq!(plain.shadow_spec(), None);

    let light_shadowed =
        tk.label("Scenarios", rect, shadow_font, 0.0, Align::Center, false, Color::WHITE).expect("shadowed");
    assert_eq!(light_shadowed.shadow_spec(), Some((Color::BLACK, SHADOW_OFFSET)));

    let dark_shadowed =
        tk.label("Scenarios", rect, shadow_font, 0.0, Align::Center, false, Color::BLACK).expect("dark shadowed");
    assert_eq!(dark_shadowed.shadow_spec(), Some((Color::WHITE, SHADOW_OFFSET)));

    let btn = tk.button("OK", rect, shadow_font, 2.0, Color::WHITE).expect("shadowed button");
    assert_eq!(btn.shadow_spec(), Some((Color::BLACK, SHADOW_OFFSET)));

    let toggle = tk.toggle("Private", rect, shadow_font, 0.0, false, Color::WHITE).expect("shadowed toggle");
    assert_eq!(toggle.shadow_spec(), Some((Color::BLACK, SHADOW_OFFSET)));
}

#[test]
fn control_fonts_read_size_bold_and_shadow_from_the_db_tables() {
    let db = super::super::ui_db::UiDb::repo();
    let font = |id: &str| {
        let spec = db.font(id).unwrap_or_else(|| panic!("{id}"));
        ControlFont { face: spec.face, px: spec.px, bold: spec.bold, scale: FontScale::Table, shadow: spec.shadow }
    };
    // `tahoma_30_bold_shadow` has `mBold = 0, mStyle10 = 1` in `data/db/dbuifonts.csv`.
    assert_eq!(
        font("tahoma_30_bold_shadow"),
        ControlFont { face: Face::Sans, px: 30, bold: false, scale: FontScale::Table, shadow: true }
    );
    // `tahoma_12_shadow` has `mBold = 1, mStyle10 = 1`.
    assert_eq!(font("tahoma_12_shadow"), ControlFont::tahoma(12, true, FontScale::Table).with_shadow());
    // `tahoma_16_bold_shadow` has `mBold = 1, mStyle10 = 1`.
    assert_eq!(font("tahoma_16_bold_shadow"), ControlFont::tahoma(16, true, FontScale::Table).with_shadow());
    // `times_new_roman36_bold` has `mStringID = 2` (Serif), `mBold = 1`, `mStyle10 = 0`.
    assert_eq!(font("times_new_roman36_bold"), ControlFont::times(36, true, FontScale::Table));
    assert!(db.font("no_font").is_none());
    assert!(db.font("nonexistent_font").is_none());
}

#[test]
fn shadow_offset_rounds_physical_pixels_at_fractional_dpi() {
    assert_eq!(shadow_offset(1.0), iced_core::Vector::new(1.0, 1.0));
    assert_eq!(shadow_offset(0.5), iced_core::Vector::new(1.0, 1.0));
    // At 1.25x DPI, round(1.25) = 1 physical px -> 0.8 logical px.
    assert!((shadow_offset(1.25).x - 0.8).abs() < 1e-6);
    // At 1.5x DPI, round(1.5) = 2 physical px -> 4/3 logical px.
    assert!((shadow_offset(1.5).x - (2.0 / 1.5)).abs() < 1e-6);
    // At 2.0x DPI, round(2.0) = 2 physical px -> 1.0 logical px.
    assert_eq!(shadow_offset(2.0), iced_core::Vector::new(1.0, 1.0));

    // `TextLayout` takes the scale the screen's fonts were given for the frame (no ambient state)
    theme::load_test_fonts();
    let mut cache = FontCache::default();
    cache.set_render_scale(1.5);
    let tk = TextLayout { fonts: &cache, window_height: 768.0, designed_height: 768.0 };
    let rect = Rectangle { x: 0.0, y: 0.0, width: 200.0, height: 32.0 };
    let font = ControlFont::tahoma(16, true, FontScale::Table).with_shadow();
    let placed = tk.label("Scenarios", rect, font, 0.0, Align::Center, false, Color::WHITE).expect("shadowed");
    let (_, off) = placed.shadow_spec().expect("shadow present");
    assert!((off.x - (2.0 / 1.5)).abs() < 1e-6);
    assert!((off.y - (2.0 / 1.5)).abs() < 1e-6);
}

#[test]
fn cjk_text_takes_a_full_em_per_character() {
    // the built-in faces have no Hangul or ideographs: the CJK fallback font draws each a full em wide, and the
    // toolkit layout must place the pen there, not at the built-in face's `?`
    theme::load_test_fonts();
    let font = ToolkitFont::new(Face::Sans, 16, false).expect("the built-in sans");
    assert!(is_cjk_wide('한') && is_cjk_wide('中') && is_cjk_wide('。') && !is_cjk_wide('A') && !is_cjk_wide('é'));
    assert_eq!(font.measure("한국어"), 48);
    assert_eq!(font.measure("A中"), font.measure("A") + 16);
    let mut glyphs = Vec::new();
    font.place("中文", 10.0, 0.0, &mut glyphs);
    assert_eq!(glyphs.iter().map(|g| g.x).collect::<Vec<_>>(), vec![10.0, 26.0]);
}

#[test]
fn a_mono_text_is_its_glyphs_drawn_whole_pixels_on_or_off() {
    theme::load_test_fonts();
    let f = ToolkitFont::new(Face::Sans, 13, false).expect("the built-in faces");
    let mut glyphs = Vec::new();
    f.place("Games: 1 (1)", 0.0, f.ascent() as f32, &mut glyphs);
    let color = Color::from_rgb8(255, 233, 160);
    let b = f.mono_bitmap(&glyphs, color).expect("a picture");
    // the picture holds the line with room for the bearings, left of and above the pen
    assert!(b.offset.x < 0.0 && b.offset.y < 0.0);
    assert!(b.size.width >= f.measure("Games: 1 (1)") as f32 && b.size.height >= f.line_height() as f32);
    let iced_core::image::Handle::Rgba { pixels, width, height, .. } = &b.handle else { panic!("an RGBA picture") };
    assert_eq!((*width as f32, *height as f32), (b.size.width, b.size.height));
    let mut on = 0;
    for px in pixels.as_chunks::<4>().0 {
        match px[3] {
            0 => {}
            255 => {
                assert_eq!(&px[..3], &[255, 233, 160], "an ink pixel is the text's colour");
                on += 1;
            }
            a => panic!("a smoothed pixel (alpha {a}): the lobby's text has none"),
        }
    }
    assert!(on > 40, "the glyphs drew ({on} pixels)");
    // the same text again is the same picture (uploaded once)
    assert_eq!(f.mono_bitmap(&glyphs, color).expect("a picture").handle.id(), b.handle.id());
    // nothing to draw, or a CJK character (the built-in faces have none): no picture
    let mut blank = Vec::new();
    f.place("   ", 0.0, 12.0, &mut blank);
    assert!(f.mono_bitmap(&blank, color).is_none());
    let mut cjk = Vec::new();
    f.place("한국", 0.0, 12.0, &mut cjk);
    assert!(f.mono_bitmap(&cjk, color).is_none());
    assert!(f.mono_text(cjk, color).mono_bitmap().is_none());
    assert!(f.mono_text(glyphs, color).mono_bitmap().is_some());
}
