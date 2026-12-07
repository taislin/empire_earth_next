//! Owned per-player unit-class upgrade / stats object (`UnitClassUpgrade`, Phase 3 WP-A).
//!
//! Replaces `EeUnitClassUpgradeObj` in `ee_game::gamecpp::unit_class_host`.
//! Each player owns one `UnitClassUpgrade` per unit class (`mUnitClassUpgrades[class_id]`),
//! and every unit's `mStats` points to its player's upgrade for its class.

use std::mem::{offset_of, size_of};

use ee_base::ustring::{ee_uwstring_delete, ee_uwstring_new, EeUWideString, EeUWideStringObj};

use crate::ids::ClassId;
use crate::units::stats::{stats_from_fields, EeUnitStatsRecord};
use crate::world::heads::UnitClassUpgradeHead;
use crate::world::stats_fields::{EeUnitsUnitClassUpgradeFields, EeUnitsUnitClassUpgradeLinks};
use crate::world::unit_class::UnitClass;

/// Per-player upgraded stats for a unit class (`EEUnitClassUpgrade`).
///
/// The leading fields preserve the prefix offsets expected by transitional screen/UI code
/// (`UnitClassUpgradeHead`, `levels`, `total_cost`, `name`).
#[repr(C)]
pub struct UnitClassUpgrade {
    pub links: EeUnitsUnitClassUpgradeLinks,
    pub fields: EeUnitsUnitClassUpgradeFields,
    pub levels: [i32; 16],
    pub total_cost: i32,
    /// Transitional `UWideString` record address for `mName` (stored as `usize` for `Send`).
    name_rec: usize,
    pub is_loading_media: bool,
    pub is_loading_buttons: bool,
}

const _: () = {
    assert!(offset_of!(UnitClassUpgrade, links) == offset_of!(UnitClassUpgradeHead, links));
    assert!(offset_of!(UnitClassUpgrade, fields) == offset_of!(UnitClassUpgradeHead, fields));
    assert!(size_of::<usize>() == size_of::<EeUWideStringObj>());
};

const _: fn() = || {
    fn assert_send<T: Send>() {}
    assert_send::<UnitClass>();
    assert_send::<UnitClassUpgrade>();
};

impl UnitClassUpgrade {
    /// Byte offset of the transitional `mName` (`EeUWideStringObj`) field for screen/FX code.
    pub const NAME_REC_OFFSET: usize = offset_of!(UnitClassUpgrade, name_rec);

    /// Allocates a fresh `UnitClassUpgrade` for `unit_class` with all improvement levels at 1.
    pub fn new(unit_class: Option<ClassId>) -> Box<Self> {
        let links = EeUnitsUnitClassUpgradeLinks { mUnitClass: unit_class, ..Default::default() };
        Box::new(Self {
            links,
            fields: EeUnitsUnitClassUpgradeFields::default(),
            levels: [1; 16],
            total_cost: 0,
            name_rec: ee_uwstring_new() as usize,
            is_loading_media: false,
            is_loading_buttons: false,
        })
    }

    /// Transitional `EeUWideString` record pointer for `mName`.
    #[inline]
    pub fn name_rec(&self) -> *mut EeUWideString {
        std::ptr::with_exposed_provenance_mut(self.name_rec)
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

impl Drop for UnitClassUpgrade {
    fn drop(&mut self) {
        if self.name_rec != 0 {
            // SAFETY: `self.name_rec` was allocated with `ee_uwstring_new` and is owned by `self`.
            unsafe { ee_uwstring_delete(self.name_rec()) };
            self.name_rec = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_allocates_initializes_levels_and_drops_cleanly() {
        let mut upg = UnitClassUpgrade::new(None);
        assert_eq!(upg.levels, [1; 16]);
        assert_eq!(upg.total_cost, 0);
        assert!(!upg.name_rec().is_null());
        upg.fields.mMaxHitPoints = 250;
        upg.fields.mCanFireOverWalls = true;
        let rec = upg.stats_record();
        assert_eq!(rec.max_hit_points, 250);
        assert_eq!(rec.can_fire_over_walls, 1);
    }
}
