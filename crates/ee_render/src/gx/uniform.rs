//! The bytes the shaders read: the fixed-function uniform block and the blit uniform, from the device's state.

use crate::gx::abi::*;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FixedFunctionUniform {
    pub wvp: [f32; 16],
    pub pixel: [f32; 4],
    pub stage: [u32; 4],
    pub stage2: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlitUniform {
    pub destination: [f32; 4],
    pub source: [f32; 4],
    pub key: [f32; 4],
    pub color: [f32; 4],
    pub mode: [u32; 4],
    pub misc: [f32; 4],
}

/// The bytes of a plain-data uniform.
pub fn as_bytes<T: Copy>(value: &T) -> &[u8] {
    // SAFETY: T is one of this module's repr(C) arrays of f32/u32, all of whose bytes are initialised
    unsafe { std::slice::from_raw_parts(value as *const T as *const u8, std::mem::size_of::<T>()) }
}

/// Row-vector product (`a` then `b`).
pub fn multiply(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            out[r * 4 + c] =
                a[r * 4] * b[c] + a[r * 4 + 1] * b[4 + c] + a[r * 4 + 2] * b[8 + c] + a[r * 4 + 3] * b[12 + c];
        }
    }
    out
}

/// A D3D ARGB dword as r, g, b, a floats.
pub fn color(argb: u32) -> [f32; 4] {
    [
        ((argb >> 16) & 0xff) as f32 / 255.0,
        ((argb >> 8) & 0xff) as f32 / 255.0,
        (argb & 0xff) as f32 / 255.0,
        ((argb >> 24) & 0xff) as f32 / 255.0,
    ]
}

/// A render state's float, stored as its bits (`D3DRS_FOGSTART`'s dword).
pub fn as_float(value: u64) -> f32 {
    f32::from_bits(value as u32)
}

/// The device state `build_fixed_function` reads for 2D UI draws.
pub struct DeviceState<'a> {
    pub world: &'a GxMatrix,
    pub view: &'a GxMatrix,
    pub projection: &'a GxMatrix,
    pub viewport: &'a GxViewport,
    pub render_state: &'a [u64],
    pub stage_state: &'a [u64],
    pub texture_has_key: bool,
}

pub fn build_fixed_function(d: &DeviceState) -> FixedFunctionUniform {
    let rs = d.render_state;
    let wv = multiply(&d.world.m, &d.view.m);
    let mut u = FixedFunctionUniform { wvp: multiply(&wv, &d.projection.m), ..Default::default() };
    u.pixel[0] = if d.viewport.dwWidth != 0 { 1.0 / d.viewport.dwWidth as f32 } else { 0.0 };
    u.pixel[1] = if d.viewport.dwHeight != 0 { 1.0 / d.viewport.dwHeight as f32 } else { 0.0 };
    u.pixel[2] = (rs[GXRS_ALPHAREF] & 0xff) as f32;
    u.pixel[3] = (-16.0f32).max(15.99f32.min(as_float(d.stage_state[GXTSS_MIPMAPLODBIAS])));
    let s = d.stage_state;
    u.stage = [s[GXTSS_COLOROP] as u32, s[GXTSS_COLORARG1] as u32, s[GXTSS_COLORARG2] as u32, s[GXTSS_ALPHAOP] as u32];
    u.stage2[0] = s[GXTSS_ALPHAARG1] as u32;
    u.stage2[1] = s[GXTSS_ALPHAARG2] as u32;
    u.stage2[2] = if rs[GXRS_ALPHATESTENABLE] != 0 {
        if rs[GXRS_ALPHAFUNC] != 0 {
            rs[GXRS_ALPHAFUNC] as u32
        } else {
            GXCMP_ALWAYS
        }
    } else {
        0
    };
    u.stage2[3] = u32::from(rs[GXRS_COLORKEYENABLE] != 0 && d.texture_has_key);
    u
}

/// A rectangle in a surface's pixels as clip-space left, top, right, bottom.
pub fn to_ndc(rect: &Rect, width: u32, height: u32) -> [f32; 4] {
    [
        2.0 * rect.left as f32 / width as f32 - 1.0,
        1.0 - 2.0 * rect.top as f32 / height as f32,
        2.0 * rect.right as f32 / width as f32 - 1.0,
        1.0 - 2.0 * rect.bottom as f32 / height as f32,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn layouts_are_what_the_shaders_declare() {
        assert_eq!(size_of::<FixedFunctionUniform>(), 64 + 3 * 16);
        assert_eq!(size_of::<BlitUniform>(), 96);
    }

    #[test]
    fn multiply_is_row_vector_a_then_b() {
        let mut a = GxMatrix::identity().m;
        a[12] = 5.0; // translate
        let mut b = GxMatrix::identity().m;
        b[0] = 2.0; // scale x
        let r = multiply(&a, &b);
        assert_eq!(r[0], 2.0);
        assert_eq!(r[12], 10.0, "translated, then scaled");
    }

    #[test]
    fn color_splits_argb() {
        assert_eq!(color(0xff00_00ff), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(color(0x8000_ff00), [0.0, 1.0, 0.0, 128.0 / 255.0]);
    }

    #[test]
    fn ndc_of_the_whole_surface_is_the_clip_square() {
        assert_eq!(to_ndc(&Rect::new(0, 0, 640, 480), 640, 480), [-1.0, 1.0, 1.0, -1.0]);
        assert_eq!(to_ndc(&Rect::new(160, 120, 480, 360), 640, 480), [-0.5, 0.5, 0.5, -0.5]);
    }

    #[test]
    fn as_float_reinterprets_the_bits() {
        assert_eq!(as_float(0x3f80_0000), 1.0);
        assert_eq!(as_float(0x1_3f80_0000), 1.0);
    }

    #[test]
    fn as_bytes_covers_the_whole_struct() {
        assert_eq!(as_bytes(&BlitUniform::default()).len(), 96);
        assert_eq!(as_bytes(&FixedFunctionUniform::default()).len(), 112);
    }

    #[test]
    fn build_fixed_function_packs_2d_projection_and_stage_state() {
        let mut render_state = vec![0u64; GXRS_COUNT];
        let mut stage_state = vec![0u64; GXTSS_COUNT];
        render_state[GXRS_ALPHATESTENABLE] = 1;
        render_state[GXRS_ALPHAFUNC] = u64::from(GXCMP_GREATER);
        render_state[GXRS_ALPHAREF] = 128;
        render_state[GXRS_COLORKEYENABLE] = 1;
        stage_state[GXTSS_COLOROP] = u64::from(GXTOP_MODULATE);
        stage_state[GXTSS_COLORARG1] = 2;
        stage_state[GXTSS_COLORARG2] = 0;
        stage_state[GXTSS_ALPHAOP] = u64::from(GXTOP_SELECTARG1);
        stage_state[GXTSS_ALPHAARG1] = 2;
        stage_state[GXTSS_ALPHAARG2] = 0;
        stage_state[GXTSS_MIPMAPLODBIAS] = u64::from((-1.0f32).to_bits());
        let vp = GxViewport { dwX: 0, dwY: 0, dwWidth: 800, dwHeight: 600, dvMinZ: 0.0, dvMaxZ: 1.0 };
        let id = GxMatrix::identity();
        let u = build_fixed_function(&DeviceState {
            world: &id,
            view: &id,
            projection: &id,
            viewport: &vp,
            render_state: &render_state,
            stage_state: &stage_state,
            texture_has_key: true,
        });
        assert_eq!(u.wvp, id.m);
        assert_eq!(u.pixel, [1.0 / 800.0, 1.0 / 600.0, 128.0, -1.0]);
        assert_eq!(u.stage, [GXTOP_MODULATE, 2, 0, GXTOP_SELECTARG1]);
        assert_eq!(u.stage2, [2, 0, GXCMP_GREATER, 1]);
    }
}
