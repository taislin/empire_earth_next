//! PlatFont (include/platform/PlatFont.h): GDI's metrics rebuilt from the font's tables, glyphs rendered by code
//! point (U+0020..U+00FF when the font is created, the others on first use), text drawn into pixel buffers. The port
//! of `src/Platform/Common/PlatFont.cpp`; the bitmaps come from `ttf.rs`, the bytes stb_truetype made. Text is UTF-8
//! (decision D6): a stray byte, a surrogate or a character the font lacks draws `?` (what the bytes Windows-1252
//! leaves undefined drew before).

use std::collections::BTreeMap;
use std::ffi::{c_char, c_int, c_void};
use std::sync::Mutex;

use crate::plat_core::c_text;
use crate::plat_core::utf8;

use crate::plat_ui::ttf::{self, FontInfo};

/// `PlatFontMetrics`: font metrics.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct PlatFontMetrics {
    pub height: i32,
    pub ascent: i32,
    pub descent: i32,
    pub internal_leading: i32,
    pub external_leading: i32,
    pub ave_char_width: i32,
    pub max_char_width: i32,
    pub first_char: u8,
    pub last_char: u8,
}

/// `PlatFontTarget`: the C header's layout.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlatFontTarget {
    pub pixels: *mut c_void,
    pub pitch: i32,
    pub width: i32,
    pub height: i32,
    pub flags: u32,
    pub scale: f32,
}

/// `PlatFontRect`
#[derive(Clone, Copy)]
pub struct PlatFontRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// `PLAT_FONT_TARGET_PREMULTIPLIED`
pub const TARGET_PREMULTIPLIED: u32 = 0x1;

/// `text` as a NUL-terminated buffer; a NUL inside ends the C string there.
pub fn c_terminated(text: &[u8]) -> Vec<u8> {
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let mut out = text[..end].to_vec();
    out.push(0);
    out
}

#[derive(Clone)]
pub struct Face {
    name: Vec<u8>,
    bold: bool,
    italic: bool,
    info: FontInfo<'static>,
}

#[derive(Default)]
pub struct Registry {
    faces: Vec<Face>,
    aliases: Vec<(Vec<u8>, Vec<u8>)>,
}

fn same_no_case(a: &[u8], b: &[u8]) -> bool {
    a.eq_ignore_ascii_case(b)
}

impl Registry {
    pub const fn new() -> Self {
        Registry { faces: Vec::new(), aliases: Vec::new() }
    }

    /// `PlatFontRegister`: `data` must stay valid (C: the font data, kept in place).
    pub fn register(&mut self, face: &[u8], bold: bool, italic: bool, data: &'static [u8]) -> bool {
        if data.len() < 12 {
            return false;
        }
        let Some(info) = ttf::init_font(data) else {
            return false;
        };
        self.faces.push(Face { name: face.to_vec(), bold, italic, info });
        true
    }

    pub fn alias(&mut self, face: &[u8], target: &[u8]) {
        self.aliases.push((face.to_vec(), target.to_vec()));
    }

    /// The registered face closest to the request: name, then style. `None` only when no face is registered.
    pub fn find_face(&self, name: &[u8], bold: bool, italic: bool) -> Option<Face> {
        let mut name = name.to_vec();
        for (from, to) in &self.aliases {
            if same_no_case(from, &name) {
                name = to.clone();
            }
        }
        let mut best: Option<&Face> = None;
        let mut best_score = -1;
        for face in &self.faces {
            let score = (if same_no_case(&face.name, &name) { 4 } else { 0 })
                + (if face.bold == bold { 2 } else { 0 })
                + (if face.italic == italic { 1 } else { 0 });
            if score > best_score {
                best = Some(face);
                best_score = score;
            }
        }
        best.cloned()
    }
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry::new());

/// Round as the C++ `Round`: `floorf(v + 0.5f)`.
fn round(v: f32) -> i32 {
    (v + 0.5).floor() as i32
}

#[derive(Default)]
pub struct Glyph {
    advance: i32,
    x0: i32,
    y0: i32,
    width: i32,
    height: i32,
    coverage: Vec<u8>,
}

/// What `PlatFont*` points at.
pub struct PlatFont {
    metrics: PlatFontMetrics,
    antialiased: bool,
    underline: bool,
    synthetic_bold: bool,
    underline_offset: i32,
    underline_thickness: i32,
    /// U+0000..U+00FF, rendered when the font is made (as the GDI port rendered its 256 cells)
    glyphs: Vec<Glyph>,
    /// every other code point, rendered on first use; a Box so that a reference survives the lock
    extra: Mutex<BTreeMap<u32, Box<Glyph>>>,
    info: FontInfo<'static>,
    scale: f32,
    face: Vec<u8>,
    height: i32,
    bold: i32,
    italic: i32,
    scaled: Mutex<BTreeMap<i32, Box<PlatFont>>>,
}

/// The character a code point is drawn as: a stray byte or a surrogate is U+FFFD.
fn drawn(cp: u32) -> u32 {
    if (0xD800..=0xDFFF).contains(&cp) {
        utf8::REPLACEMENT
    } else {
        cp
    }
}

fn render(info: &FontInfo<'static>, scale: f32, synthetic_bold: bool, cp: u32) -> Glyph {
    let mut index = info.find_glyph_index(cp as i32);
    if index == 0 && cp >= 0x80 {
        // no glyph: a question mark, as the GDI port drew the bytes Windows-1252 leaves undefined
        index = info.find_glyph_index(b'?' as i32);
    }
    let mut g = Glyph::default();
    let (advance, _bearing) = info.glyph_hmetrics(index);
    g.advance = round(advance as f32 * scale) + i32::from(synthetic_bold);
    let (x0, y0, x1, y1) = info.glyph_bitmap_box(index, scale, scale);
    if x1 > x0 && y1 > y0 {
        g.x0 = x0;
        g.y0 = y0;
        g.width = x1 - x0;
        g.height = y1 - y0;
        g.coverage = vec![0; g.width as usize * g.height as usize];
        info.make_glyph_bitmap(&mut g.coverage, g.width, g.height, scale, scale, index);
    }
    g
}

fn create(
    registry: &Registry,
    face_name: &[u8],
    height: i32,
    bold: i32,
    italic: i32,
    underline: i32,
    antialiased: i32,
) -> Option<Box<PlatFont>> {
    let face = registry.find_face(face_name, bold != 0, italic != 0)?;
    let info = face.info;
    let units_per_em = info.face.units_per_em() as i32;
    // usWinAscent / usWinDescent (OS/2), else hhea's ascender / descender
    let (win_ascent, win_descent, average);
    let os2 = info.table(b"OS/2");
    if !os2.is_empty() {
        win_ascent = u16_be(os2, 74);
        win_descent = u16_be(os2, 76);
        average = i16_be(os2, 2);
    } else {
        let (a, de, _) = info.vmetrics();
        win_ascent = a;
        win_descent = -de;
        average = 0;
    }
    let scale = if height > 0 {
        height as f32 / (win_ascent + win_descent) as f32
    } else {
        (if height < 0 { height.wrapping_neg() } else { 12 }) as f32 / units_per_em as f32
    };
    let mut m = PlatFontMetrics {
        ascent: round(win_ascent as f32 * scale),
        descent: round(win_descent as f32 * scale),
        ..Default::default()
    };
    m.height = m.ascent + m.descent;
    m.internal_leading = (m.height - round(units_per_em as f32 * scale)).max(0);
    let (ascender, descender, line_gap) = info.vmetrics();
    // GDI: the external leading is what the Macintosh line spacing (hhea) adds over the Windows cell
    let external = round((ascender - descender + line_gap) as f32 * scale) - m.height;
    m.external_leading = external.max(0);
    m.first_char = 0x20;
    m.last_char = 0xFF;
    let synthetic_bold = bold != 0 && !face.bold;
    let thick = round(units_per_em as f32 * scale / 14.0);
    let mut glyphs: Vec<Glyph> = Vec::with_capacity(256);
    let mut max_advance = 0;
    for c in 0..256u32 {
        let g = if c >= m.first_char as u32 { render(&info, scale, synthetic_bold, c) } else { Glyph::default() };
        if g.advance > max_advance {
            max_advance = g.advance;
        }
        glyphs.push(g);
    }
    m.max_char_width = max_advance;
    m.ave_char_width = if average > 0 { round(average as f32 * scale) } else { glyphs[b'x' as usize].advance };
    Some(Box::new(PlatFont {
        metrics: m,
        antialiased: antialiased != 0,
        underline: underline != 0,
        synthetic_bold,
        underline_offset: (m.descent + 1) / 2,
        underline_thickness: if thick > 0 { thick } else { 1 },
        glyphs,
        extra: Mutex::new(BTreeMap::new()),
        info,
        scale,
        face: face_name.to_vec(),
        height,
        bold,
        italic,
        scaled: Mutex::new(BTreeMap::new()),
    }))
}

fn u16_be(d: &[u8], at: usize) -> i32 {
    let hi = d.get(at).copied().unwrap_or(0) as i32;
    let lo = d.get(at + 1).copied().unwrap_or(0) as i32;
    (hi << 8) | lo
}

fn i16_be(d: &[u8], at: usize) -> i32 {
    u16_be(d, at) as u16 as i16 as i32
}

impl PlatFont {
    pub fn metrics(&self) -> PlatFontMetrics {
        self.metrics
    }

    /// Applies `f` to the glyph of a code point, rendering on first use past U+00FF.
    pub fn with_glyph<R>(&self, cp: u32, f: impl FnOnce(&Glyph) -> R) -> R {
        let cp = drawn(cp);
        if cp < 0x100 {
            return f(&self.glyphs[cp as usize]);
        }
        let mut extra = self.extra.lock().unwrap_or_else(|e| e.into_inner());
        let g = extra.entry(cp).or_insert_with(|| Box::new(render(&self.info, self.scale, self.synthetic_bold, cp)));
        f(g)
    }

    pub fn measure(&self, text: &[u8]) -> i32 {
        utf8::chars(text).map(|(_, cp, _)| self.with_glyph(cp, |g| g.advance)).sum()
    }

    fn scaled(&self, registry: &Registry, scale: f32) -> *const PlatFont {
        #[allow(clippy::neg_cmp_op_on_partial_ord)] // a NaN is "no scale" here, as the C's !(s > 1.01f)
        if !(scale > 1.01f32) {
            return self as *const PlatFont;
        }
        let key = (scale * 64.0).round() as i32;
        let mut map = self.scaled.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(s) = map.get(&key) {
            return s.as_ref() as *const PlatFont;
        }
        let h = if self.height != 0 { self.height } else { -12 };
        let new_height = (h as f32 * scale).round() as i32;
        match create(
            registry,
            &self.face,
            new_height,
            self.bold,
            self.italic,
            i32::from(self.underline),
            i32::from(self.antialiased),
        ) {
            None => self as *const PlatFont,
            Some(s) => {
                let p = s.as_ref() as *const PlatFont;
                map.insert(key, s);
                p
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Clip {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[inline]
fn blend(p: &mut [u8; 4], color: u32, coverage: i32, premultiplied: bool) {
    let b = (color & 0xFF) as i32;
    let g = ((color >> 8) & 0xFF) as i32;
    let r = ((color >> 16) & 0xFF) as i32;
    if coverage >= 255 {
        p[0] = b as u8;
        p[1] = g as u8;
        p[2] = r as u8;
        p[3] = 0xFF;
    } else {
        let mix = |c: i32, d: u8| ((c * coverage + d as i32 * (255 - coverage) + 127) / 255) as u8;
        p[0] = mix(b, p[0]);
        p[1] = mix(g, p[1]);
        p[2] = mix(r, p[2]);
        p[3] = if premultiplied { (coverage + (p[3] as i32 * (255 - coverage) + 127) / 255) as u8 } else { 0xFF };
    }
}

fn fill(pixels: &mut [u8], pitch: usize, c: Clip, rect: Clip, color: u32) {
    let (x0, y0, x1, y1) =
        (rect.left.max(c.left), rect.top.max(c.top), rect.right.min(c.right), rect.bottom.min(c.bottom));
    for y in y0..y1 {
        let row = y as usize * pitch;
        for x in x0..x1 {
            let off = row + x as usize * 4;
            let px: &mut [u8; 4] = (&mut pixels[off..off + 4]).try_into().unwrap();
            blend(px, color, 255, false);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_glyph(
    f: &PlatFont,
    g: &Glyph,
    pixels: &mut [u8],
    pitch: usize,
    premultiplied: bool,
    c: Clip,
    at: (i32, i32),
    color: u32,
) {
    let (at_x, at_y) = at;
    for gy in 0..g.height {
        let y = at_y + g.y0 + gy;
        if y < c.top || y >= c.bottom {
            continue;
        }
        let row = y as usize * pitch;
        for gx in 0..g.width {
            let x = at_x + g.x0 + gx;
            if x < c.left || x >= c.right {
                continue;
            }
            let mut coverage = g.coverage[gy as usize * g.width as usize + gx as usize] as i32;
            if !f.antialiased {
                coverage = if coverage >= 128 { 255 } else { 0 };
            }
            if coverage != 0 {
                let off = row + x as usize * 4;
                let px: &mut [u8; 4] = (&mut pixels[off..off + 4]).try_into().unwrap();
                blend(px, color, coverage, premultiplied);
            }
        }
    }
}

/// Draws `text` into a writable BGRA pixel slice (`height` rows of `pitch` bytes).
#[allow(clippy::too_many_arguments)]
pub fn draw_into(
    font: &PlatFont,
    text: &[u8],
    x: i32,
    y: i32,
    color: u32,
    opaque: bool,
    background: u32,
    clip: Option<PlatFontRect>,
    pixels: &mut [u8],
    pitch: usize,
    width: i32,
    height: i32,
    flags: u32,
) {
    let mut c = Clip { left: 0, top: 0, right: width, bottom: height };
    if let Some(r) = clip {
        c.left = c.left.max(r.left);
        c.top = c.top.max(r.top);
        c.right = c.right.min(r.right);
        c.bottom = c.bottom.min(r.bottom);
    }
    if c.left >= c.right || c.top >= c.bottom || pitch == 0 {
        return;
    }
    let premultiplied = flags & TARGET_PREMULTIPLIED != 0;
    let text_width = font.measure(text);
    if opaque {
        fill(
            pixels,
            pitch,
            c,
            Clip { left: x, top: y, right: x + text_width, bottom: y + font.metrics.height },
            background,
        );
    }
    let baseline = y + font.metrics.ascent;
    let mut pen = x;
    for (_, cp, _) in utf8::chars(text) {
        font.with_glyph(cp, |g| {
            if g.width != 0 {
                draw_glyph(font, g, pixels, pitch, premultiplied, c, (pen, baseline), color);
                if font.synthetic_bold {
                    draw_glyph(font, g, pixels, pitch, premultiplied, c, (pen + 1, baseline), color);
                }
            }
            pen += g.advance;
        });
    }
    if font.underline {
        let uy = baseline + font.underline_offset;
        fill(
            pixels,
            pitch,
            c,
            Clip { left: x, top: uy, right: x + text_width, bottom: uy + font.underline_thickness },
            color,
        );
    }
}

// ---- the C functions (platform/PlatFont.h)

include!(concat!(env!("OUT_DIR"), "/builtin_fonts.rs"));

/// The built-in Liberation Sans faces (regular, bold): the game's Tahoma, for the iced UI
/// (docs/progress/iced-migration-plan.md).
pub fn builtin_sans() -> [&'static [u8]; 2] {
    let f = builtin_faces();
    [f[0], f[1]]
}

/// The built-in Liberation Serif faces (regular, bold): the game's Times New Roman (the menus' titles), for the iced UI.
pub fn builtin_serif() -> [&'static [u8]; 2] {
    let f = builtin_faces();
    [f[4], f[5]]
}

/// The twelve built-in faces (sans, serif, mono; regular, bold, italic, bold italic), blank under the test switch
/// `EE_TEST_BLANK_GLYPHS` (`blank_glyphs.rs`).
fn builtin_faces() -> [&'static [u8]; 12] {
    static BLANK: std::sync::OnceLock<[&'static [u8]; 12]> = std::sync::OnceLock::new();
    super::blank_glyphs::faces(
        [
            K_SANS_REGULAR,
            K_SANS_BOLD,
            K_SANS_ITALIC,
            K_SANS_BOLD_ITALIC,
            K_SERIF_REGULAR,
            K_SERIF_BOLD,
            K_SERIF_ITALIC,
            K_SERIF_BOLD_ITALIC,
            K_MONO_REGULAR,
            K_MONO_BOLD,
            K_MONO_ITALIC,
            K_MONO_BOLD_ITALIC,
        ],
        &BLANK,
    )
}

/// Registers the twelve Liberation Sans/Serif/Mono faces built into the binary (Arial, Times New Roman, Courier New,
/// each in its four styles, plus Tahoma and MS Sans Serif aliased to Arial). Replaces `src/Platform/Common/PlatFontData.c`.
#[allow(non_snake_case)]
pub fn PlatFontRegisterBuiltIn() -> c_int {
    let names: [&[u8]; 3] = [b"Arial", b"Times New Roman", b"Courier New"];
    let mut reg = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let mut ok = 1;
    for (i, data) in builtin_faces().into_iter().enumerate() {
        let (face, bold, italic) = (names[i / 4], i % 2 == 1, i % 4 >= 2);
        if !reg.register(face, bold, italic, data) {
            ok = 0;
        }
    }
    reg.alias(b"Tahoma", b"Arial");
    reg.alias(b"MS Sans Serif", b"Arial");
    ok
}

/// # Safety
/// `face` and `data` as the C header documents; `data` stays valid while fonts of the face exist.
#[allow(non_snake_case)]
pub unsafe fn PlatFontRegister(
    face: *const c_char,
    bold: c_int,
    italic: c_int,
    data: *const c_void,
    size: u32,
) -> c_int {
    if face.is_null() || data.is_null() || size < 12 {
        return 0;
    }
    let data: &'static [u8] = std::slice::from_raw_parts(data as *const u8, size as usize);
    let ok =
        REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).register(c_text::bytes(face), bold != 0, italic != 0, data);
    i32::from(ok)
}

/// Creates a font from the registered faces (safe wrapper over `REGISTRY` + `create`).
pub fn create_font(
    face_name: &[u8],
    height: i32,
    bold: bool,
    italic: bool,
    underline: bool,
    antialiased: bool,
) -> Option<Box<PlatFont>> {
    let registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    create(
        &registry,
        face_name,
        height,
        i32::from(bold),
        i32::from(italic),
        i32::from(underline),
        i32::from(antialiased),
    )
}

/// # Safety
/// `face` is NULL or a NUL-terminated string.
#[allow(non_snake_case)]
pub unsafe fn PlatFontCreate(
    face: *const c_char,
    height: i32,
    bold: c_int,
    italic: c_int,
    underline: c_int,
    antialiased: c_int,
) -> *mut PlatFont {
    let name = c_text::bytes(face);
    let font = {
        let registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
        create(&registry, name, height, bold, italic, underline, antialiased)
    };
    font.map_or(std::ptr::null_mut(), Box::into_raw)
}

/// # Safety
/// `font` is NULL or came from `PlatFontCreate` and has not been destroyed.
#[allow(non_snake_case)]
pub unsafe fn PlatFontDestroy(font: *mut PlatFont) {
    if !font.is_null() {
        drop(Box::from_raw(font));
    }
}

/// # Safety
/// `font` is NULL or a live font.
#[allow(non_snake_case)]
pub unsafe fn PlatFontScaled(font: *const PlatFont, scale: f32) -> *const PlatFont {
    if font.is_null() {
        return font;
    }
    let registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    (*font).scaled(&registry, scale)
}

/// # Safety
/// `font` is live, `out` writable.
#[allow(non_snake_case)]
pub unsafe fn PlatFontGetMetrics(font: *const PlatFont, out: *mut PlatFontMetrics) {
    *out = (*font).metrics;
}

/// # Safety
/// `text` holds `length` bytes.
#[allow(non_snake_case)]
pub unsafe fn PlatFontMeasure(font: *const PlatFont, text: *const c_char, length: u32) -> i32 {
    if length == 0 {
        return 0;
    }
    (*font).measure(std::slice::from_raw_parts(text.cast::<u8>(), length as usize))
}

/// # Safety
/// As `draw`; `clip` may be NULL.
#[allow(non_snake_case, clippy::too_many_arguments)]
pub unsafe fn PlatFontDraw(
    font: *const PlatFont,
    text: *const c_char,
    length: u32,
    x: i32,
    y: i32,
    color: u32,
    opaque: c_int,
    background: u32,
    clip: *const PlatFontRect,
    target: *const PlatFontTarget,
) {
    let bytes: &[u8] = if length == 0 { &[] } else { std::slice::from_raw_parts(text.cast::<u8>(), length as usize) };
    let clip = if clip.is_null() { None } else { Some(*clip) };
    let target = &*target;
    if target.pixels.is_null() || target.pitch <= 0 || target.height <= 0 {
        return;
    }
    let pitch = target.pitch as usize;
    let total_bytes = (target.height as usize).saturating_mul(pitch);
    let pixels = std::slice::from_raw_parts_mut(target.pixels.cast::<u8>(), total_bytes);
    draw_into(
        &*font,
        bytes,
        x,
        y,
        color,
        opaque != 0,
        background,
        clip,
        pixels,
        pitch,
        target.width,
        target.height,
        target.flags,
    );
}

#[cfg(test)]
#[path = "font_tests.rs"]
mod tests;
