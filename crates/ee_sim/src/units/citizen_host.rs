//! The citizens' searches' host in the game (units round 21: its last C++ statements, `ee_units_cz_host`'s, are
//! Rust's) and the entry points the `EEUnitClass` members call (citizen.rs). Absent from a test binary.

#![cfg(not(test))]

use crate::units::citizen::{self, CzHost, CzTile, EeUnitsCzUnit};

use crate::units::{unit_geom, uu_direct};

/// A unit's tile (`mTileX`, `mTileY`, 32-bit longs)
fn tile_of(owner: &dyn crate::world::game_hooks::GameWorld, u: u64) -> (i32, i32) {
    let (x, y) = unit_geom::geometry_for(owner, u, |_, v| Some(v.tile_xy())).expect("a live unit");
    (x as i32, y as i32)
}

struct Game<'a>(&'a dyn crate::world::game_hooks::GameWorld);

impl CzHost for Game<'_> {
    fn unit(&mut self, u: u64) -> EeUnitsCzUnit {
        unit_geom::geometry_for(self.0, u, |_, v| Some(cz_unit_fields(v))).unwrap_or_default()
    }
    fn map_size(&mut self) -> (u32, u32, std::sync::Arc<ee_base::random::RandomStream>) {
        // `gMapWidth`, `gMapHeight` (units round 20: the C++ cases of the continent manager went)
        let map = self.0.inspect(crate::astar::world_view::search_map_in);
        let (w, h) = map.dimensions.expect("the continent manager is registered");
        (w, h, map.random)
    }
    // the tile rings: the unit utilities' noted entry points (the C++ forwarders' replaced the list)
    fn side_tiles(&mut self, x: i32, y: i32, size: i32, tiles: &mut Vec<CzTile>) {
        *tiles = uu_direct::square_ring(x, y, size, size, true);
    }
    fn ring_corners(&mut self, corners: i32, x: i32, y: i32, width: i32, height: i32, tiles: &mut Vec<CzTile>) {
        *tiles = uu_direct::ring_corners(corners, x, y, width, height, false);
    }
    fn square_ring(&mut self, x: i32, y: i32, width: i32, height: i32, tiles: &mut Vec<CzTile>) {
        *tiles = uu_direct::square_ring(x, y, width, height, false);
    }
    fn shuffle(&mut self, tiles: &mut Vec<CzTile>, random: &ee_base::random::RandomStream) {
        uu_direct::ai_random_shuffle(tiles, |lo, hi| random.generate_int(lo, hi));
    }
    fn tile(&mut self, x: i32, y: i32) -> u64 {
        crate::units::cu_view::map_tile(i64::from(x), i64::from(y)) as u64
    }
    fn tile_units(&mut self, tile: u64) -> Vec<u64> {
        crate::units::host_fwd::with_tile(tile, |t| t.units().to_vec()).unwrap_or_default()
    }
    fn tile_terrain(&mut self, tile: u64) -> i32 {
        crate::units::host_fwd::with_tile(tile, |v| v.terrain_type()).unwrap_or(0)
    }
    fn tile_height(&mut self, tile: u64) -> f32 {
        crate::units::host_fwd::with_tile(tile, |v| v.height()).unwrap_or(0.0)
    }
    fn can_gather(&mut self, u: u64, target: u64, x: i32, y: i32) -> bool {
        // `((EEComplexUnit*)u)->CanGather(target, x, y, false, false)` (eu_body.rs)
        crate::units::eu_body::game::run_can_gather((u, target), (x as i64, y as i64), (false, false))
    }
    fn can_get_to_unit(&mut self, a: u64, b: u64) -> bool {
        // SAFETY: two live units
        crate::astar::cm_inline::can_get_to_unit(a, b)
    }
    fn distance_2d(&mut self, u: u64, x: f32, y: f32) -> f32 {
        // the unit's complex unit's DistanceSquared2D
        unit_geom::geometry_for(self.0, u, |world, v| {
            let l = v.complex_unit_in(world).expect("a complex unit").location();
            Some(unit_geom::distance_squared_2d([l[0], l[1]], [x, y]))
        })
        .expect("a live unit")
    }
    fn tile_distance(&mut self, u: u64, center: u64) -> f32 {
        // GetTileDistanceSquared: the tiles' long differences, y first, squared and summed, then a float
        let (a, b) = (tile_of(self.0, u), tile_of(self.0, center));
        let dy = a.1.wrapping_sub(b.1);
        let dx = a.0.wrapping_sub(b.0);
        dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as f32
    }
    fn path_area(&mut self, x: i32, y: i32) -> u16 {
        crate::units::group_host::path_area_id_at(x as _, y as _)
    }
    // the goals' fields: their Rust records (the C++ accessors' answers)
    fn gather_storage(&mut self, goal: u64) -> u64 {
        crate::units::gather::storage(goal)
    }
    fn gather_resource(&mut self, goal: u64) -> u64 {
        crate::units::gather::resource(goal)
    }
    fn is_gathering(&mut self, goal: u64) -> bool {
        crate::units::gather::is_gathering(goal)
    }
    fn build_target_is_wall(&mut self, goal: u64) -> bool {
        let class = crate::units::build::target_type_and_class(goal).1;
        crate::units::host_fwd::class_fields_opt(class).expect("a build target's class").mIsWall
    }
    fn build_target_type(&mut self, goal: u64) -> u32 {
        crate::units::build::target_type_and_class(goal).0 as u32
    }
    fn farm_drop_sites(&mut self, farm: u64) -> Vec<u64> {
        uu_direct::farm_drop_sites(farm).1
    }
    fn can_take(&mut self, storage: u64, u: u64, resource_type: u32) -> bool {
        // `storage->CanTake(u, type)` (ee/EEUnit.h): a storage of any resource, or of this one
        let _ = u;
        let held = self.0.inspect(|w| crate::units::rec::unit_in(w, storage).map_or(0, |u| u.unit.mResourceType));
        held == 1 || held == resource_type
    }
    fn empty_load(&mut self, u: u64, resource_type: u32) {
        // SetResourceAmount(0), SetResourceType(type): the unit record's member stores
        use super::uc_body::{EditTarget, UnitEdit};
        EditTarget::Direct(u).edit(&mut super::eu_more::Game, UnitEdit::EmptyLoad(resource_type));
    }
    fn distance_to_unit(&mut self, a: u64, b: u64) -> f32 {
        unit_geom::distance_squared_to_unit_of_for(self.0, a, b)
    }
    fn distance_to(&mut self, a: u64, b: u64) -> f32 {
        unit_geom::complex_distance_for(self.0, a, b).expect("live units")
    }
    fn player_units(&mut self, player: u64) -> Vec<u64> {
        self.0.inspect(|w| crate::units::player_units::Roster::Player(player).handles_in(w, false))
    }
}

// ---- the entry points (the `EEUnitClass` members; units and goals as their addresses)

/// `EEUnitClass::FindResourceOfKind` of a class of `category` (its `mCategory`); `taken` the units of `ioUnits`.
#[allow(clippy::too_many_arguments)] // the member's arguments
pub fn ee_units_cz_find_resource_of_kind(
    category: u32,
    unit: u64,
    center: u64,
    wanted: u64,
    range: i32,
    kind: u32,
    taken: &[u64],
    farms: u8,
) -> u64 {
    let mut host = Game(&crate::astar::world_view::RegisteredWorld);
    citizen::find_resource_of_kind(&mut host, category, unit, center, wanted, range, kind, taken, farms != 0)
}

/// `EEUnitClass::FindStorage(unit, any storage)` in `owner`.
pub fn find_storage_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, any_storage: bool) -> u64 {
    citizen::find_storage(&mut Game(owner), unit, any_storage)
}

/// `EEUnitClass::FindStorage(unit, any storage)`.
pub fn ee_units_cz_find_storage(unit: u64, any_storage: u8) -> u64 {
    find_storage_in(&crate::astar::world_view::RegisteredWorld, unit, any_storage != 0)
}

/// `EEUnitClass::HasGatherPoint(unit, resource)` in `owner`.
pub fn has_gather_point_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, resource: u64) -> bool {
    citizen::has_gather_point(&mut Game(owner), unit, resource)
}

/// `EEUnitClass::HasGatherPoint(unit, resource)`.
pub fn ee_units_cz_has_gather_point(unit: u64, resource: u64) -> u8 {
    has_gather_point_in(&crate::astar::world_view::RegisteredWorld, unit, resource) as u8
}

/// The citizen bodies' reads of a unit (`EE_UNITS_CZ_UNIT`, once a C++ fill) over the views: the unit's, its
/// complex unit's (`mComplexUnit`) and its class's.
// (`c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there)
#[allow(clippy::unnecessary_cast)]
fn cz_unit_fields(u: &crate::world::UnitView) -> EeUnitsCzUnit {
    let class = u.class();
    let x = u.complex_unit();
    let (tx, ty) = u.tile_xy();
    let mut o = EeUnitsCzUnit {
        obj: u.handle(),
        class_obj: class.map_or(0, |c| c.handle()),
        complex: u.complex_unit_handle(),
        player: u.player().map_or(0, |p| p.handle()),
        goal_state: x.map_or(0, |x| x.goal_handle()),
        goal_kind: x.and_then(|x| x.goal()).map_or(-1, |g| i32::from(g.0)),
        tile_x: tx as i32,
        tile_y: ty as i32,
        hit_points: u.hit_points() as i32,
        resource_type: u.resource_type() as u32,
        on_map: u8::from(u.has_tile_node()),
        disabled: u8::from(x.is_some_and(|x| x.complex_fields().mIsDisabled)),
        built: u8::from(x.is_some_and(|x| x.is_built())),
        foundation: u8::from(x.is_some_and(|x| x.complex_fields().mIsFoundation)),
        ..EeUnitsCzUnit::default()
    };
    if let Some(c) = class {
        o.category = c.category() as u32;
        o.unit_type = c.unit_type() as u32;
        o.family = c.family() as u32;
        o.tile_size = c.tile_size() as i32;
        o.drop_site = u8::from(crate::units::rust_goal::class_drop_site(&c));
    }
    o
}
