//! The C ABI behind `RTSRegisterUnit` / `RTSUnregisterUnit` / `RTSResolveUnitID` (`src/RTS Engine/Units/RTSUnit.cpp`).
//! One process-wide registry; the C++ keeps the "no id" value (0xffffffff) out of it.
//! And the unit store's (`include/ee/EEUnitStore.h`; see `store`).

use crate::units::order::with_order;
use crate::units::store::{with_store, EeUnitRecord, EeUnitStoreCheck};
use crate::units::Registry;
use std::ffi::c_void;

static REGISTRY: Registry<c_void> = Registry::new();

/// The live units whose id a later unit's registration took over, oldest first (id, unit). The registry names the
/// newest unit of an id; the older one stays here until it is unregistered. It happens when a saved game or the
/// scenario editor's ScenDefault is loaded while a world is up: `ReloadSavedGame` loads the save, then clears the old
/// world, and the loaded units take the ids the old world's units still hold.
static SHADOWED: std::sync::Mutex<Vec<(u32, usize)>> = std::sync::Mutex::new(Vec::new());
/// The world is being cleared (`EEWorld::Clear`): an id resolves to its oldest live unit.
static WORLD_CLEARING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Units invalidated (out of the registry and every list) whose references still keep them alive, oldest first:
/// `(id, unit)`. The original's holders kept pointers, so an id resolved while a reference was held still named the
/// unit; a holder that resolves the id it kept a reference on ([`ee_units_resolve_referenced`]) must keep finding it
/// until the last dereference frees it. [`ee_units_unregister`] adds the unit on the invalidation's `FreeNode` and
/// drops it on the freeing one.
static DYING: std::sync::Mutex<Vec<(u32, usize)>> = std::sync::Mutex::new(Vec::new());

fn dying() -> std::sync::MutexGuard<'static, Vec<(u32, usize)>> {
    DYING.lock().unwrap_or_else(|e| e.into_inner())
}

fn shadowed() -> std::sync::MutexGuard<'static, Vec<(u32, usize)>> {
    SHADOWED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Makes `id` resolve to `unit` (`RTSPlayer::InsertUnit`); a live unit it replaces is kept as shadowed.
pub fn ee_units_register(id: u32, unit: *mut c_void) {
    let old = REGISTRY.resolve(id);
    if !old.is_null() && old != unit {
        shadowed().push((id, old as usize));
    }
    REGISTRY.register(id, unit);
}

/// Clears `id`'s entry if it still names `unit` (`RTSUnit::FreeNode`); returns whether it did. A shadowed `unit`
/// of `id` is dropped either way.
///
/// The invalidation's `FreeNode` (the entry still names `unit`) keeps the unit in [`DYING`]: a holder that resolves
/// its id while a reference keeps it alive still finds it. The last dereference's `FreeNode` (the entry is gone)
/// drops it, the object freed.
pub fn ee_units_unregister(id: u32, unit: *mut c_void) -> bool {
    {
        let mut s = shadowed();
        if !s.is_empty() {
            s.retain(|&(i, u)| !(i == id && u == unit as usize));
        }
    }
    let removed = REGISTRY.unregister(id, unit);
    let mut d = dying();
    if removed {
        d.push((id, unit as usize));
    } else {
        d.retain(|&(_, u)| u != unit as usize);
    }
    removed
}

/// The world's clear starts (`on`) or ends (`EEWorld::Clear`). While it runs, an id resolves to the unit that has
/// held it longest: the old world's, whose holders (the active lists, the herds) release their references by id
/// while a reload's loaded units already hold the same ids (issue #8: releasing the newest unit of the id freed a
/// loaded unit that was still valid). The original's holders kept pointers.
pub fn ee_units_world_clearing(on: bool) {
    WORLD_CLEARING.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// The object registered under `id`, or null (`EEUnitHandle<T>::Get`); while the world is cleared, the oldest live
/// unit of the id ([`ee_units_world_clearing`]).
pub fn ee_units_resolve(id: u32) -> *mut c_void {
    if WORLD_CLEARING.load(std::sync::atomic::Ordering::Relaxed) {
        let s = shadowed();
        if let Some(&(_, u)) = s.iter().find(|&&(i, _)| i == id) {
            return u as *mut c_void;
        }
    }
    REGISTRY.resolve(id)
}

/// The unit a holder that kept a reference on it resolves by id: the registered unit, else one invalidated but not
/// yet freed ([`DYING`]). The original's holders kept pointers, so a unit it invalidated (out of every list) was
/// still reached while a reference kept it alive; resolving a dead unit's id to null made their Rust twins read
/// through null (path_done's `mBoundedPathTiles.clear()`, the active lists' reference count). Null when no unit of
/// the id is alive at all.
pub fn ee_units_resolve_referenced(id: u32) -> *mut c_void {
    // while the world is cleared after a reload has registered its own units, an id held by the old world's lists
    // is the old world's (shadowed) unit, as `ee_units_resolve` answers: the new one under the id is not theirs
    if WORLD_CLEARING.load(std::sync::atomic::Ordering::Relaxed) {
        if let Some(&(_, u)) = shadowed().iter().find(|&&(i, _)| i == id) {
            return core::ptr::with_exposed_provenance_mut(u);
        }
    }
    let live = REGISTRY.resolve(id);
    if !live.is_null() {
        return live;
    }
    // the newest dying unit of the id (an older one is a freed id's, if it was reused)
    dying().iter().rev().find(|&&(i, _)| i == id).map_or(core::ptr::null_mut(), |&(_, u)| u as *mut c_void)
}

/// A unit enters a player's list: its record (replacing any under its id).
pub fn store_insert(record: EeUnitRecord) {
    with_store(|s| s.insert(record));
}

/// The twenty-sixth round's: a record's object records (the C++ `Fill` passes its unit's base subobjects, 0 for
/// a record its class does not have) and its mirrored values read from them (`store::refresh`).
pub fn store_set_fields(record: &mut EeUnitRecord, rts: u64, unit: u64, complex: u64) {
    record.rts_fields = rts;
    record.unit_fields = unit;
    record.complex_fields = complex;
    // what an object of a lesser class has of the pointer members' values (the refresh sets the others)
    record.category = -1;
    record.unit_type = -1;
    record.goal_kind = -1;
    crate::units::store::refresh(record);
}

/// A unit leaves its player's list (or is freed): the record of that object, if it is the one under the id.
pub fn ee_units_store_remove(id: u32, object: u64) -> bool {
    with_store(|s| s.remove(id, object))
}

/// A player object goes: the records of its list. The count removed.
pub fn ee_units_store_clear_player(player: u64) -> u32 {
    with_store(|s| s.clear_player(player)) as u32
}

/// A holder's write (`EE_UNIT_FIELD_*`); ignored unless the record under `id` is `object`'s.
pub fn ee_units_store_set(id: u32, object: u64, field: u32, value: i64) -> bool {
    with_store(|s| s.set(id, object, field, value))
}

/// The location's write (`EEUnitStoreModel`'s setters): x, y and z as float bits, in one call; ignored unless the
/// record under `id` is `object`'s.
pub fn ee_units_store_set_location(id: u32, object: u64, x: u32, y: u32, z: u32) -> bool {
    with_store(|s| {
        s.set(id, object, crate::units::store::EE_UNIT_FIELD_LOCATION_X, i64::from(x))
            && s.set(id, object, crate::units::store::EE_UNIT_FIELD_LOCATION_Y, i64::from(y))
            && s.set(id, object, crate::units::store::EE_UNIT_FIELD_LOCATION_Z, i64::from(z))
    })
}

/// The out-of-sync checksum's flag 2 over the store's units on the map (`Store::checksum_flag2`).
pub fn ee_units_store_checksum_flag2() -> u64 {
    with_store(|s| s.checksum_flag2())
}

/// The number of stepped units listed.
pub fn ee_units_order_count() -> u32 {
    with_order(|o| o.len()) as u32
}

/// The stepped list replaced by `ids` in order (a load's reorder).
pub fn order_reset(ids: &[u32]) {
    with_order(|o| o.reset(ids));
}

/// TEST ONLY: the deque's `ids` (in its order) against the list (`UpdateOrder::check`: 0 the same, else the
/// first differing index plus 1) and the number of listed ids with no store record.
pub fn order_check(ids: &[u32]) -> (u32, u32) {
    let (result, listed) = with_order(|o| (o.check(ids), o.ids().to_vec()));
    let unrecorded = with_store(|s| listed.iter().filter(|&&id| s.get(id).is_none()).count()) as u32;
    (result, unrecorded)
}

/// The number of records.
pub fn ee_units_store_count() -> u32 {
    with_store(|s| s.len()) as u32
}

/// TEST ONLY: the objects' fields (every unit of every player's list) against the records.
pub fn store_check(objects: &[EeUnitRecord]) -> EeUnitStoreCheck {
    with_store(|s| s.check(objects))
}

/// A unit made out of every list (a shot): its record by object (`Store::insert_unlisted`).
pub fn store_insert_unlisted(record: EeUnitRecord) {
    with_store(|s| s.insert_unlisted(record));
}

/// TEST ONLY: the unlisted records' objects.
pub fn store_unlisted() -> Vec<u64> {
    with_store(|s| s.unlisted_objects())
}

/// TEST ONLY: the unlisted records against `objects`: the mismatches (`out`'s first id and field when it had none).
pub fn store_check_unlisted(objects: &[EeUnitRecord], out: &mut EeUnitStoreCheck) -> u32 {
    with_store(|s| s.check_unlisted(objects, out))
}

/// The out-of-sync checksum's flag 1 over the store's units on the map (`Store::checksum_flag1`).
pub fn ee_units_store_checksum_flag1() -> u64 {
    with_store(|s| s.checksum_flag1())
}

/// TEST ONLY: the world's unit chain (their ids and objects, in order) against the records' on-map
/// flags (`Store::check_on_map`); the mismatches.
pub fn store_check_on_map(ids: &[u32], objects: &[u64]) -> u32 {
    let chain: Vec<(u32, u64)> = ids.iter().copied().zip(objects.iter().copied()).collect();
    with_store(|s| s.check_on_map(&chain))
}

/// The box selection's pick over the store (`EEPlayer::SelectUnits`; `select::select_pick`).
pub fn select_pick(player: u64, ids: &[u32]) -> Vec<u32> {
    let mut picked = Vec::with_capacity(ids.len());
    if !ids.is_empty() {
        with_store(|s| crate::units::select::select_pick(s, player, ids, &mut picked));
    }
    picked
}

/// `EEActiveGroup::Fill`'s test over the store (`group::fill_members`): the indices into `ids` of the units an active
/// group takes for `slot`, in order.
pub fn fill_members(ids: &[u32], slot: i64) -> Vec<u32> {
    let mut taken = Vec::with_capacity(ids.len());
    if !ids.is_empty() {
        with_store(|s| crate::units::group::fill_members(s, ids, slot, &mut taken));
    }
    taken
}

/// The bodies' host: the game's, or the dry host over it while this thread runs a dry sweep (`dry`, TEST ONLY).
#[cfg(not(test))]
macro_rules! with_host {
    ($host:ident => $body:block) => {
        if crate::units::dry::active() {
            let mut $host = crate::units::dry::DryHost { game: crate::units::host::game::GameHost };
            $body
        } else {
            let mut $host = crate::units::host::game::GameHost;
            $body
        }
    };
}

/// `EEMExplore::Execute`'s body (`group::explore`) for the sender `player` (an `EEPlayer*`) and its selection
/// (`EEGroup*`), through the game's host calls.
#[cfg(not(test))]
pub fn ee_units_explore(player: *mut c_void, selection: *mut c_void) {
    with_host!(host => {
        crate::units::group::explore(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
        );
    })
}

/// `EEActiveGroup::KeepGroundAttackers`' test over the store (`group::keeps_ground_attacker`): whether the group keeps
/// the unit.
pub fn ee_units_keeps_ground_attacker(id: u32) -> bool {
    with_store(|s| crate::units::group::keeps_ground_attacker(s.get(id)))
}

/// `EEActiveGroup::KeepNonCitizens`' test over the store (`group::keeps_non_citizen`): whether the group keeps the
/// unit.
pub fn ee_units_keeps_non_citizen(id: u32) -> bool {
    with_store(|s| crate::units::group::keeps_non_citizen(s.get(id)))
}

/// `EEMAddPatrolPoint::Execute`'s body (`group::add_patrol_point`) for the sender, its selection and the point.
#[cfg(not(test))]
pub fn ee_units_add_patrol_point(player: *mut c_void, selection: *mut c_void, x: f32, y: f32) {
    with_host!(host => {
        crate::units::group::add_patrol_point(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            x,
            y,
        );
    })
}

/// `EEMAttackUnit::Execute`'s body (`group::attack_unit`) for the sender, its selection, the target id and the
/// queued and convert flags.
#[cfg(not(test))]
pub fn ee_units_attack_unit(player: *mut c_void, selection: *mut c_void, target: u32, queued: bool, convert: bool) {
    with_host!(host => {
        let (player, selection) = (crate::units::host::HostRef(player), crate::units::host::HostRef(selection));
        crate::units::group::attack_unit(&mut host, player, selection, target, queued, convert);
    })
}

/// `EEMHealUnit::Execute`'s body (`group::heal_unit`) for the sender, its selection and the target id.
#[cfg(not(test))]
pub fn ee_units_heal_unit(player: *mut c_void, selection: *mut c_void, target: u32) {
    with_host!(host => {
        crate::units::group::heal_unit(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            target,
        );
    })
}

/// `EEMPathTo::Execute`'s body (`group::path_to`) for the sender, its selection, the message's point (read, and
/// written back as the body adjusted it) and its options.
#[cfg(not(test))]
#[allow(clippy::too_many_arguments)]
pub fn ee_units_path_to(
    player: *mut c_void,
    selection: *mut c_void,
    x: &mut f32,
    y: &mut f32,
    facing: f32,
    forced: bool,
    rotating: bool,
    queued: bool,
    group_movement: bool,
) {
    with_host!(host => {
        let (player, selection) = (crate::units::host::HostRef(player), crate::units::host::HostRef(selection));
        let o = crate::units::group::PathToOptions { facing, forced, rotating, queued, group_movement };
        if let Some((nx, ny)) = crate::units::group::path_to(&mut host, player, selection, *x, *y, o) {
            *x = nx;
            *y = ny;
        }
    })
}

/// `EEMAttackGround::Execute`'s body (`group::attack_ground`) for the sender `player` (an `EEPlayer*`), its selection
/// (`EEGroup*`) and the message's point, through the game's host calls.
#[cfg(not(test))]
pub fn ee_units_attack_ground(player: *mut c_void, selection: *mut c_void, x: f32, y: f32) {
    with_host!(host => {
        crate::units::group::attack_ground(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            x,
            y,
        );
    })
}

/// `EEMPatrol::Execute`'s body (`group::patrol`) for the sender, its selection and the message's target id.
#[cfg(not(test))]
pub fn ee_units_patrol(player: *mut c_void, selection: *mut c_void, target: i32) {
    with_host!(host => {
        crate::units::group::patrol(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            target,
        );
    })
}

/// `EEMGatherResource::Execute`'s body (`group::gather`) for the sender, its selection, the target id and the
/// queued flag.
#[cfg(not(test))]
pub fn ee_units_gather(player: *mut c_void, selection: *mut c_void, target: u32, queued: bool) {
    with_host!(host => {
        crate::units::group::gather(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            target,
            queued,
        );
    })
}

/// `EEMRepairUnit::Execute`'s body (`group::repair`) for the sender, its selection, the target id and the queued flag.
#[cfg(not(test))]
pub fn ee_units_repair(player: *mut c_void, selection: *mut c_void, target: u32, queued: bool) {
    with_host!(host => {
        crate::units::group::repair(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            target,
            queued,
        );
    })
}

/// `EEActiveGroup::KeepCitizens`' test over the store (`group::keeps_citizen`): whether the group keeps the unit.
pub fn ee_units_keeps_citizen(id: u32) -> bool {
    with_store(|s| crate::units::group::keeps_citizen(s.get(id)))
}

/// `EEMBuildWall::Execute`'s body (`group::build_wall`) for the message's player, its selection, the technology and
/// the wall's two points.
#[cfg(not(test))]
pub fn ee_units_build_wall(
    player: *mut c_void,
    selection: *mut c_void,
    technology: i32,
    start_x: f32,
    start_y: f32,
    end_x: f32,
    end_y: f32,
) {
    with_host!(host => {
        crate::units::group::build_wall(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            technology,
            (start_x, start_y),
            (end_x, end_y),
        );
    })
}

/// `EEMUnloadTransport::Execute`'s body (`group::unload_transport`) for the sender, its selection and the tile.
#[cfg(not(test))]
pub fn ee_units_unload_transport(player: *mut c_void, selection: *mut c_void, x: i64, y: i64) {
    with_host!(host => {
        crate::units::group::unload_transport(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            x,
            y,
        );
    })
}

/// `EEMDropoffResource::Execute`'s body (`group::dropoff_resource`) for the sender, its selection and the drop-off id.
#[cfg(not(test))]
pub fn ee_units_dropoff_resource(player: *mut c_void, selection: *mut c_void, dropoff: u32) {
    with_host!(host => {
        crate::units::group::dropoff_resource(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            dropoff,
        );
    })
}

/// `EEMBuildUnit::Execute`'s body (`commands::build_unit`) for the sender, its selection, the technology, the tile
/// (the message's point through the original's `(long)` casts) and the queued flag.
#[cfg(not(test))]
pub fn ee_units_build_unit(player: *mut c_void, selection: *mut c_void, technology: i32, x: i64, y: i64, queued: bool) {
    with_host!(host => {
        crate::units::commands::build_unit(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            technology,
            x,
            y,
            queued,
        );
    })
}

/// `EEMSmartFarmers::Execute`'s body (`commands::smart_farmers`) for the sender, its selection and the target id.
#[cfg(not(test))]
pub fn ee_units_smart_farmers(player: *mut c_void, selection: *mut c_void, target: u32) {
    with_host!(host => {
        crate::units::commands::smart_farmers(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            target,
        );
    })
}

/// `EEMSetAirportCommand::Execute`'s body (`rally::set_airport_command`) for the sender, its selection (null: none),
/// the point, the command, the target id (-1: none) and the queued flag.
#[cfg(not(test))]
#[allow(clippy::too_many_arguments)]
pub fn ee_units_set_airport_command(
    player: *mut c_void,
    selection: *mut c_void,
    x: f32,
    y: f32,
    command: i32,
    target: i32,
    queued: u8,
) {
    with_host!(host => {
        crate::units::rally::set_airport_command(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            x,
            y,
            command,
            target,
            queued != 0,
        );
    })
}

/// `EEMSetRallyGoal::Execute`'s body (`rally::set_rally_goal`) for the sender, the building's id, the point, the
/// target id (-1: none) and the queued flag.
#[cfg(not(test))]
pub fn ee_units_set_rally_goal(player: *mut c_void, building: u32, x: f32, y: f32, target: i32, queued: u8) {
    with_host!(host => {
        crate::units::rally::set_rally_goal(
            &mut host,
            crate::units::host::HostRef(player),
            building,
            x,
            y,
            target,
            queued != 0,
        );
    })
}

/// `EEMClearAirportCommands::Execute`'s body (`rally::clear_airport_commands`) for the sender's selection (null: none).
#[cfg(not(test))]
pub fn ee_units_clear_airport_commands(selection: *mut c_void) {
    with_host!(host => {
        crate::units::rally::clear_airport_commands(&mut host, crate::units::host::HostRef(selection));
    })
}

/// `EEMStopActiveGroup::Execute`'s body (`rally::stop_active_group`) for the sender's selection (null: none).
#[cfg(not(test))]
pub fn ee_units_stop_active_group(selection: *mut c_void) {
    with_host!(host => {
        crate::units::rally::stop_active_group(&mut host, crate::units::host::HostRef(selection));
    })
}

/// `EEMLoadGarrison::Execute`'s body (`boarding::load_garrison`) for the sender, its selection (null: none) and the
/// garrison's id.
#[cfg(not(test))]
pub fn ee_units_load_garrison(player: *mut c_void, selection: *mut c_void, garrison: u32) {
    with_host!(host => {
        crate::units::boarding::load_garrison(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            garrison,
        );
    })
}

/// `EEMLoadTransport::Execute`'s body (`boarding::load_transport`) for the sender, its selection (null: none), the
/// transport's id and the passenger's (-1: the selection).
#[cfg(not(test))]
pub fn ee_units_load_transport(player: *mut c_void, selection: *mut c_void, transport: u32, passenger: i32) {
    with_host!(host => {
        crate::units::boarding::load_transport(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            transport,
            passenger,
        );
    })
}

/// `EEMResearchTechnology::Execute`'s body (`research::research_technology`) for the sender, its selection (null:
/// none), the clicked building's id, the technology and the five-times flag.
#[cfg(not(test))]
pub fn ee_units_research_technology(
    player: *mut c_void,
    selection: *mut c_void,
    building: u32,
    technology: i32,
    five: u8,
) {
    with_host!(host => {
        crate::units::research::research_technology(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            building,
            technology,
            five != 0,
        );
    })
}

/// `EEMHackANewUnit::Execute`'s body (`hack::hack_new_unit`) for the sender, the message's class (-1: the sender's
/// cheat class), point and player id; returns the class the message keeps.
#[cfg(not(test))]
pub fn ee_units_hack_new_unit(sender: *mut c_void, unit_type: i32, x: f32, y: f32, player_id: i64) -> i32 {
    with_host!(host => {
        crate::units::hack::hack_new_unit(&mut host, crate::units::host::HostRef(sender), unit_type, x, y, player_id)
    })
}

/// `EEMCastCalamity::Execute`'s body (`commands::cast_calamity`) for the sender, its selection, the caster id, the
/// target id (-1: none), the tile and the technology.
#[cfg(not(test))]
pub fn ee_units_cast_calamity(
    player: *mut c_void,
    selection: *mut c_void,
    caster: u32,
    target: i32,
    x: i32,
    y: i32,
    technology: i32,
) {
    with_host!(host => {
        crate::units::commands::cast_calamity(
            &mut host,
            crate::units::host::HostRef(player),
            crate::units::host::HostRef(selection),
            caster,
            target,
            x,
            y,
            technology,
        );
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_process_registry_round_trips() {
        // ids no other test of this crate uses (the static is shared by the test binary's threads)
        let id = 0xfe00_0042;
        let unit = 0x1000usize as *mut c_void;
        assert!(ee_units_resolve(id).is_null());
        ee_units_register(id, unit);
        assert_eq!(ee_units_resolve(id), unit);
        assert!(!ee_units_unregister(id, 0x2000usize as *mut c_void));
        assert!(ee_units_unregister(id, unit));
        assert!(ee_units_resolve(id).is_null());
    }

    #[test]
    fn a_referenced_unit_resolves_after_invalidation_until_it_is_freed() {
        // ids no other test of this crate uses (the static is shared by the test binary's threads)
        let id = 0xfe00_0044;
        let unit = 0x5000usize as *mut c_void;
        ee_units_register(id, unit);
        assert_eq!(ee_units_resolve_referenced(id), unit);
        // the invalidation's FreeNode: out of the registry, still referenced (a path node, an active list)
        assert!(ee_units_unregister(id, unit));
        assert!(ee_units_resolve(id).is_null());
        assert_eq!(ee_units_resolve_referenced(id), unit);
        // the freeing FreeNode: the last reference went
        assert!(!ee_units_unregister(id, unit));
        assert!(ee_units_resolve_referenced(id).is_null());
    }

    #[test]
    fn a_unit_whose_id_is_taken_over_resolves_while_the_world_clears() {
        // (ids no other test uses; the clearing flag is process-wide: only this test sets it)
        let id = 0xfe00_0043;
        let (old, new) = (0x3000usize as *mut c_void, 0x4000usize as *mut c_void);
        ee_units_register(id, old);
        ee_units_register(id, new); // a loaded unit takes the id while the old one lives
        assert_eq!(ee_units_resolve(id), new);
        ee_units_world_clearing(true);
        assert_eq!(ee_units_resolve(id), old);
        ee_units_register(id, new); // the same unit again: nothing new shadowed
        assert!(!ee_units_unregister(id, old)); // the old one freed: the entry stays the new one's
        assert_eq!(ee_units_resolve(id), new);
        ee_units_world_clearing(false);
        assert!(ee_units_unregister(id, new));
        assert!(ee_units_resolve(id).is_null());
    }

    #[test]
    fn the_store_round_trips_through_the_abi() {
        // ids and a player no other test of this crate uses
        let rec = EeUnitRecord {
            id: 0xfc00_0007,
            owner: 0xfc,
            object: 0x4000,
            player: 0xfc00,
            goal_kind: -1,
            ..Default::default()
        };
        store_insert(rec);
        assert!(ee_units_store_set(rec.id, 0x4000, crate::units::store::EE_UNIT_FIELD_HIT_POINTS, 55));
        let out = with_store(|s| s.get(rec.id).copied()).unwrap();
        assert_eq!(out.hit_points, 55);
        assert!(ee_units_store_count() >= 1);
        assert!(!ee_units_store_remove(rec.id, 0x4001));
        assert!(ee_units_store_remove(rec.id, 0x4000));
        assert!(with_store(|s| s.get(rec.id).copied()).is_none());
        store_insert(rec);
        assert_eq!(ee_units_store_clear_player(0xfc00), 1);
    }

    #[test]
    fn the_pick_reads_the_process_store() {
        // ids and a player no other test of this crate uses
        let rec = |id: u32| EeUnitRecord {
            id,
            owner: 0xfb,
            object: 0x7000 + id as u64,
            player: 0xfb00,
            object_kind: crate::units::kinds::EE_OBJECT_COMPLEX_UNIT,
            complex: crate::units::store::EE_UNIT_COMPLEX_SELF,
            valid: 1,
            built: 1,
            goal_kind: -1,
            ..Default::default()
        };
        for id in [0xfb00_0001, 0xfb00_0002] {
            store_insert(rec(id));
        }
        let ids = [0xfb00_0002u32, 0xfb00_0009, 0xfb00_0001, 0xfb00_0002];
        assert_eq!(select_pick(0xfb00, &ids), &[0xfb00_0002, 0xfb00_0001]);
        assert!(select_pick(0xfb00, &[]).is_empty());
        assert_eq!(ee_units_store_clear_player(0xfb00), 2);
    }

    #[test]
    fn fill_reads_the_process_store() {
        // ids and a player no other test of this crate uses
        let rec = |id: u32, hit_points: i64| EeUnitRecord {
            id,
            player: 0xfa00,
            valid: 1,
            hit_points,
            domains: crate::units::group::EE_MOVEMENT_LAND,
            ..Default::default()
        };
        for (id, hp) in [(0xfa00_0001, 5), (0xfa00_0002, 0)] {
            store_insert(rec(id, hp));
        }
        let ids = [0xfa00_0002u32, 0xfa00_0009, 0xfa00_0001];
        assert_eq!(fill_members(&ids, 2), &[2]);
        assert!(fill_members(&ids, 1).is_empty());
        assert!(fill_members(&[], 0).is_empty());
        assert_eq!(ee_units_store_clear_player(0xfa00), 2);
    }

    #[test]
    fn the_ground_attackers_test_reads_the_process_store() {
        // an id and a player no other test of this crate uses
        let rec = EeUnitRecord { id: 0xf900_0001, player: 0xf900, can_attack_ground: 1, ..Default::default() };
        store_insert(rec);
        assert!(ee_units_keeps_ground_attacker(0xf900_0001));
        assert!(!ee_units_keeps_ground_attacker(0xf900_0002));
        assert_eq!(ee_units_store_clear_player(0xf900), 1);
        assert!(!ee_units_keeps_ground_attacker(0xf900_0001));
    }
}
