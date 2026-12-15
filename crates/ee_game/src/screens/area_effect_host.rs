//! Queries for area-effect coverage, ticks and capture. The simulation
//! resolves player and building searches through its area records.

use ee_sim::tech::area_effect::{EeAreaEffectCall, EeAreaEffectOp, EeAreaEffectReply};

use crate::screens::game_cpp::AreaCpp;

/// `kUnitTypeSpaceDock` and `kUnitTypeSpaceTurret` (`ee/EEUnitClassIDs.h`).
const SPACE_DOCK: u64 = 0x2d8;
const SPACE_TURRET: u64 = 0x302;

/// The effect's owner unit (0 without an effect or an owner).
fn owner<C: AreaCpp + ?Sized>(c: &mut C, effect: usize) -> usize {
    if effect != 0 {
        c.aeh_owner(effect)
    } else {
        0
    }
}

pub(super) fn relation_bits(same: bool, allied: bool, enemy: bool) -> i32 {
    i32::from(same) | i32::from(allied) << 1 | i32::from(enemy) << 2
}

/// One area effect host call: its reply in `r`.
pub(crate) fn host<C: AreaCpp + ?Sized>(
    c: &mut C,
    effect: usize,
    target: usize,
    call: &EeAreaEffectCall,
    r: &mut EeAreaEffectReply,
) {
    let t = target;
    match call.op {
        EeAreaEffectOp::TargetInSet => r.ok = c.aeh_set_contains(t, call.a),
        EeAreaEffectOp::TargetTechKind4 => r.ok = c.aeh_tech_kind(call.a, t) == 4,
        EeAreaEffectOp::Relation => r.value = c.aeh_relation(call.a, call.b),
        EeAreaEffectOp::TargetBuilt => r.ok = c.aeh_built(t),
        EeAreaEffectOp::TargetRepairable => r.ok = c.aeh_repairable(t),
        EeAreaEffectOp::TargetPosition => {
            let mut pos = [0.; 3];
            c.aeh_position(t, &mut pos);
            r.x = pos[0];
            r.y = pos[1];
        }
        EeAreaEffectOp::Continent => {
            c.aeh_tile_x(call.a);
            c.aeh_tile_y(call.b);
            r.value = c.aeh_continent();
        }
        EeAreaEffectOp::TargetCarrierPlanet => {
            let carrier = c.aeh_carrier(t);
            let kind = if carrier != 0 { c.aeh_unit_type(t) } else { 0 };
            r.ok = carrier != 0 && (kind == SPACE_DOCK || kind == SPACE_TURRET);
            r.value = if r.ok { c.aeh_planet(carrier) } else { 0 };
        }
        EeAreaEffectOp::TargetHitPoints => r.value = c.aeh_hit_points(t),
        EeAreaEffectOp::TargetMaxHitPoints => r.value = c.aeh_max_hit_points(t),
        EeAreaEffectOp::InCinematic => r.ok = c.aeh_in_cinematic(),
        EeAreaEffectOp::TargetSetHitPoints => c.aeh_set_hit_points(t, call.a),
        EeAreaEffectOp::OwnerScale => {
            let owner = owner(c, effect);
            r.ok = owner != 0;
            r.x = if owner != 0 { c.aeh_owner_scale(owner) } else { 1.0 };
        }
        EeAreaEffectOp::OwnerHitPoints => {
            let owner = owner(c, effect);
            r.value = c.aeh_hit_points(owner);
        }
        EeAreaEffectOp::OwnerLeadership => {
            let owner = owner(c, effect);
            r.x = c.aeh_leadership(owner);
        }
        EeAreaEffectOp::OwnerGarrisonBonus => {
            let owner = owner(c, effect);
            r.x = c.aeh_garrison_bonus(owner);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    fn run(fake: &mut Fake, effect: usize, call: EeAreaEffectCall) -> EeAreaEffectReply {
        let mut r = EeAreaEffectReply::default();
        host(fake, effect, 20, &call, &mut r);
        r
    }

    #[test]
    fn the_relation_bits() {
        let mut fake = Fake::default();
        assert_eq!(relation_bits(true, true, false), 3);
        assert_eq!(relation_bits(false, true, true), 6);
        fake.answer("aeh_relation", &[i64::from(relation_bits(false, false, true))]);
        let r = run(&mut fake, 0, EeAreaEffectCall { a: 1, b: 2, ..EeAreaEffectCall::new(EeAreaEffectOp::Relation) });
        assert_eq!(r.value, 4);
        assert_eq!(fake.calls(), "aeh_relation(1, 2)");
    }

    #[test]
    fn both_coordinates_come_from_one_target_snapshot() {
        let mut fake = Fake::default();
        fake.out("aeh_position", -3).out("aeh_position", 27).out("aeh_position", 11);
        let r = run(&mut fake, 0, EeAreaEffectCall::new(EeAreaEffectOp::TargetPosition));
        assert_eq!((r.x, r.y), (-3., 27.));
        assert_eq!(fake.log.len(), 1);
    }

    #[test]
    fn the_owner_scale_is_1_without_an_owner() {
        let mut fake = Fake::default();
        let r = run(&mut fake, 0, EeAreaEffectCall::new(EeAreaEffectOp::OwnerScale));
        assert_eq!((r.ok, r.x), (false, 1.0));
        assert_eq!(fake.calls(), "");
        fake.answer("aeh_owner", &[9]).answer("aeh_owner_scale", &[2]);
        let r = run(&mut fake, 3, EeAreaEffectCall::new(EeAreaEffectOp::OwnerScale));
        assert_eq!((r.ok, r.x), (true, 2.0));
    }

    #[test]
    fn a_carrier_planet_needs_a_dock_or_turret() {
        let mut fake = Fake::default();
        fake.answer("aeh_carrier", &[7]).answer("aeh_unit_type", &[0x302]).answer("aeh_planet", &[3]);
        let r = run(&mut fake, 0, EeAreaEffectCall::new(EeAreaEffectOp::TargetCarrierPlanet));
        assert_eq!((r.ok, r.value), (true, 3));
    }
}
