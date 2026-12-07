//! WONGUI's font on the platform layer as a whole Rust object (R6 WON round 40): the C++ `PlatGUIFont`
//! (WONLobbyPlatform.h), MSFont's replacement, over the platform layer's fonts (ee_plat_ui's `PlatFont`). The face,
//! size and style of the font's descriptor, the font made from them (the point size as GDI's character height at
//! 96 dpi, small sizes without smoothing as GDI drew them at DEFAULT_QUALITY), its metrics, the copy rasterised at
//! a surface's pixel scale (smoothed: there are pixels enough for it; the last one is kept), the string and
//! character widths and the drawing of part of a string into a surface within its clip.
//!
//! An underlined font's underline was drawn by MSFont as a line just above the descent through the context's
//! Graphics: the Rust answers the line and the C++ shell draws it with the Graphics' DrawLineHook. The text is
//! the GUI's wide characters, made UTF-8 for the platform fonts (decision D6) by the platform layer's own
//! conversion.

use std::ffi::{c_char, c_void};
use std::sync::{Arc, Mutex};

use ee_base::plat_core::string::{PlatWideToUtf8, WChar};
use ee_base::plat_ui::font::{
    PlatFont, PlatFontCreate, PlatFontDestroy, PlatFontDraw, PlatFontGetMetrics, PlatFontMeasure, PlatFontMetrics,
    PlatFontRect, PlatFontTarget,
};

use crate::platgfx::pixels;
use crate::surface::{EeWonSurface, EeWonSurfaceField as F};

/// `FontStyle_Bold`, `FontStyle_Italic`, `FontStyle_Underline`.
const BOLD: i32 = 1;
const ITALIC: i32 = 2;
const UNDERLINE: i32 = 4;

/// The lobby's text as GDI drew it at DEFAULT_QUALITY: small sizes without smoothing.
const ANTIALIASED: i32 = 0;

/// MulDiv: `a * b / c` rounded half away from zero.
pub(crate) fn mul_div_round(a: i32, b: i32, c: i32) -> i32 {
    let p = a as i64 * b as i64;
    let half = (c / 2) as i64;
    ((if p >= 0 { p + half } else { p - half }) / c as i64) as i32
}

/// Wide text as UTF-8 (`PlatGUIToUtf8`).
pub(crate) fn to_utf8(text: &[WChar]) -> Vec<u8> {
    if text.is_empty() {
        return Vec::new();
    }
    // SAFETY: `text` holds its units; a null output asks for the length
    let n = unsafe { PlatWideToUtf8(text.as_ptr(), text.len() as u32, std::ptr::null_mut(), 0) };
    let mut out = vec![0u8; n as usize];
    if n != 0 {
        // SAFETY: `out` holds n bytes
        unsafe { PlatWideToUtf8(text.as_ptr(), text.len() as u32, out.as_mut_ptr() as *mut c_char, n) };
    }
    out
}

/// The Rust PlatGUIFont.
pub struct EeWonPlatFont {
    /// The descriptor's face, NUL-terminated.
    face: Vec<u8>,
    size: i32,
    style: i32,
    font: usize,
    scaled: usize,
    scaled_scale: f32,
    height: i32,
    ascent: i32,
    descent: i32,
}

/// Shared reference to a platform font (`Arc<Mutex<EeWonPlatFont>>`).
#[derive(Clone)]
pub struct PlatFontRef(Arc<Mutex<EeWonPlatFont>>);

impl PlatFontRef {
    /// Creates a new platform font for `(face, size, style)`.
    pub fn new(face: &[u8], size: i32, style: i32) -> Self {
        Self(Arc::new(Mutex::new(EeWonPlatFont::new(face, size, style))))
    }

    /// `GetHeight()` (0), `GetAscent()` (1), `GetDescent()` (2).
    pub fn metric(&self, which: i32) -> i32 {
        let f = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match which {
            0 => f.height(),
            1 => f.ascent(),
            _ => f.descent(),
        }
    }

    /// `GetStringWidth` over a slice of wide characters.
    pub fn width(&self, text: &[WChar]) -> i32 {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).width(text)
    }

    /// `GetStringWidth` over `len` raw wide characters at `text`.
    ///
    /// # Safety
    /// `text` holds `len` units (or is null with `len == 0`).
    pub unsafe fn width_raw(&self, text: *const c_void, len: u16) -> i32 {
        // SAFETY: the contract
        self.width(unsafe { units(text, len) })
    }

    /// `GetCharacterWidth(inChar)`: the width of the one unit `(wchar_t)inChar`.
    pub fn char_width(&self, ch: i32) -> i32 {
        self.width(&[ch as WChar])
    }

    /// `DrawString`: draws into `s` (if non-null) and returns `Some([x1, ly, x2])` when underlined with `graphics`.
    ///
    /// # Safety
    /// `s` is null or a live surface; `text` holds `len` units.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn draw_raw(
        &self,
        s: *mut EeWonSurface,
        scale: f32,
        graphics: bool,
        color: u32,
        text: *const c_void,
        len: u16,
        x: i32,
        y: i32,
    ) -> Option<[i32; 3]> {
        let mut f = self.0.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: the contract
        let t = unsafe { units(text, len) };
        let k = if scale > 0.0 { scale } else { 1.0 };
        if !s.is_null() {
            // SAFETY: the contract
            f.draw(unsafe { &mut *s }, k, color, t, x, y);
        }
        if !graphics {
            return None;
        }
        f.underline(t, x, y).map(|(x1, ly, x2)| [x1, ly, x2])
    }
}

fn create(face: &[u8], height: i32, style: i32, antialiased: i32) -> *mut PlatFont {
    // SAFETY: `face` is NUL-terminated
    unsafe {
        PlatFontCreate(
            face.as_ptr() as *const c_char,
            height,
            i32::from(style & BOLD != 0),
            i32::from(style & ITALIC != 0),
            0,
            antialiased,
        )
    }
}

impl EeWonPlatFont {
    /// The constructor: the font of the descriptor and its metrics (zero without a font).
    pub fn new(face: &[u8], size: i32, style: i32) -> Self {
        let end = face.iter().position(|&b| b == 0).unwrap_or(face.len());
        let mut f = face[..end].to_vec();
        f.push(0);
        let font = create(&f, -mul_div_round(size, 96, 72), style, ANTIALIASED);
        let mut m = PlatFontMetrics::default();
        if !font.is_null() {
            // SAFETY: a live font
            unsafe { PlatFontGetMetrics(font, &mut m) };
        }
        EeWonPlatFont {
            face: f,
            size,
            style,
            font: font as usize,
            scaled: 0,
            scaled_scale: 0.0,
            height: m.height,
            ascent: m.ascent,
            descent: m.descent,
        }
    }

    pub fn height(&self) -> i32 {
        self.height
    }
    pub fn ascent(&self) -> i32 {
        self.ascent
    }
    pub fn descent(&self) -> i32 {
        self.descent
    }

    /// `FontForScale`: the logical font at 1, else the same request with the character height times the scale,
    /// smoothed (the last one is kept; the logical font when it cannot be made).
    pub fn for_scale(&mut self, scale: f32) -> *const PlatFont {
        if scale == 1.0 || self.font == 0 {
            return self.font as *const PlatFont;
        }
        if self.scaled != 0 && self.scaled_scale == scale {
            return self.scaled as *const PlatFont;
        }
        if self.scaled != 0 {
            // SAFETY: ours
            unsafe { PlatFontDestroy(self.scaled as *mut PlatFont) };
        }
        let h = -((mul_div_round(self.size, 96, 72) as f32 * scale + 0.5).floor() as i32);
        self.scaled = create(&self.face, h, self.style, 1) as usize;
        self.scaled_scale = scale;
        if self.scaled == 0 {
            self.font as *const PlatFont
        } else {
            self.scaled as *const PlatFont
        }
    }

    /// `GetStringWidth`: the pixel width of the text (0 when empty).
    pub fn width(&self, text: &[WChar]) -> i32 {
        if text.is_empty() || self.font == 0 {
            return 0;
        }
        let b = to_utf8(text);
        // SAFETY: a live font and the bytes
        unsafe { PlatFontMeasure(self.font as *const PlatFont, b.as_ptr() as *const c_char, b.len() as u32) }
    }

    /// `DrawString`'s text: the cell's top-left at the logical point's pixel, in `color`, within the surface's clip.
    pub fn draw(&mut self, s: &mut EeWonSurface, scale: f32, color: u32, text: &[WChar], x: i32, y: i32) {
        if s.pixels().is_null() || self.font == 0 || text.is_empty() {
            return;
        }
        let bytes = to_utf8(text);
        let target = PlatFontTarget {
            pixels: s.pixels(),
            pitch: s.field(F::BytesPerRow),
            width: s.field(F::Width),
            height: s.field(F::Height),
            flags: 0,
            scale: 0.0,
        };
        let clip = PlatFontRect {
            left: s.field(F::ClipX1),
            top: s.field(F::ClipY1),
            right: s.field(F::ClipX2).wrapping_add(1),
            bottom: s.field(F::ClipY2).wrapping_add(1),
        };
        if clip.right > clip.left && clip.bottom > clip.top {
            let font = self.for_scale(scale);
            // SAFETY: a live font, the bytes, the surface's pixels as the target
            unsafe {
                PlatFontDraw(
                    font,
                    bytes.as_ptr() as *const c_char,
                    bytes.len() as u32,
                    pixels(x, scale),
                    pixels(y, scale),
                    color,
                    0,
                    0,
                    &clip,
                    &target,
                )
            };
        }
    }

    /// The underline MSFont drew for an underlined font (a line just above the descent, as wide as the text):
    /// (x1, y, x2), or None.
    pub fn underline(&self, text: &[WChar], x: i32, y: i32) -> Option<(i32, i32, i32)> {
        if self.style & UNDERLINE == 0 {
            return None;
        }
        let d = self.descent;
        let m = if d < 3 {
            0
        } else if d == 3 {
            1
        } else {
            d >> 1
        };
        let ly = y.wrapping_add(self.height).wrapping_sub(m).wrapping_sub(1);
        Some((x, ly, x.wrapping_add(self.width(text))))
    }
}

impl Drop for EeWonPlatFont {
    fn drop(&mut self) {
        // SAFETY: ours (null is a no-op)
        unsafe {
            PlatFontDestroy(self.scaled as *mut PlatFont);
            PlatFontDestroy(self.font as *mut PlatFont);
        }
    }
}

/// The text at `text` (`len` wide characters; null with 0).
///
/// # Safety
/// `text` holds `len` units.
unsafe fn units<'a>(text: *const c_void, len: u16) -> &'a [WChar] {
    if text.is_null() || len == 0 {
        &[]
    } else {
        // SAFETY: the contract
        unsafe { std::slice::from_raw_parts(text as *const WChar, len as usize) }
    }
}

/// The kind of a Rust-made `Font` (R6 WON round 52: the game's `new Font(context, descriptor)`).
pub const EE_WON_RC_FONT: u32 = ee_won_net::rckind::EeWonRcKind::Font.raw();

/// A Rust-made `Font`: RefCount's head, the descriptor (its face's bytes, the style and the size) and the platform
/// font, as the C++ view lays them out (`mFace`, `mFaceLen`, `mStyle`, `mSize`, `mRust`).
#[repr(C)]
pub struct EeWonMadeFont {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    face: *mut u8,
    face_len: usize,
    pub style: i32,
    pub size: i32,
    pub rust: PlatFontRef,
}
const _: () = assert!(
    std::mem::offset_of!(EeWonMadeFont, rust) == crate::records::EE_WON_FONT_RUST_AT
        && std::mem::offset_of!(EeWonMadeFont, style) == crate::records::EE_WON_FONT_STYLE_AT
);

/// Returns a cloned [`PlatFontRef`] from a live `EeWonMadeFont` pointer (`0` -> `None`).
pub fn made_plat_font(font: isize) -> Option<PlatFontRef> {
    if font == 0 {
        return None;
    }
    // SAFETY: `font` is a live `EeWonMadeFont*`
    Some(unsafe { &*(font as *const EeWonMadeFont) }.rust.clone())
}

impl EeWonMadeFont {
    /// The descriptor's face.
    pub fn face(&self) -> &[u8] {
        if self.face.is_null() {
            &[]
        } else {
            // SAFETY: the font's own bytes
            unsafe { std::slice::from_raw_parts(self.face, self.face_len) }
        }
    }
}

/// `new Font(context, FontDescriptor(face, style, size))`: the platform font of that descriptor, no reference yet
/// (the context was never used).
pub(crate) fn new_font(face: &[u8], style: i32, size: i32) -> isize {
    let rust = PlatFontRef::new(face, size, style);
    let bytes: Box<[u8]> = face.into();
    let face_len = bytes.len();
    let face = Box::into_raw(bytes) as *mut u8;
    Box::into_raw(Box::new(EeWonMadeFont {
        vtable: std::ptr::null(),
        refs: 0,
        kind: EE_WON_RC_FONT,
        face,
        face_len,
        style,
        size,
        rust,
    })) as isize
}

/// The game's font `f` (a Rust-made `Font*`), None for 0.
///
/// # Safety
/// `f` is 0 or a live font made by [`new_font`].
pub(crate) unsafe fn made_font<'a>(f: isize) -> Option<&'a EeWonMadeFont> {
    // SAFETY: the contract
    (f != 0).then(|| unsafe { &*(f as *const EeWonMadeFont) })
}

/// A Rust-made font freed at its last reference (`~Font`: its platform font, then the descriptor).
///
/// # Safety
/// `p` came from [`new_font`] and is not used again.
pub(crate) unsafe fn free_font(p: *mut c_void) {
    // SAFETY: the contract: made by Box
    let f = unsafe { Box::from_raw(p as *mut EeWonMadeFont) };
    if !f.face.is_null() {
        // SAFETY: the font's own face, made by Box
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(f.face, f.face_len)) });
    }
}

#[cfg(test)]
#[path = "platfont_tests.rs"]
mod tests;
