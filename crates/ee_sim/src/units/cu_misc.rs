//! More of `EEComplexUnit`'s bodies over its C++ members (the units' lane, round 6; were EEComplexUnit.cpp):
//! `TakeOffMap`, `UpdateWaterState`, `LoadMedia`, `SetDisabled`, `UpdateCamouflage`, `SetGatheredResource`,
//! `PlayEffect`, `ReleaseFireEffect`, `Halt`, `FleeAfterCalamity`, `LinkPart`, `ClearGoalQueue`.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::cu_body::*;

use crate::units::cu_records::{Change, ClassField, Field, Link, Query};

const ACTION_IDLE: i64 = 5000;
const ACTION_CIRCLE: i64 = 1008;
const ACTION_PREPARE_TO_MOVE: i64 = 8000;
pub(super) const ACTION_WAIT_FOR_OPEN_POSITION: u32 = 4026;
const ACTION_MOVE_TO_RESOURCE: i64 = 8008;
const TERRAIN_DEEP_WATER: i32 = 1;
const TERRAIN_SHALLOW_WATER: i32 = 10;
const TERRAIN_SPACE: i32 = 12;

pub(super) fn water_or_space(terrain: i32) -> bool {
    matches!(terrain, TERRAIN_DEEP_WATER | TERRAIN_SHALLOW_WATER | TERRAIN_SPACE)
}

/// `kMovementSeaOrSpace`
const MOVEMENT_SEA_OR_SPACE: i64 = 4 | 8;
const CATEGORY_LAND_CITIZEN: i64 = 6;
const CATEGORY_GATE: i64 = 0x19;
const UNIT_TYPE_MARKET_CP: i64 = 0x321;

/// `TakeOffMap()`: the unit and its parts deselected (by every player's view), moved away and deactivated; idle
/// unless casting the 0x77c calamity; stopped, its effects and tint released.
pub fn take_off_map<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    #[cfg(not(test))]
    super::step::UnitStep::live(unit, |mut step| {
        super::uc_body::UnitEdit::KeepMapPosition.apply_in(step.world, unit);
        step.drop_path();
        step.change(Change::Field(Field::ClearCollision));
    });
    #[cfg(test)]
    {
        h.edit_unit(unit, crate::units::uc_body::UnitEdit::KeepMapPosition);
        h.drop_path(unit);
        h.write_record(unit, Change::Field(Field::ClearCollision));
    }
    let mut part = unit;
    while part != 0 {
        h.deselect(unit, part);
        let mut i: i64 = 1;
        while i < h.read_record(unit, Query::NumPlayers) {
            let player = h.read_record(unit, Query::PlayerAt(i as u16));
            if h.player_views(part, player) {
                h.player_update_selection(part, player);
            }
            if h.player_selected_views(part, player) {
                h.player_clear_selected_viewed(part, player);
            }
            i += 1;
        }
        #[cfg(test)]
        h.edit_unit(part, crate::units::uc_body::UnitEdit::KeepMapPosition);
        part = h.suspend_part(unit, part);
    }
    if h.read_record(unit, Query::IdleOffMap) != 0 {
        h.start_action(unit, ACTION_IDLE);
        h.action_changed(unit);
    }
    h.write_record(unit, Change::Stop);
    h.release_conversion_effect(unit);
    h.release_heal_effect(unit);
    h.write_record(unit, Change::Field(Field::Tinted(false)));
    h.release_fire_effect(unit);
}

/// `UpdateWaterState(on_tile)`: a sea or space unit's water state from its tile's water level (`on_tile`) or its
/// class's water kind; 0 for the others.
pub fn update_water_state<H: CuHost + ?Sized>(h: &mut H, unit: u64, on_tile: bool) {
    let set = |h: &mut H, state: i64| {
        h.write_record(unit, Change::Field(Field::WaterState(state as i32)));
    };
    if on_tile {
        if h.read_record(unit, Query::Class(ClassField::Domains)) & MOVEMENT_SEA_OR_SPACE == 0 {
            return;
        }
        let Some(level) = h.water_level(unit) else { return };
        let mode = h.read_record(unit, Query::Class(ClassField::WaterKind));
        if level >= 0 && mode != 0 {
            if (level > 0 && mode == 2) || mode == 1 {
                return set(h, 2);
            }
            if mode == 2 {
                return set(h, 3);
            }
        }
        set(h, 0);
    } else if h.read_record(unit, Query::Class(ClassField::Domains)) & MOVEMENT_SEA_OR_SPACE != 0 {
        if h.read_record(unit, Query::Class(ClassField::WaterKind)) == 1 {
            set(h, 2);
        } else if h.read_record(unit, Query::Class(ClassField::WaterKind)) == 2 {
            set(h, 3);
        } else {
            set(h, 0);
        }
    } else {
        set(h, 0);
    }
}

/// `LoadMedia(foundation)`: the unit's media, its class's buttons (not a land building's), the foundation's model
/// or the animation's with fresh turret angles, orbitals and wheels copied from the model.
pub fn load_media<H: CuHost + ?Sized>(h: &mut H, unit: u64, foundation: bool) {
    h.unit_load_media(unit, foundation);
    if !h.is_land_building(unit) {
        h.load_buttons(unit);
    }
    h.write_record(unit, Change::Field(Field::Foundation(foundation)));
    if foundation {
        h.set_foundation_model(unit);
        return;
    }
    let model = h.model(unit);
    h.set_graphic_model(unit, model.handle);
    let parts = h.graphic_components(&model);
    h.update_life(unit, crate::units::cu_life::LifeUpdate::LoadParts(parts));
}

/// `SetDisabled(away, reason)`: the flag and reason (an air base leaves or rejoins the air traffic), the time warp's
/// tint, or the tint cleared when not cloaked.
pub fn set_disabled<H: CuHost + ?Sized>(h: &mut H, unit: u64, away: bool, reason: i64) {
    if (h.read_record(unit, Query::Disabled) != 0) == away {
        return;
    }
    let airport = h.read_record(unit, Query::Class(ClassField::AirTrafficType));
    h.write_record(unit, Change::Field(Field::Disabled(away)));
    h.write_record(unit, Change::Field(Field::DisabledReason(reason as u32)));
    if airport != 0 && h.is_air_base(unit) {
        if h.read_record(unit, Query::Disabled) != 0 {
            h.atc_remove_airport(unit, airport);
        } else {
            h.atc_add_airport(unit, airport);
        }
    }
    let reason = reason as i32;
    if away {
        if reason == 0x1a || reason == 0x1c {
            h.write_record(unit, Change::Field(Field::Tinted(true)));
            h.write_record(unit, Change::Field(Field::TimeWarp));
        }
    } else if h.read_record(unit, Query::HasCloakTime) == 0 {
        h.write_record(unit, Change::Field(Field::Tinted(false)));
    }
}

/// A script transition resolves both action kinds after trigger callbacks
/// and before installing the new command. Reapplying the current command
/// after a copy cannot cross the idle boundary.
#[derive(Clone, Copy)]
pub(super) enum CamouflageCommand {
    Requested(u32),
    Script(u64),
    Current,
}

#[derive(PartialEq, Eq, Debug)]
pub(super) enum CamouflageClock {
    Keep,
    EnterIdle,
    LeaveIdle,
}

impl CamouflageCommand {
    fn transition(self, current: u32, kind: impl FnOnce(u64) -> u32) -> CamouflageClock {
        let next = match self {
            Self::Requested(id) => id,
            Self::Script(handle) => kind(handle),
            Self::Current => current,
        };
        match (current == ACTION_IDLE as u32, next == ACTION_IDLE as u32) {
            (false, true) => CamouflageClock::EnterIdle,
            (true, false) => CamouflageClock::LeaveIdle,
            _ => CamouflageClock::Keep,
        }
    }
}

impl crate::units::cu_records::RecordQuery for CamouflageCommand {
    type Value = CamouflageClock;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let current = crate::world::UnitView::from_world_handle(world, unit).map_or(0, |u| u.command_type());
        self.transition(current, |action| crate::units::script::action_kind_in(&world.scripts, action).unwrap_or(0))
    }
    #[cfg(test)]
    fn recorded(
        self,
        peer: Option<u64>,
        mut read: impl FnMut(crate::units::cu_records::Trace, u64, i64) -> i64,
    ) -> Self::Value {
        use crate::units::cu_records::Trace;
        assert!(peer.is_none());
        self.transition(read(Trace::CommandType, 0, 0) as u32, |action| read(Trace::ScriptAction, action, 0) as u32)
    }
}

/// `UpdateCamouflage(action)`: the camouflage power's units (without vital buildings, no camouflage: uncloaked,
/// off an enemy's minimap) start or stop their camouflage clock as they go idle or move.
pub(super) fn update_camouflage<H: CuHost + ?Sized>(h: &mut H, unit: u64, action: CamouflageCommand) {
    let camouflaged = h.has_camouflage(unit) && h.camouflage_set(unit) != 0 && {
        let set = h.camouflage_set(unit);
        h.read_record(unit, Query::SetHasType(set)) != 0
    };
    if !camouflaged {
        h.write_record(unit, Change::Field(Field::CamouflageTimer(0)));
        h.write_record(unit, Change::Field(Field::U32C(0)));
        return;
    }
    if (h.read_record(unit, Query::VitalBuildings) as i32) < 1 {
        let cloaked = h.read_record(unit, Query::Cloakable) != 0 && h.read_record(unit, Query::Cloaked) != 0;
        if cloaked && h.cloaked_enemy(unit) {
            h.show_on_minimap(unit);
        }
        h.write_record(unit, Change::Field(Field::ClearCloakable));
        h.write_record(unit, Change::Field(Field::ClearCloaked));
        h.write_record(unit, Change::Field(Field::CamouflageTimer(0)));
        h.write_record(unit, Change::Field(Field::U32C(0)));
        return;
    }
    match h.read_record(unit, action) {
        CamouflageClock::Keep => {}
        CamouflageClock::LeaveIdle => {
            h.write_record(unit, Change::Field(Field::CamouflageTimer(0)));
            let timing = h.camouflage_timing2(unit);
            h.write_record(unit, Change::Field(Field::U32C(timing)));
        }
        CamouflageClock::EnterIdle => {
            let timing = h.camouflage_timing(unit);
            h.write_record(unit, Change::Field(Field::CamouflageTimer(timing)));
            h.write_record(unit, Change::Field(Field::U32C(0)));
        }
    }
}

impl super::step::UnitStep<'_> {
    /// Install the new link only after any actions and releases finish.
    /// The holder and user count both refer to this arena generation.
    pub(super) fn acquire_resource(self, resource: u64) {
        let units = self.world.units_mut();
        let id = units.id_of_handle(resource);
        if let Some(worker) = self.key.and_then(|key| units.get_mut(key)) {
            worker.complex.mGatheredResource = id;
        }
        if let Some(id) = id {
            units.add_holder(id);
            units.set_gathering(self.handle, true);
        }
    }

    /// Decrement the previous resource first. A missing or recycled link has
    /// nothing to release. Zero skips the search but still releases the link.
    pub(super) fn release_resource(self) -> Option<u64> {
        let id = self.key?;
        let resource_id = self.world.units().get(id)?.complex.mGatheredResource?;
        let resource = self.world.units().get(resource_id)?.as_handle();
        self.world.units_mut().set_gathering(self.handle, false);
        let valid = self.world.units().get(resource_id)?.rts.mIsValid;
        if valid {
            let worker = crate::world::view::UnitView::from_world_id(self.world, id)?;
            if worker.command_handle() != 0 && worker.command_type() != ACTION_WAIT_FOR_OPEN_POSITION {
                return Some(resource);
            }
        }
        Some(0)
    }
}

/// `SetGatheredResource(resource)`: the old resource released (a gatherer waiting for it sent there, unless this
/// one waits), the new one referenced and used.
pub fn set_gathered_resource<H: CuHost + ?Sized>(h: &mut H, unit: u64, resource: u64) {
    if let Some(waiting) = h.release_gatherer(unit) {
        if waiting != 0 {
            h.unit_start_action(waiting, ACTION_MOVE_TO_RESOURCE);
            h.unit_action_changed(unit, waiting);
        }
        // Waking a worker can change the resource before the release.
        let old = h.read_record(unit, Query::Gathered) as u64;
        h.dereference(unit, old);
        h.write_record(unit, Change::Link(Link::GatheredResource, 0));
    }
    if resource == 0 {
        return;
    }
    h.start_gathering(unit, resource);
}

/// `PlayEffect(technology)`: the current research's media released (a hero's slot given back), the new research
/// set and its media loaded.
pub fn play_effect<H: CuHost + ?Sized>(h: &mut H, unit: u64, technology: i64) {
    if h.read_record(unit, Query::Research) != 100000 {
        let node = h.current_node(unit);
        if node != 0 {
            crate::units::cu_cargo::release_queued_hero(h, unit, node);
        }
        if h.read_record(unit, Query::WorldClearing) == 0 {
            h.post_unload_technology(unit);
        } else {
            h.unload_research_media(unit);
        }
    }
    h.write_record(unit, Change::Field(Field::Research(technology as i32)));
    if technology as i32 != 100000 {
        h.post_load_technology(unit, technology);
    }
}

/// `ReleaseFireEffect()`: a citizen's, gate's or wall's fire effect destroyed; the CP market's cloak removed.
pub fn release_fire_effect<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let category = h.read_record(unit, Query::Class(ClassField::Category));
    if category == CATEGORY_LAND_CITIZEN
        || category == CATEGORY_GATE
        || h.read_record(unit, Query::Class(ClassField::IsWall)) != 0
    {
        super::cu_world::AttachedEffect::Fire.release(h, unit);
    } else if h.read_record(unit, Query::Class(ClassField::UnsignedType)) == UNIT_TYPE_MARKET_CP {
        h.remove_cloak_effect(unit);
    }
}

/// `Halt()`: the build targets, the first goal queue and the goals cleared (an air base's queue too); circling or
/// idle.
pub fn halt<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    crate::units::cu_world::clear_build_targets(h, unit);
    h.clear_goal_queue(unit, 0);
    h.clear_goals(unit);
    if h.is_air_base(unit) {
        h.atc_clear_airport_queue(unit, 0);
    }
    let action = if h.read_record(unit, Query::Class(ClassField::Circles)) != 0 { ACTION_CIRCLE } else { ACTION_IDLE };
    h.start_action(unit, action);
    h.action_changed(unit);
}

/// `FleeAfterCalamity(stay)`: a computer's unit goes idle; a human's (unless `stay`, a byte) runs to a random point
/// ahead.
pub fn flee_after_calamity<H: CuHost + ?Sized>(h: &mut H, unit: u64, stay: i64) {
    if h.read_record(unit, Query::HasComputer) != 0 {
        h.start_action(unit, ACTION_IDLE);
    } else {
        if stay as u8 != 0 {
            return;
        }
        let mut point = [0.0f32; 4];
        if !h.random_point_ahead(unit, &mut point) {
            return;
        }
        h.flee_goal(unit, &mut point);
        h.start_action(unit, ACTION_PREPARE_TO_MOVE);
    }
    h.action_changed(unit);
}

/// `LinkPart(previous)`: the unit unlinked from its previous part and linked after `previous` (both references
/// counted).
pub fn link_part<H: CuHost + ?Sized>(h: &mut H, unit: u64, previous: u64) {
    unlink_previous(h, unit);
    #[cfg(not(test))]
    crate::units::step::UnitStep::live(unit, |mut step| attach_part(&mut step, previous));
    #[cfg(test)]
    {
        h.write_record(unit, Change::Link(Link::PreviousPart, previous));
        if previous != 0 {
            h.reference_other(unit, previous);
            h.write_record(unit, Change::PreviousNext(true));
            h.reference_other(unit, unit);
        }
    }
}

/// An old link may invoke the last dereference, so complete all releases
/// before borrowing the roster to install its replacement.
pub(super) fn unlink_previous<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let old = h.read_record(unit, Query::PreviousPart) as u64;
    if old != 0 {
        let next = h.read_record(unit, Query::PreviousNext) as u64;
        if next != 0 {
            h.dereference(unit, next);
        }
        h.write_record(unit, Change::PreviousNext(false));
        h.dereference(unit, old);
    }
}

pub(super) fn attach_part(step: &mut crate::units::step::UnitStep<'_>, previous: u64) {
    step.change(Change::Link(Link::PreviousPart, previous));
    if previous != 0 {
        if let Some(id) = step.world.units().id_of_handle(previous) {
            step.world.units_mut().add_holder(id);
        }
        step.change(Change::PreviousNext(true));
        step.retain();
    }
}

/// `ClearGoalQueue(index)`: the first queue's goals abandoned, the queue cleared, the gathered resource released,
/// an air base's queue cleared, the goals refreshed.
pub fn clear_goal_queue<H: CuHost + ?Sized>(h: &mut H, unit: u64, index: i64) {
    let index = index as u32;
    if index == 0 {
        let mut i = 0;
        while i < h.first_queue_len(unit) {
            h.abandon_goal(unit, i);
            i += 1;
        }
    }
    h.goal_queue_clear(unit, index as usize);
    h.clear_gathered_resource(unit);
    if h.read_record(unit, Query::HasClass) != 0 {
        if h.is_air_base(unit) && h.read_record(unit, Query::Class(ClassField::AirTrafficType)) != 0 {
            h.atc_clear_airport_queue(unit, i64::from(index));
        }
        h.refresh_goals(unit);
    }
}

#[cfg(test)]
#[path = "cu_misc_tests.rs"]
mod tests;
