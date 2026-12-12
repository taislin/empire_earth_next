//! DX7 line lists still used by world effects. The two recorded C++ line cases
//! are retained verbatim in golden_lines.txt.
use crate::dx7::vertex::Dx7StdColorVertex;
use core::ffi::c_void;

/// A C++ object seen from Rust.
pub type Handle = *mut c_void;

/// `GERasterizer::kErrorOK` style results are plain `long`s; DX7Rasterizer never inspects them beyond returning them.
pub type LongResult = i32;

/// The `GXERR_WASSTILLDRAWING` every draw retries on.
pub(crate) const WAS_STILL_DRAWING: i32 = (0x8876_0000u32 | 540) as i32;

pub(crate) const PT_LINELIST: u32 = 2;

/// The line-nudge of `Draw(GELine*)` (`kLineOffset`).
const LINE_OFFSET: f32 = 0.001;

/// Access to the rasterizer, current screen and GE lines for one draw call.
pub trait Draw2DHost {
    fn enter(&mut self);
    fn leave(&mut self);
    fn set_2d_mode(&mut self);
    fn set_texture(&mut self, texture: Handle);
    /// `LockVB`: the vertex buffer's base pointer (the caller offsets by [`Draw2DHost::vb_position`]).
    fn lock_vb(&mut self, count: u32) -> *mut Dx7StdColorVertex;
    fn unlock_vb(&mut self) -> LongResult;
    fn vb_position(&self) -> u32;
    fn advance_vb(&mut self, count: u32);
    /// `DrawPrimitiveVB` once: the caller retries on [`WAS_STILL_DRAWING`].
    fn draw_primitive(&mut self, primitive: u32, start: u32, count: u32) -> i32;
    /// `PlatSleep(0)`.
    fn yield_now(&mut self);
    /// `GELine[0].GetTexture(screen)`.
    fn line_texture(&mut self, lines: Handle) -> Handle;
    /// `GELine[index]`'s two vertices.
    fn line_vertices(&mut self, lines: Handle, index: u32) -> *mut Dx7StdColorVertex;
    /// `GetFrameUVSize` and `GetFrameTopLeftCorner` of the texture.
    fn texture_frame(&mut self, texture: Handle) -> (f32, [f32; 2]);
}

unsafe fn remap_uv(v: *mut Dx7StdColorVertex, size: f32, corner: [f32; 2]) {
    let tu = unsafe { (*v).tu };
    let tv = unsafe { (*v).tv };
    unsafe {
        (*v).tu = tu * size + corner[0];
        (*v).tv = tv * size + corner[1];
    }
}

/// `Draw(GELine*, count)`: one line list, both ends nudged by 0.001; only each line's first vertex UV is remapped in
/// place into the texture frame (a null texture: no remap).
pub fn draw_lines(h: &mut impl Draw2DHost, lines: Handle, count: u32) -> LongResult {
    let vertex_count = count * 2;
    h.enter();
    h.set_2d_mode();
    let texture = h.line_texture(lines);
    let has_texture = !texture.is_null();
    h.set_texture(texture);
    let locked = h.lock_vb(vertex_count);
    let mut buffer = unsafe { locked.add(h.vb_position() as usize) };
    for i in 0..count {
        let vertices = h.line_vertices(lines, i);
        if has_texture {
            let (size, corner) = h.texture_frame(texture);
            if size != 1.0 {
                unsafe { remap_uv(vertices, size, corner) };
            }
        }
        unsafe {
            core::ptr::copy_nonoverlapping(vertices, buffer, 2);
            (*buffer).x += LINE_OFFSET;
            (*buffer).y += LINE_OFFSET;
            (*buffer.add(1)).x += LINE_OFFSET;
            (*buffer.add(1)).y += LINE_OFFSET;
            buffer = buffer.add(2);
        }
    }
    let result = h.unlock_vb();
    let start = h.vb_position();
    while h.draw_primitive(PT_LINELIST, start, vertex_count) == WAS_STILL_DRAWING {
        h.yield_now();
    }
    h.advance_vb(vertex_count);
    h.leave();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = include_str!("golden_lines.txt");

    fn golden_section(name: &str) -> Vec<&'static str> {
        let header = format!("=== {name}");
        let mut lines = GOLDEN.lines();
        assert!(lines.any(|line| line == header), "missing section {name}");
        lines.take_while(|line| !line.starts_with("=== ")).collect()
    }
    /// Bits of a float, as the golden file prints them.
    fn b(f: f32) -> String {
        format!("{:08x}", f.to_bits())
    }

    /// The vertex buffer, the log and the object names, as the scratch generator's stubs had them.
    struct Rec {
        pub log: Vec<String>,
        pub vb: Vec<Dx7StdColorVertex>,
        pub position: u32,
        pub busy: u32,
    }

    fn tex_name(h: Handle, names: &[(Handle, &str)]) -> String {
        if h.is_null() {
            return "NULL".into();
        }
        names.iter().find(|(p, _)| *p == h).map(|(_, n)| n.to_string()).unwrap_or_else(|| "?".into())
    }

    impl Rec {
        fn new() -> Rec {
            Rec { log: Vec::new(), vb: vec![Dx7StdColorVertex::default(); 0x960 + 8], position: 0, busy: 0 }
        }

        fn dump_v(&self, i: u32) -> String {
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

        fn dump_range(&mut self, start: u32, count: u32) {
            for i in 0..count {
                let s = self.dump_v(start + i);
                self.log.push(s);
            }
        }
    }
    /// The generator's vertex filler (`V` in the scratch source).
    fn cv(s: f32) -> Dx7StdColorVertex {
        Dx7StdColorVertex {
            x: s + 1.1,
            y: s + 2.2,
            z: s + 3.3,
            nx: 0.1,
            ny: 0.2,
            nz: 0.3,
            color: 0x8011_2233u32.wrapping_add(s as u32),
            tu: s * 0.125,
            tv: 1.0 - s * 0.0625,
        }
    }

    struct Host {
        rec: Rec,
        names: Vec<(Handle, &'static str)>,
        frames: Vec<(Handle, f32, [f32; 2])>,
        // Line arrays map to a texture and per-element vertices.
        objects: Vec<(Handle, Handle, Vec<*mut Dx7StdColorVertex>)>,
    }
    impl Draw2DHost for Host {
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
            let n = tex_name(texture, &self.names);
            self.rec.log.push(format!("settex {n}"));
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
            11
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
                return WAS_STILL_DRAWING;
            }
            self.rec.log.push(format!("drawprim {primitive} VB {start} {count}"));
            self.rec.dump_range(start, count);
            0
        }
        fn yield_now(&mut self) {
            self.rec.log.push("sleep 0".into());
        }
        fn line_texture(&mut self, l: Handle) -> Handle {
            self.objects.iter().find(|o| o.0 == l).unwrap().1
        }
        fn line_vertices(&mut self, l: Handle, i: u32) -> *mut Dx7StdColorVertex {
            self.objects.iter().find(|o| o.0 == l).unwrap().2[i as usize]
        }
        fn texture_frame(&mut self, t: Handle) -> (f32, [f32; 2]) {
            let f = self.frames.iter().find(|o| o.0 == t).unwrap();
            (f.1, f.2)
        }
    }

    fn handle(v: usize) -> Handle {
        v as Handle
    }

    fn host() -> Host {
        let (t1, t2) = (handle(0x100), handle(0x200));
        Host {
            rec: Rec::new(),
            names: vec![(t1, "T1"), (t2, "T2")],
            frames: vec![(t1, 0.5, [0.25, 0.125]), (t2, 1.0, [0.0, 0.0])],
            objects: Vec::new(),
        }
    }

    fn fmt_arr(v: &[Dx7StdColorVertex]) -> Vec<String> {
        v.iter().map(|x| format!("  arr {} {}", b(x.tu), b(x.tv))).collect()
    }

    fn assert_section(h: Host, section: &str) {
        let got = h.rec.log;
        let want = golden_section(section);
        assert_eq!(got, want, "section {section}");
    }

    fn finish(h: &mut Host, r: LongResult, arrs: &[Dx7StdColorVertex]) {
        h.rec.log.push(format!("ret {r}"));
        h.rec.log.extend(fmt_arr(arrs));
        h.rec.log.push(format!("pos {} polys 0", h.rec.position));
    }

    fn run_lines(tex: Handle, section: &str) {
        let mut h = host();
        let mut data: Vec<_> = (0..3).flat_map(|k| (0..2).map(move |i| cv(100.0 * k as f32 + i as f32))).collect();
        let base = data.as_mut_ptr();
        let vptrs = (0..3).map(|k| unsafe { base.add(k * 2) }).collect();
        h.objects.push((handle(2), tex, vptrs));
        let r = draw_lines(&mut h, handle(2), 3);
        finish(&mut h, r, &data);
        assert_section(h, section);
    }

    #[test]
    fn busy_device_retries_the_same_range_before_advancing() {
        let mut h = host();
        let mut data = [cv(1.0), cv(2.0)];
        h.objects.push((handle(2), core::ptr::null_mut(), vec![data.as_mut_ptr()]));
        h.rec.busy = 1;
        h.rec.position = 3;
        assert_eq!(draw_lines(&mut h, handle(2), 1), 11);
        assert_eq!(h.rec.position, 5);
        assert_eq!(&h.rec.log[5..8], &["drawprim-busy", "sleep 0", "drawprim 2 VB 3 2"]);
    }
    #[test]
    fn lines_with_texture_remap_first_vertex_only() {
        run_lines(handle(0x100), "lines_tex");
    }

    #[test]
    fn lines_without_texture_are_only_nudged() {
        run_lines(core::ptr::null_mut(), "lines_notex");
    }
}
