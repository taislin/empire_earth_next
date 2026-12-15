//! RTS unit ID resolution, active unit selection, and orders.
//! Each World reserves 0xffffffff for units without an assigned ID.

#[cfg(not(test))]
use crate::netmsg::bodies::{Order, OrderResult};
#[cfg(not(test))]
use crate::units::host::{GameHost, HostRef};
use std::collections::HashMap;
#[cfg(test)]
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
    #[cfg(test)]
    pub(crate) fn reload_fixture(units: &[(u32, u64)], clearing: bool) -> Self {
        let mut ids = Self { clearing, ..Self::default() };
        for &(id, handle) in units {
            ids.register(id, handle as usize);
        }
        ids
    }

    pub(crate) fn register(&mut self, id: u32, unit: usize) {
        if let Some(old) = self.live.insert(id, unit) {
            if old != 0 && old != unit {
                self.shadowed.push((id, old));
            }
        }
    }

    pub(crate) fn unregister(&mut self, id: u32, unit: usize) -> bool {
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

    pub(crate) fn resolve(&self, id: u32, lookup: UnitLookup) -> usize {
        if id == crate::units::host::EE_UNIT_ID_NONE {
            return 0;
        }
        if self.clearing {
            if let Some(&(_, unit)) = self.shadowed.iter().find(|&&(key, _)| key == id) {
                return unit;
            }
        }
        let live = self.live.get(&id).copied().unwrap_or(0);
        if live != 0 || matches!(lookup, UnitLookup::Live) {
            return live;
        }
        self.dying.iter().rev().find(|&&(key, _)| key == id).map_or(0, |&(_, unit)| unit)
    }
}

#[cfg(test)]
pub fn ee_units_register(id: u32, unit: *mut c_void) {
    crate::world::game_hooks::with_world_mut(|w| w.unit_ids.register(id, unit as usize));
}

/// During reload, old holders release the oldest live unit, not the incoming generation.
/// Return the same session for teardown operations that must run without
/// borrowing the unit arena, including clearing placement ghosts.
/// The database stays installed through teardown, so its slot count also
/// bounds the hacked class media released after player units are removed.
pub fn set_clearing_in(
    w: &mut crate::World,
    on: bool,
) -> (std::sync::Arc<crate::world::game_hooks::SharedWorld>, usize) {
    if !on {
        // All outgoing unit callbacks, including the active queues' final
        // releases, have finished. Publish both changes together.
        w.patrol_groups_mut().reset_ids();
    }
    w.unit_ids.clearing = on;
    (w.shared.clone(), w.class_count())
}

/// Resolve an active RTS ID in this world, respecting shadowed entries during reload.
/// The registry may retain a deferred address, so validate membership in the same arena.
pub fn resolve_unit_in(world: &crate::World, id: u32) -> Option<&crate::world::unit::Unit> {
    let handle = world.unit_ids.resolve(id, UnitLookup::Live);
    world.units().get_by_handle(handle as u64)
}

/// Live lookups ignore invalidated units. A holder of a reference may keep
/// resolving one until its final FreeNode releases the deferred entry.
#[derive(Clone, Copy)]
pub enum UnitLookup {
    Live,
    Held,
}

impl UnitLookup {
    /// Use this world's registry, including its temporary reload mappings.
    pub fn resolve_in(self, world: &crate::World, id: u32) -> usize {
        world.unit_ids.resolve(id, self)
    }
}

/// A pick returns unit IDs. A formation fill returns positions in the input list.
pub(super) enum Selection {
    Pick(u64),
    Fill { player: Option<u64>, slot: i64 },
}

/// A filter only needs a reference to the current refreshed row. Keep
/// that row local so selecting units never writes to the shared store.
pub(super) struct SelectionRows<'a> {
    world: &'a crate::World,
    current: Option<crate::units::store::EeUnitRecord>,
}

impl<'a> SelectionRows<'a> {
    pub(super) fn new(world: &'a crate::World) -> Self {
        Self { world, current: None }
    }
}

impl crate::units::store::UnitView for SelectionRows<'_> {
    fn unit(&mut self, id: u32) -> Option<&crate::units::store::EeUnitRecord> {
        self.current = self.world.unit_record(id);
        self.current.as_ref()
    }
}

/// A pick or fill can emit a capture once the group releases its World borrow.
#[must_use]
pub struct SelectedMembers {
    members: Vec<u32>,
    capture: Option<SelectionCapture>,
}

struct SelectionCapture {
    owner: std::sync::Arc<crate::app::capture::Recording>,
    tag: u32,
    bytes: Vec<u8>,
}

impl SelectedMembers {
    pub fn unrecorded(members: Vec<u32>) -> Self {
        Self { members, capture: None }
    }

    pub(super) fn finish(self) -> Vec<u32> {
        if let Some(SelectionCapture { owner, tag, bytes }) = self.capture {
            owner.commit(tag, &bytes);
        }
        self.members
    }
}

impl Selection {
    /// Resolve the live rows and recording owner together. Even an empty
    /// live selection records case 100, while dry fills never record.
    pub(super) fn read(self, world: &crate::World, ids: &[u32]) -> SelectedMembers {
        use crate::units::pick_sweep::{fill_record, pick_record, player_index, FILL_TAG, PICK_TAG};
        let mut rows = SelectionRows::new(world);
        let mut result = SelectedMembers::unrecorded(Vec::with_capacity(ids.len()));
        let player = match self {
            Self::Pick(player) => {
                crate::units::select::select_pick(&mut rows, player, ids, &mut result.members);
                Some(player)
            }
            Self::Fill { player, slot } => {
                crate::units::group::fill_members(&mut rows, ids, slot, &mut result.members);
                player
            }
        };
        if let Some(player) = player.filter(|_| world.shared.recording.active()) {
            let index = crate::world::WorldView::from_world(world).map_or(-1, |v| player_index(&v, player));
            let (tag, bytes) = match self {
                Self::Pick(_) => (PICK_TAG, pick_record(100, index, ids, &result.members)),
                Self::Fill { slot, .. } => (FILL_TAG, fill_record(100, index, slot, ids, &result.members)),
            };
            result.capture = Some(SelectionCapture { owner: world.shared.recording.clone(), tag, bytes });
        }
        result
    }

    #[cfg(test)]
    fn collect(self, ids: &[u32]) -> Vec<u32> {
        crate::world::game_hooks::with_world(|world| self.read(world, ids)).finish()
    }
}

pub fn fill_members(ids: &[u32], slot: i64) -> Vec<u32> {
    if ids.is_empty() {
        return Vec::new();
    }
    let selection = Selection::Fill { player: None, slot };
    #[cfg(test)]
    {
        selection.collect(ids)
    }
    #[cfg(not(test))]
    {
        use crate::units::{group_host::GameGroups, group_obj::GroupHost};
        GameGroups.inspect(|world, _| selection.read(world, ids)).finish()
    }
}

/// Dispatch one message on one host. The returned point reflects any path
/// adjustment and a cheat returns the class it created.
#[cfg(not(test))]
pub fn unit_order(
    owner: &dyn crate::world::game_hooks::GameWorld,
    player: u64,
    group: u64,
    order: Order,
    commands: impl FnMut(crate::units::uu_body::UnitAction),
    markers: super::ag::MarkerSender,
) -> OrderResult {
    use crate::units::{boarding, commands, group, hack, rally, research};
    let h = &mut GameHost::orders(owner, commands, markers);
    use Order::*;
    let p = HostRef(core::ptr::with_exposed_provenance_mut(player as usize));
    let g = HostRef(core::ptr::with_exposed_provenance_mut(group as usize));
    match order {
        AddPatrolPoint { x, y } => group::add_patrol_point(h, p, g, x, y),
        AttackGround { x, y } => group::attack_ground(h, p, g, x, y),
        AttackUnit { target, queued, convert } => group::attack_unit(h, p, g, target, queued, convert),
        BuildUnit { technology, x, y, queued } => commands::build_unit(h, p, g, technology, x, y, queued),
        BuildWall { technology, start, end } => group::build_wall(h, p, g, technology, start, end),
        CastCalamity { caster, target, x, y, technology } => {
            commands::cast_calamity(h, p, g, caster, target, x, y, technology)
        }
        ClearAirportCommands => rally::clear_airport_commands(h, g),
        DropoffResource { target } => group::dropoff_resource(h, p, g, target),
        Explore => group::explore(h, p, g),
        Gather { target, queued } => group::gather(h, p, g, target, queued),
        HackNewUnit { unit_type, x, y, player_id } => {
            return OrderResult::Created(hack::hack_new_unit(h, p, unit_type, x, y, player_id))
        }
        HealUnit { target } => group::heal_unit(h, p, g, target),
        LoadGarrison { target } => boarding::load_garrison(h, p, g, target),
        LoadTransport { transport, passenger } => boarding::load_transport(h, p, g, transport, passenger),
        PathTo { x, y, facing, forced, rotating, queued, group_movement } => {
            let opts = group::PathToOptions { facing, forced, rotating, queued, group_movement };
            let (x, y) = group::path_to(h, p, g, x, y, opts).unwrap_or((x, y));
            return OrderResult::Moved { x, y };
        }
        Patrol { target } => group::patrol(h, p, g, target),
        Repair { target, queued } => group::repair(h, p, g, target, queued),
        Research { building, technology, five } => {
            research::research_technology(h, p, g, building, technology, five != 0)
        }
        SetAirportCommand { x, y, command, target, queued } => {
            rally::set_airport_command(h, p, g, x, y, command, target, queued != 0)
        }
        SetRallyGoal { building, x, y, target, queued } => {
            rally::set_rally_goal(h, p, building, x, y, target, queued != 0)
        }
        SmartFarmers { target } => commands::smart_farmers(h, p, g, target),
        StopActiveGroup => rally::stop_active_group(h, g),
        UnloadTransport { x, y } => group::unload_transport(h, p, g, x, y),
    }
    OrderResult::Done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::store::{live_record, EeUnitRecord};
    use crate::world::game_hooks::with_world_mut;

    fn clear_player(player: u64) -> u32 {
        crate::world::game_hooks::with_world_mut(|w| crate::units::us_fill::clear_player(w, player))
    }

    #[test]
    fn dump_preserves_list_positions_when_units_are_missing_or_retired() {
        use crate::app::active::StepList;
        use crate::app::active_ffi::{active_record_ids_in, active_set_list_in};
        let mut world = crate::World::new();
        let mut unit = Box::new(crate::world::Unit::new(false));
        unit.rts.mUnitID = 123;
        let (_, handle) = world.units_mut().insert(unit, false);
        world.unit_ids.register(7, handle as usize);
        active_set_list_in(&mut world, StepList::Activate, &[7, u32::MAX, 88, 7]);
        assert_eq!(active_record_ids_in(&world, StepList::Activate), [123, 0, 0, 123]);
        assert!(world.unit_ids.unregister(7, handle as usize));
        assert_eq!(active_record_ids_in(&world, StepList::Activate), [0; 4]);
    }

    #[test]
    fn worlds_do_not_share_live_or_deferred_ids() {
        let mut a = crate::World::new();
        let mut b = crate::World::new();
        a.unit_ids.register(1, 123);
        b.unit_ids.register(1, 456);
        assert!(a.unit_ids.unregister(1, 123));
        assert_eq!(UnitLookup::Held.resolve_in(&a, 1), 123);
        assert_eq!(UnitLookup::Live.resolve_in(&a, 1), 0);
        assert_eq!(UnitLookup::Live.resolve_in(&b, 1), 456);
        a.clear();
        assert_eq!(a.unit_ids.resolve(1, UnitLookup::Held), 0);
        assert_eq!(b.unit_ids.resolve(1, UnitLookup::Live), 456);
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
    fn active_handles_keep_save_order_and_resolve_the_selected_generation() {
        use crate::app::active::{Lists, StepList};
        let mut world = crate::World::new();
        world.unit_ids.register(4, 41);
        world.unit_ids.register(4, 42);
        world.unit_ids.register(9, 99);
        assert!(world.unit_ids.unregister(9, 99));
        world.unit_ids.register(u32::MAX, 1);
        let cell = std::cell::RefCell::new(&mut world);
        let lists = Lists::InWorld(&cell);
        lists.set_list(StepList::Activate, &[9, 4, u32::MAX, 0, 4]);
        assert_eq!(crate::app::active_ffi::active_handles_in(&cell.borrow(), StepList::Activate), [0, 42, 0, 0, 42]);
        cell.borrow_mut().unit_ids.clearing = true;
        assert_eq!(crate::app::active_ffi::active_handles_in(&cell.borrow(), StepList::Activate), [0, 41, 0, 0, 41]);
    }

    #[test]
    fn the_world_registry_round_trips() {
        let mut world = crate::World::new();
        let id = 0xfe00_0042;
        let unit = 0x1000usize;
        assert_eq!(UnitLookup::Live.resolve_in(&world, id), 0);
        world.unit_ids.register(id, unit);
        assert_eq!(UnitLookup::Live.resolve_in(&world, id), unit);
        assert!(!world.unit_ids.unregister(id, 0x2000));
        assert!(world.unit_ids.unregister(id, unit));
        assert_eq!(UnitLookup::Live.resolve_in(&world, id), 0);
    }

    #[test]
    fn a_referenced_unit_resolves_after_invalidation_until_it_is_freed() {
        let mut world = crate::World::new();
        let id = 0xfe00_0044;
        let unit = 0x5000usize;
        world.unit_ids.register(id, unit);
        assert_eq!(UnitLookup::Held.resolve_in(&world, id), unit);
        // the invalidation's FreeNode: out of the registry, still referenced (a path node, an active list)
        assert!(world.unit_ids.unregister(id, unit));
        assert_eq!(UnitLookup::Live.resolve_in(&world, id), 0);
        assert_eq!(UnitLookup::Held.resolve_in(&world, id), unit);
        // the freeing FreeNode: the last reference went
        assert!(!world.unit_ids.unregister(id, unit));
        assert_eq!(UnitLookup::Held.resolve_in(&world, id), 0);
    }

    #[test]
    fn a_unit_whose_id_is_taken_over_resolves_while_the_world_clears() {
        let mut world = crate::World::new();
        let id = 0xfe00_0043;
        let (old, new) = (0x3000usize, 0x4000usize);
        world.unit_ids.register(id, old);
        world.unit_ids.register(id, new); // a loaded unit takes the id while the old one lives
        assert_eq!(UnitLookup::Live.resolve_in(&world, id), new);
        let (outgoing, slots) = set_clearing_in(&mut world, true);
        assert_eq!(UnitLookup::Live.resolve_in(&world, id), old);
        world.unit_ids.register(id, new); // the same unit again: nothing new shadowed
        assert!(!world.unit_ids.unregister(id, old)); // the old one freed: the entry stays the new one's
        assert_eq!(UnitLookup::Live.resolve_in(&world, id), new);
        let (current, after) = set_clearing_in(&mut world, false);
        assert_eq!(slots, after);
        assert!(std::sync::Arc::ptr_eq(&outgoing, &current));
        assert!(world.unit_ids.unregister(id, new));
        assert_eq!(UnitLookup::Live.resolve_in(&world, id), 0);
    }

    #[test]
    fn independent_worlds_isolate_shadowing_invalid_ids_and_deferred_releases() {
        use crate::units::host::EE_UNIT_ID_NONE;
        let mut a = crate::World::new();
        let mut b = crate::World::new();
        let id = 42;

        a.unit_ids.register(EE_UNIT_ID_NONE, 0xdead);
        b.unit_ids.register(EE_UNIT_ID_NONE, 0xbeef);
        assert_eq!(UnitLookup::Live.resolve_in(&a, EE_UNIT_ID_NONE), 0);
        assert_eq!(UnitLookup::Held.resolve_in(&a, EE_UNIT_ID_NONE), 0);
        assert_eq!(UnitLookup::Live.resolve_in(&b, EE_UNIT_ID_NONE), 0);
        assert_eq!(UnitLookup::Held.resolve_in(&b, EE_UNIT_ID_NONE), 0);

        a.unit_ids.register(id, 0x1100);
        b.unit_ids.register(id, 0x2100);
        a.unit_ids.register(id, 0x1200);
        b.unit_ids.register(id, 0x2200);
        assert_eq!(UnitLookup::Live.resolve_in(&a, id), 0x1200);
        assert_eq!(UnitLookup::Live.resolve_in(&b, id), 0x2200);

        set_clearing_in(&mut a, true);
        assert_eq!(UnitLookup::Live.resolve_in(&a, id), 0x1100);
        assert_eq!(UnitLookup::Held.resolve_in(&a, id), 0x1100);
        assert_eq!(UnitLookup::Live.resolve_in(&a, EE_UNIT_ID_NONE), 0);
        assert_eq!(UnitLookup::Held.resolve_in(&a, EE_UNIT_ID_NONE), 0);
        assert_eq!(UnitLookup::Live.resolve_in(&b, id), 0x2200);
        assert_eq!(UnitLookup::Held.resolve_in(&b, id), 0x2200);

        set_clearing_in(&mut b, true);
        assert!(!a.unit_ids.unregister(id, 0x1100));
        set_clearing_in(&mut a, false);
        assert_eq!(UnitLookup::Live.resolve_in(&a, id), 0x1200);
        assert_eq!(UnitLookup::Held.resolve_in(&a, id), 0x1200);
        assert_eq!(UnitLookup::Live.resolve_in(&b, id), 0x2100);
        assert_eq!(UnitLookup::Held.resolve_in(&b, id), 0x2100);

        assert!(!b.unit_ids.unregister(id, 0x2100));
        set_clearing_in(&mut b, false);
        assert_eq!(UnitLookup::Live.resolve_in(&b, id), 0x2200);

        assert!(a.unit_ids.unregister(id, 0x1200));
        assert_eq!(UnitLookup::Live.resolve_in(&a, id), 0);
        assert_eq!(UnitLookup::Held.resolve_in(&a, id), 0x1200);
        assert_eq!(UnitLookup::Live.resolve_in(&b, id), 0x2200);
        assert_eq!(UnitLookup::Held.resolve_in(&b, id), 0x2200);

        assert!(b.unit_ids.unregister(id, 0x2200));
        assert_eq!(UnitLookup::Live.resolve_in(&b, id), 0);
        assert_eq!(UnitLookup::Held.resolve_in(&b, id), 0x2200);
        assert_eq!(UnitLookup::Held.resolve_in(&a, id), 0x1200);

        assert!(!a.unit_ids.unregister(id, 0x1200));
        assert_eq!(UnitLookup::Held.resolve_in(&a, id), 0);
        assert_eq!(UnitLookup::Held.resolve_in(&b, id), 0x2200);

        assert!(!b.unit_ids.unregister(id, 0x2200));
        assert_eq!(UnitLookup::Held.resolve_in(&b, id), 0);
    }

    #[test]
    fn linked_edits_follow_the_complex_link_and_reject_retired_parts() {
        use crate::units::uc_body::{ready_placed_unit, EditTarget};
        use crate::world::Unit;
        let editor_id = 0xe500_0023;
        let (parent, handle, part) = with_world_mut(|w| {
            let mut linked = Box::new(Unit::new(true));
            linked.complex.mPower = 13;
            linked.complex.mReloadTimer = 17;
            let (part, _) = w.units_mut().insert(linked, false);
            let mut unit = Box::new(Unit::new(false));
            unit.unit.mComplexUnit = Some(part);
            let (parent, handle) = w.units_mut().insert(unit, false);
            w.unit_ids.register(editor_id, handle as usize);
            (parent, handle, part)
        });
        let matrix = [[42.; 4]; 4];
        assert!(EditTarget::EditorUnit(u32::MAX).set_transform(matrix).is_none());
        let direct = [[13.; 4]; 4];
        EditTarget::Direct(handle).set_transform(direct).unwrap();
        EditTarget::EditorUnit(editor_id).set_transform(matrix).unwrap();
        with_world_mut(|w| {
            assert_eq!(ready_placed_unit(w, handle), None);
            assert_eq!(w.units().get(part).unwrap().complex.mReloadTimer, 17);
            w.units_mut().get_mut(parent).unwrap().rts.mTileNode = crate::ids::TileNodeHandle::from_u64(1);
            ready_placed_unit(w, handle).unwrap();
            let linked = w.units().get(part).unwrap();
            assert_eq!(linked.physical_model.location.m, matrix);
            assert_eq!(linked.complex.mPower, 0); // absent stats
            assert_eq!(linked.complex.mReloadTimer, 0);
            assert_eq!(w.units().get(parent).unwrap().physical_model.location.m, direct);
            w.units_mut().remove(part);
        });
        assert_eq!(EditTarget::EditorUnit(editor_id).set_transform(matrix), None);
        with_world_mut(|w| {
            assert_eq!(ready_placed_unit(w, handle), None);
            w.units_mut().remove(parent);
            assert!(w.unit_ids.unregister(editor_id, handle as usize));
            assert!(!w.unit_ids.unregister(editor_id, handle as usize));
        });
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
        with_world_mut(|w| {
            w.with_unit_store_ctx(|s, _| s.insert(rec));
            assert!(w.unit_store.set_on_map(rec.id, 0x4000, true));
        });
        assert_eq!(live_record(rec.id).unwrap().on_map, 1);
        with_world_mut(|w| {
            w.with_unit_store_ctx(|s, _| {
                assert!(!s.is_empty());
                assert!(!s.remove(rec.id, 0x4001));
                assert!(s.remove(rec.id, 0x4000));
            })
        });
        assert!(live_record(rec.id).is_none());
        with_world_mut(|w| w.with_unit_store_ctx(|s, _| s.insert(rec)));
        assert_eq!(clear_player(0xfc00), 1);
    }

    #[test]
    fn a_dry_fill_retains_the_read_generation_and_never_records() {
        let mut world = crate::World::new();
        let mut rec = EeUnitRecord {
            id: 27,
            player: 1,
            object: 3,
            valid: 1,
            hit_points: 5,
            domains: crate::units::group::EE_MOVEMENT_LAND,
            ..Default::default()
        };
        world.with_unit_store_ctx(|s, _| s.insert(rec));
        let read = |world: &crate::World| Selection::Fill { player: None, slot: 2 }.read(world, &[9, 27, 27]);
        let first = read(&world);
        assert!(first.capture.is_none());
        rec.hit_points = 0;
        world.with_unit_store_ctx(|s, _| s.insert(rec));
        assert!(read(&world).finish().is_empty());
        assert_eq!(first.finish(), [1, 2]);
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
            with_world_mut(|w| w.with_unit_store_ctx(|s, _| s.insert(rec(id))));
        }
        let ids = [0xfb00_0002u32, 0xfb00_0009, 0xfb00_0001, 0xfb00_0002];
        assert_eq!(Selection::Pick(0xfb00).collect(&ids), &[0xfb00_0002, 0xfb00_0001]);
        assert!(Selection::Pick(0xfb00).collect(&[]).is_empty());
        assert_eq!(clear_player(0xfb00), 2);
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
            with_world_mut(|w| w.with_unit_store_ctx(|s, _| s.insert(rec(id, hp))));
        }
        let ids = [0xfa00_0002u32, 0xfa00_0009, 0xfa00_0001];
        assert_eq!(fill_members(&ids, 2), &[2]);
        assert!(fill_members(&ids, 1).is_empty());
        assert!(fill_members(&[], 0).is_empty());
        assert_eq!(Selection::Fill { player: Some(0xfb00), slot: 2 }.collect(&ids), &[2]);
        assert!(Selection::Fill { player: Some(0xfb00), slot: 0 }.collect(&[]).is_empty());
        assert_eq!(clear_player(0xfa00), 2);
    }

    #[test]
    fn the_ground_attackers_test_reads_the_process_store() {
        // an id and a player no other test of this crate uses
        let rec = EeUnitRecord { id: 0xf900_0001, player: 0xf900, can_attack_ground: 1, ..Default::default() };
        with_world_mut(|w| w.with_unit_store_ctx(|s, _| s.insert(rec)));
        let keeps = |id| crate::units::group::keeps_ground_attacker(live_record(id).as_ref());
        assert!(keeps(0xf900_0001));
        assert!(!keeps(0xf900_0002));
        assert_eq!(clear_player(0xf900), 1);
        assert!(!keeps(0xf900_0001));
    }
}
