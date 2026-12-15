//! The towns' saved ids, order, counters and areas (the port's save parts 0.260 and 0.268; R5b.4, the thirty-first
//! round): `EESaveTowns`, `EELoadTowns` and the pending towns a load keeps until each player's `RepairPointers`
//! makes them (`EEMakeSavedTowns`: 0.268 on) or matches the rebuilt towns to them by hull (`EEApplySavedTowns`).
//!
//! The world owns immutable pending data. Repair takes a shared snapshot before any constructors run.

use std::collections::BTreeMap;

use crate::units::save_prim::{FilePrims, SaveIo};

/// The file's `kErrorOK`.
const OK: i32 = 0;
/// `kErrorBeyondEnd`: an area read short.
const BEYOND_END: i32 = 0xa;

pub trait TownHost: SaveIo + FilePrims {
    fn counter(&self) -> i32;
    fn players(&self) -> u32;
    fn occupied(&mut self, player: u32) -> Vec<usize>;
    fn snapshot(&mut self, player: u32, index: usize) -> SavedTown;
    fn area(&mut self, player: u32, index: usize) -> Vec<u8>;
    fn stage(&mut self, player: u32, saved: &SavedTown) -> bool;
    fn discard(&mut self);
    fn commit(&mut self, player: u32);
    fn restore(&mut self, player: u32, index: usize, saved: &SavedTown);
    fn reorder(&mut self, player: u32, order: &[usize]);
    fn debug(&mut self, text: &str);
}

/// A saved town.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedTown {
    pub id: i32,
    pub hull: Vec<(i32, i32)>,
    pub counters: [i32; 8],
    pub near_water: bool,
    pub near_map_edge: bool,
    /// 0.268 on: the area as it was (`EEWriteAreaBytes`) and its continent
    pub area: Vec<u8>,
    pub continent: i32,
}

/// The towns a load read, until the loaded game's own (`sSavedTowns`, `sSavedTownIDCounter`, `sSavedTownAreas`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PendingTowns {
    /// by player id
    pub players: BTreeMap<u32, Vec<SavedTown>>,
    pub counter: i32,
    /// the towns have their areas (0.268 on)
    pub areas: bool,
}

/// `EESaveTowns`: the id counter, the players, and per player its towns (in slot order, empty slots skipped): id,
/// hull, counters, flags, continent and area; stops at the first failed write and returns its result.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub fn save(host: &mut dyn TownHost) -> i32 {
    let mut r = host.write_long(host.counter());
    let players = host.players();
    if r == OK {
        r = host.write_ulong(players);
    }
    for p in 0..players {
        if r != OK {
            break;
        }
        let slots = host.occupied(p);
        r = host.write_ulong(slots.len() as u32);
        for t in slots {
            if r != OK {
                break;
            }
            let town = host.snapshot(p, t);
            r = host.write_long(town.id);
            if r == OK {
                r = host.write_ulong(town.hull.len() as u32);
            }
            for (x, y) in town.hull {
                if r != OK {
                    break;
                }
                r = host.write_long(x);
                if r == OK {
                    r = host.write_long(y);
                }
            }
            for c in 0..8 {
                if r != OK {
                    break;
                }
                r = host.write_long(town.counters[c]);
            }
            if r == OK {
                r = host.write_bool(town.near_water);
            }
            if r == OK {
                r = host.write_bool(town.near_map_edge);
            }
            if r == OK {
                r = host.write_long(town.continent);
            }
            let area = host.area(p, t);
            if r == OK {
                r = host.write_ulong(area.len() as u32);
            }
            if r == OK && !area.is_empty() {
                r = host.write_bytes(&area, &mut 0);
            }
        }
    }
    r
}

/// `EELoadTowns`: reads what [`save`] wrote (the areas and continents only when `areas`); the towns become pending
/// only when every read succeeded. Returns the last read's result.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn load(host: &mut dyn TownHost, areas: bool) -> (i32, Option<PendingTowns>) {
    let mut players_towns: BTreeMap<u32, Vec<SavedTown>> = BTreeMap::new();
    let mut counter = 0;
    let mut r = host.read_long(&mut counter);
    let mut players = 0u32;
    if r == OK {
        r = host.read_ulong(&mut players);
    }
    let mut p = 0u32;
    while p < players && r == OK {
        let mut count = 0;
        r = host.read_ulong(&mut count);
        let mut t = 0u32;
        while t < count && r == OK {
            let mut town = SavedTown::default();
            let mut points = 0u32;
            r = host.read_long(&mut town.id);
            if r == OK {
                r = host.read_ulong(&mut points);
            }
            let mut v = 0u32;
            while v < points && r == OK {
                let (mut x, mut y) = (0, 0);
                r = host.read_long(&mut x);
                if r == OK {
                    r = host.read_long(&mut y);
                }
                town.hull.push((x, y));
                v += 1;
            }
            for c in 0..8 {
                if r != OK {
                    break;
                }
                r = host.read_long(&mut town.counters[c]);
            }
            if r == OK {
                r = host.read_bool(&mut town.near_water);
            }
            if r == OK {
                r = host.read_bool(&mut town.near_map_edge);
            }
            if areas {
                let mut size = 0u32;
                if r == OK {
                    r = host.read_long(&mut town.continent);
                }
                if r == OK {
                    r = host.read_ulong(&mut size);
                }
                if r == OK && size > 0 {
                    let mut read = 0;
                    town.area.resize(size as usize, 0);
                    r = host.read_bytes(&mut town.area, &mut read);
                    if r == OK && read != size {
                        r = BEYOND_END;
                    }
                }
            }
            players_towns.entry(p).or_default().push(town);
            t += 1;
        }
        p += 1;
    }
    if r != OK {
        return (r, None);
    }
    (r, Some(PendingTowns { players: players_towns, counter, areas }))
}

/// `EEMakeSavedTowns`: the player's towns made from the pending ones (each one's area, continent, counters and
/// flags, in the saved order); false (nothing made) when the save has no areas or an area cannot be read.
pub fn make(host: &mut dyn TownHost, pending: Option<&PendingTowns>, player: u32) -> bool {
    let Some(pending) = pending.filter(|p| p.counter >= 0 && p.areas) else {
        return false;
    };
    for saved in pending.players.get(&player).map_or(&[][..], Vec::as_slice) {
        if !host.stage(player, saved) {
            host.debug(&format!(
                "EEPlayer: player {player}'s saved town {} could not be read: its towns are rebuilt\n",
                saved.id
            ));
            host.discard();
            return false;
        }
    }
    host.commit(player);
    true
}

/// Restore the counter only when applying the pending data. Staging,
/// constructing, and a failed load must all leave the active sequence alone.
fn restore_counter(counter: &mut i32, pending: Option<&PendingTowns>) {
    if let Some(saved) = pending.filter(|p| p.counter >= 0) {
        *counter = saved.counter;
    }
}

/// `EEApplySavedTowns`: each rebuilt town whose hull equals a saved one's (the first unmatched,
/// in slot order) takes its id, counters and flags; the towns are indexed by id again, and when every saved town
/// is matched and no other was rebuilt they take the saved order.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn apply(host: &mut dyn TownHost, pending: Option<&PendingTowns>, player: u32) {
    let Some(pending) = pending.filter(|p| p.counter >= 0) else {
        return;
    };
    let Some(saved) = pending.players.get(&player) else {
        return;
    };
    let mut order = vec![None; saved.len()];
    let mut matched = 0;
    let occupied = host.occupied(player);
    let loaded = occupied.len();
    for t in occupied {
        let hull = host.snapshot(player, t).hull;
        if let Some(s) = (0..saved.len()).find(|&s| order[s].is_none() && saved[s].hull == hull) {
            order[s] = Some(t);
            matched += 1;
        }
    }
    for (s, slot) in order.iter().enumerate() {
        if let Some(t) = *slot {
            host.restore(player, t, &saved[s]);
        }
    }
    if matched == saved.len() && loaded == saved.len() {
        let order: Vec<_> = order.into_iter().flatten().collect();
        host.reorder(player, &order);
    } else {
        host.debug(
            &format!(
                "EEPlayer: player {player} rebuilt {loaded} towns, {matched} of the {} saved ones: their ids and order are partly the load's\n",
                saved.len()
            ),
        );
    }
}

/// `EESaveTowns` on the saved game's `FSFile` (`file`).
#[cfg(not(test))]
pub fn save_file(owner: &dyn crate::world::game_hooks::GameWorld, file: usize) -> i32 {
    save(&mut crate::units::town_split::game::writer(owner, file))
}

/// Decode first, without a live arena borrow. The caller chooses the load destination.
#[cfg(not(test))]
pub fn load_file(
    owner: &dyn crate::world::game_hooks::GameWorld,
    file: usize,
    areas: bool,
) -> (i32, Option<PendingTowns>) {
    load(&mut crate::units::town_split::game::host_in(owner, file, 0), areas)
}

impl PendingTowns {
    /// Keep the save available during player repair and clear it on this
    /// world's first tick. An interrupted load discards the queued cleanup.
    pub fn install(self, world: &mut crate::World) {
        world.pending_towns = Some(std::sync::Arc::new(self));
        world.shared.fixups.after_load_world(Box::new(|world| world.pending_towns = None));
    }
}

struct RepairSource {
    player: u32,
    towns: Option<std::sync::Arc<PendingTowns>>,
}

fn prepare(world: &mut crate::World, p: u64, apply: bool) -> Option<RepairSource> {
    let player = world.player_by_handle(p)?.raw_id();
    if apply {
        restore_counter(&mut world.area_ids.town, world.pending_towns.as_deref());
    }
    Some(RepairSource { player, towns: world.pending_towns.clone() })
}

/// `EEMakeSavedTowns` (`apply` false: the player's towns made from the save, else false) or `EEApplySavedTowns`
/// (`apply` true: the rebuilt towns take their saved ids and order) for player `p` (its id `player`).
#[cfg(not(test))]
pub fn repair(owner: &dyn crate::world::game_hooks::GameWorld, p: u64, apply: bool) -> bool {
    // Keep the immutable save alive without holding an arena borrow during repair.
    let Some(RepairSource { player, towns }) = owner.update(|world| prepare(world, p, apply)) else { return false };
    let mut host = crate::units::town_split::game::host_in(owner, 0, p);
    if apply {
        self::apply(&mut host, towns.as_deref(), player);
        true
    } else {
        make(&mut host, towns.as_deref(), player)
    }
}

#[cfg(test)]
#[path = "town_save_tests.rs"]
mod tests;
