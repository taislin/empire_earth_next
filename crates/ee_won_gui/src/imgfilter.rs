//! WONGUI's image filters' pixel work in Rust (R6 WON round 36): ImageFilters.cpp's loops over the raw images'
//! pixels. ScaleImageFilter's size (CheckSize) and its nearest-neighbour scale of 1-, 8- and 32-bit images,
//! CropImageFilter's row copies, TintImageFilter's channel percentages (a palette's colours, or a 32-bit image's
//! pixels with their alpha kept), TransparentImageFilter's corner sample, palette search and 32-bit alpha pass, and
//! TrimImageFilter's transparent border search; and (round 37) StretchImageFilter's copies and stretches over
//! guidraw's nine-piece plan (StretchImage.cpp's CopyRawImage and RawStretch) and the 32-bit and 8-bit raw images'
//! transparency masks (Image.cpp's GetNative loops).
//!
//! The C++ keeps the filter classes (the configs make them and the images hold them), the images (`new`
//! RawImage1/8/32, the palette's Duplicate, the reference counts) and the dispatch on the image's type; each
//! loop is one call here over the image's pixel buffer as the original walked it (an 8-bit or 1-bit image's rows
//! `pitch` bytes apart, a 32-bit image's rows `width` pixels apart).
//!
//! Ints wrap (the game builds with -fwrapv); a division by zero is the original's fault (a scale to a zero width
//! cannot happen: CheckSize makes the size at least 1).

use crate::guidraw::{EeWonDrawOp, EE_WON_DRAW_COPY_PIXELS, EE_WON_DRAW_STRETCH_PIXELS};

/// One raw image's pixels: `kind` 0 (1-bit), 1 (8-bit) or 2 (32-bit), its size and its row pitch in bytes.
#[derive(Clone, Copy, Debug)]
pub struct EeWonRawPixels {
    pub kind: i32,
    pub data: *mut u8,
    pub width: i32,
    pub height: i32,
    pub pitch: i32,
}

/// `ScaleImageFilter::CheckSize`: the target size (a percentage of the image when `is_percent`, at least 1 x 1),
/// written back; true when it is the image's size.
pub(crate) fn check_size(is_percent: bool, pw: i32, ph: i32, w: &mut i32, h: &mut i32, img_w: i32, img_h: i32) -> bool {
    if is_percent {
        *w = img_w.wrapping_mul(pw) / 100;
        *h = img_h.wrapping_mul(ph) / 100;
    }
    if *w <= 0 {
        *w = 1;
    }
    if *h <= 0 {
        *h = 1;
    }
    *w == img_w && *h == img_h
}

/// The nearest-neighbour walk of ScalePixels / ScaleBits: for each target row, the source row it reads; for each
/// target pixel, the source column. The original advanced a row pointer by `cx / width` after each pixel and read
/// the next value there (past the row's end after its last pixel, a value it never used); this reads only the
/// pixels it writes.
fn scale_walk(src_w: i32, src_h: i32, w: i32, h: i32, mut put: impl FnMut(i32, i32, i32, i32)) {
    let (mut cy, mut oy) = (0i32, 0i32);
    for y in 0..h {
        let (mut cx, mut ox) = (0i32, 0i32);
        for x in 0..w {
            put(x, y, ox, oy);
            cx = cx.wrapping_add(src_w);
            if cx < w {
                continue;
            }
            ox = ox.wrapping_add(cx / w);
            cx %= w;
        }
        cy = cy.wrapping_add(src_h);
        if cy >= h {
            oy = oy.wrapping_add(cy / h);
            cy %= h;
        }
    }
}

/// The scale of `src` into `dst` (the same kind, `dst`'s size the target's).
///
/// # Safety
/// Both buffers hold their images' rows as described.
pub unsafe fn scale(src: &EeWonRawPixels, dst: &EeWonRawPixels) {
    let (sp, dp) = (src.pitch as isize, dst.pitch as isize);
    scale_walk(src.width, src.height, dst.width, dst.height, |x, y, ox, oy| {
        let (x, y, ox, oy) = (x as isize, y as isize, ox as isize, oy as isize);
        // SAFETY: the walk stays inside both images (each target pixel's source pixel is inside the source)
        unsafe {
            match dst.kind {
                0 => {
                    let s = *src.data.offset(oy * sp + ox / 8) & (0x80u8 >> (ox % 8)) != 0;
                    let d = dst.data.offset(y * dp + x / 8);
                    let m = 0x80u8 >> (x % 8);
                    if s {
                        *d |= m;
                    } else {
                        *d &= !m;
                    }
                }
                1 => *dst.data.offset(y * dp + x) = *src.data.offset(oy * sp + ox),
                _ => {
                    let s = src.data.offset(oy * sp + ox * 4) as *const u32;
                    let d = dst.data.offset(y * dp + x * 4) as *mut u32;
                    d.write_unaligned(s.read_unaligned());
                }
            }
        }
    });
}

/// `TintColor`: each channel times its percentage, at most 255; the alpha byte 0. The channel is a `DWORD`, so the
/// original's product and quotient are unsigned (a negative percentage wraps), then stored in an int and compared
/// signed.
pub(crate) fn tint_color(color: u32, r: i32, g: i32, b: i32) -> u32 {
    let red = (((color >> 16) & 0xff).wrapping_mul(r as u32) / 100) as i32;
    let green = (((color >> 8) & 0xff).wrapping_mul(g as u32) / 100) as i32;
    let blue = ((color & 0xff).wrapping_mul(b as u32) / 100) as i32;
    let red = red.min(255);
    let green = green.min(255);
    let blue = blue.min(255);
    ((((red << 8) | green) << 8) | blue) as u32
}

/// TintImageFilter over `n` colours: a palette's (`keep_alpha` false: the alpha byte cleared, as the original
/// stored TintColor's value) or a 32-bit image's pixels (`keep_alpha`: the alpha byte kept).
pub fn tint(colors: &mut [u32], r: i32, g: i32, b: i32, keep_alpha: bool) {
    for c in colors {
        let t = tint_color(*c, r, g, b);
        *c = if keep_alpha { (*c & 0xff00_0000) | t } else { t };
    }
}

/// TransparentImageFilter's 32-bit pass: the colour's pixels alpha 0 (the whole pixel 0), the others opaque.
pub(crate) fn transparent32(pixels: &mut [u32], color: u32) {
    for p in pixels {
        *p = if *p == color { 0 } else { *p | 0xff00_0000 };
    }
}

/// TransparentImageFilter's corner sample (`UpperLeft`, `UpperRight`, `LowerLeft`, `LowerRight`; another value
/// samples the upper left).
#[cfg(test)]
pub(crate) fn sample_place(sample: i32, w: i32, h: i32) -> (i32, i32) {
    match sample {
        1 => (w.wrapping_sub(1), 0),
        2 => (0, h.wrapping_sub(1)),
        3 => (w.wrapping_sub(1), h.wrapping_sub(1)),
        _ => (0, 0),
    }
}

/// The first palette index holding `color`, or -1.
pub(crate) fn palette_find(colors: &[u32], color: u32) -> i32 {
    colors.iter().position(|c| *c == color).map_or(-1, |i| i as i32)
}

/// TrimImageFilter's search: the smallest rectangle (left, top, width, height) holding every pixel that is not
/// transparent (an 8-bit image's `transparent` index, a 32-bit pixel whose alpha byte is 0); None when every
/// pixel is (the original returned NULL).
///
/// # Safety
/// `img` holds its rows as described (kind 1 or 2).
#[cfg(test)]
pub unsafe fn trim(img: &EeWonRawPixels, transparent: u8) -> Option<(i32, i32, i32, i32)> {
    let (w, h) = (img.width, img.height);
    let filled = |x: i32, y: i32| -> bool {
        // SAFETY: (x, y) is inside the image
        unsafe {
            if img.kind == 1 {
                *img.data.offset(y as isize * img.pitch as isize + x as isize) != transparent
            } else {
                let p = img.data.offset((y as isize * w as isize + x as isize) * 4) as *const u32;
                p.read_unaligned() & 0xff00_0000 != 0
            }
        }
    };
    let top = (0..h).find(|&y| (0..w).any(|x| filled(x, y)))?;
    let mut bottom = h.wrapping_sub(1);
    while bottom > top && !(0..w).any(|x| filled(x, bottom)) {
        bottom -= 1;
    }
    let rows = bottom - top + 1;
    let left = (0..w).find(|&x| (top..top + rows).any(|y| filled(x, y)))?;
    let mut right = w.wrapping_sub(1);
    while right > left && !(top..top + rows).any(|y| filled(right, y)) {
        right -= 1;
    }
    Some((left, top, right - left + 1, rows))
}

/// CropPixels' rows: `height` rows of `row_bytes` bytes from (`x_bytes`, `y`) of the source into the
/// destination's rows.
///
/// # Safety
/// Both buffers hold the rows read and written.
pub(crate) unsafe fn crop_rows(
    src: &EeWonRawPixels,
    dst: &EeWonRawPixels,
    x_bytes: i32,
    y: i32,
    row_bytes: i32,
    height: i32,
) {
    for row in 0..height {
        // SAFETY: the contract
        unsafe {
            let from = src.data.offset((row + y) as isize * src.pitch as isize + x_bytes as isize);
            let to = dst.data.offset(row as isize * dst.pitch as isize);
            std::ptr::copy_nonoverlapping(from, to, row_bytes.max(0) as usize);
        }
    }
}

/// StretchImageFilter's pixel work (StretchImage.cpp's CopyRawImage and RawStretch, R6 WON round 37), run over
/// guidraw's `stretch_filter` plan: each copy (`EE_WON_DRAW_COPY_PIXELS`: `a` from the new image itself, else from
/// the source; a rectangle row by row) and each stretch (`EE_WON_DRAW_STRETCH_PIXELS`: a source tile's nearest
/// pixels over a destination rectangle), of 8-bit or 32-bit images (`dst`'s kind; the source's the same).
///
/// # Safety
/// Both buffers hold their images' rows as described, and the plan's rectangles are inside them (the plan makes
/// them so).
pub(crate) unsafe fn stretch_run(src: &EeWonRawPixels, dst: &EeWonRawPixels, ops: &[EeWonDrawOp]) {
    let size: isize = if dst.kind == 1 { 1 } else { 4 };
    let at = |img: &EeWonRawPixels, x: i32, y: i32| -> *mut u8 {
        // SAFETY: the contract (inside the image)
        unsafe { img.data.offset(y as isize * img.pitch as isize + x as isize * size) }
    };
    for o in ops {
        match o.kind {
            EE_WON_DRAW_COPY_PIXELS => {
                // CopyRawImage: `g` rows of `f` pixels from (d, e) to (b, c); a copy within the new image is a
                // memmove (the original's memcpy of rectangles that do not overlap)
                let from = if o.a != 0 { dst } else { src };
                if o.f <= 0 {
                    continue;
                }
                for i in 0..o.g {
                    // SAFETY: the contract
                    unsafe {
                        std::ptr::copy(
                            at(from, o.d, o.e.wrapping_add(i)),
                            at(dst, o.b, o.c.wrapping_add(i)),
                            (o.f as isize * size) as usize,
                        );
                    }
                }
            }
            EE_WON_DRAW_STRETCH_PIXELS => {
                // RawStretch: the destination rectangle x1..x2, y1..y2 from the tile at (e, f) of `g` x `h` pixels,
                // nearest pixel (the original read the next source pixel after each step, past the row's end after
                // its last; this reads each pixel it writes)
                let (x1, x2, y1, y2) = (o.a, o.b, o.c, o.d);
                let (tile_w, tile_h) = (o.g, o.h);
                let nw = x2.wrapping_sub(x1);
                let nh = y2.wrapping_sub(y1);
                if nw <= 0 || nh <= 0 {
                    continue;
                }
                let (mut cy, mut oy) = (0i32, o.f);
                for y in 0..nh {
                    let (mut cx, mut ox) = (0i32, o.e);
                    for x in 0..nw {
                        // SAFETY: the contract
                        unsafe {
                            std::ptr::copy_nonoverlapping(
                                at(src, ox, oy),
                                at(dst, x1.wrapping_add(x), y1.wrapping_add(y)),
                                size as usize,
                            );
                        }
                        cx = cx.wrapping_add(tile_w);
                        if cx >= nw {
                            ox = ox.wrapping_add(cx / nw);
                            cx %= nw;
                        }
                    }
                    cy = cy.wrapping_add(tile_h);
                    if cy >= nh {
                        oy = oy.wrapping_add(cy / nh);
                        cy %= nh;
                    }
                }
            }
            _ => {}
        }
    }
}

/// A mask's bit for pixel (x, y): set or cleared (RawImage1's rows `pitch` bytes apart, the high bit first).
#[cfg(test)]
fn mask_bit(mask: &mut [u8], pitch: i32, x: i32, y: i32, on: bool) {
    let idx = (y as isize * pitch as isize + (x / 8) as isize) as usize;
    let m = 0x80u8 >> (x % 8);
    if on {
        mask[idx] |= m;
    } else {
        mask[idx] &= !m;
    }
}

/// RawImage32::GetNative's transparency pass (R6 WON round 37, Image.cpp): each pixel whose alpha byte is 0 made 0
/// and set in the mask, the others cleared in it.
#[cfg(test)]
pub(crate) fn mask32(pixels: &mut [u32], width: i32, height: i32, mask: &mut [u8], pitch: i32) {
    for y in 0..height {
        for x in 0..width {
            let idx = (y as isize * width as isize + x as isize) as usize;
            let clear = pixels[idx] & 0xff00_0000 == 0;
            if clear {
                pixels[idx] = 0;
            }
            mask_bit(mask, pitch, x, y, clear);
        }
    }
}

/// RawImage8::GetNative's mask: each pixel set where it is the transparent index (an `unsigned char` compared with the
/// `int`, so an index outside 0..255 matches none), cleared elsewhere.
#[cfg(test)]
pub(crate) fn mask8(
    pixels: &[u8],
    width: i32,
    height: i32,
    pixel_pitch: i32,
    transparent: i32,
    mask: &mut [u8],
    pitch: i32,
) {
    for y in 0..height {
        for x in 0..width {
            let idx = (y as isize * pixel_pitch as isize + x as isize) as usize;
            mask_bit(mask, pitch, x, y, pixels[idx] as i32 == transparent);
        }
    }
}

/// Safe `Cell`-slice variants for `imgobj` buffers (zero `unsafe`).
pub(crate) fn mask32_cells(
    pixels: &[std::cell::Cell<u32>],
    width: i32,
    height: i32,
    mask: &[std::cell::Cell<u8>],
    pitch: i32,
) {
    for y in 0..height {
        for x in 0..width {
            let idx = (y as isize * width as isize + x as isize) as usize;
            let clear = pixels[idx].get() & 0xff00_0000 == 0;
            if clear {
                pixels[idx].set(0);
            }
            let midx = (y as isize * pitch as isize + (x / 8) as isize) as usize;
            let m = 0x80u8 >> (x % 8);
            let cur = mask[midx].get();
            mask[midx].set(if clear { cur | m } else { cur & !m });
        }
    }
}

pub(crate) fn mask8_cells(
    pixels: &[std::cell::Cell<u8>],
    width: i32,
    height: i32,
    pixel_pitch: i32,
    transparent: i32,
    mask: &[std::cell::Cell<u8>],
    pitch: i32,
) {
    for y in 0..height {
        for x in 0..width {
            let idx = (y as isize * pixel_pitch as isize + x as isize) as usize;
            let on = pixels[idx].get() as i32 == transparent;
            let midx = (y as isize * pitch as isize + (x / 8) as isize) as usize;
            let m = 0x80u8 >> (x % 8);
            let cur = mask[midx].get();
            mask[midx].set(if on { cur | m } else { cur & !m });
        }
    }
}

pub(crate) fn tint_cells(colors: &[std::cell::Cell<u32>], r: i32, g: i32, b: i32, keep_alpha: bool) {
    let mut tmp: Vec<u32> = colors.iter().map(std::cell::Cell::get).collect();
    tint(&mut tmp, r, g, b, keep_alpha);
    for (c, v) in colors.iter().zip(tmp) {
        c.set(v);
    }
}

pub(crate) fn transparent32_cells(pixels: &[std::cell::Cell<u32>], color: u32) {
    let mut tmp: Vec<u32> = pixels.iter().map(std::cell::Cell::get).collect();
    transparent32(&mut tmp, color);
    for (p, v) in pixels.iter().zip(tmp) {
        p.set(v);
    }
}

pub(crate) fn palette_find_cells(colors: &[std::cell::Cell<u32>], color: u32) -> i32 {
    let tmp: Vec<u32> = colors.iter().map(std::cell::Cell::get).collect();
    palette_find(&tmp, color)
}

#[cfg(test)]
#[path = "imgfilter_tests.rs"]
mod tests;
