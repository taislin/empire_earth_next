//! `GEModel`'s geometry (`GEModel.cpp`): the frames' bounding boxes, the centre and radii, the vertex normals and the
//! graphics transform, as the built models (`renderer::built_models`) and the model draws use them. No simulation
//! caller, but the C++'s `f32` order is kept anyway.

use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation, GeVector};
use ee_base::math::um::sqrt;

/// `ComputeBoundingBoxes` for one frame: from the first point, each axis takes a smaller value as its minimum,
/// else a larger one as its maximum; then `Define`.
pub fn frame_box(points: &[Ge3DPoint]) -> GeBoundingBox {
    let first = points.first().copied().unwrap_or_default();
    let (mut min, mut max) = (first, first);
    for p in points {
        if p.x < min.x {
            min.x = p.x;
        } else if p.x > max.x {
            max.x = p.x;
        }
        if p.y < min.y {
            min.y = p.y;
        } else if p.y > max.y {
            max.y = p.y;
        }
        if p.z < min.z {
            min.z = p.z;
        } else if p.z > max.z {
            max.z = p.z;
        }
    }
    GeBoundingBox::new(min, max)
}

/// `ComputeBoundingVolumes`' centre: the mean of every frame's two corners (`1 / (frames * 2)` times the sums).
pub fn center(boxes: &[GeBoundingBox]) -> Ge3DPoint {
    let scale = 1.0f32 / (boxes.len() as u32 as f32 * 2.0);
    let (mut x, mut y, mut z) = (0.0f32, 0.0f32, 0.0f32);
    for b in boxes {
        let (min, max) = (b.bottom_left_front, b.top_right_back);
        x += min.x + max.x;
        y += min.y + max.y;
        z += min.z + max.z;
    }
    Ge3DPoint { x: scale * x, y: scale * y, z: scale * z }
}

/// `ComputeBoundingVolumes`' radius of one frame: the root of the largest squared distance from the centre.
pub fn radius(center: Ge3DPoint, points: &[Ge3DPoint]) -> f32 {
    let mut largest = 0.0f32;
    for &p in points {
        let d = center.distance_to_squared(p);
        if d > largest {
            largest = d;
        }
    }
    sqrt(largest)
}

/// `ComputeModelNormals` for one frame: each LOD 0 triangle's (p3 - p1) x (p2 - p1), unnormalized, summed into its
/// three corners, then every sum normalized. An index past the points reads a zero point and adds nowhere (the
/// C++ read and wrote past its arrays).
pub fn vertex_normals(points: &[Ge3DPoint], indices: &[u32]) -> Vec<GeVector> {
    let mut sums = vec![GeVector::default(); points.len()];
    let at = |i: u32| points.get(i as usize).copied().unwrap_or_default();
    for t in indices.as_chunks::<3>().0 {
        let (p1, p2, p3) = (at(t[0]), at(t[1]), at(t[2]));
        let e1 = GeVector { x: p2.x - p1.x, y: p2.y - p1.y, z: p2.z - p1.z };
        let e2 = GeVector { x: p3.x - p1.x, y: p3.y - p1.y, z: p3.z - p1.z };
        let n = e2.cross(e1);
        for &i in t {
            if let Some(s) = sums.get_mut(i as usize) {
                s.x += n.x;
                s.y += n.y;
                s.z += n.z;
            }
        }
    }
    for s in sums.iter_mut() {
        s.normalize();
    }
    sums
}

/// `PrepareTransforms`' graphics transform: post x (the 3x3 of internal x pre scaled, its translation kept).
pub fn graphics_transform(
    internal: &GeTransformation,
    pre: &GeTransformation,
    post: &GeTransformation,
    scale: f32,
) -> GeTransformation {
    let t = internal.compose(pre);
    let mut scaled = GeTransformation::default();
    for r in 0..3 {
        for c in 0..3 {
            scaled.m[r][c] = t.m[r][c] * scale;
        }
        scaled.m[r][3] = t.m[r][3];
    }
    scaled.m[3] = [0.0, 0.0, 0.0, 1.0];
    post.compose(&scaled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f32, y: f32, z: f32) -> Ge3DPoint {
        Ge3DPoint::new(x, y, z)
    }

    #[test]
    fn a_box_takes_the_minimum_before_the_maximum() {
        // the else: a point below the first point's x never raises the maximum
        let b = frame_box(&[p(1.0, 1.0, 1.0), p(0.0, 2.0, -1.0), p(3.0, 0.0, 5.0)]);
        assert_eq!(b.bottom_left_front, p(0.0, 0.0, -1.0));
        assert_eq!(b.top_right_back, p(3.0, 2.0, 5.0));
        assert_eq!((b.width, b.height, b.depth), (3.0, 6.0, 2.0));
    }

    #[test]
    fn centre_and_radius() {
        let boxes = [
            GeBoundingBox::new(p(0.0, 0.0, 0.0), p(2.0, 2.0, 2.0)),
            GeBoundingBox::new(p(2.0, 2.0, 2.0), p(4.0, 4.0, 4.0)),
        ];
        let c = center(&boxes);
        assert_eq!(c, p(2.0, 2.0, 2.0));
        assert_eq!(radius(c, &[p(2.0, 2.0, 2.0), p(2.0, 5.0, 6.0)]), 5.0);
        assert_eq!(radius(c, &[]), 0.0);
    }

    #[test]
    fn normals_point_from_the_winding() {
        let n = vertex_normals(&[p(0.0, 0.0, 0.0), p(1.0, 0.0, 0.0), p(0.0, 1.0, 0.0), p(9.0, 9.0, 9.0)], &[0, 1, 2]);
        // (p3 - p1) x (p2 - p1) = y x x = -z; the unused vertex stays zero
        assert_eq!(n[0], GeVector::new(0.0, 0.0, -1.0));
        assert_eq!(n[3], GeVector::default());
        // an index past the end adds nowhere
        let n = vertex_normals(&[p(0.0, 0.0, 0.0), p(1.0, 0.0, 0.0)], &[0, 1, 7]);
        assert_eq!(n.len(), 2);
    }

    #[test]
    fn the_graphics_transform_scales_the_rotation_only() {
        let mut internal = GeTransformation::IDENTITY;
        internal.m[0][3] = 5.0;
        let t = graphics_transform(&internal, &GeTransformation::IDENTITY, &GeTransformation::IDENTITY, 2.0);
        assert_eq!(t.m[0], [2.0, 0.0, 0.0, 5.0]);
        assert_eq!(t.m[3], [0.0, 0.0, 0.0, 1.0]);
    }
}
