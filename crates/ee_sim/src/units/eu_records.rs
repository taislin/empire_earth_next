//! Unit record changes shared by construction, movement, and combat.
use crate::units::rec;
pub(crate) const CU_VIEW_RESOURCE_NONE: u32 = 0;
// Only arena operations run under the exclusive borrow. Combat, capture and AI
// callbacks may re-enter the world and must run after releasing it.
#[derive(Clone, Copy)]
pub(crate) enum UnitEdit {
    Player(u64),
    Tile(u32, u32),
    HitPoints(i32),
    Height(f32),
    ResourceAmount(i32),
    TakeResource(i32),
    CopyResourceType(u64),
    CopyResourceAmount(u64),
    ClearResourceType,
    Class(u64),
    ComplexSelf,
    ClearComplex,
    ClearHidden,
    ClearStats,
    LastAttacker(u64),
    Invalidate,
    SurvivedHit(i32),
    FinishCollisionPass,
    QueueShiftBuild,
    Command(u64),
    NextTriggerTime(u32),
    ExitingUnit(i32),
    ClearCollisionCount,
    ClearCollisionState,
}

impl UnitEdit {
    pub(in crate::units) fn apply_in(self, w: &mut crate::World, unit: u64) {
        // Stage the new owner before assigning the slot, even during a reload.
        let owner = if let Self::Player(handle) = self {
            w.player_id_of_addr(handle as usize).or_else(|| {
                let id = w.player_by_handle(handle)?.player_id()?;
                w.stage_player(id, handle as usize);
                Some(id)
            })
        } else {
            None
        };
        let Some(id) = rec::unit_id_in(w, unit) else { return };
        // Resolve sources before borrowing the destination, including a self-copy.
        let source = match self {
            Self::CopyResourceType(a) | Self::CopyResourceAmount(a) => {
                rec::unit_in(w, a).map(|x| (x.unit.mResourceType, x.unit.mResourceAmount)).unwrap_or_default()
            }
            _ => (0, 0),
        };
        let attacker = if let Self::LastAttacker(a) = self { rec::unit_id_in(w, a) } else { None };
        let class = if let Self::Class(a) = self { w.unit_classes().id_of_handle(a) } else { None };
        let pos = if let Self::Tile(x, y) = self {
            w.map()
                .and_then(|m| m.tile(i64::from(x), i64::from(y)))
                .map(|_| crate::ids::TilePos::new(x as u16, y as u16))
        } else {
            None
        };
        let Some(u) = w.units_mut().get_mut(id) else { return };
        match self {
            Self::Player(_) => u.rts.mPlayer = owner,
            Self::Tile(..) => u.rts.mTile = pos,
            Self::HitPoints(n) => u.unit.mHitPoints = n,
            Self::SurvivedHit(points) => {
                u.unit.mHitPoints = points;
                let Some(id) = u.unit.mComplexUnit else { return };
                let Some(class) = w.units().get(id).and_then(|cx| cx.unit.mUnitClass) else { return };
                let airborne = w.class(class).is_some_and(|c| matches!(c.fields.mCategory, 3 | 0x22));
                let cx = &mut w.units_mut().get_mut(id).expect("resolved complex unit").complex;
                cx.mTargetSearchTimer = 0;
                if airborne && cx.mAmmunition > 0 && points == 1 {
                    cx.mFlightTime = 0;
                }
            }
            Self::ResourceAmount(n) => u.unit.mResourceAmount = n,
            Self::TakeResource(n) => u.unit.mResourceAmount = u.unit.mResourceAmount.wrapping_sub(n),
            Self::CopyResourceType(_) => u.unit.mResourceType = source.0,
            Self::CopyResourceAmount(_) => u.unit.mResourceAmount = source.1,
            Self::ClearResourceType => u.unit.mResourceType = CU_VIEW_RESOURCE_NONE,
            Self::Class(_) => u.unit.mUnitClass = class,
            Self::ComplexSelf => u.unit.mComplexUnit = Some(id),
            Self::ClearComplex => u.unit.mComplexUnit = None,
            Self::ClearHidden => u.hidden_flags.store(0, std::sync::atomic::Ordering::Relaxed),
            Self::ClearStats => u.unit.mStats = None,
            Self::LastAttacker(_) => u.complex.mLastAttacker = attacker,
            Self::Invalidate => u.rts.mIsValid = false,
            Self::Command(handle) => u.complex.mCommand = crate::ids::ActionHandle::from_u64(handle),
            Self::ExitingUnit(id) => u.complex.mExitingUnitID = id,
            Self::Height(height) => {
                if u.complex.mHeight != height {
                    u.complex.mHeight = height;
                }
            }
            Self::ClearCollisionState => u.complex.mCollisionState = 0,
            Self::ClearCollisionCount => u.complex.mCollisionResolutionCount = 0.0,
            Self::NextTriggerTime(time) => u.complex.mNextTriggerTime = time,
            Self::QueueShiftBuild | Self::FinishCollisionPass => {
                let Some(id) = u.unit.mComplexUnit else { return };
                let Some(cx) = w.units_mut().get_mut(id) else { return };
                match self {
                    Self::QueueShiftBuild => cx.complex.mHasShiftQueuedBuild = true,
                    Self::FinishCollisionPass => {
                        cx.complex.mF24C = cx.complex.mCollisionResolutionCount;
                        cx.complex.mCollisionResolutionCount = 0.0;
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
}

#[cfg(test)]
mod eu_world_tests {
    use super::*;
    use UnitEdit::*;

    #[test]
    fn set_player_stages_the_saved_owner_and_clears_missing_links() {
        let mut w = crate::World::new();
        let (_, unit) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        let mut owner = Box::new(crate::world::Player::new());
        owner.rts.mPlayerID = 3;
        let handle = w.register_unplaced_player(owner);
        let slot = crate::ids::PlayerId::new(3).unwrap();
        Player(handle).apply_in(&mut w, unit);
        assert_eq!(rec::unit_in(&w, unit).unwrap().rts.mPlayer, Some(slot));
        assert_eq!(w.player_handle(slot), handle);
        w.install_player_from_handle(slot, handle);
        Player(0).apply_in(&mut w, unit);
        assert_eq!(rec::unit_in(&w, unit).unwrap().rts.mPlayer, None);
        Player(handle).apply_in(&mut w, unit);
        assert_eq!(rec::unit_in(&w, unit).unwrap().rts.mPlayer, Some(slot));
        Player(u64::MAX).apply_in(&mut w, unit);
        assert_eq!(rec::unit_in(&w, unit).unwrap().rts.mPlayer, None);
    }

    #[test]
    fn complex_updates_follow_the_link_and_stop_after_clear() {
        let mut w = crate::World::new();
        let (id, unit) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        ComplexSelf.apply_in(&mut w, unit);
        assert_eq!(w.units().get(id).unwrap().unit.mComplexUnit, Some(id));
        let cx = &mut w.units_mut().get_mut(id).unwrap().complex;
        cx.mTargetSearchTimer = 23;
        cx.mCollisionResolutionCount = 3.0;
        FinishCollisionPass.apply_in(&mut w, unit);
        let cx = &w.units().get(id).unwrap().complex;
        assert_eq!((cx.mF24C, cx.mCollisionResolutionCount), (3.0, 0.0));
        assert_eq!(cx.mTargetSearchTimer, 23);
        ClearComplex.apply_in(&mut w, unit);
        SurvivedHit(1).apply_in(&mut w, unit);
        assert_eq!(w.units().get(id).unwrap().unit.mComplexUnit, None);
        assert_eq!(w.units().get(id).unwrap().complex.mTargetSearchTimer, 23);
    }

    #[test]
    fn only_shift_build_follows_the_complex_link_for_command_edits() {
        let mut w = crate::World::new();
        let (linked, _) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let mut source = Box::new(crate::world::Unit::new(false));
        source.complex.mCollisionResolutionCount = 2.5;
        source.complex.mCollisionState = 1;
        let (id, unit) = w.units_mut().insert(source, false);
        w.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(linked);

        QueueShiftBuild.apply_in(&mut w, unit);
        Command(42).apply_in(&mut w, unit);
        NextTriggerTime(123).apply_in(&mut w, unit);
        ExitingUnit(-1).apply_in(&mut w, unit);
        ClearCollisionCount.apply_in(&mut w, unit);
        ClearCollisionState.apply_in(&mut w, unit);
        Height(-3.25).apply_in(&mut w, unit);
        let source = &w.units().get(id).unwrap().complex;
        assert!(!source.mHasShiftQueuedBuild);
        assert_eq!(crate::ids::ActionHandle::opt_raw(source.mCommand), 42);
        assert_eq!(source.mNextTriggerTime, 123);
        assert_eq!(source.mCollisionResolutionCount, 0.0);
        assert_eq!(source.mCollisionState, 0);
        assert_eq!(source.mHeight, -3.25);
        assert_eq!(source.mExitingUnitID, -1);
        assert!(w.units().get(linked).unwrap().complex.mHasShiftQueuedBuild);
        Command(0).apply_in(&mut w, unit);
        assert!(w.units().get(id).unwrap().complex.mCommand.is_none());
    }

    #[test]
    fn resource_copy_supports_self_missing_and_foreign_handles() {
        let mut w = crate::World::new();
        let (_, src) = w.units_mut().insert(Box::new(crate::world::Unit::new(false)), false);
        let (_, dst) = w.units_mut().insert(Box::new(crate::world::Unit::new(false)), false);
        ResourceAmount(i32::MIN).apply_in(&mut w, src);
        TakeResource(1).apply_in(&mut w, src);
        CopyResourceAmount(src).apply_in(&mut w, dst);
        CopyResourceAmount(dst).apply_in(&mut w, dst);
        assert_eq!(rec::unit_in(&w, dst).unwrap().unit.mResourceAmount, i32::MAX);
        let mut other = crate::World::new();
        ResourceAmount(7).apply_in(&mut other, dst);
        assert_eq!(rec::unit_in(&w, dst).unwrap().unit.mResourceAmount, i32::MAX);
        CopyResourceAmount(0).apply_in(&mut w, dst);
        assert_eq!(rec::unit_in(&w, dst).unwrap().unit.mResourceAmount, 0);
    }

    #[test]
    fn unit_edit_and_class_ref_stay_isolated_across_two_worlds_with_identical_ids() {
        use crate::ids::{ClassId, PlayerId, SavedUnitId};
        use crate::units::rec::ClassRef;
        use crate::units::uc_create::ClassProfile;
        use crate::units::uu_body::ClassSummary;
        use crate::world::UnitClass;

        let mut world_a = crate::World::new();
        let mut world_b = crate::World::new();

        let slot = ClassId::new(1);
        let proj_slot = ClassId::new(2);
        let mut cls_a = UnitClass::new();
        cls_a.fields.mCategory = 3; // airborne in SurvivedHit
        cls_a.fields.mUnitType = 101;
        cls_a.fields.mTechnology = 11;
        cls_a.links.mProjectileClass = Some(proj_slot);
        let cls_handle_a = world_a.unit_classes_mut().insert(slot, cls_a);
        let proj_a = world_a.unit_classes_mut().insert(proj_slot, UnitClass::new());

        let mut cls_b = UnitClass::new();
        cls_b.fields.mCategory = 6; // land citizen (non-airborne)
        cls_b.fields.mUnitType = 202;
        cls_b.fields.mTechnology = 22;
        cls_b.links.mProjectileClass = Some(proj_slot);
        let cls_handle_b = world_b.unit_classes_mut().insert(slot, cls_b);
        let proj_b = world_b.unit_classes_mut().insert(proj_slot, UnitClass::new());

        let pid = PlayerId::new(1).unwrap();
        let mut player_a = Box::new(crate::world::Player::new());
        player_a.rts.mPlayerID = 1;
        let player_handle_a = player_a.as_handle();
        world_a.set_player(pid, player_a);

        let mut player_b = Box::new(crate::world::Player::new());
        player_b.rts.mPlayerID = 1;
        let player_handle_b = player_b.as_handle();
        world_b.set_player(pid, player_b);

        let (id_a, unit_a) = world_a.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let (id_b, unit_b) = world_b.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        assert_eq!(id_a, id_b);
        world_a.units_mut().register_saved_id(SavedUnitId::new(7), id_a);
        world_b.units_mut().register_saved_id(SavedUnitId::new(7), id_b);

        // ClassRef::resolve, ClassProfile::in_world, and ClassSummary::in_world isolate slots and handles per world.
        assert_eq!(ClassRef::Slot(slot).resolve(&world_a).unwrap().fields.mUnitType, 101);
        assert_eq!(ClassRef::Slot(slot).resolve(&world_b).unwrap().fields.mUnitType, 202);
        assert!(ClassRef::Handle(cls_handle_a).resolve(&world_b).is_none());
        assert!(ClassRef::Handle(cls_handle_b).resolve(&world_a).is_none());
        assert_eq!(ClassProfile::in_world(&world_a, slot).unwrap().projectile, proj_a);
        assert_eq!(ClassProfile::in_world(&world_b, slot).unwrap().projectile, proj_b);
        assert_eq!(ClassSummary::in_world(&world_a, cls_handle_a).technology, 11);
        assert_eq!(ClassSummary::in_world(&world_b, cls_handle_b).technology, 22);

        // Apply edits in each world and verify cross-world handles and shared IDs never bleed across worlds.
        ComplexSelf.apply_in(&mut world_a, unit_a);
        ComplexSelf.apply_in(&mut world_b, unit_b);
        Class(cls_handle_a).apply_in(&mut world_a, unit_a);
        Class(cls_handle_b).apply_in(&mut world_b, unit_b);
        Player(player_handle_a).apply_in(&mut world_a, unit_a);
        Player(player_handle_b).apply_in(&mut world_b, unit_b);
        HitPoints(80).apply_in(&mut world_a, unit_a);
        HitPoints(120).apply_in(&mut world_b, unit_b);
        ResourceAmount(50).apply_in(&mut world_a, unit_a);
        ResourceAmount(90).apply_in(&mut world_b, unit_b);

        // Foreign unit handle and foreign class handle must be no-ops / None in the other world.
        HitPoints(999).apply_in(&mut world_b, unit_a);
        TakeResource(20).apply_in(&mut world_a, unit_a);
        assert_eq!(world_a.units().get(id_a).unwrap().unit.mResourceAmount, 30);
        assert_eq!(world_b.units().get(id_b).unwrap().unit.mResourceAmount, 90);
        assert_eq!(world_b.units().get(id_b).unwrap().unit.mHitPoints, 120);

        // SurvivedHit resolves the shared ClassId(1) inside each world's own UnitClassTable.
        for w in [&mut world_a, &mut world_b] {
            let cx = &mut w.units_mut().get_mut(id_a).unwrap().complex;
            cx.mAmmunition = 4;
            cx.mFlightTime = 500;
            cx.mTargetSearchTimer = 17;
        }
        SurvivedHit(1).apply_in(&mut world_a, unit_a);
        SurvivedHit(1).apply_in(&mut world_b, unit_b);
        assert_eq!(world_a.units().get(id_a).unwrap().complex.mFlightTime, 0);
        assert_eq!(world_b.units().get(id_b).unwrap().complex.mFlightTime, 500);
        assert_eq!(rec::player_handle_in(&world_a, world_a.units().get(id_a).unwrap().rts.mPlayer), player_handle_a,);
        assert_eq!(rec::player_handle_in(&world_b, world_b.units().get(id_b).unwrap().rts.mPlayer), player_handle_b,);
    }
}
