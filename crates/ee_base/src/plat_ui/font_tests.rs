use super::*;

const FONT: &[u8] = include_bytes!("golden_font.ttf");
const GOLDEN: &str = include_str!("golden_font.txt");

fn registry() -> Registry {
    let mut r = Registry::new();
    assert!(r.register(b"Synth", false, false, FONT));
    r.alias(b"Alias1", b"Synth");
    r
}

fn make(h: i32, b: i32, i: i32, u: i32, a: i32) -> Box<PlatFont> {
    create(&registry(), b"synth", h, b, i, u, a).unwrap()
}

fn fnv(p: &[u8]) -> u64 {
    let mut h = 1469598103934665603u64;
    for &b in p {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

/// Runs `f` on the glyph the golden's cell `c` (a Windows-1252 byte of the GDI port's 256-cell table) holds.
fn with_cell<R>(font: &PlatFont, c: usize, f: impl FnOnce(&Glyph) -> R) -> R {
    font.with_glyph(utf8::cp1252_to_codepoint(c as u8), f)
}

fn check_font_block(label: &str, lines: &mut std::str::Lines<'_>) -> usize {
    // label "h-8_b0_i0_u0_a1"
    let v: Vec<i32> = label.split('_').map(|p| p[1..].parse().unwrap()).collect();
    let font = make(v[0], v[1], v[2], v[3], v[4]);
    let mut count = 0usize;
    #[allow(clippy::explicit_counter_loop)]
    for line in lines.by_ref() {
        if line.starts_with("measure ") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            assert_eq!(font.measure(b"ABCDE "), parts[1].parse::<i32>().unwrap(), "{label}");
            // the golden measured the byte 0x80: the euro sign in Windows-1252
            assert_eq!(font.measure("€".as_bytes()), parts[2].parse::<i32>().unwrap(), "{label}");
            return count;
        }
        let p: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(p[0], "g");
        let c: usize = p[1].parse().unwrap();
        with_cell(&font, c, |g| {
            assert_eq!(g.advance, p[2].parse::<i32>().unwrap(), "{label} advance {c}");
            assert_eq!(g.x0, p[3].parse::<i32>().unwrap(), "{label} x0 {c}");
            assert_eq!(g.y0, p[4].parse::<i32>().unwrap(), "{label} y0 {c}");
            assert_eq!(g.width, p[5].parse::<i32>().unwrap(), "{label} w {c}");
            assert_eq!(g.height, p[6].parse::<i32>().unwrap(), "{label} h {c}");
            if p.len() > 8 {
                let expect: Vec<u8> =
                    (0..p[8].len()).step_by(2).map(|i| u8::from_str_radix(&p[8][i..i + 2], 16).unwrap()).collect();
                assert_eq!(g.coverage, expect, "{label} coverage {c}");
            }
            assert_eq!(format!("{:016x}", fnv(&g.coverage)), p[7], "{label} hash {c}");
        });
        count += 1;
    }
    panic!("no measure line for {label}");
}

#[test]
fn every_glyph_and_metric_matches_stb_on_the_golden_font() {
    let mut lines = GOLDEN.lines();
    let mut fonts = 0;
    let mut glyphs = 0;
    while let Some(line) = lines.next() {
        if !line.starts_with("font ") {
            continue;
        }
        let p: Vec<&str> = line.split_whitespace().collect();
        let label = p[1];
        let v: Vec<i32> = label.split('_').map(|t| t[1..].parse().unwrap()).collect();
        let f = make(v[0], v[1], v[2], v[3], v[4]);
        let m = f.metrics();
        let vals: Vec<i32> = p[3..12].iter().map(|t| t.parse().unwrap()).collect();
        assert_eq!(m.height, vals[0], "{label}");
        assert_eq!(m.ascent, vals[1], "{label}");
        assert_eq!(m.descent, vals[2], "{label}");
        assert_eq!(m.internal_leading, vals[3], "{label}");
        assert_eq!(m.external_leading, vals[4], "{label}");
        assert_eq!(m.ave_char_width, vals[5], "{label}");
        assert_eq!(m.max_char_width, vals[6], "{label}");
        assert_eq!(m.first_char as i32, vals[7], "{label}");
        assert_eq!(m.last_char as i32, vals[8], "{label}");
        assert_eq!(f.underline_offset, p[13].parse::<i32>().unwrap(), "{label}");
        assert_eq!(f.underline_thickness, p[14].parse::<i32>().unwrap(), "{label}");
        assert_eq!(i32::from(f.synthetic_bold), p[16].parse::<i32>().unwrap(), "{label}");
        drop(f);
        glyphs += check_font_block(label, &mut lines);
        fonts += 1;
    }
    assert_eq!(fonts, 7);
    assert!(glyphs >= 40, "only {glyphs} glyphs compared");
}

#[test]
fn wide_of_every_byte_is_the_golden_table() {
    // the Windows-1252 table the GDI port drew bytes with, from the C++ golden: now the conversion of old inputs
    let line = GOLDEN.lines().find(|l| l.starts_with("wide ")).unwrap();
    let values: Vec<u32> = line.split_whitespace().skip(1).map(|t| u32::from_str_radix(t, 16).unwrap()).collect();
    assert_eq!(values.len(), 256);
    for (i, &v) in values.iter().enumerate() {
        assert_eq!(utf8::cp1252_to_codepoint(i as u8), v, "byte {i:#x}");
    }
}

#[test]
fn text_is_measured_and_drawn_by_code_point() {
    let f = make(-12, 0, 0, 0, 1);
    // the same character, as a Windows-1252 byte once drew it and as UTF-8 now: the same glyph
    let euro_adv = with_cell(&f, 0x80, |g| g.advance);
    assert_eq!(f.measure("€".as_bytes()), euro_adv);
    assert_eq!(
        f.measure("aé€".as_bytes()),
        with_cell(&f, b'a' as usize, |g| g.advance) + with_cell(&f, 0xE9, |g| g.advance) + euro_adv
    );
    // a stray byte, a surrogate and a character the font lacks draw a question mark
    let question = with_cell(&f, b'?' as usize, |g| g.advance);
    assert_eq!(f.measure(&[0xC3]), question);
    assert_eq!(f.measure(&[0xED, 0xA0, 0x80]), 3 * question, "a surrogate's bytes are three strays");
    assert_eq!(f.measure("\u{4E2D}".as_bytes()), question);
    assert_eq!(f.measure("\u{81}".as_bytes()), question, "a C1 control, as the undefined byte 0x81 drew");
    // a glyph past U+00FF is rendered once and kept
    let a = f.with_glyph(0x20AC, std::ptr::from_ref);
    assert_eq!(f.with_glyph(0x20AC, std::ptr::from_ref), a);
    assert!(f.extra.lock().unwrap().contains_key(&0x20AC));
}

#[allow(clippy::too_many_arguments)]
fn draw_case(
    text: &[u8],
    x: i32,
    y: i32,
    c: u32,
    op: bool,
    bg: u32,
    clip: Option<PlatFontRect>,
    flags: u32,
    h: i32,
    b: i32,
    u: i32,
    a: i32,
) -> Vec<u8> {
    let font = make(h, b, 0, u, a);
    let mut buf = vec![0x55u8; 40 * 16 * 4];
    draw_into(&font, text, x, y, c, op, bg, clip, &mut buf, 40 * 4, 40, 16, flags);
    buf
}

#[test]
fn draws_match_the_golden_hashes() {
    let draws: Vec<&str> = GOLDEN.lines().filter(|l| l.starts_with("draw ")).collect();
    let hash = |s: &str| s.rsplit(' ').next().unwrap().to_string();
    let rect = PlatFontRect { left: 2, top: 3, right: 30, bottom: 12 };
    let cases = [
        draw_case(b"ABC", 1, 1, 0x102030, false, 0, None, 0, -12, 0, 0, 1),
        draw_case(b"ABC", 1, 1, 0xAA2030, true, 0x000011, None, 0, -12, 0, 0, 0),
        draw_case(b"A CDE", 0, 2, 0x00FF00, false, 0, Some(rect), 0, -12, 1, 1, 1),
        draw_case(b"BB", -3, -2, 0xFFFFFF, false, 0, None, TARGET_PREMULTIPLIED, -16, 0, 0, 1),
        draw_case(b"CD", 5, 0, 0x808080, true, 0xFF00FF, None, TARGET_PREMULTIPLIED, -16, 0, 1, 1),
    ];
    assert_eq!(draws.len(), cases.len());
    for (line, case) in draws.iter().zip(cases.iter()) {
        assert_eq!(format!("{:016x}", fnv(case)), hash(line), "{line}");
    }
}

#[test]
fn a_latin1_string_draws_the_same_as_its_cp1252_bytes_did() {
    // what the GDI port drew for the bytes "caf\xe9 \x80" is what the UTF-8 text draws now
    let font = make(-12, 0, 0, 0, 1);
    let paint = |text: &[u8]| {
        let mut buf = vec![0x55u8; 40 * 16 * 4];
        draw_into(&font, text, 1, 1, 0x102030, false, 0, None, &mut buf, 40 * 4, 40, 16, 0);
        buf
    };
    let old: Vec<u8> = b"caf\xe9 \x80".iter().flat_map(|&b| utf8::from_cp1252(&[b])).collect();
    assert_eq!(old, "café €".as_bytes());
    let ink = paint(&old);
    assert_ne!(ink, vec![0x55u8; 40 * 16 * 4]);
    assert_eq!(ink, paint("café €".as_bytes()));
}

#[test]
fn empty_clip_draws_nothing() {
    let c = draw_case(
        b"AB",
        1,
        1,
        0,
        true,
        0,
        Some(PlatFontRect { left: 5, top: 5, right: 5, bottom: 9 }),
        0,
        -12,
        0,
        0,
        1,
    );
    assert!(c.iter().all(|&b| b == 0x55));
}

#[test]
fn scaled_returns_self_at_or_below_one_and_caches() {
    let golden_scaled: Vec<&str> = GOLDEN.lines().filter(|l| l.starts_with("scaled")).collect();
    let reg = registry();
    let f = create(&reg, b"synth", -12, 0, 0, 0, 1).unwrap();
    assert_eq!(f.scaled(&reg, 1.0), &*f as *const PlatFont);
    assert_eq!(f.scaled(&reg, 0.5), &*f as *const PlatFont);
    let a = f.scaled(&reg, 1.5);
    assert_ne!(a, &*f as *const PlatFont);
    assert_eq!(f.scaled(&reg, 1.5), a);
    let height = f.scaled.lock().unwrap().get(&((1.5f32 * 64.0).round() as i32)).unwrap().metrics.height;
    let expect: i32 = golden_scaled[0].split_whitespace().nth(1).unwrap().parse().unwrap();
    assert_eq!(height, expect);
    // NaN is not > 1.01: the same font, as the C's !(scale > 1.01f)
    assert_eq!(f.scaled(&reg, f32::NAN), &*f as *const PlatFont);
}

#[test]
fn face_scoring_and_alias_chain() {
    let mut r = Registry::new();
    assert!(r.register(b"Serif", false, false, FONT));
    assert!(r.register(b"Serif", true, false, FONT));
    assert!(r.register(b"Other", false, true, FONT));
    r.alias(b"A", b"B");
    r.alias(b"B", b"Serif");
    // name + bold beats name alone
    let f = r.find_face(b"serif", true, false).unwrap();
    assert!(f.bold);
    // the alias chain is applied in order; "a" -> "B" -> "Serif"
    let f = r.find_face(b"a", false, false).unwrap();
    assert_eq!(f.name, b"Serif".to_vec());
    // an unknown name falls back to the best style match (the first of equal score)
    let f = r.find_face(b"Nobody", false, true).unwrap();
    assert_eq!(f.name, b"Other".to_vec());
    assert!(Registry::new().find_face(b"Nobody", false, false).is_none());
}

#[test]
fn register_refuses_non_fonts() {
    let mut r = Registry::new();
    assert!(!r.register(b"Broken", false, false, b"not a font!!")); // 12 bytes, no font
    assert!(!r.register(b"Short", false, false, b"short"));
    assert!(r.register(b"Good", false, false, FONT));
}

#[test]
fn struct_layouts_match_the_header_shape() {
    use std::mem::{offset_of, size_of};
    assert_eq!(size_of::<PlatFontTarget>(), 32);
    assert_eq!(offset_of!(PlatFontTarget, pitch), 8);
    assert_eq!(offset_of!(PlatFontTarget, flags), 20);
    assert_eq!(offset_of!(PlatFontTarget, scale), 24);
}

#[test]
fn exports_refuse_nulls_and_null_font_scaled() {
    unsafe {
        assert_eq!(PlatFontRegister(std::ptr::null(), 0, 0, FONT.as_ptr().cast(), FONT.len() as u32), 0);
        assert_eq!(PlatFontRegister(c"x".as_ptr(), 0, 0, std::ptr::null(), 50), 0);
        assert_eq!(PlatFontRegister(c"x".as_ptr(), 0, 0, FONT.as_ptr().cast(), 10), 0);
        assert!(PlatFontScaled(std::ptr::null(), 2.0).is_null());
        PlatFontDestroy(std::ptr::null_mut());
    }
}

#[test]
fn c_terminated_truncates_at_the_first_nul_and_preserves_utf8() {
    assert_eq!(c_terminated(b"ab\0cd"), b"ab\0");
    assert_eq!(c_terminated(b""), b"\0");
    assert_eq!(c_terminated("é".as_bytes()), "é\0".as_bytes());
}

/// Run by hand against a dump of the C++ over the Liberation fonts:
/// `EE_FONT_DUMP=<dump> EE_FONT_DIR=<toolchain/fonts> cargo test -p ee_plat_ui -- --ignored liberation`
#[test]
#[ignore = "needs the Liberation fonts and a C++ dump (see the comment)"]
fn liberation_fonts_against_a_cpp_dump() {
    let dump = std::env::var("EE_FONT_DUMP").expect("EE_FONT_DUMP");
    let dir = std::env::var("EE_FONT_DIR").expect("EE_FONT_DIR");
    let text = std::fs::read_to_string(dump).unwrap();
    let files = [
        "LiberationSans-Regular.ttf",
        "LiberationSans-Bold.ttf",
        "LiberationSerif-Regular.ttf",
        "LiberationMono-Regular.ttf",
        "LiberationSans-Italic.ttf",
    ];
    let mut reg = Registry::new();
    for (i, name) in files.iter().enumerate() {
        let data: &'static [u8] = Box::leak(std::fs::read(format!("{dir}/{name}")).unwrap().into_boxed_slice());
        assert!(reg.register(format!("Lib{i}").as_bytes(), false, false, data));
    }
    let mut compared = 0u64;
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let p: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(p[0], "font");
        let label: Vec<&str> = p[1].split('_').collect();
        let name = label[0];
        let h: i32 = label[1][1..].parse().unwrap();
        let b: i32 = label[2][1..].parse().unwrap();
        let f = create(&reg, name.as_bytes(), h, b, 0, 0, 1).unwrap();
        let vals: Vec<i32> = p[3..12].iter().map(|t| t.parse().unwrap()).collect();
        let m = f.metrics();
        assert_eq!(
            [m.height, m.ascent, m.descent, m.internal_leading, m.external_leading, m.ave_char_width, m.max_char_width],
            [vals[0], vals[1], vals[2], vals[3], vals[4], vals[5], vals[6]],
            "{}",
            p[1]
        );
        while let Some(gl) = lines.peek() {
            if !gl.starts_with("g ") {
                break;
            }
            let q: Vec<&str> = gl.split_whitespace().collect();
            let c: usize = q[1].parse().unwrap();
            with_cell(&f, c, |g| {
                assert_eq!(g.advance, q[2].parse::<i32>().unwrap(), "{} {c}", p[1]);
                assert_eq!(g.x0, q[3].parse::<i32>().unwrap(), "{} {c}", p[1]);
                assert_eq!(g.y0, q[4].parse::<i32>().unwrap(), "{} {c}", p[1]);
                assert_eq!(g.width, q[5].parse::<i32>().unwrap(), "{} {c}", p[1]);
                assert_eq!(g.height, q[6].parse::<i32>().unwrap(), "{} {c}", p[1]);
                assert_eq!(format!("{:016x}", fnv(&g.coverage)), q[7], "{} coverage of {c}", p[1]);
            });
            compared += 1;
            lines.next();
        }
    }
    println!("compared {compared} glyphs");
    assert!(compared > 10000);
}
