//! The civilization manager and the civilization powers' table whole in Rust (the civilization builder lane, round
//! 2): `EECivilizationManager` (Civilization Builder/EECivilizationManager.cpp, 0x281458..0x2830ae) and
//! `EECivPowersManager` (EECivPowersManager.cpp, 0x2830d0..0x283b2e) without their simulation (`civ_apply.rs`).
//!
//! The tables are the game's one instance of each (`gCivilizationManager`, `gCivPowersManager`): the categories of
//! dbcivilization with their levels (the record's 60, or as many as civbuilder.yaml's category text gives) and ids,
//! the special powers' category the load appends (one level per attribute that applies a power), the premade
//! civilizations sorted by index with their eras in order, and dbcivpowers' records. They are written only by the
//! loads (the database's, before any game thread runs) and read under one lock; the records keep the C++ layouts
//! (`EECivilizationCategoryEntry`, `EECivilizationEntry`, `EECivPower`, now typedefs of these), so a pointer the
//! C++ takes (`GetCategory`, `GetPowerRecord`) names the record in place, as the original's vectors did.
//!
//! The rules (civbuilder.yaml's attributes and category texts, civpowers.yaml) are read from the game's
//! `EERules::mRust` ([`bind_rules`]), the same values the C++ snapshot held.

#![allow(non_snake_case)]

use ee_data::generated::rules_gen::{
    CivApply, CivAttribute, CivBuilderRules, CivPowerRule, K_CIV_STAT_LINE_OF_SIGHT, K_CIV_STAT_POWER,
};
use ee_data::rules::Rules;
use std::os::raw::c_char;
use std::sync::RwLockReadGuard;

/// An upgrade id: (category << 16) | level (ee/EECivUpgrade.h).
pub type EeTechCivUpgrade = u32;
/// `kCivUpgradeLevelBits`, `kCivUpgradeLevelMask`
pub(crate) const LEVEL_BITS: u32 = crate::tech_consts::kCivUpgradeLevelBits;
pub(crate) const LEVEL_MASK: u32 = crate::tech_consts::kCivUpgradeLevelMask;
/// `kCivPowerFlamingArrows`: the first power id (the powers' records are indexed by id - 0x26)
pub(crate) const POWER_FIRST: i32 = crate::tech_consts::EECivPowerID::kCivPowerFlamingArrows as i32;
/// `IDS_CIV_BONUS_BASE`, `IDS_CIV_POWER_BASE` (ee/EEStringIDs.h)
pub(crate) const IDS_CIV_BONUS_BASE: i32 = 29716;
pub(crate) const IDS_CIV_POWER_BASE: i32 = 32780;
/// `kErrorOK`, `kErrorEndOfFile` (FSMemoryFile::Read past the end)
pub(crate) const CIV_OK: i32 = 0;
pub(crate) const CIV_END_OF_FILE: i32 = 0x12;

/// One level of a category: its value and bonus (`EECivilizationUpgradeValue`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeTechCivLevel {
    pub mValue: f32,
    pub mBonus: f32,
}

/// A category row of dbcivilization (`EECivilizationCategoryEntry`, 600 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeTechCivCategory {
    /// +00, loader preserves/increments
    pub mDatabaseID: i32,
    /// +04, loader preserves/increments
    pub mIndex: i32,
    /// the category name (the game never reads it)
    pub mLabel: [c_char; 100],
    /// +6c, actual name reader281c92
    pub mNameID: i32,
    /// the extra cost per pick of the category
    pub mCost: i32,
    /// +74, actual loader writes102
    pub mUnitSet: i32,
    /// +78, actual1..<61 float-pair enumeration
    pub mLevels: [EeTechCivLevel; 60],
}

impl Default for EeTechCivCategory {
    fn default() -> Self {
        EeTechCivCategory {
            mDatabaseID: 0,
            mIndex: 0,
            mLabel: [0; 100],
            mNameID: 0,
            mCost: 0,
            mUnitSet: 0,
            mLevels: [EeTechCivLevel::default(); 60],
        }
    }
}

/// A premade civilization (`EECivilizationEntry`, 120 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeTechCivEntry {
    /// +0x00
    pub mUnusedDatabaseID: i32,
    /// +0x04
    pub mIndex: i32,
    /// the civilization's file (NUL-terminated)
    pub mFileName: [c_char; 100],
    /// the file's checksum: its name's characters, its legacy upgrade ids and their count
    pub mChecksum: i32,
    /// +0x70 string id of the name (gResource->GetString)
    pub mNameID: i32,
    /// +0x74
    pub mEraNameID: i32,
}

impl Default for EeTechCivEntry {
    fn default() -> Self {
        EeTechCivEntry { mUnusedDatabaseID: 0, mIndex: 0, mFileName: [0; 100], mChecksum: 0, mNameID: 0, mEraNameID: 0 }
    }
}

/// A civilization power (`EECivPower`, 152 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeTechCivPower {
    /// +0x00 the power's name, NUL-terminated (dbcivpowers.dat: "Flaming Arrows" .. "Just In Time Manufacturing"; only copied whole)
    pub mLabel: [c_char; 100],
    /// +0x64
    pub mUnusedDatabaseID: i32,
    /// +0x68
    pub mID: i32,
    /// the powers' category's level bonus
    pub mBonus: f32,
    /// +0x70
    pub mUnitSet: i32,
    /// +0x74 (EEMResearchTechnology compares it with the node's +0x5c)
    pub mTechnology: i32,
    /// +0x78
    pub mMiningLimit: i32,
    /// +0x7c
    pub mChance: i32,
    /// +0x80
    pub mUnused1: i32,
    /// +0x84
    pub mAmount: f32,
    /// +0x88
    pub mUnused2: i32,
    /// +0x8c
    pub mUnused3: i32,
    /// +0x90
    pub mUnused4: i32,
    /// +0x94
    pub mUnitType: i32,
}

impl Default for EeTechCivPower {
    fn default() -> Self {
        EeTechCivPower {
            mLabel: [0; 100],
            mUnusedDatabaseID: 0,
            mID: 0,
            mBonus: 0.0,
            mUnitSet: 0,
            mTechnology: 0,
            mMiningLimit: 0,
            mChance: 0,
            mUnused1: 0,
            mAmount: 0.0,
            mUnused2: 0,
            mUnused3: 0,
            mUnused4: 0,
            mUnitType: 0,
        }
    }
}

const _: () = assert!(std::mem::size_of::<EeTechCivCategory>() == 600);
const _: () = assert!(std::mem::size_of::<EeTechCivEntry>() == 120);
const _: () = assert!(std::mem::size_of::<EeTechCivPower>() == 152);

/// The manager's and the powers' tables.
#[derive(Clone, Debug, Default)]
pub struct CivTables {
    pub categories: Vec<EeTechCivCategory>,
    /// each category's levels (by level - 1)
    pub levels: Vec<Vec<EeTechCivLevel>>,
    /// each category's id (dbcivilization's row id through civbuilder.yaml; empty without one)
    pub ids: Vec<Vec<u8>>,
    pub civilizations: Vec<EeTechCivEntry>,
    pub eras: Vec<i32>,
    /// the special powers' category (`sPowersCategory`, 0x965568)
    pub powers_category: u32,
    pub powers: Vec<EeTechCivPower>,
}

/// Share a consistent set of categories, costs, premades and powers across a
/// builder operation without holding a simulation borrow over UI or file calls.
pub fn catalog() -> std::sync::Arc<CivTables> {
    super::store::with(|store, _| store.civ.clone())
}

// ------------------------------------------------------------------------------------------------ the rules

/// The game's rules (defaults in unit tests, loaded rules in the game).
pub fn rules() -> RwLockReadGuard<'static, Rules> {
    ee_data::ffi::game_rules()
}

/// `EECivBuilderRules::Find`: the first attribute of a level.
pub fn find_attribute(rules: &Rules, level: i32) -> Option<&CivAttribute> {
    rules.civ_builder.attributes.iter().find(|a| a.level == level)
}

/// `EECivPowerRules::Find`: a power's rule by its row (the power id - 0x26).
pub fn find_power_rule(rules: &Rules, row: i32) -> Option<&CivPowerRule> {
    rules.civ_powers.powers.iter().find(|p| p.power == row)
}

// ------------------------------------------------------------------------------------------------ the loads

/// A little-endian reader over a record stream, as `FSMemoryFile::Read` reads: a read past the end copies nothing,
/// stays where it was and is `kErrorEndOfFile`.
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes, at: 0 }
    }

    /// `out.len()` bytes into `out` (left as it was past the end); the read's result.
    pub fn bytes(&mut self, out: &mut [u8]) -> i32 {
        if self.at + out.len() > self.bytes.len() {
            return CIV_END_OF_FILE;
        }
        out.copy_from_slice(&self.bytes[self.at..self.at + out.len()]);
        self.at += out.len();
        CIV_OK
    }

    /// A 4-byte word (`FSFile::Read(unsigned long&)`); the read's error past the end.
    pub fn u32(&mut self) -> Result<u32, i32> {
        let mut b = [0u8; 4];
        match self.bytes(&mut b) {
            CIV_OK => Ok(u32::from_le_bytes(b)),
            e => Err(e),
        }
    }

    /// A record of `T` (little-endian wire bytes), zeroed first.
    pub fn record<T: CivRecord>(&mut self, out: &mut T) -> i32 {
        *out = T::default();
        let mut buf = vec![0u8; T::BYTE_SIZE];
        let res = self.bytes(&mut buf);
        if res == CIV_OK {
            *out = T::from_le_bytes(&buf);
        }
        res
    }
}

/// Safe little-endian serialization for the database records loaded by [`Reader`].
pub trait CivRecord: Copy + Default {
    const BYTE_SIZE: usize;
    fn from_le_bytes(b: &[u8]) -> Self;
    fn write_le_bytes(&self, out: &mut Vec<u8>);
}

fn read_i32_le(b: &[u8], off: usize) -> i32 {
    i32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn read_f32_le(b: &[u8], off: usize) -> f32 {
    f32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

impl CivRecord for EeTechCivCategory {
    const BYTE_SIZE: usize = 600;
    fn from_le_bytes(b: &[u8]) -> Self {
        Self {
            mDatabaseID: read_i32_le(b, 0),
            mIndex: read_i32_le(b, 4),
            mLabel: std::array::from_fn(|i| b[8 + i] as _),
            mNameID: read_i32_le(b, 108),
            mCost: read_i32_le(b, 112),
            mUnitSet: read_i32_le(b, 116),
            mLevels: std::array::from_fn(|i| EeTechCivLevel {
                mValue: read_f32_le(b, 120 + i * 8),
                mBonus: read_f32_le(b, 124 + i * 8),
            }),
        }
    }
    fn write_le_bytes(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.mDatabaseID.to_le_bytes());
        out.extend_from_slice(&self.mIndex.to_le_bytes());
        out.extend(self.mLabel.iter().map(|&c| c as u8));
        out.extend_from_slice(&self.mNameID.to_le_bytes());
        out.extend_from_slice(&self.mCost.to_le_bytes());
        out.extend_from_slice(&self.mUnitSet.to_le_bytes());
        for lvl in &self.mLevels {
            out.extend_from_slice(&lvl.mValue.to_le_bytes());
            out.extend_from_slice(&lvl.mBonus.to_le_bytes());
        }
    }
}

impl CivRecord for EeTechCivEntry {
    const BYTE_SIZE: usize = 120;
    fn from_le_bytes(b: &[u8]) -> Self {
        Self {
            mUnusedDatabaseID: read_i32_le(b, 0),
            mIndex: read_i32_le(b, 4),
            mFileName: std::array::from_fn(|i| b[8 + i] as _),
            mChecksum: read_i32_le(b, 108),
            mNameID: read_i32_le(b, 112),
            mEraNameID: read_i32_le(b, 116),
        }
    }
    fn write_le_bytes(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.mUnusedDatabaseID.to_le_bytes());
        out.extend_from_slice(&self.mIndex.to_le_bytes());
        out.extend(self.mFileName.iter().map(|&c| c as u8));
        out.extend_from_slice(&self.mChecksum.to_le_bytes());
        out.extend_from_slice(&self.mNameID.to_le_bytes());
        out.extend_from_slice(&self.mEraNameID.to_le_bytes());
    }
}

impl CivRecord for EeTechCivPower {
    const BYTE_SIZE: usize = 152;
    fn from_le_bytes(b: &[u8]) -> Self {
        Self {
            mLabel: std::array::from_fn(|i| b[i] as _),
            mUnusedDatabaseID: read_i32_le(b, 100),
            mID: read_i32_le(b, 104),
            mBonus: read_f32_le(b, 108),
            mUnitSet: read_i32_le(b, 112),
            mTechnology: read_i32_le(b, 116),
            mMiningLimit: read_i32_le(b, 120),
            mChance: read_i32_le(b, 124),
            mUnused1: read_i32_le(b, 128),
            mAmount: read_f32_le(b, 132),
            mUnused2: read_i32_le(b, 136),
            mUnused3: read_i32_le(b, 140),
            mUnused4: read_i32_le(b, 144),
            mUnitType: read_i32_le(b, 148),
        }
    }
    fn write_le_bytes(&self, out: &mut Vec<u8>) {
        out.extend(self.mLabel.iter().map(|&c| c as u8));
        out.extend_from_slice(&self.mUnusedDatabaseID.to_le_bytes());
        out.extend_from_slice(&self.mID.to_le_bytes());
        out.extend_from_slice(&self.mBonus.to_le_bytes());
        out.extend_from_slice(&self.mUnitSet.to_le_bytes());
        out.extend_from_slice(&self.mTechnology.to_le_bytes());
        out.extend_from_slice(&self.mMiningLimit.to_le_bytes());
        out.extend_from_slice(&self.mChance.to_le_bytes());
        out.extend_from_slice(&self.mUnused1.to_le_bytes());
        out.extend_from_slice(&self.mAmount.to_le_bytes());
        out.extend_from_slice(&self.mUnused2.to_le_bytes());
        out.extend_from_slice(&self.mUnused3.to_le_bytes());
        out.extend_from_slice(&self.mUnused4.to_le_bytes());
        out.extend_from_slice(&self.mUnitType.to_le_bytes());
    }
}

impl CivTables {
    /// `AddCategory`: a category record, its 60 levels and an empty id.
    pub fn add_category(&mut self, entry: &EeTechCivCategory) {
        self.categories.push(*entry);
        self.levels.push(entry.mLevels.to_vec());
        self.ids.push(Vec::new());
    }

    /// `mCategoryCount`
    pub fn category_count(&self) -> u32 {
        self.categories.len() as u32
    }

    /// `EECivilizationManager::Load` over the table's bytes (a count, then 600-byte records): the categories with
    /// an index, their texts' ids and levels, then the special powers' category (`powers_cost`: civbuilder.yaml's
    /// powers_cost as the C++ resolves it, dbworld's value by default). The load's result.
    fn load(&mut self, bytes: &[u8], b: &CivBuilderRules, powers_cost: i32) -> i32 {
        let mut r = Reader::new(bytes);
        let mut last_database_id = 0i32;
        let mut last_index = 0i32;
        let count = match r.u32() {
            Ok(n) => n,
            Err(e) => return e,
        };
        let mut result = CIV_OK;
        for i in 0..count {
            let mut entry = EeTechCivCategory::default();
            result = r.record(&mut entry);
            if entry.mIndex <= 0 {
                continue;
            }
            self.add_category(&entry);
            // the text's id and levels (any number of them: the record holds the first 60)
            if let Some(text) = b.categories.iter().find(|c| c.row == i as i32) {
                *self.ids.last_mut().unwrap() = text.id.clone();
                let levels = self.levels.last_mut().unwrap();
                if text.values.len() > levels.len() {
                    levels.resize(text.values.len(), EeTechCivLevel::default());
                }
                for (k, value) in text.values.iter().enumerate() {
                    levels[k] = EeTechCivLevel { mValue: *value, mBonus: text.bonuses.get(k).copied().unwrap_or(0.0) };
                }
            }
            last_database_id = entry.mDatabaseID;
            last_index = entry.mIndex;
        }
        // the civilization powers' category: one level per attribute that applies a power
        let mut powers = EeTechCivCategory {
            mDatabaseID: last_database_id.wrapping_add(1),
            mIndex: last_index.wrapping_add(1),
            mNameID: b.powers_name_id,
            mUnitSet: b.powers_unit_set,
            mCost: powers_cost,
            ..EeTechCivCategory::default()
        };
        for a in &b.attributes {
            for apply in &a.applies {
                if apply.stat != K_CIV_STAT_POWER
                    || a.level < 1
                    || a.level > 60
                    || apply.power as u32 as usize >= self.powers.len()
                {
                    continue;
                }
                let level = &mut powers.mLevels[(a.level - 1) as usize];
                level.mBonus = self.powers[apply.power as usize].mBonus;
                level.mValue = b.powers_level_value;
                break;
            }
        }
        self.powers_category = self.category_count();
        self.add_category(&powers);
        // powers past level 60
        let bonuses: Vec<(i32, f32)> = b
            .attributes
            .iter()
            .flat_map(|a| a.applies.iter().map(move |p| (a, p)))
            .filter(|(a, p)| {
                p.stat == K_CIV_STAT_POWER && a.level > 60 && (p.power as u32 as usize) < self.powers.len()
            })
            .map(|(a, p)| (a.level, self.powers[p.power as usize].mBonus))
            .collect();
        let levels = self.levels.last_mut().unwrap();
        for (level, bonus) in bonuses {
            if (levels.len() as i64) < level as i64 {
                levels.resize(level as usize, EeTechCivLevel::default());
            }
            levels[(level - 1) as usize] = EeTechCivLevel { mValue: b.powers_level_value, mBonus: bonus };
        }
        if !b.categories.is_empty() {
            *self.ids.last_mut().unwrap() = b.powers_id.clone();
        }
        result
    }

    /// `LoadPremadeCivilizations` over the table's bytes (a count, then 120-byte records): sorted by index, the
    /// distinct era name ids in order.
    pub fn load_premade(&mut self, bytes: &[u8]) -> i32 {
        self.eras.clear();
        self.civilizations.clear();
        let mut r = Reader::new(bytes);
        let mut civs = Vec::new();
        let result = match r.u32() {
            Ok(count) => {
                let mut result = CIV_OK;
                for _ in 0..count {
                    let mut entry = EeTechCivEntry::default();
                    result = r.record(&mut entry);
                    civs.push(entry);
                }
                result
            }
            Err(e) => e,
        };
        if civs.is_empty() {
            return result;
        }
        // std::sort by index (the premade indices are distinct: a stable sort gives its order)
        civs.sort_by_key(|c| c.mIndex);
        for c in civs {
            if !self.eras.contains(&c.mEraNameID) {
                self.eras.push(c.mEraNameID);
            }
            self.civilizations.push(c);
        }
        result
    }

    /// `EECivPowersManager::Load` over the table's bytes (a count, then 152-byte records, appended).
    pub fn load_powers(&mut self, bytes: &[u8]) -> i32 {
        let mut r = Reader::new(bytes);
        match r.u32() {
            Ok(count) => {
                let mut result = CIV_OK;
                for _ in 0..count {
                    let mut power = EeTechCivPower::default();
                    result = r.record(&mut power);
                    self.powers.push(power);
                }
                result
            }
            Err(e) => e,
        }
    }

    // -------------------------------------------------------------------------------------------- queries

    /// `GetCategory`'s record; None past the categories.
    pub fn category(&self, category: u32) -> Option<&EeTechCivCategory> {
        self.categories.get(category as usize)
    }

    /// `GetExtraCost`: the category's cost per pick (0 for an unknown category, where the original read past its
    /// table).
    pub fn extra_cost(&self, upgrade: EeTechCivUpgrade) -> i32 {
        self.category(upgrade >> LEVEL_BITS).map_or(0, |c| c.mCost)
    }

    /// `GetLevelCount`
    pub fn level_count(&self, category: u32) -> u32 {
        self.levels.get(category as usize).map_or(0, |l| l.len() as u32)
    }

    /// `GetCategoryLevel`: a known category's level (1-based; zero past its levels); None for an unknown category.
    pub fn category_level(&self, category: u32, index: u32) -> Option<EeTechCivLevel> {
        self.category(category)?;
        let levels = &self.levels[category as usize];
        Some(if index >= 1 && index as usize <= levels.len() {
            levels[index as usize - 1]
        } else {
            EeTechCivLevel::default()
        })
    }

    /// `LookupLevel`
    pub fn lookup_level(&self, upgrade: EeTechCivUpgrade) -> Option<EeTechCivLevel> {
        self.category_level(upgrade >> LEVEL_BITS, upgrade & LEVEL_MASK)
    }

    /// `GetUpgrades`: every level of every category, in order.
    pub fn upgrades(&self) -> Vec<EeTechCivUpgrade> {
        let mut out = Vec::new();
        for c in 0..self.category_count() {
            for i in 1..=self.level_count(c) {
                out.push(make_upgrade(c, i));
            }
        }
        out
    }

    /// `MakePowerUpgrade`
    pub fn power_upgrade(&self, index: u32) -> EeTechCivUpgrade {
        make_upgrade(self.powers_category, index)
    }

    /// `GetCivilizationsOfType`
    pub fn civilizations_of_type(&self, era: i32) -> Vec<EeTechCivEntry> {
        self.civilizations.iter().filter(|c| c.mEraNameID == era).copied().collect()
    }

    /// `UpgradeKey`: `<category id>.<attribute id>`; None without ids.
    pub fn upgrade_key(&self, rules: &Rules, upgrade: EeTechCivUpgrade) -> Option<Vec<u8>> {
        let id = self.ids.get((upgrade >> LEVEL_BITS) as usize).filter(|id| !id.is_empty())?;
        let attribute = find_attribute(rules, (upgrade & LEVEL_MASK) as i32)?;
        let mut key = id.clone();
        key.push(b'.');
        key.extend_from_slice(&attribute.id);
        Some(key)
    }

    /// `FindUpgradeKey`: the upgrade of a `<category id>.<attribute id>` key.
    pub fn find_upgrade_key(&self, rules: &Rules, key: &[u8]) -> Option<EeTechCivUpgrade> {
        let dot = key.iter().position(|&b| b == b'.')?;
        let attribute = rules.civ_builder.attributes.iter().find(|a| a.id[..] == key[dot + 1..])?;
        let category = self.ids.iter().position(|id| id[..] == key[..dot])?;
        Some(((category as u32) << LEVEL_BITS) | (attribute.level as u32 & LEVEL_MASK))
    }

    /// Match an encoded display name using the file checksum's character count.
    pub fn match_file(&self, file: &[u8], name: &[u8], characters: u32, upgrades: &[u32]) -> (bool, i32) {
        let chars = if name.is_empty() { Vec::new() } else { character_bytes(name, characters) };
        self.matches_premade(file, &chars, upgrades)
    }

    /// `MatchesPremadeCivilization`: the premade civilization of a file (its name id, 0 when the file is none), and
    /// whether the checksum (the name's characters' first bytes, the legacy ids, their count) matches it.
    /// `name_characters`: the name's characters' first bytes as the C++ `UWideString::operator[]` reads them.
    pub fn matches_premade(
        &self,
        file: &[u8],
        name_characters: &[c_char],
        upgrades: &[EeTechCivUpgrade],
    ) -> (bool, i32) {
        let mut checksum = upgrades.len() as i32;
        for &c in name_characters {
            checksum = checksum.wrapping_add(c as i32);
        }
        for &u in upgrades {
            checksum = checksum.wrapping_add(to_legacy(u).1 as i32);
        }
        for c in &self.civilizations {
            if c_bytes(&c.mFileName) != file {
                continue;
            }
            return (c.mChecksum == checksum, c.mNameID);
        }
        (false, 0)
    }

    // -------------------------------------------------------------------------------------------- the powers

    /// `GetPower`: the record of a power id (powers start at 0x26); None when its slot is empty or holds another id.
    pub fn power(&self, id: i32) -> Option<&EeTechCivPower> {
        let index = (id as u32).wrapping_sub(POWER_FIRST as u32) as usize;
        self.powers.get(index).filter(|p| p.mID > 0 && p.mID == id)
    }
}

/// The bytes of a NUL-terminated fixed array.
pub fn c_bytes(field: &[c_char]) -> Vec<u8> {
    field.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect()
}

/// `MakeUpgrade`
pub fn make_upgrade(category: u32, index: u32) -> EeTechCivUpgrade {
    (category << LEVEL_BITS).wrapping_add(index & LEVEL_MASK)
}

/// `FromLegacy`: a (category << 6) | level id.
pub fn from_legacy(legacy: u32) -> EeTechCivUpgrade {
    ((legacy >> 6) << LEVEL_BITS) | (legacy & 0x3f)
}

/// `ToLegacy`: the legacy id and whether it fits.
pub fn to_legacy(upgrade: EeTechCivUpgrade) -> (bool, u32) {
    let category = upgrade >> LEVEL_BITS;
    let level = upgrade & LEVEL_MASK;
    (category < 0x400 && level < 0x40, (category << 6) | (level & 0x3f))
}

/// `LevelNameID`: the attribute's name, else the original's string of the level.
pub fn level_name_id(rules: &Rules, level: u32) -> i32 {
    match find_attribute(rules, level as i32) {
        Some(a) if a.name_id != 0 => a.name_id,
        _ if level <= 0x25 => (level as i32).wrapping_add(IDS_CIV_BONUS_BASE),
        _ => (level as i32).wrapping_add(IDS_CIV_POWER_BASE),
    }
}

/// `IsPowerLevel`: the level's attribute applies a power (without an attribute: the original's levels 0x26..).
pub fn is_power_level(rules: &Rules, level: u32) -> bool {
    match find_attribute(rules, level as i32) {
        None => level >= 0x26,
        Some(a) => a.applies.iter().any(|p| p.stat == K_CIV_STAT_POWER),
    }
}

/// `PowerLevel`: the level of the attribute that applies a power id (the id itself without one).
pub fn power_level(rules: &Rules, power_id: u32) -> u32 {
    for a in &rules.civ_builder.attributes {
        for p in &a.applies {
            if p.stat == K_CIV_STAT_POWER && p.power.wrapping_add(POWER_FIRST) as u32 == power_id {
                return a.level as u32;
            }
        }
    }
    power_id
}

/// The power ids a level's attribute applies (`HasPower`'s test, `ApplyUpgradeLevel`'s first power).
pub fn level_powers(rules: &Rules, level: u32) -> impl Iterator<Item = i32> + '_ {
    find_attribute(rules, level as i32)
        .into_iter()
        .flat_map(|a| a.applies.iter())
        .filter(|p| p.stat == K_CIV_STAT_POWER)
        .map(|p| p.power.wrapping_add(POWER_FIRST))
}

/// `HasPower`: a purchased upgrade's attribute applies the power.
pub fn has_power(rules: &Rules, purchased: &[EeTechCivUpgrade], id: i32) -> bool {
    purchased.iter().any(|&u| level_powers(rules, u & LEVEL_MASK).any(|p| p == id))
}

// ------------------------------------------------------------------------------------------------ the public API

/// The three independently loaded civilization databases.
pub enum CivDatabase {
    Categories { powers_cost: i32, builder: Box<CivBuilderRules> },
    Premade,
    Powers,
}

impl CivDatabase {
    /// Copy only the builder rules so that the rules lock is released
    /// before looking up the powers already loaded in the destination.
    pub fn categories(powers_cost: i32) -> Self {
        Self::Categories { powers_cost, builder: Box::new(rules().civ_builder.clone()) }
    }

    /// The file read and the cost query finish before we mutate the destination tables.
    pub fn install(self, store: &mut super::store::TechStore, bytes: &[u8]) -> i32 {
        let tables = store.civ_mut();
        match self {
            Self::Categories { powers_cost, builder } => tables.load(bytes, &builder, powers_cost),
            Self::Premade => tables.load_premade(bytes),
            Self::Powers => tables.load_powers(bytes),
        }
    }
}

/// `mCategoryCount`
#[cfg(test)]
pub fn ee_tech_civ_category_count() -> u32 {
    catalog().category_count()
}

/// `CountInCategory`: the upgrades of `list` in `upgrade`'s category.
pub fn ee_tech_civ_count_in_category(upgrade: EeTechCivUpgrade, list: &[EeTechCivUpgrade]) -> i32 {
    list.iter().filter(|&&u| u >> LEVEL_BITS == upgrade >> LEVEL_BITS).count() as i32
}

/// The fields shared by upgrade simulation and pricing. Keep these values
/// together when a host call must run after releasing the tables.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct UpgradeInfo {
    pub name_id: i32,
    pub step: i32,
    pub level: EeTechCivLevel,
}

impl CivTables {
    pub(crate) fn upgrade_info(&self, category: u32, index: u32) -> Option<UpgradeInfo> {
        let row = self.category(category)?;
        Some(UpgradeInfo { name_id: row.mNameID, step: row.mCost, level: self.category_level(category, index)? })
    }

    pub fn premade_civilizations(&self) -> &[EeTechCivEntry] {
        &self.civilizations
    }
}

pub(crate) fn upgrade_info(category: u32, index: u32) -> Option<UpgradeInfo> {
    catalog().upgrade_info(category, index)
}

/// Snapshot the category and its ordered set before any class callbacks.
/// A known category with no set still applies successfully to zero classes.
pub struct UpgradeTargets {
    pub value: f32,
    pub unit_types: Vec<u32>,
    pub(super) effect: LevelEffect,
}

/// A power takes precedence over all other attributes, even if its database
/// row is unavailable. Resolve the row once for the whole class set.
pub(super) enum LevelEffect {
    Power(Option<EeTechCivPower>),
    Stats { changes: Vec<CivApply>, sight: bool },
}

impl LevelEffect {
    pub(super) fn resolve(tables: &CivTables, changes: Vec<CivApply>) -> Self {
        if let Some(change) = changes.iter().find(|c| c.stat == K_CIV_STAT_POWER) {
            return Self::Power(tables.power(change.power.wrapping_add(POWER_FIRST)).copied());
        }
        let sight = changes.iter().any(|c| c.stat == K_CIV_STAT_LINE_OF_SIGHT);
        Self::Stats { changes, sight }
    }
}

/// One application and its optional capture share the same category and unit set.
/// Failed lookups are also recorded, with an empty target list.
pub struct UpgradePlan {
    pub(super) index: u32,
    pub(super) targets: Option<UpgradeTargets>,
    pub capture: Option<super::capture_rec::CivilizationFiles>,
}

impl UpgradePlan {
    pub fn in_world(world: &crate::World, upgrade: EeTechCivUpgrade) -> Self {
        let changes =
            find_attribute(&rules(), (upgrade & LEVEL_MASK) as i32).map(|a| a.applies.clone()).unwrap_or_default();
        let tables = &world.tech().civ;
        let targets = tables.category(upgrade >> LEVEL_BITS).and_then(|category| {
            let level = tables.lookup_level(upgrade)?;
            let unit_types = crate::app::unit_sets::unit_types_in(world, category.mUnitSet as u32 as usize);
            Some(UpgradeTargets { value: level.mValue, unit_types, effect: LevelEffect::resolve(tables, changes) })
        });
        Self {
            index: upgrade & LEVEL_MASK,
            targets,
            capture: world.shared.recording.active().then(|| super::capture_rec::CivilizationFiles::from_world(world)),
        }
    }

    pub fn prepare(upgrade: EeTechCivUpgrade) -> Self {
        // Rules and database tables are immutable during play. Release both
        // guards before calling the class, sight and research services.
        super::store::with(|_, world| Self::in_world(world, upgrade))
    }

    pub fn unit_types(&self) -> &[u32] {
        self.targets.as_ref().map_or(&[], |targets| &targets.unit_types)
    }
}

/// `GetCategoryLevel`: false for an unknown category.
#[cfg(test)]
pub fn ee_tech_civ_category_level(category: u32, index: u32, value: &mut f32, bonus: &mut f32) -> bool {
    let Some(UpgradeInfo { level, .. }) = upgrade_info(category, index) else {
        return false;
    };
    *value = level.mValue;
    *bonus = level.mBonus;
    true
}

/// `LevelNameID`
pub fn ee_tech_civ_level_name_id(level: u32) -> i32 {
    level_name_id(&rules(), level)
}

/// `IsPowerLevel`
pub fn ee_tech_civ_is_power_level(level: u32) -> bool {
    is_power_level(&rules(), level)
}

/// `PowerLevel`
pub fn ee_tech_civ_power_level(power_id: u32) -> u32 {
    power_level(&rules(), power_id)
}

/// The first bytes of a text's first `characters` characters (`UWideString::operator[]` over `GetLength()`).
pub fn character_bytes(text: &[u8], characters: u32) -> Vec<c_char> {
    let text = &text[..text.iter().position(|&b| b == 0).unwrap_or(text.len())];
    let mut out = Vec::with_capacity(characters as usize);
    let mut at = 0;
    for _ in 0..characters {
        out.push(text.get(at).copied().unwrap_or(0) as c_char);
        at = ee_base::plat_core::utf8::next(text, at);
    }
    out
}

/// A snapshot in index order, so callers can resolve strings and files after
/// releasing the World borrow, even when the catalog is reloaded.
pub fn premade_civilizations() -> Vec<EeTechCivEntry> {
    catalog().civilizations.clone()
}

/// The number of eras (`mEraNameIDs`).
#[cfg(test)]
pub fn ee_tech_civ_era_count() -> u32 {
    catalog().eras.len() as u32
}

/// `HasPower` over the player's purchased upgrades.
pub fn ee_tech_civ_has_power(purchased: &[EeTechCivUpgrade], id: i32) -> bool {
    has_power(&rules(), purchased, id)
}
