//! `EEAIContinent`'s shore members whole (was EEAIContinent.cpp): `GetShoreNextTo` (the shore tiles next to an
//! area, each asked through the manager's `IsNextToArea` with its CNTQ record) and `GetShoreInRegions` (the walk of
//! area_geom.rs over the manager's queries, with its TEST ONLY AREA 6 record).

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::app::capture_record::{
    capture_geom_points, ee_sim_capture_geom_begin as begin, ee_sim_capture_geom_commit as commit,
    ee_sim_capture_geom_enter, ee_sim_capture_geom_leave, ee_sim_capture_geom_value as value,
};
use crate::astar::area_geom::{self, ShoreHost};
use crate::astar::cm::EeAStarCmRecord;
use crate::astar::cm_queries;
use crate::astar::hull::EeHullPoint;
use crate::astar::objects;

/// `kGeomCaptureArea`
const AREA: u32 = 0x4145_5241;
const CATEGORY_LAND: u8 = 1;
const PATH_WATER_BODY: i32 = 1;
const PATH_SPACE_REGION: i32 = 3;

fn record() -> &'static EeAStarCmRecord {
    crate::astar::world_view::cm().expect("the continent manager")
}

fn shore(h: u64) -> Vec<EeHullPoint> {
    objects::with_continent(h, |c| c.lists().map_or(Vec::new(), |l| l.shore().to_vec())).unwrap_or_default()
}

/// The manager's queries the walk asks (the C++'s `EeShoreCallbacks` over `gContinentManager`).
struct Manager;

impl ShoreHost for Manager {
    fn path_area_region(&mut self, tile: EeHullPoint, space: bool) -> Option<u16> {
        let a = record().area_at(crate::astar::cm_queries::CmArea::PathArea, tile.x, tile.y);
        objects::with_path_area(a, |p| if space { p.space_region } else { p.water_body })
    }
    fn is_land(&mut self, tile: EeHullPoint) -> bool {
        let c = record().continent_at(tile.x, tile.y);
        objects::with_continent(c, |r| r.category == CATEGORY_LAND).unwrap_or(false)
    }
    fn region(&mut self, tile: EeHullPoint, space: bool) -> u16 {
        record().region_id(tile.x, tile.y, if space { PATH_SPACE_REGION } else { PATH_WATER_BODY })
    }
    fn map_size(&self) -> (u32, u32) {
        let r = record();
        (r.width as u32, r.height as u32)
    }
}

/// `GetShoreNextTo(id, out)`: the shore tiles (from the last) next to area `id` (every one for 0).
pub fn ee_astar_continent_shore_next_to(h: u64, id: u16) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for t in shore(h).iter().rev() {
        if id == 0 || cm_queries::is_next_to_area(record(), t.x, t.y, id) {
            out.push((t.x, t.y));
        }
    }
    out
}

/// `GetShoreInRegions(ids, out, kind)`: each shore tile found.
pub fn ee_astar_continent_shore_in_regions(h: u64, ids: &[u16], kind: i32) -> Vec<(i32, i32)> {
    let outer = ee_sim_capture_geom_enter();
    let own = shore(h);
    let mut tiles = Vec::new();
    area_geom::shore_in_regions(&own, ids, kind == PATH_SPACE_REGION, &mut Manager, &mut tiles);
    if outer {
        begin(AREA, 6);
        capture_geom_points(own.iter().map(|q| (q.x as i64 as i32, q.y as i64 as i32)), false);
        value(ids.len() as i32);
        for &i in ids {
            value(i as i32);
        }
        value(kind as i32);
        capture_geom_points(tiles.iter().map(|q| (q.x as i64 as i32, q.y as i64 as i32)), false);
        commit();
    }
    ee_sim_capture_geom_leave();
    tiles.into_iter().map(|t| (t.x, t.y)).collect()
}
