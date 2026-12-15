//! `EEComplexUnit`'s small bodies (the units' lane, round 9; were EEComplexUnit.cpp): `Clear`, `LastDereference`,
//! `ReleaseSound`, `SetSound`, `ReleaseHealEffect`, `HoldUnit`, `ClearAllGoalQueues`, `PartFinished`, the combat
//! world's ignore and reach wrappers with their CBXR records (`IgnoreTarget`, `IsTargetIgnored`, `CanReachUnit`,
//! `IsOnTileBorderingTarget`) and PayInsurance's chat line.
//! Each CBXR record immediately follows the world call it records.

use crate::geom::{collision::CollisionModelId, model_handle::ModelHandle};
use crate::tech::area_effect::UnitEffectList;
use crate::units::cu_body::CuHost;
use crate::units::cu_records::{Change, Field, Link, Query};
use crate::units::eu_more::{BaseDestruction, Game as UnitLifecycle, UnitRecords};
#[cfg(test)]
use crate::units::rec;

/// `Clear()`: the complex unit's, the unit's and the base's resets, then invalid.
pub fn clear<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    h.reset_complex(unit);
    h.reset_unit(unit);
    h.reset_rts(unit);
    h.write_record(unit, Change::Field(Field::Invalidate));
}

/// `LastDereference()`: the node freed and the unit back in the pool.
pub(super) fn last_dereference<H: CuHost + ?Sized>(h: &mut H, unit: u64, pending: super::cu_life::PendingModelRelease) {
    let id = pending.key;
    #[cfg(test)]
    {
        h.free_node(unit);
        h.clear_references(unit);
    }
    #[cfg(not(test))]
    if !pending.free(unit, true) {
        return;
    }
    destroy_complex(h, &mut UnitLifecycle, id, unit);
}

/// Changing the placed model can destroy a collision entry. Do this outside
/// the unit arena, and install the result only after revalidating the unit.
pub(super) struct ModelPlacement {
    model: Option<ModelHandle>,
    collision: CollisionModelId,
}

/// Frame and animation state that become visible with the replacement model.
pub(super) enum ModelChange {
    Placement,
    Scaled,
    Frame(u32),
    Animation { frame: u32, paused: bool },
}
impl ModelChange {
    pub(super) fn install(self, step: super::step::UnitStep<'_>, id: crate::ids::UnitId, placement: ModelPlacement) {
        if step.key != Some(id) {
            return;
        }
        let scale = if matches!(self, Self::Scaled) {
            step.world
                .units()
                .get(id)
                .and_then(|u| step.world.class(u.unit.mUnitClass?))
                .map_or(0., |class| class.fields.mTileSize as f32)
        } else {
            0.
        };
        let Some(unit) = step.world.units_mut().get_mut(id) else { return };
        placement.install(unit);
        match self {
            Self::Placement => (),
            Self::Scaled => unit.physical_model.scale = scale,
            Self::Frame(frame) => unit.physical_model.frame = frame,
            Self::Animation { frame, paused } => {
                unit.physical_model.frame = frame;
                unit.complex.mAnimationTime = 0;
                unit.complex.mIsAnimationPaused = paused;
            }
        }
    }
}

impl ModelPlacement {
    #[cfg(test)]
    pub(super) fn cleared() -> Self {
        Self { model: None, collision: CollisionModelId::NULL }
    }

    #[cfg(not(test))]
    pub(super) fn replace(
        models: &crate::geom::model_library::ModelReader,
        mut model: Option<ModelHandle>,
        next: Option<ModelHandle>,
    ) -> Self {
        let collision = models.set_placed_model(&mut model, next);
        Self { model, collision }
    }

    pub(super) fn install(self, unit: &mut crate::world::Unit) {
        unit.physical_model.model = self.model;
        unit.physical_model.collision_model = self.collision;
        unit.physical_model.built_volumes = None;
    }
}

fn destroy_complex<H: CuHost + ?Sized>(_h: &mut H, lifecycle: &mut UnitLifecycle, id: crate::ids::UnitId, unit: u64) {
    // FreeNode runs again at the start of the complex destructor, before
    // releasing the affecting list and then the unit's own effects.
    #[cfg(not(test))]
    crate::units::unit_calls::game::free_node(unit);
    let mut effects = [UnitEffectList::Affecting, UnitEffectList::Generated].into_iter();
    let mut placement = None;
    let queues = loop {
        match lifecycle.records(|world| detach(world, id, &mut effects, placement.take())) {
            None => return,
            Some(Detached::Effects(items)) => {
                #[cfg(not(test))]
                items.release();
                #[cfg(test)]
                assert!(items.items.is_empty(), "a fixture with live effects needs an effect manager");
            }
            Some(Detached::Model(model, models)) => {
                #[cfg(not(test))]
                let empty = ModelPlacement::replace(&models, model, None);
                #[cfg(test)]
                let empty = {
                    let _ = (model, models);
                    _h.clear_model(unit);
                    ModelPlacement::cleared()
                };
                placement = Some(empty);
            }
            Some(Detached::Base(base)) => return base.retire(lifecycle),
            Some(Detached::Queues(queues)) => break queues,
        }
    };
    // Goal destruction can dereference other units. Keep this unit registered
    // until every queue has finished, without retaining the arena borrow.
    for mut queue in queues {
        queue.clear_owned(&mut crate::units::goals::Goals);
    }
    lifecycle.retire_unit(id);
}

enum Detached {
    Base(BaseDestruction),
    Effects(crate::tech::area_records::AreaLinks),
    Model(Option<ModelHandle>, crate::geom::model_library::ModelReader),
    Queues(std::vec::IntoIter<Box<crate::units::goals::EeUnitsGoalQueue>>),
}

/// Empty lists require no callback. Otherwise yield the whole list, leaving
/// later lists and arrays intact until its last destructor has run.
fn detach(
    world: &mut crate::World,
    id: crate::ids::UnitId,
    effects: &mut impl Iterator<Item = UnitEffectList>,
    placement: Option<ModelPlacement>,
) -> Option<Detached> {
    let units = world.units_mut();
    let u = units.get_mut(id)?;
    if let Some(placement) = placement {
        placement.install(u);
        u.clear_contacts();
        let queues = u.drain_owned_goal_queues();
        // A goal destructor still sees a complex unit. With no queue there
        // is no callback between clearing contacts and the base transition.
        if queues.is_empty() {
            return BaseDestruction::begin(units, id).map(Detached::Base);
        }
        return Some(Detached::Queues(queues.into_iter()));
    }
    for kind in effects {
        let items = std::mem::take(&mut kind.get_mut(&mut u.complex).items);
        if !items.is_empty() {
            return Some(Detached::Effects(crate::tech::area_records::AreaLinks {
                records: world.shared.areas.clone(),
                items,
            }));
        }
    }
    crate::world::unit_arrays::free(&mut u.complex);
    u.waypoints = None;
    Some(Detached::Model(u.physical_model.model, world.shared.models.clone()))
}

/// `ReleaseSound()`: the playing sound released.
pub fn release_sound<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    if h.read_record(unit, Query::HasSound) != 0 {
        h.dereference_sound(unit);
    }
    h.write_record(unit, Change::Field(Field::Sound(crate::ids::SoundInstanceHandle::from_u64(0))));
}

/// `SetSound(sound)`: the old sound released, the new one kept (referenced).
pub fn set_sound<H: CuHost + ?Sized>(h: &mut H, unit: u64, sound: u64) {
    release_sound(h, unit);
    h.write_record(unit, Change::Field(Field::Sound(crate::ids::SoundInstanceHandle::from_u64(sound))));
    if sound != 0 {
        h.reference_sound(unit);
    }
}

/// `ReleaseHealEffect()`: the heal effect destroyed and its handle cleared.
pub fn release_heal_effect<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    super::cu_world::AttachedEffect::Heal.release(h, unit);
}

/// `HoldUnit(other)`: the other unit referenced, held by this one and kept in the growth order.
pub fn hold_unit<H: CuHost + ?Sized>(h: &mut H, unit: u64, other: u64) {
    #[cfg(test)]
    {
        h.reference_other(unit, other);
        h.hold_peer(unit, other);
        h.write_record(unit, Change::Link(Link::HoldByGrowth, other));
    }
    #[cfg(not(test))]
    if let Some(transfer) = super::step::UnitStep::live(other, |step| HoldTransfer::begin(step, unit)) {
        h.dereference(other, transfer.previous);
        super::step::UnitStep::live(other, |step| transfer.finish(step));
    }
}

/// The previous holder may run a destructor before the new link is published.
/// Keep both generations across that callback, including a missing peer.
struct HoldTransfer {
    peer: Option<crate::ids::UnitId>,
    holder: Option<crate::ids::UnitId>,
    unit: u64,
    previous: u64,
}

impl HoldTransfer {
    fn begin(mut step: super::step::UnitStep<'_>, unit: u64) -> Option<Self> {
        let peer = step.retain();
        let holder = step.world.units().id_of_handle(unit);
        let previous = Query::Holder.get(step.world, step.handle) as u64;
        let transfer = Self { peer, holder, unit, previous };
        if previous != 0 && previous != unit {
            return Some(transfer);
        }
        transfer.finish(step);
        None
    }

    fn finish(self, step: super::step::UnitStep<'_>) {
        if self.peer != step.key || self.holder != step.world.units().id_of_handle(self.unit) {
            return;
        }
        if self.previous != self.unit {
            Change::Link(Link::Holder, self.unit).apply(step.world, step.handle);
            if let Some(id) = self.holder {
                step.world.units_mut().add_holder(id);
            }
        }
        Change::Link(Link::HoldByGrowth, step.handle).apply(step.world, self.unit);
    }
}

/// `ClearAllGoalQueues()`.
pub fn clear_all_goal_queues<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let mut i = 0;
    while i < h.goal_queue_count(unit) {
        h.clear_goal_queue(unit, i);
        i += 1;
    }
}

/// `PartFinished()`: the finished part's sight, and the minimap for another player's.
pub fn part_finished<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    h.sight_on_here(unit);
    if h.not_current_player(unit) {
        h.show_on_minimap(unit);
    }
}

/// `IgnoreTarget(target)`: the combat world's ignore, then its CBXR record.
pub fn ignore_target<H: CuHost + ?Sized>(h: &mut H, unit: u64, target: u64) {
    h.ignore_target(unit, target);
    h.capture_ignore(unit, target);
}

/// `IsTargetIgnored(target, check location)`: the combat world's answer, recorded.
pub fn is_target_ignored<H: CuHost + ?Sized>(h: &mut H, unit: u64, target: u64, check_location: bool) -> bool {
    let result = h.target_ignored(unit, target, check_location);
    h.capture_ignored(unit, target, result, check_location);
    result
}

/// `CanReachUnit(target)` (`bordering` false) or `IsOnTileBorderingTarget(target)`: the combat world's answer,
/// recorded.
pub fn reach<H: CuHost + ?Sized>(h: &mut H, unit: u64, target: u64, bordering: bool) -> bool {
    if bordering {
        let result = h.world_bordering(unit, target);
        h.capture_bordering(unit, target, result);
        result
    } else {
        let result = h.world_can_reach(unit, target);
        h.capture_can_reach(unit, target, result);
        result
    }
}

/// `IDS_YOU_HAVE_RECEIVED`, `IDS_IN_INSURANCE`, `IDS_RESOURCE_NAME_BASE` (ee/EEStringIDs.h)
const IDS_YOU_HAVE_RECEIVED: i64 = 5860;
const IDS_IN_INSURANCE: i64 = 5861;
const IDS_RESOURCE_NAME_BASE: i64 = 30114;

/// PayInsurance's notice "You have received <amount> <resource> in insurance" (NUL-terminated), as the original built
/// it: `gResource->GetString` of each part (a missing string leaves the part as it was), the amount's `"%ld"`.
pub fn insurance_text(resource: i64, shown: i64) -> Vec<u8> {
    let get = |id: i64| {
        ee_base::util::strings::resource_string_for_get(id as u16).map(|mut text| {
            text.pop();
            text
        })
    };
    let mut text = get(IDS_YOU_HAVE_RECEIVED).unwrap_or_default();
    text.extend_from_slice(format!("{} ", shown as i32).as_bytes());
    let mut part = get(resource.wrapping_add(IDS_RESOURCE_NAME_BASE)).unwrap_or_default();
    text.extend_from_slice(&part);
    if let Some(in_insurance) = get(IDS_IN_INSURANCE) {
        part = in_insurance;
    }
    text.extend_from_slice(&part);
    text.push(0);
    text
}

/// Post [`insurance_text`] to the chat log before playing the insurance cue.
pub fn insurance_chat<H: CuHost + ?Sized>(h: &mut H, unit: u64, player: u64, resource: i64, shown: i64) {
    let text = insurance_text(resource, shown);
    h.insurance_notice(unit, player, text.strip_suffix(&[0]).unwrap_or(&text));
}

/// `SetAnimationFrame(frame)`: the model of the unit's animation at `frame`.
pub fn set_animation_frame<H: CuHost + ?Sized>(h: &mut H, unit: u64, frame: i64) {
    h.set_animation_model(unit, frame as u32);
}

/// Snapshot slot order once. A destructor may retire other units and even
/// allow reuse of their slots, so only keep their generational keys.
#[derive(Default)]
struct ReleaseOrder {
    remaining: Option<Vec<crate::ids::UnitId>>,
}

enum Release {
    Complex(crate::ids::UnitId, u64),
    Base(BaseDestruction),
}

impl ReleaseOrder {
    fn next(&mut self, units: &mut crate::world::unit::Units) -> Option<Release> {
        let ids = self.remaining.get_or_insert_with(|| units.iter().map(|(id, _)| id).collect());
        while let Some(id) = ids.pop() {
            if let Some(unit) = units.get(id) {
                if unit.is_complex_alloc() {
                    return Some(Release::Complex(id, unit.as_handle()));
                }
                return BaseDestruction::begin(units, id).map(Release::Base);
            }
        }
        // Reset pool storage and the unit chain only once all entries are gone.
        if units.is_empty() {
            units.drain_all();
        }
        None
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::cu_body::game::Game;

    pub fn release_pool() {
        let mut order = ReleaseOrder::default();
        let mut lifecycle = UnitLifecycle;
        while let Some(release) = lifecycle.records(|world| order.next(world.units_mut())) {
            match release {
                Release::Complex(id, unit) => destroy_complex(&mut Game::default(), &mut lifecycle, id, unit),
                Release::Base(base) => base.retire(&mut lifecycle),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::units::cu_records::{Link, Query, Trace};

    use super::*;

    #[test]
    fn model_replacement_updates_frames_only_for_the_prepared_owner() {
        use crate::units::step::UnitStep;
        let mut world = crate::World::new();
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.complex.mAnimationTime = 42;
        let (id, handle) = world.units_mut().insert(unit, true);
        let (other, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        let publish = |world: &mut crate::World, owner, change: ModelChange| {
            change.install(UnitStep::new(world, handle, false), owner, ModelPlacement::cleared());
        };
        publish(&mut world, id, ModelChange::Frame(9));
        publish(&mut world, id, ModelChange::Placement);
        publish(&mut world, id, ModelChange::Scaled);
        assert_eq!(world.units().get(id).unwrap().physical_model.scale, 0.);
        publish(&mut world, other, ModelChange::Animation { frame: 2, paused: true });
        let u = world.units().get(id).unwrap();
        assert_eq!((u.physical_model.frame, u.complex.mAnimationTime), (9, 42));
        publish(&mut world, id, ModelChange::Animation { frame: 2, paused: true });
        let u = world.units().get(id).unwrap();
        assert_eq!((u.physical_model.frame, u.complex.mAnimationTime), (2, 0));
        assert!(u.complex.mIsAnimationPaused);
    }

    #[derive(Default)]
    struct Rec {
        live: Option<u64>,
        log: Vec<(Trace, u64, i64, i64)>,
        answers: Vec<(Trace, i64)>,
        queues: i64,
    }

    impl CuHost for Rec {
        fn record(&mut self, op: Trace, unit: u64, a: u64, b: i64, c: i64, _f: &mut [f32; 4]) -> i64 {
            assert_eq!(unit, self.live.unwrap_or(1));
            if self.live.is_some() {
                rec::with_unit(unit, |u| {
                    let cleared = op == Trace::ClearModel;
                    assert_eq!(u.waypoints.is_none(), cleared);
                    assert_eq!(u.contacts(), &[2]);
                    assert_eq!(u.goal_queues().len(), 1);
                })
                .unwrap();
            }
            self.log.push((op, a, b, c));
            if op == Trace::GoalQueueCount {
                return self.queues;
            }
            self.answers.iter().find(|e| e.0 == op).map_or(0, |e| e.1)
        }
    }

    fn ops(r: &Rec) -> Vec<Trace> {
        r.log.iter().map(|e| e.0).collect()
    }

    #[test]
    fn pool_release_skips_reused_slots_and_preserves_reverse_order() {
        use crate::world::unit::{Unit, Units};
        let mut units = Units::new();
        let (first, a) = units.insert(Box::new(Unit::new(false)), false);
        let (middle, _) = units.insert(Box::new(Unit::new(false)), false);
        let (last, b) = units.insert(Box::new(Unit::new(true)), false);
        let mut order = ReleaseOrder::default();
        assert!(matches!(order.next(&mut units), Some(Release::Complex(id,unit)) if id==last && unit==b));
        units.remove(middle).unwrap();
        let (replacement, _) = units.insert(Box::new(Unit::new(false)), false);
        units.remove(last).unwrap();
        assert!(matches!(order.next(&mut units), Some(Release::Base(base)) if base.target() == (first, a)));
        assert_eq!(units.get_by_handle(a).unwrap().rts.mObjectKind.mValue, crate::units::kinds::EE_OBJECT_UNIT);
        units.remove(first).unwrap();
        assert!(order.next(&mut units).is_none());
        assert!(units.contains(replacement));
    }

    #[test]
    fn clear_and_last_dereference_in_order() {
        let mut r = Rec::default();
        clear(&mut r, 1);
        assert_eq!(ops(&r), [Trace::ResetComplex, Trace::ResetUnit, Trace::ResetRts, Trace::SetInvalidate]);
        let unit = crate::units::eu_more::allocate_unit(true);
        let id = rec::with_units_mut(|units| {
            let id = units.id_of_handle(unit).unwrap();
            let u = units.get_mut(id).unwrap();
            u.add_contact_head(2);
            u.push_owned_goal_queue(Box::default());
            id
        });
        let mut r = Rec { live: Some(unit), ..Rec::default() };
        let pending = super::super::step::UnitStep::live(unit, super::super::cu_life::PendingModelRelease::free_parts);
        last_dereference(&mut r, unit, pending);
        assert_eq!(ops(&r), [Trace::FreeNode, Trace::ClearReferences, Trace::ClearModel]);
        assert!(rec::with_unit(unit, |_| ()).is_none());
        assert!(rec::with_world_unit(rec::UnitKey::Id(id), |_, _, _| ()).is_none());
    }

    #[test]
    fn only_units_without_goal_callbacks_enter_the_base_destructor_during_detach() {
        use crate::units::kinds::{EE_OBJECT_COMPLEX_UNIT, EE_OBJECT_UNIT};
        for queued in [false, true] {
            let mut world = crate::World::new();
            let mut u = Box::new(crate::world::Unit::new(true));
            u.rts.mObjectKind.mValue = EE_OBJECT_COMPLEX_UNIT;
            if queued {
                u.push_owned_goal_queue(Box::default());
            }
            let (id, _) = world.units_mut().insert(u, false);
            let step = detach(&mut world, id, &mut std::iter::empty(), Some(ModelPlacement::cleared())).unwrap();
            let kind = world.units().get(id).unwrap().rts.mObjectKind.mValue;
            if queued {
                assert!(matches!(step,Detached::Queues(q) if q.len()==1));
                assert_eq!(kind, EE_OBJECT_COMPLEX_UNIT);
            } else {
                assert!(matches!(step, Detached::Base(_)));
                assert_eq!(kind, EE_OBJECT_UNIT);
            }
        }
    }

    #[test]
    fn effects_are_detached_in_order_and_only_from_the_original_generation() {
        use crate::ids::AreaEffectHandle;
        let mut world = crate::World::new();

        let (id, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let a = AreaEffectHandle::from_raw(1).unwrap();
        let b = AreaEffectHandle::from_raw(2).unwrap();
        let cx = &mut world.units_mut().get_mut(id).unwrap().complex;
        cx.mAffectingAreaEffects.items = vec![a, b, a];
        cx.mAreaEffects.items = vec![b];
        cx.mBuildQueue.push(Default::default());
        let mut effects = [UnitEffectList::Affecting, UnitEffectList::Generated].into_iter();
        assert!(
            matches!(detach(&mut world,id,&mut effects,None),Some(Detached::Effects(items)) if items.items==[a,b,a])
        );
        // A release callback may still observe or change generated effects.
        let cx = &mut world.units_mut().get_mut(id).unwrap().complex;
        assert_eq!(cx.mBuildQueue.len(), 1);
        cx.mAreaEffects.items.push(a);
        assert!(matches!(detach(&mut world,id,&mut effects,None),Some(Detached::Effects(items)) if items.items==[b,a]));
        assert_eq!(world.units().get(id).unwrap().complex.mBuildQueue.len(), 1);
        let old = ModelHandle::from_raw(1 << 32 | 4);
        let u = world.units_mut().get_mut(id).unwrap();
        u.physical_model.model = old;
        u.add_contact_head(7);
        u.push_owned_goal_queue(Box::default());
        assert!(matches!(detach(&mut world, id, &mut effects, None), Some(Detached::Model(m,_)) if m == old));
        assert_eq!(world.units().get(id).unwrap().contacts(), &[7]);
        let cleared = || Some(ModelPlacement::cleared());
        assert!(matches!(detach(&mut world, id, &mut effects, cleared()),Some(Detached::Queues(q)) if q.len()==1));
        let u = world.units().get(id).unwrap();
        assert!(u.contacts().is_empty());
        assert!(u.goal_queues().is_empty());
        assert!(u.physical_model.model.is_none());
        assert!(world.units().get(id).unwrap().complex.mBuildQueue.is_empty());
        world.units_mut().remove(id).unwrap();
        let (next, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        world.units_mut().get_mut(next).unwrap().complex.mBuildQueue.push(Default::default());
        world.units_mut().get_mut(next).unwrap().physical_model.model = old;
        assert!(detach(&mut world, id, &mut effects, None).is_none());
        assert!(detach(&mut world, id, &mut effects, cleared()).is_none());
        assert_eq!(world.units().get(next).unwrap().physical_model.model, old);
        assert_eq!(world.units().get(next).unwrap().complex.mBuildQueue.len(), 1);
    }

    #[test]
    fn sounds_are_released_before_the_new_one_is_kept() {
        let mut r = Rec { answers: vec![(Trace::Read(Query::HasSound), 1)], ..Default::default() };
        set_sound(&mut r, 1, 0x50);
        assert_eq!(
            r.log,
            [
                (Trace::Read(Query::HasSound), 0, 0, 0),
                (Trace::DereferenceSound, 0, 0, 0),
                (Trace::SetSound, 0, 0, 0),
                (Trace::SetSound, 0x50, 0, 0),
                (Trace::ReferenceSound, 0, 0, 0)
            ]
        );
        let mut r = Rec::default();
        set_sound(&mut r, 1, 0);
        assert_eq!(ops(&r), [Trace::Read(Query::HasSound), Trace::SetSound, Trace::SetSound]);
    }

    #[test]
    fn the_heal_effect_is_destroyed_only_when_there_is_one() {
        let mut r = Rec::default();
        release_heal_effect(&mut r, 1);
        assert_eq!(ops(&r), [Trace::Read(Query::NoHealEffect), Trace::DestroyHealEffect, Trace::SetClearHeal]);
        let mut r = Rec { answers: vec![(Trace::Read(Query::NoHealEffect), 1)], ..Default::default() };
        release_heal_effect(&mut r, 1);
        assert_eq!(ops(&r), [Trace::Read(Query::NoHealEffect)]);
    }

    #[test]
    fn transferring_a_held_unit_keeps_the_old_link_visible_until_its_release() {
        use crate::units::step::UnitStep;
        use crate::world::Unit;
        let mut world = crate::World::new();
        let (child, young) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        let (old, first) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        let (parent, next) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        assert!(HoldTransfer::begin(UnitStep::new(&mut world, young, false), first).is_none());
        assert_eq!(world.units().holders(child), Some(2));
        assert_eq!(world.units().holders(old), Some(2));
        assert_eq!(world.units().get(old).unwrap().complex.mHeldUnits, [Some(child)]);
        let transfer = HoldTransfer::begin(UnitStep::new(&mut world, young, false), next).unwrap();
        assert_eq!(transfer.previous, first);
        assert_eq!(world.units().get(child).unwrap().complex.mHolder, Some(old));
        assert_eq!(world.units_mut().release_holder(old), Some(1));
        transfer.finish(UnitStep::new(&mut world, young, false));
        assert_eq!(world.units().get(child).unwrap().complex.mHolder, Some(parent));
        assert_eq!(world.units().get(parent).unwrap().complex.mHeldUnits, [Some(child)]);
        assert_eq!(world.units().holders(parent), Some(2));
        assert_eq!(world.units().holders(child), Some(3));
    }

    #[test]
    fn holding_queues_and_parts() {
        let mut r = Rec::default();
        hold_unit(&mut r, 1, 7);
        assert_eq!(ops(&r), [Trace::ReferenceOther, Trace::HoldPeer, Trace::Link(Link::HoldByGrowth)]);
        assert!(r.log[..3].iter().all(|e| e.1 == 7));
        let mut r = Rec { queues: 2, ..Default::default() };
        clear_all_goal_queues(&mut r, 1);
        let cleared: Vec<i64> = r.log.iter().filter(|e| e.0 == Trace::ClearGoalQueue).map(|e| e.2).collect();
        assert_eq!(cleared, [0, 1]);
        let mut r = Rec { answers: vec![(Trace::NotCurrentPlayer, 1)], ..Default::default() };
        part_finished(&mut r, 1);
        assert_eq!(ops(&r), [Trace::SightOnHere, Trace::NotCurrentPlayer, Trace::ShowOnMinimap]);
    }

    #[test]
    fn the_combat_world_wrappers_record_each_answer_after_it() {
        let mut r = Rec { answers: vec![(Trace::TargetIgnored, 1)], ..Default::default() };
        assert!(is_target_ignored(&mut r, 1, 9, true));
        assert_eq!(r.log, [(Trace::TargetIgnored, 9, 1, 0), (Trace::CaptureIgnored, 9, 1, 1)]);
        let mut r = Rec::default();
        assert!(!reach(&mut r, 1, 9, false));
        assert_eq!(r.log, [(Trace::WorldCanReach, 9, 0, 0), (Trace::SCaptureCanReach, 9, 0, 0)]);
        let mut r = Rec { answers: vec![(Trace::WorldBordering, 1)], ..Default::default() };
        assert!(reach(&mut r, 1, 9, true));
        assert_eq!(r.log[1], (Trace::SCaptureBordering, 9, 1, 0));
        let mut r = Rec::default();
        ignore_target(&mut r, 1, 9);
        assert_eq!(ops(&r), [Trace::IgnoreTarget, Trace::CaptureIgnore]);
    }

    #[test]
    fn the_animation_frame() {
        let mut r = Rec::default();
        set_animation_frame(&mut r, 1, 7);
        assert_eq!(r.log, [(Trace::SetAnimationModel, 0, 0, 0), (Trace::SetModelFrame, 0, 7, 0)]);
    }

    #[test]
    fn the_insurance_line_is_built_in_the_originals_order() {
        let mut r = Rec::default();
        insurance_chat(&mut r, 1, 0x60, 3, 100);
        assert_eq!(ops(&r), [Trace::SInsuranceChatLine, Trace::InsuranceSound]);
        assert_eq!(r.log[0].1, 0x60);
        let text = insurance_text(3, 100);
        assert_eq!(text.last(), Some(&0));
        let amount = text.windows(4).position(|w| w == b"100 ");
        assert!(amount.is_some(), "{:?}", String::from_utf8_lossy(&text));
    }
}
