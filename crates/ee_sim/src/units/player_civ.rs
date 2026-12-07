//! A player's civilization record (`EECivilization`, which `EEPlayer` holds as `mCivilization`; player/tech round 8).
//! The class derives from [`EeGameCivFields`] and adds nothing: its two upgrade lists (were two
//! `std::vector<EECivUpgrade>`) are Rust-owned arrays ([`EeCivUpgradeList`]), its name a `UWideString` handle
//! (xtask split.rs `CPP_VALUES`: the handle's constructor and destructor run as the class's base does). The bodies
//! are ee_game civilization.rs's; the lists' storage is here, freed by the class's destructor
//! ([`ee_civ_free`]).

use crate::units::player_objects::UWideStringHandle;

/// A civilization's upgrade list: its elements and count.
#[allow(non_snake_case)]
#[derive(Debug, Default)]
pub struct EeCivUpgradeList {
    items: Vec<u32>,
    pub mCount: usize,
}

impl EeCivUpgradeList {
    /// The upgrades in order.
    pub fn as_slice(&self) -> &[u32] {
        &self.items
    }

    /// `push_back`.
    pub fn push(&mut self, upgrade: u32) {
        self.items.push(upgrade);
        self.mCount = self.items.len();
    }

    /// `clear()` (the buffer kept, as the vector's).
    pub fn clear(&mut self) {
        self.items.clear();
        self.mCount = 0;
    }

    /// The buffer freed (the destructor's).
    pub fn free(&mut self) {
        self.items = Vec::new();
        self.mCount = 0;
    }
}

/// `EECivilization`'s members (their C++ names).
#[allow(non_snake_case)]
#[derive(Debug)]
pub struct EeGameCivFields {
    /// the bought upgrades (saved)
    pub mPurchasedUpgrades: EeCivUpgradeList,
    /// the bought upgrades of the deferred kind a loaded game applies at its first tick (`Reapply`, `ApplyDeferred`)
    pub mDeferredUpgrades: EeCivUpgradeList,
    /// the civilization's name (saved)
    pub mName: UWideStringHandle,
    /// the points left to spend (`unsigned long`: they wrap as the C++'s did)
    pub mAvailablePoints: u32,
    pub mMaxPoints: u32,
    pub mNoPointsAdded: bool,
    pub mUnchanged: bool,
}

impl Default for EeGameCivFields {
    /// empty lists, a null name handle (no text: the test fakes' state; the constructors make the record)
    fn default() -> Self {
        EeGameCivFields {
            mPurchasedUpgrades: EeCivUpgradeList::default(),
            mDeferredUpgrades: EeCivUpgradeList::default(),
            mName: UWideStringHandle::null(),
            mAvailablePoints: 0,
            mMaxPoints: 0,
            mNoPointsAdded: false,
            mUnchanged: false,
        }
    }
}

/// `mList.clear()` (the C++'s clears: the builder's, the editor's).
pub fn ee_civ_upgrades_clear(list: &mut EeCivUpgradeList) {
    list.clear();
}

/// `~EECivilization()`'s: the two lists' buffers freed (the name is the handle's destructor's).
pub fn ee_civ_free(civilization: &mut EeGameCivFields) {
    civilization.mPurchasedUpgrades.free();
    civilization.mDeferredUpgrades.free();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_keeps_its_upgrades_and_frees_its_buffer() {
        let mut l = EeCivUpgradeList::default();
        assert!(l.as_slice().is_empty());
        l.push(7);
        l.push(0x30001);
        assert_eq!(l.as_slice(), &[7, 0x30001]);
        assert_eq!(l.mCount, 2);
        l.clear();
        assert!(l.as_slice().is_empty() && l.mCount == 0);
        l.push(3);
        assert_eq!(l.as_slice(), &[3]);
        l.free();
        assert!(l.as_slice().is_empty() && l.mCount == 0);
    }
}
