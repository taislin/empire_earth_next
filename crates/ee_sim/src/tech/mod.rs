//! The tech tree, the event effects and the calamities' timing (docs/RUST_PLAN.md R5b.2).
//!
//! The C++ classes keep their members and object lifetimes (`EETechTree`, `EETechTreeEpoch`, `EETechTreeNode` in
//! `ee/EEPlayer.h`, `EEEvent`, the calamity classes); they hand plain views to these functions and apply what comes
//! back, so every decision and every piece of arithmetic here is the C++'s, in its order (RUST_PLAN 2.1: `f32` in the
//! same order, wrapping integers, `lrintf` and the C cast's x86-64 result, never `as`).
//!
//! - [`effects`]: `EEApplyEventEffect` (the float and the integer forms), the gather rates, the hit point and flight
//!   time rescale, the terrain masks, which stat an attribute changes, and `RunEffect`'s dispatch.
//! - [`tree`]: a node's and an epoch's availability, prerequisites, research decisions, costs and research counters
//!   toward the next epoch; the tree's checksum, `DependsOn` and `SumCosts` over a view of the tree.
//! - [`calamity`]: a calamity's age against its class's lifetime.
//! - [`calamity_class`]: the calamity classes' data as one record and their per-class virtuals as tables.
//! - [`calamity_record`]: an active calamity's numbers as one record, its `Reset`, checksum, `Load` and `Save`.
//! - [`calamity_cast`]: `CanCastAt` and the classes' target and location tests.
//! - [`calamity_update`]: every calamity class's own update over a host of world calls.
//! - [`calamity_views`]: the calamity hosts' reads of the target, the caster and the map from the world views.
//! - [`calamity_start`]: every calamity class's `Start` and `Stop` over the same host.
//! - [`contagion_save`]: the contagion helpers' and their manager's `Load`, `Save` and checksum.
//! - [`contagion`]: the contagion helpers' update and spread over a host, the functors' damage arithmetic.
//! - [`contagion_store`]: the contagion manager and its helpers whole (their lists, units, update, saves, dumps).
//! - [`contagion_functor`]: the six contagion functors as one record: their numbers, getters and `Apply`'s hit.
//! - [`nodes`]: the tree's, the epochs' and the nodes' members as records and the tree's walks over them (research,
//!   availability, obsolescence, the epochs, the saved game, the checksum, the media table).
//! - [`node_media`]: a node's media walk and cost text, an epoch's media of one kind.
//! - [`nodes_capture`]: the tree's capture records where its walks run (TNRS, TNPR, TSOL, TTRS, TEPO, TRTE, TNWK).
//! - [`tech_ids`]: the epoch count and each node id's epoch (`gEpochCount`, `EETechTreeEpochOf`).
//! - [`area_effect`]: the area effects' eight kinds as one record over a host of world calls, their templates'
//!   numbers, player and area tests.
//! - [`area_effect_save`]: the area effects' running state in a saved game.
//! - [`capture`]: the simulation capture's records (`ee/EETechCapture.h`) and their replay.
//! - [`capture_rec`]: the capture's plain tech records (node, epoch and tree states; TCST, EVHP, CALC) and the
//!   TRTE, EVUN and TNWK collections (TEST ONLY).
//! - [`civ`]: the civilization manager's and the civilization powers' tables and their queries (whole in Rust).
//! - [`civ_apply`]: an upgrade applied to a player, a level on a class's upgrade and a power granted, over a host.
//! - [`civ_file`]: a civilization file's bytes read, a file applied to a player, a player's upgrade request granted.

pub mod area_effect;
pub mod area_effect_save;
pub mod area_records;
pub mod calamity;
pub mod calamity_cast;
pub mod calamity_cast_world;
pub mod calamity_class;
pub mod calamity_record;
pub mod calamity_start;
pub mod calamity_update;
pub mod calamity_views;
pub mod capture;
pub mod capture_rec;
pub mod civ;
pub mod civ_apply;
pub mod civ_file;
#[cfg(test)]
mod civ_tests;
pub mod civilization;
pub mod contagion;
pub mod contagion_functor;
pub mod contagion_save;
pub mod contagion_store;
pub mod effects;
pub mod ffi;
pub mod node_media;
pub mod nodes;
pub mod nodes_capture;
pub mod pricing;
pub mod store;
pub mod sweep;
pub mod tech_ids;
pub mod tree;
pub mod tree_objects;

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

/// `UMCeil` (`LowLevelEngineCore.h`): `lrintf`, then one up when that is below the value (compared as a float).
#[inline]
pub fn um_ceil(value: f32) -> i32 {
    let result = ee_base::math::um::lrintf(value);
    if (result as f32) < value {
        result.wrapping_add(1)
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ftol_truncates_toward_zero_with_the_indefinite_value() {
        assert_eq!(ftol(2.9), 2);
        assert_eq!(ftol(-2.9), -2);
        assert_eq!(ftol(0.0001), 0);
        assert_eq!(ftol(f32::NAN), i32::MIN);
        assert_eq!(ftol(3.0e9), i32::MIN);
        assert_eq!(ftol(-3.0e9), i32::MIN);
        assert_eq!(ftol(-2_147_483_648.0), i32::MIN);
        assert_eq!(ftol(2_147_483_520.0), 2_147_483_520);
    }

    #[test]
    fn um_ceil_rounds_up_from_the_nearest() {
        assert_eq!(um_ceil(2.0), 2);
        assert_eq!(um_ceil(2.1), 3);
        assert_eq!(um_ceil(2.5), 3); // lrintf gives 2 (half to even), below 2.5: one up
        assert_eq!(um_ceil(3.5), 4); // lrintf gives 4
        assert_eq!(um_ceil(-2.5), -2);
        assert_eq!(um_ceil(-2.1), -2);
        assert_eq!(um_ceil(0.0), 0);
    }
}
