//! The database's tables of game objects (were the `static std::vector<T*>` members of EETerrainTable.cpp's classes:
//! `EETerrainTable::sTable`, `sCliffTable`, `EEAnimal::sTable`, `EETerrainColorTable::sTable`, and
//! `EEButtonObject::sTable`; and EEDataPreLoading.cpp's `gMediaTable` and `gSoundObjects`).

use std::ffi::c_void;
use std::sync::RwLock;

/// A table of object pointers owned by Rust (stored as opaque addresses so `ee_data` stays 100% safe).
pub struct EeDbPtrTable(RwLock<Vec<usize>>);

impl EeDbPtrTable {
    pub const fn new() -> EeDbPtrTable {
        EeDbPtrTable(RwLock::new(Vec::new()))
    }

    /// `resize(n, NULL)`: new elements null, the storage kept when it shrinks.
    pub fn resize(&self, n: usize) {
        self.0.write().unwrap().resize(n, 0);
    }

    pub fn len(&self) -> usize {
        self.0.read().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.read().unwrap().is_empty()
    }

    /// The element `i` (null past the table).
    pub fn at(&self, i: usize) -> *mut c_void {
        self.0.read().unwrap().get(i).copied().unwrap_or(0) as *mut c_void
    }

    /// Sets the element `i` (a no-op past the table).
    pub fn set(&self, i: usize, p: *mut c_void) {
        let mut v = self.0.write().unwrap();
        if i < v.len() {
            v[i] = p as usize;
        }
    }

    /// Snapshot of all pointers in the table.
    pub fn snapshot(&self) -> Vec<*mut c_void> {
        self.0.read().unwrap().iter().map(|&p| p as *mut c_void).collect()
    }
}

impl Default for EeDbPtrTable {
    fn default() -> Self {
        Self::new()
    }
}

static TERRAINS: EeDbPtrTable = EeDbPtrTable::new();
static CLIFF_TERRAINS: EeDbPtrTable = EeDbPtrTable::new();
static ANIMALS: EeDbPtrTable = EeDbPtrTable::new();
static ANIMAL_UNIT_TYPES: RwLock<Vec<i32>> = RwLock::new(Vec::new());
static TERRAIN_COLORS: EeDbPtrTable = EeDbPtrTable::new();
static BUTTONS: EeDbPtrTable = EeDbPtrTable::new();
static MEDIA: EeDbPtrTable = EeDbPtrTable::new();
static SOUNDS: EeDbPtrTable = EeDbPtrTable::new();

/// Records the `mUnitType` of animal slot `i` (used by `ee_data_animal_find`).
pub fn set_animal_unit_type(i: usize, unit_type: i32) {
    let mut v = ANIMAL_UNIT_TYPES.write().unwrap();
    if v.len() <= i {
        v.resize(i + 1, -1);
    }
    v[i] = unit_type;
}

/// Resizes the animal unit-type mirror alongside `animals().resize(n)`.
pub fn resize_animal_unit_types(n: usize) {
    ANIMAL_UNIT_TYPES.write().unwrap().resize(n, -1);
}

/// `EEAnimal::Find`: the last animal type of a unit type, or null.
pub fn find_animal(unit_type: i32) -> *mut c_void {
    let ptrs = ANIMALS.0.read().unwrap();
    let types = ANIMAL_UNIT_TYPES.read().unwrap();
    let n = ptrs.len().min(types.len());
    (0..n)
        .rev()
        .find(|&i| ptrs[i] != 0 && types[i] == unit_type)
        .map_or(std::ptr::null_mut(), |i| ptrs[i] as *mut c_void)
}

/// `EETerrainTable::sTable` (db\dbterrain.dat's terrains by index).
pub fn terrains() -> &'static EeDbPtrTable {
    &TERRAINS
}

/// `EETerrainTable::sCliffTable` (db\dbcliffterrain.dat's cliff terrains).
pub fn cliff_terrains() -> &'static EeDbPtrTable {
    &CLIFF_TERRAINS
}

/// `EEAnimal::sTable` (db\dbanimals.dat's animal types).
pub fn animals() -> &'static EeDbPtrTable {
    &ANIMALS
}

/// `EETerrainColorTable::sTable` (the colour palette's entries).
pub fn terrain_colors() -> &'static EeDbPtrTable {
    &TERRAIN_COLORS
}

/// `EEButtonObject::sTable` (db\dbbuttons.dat's button images by index).
pub fn buttons() -> &'static EeDbPtrTable {
    &BUTTONS
}

/// `gMediaTable` (db\dbgraphics.dat's graphic objects by media index, `EEMedia*`s: `EEMedia::Get`).
pub fn media() -> &'static EeDbPtrTable {
    &MEDIA
}

/// `gSoundObjects` (db\dbsounds.dat's sounds by index: `EESoundObject::Get`).
pub fn sounds() -> &'static EeDbPtrTable {
    &SOUNDS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_grows_sets_and_shrinks() {
        let t = EeDbPtrTable::new();
        assert!(t.at(0).is_null());
        t.resize(3);
        let mut x = 5u8;
        t.set(1, &mut x as *mut u8 as *mut c_void);
        assert_eq!(t.len(), 3);
        assert!(t.at(0).is_null() && !t.at(1).is_null() && t.at(3).is_null());
        t.resize(0);
        assert!(t.is_empty());
    }
}
