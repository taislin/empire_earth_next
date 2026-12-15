//! The sub sectors' links and neighbours over their records (EEAIContinentManager.cpp): `LinkSubSectors` for each
//! call a link walk lists (`ApplySubSectorLinks`: `sub_sector_links`' walk over the whole grid or a grown sector),
//! and `RemoveSubSectors` (a sector's sub sectors unlinked from their neighbours, out of the table and the id grid,
//! deleted through the host, their ids freed).
//!
//! RUST_PLAN 2.1: the C++'s orders (the walk's calls in order, the neighbours from the last, `std::find` from the
//! front, the multimap's inserts after the equal keys).

// `c_long`/`c_ulong` are 32 bits on Windows, 64 on LP64: their casts are needed on one or the other
#![allow(clippy::unnecessary_cast)]

use crate::astar::cm::{EeAStarCmFree, EeAStarCmRecord, EeAStarCmTable};
use crate::astar::objects;
use crate::astar::sector_rec::EeAStarSubSectorLink;
use crate::astar::sparse::PointList;
use crate::astar::sub_sector_links::EeSubSectorLink;

impl EeAStarCmRecord {
    /// The two incidence lists are edited in order. In particular a diagonal
    /// link is inserted before either side becomes a neighbour.
    fn link_sub_sectors(
        &self,
        areas: &mut objects::AreaTable,
        sub: u64,
        other_id: u16,
        add: bool,
        first: u64,
        second: u64,
    ) {
        let other = self.table_at(EeAStarCmTable::PathSubSectors, other_id as usize);
        if other == 0 {
            return;
        }
        let Some(current) = areas.sub_mut(sub) else { return };
        let sub_id = current.rec.id;
        if !add {
            if !current.rec.lists.links_of(other_id).is_empty() {
                current.rec.lists.remove_links(other_id);
                if let Some(peer) = areas.sub_mut(other) {
                    peer.rec.lists.remove_links(sub_id);
                }
            }
        } else {
            if !current.rec.lists.neighbors.contains(&other) {
                current.rec.lists.insert_link(EeAStarSubSectorLink { id: other_id, first, second });
            }
            if let Some(peer) = areas.sub_mut(other) {
                if !peer.rec.lists.neighbors.contains(&sub) {
                    peer.rec.lists.insert_link(EeAStarSubSectorLink { id: sub_id, first, second });
                }
            }
        }
        for (handle, neighbor) in [(sub, other), (other, sub)] {
            if let Some(entry) = areas.sub_mut(handle) {
                if !entry.rec.lists.neighbors.contains(&neighbor) {
                    entry.rec.lists.neighbors.push(neighbor);
                }
            }
        }
    }

    /// `ApplySubSectorLinks`: the walk's calls in order (their ids name the table's live sub sectors).
    pub(super) fn apply_links(&self, areas: &mut objects::AreaTable, list: &[EeSubSectorLink]) {
        for l in list {
            let first = if l.first != 0 { self.table_at(EeAStarCmTable::PathSubSectors, l.first as usize) } else { 0 };
            let second =
                if l.second != 0 { self.table_at(EeAStarCmTable::PathSubSectors, l.second as usize) } else { 0 };
            let sub = self.table_at(EeAStarCmTable::PathSubSectors, l.sub as usize);
            self.link_sub_sectors(areas, sub, l.other, l.add, first, second);
        }
    }

    /// `RemoveSubSectors(sector)`.
    pub(super) fn remove_sub_sectors(&mut self, store: &mut objects::AreaTable, sector: u64) {
        let Some(sec) = store.sector_mut(sector) else { return };
        let subs = std::mem::take(&mut sec.lists.sub_sectors);
        let mut ids: Vec<u16> = Vec::with_capacity(subs.len());
        let mut tiles = Vec::new();
        for entry in &subs {
            let s = entry.sub;
            let Some(sub) = store.sub_mut(s) else { continue };
            sub.tiles.set.points(PointList::All(1), &mut tiles);
            let id = sub.rec.id;
            let neighbors = sub.rec.lists.neighbors.clone();
            for &n in neighbors.iter().rev() {
                if let Some(other) = store.sub_mut(n) {
                    other.rec.lists.remove_neighbor(s, id);
                }
            }
            if let Some(slot) = self.tables_mut().tables[EeAStarCmTable::PathSubSectors as usize].get_mut(id as usize) {
                *slot = 0;
            }
            let width = self.width;
            if let Some(g) = self.sub_sector_ids.as_mut() {
                for p in tiles.iter().rev() {
                    let at = width.wrapping_mul(p.x as u32).wrapping_add(p.y as u32) as usize;
                    if let Some(v) = g.get_mut(at) {
                        *v = 0;
                    }
                }
            }
            ids.push(id);
        }
        for entry in &subs {
            store.free_by_handle(entry.sub);
        }
        self.tables_mut().free[EeAStarCmFree::SubSectors as usize].extend_from_slice(&ids);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reciprocal_links_keep_the_first_diagonal_and_remove_both_sides() {
        let mut areas = objects::AreaTable::new();
        let kind = EeAStarCmTable::PathSubSectors;
        let (_, one) = areas.alloc(kind);
        let (_, two) = areas.alloc(kind);
        areas.sub_mut(one).unwrap().rec.id = 1;
        areas.sub_mut(two).unwrap().rec.id = 2;
        let mut r = EeAStarCmRecord::new();
        r.tables_mut().tables[kind as usize] = vec![0, one, two];
        r.link_sub_sectors(&mut areas, one, 2, true, 11, 12);
        r.link_sub_sectors(&mut areas, two, 1, true, 13, 14);
        for (handle, id, peer) in [(one, 2, two), (two, 1, one)] {
            let lists = &areas.sub(handle).unwrap().lists;
            assert_eq!(lists.neighbors, vec![peer]);
            let links = lists.links_of(id);
            assert_eq!(links.len(), 1);
            assert_eq!((links[0].first, links[0].second), (11, 12));
        }
        r.link_sub_sectors(&mut areas, one, 2, false, 0, 0);
        assert!(areas.sub(one).unwrap().lists.links_of(2).is_empty());
        assert!(areas.sub(two).unwrap().lists.links_of(1).is_empty());
        assert_eq!(areas.sub(one).unwrap().lists.neighbors, vec![two]);
    }

    #[test]
    fn a_link_to_no_sub_sector_does_nothing() {
        let r = &mut EeAStarCmRecord::new();
        r.link_sub_sectors(&mut objects::AreaTable::new(), 0, 5, true, 0, 0);
    }
}
