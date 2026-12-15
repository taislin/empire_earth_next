//! EEUnit movement, life, gathering and footprint queries. Calls that can
//! mutate or reenter the world run between short-lived record borrows.

#![allow(clippy::unnecessary_cast)]

/// the off-map tile
pub(super) const OFF_MAP: i64 = -10000;
/// `kUnitTypeFarm`, `kUnitCategoryLandCitizen`, `kUnitCategoryNavalCitizen`, `kUnitCategoryNaval`,
/// `kUnitCategoryResource`
const UNIT_TYPE_FARM: i64 = 0x2a;
const CATEGORY_LAND_CITIZEN: i64 = 6;
const CATEGORY_NAVAL_CITIZEN: i64 = 0x16;
const CATEGORY_NAVAL: i64 = 4;
const CATEGORY_RESOURCE: i64 = 1;
/// `kResourceAny`, the resources' end
const RESOURCE_ANY: i64 = 1;
const RESOURCES_END: i64 = 7;
/// `kTerrainDeepWater`
const TERRAIN_DEEP_WATER: i64 = 1;

/// Read together before any off-map, visibility or movement callback.
#[derive(Default, Debug, PartialEq)]
pub struct MoveOrigin {
    pub off_map_time: u32,
    pub coords: (i64, i64),
    pub regions: u64,
    pub on_tile: bool,
    pub complex: bool,
    pub owner: u64,
}

impl MoveOrigin {
    pub(super) fn read(world: &crate::World, unit: &crate::world::Unit) -> Self {
        let map = world.map();
        Self {
            off_map_time: 0,
            coords: (i64::from(unit.rts.mTileX), i64::from(unit.rts.mTileY)),
            regions: map.map_or(0, |m| m.unit_regions_handle() as u64),
            on_tile: unit.rts.mTile.and_then(|pos| map?.tile_at_pos(pos)).is_some(),
            complex: world.units().handle_of_opt(unit.unit.mComplexUnit) != 0,
            owner: crate::units::rec::player_handle_in(world, unit.rts.mPlayer),
        }
    }
}

/// Marking and coordinate writes are consecutive. The map tile itself is
/// resolved later, after the original hidden-unit check.
pub(super) fn set_moved_coordinates(unit: &mut crate::world::Unit, (x, y): (i64, i64)) {
    const HIDDEN_FLAG_MOVED: u8 = 16;
    unit.hidden_flags.fetch_or(HIDDEN_FLAG_MOVED, std::sync::atomic::Ordering::Relaxed);
    unit.rts.mTileY = y as i32;
    unit.rts.mTileX = x as i32;
}

/// The hidden-unit test must observe the new coordinates and the old tile.
pub(super) fn write_position(world: &mut crate::World, unit: u64, to: (i64, i64)) -> Option<bool> {
    if crate::units::cu_records::Change::MoveCoordinates(to).apply(world, unit) {
        crate::units::hidden::update_hidden_in(world, unit);
    }
    crate::units::rec::unit_in(world, unit)?;
    let map = crate::world::WorldView::from_world(world)?.rts().get().mMap;
    if map.is_null() {
        return None;
    }
    crate::units::eu_more::record::UnitEdit::Tile(to.0 as u32, to.1 as u32).apply_in(world, unit);
    Some(crate::units::rec::unit_in(world, unit)?.rts.mTile.is_some())
}

fn begin_move(world: &mut crate::World, unit: u64, to: (i64, i64), update: bool) -> Option<MoveOrigin> {
    let record = crate::units::rec::unit_in(world, unit);
    let coords = record.map_or((0, 0), |u| (i64::from(u.rts.mTileX), i64::from(u.rts.mTileY)));
    if coords == to {
        return None;
    }
    if !update {
        write_position(world, unit, to);
        return None;
    }
    let mut origin = record.map(|u| MoveOrigin::read(world, u)).unwrap_or_default();
    if to.0 == OFF_MAP {
        origin.off_map_time = world.shared.clock.snapshot().map_or(0, |p| p.mGameTime as u32);
    }
    // Off-map list changes can release a reference. Only ordinary moves can
    // finish the collision pass before those callbacks.
    if origin.complex && origin.coords.0 != OFF_MAP && to.0 != OFF_MAP {
        crate::units::eu_more::record::UnitEdit::FinishCollisionPass.apply_in(world, unit);
    }
    Some(origin)
}

/// Each phase releases its world borrow before a callback can reenter movement.
pub(super) trait Relocation {
    fn prepare(&mut self, origin: &MoveOrigin, to: (i64, i64));
    fn leave(&mut self, origin: &MoveOrigin, to: (i64, i64)) -> bool;
    /// A leaf edit only. No movement callbacks while the world is borrowed.
    fn relocate(&mut self, world: &mut crate::World, unit: u64, to: (i64, i64)) -> Option<bool> {
        write_position(world, unit, to)
    }
    fn enter(&mut self, to: (i64, i64), same_region: bool);
}

pub(super) fn within_region((ox, oy): (i64, i64), (x, y): (i64, i64), size: i32) -> bool {
    (ox as i32).wrapping_div(size) == (x as i32).wrapping_div(size)
        && (oy as i32).wrapping_div(size) == (y as i32).wrapping_div(size)
}

fn activate_on_entry(world: &mut crate::World, unit: u64) {
    let Some(u) = crate::units::rec::unit_in(world, unit) else { return };
    let class = u.unit.mUnitClass.and_then(|id| world.class(id));
    let Some(cx) = u.unit.mComplexUnit.and_then(|id| world.units().get(id)) else { return };
    if cx.complex.mPreviousPart.is_none() && (class.is_none_or(|c| !c.fields.mIsInactive) || u.unit.mHitPoints <= 0) {
        let handle = cx.as_handle();
        crate::app::active_ffi::queue_unit_in(world, handle, true);
    }
}

fn update_move(
    owner: &mut impl super::eu_more::UnitRecords,
    h: &mut impl Relocation,
    unit: u64,
    origin: MoveOrigin,
    to: (i64, i64),
) {
    use super::placement::Change::Resort;
    h.prepare(&origin, to);
    let same_region = h.leave(&origin, to);
    let resort = (origin.on_tile || origin.coords.0 == OFF_MAP) && origin.coords.0 != to.0;
    let entered = owner.records(|world| {
        let tile = h.relocate(world, unit, to);
        // A move outside the map runs no entry callbacks. A missing
        // map or a removed unit instead cancels the rest of the move.
        if tile == Some(false) && resort {
            Resort.apply_in(world, unit);
        }
        tile == Some(true)
    });
    if !entered {
        return;
    }
    h.enter(to, same_region);
    let activate = !origin.on_tile && origin.complex;
    if activate || resort {
        // Membership and influence callbacks may have moved or removed
        // the unit. Re-resolve the live complex part for both operations.
        owner.records(|world| {
            if activate {
                activate_on_entry(world, unit);
            }
            if resort {
                Resort.apply_in(world, unit);
            }
        });
    }
}

/// Changed hit points are separate from activation and selection callbacks,
/// which also run when the value did not change.
pub(super) trait UnitLife {
    fn points(&self) -> i64;
    fn write_points(&mut self, value: i32);
    fn refresh(&mut self);
    fn begin_death(&mut self);
    fn complex(&self) -> bool;
    fn death_effects(&mut self);
    fn class(&self) -> (i64, i64);
    fn clear_resource(&mut self);
    fn take(&mut self, amount: i32) -> i32;
    fn restore_sight(&mut self);
    fn leave_minimap(&mut self);
    fn release_camera(&mut self);
    fn taken(&mut self, keep: bool);
    fn remove(&mut self);
}

fn kill(h: &mut impl UnitLife, killed: bool, keep_research: bool, other: bool) {
    if h.points() == 0 {
        return;
    }
    h.begin_death();
    h.write_points(0);
    let simple = !h.complex();
    if simple && killed {
        h.death_effects()
    }
    let (category, kind) = h.class();
    if kind == UNIT_TYPE_FARM || matches!(category, CATEGORY_LAND_CITIZEN | CATEGORY_NAVAL_CITIZEN) {
        h.clear_resource()
    }
    h.restore_sight();
    h.leave_minimap();
    h.release_camera();
    if simple {
        h.taken(keep_research || other)
    }
}

/// All gather decisions are reads. Keep the source, target, classes and
/// players in the same world borrow, including the staged owner handles.
fn can_gather(
    world: &crate::World,
    unit: &crate::world::Unit,
    category: i64,
    target: &crate::world::Unit,
    (x, y): (i64, i64),
    (visible, ignore_amount): (bool, bool),
) -> bool {
    use crate::units::rec::player_handle_in;
    let player = unit.rts.mPlayer.and_then(|id| world.player(id));
    if !visible {
        if crate::world::WorldView::from_world(world).is_none_or(|w| w.rts().get().mMap.is_null()) {
            return false;
        }
        let tile = world.map().and_then(|m| m.tile(i64::from(x as u32), i64::from(y as u32)));
        if !tile.zip(player).is_some_and(|(t, p)| t.visibility(p.raw_id() as usize) > 0 || p.rts.mSeesAll) {
            return false;
        }
    }
    let stats = |u: &crate::world::Unit| world.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats));
    let kind = i64::from(target.unit.mResourceType);
    if stats(unit).is_none_or(|s| s.fields.mCarryAmount <= 0)
        || (!ignore_amount && target.unit.mResourceAmount <= 0)
        || kind <= RESOURCE_ANY
        || kind >= RESOURCES_END
    {
        return false;
    }

    let class = target.unit.mUnitClass.and_then(|id| world.class(id));
    let target_category = class.map_or(0, |c| i64::from(c.fields.mCategory));
    let same_player = player_handle_in(world, unit.rts.mPlayer) == player_handle_in(world, target.rts.mPlayer);
    let enemy = || {
        !same_player
            && player
                .zip(target.rts.mPlayer.and_then(|id| world.player(id)))
                .is_some_and(|(mine, theirs)| mine.saved.mEnemies[theirs.raw_id() as usize] != 0)
    };
    match category {
        CATEGORY_LAND_CITIZEN if class.is_some_and(|c| i64::from(c.fields.mUnitType) == UNIT_TYPE_FARM) => {
            same_player
                && target.unit.mComplexUnit.and_then(|id| world.units().get(id)).is_some_and(|cx| cx.complex.mIsBuilt)
                && stats(target).is_some_and(|s| target.unit.mHitPoints == s.fields.mMaxHitPoints)
        }
        CATEGORY_LAND_CITIZEN => {
            let tile = target.rts.mTile.and_then(|pos| world.map()?.tile_at_pos(pos));
            !tile.is_some_and(|t| i64::from(t.terrain_type()) == TERRAIN_DEEP_WATER)
                && !matches!(target_category, CATEGORY_LAND_CITIZEN | CATEGORY_NAVAL_CITIZEN)
                && (enemy() || target.unit.mHitPoints == 0)
        }
        CATEGORY_NAVAL_CITIZEN => target_category == CATEGORY_NAVAL && enemy(),
        _ => false,
    }
}

/// Find the first matching continent tile in column-major order. The original
/// tile is also the fallback when the footprint lies outside the map.
fn find_area_tile(
    origin: (i64, i64),
    complex_origin: Option<(i64, i64)>,
    size: i64,
    range: i64,
    bounds: (u32, u32),
    mut matches: impl FnMut(i32, i32) -> bool,
) -> (i64, i64) {
    // Complex units look up the initial continent even at size one.
    // On a sparse map that lookup can emit hull capture records.
    let (tx, ty) = complex_origin.unwrap_or(origin);
    if complex_origin.is_none() && size <= 1 {
        return origin;
    }
    if !matches(origin.0 as i32, origin.1 as i32) && size > 1 {
        for x in tx - range..tx + size + range {
            if x as u32 >= bounds.0 {
                continue;
            }
            for y in ty - range..ty + size + range {
                if (y as u32) < bounds.1 && matches(x as i32, y as i32) {
                    return (x, y);
                }
            }
        }
    }
    origin
}

/// The complex-unit overload uses the carrier's tile and footprint for
/// the initial check, but searches around the passenger's original tile.
pub(super) fn area_tile_in(
    world: &crate::World,
    cm: &crate::astar::cm::EeAStarCmRecord,
    unit: u64,
    land: bool,
    range: i64,
    complex: bool,
) -> (i64, i64) {
    let unit = world.units().get_by_handle(unit);
    let carrier = if complex { unit.and_then(|u| world.units().get(u.complex.mContainer?)) } else { None };
    let source = carrier.or(unit);
    let coords =
        |u: Option<&crate::world::Unit>| u.map_or((0, 0), |u| (i64::from(u.rts.mTileX), i64::from(u.rts.mTileY)));
    let size = source.and_then(|u| world.class(u.unit.mUnitClass?)).map_or(0, |c| i64::from(c.fields.mTileSize));
    find_area_tile(coords(source), complex.then(|| coords(unit)), size, range, (cm.width, cm.height), |x, y| {
        cm.category_at(world, x, y) == Some(u8::from(land))
    })
}

#[cfg(not(test))]
pub(super) fn area_tile(unit: u64, land: bool, range: i64, complex: bool) -> (i64, i64) {
    crate::astar::world_view::with_manager(|world, manager| {
        let cm = manager.record().expect("the continent manager's record is registered");
        area_tile_in(world, cm, unit, land, range, complex)
    })
}

/// GetNearestFootprintTile compares only edge tiles, keeping the first on ties.
fn nearest_footprint_tile((mx, my): (i32, i32), (tx, ty): (i32, i32), size: i32) -> (f32, i64, i64) {
    let squared = |x, y| {
        let dx = mx.wrapping_sub(x);
        let dy = my.wrapping_sub(y);
        dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as f32
    };
    let mut best = squared(tx, ty);
    let mut out = (i64::from(tx), i64::from(ty));
    if size <= 1 {
        return (best, out.0, out.1);
    }
    let mut x = tx;
    while x < tx + size {
        let mut y = ty;
        while y < ty + size {
            let distance = squared(x, y);
            if distance < best {
                best = distance;
                out = (i64::from(x), i64::from(y));
            }
            if x > tx && x < tx + size - 1 {
                y += size - 2;
            }
            y += 1;
        }
        x += 1;
    }
    (best, out.0, out.1)
}

fn set_hit_points(h: &mut impl UnitLife, points: i64) {
    if h.points() != points {
        h.write_points(points as i32)
    }
    h.refresh();
}

fn deplete_resource(h: &mut impl UnitLife, amount: i64) {
    if h.take(amount as i32) > 0 {
        return;
    }
    h.clear_resource();
    if h.class().0 == CATEGORY_RESOURCE {
        h.leave_minimap();
        h.taken(false);
        h.remove();
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::cu_fwd_view::OwnedLiveUnit;
    use crate::units::eu_more::UnitRecords;
    use crate::world::game_hooks::GameWorld;
    use std::os::raw::c_void;

    struct OwnedRecords<'a>(&'a dyn GameWorld);
    impl UnitRecords for OwnedRecords<'_> {
        fn records<R>(&mut self, edit: impl FnOnce(&mut crate::World) -> R) -> R {
            self.0.update(edit)
        }
    }

    pub fn move_to_in(owner: &dyn GameWorld, unit: u64, to: (i64, i64), update: bool) {
        let mut live = OwnedLiveUnit { owner, unit };
        let mut records = OwnedRecords(owner);
        if let Some(origin) = records.records(|world| begin_move(world, unit, to, update)) {
            update_move(&mut records, &mut live, unit, origin, to);
        }
    }
    pub fn move_to(unit: u64, to: (i64, i64), update: bool) {
        move_to_in(&crate::astar::world_view::RegisteredWorld, unit, to, update);
    }
    pub fn set_hit_points_in(owner: &dyn GameWorld, unit: u64, points: i64) {
        super::set_hit_points(&mut OwnedLiveUnit { owner, unit }, points)
    }
    pub fn set_hit_points(unit: u64, points: i64) {
        set_hit_points_in(&crate::astar::world_view::RegisteredWorld, unit, points)
    }
    pub(crate) fn kill_in(owner: &dyn GameWorld, unit: u64, killed: bool, keep_research: bool, other: bool) {
        super::kill(&mut OwnedLiveUnit { owner, unit }, killed, keep_research, other)
    }
    pub(crate) fn kill(unit: u64, killed: bool, keep_research: bool, other: bool) {
        kill_in(&crate::astar::world_view::RegisteredWorld, unit, killed, keep_research, other)
    }
    pub(crate) fn deplete_resource_in(owner: &dyn GameWorld, unit: u64, amount: i64) {
        super::deplete_resource(&mut OwnedLiveUnit { owner, unit }, amount)
    }
    pub(crate) fn deplete_resource(unit: u64, amount: i64) {
        deplete_resource_in(&crate::astar::world_view::RegisteredWorld, unit, amount)
    }

    pub(crate) fn run_can_gather_in(
        owner: &dyn GameWorld,
        units: (u64, u64),
        tile: (i64, i64),
        flags: (bool, bool),
    ) -> bool {
        owner
            .inspect(|world| {
                let (unit, class) = crate::units::rec::unit_and_class_in(world, units.0)?;
                let target = if units.1 == 0 { Some(unit) } else { crate::units::rec::unit_in(world, units.1) };
                Some(target.is_some_and(|target| {
                    can_gather(world, unit, class.map_or(0, |c| i64::from(c.fields.mCategory)), target, tile, flags)
                }))
            })
            .unwrap_or(false)
    }

    /// Safe internal entry for the map-start ships: a map's unit put on its tile (EEUnit::MoveTo).
    pub fn ee_units_eu_place(unit: *mut c_void, x: i64, y: i64) {
        move_to(unit as usize as u64, (x, y), true);
    }

    /// Safe internal entry for `EEUnit::CanGather`.
    pub(crate) fn run_can_gather(units: (u64, u64), tile: (i64, i64), flags: (bool, bool)) -> bool {
        run_can_gather_in(&crate::astar::world_view::RegisteredWorld, units, tile, flags)
    }

    /// `EEUnit::CanGather(other, x, y, visible, ignore_amount)` on `unit`.
    ///
    /// # Safety
    /// `unit` and `other` are live `EEUnit`s, on the simulation thread.
    pub fn ee_units_eu_can_gather(
        unit: *mut c_void,
        other: *mut c_void,
        x: i64,
        y: i64,
        visible: u8,
        ignore: u8,
    ) -> u8 {
        u8::from(run_can_gather((unit as usize as u64, other as usize as u64), (x, y), (visible != 0, ignore != 0)))
    }

    pub(crate) fn area_tile(unit: u64, land: bool, range: i64) -> (i64, i64) {
        super::area_tile(unit, land, range, false)
    }

    pub(crate) fn nearest_tile_in(world: &crate::World, (unit, other): (u64, u64)) -> (f32, i64, i64) {
        let coords = |u: &crate::world::Unit| (u.rts.mTileX, u.rts.mTileY);
        let source = crate::units::rec::unit_in(world, unit).map(coords).unwrap_or_default();
        let (target, size) = crate::units::rec::unit_and_class_in(world, if other == 0 { unit } else { other })
            .map(|(u, class)| (coords(u), class.map_or(0, |c| c.fields.mTileSize as i32)))
            .unwrap_or_default();
        nearest_footprint_tile(source, target, size)
    }

    fn nearest_tile(unit: u64, other: u64) -> (f32, i64, i64) {
        (&crate::astar::world_view::RegisteredWorld as &dyn GameWorld)
            .inspect(|world| nearest_tile_in(world, (unit, other)))
    }

    /// Safe internal entry for `ee_units_eu_nearest_footprint_tile`.
    pub(crate) fn run_nearest_footprint_tile(unit: u64, other: u64) -> (i32, i32) {
        let (_, x, y) = nearest_tile(unit, other);
        (x as i32, y as i32)
    }

    /// `EEUnit::GetNearestFootprintTile(other, out_x, out_y)` on `unit`: the squared distance, the tile written.
    pub fn ee_units_eu_nearest_footprint_tile(unit: u64, other: u64, out_x: &mut i32, out_y: &mut i32) -> f32 {
        let (d, x, y) = nearest_tile(unit, other);
        *out_x = x as i32;
        *out_y = y as i32;
        d
    }
}

#[cfg(test)]
#[path = "eu_body_tests.rs"]
mod tests;
