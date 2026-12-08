//! Pixel format bit-field layouts and pure channel packing/unpacking (`sPixelFormats` / `GEPackColor` /
//! `GEUnpackRed`..`GEUnpackAlpha`), shared by the minimap, data media helpers, and renderer.

use ee_base::math::um::lrintf;

/// One format: the right shift (from 8 bits) and the position of each channel (red, green, blue, alpha).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelFormat {
    pub red_shift: u32,
    pub red_position: u32,
    pub green_shift: u32,
    pub green_position: u32,
    pub blue_shift: u32,
    pub blue_position: u32,
    pub alpha_shift: u32,
    pub alpha_position: u32,
}

const fn pf(v: [u32; 8]) -> PixelFormat {
    PixelFormat {
        red_shift: v[0],
        red_position: v[1],
        green_shift: v[2],
        green_position: v[3],
        blue_shift: v[4],
        blue_position: v[5],
        alpha_shift: v[6],
        alpha_position: v[7],
    }
}

/// `sPixelFormats` (0x100d9eb8): A8R8G8B8, X8R8G8B8, A4R4G4B4, A1R5G5B5, R5G6B5 and the three 16-bit forms without
/// alpha, by `GESurface`'s format numbers.
pub const PIXEL_FORMATS: [PixelFormat; 8] = [
    pf([0, 16, 0, 8, 0, 0, 0, 24]),
    pf([0, 16, 0, 8, 0, 0, 8, 0]),
    pf([4, 8, 4, 4, 4, 0, 4, 12]),
    pf([3, 10, 3, 5, 3, 0, 7, 15]),
    pf([3, 11, 3, 6, 3, 1, 7, 0]),
    pf([3, 10, 3, 5, 3, 0, 8, 0]),
    pf([3, 11, 3, 6, 3, 1, 8, 0]),
    pf([3, 11, 2, 5, 3, 0, 8, 0]),
];

/// `GEPackColor(format, red, green, blue, alpha)`: 8-bit `[red, green, blue, alpha]` channels into a pixel of the
/// format.
pub fn pack_channels(format: u32, rgba: [u32; 4]) -> u32 {
    let f = &PIXEL_FORMATS[format as usize];
    (rgba[3] >> f.alpha_shift) << f.alpha_position
        | (rgba[2] >> f.blue_shift) << f.blue_position
        | (rgba[1] >> f.green_shift) << f.green_position
        | (rgba[0] >> f.red_shift) << f.red_position
}

/// `GEPackColor(format, color, alpha)`: float channels scaled by 255 and rounded (`UMFloatToLong`) into a pixel.
pub fn pack_float(format: u32, red: f32, green: f32, blue: f32, alpha: f32) -> u32 {
    let f = &PIXEL_FORMATS[format as usize];
    let r = lrintf(red * 255.0) as i32 as u32;
    let g = lrintf(green * 255.0) as i32 as u32;
    let b = lrintf(blue * 255.0) as i32 as u32;
    let a = lrintf(alpha * 255.0) as i32 as u32;
    (r >> f.red_shift) << f.red_position
        | (g >> f.green_shift) << f.green_position
        | (b >> f.blue_shift) << f.blue_position
        | (a >> f.alpha_shift) << f.alpha_position
}

/// `GEUnpackRed`: a pixel's red channel scaled to 8 bits.
pub fn unpack_red(format: u32, color: u32) -> u8 {
    let f = &PIXEL_FORMATS[format as usize];
    ((color >> f.red_position) << f.red_shift) as u8
}

/// `GEUnpackGreen`.
pub fn unpack_green(format: u32, color: u32) -> u8 {
    let f = &PIXEL_FORMATS[format as usize];
    ((color >> f.green_position) << f.green_shift) as u8
}

/// `GEUnpackBlue`.
pub fn unpack_blue(format: u32, color: u32) -> u8 {
    let f = &PIXEL_FORMATS[format as usize];
    ((color >> f.blue_position) << f.blue_shift) as u8
}

/// `GEUnpackAlpha`.
pub fn unpack_alpha(format: u32, color: u32) -> u8 {
    let f = &PIXEL_FORMATS[format as usize];
    ((color >> f.alpha_position) << f.alpha_shift) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_and_unpack_round_trip() {
        let p = pack_channels(0, [0x12, 0x34, 0x56, 0x78]);
        assert_eq!(p, 0x7812_3456);
        assert_eq!(unpack_red(0, p), 0x12);
        assert_eq!(unpack_green(0, p), 0x34);
        assert_eq!(unpack_blue(0, p), 0x56);
        assert_eq!(unpack_alpha(0, p), 0x78);

        // R5G6B5 (format 7)
        let r565 = pack_float(7, 1.0, 0.5, 0.0, 1.0);
        assert_eq!(r565, (31 << 11) | (32 << 5));
        assert_eq!(pack_float(0, 1.0, 0.5, 0.0, 1.0), 0xff00_0000 | (255 << 16) | (128 << 8));
    }
}
