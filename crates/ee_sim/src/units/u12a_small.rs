//! `EEComplexUnit`'s last small bodies (the units' lane, round 12; were EEComplexUnit.cpp, ee/EEUnit.h and
//! EEWorld.cpp): the pool's `Create`s, `SetPoolSize`, `ReleasePool` and `EEReportLeakingUnits`, the location setters
//! (`SetLocationXY`, `SetLocation`, `SetTransformation`), `SetScaledModel`, `IsInReach` with its CBQR record,
//! `SetOwner` and `ClearHolder`. The record functions also cover garrison, collision and squared distances.

use crate::combat::cg_query::CaptureScope;
use crate::units::cu_body::CuHost;
use crate::units::cu_records::{Change, Link, Query};
use crate::world::unit_fields::EeUnitsComplexUnitFields;

fn move_to<H: CuHost + ?Sized>(h: &mut H, unit: u64, x: f32, y: f32, update_tiles: bool) {
    h.move_to_location(unit, update_tiles, [x, y]);
}

/// `SetLocationXY(x, y, update tiles)`: the unit moved, then its model's 2D location.
pub fn set_location_xy<H: CuHost + ?Sized>(h: &mut H, unit: u64, x: f32, y: f32, update_tiles: bool) {
    move_to(h, unit, x, y, update_tiles);
    commit_position(h, unit, x, y, None);
}

/// `SetLocation(point, update tiles)`: the unit moved, then its model's 3D location.
pub fn set_location<H: CuHost + ?Sized>(h: &mut H, unit: u64, p: [f32; 3], update_tiles: bool) {
    move_to(h, unit, p[0], p[1], update_tiles);
    commit_position(h, unit, p[0], p[1], Some(p[2]));
}

/// Tile movement can change contacts and animation. Update the physical model
/// and the unit store's position only after those callbacks finish.
fn commit_position<H: CuHost + ?Sized>(_h: &mut H, unit: u64, x: f32, y: f32, z: Option<f32>) {
    let position = crate::units::uc_body::UnitEdit::Position(x, y, z);
    #[cfg(test)]
    _h.edit_unit(unit, position);
    #[cfg(not(test))]
    super::step::UnitStep::live(unit, |step| {
        position.apply_in(step.world, unit);
    });
}

/// Move to the matrix translation before applying the model transform.
pub fn set_transformation<H: CuHost + ?Sized>(h: &mut H, unit: u64, m: &[[f32; 4]; 4], update: bool) {
    move_to(h, unit, m[0][3], m[1][3], update);
    h.pm_set_location(unit, m);
}

/// `SetScaledModel(model)`: the model, scaled by the class's tile size.
pub fn set_scaled_model<H: CuHost + ?Sized>(h: &mut H, unit: u64, model: u64) {
    h.set_scaled_model(unit, model);
}

/// `EEComplexUnit::Create()`: a pool unit reset to its defaults.
pub fn create<H: CuHost + ?Sized>(h: &mut H) -> u64 {
    let unit = crate::units::eu_more::allocate_unit(true);
    h.reset_rts(unit);
    h.reset_unit(unit);
    h.reset_complex(unit);
    unit
}

/// Initialize only after publishing the new unit to its arena.
fn create_init(init: impl FnOnce(u64)) -> u64 {
    let unit = crate::units::eu_more::allocate_unit(true);
    init(unit);
    unit
}

/// `IsInReach(target)`: the combat reach inside a host-read scope; the outermost read is recorded with the weapon
/// tag point before and after.
pub(crate) fn is_in_reach<H: CuHost + ?Sized>(scope: CaptureScope, h: &mut H, unit: u64, target: u64) -> bool {
    let tag_before = h.read_record(unit, Query::WeaponTag);
    let reach = h.in_reach(unit, target);
    if !scope.query {
        h.capture_in_reach(unit, target, (reach, tag_before));
    }
    reach
}

/// `SetOwner(owner)`: a different owner replaces the old one (dereferenced) and is referenced.
pub fn set_owner<H: CuHost + ?Sized>(h: &mut H, unit: u64, owner: u64) {
    let old = h.read_record(unit, Query::Owner) as u64;
    if old != owner {
        if old != 0 {
            h.dereference(unit, old);
        }
        h.write_record(unit, Change::Link(Link::Owner, owner));
        h.reference_other(unit, owner);
    }
}

/// `ClearHolder()`: the holder dereferenced and forgotten.
pub fn clear_holder<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let holder = h.read_record(unit, Query::Holder) as u64;
    if holder != 0 {
        h.dereference(unit, holder);
    }
    h.write_record(unit, Change::Link(Link::Holder, 0));
}

/// `HasEffect(kind)`: whether an area effect of a kind acts on the unit (`GetEffect` into a dummy).
pub fn has_effect<H: CuHost + ?Sized>(h: &mut H, unit: u64, kind: i64) -> bool {
    crate::units::cu_world::get_effect(h, unit, kind).is_some()
}

/// `ClearGarrison()`.
pub fn clear_garrison(fields: &mut EeUnitsComplexUnitFields) {
    fields.mGarrisonPopulation = 0;
    fields.mGarrisonCount = 0;
}

/// `ClearCollisionState()`: the state, the collision tile (off the map) and the resolution count.
pub fn clear_collision_state(fields: &mut EeUnitsComplexUnitFields) {
    fields.mCollisionState = 0;
    fields.mCollisionTile.mX = -10000;
    fields.mCollisionTile.mY = fields.mCollisionTile.mX;
    fields.mCollisionResolutionCount = 0.0;
}

/// `DistanceSquaredTo(unit)`: between two locations' x and y (the original's order: dy first, dx squared first).
pub fn distance_squared(from: [f32; 2], to: [f32; 2]) -> f32 {
    let dy = from[1] - to[1];
    let dx = from[0] - to[0];
    dx * dx + dy * dy
}

/// `DistanceSquaredToTileXY(tile x, tile y)`: from a location to a tile's corner (dx first, dy squared first).
pub fn distance_squared_to_tile(from: [f32; 2], tile_x: i32, tile_y: i32) -> f32 {
    let dx = from[0] - tile_x as f32;
    let dy = from[1] - tile_y as f32;
    dy * dy + dx * dx
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::cu_body::game::Game;
    /// Allocate a complex unit according to the pool debugging setting.
    pub fn create_unit() -> u64 {
        create(&mut Game::default())
    }

    /// Safe handle-based `EEComplexUnit::SetTransformation(m, update_tiles)`.
    pub(crate) fn set_transformation_of(unit: u64, m: &[[f32; 4]; 4], update_tiles: bool) {
        set_transformation(&mut Game::default(), unit, m, update_tiles);
    }

    /// `EEComplexUnit::SetTransformation(transformation, update tiles)`: the unit moved to the transformation's x and
    /// y (its row-major matrix's translation), then its model's transformation.
    pub fn ee_units_cu_set_transformation(unit: u64, m: &[[f32; 4]; 4], update_tiles: bool) {
        set_transformation_of(unit, m, update_tiles);
    }

    /// `EEComplexUnit::SetLocation(point, update tiles)`: the unit moved, then its model's 3D location.
    pub fn cu_set_location(unit: u64, x: f32, y: f32, z: f32, update_tiles: bool) {
        set_location(&mut Game::default(), unit, [x, y, z], update_tiles);
    }

    /// `EEComplexUnit::Create(class, transformation, player, goal queue count)`: the new unit.
    pub fn cu_create_init(class: u64, transformation: &[[f32; 4]; 4], player: u64, goal_queues: u32) -> u64 {
        create_init(|unit| {
            crate::units::cu_life::init(
                &mut Game::default(),
                unit,
                class,
                *transformation,
                player,
                i64::from(goal_queues),
            );
        })
    }

    /// `EEComplexUnit::DistanceSquaredTo`: between two transformations' positions (row-major 4 x 4: x and y are
    /// rows 0 and 1 of the last column).
    pub fn cu_distance_squared(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> f32 {
        distance_squared([a[0][3], a[1][3]], [b[0][3], b[1][3]])
    }

    /// `EEComplexUnit::DistanceSquaredToTileXY`: from a transformation's position to a tile.
    pub fn cu_distance_squared_to_tile(a: &[[f32; 4]; 4], tile_x: i32, tile_y: i32) -> f32 {
        distance_squared_to_tile([a[0][3], a[1][3]], tile_x, tile_y)
    }
}

#[cfg(test)]
mod tests {
    use crate::units::cu_records::{Link, Query, Trace};

    use super::*;

    #[derive(Default)]
    struct Rec {
        templates: Vec<usize>,
        log: Vec<(Trace, u64, u64, i64, i64, [f32; 3])>,
        answers: Vec<(Trace, i64)>,
    }

    impl CuHost for Rec {
        fn affecting_effects(&mut self, _: u64) -> Option<crate::tech::area_records::AreaLinks> {
            Some(crate::tech::area_records::AreaLinks {
                records: Default::default(),
                items: (1..=2).filter_map(crate::ids::AreaEffectHandle::from_raw).collect(),
            })
        }
        fn affecting_template(
            &mut self,
            _records: &crate::tech::area_records::AreaRecords,
            effect: crate::ids::AreaEffectHandle,
        ) -> (i32, Option<crate::ids::AreaGraphicHandle>) {
            self.templates.push(effect.raw());
            (5, None)
        }

        fn record(&mut self, op: Trace, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
            self.log.push((op, unit, a, b, c, [f[0], f[1], f[2]]));
            self.answers.iter().find(|e| e.0 == op).map_or(0, |e| e.1)
        }
    }

    fn ops(r: &Rec) -> Vec<Trace> {
        r.log.iter().map(|e| e.0).collect()
    }

    #[test]
    fn the_location_setters_move_the_unit_before_its_model() {
        let mut r = Rec::default();
        set_location_xy(&mut r, 1, 2.5, 3.5, true);
        assert_eq!(
            r.log,
            [(Trace::MoveToLocation, 1, 0, 1, 0, [2.5, 3.5, 0.0]), (Trace::SetModelXY, 1, 0, 0, 0, [2.5, 3.5, 0.0])]
        );
        let mut r = Rec::default();
        set_location(&mut r, 1, [4.0, 5.0, 6.0], false);
        assert_eq!(
            r.log,
            [(Trace::MoveToLocation, 1, 0, 0, 0, [4.0, 5.0, 0.0]), (Trace::SetModelXYZ, 1, 0, 0, 0, [4.0, 5.0, 6.0])]
        );
        let mut r = Rec::default();
        let mut matrix = [[0.0; 4]; 4];
        matrix[0][3] = 7.0;
        matrix[1][3] = 8.0;
        set_transformation(&mut r, 1, &matrix, true);
        assert_eq!(
            r.log,
            [
                (Trace::MoveToLocation, 1, 0, 1, 0, [7.0, 8.0, 0.0]),
                (Trace::TPmSetLocation, 1, std::ptr::from_ref(&matrix) as usize as u64, 0, 0, [0.0; 3])
            ]
        );
        let mut r = Rec::default();
        set_scaled_model(&mut r, 1, 0x80);
        assert_eq!(ops(&r), [Trace::SetPlacedModel, Trace::SetTileScale]);
        assert_eq!(r.log[0].2, 0x80);
    }

    #[test]
    fn the_pool_bodies_in_the_originals_order() {
        let mut r = Rec::default();
        crate::units::rec::with_units_mut(|arena| arena.configure_diagnostics(true, false));
        let heap = create(&mut r);
        crate::units::rec::with_units_mut(|arena| arena.configure_diagnostics(false, false));
        assert_eq!(ops(&r), [Trace::ResetRts, Trace::ResetUnit, Trace::ResetComplex]);
        assert!(r.log.iter().all(|e| e.1 == heap));
        let mut observed = None;
        let args = (0x90, 0x91, 0x92, 3);
        let pool = create_init(|unit| {
            assert!(crate::units::rec::with_unit(unit, |_| ()).is_some());
            observed = Some((unit, args));
        });
        assert_eq!(observed, Some((pool, args)));
        crate::units::rec::with_units_mut(|arena| {
            for (handle, pooled) in [(heap, false), (pool, true)] {
                let entry = arena.remove_by_handle(handle).unwrap();
                assert_eq!(entry.pooled, pooled);
                assert!(entry.unit.is_complex_alloc());
                assert!(entry.unit.waypoints.is_some());
                assert_eq!(entry.unit.rts.mUnitID, u32::MAX);
                assert_eq!((entry.unit.rts.mTileX, entry.unit.rts.mTileY), (-10000, -10000));
                assert!(entry.unit.rts.mIsNodeFreed);
            }
        });
    }

    #[test]
    fn the_reach_is_recorded_only_by_the_outermost_read() {
        let mut r =
            Rec { answers: vec![(Trace::Read(Query::WeaponTag), 3), (Trace::InReach, 1)], ..Default::default() };
        assert!(is_in_reach(CaptureScope::default(), &mut r, 1, 9));
        assert_eq!(ops(&r), [Trace::Read(Query::WeaponTag), Trace::InReach, Trace::TCaptureInReach,]);
        assert_eq!(r.log[2], (Trace::TCaptureInReach, 1, 9, 1, 3, [0.0; 3]));
        let mut r = Rec::default();
        assert!(!is_in_reach(CaptureScope::default().in_query(), &mut r, 1, 9));
        assert_eq!(ops(&r), [Trace::Read(Query::WeaponTag), Trace::InReach]);
    }

    #[test]
    fn the_owner_and_the_holder_are_released_before_they_change() {
        let mut r = Rec { answers: vec![(Trace::Read(Query::Owner), 0x30)], ..Default::default() };
        set_owner(&mut r, 1, 0x40);
        assert_eq!(
            r.log.iter().map(|e| (e.0, e.2)).collect::<Vec<_>>(),
            [
                (Trace::Read(Query::Owner), 0),
                (Trace::Dereference, 0x30),
                (Trace::Link(Link::Owner), 0x40),
                (Trace::ReferenceOther, 0x40)
            ]
        );
        let mut r = Rec { answers: vec![(Trace::Read(Query::Owner), 0x40)], ..Default::default() };
        set_owner(&mut r, 1, 0x40);
        assert_eq!(ops(&r), [Trace::Read(Query::Owner)]);
        let mut r = Rec::default();
        set_owner(&mut r, 1, 0x40);
        assert_eq!(ops(&r), [Trace::Read(Query::Owner), Trace::Link(Link::Owner), Trace::ReferenceOther]);
        let mut r = Rec { answers: vec![(Trace::Read(Query::Holder), 0x50)], ..Default::default() };
        clear_holder(&mut r, 1);
        assert_eq!(ops(&r), [Trace::Read(Query::Holder), Trace::Dereference, Trace::Link(Link::Holder)]);
        assert_eq!(r.log[1].2, 0x50);
        let mut r = Rec::default();
        clear_holder(&mut r, 1);
        assert_eq!(ops(&r), [Trace::Read(Query::Holder), Trace::Link(Link::Holder)]);
        let mut r = Rec::default();
        assert!(has_effect(&mut r, 1, 5) && !has_effect(&mut r, 1, 6));
        assert_eq!(r.templates, [1, 1, 2]);
    }

    #[test]
    fn the_record_bodies_and_the_distances() {
        let mut f = EeUnitsComplexUnitFields { mGarrisonCount: 3, mGarrisonPopulation: 4, ..Default::default() };
        clear_garrison(&mut f);
        assert_eq!((f.mGarrisonCount, f.mGarrisonPopulation), (0, 0));
        f.mCollisionState = 2;
        f.mCollisionResolutionCount = 1.5;
        clear_collision_state(&mut f);
        assert_eq!((f.mCollisionState, f.mCollisionTile.mX, f.mCollisionTile.mY), (0, -10000, -10000));
        assert_eq!(f.mCollisionResolutionCount, 0.0);
        assert_eq!(distance_squared([1.0, 2.0], [4.0, 6.0]), 25.0);
        assert_eq!(distance_squared_to_tile([1.5, 2.0], 4, 6), 22.25);
    }
}
