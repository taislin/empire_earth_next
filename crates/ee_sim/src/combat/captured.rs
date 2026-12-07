//! The captured calls of the combat formulas (`include/ee/EECombatFormulas.h`): the formula, then, with
//! `EE_SIM_CAPTURE` set, one record of the tag, the input record's bytes and the output's (every field 4 bytes, no
//! padding). These were the header's inline wrappers; the C++ callers now make one call.

use crate::app::capture;
use crate::combat::geometry::EeCombatWeaponIn;
use crate::combat::*;

/// The bytes of a plain record.
///
/// # Safety
/// `value` points to `size` readable bytes (or `size` is 0).
unsafe fn bytes<'a>(value: *const u8, size: usize) -> &'a [u8] {
    if size == 0 || value.is_null() {
        &[]
    } else {
        // SAFETY: the caller's contract
        std::slice::from_raw_parts(value, size)
    }
}

/// A record's payload: the input's bytes, the chain's (may be empty), the output's.
pub fn payload(input: &[u8], chain: &[u8], output: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(input.len() + chain.len() + output.len());
    p.extend_from_slice(input);
    p.extend_from_slice(chain);
    p.extend_from_slice(output);
    p
}

fn record<I, O>(name: &[u8; 4], input: &I, output: &O) {
    if !capture::ee_app_capture_active() {
        return;
    }
    // SAFETY: plain records of 4-byte fields
    let (i, o) = unsafe {
        (
            bytes(core::ptr::from_ref(input).cast(), std::mem::size_of::<I>()),
            bytes(core::ptr::from_ref(output).cast(), std::mem::size_of::<O>()),
        )
    };
    capture::commit(u32::from_le_bytes(*name), &payload(i, &[], o));
}

/// `EECombatCapture(tag, input, output)`: one record of two plain values, when the capture is on.
pub fn ee_combat_capture(tag: u32, input: &[u8], output: &[u8]) {
    if !capture::ee_app_capture_active() {
        return;
    }
    capture::commit(tag, &payload(input, &[], output));
}

/// `EECombatChainCapture(tag, input, chain, output)`: the same with `chain` floats between the two.
pub fn chain_capture(tag: u32, input: &[u8], chain: &[f32], output: &[u8]) {
    if !capture::ee_app_capture_active() {
        return;
    }
    let mut c = Vec::with_capacity(chain.len() * 4);
    for &f in chain {
        c.extend_from_slice(&f.to_le_bytes());
    }
    capture::commit(tag, &payload(input, &c, output));
}

/// `EECombatEffectWeaponPoint`'s end: the weapon point of `input` over `chain` into `out` (three floats), and its
/// CBEW record (the site, the input, the chain, the point).
pub fn effect_weapon_point(site: i32, input: &EeCombatWeaponIn, chain: &[[f32; 16]], out: &mut [f32; 3]) {
    let n = if input.chain <= 0 { 0 } else { (input.chain as usize).min(chain.len()) };
    let chain_slice = &chain[..n];
    crate::combat::geometry::ee_combat_weapon_point(input, chain_slice, out);
    if !capture::ee_app_capture_active() {
        return;
    }
    // SAFETY: plain records of 4-byte fields
    let (i, c, o) = unsafe {
        (
            bytes(core::ptr::from_ref(input).cast(), std::mem::size_of::<EeCombatWeaponIn>()),
            bytes(chain_slice.as_ptr().cast(), chain_slice.len() * 64),
            bytes(out.as_ptr().cast(), 12),
        )
    };
    capture::commit(u32::from_le_bytes(*b"CBEW"), &payload(&site.to_le_bytes(), &payload(i, c, &[]), o));
}

/// EEToHitTable::GetAttackFactor, with its CBAF record.
/// EEUnitClass::GetElevationFactor, with its CBEL record.
pub fn ee_combat_elevation_captured(input: &EeCombatElevationIn) -> f32 {
    let output = elevation(input);
    record(b"CBEL", input, &output);
    output
}

/// EEComplexUnit::ApplyMorale, with its CBMO record.
pub fn ee_combat_morale_captured(input: &EeCombatMoraleIn) -> i32 {
    let output = morale(input);
    record(b"CBMO", input, &output);
    output
}

/// EEUnit::TakeHit's hit points, with its CBTH record.
pub fn ee_combat_hit_points_captured(input: &EeCombatHitPointsIn) -> EeCombatHitPointsOut {
    let output = hit_points(input);
    record(b"CBTH", input, &output);
    output
}

/// EEUnit::TakeHit's damage effect test, with its CBDE record.
pub fn ee_combat_damage_effect_captured(input: &EeCombatDamageEffectIn) -> i32 {
    let output = damage_effect(input);
    record(b"CBDE", input, &output);
    output
}

/// EEUnitClass::Regenerate, with its CBRG record (no C++ caller: uc_scratch_view's).
pub fn ee_combat_regenerate_captured(input: &EeCombatRegenerateIn) -> EeCombatRegenerateOut {
    let output = regenerate(input);
    record(b"CBRG", input, &output);
    output
}

/// EEUnitClass::HealGarrison's timer, with its CBTM record (no C++ caller: uc_scratch_view's).
pub fn ee_combat_timer_captured(input: &EeCombatTimerIn) -> EeCombatTimerOut {
    let output = timer(input);
    record(b"CBTM", input, &output);
    output
}

/// a heal, with its CBHL record (no C++ caller: uc_scratch_view's).
pub fn ee_combat_heal_captured(input: &EeCombatHealIn) -> EeCombatHealOut {
    let output = heal(input);
    record(b"CBHL", input, &output);
    output
}

/// EEGetConversionCost, with its CBCC record.
pub fn ee_combat_conversion_cost_captured(input: &EeCombatConversionCostIn) -> i32 {
    let output = conversion_cost(input);
    record(b"CBCC", input, &output);
    output
}

/// UpdateConversion's clock and chance, with its CBCV record.
pub fn ee_combat_conversion_captured(input: &EeCombatConversionIn) -> EeCombatConversionOut {
    let output = conversion(input);
    record(b"CBCV", input, &output);
    output
}

/// `EEToHitTable::GetAttackFactor` (0xdbe44; was EETerrainTable.cpp's): the factor of an attack kind against a unit
/// class (its family row of the damage table), 0 when the class cannot be attacked or a player is missing; scaled by
/// the game's difficulty rule (gameoptions.yaml) when exactly one side is human (player 0 aside). With its CBAF record.
///
/// # Safety
/// `class` a live `EEUnitClass*`; the world readable (the physics or the UI thread under the world's lock).
#[allow(clippy::unnecessary_cast)] // (c_long: 32 bits on Windows, 64 on LP64)
pub fn ee_combat_attack_factor_of(kind: i32, class: u64, player: u32, target: u32) -> f32 {
    let mut input = EeCombatAttackFactorIn::default();
    let Some((is_flare, family)) =
        crate::combat::world_views::read_class(class, |c| (c.fields.mIsFlare, c.fields.mFamily))
    else {
        return 0.0;
    };
    input.attackable = i32::from(!is_flare);
    if input.attackable != 0 {
        let p = crate::tech::tree_objects::world_player(player as i64) as u64;
        let q = crate::tech::tree_objects::world_player(target as i64) as u64;
        input.players_present = i32::from(p != 0 && q != 0);
        if input.players_present != 0 {
            use crate::units::player_kind::{kind_of, EeUnitsPlayerKindTag};
            input.attacker_human = i32::from(kind_of(p) == EeUnitsPlayerKindTag::Human && player != 0);
            input.target_human = i32::from(kind_of(q) == EeUnitsPlayerKindTag::Human && target != 0);
            input.factor = crate::combat::damage_table::ee_combat_damage_factor(family as i32, kind as i32);
            let rules = ee_data::ffi::game_rules();
            let list = &rules.game_options.difficulties;
            let difficulty = crate::world::view::world_options(false).mDifficulty as usize;
            if let Some(rule) = list.get(difficulty) {
                input.has_rule = 1;
                input.scale_human_target = rule.scale_human_target.as_float();
                input.scale_human_attacker = rule.scale_human_attacker.as_float();
            }
        }
    }
    let output = attack_factor(&input);
    record(b"CBAF", &input, &output);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_payload_is_input_chain_output() {
        assert_eq!(payload(&[1, 2], &[], &[3]), vec![1, 2, 3]);
        assert_eq!(payload(&[1], &[7, 8], &[3, 4]), vec![1, 7, 8, 3, 4]);
        assert!(payload(&[], &[], &[]).is_empty());
    }

    #[test]
    fn bytes_of_nothing_are_empty() {
        // SAFETY: no byte is read
        assert!(unsafe { bytes(std::ptr::null(), 4) }.is_empty());
        let v = 0x0403_0201u32;
        // SAFETY: four bytes of v
        assert_eq!(unsafe { bytes(core::ptr::from_ref(&v).cast(), 4) }, &[1, 2, 3, 4]);
    }

    #[test]
    fn without_a_capture_file_nothing_is_written() {
        // no EE_SIM_CAPTURE in the tests: the calls return before reading anything
        let v = [1.0f32, 2.0];
        ee_combat_capture(1, &[0u8; 8], &[0u8; 4]);
        chain_capture(1, &[0u8; 8], &v, &[0u8; 4]);
        assert!(!capture::ee_app_capture_active());
    }
}
