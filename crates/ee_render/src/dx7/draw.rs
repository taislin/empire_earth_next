//! The rasterizer's draw paths in Rust: the shared host seam and small value types. C++ keeps `DX7Rasterizer` and the
//! GE objects; each `DX7Rasterizer::Draw*` forwards here, and the steps that touch C++ objects (the rasterizer, a
//! `GETexture`, the device) go through [`DrawHost`] so that the algorithms test with a recorder and no game.
//!
//! No Rust reference to C++-owned memory lives across a host call: vertex memory is reached through raw pointers
//! written or read between calls, and `ScreenState` is only touched inside the host. Golden: `golden_draw.txt`
//! (printed by a scratch run of the original C++ bodies).
#![allow(clippy::unnecessary_cast)] // c_ulong/c_long differ per target

use core::ffi::c_void;

use crate::dx7::vertex::{float_to_long, Dx7StdColorVertex};

/// A C++ object seen from Rust.
pub type Handle = *mut c_void;

/// `GERasterizer::kErrorOK` style results are plain `long`s; DX7Rasterizer never inspects them beyond returning them.
pub type LongResult = i32;

/// The `GXERR_WASSTILLDRAWING` every draw retries on.
pub(crate) const WAS_STILL_DRAWING: i32 = (0x8876_0000u32 | 540) as i32;

pub(crate) const PT_LINELIST: u32 = 2;
pub(crate) const PT_TRIANGLELIST: u32 = 4;

/// `UMFloor`: round to nearest, then down when above the input.
#[inline]
pub fn um_floor(v: f32) -> i32 {
    let r = float_to_long(v) as i32;
    if (r as f32) > v {
        r - 1
    } else {
        r
    }
}

/// `UMCeil`.
#[inline]
pub fn um_ceil(v: f32) -> i32 {
    let r = float_to_long(v) as i32;
    if (r as f32) < v {
        r + 1
    } else {
        r
    }
}

/// The shared rasterizer services the 2D draw paths need. One host call at a time.
pub trait DrawHost {
    fn enter(&mut self);
    fn leave(&mut self);
    fn set_2d_mode(&mut self);
    fn set_texture(&mut self, texture: Handle);
    fn set_shading_color_source(&mut self, source: u32);
    /// `LockVB`: the vertex buffer's base pointer (the caller offsets by [`DrawHost::vb_position`]).
    fn lock_vb(&mut self, count: u32) -> *mut Dx7StdColorVertex;
    fn unlock_vb(&mut self) -> LongResult;
    fn vb_position(&self) -> u32;
    fn advance_vb(&mut self, count: u32);
    /// `DrawPrimitiveVB` once: the caller retries on [`WAS_STILL_DRAWING`].
    fn draw_primitive(&mut self, primitive: u32, start: u32, count: u32) -> i32;
    /// `DrawIndexedPrimitiveVB` once.
    fn draw_indexed(&mut self, primitive: u32, start: u32, count: u32, indices: *const u16, index_count: u32) -> i32;
    /// `PlatSleep(0)`.
    fn yield_now(&mut self);
}

/// `DrawPrimitiveVB` with the C++ `WASSTILLDRAWING` retry loop.
pub fn draw_primitive_retry(h: &mut impl DrawHost, primitive: u32, start: u32, count: u32) {
    while h.draw_primitive(primitive, start, count) == WAS_STILL_DRAWING {
        h.yield_now();
    }
}

/// `DrawIndexedPrimitiveVB` with the retry loop.
pub fn draw_indexed_retry(h: &mut impl DrawHost, primitive: u32, start: u32, count: u32, indices: *const u16, n: u32) {
    while h.draw_indexed(primitive, start, count, indices, n) == WAS_STILL_DRAWING {
        h.yield_now();
    }
}

#[cfg(test)]
pub(crate) mod testing {
    //! Golden-file helper shared by the draw tests: `golden_draw.txt`, printed by a scratch run of the original C++
    //! bodies, split in `=== name` sections, and the recording base host.
    use super::*;

    pub const GOLDEN: &str = include_str!("golden_draw.txt");

    pub fn golden_section(name: &str) -> Vec<String> {
        let header = format!("=== {name}");
        let mut lines = GOLDEN.lines();
        for line in &mut lines {
            if line == header {
                let mut out = Vec::new();
                for l in lines {
                    if l.starts_with("=== ") {
                        break;
                    }
                    out.push(l.trim_end_matches('\r').to_string());
                }
                return out;
            }
        }
        panic!("golden section {name} missing");
    }

    /// Bits of a float, as the golden file prints them.
    pub fn b(f: f32) -> String {
        format!("{:08x}", f.to_bits())
    }

    /// The vertex buffer, the log and the object names, as the scratch generator's stubs had them.
    pub struct Rec {
        pub log: Vec<String>,
        pub vb: Vec<Dx7StdColorVertex>,
        pub position: u32,
        pub polys: u32,
        pub busy: u32,
        /// The value `UnlockVB` returns (the C++ fake's `gUnlockResult`).
        pub force_unlock: Option<LongResult>,
    }

    pub fn tex_name(h: Handle, names: &[(Handle, &str)]) -> String {
        if h.is_null() {
            return "NULL".into();
        }
        names.iter().find(|(p, _)| *p == h).map(|(_, n)| n.to_string()).unwrap_or_else(|| "?".into())
    }

    impl Rec {
        pub fn new() -> Rec {
            Rec {
                log: Vec::new(),
                vb: vec![Dx7StdColorVertex::default(); 0x960 + 8],
                position: 0,
                polys: 0,
                busy: 0,
                force_unlock: None,
            }
        }

        pub fn dump_v(&self, i: u32) -> String {
            let v = &self.vb[i as usize];
            format!(
                "  v {} {} {} {} {} {} {:08x} {} {}",
                b(v.x),
                b(v.y),
                b(v.z),
                b(v.nx),
                b(v.ny),
                b(v.nz),
                v.color,
                b(v.tu),
                b(v.tv)
            )
        }

        pub fn dump_range(&mut self, start: u32, count: u32) {
            if count <= 30 {
                for i in 0..count {
                    let s = self.dump_v(start + i);
                    self.log.push(s);
                }
                return;
            }
            for i in 0..6 {
                let s = self.dump_v(start + i);
                self.log.push(s);
            }
            let mut h: u32 = 2166136261;
            for i in 0..count {
                let v = self.vb[(start + i) as usize];
                let words: [u32; 9] = [
                    v.x.to_bits(),
                    v.y.to_bits(),
                    v.z.to_bits(),
                    v.nx.to_bits(),
                    v.ny.to_bits(),
                    v.nz.to_bits(),
                    v.color,
                    v.tu.to_bits(),
                    v.tv.to_bits(),
                ];
                for w in words {
                    h ^= w;
                    h = h.wrapping_mul(16777619);
                }
            }
            self.log.push(format!("  vsum {h:08x}"));
        }

        pub fn end_line(&self) -> String {
            format!("pos {} polys {}", self.position, self.polys)
        }
    }

    /// The default [`DrawHost`] recorder: every method logs the golden-format line the C++ stubs printed.
    macro_rules! impl_draw_host_for_rec {
        ($ty:ty, $names:ident) => {
            impl DrawHost for $ty {
                fn enter(&mut self) {
                    self.rec.log.push("enter".into());
                }
                fn leave(&mut self) {
                    self.rec.log.push("leave".into());
                }
                fn set_2d_mode(&mut self) {
                    self.rec.log.push("set2d".into());
                }
                fn set_texture(&mut self, texture: Handle) {
                    let n = crate::dx7::draw::testing::tex_name(texture, &self.$names);
                    self.rec.log.push(format!("settex {n}"));
                }
                fn set_shading_color_source(&mut self, source: u32) {
                    self.rec.log.push(format!("shadesrc {source}"));
                }
                fn lock_vb(&mut self, count: u32) -> *mut Dx7StdColorVertex {
                    if count > 0x960 - self.rec.position {
                        self.rec.position = 0;
                    }
                    self.rec.log.push(format!("lock {count}"));
                    self.rec.vb.as_mut_ptr()
                }
                fn unlock_vb(&mut self) -> LongResult {
                    self.rec.log.push("unlock".into());
                    self.rec.force_unlock.unwrap_or(11)
                }
                fn vb_position(&self) -> u32 {
                    self.rec.position
                }
                fn advance_vb(&mut self, count: u32) {
                    self.rec.position += count;
                }
                fn draw_primitive(&mut self, primitive: u32, start: u32, count: u32) -> i32 {
                    if self.rec.busy > 0 {
                        self.rec.busy -= 1;
                        self.rec.log.push("drawprim-busy".into());
                        return crate::dx7::draw::WAS_STILL_DRAWING;
                    }
                    self.rec.log.push(format!("drawprim {primitive} VB {start} {count}"));
                    self.rec.dump_range(start, count);
                    0
                }
                fn draw_indexed(&mut self, primitive: u32, start: u32, count: u32, indices: *const u16, n: u32) -> i32 {
                    if self.rec.busy > 0 {
                        self.rec.busy -= 1;
                        self.rec.log.push("drawprim-busy".into());
                        return crate::dx7::draw::WAS_STILL_DRAWING;
                    }
                    let mut line = format!("drawidx {primitive} VB {start} {count}");
                    for i in 0..n {
                        let v = unsafe { *indices.add(i as usize) };
                        line.push_str(&format!(" {v}"));
                    }
                    self.rec.log.push(line);
                    self.rec.dump_range(start, count);
                    0
                }
                fn yield_now(&mut self) {
                    self.rec.log.push("sleep 0".into());
                }
            }
        };
    }
    pub(crate) use impl_draw_host_for_rec;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn um_floor_and_ceil_follow_the_rounded_value() {
        assert_eq!(um_floor(2.5), 2); // rounds to 2 (even), not above the input
        assert_eq!(um_floor(3.5), 3); // rounds to 4, above the input: down
        assert_eq!(um_floor(-2.5), -3);
        assert_eq!(um_ceil(2.5), 3);
        assert_eq!(um_ceil(3.5), 4);
        assert_eq!(um_ceil(-2.5), -2);
    }
}
