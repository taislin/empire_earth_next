//! The computer player and its economy (the AI Thread's port, lane B): what of `EEComputerPlayer`, its placement,
//! resource centres, towns, herds and the influence table moved into Rust whole.
//!
//! - `fields`: `EEComputerPlayer`'s plain members as the record the class derives from ([`fields::EeCpFields`]);
//! - `objects`: its pointer members and engine, the record after it ([`objects::EeCpObjects`]);
//! - `influence`: `EEInfluenceTable` whole (the regions' influence by player, the enemies' sums);
//! - `init`: `Init`'s tuning values from the behaviour table;
//! - `save`: the class's `Load` and `Save` (one field order for both);
//! - `player`: the per-difficulty scales, their setters, `ScaleCost`, `SetNextAttackTime`, `RestoreManagers`' fields;
//! - `timers`: the experiments' timers (Rust's) and the resource state's save blocks;
//! - `file`: the saved game's primitives as these loads and saves use them;
//! - `placement`: `EECPPlacement` whole (the site searches, `CanBuildAt`, the "unit near" tests, the epoch's classes,
//!   the verbs' `EECPNextPlaceSearch`); `resource_center`: `EECPResourceCenter`'s bodies; `place_host`: the world
//!   both ask ([`place_host::PlaceHost`]); `place_game`: its game host and their C ABI;
//! - `events`: `EEComputerPlayer`'s own bodies (the population cap, the centres' grouping, the favourite types,
//!   the civilization's pick, the retired units, the pending epoch, `AvoidsEnemies`) over [`events::PlayerHost`];
//! - `legacy_load`: the readers that step over a retail file's deleted C++ manager blocks (`EECPLegacyLoad.cpp`);
//! - `herd`: `EEHerd` whole (its members as the record the class derives from, its lists, every body) over
//!   [`herd::HerdHost`]; `herd_game`: its game host and C ABI;
//! - `town`: `EETown`'s bodies (its counters as the record the class derives from) over [`town::TownHost`];
//!   `town_game`: its game host and C ABI;
//! - `lists`: the computer player's lists (the resource centres whole, with their forwarders' PLCE records, the
//!   favourite types' history, the units to kill, the danger zones);
//! - `place_capture`: TEST ONLY, the PLCE and CPEV capture scopes (was EECPPlaceCapture.cpp);
//! - `player_game`: `EEComputerPlayer`'s members in the game (the events, the tick, the start, the load and save's
//!   C++ parts, the favourite screener, the hero count); `player_ops`: their rules;
//! - `ffi`: the C ABI the C++ calls (`rust/sim/cp.h`).

pub mod events;
#[cfg(test)]
mod events_tests;
pub mod ffi;
pub mod fields;
pub mod file;
pub mod herd;
pub mod herd_game;
#[cfg(test)]
mod herd_tests;
pub mod herd_world;
pub mod influence;
pub mod init;
pub mod legacy_load;
pub mod lists;
#[cfg(test)]
mod lists_tests;
pub mod objects;
pub mod place_capture;
pub mod place_game;
pub mod place_host;
pub mod place_world;
pub mod placement;
#[cfg(test)]
mod placement_tests;
pub mod player;
pub mod player_game;
/// cbindgen:ignore
pub mod player_ops;
pub mod player_world;
pub mod resource_center;
#[cfg(test)]
mod resource_center_tests;
pub mod save;
pub mod timers;
pub mod town;
pub mod town_game;
#[cfg(test)]
mod town_tests;
pub mod town_world;

/// One uninterrupted change to computer-player records. Return any pending
/// releases or random inputs before the game can re-enter the simulation.
pub(crate) trait Change: Sized {
    type Output;
    fn apply_in(self, world: &mut crate::World) -> Self::Output;
}

/// Loading and save capture resolve slots in the installed roster only.
/// Direct player handles (e.g. herd save) may also refer to a staged player.
pub(crate) enum Owner {
    Player(u64),
    Installed(u64),
    Slot(u32),
}

/// Borrow all inputs to a CP query together. A projection may borrow the
/// selected player, class or map, but only owned results can leave the read.
pub(crate) trait Selection: Sized {
    type Matched<'w>;

    fn select_in(self, world: &crate::World) -> Option<Self::Matched<'_>>;

    fn read<R>(self, read: impl for<'w> FnOnce(&'w crate::World, Self::Matched<'w>) -> R) -> Option<R> {
        crate::world::game_hooks::with_world(|world| self.select_in(world).map(|matched| read(world, matched)))
    }
}

impl<A: Selection, B: Selection> Selection for (A, B) {
    type Matched<'w> = (A::Matched<'w>, B::Matched<'w>);

    fn select_in(self, world: &crate::World) -> Option<Self::Matched<'_>> {
        Some((self.0.select_in(world)?, self.1.select_in(world)?))
    }
}

impl Selection for Owner {
    type Matched<'w> = &'w crate::world::Player;

    fn select_in(self, world: &crate::World) -> Option<&crate::world::Player> {
        match self {
            Self::Player(handle) => world.player_by_handle(handle),
            Self::Installed(handle) => world.player(world.player_id_of_addr(handle as usize)?),
            Self::Slot(index) => world.player(crate::ids::PlayerId::from_index(index as usize)?),
        }
    }
}

/// Resolves a transitional unit handle to a typed [`crate::ids::UnitId`] inside an existing [`crate::World`] borrow.
#[cfg_attr(test, allow(dead_code))]
#[inline]
pub(crate) fn unit_id_in(w: &crate::World, handle: u64) -> Option<crate::ids::UnitId> {
    w.units().id_of_handle(handle)
}

/// A host argument is a handle. Across a callback retain the generational
/// key instead, so a replacement at the same address cannot be mistaken for it.
enum UnitKey {
    Handle(u64),
    Id(crate::ids::UnitId),
}

impl From<u64> for UnitKey {
    fn from(handle: u64) -> Self {
        Self::Handle(handle)
    }
}

impl From<crate::ids::UnitId> for UnitKey {
    fn from(id: crate::ids::UnitId) -> Self {
        Self::Id(id)
    }
}

impl Selection for UnitKey {
    type Matched<'w> = crate::ids::UnitId;

    fn select_in(self, world: &crate::World) -> Option<crate::ids::UnitId> {
        match self {
            Self::Handle(handle) => unit_id_in(world, handle),
            Self::Id(id) => Some(id),
        }
    }
}

#[cfg(not(test))]
struct EditUnit<F>(UnitKey, F);

#[cfg(not(test))]
impl<F: FnOnce(&mut crate::world::Unit) -> Option<crate::ids::UnitId>> Change for EditUnit<F> {
    type Output = u64;

    fn apply_in(self, world: &mut crate::World) -> u64 {
        self.0.edit_in(world, self.1)
    }
}

impl UnitKey {
    fn edit_in(
        self,
        world: &mut crate::World,
        change: impl FnOnce(&mut crate::world::Unit) -> Option<crate::ids::UnitId>,
    ) -> u64 {
        let Some(unit) = self.select_in(world).and_then(|id| world.units_mut().get_mut(id)) else { return 0 };
        let detached = change(unit);
        world.units().handle_of_opt(detached)
    }
}

/// Read a unit and its links in `world` together.
#[cfg_attr(test, allow(dead_code))]
fn read_unit_in<R>(
    world: &crate::World,
    key: impl Into<UnitKey>,
    read: impl FnOnce(&crate::World, crate::world::UnitView<'_>) -> R,
) -> Option<R> {
    let id = key.into().select_in(world)?;
    Some(read(world, crate::world::UnitView::from_world_id(world, id)?))
}

/// Read a unit and its links together. Only owned facts may cross this
/// boundary. Run script, placement and goal callbacks after the read ends.
fn read_unit<R>(
    key: impl Into<UnitKey>,
    read: impl FnOnce(&crate::World, crate::world::UnitView<'_>) -> R,
) -> Option<R> {
    key.into().read(|w, id| Some(read(w, crate::world::UnitView::from_world_id(w, id)?))).flatten()
}

/// Shared-read helper for a live player handle inside `cp`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn cp_player_view<'t>(t: &'t crate::world::RecordRead, handle: u64) -> Option<crate::world::PlayerView<'t>> {
    crate::units::rec::player_view(t, handle)
}

/// Shared-read helper for a live unit-class handle inside `cp`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn cp_class_view<'t>(t: &'t crate::world::RecordRead, handle: u64) -> Option<crate::world::ClassView<'t>> {
    crate::units::rec::class_view(t, handle)
}

#[cfg(test)]
mod access_tests {
    use super::*;
    use crate::world::{Player, Unit};

    #[test]
    fn saves_can_read_unplaced_owners_but_rosters_and_captures_cannot() {
        let mut world = crate::World::new();
        let player = world.register_unplaced_player(Box::new(Player::new()));
        let slot = crate::ids::PlayerId::from_index(2).unwrap();
        world.stage_player(slot, player as usize);
        assert_eq!(Owner::Player(player).select_in(&world).unwrap().as_handle(), player);
        assert!(Owner::Slot(2).select_in(&world).is_none());
        assert!(Owner::Installed(player).select_in(&world).is_none());
        world.install_player_from_handle(slot, player);
        assert_eq!(Owner::Slot(2).select_in(&world).unwrap().as_handle(), player);
        assert_eq!(Owner::Installed(player).select_in(&world).unwrap().as_handle(), player);
    }

    #[test]
    fn unit_edits_reject_reused_ids_and_resolve_links_before_release() {
        let mut world = crate::World::new();
        let (id, handle) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        let (holder, link) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        world.units_mut().get_mut(id).unwrap().complex.mHolder = Some(holder);
        assert_eq!(UnitKey::Handle(handle).edit_in(&mut world, |u| u.complex.mHolder.take()), link);
        assert_eq!(world.units().get(id).unwrap().complex.mHolder, None);
        world.units_mut().remove(holder);
        let (replacement, _) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        assert_ne!(replacement, holder);
        assert_eq!(UnitKey::Id(holder).edit_in(&mut world, |_| unreachable!()), 0);
        world.units_mut().get_mut(id).unwrap().complex.mLastAttacker = Some(holder);
        assert_eq!(UnitKey::Id(id).edit_in(&mut world, |u| u.complex.mLastAttacker.take()), 0);
    }

    #[test]
    fn change_apply_in_and_selection_select_in_isolate_identical_player_and_unit_slots_across_worlds() {
        struct BumpSlotAndUnit {
            slot: u32,
            unit: crate::ids::UnitId,
            cap: i32,
            tile_x: i32,
        }

        impl Change for BumpSlotAndUnit {
            type Output = Option<(i32, i32)>;

            fn apply_in(self, world: &mut crate::World) -> Self::Output {
                let player_id = crate::ids::PlayerId::from_index(self.slot as usize)?;
                let old_cap = {
                    let cp = world.computer_player_mut(player_id)?;
                    let prev = cp.fields.mPopulationCap;
                    cp.fields.mPopulationCap = self.cap;
                    cp.fields.mActive = true;
                    prev
                };
                let unit = world.units_mut().get_mut(self.unit)?;
                let old_x = unit.rts.mTileX;
                unit.rts.mTileX = self.tile_x;
                unit.complex.mIsDetachedFromAI = true;
                Some((old_cap, old_x))
            }
        }

        let setup_world = |cap: i32, tile_x: i32| {
            let mut world = crate::World::new();
            let mut player = Box::new(Player::new());
            let mut cp = Box::new(crate::world::player::ComputerPlayer::new());
            cp.fields.mPopulationCap = cap;
            player.computer = Some(cp);
            let player_handle = world.register_unplaced_player(player);
            let slot = crate::ids::PlayerId::from_index(1).unwrap();
            world.install_player_from_handle(slot, player_handle);

            let mut unit = Box::new(Unit::new(true));
            unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            unit.rts.mTileX = tile_x;
            let (unit_id, unit_handle) = world.units_mut().insert(unit, false);
            (world, player_handle, unit_id, unit_handle)
        };

        let (mut world_a, player_a, unit_id_a, unit_handle_a) = setup_world(50, 12);
        let (world_b, player_b, unit_id_b, unit_handle_b) = setup_world(200, 77);
        assert_eq!(unit_id_a, unit_id_b, "fresh worlds allocate identical initial UnitId slots");

        let previous = BumpSlotAndUnit { slot: 1, unit: unit_id_a, cap: 125, tile_x: 34 }.apply_in(&mut world_a);
        assert_eq!(previous, Some((50, 12)));

        let (selected_a, matched_uid_a) = (Owner::Slot(1), UnitKey::Id(unit_id_a)).select_in(&world_a).unwrap();
        assert_eq!(selected_a.as_handle(), player_a);
        assert_eq!(selected_a.computer().unwrap().fields.mPopulationCap, 125);
        assert!(selected_a.computer().unwrap().fields.mActive);
        assert_eq!(
            read_unit_in(&world_a, matched_uid_a, |_, u| (u.rts_fields().mTileX, u.complex_fields().mIsDetachedFromAI)),
            Some((34, true))
        );

        let (selected_b, matched_uid_b) = (Owner::Slot(1), UnitKey::Id(unit_id_b)).select_in(&world_b).unwrap();
        assert_eq!(selected_b.as_handle(), player_b);
        assert_eq!(selected_b.computer().unwrap().fields.mPopulationCap, 200);
        assert!(!selected_b.computer().unwrap().fields.mActive);
        assert_eq!(
            read_unit_in(&world_b, matched_uid_b, |_, u| (u.rts_fields().mTileX, u.complex_fields().mIsDetachedFromAI)),
            Some((77, false))
        );

        // Cross-world handles never resolve in the sibling World.
        assert!(Owner::Player(player_a).select_in(&world_b).is_none());
        assert!(Owner::Installed(player_b).select_in(&world_a).is_none());
        assert!(UnitKey::Handle(unit_handle_a).select_in(&world_b).is_none());
        assert!(UnitKey::Handle(unit_handle_b).select_in(&world_a).is_none());
    }
}
