//! The AI effects that steered a computer player's military (`EESMEffect::BuildObject`, `CreateAIMilitaryGroup`,
//! `ModifyAIMilitaryTarget`). They raised or aimed the C++ classic AI's attack groups, which main's stage 5 deleted
//! with the C++ combat tree (the Lua AIs command their own soldiers; main's docs/AI_RESEARCH.md section 8.90).
//!
//! Modify AI Military Target is kept: the trigger's attack and defend targets are what a scenario asks its computer
//! players to do (upstream scen_targets.c), and the Lua AIs read them through `ai.scen_targets()`. The store is a side
//! table keyed by player, replaced/removed by the effect's add flag and read at the target's tile.

use std::sync::Mutex;

use crate::scenario::effect::{
    area_point, count, evaluate, exists, players, tile, unit_at, w, EE_SCENARIO_WORLD_PLAYER_IS_HUMAN,
};
use crate::scenario::fields::EeScenarioEffectFields;
use crate::scenario::host::Host;

/// One of a computer player's scenario military targets: the tile, and whether it is an attack (else a defend) target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiTarget {
    pub player: u32,
    pub x: i32,
    pub y: i32,
    pub attack: bool,
}

static TARGETS: Mutex<Vec<AiTarget>> = Mutex::new(Vec::new());

/// Drops every target (a new game or scenario: the lists belong to the one that set them).
pub fn clear_targets() {
    TARGETS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Player `player`'s targets (the attack ones and the defend ones), as at the last effect.
pub fn ai_targets(player: u32) -> Vec<(i32, i32, bool)> {
    TARGETS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|t| t.player == player)
        .map(|t| (t.x, t.y, t.attack))
        .collect()
}

/// Build Object: nothing (the computer players' C++ attack groups are gone).
pub fn build_object<H: Host>(_h: &mut H, _e: &EeScenarioEffectFields) {}

/// Create AI Military Group: nothing (the computer players' C++ attack groups are gone).
pub fn create_ai_military_group<H: Host>(_h: &mut H, _e: &EeScenarioEffectFields) {}

/// Adds one target for `player` (the effect's add, without the player resolution): the sim's `--scen-target` test
/// seam (upstream `scentarget`'s add). A target already on the list is not added twice.
pub fn add_target(player: u32, x: i32, y: i32, attack: bool) {
    let mut targets = TARGETS.lock().unwrap_or_else(|e| e.into_inner());
    if !targets.iter().any(|t| t.player == player && t.x == x && t.y == y && t.attack == attack) {
        targets.push(AiTarget { player, x, y, attack });
    }
}

/// Modify AI Military Target: the selected computer players' attack or defend list gets the effect's target (a unit's
/// tile, or an area's middle) added, or the same target removed when the effect is an "off". Nothing is stored for a
/// human seat or a target that no longer resolves.
pub fn modify_ai_military_target<H: Host>(h: &mut H, e: &EeScenarioEffectFields) {
    let (x, y) = if e.mUsesTargetArea {
        match area_point(h, e.mTargetArea) {
            Some((x, y, _)) => (x as i32, y as i32),
            None => return,
        }
    } else {
        if e.mTargetObject == 0 {
            return;
        }
        evaluate(h, e.mTargetObject);
        if count(h, e.mTargetObject) == 0 {
            return;
        }
        let id = unit_at(h, e.mTargetObject, 0);
        if !exists(h, id) {
            return;
        }
        let (x, y) = tile(h, id);
        (x as i32, y as i32)
    };
    let mut targets = TARGETS.lock().unwrap_or_else(|e| e.into_inner());
    for &p in &players(h, e.mPlayer) {
        if p < 1 || w(h, EE_SCENARIO_WORLD_PLAYER_IS_HUMAN, &[p as i64]) != 0 {
            continue;
        }
        let player = p as u32;
        let same = |t: &AiTarget| t.player == player && t.x == x && t.y == y && t.attack == e.mIsAttack;
        if e.mIsAddTarget {
            if !targets.iter().any(same) {
                targets.push(AiTarget { player, x, y, attack: e.mIsAttack });
            }
        } else {
            targets.retain(|t| !same(t));
        }
    }
}
