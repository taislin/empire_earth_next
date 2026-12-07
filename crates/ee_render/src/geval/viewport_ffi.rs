//! The C ABI of `GEViewport`'s math (`viewport.rs`).

use crate::geval::viewport::GeViewport;
use ee_base::math::types::{Ge3DPlane, GeRectangle, GeTransformation};

// ---- GEViewport ----

/// `GEViewport()`.
pub fn ee_ge_viewport_default(out: &mut GeViewport) {
    *out = GeViewport::default();
}

/// `GEViewport::GetFrustrumWorldPlanes(rectangle, planes, orthographic)`: the six planes into `out`.
pub fn ee_ge_viewport_frustum_planes(
    v: &GeViewport,
    rectangle: &GeRectangle,
    orthographic: bool,
    out: &mut [Ge3DPlane; 6],
) {
    *out = v.frustum_world_planes(rectangle, orthographic);
}

/// `GEViewport::SetFieldOfView`.
pub fn ee_ge_viewport_set_field_of_view(v: &mut GeViewport, field_of_view: f32) {
    v.set_field_of_view(field_of_view);
}

/// `GEViewport::SetFrontClippingDistance`.
pub fn ee_ge_viewport_set_front(v: &mut GeViewport, distance: f32) {
    v.set_front_clipping_distance(distance);
}

/// `GEViewport::SetRearClippingDistance`.
pub fn ee_ge_viewport_set_rear(v: &mut GeViewport, distance: f32) {
    v.set_rear_clipping_distance(distance);
}

/// `GEViewport::SetViewRectangle`.
pub fn ee_ge_viewport_set_view_rectangle(v: &mut GeViewport, rectangle: &GeRectangle) {
    v.set_view_rectangle(rectangle);
}

/// `GEViewport::SetCamera`.
pub fn ee_ge_viewport_set_camera(v: &mut GeViewport, camera: &GeTransformation) {
    v.set_camera(camera);
}

/// `GEViewport::SetOrthographicRectangle`.
pub fn ee_ge_viewport_set_orthographic_rectangle(v: &mut GeViewport, rectangle: &GeRectangle) {
    v.set_orthographic_rectangle(rectangle);
}

/// `GEViewport::SetDepthRange`.
pub fn ee_ge_viewport_set_depth_range(v: &mut GeViewport, near: f32, far: f32) {
    v.near_depth = near;
    v.far_depth = far;
}
