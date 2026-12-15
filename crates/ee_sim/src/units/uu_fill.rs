//! Capture the combat formula inputs from the same world snapshot for each calculation.
use crate::app::capture_record::Record;
use crate::combat::decide::{can_heal, EeCombatCanHealIn};
use crate::combat::launch::{launch, EeCombatLaunchIn, EeCombatLaunchOut, EE_COMBAT_LAUNCH_KIND_ATTACH};
use crate::combat::{ballistic, EeCombatBallisticIn, EeCombatBallisticOut};
use crate::units::rec::{player_handle_in, unit_in};
use crate::units::uu_line::*;

pub(crate) const TAG_CBBP: u32 = u32::from_le_bytes(*b"CBBP");
pub(crate) const TAG_CBCH: u32 = u32::from_le_bytes(*b"CBCH");
pub(crate) const TAG_CBAP: u32 = u32::from_le_bytes(*b"CBAP");

fn write_ballistic_in(r: &mut Record, v: &EeCombatBallisticIn) {
    for f in [v.from_x, v.from_y, v.from_z, v.to_x, v.to_y, v.to_z, v.speed, v.acceleration] {
        r.f32(f);
    }
    r.i32(v.high);
}

fn write_ballistic_out(r: &mut Record, v: &EeCombatBallisticOut) {
    r.i32(v.reached);
    r.f32(v.angle);
}

fn write_can_heal_in(r: &mut Record, v: &EeCombatCanHealIn) {
    for n in [v.has_set, v.repairable, v.hit_points, v.maximum] {
        r.i32(n);
    }
    r.f32(v.threshold);
    for n in [v.same_unit, v.same_player, v.allied, v.in_set] {
        r.i32(n);
    }
}

fn write_launch_in(r: &mut Record, v: &EeCombatLaunchIn) {
    for n in
        [v.kind, v.special, v.has_special, v.capital, v.legionnaire, v.point_count, v.weapon_index, v.building, v.turn]
    {
        r.i32(n);
    }
    for f in v.location {
        r.f32(f);
    }
    r.f32(v.scale);
    r.f32(v.yaw);
    for f in v.point {
        r.f32(f);
    }
    for f in v.target {
        r.f32(f);
    }
    r.i32(v.chain);
}

fn write_launch_out(r: &mut Record, v: &EeCombatLaunchOut) {
    for n in [v.index, v.flaming, v.result] {
        r.i32(n);
    }
    for f in v.launch {
        r.f32(f);
    }
    for f in v.point {
        r.f32(f);
    }
    for n in v.tile {
        r.i32(n);
    }
}

/// `EEGetBallisticPitch(unit, stats, from, to, &angle)`: the launch angle at the stats' speed under the projectile
/// class's gravity (the high arc for a class that shoots high, or one firing high over walls in animation 8);
/// whether it reaches. CBBP records it.
pub fn ballistic_pitch<H: LfHost + ?Sized>(
    h: &mut H,
    unit: u64,
    stats: u64,
    from: [f32; 3],
    to: [f32; 3],
) -> (bool, f32) {
    let (i, recording) = h.records(|w| {
        let u = unit_in(w, unit);
        let class = u.and_then(|u| w.class(u.unit.mUnitClass?));
        let upgrade = w.upgrade(stats);
        let projectile = upgrade.and_then(|s| w.class(s.class_id()?)).and_then(|c| w.class(c.links.mProjectileClass?));
        let high = class.is_some_and(|c| c.fields.mShootsHigh)
            || (upgrade.is_some_and(|s| s.fields.mCanFireOverWalls)
                && u.is_some_and(|u| u.complex.mIsFiringHigh && u.complex.mAnimation == 8));
        let input = EeCombatBallisticIn {
            from_x: from[0],
            from_y: from[1],
            from_z: from[2],
            to_x: to[0],
            to_y: to[1],
            to_z: to[2],
            speed: upgrade.map_or(0., |s| s.fields.mLaunchSpeed),
            acceleration: projectile.map_or(0., |c| c.fields.mAcceleration),
            high: i32::from(high),
        };
        (input, h.active_capture(w))
    });
    let out: EeCombatBallisticOut = ballistic(&i);
    if let Some(mut r) = recording.record(TAG_CBBP) {
        write_ballistic_in(&mut r, &i);
        write_ballistic_out(&mut r, &out);
        h.commit(&r);
    }
    (out.reached != 0, out.angle)
}

/// `EECanHeal(unit, target)`: wounded enough, not an enemy, in the healer's set (looked up only for a set in the
/// manager's range); CBCH records it.
pub fn can_heal_target<H: LfHost + ?Sized>(h: &mut H, unit: u64, target: u64) -> bool {
    let (i, recording) = h.records(|w| {
        let healer = unit_in(w, unit);
        let other = unit_in(w, target);
        let set = stats(w, healer).map_or(0, |s| s.fields.mWonderUnitSet as usize);
        let hit_points = other.map_or(0, |u| u.unit.mHitPoints);
        let maximum = stats(w, other).map_or(0, |s| s.fields.mMaxHitPoints);
        let in_set = set != 0 && set < crate::app::unit_sets::count_in(w) && {
            let ty = other.and_then(|u| w.class(u.unit.mUnitClass?)).map_or(0, |c| c.fields.mUnitType);
            crate::app::unit_sets::contains_in(w, set, ty)
        };
        let input = EeCombatCanHealIn {
            has_set: i32::from(set != 0),
            repairable: i32::from(hit_points > 0 && hit_points < maximum && other.is_some_and(|u| u.complex.mIsBuilt)),
            hit_points,
            maximum,
            threshold: healer.and_then(|u| w.class(u.unit.mUnitClass?)).map_or(0., |c| c.fields.mHealThreshold),
            same_unit: i32::from(target == unit),
            same_player: i32::from(
                player_handle_in(w, healer.and_then(|u| u.rts.mPlayer))
                    == player_handle_in(w, other.and_then(|u| u.rts.mPlayer)),
            ),
            allied: i32::from(super::cu_records::Query::Stance(unit).get(w, target) == 0),
            in_set: i32::from(in_set),
        };
        (input, h.active_capture(w))
    });
    let result = can_heal(&i);
    if let Some(mut r) = recording.record(TAG_CBCH) {
        write_can_heal_in(&mut r, &i);
        r.i32(result);
        h.commit(&r);
    }
    result != 0
}

/// `EEApproachAttachPoint(unit, &point)`: the world position of the unit's current tag point (its model part's
/// chain, the unit's frame), scaled by its size; false (and the point half a tile up) when the part has none.
/// CBAP records it.
pub fn approach_attach_point<H: LfHost + ?Sized>(h: &mut H, unit: u64) -> (bool, [f32; 3]) {
    let model = h.model(unit);
    let (slot, mut i, recording) = h.records(|w| {
        let u = unit_in(w, unit);
        (
            u.map_or(0, |u| u.complex.mAnimation as usize),
            EeCombatLaunchIn {
                kind: EE_COMBAT_LAUNCH_KIND_ATTACH,
                weapon_index: u.map_or(0, |u| u.complex.mWeaponTagPoint as i32),
                scale: stats(w, u).map_or(0., |s| s.fields.mScale),
                location: location(u),
                ..Default::default()
            },
            h.active_capture(w),
        )
    });
    let part = h.part(&model, slot);
    if part.tag_count.is_some() {
        i.point_count = part.points.len() as i32;
    }
    let mut chain = Vec::new();
    if i.point_count != 0 {
        let frame = h.sound_frame(unit);
        if let Some(&tag) = part.points.get(i.weapon_index as usize) {
            let data = h.tag_chain(&model, tag, frame);
            i.point = data.point;
            chain = data.transforms;
            i.chain = chain.len() as i32;
        }
    }
    let out: EeCombatLaunchOut = launch(&i, &chain);
    if let Some(mut r) = recording.record(TAG_CBAP) {
        write_launch_in(&mut r, &i);
        for step in &chain {
            step.iter().for_each(|&v| r.f32(v));
        }
        write_launch_out(&mut r, &out);
        h.commit(&r);
    }
    (out.result != 0, out.point)
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::uu_line::game_host;

    /// `EEGetBallisticPitch` (`from`, `to` three floats; `angle` written)
    pub fn ee_units_lf_ballistic_pitch(unit: u64, stats: u64, from: [f32; 3], to: [f32; 3], angle: &mut f32) -> u8 {
        let (reached, a) = ballistic_pitch(&mut game_host(), unit, stats, from, to);
        *angle = a;
        u8::from(reached)
    }

    /// `EECanHeal`
    pub fn ee_units_lf_can_heal(unit: u64, target: u64) -> u8 {
        u8::from(can_heal_target(&mut game_host(), unit, target))
    }

    /// `EEApproachAttachPoint` (`point` three floats written)
    pub fn ee_units_lf_attach_point(unit: u64, point: &mut [f32; 3]) -> u8 {
        let (found, p) = approach_attach_point(&mut game_host(), unit);
        *point = p;
        u8::from(found)
    }
}

#[cfg(test)]
#[path = "uu_fill_tests.rs"]
mod tests;
