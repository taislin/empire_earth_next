//! Combat geometry, visibility and mobile target positions.
use crate::units::uu_tiles::Tile;

fn combine_rings(origin: [f32; 3], inner: Vec<Tile>, mut outer: Vec<Tile>) -> Vec<Tile> {
    // Equal distances depend on the original outer-before-inner input order.
    outer.extend(inner);
    let distance = |tile: &Tile| crate::units::uu::distance_squared_to_tile(origin, *tile);
    crate::units::msvc_sort::sort_by(&mut outer, |a, b| distance(a) < distance(b));
    outer
}

#[cfg(not(test))]
pub(super) use game::*;
#[cfg(not(test))]
mod game {
    use super::combine_rings;
    use crate::combat::world::Obstruction;
    use crate::combat::world_views::{inspect_or_global, read_unit_for};
    use crate::world::game_hooks::GameWorld;
    use crate::world::view::UnitView;
    use ee_base::math::types::Ge3DPoint;

    pub(crate) fn obstruction(owner: Option<&dyn GameWorld>, unit: u64, target: u64) -> Option<Obstruction> {
        let (blocked, blocker, x, y) = crate::units::uu_line::game::line_blocked_with_blocker(owner, unit, target);
        if !blocked {
            return None;
        }
        let blocker = blocker.unwrap_or(0);
        Some(if blocker == 0 { Obstruction::Terrain([x, y]) } else { Obstruction::Unit(blocker) })
    }
    pub(crate) fn path_start(owner: Option<&dyn GameWorld>, unit: u64) -> Ge3DPoint {
        let [x, y, z] = read_unit_for(owner, unit, |u| u.waypoints.as_deref()?.path_start().map(|(point, _)| point))
            .flatten()
            .unwrap_or_default();
        Ge3DPoint { x, y, z }
    }
    pub(crate) fn wall_spot(_owner: Option<&dyn GameWorld>, unit: u64, target: u64, point: &mut Ge3DPoint) -> bool {
        let mut p = [point.x, point.y, point.z];
        let found = crate::units::uu_ffi::wall_spot(unit, target, &mut p);
        *point = Ge3DPoint::new(p[0], p[1], p[2]);
        found
    }
    pub(crate) fn nearby_allies(owner: Option<&dyn GameWorld>, center: [f32; 3], radius: f32) -> Vec<u64> {
        use crate::units::uu_reads;
        let mut out = Vec::new();
        inspect_or_global(owner, |world| {
            let Some(map) = crate::astar::world_view::published_map(world) else { return };
            let Some(regions) = map.unit_regions_ref() else { return };
            let footprint = |handle| {
                let Some(u) = world.units().get_by_handle(handle) else { return Default::default() };
                let size = u.unit.mUnitClass.and_then(|class| world.class(class)).map_or(0, |c| c.fields.mTileSize);
                ([u.rts.mTileX, u.rts.mTileY], u.rts.mUnitID, size)
            };
            let keep = |handle| {
                let pos = UnitView::from_world_handle(world, handle).map_or([0.; 3], |u| u.location_in(world));
                uu_reads::in_circle(pos, center, radius)
            };
            uu_reads::units_in_rectangle(regions, uu_reads::near_rect(center, radius), footprint, keep, &mut out);
        });
        out
    }
    pub(crate) fn firing_ring(
        owner: Option<&dyn GameWorld>,
        origin: [f32; 3],
        unit: u64,
        target: u64,
        range: i32,
        point: &mut Ge3DPoint,
    ) -> bool {
        let ((x, y), size) = inspect_or_global(owner, |w| {
            let u = UnitView::from_world_handle(w, target)?;
            Some((u.tile_xy(), u.class_in(w).map_or(0, |k| k.tile_size())))
        })
        .unwrap_or_default();
        let ring = |r| crate::units::uu_ffi::sorted_ring_tiles(origin, x as i32, y as i32, size as i32, r, 0);
        let tiles = combine_rings(origin, ring(range), ring(range.wrapping_add(1)));
        let mut p = [point.x, point.y, point.z];
        let found = crate::units::uu_ffi::pick_tile_near(&tiles, unit, target, false, &mut p);
        *point = Ge3DPoint::new(p[0], p[1], p[2]);
        found
    }
    pub(crate) fn sees_tile(owner: Option<&dyn GameWorld>, player: u64, point: [i32; 2], explored: bool) -> bool {
        inspect_or_global(owner, |world| crate::units::tile_sight::sees_tile_in(world, player, point, explored))
    }
    pub(crate) fn hit_position(owner: Option<&dyn GameWorld>, target: u64) -> Ge3DPoint {
        let [x, y, z] = inspect_or_global(owner, |w| {
            let u = UnitView::from_world_handle(w, target)?;
            if u.is_complex() {
                return Some(u.location_in(w));
            }
            let (x, y) = u.tile_xy();
            Some(crate::units::unit_geom::tile_position(x, y, u.tile_in(w).map_or(0., |t| t.height())))
        })
        .unwrap_or_default();
        Ge3DPoint { x, y, z }
    }
}

#[test]
fn firing_ring_joins_the_rings_and_sorts_by_distance() {
    let tiles = combine_rings([10., 10., 0.], vec![[20, 20], [11, 10]], vec![[30, 30], [10, 12]]);
    assert_eq!(tiles, [[11, 10], [10, 12], [20, 20], [30, 30]]);
}
