//! A continent's record (`EEAIContinent`, `ee/EEAIContinent.h`): the continent's own members (the area's are
//! `area`'s), the C++ class's first base: its shore tiles, its choke point indices, its seven id lists (forests,
//! path areas, hills and the four region id lists the path area fill collects), the seven chain counts, the
//! category and the id. The lists' upkeep (`AddPathAreaID`, `RemovePathAreaID`, `AddChokePoint`, `AddForestID`,
//! `AddHillID`, `RemoveForestID`, `AddIDBC`..`AddIDEC`) is here; the C++ keeps the neighbours (pointers to its
//! objects) and reads the lists through views of these vectors.
//!
//! RUST_PLAN 2.1: the sorts are the C++'s `std::sort` over `unsigned short`s and `long`s (a total order: any sort
//! gives the same list), `binary_search`/`lower_bound` over the sorted lists, `std::find` from the front.

use crate::astar::hull::EeHullPoint;

/// The id lists, by `EeAStarContinentList`'s numbers.
pub const EE_ASTAR_CONTINENT_LISTS: usize = 7;

/// Which id list (`EEAIContinent`'s members in their order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeAStarContinentList {
    /// `mForestIDs` (sorted, duplicates kept)
    Forests = 0,
    /// `mPathAreaIDs` (sorted, unique)
    PathAreas = 1,
    /// `mHillIDs` (sorted, duplicates kept)
    Hills = 2,
    /// `mIDsBC`..`mIDsEC` (unique, in the order added)
    IdsBc = 3,
    IdsCc = 4,
    IdsDc = 5,
    IdsEc = 6,
}

/// The lists (opaque to C++).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EeAStarContinentLists {
    shore: Vec<EeHullPoint>,
    choke_points: Vec<i32>,
    ids: [Vec<u16>; EE_ASTAR_CONTINENT_LISTS],
    /// `mNeighbors`: the adjacent continents (the `EEAIContinent*`s, the chain machine's graph edges)
    neighbors: Vec<u64>,
}

/// `EEAIContinent`'s own members (`ee_astar_continent_init` / `ee_astar_continent_free` in its ctor and dtor).
#[derive(Debug)]
pub struct EeAStarContinentRecord {
    /// the lists (`ee_astar_continent_*`)
    pub lists: Option<Box<EeAStarContinentLists>>,
    /// `mCounts`: the continental chain numbers by chain kind (`NumberContinentChains`)
    pub counts: [u16; 7],
    /// `mCategory`: land, water, space, cliff, map edge (`kContinentCategory*`)
    pub category: u8,
    /// `mID`: the index in the manager's `mContinents`
    pub id: u16,
}

impl EeAStarContinentLists {
    /// `mNeighbors`.
    pub fn neighbors(&self) -> &[u64] {
        &self.neighbors
    }

    pub fn neighbors_mut(&mut self) -> &mut Vec<u64> {
        &mut self.neighbors
    }

    /// `std::sort` after a `push_back` (`AddChokePoint`, `AddForestID`, `AddHillID`).
    fn push_sorted<T: Ord + Copy>(list: &mut Vec<T>, value: T) {
        list.push(value);
        list.sort();
    }

    /// The shore tiles.
    pub fn shore(&self) -> &[EeHullPoint] {
        &self.shore
    }

    /// The choke point indices.
    pub fn choke_points(&self) -> &[i32] {
        &self.choke_points
    }

    /// One id list.
    pub fn ids(&self, list: EeAStarContinentList) -> &[u16] {
        &self.ids[list as usize]
    }

    /// `push_back` of a shore tile (the continent grid's).
    pub fn add_shore_tile(&mut self, tile: EeHullPoint) {
        self.shore.push(tile);
    }

    /// `mShoreTiles.clear()`.
    pub fn clear_shore(&mut self) {
        self.shore.clear();
    }

    /// `AddChokePoint(index)`: `push_back`, then `std::sort`.
    pub fn add_choke_point(&mut self, index: i32) {
        Self::push_sorted(&mut self.choke_points, index);
    }

    /// `AddForestID` / `AddHillID`: `push_back`, then `std::sort` (duplicates kept); `AddPathAreaID`: unless
    /// `binary_search` finds it; `AddIDBC`..`AddIDEC`: `push_back` unless `std::find` finds it.
    pub fn add_id(&mut self, list: EeAStarContinentList, id: u16) {
        let ids = &mut self.ids[list as usize];
        match list {
            EeAStarContinentList::Forests | EeAStarContinentList::Hills => Self::push_sorted(ids, id),
            EeAStarContinentList::PathAreas => {
                if crate::order::search(ids, &id).is_err() {
                    Self::push_sorted(ids, id);
                }
            }
            _ => {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
    }

    /// `RemovePathAreaID` / `RemoveForestID`: `lower_bound`, erased when equal (the first of equals).
    pub fn remove_id(&mut self, list: EeAStarContinentList, id: u16) {
        let ids = &mut self.ids[list as usize];
        let at = ids.partition_point(|&x| x < id);
        if at < ids.len() && ids[at] == id {
            ids.remove(at);
        }
    }

    /// A saved game's lists, as they were.
    pub fn set(&mut self, shore: &[EeHullPoint], choke_points: &[i32], ids: [&[u16]; EE_ASTAR_CONTINENT_LISTS]) {
        self.shore = shore.to_vec();
        self.choke_points = choke_points.to_vec();
        for (list, values) in self.ids.iter_mut().zip(ids) {
            *list = values.to_vec();
        }
    }
}

impl EeAStarContinentRecord {
    /// The lists (made on first use).
    pub fn lists_mut(&mut self) -> &mut EeAStarContinentLists {
        self.lists.get_or_insert_with(Box::default)
    }

    /// The lists, read only (`None` before any was written).
    pub fn lists(&self) -> Option<&EeAStarContinentLists> {
        self.lists.as_deref()
    }

    /// The lists freed (the dtor's).
    pub fn free(&mut self) {
        self.lists = None;
    }
}

// ---- the C interface (EEAIContinent's ctor, dtor, list upkeep and views) ----

impl EeAStarContinentRecord {
    /// The record of a new continent: no lists, counts zero, category 0, id 0 (the ctor 0x41d846).
    pub fn new() -> Self {
        Self { lists: None, counts: [0; 7], category: 0, id: 0 }
    }
}

impl Default for EeAStarContinentRecord {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EeAStarContinentList as L;

    fn ids(r: &EeAStarContinentRecord, list: L) -> Vec<u16> {
        r.lists().map_or(&[][..], |l| l.ids(list)).to_vec()
    }

    #[test]
    fn a_new_continent_has_no_lists() {
        let mut r = EeAStarContinentRecord::new();
        assert!(r.lists.is_none() && r.counts == [0; 7] && r.category == 0 && r.id == 0);
        assert!(r.lists().is_none());
        assert!(ids(&r, L::Hills).is_empty());
        r.free();
        r.free();
    }

    #[test]
    fn the_sorted_lists_keep_the_cpp_rules() {
        let mut r = EeAStarContinentRecord::new();
        // AddForestID / AddHillID: push_back and sort, duplicates kept
        for id in [5, 2, 5, 9] {
            r.lists_mut().add_id(L::Forests, id);
        }
        assert_eq!(ids(&r, L::Forests), vec![2, 5, 5, 9]);
        // RemoveForestID: the first of equals, nothing when absent
        r.lists_mut().remove_id(L::Forests, 5);
        r.lists_mut().remove_id(L::Forests, 4);
        assert_eq!(ids(&r, L::Forests), vec![2, 5, 9]);
        // AddPathAreaID: unless present
        for id in [7, 3, 7, 1] {
            r.lists_mut().add_id(L::PathAreas, id);
        }
        assert_eq!(ids(&r, L::PathAreas), vec![1, 3, 7]);
        // AddIDBC..EC: unique, in the order added
        for id in [4, 1, 4, 0] {
            r.lists_mut().add_id(L::IdsDc, id);
        }
        assert_eq!(ids(&r, L::IdsDc), vec![4, 1, 0]);
        assert!(ids(&r, L::IdsBc).is_empty());
        // AddChokePoint: push_back and sort
        for index in [3, -1, 3] {
            r.lists_mut().add_choke_point(index);
        }
        assert_eq!(r.lists().unwrap().choke_points(), &[-1, 3, 3]);
        r.free();
    }

    #[test]
    fn the_shore_and_a_saved_game_s_lists() {
        let mut r = EeAStarContinentRecord::new();
        r.lists_mut().add_shore_tile(EeHullPoint::new(3, 4));
        r.lists_mut().add_shore_tile(EeHullPoint::new(1, 2));
        assert_eq!(r.lists().unwrap().shore(), &[EeHullPoint::new(3, 4), EeHullPoint::new(1, 2)]);
        r.lists_mut().clear_shore();
        assert!(r.lists().unwrap().shore().is_empty());
        let lists: [Vec<u16>; 7] = [vec![1], vec![2, 3], vec![], vec![4], vec![], vec![5, 6], vec![7]];
        let refs: [&[u16]; 7] = std::array::from_fn(|i| lists[i].as_slice());
        let shore = [EeHullPoint::new(9, 9)];
        r.lists_mut().set(&shore, &[8_i32], refs);
        assert_eq!(r.lists().unwrap().shore(), &shore);
        assert_eq!(r.lists().unwrap().choke_points(), &[8]);
        for (i, list) in
            [L::Forests, L::PathAreas, L::Hills, L::IdsBc, L::IdsCc, L::IdsDc, L::IdsEc].into_iter().enumerate()
        {
            assert_eq!(ids(&r, list), lists[i]);
        }
        r.free();
    }
}
