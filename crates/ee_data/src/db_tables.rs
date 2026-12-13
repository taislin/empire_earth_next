//! The database's tables of game objects (were the `static std::vector<T*>` members of EETerrainTable.cpp's classes:
//! `EETerrainTable::sTable`, `sCliffTable`, `EEAnimal::sTable`, `EETerrainColorTable::sTable`, and
//! `EEButtonObject::sTable`; and EEDataPreLoading.cpp's `gMediaTable`).

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::RwLock;

/// A table of object pointers owned by Rust (stored as opaque addresses so `ee_data` stays 100% safe), with an index
/// of the addresses it holds ([`EeDbPtrTable::contains`] without a scan).
pub struct EeDbPtrTable(RwLock<PtrTable>);

struct PtrTable {
    items: Vec<usize>,
    /// each non-null address in `items` and how many slots hold it
    held: BTreeMap<usize, u32>,
}

impl PtrTable {
    fn hold(&mut self, p: usize) {
        if p != 0 {
            *self.held.entry(p).or_insert(0) += 1;
        }
    }
    fn release(&mut self, p: usize) {
        if let Some(n) = self.held.get_mut(&p) {
            *n -= 1;
            if *n == 0 {
                self.held.remove(&p);
            }
        }
    }
}

impl EeDbPtrTable {
    pub const fn new() -> EeDbPtrTable {
        EeDbPtrTable(RwLock::new(PtrTable { items: Vec::new(), held: BTreeMap::new() }))
    }

    /// `resize(n, NULL)`: new elements null, the storage kept when it shrinks.
    pub fn resize(&self, n: usize) {
        let mut t = self.0.write().unwrap();
        while t.items.len() > n {
            let p = t.items.pop().unwrap_or(0);
            t.release(p);
        }
        t.items.resize(n, 0);
    }

    pub fn len(&self) -> usize {
        self.0.read().unwrap().items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.read().unwrap().items.is_empty()
    }

    /// The element `i` (null past the table).
    pub fn at(&self, i: usize) -> *mut c_void {
        self.0.read().unwrap().items.get(i).copied().unwrap_or(0) as *mut c_void
    }

    /// Whether some element is the object whose handle (address) is `handle` (never for 0).
    pub fn contains(&self, handle: u64) -> bool {
        handle != 0 && self.0.read().unwrap().held.contains_key(&(handle as usize))
    }

    /// Sets the element `i` (a no-op past the table).
    pub fn set(&self, i: usize, p: *mut c_void) {
        let mut t = self.0.write().unwrap();
        if let Some(&old) = t.items.get(i) {
            t.release(old);
            t.items[i] = p as usize;
            t.hold(p as usize);
        }
    }

    /// Snapshot of all pointers in the table.
    pub fn snapshot(&self) -> Vec<*mut c_void> {
        self.0.read().unwrap().items.iter().map(|&p| p as *mut c_void).collect()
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
static ANIMAL_UNIT_TYPES: RwLock<Vec<(i32, i32)>> = RwLock::new(Vec::new());
static TERRAIN_COLORS: EeDbPtrTable = EeDbPtrTable::new();
static BUTTONS: EeDbPtrTable = EeDbPtrTable::new();
static MEDIA: EeDbPtrTable = EeDbPtrTable::new();

/// Records the `mUnitType` and `mAnimalID` of animal slot `i` (used by `ee_data_animal_find`).
pub fn set_animal_unit_type(i: usize, fields: &crate::tables::EeDataAnimalFields) {
    let mut v = ANIMAL_UNIT_TYPES.write().unwrap();
    if v.len() <= i {
        v.resize(i + 1, (-1, 0));
    }
    v[i] = (fields.mUnitType, fields.mAnimalID);
}

/// Resizes the animal unit-type mirror alongside `animals().resize(n)`.
pub fn resize_animal_unit_types(n: usize) {
    ANIMAL_UNIT_TYPES.write().unwrap().resize(n, (-1, 0));
}

/// `EEAnimal::Find`: the last animal type of a unit type, or null.
pub fn find_animal(unit_type: i32) -> *mut c_void {
    animal_entry(unit_type).map_or(std::ptr::null_mut(), |(addr, _)| addr as *mut c_void)
}

/// Resolve the same last matching animal without exposing its allocation.
pub fn find_animal_id(unit_type: i32) -> Option<i32> {
    animal_entry(unit_type).map(|(_, id)| id)
}

fn animal_entry(unit_type: i32) -> Option<(usize, i32)> {
    let ptrs = &ANIMALS.0.read().unwrap().items;
    let types = ANIMAL_UNIT_TYPES.read().unwrap();
    last_animal(unit_type, ptrs, &types)
}

fn last_animal(unit_type: i32, ptrs: &[usize], types: &[(i32, i32)]) -> Option<(usize, i32)> {
    ptrs.iter()
        .copied()
        .zip(types.iter().copied())
        .rev()
        .find_map(|(addr, (ty, id))| (addr != 0 && ty == unit_type).then_some((addr, id)))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_loaded_matching_animal_retains_its_record_id() {
        let slots = [1, 2, 0, 4];
        let metadata = [(7, 10), (7, 0), (7, 30), (8, 40)];
        assert_eq!(last_animal(7, &slots, &metadata), Some((2, 0)));
        assert_eq!(last_animal(7, &slots, &metadata[..1]), Some((1, 10)));
        assert_eq!(last_animal(9, &slots, &metadata), None);
    }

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

    #[test]
    fn the_index_follows_sets_and_shrinks() {
        let t = EeDbPtrTable::new();
        let (x, y) = (0x10u64, 0x20u64);
        let at = |h: u64| std::ptr::without_provenance_mut::<u8>(h as usize).cast();
        t.resize(3);
        t.set(0, at(x));
        t.set(2, at(x));
        assert!(t.contains(x) && !t.contains(y) && !t.contains(0));
        t.set(0, at(y));
        assert!(t.contains(x) && t.contains(y), "slot 2 still holds x");
        t.resize(1);
        assert!(!t.contains(x) && t.contains(y));
    }
}
