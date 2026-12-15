//! Live player town slots and construction staging for saved towns.
use crate::cp::town::EeTownFields;
use crate::units::save_prim::{FilePrims, Primitive, SaveIo};
use crate::units::town_save::{SavedTown, TownHost};

pub trait TownSplitHost {
    fn player(&self, index: u32) -> u64;
    fn counter(&self) -> i32;
    fn players(&self) -> u32;
    fn area(&self, town: u64) -> Vec<u8>;
    fn debug(&mut self, text: &str);
    fn snapshot(&self, owner: u64, index: usize) -> SavedTown;
    fn edit_fields(&mut self, town: u64, edit: impl FnOnce(&mut EeTownFields));
    fn create(&mut self, player: u64, id: i32) -> u64;
    fn restore_area(&mut self, town: u64, bytes: &[u8]) -> bool;
    fn delete(&mut self, town: u64);
    fn register_area(&mut self, town: u64);
    fn file(&mut self) -> impl FilePrims + SaveIo;
    fn read_towns<R>(&self, player: u64, read: impl FnOnce(&[u64]) -> R) -> R;
    fn edit_towns(&mut self, player: u64, edit: impl FnOnce(&mut Vec<u64>));
}

/// Created towns stay private until every saved area has been restored.
pub struct TownSplit<H: TownSplitHost> {
    pub h: H,
    pub made: Vec<u64>,
}

fn saved_town(f: &EeTownFields, hull: Vec<(i32, i32)>) -> SavedTown {
    SavedTown {
        id: f.mTownID,
        hull,
        counters: [
            f.mValue as i32,
            f.mNumWalls,
            f.mL80,
            f.mNumWonders,
            f.mNumDocks,
            f.mNumAirports,
            f.mNumUnits,
            f.mReach,
        ],
        near_water: f.mNearWater,
        near_map_edge: f.mNearMapEdge,
        continent: i32::from(f.mContinent),
        area: Vec::new(),
    }
}

struct SavedSlot(usize);
impl crate::units::player::PlayerQuery for SavedSlot {
    type Output = SavedTown;
    fn read(self, world: &crate::World, player: u64) -> SavedTown {
        use crate::units::player_lists::PlayerList;
        let owner = world.player_by_handle(player).and_then(|p| p.lists.as_deref()).expect("live town owner");
        let handle = owner[PlayerList::Towns].get(self.0).copied().unwrap_or_default();
        let town = world.towns().get(handle).expect("live town");
        let hull = town.area.area.hull_points().iter().map(|pt| (pt.x, pt.y)).collect();
        saved_town(&town.town, hull)
    }
}

fn restore_fields(town: &mut EeTownFields, io: &SavedTown) {
    town.mValue = io.counters[0] as u32;
    town.mNumWalls = io.counters[1];
    town.mL80 = io.counters[2];
    town.mNumWonders = io.counters[3];
    town.mNumDocks = io.counters[4];
    town.mNumAirports = io.counters[5];
    town.mNumUnits = io.counters[6];
    town.mReach = io.counters[7];
    town.mNearWater = io.near_water;
    town.mNearMapEdge = io.near_map_edge;
}

impl<H: TownSplitHost> TownSplit<H> {
    pub fn new(h: H) -> Self {
        TownSplit { h, made: Vec::new() }
    }

    fn handle(&mut self, player: u32, index: usize) -> u64 {
        let p = self.h.player(player);
        self.h.read_towns(p, |towns| towns.get(index).copied().unwrap_or(0))
    }
}
impl<H: TownSplitHost> SaveIo for TownSplit<H> {
    fn transfer(&mut self, field: Primitive<'_>) -> i32 {
        self.h.file().transfer(field)
    }
}
impl<H: TownSplitHost> FilePrims for TownSplit<H> {
    fn read_bytes(&mut self, data: &mut [u8], read: &mut u32) -> i32 {
        self.h.file().read_bytes(data, read)
    }
    fn write_bytes(&mut self, data: &[u8], written: &mut u32) -> i32 {
        self.h.file().write_bytes(data, written)
    }
}
impl<H: TownSplitHost> TownHost for TownSplit<H> {
    fn counter(&self) -> i32 {
        self.h.counter()
    }
    fn players(&self) -> u32 {
        self.h.players()
    }
    fn occupied(&mut self, player: u32) -> Vec<usize> {
        let p = self.h.player(player);
        if p == 0 {
            return Vec::new();
        }
        self.h.read_towns(p, |towns| towns.iter().enumerate().filter_map(|(i, &t)| (t != 0).then_some(i)).collect())
    }
    fn snapshot(&mut self, player: u32, index: usize) -> SavedTown {
        self.h.snapshot(self.h.player(player), index)
    }
    fn area(&mut self, player: u32, index: usize) -> Vec<u8> {
        let h = self.handle(player, index);
        self.h.area(h)
    }
    fn stage(&mut self, player: u32, saved: &SavedTown) -> bool {
        let town = self.h.create(self.h.player(player), saved.id);
        if !self.h.restore_area(town, &saved.area) {
            self.h.delete(town);
            return false;
        }
        self.h.edit_fields(town, |fields| {
            fields.mContinent = saved.continent as u16;
            restore_fields(fields, saved);
        });
        self.made.push(town);
        true
    }
    fn discard(&mut self) {
        for t in self.made.drain(..) {
            self.h.delete(t);
        }
    }
    fn commit(&mut self, player: u32) {
        let p = self.h.player(player);
        for t in self.made.drain(..) {
            self.h.register_area(t);
            self.h.edit_towns(p, |towns| towns.push(t));
        }
    }
    fn restore(&mut self, player: u32, index: usize, saved: &SavedTown) {
        let town = self.handle(player, index);
        self.h.edit_fields(town, |f| {
            f.mTownID = saved.id;
            restore_fields(f, saved);
        });
    }
    fn reorder(&mut self, player: u32, order: &[usize]) {
        let p = self.h.player(player);
        self.h.edit_towns(p, |towns| {
            *towns = order.iter().map(|&i| towns.get(i).copied().unwrap_or(0)).collect();
        });
    }
    fn debug(&mut self, text: &str) {
        self.h.debug(text);
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::player_lists::PlayerList;
    use crate::world::game_hooks::GameWorld;

    pub struct GameTowns<'a> {
        source: &'a dyn GameWorld,
        file: usize,
        player: u64,
        owners: [u64; crate::world::view::EE_WORLD_PLAYER_SLOTS],
        count: u32,
        counter: i32,
    }

    impl<'a> GameTowns<'a> {
        fn new(source: &'a dyn GameWorld, file: usize, player: u64) -> Self {
            Self { source, file, player, owners: [0; crate::world::view::EE_WORLD_PLAYER_SLOTS], count: 0, counter: 0 }
        }
    }

    impl TownSplitHost for GameTowns<'_> {
        fn player(&self, index: u32) -> u64 {
            if self.player != 0 {
                return self.player;
            }
            self.owners.get(index as usize).copied().unwrap_or_default()
        }
        fn counter(&self) -> i32 {
            self.counter
        }
        fn players(&self) -> u32 {
            self.count
        }
        fn area(&self, town: u64) -> Vec<u8> {
            self.source.inspect(|world| crate::astar::cm_io::area_bytes(world, town))
        }
        fn debug(&mut self, text: &str) {
            ee_base::error::debug_out(text.as_bytes());
        }
        fn snapshot(&self, owner: u64, index: usize) -> SavedTown {
            use crate::units::player::PlayerQuery;
            self.source.inspect(|world| SavedSlot(index).query_in(world, owner))
        }
        fn edit_fields(&mut self, town: u64, edit: impl FnOnce(&mut EeTownFields)) {
            self.source.update(|world| {
                crate::astar::objects::with_town_fields_mut_in(world, town, edit).expect("live town");
            });
        }

        fn create(&mut self, player: u64, id: i32) -> u64 {
            crate::cp::town_game::new_town_in(self.source, player, id)
        }
        fn restore_area(&mut self, town: u64, bytes: &[u8]) -> bool {
            crate::astar::cm_io::read_area_bytes(town, bytes)
        }
        fn delete(&mut self, town: u64) {
            crate::cp::town_game::delete_town_in(self.source, town);
        }
        fn register_area(&mut self, town: u64) {
            crate::astar::cm_passes::register_player_area_in(self.source, town);
        }
        fn file(&mut self) -> impl FilePrims + SaveIo {
            crate::units::player_save::SaveCtx(self.file)
        }
        fn read_towns<R>(&self, player: u64, read: impl FnOnce(&[u64]) -> R) -> R {
            self.source.inspect(|world| {
                crate::units::player::with_player_in(world, player, |p| {
                    p.lists.as_deref().map(|l| read(&l[PlayerList::Towns]))
                })
                .flatten()
                .expect("live town owner")
            })
        }
        fn edit_towns(&mut self, player: u64, edit: impl FnOnce(&mut Vec<u64>)) {
            self.source.update(|world| {
                crate::units::player::with_player_mut_in(world, player, |p| {
                    p.lists.as_deref_mut().map(|l| edit(&mut l[PlayerList::Towns]))
                })
                .flatten()
                .expect("live town owner");
            });
        }
    }

    /// Snapshot the save header and player slots together before any file or town callbacks.
    pub fn writer(source: &dyn GameWorld, file: usize) -> TownSplit<GameTowns<'_>> {
        TownSplit::new(source.inspect(|world| {
            let mut game = GameTowns::new(source, file, 0);
            game.counter = world.area_ids.town;
            if let Some(view) = crate::world::WorldView::from_world(world) {
                let roster = view.rts();
                game.count = roster.get().mNumPlayers;
                game.owners = roster.get().mPlayers.map(|player| player as u64);
            }
            game
        }))
    }

    /// The towns' host of a load (`file`), or of player `player`'s repair, bound to `source`.
    pub fn host_in(source: &dyn GameWorld, file: usize, player: u64) -> TownSplit<GameTowns<'_>> {
        TownSplit::new(GameTowns::new(source, file, player))
    }
}

#[cfg(test)]
#[path = "town_split_tests.rs"]
mod tests;
