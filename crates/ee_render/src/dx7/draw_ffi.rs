//! Rasterizer draw calls for shared GE objects. The host reads object fields between device calls.
#![allow(clippy::missing_safety_doc, clippy::unnecessary_cast)]

use core::ffi::c_void;

use crate::dx7::draw2d::{self, Draw2DHost, Handle, LongResult};
use crate::dx7::gx::{yield_now, RawDevice, RawGx, RawHost};
use crate::dx7::rastobj::{EeDx7RastOp, EeDx7Rasterizer};
use crate::dx7::state::ScreenState;
use crate::dx7::vertex::Dx7StdColorVertex;
use crate::ge::cppobj;
use crate::ge::prim::{ee_ge_prim_texture, ee_ge_prim_vertices, EeGePrim};
use crate::ge::rastobj::{ee_ge_rast_get, EeGeRastVal};
use crate::ge::texobj_tex::{ee_ge_tex_corner, ee_ge_tex_frame_uv_size, EeGeTexture};
/// The game's host: one rasterizer, one screen.
pub(crate) struct Host {
    pub rast: *mut EeDx7Rasterizer,
    pub screen: u32,
    pub state: *mut ScreenState,
}

impl Host {
    /// The draw host of screen `screen`.
    fn new(rast: &mut EeDx7Rasterizer, screen: u32) -> Host {
        let state = rast.record(screen);
        Host { rast, screen, state }
    }

    /// The drawing lock, entered or left.
    fn lock(&mut self, op: EeDx7RastOp) {
        // SAFETY: the rasterizer is live for the draw call; the host's contract
        unsafe {
            let lock = ee_ge_rast_get((&*self.rast).base(), EeGeRastVal::DrawingAccess) as Handle;
            EeDx7Rasterizer::op(self.rast, op, lock, 0, 0);
        }
    }

    fn device(&self) -> RawDevice {
        RawDevice(unsafe { (*self.state).mDevice })
    }

    fn vb(&self) -> *mut c_void {
        unsafe { (*self.state).mVertexBuffer }
    }
}

impl Draw2DHost for Host {
    fn enter(&mut self) {
        self.lock(EeDx7RastOp::LockEnter);
    }
    fn leave(&mut self) {
        self.lock(EeDx7RastOp::LockLeave);
    }
    fn set_2d_mode(&mut self) {
        // SAFETY: the rasterizer is live for the draw call
        unsafe { (&mut *self.rast).set_2d_mode(self.screen) };
    }
    fn set_texture(&mut self, texture: Handle) {
        // SAFETY: as above
        unsafe { EeDx7Rasterizer::set_texture(self.rast, texture, self.screen) };
    }
    fn lock_vb(&mut self, count: u32) -> *mut Dx7StdColorVertex {
        // SAFETY: the record is live for the draw call (`LockVB`)
        crate::dx7::raster::lock_vb(&mut RawGx, &mut RawHost, unsafe { &mut *self.state }, count)
            as *mut Dx7StdColorVertex
    }
    fn unlock_vb(&mut self) -> LongResult {
        crate::dx7::raster::unlock_vb(&mut RawGx, &mut RawHost, self.vb()) as LongResult
    }
    fn vb_position(&self) -> u32 {
        unsafe { (*self.state).mVertexBufferPosition as u32 }
    }
    fn advance_vb(&mut self, count: u32) {
        unsafe { (*self.state).mVertexBufferPosition += count as u32 };
    }
    fn draw_primitive(&mut self, primitive: u32, start: u32, count: u32) -> i32 {
        self.device().draw_primitive(primitive, self.vb(), start, count)
    }
    fn yield_now(&mut self) {
        yield_now();
    }
    fn line_texture(&mut self, lines: Handle) -> Handle {
        unsafe { ee_ge_prim_texture(prim_at(lines, 0), self.screen) }
    }
    fn line_vertices(&mut self, lines: Handle, index: u32) -> *mut Dx7StdColorVertex {
        unsafe { cppobj::vertices(ee_ge_prim_vertices(prim_at(lines, index)) as usize) as *mut Dx7StdColorVertex }
    }
    fn texture_frame(&mut self, texture: Handle) -> (f32, [f32; 2]) {
        // SAFETY: a live texture (`GetFrameUVSize`, `GetFrameTopLeftCorner`)
        unsafe {
            let t: *mut EeGeTexture = cppobj::counted(texture as usize);
            let c = *ee_ge_tex_corner(t);
            (ee_ge_tex_frame_uv_size(t), [c.u, c.v])
        }
    }
}
/// Element `index` of a `GELine` array: each element is one pointer, its Rust object (ee_ge prim.rs).
///
/// # Safety
/// `array` holds more than `index` elements.
unsafe fn prim_at(array: Handle, index: u32) -> *const EeGePrim {
    *array.cast::<*const EeGePrim>().add(index as usize)
}

pub unsafe fn ee_dx7r_draw_lines(rast: *mut EeDx7Rasterizer, screen: u32, lines: Handle, count: u32) -> i32 {
    let mut h = Host::new(&mut *rast, screen);
    draw2d::draw_lines(&mut h, lines, count)
}
