//! The unit utilities' formula fills over their C++ statements (the units' lane, round 8; were
//! EEFOFindNewTargetNearOldTarget.cpp): `EEGetBallisticPitch` (CBBP), `EECanHeal` (CBCH), `EEApproachAttachPoint`
//! (CBAP: the weapon tag point's model chain). The records' reads are one
//! `EE_UNITS_LF_*` statement each of `ee_units_lf_host` (uu_line.rs's host), asked in the original's order; the
//! formulas are ee_combat's (`ballistic`, `can_heal`, `launch`).

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::app::capture_record::Record;
use crate::combat::decide::{can_heal, EeCombatCanHealIn};
use crate::combat::launch::{launch, EeCombatLaunchIn, EeCombatLaunchOut, EE_COMBAT_LAUNCH_KIND_ATTACH};
use crate::combat::{ballistic, EeCombatBallisticIn, EeCombatBallisticOut};
use crate::units::uu_line::*;

/// the shot's launch speed: `f[0] =` stats `a`'s `mLaunchSpeed`
pub const EE_UNITS_LF_LAUNCH_SPEED: i32 = 29;
/// `f[0] =` stats `a`'s `mUnitClass->mProjectileClass->GetAcceleration()`
pub const EE_UNITS_LF_PROJECTILE_ACCELERATION: i32 = 30;
/// complex unit `a`'s `mUnitClass->mShootsHigh`
pub const EE_UNITS_LF_SHOOTS_HIGH: i32 = 31;
/// stats `a`'s `mCanFireOverWalls`
pub const EE_UNITS_LF_STATS_OVER_WALLS: i32 = 32;
/// complex unit `a`'s `mIsFiringHigh`
pub const EE_UNITS_LF_FIRING_HIGH: i32 = 33;
/// complex unit `a`'s `mAnimation`
pub const EE_UNITS_LF_ANIMATION: i32 = 34;
/// unit `a`'s `mStats->mWonderUnitSet`
pub const EE_UNITS_LF_WONDER_SET: i32 = 35;
/// complex unit `a`'s `IsRepairable()`
pub const EE_UNITS_LF_REPAIRABLE: i32 = 36;
/// `f[0] =` unit `a`'s `mUnitClass->GetHealThreshold()`
pub const EE_UNITS_LF_HEAL_THRESHOLD: i32 = 37;
/// unit `a`'s `mPlayer`
pub const EE_UNITS_LF_PLAYER: i32 = 38;
/// unit `a`'s `mPlayer->mEnemies[unit b's mPlayer->GetPlayerID()] == 0` (the game's host answers it from the records)
pub const EE_UNITS_LF_ALLIED: i32 = 39;
/// `gUnitSetManager.GetSize()`
pub const EE_UNITS_LF_SET_COUNT: i32 = 40;
/// `gUnitSetManager.Contains(complex unit a's mUnitClass->mUnitType, c)`
pub const EE_UNITS_LF_SET_CONTAINS: i32 = 41;
/// unit `a`'s `GetModel()->mSound1Frames[0]`
pub const EE_UNITS_LF_SOUND_FRAME0: i32 = 42;
/// tag point list `a`'s `GetNumTagPoints()`
pub const EE_UNITS_LF_TAG_POINT_COUNT: i32 = 43;
/// the 16 floats at `c` = complex unit `a`'s `mPhysicalModel.GetLocation().mMatrix` (EE_UNITS_LF_LOCATION's
/// pointer in `c` too)
const LOCATION: i32 = EE_UNITS_LF_LOCATION;

pub(crate) const TAG_CBBP: u32 = u32::from_le_bytes(*b"CBBP");
pub(crate) const TAG_CBCH: u32 = u32::from_le_bytes(*b"CBCH");
pub(crate) const TAG_CBAP: u32 = u32::from_le_bytes(*b"CBAP");

fn op<H: LfHost + ?Sized>(h: &mut H, code: i32, a: u64) -> i64 {
    h.lf(code, a, 0, 0, 0, &mut [0.0; 4])
}

fn opf<H: LfHost + ?Sized>(h: &mut H, code: i32, a: u64) -> f32 {
    let mut f = [0.0; 4];
    h.lf(code, a, 0, 0, 0, &mut f);
    f[0]
}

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
    let i = EeCombatBallisticIn {
        from_x: from[0],
        from_y: from[1],
        from_z: from[2],
        to_x: to[0],
        to_y: to[1],
        to_z: to[2],
        speed: opf(h, EE_UNITS_LF_LAUNCH_SPEED, stats),
        acceleration: opf(h, EE_UNITS_LF_PROJECTILE_ACCELERATION, stats),
        high: i32::from(
            op(h, EE_UNITS_LF_SHOOTS_HIGH, unit) != 0
                || (op(h, EE_UNITS_LF_STATS_OVER_WALLS, stats) != 0
                    && op(h, EE_UNITS_LF_FIRING_HIGH, unit) != 0
                    && op(h, EE_UNITS_LF_ANIMATION, unit) as u32 == 8),
        ),
    };
    let out: EeCombatBallisticOut = ballistic(&i);
    if h.capture() {
        let mut r = Record::new(TAG_CBBP);
        write_ballistic_in(&mut r, &i);
        write_ballistic_out(&mut r, &out);
        h.commit(&r);
    }
    (out.reached != 0, out.angle)
}

/// `EECanHeal(unit, target)`: wounded enough, not an enemy, in the healer's set (looked up only for a set in the
/// manager's range); CBCH records it.
pub fn can_heal_target<H: LfHost + ?Sized>(h: &mut H, unit: u64, target: u64) -> bool {
    let set = op(h, EE_UNITS_LF_WONDER_SET, unit) as u32;
    let i = EeCombatCanHealIn {
        has_set: i32::from(set > 0),
        repairable: i32::from(op(h, EE_UNITS_LF_REPAIRABLE, target) != 0),
        hit_points: op(h, EE_UNITS_LF_HIT_POINTS, target) as i32 as i32,
        maximum: op(h, EE_UNITS_LF_MAX_HIT_POINTS, target) as i32 as i32,
        threshold: opf(h, EE_UNITS_LF_HEAL_THRESHOLD, unit),
        same_unit: i32::from(target == unit),
        same_player: i32::from(op(h, EE_UNITS_LF_PLAYER, unit) == op(h, EE_UNITS_LF_PLAYER, target)),
        allied: i32::from(h.lf(EE_UNITS_LF_ALLIED, target, unit, 0, 0, &mut [0.0; 4]) != 0),
        in_set: i32::from(
            set != 0
                && (set as u64) < op(h, EE_UNITS_LF_SET_COUNT, 0) as u64
                && h.lf(EE_UNITS_LF_SET_CONTAINS, target, 0, set as i64, 0, &mut [0.0; 4]) != 0,
        ),
    };
    let result = can_heal(&i);
    if h.capture() {
        let mut r = Record::new(TAG_CBCH);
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
    let model = op(h, EE_UNITS_LF_MODEL, unit) as u64;
    let list = h.lf(EE_UNITS_LF_TAG_LIST, model, unit, 0, 0, &mut [0.0; 4]) as u64;
    let mut i = EeCombatLaunchIn { kind: EE_COMBAT_LAUNCH_KIND_ATTACH, ..Default::default() };
    let mut chain: Vec<[f32; 16]> = Vec::new();
    i.point_count = if list != 0 { op(h, EE_UNITS_LF_TAG_POINT_COUNT, list) as u32 as i32 } else { 0 };
    i.weapon_index = op(h, EE_UNITS_LF_WEAPON_INDEX, unit) as u32 as i32;
    h.lf(LOCATION, unit, 0, i.location.as_mut_ptr() as i64, 0, &mut [0.0; 4]);
    i.scale = opf(h, EE_UNITS_LF_STATS_SCALE, unit);
    if i.point_count != 0 {
        let index = op(h, EE_UNITS_LF_WEAPON_INDEX, unit);
        let point = h.lf(EE_UNITS_LF_LIST_TAG_POINT, list, 0, index, 0, &mut [0.0; 4]) as u64;
        let frame = op(h, EE_UNITS_LF_SOUND_FRAME0, unit) as u32;
        h.lf(EE_UNITS_LF_POINT_LOCAL, point, 0, frame as i64, i.point.as_mut_ptr() as i64, &mut [0.0; 4]);
        let mut link = op(h, EE_UNITS_LF_POINT_MODEL, point) as u64;
        while link != 0 {
            let mut step = [0.0f32; 16];
            h.lf(EE_UNITS_LF_INTERNAL_TRANSFORM, link, 0, frame as i64, step.as_mut_ptr() as i64, &mut [0.0; 4]);
            chain.push(step);
            i.chain += 1;
            link = op(h, EE_UNITS_LF_PARENT, link) as u64;
        }
    }
    let out: EeCombatLaunchOut = launch(&i, &chain);
    if h.capture() {
        let mut r = Record::new(TAG_CBAP);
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
