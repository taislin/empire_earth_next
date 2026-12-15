//! World-backed class operations and atomic edits to unit fields.

use crate::units::actions::*;

use crate::world::view::{UnitView, WorldView};

/// `kUnitAINoHeading`: no initial contact heading
const NO_HEADING: f32 = -10000.0;

fn halt_unit(unit: &mut crate::world::unit::Unit, bc: f32, action: Option<u32>) {
    let cx = &mut unit.complex;
    if let Some(a) = action {
        cx.mCurrentPhysicsAction = a;
    }
    // (the setter's "when it differs" test keeps a -0.0)
    if cx.mVelocity != 0.0 {
        cx.mVelocity = 0.0;
    }
    cx.mF21C = if 0.0 > bc { 0.0 } else { bc };
    cx.mAngularVelocity = ee_base::math::types::GeOrientation { yaw: 0.0, pitch: 0.0, roll: 0.0 };
}

impl crate::units::step::UnitStep<'_> {
    /// Resolve the unit's stats and stop the same generation before releasing
    /// the arena. Goal halts also set the current physics action.
    pub(super) fn halt_goal(self, action: u32) {
        let id = self.key.expect("a unit handle");
        let view = UnitView::from_world_id(self.world, id).expect("a unit handle");
        let bc = view.stats().map_or(0.0, |s| s.upgrade().fields.mBC);
        let unit = self.world.units_mut().get_mut(id).expect("validated unit");
        halt_unit(unit, bc, Some(action));
    }
}

/// The values needed for a store are resolved before writing the capture note.
/// No game callbacks run while the destination or related parts are borrowed.
#[derive(Clone, Copy)]
pub(super) enum UnitStore {
    Halt(f32),
    Gate(f32),
    PartsRotting(i32),
    HealDelay(f32),
    Ammunition(u32),
    LastHitPoints,
    ConversionStart(u32),
    FlightTime(i32),
    PhysicsOrder(u32),
    GrazeTime(u32),
    WorkTimer(i32),
    PhysicsAction(u32),
    SearchTimer(i32),
    NextTrigger(u32),
    Pause,
    ClearHeading,
    Rotting(i32),
    ClearArrived,
    ResourceAmount(i32),
    ProductionTime(i32),
    ClearShiftQueued,
    ExitingUnit(i32),
    ClearF220,
    Commandable(bool),
}

impl UnitStore {
    pub(super) fn commit_update(
        self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        unit: u64,
        trace: i32,
        value: i64,
    ) {
        owner.update(|world| {
            let note = world.shared.recording.active().then_some((trace, value, 0));
            PendingStore::Ready(self).commit_in(world, unit, 0, note);
        });
    }

    pub(super) fn apply_in(self, world: &mut crate::World, unit: u64) -> bool {
        let Some(id) = world.units().id_of_handle(unit) else { return false };
        let Some(entry) = world.units_mut().get_mut(id) else { return false };
        if entry.rts.mObjectKind.mValue != crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
            return false;
        }
        let c = &mut entry.complex;
        match self {
            Self::Halt(bc) => halt_unit(entry, bc, None),
            Self::Gate(fraction) => {
                use super::update::GatePart;
                let units = world.units_mut();
                let mut tail = id;
                while let Some(next) = units.get(tail).and_then(|u| u.complex.mNextPart) {
                    if units.get(next).is_none() {
                        break;
                    }
                    tail = next;
                }
                let carrier = units.get(tail).and_then(|u| u.complex.mPreviousPart);
                super::update::open_gate(fraction, |part, value| {
                    let target = match part {
                        GatePart::Gate => Some(id),
                        GatePart::Carrier => carrier,
                        GatePart::Linked => Some(tail),
                    };
                    if let Some(unit) = target.and_then(|id| units.get_mut(id)) {
                        if unit.complex.mOpenFraction != value {
                            unit.complex.mOpenFraction = value;
                        }
                    }
                });
            }
            Self::PartsRotting(time) => {
                let mut next = c.mNextPart;
                while let Some(part) = next.and_then(|id| world.units_mut().get_mut(id)) {
                    part.complex.mRottingAwayTime = time;
                    next = part.complex.mNextPart;
                }
            }
            Self::HealDelay(delay) => {
                if c.mHealSearchTimer != delay {
                    c.mHealSearchTimer = delay;
                }
            }
            Self::Ammunition(v) => c.mAmmunition = v,
            Self::LastHitPoints => c.mLastHitPoints = entry.unit.mHitPoints,
            Self::ConversionStart(v) => c.mConversionStartTime = v,
            Self::FlightTime(v) => c.mFlightTime = v,
            Self::PhysicsOrder(v) => c.mCurrentPhysicsOrder = v,
            Self::GrazeTime(v) => c.mGrazeTime = v,
            Self::WorkTimer(v) => c.mWorkTimer = v,
            Self::PhysicsAction(v) => c.mCurrentPhysicsAction = v,
            Self::SearchTimer(v) => c.mTargetSearchTimer = v,
            Self::NextTrigger(v) => c.mNextTriggerTime = v,
            Self::Pause => c.mIsAnimationPaused = true,
            Self::ClearHeading => c.mInitialContactHeading = NO_HEADING,
            Self::Rotting(v) => c.mRottingAwayTime = v,
            Self::ClearArrived => c.mHasArrived = false,
            Self::ResourceAmount(v) => entry.unit.mResourceAmount = v,
            Self::ProductionTime(v) => c.mProductionTime = v,
            Self::ClearShiftQueued => c.mHasShiftQueuedBuild = false,
            Self::ExitingUnit(v) => c.mExitingUnitID = v,
            Self::ClearF220 => {
                if c.mF220 != 0.0 {
                    c.mF220 = 0.0;
                }
            }
            Self::Commandable(v) => c.mIsCommandable = v,
        }
        true
    }
}

/// Operations that read the dispatching class or live stats resolve their
/// arguments under the same borrow as the store.
pub(super) enum PendingStore {
    Ready(UnitStore),
    HealDelay,
    Ammunition,
    FlightTime,
    ConversionStart,
    Halt,
}

impl PendingStore {
    pub(super) fn commit(
        self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        unit: u64,
        class_handle: u64,
        note: (i32, i64, i64),
    ) {
        owner.update(|world| {
            let note = world.shared.recording.active().then_some(note);
            self.commit_in(world, unit, class_handle, note);
        });
    }

    fn commit_in(self, world: &mut crate::World, unit: u64, class: u64, note: Option<(i32, i64, i64)>) {
        let edit = self.resolve(world, unit, class);
        // An attempted store was recorded even if an earlier callback removed
        // its unit or class. Avoid reacquiring World just for that fallback.
        if let Some((code, a, b)) = note {
            let mut notes = world.shared.recording.unit_notes();
            if code >= ActionNote::ReleaseHealEffect as i32 {
                notes.action(code, a, b);
            } else {
                notes.update(code, a, b);
            }
        }
        if let Some(edit) = edit {
            edit.apply_in(world, unit);
        }
    }

    fn resolve(self, world: &crate::World, unit: u64, class: u64) -> Option<UnitStore> {
        let host = || crate::world::ClassView::from_world_handle(world, class);
        let stats = || {
            let u = UnitView::from_world_handle(world, unit)?;
            if !u.is_complex() {
                return None;
            }
            u.stats()
        };
        Some(match self {
            Self::Ready(edit) => edit,
            Self::HealDelay => UnitStore::HealDelay(host()?.unit_class().fields.mHealDelay),
            Self::Ammunition => UnitStore::Ammunition(host()?.unit_class().fields.mAmmunition as u32),
            Self::FlightTime => UnitStore::FlightTime(stats()?.upgrade().fields.mFlightTime),
            Self::ConversionStart => {
                UnitStore::ConversionStart(WorldView::from_world(world).map_or(0, |v| v.game_time() as u32))
            }
            Self::Halt => UnitStore::Halt(stats().map_or(0.0, |s| s.upgrade().fields.mBC)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goal_halt_sets_action_and_preserves_negative_zero_without_stats() {
        let mut world = crate::World::new();
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.complex.mVelocity = -0.0;
        unit.complex.mAngularVelocity.yaw = 1.0;
        unit.complex.mF21C = 2.0;
        let (id, handle) = world.units_mut().insert(unit, true);
        crate::units::step::UnitStep::new(&mut world, handle, false).halt_goal(u32::MAX);
        let cx = &world.units().get(id).unwrap().complex;
        assert_eq!(cx.mCurrentPhysicsAction, u32::MAX);
        assert_eq!(cx.mVelocity.to_bits(), (-0.0_f32).to_bits());
        assert_eq!(cx.mAngularVelocity.yaw, 0.0);
        assert_eq!(cx.mF21C, 0.0);
    }

    #[test]
    fn plain_stores_preserve_action_and_update_digests() {
        use crate::world::unit::Unit;
        let mut world = crate::World::new();
        let mut target = Box::new(Unit::new(true));
        target.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        target.unit.mHitPoints = 37;
        target.complex.mF220 = -0.0;
        let (id, handle) = world.units_mut().insert(target, true);
        let (_, plain) = world.units_mut().insert(Box::new(Unit::new(false)), false);

        let mut expected = crate::units::notes::Notes::default();
        expected.action_begin(47);
        world.shared.recording.unit_notes().action_begin(47);
        for (edit, code, a, b) in [
            (UnitStore::LastHitPoints, 20, 0, 1),
            (UnitStore::WorkTimer(-3), ActionNote::SetWorkTimer as i32, -3, 0),
            (UnitStore::WorkTimer(77), 59, 77, 8),
            (UnitStore::ClearF220, ActionNote::ClearF220 as i32, 5, -1),
        ] {
            let note = Some((code, a, b));
            assert!(!edit.apply_in(&mut world, plain));
            PendingStore::Ready(edit).commit_in(&mut world, handle, 0, note);
        }
        expected.update(20, 0, 1);
        expected.action(ActionNote::SetWorkTimer as i32, -3, 0);
        expected.update(59, 77, 8);
        expected.action(ActionNote::ClearF220 as i32, 5, -1);
        let target = &world.units().get(id).unwrap().complex;
        assert_eq!(target.mLastHitPoints, 37);
        assert_eq!(target.mWorkTimer, 77);
        assert!(target.mF220.is_sign_negative());
        world.units_mut().remove(id);
        assert!(!UnitStore::LastHitPoints.apply_in(&mut world, handle));
        PendingStore::Ready(UnitStore::LastHitPoints).commit_in(&mut world, handle, 0, Some((20, 0, 1)));
        expected.update(20, 0, 1);
        PendingStore::HealDelay.commit_in(&mut world, handle, 0, Some((ActionNote::ResetHealSearch as i32, 0, 0)));
        expected.action(ActionNote::ResetHealSearch as i32, 0, 0);
        let mut actual = world.shared.recording.unit_notes();
        actual.action_end();
        actual.update_commit(47);
        expected.action_end();
        expected.update_commit(47);
        assert_eq!(actual.commit(11), expected.commit(11));
    }

    #[test]
    fn linked_stores_use_the_host_class_and_only_visit_following_parts() {
        let mut world = crate::World::new();
        let mut class = crate::world::UnitClass::new();
        class.fields.mAmmunition = -1;
        class.fields.mHealDelay = 0.0;
        let class = world.unit_classes_mut().insert(crate::ids::ClassId::new(7), class);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.complex.mHealSearchTimer = -0.0;
        unit.complex.mRottingAwayTime = 11;
        let (root, handle) = world.units_mut().insert(unit, true);
        let (first, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let (last, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        world.units_mut().get_mut(root).unwrap().complex.mNextPart = Some(first);
        world.units_mut().get_mut(first).unwrap().complex.mNextPart = Some(last);
        assert!(PendingStore::Ammunition.resolve(&world, handle, 0).is_none());
        assert!(PendingStore::FlightTime.resolve(&world, handle, class).is_none());
        let parts = UnitStore::PartsRotting(-42);
        for pending in [PendingStore::HealDelay, PendingStore::Ammunition, PendingStore::Ready(parts)] {
            let edit = pending.resolve(&world, handle, class).unwrap();
            assert!(edit.apply_in(&mut world, handle));
        }
        let cx = &world.units().get(root).unwrap().complex;
        assert_eq!(cx.mAmmunition, u32::MAX);
        assert!(cx.mHealSearchTimer.is_sign_negative());
        assert_eq!(cx.mRottingAwayTime, 11);
        for part in [first, last] {
            assert_eq!(world.units().get(part).unwrap().complex.mRottingAwayTime, -42);
        }
    }

    #[test]
    fn gate_updates_revalidate_generations_and_preserve_signed_zero() {
        let mut world = crate::World::new();
        let mut root = Box::new(crate::world::Unit::new(true));
        root.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        root.complex.mOpenFraction = -0.0;
        let (root, handle) = world.units_mut().insert(root, true);
        let mut part = || world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true).0;
        let (skipped, carrier, last, stale) = (part(), part(), part(), part());
        for (prev, next) in [(root, skipped), (skipped, carrier), (carrier, last), (last, stale)] {
            world.units_mut().get_mut(prev).unwrap().complex.mNextPart = Some(next);
            world.units_mut().get_mut(next).unwrap().complex.mPreviousPart = Some(prev);
        }
        world.units_mut().remove(stale);
        let replacement = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true).0;
        assert!(UnitStore::Gate(0.0).apply_in(&mut world, handle));
        assert!(world.units().get(root).unwrap().complex.mOpenFraction.is_sign_negative());
        assert!(UnitStore::Gate(0.5).apply_in(&mut world, handle));
        for id in [root, carrier, last] {
            assert_eq!(world.units().get(id).unwrap().complex.mOpenFraction, 0.5);
        }
        for id in [skipped, replacement] {
            assert_eq!(world.units().get(id).unwrap().complex.mOpenFraction, 0.0);
        }
    }

    #[test]
    fn update_store_rechecks_the_tick_owners_unit_after_callbacks() {
        struct Owner(std::sync::Mutex<crate::World>);
        impl crate::world::game_hooks::GameWorld for Owner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
                f(&self.0.try_lock().unwrap());
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
                f(&mut self.0.try_lock().unwrap());
            }
        }
        let mut world = crate::World::new();
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.unit.mHitPoints = 17;
        let (id, handle) = world.units_mut().insert(unit, true);
        let owner = Owner(std::sync::Mutex::new(world));
        UnitStore::LastHitPoints.commit_update(&owner, handle, 20, 0);
        {
            let mut w = owner.0.try_lock().unwrap();
            let unit = w.units_mut().get_mut(id).unwrap();
            assert_eq!(unit.complex.mLastHitPoints, 17);
            unit.unit.mHitPoints = 29;
        }
        UnitStore::LastHitPoints.commit_update(&owner, handle, 20, 0);
        PendingStore::Ready(UnitStore::PhysicsOrder(17)).commit(
            &owner,
            handle,
            0,
            (ActionNote::SetPhysicsOrder as i32, 17, 0),
        );
        assert_eq!(owner.0.try_lock().unwrap().units().get(id).unwrap().complex.mCurrentPhysicsOrder, 17);
        assert_eq!(owner.0.try_lock().unwrap().units().get(id).unwrap().complex.mLastHitPoints, 29);
    }

    #[test]
    fn graze_time_preserves_unsigned_time_and_ignores_missing_units() {
        let mut world = crate::World::new();
        assert!(!UnitStore::GrazeTime(100).apply_in(&mut world, 0));
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        let (id, handle) = world.units_mut().insert(unit, true);
        assert!(UnitStore::GrazeTime(u32::MAX).apply_in(&mut world, handle));
        assert_eq!(world.units().get(id).unwrap().complex.mGrazeTime, u32::MAX);
    }

    #[test]
    fn independent_owners_with_matching_ids_isolate_stores_notes_and_reentry() {
        use crate::ids::{ClassId, SavedUnitId};
        use crate::world::game_hooks::GameWorld;

        struct Owner(std::sync::Mutex<crate::World>);
        impl Owner {
            fn lock(&self) -> std::sync::MutexGuard<'_, crate::World> {
                match self.0.try_lock() {
                    Ok(guard) => guard,
                    Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                    Err(std::sync::TryLockError::WouldBlock) => panic!("reentrant borrow of World"),
                }
            }
        }
        impl GameWorld for Owner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
                f(&self.lock());
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
                f(&mut self.lock());
            }
        }

        let setup = |ammunition: i32, heal_delay: f32, hp: i32| {
            let mut world = crate::World::new();
            let class_slot = ClassId::new(7);
            let mut class = crate::world::UnitClass::new();
            class.fields.mAmmunition = ammunition;
            class.fields.mHealDelay = heal_delay;
            let class_handle = world.unit_classes_mut().insert(class_slot, class);

            let mut unit = Box::new(crate::world::Unit::new(true));
            unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            unit.rts.mUnitID = 77;
            unit.unit.mUnitClass = Some(class_slot);
            unit.unit.mHitPoints = hp;
            let (id, handle) = world.units_mut().insert(unit, true);
            world.units_mut().register_saved_id(SavedUnitId::new(77), id);
            world.unit_ids.register(77, handle as usize);
            world.shared.recording.attach(std::io::sink(), &[]).unwrap();
            let recording = world.shared.recording.clone();
            (Owner(std::sync::Mutex::new(world)), recording, id, handle, class_handle)
        };

        let (first, rec_a, id_a, handle_a, class_a) = setup(12, 3.5, 40);
        let (second, rec_b, id_b, handle_b, class_b) = setup(99, 8.25, 85);
        assert_eq!(id_a, id_b);
        let owner_a: &dyn GameWorld = &first;
        let owner_b: &dyn GameWorld = &second;

        rec_a.unit_notes().action_begin(77);
        rec_b.unit_notes().action_begin(77);

        // Interleave commits across both owners, including cross-world commits while borrowing `first`.
        owner_a.inspect(|w_a| {
            assert_eq!(w_a.units().get(id_a).unwrap().unit.mHitPoints, 40);
            PendingStore::Ammunition.commit(owner_b, handle_b, class_b, (ActionNote::SetAmmunition as i32, 0, 0));
            UnitStore::LastHitPoints.commit_update(owner_b, handle_b, 20, 0);
        });

        // Re-entering the same owner while borrowed is rejected and releases cleanly afterwards.
        let nested = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            owner_a.inspect(|_| {
                PendingStore::HealDelay.commit(owner_a, handle_a, class_a, (ActionNote::ResetHealSearch as i32, 0, 0));
            });
        }));
        assert!(nested.is_err());

        PendingStore::Ammunition.commit(owner_a, handle_a, class_a, (ActionNote::SetAmmunition as i32, 0, 0));
        PendingStore::HealDelay.commit(owner_a, handle_a, class_a, (ActionNote::ResetHealSearch as i32, 0, 0));
        PendingStore::Ready(UnitStore::WorkTimer(61)).commit(
            owner_a,
            handle_a,
            class_a,
            (ActionNote::SetWorkTimer as i32, 61, 0),
        );

        // Retire `first`'s unit in a callback; a follow-up store still records its note on `first` only
        // and leaves `second`'s live unit with the same generational UnitId untouched.
        owner_a.update(|w| {
            w.units_mut().remove(id_a);
        });
        PendingStore::Ready(UnitStore::WorkTimer(19)).commit(
            owner_a,
            handle_a,
            class_a,
            (ActionNote::SetWorkTimer as i32, 19, 0),
        );
        // Cross-applying `first`'s stale handle to `second` never matches `second`'s arena entry.
        PendingStore::Ready(UnitStore::PhysicsOrder(55)).commit(
            owner_b,
            handle_a,
            class_b,
            (ActionNote::SetPhysicsOrder as i32, 55, 0),
        );

        owner_a.inspect(|w_a| assert!(w_a.units().get(id_a).is_none()));
        owner_b.inspect(|w_b| {
            let cx = &w_b.units().get(id_b).unwrap().complex;
            assert_eq!(cx.mAmmunition, 99);
            assert_eq!(cx.mLastHitPoints, 85);
            assert_eq!(cx.mHealSearchTimer, 0.0);
            assert_eq!(cx.mWorkTimer, 0);
            assert_eq!(cx.mCurrentPhysicsOrder, 0);
        });

        let mut expected_a = crate::units::notes::Notes::default();
        expected_a.action_begin(77);
        expected_a.action(ActionNote::SetAmmunition as i32, 0, 0);
        expected_a.action(ActionNote::ResetHealSearch as i32, 0, 0);
        expected_a.action(ActionNote::SetWorkTimer as i32, 61, 0);
        expected_a.action(ActionNote::SetWorkTimer as i32, 19, 0);
        expected_a.action_end();
        expected_a.update_commit(77);

        let mut expected_b = crate::units::notes::Notes::default();
        expected_b.action_begin(77);
        expected_b.action(ActionNote::SetAmmunition as i32, 0, 0);
        expected_b.update(20, 0, 0);
        expected_b.action(ActionNote::SetPhysicsOrder as i32, 55, 0);
        expected_b.action_end();
        expected_b.update_commit(77);

        let digest_a = {
            let mut notes = rec_a.unit_notes();
            notes.action_end();
            notes.update_commit(77);
            notes.commit(5)
        };
        let digest_b = {
            let mut notes = rec_b.unit_notes();
            notes.action_end();
            notes.update_commit(77);
            notes.commit(5)
        };
        assert_eq!(digest_a, expected_a.commit(5));
        assert_eq!(digest_b, expected_b.commit(5));
        assert_ne!(digest_a, digest_b);
    }

    #[test]
    fn two_owners_commit_stats_and_ready_stores_without_cross_world_bleed() {
        use crate::ids::{ClassId, StatsHandle};
        use crate::world::game_hooks::GameWorld;

        struct StandaloneOwner(std::sync::Mutex<crate::World>);
        impl GameWorld for StandaloneOwner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
                f(&self.0.try_lock().expect("non-reentrant World read"));
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
                f(&mut self.0.try_lock().expect("non-reentrant World write"));
            }
        }

        let build = |(flight_time, halt_bc): (i32, f32), (ammo, velocity): (i32, f32)| {
            let mut world = crate::World::new();
            let class_slot = ClassId::new(3);
            let mut class = crate::world::UnitClass::new();
            class.fields.mAmmunition = ammo;
            let class_handle = world.unit_classes_mut().insert(class_slot, class);

            let mut stats = crate::world::UnitClassUpgrade::new(Some(class_slot));
            stats.fields.mFlightTime = flight_time;
            stats.fields.mBC = halt_bc;
            let stats_handle = StatsHandle::from_u64(world.register_upgrade(stats));

            let mut unit = Box::new(crate::world::Unit::new(true));
            unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            unit.rts.mUnitID = 101;
            unit.unit.mUnitClass = Some(class_slot);
            unit.unit.mStats = stats_handle;
            unit.complex.mVelocity = velocity;
            unit.complex.mAngularVelocity.yaw = 2.5;
            unit.complex.mIsCommandable = true;
            let (id, handle) = world.units_mut().insert(unit, true);
            world.shared.recording.attach(std::io::sink(), &[]).unwrap();
            let rec = world.shared.recording.clone();
            (StandaloneOwner(std::sync::Mutex::new(world)), rec, id, handle, class_handle)
        };

        let (first, rec_a, id_a, handle_a, class_a) = build((120, 4.5), (15, 7.0));
        let (second, rec_b, id_b, handle_b, class_b) = build((340, 9.25), (42, 13.0));
        assert_eq!(id_a, id_b);
        let owner_a: &dyn GameWorld = &first;
        let owner_b: &dyn GameWorld = &second;

        rec_a.unit_notes().action_begin(101);
        rec_b.unit_notes().action_begin(101);

        // Mutate only owner_a via PendingStore::commit without any global world hook installed.
        PendingStore::FlightTime.commit(owner_a, handle_a, class_a, (ActionNote::SetFlightTimeStats as i32, 0, 0));
        PendingStore::Halt.commit(owner_a, handle_a, class_a, (ActionNote::Stop as i32, 0, 0));
        PendingStore::ConversionStart.commit(
            owner_a,
            handle_a,
            class_a,
            (ActionNote::SetConversionStart as i32, 500, 0),
        );
        PendingStore::Ready(UnitStore::Commandable(false)).commit(
            owner_a,
            handle_a,
            class_a,
            (ActionNote::SetCommandable as i32, 0, 0),
        );

        owner_a.inspect(|w_a| {
            let cx = &w_a.units().get(id_a).unwrap().complex;
            assert_eq!(cx.mFlightTime, 120);
            assert_eq!(cx.mVelocity, 0.0);
            assert_eq!(cx.mAngularVelocity.yaw, 0.0);
            assert_eq!(cx.mF21C, 4.5);
            assert!(!cx.mIsCommandable);
        });
        owner_b.inspect(|w_b| {
            let cx = &w_b.units().get(id_b).unwrap().complex;
            assert_eq!(cx.mFlightTime, 0);
            assert_eq!(cx.mVelocity, 13.0);
            assert_eq!(cx.mAngularVelocity.yaw, 2.5);
            assert_eq!(cx.mF21C, 0.0);
            assert!(cx.mIsCommandable);
        });

        // Now commit distinct stores to owner_b and verify owner_a stays untouched.
        PendingStore::FlightTime.commit(owner_b, handle_b, class_b, (ActionNote::SetFlightTimeStats as i32, 0, 0));
        PendingStore::Ammunition.commit(owner_b, handle_b, class_b, (ActionNote::SetAmmunition as i32, 0, 0));

        owner_a.inspect(|w_a| {
            let cx = &w_a.units().get(id_a).unwrap().complex;
            assert_eq!(cx.mFlightTime, 120);
            assert_eq!(cx.mAmmunition, 0);
        });
        owner_b.inspect(|w_b| {
            let cx = &w_b.units().get(id_b).unwrap().complex;
            assert_eq!(cx.mFlightTime, 340);
            assert_eq!(cx.mAmmunition, 42);
            assert_eq!(cx.mVelocity, 13.0);
        });

        let mut expected_a = crate::units::notes::Notes::default();
        expected_a.action_begin(101);
        expected_a.action(ActionNote::SetFlightTimeStats as i32, 0, 0);
        expected_a.action(ActionNote::Stop as i32, 0, 0);
        expected_a.action(ActionNote::SetConversionStart as i32, 500, 0);
        expected_a.action(ActionNote::SetCommandable as i32, 0, 0);
        expected_a.action_end();
        expected_a.update_commit(101);

        let mut expected_b = crate::units::notes::Notes::default();
        expected_b.action_begin(101);
        expected_b.action(ActionNote::SetFlightTimeStats as i32, 0, 0);
        expected_b.action(ActionNote::SetAmmunition as i32, 0, 0);
        expected_b.action_end();
        expected_b.update_commit(101);

        let digest_a = {
            let mut notes = rec_a.unit_notes();
            notes.action_end();
            notes.update_commit(101);
            notes.commit(3)
        };
        let digest_b = {
            let mut notes = rec_b.unit_notes();
            notes.action_end();
            notes.update_commit(101);
            notes.commit(3)
        };
        assert_eq!(digest_a, expected_a.commit(3));
        assert_eq!(digest_b, expected_b.commit(3));
        assert_ne!(digest_a, digest_b);
    }
}
