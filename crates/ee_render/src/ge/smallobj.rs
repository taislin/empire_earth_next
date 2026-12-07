//! `GEMaterial`, `GEFont`, `GEText` and `GEWindow` as whole Rust objects (R4.3, sixteenth part): every member of
//! GEMaterial.cpp, GEFont.cpp, GEText.cpp and GEWindow.cpp and of their headers' inline members.
//!
//! As `prim.rs`: the C++ classes stay the types the models, the UI and the renderer use; their only member is the
//! object and their methods are one-line forwarders. A material and a font keep their `UReferenceCounter` base (the
//! count stays C++). The calls the originals made on other objects are one host's operations (`EeGeObjOp`,
//! `GEObjectHost` in GEBitmap.cpp), in the original's order, where they cross into C++: making and deleting the
//! `UString`s and `UWideString`s they held by value, releasing the textures, fonts and font bitmaps they referenced
//! (a release may delete), the platform's fonts and windows. The strings' reads, assignments and comparisons, the
//! references taken and a font's object are read in place (`cppobj.rs`, R4.3 part 17). The text extent is
//! `font_ffi.rs`'s.

use std::ffi::c_void;

use crate::ge::cppobj;
use crate::ge::font_ffi::{ee_ge_text_extent, GeTextOps};
use ee_base::math::types::{Ge2DPoint, GeRectangle};

/// The calls the four classes make on other objects.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeObjOp {
    /// `new UString` -> the string.
    StrNew = 1,
    /// `new UString(*a)` -> the string.
    StrCopy,
    /// `delete obj` (a `UString`).
    StrDelete,
    /// `new UWideString(a)` (a capacity in characters) -> the string.
    WStrNew,
    /// `delete obj` (a `UWideString`).
    WStrDelete,
    /// `obj->Dereference()` (a `GETexture`: its own).
    TexDereference,
    /// `obj->Dereference()` (a `UReferenceCounter`).
    RefDereference,
    /// `PlatFontCreate(obj, a, b & 1, (b >> 1) & 1, (b >> 2) & 1, (b >> 3) & 1)` (face, height, bold, italic,
    /// underline, antialiased) -> the font or NULL.
    PlatFontCreate,
    /// `PlatFontDestroy(obj)`.
    PlatFontDestroy,
    /// `PlatFontGetMetrics(obj, ...)`'s `mHeight`.
    PlatFontHeight,
    /// The platform's text functions (`GeTextOps`: `font_ffi::platform_text_ops`).
    TextOps,
    /// `PlatWindowDestroy(obj)`.
    PlatWindowDestroy,
    /// `PlatWindowSetSize(obj, a, b)`.
    PlatWindowSetSize,
    /// `PlatWindowGetPosition(obj, a, b)` (`int32_t*` outputs).
    PlatWindowPosition,
}

/// The C++ host: `owner` is the C++ object making the call.
pub type EeGeObjHostFn = unsafe fn(owner: *mut c_void, op: EeGeObjOp, obj: *mut c_void, a: isize, b: isize) -> isize;

/// A host and the C++ object it serves.
#[derive(Clone, Copy)]
struct Host {
    host: EeGeObjHostFn,
    owner: usize,
}

impl Host {
    /// # Safety
    /// The operation's arguments are as `EeGeObjOp` describes.
    unsafe fn op(self, op: EeGeObjOp, obj: usize, a: isize, b: isize) -> isize {
        #[cfg(not(test))]
        if let Some(r) = platform_op(op, obj, a, b) {
            return r;
        }
        (self.host)(self.owner as *mut c_void, op, obj as *mut c_void, a, b)
    }
}

/// The platform font, text and window calls (`PlatFontCreate`, `PlatFontDestroy`, `PlatFontGetMetrics`' height, the
/// text functions' table, `PlatWindowDestroy`, `PlatWindowSetSize`, `PlatWindowGetPosition`: ee_base, Rust since the
/// platform layer moved) and the objects' strings' news and deletes (cppobj.rs `owned`) made here rather than
/// through the C++ host; a test's fake host answers them instead.
///
/// # Safety
/// The operation's arguments are as `EeGeObjOp` describes.
// platform/PlatWindow.h (ee_base plat_sdl)
/// cbindgen:ignore
#[cfg(not(test))]
mod plat_window {

    pub(crate) use ee_base::plat_sdl::exports::PlatWindowDestroy;
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowGetPosition;
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowSetSize;
}

#[cfg(not(test))]
unsafe fn platform_op(op: EeGeObjOp, obj: usize, a: isize, b: isize) -> Option<isize> {
    use ee_base::plat_ui::font::{PlatFont, PlatFontCreate, PlatFontDestroy, PlatFontGetMetrics, PlatFontMetrics};
    Some(match op {
        EeGeObjOp::PlatFontCreate => {
            let flag = |bit: isize| ((b >> bit) & 1) as std::ffi::c_int;
            let face = obj as *const std::ffi::c_char;
            PlatFontCreate(face, a as i32, flag(0), flag(1), flag(2), flag(3)) as isize
        }
        EeGeObjOp::PlatFontDestroy => {
            PlatFontDestroy(obj as *mut PlatFont);
            0
        }
        EeGeObjOp::PlatFontHeight => {
            let mut metrics: PlatFontMetrics = std::mem::zeroed();
            PlatFontGetMetrics(obj as *const PlatFont, &mut metrics);
            metrics.height as isize
        }
        EeGeObjOp::TextOps => crate::ge::font_ffi::platform_text_ops() as isize,
        EeGeObjOp::PlatWindowDestroy => {
            plat_window::PlatWindowDestroy(obj as *mut _);
            0
        }
        EeGeObjOp::PlatWindowSetSize => {
            plat_window::PlatWindowSetSize(obj as *mut _, a as i32, b as i32);
            0
        }
        EeGeObjOp::PlatWindowPosition => {
            plat_window::PlatWindowGetPosition(obj as *mut _, a as *mut i32, b as *mut i32);
            0
        }
        // the objects' own strings (cppobj.rs `owned`; were the C++ host's news and deletes)
        EeGeObjOp::StrNew => cppobj::owned::str_new() as isize,
        EeGeObjOp::StrCopy => cppobj::owned::str_new_copy(a as usize) as isize,
        EeGeObjOp::StrDelete => {
            cppobj::owned::str_delete(obj);
            0
        }
        EeGeObjOp::WStrNew => cppobj::owned::wstr_new(a as u32) as isize,
        EeGeObjOp::WStrDelete => {
            cppobj::owned::wstr_delete(obj);
            0
        }
        _ => return None,
    })
}

// ---- GEMaterial

/// A material's unsigned fields (`ee_ge_mat_get` / `ee_ge_mat_set`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeMatField {
    /// `GetLODCount` (read only).
    LodCount = 1,
    /// `Get/SetPolygonStartingIndex(lod)`.
    PolygonStart,
    /// `Get/SetPolygonRangeLength(lod)`.
    PolygonLength,
    /// `Get/SetTextureIndex`.
    TextureIndex,
    /// `Get/SetVertexStartingIndex`.
    VertexStart,
    /// `Get/SetVertexRangeLength`.
    VertexLength,
    /// The screens (`mScreenCount`, read only: the store gate's digest).
    ScreenCount,
}

/// The material.
pub struct EeGeMat {
    host: Host,
    /// `mName` (a C++ `UString`).
    name: usize,
    /// `mColor` (red, green, blue: `GEColor`'s layout).
    color: [f32; 3],
    /// `mTextures`, one per screen (referenced).
    textures: Vec<usize>,
    /// `mPolygonStartingIndices`, one per level of detail.
    polygon_starts: Vec<u32>,
    /// `mPolygonRangeLengths`.
    polygon_lengths: Vec<u32>,
    vertex_start: u32,
    vertex_length: u32,
    texture_index: u32,
    /// `mOpacity`.
    opacity: f32,
}

/// `GEMaterial(screens, lods)`: the name, a white colour, empty texture slots, opacity 1, texture index 0. The
/// original left the polygon ranges and the vertex range uninitialized (`new unsigned long[]`): here they are 0.
///
/// # Safety
/// `host` serves `owner` until `ee_ge_mat_destroy`.
pub unsafe fn ee_ge_mat_new(host: EeGeObjHostFn, owner: *mut c_void, screens: u32, lods: u32) -> *mut EeGeMat {
    let host = Host { host, owner: owner as usize };
    let name = host.op(EeGeObjOp::StrNew, 0, 0, 0) as usize;
    Box::into_raw(Box::new(EeGeMat {
        host,
        name,
        color: [1.0; 3],
        textures: vec![0; screens as usize],
        polygon_starts: vec![0; lods as usize],
        polygon_lengths: vec![0; lods as usize],
        vertex_start: 0,
        vertex_length: 0,
        texture_index: 0,
        opacity: 1.0,
    }))
}

/// `~GEMaterial`: every screen's texture released, then the name.
///
/// # Safety
/// `p` is from `ee_ge_mat_new`; it is not used again.
pub unsafe fn ee_ge_mat_destroy(p: *mut EeGeMat) {
    let m = Box::from_raw(p);
    for &texture in &m.textures {
        if texture != 0 {
            m.host.op(EeGeObjOp::TexDereference, texture, 0, 0);
        }
    }
    m.host.op(EeGeObjOp::StrDelete, m.name, 0, 0);
}

/// `SetTexture(texture, screen)`: the old texture released, the new one referenced.
///
/// # Safety
/// `p` is live; `texture` is a texture or NULL; `screen` is one of its screens.
pub unsafe fn ee_ge_mat_set_texture(p: *mut EeGeMat, texture: *mut c_void, screen: u32) {
    let host = (*p).host;
    let textures: &Vec<usize> = &(*p).textures;
    let Some(&old) = textures.get(screen as usize) else { return };
    if old != 0 {
        host.op(EeGeObjOp::TexDereference, old, 0, 0);
    }
    let textures: &mut Vec<usize> = &mut (*p).textures;
    textures[screen as usize] = texture as usize;
    if !texture.is_null() {
        cppobj::reference(texture as usize);
    }
}

/// `GetTexture(screen)` (NULL past the screens: the original read past its array).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mat_texture(p: *const EeGeMat, screen: u32) -> *mut c_void {
    (&*p).textures.get(screen as usize).copied().unwrap_or(0) as *mut c_void
}

/// `GetName()`: the C++ `UString`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mat_name(p: *const EeGeMat) -> *mut c_void {
    (*p).name as *mut c_void
}

/// `SetName(name)`.
///
/// # Safety
/// `p` is live; `name` is a `UString`.
pub unsafe fn ee_ge_mat_set_name(p: *mut EeGeMat, name: *const c_void) {
    cppobj::str_assign((*p).name, name as usize)
}

/// `GetColor()`: the colour inside the object (`GEColor`'s layout).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mat_color(p: *mut EeGeMat) -> *mut f32 {
    (*p).color.as_mut_ptr()
}

/// `GetOpacity()`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mat_opacity(p: *const EeGeMat) -> f32 {
    (*p).opacity
}

/// `SetOpacity(opacity)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mat_set_opacity(p: *mut EeGeMat, opacity: f32) {
    (*p).opacity = opacity
}

/// One unsigned field (`lod` for the polygon ranges; 0 past the levels: the original read past its arrays).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mat_get(p: *const EeGeMat, field: EeGeMatField, lod: u32) -> u32 {
    let m = &*p;
    match field {
        EeGeMatField::LodCount => m.polygon_starts.len() as u32,
        EeGeMatField::PolygonStart => m.polygon_starts.get(lod as usize).copied().unwrap_or(0),
        EeGeMatField::PolygonLength => m.polygon_lengths.get(lod as usize).copied().unwrap_or(0),
        EeGeMatField::TextureIndex => m.texture_index,
        EeGeMatField::VertexStart => m.vertex_start,
        EeGeMatField::VertexLength => m.vertex_length,
        EeGeMatField::ScreenCount => m.textures.len() as u32,
    }
}

/// Sets one unsigned field (a level past the arrays is ignored: the original wrote past them).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mat_set(p: *mut EeGeMat, field: EeGeMatField, lod: u32, value: u32) {
    let m = &mut *p;
    let slot = match field {
        EeGeMatField::LodCount | EeGeMatField::ScreenCount => return,
        EeGeMatField::PolygonStart => m.polygon_starts.get_mut(lod as usize),
        EeGeMatField::PolygonLength => m.polygon_lengths.get_mut(lod as usize),
        EeGeMatField::TextureIndex => Some(&mut m.texture_index),
        EeGeMatField::VertexStart => Some(&mut m.vertex_start),
        EeGeMatField::VertexLength => Some(&mut m.vertex_length),
    };
    if let Some(slot) = slot {
        *slot = value;
    }
}

/// `SizeOf()`: the original object (`object`, the C++'s size of its old layout), its name, texture slots and
/// per-level polygon ranges (`texture.rs`'s `material_size_of`).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mat_size_of(p: *const EeGeMat, object: usize, string: usize, pointer: usize, ulong: usize) -> u32 {
    let m = &*p;
    let name_size = cppobj::str_size_of(m.name);
    crate::ge::texture::material_size_of(
        object,
        string,
        name_size,
        m.textures.len() as u32,
        pointer,
        m.polygon_starts.len() as u32,
        ulong,
    )
}

// ---- GEFont

/// A font's unsigned fields (`ee_ge_font_value`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeFontValue {
    /// `GetFontQuality`.
    Quality = 1,
    /// `GetFontSize`.
    Size,
    /// `GetFontStyle`.
    Style,
    /// `GetHeight` (the platform font's cell, 0 without one).
    Height,
}

/// The font.
pub struct EeGeFont {
    host: Host,
    /// `mName` (a C++ `UString`).
    name: usize,
    /// `mFont` (a `PlatFont*`, NULL when none was made).
    font: usize,
    quality: u32,
    style: u32,
    /// `mFontBitmap` (referenced).
    bitmap: usize,
    size: u32,
    height: i32,
}

/// `GEFont(name, size, style, quality)`: the name copied, the platform font made (height `-size`; bold, italic and
/// underline from the style's bits 0-2; antialiased only for quality 2) and its cell height read.
///
/// # Safety
/// `host` serves `owner` until `ee_ge_font_destroy`; `name` is a `UString`.
pub unsafe fn ee_ge_font_new(
    host: EeGeObjHostFn,
    owner: *mut c_void,
    name: *const c_void,
    size: u32,
    style: u32,
    quality: u32,
) -> *mut EeGeFont {
    let host = Host { host, owner: owner as usize };
    let name = host.op(EeGeObjOp::StrCopy, 0, name as isize, 0) as usize;
    let face = cppobj::str_text(name) as usize;
    let flags = (style & 1) | (((style >> 1) & 1) << 1) | (((style >> 2) & 1) << 2) | ((quality == 2) as u32) << 3;
    let height = (size as i32).wrapping_neg();
    let font = host.op(EeGeObjOp::PlatFontCreate, face, height as isize, flags as isize) as usize;
    let mut cell: i32 = 0;
    if font != 0 {
        cell = host.op(EeGeObjOp::PlatFontHeight, font, 0, 0) as i32;
    }
    Box::into_raw(Box::new(EeGeFont { host, name, font, quality, style, bitmap: 0, size, height: cell }))
}

/// `~GEFont`: the platform font destroyed, the font bitmap released, then the name.
///
/// # Safety
/// `p` is from `ee_ge_font_new`; it is not used again.
pub unsafe fn ee_ge_font_destroy(p: *mut EeGeFont) {
    let f = Box::from_raw(p);
    f.host.op(EeGeObjOp::PlatFontDestroy, f.font, 0, 0);
    if f.bitmap != 0 {
        f.host.op(EeGeObjOp::RefDereference, f.bitmap, 0, 0);
    }
    f.host.op(EeGeObjOp::StrDelete, f.name, 0, 0);
}

/// `CompareFont(name, style, quality, size)`: the quality, style and size, then the name.
///
/// # Safety
/// `p` is live; `name` is a `UString`.
pub unsafe fn ee_ge_font_compare(p: *const EeGeFont, name: *const c_void, style: u32, quality: u32, size: u32) -> bool {
    let f = &*p;
    f.quality == quality && f.style == style && f.size == size && cppobj::str_equal(f.name, name as usize)
}

/// `SetFontBitmap(bitmap)`: stored and referenced (the old one is kept referenced, as the original did).
///
/// # Safety
/// `p` is live; `bitmap` is a font bitmap.
pub unsafe fn ee_ge_font_set_bitmap(p: *mut EeGeFont, bitmap: *mut c_void) {
    (*p).bitmap = bitmap as usize;
    cppobj::reference(bitmap as usize);
}

/// `GetFontBitmap()`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_font_bitmap(p: *const EeGeFont) -> *mut c_void {
    (*p).bitmap as *mut c_void
}

/// `GetFontName()`: the C++ `UString`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_font_name(p: *const EeGeFont) -> *const c_void {
    (*p).name as *const c_void
}

/// `GetOSFont()`: the `PlatFont*`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_font_os(p: *const EeGeFont) -> *mut c_void {
    (*p).font as *mut c_void
}

/// One unsigned field.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_font_value(p: *const EeGeFont, value: EeGeFontValue) -> i32 {
    let f = &*p;
    match value {
        EeGeFontValue::Quality => f.quality as i32,
        EeGeFontValue::Size => f.size as i32,
        EeGeFontValue::Style => f.style as i32,
        EeGeFontValue::Height => f.height,
    }
}

// ---- GEText

/// The text.
pub struct EeGeText {
    host: Host,
    location: Ge2DPoint,
    background: [f32; 3],
    foreground: [f32; 3],
    extent: GeRectangle,
    /// `mText` (a C++ `UWideString`).
    text: usize,
    /// `mFont` (a referenced `GEFont`).
    font: usize,
    alignment: u32,
    transparent: bool,
}

/// `GEText(font)`: at the origin, white on white, an empty extent, a 256-character string, the font referenced,
/// opaque, left-aligned.
///
/// # Safety
/// `host` serves `owner` until `ee_ge_text_destroy`; `font` is a `GEFont`.
pub unsafe fn ee_ge_text_new(host: EeGeObjHostFn, owner: *mut c_void, font: *mut c_void) -> *mut EeGeText {
    let host = Host { host, owner: owner as usize };
    let text = host.op(EeGeObjOp::WStrNew, 0, 0x100, 0) as usize;
    cppobj::reference(font as usize);
    Box::into_raw(Box::new(EeGeText {
        host,
        location: Ge2DPoint::default(),
        background: [1.0; 3],
        foreground: [1.0; 3],
        extent: GeRectangle::default(),
        text,
        font: font as usize,
        alignment: 0,
        transparent: false,
    }))
}

/// `~GEText`: the font released, then the string.
///
/// # Safety
/// `p` is from `ee_ge_text_new`; it is not used again.
pub unsafe fn ee_ge_text_destroy(p: *mut EeGeText) {
    let t = Box::from_raw(p);
    t.host.op(EeGeObjOp::RefDereference, t.font, 0, 0);
    t.host.op(EeGeObjOp::WStrDelete, t.text, 0, 0);
}

/// `ComputeTextExtent()`: nothing without a platform font; else the font's cell height and `ee_ge_text_extent` over
/// the text's bytes and character count.
///
/// # Safety
/// `t`'s text string and font are live.
unsafe fn compute_extent(t: &mut EeGeText) {
    let text = t.text;
    if let Some(extent) = text_measure(t, cppobj::wstr_text(text), cppobj::wstr_length(text)) {
        t.extent = extent;
    }
}

/// The extent `SetText` would give `p` for `bytes` (NUL-terminated, `characters` characters) in `p`'s font, through
/// `p`'s host; None (the text keeps its extent) for a font without its OS font. `p` itself is unchanged: a fresh
/// `GEText` of the same font measuring the same string.
///
/// # Safety
/// `p` is live; `bytes` is NUL-terminated.
pub unsafe fn text_measure(p: *const EeGeText, bytes: *const std::ffi::c_char, characters: u32) -> Option<GeRectangle> {
    let (host, font) = ((*p).host, (*p).font);
    let os = (*cppobj::counted::<EeGeFont>(font)).font;
    if os == 0 {
        return None;
    }
    let height = host.op(EeGeObjOp::PlatFontHeight, os, 0, 0) as i32;
    let ops = host.op(EeGeObjOp::TextOps, 0, 0, 0) as *const GeTextOps;
    let mut extent = GeRectangle::default();
    ee_ge_text_extent(ops, os as *const c_void, bytes, characters, height, &mut extent);
    Some(extent)
}

/// `operator=(from)`: the font released and `from`'s referenced, then the flags, the string, the extent, the colours
/// and the location.
///
/// # Safety
/// `p` and `from` are live and distinct.
pub unsafe fn ee_ge_text_assign(p: *mut EeGeText, from: *const EeGeText) {
    let dst = &mut *p;
    let src = &*from;
    dst.host.op(EeGeObjOp::RefDereference, dst.font, 0, 0);
    dst.font = src.font;
    cppobj::reference(dst.font);
    dst.transparent = src.transparent;
    dst.alignment = src.alignment;
    cppobj::wstr_assign(dst.text, src.text);
    dst.extent = src.extent;
    dst.foreground = src.foreground;
    dst.background = src.background;
    dst.location = src.location;
}

/// `SetFont(font)`: the old font released, the new one referenced, the extent measured again.
///
/// # Safety
/// `p` is live; `font` is a `GEFont`.
pub unsafe fn ee_ge_text_set_font(p: *mut EeGeText, font: *mut c_void) {
    let t = &mut *p;
    t.host.op(EeGeObjOp::RefDereference, t.font, 0, 0);
    t.font = font as usize;
    cppobj::reference(font as usize);
    compute_extent(t);
}

/// `SetText(text)`: the string assigned, the extent measured again.
///
/// # Safety
/// `p` is live; `text` is a `UWideString`.
pub unsafe fn ee_ge_text_set_text(p: *mut EeGeText, text: *const c_void) {
    let t = &mut *p;
    cppobj::wstr_assign(t.text, text as usize);
    compute_extent(t);
}

/// `SetText(UWideString(utf8))`: a temporary wide string of the UTF-8 text assigned, the extent measured again (the
/// font bitmap's cells, `fbobj.rs`).
///
/// # Safety
/// `p` is live; `utf8` is NUL-terminated.
pub(crate) unsafe fn text_set_utf8(p: *mut EeGeText, utf8: *const std::ffi::c_char) {
    let t = &mut *p;
    let bytes = std::ffi::CStr::from_ptr(utf8).to_bytes();
    let mut temp = ee_base::ustring::EeUWideString::new();
    temp.assign_bytes(bytes);
    cppobj::wstr(t.text).assign_from(&temp);
    temp.free_buffer();
    compute_extent(t);
}

/// `SetText(UWideString(text))` of a C string (the `UWideString(const char*)` constructor's temporary assigned,
/// then freed; the extent measured again): the game's Rust callers' `text->SetText(EEShimText(...))`.
///
/// # Safety
/// `p` is live; `text` is NUL-terminated.
pub unsafe fn text_set_c_string(p: *mut EeGeText, text: *const std::ffi::c_char) {
    let t = &mut *p;
    let bytes = std::ffi::CStr::from_ptr(text).to_bytes();
    let mut temp = ee_base::ustring::EeUWideString::from_bytes(bytes);
    cppobj::wstr(t.text).assign_from(&temp);
    temp.free_buffer();
    compute_extent(t);
}

/// `GetText()`: the C++ `UWideString`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_text_string(p: *const EeGeText) -> *const c_void {
    (*p).text as *const c_void
}

/// `GetFont()`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_text_font(p: *const EeGeText) -> *mut c_void {
    (*p).font as *mut c_void
}

/// `GetFgColor()` (`foreground`) or `GetBgColor()`: the colour inside the object.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_text_color(p: *mut EeGeText, foreground: bool) -> *mut f32 {
    if foreground {
        (*p).foreground.as_mut_ptr()
    } else {
        (*p).background.as_mut_ptr()
    }
}

/// `GetLocation()`: the point inside the object (`SetLocation` writes it).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_text_location(p: *mut EeGeText) -> *mut Ge2DPoint {
    &mut (*p).location
}

/// `GetTextExtent()`: the rectangle inside the object.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_text_extent_of(p: *const EeGeText) -> *const GeRectangle {
    &(*p).extent
}

/// `GetAlignment()`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_text_alignment(p: *const EeGeText) -> u32 {
    (*p).alignment
}

/// `SetAlignment(alignment)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_text_set_alignment(p: *mut EeGeText, alignment: u32) {
    (*p).alignment = alignment
}

/// `GetIsTransparent()`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_text_transparent(p: *const EeGeText) -> bool {
    (*p).transparent
}

/// `SetIsTransparent(transparent)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_text_set_transparent(p: *mut EeGeText, transparent: bool) {
    (*p).transparent = transparent
}

// ---- GEWindow

/// The window.
pub struct EeGeWin {
    host: Host,
    /// `mWindow` (a `PlatWindow*`).
    window: usize,
    /// `mClientOrigin`, written by `GetClientOrigin`.
    origin: Ge2DPoint,
    width: u32,
    height: u32,
    /// `mDepth` (the creation style; nothing reads it).
    depth: u32,
    /// `mIsFullScreen`: the destructor destroys the platform window.
    full_screen: bool,
}

/// `GEWindow(window, width, height, depth, full screen)`.
///
/// # Safety
/// `host` serves `owner` until `ee_ge_win_destroy`.
pub unsafe fn ee_ge_win_new(
    host: EeGeObjHostFn,
    owner: *mut c_void,
    window: *mut c_void,
    width: u32,
    height: u32,
    depth: u32,
    full_screen: bool,
) -> *mut EeGeWin {
    let host = Host { host, owner: owner as usize };
    Box::into_raw(Box::new(EeGeWin {
        host,
        window: window as usize,
        origin: Ge2DPoint::default(),
        width,
        height,
        depth,
        full_screen,
    }))
}

/// `~GEWindow`: the platform window destroyed only in full-screen mode.
///
/// # Safety
/// `p` is from `ee_ge_win_new`; it is not used again.
pub unsafe fn ee_ge_win_destroy(p: *mut EeGeWin) {
    let w = Box::from_raw(p);
    let _ = w.depth;
    if w.full_screen {
        w.host.op(EeGeObjOp::PlatWindowDestroy, w.window, 0, 0);
    }
}

/// `GetClientOrigin()`: the platform window's position, stored in the object and returned.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_win_origin(p: *mut EeGeWin) -> *const Ge2DPoint {
    let (host, window) = ((*p).host, (*p).window);
    let (mut x, mut y) = (0i32, 0i32);
    host.op(
        EeGeObjOp::PlatWindowPosition,
        window,
        std::ptr::from_mut(&mut x) as isize,
        std::ptr::from_mut(&mut y) as isize,
    );
    (*p).origin = Ge2DPoint { x: x as f32, y: y as f32 };
    &(*p).origin
}

/// `GetWidth()` (`height` false) or `GetHeight()`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_win_size(p: *const EeGeWin, height: bool) -> u32 {
    if height {
        (*p).height
    } else {
        (*p).width
    }
}

/// `GetOSRepresentation()`: the `PlatWindow*`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_win_os(p: *const EeGeWin) -> *mut c_void {
    (*p).window as *mut c_void
}

/// `Resize(width, height)`: the platform window's client area, then the stored size.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_win_resize(p: *mut EeGeWin, width: u32, height: u32) {
    let (host, window) = ((*p).host, (*p).window);
    host.op(EeGeObjOp::PlatWindowSetSize, window, width as i32 as isize, height as i32 as isize);
    (*p).width = width;
    (*p).height = height;
}

#[cfg(test)]
#[path = "smallobj_tests.rs"]
mod tests;
