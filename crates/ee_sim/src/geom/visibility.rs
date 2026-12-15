//! Shared physical model visibility tests for rendering, picking and sound updates.

use crate::geom::viewport::GeViewport;
use crate::world::unit::ModelVolumes;
use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation, GeVector};

/// Resolve a frame from the same immutable model data in both consumers.
pub fn frame_visible(
    location: &GeTransformation,
    scale: f32,
    info: &crate::geom::model_info::ModelInfo,
    frame: u32,
    viewport: &GeViewport,
    orthographic: bool,
) -> bool {
    let frame = &info.frames[frame as usize];
    model_visible(location, scale, &frame.internal, info.center, frame.radius, &frame.bbox, viewport, orthographic)
}

/// `GEPhysicalModel::Intersects(viewport, orthographic)`: whether a model placed at `location` with `scale`, at a
/// frame with `internal` transform, `center`, bounding `radius` and `bbox`, can be visible in the viewport: its
/// bounding sphere against the four side planes and the clip distances, or (orthographic) its box against the
/// orthographic rectangle.
#[allow(clippy::too_many_arguments)]
pub fn model_visible(
    location: &GeTransformation,
    scale: f32,
    internal: &GeTransformation,
    center: Ge3DPoint,
    radius: f32,
    bbox: &GeBoundingBox,
    viewport: &GeViewport,
    orthographic: bool,
) -> bool {
    let mut transform = location.compose(internal);
    if scale != 1.0 {
        transform.scale(scale, scale, scale);
        for i in 0..3 {
            transform.m[i][3] = location.m[i][3];
        }
    }
    if !orthographic {
        let point = transform.apply_point(center);
        let camera_point = viewport.camera_inverse.apply_point(point);
        let radius = radius * scale;
        let scaled = |n: GeVector| GeVector::new(n.x * radius, n.y * radius, n.z * radius);
        let left = scaled(viewport.left_plane.normal);
        let right = scaled(viewport.right_plane.normal);
        let top = scaled(viewport.top_plane.normal);
        let bottom = scaled(viewport.bottom_plane.normal);
        if camera_point.y + radius < viewport.front_clipping_distance
            || camera_point.y - radius > viewport.rear_clipping_distance
        {
            return false;
        }
        let offset = |v: GeVector| Ge3DPoint::new(camera_point.x + v.x, camera_point.y + v.y, camera_point.z + v.z);
        viewport.left_plane.is_point_on_or_above(offset(left))
            && viewport.right_plane.is_point_on_or_above(offset(right))
            && viewport.top_plane.is_point_on_or_above(offset(top))
            && viewport.bottom_plane.is_point_on_or_above(offset(bottom))
    } else {
        let camera_transform = viewport.camera_inverse.compose(&transform);
        let b = bbox.transform(&camera_transform);
        let scale = -viewport.y_clipping_plane;
        let r = &viewport.orthographic_rectangle;
        !(b.top_right_back.y < viewport.front_clipping_distance
            || b.bottom_left_front.y > viewport.rear_clipping_distance
            || b.top_right_back.x < r.left
            || r.right < b.bottom_left_front.x
            || b.top_right_back.z < r.bottom * scale
            || b.bottom_left_front.z > r.top * scale)
    }
}

/// [`model_visible`] of a built model a unit's physical model keeps as its bounding volumes (the farm's ground): its
/// internal transform is the identity.
pub fn volumes_visible(
    location: &GeTransformation,
    scale: f32,
    volumes: &ModelVolumes,
    viewport: &GeViewport,
    orthographic: bool,
) -> bool {
    let internal = GeTransformation::IDENTITY;
    model_visible(location, scale, &internal, volumes.center, volumes.radius, &volumes.bbox, viewport, orthographic)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::math::types::GeRectangle;

    fn viewport() -> GeViewport {
        GeViewport::new(
            GeRectangle { bottom: 768.0, left: 0.0, right: 1024.0, top: 0.0 },
            GeRectangle { bottom: 300.0, left: -400.0, right: 400.0, top: -300.0 },
            GeTransformation::IDENTITY,
            1.0,
            100.0,
            1.0,
        )
    }

    #[test]
    fn a_model_is_visible_inside_the_frustum_and_not_behind_the_camera() {
        let v = viewport();
        let b = GeBoundingBox::new(Ge3DPoint::new(-1.0, -1.0, -1.0), Ge3DPoint::new(1.0, 1.0, 1.0));
        let mut at = GeTransformation::IDENTITY;
        at.m[1][3] = 20.0;
        let id = GeTransformation::IDENTITY;
        assert!(model_visible(&at, 1.0, &id, Ge3DPoint::default(), 1.0, &b, &v, false));
        assert!(model_visible(&at, 2.0, &id, Ge3DPoint::default(), 1.0, &b, &v, true));
        at.m[1][3] = -20.0;
        assert!(!model_visible(&at, 1.0, &id, Ge3DPoint::default(), 1.0, &b, &v, false));
        assert!(!model_visible(&at, 1.0, &id, Ge3DPoint::default(), 1.0, &b, &v, true));
        // far to the side, perspective: outside the left plane; a huge radius reaches back in
        at.m[1][3] = 20.0;
        at.m[0][3] = -200.0;
        assert!(!model_visible(&at, 1.0, &id, Ge3DPoint::default(), 1.0, &b, &v, false));
        assert!(model_visible(&at, 1.0, &id, Ge3DPoint::default(), 300.0, &b, &v, false));
    }
}
