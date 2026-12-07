//! The towns' save host's compound operations as one-statement C++ operations (the world lane, round 2: were
//! EEPlayer.cpp's `EETownSaveHost` cases): the walks of town_save.rs keep asking `EE_UNITS_TOWN_GET`,
//! `EE_UNITS_TOWN_MAKE` and the like; in the game [`TownSplit`] makes each the C++ statements it was, the player's and
//! the town's resolution, the loops and the made towns' list in Rust, the town objects' reads and writes through the
//! player's body host (EEPlayer.cpp's `ee_units_player_body_host`, one statement a case), the file's primitives
//! through save_prim.rs.

use crate::units::player_lists::ListOp;
use crate::units::player_rest::{
    EE_UNITS_PLAYER_BODY_HULL_COUNT, EE_UNITS_PLAYER_BODY_HULL_POINT, EE_UNITS_PLAYER_BODY_TOWN_ADD_AREA,
    EE_UNITS_PLAYER_BODY_TOWN_CONTINENT, EE_UNITS_PLAYER_BODY_TOWN_SERIAL,
};
use crate::units::save_prim::FilePrims;
use crate::units::town_save::{
    EeUnitsTownIo, TownHost, EE_UNITS_TOWN_AREA, EE_UNITS_TOWN_GET, EE_UNITS_TOWN_HULL_POINT, EE_UNITS_TOWN_MAKE,
    EE_UNITS_TOWN_MAKE_COMMIT, EE_UNITS_TOWN_MAKE_DISCARD, EE_UNITS_TOWN_PLAYERS, EE_UNITS_TOWN_READ_BYTES,
    EE_UNITS_TOWN_REINDEX, EE_UNITS_TOWN_REORDER, EE_UNITS_TOWN_SET_SAVED, EE_UNITS_TOWN_SLOTS,
    EE_UNITS_TOWN_WRITE_BYTES,
};

// ---- the towns' host's own one-statement operations (EETownSaveHost; the object in `prim.i`, the answer too)
/// the context's player (`mPlayer`, 0 for the save's and the load's)
pub const EE_UNITS_TOWN_X_CONTEXT_PLAYER: i32 = 320;
/// `gWorld.mPlayers[player]`
pub const EE_UNITS_TOWN_X_WORLD_PLAYER: i32 = 321;
/// the context's area bytes cleared, town `prim.i`'s area written into them (`EEWriteAreaBytes`), their address and
/// size
pub const EE_UNITS_TOWN_X_AREA_CLEAR: i32 = 322;
pub const EE_UNITS_TOWN_X_AREA_DATA: i32 = 323;
pub const EE_UNITS_TOWN_X_AREA_SIZE: i32 = 324;
pub const EE_UNITS_TOWN_X_AREA_WRITE: i32 = 325;
/// the context's file (an `FSFile*`)
pub const EE_UNITS_TOWN_X_FILE: i32 = 326;

// ---- the player's body host's town operations (player_rest.rs's numbering; `a` the town)
/// town `a`'s `mTownID` and its store (`b`)
pub const EE_UNITS_PLAYER_BODY_TOWN_ID: i32 = 246;
pub const EE_UNITS_PLAYER_BODY_TOWN_SET_ID: i32 = 247;
/// town `a`'s counter `b` (mValue, mNumWalls, mL80, mNumWonders, mNumDocks, mNumAirports, mNumUnits, mReach) and its
/// store (`c`)
pub const EE_UNITS_PLAYER_BODY_TOWN_COUNTER: i32 = 248;
pub const EE_UNITS_PLAYER_BODY_TOWN_SET_COUNTER: i32 = 249;
/// town `a`'s `mNearWater`, `mNearMapEdge` and their stores (`b`)
pub const EE_UNITS_PLAYER_BODY_TOWN_NEAR_WATER: i32 = 250;
pub const EE_UNITS_PLAYER_BODY_TOWN_SET_NEAR_WATER: i32 = 251;
pub const EE_UNITS_PLAYER_BODY_TOWN_NEAR_EDGE: i32 = 252;
pub const EE_UNITS_PLAYER_BODY_TOWN_SET_NEAR_EDGE: i32 = 253;
/// town `a`'s `mContinent = b`
pub const EE_UNITS_PLAYER_BODY_TOWN_SET_CONTINENT: i32 = 254;
/// `new EETown(this, b)`, `delete` town `a`
pub const EE_UNITS_PLAYER_BODY_TOWN_NEW: i32 = 255;
pub const EE_UNITS_PLAYER_BODY_TOWN_DELETE: i32 = 256;
/// `EEReadAreaBytes(the b bytes at c, *town a)` (b and c: an address and a length)
pub const EE_UNITS_PLAYER_BODY_TOWN_READ_AREA: i32 = 259;

/// The towns' C++: its own host's operations, the player's body host, the file.
pub trait TownSplitHost {
    fn town(&mut self, op: i32, player: u32, index: u32, io: &mut EeUnitsTownIo) -> i32;
    fn body(&mut self, op: i32, player: u64, a: u64, b: i64, c: i64) -> i64;
    fn file(&mut self) -> Box<dyn FilePrims + '_>;
    /// one operation on the player's towns (`mTowns`: player_lists.rs)
    fn towns(&mut self, player: u64, op: ListOp) -> u64;
}

/// The made towns (`EE_UNITS_TOWN_MAKE` .. `COMMIT`) and the host.
pub struct TownSplit<H: TownSplitHost> {
    pub h: H,
    pub made: Vec<u64>,
}

const COUNTERS: usize = 8;

impl<H: TownSplitHost> TownSplit<H> {
    pub fn new(h: H) -> Self {
        TownSplit { h, made: Vec::new() }
    }
    /// a one-statement operation on `object` (`prim.i`): its answer (`prim.i` out)
    fn ask(&mut self, op: i32, object: i64) -> i64 {
        let mut io = EeUnitsTownIo::default();
        io.prim.i = object;
        self.h.town(op, 0, 0, &mut io);
        io.prim.i
    }
    /// the context's player, else the world's player `index` (0 past the players)
    fn player(&mut self, index: u32) -> u64 {
        let p = self.ask(EE_UNITS_TOWN_X_CONTEXT_PLAYER, 0) as u64;
        if p != 0 {
            return p;
        }
        let mut io = EeUnitsTownIo::default();
        self.h.town(EE_UNITS_TOWN_PLAYERS, 0, 0, &mut io);
        if (index as i64) < io.prim.i {
            self.ask(EE_UNITS_TOWN_X_WORLD_PLAYER, index as i64) as u64
        } else {
            0
        }
    }
    /// the player's town in slot `index` (0 for none)
    fn town(&mut self, p: u64, index: u32) -> u64 {
        if p != 0 && u64::from(index) < self.h.towns(p, ListOp::Len) {
            self.h.towns(p, ListOp::At(index as usize))
        } else {
            0
        }
    }
    fn set_saved(&mut self, p: u64, town: u64, io: &EeUnitsTownIo) {
        for c in 0..COUNTERS {
            self.h.body(EE_UNITS_PLAYER_BODY_TOWN_SET_COUNTER, p, town, c as i64, io.counters[c] as i64);
        }
        self.h.body(EE_UNITS_PLAYER_BODY_TOWN_SET_NEAR_WATER, p, town, i64::from(io.near_water != 0), 0);
        self.h.body(EE_UNITS_PLAYER_BODY_TOWN_SET_NEAR_EDGE, p, town, i64::from(io.near_map_edge != 0), 0);
    }
}

impl<H: TownSplitHost> TownHost for TownSplit<H> {
    fn call(&mut self, op: i32, player: u32, index: u32, io: &mut EeUnitsTownIo) -> i32 {
        if crate::units::save_prim::is_primitive(op) {
            let mut file = self.h.file();
            return crate::units::save_prim::primitive(&mut *file, op, &mut io.prim);
        }
        match op {
            EE_UNITS_TOWN_SLOTS => {
                let p = self.player(player);
                if p != 0 {
                    self.h.towns(p, ListOp::Len) as i32
                } else {
                    0
                }
            }
            EE_UNITS_TOWN_GET => {
                let p = self.player(player);
                let town = self.town(p, index);
                if town == 0 {
                    return 0;
                }
                io.id = self.h.body(EE_UNITS_PLAYER_BODY_TOWN_ID, p, town, 0, 0) as i32;
                io.points = self.h.body(EE_UNITS_PLAYER_BODY_HULL_COUNT, p, town, 0, 0) as u32;
                for c in 0..COUNTERS {
                    io.counters[c] = self.h.body(EE_UNITS_PLAYER_BODY_TOWN_COUNTER, p, town, c as i64, 0) as i32;
                }
                io.near_water = self.h.body(EE_UNITS_PLAYER_BODY_TOWN_NEAR_WATER, p, town, 0, 0) as u8;
                io.near_map_edge = self.h.body(EE_UNITS_PLAYER_BODY_TOWN_NEAR_EDGE, p, town, 0, 0) as u8;
                io.continent = self.h.body(EE_UNITS_PLAYER_BODY_TOWN_CONTINENT, p, town, 0, 0) as i32;
                1
            }
            EE_UNITS_TOWN_HULL_POINT => {
                let p = self.player(player);
                let town = self.town(p, index);
                let point = self.h.body(EE_UNITS_PLAYER_BODY_HULL_POINT, p, town, io.prim.i as u32 as i64, 0);
                io.x = (point >> 32) as i32;
                io.y = point as i32;
                0
            }
            EE_UNITS_TOWN_AREA => {
                let p = self.player(player);
                let town = self.town(p, index) as i64;
                self.ask(EE_UNITS_TOWN_X_AREA_CLEAR, 0);
                self.ask(EE_UNITS_TOWN_X_AREA_WRITE, town);
                io.len = self.ask(EE_UNITS_TOWN_X_AREA_SIZE, 0) as usize;
                io.bytes = if io.len == 0 {
                    std::ptr::null_mut()
                } else {
                    self.ask(EE_UNITS_TOWN_X_AREA_DATA, 0) as usize as *mut u8
                };
                0
            }
            EE_UNITS_TOWN_READ_BYTES => {
                let mut read: u32 = 0;
                let r = self.h.file().read_bytes(io.bytes, io.len as u32, &mut read);
                io.prim.i = read as i64;
                r
            }
            EE_UNITS_TOWN_WRITE_BYTES => {
                let mut written: u32 = 0;
                self.h.file().write_bytes(io.bytes, io.len as u32, &mut written)
            }
            EE_UNITS_TOWN_MAKE => {
                let p = self.player(player);
                let town = self.h.body(EE_UNITS_PLAYER_BODY_TOWN_NEW, p, 0, io.id as i64, 0) as u64;
                if self.h.body(EE_UNITS_PLAYER_BODY_TOWN_READ_AREA, p, town, io.bytes as i64, io.len as i64) == 0 {
                    self.h.body(EE_UNITS_PLAYER_BODY_TOWN_DELETE, p, town, 0, 0);
                    return 0;
                }
                self.h.body(EE_UNITS_PLAYER_BODY_TOWN_SET_CONTINENT, p, town, io.continent as u16 as i64, 0);
                self.set_saved(p, town, io);
                self.made.push(town);
                1
            }
            EE_UNITS_TOWN_MAKE_DISCARD => {
                let p = self.player(player);
                for town in std::mem::take(&mut self.made) {
                    self.h.body(EE_UNITS_PLAYER_BODY_TOWN_DELETE, p, town, 0, 0);
                }
                0
            }
            EE_UNITS_TOWN_MAKE_COMMIT => {
                let p = self.player(player);
                for town in std::mem::take(&mut self.made) {
                    self.h.body(EE_UNITS_PLAYER_BODY_TOWN_SERIAL, p, town, 0, 0);
                    self.h.body(EE_UNITS_PLAYER_BODY_TOWN_ADD_AREA, p, town, 0, 0);
                    self.h.towns(p, ListOp::Add(town));
                }
                0
            }
            EE_UNITS_TOWN_SET_SAVED => {
                let p = self.player(player);
                let town = self.town(p, index);
                self.h.body(EE_UNITS_PLAYER_BODY_TOWN_SET_ID, p, town, io.id as i64, 0);
                self.set_saved(p, town, io);
                0
            }
            // (the towns by id: written, never read; gone)
            EE_UNITS_TOWN_REINDEX => 0,
            EE_UNITS_TOWN_REORDER => {
                let p = self.player(player);
                let slots: Vec<i32> = if io.len == 0 || io.bytes.is_null() {
                    Vec::new()
                } else {
                    // SAFETY: the walk's `len` slots at `bytes`
                    unsafe { std::slice::from_raw_parts(io.bytes as *const i32, io.len) }.to_vec()
                };
                let order: Vec<u64> = slots.iter().map(|&s| self.h.towns(p, ListOp::At(s as usize))).collect();
                self.h.towns(p, ListOp::Clear(false));
                for town in order {
                    self.h.towns(p, ListOp::Add(town));
                }
                0
            }
            _ => self.h.town(op, player, index, io),
        }
    }
}

/// The game's towns' host (player/tech round 12: was EEPlayer.cpp's `EETownSaveHost` and its context
/// `EETownSaveContext`): the id counter, the context's player and file, the area bytes, the debug lines; the player's
/// body host; the context's file.
#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::town_save::{EE_UNITS_TOWN_COUNTER, EE_UNITS_TOWN_DEBUG, EE_UNITS_TOWN_SET_COUNTER};
    use std::ffi::c_void;

    pub struct GameTowns {
        /// the save's and the load's `FSFile*`
        pub file: usize,
        /// RepairPointers' player
        pub player: u64,
        /// `EE_UNITS_TOWN_AREA`'s bytes
        pub area: Vec<u8>,
    }

    fn world_view<R: Default>(f: impl FnOnce(&crate::world::WorldView<'_>) -> R) -> R {
        crate::units::rec::with_read(|t| crate::world::WorldView::global(t).map_or_else(R::default, |w| f(&w)))
    }

    impl TownSplitHost for GameTowns {
        fn town(&mut self, op: i32, _player: u32, _index: u32, io: &mut EeUnitsTownIo) -> i32 {
            match op {
                EE_UNITS_TOWN_PLAYERS | EE_UNITS_TOWN_X_WORLD_PLAYER => {
                    io.prim.i = world_view(|w| {
                        if op == EE_UNITS_TOWN_PLAYERS {
                            w.num_players() as i64
                        } else {
                            w.player(io.prim.i as usize).map_or(0, |p| p.handle() as i64)
                        }
                    });
                }
                EE_UNITS_TOWN_COUNTER => {
                    io.prim.i = world_view(|w| w.fields().get().mTownIDCounter) as i64;
                }
                EE_UNITS_TOWN_SET_COUNTER => {
                    world_view(|w| {
                        // SAFETY: gWorld's record, the towns' load on the game's thread
                        unsafe { (*w.fields().ptr().cast_mut()).mTownIDCounter = io.prim.i as i32 };
                    });
                }
                EE_UNITS_TOWN_X_CONTEXT_PLAYER => io.prim.i = self.player as i64,
                EE_UNITS_TOWN_X_AREA_CLEAR => self.area.clear(),
                EE_UNITS_TOWN_X_AREA_WRITE => {
                    // SAFETY: town `prim.i` (an `EETown*`, its `EEAIArea` base first) is live
                    self.area = crate::astar::cm_io::area_bytes(io.prim.i as u64);
                }
                EE_UNITS_TOWN_X_AREA_DATA => io.prim.i = self.area.as_ptr() as i64,
                EE_UNITS_TOWN_X_AREA_SIZE => io.prim.i = self.area.len() as i64,
                EE_UNITS_TOWN_X_FILE => io.prim.i = self.file as i64,
                EE_UNITS_TOWN_DEBUG => {
                    // `ESDebugOut("%.*s", len, bytes)` (its 1023-byte cut)
                    // SAFETY: the walk's `len` bytes at `bytes`
                    let text = unsafe { std::slice::from_raw_parts(io.bytes, io.len) };
                    ee_base::error::debug_out(text);
                }
                _ => {}
            }
            0
        }
        fn body(&mut self, op: i32, player: u64, a: u64, b: i64, c: i64) -> i64 {
            crate::units::player_body::body_host(op, player, a, b, c)
        }
        fn file(&mut self) -> Box<dyn FilePrims + '_> {
            Box::new(crate::units::save_prim::game::GameFile(self.file as *mut c_void))
        }
        fn towns(&mut self, player: u64, op: ListOp) -> u64 {
            crate::units::player_lists::player_op(player, crate::units::player_lists::EE_UNITS_LISTS_TOWNS, op)
        }
    }

    /// The towns' host of a save or a load (`file`), or of player `player`'s repair.
    pub fn host(file: usize, player: u64) -> TownSplit<GameTowns> {
        TownSplit::new(GameTowns { file, player, area: Vec::new() })
    }
}

#[cfg(test)]
#[path = "town_split_tests.rs"]
mod tests;
