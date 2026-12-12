//! Historical GEFontBitmap host replay. Font packing and glyph layout live in `font.rs`.

use std::ffi::{c_char, c_void};

use crate::ge::font::{self, GeFontPacker, GeGlyphDraw, GE_GLYPH_FULL, GE_GLYPH_SKIPPED};
use crate::ge::font_ffi::{GeFbCharacter, GeTextOps};
use crate::ge::texobj::{EeGeSurfaceDescription, EeGeTexStage};
use ee_base::math::types::{Ge2DPoint, GeRectangle};

/// The calls a font bitmap makes on other objects. `obj` is the object called; `a`, `b` as each says.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeFbOp {
    /// `new GEText(obj)` (the constructor's working text: the font referenced) -> the text.
    TextNew = 1,
    /// `delete (GEText*)obj` (the font released).
    TextDelete,
    /// `obj->SetFgColor(GEColor())`, then `obj->SetIsTransparent(true)`.
    TextPrepare,
    /// The text set to Windows-1252 byte `a` as UTF-8 (`PlatCp1252ToUtf8`, then `obj->SetText`).
    TextSetByte,
    /// `obj->GetTextExtent()`'s width and height into `*(float(*)[2])a`.
    TextExtent,
    /// `obj->SetLocation(*(const GE2DPoint*)a)`.
    TextSetLocation,
    /// `(const char*)obj->GetText()`.
    TextString,
    /// `&obj->GetLocation()`.
    TextLocation,
    /// `&obj->GetFgColor()`.
    TextColor,
    /// The platform's text functions (`GeTextOps`: `font_ffi::platform_text_ops`).
    TextOps,
    /// `PlatFontGetMetrics(obj->GetOSFont())`'s first and last characters into `*(unsigned long(*)[2])a`.
    FontRange,
    /// `obj->SetFontBitmap(owner)`.
    FontSetBitmap,
    /// `obj->GetScreen(a)` (a rasterizer).
    RasterScreen,
    /// `obj->GetBlending((*(unsigned long(*)[2])a)[0], [1], b)`.
    RasterGetBlending,
    /// `obj->SetBlending((*(const unsigned long(*)[2])a)[0], [1], b)`.
    RasterSetBlending,
    /// `obj->Draw((GEText*)a, (GESurface*)b)`.
    RasterDrawText,
    /// `obj->Draw((GEBitmap*)a, b)` -> its result.
    RasterDrawBitmap,
    /// `new GEBitmap`.
    BmpNew,
    /// `obj->Dereference()` (a bitmap).
    BmpDereference,
    /// `obj->SetTexture((GETexture*)a, b)`.
    BmpSetTexture,
    /// `obj->ComputeStretchedCoordsAndScale(r[0], r[0], r[1], b)` with `r = *(const GERectangle(*)[2])a`.
    BmpStretch,
    /// `obj->GetTextureCoordinatesPerVertex(c[0], t, t, c[1])` with `c = *(GETextureCoordinate(*)[2])a`.
    BmpUvsPerVertex,
    /// `obj->GetXScale()`, `obj->GetYScale()` into `*(float(*)[2])a`.
    BmpScales,
    /// `obj->SetColor(*(const GEColor*)a)`.
    BmpSetColor,
    /// `obj->SetTextureCoordinates(c[0], c[1], c[2], c[3])` with `c = *(const GETextureCoordinate(*)[4])a`.
    BmpSetUvs,
    /// `obj->SetXYScale(a's bits, b's bits)`.
    BmpSetXyScale,
    /// `obj->SetLocation(*(const GE2DPoint*)a)`.
    BmpSetLocation,
    /// `obj->GetSurface()` (a texture).
    TexSurface,
    /// `obj->Reference()` (a texture).
    TexReference,
    /// The texture's stage setter `a` (`EeGeTexStage`) with `b`, for stage -1.
    TexStage,
    /// `obj->TextUnlock()` (a surface).
    SurfTextUnlock,
    /// `obj->Lock()`.
    SurfLock,
    /// `obj->Unlock()`.
    SurfUnlock,
    /// `obj->GetWidth()`.
    SurfWidth,
    /// `obj->GetHeight()`.
    SurfHeight,
    /// `obj->GetBytesPerRow()`.
    SurfBytesPerRow,
    /// `obj->GetMemoryAddress()`.
    SurfMemory,
    /// `obj->Clear(*(GEColor*)a, 1.0f)` (`a` black).
    SurfClear,
    /// `obj->CreateSurface(*(GESurfaceDescription*)a, (GESurface**)b)` (a screen) -> its result.
    ScreenCreateSurface,
    /// `obj->GetTextureManager()->MakeTexture((GESurface*)a)` (a screen) -> the texture.
    ScreenMakeTexture,
    /// `ESVerify` of the font texture's surface creation (`theResult == keseOK`, line 228).
    VerifySurface,
    /// `ESVerify` of its texture (`((GETexture*)inObj) != NULL`, line 235).
    VerifyTexture,
}

/// The host: `owner` is the C++ font bitmap of the object calling.
pub type EeGeFbHostFn = unsafe fn(owner: *mut c_void, op: EeGeFbOp, obj: *mut c_void, a: isize, b: isize) -> isize;

/// `kBlendSrcAlpha`, `kBlendInvSrcAlpha` (rust/render/gestate.h).
const BLEND_SRC_ALPHA: u32 = 4;
const BLEND_INV_SRC_ALPHA: u32 = 5;
/// `kSurfaceTexture`, `kPixelFormatA4R4G4B4`.
const SURFACE_TEXTURE: u32 = 5;
const PIXEL_FORMAT_A4R4G4B4: u32 = 2;
/// The glyph textures' stage: unfiltered, no MIP filter, clamped, alpha from the texture, colour modulated.
const GLYPH_STAGE: [(EeGeTexStage, isize); 6] = [
    (EeGeTexStage::MinFilterMode, 0),
    (EeGeTexStage::MagFilterMode, 0),
    (EeGeTexStage::MipFilterMode, 0),
    (EeGeTexStage::TextureAddressingMode, 0),
    (EeGeTexStage::AlphaMode, 1),
    (EeGeTexStage::ColorMode, 2),
];

/// The font bitmap.
pub struct EeGeFontBitmap {
    host: EeGeFbHostFn,
    /// The C++ font bitmap (`this`).
    owner: usize,
    /// `mCharacters`, indexed by character - `first_character`.
    characters: Vec<GeFbCharacter>,
    /// `mBitmap` (referenced).
    bitmap: usize,
    /// `mFirstCharacter`.
    first_character: u32,
}

/// A cell before its glyph is rendered.
const EMPTY_CELL: GeFbCharacter = GeFbCharacter {
    top_left: [0.0; 2],
    bottom_right: [0.0; 2],
    rect: GeRectangle { bottom: 0.0, left: 0.0, right: 0.0, top: 0.0 },
    texture: std::ptr::null_mut(),
    x_scale: 0.0,
    y_scale: 0.0,
};

impl EeGeFontBitmap {
    /// A host call made by font bitmap `p`.
    ///
    /// # Safety
    /// `p` is live; the operation's arguments are as `EeGeFbOp` describes.
    unsafe fn op(p: *mut Self, op: EeGeFbOp, obj: usize, a: isize, b: isize) -> isize {
        let (host, owner) = ((*p).host, (*p).owner);
        host(owner as *mut c_void, op, obj as *mut c_void, a, b)
    }

    /// `CreateNewFontTexture`: a cleared 256 x 256 A4R4G4B4 texture surface of the screen, made a texture of its
    /// manager, unfiltered and clamped, alpha from the texture.
    ///
    /// # Safety
    /// `p` is live; `screen` a live C++ screen.
    unsafe fn new_font_texture(p: *mut Self, screen: usize) -> usize {
        let description = EeGeSurfaceDescription {
            kind: SURFACE_TEXTURE,
            pixel_format: PIXEL_FORMAT_A4R4G4B4,
            surface_volatility: 1,
            width: font::GE_FONT_ATLAS_SIZE as u32,
            height: font::GE_FONT_ATLAS_SIZE as u32,
            m14: 0,
            mip_level_count: 0,
            pixel_depth: 16,
            is_3d_renderable: false,
            is_transparency_enabled: false,
            no_alpha: false,
        };
        let mut surface = 0usize;
        let result = Self::op(
            p,
            EeGeFbOp::ScreenCreateSurface,
            screen,
            std::ptr::from_ref(&description) as isize,
            &mut surface as *mut usize as isize,
        ) as i32;
        if result != 0 {
            Self::op(p, EeGeFbOp::VerifySurface, 0, 0, 0);
        }
        let black = [0.0f32; 3];
        Self::op(p, EeGeFbOp::SurfClear, surface, black.as_ptr() as isize, 0);
        let texture = Self::op(p, EeGeFbOp::ScreenMakeTexture, screen, surface as isize, 0) as usize;
        if texture == 0 {
            Self::op(p, EeGeFbOp::VerifyTexture, 0, 0, 0);
        }
        for (stage, value) in GLYPH_STAGE {
            Self::op(p, EeGeFbOp::TexStage, texture, stage as isize, value);
        }
        texture
    }

    /// `CreateSurfaceAlpha`: the surface locked, its glyphs turned white with their alpha from green, unlocked.
    ///
    /// # Safety
    /// `p` is live; `surface` a live C++ surface.
    unsafe fn surface_alpha(p: *mut Self, surface: usize) {
        Self::op(p, EeGeFbOp::SurfLock, surface, 0, 0);
        let sizes: [u32; 3] = [
            Self::op(p, EeGeFbOp::SurfWidth, surface, 0, 0) as u32,
            Self::op(p, EeGeFbOp::SurfHeight, surface, 0, 0) as u32,
            Self::op(p, EeGeFbOp::SurfBytesPerRow, surface, 0, 0) as u32,
        ];
        let pixels = Self::op(p, EeGeFbOp::SurfMemory, surface, 0, 0) as *mut u16;
        let n = font::surface_alpha_len(sizes[0], sizes[1], sizes[2]);
        if n != 0 && !pixels.is_null() {
            font::surface_alpha(std::slice::from_raw_parts_mut(pixels, n), sizes[0], sizes[1], sizes[2]);
        }
        Self::op(p, EeGeFbOp::SurfUnlock, surface, 0, 0);
    }
}

/// `new GEFontBitmap(rasterizer, font, screen)`'s object (the glyphs rendered; the font holds `owner`).
///
/// # Safety
/// `host` serves `owner` (a constructed `UReferenceCounter`) from now on; the pointers are live C++ objects.
pub unsafe fn ee_ge_fb_new(
    host: EeGeFbHostFn,
    owner: *mut c_void,
    raster: *mut c_void,
    font: *mut c_void,
    screen: u32,
) -> *mut EeGeFontBitmap {
    let (owner, raster, font) = (owner as usize, raster as usize, font as usize);
    let p =
        Box::into_raw(Box::new(EeGeFontBitmap { host, owner, characters: Vec::new(), bitmap: 0, first_character: 0 }));
    let text = EeGeFontBitmap::op(p, EeGeFbOp::TextNew, font, 0, 0) as usize;
    let mut packer = GeFontPacker::default();
    let screen_obj = EeGeFontBitmap::op(p, EeGeFbOp::RasterScreen, raster, screen as isize, 0) as usize;
    let mut texture = 0usize;
    let mut saved: [u32; 2] = [0; 2];
    EeGeFontBitmap::op(p, EeGeFbOp::RasterGetBlending, raster, saved.as_mut_ptr() as isize, screen as isize);
    let blend: [u32; 2] = [BLEND_SRC_ALPHA, BLEND_INV_SRC_ALPHA];
    EeGeFontBitmap::op(p, EeGeFbOp::RasterSetBlending, raster, blend.as_ptr() as isize, screen as isize);
    let bitmap = EeGeFontBitmap::op(p, EeGeFbOp::BmpNew, 0, 0, 0) as usize;
    (*p).bitmap = bitmap;
    EeGeFontBitmap::op(p, EeGeFbOp::TextPrepare, text, 0, 0);
    let mut range: [u32; 2] = [0; 2];
    EeGeFontBitmap::op(p, EeGeFbOp::FontRange, font, range.as_mut_ptr() as isize, 0);
    let (first, last) = (range[0], range[1]);
    (*p).first_character = first;
    let count = last.wrapping_sub(first).wrapping_add(1) as usize;
    (*p).characters = vec![EMPTY_CELL; count];
    let mut character = first;
    while character <= last {
        let index = character.wrapping_sub(first) as usize;
        EeGeFontBitmap::op(p, EeGeFbOp::TextSetByte, text, (character as u8) as isize, 0);
        let mut extent = [0.0f32; 2];
        EeGeFontBitmap::op(p, EeGeFbOp::TextExtent, text, extent.as_mut_ptr() as isize, 0);
        let (place, new_texture) = packer.place(extent[0], extent[1]);
        if new_texture {
            if texture != 0 {
                let surface = EeGeFontBitmap::op(p, EeGeFbOp::TexSurface, texture, 0, 0) as usize;
                EeGeFontBitmap::op(p, EeGeFbOp::SurfTextUnlock, surface, 0, 0);
                EeGeFontBitmap::surface_alpha(p, surface);
            }
            texture = EeGeFontBitmap::new_font_texture(p, screen_obj);
        }
        (&mut (*p).characters)[index].rect = place;
        let top_left = Ge2DPoint { x: place.left, y: place.top };
        EeGeFontBitmap::op(p, EeGeFbOp::TextSetLocation, text, std::ptr::from_ref(&top_left) as isize, 0);
        let surface = EeGeFontBitmap::op(p, EeGeFbOp::TexSurface, texture, 0, 0);
        EeGeFontBitmap::op(p, EeGeFbOp::RasterDrawText, raster, text as isize, surface);
        (&mut (*p).characters)[index].texture = texture as *mut c_void;
        EeGeFontBitmap::op(p, EeGeFbOp::TexReference, texture, 0, 0);
        EeGeFontBitmap::op(p, EeGeFbOp::BmpSetTexture, bitmap, texture as isize, screen as isize);
        let inner =
            GeRectangle { bottom: place.bottom - 1.0, left: place.left, right: place.right - 1.0, top: place.top };
        let rects = [inner, place];
        EeGeFontBitmap::op(p, EeGeFbOp::BmpStretch, bitmap, rects.as_ptr() as isize, screen as isize);
        let mut uvs = [[0.0f32; 2]; 2];
        EeGeFontBitmap::op(p, EeGeFbOp::BmpUvsPerVertex, bitmap, uvs.as_mut_ptr() as isize, 0);
        let mut scales = [0.0f32; 2];
        EeGeFontBitmap::op(p, EeGeFbOp::BmpScales, bitmap, scales.as_mut_ptr() as isize, 0);
        let cell = &mut (&mut (*p).characters)[index];
        cell.top_left = uvs[0];
        cell.bottom_right = uvs[1];
        cell.x_scale = scales[0];
        cell.y_scale = scales[1];
        if character == u32::MAX {
            break;
        }
        character += 1;
    }
    EeGeFontBitmap::op(p, EeGeFbOp::FontSetBitmap, font, 0, 0);
    let surface = EeGeFontBitmap::op(p, EeGeFbOp::TexSurface, texture, 0, 0) as usize;
    EeGeFontBitmap::op(p, EeGeFbOp::SurfTextUnlock, surface, 0, 0);
    EeGeFontBitmap::surface_alpha(p, surface);
    EeGeFontBitmap::op(p, EeGeFbOp::RasterSetBlending, raster, saved.as_ptr() as isize, screen as isize);
    EeGeFontBitmap::op(p, EeGeFbOp::TextDelete, text, 0, 0);
    p
}

/// `~GEFontBitmap`.
///
/// # Safety
/// `p` is live or NULL; it is freed.
pub unsafe fn ee_ge_fb_destroy(p: *mut EeGeFontBitmap) {
    if !p.is_null() {
        let bitmap = (*p).bitmap;
        if bitmap != 0 {
            EeGeFontBitmap::op(p, EeGeFbOp::BmpDereference, bitmap, 0, 0);
        }
        drop(Box::from_raw(p));
    }
}

/// `GEFontBitmap::Draw` (`clip` NULL: the unclipped draw) -> the last draw's result.
///
/// # Safety
/// `p` is live; `text`, `raster` live C++ objects; `clip` NULL or valid.
pub unsafe fn ee_ge_fb_draw(
    p: *mut EeGeFontBitmap,
    text: *mut c_void,
    clip: *const GeRectangle,
    raster: *mut c_void,
    screen: u32,
) -> i32 {
    if p.is_null() {
        return 0;
    }
    let (text, raster, clip) = (text as usize, raster as usize, clip.as_ref());
    let string = EeGeFontBitmap::op(p, EeGeFbOp::TextString, text, 0, 0) as *const c_char;
    let location = *(EeGeFontBitmap::op(p, EeGeFbOp::TextLocation, text, 0, 0) as *const Ge2DPoint);
    let ops = &*(EeGeFontBitmap::op(p, EeGeFbOp::TextOps, 0, 0, 0) as *const GeTextOps);
    let rects: Vec<GeRectangle> = (*p).characters.iter().map(|c| c.rect).collect();
    let mut plan: Vec<GeGlyphDraw> = Vec::new();
    let bytes = std::ffi::CStr::from_ptr(string).to_bytes_with_nul();
    font::draw_plan(bytes, (*p).first_character, &rects, location, clip, ops, &mut plan);
    let bitmap = (*p).bitmap;
    let color = EeGeFontBitmap::op(p, EeGeFbOp::TextColor, text, 0, 0);
    EeGeFontBitmap::op(p, EeGeFbOp::BmpSetColor, bitmap, color, 0);
    let mut result: i32 = 0;
    for glyph in &plan {
        let cell = &(&(*p).characters)[glyph.cell as usize];
        let (texture, top_left, bottom_right, scales) =
            (cell.texture, cell.top_left, cell.bottom_right, [cell.x_scale, cell.y_scale]);
        EeGeFontBitmap::op(p, EeGeFbOp::BmpSetTexture, bitmap, texture as isize, screen as isize);
        if glyph.kind == GE_GLYPH_SKIPPED {
            continue;
        }
        if glyph.kind == GE_GLYPH_FULL {
            let uvs = [top_left, [bottom_right[0], top_left[1]], [top_left[0], bottom_right[1]], bottom_right];
            EeGeFontBitmap::op(p, EeGeFbOp::BmpSetUvs, bitmap, uvs.as_ptr() as isize, 0);
            EeGeFontBitmap::op(
                p,
                EeGeFbOp::BmpSetXyScale,
                bitmap,
                scales[0].to_bits() as isize,
                scales[1].to_bits() as isize,
            );
        } else {
            let rects = [glyph.destination, glyph.source];
            EeGeFontBitmap::op(p, EeGeFbOp::BmpStretch, bitmap, rects.as_ptr() as isize, screen as isize);
        }
        EeGeFontBitmap::op(p, EeGeFbOp::BmpSetLocation, bitmap, std::ptr::from_ref(&glyph.location) as isize, 0);
        result = EeGeFontBitmap::op(p, EeGeFbOp::RasterDrawBitmap, raster, bitmap as isize, screen as isize) as i32;
    }
    result
}

#[cfg(test)]
#[path = "fbobj_tests.rs"]
mod tests;
