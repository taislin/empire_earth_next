//! The units' positions and distances over the world views (the units behaviour lane, round 1): the inline and
//! virtual C++ members every host answered for its own bodies (`EEUnit::GetPosition`, `EEComplexUnit::GetPosition`,
//! `DistanceSquaredToUnit`, `DistanceSquaredTo`, `DistanceSquared2D`), one Rust copy each. The float arithmetic is
//! the members' in their order (RUST_PLAN 2.1: no FMA, the long tile coordinates converted to float first).

use crate::world::{unit::UnitKey, UnitView};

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

/// Placement and combat compare the physical origin with the target's
/// complex unit or its tile corner. Unresolved handles contribute zero.
pub(crate) fn physical_xy(unit: Option<&crate::world::Unit>) -> [f32; 2] {
    unit.map_or([0.0; 2], |unit| {
        let m = &unit.physical_model.location.m;
        [m[0][3], m[1][3]]
    })
}

pub(crate) fn target_xy(world: &crate::World, target: Option<&crate::world::Unit>) -> [f32; 2] {
    let Some(unit) = target else { return [0.0; 2] };
    match unit.unit.mComplexUnit.and_then(|id| world.units().get(id)) {
        Some(complex) => physical_xy(Some(complex)),
        None => [unit.rts.mTileX as f32, unit.rts.mTileY as f32],
    }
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
    crate::world::RecordRead::scope(|token| crate::units::rec::unit_view(token, unit).map(|u| f(&u)))
}

/// `GetLineOfSight()`: the stats' sight and the unit's own.
pub fn line_of_sight(u: &UnitView) -> f32 {
    let base: f32 = u.stats().map_or(0.0, |s| s.upgrade().fields.mLineOfSight);
    base + u.sight()
}

/// The source, its tile, and any second endpoint are resolved in `world`'s arena.
/// Keep callbacks outside this read.
pub fn geometry_in<R>(
    world: &crate::World,
    unit: impl Into<UnitKey>,
    project: impl FnOnce(&crate::World, &UnitView) -> Option<R>,
) -> Option<R> {
    let key = unit.into();
    if matches!(key, UnitKey::Handle(0) | UnitKey::ComplexOf(0)) {
        return None;
    }
    let (id, _) = key.resolve(world)?;
    let source = UnitView::from_world_id(world, id)?;
    project(world, &source)
}

/// Resolves `unit` and its projection under a single `owner.inspect` read.
pub fn geometry_for<R>(
    owner: &dyn crate::world::game_hooks::GameWorld,
    unit: impl Into<UnitKey>,
    project: impl FnOnce(&crate::World, &UnitView) -> Option<R>,
) -> Option<R> {
    let key = unit.into();
    if matches!(key, UnitKey::Handle(0) | UnitKey::ComplexOf(0)) {
        return None;
    }
    owner.inspect(|world| geometry_in(world, key, project))
}

#[cfg(not(test))]
pub(super) fn geometry_for_owner<R>(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: impl Into<UnitKey>,
    project: impl FnOnce(&crate::World, &UnitView) -> Option<R>,
) -> Option<R> {
    geometry_for(owner.unwrap_or(&crate::astar::world_view::RegisteredWorld), unit, project)
}

#[cfg(test)]
pub(super) fn geometry_for_owner<R>(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: impl Into<UnitKey>,
    project: impl FnOnce(&crate::World, &UnitView) -> Option<R>,
) -> Option<R> {
    match owner {
        Some(owner) => geometry_for(owner, unit, project),
        None => {
            let key = unit.into();
            if matches!(key, UnitKey::Handle(0) | UnitKey::ComplexOf(0)) {
                return None;
            }
            crate::world::game_hooks::with_world(|world| geometry_in(world, key, project))
        }
    }
}

pub fn position_of_in(world: &crate::World, unit: impl Into<UnitKey>) -> [f32; 3] {
    geometry_in(world, unit, |_, source| Some(position(source))).expect("a live unit")
}

pub fn position_of_for(owner: &dyn crate::world::game_hooks::GameWorld, unit: impl Into<UnitKey>) -> [f32; 3] {
    geometry_for(owner, unit, |_, source| Some(position(source))).expect("a live unit")
}

pub(super) fn position_of_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: impl Into<UnitKey>,
) -> [f32; 3] {
    geometry_for_owner(owner, unit, |_, source| Some(position(source))).expect("a live unit")
}

pub fn distance_squared_to_unit_of_in(world: &crate::World, complex: u64, other: u64) -> f32 {
    geometry_in(world, complex, |world, source| {
        let target = UnitView::from_world_handle(world, other)?;
        Some(distance_squared_to_unit(world, source, &target))
    })
    .expect("live units")
}

pub fn distance_squared_to_unit_of_for(
    owner: &dyn crate::world::game_hooks::GameWorld,
    complex: u64,
    other: u64,
) -> f32 {
    geometry_for(owner, complex, |world, source| {
        let target = UnitView::from_world_handle(world, other)?;
        Some(distance_squared_to_unit(world, source, &target))
    })
    .expect("live units")
}

pub(super) fn distance_squared_to_unit_of_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    complex: u64,
    other: u64,
) -> f32 {
    geometry_for_owner(owner, complex, |world, source| {
        let target = UnitView::from_world_handle(world, other)?;
        Some(distance_squared_to_unit(world, source, &target))
    })
    .expect("live units")
}

/// Squared distance between two complex units in `world`.
pub fn complex_distance_in(world: &crate::World, a: u64, b: u64) -> Option<f32> {
    geometry_in(world, a, |world, first| Some(distance_squared_to(first, &UnitView::from_world_handle(world, b)?)))
}

/// Squared distance between two complex units in `owner`.
pub fn complex_distance_for(owner: &dyn crate::world::game_hooks::GameWorld, a: u64, b: u64) -> Option<f32> {
    if a == 0 {
        return None;
    }
    owner.inspect(|world| complex_distance_in(world, a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complex_key_rejects_a_reused_part_slot() {
        let mut world = crate::World::new();
        let (id, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(false)), false);
        let (part, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        world.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(part);
        let key = UnitKey::ComplexOf(handle);
        assert_eq!(key.resolve(&world).unwrap().0, part);
        world.units_mut().remove(part);
        let (replacement, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        assert_ne!(part, replacement);
        assert!(key.resolve(&world).is_none());
    }

    #[test]
    fn linked_position_reads_the_complex_part_and_rejects_its_replacement() {
        let mut w = crate::World::new();
        let (id, handle) = w.units_mut().insert(Box::new(crate::world::Unit::new(false)), false);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.physical_model.location.m[0][3] = 7.25;
        let (part, _) = w.units_mut().insert(unit, false);
        w.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(part);
        let key = UnitKey::ComplexOf(handle);
        assert_eq!(position_of_in(&w, key)[0], 7.25);
        w.units_mut().remove(part);
        let _ = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false).0;
        assert!(geometry_in(&w, key, |_, source| Some(position(source))).is_none());
    }

    #[test]
    fn pair_lookup_checks_both_handles_and_allows_self() {
        let mut w = crate::World::new();
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        let (_, handle) = w.units_mut().insert(unit, false);
        assert_eq!(complex_distance_in(&w, handle, handle), Some(0.0));
        assert_eq!(complex_distance_in(&w, handle, 0), None);
        assert_eq!(complex_distance_in(&w, 0, handle), None);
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

    #[test]
    fn geometry_and_distances_are_isolated_across_two_independent_game_worlds() {
        struct Owner(std::sync::Mutex<crate::World>);
        impl crate::world::game_hooks::GameWorld for Owner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
                f(&self.0.try_lock().expect("no outstanding world borrow"));
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
                f(&mut self.0.try_lock().expect("no outstanding world borrow"));
            }
        }

        let seed = |origin: [f32; 3], target_tile: (i32, i32), second_complex: [f32; 3]| {
            let cell = Owner(std::sync::Mutex::new(crate::World::new()));
            let owner: &dyn crate::world::game_hooks::GameWorld = &cell;
            let handles = owner.update(|w| {
                let mut complex = Box::new(crate::world::Unit::new(true));
                complex.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
                complex.physical_model.location.m[0][3] = origin[0];
                complex.physical_model.location.m[1][3] = origin[1];
                complex.physical_model.location.m[2][3] = origin[2];
                let (cid, chandle) = w.units_mut().insert(complex, false);
                w.units_mut().get_mut(cid).unwrap().unit.mComplexUnit = Some(cid);

                let mut simple = Box::new(crate::world::Unit::new(false));
                simple.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_UNIT;
                simple.rts.mTileX = target_tile.0;
                simple.rts.mTileY = target_tile.1;
                let (_, shandle) = w.units_mut().insert(simple, false);

                let mut peer = Box::new(crate::world::Unit::new(true));
                peer.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
                peer.physical_model.location.m[0][3] = second_complex[0];
                peer.physical_model.location.m[1][3] = second_complex[1];
                peer.physical_model.location.m[2][3] = second_complex[2];
                let (pid, phandle) = w.units_mut().insert(peer, false);
                w.units_mut().get_mut(pid).unwrap().unit.mComplexUnit = Some(pid);

                (chandle, shandle, phandle)
            });
            (cell, handles)
        };

        let (cell_a, (cx_a, simple_a, peer_a)) = seed([1.0, 2.0, 3.0], (4, 6), [4.0, 6.0, 0.0]);
        let (cell_b, (cx_b, simple_b, peer_b)) = seed([10.0, 20.0, 30.0], (16, 28), [15.0, 32.0, 0.0]);
        let first: &dyn crate::world::game_hooks::GameWorld = &cell_a;
        let second: &dyn crate::world::game_hooks::GameWorld = &cell_b;

        // Ambient TLS global world does not contain these units.
        assert!(geometry_for_owner(None, cx_a, |_, u| Some(position(u))).is_none());
        assert!(geometry_for_owner(None, cx_b, |_, u| Some(position(u))).is_none());

        // Cross-world lookups reject handles from the other arena.
        assert!(geometry_for(first, cx_b, |_, u| Some(position(u))).is_none());
        assert!(geometry_for(second, cx_a, |_, u| Some(position(u))).is_none());
        assert!(geometry_for(first, 0u64, |_, u| Some(position(u))).is_none());

        // `_in` and `_for` helpers read strictly from the supplied world/owner.
        first.inspect(|w| {
            assert_eq!(position_of_in(w, cx_a), [1.0, 2.0, 3.0]);
            assert_eq!(position_of_in(w, simple_a), [4.5, 6.5, 0.0]);
            assert_eq!(distance_squared_to_unit_of_in(w, cx_a, simple_a), 25.0);
            assert_eq!(complex_distance_in(w, cx_a, peer_a), Some(25.0));
        });
        second.inspect(|w| {
            assert_eq!(position_of_in(w, cx_b), [10.0, 20.0, 30.0]);
            assert_eq!(position_of_in(w, simple_b), [16.5, 28.5, 0.0]);
            assert_eq!(distance_squared_to_unit_of_in(w, cx_b, simple_b), 100.0);
            assert_eq!(complex_distance_in(w, cx_b, peer_b), Some(169.0));
        });

        assert_eq!(position_of_for(first, UnitKey::ComplexOf(cx_a)), [1.0, 2.0, 3.0]);
        assert_eq!(position_of_for(second, UnitKey::ComplexOf(cx_b)), [10.0, 20.0, 30.0]);
        assert_eq!(distance_squared_to_unit_of_for(first, cx_a, simple_a), 25.0);
        assert_eq!(distance_squared_to_unit_of_for(second, cx_b, simple_b), 100.0);
        assert_eq!(complex_distance_for(first, cx_a, peer_a), Some(25.0));
        assert_eq!(complex_distance_for(second, cx_b, peer_b), Some(169.0));
    }
}
