//! EEUnit construction and lifetime. Only record-only work happens inside
//! the same world borrow. Callbacks and RNG draws remain in simulation order.

use crate::units::{
    kinds::{EE_OBJECT_COMPLEX_UNIT, EE_OBJECT_UNIT},
    player_upgrades, rec,
};
use ee_base::math::um::lrintf;
#[path = "eu_records.rs"]
pub(super) mod record;
use record::UnitEdit;

pub(super) trait UnitRecords {
    fn records<R>(&mut self, change: impl FnOnce(&mut crate::World) -> R) -> R;
}
impl UnitRecords for crate::World {
    fn records<R>(&mut self, change: impl FnOnce(&mut crate::World) -> R) -> R {
        change(self)
    }
}

pub(super) trait Lifecycle: UnitRecords {
    fn rts_reset(&mut self, unit: u64) {
        self.records(|w| reset_rts(rec::unit_mut_in(w, unit).expect("live unit")));
    }
    fn reset_complex(&mut self, unit: u64);
    fn move_to(&mut self, unit: u64, tile: (i32, i32));
    fn free_node(&mut self, unit: u64);
    fn retire(&mut self, id: crate::ids::UnitId);
    fn removed(&mut self, unit: u64);
    fn media(&mut self, unit: u64, load: bool, background: bool);
    fn invalidate(&mut self, unit: u64);
    fn release(&mut self, unit: u64);
    fn reference(&mut self, unit: u64);
}

/// RTSUnit::Reset preserves dynamic kind and store membership.
fn reset_rts(u: &mut crate::world::Unit) {
    let f = &mut u.rts;
    f.mUnitID = u32::MAX;
    f.mTileNode = None;
    f.mTile = None;
    f.mTileX = -10000;
    f.mTileY = -10000;
    f.mNext = None;
    f.mPrevious = None;
    f.mPlayer = None;
    f.mIsQueuedForDelete = false;
    f.mIsEditorSelected = false;
    f.mIsValid = false;
    f.mIsNodeFreed = false;
    u.tile_node = None;
}

fn initialize_rts(w: &mut crate::World, unit: u64, linked: bool) {
    let id = rec::unit_id_in(w, unit).expect("live unit");
    let u = w.units_mut().get_mut(id).expect("live unit");
    reset_rts(u);
    if linked {
        u.tile_node = Some(Default::default());
        u.rts.mTileNode = crate::ids::TileNodeHandle::from_u64(id.to_raw());
    }
    u.rts.mIsValid = true;
}

/// Invalidation removes the live ID. Final release clears its deferred entry.
/// A failed check can reenter and replace the unit. Only retry on the same generation.
pub(super) fn release_node(
    w: &mut crate::World,
    unit: u64,
    verified: Option<crate::ids::UnitId>,
) -> Result<(), crate::ids::UnitId> {
    let id = if let Some(id) = verified {
        if w.units().handle_of(id) != Some(unit) {
            return Ok(());
        }
        id
    } else {
        rec::unit_id_in(w, unit).expect("live unit")
    };
    let record = w.units().get(id).expect("live unit");
    if verified.is_none() && record.rts.mIsValid {
        return Err(id);
    }
    let key = record.rts.mUnitID;
    if key != u32::MAX {
        w.unit_ids.unregister(key, unit as usize);
    }
    w.with_unit_store_ctx(|s, _| s.remove_stored_unit(unit));
    let u = w.units_mut().get_mut(id).expect("live unit");
    u.tile_node = None;
    u.rts.mTileNode = None;
    u.rts.mIsNodeFreed = true;
    Ok(())
}

pub(super) fn rts_free_node(h: &mut impl UnitRecords, unit: u64) {
    if let Err(id) = h.records(|w| release_node(w, unit, None)) {
        verify_release(h, unit, id);
    }
}

pub(super) fn verify_release(h: &mut impl UnitRecords, unit: u64, id: crate::ids::UnitId) {
    ee_base::error::verify(r"C:\EEX\RTS Engine\Units\RTSUnit.cpp", 119, "this->mIsValid == false");
    h.records(|w| release_node(w, unit, Some(id))).expect("already verified");
}

fn reset_in(w: &mut crate::World, unit: u64) {
    use UnitEdit::*;
    for edit in [Class(0), ClearComplex, ResourceAmount(0), ClearResourceType, HitPoints(0), ClearHidden, ClearStats] {
        edit.apply_in(w, unit);
    }
}

pub(super) fn reset(h: &mut impl Lifecycle, unit: u64) {
    h.records(|w| reset_in(w, unit))
}
fn zero_holders(w: &mut crate::World, unit: u64) -> Option<crate::ids::UnitId> {
    let id = rec::unit_id_in(w, unit)?;
    w.units_mut().set_holders(id, 0);
    Some(id)
}

fn prepare_complex(record: &mut crate::world::unit::Unit) {
    record.waypoints = Some(Box::default());
    crate::world::unit_arrays::clear(&mut record.complex);
}

/// Publish the base object and finish the record-only part of both constructors
/// in order. The complex reset can invoke gameplay code and runs separately.
fn publish(
    h: &mut impl UnitRecords,
    mut record: Box<crate::world::Unit>,
    complex: bool,
    run_constructors: bool,
) -> (crate::ids::UnitId, u64) {
    if run_constructors {
        record.rts.mObjectKind.mValue = EE_OBJECT_UNIT;
    } else if complex {
        prepare_complex(&mut record);
    }
    h.records(|w| {
        let pooled = complex && w.units().pools_complex_units();
        let (id, unit) = w.units_mut().insert(record, pooled);
        if run_constructors {
            reset_rts(w.units_mut().get_mut(id).expect("new unit"));
            reset_in(w, unit);
            w.units_mut().set_holders(id, 0);
            if complex {
                let record = w.units_mut().get_mut(id).expect("new unit");
                prepare_complex(record);
                record.rts.mObjectKind.mValue = EE_OBJECT_COMPLEX_UNIT;
                record.complex.mDisabledReason = 0;
                reset_rts(record);
                reset_in(w, unit);
            }
        }
        (id, unit)
    })
}

fn finish_complex(h: &mut impl Lifecycle, unit: u64) {
    h.reset_complex(unit);
    h.records(|w| zero_holders(w, unit));
}

/// Final store removal and unlinking must operate on the same generation.
/// Return the entry to let its owned fields drop outside the world borrow.
fn detach(w: &mut crate::World, id: crate::ids::UnitId) -> Option<crate::world::unit::UnitEntry> {
    let unit = w.units().handle_of(id)?;
    w.with_unit_store_ctx(|store, _| store.remove_stored_unit(unit));
    unlink_unit(w.units_mut(), id)
}

/// The base destructor installs the simple-unit kind before dispatching
/// FreeNode. The callback may retire this generation or reuse its slot.
pub(super) struct BaseDestruction {
    id: crate::ids::UnitId,
    handle: u64,
}

impl BaseDestruction {
    #[cfg(test)]
    pub(super) fn target(&self) -> (crate::ids::UnitId, u64) {
        (self.id, self.handle)
    }

    pub(super) fn begin(units: &mut crate::world::Units, id: crate::ids::UnitId) -> Option<Self> {
        let record = units.get_mut(id)?;
        record.rts.mObjectKind.mValue = EE_OBJECT_UNIT;
        Some(Self { id, handle: record.as_handle() })
    }

    fn finish(self, h: &mut impl Lifecycle) {
        h.free_node(self.handle);
        finish_destruction(h, self.id);
    }

    pub(super) fn retire(self, lifecycle: &mut Game) {
        #[cfg(not(test))]
        self.finish(lifecycle);
        #[cfg(test)]
        finish_destruction(lifecycle, self.id);
    }
}

fn destroy(h: &mut impl Lifecycle, id: crate::ids::UnitId) {
    if let Some(base) = h.records(|w| BaseDestruction::begin(w.units_mut(), id)) {
        base.finish(h);
    }
}

fn finish_destruction(h: &mut impl UnitRecords, id: crate::ids::UnitId) {
    let detached = h.records(|w| {
        let Some(record) = w.units_mut().get_mut(id) else { return Ok(None) };
        record.rts.mObjectKind.mValue = 0;
        if record.rts.mIsValid {
            return Err(());
        }
        Ok(detach(w, id))
    });
    if detached.is_err() {
        ee_base::error::verify("Empire Earth.cpp", 62, "this->mIsValid == false");
        drop(h.records(|w| detach(w, id)));
    }
}
pub(super) fn clear(h: &mut impl Lifecycle, unit: u64) {
    h.records(|w| {
        reset_in(w, unit);
        reset_rts(rec::unit_mut_in(w, unit).expect("live unit"));
        UnitEdit::Invalidate.apply_in(w, unit);
    });
}
pub(super) fn last_dereference(h: &mut impl Lifecycle, unit: u64) {
    h.free_node(unit);
    if let Some(id) = h.records(|w| zero_holders(w, unit)) {
        h.retire(id)
    }
}
pub(super) fn remove(h: &mut impl Lifecycle, unit: u64, background: bool) {
    h.removed(unit);
    let deferred = background
        && !h.records(|w| {
            w.shared.shutting_down() || crate::world::WorldView::from_world(w).is_some_and(|v| v.clearing())
        });
    h.media(unit, false, deferred);
    h.records(|w| {
        UnitEdit::HitPoints(0).apply_in(w, unit);
        if let Some(complex) = rec::unit_in(w, unit).and_then(|u| u.unit.mComplexUnit) {
            let handle = w.units().handle_of_opt(Some(complex));
            crate::app::active_ffi::queue_unit_in(w, handle, false);
        }
    });
    h.invalidate(unit)
}

fn scaled_health(points: i32, source_max: i32, target_max: i32) -> i32 {
    let fraction = points as f32 / source_max as f32;
    lrintf(target_max as f32 * fraction)
}
pub(super) fn copy_from(h: &mut impl Lifecycle, unit: u64, other: u64) {
    h.records(|w| {
        let other = rec::unit_in(w, other).filter(|x| x.rts.mObjectKind.mValue >= EE_OBJECT_UNIT).map_or(0, |_| other);
        UnitEdit::CopyResourceType(other).apply_in(w, unit);
        let source_max = player_upgrades::max_hit_points_in(w, other).unwrap_or_default();
        let target_max = player_upgrades::max_hit_points_in(w, unit).unwrap_or_default();
        let points = rec::unit_in(w, other).map_or(0, |u| u.unit.mHitPoints);
        UnitEdit::HitPoints(scaled_health(points, source_max, target_max)).apply_in(w, unit);
        UnitEdit::CopyResourceAmount(other).apply_in(w, unit);
    });
}
fn init_start(h: &mut impl Lifecycle, unit: u64, class: u64, player: u64, linked: bool) {
    h.records(|w| {
        initialize_rts(w, unit, linked);
        reset_in(w, unit);
        if let Some(id) = rec::unit_id_in(w, unit) {
            if w.units().holders(id) == Some(0) {
                w.units_mut().set_holders(id, 1);
            }
        }
        UnitEdit::Player(player).apply_in(w, unit);
        UnitEdit::Class(class).apply_in(w, unit);
        if linked {
            UnitEdit::ComplexSelf.apply_in(w, unit)
        }
        if class != 0 {
            player_upgrades::assign_stats_in(w, unit, player);
        }
        if linked {
            UnitEdit::ResourceAmount(0).apply_in(w, unit);
            UnitEdit::ClearResourceType.apply_in(w, unit);
            UnitEdit::HitPoints(0).apply_in(w, unit);
        }
    });
}
fn init_at(h: &mut impl Lifecycle, unit: u64, class: u64, tile: (i32, i32), player: u64) {
    init_start(h, unit, class, player, false);
    h.move_to(unit, tile)
}
pub(super) fn init_complex(h: &mut impl Lifecycle, unit: u64, class: u64, player: u64) {
    init_start(h, unit, class, player, true)
}
pub(super) fn load_media(h: &mut impl Lifecycle, unit: u64, foundation: bool) {
    h.media(unit, true, foundation)
}

pub(super) struct Regrowth {
    forest: u64,
    clock: std::sync::Arc<crate::units::physics_save::SessionClock>,
    tile: (i32, i32),
    random: std::sync::Arc<ee_base::random::RandomStream>,
}
impl Regrowth {
    fn capture(world: &crate::World, unit: u64, forest: u64) -> Self {
        Self {
            forest,
            tile: rec::unit_in(world, unit).map(|u| (u.rts.mTileX, u.rts.mTileY)).unwrap_or_default(),
            random: world.shared.random.clone(),
            clock: world.shared.clock.clone(),
        }
    }

    fn game_time(&self) -> i32 {
        self.clock.snapshot().map_or(0, |p| p.mGameTime)
    }
}

pub(super) trait Forest: UnitRecords {
    fn kind(&self, unit: u64) -> u32;
    fn due_forest(&mut self, unit: u64) -> Option<Regrowth>;
    fn citizen(&self, by: u64) -> bool;
    fn draw(&mut self, site: &Regrowth, min: i32, max: i32) -> i32 {
        site.random.generate_int(min, max)
    }
    fn regrow(&mut self, site: &Regrowth, radius: i32, count: i32);
    fn renew(&mut self, forest: u64, next: u32);
}
pub(super) fn regrow_forest(h: &mut impl Forest, unit: u64, by: u64) {
    if matches!(h.kind(unit), 0x2fb | 0x306 | 0x307 | 0x340..=0x345 | 0x348 | 0x24b | 0x24c) {
        return;
    }
    let Some(site) = h.due_forest(unit) else { return };
    let (radius, count) = if by != 0 && h.citizen(by) { (h.draw(&site, 0, 2), h.draw(&site, 1, 2)) } else { (3, 3) };
    h.regrow(&site, radius, count);
    let next = site.game_time().wrapping_add(h.draw(&site, 125_000, 275_000));
    h.renew(site.forest, next as u32)
}
pub(super) fn set_last_attacker(h: &mut impl Lifecycle, unit: u64, attacker: u64) {
    let last = h.records(|w| w.units().handle_of_opt(rec::unit_in(w, unit).and_then(|u| u.complex.mLastAttacker)));
    if last == attacker {
        return;
    }
    if last != 0 {
        h.release(last)
    }
    h.records(|w| UnitEdit::LastAttacker(attacker).apply_in(w, unit));
    h.reference(attacker)
}
/// Both kinds start with the RTS constructor's off-map, unlinked defaults.
/// Publish the allocation before the EE constructors, which look it up again.
pub(super) fn allocate_unit(complex: bool) -> u64 {
    let mut unit = Box::new(crate::world::unit::Unit::new(complex));
    unit.rts.mUnitID = u32::MAX;
    unit.rts.mTileX = -10000;
    unit.rts.mTileY = -10000;
    unit.rts.mIsNodeFreed = true;
    // Bare simulation tests allocate the same arena storage without live resets.
    let (_, handle) = publish(&mut Game, unit, complex, !cfg!(test));
    #[cfg(not(test))]
    if complex {
        finish_complex(&mut Game, handle);
    }
    handle
}

impl Game {
    /// Keep the original generation visible through the last FreeNode callback.
    /// Headless tests skip the game callback but use the same validity check,
    /// store cleanup and arena retirement.
    pub(super) fn retire_unit(&mut self, id: crate::ids::UnitId) {
        #[cfg(not(test))]
        destroy(self, id);
        #[cfg(test)]
        finish_destruction(self, id);
    }
}

/// Detach only the generation that reached its last reference. Return the entry
/// so dropping its owned fields runs after releasing the arena borrow.
pub(super) fn unlink_unit(
    units: &mut crate::world::unit::Units,
    id: crate::ids::UnitId,
) -> Option<crate::world::unit::UnitEntry> {
    let unit = units.get_mut(id)?;
    unit.rts.mTileNode = None;
    unit.tile_node = None;
    units.remove(id)
}

#[derive(Default)]
pub(crate) struct Game;
impl UnitRecords for Game {
    fn records<R>(&mut self, change: impl FnOnce(&mut crate::World) -> R) -> R {
        crate::world::game_hooks::with_world_mut(change)
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::{cu_fwd_view as fwd, host_fwd};

    pub(crate) use super::Game;
    impl Lifecycle for Game {
        fn reset_complex(&mut self, unit: u64) {
            crate::units::cu_life::reset(&mut crate::units::cu_body::game::Game::default(), unit, 1, false)
        }
        fn move_to(&mut self, unit: u64, (x, y): (i32, i32)) {
            crate::units::eu_body::game::move_to(unit, (i64::from(x), i64::from(y)), false)
        }
        fn free_node(&mut self, unit: u64) {
            crate::units::unit_calls::game::free_node(unit)
        }
        fn retire(&mut self, id: crate::ids::UnitId) {
            self.retire_unit(id)
        }
        fn removed(&mut self, unit: u64) {
            self.records(|world| {
                let now = world.shared.clock.presentation_ms() as i32;
                crate::units::uc_rest::unit_removed(world, unit, || now)
            });
        }
        fn media(&mut self, unit: u64, load: bool, background: bool) {
            host_fwd::unit_media(unit, load, background)
        }
        fn invalidate(&mut self, unit: u64) {
            crate::units::player_roster::invalidate(unit);
        }
        fn release(&mut self, unit: u64) {
            fwd::unit_dereference(unit)
        }
        fn reference(&mut self, unit: u64) {
            fwd::unit_reference(unit);
        }
    }
    impl Forest for Game {
        fn kind(&self, unit: u64) -> u32 {
            fwd::unit_type(unit) as u32
        }
        fn due_forest(&mut self, unit: u64) -> Option<Regrowth> {
            let forest = host_fwd::cm().unit_area_at(crate::astar::cm_queries::CmArea::Forest, unit);
            if forest == 0 {
                return None;
            }
            self.records(|world| {
                let area = world.areas().forest(forest)?;
                let site = Regrowth::capture(world, unit, forest);
                (area.rec.next_renewal <= site.game_time() as u32 && (area.base.tiles.set.size()) > 1).then_some(site)
            })
        }
        fn citizen(&self, by: u64) -> bool {
            rec::with_unit_class(by, |_, c| matches!(c.fields.mCategory, 6 | 0x16)).unwrap_or(false)
        }
        fn regrow(&mut self, site: &Regrowth, radius: i32, count: i32) {
            let (x, y) = site.tile;
            crate::astar::cm_world::ee_astar_forest_regrow(site.forest, x, y, radius, count, &site.random);
        }
        fn renew(&mut self, forest: u64, next: u32) {
            crate::astar::objects::with_forest(forest, |f| f.next_renewal = next);
        }
    }
    pub fn new_unit() -> u64 {
        allocate_unit(false)
    }
    pub fn create_unit(class: u64, [x, y]: [i32; 2], player: u64) -> u64 {
        let unit = new_unit();
        init_at(&mut Game, unit, class, (x, y), player);
        unit
    }
}

#[cfg(test)]
#[path = "eu_more_tests.rs"]
mod tests;
