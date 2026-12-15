//! Complex unit load sections. Slot indices and build flags belong to one
//! entry at a time. File transfers may synchronously load another unit.

use crate::units::dop_records::UnitEdit;
use crate::units::save_prim::SaveIo;
use crate::world::unit_fields::{EeUnitsIgnoredTarget, EeUnitsProductionEntry, EeUnitsTilePoint};
pub(super) trait Restore: SaveIo {
    fn edit(&mut self, edit: UnitEdit);
    fn turrets(&self) -> Vec<f32>;
    fn defer(&mut self, state: EeUnitsLiveState);
}

fn signed(h: &mut (impl SaveIo + ?Sized), old: i64) -> (i32, i64) {
    let mut v = old as i32;
    (h.read_long(&mut v), i64::from(v))
}
fn unsigned(h: &mut (impl SaveIo + ?Sized), old: i64) -> (i32, i64) {
    let mut v = old as u32;
    (h.read_ulong(&mut v), i64::from(v))
}
fn read_float(h: &mut (impl SaveIo + ?Sized), mut v: f32) -> (i32, f32) {
    (h.read_float(&mut v), v)
}
/// The build queue: a `long` count, then (`long` technology, `unsigned long` flag from 0xf8 on, else 0); each
/// entry pushed when its reads succeed. The result.
pub(super) fn build_queue<H: Restore + ?Sized>(h: &mut H, minor: u32) -> i32 {
    h.edit(UnitEdit::BuildQueue(Vec::new()));
    let mut count = 0;
    let mut r = h.read_long(&mut count);
    let (mut tech, mut flag) = (0, 0);
    for _ in 0..count {
        if r != 0 {
            break;
        }
        r = h.read_long(&mut tech);
        if r == 0 && minor >= 0xf8 {
            r = h.read_ulong(&mut flag);
        }
        if r == 0 {
            h.edit(UnitEdit::PushBuild(EeUnitsProductionEntry { mTechnology: tech, mFlag: flag as i32 }));
        }
    }
    r
}

/// The citizen queue or the cargo (`clear`, `push`): a `long` count, then the `unsigned long` ids read into the
/// original's `theValue` (`value`, carried in and out). The result.
pub(super) fn ids<H: Restore + ?Sized>(h: &mut H, clear: UnitEdit, push: fn(u32) -> UnitEdit, value: &mut i64) -> i32 {
    h.edit(clear);
    let (mut r, count) = signed(h, 0);
    let mut j = 0i64;
    while j < count && r == 0 {
        (r, *value) = unsigned(h, *value);
        if r == 0 {
            h.edit(push(*value as u32));
        }
        j += 1;
    }
    r
}

/// The held units: a `long` count (the vector resized to it), then the ids into `theValue`; a failed read with
/// elements left leaves for `LoadLateVersions` (the bool). The result.
pub(super) fn held_units<H: Restore + ?Sized>(h: &mut H, value: &mut i64) -> (i32, bool) {
    let (mut r, count) = signed(h, 0);
    h.edit(UnitEdit::ResizeHeld(count as i32 as usize));
    for n in 0..count.max(0) {
        if r != 0 {
            return (r, true);
        }
        (r, *value) = unsigned(h, *value);
        h.edit(UnitEdit::Held(n as usize, *value as u32));
    }
    (r, false)
}

/// The unit variables: a `long` count, then `long`s read into the original's `theState` (`state`). The result.
pub(super) fn unit_variables<H: Restore + ?Sized>(h: &mut H, state: &mut i64) -> i32 {
    let (mut r, count) = signed(h, 0);
    let mut k = 0i64;
    while k < count && r == 0 {
        (r, *state) = signed(h, *state);
        if r == 0 {
            h.edit(UnitEdit::Variable(k as usize, *state as i32));
        }
        k += 1;
    }
    r
}

/// The live state read at the load, put back at the first tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EeUnitsLiveState {
    pub(super) contacts: Option<Vec<u32>>,
    animation_fraction: f32,
    next_frame: i64,
    collision_radius: f32,
    push_velocity_x: f32,
    push_velocity_y: f32,
    f24c: f32,
    ai_state: i64,
    next_trigger_time: i64,
    /// (tile x, tile y, from x, from y, unit id, time)
    ignored_targets: Vec<[i64; 6]>,
    bounded_path_tiles: Vec<(i64, i64)>,
    running: bool,
    frame: i64,
    flight_time: i64,
    rotting_away_time: i64,
    current_research: i64,
    last_hit_points: i64,
    garrison_count: i64,
    power: i64,
    /// the turret angles as they were before the reads (the load's LoadMedia zeroes them after Load)
    turret_angles: Vec<f32>,
}

/// The port's live state (0.254; 0.256's running state when `running`): the floats and counters, the ignored
/// targets, the bounded path tiles, then the running counters and the contacts' ids; on success the contacts go to
/// `sLoadedContacts` and the state to `EEAfterLoad`. The result.
pub(super) fn live_state<H: Restore + ?Sized>(h: &mut H, running: bool) -> i32 {
    let mut s = EeUnitsLiveState { turret_angles: h.turrets(), ..Default::default() };
    let mut live_count = 0i64;
    let mut r;
    macro_rules! long {
        ($op:ident, $f:expr) => {{
            let (res, v) = $op(h, $f);
            $f = v;
            res
        }};
    }
    macro_rules! float {
        ($f:expr) => {{
            let (res, v) = read_float(h, $f);
            $f = v;
            res
        }};
    }
    r = float!(s.animation_fraction);
    if r == 0 {
        r = long!(signed, s.next_frame);
    }
    if r == 0 {
        r = float!(s.collision_radius);
    }
    if r == 0 {
        r = float!(s.push_velocity_x);
    }
    if r == 0 {
        r = float!(s.push_velocity_y);
    }
    if r == 0 {
        r = float!(s.f24c);
    }
    if r == 0 {
        r = long!(signed, s.ai_state);
    }
    if r == 0 {
        r = long!(unsigned, s.next_trigger_time);
    }
    if r == 0 {
        r = long!(unsigned, live_count);
    }
    let mut k = 0i64;
    while k < live_count && r == 0 {
        let mut a = [0i64; 6];
        for (n, v) in a.iter_mut().enumerate() {
            r = if n < 4 { long!(signed, *v) } else { long!(unsigned, *v) };
            if r != 0 {
                break;
            }
        }
        if r == 0 {
            s.ignored_targets.push(a);
        }
        k += 1;
    }
    live_count = 0;
    if r == 0 {
        r = long!(unsigned, live_count);
    }
    let mut k = 0i64;
    while k < live_count && r == 0 {
        let (mut x, mut y) = (0i64, 0i64);
        r = long!(signed, x);
        if r == 0 {
            r = long!(signed, y);
        }
        if r == 0 {
            s.bounded_path_tiles.push((x, y));
        }
        k += 1;
    }
    if r == 0 && running {
        s.running = true;
        r = long!(unsigned, s.frame);
        for f in [
            &mut s.flight_time,
            &mut s.rotting_away_time,
            &mut s.current_research,
            &mut s.last_hit_points,
            &mut s.garrison_count,
            &mut s.power,
        ] {
            if r == 0 {
                let (res, v) = signed(h, *f);
                *f = v;
                r = res;
            }
        }
        if r == 0 {
            r = long!(unsigned, live_count);
        }
        let mut contacts = Vec::new();
        let mut k = 0i64;
        while k < live_count && r == 0 {
            let mut id = 0i64;
            r = long!(unsigned, id);
            if r == 0 {
                contacts.push(id as u32);
            }
            k += 1;
        }
        if r == 0 {
            s.contacts = Some(contacts);
        }
    }
    if r == 0 {
        h.defer(s);
    }
    r
}

/// The unit saved by the loader may have been removed or its ID reused.
fn live_apply(
    world: &mut crate::World,
    unit: u64,
    current: u64,
    s: EeUnitsLiveState,
    model_parts: impl FnOnce() -> usize + Send + 'static,
) -> Option<crate::world::game_hooks::AfterWorld> {
    if unit != current {
        return None;
    }
    let id = world.units().id_of_handle(unit)?;
    let u = world.units_mut().get_mut(id)?;
    let x = &mut u.complex;
    x.mAnimationFraction = s.animation_fraction;
    x.mNextFrame = s.next_frame as i32;
    x.mCollisionRadius = s.collision_radius;
    x.mPushVelocityX = s.push_velocity_x;
    x.mPushVelocityY = s.push_velocity_y;
    x.mF24C = s.f24c;
    x.mAIState = s.ai_state as i32;
    x.mNextTriggerTime = s.next_trigger_time as u32;
    x.mIgnoredTargets.clear();
    x.mIgnoredTargets.extend(s.ignored_targets.iter().map(|entry| EeUnitsIgnoredTarget {
        mTileX: entry[0] as i32,
        mTileY: entry[1] as i32,
        mFromX: entry[2] as i32,
        mFromY: entry[3] as i32,
        mUnitID: entry[4] as u32,
        mTime: entry[5] as u32,
    }));
    x.mBoundedPathTiles.clear();
    x.mBoundedPathTiles
        .extend(s.bounded_path_tiles.iter().map(|&(x, y)| EeUnitsTilePoint { mX: x as i32, mY: y as i32 }));
    if s.running {
        u.physical_model.frame = s.frame as u32;
        x.mFlightTime = s.flight_time as i32;
        x.mRottingAwayTime = s.rotting_away_time as i32;
        x.mCurrentResearch = s.current_research as i32;
        x.mLastHitPoints = s.last_hit_points as i32;
        x.mGarrisonCount = s.garrison_count as i32;
        x.mPower = s.power as i32;
    }
    // Looking up a foundation's player-specific graphic can re-enter simulation.
    // Resolve the original generation again afterwards, even if the address was reused.
    let angles = s.turret_angles;
    Some(Box::new(move || {
        let parts = model_parts().min(angles.len());
        if parts == 0 {
            return None;
        }
        Some(Box::new(move |world| {
            if let Some(u) = world.units_mut().get_mut(id) {
                let dst = &mut u.complex.mTurretAngles;
                let n = dst.len().min(parts);
                dst[..n].copy_from_slice(&angles[..n]);
            }
        }))
    }))
}

#[cfg(not(test))]
pub(super) fn restore_state(unit: u64, saved_id: u32, state: EeUnitsLiveState) -> crate::world::game_hooks::WorldFixup {
    crate::world::game_hooks::WorldFixup::Then(Box::new(move |world| {
        let current = crate::units::uu_cases::world_unit_in(world, saved_id);
        live_apply(world, unit, current, state, move || crate::units::dop_repair::game::model_parts(unit) as usize)
    }))
}

#[cfg(test)]
#[path = "dop_load_tests.rs"]
mod tests;
