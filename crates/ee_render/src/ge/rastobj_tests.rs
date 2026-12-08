//! Unit tests for `EeGeRasterizer` (`rastobj.rs`).

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Mutex;

use super::*;

/// The statics are process-wide: the tests that touch them take this lock.
static STATICS: Mutex<()> = Mutex::new(());

thread_local! {
    static LOG: RefCell<Vec<(EeGeRastOp, isize, isize)>> = const { RefCell::new(Vec::new()) };
}

unsafe fn log_host(_owner: *mut c_void, op: EeGeRastOp, _obj: *mut c_void, a: isize, b: isize) -> isize {
    LOG.with(|l| l.borrow_mut().push((op, a, b)));
    match op {
        EeGeRastOp::FontNew => 0x100,
        EeGeRastOp::TextNew => 0x200,
        EeGeRastOp::NameNew => 0x300,
        EeGeRastOp::ModelBoundingRadius | EeGeRastOp::ModelGraphicsRadius => 2.0f32.to_bits() as isize,
        EeGeRastOp::ModelCenter => {
            // SAFETY: a points at a point
            unsafe { *(a as *mut Ge3DPoint) = Ge3DPoint { x: 0.0, y: 5.0, z: 0.0 } };
            0
        }
        _ => 0,
    }
}

fn ops() -> Vec<(EeGeRastOp, isize, isize)> {
    LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

#[test]
fn the_whole_constructor_and_destructor_without_a_device_are_the_plain_ones() {
    let _lock = STATICS.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the mock host answers every operation
    unsafe {
        let p = ee_ge_rast_new_drawing(log_host, 0x10 as *mut c_void, 0x20 as *const c_void, None, None);
        assert!(!crate::ge::list2d::ready(), "no executor given: the draw list stays the tests'");
        let made: Vec<EeGeRastOp> = ops().into_iter().map(|o| o.0).collect();
        assert_eq!(made.first(), Some(&EeGeRastOp::NameNew));
        assert_eq!(made.len(), 11);
        // ee_dx7r_destroy_all with no DX7 rasterizer is this call (the dx7 module is not in the tests)
        crate::ge::rastobj::EeGeRasterizer::destroy(p);
        let gone: Vec<EeGeRastOp> = ops().into_iter().map(|o| o.0).collect();
        use EeGeRastOp::*;
        assert_eq!(gone, [FontDereference, TextDelete, LockDestroy, NameDelete]);
    }
}

#[test]
fn the_constructor_makes_the_debug_text_and_the_destructor_releases_it_in_order() {
    let _lock = STATICS.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the mock host answers every operation
    unsafe {
        let p = ee_ge_rast_new(log_host, 0x10 as *mut c_void, 0x20 as *const c_void);
        let made: Vec<EeGeRastOp> = ops().into_iter().map(|o| o.0).collect();
        use EeGeRastOp::*;
        assert_eq!(
            made,
            [
                NameNew,
                LockCreate,
                Verify,
                FontNew,
                TextNew,
                TextSetAlignment,
                TextSetFgColor,
                TextSetBgColor,
                TextSetFont,
                TextSetIsTransparent,
                TextSetLocation
            ]
        );
        assert_eq!(ee_ge_rast_get(p, EeGeRastVal::Culling), 2);
        assert_eq!(ee_ge_rast_get(p, EeGeRastVal::ScreenId), 1);
        assert_eq!(ee_ge_rast_get(p, EeGeRastVal::IsActivated), 0);
        assert_eq!(*ee_ge_rast_color(p, false), WHITE);
        crate::ge::rastobj::EeGeRasterizer::destroy(p);
        let gone: Vec<EeGeRastOp> = ops().into_iter().map(|o| o.0).collect();
        assert_eq!(gone, [FontDereference, TextDelete, LockDestroy, NameDelete]);
    }
}

#[test]
fn a_screen_record_starts_as_the_original_and_deactivate_releases_its_surfaces() {
    let _lock = STATICS.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the mock host answers every operation
    unsafe {
        let p = ee_ge_rast_new(log_host, 0x10 as *mut c_void, 0x20 as *const c_void);
        ee_ge_rast_add_screen(p, 0x40 as *mut c_void);
        let s = &mut *ee_ge_rast_screen(p, 0);
        assert!(ee_ge_rast_screen(p, 1).is_null());
        assert_eq!(s.screen as usize, 0x40);
        assert!(s.wait_for_vsync && !s.is_screen_activated && !s.has_texture);
        assert_eq!((s.fog.density, s.fog.start, s.fog.end, s.fog.scale), (1.0, 0.0, 1.0, 1.0));
        assert_eq!(s.viewport, GeViewport::default());
        s.primary_surface = 0x51 as *mut c_void;
        s.texture = 0x52 as *mut c_void;
        ops();
        crate::ge::rastobj::EeGeRasterizer::deactivate(p);
        let released: Vec<(EeGeRastOp, isize, isize)> = ops();
        assert_eq!(released.len(), 2);
        assert_eq!(released[0].0, EeGeRastOp::SurfaceDereference);
        assert_eq!(released[1].0, EeGeRastOp::TextureDereference);
        assert_eq!(ee_ge_rast_get(p, EeGeRastVal::ScreenCount), 0);
        crate::ge::rastobj::EeGeRasterizer::destroy(p);
    }
}

#[test]
fn the_setters_record_each_state_and_the_fog_range_its_scale() {
    let _lock = STATICS.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the mock host answers every operation
    unsafe {
        let p = ee_ge_rast_new(log_host, 0x10 as *mut c_void, 0x20 as *const c_void);
        ee_ge_rast_add_screen(p, 0x40 as *mut c_void);
        ee_ge_rast_screen_set(p, 0, EeGeRastState::ZCompare, 7);
        ee_ge_rast_screen_set(p, 0, EeGeRastState::FogDensity, 0.25f32.to_bits() as isize);
        ee_ge_rast_screen_set(p, 0, EeGeRastState::WaitForVSync, 0);
        ee_ge_rast_set_blending(p, 0, 5, 6);
        ee_ge_rast_set_fog_range(p, 0, 2.0, 6.0);
        let s = &*ee_ge_rast_screen(p, 0);
        assert_eq!((s.z_compare, s.blend_source, s.blend_destination), (7, 5, 6));
        assert_eq!((s.fog.density, s.fog.start, s.fog.end, s.fog.scale), (0.25, 2.0, 6.0, 0.25));
        assert!(!s.wait_for_vsync);
        ee_ge_rast_set_ambient_color(p, &EeGeRastColor { red: 1.0, green: 0.5, blue: 0.25 });
        ee_ge_rast_set_ambient_intensity(p, 2.0);
        assert_eq!(*ee_ge_rast_color(p, true), EeGeRastColor { red: 2.0, green: 1.0, blue: 0.5 });
        ee_ge_rast_set_ambient_color(p, &EeGeRastColor { red: 0.5, green: 0.5, blue: 0.5 });
        assert_eq!(*ee_ge_rast_color(p, true), EeGeRastColor { red: 1.0, green: 1.0, blue: 1.0 });
        crate::ge::rastobj::EeGeRasterizer::destroy(p);
    }
}

#[test]
fn a_failed_activation_clears_the_active_rasterizer() {
    let _lock = STATICS.lock().unwrap_or_else(|e| e.into_inner());
    unsafe fn failing(_o: *mut c_void, op: EeGeRastOp, _x: *mut c_void, _a: isize, _b: isize) -> isize {
        if op == EeGeRastOp::ActivateRasterizer {
            9
        } else {
            0
        }
    }
    // SAFETY: the host answers every operation
    unsafe {
        let p = ee_ge_rast_new(failing, 0x10 as *mut c_void, 0x20 as *const c_void);
        ee_ge_rast_set_active(0x99 as *mut c_void);
        assert_eq!(crate::ge::rastobj::EeGeRasterizer::activate(p), 9);
        assert!(ee_ge_rast_active().is_null());
        assert_eq!(ee_ge_rast_get(p, EeGeRastVal::IsActivated), 0);
        let q = ee_ge_rast_new(log_host, 0x11 as *mut c_void, 0x20 as *const c_void);
        assert_eq!(crate::ge::rastobj::EeGeRasterizer::activate(q), 0);
        assert_eq!(ee_ge_rast_active() as usize, 0x11);
        crate::ge::rastobj::EeGeRasterizer::deactivate(q);
        assert!(ee_ge_rast_active().is_null());
        crate::ge::rastobj::EeGeRasterizer::destroy(p);
        crate::ge::rastobj::EeGeRasterizer::destroy(q);
        ops();
    }
}

#[test]
fn the_rasterizer_list_appends_answers_and_clears() {
    let _lock = STATICS.lock().unwrap_or_else(|e| e.into_inner());
    ee_ge_rast_list(0, std::ptr::null_mut(), 0);
    ee_ge_rast_list(1, 0x10 as *mut c_void, 0);
    ee_ge_rast_list(1, 0x20 as *mut c_void, 0);
    assert_eq!(ee_ge_rast_list(2, std::ptr::null_mut(), 0) as usize, 2);
    assert_eq!(ee_ge_rast_list(3, std::ptr::null_mut(), 1) as usize, 0x20);
    assert!(ee_ge_rast_list(3, std::ptr::null_mut(), 2).is_null());
    ee_ge_rast_list(0, std::ptr::null_mut(), 0);
    assert_eq!(ee_ge_rast_list(2, std::ptr::null_mut(), 0) as usize, 0);
}

#[test]
fn the_pixel_size_of_a_sphere_scales_by_the_half_width_and_a_negative_width_is_the_whole_view() {
    let _lock = STATICS.lock().unwrap_or_else(|e| e.into_inner());
    let v = GeViewport { perspective_scale: 2.0, orthographic_scale: 0.5, half_width: 100.0, ..GeViewport::default() };
    let camera = Ge3DPoint { x: 0.0, y: 10.0, z: 0.0 };
    // perspective: (x+r)*2/10 - (x-r)*2/10 = 0.4 r
    assert_eq!(pixel_width(&v, camera, 5.0, false), 0.4 * 5.0 * 100.0);
    // a camera point at y 0 has no width
    assert_eq!(pixel_width(&v, Ge3DPoint { y: 0.0, ..camera }, 5.0, false), 0.0);
    // orthographic: 2r * 0.5
    assert_eq!(pixel_width(&v, camera, 5.0, true), 5.0 * 100.0);
    // a negative radius gives a negative width: the whole view
    assert_eq!(pixel_width(&v, camera, -5.0, true), 200.0);
}
