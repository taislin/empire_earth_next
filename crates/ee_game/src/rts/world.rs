//! `RTSWorld`'s bodies (LLE round 8, from `src/RTS Engine/RTS Engine/RTSWorld.cpp`): the world's construction and
//! teardown, the population limit split, the players' and the map's clearing, the checksum, the player and unit
//! lookups and the player slots. Simulation code (the oracle's seeds run every one of them).
//!
//! The class is `EEWorld` (`ee/EEWorld.h`: the original's pair EEWorld > RTSWorld folded into one class with no
//! virtuals, scenario/RTS lane round 3); RTSWorld's plain members are the Rust record `EeRtsWorldFields` (ee_sim
//! records.rs, a base of the class, reached through the C++ cast), the players' and the map's virtuals one-statement
//! shims of `Empire Earth.cpp` ([`WorldCpp`]); what were EEWorld's overrides are its Rust bodies, called directly.

use core::ffi::c_void;

use ee_sim::records::EeRtsWorldFields;
use ee_sim::units::player_body::TreeBinding;

/// `player_clear`'s shim: the player's `Clear` (ee_sim player_kind.rs).
#[cfg(not(test))]
fn player_clear(player: usize) {
    // SAFETY: the shim's contract: `player` is the world's live player
    ee_sim::units::player_kind::ee_units_player_clear(player as *mut core::ffi::c_void)
}

#[derive(Clone, Copy, Debug)]
pub struct PopulationRoster([u64; PLAYERS - 1]);

#[cfg(test)]
impl ee_base::shim::ShimArg for PopulationRoster {}

ee_base::cpp_shims! {
    trait WorldCpp;
    fn fields(world: usize) -> *mut EeRtsWorldFields = rust::fields;
    fn active_players(roster: PopulationRoster) -> u32 = rust::active_players;
    fn player_recount(roster: PopulationRoster) = rust::player_recount;
    fn player_delete(player: usize) = rust::player_delete;
    fn player_clear(player: usize) = self::player_clear;
    fn player_checksum(player: usize, checksum: usize) = rust::player_checksum;
    fn player_unit(player: usize, id: u32) -> usize = rust::player_unit;
    fn map_delete(map: usize) = rust::map_delete;
    fn checksum_add_world(checksum: usize, players: u32) = rust::checksum_add_world;
    fn update_population_limit(world: usize, recount: bool) = rust::update_population_limit;
}

/// The calls [`WorldCpp`] answers in Rust: what were the world's virtuals (EEWorld's bodies).
#[cfg(not(test))]
mod rust {
    use ee_sim::records::EeRtsWorldFields;
    /// `EEWorld` derives from `EeRtsWorldFields` at offset 0 (no virtuals).
    pub fn fields(world: usize) -> *mut EeRtsWorldFields {
        world as *mut EeRtsWorldFields
    }
    /// `delete (EEMap*)map`
    pub fn map_delete(map: usize) {
        if map != 0 {
            unreachable!("owned WorldHost deletes maps ({map:#x})");
        }
    }
    struct Checksum(usize);

    impl ee_sim::units::player_rest::ChecksumTarget for Checksum {
        fn target(&mut self) -> &mut ee_base::error::checksum::EeErrorChecksum {
            // SAFETY: RTSWorld supplies a live ESChecksum whose first member
            // points to the output. Each borrow ends before any game callback.
            unsafe { &mut **(self.0 as *const *mut ee_base::error::checksum::EeErrorChecksum) }
        }
    }
    pub fn checksum_add_world(checksum: usize, players: u32) {
        use ee_sim::units::player_rest::ChecksumTarget;
        Checksum(checksum).target().add(b"RTSWorld", players);
    }
    /// `EEPlayer::Delete` (gamecpp player_alloc.rs)
    pub fn player_delete(player: usize) {
        crate::gamecpp::player_alloc::delete(player)
    }
    /// `UpdatePlayerPopulationLimit` (EEWorld inherited RTSWorld's)
    pub fn update_population_limit(world: usize, recount: bool) {
        super::update_population_limit(&mut ee_base::shim::ShimFfi, world, recount)
    }
    /// `EEPlayer::IsActive`: not an observer, or the game over for it
    pub fn active_players(roster: super::PopulationRoster) -> u32 {
        ee_sim::units::player_units::active_player_count(&roster.0)
    }
    /// `EEPlayer::RecountPopulation`
    pub fn player_recount(roster: super::PopulationRoster) {
        ee_sim::units::player_units::recount_roster(&roster.0);
    }
    /// `EEPlayer::GetChecksum` (player_rest.rs)
    pub fn player_checksum(player: usize, checksum: usize) {
        // SAFETY: the live player and checksum
        ee_sim::units::player_rest::checksum(
            &mut ee_sim::units::player_rest::game::Game,
            player as u64,
            &mut Checksum(checksum),
        );
    }
    /// `EEPlayer::GetUnit` (`RTSPlayer::GetUnit`)
    pub fn player_unit(player: usize, id: u32) -> usize {
        ee_sim::units::player_units::player_unit(player as u64, id) as usize
    }
}

/// The players array's length (`mPlayers[17]`).
const PLAYERS: usize = 17;

/// The world's record (`RTSWorld`'s first base).
fn f<'a, C: WorldCpp>(c: &mut C, world: usize) -> &'a mut EeRtsWorldFields {
    crate::gamecpp::records::at_head_mut(c.fields(world) as usize, 0)
}
fn player<C: WorldCpp>(c: &mut C, world: usize, i: usize) -> usize {
    f(c, world).mPlayers[i] as usize
}
fn set_player_slot<C: WorldCpp>(
    c: &mut C,
    world: usize,
    i: usize,
    p: usize,
    binding: TreeBinding,
) -> Option<ee_sim::ids::TechTreeId> {
    f(c, world).mPlayers[i] = p as *mut _;
    #[cfg(not(test))]
    {
        let slot = ee_sim::ids::PlayerId::from_index(i)?;
        ee_sim::units::player_body::game::install_player(Some(slot), p as u64, binding)
    }
    #[cfg(test)]
    {
        let _ = binding;
        None
    }
}

fn count<C: WorldCpp>(c: &mut C, world: usize) -> u32 {
    f(c, world).mNumPlayers
}

/// `RTSWorld::RTSWorld`: the lock, no players or map, normal game speed and view, a population limit of 800.
pub fn construct<C: WorldCpp>(
    c: &mut C,
    world: usize,
    new_lock: &mut dyn FnMut() -> Result<*mut c_void, i32>,
    verify: &mut dyn FnMut(bool),
) {
    let r = f(c, world);
    match new_lock() {
        Ok(lock) => {
            r.mLock = lock.cast();
            verify(true);
        }
        Err(_) => verify(false),
    }
    r.mPlayers = [core::ptr::null_mut(); PLAYERS];
    r.mGameSpeed = 1.0;
    r.mCameraYaw = 0.0;
    r.mMap = core::ptr::null_mut();
    r.mCameraPitch = 0.0;
    r.mNumPlayers = 0;
    r.mPopulationLimit = 800;
}

/// `RTSWorld::~RTSWorld`: the lock, then the map.
pub fn destruct<C: WorldCpp>(c: &mut C, world: usize, free_lock: &mut dyn FnMut(*mut c_void)) {
    free_lock(f(c, world).mLock as *mut c_void);
    let map = f(c, world).mMap as usize;
    if map != 0 {
        c.map_delete(map);
    }
}

/// `RTSWorld::UpdatePlayerPopulationLimit`: the limit split among the active players (player 0 excluded; 0 with
/// none), then optionally every player's population recounted.
pub fn update_population_limit<C: WorldCpp>(c: &mut C, world: usize, recount: bool) {
    let n = count(c, world);
    let mut roster = PopulationRoster([0; PLAYERS - 1]);
    for i in 1..n as usize {
        roster.0[i - 1] = player(c, world, i) as u64;
    }
    let populated = roster.0.iter().any(|&p| p != 0);
    let active = if populated { c.active_players(roster) } else { 0 };
    let r = f(c, world);
    r.mPlayerPopulationLimit = (r.mPopulationLimit as u32).checked_div(active).map_or(0, |v| v as i32);
    if recount && populated {
        c.player_recount(roster);
    }
}

/// `RTSWorld::Clear`: every player deleted, then the map.
pub fn clear<C: WorldCpp>(c: &mut C, world: usize) {
    for i in 0..PLAYERS {
        let p = player(c, world, i);
        if p != 0 {
            c.player_delete(p);
        }
        set_player_slot(c, world, i, 0, TreeBinding::Keep);
    }
    delete_map(c, world);
}

fn delete_map<C: WorldCpp>(c: &mut C, world: usize) {
    let map = f(c, world).mMap as usize;
    if map != 0 {
        c.map_delete(map);
    }
    f(c, world).mMap = core::ptr::null_mut();
}

/// `RTSWorld::Reset`: every player cleared (kept), the map deleted.
pub fn reset<C: WorldCpp>(c: &mut C, world: usize) {
    for i in 0..PLAYERS {
        let p = player(c, world, i);
        if p != 0 {
            c.player_clear(p);
        }
    }
    delete_map(c, world);
}

/// `RTSWorld::GetChecksum`: every player's, then ("RTSWorld", the player count) (the map's was empty).
pub fn checksum<C: WorldCpp>(c: &mut C, world: usize, checksum: usize) {
    for i in 0..count(c, world) as usize {
        let p = player(c, world, i);
        if p != 0 {
            c.player_checksum(p, checksum);
        }
    }
    // (the map adds nothing: RTSMap's GetChecksum was empty)
    let n = count(c, world);
    c.checksum_add_world(checksum, n);
}

/// `RTSWorld::GetPlayerIndex`: the last index of the player among the counted ones, -1 if absent.
pub fn player_index<C: WorldCpp>(c: &mut C, world: usize, wanted: usize) -> i32 {
    let mut result = -1;
    for i in 0..count(c, world) as usize {
        if player(c, world, i) == wanted {
            result = i as i32;
        }
    }
    result
}

/// `RTSWorld::GetUnit`: the unit of an id through its player (the id's top byte), NULL past the counted players.
pub fn unit<C: WorldCpp>(c: &mut C, world: usize, id: u32) -> usize {
    let index = (id >> 24) as usize;
    if (index as u32) < count(c, world) {
        let p = player(c, world, index);
        return c.player_unit(p, id);
    }
    0
}

/// `RTSWorld::SetPlayer`: the old player deleted unless it is the same one.
pub fn set_player<C: WorldCpp>(
    c: &mut C,
    world: usize,
    index: usize,
    p: usize,
    binding: TreeBinding,
) -> Option<ee_sim::ids::TechTreeId> {
    let old = player(c, world, index);
    if p == old {
        #[cfg(not(test))]
        if matches!(binding, TreeBinding::Bind) {
            return ee_sim::units::player_body::game::install_player(None, p as u64, binding);
        }
        return None;
    }
    if old != 0 {
        c.player_delete(old);
    }
    set_player_slot(c, world, index, p, binding)
}

/// `RTSWorld::SetNumPlayers`: the count, then the limit re-split with a recount (a virtual).
pub fn set_num_players<C: WorldCpp>(c: &mut C, world: usize, n: u32) {
    f(c, world).mNumPlayers = n;
    c.update_population_limit(world, true);
}

/// `gWorld.GetUnit(id)`: the unit of an id in the one world, 0 if none (the unit tests have no world).
pub fn g_world_unit(id: u32) -> usize {
    #[cfg(not(test))]
    {
        let world = crate::gamecpp::records::g_world();
        unit(&mut ee_base::shim::ShimFfi, world, id)
    }
    #[cfg(test)]
    {
        let _ = id;
        0
    }
}

#[cfg(not(test))]
pub(crate) mod ffi {
    use super::*;
    use ee_base::shim::ShimFfi as Ffi;

    /// `RTSWorld::RTSWorld`.
    pub fn construct_direct(world: usize) {
        crate::sim_world::mark_lock_ready(true);
        let mut lock = || Ok(core::ptr::null_mut());
        let mut verify = |ok: bool| {
            if !ok {
                ee_base::error::verify(
                    "C:\\EEX\\RTS Engine\\RTS Engine\\RTSWorld.cpp",
                    49,
                    "TSScheduler::CreateReadWriteLock(this->mLock) == keseOK",
                );
            }
        };
        construct(&mut Ffi, world, &mut lock, &mut verify)
    }

    struct WorldHost<'a>(&'a crate::sim_world::WorldCell);

    impl WorldCpp for WorldHost<'_> {
        fn fields(&mut self, world: usize) -> *mut EeRtsWorldFields {
            Ffi.fields(world)
        }
        fn active_players(&mut self, roster: PopulationRoster) -> u32 {
            Ffi.active_players(roster)
        }
        fn player_recount(&mut self, roster: PopulationRoster) {
            Ffi.player_recount(roster);
        }
        fn player_delete(&mut self, player: usize) {
            Ffi.player_delete(player);
        }
        fn player_clear(&mut self, player: usize) {
            Ffi.player_clear(player);
        }
        fn player_checksum(&mut self, player: usize, checksum: usize) {
            Ffi.player_checksum(player, checksum);
        }
        fn player_unit(&mut self, player: usize, id: u32) -> usize {
            Ffi.player_unit(player, id)
        }
        fn map_delete(&mut self, map: usize) {
            if map != 0 {
                crate::gamecpp::app_direct_ops::st_delete_map(self.0, map);
            }
        }
        fn checksum_add_world(&mut self, checksum: usize, players: u32) {
            Ffi.checksum_add_world(checksum, players);
        }
        fn update_population_limit(&mut self, world: usize, recount: bool) {
            Ffi.update_population_limit(world, recount);
        }
    }

    /// `RTSWorld::Clear`.
    pub fn clear_direct(owner: &crate::sim_world::WorldCell, world: usize) {
        clear(&mut WorldHost(owner), world)
    }

    /// `RTSWorld::Reset`.
    pub fn reset_direct(owner: &crate::sim_world::WorldCell, world: usize) {
        reset(&mut WorldHost(owner), world)
    }

    /// `RTSWorld::GetChecksum`.
    pub fn checksum_direct(world: usize, checksum: usize) {
        super::checksum(&mut Ffi, world, checksum)
    }

    /// `RTSWorld::SetPlayer`.
    pub fn set_player_direct(
        world: usize,
        index: usize,
        player: usize,
        binding: TreeBinding,
    ) -> Option<ee_sim::ids::TechTreeId> {
        set_player(&mut Ffi, world, index, player, binding)
    }

    /// `RTSWorld::SetNumPlayers`.
    pub fn set_num_players_direct(world: usize, n: u32) {
        set_num_players(&mut Ffi, world, n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::shim::ShimFake;

    type World = EeRtsWorldFields;

    fn fake(w: &mut World) -> ShimFake {
        let mut c = ShimFake::default();
        c.answer("fields", &[w as *mut World as i64; 256]);
        c
    }

    fn world() -> Box<World> {
        let mut w = Box::new(World::default());
        w.mPlayers[0] = 10 as *mut _;
        w.mPlayers[1] = 11 as *mut _;
        w.mPlayers[3] = 13 as *mut _;
        w.mNumPlayers = 4;
        w.mPopulationLimit = 800;
        w.mMap = 0x70 as *mut _;
        w
    }

    #[test]
    fn the_limit_is_split_among_the_active_players_but_player_0() {
        let mut w = world();
        let mut c = fake(&mut w);
        c.answer("active_players", &[2]);
        update_population_limit(&mut c, 1, true);
        assert_eq!(w.mPlayerPopulationLimit, 400);
        let calls = c.calls();
        assert!(calls.contains("active_players(PopulationRoster([11, 0, 13, 0,"));
        assert!(calls.contains("player_recount(PopulationRoster([11, 0, 13, 0,"));
        assert_eq!(c.count("player_recount"), 1);
        let mut c = fake(&mut w);
        update_population_limit(&mut c, 1, false);
        assert_eq!(w.mPlayerPopulationLimit, 0, "no active player");
        assert_eq!(c.count("player_recount"), 0);
    }

    #[test]
    fn lookups_checksum_and_slots() {
        let mut w = world();
        let mut c = fake(&mut w);
        assert_eq!(player_index(&mut c, 1, 13), 3);
        assert_eq!(player_index(&mut c, 1, 99), -1);
        c.answer("player_unit", &[0x500]);
        assert_eq!(unit(&mut c, 1, 0x0300_0005), 0x500);
        assert!(c.calls().contains("player_unit(13, 50331653)"));
        assert_eq!(unit(&mut c, 1, 0x0700_0005), 0);
        let mut c = fake(&mut w);
        checksum(&mut c, 1, 9);
        let names: Vec<&str> =
            c.log.iter().map(|l| l.split('(').next().unwrap()).filter(|n| n.contains("checksum")).collect();
        assert_eq!(names, ["player_checksum", "player_checksum", "player_checksum", "checksum_add_world"]);
        let mut c = fake(&mut w);
        set_player(&mut c, 1, 3, 13, TreeBinding::Bind);
        assert_eq!(c.count("player_delete"), 0);
        set_player(&mut c, 1, 3, 14, TreeBinding::Bind);
        assert!(c.calls().contains("player_delete(13)"));
        assert_eq!(w.mPlayers[3] as usize, 14);
    }

    #[test]
    fn clear_deletes_and_reset_keeps_the_players() {
        let mut w = world();
        let mut c = fake(&mut w);
        reset(&mut c, 1);
        assert_eq!(c.count("player_clear"), 3);
        assert!(w.mMap.is_null());
        assert_eq!(w.mPlayers[1] as usize, 11);
        w.mMap = 0x71 as *mut _;
        let mut c = fake(&mut w);
        clear(&mut c, 1);
        assert_eq!(c.count("player_delete"), 3);
        assert!(w.mPlayers.iter().all(|p| p.is_null()));
        assert!(c.calls().contains("map_delete(113)"));
    }
}
