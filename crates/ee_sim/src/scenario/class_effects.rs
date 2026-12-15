//! Scenario class changes update a player's upgrade. Sight and herd changes
//! must run after releasing the borrow of the upgrade and its class.
use super::class_attribute::Adjustment;
use super::effect_types::AttributeChange;
use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields as Upgrade;
use crate::world::unit_class_fields::EeUnitsUnitClassFields as Class;

pub trait ClassEffects {
    fn modify_class(&mut self, slot: i32, unit_type: u32, change: AttributeChange) -> bool;
    fn queue_class_change(&mut self, slot: i32, unit_type: u32, change: AttributeChange);
    fn capture_class_change(&mut self, slot: i32, unit_type: Option<u32>, change: AttributeChange, seed: u32);
}

#[cfg(test)]
use super::effect_trace::Trace;
#[cfg(test)]
impl<T: super::host::Host> ClassEffects for T {
    fn modify_class(&mut self, slot: i32, ty: u32, c: AttributeChange) -> bool {
        self.record(
            Trace::CaModify,
            &[
                i64::from(slot),
                i64::from(ty),
                i64::from(c.attribute),
                i64::from(c.percent),
                i64::from(c.amount),
                i64::from(c.mode),
            ],
        ) != 0
    }
    fn queue_class_change(&mut self, slot: i32, ty: u32, c: AttributeChange) {
        self.record(
            Trace::CaPending,
            &[
                i64::from(slot),
                i64::from(ty),
                i64::from(c.attribute),
                i64::from(c.percent),
                i64::from(c.amount),
                i64::from(c.mode),
            ],
        );
    }
    fn capture_class_change(&mut self, slot: i32, ty: Option<u32>, c: AttributeChange, seed: u32) {
        self.record(
            Trace::CaCapture,
            &[
                i64::from(slot),
                ty.map_or(-1, i64::from),
                i64::from(c.attribute) | (i64::from(c.percent) << 32),
                i64::from(c.amount),
                i64::from(c.mode),
                i64::from(seed),
            ],
        );
    }
}

// the attributes (kSMUnitAttribute*)
const SHOCK_ARMOR_PLUS: u32 = 20;
const RELOAD_TIME_PLUS: u32 = 26;
const ATTACK_PLUS: u32 = 27;
const WORK_RATE_PLUS: u32 = 28;
const FLIGHT_TIME_PLUS: u32 = 29;
const LEADERSHIP_PLUS: u32 = 30;
const MAX_OBJECTS_CARRIED_PLUS: u32 = 31;
const REPAIR_PLUS: u32 = 32;
const HIT_POINTS_PLUS: u32 = 33;
const CARRY_AMOUNT_PLUS: u32 = 34;
const HEALING_PLUS: u32 = 35;
const RANGE_PLUS: u32 = 36;
const LINE_OF_SIGHT_PLUS: u32 = 37;
const MAX_VELOCITY_PLUS: u32 = 38;
const POWER_PLUS: u32 = 39;
const ANIMAL_AI_ACTIVE_PLUS: u32 = 40;
const CAMERA_FOCUS_PLUS: u32 = 41;
// kSMEffectObject, kSMObjectActionUnitAttribute
const EFFECT_OBJECT: u32 = 1;
const OBJECT_ACTION_UNIT_ATTRIBUTE: u32 = 8;

fn set_herd_activity(world: &mut crate::World, herds: &[usize], active: bool) {
    let areas = world.areas_mut();
    for &herd in herds.iter().rev() {
        if let Some(fields) = areas.herd_fields_mut(herd as u64) {
            fields.mIsActive = active;
        }
    }
}

fn adjustment(change: AttributeChange) -> Adjustment {
    Adjustment { percent: change.percent, amount: change.amount, add: change.mode == 0 }
}

fn apply_change(upgrade: &mut Upgrade, class: Option<&Class>, projectile: Option<&Class>, change: AttributeChange) {
    let a = adjustment(change);
    let base = |get: fn(&Class) -> f32| class.map_or(0., get);
    match change.attribute {
        SHOCK_ARMOR_PLUS..=25 => {
            let i = (change.attribute - SHOCK_ARMOR_PLUS) as usize;
            upgrade.mArmor[i] = a.armor(class.map_or(0., |c| c.mArmor[i] as f32), upgrade.mArmor[i]);
        }
        RELOAD_TIME_PLUS => upgrade.mReloadTime = a.integer(base(|c| c.mReloadTime as f32), upgrade.mReloadTime),
        ATTACK_PLUS => upgrade.mAttack = a.scalar(base(|c| c.mAttack as f32), upgrade.mAttack),
        WORK_RATE_PLUS => upgrade.mWorkRate = a.integer(base(|c| c.mWorkRate as f32), upgrade.mWorkRate),
        FLIGHT_TIME_PLUS => upgrade.mFlightTime = a.flight_time(base(|c| c.mFlightTime as f32), upgrade.mFlightTime),
        LEADERSHIP_PLUS => upgrade.mLeadership = a.scalar(base(|c| c.mLeadership as f32), upgrade.mLeadership),
        MAX_OBJECTS_CARRIED_PLUS => {
            upgrade.mMaxObjectCarry = a.integer(base(|c| c.mMaxObjectCarry as f32), upgrade.mMaxObjectCarry)
        }
        REPAIR_PLUS => upgrade.mRepairRate = a.integer(base(|c| c.mRepairRate as f32), upgrade.mRepairRate),
        HIT_POINTS_PLUS => upgrade.mMaxHitPoints = a.hit_points(base(|c| c.mHitPoints as f32), upgrade.mMaxHitPoints),
        CARRY_AMOUNT_PLUS => upgrade.mCarryAmount = a.integer(base(|c| c.mCarryAmount as f32), upgrade.mCarryAmount),
        HEALING_PLUS => upgrade.mHealingPoints = a.integer(base(|c| c.mHealingPoints as f32), upgrade.mHealingPoints),
        RANGE_PLUS => {
            if let Some(c) = class {
                crate::units::improve::set_range(upgrade, c, projectile, a.scalar(c.mRange, upgrade.mRange));
            }
        }
        MAX_VELOCITY_PLUS => {
            if let Some(c) = class {
                crate::units::stats::set_max_velocity(upgrade, c, a.velocity(c.mMaxVelocity, upgrade.mMaxVelocity));
            }
        }
        POWER_PLUS => upgrade.mPower = a.integer(base(|c| c.mPower as f32), upgrade.mPower),
        ANIMAL_AI_ACTIVE_PLUS => upgrade.mIsInitialized = a.flag(upgrade.mIsInitialized),
        CAMERA_FOCUS_PLUS => upgrade.mCameraFocus = a.camera(upgrade.mCameraFocus),
        // Sight has its own ordering below. Unknown attributes still queue a pending effect.
        _ => {}
    }
}

fn queue_change(
    store: &mut super::store::ScenarioStore,
    manager: crate::ids::ScenarioManagerId,
    player: i32,
    unit_type: u32,
    c: AttributeChange,
) {
    let effect = store.new_element(super::lists::ScenarioElementKind::Effects);
    let e = &mut store.element_mut(effect).unwrap().as_effect_mut().unwrap().mFields;
    e.mAttributeUnit = u32::MAX;
    e.mType = EFFECT_OBJECT;
    e.mObjectAction = OBJECT_ACTION_UNIT_ATTRIBUTE;
    e.mAttributeUnitType = unit_type;
    e.mAttributePlayer = player;
    e.mObject = 0;
    e.mAttribute = c.attribute;
    e.mUsesPercent = c.percent;
    e.mAttributeAmount = c.amount as u32;
    e.mAttributeMode = c.mode as u32;
    store.add_pending_copy(manager, Some(effect));
    store.remove_element(effect);
}

fn capture_args(change: AttributeChange, player: i32, unit_type: Option<u32>) -> [i32; 7] {
    [
        change.attribute as i32,
        i32::from(change.percent),
        player,
        unit_type.map_or(-1, |ty| ty as i32),
        change.amount,
        change.mode,
        0,
    ]
}

/// The value is computed before any removal callbacks run. Keep only the
/// list handles that need their sight reinstated after the upgrade changes.
struct PendingSight {
    value: f32,
    nodes: Vec<u64>,
}

impl PendingSight {
    /// Sight is removed via the complex owner but restored on the original
    /// list node. Follow next only after the removal callback has returned.
    fn remove(
        value: f32,
        mut node: u64,
        mut matching_owner: impl FnMut(u64) -> Option<u64>,
        mut next: impl FnMut(u64) -> u64,
        mut sight: impl FnMut(u64, bool),
    ) -> Self {
        let mut units = Vec::new();
        while node != 0 {
            if let Some(owner) = matching_owner(node) {
                sight(owner, false);
                units.push(node);
            }
            node = next(node);
        }
        Self { value, nodes: units }
    }
    fn restore(self, mut sight: impl FnMut(u64, bool)) {
        for unit in self.nodes {
            sight(unit, true)
        }
    }
}

#[cfg(not(test))]
mod live {
    use super::*;
    use crate::scenario::world_views::ScenarioContext;
    use crate::world::game_hooks::GameWorld;
    use crate::world::view::{PlayerView, UnitView};

    #[derive(Default)]
    struct Target {
        player: u64,
        upgrade: u64,
        id: i32,
        unit_type: Option<u32>,
        sight: Option<SightChange>,
    }
    impl Target {
        fn resolve(scene: ScenarioContext<'_>, slot: i32, ty: Option<u32>, sight: Option<AttributeChange>) -> Self {
            let Some(owner) = scene.view.and_then(|view| view.player(slot as usize)) else {
                return Self::default();
            };
            let mut target = Self { player: owner.handle(), id: owner.id() as i32, ..Self::default() };
            if let Some(ty) = ty {
                scene.owner().inspect(|world| {
                    let Some(player) = world.player_by_handle(target.player) else { return };
                    let Some(&upgrade) = player.objects.upgrades.get(ty as i32 as usize) else { return };
                    target.upgrade = upgrade;
                    let Some(u) = world.upgrade(upgrade) else { return };
                    let class = u.class_id().and_then(|id| world.class(id));
                    target.unit_type = class.map(|c| c.fields.mUnitType);
                    target.sight = sight.map(|change| SightChange {
                        first: PlayerView::from_player(player).first_unit_in(world).map_or(0, |u| u.handle()),
                        class: class.map_or(0, crate::world::UnitClass::as_handle),
                        result: adjustment(change)
                            .scalar(class.map_or(0., |c| c.fields.mLineOfSight), u.fields.mLineOfSight),
                    });
                });
            }
            target
        }
    }

    struct SightChange {
        first: u64,
        class: u64,
        result: f32,
    }
    impl SightChange {
        fn remove(self, arena: &dyn GameWorld) -> PendingSight {
            let Self { class, result, first } = self;
            PendingSight::remove(
                result,
                first,
                |node| {
                    arena.inspect(|w| {
                        let u = UnitView::from_world_handle(w, node)?;
                        let owner = u.complex_unit_handle_in(w);
                        (owner != 0 && u.class_in(w).map_or(0, |c| c.handle()) == class).then_some(owner)
                    })
                },
                |node| {
                    arena.inspect(|w| UnitView::from_world_handle(w, node)?.next_in(w).map(|u| u.handle())).unwrap_or(0)
                },
                crate::units::unit_calls::game::sight_here,
            )
        }
    }

    impl<G: crate::scenario::entry::ScenarioGame> ClassEffects for crate::scenario::host::EeScenarioHost<'_, G> {
        fn modify_class(&mut self, slot: i32, ty: u32, change: AttributeChange) -> bool {
            let sight_change = (change.attribute == LINE_OF_SIGHT_PLUS).then_some(change);
            let target = Target::resolve(self.scene, slot, Some(ty), sight_change);
            if target.upgrade == 0 {
                return false;
            }
            if sight_change.is_some() && target.sight.is_none() {
                return true;
            }
            let owner = self.scene.owner();
            let sight = target.sight.map(|s| s.remove(owner));
            let updated = owner.update(|world| {
                let (u, classes) = world.upgrade_and_class_table_mut(target.upgrade)?;
                let (class, projectile) = u.linked_classes(classes);
                if let Some(pending) = &sight {
                    u.fields.mLineOfSight = pending.value;
                } else {
                    apply_change(&mut u.fields, class.map(|c| &c.fields), projectile.map(|c| &c.fields), change);
                }
                Some((class.map_or(0, |c| c.fields.mUnitType), u.fields.mIsInitialized))
            });
            if let Some(pending) = sight {
                pending.restore(crate::units::unit_calls::game::sight_here);
            }
            if change.attribute == ANIMAL_AI_ACTIVE_PLUS {
                let (ty, active) = updated.unwrap_or_default();
                if let Some(animal) = ee_data::db_tables::find_animal_id(ty as i32) {
                    owner.update(|w| {
                        let Some(player) = w.player_by_handle(target.player) else { return };
                        let herds = crate::units::player_lists::matching_herds(w, player, animal as u32);
                        set_herd_activity(w, &herds, active);
                    });
                }
            }
            true
        }

        fn queue_class_change(&mut self, slot: i32, ty: u32, change: AttributeChange) {
            let target = Target::resolve(self.scene, slot, Some(ty), None);
            let unit_type = target.unit_type.unwrap_or(0);
            let id = target.id;
            crate::scenario::entry::edit_current_scenario(self.scene, |s, manager| {
                queue_change(s, manager, id, unit_type, change)
            });
        }

        fn capture_class_change(&mut self, slot: i32, ty: Option<u32>, change: AttributeChange, seed: u32) {
            let target = Target::resolve(self.scene, slot, ty, None);
            let id = if target.player == 0 { -1 } else { target.id };
            let args = capture_args(change, id, target.unit_type);
            crate::scenario::entry::capture_class_change::<G>(
                self.scene,
                &args,
                id,
                crate::ids::StatsHandle::from_u64(target.upgrade),
                seed,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn change(attribute: u32, percent: bool, amount: i32) -> AttributeChange {
        AttributeChange { attribute, percent, amount, mode: 0 }
    }

    #[test]
    fn class_base_and_upgrade_values_are_distinct() {
        let class = Class { mReloadTime: 3, mArmor: [1, 2, 3, 4, 5, 6], ..Class::default() };
        let mut u = Upgrade { mPower: -9, mAttack: 2.25, ..Upgrade::default() };
        u.mArmor[2] = 8.5;
        for c in [
            change(POWER_PLUS, false, 11),
            change(ATTACK_PLUS, false, 2),
            change(22, true, 100),
            change(RELOAD_TIME_PLUS, true, 100),
            change(CAMERA_FOCUS_PLUS, false, 150),
            change(HIT_POINTS_PLUS, false, 450),
            change(SHOCK_ARMOR_PLUS, false, 2),
            change(25, true, 50),
        ] {
            apply_change(&mut u, Some(&class), None, c);
        }
        assert_eq!((u.mPower, u.mAttack, u.mReloadTime), (2, 4.25, 3));
        assert_eq!((u.mMaxHitPoints, u.mCameraFocus), (450, 1.5));
        assert_eq!((u.mArmor[0], u.mArmor[2], u.mArmor[5]), (2., 11.5, 6.));
    }

    #[test]
    fn range_and_speed_update_derived_motion_fields() {
        let class = Class { mRange: 4.5, mMaxVelocity: 3., mAcceleration: 4., ..Class::default() };
        let mut u = Upgrade { mLaunchSpeed: 1., mMaxVelocity: 3., ..Upgrade::default() };
        apply_change(&mut u, Some(&class), None, change(RANGE_PLUS, true, 200));
        assert_eq!((u.mRange, u.mLaunchSpeed), (9., 0.));
        apply_change(&mut u, Some(&class), None, change(MAX_VELOCITY_PLUS, true, 100));
        assert_eq!((u.mMaxVelocity, u.mAcceleration, u.mInverseAcceleration), (6., 8., 0.125));
        apply_change(&mut u, None, None, change(RANGE_PLUS, false, 3));
        assert_eq!(u.mRange, 9.);
    }

    #[test]
    fn sight_is_removed_from_owners_then_restored_on_matching_nodes() {
        let log = std::cell::RefCell::new(Vec::new());
        let value = std::cell::Cell::new(3.);
        let c = change(LINE_OF_SIGHT_PLUS, false, 9);
        let pending = PendingSight::remove(
            adjustment(c).scalar(3., value.get()),
            100,
            |unit| match unit {
                100 => Some(500),
                103 => Some(103),
                _ => None,
            },
            |unit| if unit == 103 { 0 } else { unit + 1 },
            |unit, on| log.borrow_mut().push((unit, on, value.get())),
        );
        assert_eq!(*log.borrow(), [(500, false, 3.), (103, false, 3.)]);
        value.set(pending.value);
        pending.restore(|unit, on| log.borrow_mut().push((unit, on, value.get())));
        assert_eq!(log.into_inner(), [(500, false, 3.), (103, false, 3.), (100, true, 12.), (103, true, 12.)]);
    }

    #[test]
    fn animal_activity_updates_only_listed_herds() {
        let mut u = Upgrade::default();
        apply_change(&mut u, None, None, change(ANIMAL_AI_ACTIVE_PLUS, false, 1));
        assert!(u.mIsInitialized);
        let mut world = crate::World::default();
        let (_, first) = world.areas_mut().alloc_herd(9);
        let (_, second) = world.areas_mut().alloc_herd(9);
        let herds = [second as usize, first as usize];
        set_herd_activity(&mut world, &herds, u.mIsInitialized);
        assert!(world.areas().herd_fields(second).unwrap().mIsActive);
        set_herd_activity(&mut world, &herds[..1], false);
        assert!(world.areas().herd_fields(first).unwrap().mIsActive);
        assert!(!world.areas().herd_fields(second).unwrap().mIsActive);
    }

    #[test]
    fn pending_snapshot_and_capture_keep_resolved_type_and_signed_amount() {
        use crate::scenario::lists::ScenarioElementKind::Pending;
        let mut store = crate::scenario::store::ScenarioStore::new();
        let manager = store.new_manager();
        let change = AttributeChange { mode: 2, ..change(ATTACK_PLUS, true, -15) };
        queue_change(&mut store, manager, 3, 0x2e7, change);
        let pending = store.manager(manager).unwrap().lists.list(Pending);
        assert_eq!(pending.len(), 1);
        let e = &store.element(pending[0]).unwrap().as_effect().unwrap().mFields;
        assert_eq!((e.mAttributeUnit, e.mType, e.mObjectAction), (u32::MAX, 1, 8));
        assert_eq!((e.mAttributeUnitType, e.mAttributePlayer, e.mObject), (0x2e7, 3, 0));
        assert_eq!((e.mAttribute, e.mUsesPercent, e.mAttributeAmount as i32, e.mAttributeMode), (27, true, -15, 2));
        assert_eq!(capture_args(change, 3, Some(0x2e7)), [27, 1, 3, 0x2e7, -15, 2, 0]);
        assert_eq!(capture_args(change, -1, None), [27, 1, -1, -1, -15, 2, 0]);
        store.manager_mut(manager).unwrap().fields.mB234 = true;
        queue_change(&mut store, manager, 3, 7, change);
        assert_eq!(store.manager(manager).unwrap().lists.list(Pending).len(), 1);
        store.remove_manager(manager);
    }
}
