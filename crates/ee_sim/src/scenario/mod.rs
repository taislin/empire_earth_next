//! The scenario manager's simulation logic (docs/RUST_PLAN.md R5b.5).
//!
//! The C++ classes of `src/Empire Earth/Scenario Manager` keep their members, object lifetimes and saves
//! (`EEScenarioManager`, `EESMTrigger`, `EESMCondition`, `EESMObject`, `EESMArea`, `EESMEffect`; no vtables since
//! scenario/RTS round 3, the manager's element lists Rust's: manager.rs `EeScenarioLists`); they hand plain
//! records to these functions. Queries and effects use typed host methods. Each decision follows the
//! C++'s, in its order (RUST_PLAN 2.1: the same reads and random draws in the same order, `f32` arithmetic as the
//! C++ writes it, the C cast's x86-64 result, wrapping integers).
//!
//! - [`host`]: scenario queries and the effect capabilities of a running scenario.
//! - [`condition`]: `EESMCondition::Compare`, `Evaluate` and `GetPlayerValue`, `EEScenarioManager::ChoosePlayer`
//!   with the AI's shuffle.
//! - [`area`]: `EESMArea::ContainsTile`, `ContainsUnit` and `GetCenterTile` (rectangles, continents, towns).
//! - [`object`]: `EESMObject::AcceptsClass` and `PickUnitType` (the class filter by epoch, family, AI kind, set).
//! - [`objeval`]: `EESMObject::Evaluate`, the object's units rebuilt and filtered (the list the C++'s).
//! - [`trigger`]: `EESMTrigger::Evaluate` with its condition chain (`EESMTConditionWrapper::Evaluate`), duration
//!   and the timed effects it schedules.
//! - [`ids`]: the named kinds the triggers store (once `ee/EEScenarioIDs.h`).
//! - [`fields`]: the effect's, condition's and object's numbers as records the C++ classes derive from (their
//!   defaults and index upkeep); [`save`]: their `Load` and `Save` over [`stream`], the `FSFile` calls by operation.
//! - [`manager`]: the manager's own numbers as a record the C++ class derives from, its timed effects' queue, and
//!   its `Load` and `Save`.
//! - [`cinematic`]: the cinematics' start, end and exit, the round's dialog messages, the pending effects' replay.
//! - [`round`]: `EEScenarioManager::Update`, the clocks and the trigger round with the timed effects.
//! - [`create`]: the Create Units effect's counts, owners and classes (`EESMEffect::CreateUnits`).
//! - [`placement`]: where a Create effect places a unit (`EESMObject::FindPlacement`), `IsNearTile`, `IsNearUnit`.
//! - [`player`]: the Set Player Attribute effect as a plan of writes (`EESMEffect::SetPlayerAttribute`).
//! - [`attribute`]: a unit's value for an object's attribute filter (`EESMObject::GetUnitAttribute`) as a table.
//! - [`class_attribute`]: a class attribute's new upgrade value (`EEModifyUnitAttribute`'s arithmetic).
//! - [`unit_change`]: one unit's attribute changed (`EEChangeUnit`: the draws, the clamps, which value changes).
//! - [`aivar`]: the Set AI Variable effect's table as data (`EESMEffect::SetAIVariable`).
//! - [`tokens`]: a message's tags expanded (`EESMEffect::ExpandTokens`).
//! - [`lists`]: the manager's element lists as the editor changes them (sort, new, move, delete, duplicate, the
//!   name lists) and the index upkeep after each change (the `Renumber*` and `Remap*` broadcasts).
//! - [`text`]: the trigger text file (the editor's export and import of the scenario's translatable texts).
//! - [`effect`]: trigger execution with direct player, unit, technology, media and calamity effects.
//!   [`task`] issues group and transport orders. [`effect_ai`] handles military effects.
//! - [`event`]: the data-driven events' effects (`EEEvent::Trigger`, `RunEffect` and its handlers, `LoadEvents`).
//! - [`ffi`]: the C ABI the C++ classes call.
//! - [`entry`]: the C++ methods that were glue around a Rust call (capture wrappers, host and stream tables, the
//!   elements' saves and copies, the area's methods, the manager's list entries), whole in Rust.
//! - [`area_fields`]: `EESMArea`'s numbers as a record the C++ class derives from; `BuildRegions`' area inputs.
//! - [`sm_capture`]: TEST ONLY, the simulation capture's scenario records (SMCE .. SMCU) over the C++ reads.

pub mod ai_store;
pub mod aivar;
pub mod area;
pub mod area_fields;
pub mod attribute;
pub mod cinematic;
pub mod class_attribute;
pub mod condition;
pub mod create;
pub mod effect;
pub mod effect_ai;
pub mod effect_bindings;
#[cfg(test)]
mod effect_trace;
pub mod effect_types;
pub mod elements;
pub mod entry;
pub mod event;
#[cfg(not(test))]
pub mod event_native;
pub mod ffi;
pub mod fields;
pub mod host;
#[cfg(not(test))]
pub mod host_native;
pub mod ids;
pub mod lists;
pub mod manager;
pub mod manager_compose;
pub mod object;
pub mod object_reads;
pub mod objeval;
pub mod placement;
pub mod player;
pub mod read_compose;
pub mod round;
pub mod run_state;
pub mod save;
pub mod sm_capture;
pub mod sm_capture_game;
pub mod store;
pub mod stream;
pub mod task;
pub mod tech_native;
pub mod text;
pub mod text_file;
pub mod tokens;
pub mod trigger;
pub mod trigger_members;
pub mod unit_change;
pub mod unit_views;
pub mod world_views;

#[cfg(test)]
mod cpp_consts_tests;

/// The C cast `(long)inValue` of a float as the x86-64 build compiles it (`cvttss2si`): toward zero, and the
/// conversion's "indefinite" value `i32::MIN` for NaN or a value out of range (`as i32` would saturate).
#[inline]
pub fn ftol(value: f32) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ftol_truncates_toward_zero_with_the_indefinite_value() {
        assert_eq!(ftol(2.9), 2);
        assert_eq!(ftol(-2.9), -2);
        assert_eq!(ftol(-0.5), 0);
        assert_eq!(ftol(f32::NAN), i32::MIN);
        assert_eq!(ftol(3.0e9), i32::MIN);
        assert_eq!(ftol(-2_147_483_648.0), i32::MIN);
    }
}
pub mod calamity_effects;
pub mod class_effects;
pub mod group_orders;
pub mod media_effects;
pub mod object_effects;
pub mod placement_effects;
pub mod player_effects;
pub mod technology_effects;
pub mod transport_orders;
pub mod unit_effects;
