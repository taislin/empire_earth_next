//! The landfall start's boarding (upstream `mg_start_aboard` / `mapgen_safe_point`): the ships and their citizens are
//! made with the map, on the ship's tile; the citizens are put aboard at the game's first safe point, as the load goal
//! does when one comes aboard (`EEComplexUnit::LoadCargo`, the original's `unit_board`).
//!
//! Upstream deferred the boarding because a citizen's way off the map went through the graphics, not made while the map
//! is; this port does the same: the map is made, its units go into the players' lists, and the first simulation ticks
//! take them aboard ([`board_if_pending`], called by the physics loop). [`enqueue`] marks a landfall map as it is laid.

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;

/// A start's ships: the player, the ship class (the class table's index) and the water tile they stand on. The map
/// makes them through `CreateUnitAtPoint`, which leaves a ship off the map's tile grid (no `mTileX/Y`); the safe point
/// puts it on its tile (`MoveTo`) and then the citizens aboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pending {
    pub player: u32,
    pub ship_class: u32,
    pub x: i32,
    pub y: i32,
}

static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());
/// The ticks left to try: -1 no landfall map, 0 done, n tries left. The units may still be the players' pending ones
/// on the first tick (the engine's `AddPendingUnits` gives their ids), so a try that finds no ship is not final for a
/// few ticks.
static TRIES: AtomicI32 = AtomicI32::new(-1);

/// Lists a landfall start (the map is being made): the placement and boarding wait for the game's safe point.
pub fn enqueue(player: u32, ship_class: u32, x: i32, y: i32) {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).push(Pending { player, ship_class, x, y });
    TRIES.store(8, Ordering::Relaxed);
}

/// Whether a landfall start waits for its boarding (a test reads it).
pub fn pending() -> bool {
    TRIES.load(Ordering::Relaxed) > 0
}

/// Takes the listed starts (the map's, once).
pub fn take() -> Vec<Pending> {
    std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Puts every players' landfall start aboard: each of its ships (a naval transport) takes the citizens of the same
/// player on its tile with `EEComplexUnit::LoadCargo` (the room ignored, the ship's capacity decides). Returns (ships,
/// citizens) boarded; zero when none is found yet.
#[cfg(not(test))]
pub fn board_all_landfall() -> (usize, usize) {
    use crate::units::cu_body::game::ee_units_cu_body;
    use crate::units::cu_cargo::EE_UNITS_CU_DO_LOAD_CARGO;
    use crate::world::game_hooks::with_world;

    // (ship handle, citizen handles): every transport with citizens of its owner on its tile, not aboard yet
    let starts: Vec<(u64, Vec<u64>)> = with_world(|w| {
        let mut out = Vec::new();
        for player in 1..=16u32 {
            let mut ships = Vec::new();
            let mut citizens = Vec::new();
            for (id, u) in w.units().iter() {
                if (u.rts.mUnitID >> 24) != player || u.unit.mHitPoints <= 0 {
                    continue;
                }
                let Some(cid) = u.unit.mUnitClass else { continue };
                let Some(cls) = w.class(cid) else { continue };
                let handle = w.units().handle_of(id).unwrap_or(0);
                if cls.fields.mCategory == 0x12 || cls.fields.mCategory == 0x21 {
                    ships.push((u.rts.mTileX, u.rts.mTileY, handle));
                } else if cls.fields.mCategory == 6 && u.complex.mContainer.is_none() {
                    citizens.push((u.rts.mTileX, u.rts.mTileY, handle));
                }
            }
            // the citizens on a ship's tile, and a start's off-map ones (on no tile: the map made them beside the
            // ship) on the first ship
            for (k, (sx, sy, ship)) in ships.iter().enumerate() {
                let ids: Vec<u64> = citizens
                    .iter()
                    .filter(|(x, y, _)| {
                        (*x == *sx && *y == *sy) || (*x == -10000 && *y == -10000 && k == 0 && *sx != -10000)
                    })
                    .map(|(_, _, h)| *h)
                    .collect();
                if !ids.is_empty() {
                    out.push((*ship, ids));
                }
            }
        }
        out
    });
    let (mut ships, mut taken) = (0, 0);
    for (ship, citizens) in starts {
        let mut got = 0;
        for citizen in citizens {
            // (the physics tick's safe point: live unit handles of the world)
            let r = ee_units_cu_body(
                EE_UNITS_CU_DO_LOAD_CARGO,
                ship as usize as *mut core::ffi::c_void,
                citizen as i64,
                1,
                0,
            );
            if r == 0 {
                got += 1;
            }
        }
        if got > 0 {
            ships += 1;
            taken += got;
        }
    }
    (ships, taken)
}

/// The safe point's boarding, once a tick: a landfall map waits, the units may still be pending on the first ticks.
#[cfg(not(test))]
pub fn board_if_pending() -> (usize, usize) {
    let left = TRIES.load(Ordering::Relaxed);
    if left <= 0 {
        return (0, 0);
    }
    // (before the class table is installed nothing can be made or moved: do not count these ticks as tries)
    if crate::units::goal_obj::game_time() < 2000 {
        return (0, 0);
    }
    place_ships();
    let got = board_all_landfall();
    if got.0 > 0 || left <= 1 {
        TRIES.store(0, Ordering::Relaxed);
    } else {
        TRIES.store(left - 1, Ordering::Relaxed);
    }
    got
}

/// Puts each listed start's ship on its water tile (`EEUnit::MoveTo`, which adds it to the tile and region tables):
/// a ship made by `CreateUnitAtPoint` while the map is made stands at -10000 (the off-map tile) until then.
#[cfg(not(test))]
fn place_ships() {
    use crate::units::eu_body::game::ee_units_eu_place;
    use crate::world::game_hooks::with_world;

    // (the first ticks run before the class table is installed: wait for the game's clock)
    if crate::units::goal_obj::game_time() < 2000 {
        return;
    }
    let pending = take();
    for e in pending {
        let mut handle = with_world(|w| {
            let mut fallback = 0;
            for (id, u) in w.units().iter() {
                if (u.rts.mUnitID >> 24) != e.player || u.unit.mHitPoints <= 0 {
                    continue;
                }
                let Some(cid) = u.unit.mUnitClass else { continue };
                let Some(cls) = w.class(cid) else { continue };
                if cls.fields.mUnitType == e.ship_class {
                    let handle = w.units().handle_of(id).unwrap_or(0);
                    // (the one off the map first; a ship already on its tile is moved to it again harmlessly)
                    if u.rts.mTileX == -10000 {
                        return handle;
                    }
                    if fallback == 0 {
                        fallback = handle;
                    }
                }
            }
            fallback
        });
        if handle == 0 {
            // a space transport is not made with the map (its space regions are not ready): make it here, then put
            // it on its tile
            let class = crate::units::goal_obj::with_world_read(|t| {
                crate::world::view::ClassView::by_index(t, e.ship_class as usize).map(|c| c.handle())
            });
            if let Some(class) = class {
                let mut m = ee_base::math::types::GeTransformation::IDENTITY.m;
                m[0][3] = e.x as f32 + 0.5;
                m[1][3] = e.y as f32 + 0.5;
                handle =
                    crate::units::uck_dispatch::game::create_unit_at(class, 0, Some(m), i64::from(e.player), 0) as u64;
            }
        }
        if handle != 0 {
            // (no minimap: the game's map minimap is not sized for this map yet)
            ee_units_eu_place(handle as usize as *mut core::ffi::c_void, i64::from(e.x), i64::from(e.y));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landfall_start_waits_for_its_board() {
        enqueue(2, 109, 10, 20);
        assert!(pending());
        assert_eq!(TRIES.load(Ordering::Relaxed), 8);
        let listed = take();
        assert!(listed.contains(&Pending { player: 2, ship_class: 109, x: 10, y: 20 }));
        TRIES.store(0, Ordering::Relaxed);
        assert!(!pending());
    }
}
