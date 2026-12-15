//! `EEAIContinent`'s shore members whole (was EEAIContinent.cpp): `GetShoreNextTo` (the shore tiles next to an
//! area, each asked through the manager's `IsNextToArea` with its CNTQ record) and `GetShoreInRegions` (the walk of
//! area_geom.rs over the manager's queries, with its TEST ONLY AREA 6 record).

use crate::app::capture_record::Geometry;
use crate::astar::area_geom::{self, ShoreHost};
use crate::astar::area_ops::{points, GeometryCapture};
use crate::astar::cm::EeAStarCmRecord;
use crate::astar::cm_queries;
use crate::astar::hull::EeHullPoint;
use crate::astar::objects;

const CATEGORY_LAND: u8 = 1;
const PATH_WATER_BODY: i32 = 1;
const PATH_SPACE_REGION: i32 = 3;

fn record() -> &'static EeAStarCmRecord {
    crate::astar::world_view::cm().expect("the continent manager")
}

fn shore(world: &crate::World, h: u64) -> Vec<EeHullPoint> {
    let Some(objects::AreaPayload::Continent(c)) = world.areas().payload(h) else {
        return Vec::new();
    };
    c.rec.lists().map_or(Vec::new(), |l| l.shore().to_vec())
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
        (r.width, r.height)
    }
}

/// `GetShoreNextTo(id, out)`: the shore tiles (from the last) next to area `id` (every one for 0).
pub fn ee_astar_continent_shore_next_to(h: u64, id: u16) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let own = super::world_view::read_world(|w| shore(w, h));
    for t in own.iter().rev() {
        if id == 0 || cm_queries::is_next_to_area(record(), t.x, t.y, id) {
            out.push((t.x, t.y));
        }
    }
    out
}

/// `GetShoreInRegions(ids, out, kind)`: each shore tile found.
pub fn ee_astar_continent_shore_in_regions(h: u64, ids: &[u16], kind: i32) -> Vec<(i32, i32)> {
    let (own, recording) = super::world_view::read_world(|w| (shore(w, h), w.shared.recording.clone()));
    let mut tiles = Vec::new();
    area_geom::shore_in_regions(&own, ids, kind == PATH_SPACE_REGION, &mut Manager, &mut tiles);
    if let Some(mut record) = GeometryCapture::TopLevel.begin(&recording, Geometry::ShoreInRegions) {
        points(&mut record, &own, false);
        record.i32(ids.len() as i32);
        for &i in ids {
            record.i32(i32::from(i));
        }
        record.i32(kind);
        points(&mut record, &tiles, false);
        record.commit();
    }
    tiles.into_iter().map(|t| (t.x, t.y)).collect()
}
