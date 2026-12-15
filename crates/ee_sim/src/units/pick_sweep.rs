//! TEST ONLY: the box selection's pick and the active groups' Fill test over every player's units (USPK and USFL
//! records; was C++, EEUnitStore.cpp's `EESelectPickSweep`, `EEFillSweep` and their captures; the units' behaviour
//! lane, round 2). EE-SIM runs both sweeps every five game minutes while the capture runs; the game's own picks and
//! fills write the same records (case 100) when the capture asks for them.

fn put(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// The USPK record: the case, the player's index, the ids, the picked ids.
pub fn pick_record(case: u32, player_index: i32, ids: &[u32], picked: &[u32]) -> Vec<u8> {
    let mut r = Vec::with_capacity(16 + 4 * (ids.len() + picked.len()));
    put(&mut r, case);
    put(&mut r, player_index as u32);
    put(&mut r, ids.len() as u32);
    ids.iter().for_each(|&i| put(&mut r, i));
    put(&mut r, picked.len() as u32);
    picked.iter().for_each(|&i| put(&mut r, i));
    r
}

/// The USFL record: the case, the player's index, the slot, the units' ids, the taken indices.
pub fn fill_record(case: u32, player_index: i32, slot: i64, ids: &[u32], taken: &[u32]) -> Vec<u8> {
    let mut r = Vec::with_capacity(20 + 4 * (ids.len() + taken.len()));
    put(&mut r, case);
    put(&mut r, player_index as u32);
    put(&mut r, slot as i32 as u32);
    put(&mut r, ids.len() as u32);
    ids.iter().for_each(|&i| put(&mut r, i));
    put(&mut r, taken.len() as u32);
    taken.iter().for_each(|&i| put(&mut r, i));
    r
}

/// The pick sweep's cases of a player (its list's ids `own`, the next player's `next`): 1 every unit in the list's
/// order; 2 reversed, then again; 3 ids that are not its units (the next player's (200 at most), its own ids plus one
/// (100 at most), none, 0), then its own; 4 the selections the game sends (63 ids at most).
pub fn pick_cases(own: &[u32], next: &[u32]) -> Vec<(u32, Vec<u32>)> {
    let mut cases = vec![(1, own.to_vec())];
    let mut twice: Vec<u32> = own.iter().rev().copied().collect();
    twice.extend_from_slice(own);
    cases.push((2, twice));
    let mut others: Vec<u32> = next.iter().take(200).copied().collect();
    others.extend(own.iter().take(100).map(|&i| i.wrapping_add(1)));
    others.push(u32::MAX);
    others.push(0);
    others.extend_from_slice(own);
    cases.push((3, others));
    for chunk in own.chunks(63) {
        cases.push((4, chunk.to_vec()));
    }
    cases
}

/// The fill sweep's cases of a player (its list's complex units' ids): every slot 0..5 and one past them, the list
/// in its order (1) and reversed (2).
pub fn fill_cases(own: &[u32]) -> Vec<(u32, i64, Vec<u32>)> {
    let reversed: Vec<u32> = own.iter().rev().copied().collect();
    let mut cases = Vec::new();
    for slot in 0..=6 {
        cases.push((1, slot, own.to_vec()));
        cases.push((2, slot, reversed.clone()));
    }
    cases
}

#[derive(Clone, Copy)]
enum Sweep {
    Pick,
    Fill,
}

/// The next player's slot remains part of each pick case, including an empty slot.
struct List {
    player: u64,
    index: i32,
    ids: Vec<u32>,
}

/// Process every case against the same unit store. Neither selection nor formation
/// queries call the game host, so they can share the borrowed store.
fn sweep_records(
    kind: Sweep,
    lists: &[Option<List>],
    store: &mut impl crate::units::store::UnitView,
    mut emit: impl FnMut(Vec<u8>),
) {
    for (slot, list) in lists.iter().enumerate() {
        let Some(list) = list else { continue };
        let mut result = Vec::new();
        match kind {
            Sweep::Pick => {
                let next = lists[(slot + 1) % lists.len()].as_ref().map_or(&[][..], |p| p.ids.as_slice());
                for (case, ids) in pick_cases(&list.ids, next) {
                    result.clear();
                    crate::units::select::select_pick(store, list.player, &ids, &mut result);
                    emit(pick_record(case, list.index, &ids, &result));
                }
            }
            Sweep::Fill => {
                for (case, formation, ids) in fill_cases(&list.ids) {
                    result.clear();
                    crate::units::group::fill_members(store, &ids, formation, &mut result);
                    emit(fill_record(case, list.index, formation, &ids, &result));
                }
            }
        }
    }
}

use crate::world::view::WorldView;

pub(super) const PICK_TAG: u32 = u32::from_le_bytes(*b"USPK");
pub(super) const FILL_TAG: u32 = u32::from_le_bytes(*b"USFL");

/// `EEWorld::GetPlayerIndex` uses the last match and -1 for none.
pub(super) fn player_index(view: &WorldView<'_>, player: u64) -> i32 {
    (0..view.num_players() as usize)
        .rfind(|&i| view.player(i).map_or(0, |p| p.handle()) == player)
        .map_or(-1, |i| i as i32)
}

/// The two sweep inputs follow the same linked lists. Retain empty slots
/// because pick cases wrap to the next player, including vacant slots.
pub(crate) struct SelectionInputs {
    picks: Vec<Option<List>>,
    fills: Vec<Option<List>>,
}

impl SelectionInputs {
    pub(crate) fn read<'a>(world: &'a crate::World, view: WorldView<'a>) -> Self {
        let (picks, fills) = (0..view.num_players() as usize)
            .map(|i| {
                let Some(owner) = view.player(i) else { return (None, None) };
                let player = owner.handle();
                let index = player_index(&view, player);
                let mut picks = List { player, index, ids: Vec::new() };
                let mut fills = List { player, index, ids: Vec::new() };
                for unit in owner.units_in(world) {
                    picks.ids.push(unit.id());
                    if unit.is_complex() {
                        fills.ids.push(unit.id());
                    }
                }
                (Some(picks), Some(fills))
            })
            .unzip();
        Self { picks, fills }
    }

    pub(crate) fn records(self, world: &crate::World) -> Vec<(u32, Vec<u8>)> {
        let mut rows = super::ffi::SelectionRows::new(world);
        let mut records = Vec::new();
        sweep_records(Sweep::Pick, &self.picks, &mut rows, |row| records.push((PICK_TAG, row)));
        sweep_records(Sweep::Fill, &self.fills, &mut rows, |row| records.push((FILL_TAG, row)));
        records
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_store_emits_all_picks_before_the_fill_cases() {
        let slot = || Some(List { player: 11, index: 4, ids: vec![] });
        let sample = SelectionInputs { picks: vec![slot(), None], fills: vec![slot(), None] };
        let rows = sample.records(&crate::World::new());
        let picks = pick_cases(&[], &[]).len();
        let fills = fill_cases(&[]).len();
        assert_eq!(rows.len(), picks + fills);
        assert!(rows[..picks].iter().all(|(tag, _)| *tag == PICK_TAG));
        assert!(rows[picks..].iter().all(|(tag, _)| *tag == FILL_TAG));
        assert_eq!(rows[picks].1, fill_record(1, 4, 0, &[], &[]));
    }

    #[test]
    fn live_selection_rows_match_the_refreshing_store_in_both_sweeps() {
        use crate::units::store::{EeUnitRecord, EE_UNIT_COMPLEX_SELF};
        let mut world = crate::World::new();
        let mut expected = Vec::new();
        let list = || vec![Some(List { player: 11, index: 0, ids: vec![1, 2, 99] })];
        world.with_unit_store_ctx(|store, _| {
            for (id, player) in [(1, 11), (2, 22)] {
                store.insert(EeUnitRecord {
                    id,
                    player,
                    object: 100 + u64::from(id),
                    built: 1,
                    valid: 1,
                    hit_points: 10,
                    object_kind: crate::units::kinds::EE_OBJECT_COMPLEX_UNIT,
                    complex: EE_UNIT_COMPLEX_SELF,
                    ..Default::default()
                });
            }
            sweep_records(Sweep::Pick, &list(), store, |row| expected.push((PICK_TAG, row)));
            sweep_records(Sweep::Fill, &list(), store, |row| expected.push((FILL_TAG, row)));
        });
        let sample = SelectionInputs { picks: list(), fills: list() };
        assert_eq!(sample.records(&world), expected);
    }

    #[test]
    fn sweeps_preserve_empty_slots_wraparound_and_case_boundaries() {
        use crate::units::store::{EeUnitRecord, EE_UNIT_COMPLEX_SELF};
        let mut store = std::collections::BTreeMap::new();
        for (id, player) in [(1, 11), (2, 22)] {
            store.insert(
                id,
                EeUnitRecord {
                    id,
                    player,
                    built: 1,
                    valid: 1,
                    hit_points: 10,
                    object_kind: crate::units::kinds::EE_OBJECT_COMPLEX_UNIT,
                    complex: EE_UNIT_COMPLEX_SELF,
                    ..Default::default()
                },
            );
        }
        let lists = [
            Some(List { player: 11, index: 0, ids: vec![1] }),
            None,
            Some(List { player: 22, index: 2, ids: vec![2] }),
        ];
        let mut records = Vec::new();
        sweep_records(Sweep::Pick, &lists, &mut store, |r| records.push(r));
        assert_eq!(records.len(), 8);
        assert_eq!(records[2], pick_record(3, 0, &[2, u32::MAX, 0, 1], &[1]));
        assert_eq!(records[6], pick_record(3, 2, &[1, 3, u32::MAX, 0, 2], &[2]));
        records.clear();
        sweep_records(Sweep::Fill, &lists, &mut store, |r| records.push(r));
        assert_eq!(records.len(), 28);
        assert_eq!(records[0], fill_record(1, 0, 0, &[1], &[0]));
        assert_eq!(records[27], fill_record(2, 2, 6, &[2], &[]));
    }

    #[test]
    fn the_pick_cases() {
        let own: Vec<u32> = (1..=70).collect();
        let cases = pick_cases(&own, &[500, 501]);
        assert_eq!(cases[0], (1, own.clone()));
        assert_eq!(cases[1].1.len(), 140);
        assert_eq!(cases[1].1[0], 70);
        let others = &cases[2].1;
        assert_eq!(&others[..3], &[500, 501, 2]);
        assert_eq!(others.len(), 2 + 70 + 2 + 70);
        assert_eq!(&others[72..74], &[u32::MAX, 0]);
        // 70 ids: one chunk of 63 and one of 7
        assert_eq!(cases.len(), 3 + 2);
        assert_eq!(cases[4], (4, (64..=70).collect()));
        // no units: cases 1-3 only (case 3 still holds the two sentinels)
        let empty = pick_cases(&[], &[]);
        assert_eq!(empty.len(), 3);
        assert_eq!(empty[2].1, vec![u32::MAX, 0]);
    }

    #[test]
    fn the_fill_cases_and_the_records() {
        let cases = fill_cases(&[7, 8]);
        assert_eq!(cases.len(), 14);
        assert_eq!(cases[1], (2, 0, vec![8, 7]));
        assert_eq!(cases[13], (2, 6, vec![8, 7]));
        let r = fill_record(1, -1, 6, &[7, 8], &[1]);
        let w: Vec<u32> = r.chunks(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        assert_eq!(w, vec![1, u32::MAX, 6, 2, 7, 8, 1, 1]);
        let r = pick_record(4, 2, &[9], &[]);
        assert_eq!(r.len(), 4 * 5);
    }
}
