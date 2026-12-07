//! The continent manager's saved regions put back (AI Thread cluster round 7; was EEAIContinentSave.cpp's
//! EERestoreContinentRegions and its TownOrHerd): the block read, the players' towns and herds given their saved
//! serials and filed again, the serial counter; a damaged block rebuilds the regions as an older save's load does.
//! The towns' ids and what only C++ holds (the manager's Clear and BuildRegions, the players' RegisterHerds and
//! RegisterTowns, the debug output) are one host case each (EE_ASTAR_CM_* from 41).

#![cfg(not(test))]
#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::collections::BTreeMap;
use std::ffi::CString;

use crate::astar::cm::EeAStarCmRecord;
use crate::astar::cm_io::{self, EeAStarCmIo};
use crate::world::{PlayerView, WorldView};

/// `gContinentManager.Clear(gWorld.mMap)`, `.BuildRegions(gWorld.mMap)`
pub const EE_ASTAR_CM_CLEAR_MAP: i32 = 42;
pub const EE_ASTAR_CM_BUILD_MAP: i32 = 43;
/// player `i[0]`'s `RegisterHerds()` (`i[1]` 0) or `RegisterTowns()` (1)
pub const EE_ASTAR_CM_REGISTER: i32 = 44;
/// `ESDebugOut("%s", (const char*)h[0])`
pub const EE_ASTAR_CM_DEBUG_OUT: i32 = 45;

fn host(op: i32, h: u64, i: [i64; 4]) -> i64 {
    let mut io = EeAStarCmIo { h: [h, 0], i };
    cm_io::call_host(op, &mut io)
}

fn debug(text: &str) {
    let c = CString::new(text).unwrap_or_default();
    host(EE_ASTAR_CM_DEBUG_OUT, c.as_ptr() as u64, [0; 4]);
}

/// Every player's towns (`k` 0) or herds (1), in the players' order: (player index, its list).
fn owned(k: usize) -> Vec<(usize, Vec<u64>)> {
    let t = crate::astar::world_view::token();
    let Some(w) = WorldView::global(&t) else { return Vec::new() };
    (0..w.num_players() as usize)
        .filter_map(|p| {
            let v: PlayerView<'_> = w.player(p)?;
            let list = if k == 0 {
                (0..v.towns_len()).map(|i| v.town_handle(i)).collect()
            } else {
                (0..v.herds_len()).map(|i| v.herd_handle(i)).collect()
            };
            Some((p, list))
        })
        .collect()
}

/// A town's (`k` 0) or herd's id.
fn id_of(k: usize, h: u64) -> i32 {
    if k == 0 {
        crate::astar::objects::with_town_fields(h, |f| f.mTownID).unwrap_or(-1)
    } else {
        // SAFETY: a listed live herd
        unsafe { crate::world::view::herd_id(h) as i32 }
    }
}

/// `EE_ASTAR_CM_OWNER`'s answer (was TownOrHerd): 7, the town's id and its player for a town; 8 for a herd; 0 else.
pub(crate) fn owner(h: u64, io: &mut EeAStarCmIo) {
    io.i[0] = 0;
    io.i[1] = -1;
    io.i[2] = -1;
    let (towns, herds) = (owned(0), owned(1));
    for ((p, ts), (_, hs)) in towns.iter().zip(herds.iter()) {
        if ts.contains(&h) {
            io.i = [7, id_of(0, h) as i64, *p as i64, io.i[3]];
            return;
        }
        if hs.contains(&h) {
            io.i = [8, id_of(1, h) as i64, *p as i64, io.i[3]];
            return;
        }
    }
}

impl EeAStarCmRecord {
    /// `EERestoreContinentRegions`: the regions of the save being loaded put back (its block taken: `cm_file.rs`);
    /// false without one.
    pub fn restore_loaded(&mut self) -> bool {
        let bytes = crate::astar::cm_file::take_loaded();
        !bytes.is_empty() && restore_regions(self, &bytes)
    }
}

/// `EERestoreContinentRegions` after its block was taken: false when the block could not be read (the regions are
/// built again).
fn restore_regions(r: &mut EeAStarCmRecord, block: &[u8]) -> bool {
    let Some(info) = cm_io::read_regions(r, block) else {
        debug("EEAIContinentSave: the saved regions could not be read: the load builds its own\n");
        host(EE_ASTAR_CM_CLEAR_MAP, 0, [0; 4]);
        host(EE_ASTAR_CM_BUILD_MAP, 0, [0; 4]);
        for (p, _) in owned(0) {
            host(EE_ASTAR_CM_REGISTER, 0, [p as i64, 0, 0, 0]);
            host(EE_ASTAR_CM_REGISTER, 0, [p as i64, 1, 0, 0]);
        }
        return false;
    };
    if info.unknown_owners != 0 {
        debug(&format!(
            "EEAIContinentSave: {} serials named areas of no known owner in the saved game\n",
            info.unknown_owners
        ));
    }
    if info.unfiled_sub_sectors != 0 {
        debug(&format!("EEAIContinentSave: {} saved sub sectors are in no sector\n", info.unfiled_sub_sectors));
    }
    // the herds and towns the load made again: their saved serials (by player and id), else the load's
    let mut saved: [BTreeMap<(i64, i64), u32>; 2] = [BTreeMap::new(), BTreeMap::new()];
    for (map, list) in saved.iter_mut().zip([&info.towns, &info.herds]) {
        for &[player, index, serial] in list {
            map.insert((player, index), serial as u32);
        }
    }
    let mut unmatched: u32 = 0;
    let (towns, herds) = (owned(0), owned(1));
    for ((p, ts), (_, hs)) in towns.iter().zip(herds.iter()) {
        for (k, list) in [ts, hs].into_iter().enumerate() {
            for &area in list {
                if area == 0 {
                    continue;
                }
                match saved[k].remove(&(*p as i64, id_of(k, area) as i64)) {
                    Some(serial) => {
                        crate::astar::objects::with_area(area, |a, _| a.serial = serial);
                    }
                    None => unmatched += 1,
                }
                r.add_object_area(area);
            }
        }
    }
    if unmatched != 0 || !saved[0].is_empty() || !saved[1].is_empty() {
        debug(&format!(
            "EEAIContinentSave: {} herds and towns of the load are not the saved ones ({} saved towns, {} saved herds left)\n",
            unmatched,
            saved[0].len(),
            saved[1].len()
        ));
    }
    let r = &mut *r;
    r.clearing = info.clearing;
    // an area of the load past the saved counter (a herd or town the saved game did not have) keeps the counter
    let last = r.tables().areas.last().map(|a| a.serial);
    match last {
        Some(s) if s > info.last_serial => {
            debug(&format!(
                "EEAIContinentSave: an area of the load has serial {} past the saved {}: the counter stays\n",
                s, info.last_serial
            ));
            r.last_serial = s;
        }
        _ => r.last_serial = info.last_serial,
    }
    true
}
