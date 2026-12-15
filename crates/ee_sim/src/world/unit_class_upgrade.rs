//! Owned per-player unit-class upgrade / stats object (`UnitClassUpgrade`, Phase 3 WP-A).
//!
//! Replaces `EeUnitClassUpgradeObj` in `ee_game::gamecpp::unit_class_host`.
//! Each player owns one `UnitClassUpgrade` per unit class (`mUnitClassUpgrades[class_id]`),
//! and every unit's `mStats` points to its player's upgrade for its class.

use std::mem::offset_of;
use std::sync::atomic::AtomicBool;

use crate::ids::ClassId;
use crate::units::stats::{stats_from_fields, EeUnitStatsRecord};
use crate::wide_text::WideText;
use crate::world::heads::UnitClassUpgradeHead;
use crate::world::stats_fields::{EeUnitsUnitClassUpgradeFields, EeUnitsUnitClassUpgradeLinks};
use crate::world::unit_class::{UnitClass, UnitClassTable};

/// Per-player upgraded stats for a unit class (`EEUnitClassUpgrade`).
///
/// The leading fields preserve the prefix offsets expected by transitional screen/UI code
/// (`UnitClassUpgradeHead`, `levels`, `total_cost`, `name`).
#[repr(C)]
#[derive(Debug)]
pub struct UnitClassUpgrade {
    pub links: EeUnitsUnitClassUpgradeLinks,
    pub fields: EeUnitsUnitClassUpgradeFields,
    pub levels: [i32; 16],
    pub total_cost: i32,
    /// `mName`: the upgraded class's name (a civilization's or a scenario's rename).
    name: WideText,
    pub is_loading_media: AtomicBool,
    pub is_loading_buttons: AtomicBool,
}

const _: () = {
    assert!(offset_of!(UnitClassUpgrade, links) == offset_of!(UnitClassUpgradeHead, links));
    assert!(offset_of!(UnitClassUpgrade, fields) == offset_of!(UnitClassUpgradeHead, fields));
};

const _: fn() = || {
    fn assert_send<T: Send>() {}
    fn assert_sync<T: Sync>() {}
    assert_send::<UnitClass>();
    assert_send::<UnitClassUpgrade>();
    assert_sync::<UnitClassUpgrade>();
};

impl UnitClassUpgrade {
    /// Allocates a fresh `UnitClassUpgrade` for `unit_class` with all improvement levels at 1.
    pub fn new(unit_class: Option<ClassId>) -> Box<Self> {
        let links = EeUnitsUnitClassUpgradeLinks { mUnitClass: unit_class, ..Default::default() };
        Box::new(Self {
            links,
            fields: EeUnitsUnitClassUpgradeFields::default(),
            levels: [1; 16],
            total_cost: 0,
            name: WideText::new(),
            is_loading_media: AtomicBool::new(false),
            is_loading_buttons: AtomicBool::new(false),
        })
    }

    /// `mName`.
    #[inline]
    pub fn name(&self) -> &WideText {
        &self.name
    }

    /// `mName`, to write.
    #[inline]
    pub fn name_mut(&mut self) -> &mut WideText {
        &mut self.name
    }

    /// Reads the compact [`EeUnitStatsRecord`] snapshot from `self.fields`.
    pub fn stats_record(&self) -> EeUnitStatsRecord {
        stats_from_fields(&self.fields)
    }

    /// Typed class id of the owning `UnitClass` (`mUnitClass`).
    #[inline]
    pub fn class_id(&self) -> Option<ClassId> {
        self.links.mUnitClass
    }

    /// Resolve related classes from the table that owns this upgrade's ids.
    /// A stand-in from an older save may have no base class.
    pub fn linked_classes<'w>(&self, classes: &'w UnitClassTable) -> (Option<&'w UnitClass>, Option<&'w UnitClass>) {
        let base = self.class_id().and_then(|id| classes.get(id));
        let projectile = base.and_then(|class| class.links.mProjectileClass).and_then(|id| classes.get(id));
        (base, projectile)
    }

    /// Handle of `mButton` (`EEButtonObject*`, 0: none).
    #[inline]
    pub fn button_handle(&self) -> u64 {
        self.links.mButton.raw() as u64
    }

    /// Handle of `mModel` (`EEModel*`, 0: none).
    #[inline]
    pub fn model_handle(&self) -> u64 {
        self.links.mModel.raw() as u64
    }

    /// Improvement levels (`mImprovement.mLevels`).
    #[inline]
    pub fn levels(&self) -> &[i32; 16] {
        &self.levels
    }

    /// Mutable improvement levels (`mImprovement.mLevels`).
    #[inline]
    pub fn levels_mut(&mut self) -> &mut [i32; 16] {
        &mut self.levels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::World;

    #[test]
    fn upgrade_allocates_initializes_levels_and_drops_cleanly() {
        let mut upg = UnitClassUpgrade::new(None);
        assert_eq!(upg.levels, [1; 16]);
        assert_eq!(upg.total_cost, 0);
        assert!(!upg.name().is_null());
        upg.fields.mMaxHitPoints = 250;
        upg.fields.mCanFireOverWalls = true;
        let rec = upg.stats_record();
        assert_eq!(rec.max_hit_points, 250);
        assert_eq!(rec.can_fire_over_walls, 1);
    }

    #[test]
    fn linked_classes_follow_the_owners_live_projectile_slot() {
        let mut w = World::new();
        let id = ClassId::new(3);
        let projectile = ClassId::new(8);
        let mut class = UnitClass::new();
        class.links.mProjectileClass = Some(projectile);
        w.unit_classes_mut().insert(id, class);
        let h = w.register_upgrade(UnitClassUpgrade::new(Some(id)));
        let acceleration = |w: &World| w.upgrade(h)?.linked_classes(w.unit_classes()).1.map(|p| p.fields.mAcceleration);
        assert_eq!(acceleration(&w), None);
        for expected in [3.25, -1.125] {
            let mut current = UnitClass::new();
            current.fields.mAcceleration = expected;
            w.unit_classes_mut().insert(projectile, current);
            assert_eq!(acceleration(&w), Some(expected));
        }
        drop(w.remove_upgrade(h));
        assert_eq!(acceleration(&w), None);
    }

    #[test]
    fn upgrade_store_allocates_accesses_and_removes_handles() {
        let mut w = World::new();
        assert!(!w.is_live_upgrade(0));
        assert!(w.upgrade(0).is_none());
        assert!(w.upgrade_mut(0).is_none());
        assert!(w.remove_upgrade(0).is_none());

        let h = w.register_upgrade(UnitClassUpgrade::new(Some(ClassId::new(7))));
        assert_ne!(h, 0);
        assert!(w.is_live_upgrade(h));
        assert_eq!(w.upgrade(h).map(|u| u.class_id()), Some(Some(ClassId::new(7))));
        if let Some(u) = w.upgrade_mut(h) {
            u.fields.mAttack = 42.5;
            u.total_cost = 120;
            u.levels[0] = 3;
        }
        assert_eq!(w.upgrade(h).map(|u| (u.fields.mAttack, u.total_cost, u.levels[0])), Some((42.5, 120, 3)));

        let removed = w.remove_upgrade(h);
        assert!(removed.is_some());
        assert!(!w.is_live_upgrade(h));
        assert!(w.upgrade(h).is_none());
        assert!(w.remove_upgrade(h).is_none());
    }
}
