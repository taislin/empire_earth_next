//! `EEAIArea`'s out-of-line members whole (was EEAIArea.cpp; the game's leaves round 2): the hull's queries on the
//! record, the hull's rebuilds, the closest points of two areas and the hull's tiles, each with its TEST ONLY
//! geometry record (HULL 1, 2, 6; AREA 1, 3, 4, 5). Only the outer operation writes a record.
//! HullContains begins its record after the bounds test.

use crate::app::capture::Recording;
use crate::app::capture_record::{Geometry, Record};
use crate::astar::area::EeAStarAreaRecord;
use crate::astar::area_geom::{self, EeHullRect};
use crate::astar::continent_grid::EePoint;
use crate::astar::ffi::EeSparseArray;
use crate::astar::hull::{self, EeHullPoint};
use crate::astar::sparse::{PointList, SparseArray};
use std::sync::Arc;

/// Continent fallbacks and dry group commands still compute the same geometry,
/// but those reads are part of the enclosing operation's record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GeometryCapture {
    TopLevel,
    Suppressed,
}

impl GeometryCapture {
    pub(super) fn begin(self, recording: &Arc<Recording>, kind: Geometry) -> Option<Record> {
        (self == Self::TopLevel && recording.active()).then(|| Record::geometry(kind, recording.clone()))
    }
}

fn point(record: &mut Record, p: EeHullPoint) {
    record.geom_point(p.x, p.y);
}

pub(super) fn points(record: &mut Record, p: &[EeHullPoint], whole: bool) {
    record.geom_points(p.iter().map(|q| (q.x, q.y)), whole);
}

fn tile_points(set: &SparseArray, list: PointList) -> Vec<EeHullPoint> {
    let mut out = Vec::new();
    set.points(list, &mut out);
    out.iter().map(|p| EeHullPoint::new(p.x, p.y)).collect()
}

/// HULL 1: `U2DConvexHull<long>::SetPoints`' record (unsorted input), the input and the whole hull after it.
fn capture_set_points(mut record: Record, r: &EeAStarAreaRecord, input: &[EeHullPoint]) {
    record.i32(0);
    points(&mut record, input, true);
    points(&mut record, r.hull_points(), true);
    for v in [r.hull_bounds.bottom, r.hull_bounds.left, r.hull_bounds.right, r.hull_bounds.top] {
        record.i32(v);
    }
    point(&mut record, r.hull_center);
    record.f32(r.hull_area);
    record.commit();
}

/// `HullContains(point)`: the hull's bounds, then the outline (HULL 6).
pub fn hull_contains(recording: &Arc<Recording>, r: &EeAStarAreaRecord, p: EeHullPoint) -> bool {
    hull_contains_with_capture(recording, r, p, GeometryCapture::TopLevel)
}

pub(crate) fn hull_contains_with_capture(
    recording: &Arc<Recording>,
    r: &EeAStarAreaRecord,
    p: EeHullPoint,
    capture: GeometryCapture,
) -> bool {
    if !r.hull_bounds.contains(p) {
        return false;
    }
    let result = hull::contains(r.hull_points(), p);
    if let Some(mut record) = capture.begin(recording, Geometry::HullContains) {
        points(&mut record, r.hull_points(), false);
        point(&mut record, p);
        record.i32(result as i32);
        record.commit();
    }
    result
}

/// `GetHullClosestOutlinePoint(point)` (HULL 2).
pub fn hull_closest_outline_point(recording: &Arc<Recording>, r: &EeAStarAreaRecord, p: EeHullPoint) -> EeHullPoint {
    hull_closest_outline_point_with_capture(recording, r, p, GeometryCapture::TopLevel)
}

pub(crate) fn hull_closest_outline_point_with_capture(
    recording: &Arc<Recording>,
    r: &EeAStarAreaRecord,
    p: EeHullPoint,
    capture: GeometryCapture,
) -> EeHullPoint {
    let result = hull::closest_outline_point(r.hull_points(), p);
    if let Some(mut record) = capture.begin(recording, Geometry::ClosestOutline) {
        points(&mut record, r.hull_points(), false);
        point(&mut record, p);
        point(&mut record, result);
        record.commit();
    }
    result
}

pub(crate) fn hull_contains_in(world: &crate::World, handle: u64, p: EeHullPoint) -> bool {
    super::objects::area_ref_in(world.areas(), world.towns(), handle)
        .is_some_and(|a| hull_contains(&world.shared.recording, &a.area, p))
}

pub(crate) fn closest_in(world: &crate::World, handle: u64, p: EeHullPoint) -> Option<EeHullPoint> {
    let area = super::objects::area_ref_in(world.areas(), world.towns(), handle)?;
    Some(closest_hull_point(&world.shared.recording, &area.area, p))
}

/// The fallback sector walk tests the hull before consulting its sparse tiles.
pub(super) fn area_contains_in(world: &crate::World, handle: u64, p: EePoint) -> bool {
    let Some(area) = super::objects::area_ref_in(world.areas(), world.towns(), handle) else {
        return false;
    };
    hull_contains(&world.shared.recording, &area.area, EeHullPoint::new(p.x, p.y)) && area.tiles.set.contains(p)
}

/// The first containing town ends a nearest-town search. For other
/// towns return the closest point, including the origin for missing areas.
/// Record against the same world that supplied the hull.
pub(crate) fn town_outline(
    world: &crate::World,
    town: u64,
    p: EeHullPoint,
    capture: GeometryCapture,
) -> Option<EeHullPoint> {
    let Some(area) = super::objects::area_ref_in(world.areas(), world.towns(), town) else {
        return Some(EeHullPoint::default());
    };
    let recording = &world.shared.recording;
    (!hull_contains_with_capture(recording, &area.area, p, capture))
        .then(|| hull_closest_outline_point_with_capture(recording, &area.area, p, capture))
}

/// `SetHullPoints(points)`: `SetPoints(points, false)` (HULL 1).
pub fn set_hull_points(recording: &Arc<Recording>, r: &mut EeAStarAreaRecord, input: &[EeHullPoint]) {
    r.set_hull(input);
    if let Some(record) = GeometryCapture::TopLevel.begin(recording, Geometry::SetHullPoints) {
        capture_set_points(record, r, input);
    }
}

/// `UpdateHull`: the hull of the tiles' extreme edge points, then the region bounds (HULL 1 of those points).
pub fn update_hull_captured(
    recording: &Arc<Recording>,
    r: &mut EeAStarAreaRecord,
    tiles: &EeSparseArray,
    region_size: i32,
) {
    let set = &tiles.set;
    r.update_hull(set, region_size);
    if let Some(record) = GeometryCapture::TopLevel.begin(recording, Geometry::SetHullPoints) {
        capture_set_points(record, r, &tile_points(set, PointList::Extremes));
    }
}

/// `RemoveTile(tile)`: whether it was there (then the hull is rebuilt: HULL 1 of the extreme points).
pub fn remove_tile_captured(
    recording: &Arc<Recording>,
    r: &mut EeAStarAreaRecord,
    tiles: &mut EeSparseArray,
    p: EeHullPoint,
) -> bool {
    let set = &mut tiles.set;
    let removed = r.remove_tile(set, EePoint { x: p.x, y: p.y });
    if !removed {
        return false;
    }
    if let Some(record) = GeometryCapture::TopLevel.begin(recording, Geometry::SetHullPoints) {
        capture_set_points(record, r, &tile_points(set, PointList::Extremes));
    }
    true
}

/// `GetHullDistanceSquared(other)`: between the hulls' closest points (AREA 4).
pub fn hull_distance_squared(recording: &Arc<Recording>, r: &EeAStarAreaRecord, other: &EeAStarAreaRecord) -> f32 {
    let mut record = GeometryCapture::TopLevel.begin(recording, Geometry::HullDistance);
    let result = measure_hulls(r, other, record.as_mut());
    if let Some(record) = record {
        record.commit();
    }
    result
}

pub(super) fn measure_hulls(r: &EeAStarAreaRecord, other: &EeAStarAreaRecord, record: Option<&mut Record>) -> f32 {
    let result = area_geom::hull_distance_squared(r.hull_points(), other.hull_points());
    if let Some(record) = record {
        points(record, r.hull_points(), false);
        points(record, other.hull_points(), false);
        record.f32(result);
    }
    result
}

/// `GetClosestHullPoint(point)`: the point inside the hull, else the closest outline point (AREA 3).
pub fn closest_hull_point(recording: &Arc<Recording>, r: &EeAStarAreaRecord, p: EeHullPoint) -> EeHullPoint {
    let bounds: EeHullRect = r.hull_bounds;
    let result = area_geom::closest_hull_point(r.hull_points(), &bounds, p);
    if let Some(mut record) = GeometryCapture::TopLevel.begin(recording, Geometry::ClosestHullPoint) {
        points(&mut record, r.hull_points(), false);
        point(&mut record, p);
        point(&mut record, result);
        record.commit();
    }
    result
}

/// `GetClosestPoints(other, outThis, outOther)`: this area's tile and the other's hull outline point closest to each
/// other; false (both (0, 0)) when either area has no tiles (AREA 1).
pub(super) fn closest_points(
    record: Option<&mut Record>,
    tiles: &EeSparseArray,
    other: &EeAStarAreaRecord,
    other_tiles: &EeSparseArray,
    out_this: &mut EeHullPoint,
    out_other: &mut EeHullPoint,
) -> bool {
    let (set, other_set) = (&tiles.set, &other_tiles.set);
    let result = set.size() != 0 && other_set.size() != 0;
    let mut this_point = EeHullPoint::default();
    let mut other_point = EeHullPoint::default();
    let mut list = Vec::new();
    if result {
        list = tile_points(set, PointList::All(1));
        if let Some((a, b)) = area_geom::closest_points_to_hull(&list, other.hull_points()) {
            this_point = a;
            other_point = b;
        }
    }
    *out_this = this_point;
    *out_other = other_point;
    if let Some(record) = record {
        record.i32(set.size());
        points(record, &list, false);
        points(record, other.hull_points(), false);
        record.i32(result as i32);
        point(record, this_point);
        point(record, other_point);
    }
    result
}

/// `GetTiles(outTiles)`: returns every tile of the hull's scan lines (AREA 5: the tiles appended).
pub fn area_get_tiles(recording: &Arc<Recording>, r: &EeAStarAreaRecord, first: usize) -> Vec<EeHullPoint> {
    let mut tiles = Vec::new();
    area_geom::tiles(r.hull_points(), &mut tiles);
    if let Some(mut record) = GeometryCapture::TopLevel.begin(recording, Geometry::Tiles) {
        points(&mut record, r.hull_points(), false);
        record.i32(first as i32);
        points(&mut record, &tiles, false);
        record.commit();
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_top_level_in_bounds_hull_checks_write_records() {
        let bytes = crate::app::capture::tests::recorded_as("hull", |recording| {
            let tiles = set_of(&[(0, 0), (4, 0), (4, 4), (0, 4)]);
            let mut area = EeAStarAreaRecord::default();
            area.update_hull(&tiles.set, 1);
            let p = EeHullPoint::new(2, 2);
            assert!(hull_contains(recording, &area, p));
            assert!(hull_contains_with_capture(recording, &area, p, GeometryCapture::Suppressed));
            assert!(!hull_contains(recording, &area, EeHullPoint::new(9, 9)));
            area.free();
        });
        assert_eq!(&bytes[..4], b"HULL");
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize + 8, bytes.len());
        assert_eq!(&bytes[8..12], &6_i32.to_le_bytes());
    }

    fn set_of(points: &[(i32, i32)]) -> EeSparseArray {
        let mut a = EeSparseArray::default();
        a.set.create(&points.iter().map(|&(x, y)| EePoint { x, y }).collect::<Vec<_>>());
        a
    }

    #[test]
    fn continent_fallback_skips_area_one_but_returns_the_same_pair() {
        let recording = Arc::new(Recording::default());
        let tiles = set_of(&[(2, 1), (2, 3)]);
        let other_tiles = set_of(&[(7, 0), (7, 4), (9, 0), (9, 4)]);
        let mut other = EeAStarAreaRecord::default();
        other.update_hull(&other_tiles.set, 1);
        let query = |capture: GeometryCapture| {
            let (mut a, mut b) = (EeHullPoint::default(), EeHullPoint::default());
            assert!(closest_points(
                capture.begin(&recording, Geometry::ClosestPoints).as_mut(),
                &tiles,
                &other,
                &other_tiles,
                &mut a,
                &mut b
            ));
            (a, b)
        };
        assert_eq!(query(GeometryCapture::Suppressed), query(GeometryCapture::TopLevel));
        assert!(GeometryCapture::Suppressed.begin(&recording, Geometry::ClosestPoints).is_none());
    }

    #[test]
    fn the_queries_match_the_geometry_they_wrap() {
        let recording = Arc::new(Recording::default());
        let tiles = set_of(&[(0, 0), (0, 4), (4, 0), (4, 4), (2, 2)]);
        let mut r = EeAStarAreaRecord::default();
        update_hull_captured(&recording, &mut r, &tiles, 1);
        let inside = EeHullPoint::new(2, 2);
        let outside = EeHullPoint::new(9, 9);
        assert!(hull_contains(&recording, &r, inside));
        assert!(!hull_contains(&recording, &r, outside));
        assert_eq!(closest_hull_point(&recording, &r, inside), inside);
        assert_eq!(
            hull_closest_outline_point(&recording, &r, outside),
            hull::closest_outline_point(r.hull_points(), outside)
        );
        assert_eq!(hull_distance_squared(&recording, &r, &r), 0.0);
        let empty = EeSparseArray::default();
        let e = EeAStarAreaRecord::default();
        let (mut a, mut b) = (EeHullPoint::new(7, 7), EeHullPoint::new(7, 7));
        assert!(!closest_points(None, &tiles, &e, &empty, &mut a, &mut b));
        assert_eq!((a, b), (EeHullPoint::default(), EeHullPoint::default()), "no tiles: both (0, 0)");
        assert!(closest_points(None, &tiles, &r, &tiles, &mut a, &mut b));
        let out: Vec<(i32, i32)> = area_get_tiles(&recording, &r, 0).into_iter().map(|t| (t.x, t.y)).collect();
        assert!(out.contains(&(2, 2)) && out.contains(&(0, 0)));
        let mut tiles = tiles;
        assert!(remove_tile_captured(&recording, &mut r, &mut tiles, EeHullPoint::new(4, 4)));
        assert!(!remove_tile_captured(&recording, &mut r, &mut tiles, EeHullPoint::new(4, 4)));
        let pts = [EeHullPoint::new(0, 0), EeHullPoint::new(3, 0), EeHullPoint::new(0, 3)];
        set_hull_points(&recording, &mut r, &pts);
        assert_eq!(r.hull_points().len(), 3);
        r.free();
    }

    #[test]
    fn a_borrowed_area_resolves_its_hull_only_until_retirement() {
        use crate::astar::{cm::EeAStarCmTable, objects};
        let mut world = crate::World::new();
        let (_, h) = world.areas_mut().alloc(EeAStarCmTable::RectangleAreas);
        let p = EeHullPoint::new;
        objects::set_hull_in(&mut world, h, &[p(0, 0), p(4, 0), p(4, 4), p(0, 4)]);
        let inside = p(2, 2);
        assert_eq!((hull_contains_in(&world, h, inside), closest_in(&world, h, inside)), (true, Some(inside)));
        assert!(world.areas_mut().free_by_handle(h));
        assert_eq!((hull_contains_in(&world, h, inside), closest_in(&world, h, inside)), (false, None));
    }
}
