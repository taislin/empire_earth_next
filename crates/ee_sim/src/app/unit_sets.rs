//! The database's unit sets whole (`EEUnitSet`, `EEUnitSetManager`, `gUnitSetManager`; db\dbunitset; was
//! EEUnitSet.cpp and EEUnitSetManager.cpp, the game's leaves round 2). A set holds unit families and unit types and
//! may name an included and an excluded set; `Contains` is the test the effects, the calamities, the civilization
//! builder, the tech tree and the scenario editor ask. The C++ classes are inline readers (ee/EEUnitSetManager.h): an
//! `EEUnitSet*` is this module's set, boxed (its address is stable until the table is cleared).

use crate::world::unit_class::UnitClassTable;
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
pub struct UnitSetTable {
    sets: UnitSets,
    links: Vec<(i32, i32)>,
}

/// The family of unit type `t`'s class (`gUnitClassTable[t]->mFamily`).
#[cfg(not(test))]
fn family_of_in(classes: &UnitClassTable, t: u32) -> Option<u32> {
    u16::try_from(t).ok().and_then(|i| classes.get(crate::ids::ClassId::new(i))).map(|c| c.fields.mFamily)
}

#[cfg(test)]
fn family_of_in(_classes: &UnitClassTable, t: u32) -> Option<u32> {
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
    let table = &mut w.unit_classes_mut().unit_sets;
    table.sets.clear();
    table.links.clear();
}

fn load_db_record_in(w: &mut crate::World, r: &DbUnitSet) {
    let classes = w.unit_classes_mut();
    append(&mut classes.unit_sets, r, classes.damage.rows() as u32);
}

fn append(t: &mut UnitSetTable, r: &DbUnitSet, families: u32) {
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
    let table = &mut w.unit_classes_mut().unit_sets;
    let links = std::mem::take(&mut table.links);
    link(&mut table.sets, &links);
}

pub struct ReplaceSets<'a>(pub &'a [DbUnitSet]);

impl ReplaceSets<'_> {
    pub fn apply_in(self, world: &mut crate::World) -> UnitSetTable {
        let classes = world.unit_classes_mut();
        let families = classes.damage.rows() as u32;
        let mut table = UnitSetTable::default();
        table.sets.reserve(self.0.len());
        table.links.reserve(self.0.len());
        for record in self.0 {
            append(&mut table, record, families);
        }
        link(&mut table.sets, &std::mem::take(&mut table.links));
        std::mem::replace(&mut classes.unit_sets, table)
    }
}

#[cfg(test)]
pub(crate) fn replace_records(records: &[DbUnitSet]) {
    drop(crate::world::game_hooks::with_world_mut(|world| ReplaceSets(records).apply_in(world)));
}

/// Number of slots in the supplied world, including unused records.
pub fn count_in(w: &crate::World) -> usize {
    w.unit_classes().unit_sets.sets.len()
}

/// A live slot has an ID of index + 1, never the set address. Zero denotes no set.
pub fn set_handle_in(w: &crate::World, index: usize) -> u64 {
    match w.unit_classes().unit_sets.sets.get(index) {
        Some(Some(_)) => index as u64 + 1,
        _ => 0,
    }
}

/// The table index of a [`set_handle_in`] (None for 0).
fn handle_index(handle: u64) -> Option<usize> {
    (handle as usize).checked_sub(1)
}

/// Check a set handle in the supplied world. The null handle contains no units.
pub fn contains_handle_in(w: &crate::World, handle: u64, unit_type: u32) -> bool {
    handle_index(handle).is_some_and(|index| contains_in(w, index, unit_type))
}

/// The next member of a live set in this world, or zero at the end.
pub fn next_in_handle_in(w: &crate::World, handle: u64, after: u32) -> u32 {
    handle_index(handle).map_or(0, |index| next_type_in(w, index, after))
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
    w.unit_classes()
        .unit_sets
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

fn set_in(w: &crate::World, index: usize) -> Option<&EeUnitSet> {
    w.unit_classes().unit_sets.sets.get(index).and_then(|s| s.as_deref())
}

/// Class creation derives several flags from the same class family.
impl UnitClassTable {
    pub(crate) fn set_membership(&self, unit_type: u32) -> impl Fn(usize) -> bool + '_ {
        let family = family_of_in(self, unit_type);
        move |index| contains(&self.unit_sets.sets, index, unit_type, &|_| family)
    }
}

/// The first enabled set wins, even when its multiplier is zero.
pub(crate) fn variant_factor(classes: &UnitClassTable, unit_type: u32, sets: &[i32; 10], factors: &[f32; 10]) -> f32 {
    if !sets.iter().any(|&id| id > 0) {
        return 0.0;
    }
    let member = classes.set_membership(unit_type);
    sets.iter().position(|&index| index > 0 && member(index as usize)).map_or(0.0, |i| factors[i])
}

/// Each linked set tests the same family. Resolve it once per queried type.
pub fn contains_in(w: &crate::World, index: usize, unit_type: u32) -> bool {
    w.unit_classes().set_membership(unit_type)(index)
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
    fn null_and_stale_units_test_type_zero_in_the_same_world() {
        use crate::units::UnitMembership;
        let mut world = crate::World::new();
        load_db_record_in(&mut world, &record(1, &[], &[12], 0, 0));
        load_db_record_in(&mut world, &record(2, &[], &[], 0, 0));
        let id = crate::ids::ClassId::new(12);
        let mut class = crate::world::UnitClass::new();
        class.fields.mUnitType = 12;
        world.unit_classes_mut().insert(id, class);
        let (uid, unit) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        world.units_mut().get_mut(uid).unwrap().unit.mUnitClass = Some(id);
        assert!(UnitMembership { unit, index: 0 }.resolve(&world));
        let removed = world.units_mut().remove(uid).unwrap();
        for unit in [0, unit] {
            assert!(!UnitMembership { unit, index: 0 }.resolve(&world));
            assert!(UnitMembership { unit, index: 1 }.resolve(&world));
        }
        drop(removed);
    }

    #[test]
    fn replacing_sets_and_reallocating_class_slots_are_independent() {
        let mut world = crate::World::new();
        load_db_record_in(&mut world, &record(1, &[], &[12], 0, 0));
        world.unit_classes_mut().assign_slots(19);
        assert!(contains_in(&world, 0, 12));
        world.clear_unit_classes();
        assert_eq!(count_in(&world), 1);
        assert_eq!(count_in(&crate::World::new()), 0);
        let id = crate::ids::ClassId::new(12);
        let handle = world.unit_classes_mut().insert(id, crate::world::UnitClass::new());
        clear_in(&mut world);
        assert!(!contains_in(&world, 0, 12));
        assert_eq!(world.class(id).unwrap().as_handle(), handle);
    }

    #[test]
    fn replacing_linked_sets_does_not_reset_the_damage_table_or_class_slots() {
        use crate::combat::{damage_table::DamageTables, DAMAGE_COLUMNS};
        let mut world = crate::World::new();
        let id = crate::ids::ClassId::new(12);
        let handle = world.unit_classes_mut().insert(id, crate::world::UnitClass::new());
        let rows = [[100; DAMAGE_COLUMNS]; 2];
        DamageTables::build(&rows, 0.01, 0.5, 2.0).apply_in(&mut world);
        let records = [record(1, &[], &[], 1, 0), record(2, &[], &[12], 0, 0)];
        ReplaceSets(&records).apply_in(&mut world);
        assert!(contains_in(&world, 0, 12));
        assert_eq!(world.unit_classes().damage_factor(1, 0), 1.0);
        assert!(!contains_in(&world, 0, 14));
        DamageTables::default().apply_in(&mut world);
        assert!(contains_in(&world, 0, 12));
        let old = ReplaceSets(&[]).apply_in(&mut world);
        assert_eq!(old.sets.len(), 2);
        assert!(old.links.is_empty());
        assert_eq!(count_in(&world), 0);
        assert_eq!(world.class(id).unwrap().as_handle(), handle);
    }

    #[test]
    fn variant_ignores_disabled_slots_and_uses_the_first_matching_factor() {
        let mut world = crate::World::new();
        ReplaceSets(&[
            record(1, &[], &[12], 0, 0),
            record(2, &[], &[14], 0, 0),
            record(3, &[], &[12], 0, 0),
            record(4, &[], &[12], 0, 0),
        ])
        .apply_in(&mut world);
        let sets = [0, -1, 1, 99, 2, 3, 0, 0, 0, 0];
        let mut factors = [9.0; 10];
        factors[4] = -0.0;
        assert_eq!(variant_factor(world.unit_classes(), 12, &sets, &factors).to_bits(), (-0.0f32).to_bits());
        factors[4] = 1.75;
        assert_eq!(variant_factor(world.unit_classes(), 12, &sets, &factors), 1.75);
        assert_eq!(variant_factor(world.unit_classes(), 13, &sets, &factors), 0.0);
        assert_eq!(variant_factor(world.unit_classes(), 14, &sets, &factors), 9.0);
    }

    #[test]
    fn the_table_loads_links_and_walks() {
        replace_records(&[record(1, &[], &[12, 14], 0, 0), record(0, &[], &[], 0, 0), record(3, &[], &[13], 0, 0)]);
        assert_eq!(crate::world::game_hooks::with_world(count_in), 3);
        let s = crate::world::game_hooks::with_world(|w| {
            assert_eq!((set_handle_in(w, 1), set_handle_in(w, 7)), (0, 0));
            let s = set_handle_in(w, 0);
            assert_eq!(s, 1, "an id, not an address");
            assert!(contains_handle_in(w, s, 12) && !contains_handle_in(w, s, 13) && !contains_handle_in(w, 0, 12));
            assert_eq!(unit_types_in(w, 0), [12, 14]);
            assert!(unit_types_in(w, 1).is_empty());
            s
        });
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
        assert_eq!(unit_types_in(&w, 0), [12, 14]);
        assert_eq!(unit_types_in(&w, 0).into_iter().take(1).collect::<Vec<_>>(), [12]);
        assert_eq!(unit_types_in(&w, 1).len(), 0);
        assert_eq!(unit_types_in(&w, 7).len(), 0);
        assert!(!contains_in(&w, 1, 12), "an unused slot holds nothing");
        assert_eq!(ee_unit_sets_record_size(), 184);
        replace_records(&[]);
        assert_eq!(crate::world::game_hooks::with_world(count_in), 0);
    }
}
