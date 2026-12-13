//! The database's unit sets whole (`EEUnitSet`, `EEUnitSetManager`, `gUnitSetManager`; db\dbunitset; was
//! EEUnitSet.cpp and EEUnitSetManager.cpp, the game's leaves round 2). A set holds unit families and unit types and
//! may name an included and an excluded set; `Contains` is the test the effects, the calamities, the civilization
//! builder, the tech tree and the scenario editor ask. The C++ classes are inline readers (ee/EEUnitSetManager.h): an
//! `EEUnitSet*` is this module's set, boxed (its address is stable until the table is cleared).

use std::collections::BTreeSet;

/// One record of dbunitset (`EEUnitSetRecord`, 184 bytes: tools/eedata reads its layout here, overlay.py).
#[repr(C)]
#[derive(Clone, Copy)]
#[allow(non_snake_case)]
pub struct DbUnitSet {
    pub mName: [u8; 0x68],
    /// 0 or less: no set at this index
    pub mID: i32,
    /// unit families (all eight are added; the valid ones kept)
    pub mFamilies: [u32; 8],
    /// unit types (only the positive ones are added)
    pub mUnitTypes: [i32; 8],
    /// the index of the included set, of the excluded set (0: none)
    pub mIncludedSet: i32,
    pub mExcludedSet: i32,
    pub mShowInEditor: u8,
}

const _: () = assert!(std::mem::size_of::<DbUnitSet>() == 184);

impl Default for DbUnitSet {
    fn default() -> Self {
        Self {
            mName: [0; 0x68],
            mID: 0,
            mFamilies: [0; 8],
            mUnitTypes: [0; 8],
            mIncludedSet: 0,
            mExcludedSet: 0,
            mShowInEditor: 0,
        }
    }
}

impl DbUnitSet {
    pub fn from_le_bytes(bytes: &[u8]) -> Self {
        assert!(bytes.len() >= std::mem::size_of::<Self>(), "a dbunitset record");
        let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        let i32_at = |o: usize| i32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        let mut r = Self::default();
        r.mName.copy_from_slice(&bytes[0..0x68]);
        r.mID = i32_at(0x68);
        for i in 0..8 {
            r.mFamilies[i] = u32_at(0x6c + i * 4);
            r.mUnitTypes[i] = i32_at(0x8c + i * 4);
        }
        r.mIncludedSet = i32_at(0xac);
        r.mExcludedSet = i32_at(0xb0);
        r.mShowInEditor = bytes[0xb4];
        r
    }
}

/// A unit set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EeUnitSet {
    pub families: BTreeSet<u32>,
    pub types: BTreeSet<u32>,
    /// the name's bytes and a NUL (`GetName`)
    pub name: Vec<u8>,
    /// indexes into the table (0: none)
    pub included: usize,
    pub excluded: usize,
    pub has_families: bool,
    pub show_in_editor: bool,
    /// its own index in the table
    pub index: usize,
}

impl EeUnitSet {
    /// A set from its record (`family_count`: the rows of dbfamily; a family must be below it).
    pub fn from_record(r: &DbUnitSet, family_count: u32) -> EeUnitSet {
        let mut s = EeUnitSet::default();
        let len = r.mName.iter().position(|&b| b == 0).unwrap_or(r.mName.len());
        s.name = r.mName[..len].to_vec();
        s.name.push(0);
        s.show_in_editor = r.mShowInEditor != 0;
        for &f in &r.mFamilies {
            // AddFamily: 1 .. the family count - 1
            if f > 0 && f < family_count {
                s.families.insert(f);
                s.has_families = true;
            }
        }
        for &t in &r.mUnitTypes {
            if t > 0 {
                s.types.insert(t as u32);
            }
        }
        s
    }

    /// `IsEmpty`: no families and no unit types.
    pub fn is_empty(&self) -> bool {
        self.families.is_empty() && self.types.is_empty()
    }
}

/// The table (`gUnitSetManager.mSets`; None: an unused record's empty slot).
pub type UnitSets = Vec<Option<Box<EeUnitSet>>>;

/// `EEUnitSet::Contains(type)` of set `index`: a family set holds the types of its families but its listed ones, a
/// type set its listed types; an included set adds its own, an excluded set's are never in it; a set with nothing
/// (no families, types or included set) holds every type. `family` is the unit type's class's family (None: no
/// class, as the C++'s NULL class).
pub fn contains(sets: &UnitSets, index: usize, unit_type: u32, family: &dyn Fn(u32) -> Option<u32>) -> bool {
    let Some(Some(s)) = sets.get(index) else { return false };
    let mut allowed;
    if s.families.is_empty() && s.types.is_empty() && s.included == 0 {
        allowed = true;
    } else {
        allowed = false;
        if let Some(f) = family(unit_type) {
            let in_family = s.families.contains(&f);
            let listed = s.types.contains(&unit_type);
            allowed = if s.has_families { in_family && !listed } else { listed };
        }
        if !allowed && s.included != 0 && contains(sets, s.included, unit_type, family) {
            allowed = true;
        }
    }
    allowed && !(s.excluded != 0 && contains(sets, s.excluded, unit_type, family))
}

/// `Load`'s links: each set's included and excluded set by its record's indexes (in the table, else none).
pub fn link(sets: &mut UnitSets, links: &[(i32, i32)]) {
    let n = sets.len() as i32;
    for (i, &(inc, exc)) in links.iter().enumerate() {
        if let Some(Some(s)) = sets.get_mut(i) {
            if inc > 0 && inc < n {
                s.included = inc as usize;
            }
            if exc > 0 && exc < n {
                s.excluded = exc as usize;
            }
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct UnitSetTable {
    sets: UnitSets,
    links: Vec<(i32, i32)>,
}

/// The family of unit type `t`'s class (`gUnitClassTable[t]->mFamily`).
#[cfg(not(test))]
fn family_of_in(w: &crate::World, t: u32) -> Option<u32> {
    u16::try_from(t).ok().and_then(|i| w.class(crate::ids::ClassId::new(i))).map(|c| c.fields.mFamily)
}

#[cfg(test)]
fn family_of_in(_w: &crate::World, t: u32) -> Option<u32> {
    // the tests' classes: unit type t of family t / 10
    Some(t / 10)
}

/// `EEUnitClassCount()` (`gUnitClassTable.size()`).
#[cfg(not(test))]
fn class_count_in(w: &crate::World) -> u32 {
    w.class_count() as u32
}

#[cfg(test)]
fn class_count_in(_w: &crate::World) -> u32 {
    20
}

/// The size of a dbunitset record.
pub fn ee_unit_sets_record_size() -> usize {
    std::mem::size_of::<DbUnitSet>()
}

/// Clear all sets before loading a replacement table.
pub fn clear_in(w: &mut crate::World) {
    w.unit_sets.sets.clear();
    w.unit_sets.links.clear();
}

fn load_db_record_in(w: &mut crate::World, r: &DbUnitSet) {
    let families = w.damage_tables.as_ref().map_or(0, |t| t.rows() as u32);
    let t = &mut w.unit_sets;
    if r.mID > 0 {
        let mut set = EeUnitSet::from_record(r, families);
        set.index = t.sets.len();
        t.sets.push(Some(Box::new(set)));
        t.links.push((r.mIncludedSet, r.mExcludedSet));
    } else {
        t.sets.push(None);
        t.links.push((0, 0));
    }
}

/// Append one database row to an explicitly owned world.
pub fn load_record_in(w: &mut crate::World, bytes: &[u8]) {
    load_db_record_in(w, &DbUnitSet::from_le_bytes(bytes));
}

/// Resolve included and excluded sets only after all slots exist.
pub fn link_in(w: &mut crate::World) {
    let links = std::mem::take(&mut w.unit_sets.links);
    link(&mut w.unit_sets.sets, &links);
}

/// Publish a complete table in a single borrow. File reads have already finished.
pub fn replace_records(records: &[DbUnitSet]) {
    crate::world::game_hooks::with_world_mut(|world| {
        clear_in(world);
        for record in records {
            load_db_record_in(world, record);
        }
        link_in(world);
    });
}

/// [`ee_unit_sets_count`] operating directly on `w`.
pub fn count_in(w: &crate::World) -> usize {
    w.unit_sets.sets.len()
}

/// The set count (`GetSize`).
pub fn ee_unit_sets_count() -> usize {
    crate::world::game_hooks::with_world(count_in)
}

/// [`set_handle`] operating directly on `w`.
pub fn set_handle_in(w: &crate::World, index: usize) -> u64 {
    match w.unit_sets.sets.get(index) {
        Some(Some(_)) => index as u64 + 1,
        _ => 0,
    }
}

/// Set `index`'s handle (`GetSet(index)`, NULL past the end or for an unused record): an id, `index + 1` (0: none),
/// never the set's address, so no reader outlives the World borrow.
pub fn set_handle(index: usize) -> u64 {
    crate::world::game_hooks::with_world(|w| set_handle_in(w, index))
}

/// The table index of a [`set_handle`] (None for 0).
fn handle_index(handle: u64) -> Option<usize> {
    (handle as usize).checked_sub(1)
}

/// [`contains_handle`] operating directly on `w`.
pub fn contains_handle_in(w: &crate::World, handle: u64, unit_type: u32) -> bool {
    handle_index(handle).is_some_and(|index| contains_in(w, index, unit_type))
}

/// `EEUnitSet::Contains(type)` of a set [`set_handle`] (false for none).
pub fn contains_handle(handle: u64, unit_type: u32) -> bool {
    handle_index(handle).is_some_and(|index| ee_unit_sets_contains(index, unit_type))
}

/// The next member of a live set in this world, or zero at the end.
pub fn next_in_handle_in(w: &crate::World, handle: u64, after: u32) -> u32 {
    handle_index(handle).map_or(0, |index| next_type_in(w, index, after))
}

/// Collect the members once so scenario callbacks can enter the world freely.
pub(crate) fn members(handle: u64) -> impl Iterator<Item = u32> {
    handle_index(handle).into_iter().flat_map(unit_types)
}

/// Whether the slot is visible in the editor.
pub fn set_shown_in(w: &crate::World, index: usize) -> bool {
    set_in(w, index).is_some_and(|s| s.show_in_editor)
}

/// Name bytes including the terminating zero.
pub fn set_name_in(w: &crate::World, index: usize) -> Option<Vec<u8>> {
    set_in(w, index).map(|s| s.name.clone())
}

/// Display names and the original database slot numbers. Keep holes and
/// hidden rows out of the editor without renumbering subsequent sets.
pub fn editor_sets_in(w: &crate::World) -> Vec<(u32, Vec<u8>)> {
    w.unit_sets
        .sets
        .iter()
        .enumerate()
        .filter_map(|(index, row)| {
            let set = row.as_ref()?;
            if !set.show_in_editor {
                return None;
            }
            let name = set.name.strip_suffix(&[0]).unwrap_or(&set.name);
            Some((index as u32, name.to_vec()))
        })
        .collect()
}

pub fn editor_sets() -> Vec<(u32, Vec<u8>)> {
    crate::world::game_hooks::with_world(editor_sets_in)
}

fn set_in(w: &crate::World, index: usize) -> Option<&EeUnitSet> {
    w.unit_sets.sets.get(index).and_then(|s| s.as_deref())
}

/// [`ee_unit_sets_contains`] operating directly on `w`.
pub fn contains_in(w: &crate::World, index: usize, unit_type: u32) -> bool {
    contains(&w.unit_sets.sets, index, unit_type, &|t| family_of_in(w, t))
}

/// `EEUnitSetManager::Contains(type, set)`: false for no set at `index`.
pub fn ee_unit_sets_contains(index: usize, unit_type: u32) -> bool {
    crate::world::game_hooks::with_world(|w| contains_in(w, index, unit_type))
}

/// Whether the set has no families or types (also true for an unused slot).
pub fn is_empty_in(w: &crate::World, index: usize) -> bool {
    set_in(w, index).is_none_or(EeUnitSet::is_empty)
}

/// Next member in ascending order, excluding unit type zero.
pub fn next_type_in(w: &crate::World, index: usize, after: u32) -> u32 {
    let count = class_count_in(w);
    (after + 1..count).find(|&u| contains_in(w, index, u)).unwrap_or(0)
}

/// Collects all unit types held by set `index` in `w` in ascending order (empty when no set is at `index`).
pub fn unit_types_in(w: &crate::World, index: usize) -> Vec<u32> {
    if set_in(w, index).is_none() {
        return Vec::new();
    }
    let count = class_count_in(w);
    (1..count).filter(|&u| contains_in(w, index, u)).collect()
}

/// `EEUnitSetManager::ForEach(index, functor)`'s walk (units round 12; was the C++ loop): set `index`'s unit types
/// in order, none when there is no set at `index`.
pub fn unit_types(index: usize) -> impl Iterator<Item = u32> {
    crate::world::game_hooks::with_world(|w| unit_types_in(w, index)).into_iter()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: i32, families: &[u32], types: &[i32], inc: i32, exc: i32) -> DbUnitSet {
        let mut r = DbUnitSet { mID: id, mIncludedSet: inc, mExcludedSet: exc, ..DbUnitSet::default() };
        r.mName[..3].copy_from_slice(b"set");
        r.mFamilies[..families.len()].copy_from_slice(families);
        r.mUnitTypes[..types.len()].copy_from_slice(types);
        r
    }

    #[test]
    fn families_types_and_the_linked_sets() {
        let fam = |t: u32| (t != 0).then_some(t / 10);
        let mut sets: UnitSets = vec![
            None,
            // 1: families 2 and 3 but type 25; family 70 is past the 60 families
            Some(Box::new(EeUnitSet::from_record(&record(1, &[2, 3, 70], &[25], 0, 0), 60))),
            // 2: types 5 and 6, plus set 1, minus set 3
            Some(Box::new(EeUnitSet::from_record(&record(2, &[], &[5, 6, -1], 1, 3), 60))),
            // 3: type 31
            Some(Box::new(EeUnitSet::from_record(&record(3, &[], &[31], 0, 0), 60))),
            // 4: nothing: every type
            Some(Box::new(EeUnitSet::from_record(&record(4, &[], &[], 0, 0), 60))),
        ];
        link(&mut sets, &[(0, 0), (0, 0), (1, 3), (0, 0), (0, 9)]);
        let has = |i: usize, t: u32| contains(&sets, i, t, &fam);
        assert!(has(1, 21) && has(1, 39) && !has(1, 25) && !has(1, 71));
        assert!(has(2, 5) && has(2, 6) && !has(2, 7));
        assert!(has(2, 21), "through the included set");
        assert!(!has(2, 31) && !has(2, 25));
        assert!(has(2, 30) && !has(2, 31), "set 3 excludes 31 only");
        assert!(has(4, 999) && !has(0, 1) && !has(9, 1));
        assert!(!sets[1].as_ref().unwrap().families.contains(&70));
        assert_eq!(sets[1].as_ref().unwrap().name, b"set\0");
        assert!(sets[4].as_ref().unwrap().is_empty());
        assert_eq!(sets[4].as_ref().unwrap().excluded, 0, "a link past the table is none");
    }

    #[test]
    fn the_table_loads_links_and_walks() {
        replace_records(&[record(1, &[], &[12, 14], 0, 0), record(0, &[], &[], 0, 0), record(3, &[], &[13], 0, 0)]);
        assert_eq!(ee_unit_sets_count(), 3);
        assert_eq!((set_handle(1), set_handle(7)), (0, 0));
        let s = set_handle(0);
        assert_eq!(s, 1, "an id, not an address");
        assert!(contains_handle(s, 12) && !contains_handle(s, 13) && !contains_handle(0, 12));
        let snapshot: Vec<_> = members(s).collect();
        assert_eq!(snapshot, [12, 14]);
        assert_eq!(members(0).next(), None);
        let mut w = crate::World::new();
        load_db_record_in(&mut w, &record(1, &[], &[12, 14], 0, 0));
        load_db_record_in(&mut w, &record(0, &[], &[], 0, 0));
        let mut row = record(3, &[], &[13], 0, 0);
        row.mShowInEditor = 1;
        load_db_record_in(&mut w, &row);
        link_in(&mut w);
        assert_eq!(next_in_handle_in(&w, s, 0), 12);
        assert_eq!(next_in_handle_in(&w, s, 12), 14);
        assert_eq!(next_in_handle_in(&w, s, 14), 0);
        assert_eq!(set_name_in(&w, 0).as_deref(), Some(&b"set\0"[..]));
        assert_eq!(set_name_in(&w, 1), None);
        assert_eq!(editor_sets_in(&w), vec![(2, b"set".to_vec())]);
        // the walks: every type in order; an unused slot or no set has none
        assert_eq!(unit_types(0).collect::<Vec<_>>(), [12, 14]);
        assert_eq!(unit_types(0).take(1).collect::<Vec<_>>(), [12]);
        assert_eq!(unit_types(1).count(), 0);
        assert_eq!(unit_types(7).count(), 0);
        assert!(!ee_unit_sets_contains(1, 12), "an unused slot holds nothing");
        assert_eq!(ee_unit_sets_record_size(), 184);
        replace_records(&[]);
        assert_eq!(ee_unit_sets_count(), 0);
    }
}
