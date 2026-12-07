//! EEGraphics::RenderTo (was EEGraphics.cpp): a capture of the current view, or of the whole map top-down tile by
//! tile into a new surface of the asked width (the post-game map), zooming out until a tile fits the window, the
//! camera restored afterwards. The GE math is ee_base's (the very functions the C++ inlines forward to: the line's
//! solve, the planes' intersection, the transformation's point apply and orientation, UMCos, UMRint); each C++ call
//! or member is a case of EEGraphics.cpp's `EECore10OpA`. The doubles and floats are the C++'s, in its order.
//!
//! Only a game with a window runs this (a screenshot, the post-game map); no gate reaches the post-game map.

use std::ffi::c_void;

use ee_base::math::types::{Ge3DLine, Ge3DPlane, Ge3DPoint, GeRectangle, GeTransformation};
use ee_base::math::um::{lrintf, um_cos};
use ee_render::dx7::api::SurfaceDescription;

use super::rast::rast;
use super::{cptr, h, hd, pa, ptr, O, P};

/// RenderTo's constants (the unit's .rdata: the free camera's capture rectangle, scaled by 0.64; the floats widened)
const RT_CAPTURE_LEFT: f32 = 0.0;
const RT_CAPTURE_RIGHT: f32 = 1600.0;
const RT_CAPTURE_TOP: f32 = 35.0;
const RT_CAPTURE_BOTTOM: f32 = 1085.0;
const RT_CAPTURE_SCALE: f32 = 0.64;
const RT_MINUS_ONE: f64 = -1.0;
const RT_EPSILON: f64 = 0.001f32 as f64;
const RT_MINUS_HALF: f64 = -0.5;
const RT_HALF: f64 = 0.5;
const RT_TILE_FACTOR: f64 = 0.707_106_77_f32 as f64;
const RT_ONE: f64 = 1.0;
/// `kSurfaceSystemMemory`.
const RT_SURFACE_SYSTEM_MEMORY: u32 = 4;

/// `UMCeil`: rounds to nearest, then steps up when that went down.
fn um_ceil(value: f32) -> i32 {
    let mut result = lrintf(value) as i32;
    if (result as f32) < value {
        result += 1;
    }
    result
}

/// `GE3DLine::SolveForZ(z, t, point)`: the point written only when the line is not parallel.
fn solve_for_z(line: &Ge3DLine, z: f32, point: &mut Ge3DPoint) {
    if let Some((_, p)) = line.solve_for_z_point(z) {
        *point = p;
    }
}

fn world_transformation() -> GeTransformation {
    super::records::g_rts().mTransformation
}

fn world_line() -> Ge3DLine {
    super::records::g_rts().mLine
}

/// `EEScreenCapture` (ee/EEGraphics.h, EEGraphics.cpp asserts the layout): the asked width (-1: the render target),
/// the surface, the done event, a post-game capture.
#[repr(C)]
pub(crate) struct ScreenCapture {
    pub(crate) width: i32,
    pub(crate) surface: *mut c_void,
    pub(crate) done: *mut c_void,
    pub(crate) post_game: bool,
}

/// The capture request at `capture`.
pub(crate) fn capture_of<'a>(capture: P) -> &'a mut ScreenCapture {
    // SAFETY: a live EEScreenCapture (the requester waits for its event)
    unsafe { &mut *(capture as *mut ScreenCapture) }
}

fn ortho_rectangle() -> GeRectangle {
    let mut r = GeRectangle::default();
    h(O::RtViewportOrthoRectangle, 0, &[ptr(&mut r)]);
    r
}

fn zoom() -> f32 {
    super::camera_io::zoom()
}

fn set_zoom(z: f32) {
    super::camera_io::set_zoom(z);
}

fn camera_changed() {
    super::camera_io::set_changed();
    super::camera_io::update(0.0);
}

/// SetLocation(location, false, true), SetChanged, Update(0).
fn camera_to(location: &Ge3DPoint) {
    super::camera_io::set_location(location, false, true);
    camera_changed();
}

fn width_of(r: &GeRectangle) -> f32 {
    r.right - r.left
}

fn height_of(r: &GeRectangle) -> f32 {
    r.bottom - r.top
}

/// The graphics object's record (rts graphics.rs; the object is its record).
fn record(g: *mut c_void) -> *mut crate::rts::graphics::EeRtsGraphicsFields {
    g.cast()
}

/// EEGraphics' constructor body (after RTSGraphics'): the frame lock mode 0, the message-queue-done event, and the
/// main viewport registered for the Rust readers (ee_gfx input_views.rs).
pub fn ee_gamecpp_gfx_construct(g: *mut c_void) {
    let f = record(g);
    // SAFETY: the object under construction's record; its event slot
    let created = unsafe {
        (*f).mLockMode = 0;
        ee_base::ts::ee_ts_event_new(core::ptr::addr_of_mut!((*f).mMessageQueueDone).cast(), true) == 0
    };
    crate::gamecpp::gameops_direct::verify(0, &[created as i64, 78], &[]);
    // SAFETY: gViewport lives as long as the program
    unsafe {
        ee_render::gfx::input_views::ee_gfx_main_viewport_set(super::global_objects::gViewport.as_mut_ptr().cast())
    };
}

/// EEGraphics' destructor body: the main viewport unregistered, the scene released, the event destroyed.
pub fn ee_gamecpp_gfx_destruct(g: *mut c_void) {
    // SAFETY: a null viewport unregisters it
    unsafe { ee_render::gfx::input_views::ee_gfx_main_viewport_set(std::ptr::null_mut()) };
    super::render_object::ee_gamecpp_ro_release_scene();
    // SAFETY: the event the constructor made
    unsafe { ee_base::ts::ee_ts_event_free((*record(g)).mMessageQueueDone.cast()) };
}

/// EEGraphics::PostMessage50AAndWait: the queue-done message (0x50a) posted, then a wait until the graphics thread
/// has handled every earlier message; the post's result. (`g` is gGraphics, live while the game runs: only Rust
/// calls it.)
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn ee_gamecpp_gfx_post_50a_and_wait(g: *mut c_void) -> i32 {
    #[cfg(not(test))]
    // SAFETY: the live graphics object and its event
    unsafe {
        let result = crate::rts::graphics::post(g, 0x50a, 0, 0);
        if result == 0 {
            ee_base::ts::ee_ts_event_wait((*record(g)).mMessageQueueDone.cast(), u32::MAX);
        }
        result
    }
    #[cfg(test)]
    {
        let _ = g;
        0
    }
}

/// `Render(false, false)`: one frame without the mouse pointer or the flip.
fn render_frame(g: P) {
    #[cfg(not(test))]
    // SAFETY: the live graphics object (the graphics thread's)
    unsafe {
        crate::rts::graphics::ee_rts_graphics_render(g as *mut c_void, false, false)
    };
    #[cfg(test)]
    let _ = g;
}

/// EEGraphics::RenderTo (its member forwards here).
#[cfg_attr(test, allow(unused_assignments))]
pub fn ee_gamecpp_gfx_render_to(g: *mut c_void, capture: *mut c_void) {
    let (g, capture) = (g as P, capture as P);
    let width_slot: *mut i32 = &mut capture_of(capture).width;
    let surface_slot = &mut capture_of(capture).surface as *mut *mut c_void as P;
    let the_zoom = zoom();
    let screen = super::global_objects::with_pref(|p| p.mScreenID) as i64;
    let saved_orthographic_view = h(O::RoOrthographic, 0, &[]) != 0;
    let mut row: i32 = 0;
    let mut column: i32 = 0;
    // SAFETY: gB529065
    let saved_b529065 = super::globals::get!(gB529065);

    h(O::WorldReadLock, 0, &[]);
    super::globals::set!(gB529065, true);
    // SAFETY: the capture's mWidth (read and written only here, between C++ calls)
    if unsafe { *width_slot } == -1 {
        render_frame(g);
        capture_of(capture).surface = super::rast::rast_on(screen as u32).render_target();
    } else {
        let saved_location = super::camera_io::location();
        let mut saved_view = GeRectangle::default();
        h(O::RtViewportViewRectangle, 0, &[ptr(&mut saved_view)]);
        let saved_orthographic = ortho_rectangle();
        let mut source = GeRectangle::default();
        let (window_width, window_height): (u32, u32);
        if !crate::gamecpp::globals::get!(gFreeCamera) {
            window_width = (super::records::settings().mGameWindowWidth as i64) as u32;
            window_height = (super::records::settings().mGameWindowHeight as i64) as u32;
        } else {
            window_width = 1024;
            window_height = 768;
            source.left = RT_CAPTURE_SCALE * RT_CAPTURE_LEFT;
            source.right = RT_CAPTURE_SCALE * RT_CAPTURE_RIGHT;
            source.top = RT_CAPTURE_SCALE * RT_CAPTURE_TOP;
            source.bottom = RT_CAPTURE_SCALE * RT_CAPTURE_BOTTOM;
            h(O::ViewportSetViewRectangle, 0, &[cptr(&source)]);
        }
        super::global_objects::with_pref(|p| p.mB5D6 = true);
        rast().set_projection_mode(0);
        set_zoom(1.0);
        camera_changed();
        let mut transformation = world_transformation();
        let orientation = transformation.orientation();
        let cos = um_cos(1.570_796_4_f32 - orientation.pitch * -1.0f32) as f64;
        let map_width = (crate::gamecpp::records::world_map_rts().mL195610 as i64) as i32;
        let map_height = (crate::gamecpp::records::world_map_rts().mL195614 as i64) as i32;
        let aspect = map_width as f64 / map_height as f64;
        // SAFETY: as above
        unsafe {
            if aspect > RT_ONE {
                *width_slot = (*width_slot as f64 / (aspect * cos)) as i32;
            }
        }
        let view = ortho_rectangle();
        let mut view_width = width_of(&view) as f64;
        let mut view_height = height_of(&view) as f64;
        let the_map_height = map_height as f64;
        // SAFETY: as above
        let mut ratio = unsafe { *width_slot } as f64 / the_map_height;
        let mut tile_width = ratio * view_width * RT_TILE_FACTOR;
        let mut tile_height = tile_width * cos;
        while tile_width > window_width as f64 || (window_height as f64) < tile_height {
            if zoom() <= 0.0 {
                // SAFETY: as above
                unsafe {
                    *width_slot /= 2;
                    ratio = *width_slot as f64 / the_map_height;
                }
                set_zoom(1.0);
            } else {
                set_zoom(zoom() - 0.1f32);
            }
            camera_changed();
            let view = ortho_rectangle();
            view_width = width_of(&view) as f64;
            view_height = height_of(&view) as f64;
            tile_width = ratio * view_width * RT_TILE_FACTOR;
            tile_height = tile_width * cos;
        }

        // SAFETY: as above
        let capture_width = unsafe { *width_slot };
        let description = SurfaceDescription {
            mType: RT_SURFACE_SYSTEM_MEMORY,
            mPixelFormat: h(O::RtTargetPixelFormat, 0, &[screen]) as u32,
            mSurfaceVolatility: 0,
            mWidth: capture_width as u32,
            mHeight: (capture_width as f64 * aspect * cos) as u32,
            m14: 0,
            mMipLevelCount: 0,
            mPixelDepth: h(O::RtTargetPixelDepth, 0, &[screen]) as u32,
            mIs3DRenderable: false,
            mIsTransparencyEnabled: false,
            mNoAlpha: false,
        };
        let result = h(O::RtCreateSurface, 0, &[cptr(&description), pa(surface_slot), screen]);
        crate::gamecpp::gameops_direct::verify(0, &[(result == 0) as i64, 810], &[]);

        let fraction_x =
            description.mWidth as f64 / tile_width - (description.mWidth as f64 / tile_width) as i32 as f64;
        let fraction_y =
            description.mHeight as f64 / tile_height - (description.mHeight as f64 / tile_height) as i32 as f64;
        let tile_height_f = tile_height as f32;
        source.bottom = tile_height_f;
        source.top = 0.0;
        let tile_width_f = tile_width as f32;
        source.right = tile_width_f;
        source.left = 0.0;
        h(O::ViewportSetViewRectangle, 0, &[cptr(&source)]);
        let mut destination = GeRectangle { bottom: tile_height_f, left: 0.0, right: tile_width_f, top: 0.0 };

        let mut front = Ge3DPlane::default();
        let mut left = Ge3DPlane::default();
        h(O::RtMeshFrontPlane, 0, &[ptr(&mut front)]);
        h(O::RtMeshLeftPlane, 0, &[ptr(&mut left)]);
        // GE3DLine's default: the origin, along +x (kept when the planes are parallel)
        let corner = left.intersects(&front).unwrap_or(Ge3DLine {
            start: Ge3DPoint::default(),
            direction: ee_base::math::types::GeVector { x: 1.0, y: 0.0, z: 0.0 },
        });
        let mut location = Ge3DPoint { x: corner.start.x, y: corner.start.y, z: 0.0 };
        camera_to(&location);

        transformation = world_transformation();
        let mut row_step = Ge3DPoint {
            x: (view_width * RT_HALF) as f32,
            y: 0.0,
            z: (hd(O::RtViewportYClipping, 0, &[], &[]) as f64 * view_height * RT_MINUS_HALF) as f32,
        };
        location = transformation.apply_point(row_step);
        let mut line = world_line();
        line.start = location;
        solve_for_z(&line, 0.0, &mut location);
        camera_to(&location);

        let columns = um_ceil(description.mWidth as f32 / tile_width_f) as f32 as i32;
        let rows = um_ceil(description.mHeight as f32 / tile_height_f) as f32 as i32;
        let column_step = Ge3DPoint { x: view_width as f32, y: 0.0, z: 0.0 };
        loop {
            loop {
                super::globals::set!(gB529066, false);
                super::globals::set!(gCameraFollowing, false);
                super::globals::set!(gB529068, false);
                render_frame(g);
                if destination.bottom > description.mHeight as f32 {
                    destination.bottom = description.mHeight as f32;
                }
                if destination.right > description.mWidth as f32 {
                    destination.right = description.mWidth as f32;
                }
                #[cfg(not(test))]
                crate::rts::ge_direct::surf_copy(
                    super::rast::rast_on(screen as u32).render_target() as usize,
                    capture_of(capture).surface as usize,
                    &mut source as *mut GeRectangle as *mut f32,
                    &mut destination as *mut GeRectangle as *mut f32,
                );
                column += 1;
                destination.left = (column as f64 * tile_width) as f32;
                destination.right = ((column + 1) as f64 * tile_width) as f32;
                transformation = world_transformation();
                location = transformation.apply_point(column_step);
                line = world_line();
                line.start = location;
                solve_for_z(&line, 0.0, &mut location);
                camera_to(&location);
                if column + 1 == columns && fraction_x > RT_EPSILON {
                    source.right = (fraction_x * tile_width) as f32;
                }
                if column >= columns {
                    break;
                }
            }
            row += 1;
            destination.top = (row as f64 * tile_height) as f32;
            destination.bottom = ((row + 1) as f64 * tile_height) as f32;
            column = 0;
            destination.right = tile_width_f;
            destination.left = 0.0;
            source.right = tile_width_f;
            source.left = 0.0;
            if row + 1 == rows && fraction_y > RT_EPSILON {
                source.bottom = (fraction_y * tile_height) as f32;
            }
            line = world_line();
            line.start = corner.start;
            solve_for_z(&line, 0.0, &mut location);
            camera_to(&location);
            row_step.z =
                (hd(O::RtViewportYClipping, 0, &[], &[]) as f64 * (row as f64 + RT_HALF) * view_height * RT_MINUS_ONE)
                    as f32;
            transformation = world_transformation();
            location = transformation.apply_point(row_step);
            line = world_line();
            line.start = location;
            solve_for_z(&line, 0.0, &mut location);
            camera_to(&location);
            if row >= rows {
                break;
            }
        }

        h(O::ViewportSetViewRectangle, 0, &[cptr(&saved_view)]);
        h(O::RtSetViewportOrthoRectangle, 0, &[cptr(&saved_orthographic)]);
        super::global_objects::with_pref(|p| p.mB5D6 = saved_orthographic_view);
        rast().set_projection_mode(1);
        set_zoom(the_zoom);
        super::camera_io::set_location(&saved_location, false, true);
        camera_changed();
    }
    super::globals::set!(gB529066, false);
    super::globals::set!(gCameraFollowing, false);
    super::globals::set!(gB529068, false);
    super::globals::set!(gB529065, saved_b529065);
    h(O::WorldReadUnlock, 0, &[]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ceiling_rounds_to_nearest_then_steps_up() {
        assert_eq!(um_ceil(2.0), 2);
        assert_eq!(um_ceil(2.2), 3);
        assert_eq!(um_ceil(2.5), 3);
        assert_eq!(um_ceil(2.7), 3);
        assert_eq!(um_ceil(-0.5), 0);
        assert_eq!(RT_EPSILON, 0.0010000000474974513);
        assert_eq!(RT_TILE_FACTOR as f32, 0.707_106_77_f32);
    }

    #[test]
    fn a_parallel_line_keeps_the_point() {
        let line = Ge3DLine { start: Ge3DPoint { x: 1.0, y: 2.0, z: 3.0 }, direction: Default::default() };
        let mut p = Ge3DPoint { x: 9.0, y: 9.0, z: 9.0 };
        solve_for_z(&line, 0.0, &mut p);
        assert_eq!(p, Ge3DPoint { x: 9.0, y: 9.0, z: 9.0 });
        let line = Ge3DLine {
            start: Ge3DPoint { x: 1.0, y: 2.0, z: 4.0 },
            direction: ee_base::math::types::GeVector { x: 1.0, y: 0.0, z: -2.0 },
        };
        solve_for_z(&line, 0.0, &mut p);
        assert_eq!(p, Ge3DPoint { x: 3.0, y: 2.0, z: 0.0 });
    }
}
