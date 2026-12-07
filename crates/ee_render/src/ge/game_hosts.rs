//! The game's constructors of the GE objects whose inline C++ constructors name their host (lle/GEBitmap.h,
//! GELine.h, GERhombus.h, GEText.h, GEMaterial.h, GEFont.h): the same objects over the game's two hosts,
//! `GEVertexHost` and `GEObjectHost` (GEBitmap.cpp, C linkage), which this module names, so no unit that constructs
//! one names a symbol of GEBitmap.cpp (tools/cpp_deps.py: the UI's units drew 40 edges to it for the hosts alone).
//! The hosted constructors stay for the tests' own hosts.

use std::ffi::c_void;

use ee_base::math::types::Ge2DPoint;

use crate::ge::bmpobj::{ee_ge_bmp_new, EeGeBitmap, EeGeBmpOp};
use crate::ge::prim::{ee_ge_prim_new, ee_ge_prim_new_line, EeGePrim, EeGePrimKind};
use crate::ge::smallobj::{ee_ge_font_new, ee_ge_mat_new, ee_ge_text_new, EeGeFont, EeGeMat, EeGeObjOp, EeGeText};

#[cfg(not(test))]
#[allow(non_snake_case)]
unsafe fn GEVertexHost(_: *mut c_void, op: EeGeBmpOp, obj: *mut c_void, a: isize, b: isize) -> isize {
    use crate::ge::cppobj;
    // SAFETY: the host contract
    unsafe {
        match op {
            EeGeBmpOp::RasterVertexArray => cppobj::made::vertex_array_make(a as u32, b as u32) as isize,
            EeGeBmpOp::VertexDelete => {
                cppobj::made::vertex_array_free(obj);
                0
            }
            EeGeBmpOp::TexDereference => {
                crate::ge::texobj_tex::ee_ge_tex_dereference(cppobj::counted(obj as usize));
                0
            }
            _ => 0,
        }
    }
}

#[cfg(not(test))]
#[allow(non_snake_case)]
unsafe fn GEObjectHost(_: *mut c_void, op: EeGeObjOp, obj: *mut c_void, _: isize, _: isize) -> isize {
    use crate::ge::cppobj;
    // SAFETY: the host contract
    unsafe {
        match op {
            EeGeObjOp::TexDereference => {
                crate::ge::texobj_tex::ee_ge_tex_dereference(cppobj::counted(obj as usize));
                0
            }
            EeGeObjOp::RefDereference => {
                cppobj::release(obj as usize);
                0
            }
            _ => 0,
        }
    }
}

// the tests construct over their own hosts: these two stand in for the game's (never called)
#[cfg(test)]
#[allow(non_snake_case)]
unsafe fn GEVertexHost(_: *mut c_void, _: EeGeBmpOp, _: *mut c_void, _: isize, _: isize) -> isize {
    unreachable!("the game's vertex host in a test")
}
#[cfg(test)]
#[allow(non_snake_case)]
unsafe fn GEObjectHost(_: *mut c_void, _: EeGeObjOp, _: *mut c_void, _: isize, _: isize) -> isize {
    unreachable!("the game's object host in a test")
}

/// `GEBitmap()` over the game's vertex host.
///
/// # Safety
/// `owner` is the C++ bitmap, live until `crate::ge::bmpobj::EeGeBitmap::destroy`.
pub unsafe fn ee_ge_game_bmp_new(owner: *mut c_void) -> *mut EeGeBitmap {
    // SAFETY: the caller's contract; the game's host
    unsafe { ee_ge_bmp_new(GEVertexHost, owner) }
}

/// `GELine()`, `GEPoint()`, `GERhombus()` over the game's vertex host.
///
/// # Safety
/// As [`ee_ge_game_bmp_new`].
pub unsafe fn ee_ge_game_prim_new(owner: *mut c_void, kind: EeGePrimKind) -> *mut EeGePrim {
    // SAFETY: as above
    unsafe { ee_ge_prim_new(GEVertexHost, owner, kind) }
}

/// `GELine(start, end, start colour, end colour, opacity)` over the game's vertex host.
///
/// # Safety
/// As [`ee_ge_game_bmp_new`]; the pointers are valid.
pub unsafe fn ee_ge_game_prim_new_line(
    owner: *mut c_void,
    start: *const Ge2DPoint,
    end: *const Ge2DPoint,
    start_color: *const c_void,
    end_color: *const c_void,
    opacity: f32,
) -> *mut EeGePrim {
    // SAFETY: as above
    unsafe { ee_ge_prim_new_line(GEVertexHost, owner, start, end, start_color, end_color, opacity) }
}

/// `GEText(font)` over the game's object host.
///
/// # Safety
/// `owner` is the C++ text, live until `ee_ge_text_destroy`.
pub unsafe fn ee_ge_game_text_new(owner: *mut c_void, font: *mut c_void) -> *mut EeGeText {
    // SAFETY: as above
    unsafe { ee_ge_text_new(GEObjectHost, owner, font) }
}

/// `GEMaterial(screens, lods)` over the game's object host.
///
/// # Safety
/// `owner` is the C++ material, live until `ee_ge_mat_destroy`.
pub unsafe fn ee_ge_game_mat_new(owner: *mut c_void, screens: u32, lods: u32) -> *mut EeGeMat {
    // SAFETY: as above
    unsafe { ee_ge_mat_new(GEObjectHost, owner, screens, lods) }
}

/// `GEFont(name, size, style, quality)` over the game's object host.
///
/// # Safety
/// `owner` is the C++ font, live until `ee_ge_font_destroy`; `name` is a `UString`.
pub unsafe fn ee_ge_game_font_new(
    owner: *mut c_void,
    name: *const c_void,
    size: u32,
    style: u32,
    quality: u32,
) -> *mut EeGeFont {
    // SAFETY: as above
    unsafe { ee_ge_font_new(GEObjectHost, owner, name, size, style, quality) }
}

/// `GEWindow(window, width, height, depth, full_screen)` over the game's object host.
///
/// # Safety
/// `owner` is the C++ window, live until `ee_ge_win_destroy`.
pub unsafe fn ee_ge_game_win_new(
    owner: *mut c_void,
    window: *mut c_void,
    width: u32,
    height: u32,
    depth: u32,
    is_full_screen: bool,
) -> *mut crate::ge::smallobj::EeGeWin {
    // SAFETY: the caller's contract
    unsafe { crate::ge::smallobj::ee_ge_win_new(GEObjectHost, owner, window, width, height, depth, is_full_screen) }
}

unsafe fn noop_man_host(
    _: *mut c_void,
    _: crate::ge::manobj::EeGeManOp,
    _: *mut c_void,
    _: isize,
    _: isize,
    _: isize,
) -> isize {
    0
}

unsafe fn tset_dereference(texture: *mut c_void) {
    #[cfg(not(test))]
    // SAFETY: live GETexture* (counted object)
    unsafe {
        crate::ge::texobj_tex::ee_ge_tex_dereference(crate::ge::cppobj::counted(texture as usize));
    }
    #[cfg(test)]
    let _ = texture;
}

/// `GEModelManager(path)` over the game's Rust host.
///
/// # Safety
/// `owner` and `path` are live.
pub unsafe fn ee_ge_game_modman_new(owner: *mut c_void, path: *mut c_void) -> *mut crate::ge::manobj::EeGeModelManager {
    // SAFETY: the caller's contract
    unsafe { crate::ge::manobj::ee_ge_modman_new(noop_man_host, owner, path) }
}

/// `GETextureManager(path)` over the game's Rust host.
///
/// # Safety
/// `owner` and `path` are live.
pub unsafe fn ee_ge_game_texman_new(
    owner: *mut c_void,
    path: *mut c_void,
) -> *mut crate::ge::texobj::EeGeTextureManager {
    // SAFETY: the caller's contract
    unsafe { crate::ge::texobj::ee_ge_texman_new(noop_man_host, owner, path) }
}

/// Allocates a C++-compatible `GETextureSet*` (`Box::into_raw(Box::new(EeGeTextureSet*))`) in Rust.
pub fn tset_make(width: u32, height: u32, coverage: u32) -> *mut c_void {
    Box::into_raw(Box::new(crate::ge::texset::ee_ge_tset_new(width, height, coverage, tset_dereference))).cast()
}

unsafe fn tm_game_host(_: *mut c_void, op: crate::ge::tmobj::EeGeTmOp, obj: *mut c_void, _: isize, _: isize) -> isize {
    if op == crate::ge::tmobj::EeGeTmOp::SetDelete && !obj.is_null() {
        // SAFETY: `obj` was allocated by `tset_make`
        unsafe {
            let ts = *Box::from_raw(obj as *mut *mut crate::ge::texset::EeGeTextureSet);
            crate::ge::texset::ee_ge_tset_free(ts);
        }
    }
    0
}

/// `GETerrainMesh()` over the game's Rust host (frees Rust-allocated `GETextureSet*`s).
///
/// # Safety
/// `owner` is the live `GETerrainMesh*`.
pub unsafe fn ee_ge_tm_game_new(owner: *mut c_void) -> *mut crate::ge::tmobj::EeGeTerrainMesh {
    // SAFETY: `tm_game_host` and `owner` satisfy `ee_ge_tm_new`'s contract
    unsafe { crate::ge::tmobj::ee_ge_tm_new(tm_game_host, owner) }
}

#[cfg(not(test))]
unsafe fn noop_rast_host(
    _: *mut c_void,
    _: crate::ge::rastobj::EeGeRastOp,
    _: *mut c_void,
    _: isize,
    _: isize,
) -> isize {
    0
}

#[cfg(not(test))]
unsafe fn draw2d_game(rasterizer: *mut c_void, screen: u32, cmd: *const crate::ge::list2d::EeGeDraw2D) -> i32 {
    use crate::ge::cppobj;
    use crate::ge::list2d::EeGeDraw2DKind;
    // SAFETY: live rasterizer and draw command
    unsafe {
        let cmd = &*cmd;
        match cmd.kind {
            EeGeDraw2DKind::TextClipped => {
                let text = cmd.object;
                let font = crate::ge::smallobj::ee_ge_text_font(cppobj::plain(text as usize));
                let fb = crate::ge::smallobj::ee_ge_font_bitmap(cppobj::counted(font as usize));
                if !fb.is_null() {
                    crate::ge::fbobj::ee_ge_fb_draw(cppobj::counted(fb as usize), text, &cmd.clip, rasterizer, 0)
                } else {
                    let surf = if !cmd.surface.is_null() {
                        cmd.surface
                    } else {
                        (*crate::ge::rastobj::ee_ge_rast_screen(cppobj::plain(rasterizer as usize), screen))
                            .secondary_surface
                    };
                    let gx = crate::dx7::surfobj::ee_dx7sf_gx(cppobj::counted(surf as usize));
                    crate::dx7::draw_ffi::ee_dx7r_draw_text_clipped(
                        text,
                        (&cmd.clip as *const ee_base::math::types::GeRectangle).cast(),
                        gx,
                    )
                }
            }
            EeGeDraw2DKind::Text => {
                let gx = crate::dx7::surfobj::ee_dx7sf_gx(cppobj::counted(cmd.surface as usize));
                crate::dx7::draw_ffi::ee_dx7r_draw_text(cmd.object, core::ptr::null(), gx)
            }
            _ => 0,
        }
    }
}

/// `GERasterizer(name)` over the game's Rust hosts and 2D draw callback.
///
/// # Safety
/// `owner` is the live C++ `GERasterizer`, `name` a live `const UString*`.
pub unsafe fn ee_ge_game_rast_new(owner: *mut c_void, name: *const c_void) -> *mut crate::ge::rastobj::EeGeRasterizer {
    #[cfg(not(test))]
    // SAFETY: the caller's contract
    unsafe {
        crate::ge::rastobj::ee_ge_rast_new_drawing(noop_rast_host, owner, name, Some(draw2d_game), Some(GEVertexHost))
    }
    #[cfg(test)]
    {
        let _ = (owner, name);
        core::ptr::null_mut()
    }
}

#[cfg(not(test))]
unsafe fn noop_dx7r_host(
    _: *mut c_void,
    _: crate::dx7::rastobj::EeDx7RastOp,
    _: *mut c_void,
    _: isize,
    _: isize,
) -> isize {
    0
}

#[cfg(not(test))]
unsafe fn dx7_window_error(error: *const std::ffi::c_char) {
    // SAFETY: `error` is a NUL-terminated error string from `PlatWindowLastError` (or NULL).
    let msg = unsafe {
        if error.is_null() {
            ""
        } else {
            std::ffi::CStr::from_ptr(error).to_str().unwrap_or("")
        }
    };
    let mut line = Vec::with_capacity(16 + msg.len() + 1);
    line.extend_from_slice(b"CreateAWindow: ");
    line.extend_from_slice(msg.as_bytes());
    line.push(b'\n');
    ee_base::error::debug_out(&line);
}

#[cfg(not(test))]
unsafe fn probe_new_window(window: *mut c_void, width: u32, height: u32, style: u32) -> *mut c_void {
    let b = Box::into_raw(Box::new(core::ptr::null_mut::<crate::ge::smallobj::EeGeWin>()));
    // SAFETY: `b` is live until `WindowDelete` frees it.
    unsafe { *b = crate::ge::game_hosts::ee_ge_game_win_new(b.cast(), window, width, height, style, true) };
    b.cast()
}

#[cfg(not(test))]
unsafe fn dx7_game_obj_host(op: crate::dx7::surfobj::EeDx7ObjOp, obj: *mut c_void, a: isize, _: isize) -> isize {
    use crate::dx7::surfobj::EeDx7ObjOp;
    // SAFETY: `ProbeWindow` passes `GEWindow**` in `a`; `WindowDelete` passes a probe window from `probe_new_window`.
    unsafe {
        match op {
            EeDx7ObjOp::ProbeWindow => crate::dx7::scrobj::ee_dx7sc_create_window(
                ee_base::plat_core::sim::gPlatSimMode.get() != 0,
                0.0,
                0.0,
                16,
                16,
                c"".as_ptr(),
                2,
                a as *mut *mut c_void,
                probe_new_window,
                dx7_window_error,
            ) as isize,
            EeDx7ObjOp::WindowDelete => {
                if !obj.is_null() {
                    let w = *Box::from_raw(obj as *mut *mut crate::ge::smallobj::EeGeWin);
                    crate::ge::smallobj::ee_ge_win_destroy(w);
                }
                0
            }
            _ => 0,
        }
    }
}

/// `DX7Screen::CreateAWindow` for the game window (uses `gPlatSimMode`, `ESDebugOut` error logging, and Rust
/// `GEWindow` allocation).
///
/// # Safety
/// `title` is a NUL-terminated C string; `out_window` is a valid pointer.
#[cfg(not(test))]
pub unsafe fn ee_dx7sc_game_create_window(
    x: f32,
    y: f32,
    width: u32,
    height: u32,
    title: *const std::ffi::c_char,
    style: u32,
    out_window: *mut *mut c_void,
) -> i32 {
    // SAFETY: the caller's contract
    unsafe {
        crate::dx7::scrobj::ee_dx7sc_create_window(
            ee_base::plat_core::sim::gPlatSimMode.get() != 0,
            x,
            y,
            width,
            height,
            title,
            style,
            out_window,
            probe_new_window,
            dx7_window_error,
        )
    }
}

/// Deletes a Rust-allocated `GEWindow*` (from `ee_dx7sc_game_create_window` / `probe_new_window`).
///
/// # Safety
/// `win` is NULL or a live `GEWindow*` allocated by `probe_new_window`.
#[cfg(not(test))]
pub unsafe fn ge_win_delete(win: *mut c_void) {
    if !win.is_null() {
        // SAFETY: `win` was allocated by `probe_new_window`
        unsafe {
            let w = *Box::from_raw(win as *mut *mut crate::ge::smallobj::EeGeWin);
            crate::ge::smallobj::ee_ge_win_destroy(w);
        }
    }
}

/// `GERasterizer(name, tnl)`'s DX7 half over the game's Rust hosts.
///
/// # Safety
/// `owner` and `base` are live.
#[cfg(not(test))]
pub unsafe fn ee_ge_game_dx7r_new(
    owner: *mut c_void,
    base: *mut crate::ge::rastobj::EeGeRasterizer,
    tnl: bool,
) -> *mut crate::dx7::rastobj::EeDx7Rasterizer {
    // SAFETY: the caller's contract
    unsafe {
        crate::dx7::surfobj::set_game_obj_host(dx7_game_obj_host);
        crate::dx7::rastobj::ee_dx7r_new_direct(noop_dx7r_host, owner, base, tnl)
    }
}

#[cfg(test)]
mod tests {
    // the constructors are the hosted ones (bmpobj.rs, prim.rs and smallobj.rs test those); here only that each
    // names the game's host and nothing else
    #[test]
    fn the_game_constructors_exist() {
        let f: [usize; 6] = [
            super::ee_ge_game_bmp_new as *const () as usize,
            super::ee_ge_game_prim_new as *const () as usize,
            super::ee_ge_game_prim_new_line as *const () as usize,
            super::ee_ge_game_text_new as *const () as usize,
            super::ee_ge_game_mat_new as *const () as usize,
            super::ee_ge_game_font_new as *const () as usize,
        ];
        assert!(f.iter().all(|p| *p != 0));
    }
}
