//! The C ABI behind `RTSRegisterUnit` / `RTSUnregisterUnit` / `RTSResolveUnitID` (`src/RTS Engine/Units/RTSUnit.cpp`).
//! Each world keeps the "no id" value (0xffffffff) out of it.
//! And the unit store's (`include/ee/EEUnitStore.h`; see `store`).

#[cfg(not(test))]
use crate::units::host::{GameHost, HostRef};
use crate::units::order::with_order;
use crate::units::store::{with_store, EeUnitRecord, EeUnitStoreCheck};
use std::collections::HashMap;
use std::ffi::c_void;

/// Addresses are opaque identities. Each registration and its deferred references are
/// updated under the same World borrow. Reload may temporarily install a second
/// generation before holders of the old unit release their references.
#[derive(Debug, Default)]
pub(crate) struct UnitIds {
    live: HashMap<u32, usize>,
    shadowed: Vec<(u32, usize)>,
    dying: Vec<(u32, usize)>,
    clearing: bool,
}

impl UnitIds {
    fn register(&mut self, id: u32, unit: usize) {
        if let Some(old) = self.live.insert(id, unit) {
            if old != 0 && old != unit {
                self.shadowed.push((id, old));
            }
        }
    }

    fn unregister(&mut self, id: u32, unit: usize) -> bool {
        self.shadowed.retain(|&entry| entry != (id, unit));
        if self.live.get(&id) == Some(&unit) {
            self.live.remove(&id);
            self.dying.push((id, unit));
            true
        } else {
            self.dying.retain(|&(_, address)| address != unit);
            false
        }
    }

    pub(super) fn resolve(&self, id: u32, referenced: bool) -> usize {
        if self.clearing {
            if let Some(&(_, unit)) = self.shadowed.iter().find(|&&(key, _)| key == id) {
                return unit;
            }
        }
        let live = self.live.get(&id).copied().unwrap_or(0);
        if live != 0 || !referenced {
            return live;
        }
        self.dying.iter().rev().find(|&&(key, _)| key == id).map_or(0, |&(_, unit)| unit)
    }
}

pub fn ee_units_register(id: u32, unit: *mut c_void) {
    crate::world::game_hooks::with_world_mut(|w| w.unit_ids.register(id, unit as usize));
}

/// The first FreeNode invalidates the unit. The last one releases its deferred entry.
pub fn ee_units_unregister(id: u32, unit: *mut c_void) -> bool {
    crate::world::game_hooks::with_world_mut(|w| w.unit_ids.unregister(id, unit as usize))
}

/// During reload, old holders release the oldest live unit, not the incoming generation.
pub fn ee_units_world_clearing(on: bool) {
    crate::world::game_hooks::with_world_mut(|w| w.unit_ids.clearing = on);
}

/// Resolve an active RTS ID in this world, respecting shadowed entries during reload.
/// The registry may retain a deferred address, so validate membership in the same arena.
pub fn resolve_unit_in(world: &crate::World, id: u32) -> Option<&crate::world::unit::Unit> {
    if id == crate::units::host::EE_UNIT_ID_NONE {
        return None;
    }
    let handle = world.unit_ids.resolve(id, false);
    world.units().get_by_handle(handle as u64)
}

/// Read an RTS id and its related records without releasing the World
/// between resolving the registry entry and following the link.
pub(super) fn with_resolved_id<R>(id: u32, referenced: bool, read: impl FnOnce(&crate::World, usize) -> R) -> R {
    crate::world::game_hooks::with_world(|w| read(w, w.unit_ids.resolve(id, referenced)))
}

pub fn ee_units_resolve(id: u32) -> *mut c_void {
    with_resolved_id(id, false, |_, handle| core::ptr::with_exposed_provenance_mut(handle))
}

/// A holder may still reference an invalidated unit until the last FreeNode.
pub fn ee_units_resolve_referenced(id: u32) -> *mut c_void {
    with_resolved_id(id, true, |_, handle| core::ptr::with_exposed_provenance_mut(handle))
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
    crate::world::game_hooks::with_world_mut(|w| w.unit_store.set(id, object, field, value))
}

/// Place a unit in the editor. Resolve its complex part, write the transform and
/// update the matching store record while the same World owns both.
pub fn place_complex_unit(handle: u64, matrix: [[f32; 4]; 4]) -> Option<()> {
    use crate::units::uc_body::{apply_unit_edit, EditTarget, UnitEdit};
    apply_unit_edit(EditTarget::ComplexOf(handle), UnitEdit::Transform(matrix))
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

/// Compare the stepped order and report a new peak count of missing records.
pub fn order_check(ids: &[u32]) -> (u32, Option<u32>) {
    crate::world::game_hooks::with_world_mut(|world| {
        let result = world.update_order.check(ids);
        let listed = world.update_order.ids().to_vec();
        world.with_unit_store_ctx(|store, diagnostics| {
            let missing = listed.iter().filter(|&&id| store.get(id).is_none()).count() as u32;
            (result, diagnostics.new_peak(missing))
        })
    })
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

/// `EEMExplore::Execute`'s body (`group::explore`) for the sender `player` (an `EEPlayer*`) and its selection
/// (`EEGroup*`), through the game's host calls.
#[cfg(not(test))]
pub fn ee_units_explore(player: *mut c_void, selection: *mut c_void) {
    crate::units::group::explore(&mut GameHost::live(), HostRef(player), HostRef(selection));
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
    crate::units::group::add_patrol_point(&mut GameHost::live(), HostRef(player), HostRef(selection), x, y);
}

/// `EEMAttackUnit::Execute`'s body (`group::attack_unit`) for the sender, its selection, the target id and the
/// queued and convert flags.
#[cfg(not(test))]
pub fn ee_units_attack_unit(player: *mut c_void, selection: *mut c_void, target: u32, queued: bool, convert: bool) {
    let (player, selection) = (HostRef(player), HostRef(selection));
    crate::units::group::attack_unit(&mut GameHost::live(), player, selection, target, queued, convert);
}

/// `EEMHealUnit::Execute`'s body (`group::heal_unit`) for the sender, its selection and the target id.
#[cfg(not(test))]
pub fn ee_units_heal_unit(player: *mut c_void, selection: *mut c_void, target: u32) {
    crate::units::group::heal_unit(&mut GameHost::live(), HostRef(player), HostRef(selection), target);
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
    let (player, selection) = (HostRef(player), HostRef(selection));
    let o = crate::units::group::PathToOptions { facing, forced, rotating, queued, group_movement };
    if let Some((nx, ny)) = crate::units::group::path_to(&mut GameHost::live(), player, selection, *x, *y, o) {
        *x = nx;
        *y = ny;
    }
}

/// `EEMAttackGround::Execute`'s body (`group::attack_ground`) for the sender `player` (an `EEPlayer*`), its selection
/// (`EEGroup*`) and the message's point, through the game's host calls.
#[cfg(not(test))]
pub fn ee_units_attack_ground(player: *mut c_void, selection: *mut c_void, x: f32, y: f32) {
    crate::units::group::attack_ground(&mut GameHost::live(), HostRef(player), HostRef(selection), x, y);
}

/// `EEMPatrol::Execute`'s body (`group::patrol`) for the sender, its selection and the message's target id.
#[cfg(not(test))]
pub fn ee_units_patrol(player: *mut c_void, selection: *mut c_void, target: i32) {
    crate::units::group::patrol(&mut GameHost::live(), HostRef(player), HostRef(selection), target);
}

/// `EEMGatherResource::Execute`'s body (`group::gather`) for the sender, its selection, the target id and the
/// queued flag.
#[cfg(not(test))]
pub fn ee_units_gather(player: *mut c_void, selection: *mut c_void, target: u32, queued: bool) {
    crate::units::group::gather(&mut GameHost::live(), HostRef(player), HostRef(selection), target, queued);
}

/// `EEMRepairUnit::Execute`'s body (`group::repair`) for the sender, its selection, the target id and the queued flag.
#[cfg(not(test))]
pub fn ee_units_repair(player: *mut c_void, selection: *mut c_void, target: u32, queued: bool) {
    crate::units::group::repair(&mut GameHost::live(), HostRef(player), HostRef(selection), target, queued);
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
    crate::units::group::build_wall(
        &mut GameHost::live(),
        HostRef(player),
        HostRef(selection),
        technology,
        (start_x, start_y),
        (end_x, end_y),
    );
}

/// `EEMUnloadTransport::Execute`'s body (`group::unload_transport`) for the sender, its selection and the tile.
#[cfg(not(test))]
pub fn ee_units_unload_transport(player: *mut c_void, selection: *mut c_void, x: i64, y: i64) {
    crate::units::group::unload_transport(&mut GameHost::live(), HostRef(player), HostRef(selection), x, y);
}

/// `EEMDropoffResource::Execute`'s body (`group::dropoff_resource`) for the sender, its selection and the drop-off id.
#[cfg(not(test))]
pub fn ee_units_dropoff_resource(player: *mut c_void, selection: *mut c_void, dropoff: u32) {
    crate::units::group::dropoff_resource(&mut GameHost::live(), HostRef(player), HostRef(selection), dropoff);
}

/// `EEMBuildUnit::Execute`'s body (`commands::build_unit`) for the sender, its selection, the technology, the tile
/// (the message's point through the original's `(long)` casts) and the queued flag.
#[cfg(not(test))]
pub fn ee_units_build_unit(player: *mut c_void, selection: *mut c_void, technology: i32, x: i64, y: i64, queued: bool) {
    crate::units::commands::build_unit(
        &mut GameHost::live(),
        HostRef(player),
        HostRef(selection),
        technology,
        x,
        y,
        queued,
    );
}

/// `EEMSmartFarmers::Execute`'s body (`commands::smart_farmers`) for the sender, its selection and the target id.
#[cfg(not(test))]
pub fn ee_units_smart_farmers(player: *mut c_void, selection: *mut c_void, target: u32) {
    crate::units::commands::smart_farmers(&mut GameHost::live(), HostRef(player), HostRef(selection), target);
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
    crate::units::rally::set_airport_command(
        &mut GameHost::live(),
        HostRef(player),
        HostRef(selection),
        x,
        y,
        command,
        target,
        queued != 0,
    );
}

/// `EEMSetRallyGoal::Execute`'s body (`rally::set_rally_goal`) for the sender, the building's id, the point, the
/// target id (-1: none) and the queued flag.
#[cfg(not(test))]
pub fn ee_units_set_rally_goal(player: *mut c_void, building: u32, x: f32, y: f32, target: i32, queued: u8) {
    crate::units::rally::set_rally_goal(&mut GameHost::live(), HostRef(player), building, x, y, target, queued != 0);
}

/// `EEMClearAirportCommands::Execute`'s body (`rally::clear_airport_commands`) for the sender's selection (null: none).
#[cfg(not(test))]
pub fn ee_units_clear_airport_commands(selection: *mut c_void) {
    crate::units::rally::clear_airport_commands(&mut GameHost::live(), HostRef(selection));
}

/// `EEMStopActiveGroup::Execute`'s body (`rally::stop_active_group`) for the sender's selection (null: none).
#[cfg(not(test))]
pub fn ee_units_stop_active_group(selection: *mut c_void) {
    crate::units::rally::stop_active_group(&mut GameHost::live(), HostRef(selection));
}

/// `EEMLoadGarrison::Execute`'s body (`boarding::load_garrison`) for the sender, its selection (null: none) and the
/// garrison's id.
#[cfg(not(test))]
pub fn ee_units_load_garrison(player: *mut c_void, selection: *mut c_void, garrison: u32) {
    crate::units::boarding::load_garrison(&mut GameHost::live(), HostRef(player), HostRef(selection), garrison);
}

/// `EEMLoadTransport::Execute`'s body (`boarding::load_transport`) for the sender, its selection (null: none), the
/// transport's id and the passenger's (-1: the selection).
#[cfg(not(test))]
pub fn ee_units_load_transport(player: *mut c_void, selection: *mut c_void, transport: u32, passenger: i32) {
    crate::units::boarding::load_transport(
        &mut GameHost::live(),
        HostRef(player),
        HostRef(selection),
        transport,
        passenger,
    );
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
    crate::units::research::research_technology(
        &mut GameHost::live(),
        HostRef(player),
        HostRef(selection),
        building,
        technology,
        five != 0,
    );
}

/// `EEMHackANewUnit::Execute`'s body (`hack::hack_new_unit`) for the sender, the message's class (-1: the sender's
/// cheat class), point and player id; returns the class the message keeps.
#[cfg(not(test))]
pub fn ee_units_hack_new_unit(sender: *mut c_void, unit_type: i32, x: f32, y: f32, player_id: i64) -> i32 {
    crate::units::hack::hack_new_unit(&mut GameHost::live(), HostRef(sender), unit_type, x, y, player_id)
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
    crate::units::commands::cast_calamity(
        &mut GameHost::live(),
        HostRef(player),
        HostRef(selection),
        caster,
        target,
        x,
        y,
        technology,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worlds_do_not_share_live_or_deferred_ids() {
        let mut a = crate::World::new();
        let mut b = crate::World::new();
        a.unit_ids.register(1, 123);
        b.unit_ids.register(1, 456);
        assert!(a.unit_ids.unregister(1, 123));
        assert_eq!(a.unit_ids.resolve(1, true), 123);
        a.clear();
        assert_eq!(a.unit_ids.resolve(1, true), 0);
        assert_eq!(b.unit_ids.resolve(1, false), 456);
    }

    #[test]
    fn active_unit_reads_follow_reload_and_reject_dead_and_foreign_handles() {
        use crate::world::unit::Unit;
        let mut world = crate::World::new();
        let (_, old) = world.units_mut().insert(Box::new(Unit::new(false)), false);
        let (_, new) = world.units_mut().insert(Box::new(Unit::new(false)), false);
        world.unit_ids.register(7, old as usize);
        world.unit_ids.register(7, new as usize);
        assert_eq!(resolve_unit_in(&world, 7).unwrap().as_handle(), new);
        world.unit_ids.clearing = true;
        assert_eq!(resolve_unit_in(&world, 7).unwrap().as_handle(), old);
        world.unit_ids.clearing = false;
        assert!(world.unit_ids.unregister(7, new as usize));
        assert!(resolve_unit_in(&world, 7).is_none());
        world.unit_ids.register(u32::MAX, old as usize);
        assert!(resolve_unit_in(&world, u32::MAX).is_none());
        let mut other = crate::World::new();
        other.unit_ids.register(7, old as usize);
        assert!(resolve_unit_in(&other, 7).is_none());
    }

    #[test]
    fn the_world_registry_round_trips() {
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
    fn linked_edits_follow_the_complex_link_and_reject_retired_parts() {
        use crate::units::uc_body::{apply_unit_edit, EditTarget, UnitEdit};
        use crate::world::{game_hooks::with_world_mut, Unit};
        let (parent, handle, part) = with_world_mut(|w| {
            let mut linked = Box::new(Unit::new(true));
            linked.complex.mPower = 13;
            linked.complex.mReloadTimer = 17;
            let (part, _) = w.units_mut().insert(linked, false);
            let mut unit = Box::new(Unit::new(false));
            unit.unit.mComplexUnit = Some(part);
            let (parent, handle) = w.units_mut().insert(unit, false);
            (parent, handle, part)
        });
        let matrix = [[42.; 4]; 4];
        place_complex_unit(handle, matrix).unwrap();
        apply_unit_edit(EditTarget::ComplexOf(handle), UnitEdit::ClearReload).unwrap();
        apply_unit_edit(EditTarget::ComplexOf(handle), UnitEdit::PowerFromStats).unwrap();
        with_world_mut(|w| {
            let linked = w.units().get(part).unwrap();
            assert_eq!(linked.physical_model.location.m, matrix);
            assert_eq!(linked.complex.mPower, 0); // absent stats
            assert_eq!(linked.complex.mReloadTimer, 0);
            assert_ne!(w.units().get(parent).unwrap().physical_model.location.m, matrix);
            w.units_mut().remove(part);
        });
        assert_eq!(place_complex_unit(handle, matrix), None);
        with_world_mut(|w| w.units_mut().remove(parent));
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
