//! `GETerrainMesh`'s queries the simulation makes (`GETerrainMesh.cpp`): the height and normal under a map position,
//! the four map-edge planes, the tile closest to a point or a line, and a line's first hit on the terrain.
//!
//! These functions read the mesh's point and tile rows (`tmobj.rs`) in place through a `TerrainView` built per
//! call.
//! `unsigned long` is `c_ulong` and `long` is `c_long`, so index arithmetic wraps as the C++'s does on each data model.

use crate::ge::terrain_mesh::GeTmTile;
use ee_base::math::types::{Ge3DLine, Ge3DPlane, Ge3DPoint, GeVector};
use ee_base::math::um::lrintf;

/// `GETerrainMesh::GETMPoint`: height, quantized normal (a pointer into the quantized-vector table), colour index.
#[derive(Clone, Copy, Debug)]
pub struct GeTmPoint {
    pub z: f32,
    pub normal: *const GeVector,
    pub color_table_index: u8,
}

/// `GETerrainMesh::GETMPointRow` and `GETMTileRow`: the first map column, the count, and the row's items.
#[derive(Clone, Debug)]
pub struct GeTmRow<T> {
    pub start: u32,
    pub count: u32,
    pub items: Vec<T>,
}

impl<T> GeTmRow<T> {
    /// A row owning its items (`count == items.len()`).
    pub fn new(start: u32, items: Vec<T>) -> Self {
        let count = items.len() as u32;
        Self { start, count, items }
    }

    /// A span-only row (for geometry/plane tests that only inspect `start` and `count`).
    pub fn span(start: u32, count: u32) -> Self {
        Self { start, count, items: Vec::new() }
    }
}

/// What the queries read of a `GETerrainMesh`: its rows and its four map-edge planes (`mFrontPlane`, `mBackPlane`,
/// `mLeftPlane`, `mRightPlane`, contiguous in the class).
#[derive(Clone, Copy, Debug)]
pub struct GeTerrainView<'a> {
    pub point_rows: &'a [GeTmRow<GeTmPoint>],
    pub tile_rows: &'a [GeTmRow<GeTmTile>],
    pub planes: &'a [Ge3DPlane; 4],
}

const FRONT: usize = 0;
const BACK: usize = 1;
const LEFT: usize = 2;
const RIGHT: usize = 3;

/// `UMFloorUnsigned` on `unsigned long`: `lrintf` (a `long`), then down when it went up.
fn floor_unsigned(value: f32) -> u32 {
    let result = long_lrintf(value) as u32;
    if result as f32 > value {
        result.wrapping_sub(1)
    } else {
        result
    }
}

/// `UMFloor` on `long`.
pub(crate) fn floor(value: f32) -> i32 {
    let result = long_lrintf(value);
    if result as f32 > value {
        result.wrapping_sub(1)
    } else {
        result
    }
}

/// `lrintf` as a `long`: 32 bits on Windows (with the "indefinite" `INT_MIN`), 64 on LP64 (`LONG_MIN`).
fn long_lrintf(value: f32) -> i32 {
    if core::mem::size_of::<i32>() == 4 {
        lrintf(value) as i32
    } else {
        let rounded = value.round_ties_even();
        if (-9.223_372e18..9.223_372e18).contains(&rounded) {
            rounded as i64 as i32
        } else {
            i32::MIN
        }
    }
}

impl GeTerrainView<'_> {
    /// The point at map column `x` of point row `y` (`mPoints[x - mStart]`).
    pub(crate) fn point(&self, x: u32, y: u32) -> GeTmPoint {
        let row = &self.point_rows[y as usize];
        row.items[x.wrapping_sub(row.start) as usize]
    }

    fn plane(&self, index: usize) -> Ge3DPlane {
        self.planes[index]
    }

    /// `GetIsValidTile`.
    pub fn is_valid_tile(&self, x: u32, y: u32) -> bool {
        (y as usize) < self.tile_rows.len() && {
            let row = &self.tile_rows[y as usize];
            x.wrapping_sub(row.start) < row.count
        }
    }

    /// `GetMeshZ`: the height over the half of the tile the position is in (split along the 00-11 diagonal).
    pub fn mesh_z(&self, x: f32, y: f32) -> f32 {
        let tx = floor_unsigned(x);
        let ty = floor_unsigned(y);
        let fx = x - tx as f32;
        let fy = y - ty as f32;
        let inverse_x = 1.0 - fx;
        let (z00, z10, z11) = (
            self.point(tx, ty).z,
            self.point(tx.wrapping_add(1), ty).z,
            self.point(tx.wrapping_add(1), ty.wrapping_add(1)).z,
        );
        let a = z00 * inverse_x;
        let b = z11 * fx;
        let diagonal = b + a;
        if fy >= fx {
            let t = (fy - fx) / inverse_x;
            let z01 = self.point(tx, ty.wrapping_add(1)).z;
            return (z01 * inverse_x + b) * t + (1.0 - t) * diagonal;
        }
        let t = fy / fx;
        (z10 * fx + a) * (1.0 - t) + t * diagonal
    }

    /// `GetMeshNormal`: the four surrounding points' normals, interpolated bilinearly.
    ///
    /// # Safety
    /// The surrounding points' `normal` pointers are valid.
    pub unsafe fn mesh_normal(&self, x: f32, y: f32) -> GeVector {
        let tx = floor_unsigned(x);
        let ty = floor_unsigned(y);
        let fx = x - tx as f32;
        let fy = y - ty as f32;
        // SAFETY: the function's contract
        let (n00, n10, n01, n11) = unsafe {
            (
                *self.point(tx, ty).normal,
                *self.point(tx.wrapping_add(1), ty).normal,
                *self.point(tx, ty.wrapping_add(1)).normal,
                *self.point(tx.wrapping_add(1), ty.wrapping_add(1)).normal,
            )
        };
        let ix = 1.0 - fx;
        let bottom = GeVector::new(n00.x * ix + n10.x * fx, n00.y * ix + n10.y * fx, n00.z * ix + n10.z * fx);
        let top = GeVector::new(n01.x * ix + n11.x * fx, n01.y * ix + n11.y * fx, n01.z * ix + n11.z * fx);
        GeVector::new(
            bottom.x * (1.0 - fy) + top.x * fy,
            bottom.y * (1.0 - fy) + top.y * fy,
            bottom.z * (1.0 - fy) + top.z * fy,
        )
    }

    /// `GetClosestTile(point)`: a point outside the map is first moved onto the nearest edge planes, just inside.
    pub fn closest_tile_to_point(&self, point: Ge3DPoint) -> (i32, i32) {
        let mut p = point;
        let (front, back, left, right) = (self.plane(FRONT), self.plane(BACK), self.plane(LEFT), self.plane(RIGHT));
        // the line from the point along the plane's normal, to the plane (a nonzero normal always meets it; the C++
        // would read an uninitialized parameter otherwise, here 0)
        let onto = |p: Ge3DPoint, plane: &Ge3DPlane| {
            let line = Ge3DLine { start: p, direction: plane.normal };
            line.point_at(line.intersects_plane(plane).unwrap_or(0.0))
        };
        if left.is_point_on_or_below(p) {
            p = onto(p, &left);
            p.x += 0.001;
            p.y += 0.001;
        } else if right.is_point_on_or_below(p) {
            p = onto(p, &right);
            p.x -= 0.001;
            p.y -= 0.001;
        }
        if front.is_point_on_or_below(p) {
            p = onto(p, &front);
            p.x += 0.001;
            p.y -= 0.001;
        } else if back.is_point_on_or_below(p) {
            p = onto(p, &back);
            p.x -= 0.001;
            p.y += 0.001;
        }
        (floor(p.x), floor(p.y))
    }

    /// `GetClosestTile(line)`: the tile where the segment (t in 0..1) crosses a map-edge plane onto the map; else the
    /// tile closest to where the line reaches height 0, or to its start.
    pub fn closest_tile_to_line(&self, line: &Ge3DLine) -> (i32, i32) {
        let (front, back, left, right) = (self.plane(FRONT), self.plane(BACK), self.plane(LEFT), self.plane(RIGHT));
        let on_segment = |plane: &Ge3DPlane| line.intersects_plane(plane).filter(|t| *t >= 0.0 && *t <= 1.0);
        let mut point = Ge3DPoint::default();
        let mut found = false;
        let valid = |p: Ge3DPoint| self.is_valid_tile(floor_unsigned(p.x), floor_unsigned(p.y));
        if let Some(t) = on_segment(&left) {
            point = line.point_at(t);
            found = valid(point);
        } else if let Some(t) = on_segment(&right) {
            point = line.point_at(t);
            found = valid(point);
        }
        let front_t = on_segment(&front).filter(|_| !found);
        if let Some(t) = front_t {
            point = line.point_at(t);
            found = valid(point);
        } else if let Some(t) = on_segment(&back).filter(|_| !found) {
            point = line.point_at(t);
            found = valid(point);
        }
        if found {
            return (floor(point.x), floor(point.y));
        }
        let point = match line.solve_for_z_point(0.0) {
            Some((_, p)) => p,
            None => line.start,
        };
        self.closest_tile_to_point(point)
    }

    /// `DoesLineIntersectTile`: whether the line hits either triangle of the tile. `distance` is written whenever the
    /// line meets a triangle's plane, hit or not (the C++ writes through its reference).
    fn line_hits_tile(&self, line: &Ge3DLine, x: u32, y: u32, distance: &mut Option<f32>) -> bool {
        if !self.is_valid_tile(x, y) {
            return false;
        }
        let fx = x as f32;
        let fy = y as f32;
        let next_y = fy + 1.0;
        let next_x = fx + 1.0;
        let (z00, z01, z10) =
            (self.point(x, y).z, self.point(x, y.wrapping_add(1)).z, self.point(x.wrapping_add(1), y).z);
        let mut p = Ge3DPoint::new(fx, fy, z00);
        let mut q = Ge3DPoint::new(fx, next_y, z01);
        let r = Ge3DPoint::new(next_x, fy, z10);
        let mut result = false;
        for _ in 0..2 {
            let edge_a = GeVector::new(p.x - q.x, p.y - q.y, p.z - q.z);
            let edge_b = GeVector::new(q.x - r.x, q.y - r.y, q.z - r.z);
            let normal = edge_b.cross(edge_a);
            let plane = Ge3DPlane { point: p, normal };
            match line.intersects_plane(&plane) {
                None => result = false,
                Some(t) => {
                    *distance = Some(t);
                    result = true;
                    let hit = line.point_at(t);
                    let e1 = (r.x - q.x, r.y - q.y);
                    let determinant = e1.1 * (hit.x - p.x) - (hit.y - p.y) * e1.0;
                    if determinant == 0.0 {
                        if p.x != hit.x || p.y != hit.y || p.z != hit.z {
                            result = false;
                        }
                        if result {
                            return result;
                        }
                    } else {
                        let inverse = 1.0 / determinant;
                        let e2 = (p.x - q.x, p.y - q.y);
                        let u = (e2.1 * (hit.x - p.x) - (hit.y - p.y) * e2.0) * inverse;
                        if (e2.1 * e1.0 - e1.1 * e2.0) * inverse >= 0.99999 && u >= -0.00001 && u <= 1.0001 {
                            return true;
                        }
                        result = false;
                    }
                }
            }
            p.y = next_y;
            p.z = q.z;
            q = Ge3DPoint::new(next_x, next_y, self.point(x.wrapping_add(1), y.wrapping_add(1)).z);
        }
        result
    }

    /// `Intersects(line, distance)`: walks the tiles under the line from its start toward its end; true when it hits
    /// the terrain within its length. `distance` is the last value the C++ wrote (None: never written).
    pub fn intersects(&self, line: &Ge3DLine) -> (bool, Option<f32>) {
        let mut distance = None;
        let start = line.start;
        let start_x = floor(start.x);
        let start_y = floor(start.y);
        let end = line.point_at(1.0);
        let end_x = floor(end.x).wrapping_sub(start_x).wrapping_abs();
        let end_y = floor(end.y).wrapping_sub(start_y).wrapping_abs();
        let (step_x, offset) = if line.direction.x >= 0.0 { (1, 1.0f32) } else { (-1, 0.0f32) };
        let step_y: i32 = if line.direction.y >= 0.0 { 1 } else { -1 };
        let mut x = start_x;
        let mut y = start_y;
        let mut edge = Ge3DLine { start: Ge3DPoint::default(), direction: GeVector::new(0.0, 1.0, 0.0) };
        while !self.line_hits_tile(line, x as u32, y as u32, &mut distance) {
            let dx = x.wrapping_sub(start_x).wrapping_abs();
            let dy = y.wrapping_sub(start_y).wrapping_abs();
            if dx > end_x || dy > end_y {
                return (false, distance);
            }
            edge.start = Ge3DPoint::new(x as f32 + offset, y as f32, 0.0);
            match line.intersects_in_2d(&edge) {
                Some((_, edge_t)) if edge_t >= -0.00001 && edge_t <= 1.0001 => x = x.wrapping_add(step_x),
                _ => y = y.wrapping_add(step_y),
            }
        }
        // the C++ reads its reference: written by the hit just found
        (distance.is_some_and(|d| d <= 1.0), distance)
    }
}

/// `InitializePlanes`: the four vertical map-edge planes (front, back, left, right) from the first and last tile rows.
pub fn edge_planes<T>(tile_rows: &[GeTmRow<T>]) -> [Ge3DPlane; 4] {
    let first = &tile_rows[0];
    let last = &tile_rows[tile_rows.len() - 1];
    let plane = |x: f32, y: f32, nx: f32, ny: f32| {
        let mut normal = GeVector::new(nx, ny, 0.0);
        normal.normalize();
        Ge3DPlane { point: Ge3DPoint::new(x, y, 0.0), normal }
    };
    let last_x = last.start as f32 + 1.0;
    let first_x = first.start as f32 + 1.0;
    let count = tile_rows.len() as f32;
    [
        plane(last_x, count, 1.0, -1.0),
        plane(first_x, 0.0, -1.0, 1.0),
        plane(first_x, 0.0, 1.0, 1.0),
        plane(last_x, count, -1.0, -1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2 x 2 point grid at map columns 0..1 (one tile), heights 0, 1, 2, 3.
    struct Mesh {
        point_rows: Vec<GeTmRow<GeTmPoint>>,
        tile_rows: Vec<GeTmRow<GeTmTile>>,
        planes: [Ge3DPlane; 4],
        up: Box<GeVector>,
    }

    fn mesh(heights: [[f32; 2]; 2]) -> Mesh {
        let up = Box::new(GeVector::new(0.0, 0.0, 1.0));
        let point_rows: Vec<GeTmRow<GeTmPoint>> = heights
            .iter()
            .map(|row| {
                GeTmRow::new(0, row.iter().map(|&z| GeTmPoint { z, normal: &*up, color_table_index: 0 }).collect())
            })
            .collect();
        let tile_rows = vec![GeTmRow::span(0, 1)];
        let planes = edge_planes(&tile_rows);
        Mesh { point_rows, tile_rows, planes, up }
    }

    fn view(m: &Mesh) -> GeTerrainView<'_> {
        GeTerrainView { point_rows: &m.point_rows, tile_rows: &m.tile_rows, planes: &m.planes }
    }

    #[test]
    fn height_interpolates_over_the_two_triangles() {
        let m = mesh([[0.0, 1.0], [2.0, 3.0]]);
        let v = view(&m);
        assert_eq!(m.point_rows.len(), 2);
        assert_eq!(*m.up, GeVector::new(0.0, 0.0, 1.0));
        assert_eq!(v.mesh_z(0.0, 0.0), 0.0);
        assert_eq!(v.mesh_z(0.5, 0.5), 1.5); // on the diagonal
        assert_eq!(v.mesh_z(0.5, 0.0), 0.5); // the lower triangle
        assert_eq!(v.mesh_z(0.0, 0.5), 1.0); // the upper triangle
                                             // SAFETY: `m.up` is live
        assert_eq!(unsafe { v.mesh_normal(0.3, 0.6) }, GeVector::new(0.0, 0.0, 1.0));
    }

    #[test]
    fn valid_tiles_and_edge_planes() {
        let m = mesh([[0.0; 2]; 2]);
        let v = view(&m);
        assert!(v.is_valid_tile(0, 0));
        assert!(!v.is_valid_tile(1, 0));
        assert!(!v.is_valid_tile(0, 1));
        assert!(!v.is_valid_tile(u32::MAX, 0)); // x - start wraps: invalid
        assert_eq!(m.planes[FRONT].point, Ge3DPoint::new(1.0, 1.0, 0.0));
        assert_eq!(m.planes[BACK].point, Ge3DPoint::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn a_line_straight_down_hits_its_tile() {
        let m = mesh([[1.0, 1.0], [1.0, 1.0]]);
        let v = view(&m);
        let line = Ge3DLine { start: Ge3DPoint::new(0.25, 0.5, 11.0), direction: GeVector::new(0.0, 0.0, -20.0) };
        assert_eq!(v.intersects(&line), (true, Some(0.5)));
        assert_eq!(v.closest_tile_to_line(&line), (0, 0));
        let short = Ge3DLine { direction: GeVector::new(0.0, 0.0, -5.0), ..line };
        assert_eq!(v.intersects(&short), (false, Some(2.0)));
    }

    #[test]
    fn floors_follow_the_data_model() {
        assert_eq!(floor(-0.5), -1);
        assert_eq!(floor(2.7), 2);
        assert_eq!(floor_unsigned(2.7), 2);
        // lrintf(-0.5) is 0 (ties to even), above -0.5: one less, which wraps
        assert_eq!(floor_unsigned(-0.5), u32::MAX);
    }
}
