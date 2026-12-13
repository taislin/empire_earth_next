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
use crate::world::unit_class::UnitClass;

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

    /// Handle of the owning `UnitClass` (`mUnitClass`).
    pub fn class_handle(&self) -> u64 {
        crate::world::unit_class::class_id_to_handle(self.links.mUnitClass)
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

/// Registers an owned [`UnitClassUpgrade`] in [`World`](crate::world::World) and returns its stable handle address.
pub fn register_upgrade(obj: Box<UnitClassUpgrade>) -> u64 {
    crate::world::game_hooks::with_world_mut(|w| w.register_upgrade(obj))
}

/// Allocates a fresh Rust-owned [`UnitClassUpgrade`] for `unit_class` in [`World`](crate::world::World) and returns
/// its stable handle address.
pub fn new_upgrade(unit_class: Option<ClassId>) -> u64 {
    register_upgrade(UnitClassUpgrade::new(unit_class))
}

/// Returns `true` if `handle` names a live [`UnitClassUpgrade`] owned by [`World`](crate::world::World).
pub fn is_live_upgrade(handle: u64) -> bool {
    if handle == 0 {
        return false;
    }
    crate::world::game_hooks::with_world(|w| w.is_live_upgrade(handle))
}

/// Shared checked access to a live [`UnitClassUpgrade`] by handle.
pub fn with_upgrade<R>(handle: u64, f: impl FnOnce(&UnitClassUpgrade) -> R) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world(|w| w.upgrade(handle).map(f))
}

/// Read an upgrade and the class registered for it under the same world borrow.
/// A missing class is distinct from a stale upgrade handle.
pub fn with_upgrade_class<R>(
    handle: u64,
    visit: impl FnOnce(&UnitClassUpgrade, Option<&crate::world::UnitClass>) -> R,
) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world(|w| {
        let upgrade = w.upgrade(handle)?;
        let class = upgrade.class_id().and_then(|id| w.class(id));
        Some(visit(upgrade, class))
    })
}

/// Resolves the owning [`UnitClass`](crate::world::UnitClass) handle of a live [`UnitClassUpgrade`] in one lock.
pub fn upgrade_class_handle(handle: u64) -> Option<u64> {
    with_upgrade_class(handle, |_, class| class.map_or(0, crate::world::UnitClass::as_handle))
}

/// Mutable checked access to a live [`UnitClassUpgrade`] by handle.
pub fn with_upgrade_mut<R>(handle: u64, f: impl FnOnce(&mut UnitClassUpgrade) -> R) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|w| w.upgrade_mut(handle).map(f))
}

/// Read the base and projectile classes under the same world borrow as the mutable
/// upgrade. A dummy upgrade used when loading an old save may have no base class.
pub fn with_upgrade_and_classes_mut<R>(
    handle: u64,
    f: impl FnOnce(&mut UnitClassUpgrade, (Option<&UnitClass>, Option<&UnitClass>)) -> R,
) -> Option<R> {
    crate::world::game_hooks::with_world_mut(|w| {
        let (upgrade, classes) = w.upgrade_and_class_table_mut(handle)?;
        let class = upgrade.class_id().and_then(|id| classes.get(id));
        let projectile = class.and_then(|c| c.links.mProjectileClass).and_then(|id| classes.get(id));
        Some(f(upgrade, (class, projectile)))
    })
}

/// Removes a live [`UnitClassUpgrade`] from [`World`](crate::world::World) and returns ownership to the caller for
/// dropping outside the world borrow.
pub fn remove_upgrade(handle: u64) -> Option<Box<UnitClassUpgrade>> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|w| w.remove_upgrade(handle))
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
