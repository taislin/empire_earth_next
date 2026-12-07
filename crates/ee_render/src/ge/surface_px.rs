//! `GESurface`'s image-file pixel loops (R4.3, tenth part): a locked surface's rows as the 3-byte pixels the BMP
//! and JPEG writers take (blue, green, red for a BMP; red, green, blue or the alpha three times for a JPEG or a
//! JPG2's alpha image), a decoded JPEG scanline into the surface (opaque colour, or the alpha merged into the pixels
//! already there), and a decoded PNG into the surface's top left. The files and the codecs are surface_file.rs's, the
//! surface's virtuals C++'s (the renderer's DX7Surface implements them); each row's conversion is here.
//!
//! A 32-bit surface is written as A8R8G8B8 whatever its format (the original's `(a << 24) | (r << 16) | ...`); a
//! 16-bit one through `GEPackColor` (`pixel::pack`). Pixels are read and written unaligned, in the machine's order.

use crate::ge::pixel::{pack, unpack_alpha, unpack_blue, unpack_green, unpack_red};

/// The 3-byte order of `ee_ge_surf_row_out`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeSurfRow {
    /// A BMP's: blue, green, red.
    Bgr = 0,
    /// A JPEG's: red, green, blue.
    Rgb,
    /// A JPG2's alpha image: the alpha three times.
    Alpha,
}

/// Pixel `x` of a row (32 or 16 bits), zero-extended.
fn read(row: &[u8], depth32: bool, x: usize) -> u32 {
    if depth32 {
        let i = x * 4;
        u32::from_ne_bytes([row[i], row[i + 1], row[i + 2], row[i + 3]])
    } else {
        let i = x * 2;
        u32::from(u16::from_ne_bytes([row[i], row[i + 1]]))
    }
}

/// Writes pixel `x` of a row.
fn write(row: &mut [u8], depth32: bool, x: usize, value: u32) {
    if depth32 {
        let i = x * 4;
        row[i..i + 4].copy_from_slice(&value.to_ne_bytes());
    } else {
        let i = x * 2;
        row[i..i + 2].copy_from_slice(&(value as u16).to_ne_bytes());
    }
}

/// `SaveAsBMP`'s, `SaveAsJPG`'s and `SaveAsJPG2`'s row: `width` pixels of `row` (`depth` 32, else 16 bits) as 3
/// bytes each into `out`.
pub fn ee_ge_surf_row_out(format: u32, depth: u32, row: &[u8], width: u32, order: EeGeSurfRow, out: &mut [u8]) {
    let depth32 = depth == 32;
    for x in 0..width as usize {
        let p = read(row, depth32, x);
        let o = &mut out[x * 3..x * 3 + 3];
        match order {
            EeGeSurfRow::Bgr => {
                o[2] = unpack_red(format, p);
                o[1] = unpack_green(format, p);
                o[0] = unpack_blue(format, p);
            }
            EeGeSurfRow::Rgb => {
                o[0] = unpack_red(format, p);
                o[1] = unpack_green(format, p);
                o[2] = unpack_blue(format, p);
            }
            EeGeSurfRow::Alpha => {
                let a = unpack_alpha(format, p);
                o[0] = a;
                o[1] = a;
                o[2] = a;
            }
        }
    }
}

/// `LoadJPG`'s and `LoadJPG2`'s scanline: `src`, 3 bytes a pixel, into the surface row `dst` (`depth` 32, else 16
/// bits): opaque colour, or (`alpha`) the first byte of each as the alpha of the pixel already there. Returns the byte
/// advance to the next row (`(pixels + skip) * pixel_size`).
pub fn ee_ge_surf_row_in(format: u32, depth: u32, src: &[u8], alpha: bool, dst: &mut [u8], skip: u32) -> usize {
    let depth32 = depth == 32;
    let size = if depth32 { 4 } else { 2 };
    let stride = src.len();
    // a byte past the scanline (a one-component JPEG's last pixels) reads 0 (the original read past the buffer)
    let byte = |i: usize| src.get(i).copied().map_or(0, u32::from);
    let mut x = 0usize;
    let mut index = 0usize;
    while index < stride {
        if !alpha {
            let (r, g, b) = (byte(index), byte(index + 1), byte(index + 2));
            let v = if depth32 { 0xff00_0000 | (r << 16) | (g << 8) | b } else { pack(format, r, g, b, 0xff) };
            write(dst, depth32, x, v);
        } else {
            let a = byte(index);
            let p = read(dst, depth32, x);
            let (r, g, b) = (
                u32::from(unpack_red(format, p)),
                u32::from(unpack_green(format, p)),
                u32::from(unpack_blue(format, p)),
            );
            let v = if depth32 { (a << 24) | (r << 16) | (g << 8) | b } else { pack(format, r, g, b, a) };
            write(dst, depth32, x, v);
        }
        x += 1;
        index += 3;
    }
    (x + skip as usize) * size
}

/// `LoadPNG`'s store: the decoded picture (`width` x `height`, blue, green, red, alpha a pixel, top row first) into
/// the locked surface's top left (`depth` 32, else 16 bits; `no_alpha`: opaque).
#[allow(clippy::too_many_arguments)]
pub fn ee_ge_surf_png_store(
    format: u32,
    depth: u32,
    no_alpha: bool,
    src: &[u8],
    width: u32,
    height: u32,
    memory: &mut [u8],
    bytes_per_row: u32,
) {
    let depth32 = depth == 32;
    let mut s = 0usize;
    for y in 0..height as usize {
        let row = &mut memory[y * bytes_per_row as usize..];
        for x in 0..width as usize {
            let (b, g, r) = (u32::from(src[s]), u32::from(src[s + 1]), u32::from(src[s + 2]));
            let a = if no_alpha { 0xff } else { u32::from(src[s + 3]) };
            let v = if depth32 { (a << 24) | (r << 16) | (g << 8) | b } else { pack(format, r, g, b, a) };
            write(row, depth32, x, v);
            s += 4;
        }
    }
}

#[cfg(test)]
#[path = "surface_px_tests.rs"]
mod tests;
