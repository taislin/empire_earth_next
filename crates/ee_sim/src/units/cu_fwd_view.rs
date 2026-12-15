//! Simple and complex units forward member calls directly to the Rust implementation.
//! The unit's object kind selects the implementation of virtual calls. This module also
//! manages arena holder counts and writes unit values to the out-of-sync dump.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::cu_records::RecordQuery;
use std::os::raw::c_void;

use crate::units::eu_body::*;
use crate::units::eu_more::{self, game::Game as Simple};
use crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
use crate::units::rec;
use crate::units::step::UnitStep;

fn with_registered<R>(f: impl FnOnce(&crate::World) -> R) -> R {
    (&crate::astar::world_view::RegisteredWorld as &dyn crate::world::game_hooks::GameWorld).inspect(f)
}

pub(crate) fn p(h: u64) -> *mut c_void {
    h as usize as *mut c_void
}

/// `UReferenceCounter::Reference()` on a unit (increments arena holder count).
pub(crate) fn add_unit_ref(unit: u64) {
    unit_reference(unit);
}

pub(crate) fn add_unit_ref_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64) {
    owner.update(|w| UnitStep::for_tick(w, unit).retain());
}

/// Retain the unit and return the same arena generation the holder protects.
pub fn unit_reference(unit: u64) -> Option<crate::ids::UnitId> {
    UnitStep::live(unit, |mut step| step.retain())
}

/// `RTSUnit::Dereference()` on a unit: decrements the arena holder count, or at the last holder invokes the virtual
/// `LastDereference` of its class (H6: dying units remain readable until the last holder releases).
pub(crate) fn release_unit_ref(unit: u64) {
    let _ = release_and_read(unit, |_, _| ());
}

pub(crate) fn release_unit_ref_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64) {
    use super::cu_records::Release;
    let Some(release) = owner.update(|w| UnitStep::for_tick(w, unit).release(|_, _| ())) else { return };
    match release {
        Release::Retained(()) => {}
        Release::Complex(pending) => {
            crate::units::cu_small::last_dereference(&mut crate::units::cu_body::game::Game::default(), unit, pending);
        }
        Release::Simple => eu_more::last_dereference(&mut Simple, unit),
    }
}

/// Copy fields from a surviving unit while releasing the creator's holder.
/// The projection only reads the supplied records. A last dereference can
/// reenter unit teardown, so dispatch that after releasing the world.
pub(crate) fn release_and_read<R>(
    unit: u64,
    inspect: impl FnOnce(&crate::world::unit::Units, &crate::world::unit::Unit) -> R,
) -> Option<R> {
    use super::cu_records::Release;
    match UnitStep::live(unit, |step| step.release(inspect))? {
        Release::Retained(snapshot) => return Some(snapshot),
        Release::Complex(pending) => {
            crate::units::cu_small::last_dereference(&mut crate::units::cu_body::game::Game::default(), unit, pending);
        }
        Release::Simple => eu_more::last_dereference(&mut Simple, unit),
    }
    None
}

/// `RTSUnit::Dereference()` on a unit: decrements the arena holder count, or at the last holder invokes the virtual
/// `LastDereference` of its class (H6: dying units remain readable until the last holder releases).
pub fn unit_dereference(unit: u64) {
    release_unit_ref(unit);
}

pub(crate) fn is_complex_in(w: &crate::World, unit: u64) -> bool {
    rec::unit_in(w, unit).is_some_and(|u| u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT)
}

pub(crate) fn is_complex(unit: u64) -> bool {
    with_registered(|w| is_complex_in(w, unit))
}

pub(crate) fn class_for(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64) -> u64 {
    owner.inspect(|w| rec::unit_class_handle_in(w, unit))
}

/// `mUnitClass`
pub(crate) fn class(unit: u64) -> u64 {
    class_for(&crate::astar::world_view::RegisteredWorld, unit)
}

/// Marks `unit` dying in the arena and returns whether it is a complex unit.
pub(super) fn mark_dying_is_complex(unit: u64) -> bool {
    UnitStep::live(unit, |step| {
        let Some(id) = step.key else { return false };
        let units = step.world.units_mut();
        units.mark_dying(id);
        units.get(id).is_some_and(|u| u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT)
    })
}

/// The virtual `SightOn(x, y)` / `SightOff(x, y)` (an `EEUnit`'s are empty).
fn sight(unit: u64, x: i64, y: i64, on: bool) {
    if is_complex(unit) {
        crate::units::sight_host::ee_units_sight(unit, x as u32, y as u32, u8::from(on));
    }
}

fn sight_here_for(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, on: bool) {
    let Some((x, y)) = owner.inspect(|w| {
        let u = rec::unit_in(w, unit)?;
        (u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT).then_some((u.rts.mTileX as u32, u.rts.mTileY as u32))
    }) else {
        return;
    };
    crate::units::sight_host::ee_units_sight(unit, x, y, u8::from(on));
}

/// `SightOn`/`SightOff` at the unit's own tile.
fn sight_here(unit: u64, on: bool) {
    sight_here_for(&crate::astar::world_view::RegisteredWorld, unit, on);
}

pub(crate) fn is_foundation_in(w: &crate::World, unit: u64) -> bool {
    rec::unit_in(w, unit).is_some_and(|u| u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT && u.complex.mIsFoundation)
}

/// The virtual `IsFoundation()` (an `EEUnit`'s is false).
pub(crate) fn is_foundation(unit: u64) -> i64 {
    i64::from(with_registered(|w| is_foundation_in(w, unit)))
}

/// The complex unit's location's x, y, z (its transformation's last column)
fn location(unit: u64) -> [f32; 3] {
    with_registered(|w| {
        rec::unit_in(w, unit)
            .map(|u| {
                let m = &u.physical_model.location.m;
                [m[0][3], m[1][3], m[2][3]]
            })
            .unwrap_or([0.0; 3])
    })
}

// ---- units round 20 (fork C): the owner's and the class's members whose bodies are Rust (player_kind.rs,
// player_econ.rs, uck_dispatch.rs) and the plain reads of the player records, called here (the hosts' cases went)

/// `mPlayer` (an `EEPlayer*`)
pub(crate) fn owner(unit: u64) -> u64 {
    super::cu_view::LocalOwnership.live(unit).owner
}

/// Resolve the owner and producing type together. Player callbacks must
/// run after the unit and class borrows end.
fn owner_and_type(unit: u64) -> (u64, i32) {
    with_registered(|w| {
        rec::unit_and_class_in(w, unit)
            .map(|(u, cls)| {
                let player = rec::player_handle_in(w, u.rts.mPlayer);
                (player, cls.map_or(0, |c| c.fields.mUnitType as i32))
            })
            .unwrap_or_default()
    })
}

pub(super) fn unit_type(unit: u64) -> i32 {
    owner_and_type(unit).1
}

pub(crate) fn is_aircraft_in(world: &crate::World, class: u64) -> bool {
    crate::units::rec::ClassRef::Handle(class).resolve(world).is_some_and(crate::units::cls_dispatch::is_aircraft)
}

/// `IsAircraft()` of the class `class`
pub(crate) fn is_aircraft(class: u64) -> i64 {
    i64::from((super::unit_queries::UnitQueries { unit: 0, class }).inspect_target(|t| is_aircraft_in(t.world, class)))
}

/// Runs `f` on `player`'s owned [`EeUnitsPlayerObjects`] in `World`.
fn with_player_objects<R>(
    player: u64,
    f: impl FnOnce(&crate::units::player_objects::EeUnitsPlayerObjects) -> R,
) -> Option<R> {
    crate::units::player::with_player(crate::units::player::PlayerLookup::SlotOf(player), |p| f(&p.objects))
}

/// `EEUnitClassOfKind<EE_CLASS_KIND_TRANSPORT>(GetUnitClass())`: the unit's class when it is a transport, else 0
pub(crate) fn transport_class(unit: u64) -> u64 {
    with_registered(|w| {
        rec::unit_and_class_in(w, unit).and_then(|(_, cls)| cls).map_or(0, crate::units::cu_cargo::transport_handle)
    })
}

impl crate::units::cu_body::UnitServices for crate::units::cu_body::game::Game {
    fn set_land_planet(&mut self, unit: u64) {
        crate::units::uu_cloak::game::set_land_planet(unit);
    }
    fn refund_technology(&mut self, unit: u64, node: u64, fraction: f32) {
        let (player, kind) = owner_and_type(unit);
        if let Some(refs) = crate::units::player::refs_of(player) {
            refs.economy(|e| e.refund(node, kind as i32, fraction));
        }
    }
    fn part_unit_completed(&mut self, part: u64, player: u64) {
        crate::units::player_kind::unit_completed(player, part);
    }
    fn player_views(&mut self, part: u64, player: i64) -> bool {
        with_player_objects(player as u64, |o| o.mViewedUnit.raw() as u64 == part).unwrap_or(false)
    }
    fn player_selected_views(&mut self, part: u64, player: i64) -> bool {
        with_player_objects(player as u64, |o| o.mSelectedViewedUnit.raw() as u64 == part).unwrap_or(false)
    }
    fn player_update_selection(&mut self, _part: u64, player: i64) {
        crate::units::selection::update_selection(&mut crate::units::group_host::GameGroups, player as u64, 0, true);
    }
    fn player_clear_selected_viewed(&mut self, _part: u64, player: i64) {
        crate::units::player_body::set_selected_viewed_unit(
            &mut crate::units::group_host::GameGroups,
            player as u64,
            0,
        );
    }
    fn set_off_map_reason(&mut self, other: u64, reason: i64) {
        crate::units::player_lists::set_off_map_reason(other, reason as i32);
    }
    fn flies_over(&mut self, unit: u64, selected: Option<std::num::NonZeroU64>) -> bool {
        crate::units::cls_dispatch::class_flies_over(selected.map_or_else(|| class(unit), std::num::NonZeroU64::get))
    }
    fn class_is_aircraft(&mut self, unit: u64, selected: Option<std::num::NonZeroU64>) -> bool {
        (super::unit_queries::UnitQueries { unit, class: 0 }).inspect_target(|t| match selected {
            Some(cls) => is_aircraft_in(t.world, cls.get()),
            None => t
                .unit()
                .and_then(|u| u.unit.mUnitClass)
                .and_then(|id| crate::units::rec::ClassRef::Slot(id).resolve(t.world))
                .is_some_and(crate::units::cls_dispatch::is_aircraft),
        })
    }
    fn transport_domains(&mut self, unit: u64) -> u8 {
        with_registered(|w| rec::unit_and_class_in(w, unit).and_then(|(_, c)| c).map_or(0, |c| c.fields.mDomains))
    }
    fn transport_unload_range(&mut self, unit: u64) -> f32 {
        with_registered(|w| rec::unit_and_class_in(w, unit).and_then(|(_, c)| c).map_or(0.0, |c| c.fields.mUnloadRange))
    }
    fn capture_in_reach(&mut self, unit: u64, target: u64, result: (bool, i64)) {
        let (reach, before) = result;
        let tag = with_registered(|w| rec::unit_in(w, unit).map_or(0, |u| u.complex.mWeaponTagPoint as u64 as u32));
        crate::combat::cg_query::ee_combat_capture_read_of(
            0,
            crate::combat::cg_query::EE_COMBAT_HR_IN_REACH,
            unit,
            target,
            i32::from(reach),
            before as u32,
            tag,
            0,
        );
    }
    fn capture_can_reach(&mut self, unit: u64, target: u64, result: bool) {
        crate::combat::cg_query::ee_combat_capture_read_of(
            1,
            crate::combat::cg_query::EE_COMBAT_XR_CAN_REACH_UNIT,
            unit,
            target,
            i32::from(result),
            0,
            0,
            0,
        );
    }
    fn capture_bordering(&mut self, unit: u64, target: u64, result: bool) {
        crate::combat::cg_query::ee_combat_capture_read_of(
            1,
            crate::combat::cg_query::EE_COMBAT_XR_BORDERING,
            unit,
            target,
            i32::from(result),
            0,
            0,
            0,
        );
    }
    fn sight_on(&mut self, unit: u64, tile: (i64, i64)) {
        let (x, y) = tile;
        sight(unit, x, y, true);
    }
    fn sight_off(&mut self, unit: u64, tile: (i64, i64)) {
        let (x, y) = tile;
        sight(unit, x, y, false);
    }
    fn kill_part(&mut self, part: u64, killed: bool) {
        if mark_dying_is_complex(part) {
            crate::units::cu_body::kill(&mut crate::units::cu_body::game::Game::default(), part, killed, false, false);
        } else {
            crate::units::eu_body::game::kill(part, killed, false, false);
        }
    }
    fn kill_unit(&mut self, other: u64) {
        if mark_dying_is_complex(other) {
            crate::units::cu_body::kill(&mut crate::units::cu_body::game::Game::default(), other, false, false, false);
        } else {
            crate::units::eu_body::game::kill(other, false, false, false);
        }
    }
    fn unit_kill(&mut self, unit: u64, flags: i64) {
        crate::units::eu_body::game::kill(unit, flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
    }
    fn unit_remove(&mut self, unit: u64) {
        let foundation = with_registered(|w| rec::unit_in(w, unit).is_some_and(|u| u.complex.mIsFoundation));
        eu_more::remove(&mut Simple, unit, foundation);
    }
    fn unit_load_media(&mut self, unit: u64, foundation: bool) {
        eu_more::load_media(&mut Simple, unit, foundation);
    }
    fn remove_cloak_effect(&mut self, unit: u64) {
        crate::units::uu_cloak::remove_cloak_effect(&mut crate::units::uu_cloak::game::Game, unit);
    }
    fn random_point_ahead(&mut self, unit: u64, point: &mut [f32; 4]) -> bool {
        let mut out = [0.0f32; 2];
        let r = crate::units::landing::ee_units_random_point_ahead(unit, &mut out);
        point[0] = out[0];
        point[1] = out[1];
        r
    }
    fn part_set_away(&mut self, part: u64) {
        let z = super::step::UnitStep::live(part, |step| {
            super::uc_body::UnitEdit::KeepMapPosition.apply_in(step.world, part);
            step.key.and_then(|id| step.world.units().get(id)).map_or(0., |u| u.complex.mLastMapPosition.z)
        });
        crate::units::u12a_small::game::cu_set_location(part, -10000.0, -10000.0, z, true);
    }
    fn in_reach_of(&mut self, unit: u64, other: u64) -> bool {
        crate::units::u12a_small::is_in_reach(
            Default::default(),
            &mut crate::units::cu_body::game::Game::default(),
            other,
            unit,
        )
    }
    fn get_position(&mut self, unit: u64, position: &mut [f32; 4]) {
        let l = location(unit);
        position[..3].copy_from_slice(&l);
    }
    fn distance_squared_to_tile(&mut self, unit: u64, tile: (i64, i64)) -> f32 {
        let (x, y) = tile;
        let m = with_registered(|w| rec::unit_in(w, unit).map_or([[0.0; 4]; 4], |u| u.physical_model.location.m));
        crate::units::u12a_small::game::cu_distance_squared_to_tile(&m, x as i32, y as i32)
    }
    fn unit_container_dereference(&mut self, other: u64) {
        let link = crate::units::cu_records::Query::Container.live(other) as u64;
        unit_dereference(link);
    }
    fn holder_release(&mut self, unit: u64) {
        let holder = crate::units::cu_records::Query::Holder.live(unit) as u64;
        crate::units::cu_world::release_held(&mut crate::units::cu_body::game::Game::default(), holder, unit);
    }
    fn unit_init(&mut self, unit: u64, identity: (u64, i64)) {
        let (kind, player) = identity;
        let class = if kind != 0 { kind } else { class(unit) };
        eu_more::init_complex(&mut Simple, unit, class, player as u64);
    }
    // The base EEUnit contributes zero for all checksum flags.
    fn unit_checksum(&mut self, _flags: i64) -> i32 {
        0
    }
    fn sound_parameters(&mut self, unit: u64, sound: u64, parameters: &mut [f32; 4]) {
        let [v, pa, pi, ..] = parameters;
        crate::units::uck_dispatch::game::ee_units_uck_sound(p(class(unit)), p(unit), p(sound), v, pa, pi);
    }
    fn has_swim_animation(&mut self, unit: u64) -> bool {
        crate::units::pm_host::has_swim_animation(unit)
    }
    fn is_swimming(&mut self, unit: u64) -> bool {
        crate::units::pm_host::is_swimming(unit)
    }
    fn reference_other(&mut self, _unit: u64, other: u64) {
        unit_reference(other);
    }
    fn reset_complex(&mut self, unit: u64) {
        crate::units::cu_life::reset(&mut crate::units::cu_body::game::Game::default(), unit, 1, false);
    }
    fn reset_rts(&mut self, unit: u64) {
        eu_more::Lifecycle::rts_reset(&mut Simple, unit);
    }
    fn generated_count(&mut self, unit: u64) -> usize {
        with_registered(|w| rec::unit_in(w, unit).map_or(0, |u| u.complex.mAreaEffects.len()))
    }
    fn reset_unit(&mut self, unit: u64) {
        eu_more::reset(&mut Simple, unit);
    }
    fn action_changed(&mut self, unit: u64) {
        crate::units::uck_kinds::game::action_changed(class(unit), unit);
    }
    fn unit_action_changed(&mut self, _unit: u64, other: u64) {
        crate::units::uck_kinds::game::action_changed(class(other), other);
    }
    fn unit_copy_from(&mut self, unit: u64, other: u64) {
        eu_more::copy_from(&mut Simple, unit, other);
    }

    fn unit_taken(&mut self, unit: u64, suppress: bool) {
        crate::units::player_kind::unit_taken(owner(unit), unit, suppress);
    }
    fn update_free_unit_power(&mut self, _unit: u64, player: u64) {
        // `UpdateFreeUnitPower()`: EEPlayerUnits(player, 12)
        if let Some(refs) = crate::units::player::refs_of(player) {
            crate::units::player::with_ref(&refs, |p| p.update_free_unit_power());
        }
    }
    fn can_produce(&mut self, unit: u64, technology: i64) -> bool {
        let (player, kind) = owner_and_type(unit);
        crate::units::player_kind::can_produce(player, (technology as i32, kind, 1), false, 2, None)
    }
    fn pay(&mut self, unit: u64, node: u64) {
        let (player, kind) = owner_and_type(unit);
        crate::units::player_kind::ee_units_player_pay(p(player), p(node), kind, 1.0);
    }
    fn can_afford(&mut self, unit: u64, node: u64) -> bool {
        let (player, kind) = owner_and_type(unit);
        crate::units::player::refs_of(player).is_some_and(|r| r.can_afford(node, kind, 1))
    }
    fn hero_count(&mut self, unit: u64) -> i32 {
        crate::units::player::refs_of(owner(unit)).map_or(0, |r| r.hero_count(true, true))
    }
    fn part_owner(&mut self, _unit: u64, part: u64) -> u64 {
        owner(part)
    }
    fn off_map_info(&mut self, _unit: u64, cargo: u64) -> u64 {
        let found = cargo != 0
            && crate::units::player_lists::with_player_lists(owner(cargo), |l| {
                l.off_map.iter().rev().any(|r| r.mUnit.raw() as u64 == cargo)
            })
            .unwrap_or(false);
        if found {
            cargo
        } else {
            0
        }
    }
    fn deselect(&mut self, unit: u64, part: u64) {
        crate::units::selection::deselect_unit(&mut crate::units::group_host::GameGroups, owner(unit), part);
    }
    fn is_land_building(&mut self, unit: u64) -> bool {
        crate::units::cls_dispatch::class_is_land_building(class(unit))
    }
    fn part_is_land_building(&mut self, _unit: u64, part: u64) -> bool {
        crate::units::cls_dispatch::class_is_land_building(class(part))
    }
    fn affecting_count(&mut self, unit: u64) -> usize {
        with_registered(|w| rec::unit_in(w, unit).map_or(0, |u| u.complex.mAffectingAreaEffects.len()))
    }

    fn transport_class(&mut self, unit: u64) -> u64 {
        transport_class(unit)
    }
    fn transport_has_room(&mut self, unit: u64, check: crate::units::cu_cargo::RoomCheck) -> bool {
        crate::units::ucn_noted::ee_units_ucn_has_room(check.class, unit, check.complex)
    }
    fn show_local_refund(&mut self, unit: u64) -> Option<u64> {
        let (owner, target) = super::player_units::UnitQuery::Unit(unit).read(|world, unit| {
            let owner = crate::units::rec::player_handle_in(
                world,
                world.units().get_by_handle(unit).and_then(|u| u.rts.mPlayer),
            );
            let current =
                crate::world::WorldView::from_world(world).and_then(|w| w.current_player()).map_or(0, |p| p.handle());
            (owner == current).then(|| (owner, super::uu_cases::Attachment::capture(world, unit)))
        })??;
        target.create(crate::game_ids::EEGraphicEffectID::kGraphicEffectDisbandUnitEmitter, true);
        Some(owner)
    }

    fn show_teleport_arrival(&mut self, unit: u64, cargo: u64) {
        use super::cu_records::{ClassField, Query};
        let arrival = super::player_units::UnitQuery::Unit(unit).read(|world, carrier| {
            (Query::Class(ClassField::UnitType).get(world, carrier) == super::cu_cargo::UNIT_TYPE_TELEPORTER)
                .then(|| super::uu_cases::Attachment::capture(world, cargo))
        });
        if let Some(Some(target)) = arrival {
            target.create(crate::game_ids::EEGraphicEffectID::kGraphicEffectCalamityTeleportIn, false);
        }
    }
    fn reference_unit(&mut self, unit: u64) {
        unit_reference(unit);
    }
    fn sight_on_here(&mut self, unit: u64) {
        sight_here(unit, true);
    }
    fn part_sight_off(&mut self, _unit: u64, part: u64) {
        sight_here(part, false);
    }
    fn part_sight_on(&mut self, _unit: u64, part: u64) {
        sight_here(part, true);
    }
    fn other_is_foundation(&mut self, _unit: u64, other: u64) -> bool {
        is_foundation(other) != 0
    }
    fn add_dead_statistic(&mut self, unit: u64) -> i32 {
        crate::units::player_rest::game::ee_units_dead_unit_statistic(unit)
    }
    fn unit_dead_statistic(&mut self, _unit: u64, cargo: u64) -> i32 {
        crate::units::player_rest::game::ee_units_dead_unit_statistic(cargo)
    }
    fn dereference(&mut self, _unit: u64, other: u64) {
        unit_dereference(other);
    }
    fn floor_coordinate(&mut self, _unit: u64, value: f32) -> i32 {
        ee_base::math::um::floor(value)
    }
    fn float_to_long(&mut self, _unit: u64, value: f32) -> i32 {
        ee_base::math::um::lrintf(value)
    }
}

/// Unit handle bound to an explicit [`GameWorld`](crate::world::game_hooks::GameWorld) across callbacks.
pub(super) struct OwnedLiveUnit<'a> {
    pub(super) owner: &'a dyn crate::world::game_hooks::GameWorld,
    pub(super) unit: u64,
}

impl Relocation for OwnedLiveUnit<'_> {
    fn prepare(&mut self, origin: &MoveOrigin, (x, y): (i64, i64)) {
        use crate::app::minimap::live::{move_unit, Movement};
        use crate::units::{cu_view, player_lists};
        let unit = self.unit;
        let (tx, ty) = origin.coords;
        if x == crate::units::eu_body::OFF_MAP {
            let time = origin.off_map_time;
            player_lists::player_off_map_in(
                self.owner,
                origin.owner,
                player_lists::OffMapOp::Add { unit, x: tx as i32, y: ty as i32, time },
            );
        } else if tx == crate::units::eu_body::OFF_MAP {
            player_lists::player_off_map_in(self.owner, origin.owner, player_lists::OffMapOp::Remove { unit });
        }
        if origin.complex && (tx == OFF_MAP || x == OFF_MAP) {
            self.owner.update(|w| cu_view::UnitEdit::FinishCollisionPass.apply_in(w, unit));
        }
        if self.owner.inspect(|w| rec::unit_in(w, unit).is_some_and(|u| u.unit.mHitPoints != 0))
            && !self.cloaked_enemy()
            && (self.current() || !self.owner.inspect(|w| is_foundation_in(w, unit)))
        {
            move_unit(unit, Movement::MoveTo([x as i32, y as i32]));
        }
        if let Some((true, tx, ty)) = self.owner.inspect(|w| {
            rec::unit_in(w, unit)
                .map(|u| (u.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT, u.rts.mTileX, u.rts.mTileY))
        }) {
            crate::units::cu_world::game::ee_units_cu_sight_moved(p(unit), i64::from(tx), i64::from(ty), x, y);
        }
    }
    fn leave(&mut self, origin: &MoveOrigin, to: (i64, i64)) -> bool {
        use crate::units::uck_dispatch::game;
        let unit = self.unit;
        let Some(same_region) = self.owner.inspect(|w| {
            let (u, c) = rec::unit_and_class_in(w, unit)?;
            let map = w.map()?;
            map.tile_at_pos(u.rts.mTile?)?;
            if c.is_some_and(|c| c.fields.mTileSize > 1) {
                return Some(false);
            }
            let size = map
                .unit_regions_ref()
                .filter(|_| map.unit_regions_handle() == origin.regions as usize)
                .map_or(0, |r| r.size() as i32);
            Some(
                within_region(origin.coords, to, size)
                    && crate::world::WorldView::from_world(w).is_some_and(|v| !v.rts().get().mMap.is_null())
                    && map.tile(i64::from(to.0 as u32), i64::from(to.1 as u32)).is_some(),
            )
        }) else {
            return false;
        };
        if !same_region {
            game::region_membership(class_for(self.owner, unit), unit, false);
            crate::units::host_fwd::update_influence(unit, crate::cp::influence::InfluenceChange::Leave);
        }
        game::tile_membership(class_for(self.owner, unit), unit, false);
        same_region
    }
    fn enter(&mut self, to: (i64, i64), same_region: bool) {
        use crate::units::uck_dispatch::game;
        let unit = self.unit;
        game::tile_membership(class_for(self.owner, unit), unit, true);
        if !same_region {
            game::region_membership(class_for(self.owner, unit), unit, true);
            crate::units::host_fwd::update_influence(
                unit,
                crate::cp::influence::InfluenceChange::Enter(to.0 as i32, to.1 as i32),
            );
        }
    }
}

impl OwnedLiveUnit<'_> {
    pub(super) fn selected_owner(
        &self,
        require_tile: bool,
    ) -> Option<std::sync::Arc<crate::world::game_hooks::SharedWorld>> {
        self.owner.inspect(|world| {
            let record = rec::unit_in(world, self.unit)?;
            if require_tile && record.rts.mTileNode.is_none() {
                return None;
            }
            let local = crate::world::WorldView::from_world(world)?.current_player()?.handle();
            if rec::player_handle_in(world, record.rts.mPlayer) != local {
                return None;
            }
            (crate::units::cu_records::Query::Selected.get(world, self.unit) != 0).then(|| world.shared.clone())
        })
    }
    fn cloaked_enemy(&self) -> bool {
        crate::units::uu_reads::cloaked_enemy(self.unit)
    }
    pub(super) fn current(&self) -> bool {
        let local = self.owner.inspect(|w| super::cu_view::LocalOwnership.resolve(w, self.unit));
        local.viewer == Some(local.owner)
    }
    fn unit_owner(&self) -> u64 {
        self.owner.inspect(|w| super::cu_view::LocalOwnership.resolve(w, self.unit).owner)
    }
}

impl UnitLife for OwnedLiveUnit<'_> {
    fn points(&self) -> i64 {
        self.owner.inspect(|w| rec::unit_in(w, self.unit).map_or(0, |u| i64::from(u.unit.mHitPoints)))
    }
    fn write_points(&mut self, value: i32) {
        self.owner.update(|w| crate::units::cu_view::UnitEdit::HitPoints(value).apply_in(w, self.unit));
    }
    fn refresh(&mut self) {
        let unit = self.unit;
        self.owner.update(|w| {
            let Some((u, class)) = rec::unit_and_class_in(w, unit) else { return };
            if class.is_some_and(|c| c.fields.mIsInactive) && u.unit.mHitPoints <= 0 {
                let handle = w.units().handle_of_opt(u.unit.mComplexUnit);
                if handle != 0 {
                    crate::app::active_ffi::queue_unit_in(w, handle, true);
                }
            }
        });
        if let Some(owner) = self.selected_owner(true) {
            crate::units::host_fwd::post_424(&owner);
        }
    }
    fn begin_death(&mut self) {
        use crate::units::dm_body;
        let unit = self.unit;
        let (tile, off_map, player) = self
            .owner
            .inspect(|w| {
                let u = rec::unit_in(w, unit)?;
                Some((
                    u.rts.mTile.and_then(|t| w.map()?.tile_at_pos(t)).map_or(0, |t| t.as_handle() as u64),
                    i64::from(u.rts.mTileX) == crate::units::eu_body::OFF_MAP,
                    rec::player_handle_in(w, u.rts.mPlayer),
                ))
            })
            .unwrap_or_default();
        if off_map {
            crate::units::player_lists::player_off_map_in(
                self.owner,
                player,
                crate::units::player_lists::OffMapOp::Remove { unit },
            );
        }
        sight_here_for(self.owner, unit, false);
        // Sight updates can change the image list. Keep the original tile,
        // but resolve the dying unit and its owner again after the update.
        use dm_body::DmHost;
        let mut manager = dm_body::game::Game::for_owner(self.owner);
        let reveal = manager.read(|world| {
            let u = rec::unit_in(world, unit)?;
            if u.rts.mObjectKind.mValue != EE_OBJECT_COMPLEX_UNIT || !u.complex.mIsFoundation {
                return None;
            }
            let owner = crate::world::UnitView::from_world_handle(world, unit)?.player_in(world);
            let id = owner.as_ref().map_or(0, |p| i64::from(p.id() as i32));
            dm_body::get_doppelganger(world, tile, unit, id)?;
            Some((u.rts.mTileX, u.rts.mTileY, owner.map_or(0, |p| p.handle())))
        });
        if let Some((x, y, owner)) = reveal {
            dm_body::tile_shown(&mut manager, tile, i64::from(x), i64::from(y), owner);
        }
    }
    fn complex(&self) -> bool {
        self.owner.inspect(|w| rec::complex_handle_in(w, self.unit)) != 0
    }
    fn death_effects(&mut self) {
        use crate::units::audio::{self, Playback};
        let unit = self.unit;
        if let Some((provider, effect)) = self.owner.inspect(|w| {
            let (_, c) = rec::unit_and_class_in(w, unit)?;
            let effect = c?.links.mDeathEffect;
            (!effect.is_null()).then_some((w.shared.effects, effect))
        }) {
            crate::units::host_fwd::create_unit_effect(provider, unit, effect.raw() as u64, false);
        }
        let link = self.owner.inspect(|w| audio::UnitCue::Death.resolve(w, unit)).handle;
        if link != 0 {
            let (mut volume, mut pan, mut pitch) = (0.0, 0.0, 0.0);
            crate::units::uck_dispatch::game::ee_units_uck_sound(
                p(class_for(self.owner, unit)),
                p(unit),
                p(link),
                &mut volume,
                &mut pan,
                &mut pitch,
            );
            // Parameter lookup can invoke class behavior, so read the sound again.
            self.owner
                .inspect(|w| audio::UnitCue::Death.resolve(w, unit))
                .play(Playback::Spatial([volume, pan, pitch]));
        }
    }
    fn class(&self) -> (i64, i64) {
        self.owner
            .inspect(|w| {
                rec::unit_and_class_in(w, self.unit)
                    .and_then(|(_, c)| c)
                    .map(|c| (i64::from(c.fields.mCategory), i64::from(c.fields.mUnitType)))
            })
            .unwrap_or_default()
    }
    fn clear_resource(&mut self) {
        self.owner.update(|w| crate::units::cu_view::UnitEdit::ResourceAmount(0).apply_in(w, self.unit));
    }
    fn take(&mut self, amount: i32) -> i32 {
        self.owner.update(|w| {
            crate::units::cu_view::UnitEdit::TakeResource(amount).apply_in(w, self.unit);
            rec::unit_in(w, self.unit).map_or(0, |u| u.unit.mResourceAmount)
        })
    }
    fn restore_sight(&mut self) {
        sight_here_for(self.owner, self.unit, true);
    }
    fn leave_minimap(&mut self) {
        use crate::app::minimap::live::{move_unit, Movement};
        if !self.cloaked_enemy() {
            move_unit(self.unit, Movement::MoveTo([crate::units::eu_body::OFF_MAP as i32; 2]));
        }
    }
    fn release_camera(&mut self) {
        for slot in 0..2 {
            // Recheck the next slot after release, which can retire the unit.
            let selected = self.owner.inspect(|world| {
                rec::unit_in(world, self.unit)?;
                let id = world.shared.camera.unit(slot);
                (super::ffi::UnitLookup::Live.resolve_in(world, id) as u64 == self.unit).then(|| world.shared.clone())
            });
            if let Some(owner) = selected {
                owner.camera.release(slot, |id| {
                    let held = self.owner.inspect(|world| {
                        rec::unit_in(world, self.unit).map_or(0, |_| super::ffi::UnitLookup::Live.resolve_in(world, id))
                    });
                    if held != 0 {
                        release_unit_ref_in(self.owner, held as u64);
                    }
                });
            }
        }
    }
    fn taken(&mut self, keep: bool) {
        crate::units::player_kind::unit_taken(self.unit_owner(), self.unit, keep);
    }
    fn remove(&mut self) {
        crate::units::player_units::kill_unit(crate::units::player_units::Roster::OwnerOf(self.unit), self.unit, false);
    }
}

/// The unit remains a handle across visibility, placement and combat callbacks.
pub(super) struct LiveUnit(pub(super) u64);

impl LiveUnit {
    fn as_owned(&self) -> OwnedLiveUnit<'static> {
        OwnedLiveUnit { owner: &crate::astar::world_view::RegisteredWorld, unit: self.0 }
    }
    /// Selection uses the selected group of the complex unit, not the
    /// active group used by the cargo panel.
    pub(super) fn selected_owner(
        &self,
        require_tile: bool,
    ) -> Option<std::sync::Arc<crate::world::game_hooks::SharedWorld>> {
        self.as_owned().selected_owner(require_tile)
    }
    pub(super) fn current(&self) -> bool {
        self.as_owned().current()
    }
}
