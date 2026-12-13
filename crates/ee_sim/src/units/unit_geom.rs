//! The units' positions and distances over the world views (the units behaviour lane, round 1): the inline and
//! virtual C++ members every host answered for its own bodies (`EEUnit::GetPosition`, `EEComplexUnit::GetPosition`,
//! `DistanceSquaredToUnit`, `DistanceSquaredTo`, `DistanceSquared2D`), one Rust copy each. The float arithmetic is
//! the members' in their order (RUST_PLAN 2.1: no FMA, the long tile coordinates converted to float first).

use crate::world::UnitView;

/// `EEUnit::GetPosition` of a simple unit: its tile's centre at the tile's height.
pub fn tile_position(tile_x: i64, tile_y: i64, height: f32) -> [f32; 3] {
    [tile_x as i32 as f32 + 0.5, tile_y as i32 as f32 + 0.5, height]
}

/// The squared map distance from `from` (x, y) to `to` (x, y), the y difference first (`DistanceSquaredTo`,
/// `DistanceSquaredToUnit`).
pub fn distance_squared_y_first(from: [f32; 2], to: [f32; 2]) -> f32 {
    let dy = from[1] - to[1];
    let dx = from[0] - to[0];
    dx * dx + dy * dy
}

/// `DistanceSquared2D(point)`: x first, each difference computed twice as the inline member did.
pub fn distance_squared_2d(from: [f32; 2], to: [f32; 2]) -> f32 {
    (from[0] - to[0]) * (from[0] - to[0]) + (from[1] - to[1]) * (from[1] - to[1])
}

/// `inUnit->GetPosition(outPoint)` (the virtual): a complex unit's location, a simple unit's tile centre.
pub fn position(u: &UnitView) -> [f32; 3] {
    if u.is_complex() {
        return u.location();
    }
    let (x, y) = u.tile_xy();
    tile_position(x, y, u.tile().map_or(0.0, |t| t.height()))
}

/// `complex->DistanceSquaredToUnit(other)`: to the other's complex unit's location, else to its tile's corner.
pub fn distance_squared_to_unit(world: &crate::World, complex: &UnitView, other: &UnitView) -> f32 {
    let l = complex.location();
    let to = match other.complex_unit_in(world) {
        Some(o) => {
            let m = o.location();
            [m[0], m[1]]
        }
        None => {
            let (x, y) = other.tile_xy();
            [x as i32 as f32, y as i32 as f32]
        }
    };
    distance_squared_y_first([l[0], l[1]], to)
}

/// `complex->DistanceSquaredTo(other)` (two complex units' locations).
pub fn distance_squared_to(complex: &UnitView, other: &UnitView) -> f32 {
    let (a, b) = (complex.location(), other.location());
    distance_squared_y_first([a[0], a[1]], [b[0], b[1]])
}

/// The view of a unit handle the C++ handed in, for `f` (None for 0).
pub fn with_unit<R>(unit: u64, f: impl FnOnce(&UnitView) -> R) -> Option<R> {
    crate::units::rec::with_read(|token| crate::units::rec::unit_view(token, unit).map(|u| f(&u)))
}

/// `GetLineOfSight()`: the stats' sight and the unit's own.
pub fn line_of_sight(u: &UnitView) -> f32 {
    let base: f32 = u.stats().map_or(0.0, |s| s.upgrade().fields.mLineOfSight);
    base + u.sight()
}

/// [`position`] of a unit handle.
pub fn position_of(unit: u64) -> [f32; 3] {
    crate::world::game_hooks::with_world(|world| {
        let u = UnitView::from_world_handle(world, unit).expect("a live unit");
        if u.is_complex() {
            return u.location();
        }
        let (x, y) = u.tile_xy();
        tile_position(x, y, u.tile_in(world).map_or(0.0, |t| t.height()))
    })
}

/// [`distance_squared_to_unit`] of two handles.
pub fn distance_squared_to_unit_of(complex: u64, other: u64) -> f32 {
    pair_distance(complex, other, distance_squared_to_unit).expect("live units")
}

/// Resolve both handles and any linked complex unit against the same arena.
fn pair_distance(a: u64, b: u64, distance: fn(&crate::World, &UnitView, &UnitView) -> f32) -> Option<f32> {
    crate::units::rec::with_read(|t| {
        crate::units::rec::with_unit_view(t, a, |w, first| {
            let second = crate::units::rec::unit_view_in(t, w, b)?;
            Some(distance(w, &first, &second))
        })?
    })
}

/// Squared distance between two complex units.
pub(crate) fn complex_distance(a: u64, b: u64) -> Option<f32> {
    pair_distance(a, b, |_, first, second| distance_squared_to(first, second))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pair_lookup_checks_both_handles_and_allows_self() {
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        let (id, handle) = crate::world::game_hooks::with_world_mut(|w| w.units_mut().insert(unit, false));
        assert_eq!(complex_distance(handle, handle), Some(0.0));
        assert_eq!(complex_distance(handle, 0), None);
        assert_eq!(complex_distance(0, handle), None);
        crate::world::game_hooks::with_world_mut(|w| w.units_mut().remove(id));
    }

    #[test]
    fn distance_uses_the_supplied_world_for_links_and_the_tile_corner_otherwise() {
        let mut world = crate::World::new();
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.physical_model.location.m[0][3] = 1.0;
        unit.physical_model.location.m[1][3] = 2.0;
        let (id, _) = world.units_mut().insert(unit, false);
        let mut part = Box::new(crate::world::Unit::new(false));
        part.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_UNIT;
        part.rts.mTileX = 4;
        part.rts.mTileY = 6;
        let (part_id, _) = world.units_mut().insert(part, false);
        let measure = |w: &crate::World| {
            let first = UnitView::from_world_id(w, id).unwrap();
            let second = UnitView::from_world_id(w, part_id).unwrap();
            distance_squared_to_unit(w, &first, &second)
        };
        assert_eq!(measure(&world), 25.0);
        world.units_mut().get_mut(part_id).unwrap().unit.mComplexUnit = Some(id);
        assert_eq!(measure(&world), 0.0);
    }

    #[test]
    fn a_simple_units_position_is_its_tile_centre() {
        assert_eq!(tile_position(3, 7, 1.25), [3.5, 7.5, 1.25]);
        assert_eq!(tile_position(-1, 0, 0.0), [-0.5, 0.5, 0.0]);
    }

    #[test]
    fn the_distances_square_and_sum_the_differences() {
        assert_eq!(distance_squared_y_first([1.0, 2.0], [4.0, 6.0]), 25.0);
        assert_eq!(distance_squared_2d([1.0, 2.0], [4.0, 6.0]), 25.0);
        // the same floats as the C++'s order: no fused multiply-add
        let (a, b) = ([0.1f32, 0.7], [0.3f32, 0.2]);
        let dy = a[1] - b[1];
        let dx = a[0] - b[0];
        assert_eq!(distance_squared_y_first(a, b).to_bits(), (dx * dx + dy * dy).to_bits());
    }
}
