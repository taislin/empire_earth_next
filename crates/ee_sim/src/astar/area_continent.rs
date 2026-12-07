//! `EEAIContinent::GetClosestPoints` (was EEAIContinent.cpp) and the slot's dispatch by the area's kind: a
//! continent's shore tile and another continent's hull outline point closest to each other, with its TEST ONLY
//! AREA 2 record; any other pair is `EEAIArea::GetClosestPoints` (area_ops.rs, AREA 1).

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::app::capture_record::{
    capture_geom_points, ee_sim_capture_geom_begin as begin, ee_sim_capture_geom_commit as commit,
    ee_sim_capture_geom_enter, ee_sim_capture_geom_leave, ee_sim_capture_geom_point,
    ee_sim_capture_geom_value as value,
};
use crate::astar::area_geom;
use crate::astar::area_ops;
use crate::astar::hull::EeHullPoint;
use crate::astar::objects;

/// `kGeomCaptureArea`
const AREA: u32 = 0x4145_5241;
/// `kAIAreaContinent`
const CONTINENT: i32 = 1;

fn points(p: &[EeHullPoint]) {
    capture_geom_points(p.iter().map(|q| (q.x as i64 as i32, q.y as i64 as i32)), false);
}

fn shore(h: u64) -> Vec<EeHullPoint> {
    crate::astar::objects::with_continent(h, |c| c.lists().map_or(Vec::new(), |l| l.shore().to_vec()))
        .unwrap_or_default()
}

/// `EEAIArea::GetClosestPoints` of the two areas (AREA 1).
fn area_closest(this: u64, other: u64) -> (bool, (EeHullPoint, EeHullPoint)) {
    objects::with_two_areas(this, other, |a_rec, a_tiles, b_rec, b_tiles| {
        let (mut a, mut b) = (EeHullPoint::default(), EeHullPoint::default());
        let result = area_ops::closest_points(a_rec, a_tiles, b_rec, b_tiles, &mut a, &mut b);
        (result, (a, b))
    })
    .unwrap_or((false, (EeHullPoint::default(), EeHullPoint::default())))
}

/// `GetClosestPoints(other, outThis, outOther)` of area `this` by its kind: whether the points were found and the
/// two points ((0, 0) both when not).
pub fn closest_points_of(this: u64, other: u64) -> (bool, (EeHullPoint, EeHullPoint)) {
    let this_type = objects::with_area(this, |a, _| a.area_type).unwrap_or(0);
    if this_type != CONTINENT {
        return area_closest(this, other);
    }
    let outer = ee_sim_capture_geom_enter();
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
        let (r, p) = area_closest(this, other);
        result = r;
        out = p;
    }
    if outer {
        begin(AREA, 2);
        points(&own);
        value(other_continent as i32);
        let (other_size, other_hull) =
            objects::with_area(other, |a, t| (t.set.size(), a.hull_points().to_vec())).unwrap_or((0, Vec::new()));
        value(other_size);
        points(&other_hull);
        value(result as i32);
        ee_sim_capture_geom_point(out.0.x as i32, out.0.y as i32);
        ee_sim_capture_geom_point(out.1.x as i32, out.1.y as i32);
        commit();
    }
    ee_sim_capture_geom_leave();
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
