//! A player's civilization record (`EECivilization`, which `EEPlayer` holds as `mCivilization`; player/tech round 8).
//! The class derives from [`EeGameCivFields`] and adds nothing: its two upgrade lists (were two
//! `std::vector<EECivUpgrade>`) are Rust-owned arrays ([`EeCivUpgradeList`]), its name a `UWideString` handle
//! (xtask split.rs `CPP_VALUES`: the handle's constructor and destructor run as the class's base does). The bodies
//! are ee_game civilization.rs's; the lists' storage is here, freed by the class's destructor
//! ([`ee_civ_free`]).

use crate::wide_text::WideText;
use ee_base::fs::{FsFile, FsWrite};

/// `EECivPowersManager::HasPower(player, id)`: one of the player's purchased upgrades gives the power.
pub fn has_power(player: usize, id: i32) -> bool {
    power_in(player as u64, id)
}

pub(super) fn power_in(player: impl Into<super::player::PlayerLookup>, id: i32) -> bool {
    let Some(purchased) =
        super::player::with_player(player, |pl| pl.civilization.mPurchasedUpgrades.as_slice().to_vec())
    else {
        return false;
    };
    crate::tech::civ::ee_tech_civ_has_power(&purchased, id)
}

/// `gWorld.GetGameVariant()->GetFactor(kind)`: the factor of the first (set, factor) pair whose unit set holds the
/// type, else 0.
pub fn variant_factor(world: &crate::World, unit_type: u32) -> f32 {
    let view = crate::world::WorldView::from_world(world).expect("active game world");
    let v =
        ee_data::tables::game_variant(view.game_options().get().mVariant as usize).expect("active world game variant");
    crate::app::unit_sets::variant_factor(world.unit_classes(), unit_type, &v.mSets, &v.mFactors)
}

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
    pub mName: WideText,
    /// the points left to spend (`unsigned long`: they wrap as the C++'s did)
    pub mAvailablePoints: u32,
    pub mMaxPoints: u32,
    pub mNoPointsAdded: bool,
    pub mUnchanged: bool,
}

impl EeGameCivFields {
    /// `Load`: the purchased upgrades, the points, the flags and the name (before 0.216 a narrow one); the first read
    /// error.
    pub(crate) fn load(&mut self, major: u32, minor: u32, f: &mut ee_base::fs::CppFile) -> i32 {
        let mut count: u32 = 0;
        let mut r = f.read_u32(&mut count);
        if r != 0 {
            return r;
        }
        let mut i: u32 = 0;
        while i < count && r == 0 {
            let mut value: u32 = 0;
            r = f.read_u32(&mut value);
            if r == 0 {
                self.mPurchasedUpgrades.push(value);
            }
            i += 1;
        }
        if r != 0 {
            return r;
        }
        r = f.read_u32(&mut self.mAvailablePoints);
        if r != 0 {
            return r;
        }
        r = f.read_u32(&mut self.mMaxPoints);
        if r != 0 {
            return r;
        }
        r = f.read_bool(&mut self.mNoPointsAdded);
        if r != 0 {
            return r;
        }
        r = f.read_bool(&mut self.mUnchanged);
        if r == 0 {
            if major == 0 && minor < 0xd8 {
                let mut old = ee_base::ustring::EeUString::new();
                r = ee_base::ustring::ustring_load(&mut old, f);
                self.mName.assign_bytes(old.as_bytes());
                old.free_buffer();
            } else {
                r = self.mName.load(f);
            }
        }
        r
    }

    /// `Save`: as `Load`, stopping at the first failed upgrade write; the first write error.
    pub(crate) fn save(&self, f: &mut ee_base::fs::CppFile) -> i32 {
        let list = self.mPurchasedUpgrades.as_slice();
        let mut r = f.write_u32(list.len() as u32);
        if r != 0 {
            return r;
        }
        for &u in list {
            r = f.write_u32(u);
            if r != 0 {
                return r;
            }
        }
        r = f.write_u32(self.mAvailablePoints);
        if r != 0 {
            return r;
        }
        r = f.write_u32(self.mMaxPoints);
        if r != 0 {
            return r;
        }
        r = f.write_bool(self.mNoPointsAdded);
        if r != 0 {
            return r;
        }
        r = f.write_bool(self.mUnchanged);
        if r == 0 {
            r = self.mName.save(f);
        }
        r
    }
}

impl Default for EeGameCivFields {
    /// empty lists, a null name handle (no text: the test fakes' state; the constructors make the record)
    fn default() -> Self {
        EeGameCivFields {
            mPurchasedUpgrades: EeCivUpgradeList::default(),
            mDeferredUpgrades: EeCivUpgradeList::default(),
            mName: WideText::null(),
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
    fn civilization_round_trip_keeps_points_flags_name_and_upgrade_order() {
        use ee_base::fs::{spec::EeFsMemFileObj, CppFile, EeFsMemFile};
        let mut data = EeFsMemFileObj::new(EeFsMemFile::new(64, true, 1));
        let mut civ = EeGameCivFields {
            mName: WideText::new(),
            mAvailablePoints: u32::MAX,
            mMaxPoints: 31,
            mUnchanged: true,
            ..Default::default()
        };
        civ.mPurchasedUpgrades.push(0x10017);
        civ.mPurchasedUpgrades.push(0x30001);
        civ.mName.assign_bytes(b"Rome");
        let mut file = CppFile(std::ptr::from_mut(&mut data).cast());
        assert_eq!(civ.save(&mut file), 0);
        assert_eq!(data.state_mut().set_position(0, 0), 0);
        let mut loaded = EeGameCivFields { mName: WideText::new(), ..Default::default() };
        assert_eq!(loaded.load(0, 268, &mut file), 0);
        assert_eq!(loaded.mPurchasedUpgrades.as_slice(), &[0x10017, 0x30001]);
        assert_eq!((loaded.mAvailablePoints, loaded.mMaxPoints), (u32::MAX, 31));
        assert!(loaded.mUnchanged && !loaded.mNoPointsAdded);
        assert_eq!(loaded.mName.bytes(), civ.mName.bytes());
    }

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
