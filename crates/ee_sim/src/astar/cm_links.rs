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

/// `IsNeighbor`.
fn is_neighbor(sub: u64, other: u64) -> bool {
    objects::with_sub(sub, |s, _| s.lists.neighbors.contains(&other)).unwrap_or(false)
}

impl EeAStarCmRecord {
    /// `LinkSubSectors(sub, other id, add, (first, second))`.
    pub fn link_sub_sectors(&self, sub: u64, other_id: u16, add: bool, first: u64, second: u64) {
        let other = self.table_at(EeAStarCmTable::PathSubSectors, other_id as usize);
        if other == 0 {
            return;
        }
        let Some(sub_id) = objects::with_sub(sub, |s, _| s.id) else {
            return;
        };
        if !add {
            let has_links = objects::with_sub(sub, |s, _| !s.lists.links_of(other_id).is_empty()).unwrap_or(false);
            if has_links {
                objects::with_sub(sub, |s, _| s.lists.remove_links(other_id));
                objects::with_sub(other, |s, _| s.lists.remove_links(sub_id));
            }
        } else {
            if !is_neighbor(sub, other) {
                objects::with_sub(sub, |s, _| {
                    s.lists.insert_link(EeAStarSubSectorLink { id: other_id, first, second })
                });
            }
            if !is_neighbor(other, sub) {
                objects::with_sub(other, |s, _| {
                    s.lists.insert_link(EeAStarSubSectorLink { id: sub_id, first, second })
                });
            }
        }
        if !is_neighbor(sub, other) {
            objects::with_sub(sub, |s, _| s.lists.neighbors.push(other));
        }
        if !is_neighbor(other, sub) {
            objects::with_sub(other, |s, _| s.lists.neighbors.push(sub));
        }
    }

    /// `ApplySubSectorLinks`: the walk's calls in order (their ids name the table's live sub sectors).
    pub fn apply_links(&self, list: &[EeSubSectorLink]) {
        for l in list {
            let first = if l.first != 0 { self.table_at(EeAStarCmTable::PathSubSectors, l.first as usize) } else { 0 };
            let second =
                if l.second != 0 { self.table_at(EeAStarCmTable::PathSubSectors, l.second as usize) } else { 0 };
            let sub = self.table_at(EeAStarCmTable::PathSubSectors, l.sub as usize);
            self.link_sub_sectors(sub, l.other, l.add, first, second);
        }
    }

    /// `RemoveSubSectors(sector)`.
    pub fn remove_sub_sectors(&mut self, sector: u64) {
        crate::astar::world_view::write_world(|world| {
            let store = world.areas_mut();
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
                if let Some(slot) =
                    self.tables_mut().tables[EeAStarCmTable::PathSubSectors as usize].get_mut(id as usize)
                {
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
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_to_no_sub_sector_does_nothing() {
        let r = &mut EeAStarCmRecord::new();
        r.link_sub_sectors(0, 5, true, 0, 0);
    }
}
