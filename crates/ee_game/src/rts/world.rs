//! `RTSWorld`'s bodies (LLE round 8, from `src/RTS Engine/RTS Engine/RTSWorld.cpp`): the world's construction and
//! teardown, the population limit split, the players' and the map's clearing, the checksum, the player and unit
//! lookups, the placement queue and the player slots. Simulation code (the oracle's seeds run every one of them).
//!
//! The class is `EEWorld` (`ee/EEWorld.h`: the original's pair EEWorld > RTSWorld folded into one class with no
//! virtuals, scenario/RTS lane round 3); RTSWorld's plain members are the Rust record `EeRtsWorldFields` (ee_sim
//! records.rs, a base of the class, reached through the C++ cast), the players' and the map's virtuals one-statement
//! shims of `Empire Earth.cpp` ([`WorldCpp`]); what were EEWorld's overrides are its Rust bodies, called directly.

use core::ffi::c_void;

use ee_sim::records::EeRtsWorldFields;

/// `player_clear`'s shim: the player's `Clear` (ee_sim player_kind.rs).
#[cfg(not(test))]
fn player_clear(player: usize) {
    // SAFETY: the shim's contract: `player` is the world's live player
    ee_sim::units::player_kind::ee_units_player_clear(player as *mut core::ffi::c_void)
}

ee_base::cpp_shims! {
    trait WorldCpp;
    fn fields(world: usize) -> *mut EeRtsWorldFields = rust::fields;
    fn player_is_active(player: usize) -> bool = rust::player_is_active;
    fn player_recount(player: usize) = rust::player_recount;
    fn player_delete(player: usize) = rust::player_delete;
    fn player_clear(player: usize) = self::player_clear;
    fn player_checksum(player: usize, checksum: usize) = rust::player_checksum;
    fn player_unit(player: usize, id: u32) -> usize = rust::player_unit;
    fn map_delete(map: usize) = rust::map_delete;
    fn checksum_add_world(checksum: usize, players: u32) = rust::checksum_add_world;
    fn update_population_limit(world: usize, recount: bool) = rust::update_population_limit;
    fn place_queued_units(world: usize) = rust::place_queued_units;
    fn unit_reference(unit: usize) = ee_sim::units::unit_calls::shims::reference;
    fn unit_dereference(unit: usize) = ee_sim::units::unit_calls::shims::dereference;
}

/// The calls [`WorldCpp`] answers in Rust: what were the world's virtuals (EEWorld's bodies).
#[cfg(not(test))]
mod rust {
    use core::ffi::c_void;
    use ee_sim::records::EeRtsWorldFields;
    /// `EEWorld` derives from `EeRtsWorldFields` at offset 0 (no virtuals).
    pub fn fields(world: usize) -> *mut EeRtsWorldFields {
        world as *mut EeRtsWorldFields
    }
    /// `delete (EEMap*)map`
    pub fn map_delete(map: usize) {
        if map != 0 {
            crate::gamecpp::h(crate::gamecpp::EeGameCpp::StDeleteMap, map, &[]);
        }
    }
    /// `ioChecksum->AddChecksum("RTSWorld", inPlayers)`
    pub fn checksum_add_world(checksum: usize, players: u32) {
        // SAFETY: live `ESChecksum*` (pointer to `EeErrorChecksum` at offset 0)
        unsafe {
            let c = *(checksum as *const *mut ee_base::error::checksum::EeErrorChecksum);
            (*c).add(b"RTSWorld", players);
        }
    }
    /// `EEPlayer::Delete` (gamecpp player_alloc.rs)
    pub fn player_delete(player: usize) {
        crate::gamecpp::player_alloc::delete(player)
    }
    /// `UpdatePlayerPopulationLimit` (EEWorld inherited RTSWorld's)
    pub fn update_population_limit(world: usize, recount: bool) {
        // SAFETY: the live world
        unsafe { super::ffi::ee_rts_world_update_population_limit(world as *mut c_void, recount) }
    }
    /// `EEWorld::PlaceQueuedUnits`
    pub fn place_queued_units(world: usize) {
        crate::gamecpp::world::ee_gamecpp_world_place_queued(world as *mut c_void)
    }
    /// `EEPlayer::IsActive`: not an observer, or the game over for it
    pub fn player_is_active(player: usize) -> bool {
        use ee_sim::world::player_fields::{rts_of, saved_of};
        // SAFETY: the world's live player
        unsafe { !(*rts_of(player as u64)).mObserverMode || (*saved_of(player as u64)).mGameResult != 0 }
    }
    /// `EEPlayer::RecountPopulation` (`EEPlayerUnits(player, 4)`)
    pub fn player_recount(player: usize) {
        if let Some(refs) = ee_sim::units::player::refs_of(player as u64) {
            // SAFETY: the live player's refs
            unsafe {
                ee_sim::units::player_units::ee_units_player_units(&refs, 4, core::ptr::null_mut(), false, false)
            };
        }
    }
    /// `EEPlayer::GetChecksum` (player_rest.rs)
    pub fn player_checksum(player: usize, checksum: usize) {
        use ee_sim::units::player_rest::{game::ee_units_player_rest, EE_UNITS_PLAYER_REST_CHECKSUM};
        // SAFETY: the live player and checksum
        ee_units_player_rest(player as *mut c_void, EE_UNITS_PLAYER_REST_CHECKSUM, checksum as u64, 0, 0);
    }
    /// `EEPlayer::GetUnit` (`RTSPlayer::GetUnit`)
    pub fn player_unit(player: usize, id: u32) -> usize {
        crate::rts::units::ffi::ee_rts_player_unit(player as *mut c_void, id) as usize
    }
}

/// The players array's length (`mPlayers[17]`).
const PLAYERS: usize = 17;

/// The world's record (`RTSWorld`'s first base).
fn f<'a, C: WorldCpp>(c: &mut C, world: usize) -> &'a mut EeRtsWorldFields {
    // SAFETY: the C++ object's record, used before the next C++ call
    unsafe { &mut *c.fields(world) }
}
fn player<C: WorldCpp>(c: &mut C, world: usize, i: usize) -> usize {
    f(c, world).mPlayers[i] as usize
}
fn set_player_slot<C: WorldCpp>(c: &mut C, world: usize, i: usize, p: usize) {
    f(c, world).mPlayers[i] = p as *mut _;
    #[cfg(not(test))]
    if let Some(id) = ee_sim::ids::PlayerId::from_index(i) {
        let _old = crate::sim_world::with_world_mut(|w| {
            if p != 0 {
                // SAFETY: `p` was allocated as `Box<Player>` by `player_alloc::new` and ownership transfers to `World`
                let boxed = unsafe { Box::from_raw(p as *mut ee_sim::world::player::Player) };
                w.set_player(id, boxed)
            } else {
                w.take_player(id)
            }
        });
    }
}
fn count<C: WorldCpp>(c: &mut C, world: usize) -> u32 {
    f(c, world).mNumPlayers
}

/// `RTSWorld::RTSWorld`: the lock, no players or map, normal game speed and view, a population limit of 800.
pub fn construct<C: WorldCpp>(
    c: &mut C,
    world: usize,
    new_lock: &mut dyn FnMut(*mut *mut c_void) -> i32,
    verify: &mut dyn FnMut(bool),
) {
    let r = f(c, world);
    verify(new_lock(&mut r.mLock as *mut _ as *mut *mut c_void) == 0);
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
    let mut active: u32 = 0;
    for i in 1..n as usize {
        let p = player(c, world, i);
        if p != 0 && c.player_is_active(p) {
            active += 1;
        }
    }
    let r = f(c, world);
    r.mPlayerPopulationLimit = (r.mPopulationLimit as u32).checked_div(active).map_or(0, |v| v as i32);
    if !recount {
        return;
    }
    for i in 1..n as usize {
        let p = player(c, world, i);
        if p != 0 {
            c.player_recount(p);
        }
    }
}

/// `RTSWorld::Clear`: every player deleted, then the map.
pub fn clear<C: WorldCpp>(c: &mut C, world: usize) {
    for i in 0..PLAYERS {
        let p = player(c, world, i);
        if p != 0 {
            c.player_delete(p);
        }
        set_player_slot(c, world, i, 0);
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

/// The placement queue (the C++'s `RTSWorld::mQueuedPlacements`, a `std::vector` at +0x04 that put every later
/// member's offset at the standard library's mercy): (the unit, the unit to place it after), referenced while queued.
/// One world (gWorld).
static QUEUED: std::sync::Mutex<Vec<(usize, usize)>> = std::sync::Mutex::new(Vec::new());

fn queue() -> std::sync::MutexGuard<'static, Vec<(usize, usize)>> {
    QUEUED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The queued placements in their order (EEWorld::PlaceQueuedUnits' walk).
pub fn queued() -> Vec<(usize, usize)> {
    queue().clone()
}

/// The queue emptied -> its entries (the caller releases their units).
pub fn take_queued() -> Vec<(usize, usize)> {
    std::mem::take(&mut *queue())
}

/// `RTSWorld::FlushQueuedPlacements`: the queued units placed (a virtual), then released and the queue emptied.
pub fn flush_queued_placements<C: WorldCpp>(c: &mut C, world: usize) {
    c.place_queued_units(world);
    for (u, _) in take_queued() {
        c.unit_dereference(u);
    }
}

/// `RTSWorld::AddUnitEntry`: the unit referenced and queued for placement after another.
pub fn add_unit_entry<C: WorldCpp>(c: &mut C, _world: usize, unit: usize, after: usize) {
    c.unit_reference(unit);
    queue().push((unit, after));
}

/// `RTSWorld::SetPlayer`: the old player deleted unless it is the same one.
pub fn set_player<C: WorldCpp>(c: &mut C, world: usize, index: usize, p: usize) {
    let old = player(c, world, index);
    if p == old {
        return;
    }
    if old != 0 {
        c.player_delete(old);
    }
    set_player_slot(c, world, index, p);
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
    ///
    /// # Safety
    /// `world` is the C++ object under construction.
    pub unsafe fn ee_rts_world_construct(world: *mut c_void) {
        let mut lock = |slot: *mut *mut c_void| unsafe { ee_base::ts::ee_ts_lock_new(slot.cast()) };
        let mut verify = |ok: bool| {
            if !ok {
                ee_base::error::verify(
                    "C:\\EEX\\RTS Engine\\RTS Engine\\RTSWorld.cpp",
                    49,
                    "TSScheduler::CreateReadWriteLock(this->mLock) == keseOK",
                );
            }
        };
        construct(&mut Ffi, world as usize, &mut lock, &mut verify)
    }

    /// `RTSWorld::~RTSWorld`.
    ///
    /// `RTSWorld::UpdatePlayerPopulationLimit`.
    ///
    /// # Safety
    /// `world` is the live object.
    pub unsafe fn ee_rts_world_update_population_limit(world: *mut c_void, recount: bool) {
        update_population_limit(&mut Ffi, world as usize, recount)
    }

    /// `RTSWorld::Clear`.
    ///
    /// # Safety
    /// `world` is the live object.
    pub unsafe fn ee_rts_world_clear(world: *mut c_void) {
        clear(&mut Ffi, world as usize)
    }

    /// `RTSWorld::Reset`.
    ///
    /// # Safety
    /// `world` is the live object.
    pub unsafe fn ee_rts_world_reset(world: *mut c_void) {
        reset(&mut Ffi, world as usize)
    }

    /// `RTSWorld::GetChecksum`.
    ///
    /// # Safety
    /// `world` is the live object, `checksum` an `ESChecksum*`.
    pub unsafe fn ee_rts_world_checksum(world: *mut c_void, checksum: *mut c_void) {
        super::checksum(&mut Ffi, world as usize, checksum as usize)
    }

    /// `RTSWorld::FlushQueuedPlacements`.
    pub fn ee_rts_world_flush_queued_placements(world: *mut c_void) {
        flush_queued_placements(&mut Ffi, world as usize)
    }

    /// `RTSWorld::AddUnitEntry`.
    pub fn ee_rts_world_add_unit_entry(world: *mut c_void, unit: *mut c_void, after: *mut c_void) {
        add_unit_entry(&mut Ffi, world as usize, unit as usize, after as usize)
    }

    /// `RTSWorld::SetPlayer`.
    ///
    /// # Safety
    /// `world` is the live object; `index` < 17.
    pub unsafe fn ee_rts_world_set_player(world: *mut c_void, index: i32, player: *mut c_void) {
        set_player(&mut Ffi, world as usize, index as usize, player as usize)
    }

    /// `RTSWorld::SetNumPlayers`.
    ///
    /// # Safety
    /// `world` is the live object.
    pub unsafe fn ee_rts_world_set_num_players(world: *mut c_void, n: u32) {
        set_num_players(&mut Ffi, world as usize, n)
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
        c.answer("player_is_active", &[1, 1]);
        update_population_limit(&mut c, 1, true);
        assert_eq!(w.mPlayerPopulationLimit, 400);
        let calls = c.calls();
        assert!(calls.contains("player_is_active(11)") && calls.contains("player_is_active(13)"));
        assert!(!calls.contains("player_is_active(10)"));
        assert_eq!(c.count("player_recount"), 2);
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
        set_player(&mut c, 1, 3, 13);
        assert_eq!(c.count("player_delete"), 0);
        set_player(&mut c, 1, 3, 14);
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

    #[test]
    fn the_queue_is_placed_released_and_emptied() {
        let mut c = ShimFake::default();
        add_unit_entry(&mut c, 1, 5, 8);
        add_unit_entry(&mut c, 1, 6, 5);
        assert_eq!(queued(), [(5, 8), (6, 5)]);
        flush_queued_placements(&mut c, 1);
        assert_eq!(
            c.calls(),
            "unit_reference(5)\nunit_reference(6)\nplace_queued_units(1)\nunit_dereference(5)\nunit_dereference(6)"
        );
        assert!(queued().is_empty());
    }
}
