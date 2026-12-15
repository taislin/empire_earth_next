//! Resolve attribute sources from the same World, including the upgrade's original
//! class when it differs from the current class.

use crate::scenario::attribute::UnitParts;
use crate::scenario::host::ScenarioRead;

impl<'w> UnitParts<'w> {
    fn resolve(world: &'w crate::World, id: crate::ids::UnitId) -> Option<Self> {
        let unit = world.units().get(id)?;
        let complex = unit.unit.mComplexUnit.and_then(|cid| world.units().get(cid));
        let stats = world.upgrade(crate::ids::StatsHandle::opt_raw(unit.unit.mStats) as u64);
        let class = unit.unit.mUnitClass.and_then(|cid| world.class(cid));
        let stats_class = stats.and_then(|s| s.class_id()).and_then(|cid| world.class(cid));
        Some(Self { unit, complex, stats, class, stats_class })
    }
}

/// Evaluate a native attribute without re-entering the host for each member.
pub(super) fn read_attribute(world: &crate::World, unit: u64, attribute: u32, percent: bool) -> i32 {
    crate::scenario::world_views::unit_id_in(world, unit)
        .and_then(|id| UnitParts::resolve(world, id))
        .map_or(0, |parts| parts.attribute(attribute, percent))
}

/// The read ops the world views answer (the rest are the host's): `cpp(op)` asks the host for the context's unit
/// (`ScenarioRead::ContextUnit`); None when the host must answer (a member no record holds, an index the arrays
/// do not have).
pub(super) fn read(
    scene: super::world_views::ScenarioContext<'_>,
    cpp: &mut dyn FnMut(ScenarioRead) -> i64,
    op: ScenarioRead,
) -> Option<i64> {
    if op == ScenarioRead::UnitHasComplex {
        let handle = cpp(ScenarioRead::ContextUnit) as u64;
        return scene.owner().inspect(|world| {
            world.units().get_by_handle(handle).map(|unit| i64::from(unit.unit.mComplexUnit.is_some()))
        });
    }
    // Unrelated requests (including recursive host reads) must not borrow the class table.
    use ScenarioRead::*;
    match op {
        ClassCount | ClassExists(_) | ClassSelectable(_) | ClassCategory(_) | ClassEpoch(_) | ClassFamily(_)
        | ClassAiKind(_) | ClassType(_) | ClassTileSize(_) | CategoryInSet(..) | UnitSetCount | UnitSetHas(..) => {
            scene.owner().inspect(|world| class_read(world, op))
        }
        _ => None,
    }
}

/// Class filters only inspect the class table and unit sets. These reads can
/// run on the same borrowed world as the player's unit list.
pub(super) fn class_read(world: &crate::World, op: ScenarioRead) -> Option<i64> {
    use crate::app::unit_sets::{contains_in, count_in, set_handle_in};
    let class = |index: i32, field: fn(&crate::world::unit_class_fields::EeUnitsUnitClassFields) -> i64| {
        let slot = usize::try_from(index).ok()?;
        world.unit_classes().at(slot).map(|row| field(&row.fields))
    };
    match op {
        ScenarioRead::ClassCount => Some(world.unit_classes().len() as i64),
        ScenarioRead::ClassExists(a) => Some(class(a, |_| 1).unwrap_or_default()),
        ScenarioRead::ClassTileSize(a) => Some(class(a, |k| i64::from(k.mTileSize)).unwrap_or_default()),
        ScenarioRead::ClassSelectable(a) => Some(class(a, |k| i64::from(k.mIsScenarioSelectable)).unwrap_or_default()),
        ScenarioRead::ClassCategory(a) => class(a, |k| i64::from(k.mCategory)),
        ScenarioRead::ClassEpoch(a) => class(a, |k| i64::from(k.mEpoch)),
        ScenarioRead::ClassFamily(a) => class(a, |k| i64::from(k.mFamily)),
        ScenarioRead::ClassAiKind(a) => class(a, |k| i64::from(k.mAIKind)),
        ScenarioRead::ClassType(a) => class(a, |k| i64::from(k.mUnitType as i32)),
        ScenarioRead::CategoryInSet(category, set) => {
            Some(i64::from(contains_in(world, set as u32 as usize, category as u32)))
        }
        ScenarioRead::UnitSetCount => Some(count_in(world) as i64),
        ScenarioRead::UnitSetHas(set, category) => {
            let index = set as u32 as usize;
            Some(if set_handle_in(world, index) == 0 {
                -1
            } else {
                i64::from(contains_in(world, index, category as u32))
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn class_queries_preserve_holes_negative_indices_and_signed_type_ids() {
        let owner = crate::scenario::world_views::TestOwner::new();
        owner.update(|world| {
            let mut row = crate::world::UnitClass::new();
            row.fields.mUnitType = u32::MAX;
            row.fields.mEpoch = -2;
            row.fields.mTileSize = 4;
            row.fields.mIsScenarioSelectable = true;
            world.unit_classes_mut().insert(crate::ids::ClassId::new(1), row);
        });
        use ScenarioRead::*;
        let query = |op| read(owner.scene(), &mut |_| panic!("unexpected host read"), op);
        assert_eq!(query(ClassCount), Some(2));
        assert_eq!(query(ClassExists(-1)), Some(0));
        assert_eq!(query(ClassSelectable(0)), Some(0));
        assert_eq!(query(ClassSelectable(1)), Some(1));
        assert_eq!(query(ClassType(1)), Some(-1));
        assert_eq!(query(ClassTileSize(1)), Some(4));
        assert_eq!(query(ClassTileSize(-1)), Some(0));
        assert_eq!(query(ClassEpoch(1)), Some(-2));
        assert_eq!(query(ClassFamily(0)), None);
        assert_eq!(query(ClassCategory(65537)), None);
        assert_eq!(query(ContextUnit), None);
        owner.inspect(|world| {
            let mut catalog = crate::scenario::world_views::Catalog(world);
            assert_eq!(crate::scenario::object::eligible_classes(&mut catalog, 0), [-1]);
        });
    }

    #[test]
    fn trigger_attribute_reads_do_not_reenter_the_registered_world() {
        use crate::ids::{ClassId, StatsHandle};
        use crate::world::{Unit, UnitClass, UnitClassUpgrade};

        // Carrier Strike and The Meat Grinder evaluate a unit attribute on the first tick.
        // Resolve both classes through the locked owner so a nested world read panics.
        let owner = crate::scenario::world_views::TestOwner::new();
        let (id, handle, upgrade) = owner.update(|w| {
            let mut base = UnitClass::new();
            base.fields.mHitPoints = 90;
            w.unit_classes_mut().insert(ClassId::new(0), base);
            let mut current = UnitClass::new();
            current.fields.mHitPoints = 60;
            w.unit_classes_mut().insert(ClassId::new(1), current);

            let mut stats = UnitClassUpgrade::new(Some(ClassId::new(0)));
            stats.fields.mMaxHitPoints = 120;
            let upgrade = w.register_upgrade(stats);
            let mut unit = Box::new(Unit::new(false));
            unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_UNIT;
            unit.unit.mUnitClass = Some(ClassId::new(1));
            unit.unit.mStats = StatsHandle::from_u64(upgrade);
            let (id, handle) = w.units_mut().insert(unit, false);
            (id, handle, upgrade)
        });

        owner.inspect(|w| {
            assert_eq!(read_attribute(w, 0, 33, false), 0);
            assert_eq!(read_attribute(w, handle, 33, false), 30);
            // Attribute 33 is the upgrade bonus as a percentage of the current class.
            assert_eq!(read_attribute(w, handle, 33, true), 50);
        });
        assert_eq!(read(owner.scene(), &mut |_| handle as i64, ScenarioRead::UnitHasComplex), Some(0));

        owner.update(|w| {
            w.units_mut().remove(id);
            w.remove_upgrade(upgrade);
        });
    }

    #[test]
    fn attributes_borrow_the_current_and_upgrade_classes_and_complex_owner() {
        use crate::ids::{ClassId, StatsHandle};
        use crate::world::{Unit, UnitClass, UnitClassUpgrade};
        let mut world = crate::World::new();
        let base = ClassId::new(1);
        let current = ClassId::new(2);
        for (id, hp) in [(base, 90), (current, 60)] {
            let mut class = UnitClass::new();
            class.fields.mHitPoints = hp;
            world.unit_classes_mut().insert(id, class);
        }
        let mut upgrade = UnitClassUpgrade::new(Some(base));
        upgrade.fields.mMaxHitPoints = 120;
        let stats = world.register_upgrade(upgrade);
        let mut owner = Box::new(Unit::new(true));
        owner.complex.mUnitVariables = vec![6, -3];
        owner.physical_model.scale = 2.9;
        let (cid, _) = world.units_mut().insert(owner, false);
        let mut part = Box::new(Unit::new(false));
        part.unit.mComplexUnit = Some(cid);
        part.unit.mUnitClass = Some(current);
        part.unit.mStats = StatsHandle::from_u64(stats);
        part.unit.mHitPoints = 30;
        let (id, _) = world.units_mut().insert(part, false);
        let parts = UnitParts::resolve(&world, id).unwrap();
        assert_eq!(parts.attribute(0, true), 25);
        assert_eq!(parts.attribute(13, false), 2);
        assert_eq!(parts.attribute(18, false), -3);
        assert_eq!(parts.attribute(19, false), 0);
        assert_eq!(parts.attribute(33, false), 30);
        assert_eq!(parts.attribute(33, true), 50);
        assert!(UnitParts::resolve(&crate::World::new(), id).is_none());
        world.remove_upgrade(stats);
        assert_eq!(UnitParts::resolve(&world, id).unwrap().attribute(0, true), 30);
    }
}
