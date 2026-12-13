//! `EEAIContinent::GetClosestPoints` (was EEAIContinent.cpp) and the slot's dispatch by the area's kind: a
//! continent's shore tile and another continent's hull outline point closest to each other, with its TEST ONLY
//! AREA 2 record; any other pair is `EEAIArea::GetClosestPoints` (area_ops.rs, AREA 1).

use crate::app::capture_record::Geometry;
use crate::astar::area_geom;
use crate::astar::area_ops::{self, points, GeometryCapture};
use crate::astar::hull::EeHullPoint;
use crate::astar::objects;

/// `kAIAreaContinent`
const CONTINENT: i32 = 1;

fn shore(h: u64) -> Vec<EeHullPoint> {
    crate::astar::objects::with_continent(h, |c| c.lists().map_or(Vec::new(), |l| l.shore().to_vec()))
        .unwrap_or_default()
}

/// `EEAIArea::GetClosestPoints` of the two areas (AREA 1).
fn area_closest(this: u64, other: u64, capture: GeometryCapture) -> (bool, (EeHullPoint, EeHullPoint)) {
    objects::with_two_areas(this, other, |_, a_tiles, b_rec, b_tiles| {
        let (mut a, mut b) = (EeHullPoint::default(), EeHullPoint::default());
        let result = area_ops::closest_points(capture, a_tiles, b_rec, b_tiles, &mut a, &mut b);
        (result, (a, b))
    })
    .unwrap_or((false, (EeHullPoint::default(), EeHullPoint::default())))
}

/// `GetClosestPoints(other, outThis, outOther)` of area `this` by its kind: whether the points were found and the
/// two points ((0, 0) both when not).
pub fn closest_points_of(this: u64, other: u64) -> (bool, (EeHullPoint, EeHullPoint)) {
    let this_type = objects::with_area(this, |a, _| a.area_type).unwrap_or(0);
    if this_type != CONTINENT {
        return area_closest(this, other, GeometryCapture::TopLevel);
    }
    let other_continent = objects::with_area(other, |a, _| a.area_type == CONTINENT).unwrap_or(false);
    let own = shore(this);
    let theirs = if other_continent { shore(other) } else { Vec::new() };
    let mut result = !own.is_empty() && other_continent && !theirs.is_empty();
    let mut out = (EeHullPoint::default(), EeHullPoint::default());
    if other_continent && result {
        if let Some(Some(p)) =
            objects::with_area(other, |a, _| area_geom::closest_points_to_hull(&own, a.hull_points()))
        {
            out = p;
        }
    } else {
        let (r, p) = area_closest(this, other, GeometryCapture::Suppressed);
        result = r;
        out = p;
    }
    if let Some(mut record) = GeometryCapture::TopLevel.begin(Geometry::ContinentClosestPoints) {
        points(&mut record, &own, false);
        record.i32(other_continent as i32);
        let (other_size, other_hull) =
            objects::with_area(other, |a, t| (t.set.size(), a.hull_points().to_vec())).unwrap_or((0, Vec::new()));
        record.i32(other_size);
        points(&mut record, &other_hull, false);
        record.i32(result as i32);
        record.geom_point(out.0.x, out.0.y);
        record.geom_point(out.1.x, out.1.y);
        record.commit();
    }
    (result, out)
}

/// `EEAIArea::GetClosestPoints` / `EEAIContinent::GetClosestPoints` for the C++ (the slot of `this`'s kind).
pub fn ee_astar_area_closest_points_of(
    this: u64,
    other: u64,
    out_this: &mut EeHullPoint,
    out_other: &mut EeHullPoint,
) -> bool {
    let (r, (a, b)) = closest_points_of(this, other);
    *out_this = a;
    *out_other = b;
    r
}
