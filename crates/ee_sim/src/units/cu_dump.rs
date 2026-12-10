//! `EEComplexUnit`'s debug text (the units' lane, round 7; was EEComplexUnit.cpp): `OutOfSynchDump` (the out-of-sync
//! file's lines of a unit) and `Describe` (its one-line debug text). Every C++ statement is one operation of
//! `ee_units_cu_host` (EEComplexUnit.cpp): each `fprintf`, `sprintf` and append with the original's format; the loops
//! and choices are here. Only an out-of-sync report or the debug overlay reaches these.

use crate::units::cu_body::*;
use crate::units::cu_life::*;

// ---- the statements (`op`; `a` the FILE* or the UWideString*)
// the dump's input record (`EeUnitsComplexDumpIn`, the host's `sCuDumpIn`) filled from the unit by [`dump_fill`],
// one statement each
/// `mPlayer->mPlayerID`
pub const EE_UNITS_CU_DUMP_PLAYER_ID: i32 = 4042;
/// `GetTileX()`, `GetTileY()` (`b` 0, 1)
pub const EE_UNITS_CU_DUMP_TILE: i32 = 4043;
/// `mAngularVelocity`'s `GetYaw()`, `GetPitch()`, `GetRoll()` (`b` 0, 1, 2) into `f[0]`
pub const EE_UNITS_CU_DUMP_ANGULAR_VELOCITY: i32 = 4044;
/// `mBuildQueue.size()`, `mCitizenBuildQueue.size()` (`b` 0, 1)
pub const EE_UNITS_CU_DUMP_QUEUE_SIZE: i32 = 4045;
/// `mCollisionTile.mX`, `.GetY()` (`b` 0, 1)
pub const EE_UNITS_CU_DUMP_COLLISION_TILE: i32 = 4046;
/// `mPhysicalModel.GetFrame()`
pub const EE_UNITS_CU_DUMP_FRAME: i32 = 4047;
/// `mProjectileStart`'s `GetX()`, `GetY()`, `GetZ()` (`b` 0, 1, 2) into `f[0]`
pub const EE_UNITS_CU_DUMP_PROJECTILE_START: i32 = 4048;
/// `mPhysicalModel.GetLocation().GetElement(b, c)` into `f[0]`
pub const EE_UNITS_CU_DUMP_LOCATION_ELEMENT: i32 = 4049;
/// `ee_units_complex_dump(b, this, this, this, GetUnitClass(), GetStats(), the input c, EEDumpWrite, (FILE*)a)`
pub const EE_UNITS_CU_DUMP_PART: i32 = 901;
/// the action line
pub const EE_UNITS_CU_DUMP_ACTION: i32 = 902;
/// `mActiveGroup == NULL`
pub const EE_UNITS_CU_NO_ACTIVE_GROUP: i32 = 903;
/// the "no active group" line
pub const EE_UNITS_CU_DUMP_NO_GROUP: i32 = 904;
/// the active group's action line
pub const EE_UNITS_CU_DUMP_GROUP: i32 = 905;
/// the goals' header line
pub const EE_UNITS_CU_DUMP_GOALS: i32 = 906;
/// queue `b`'s header line (its number of goals)
pub const EE_UNITS_CU_DUMP_QUEUE: i32 = 907;
/// goal (`b`, `c`)'s kind line
pub const EE_UNITS_CU_DUMP_GOAL_KIND: i32 = 908;
/// goal (`b`, `c`)'s `DumpOutOfSynch(file)`
pub const EE_UNITS_CU_DUMP_GOAL: i32 = 909;
/// goal (`b`, `c`)'s `GetGoalLocation(the location f)`
pub const EE_UNITS_CU_DUMP_GOAL_LOCATION: i32 = 910;
/// the location f's x line
pub const EE_UNITS_CU_DUMP_LOCATION: i32 = 911;
/// goal (`b`, `c`)'s `GetIsAutoWaypoint() == true`
pub const EE_UNITS_CU_GOAL_AUTO_WAYPOINT: i32 = 912;
/// the "is an auto waypoint" line
pub const EE_UNITS_CU_DUMP_AUTO_WAYPOINT: i32 = 913;
/// the current goal's line
pub const EE_UNITS_CU_DUMP_GOAL_STATE: i32 = 914;
/// the waypoints' size line
pub const EE_UNITS_CU_DUMP_WAYPOINT_SIZE: i32 = 915;
/// waypoint `b`'s line
pub const EE_UNITS_CU_DUMP_WAYPOINT: i32 = 916;
/// the area effects' header line
pub const EE_UNITS_CU_DUMP_AREA_HEADER: i32 = 917;
/// `mAffectingAreaEffects.GetSize()`
pub const EE_UNITS_CU_AFFECTING_SIZE: i32 = 918;
/// the "affected by" header line
pub const EE_UNITS_CU_DUMP_AFFECTING_HEADER: i32 = 919;
/// `mAffectingAreaEffects.mItems[b]->Dump(file)`
pub const EE_UNITS_CU_DUMP_AFFECTING: i32 = 920;
/// the "generated" header line
pub const EE_UNITS_CU_DUMP_GENERATED_HEADER: i32 = 921;
/// `mAreaEffects.mItems[b]->Dump(file)`
pub const EE_UNITS_CU_DUMP_AREA_EFFECT: i32 = 922;
/// `mGoalState != NULL`
pub const EE_UNITS_CU_HAS_GOAL_STATE_NOW: i32 = 923;
// Describe's (`a` the caller's UWideString; units round 22: its texts are describe_text's)
/// `mCollisionState`
pub const EE_UNITS_CU_COLLISION_STATE: i32 = 927;
/// the goal state's `GetDebugLine(*(UWideString*)a)` (it appends)
pub const EE_UNITS_CU_DESCRIBE_GOAL: i32 = 931;
/// the goal state's `GetGoalLocation(the location f)`
pub const EE_UNITS_CU_DUMP_STATE_LOCATION: i32 = 932;
/// the location f's y line
pub const EE_UNITS_CU_DUMP_LOCATION_Y: i32 = 933;
/// the location f's z line
pub const EE_UNITS_CU_DUMP_LOCATION_Z: i32 = 934;
/// the "is not an auto waypoint" line
pub const EE_UNITS_CU_DUMP_NOT_AUTO_WAYPOINT: i32 = 935;

/// `kGoalLocation`
const GOAL_LOCATION: i64 = 1;
fn locations<H: CuHost + ?Sized>(h: &mut H, unit: u64, file: u64, location: &mut [f32; 4]) {
    for op in [EE_UNITS_CU_DUMP_LOCATION, EE_UNITS_CU_DUMP_LOCATION_Y, EE_UNITS_CU_DUMP_LOCATION_Z] {
        h.cu(op, unit, file, 0, 0, location);
    }
}

/// `OutOfSynchDump(file, flags)`: the unit's goals, physics, class stats, waypoints and area effects in the
/// out-of-sync file `file` (a `FILE*`).
/// The dump's input record filled from the unit: its player, tile, physics and queues.
pub fn dump_fill<H: CuHost + ?Sized>(h: &mut H, unit: u64) -> crate::units::unit_bulk::EeUnitsComplexDumpIn {
    let mut f = [0.0f32; 4];
    let mut q = |h: &mut H, op: i32, b: i64, c: i64| h.cu(op, unit, 0, b, c, &mut f);
    let mut d = crate::units::unit_bulk::EeUnitsComplexDumpIn {
        player_id: q(h, EE_UNITS_CU_DUMP_PLAYER_ID, 0, 0) as _,
        tile_x: q(h, EE_UNITS_CU_DUMP_TILE, 0, 0) as _,
        tile_y: q(h, EE_UNITS_CU_DUMP_TILE, 1, 0) as _,
        ..Default::default()
    };
    for i in 0..3 {
        h.cu(EE_UNITS_CU_DUMP_ANGULAR_VELOCITY, unit, 0, i as i64, 0, &mut f);
        d.angular_velocity[i] = f[0];
    }
    d.build_queue = h.cu(EE_UNITS_CU_DUMP_QUEUE_SIZE, unit, 0, 0, 0, &mut f) as usize;
    d.citizen_build_queue = h.cu(EE_UNITS_CU_DUMP_QUEUE_SIZE, unit, 0, 1, 0, &mut f) as usize;
    for i in 0..2 {
        d.collision_tile[i] = h.cu(EE_UNITS_CU_DUMP_COLLISION_TILE, unit, 0, i as i64, 0, &mut f) as _;
    }
    d.frame = h.cu(EE_UNITS_CU_DUMP_FRAME, unit, 0, 0, 0, &mut f) as _;
    for i in 0..3 {
        h.cu(EE_UNITS_CU_DUMP_PROJECTILE_START, unit, 0, i as i64, 0, &mut f);
        d.projectile_start[i] = f[0];
    }
    for r in 0..4 {
        for c in 0..4 {
            h.cu(EE_UNITS_CU_DUMP_LOCATION_ELEMENT, unit, 0, r as i64, c as i64, &mut f);
            d.location[r][c] = f[0];
        }
    }
    d
}

pub fn out_of_synch_dump<H: CuHost + ?Sized>(h: &mut H, unit: u64, file: u64) {
    let q = |h: &mut H, op: i32, b: i64, c: i64| h.cu(op, unit, file, b, c, &mut [0.0; 4]);
    // the dump's input record and goal location (units round 14: the body's, were C++ scratch statics)
    let d = dump_fill(h, unit);
    let input = &d as *const crate::units::unit_bulk::EeUnitsComplexDumpIn as usize as i64;
    let mut location = [0.0f32; 4];
    h.cu(EE_UNITS_CU_DUMP_PART, unit, file, 0, input, &mut [0.0; 4]);
    q(h, EE_UNITS_CU_DUMP_ACTION, 0, 0);
    if q(h, EE_UNITS_CU_NO_ACTIVE_GROUP, 0, 0) != 0 {
        q(h, EE_UNITS_CU_DUMP_NO_GROUP, 0, 0);
    } else {
        q(h, EE_UNITS_CU_DUMP_GROUP, 0, 0);
    }
    q(h, EE_UNITS_CU_DUMP_GOALS, 0, 0);
    let mut i = 0;
    while i < q(h, EE_UNITS_CU_GOAL_QUEUE_COUNT, 0, 0) {
        q(h, EE_UNITS_CU_DUMP_QUEUE, i, 0);
        let count = q(h, EE_UNITS_CU_QUEUE_GOAL_COUNT, i, 0);
        for j in 0..count {
            q(h, EE_UNITS_CU_DUMP_GOAL_KIND, i, j);
            q(h, EE_UNITS_CU_DUMP_GOAL, i, j);
            h.cu(EE_UNITS_CU_DUMP_GOAL_LOCATION, unit, file, i, j, &mut location);
            locations(h, unit, file, &mut location);
            let goal = h.cu(crate::units::cu_world::EE_UNITS_CU_QUEUE_GOAL_AT, unit, 0, i, j, &mut [0.0; 4]) as u64;
            if h.cu(EE_UNITS_CU_GOAL_KIND_OF, unit, goal, 0, 0, &mut [0.0; 4]) == GOAL_LOCATION {
                if q(h, EE_UNITS_CU_GOAL_AUTO_WAYPOINT, i, j) != 0 {
                    q(h, EE_UNITS_CU_DUMP_AUTO_WAYPOINT, i, j);
                } else {
                    q(h, EE_UNITS_CU_DUMP_NOT_AUTO_WAYPOINT, i, j);
                }
            }
            q(h, EE_UNITS_CU_DUMP_GOAL, i, j);
        }
        i += 1;
    }
    if q(h, EE_UNITS_CU_HAS_GOAL_STATE_NOW, 0, 0) != 0 {
        q(h, EE_UNITS_CU_DUMP_GOAL_STATE, 0, 0);
        h.cu(EE_UNITS_CU_DUMP_STATE_LOCATION, unit, file, 0, 0, &mut location);
        locations(h, unit, file, &mut location);
    }
    h.cu(EE_UNITS_CU_DUMP_PART, unit, file, 1, input, &mut [0.0; 4]);
    q(h, EE_UNITS_CU_DUMP_WAYPOINT_SIZE, 0, 0);
    let mut w = 0;
    while w < q(h, crate::units::cu_world::EE_UNITS_CU_WAYPOINT_COUNT, 0, 0) {
        q(h, EE_UNITS_CU_DUMP_WAYPOINT, w, 0);
        w += 1;
    }
    q(h, EE_UNITS_CU_DUMP_AREA_HEADER, 0, 0);
    if q(h, EE_UNITS_CU_AFFECTING_SIZE, 0, 0) != 0 {
        q(h, EE_UNITS_CU_DUMP_AFFECTING_HEADER, 0, 0);
        let mut k = 0;
        while k < q(h, EE_UNITS_CU_AFFECTING_COUNT, 0, 0) {
            q(h, EE_UNITS_CU_DUMP_AFFECTING, k, 0);
            k += 1;
        }
    }
    if q(h, crate::units::cu_world::EE_UNITS_CU_AREA_EFFECTS_SIZE, 0, 0) == 0 {
        return;
    }
    q(h, EE_UNITS_CU_DUMP_GENERATED_HEADER, 0, 0);
    let mut k = 0;
    while k < q(h, EE_UNITS_CU_AREA_EFFECT_COUNT, 0, 0) {
        q(h, EE_UNITS_CU_DUMP_AREA_EFFECT, k, 0);
        k += 1;
    }
}

/// `Describe(text)`'s own text after the base unit's: the action (`"act %s:"`, with a command), the collision state
/// (`"coll %d"`) and tile (`" / tile(%ld,%ld)"`, when colliding), `":"` and the velocity (`"vel %.4f:"`).
pub fn describe_text(action: Option<&str>, collision: u16, tile: (i32, i32), velocity: f32) -> String {
    let mut s = action.map_or(String::new(), |a| format!("act {a}:"));
    s.push_str(&format!("coll {collision}"));
    if collision != 0 {
        s.push_str(&format!(" / tile({},{})", tile.0, tile.1));
    }
    s.push_str(&format!(":vel {:.4}:", f64::from(velocity)));
    s
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::cu_body::game::Game;
    use std::os::raw::c_void;

    /// `EEComplexUnit::OutOfSynchDump(file, flags)` on `unit`.
    pub fn ee_units_cu_out_of_synch_dump(unit: *mut c_void, file: *mut c_void) {
        out_of_synch_dump(&mut Game, unit as usize as u64, file as usize as u64);
    }

    /// `EEComplexUnit::Describe(text)` on `unit`.
    pub fn ee_units_cu_describe(unit: crate::ids::UnitId, text: &mut ee_base::ustring::EeUWideStringObj) {
        use crate::units::eu_describe::game::ee_units_eu_describe;
        ee_units_eu_describe(unit, text, false);
        let Some(unit) = crate::world::game_hooks::with_world(|w| w.units().handle_of(unit)) else {
            return;
        };
        let Some((has_cmd, tile, collision_state, velocity, has_goal)) = crate::units::rec::with_unit(unit, |u| {
            let cx = &u.complex;
            (
                cx.mCommand.is_some(),
                (cx.mCollisionTile.mX, cx.mCollisionTile.mY),
                cx.mCollisionState,
                cx.mVelocity,
                cx.mGoalState.is_some(),
            )
        }) else {
            return;
        };
        let action = has_cmd.then(|| {
            let name = crate::units::script::action_name(
                Game.cu(EE_UNITS_CU_COMMAND_TYPE, unit, 0, 0, 0, &mut [0.0; 4]) as u32,
            );
            String::from_utf8_lossy(name.strip_suffix(b"\0").unwrap_or(name)).into_owned()
        });
        text.append_str(&describe_text(action.as_deref(), collision_state, tile, velocity));
        if has_goal {
            let t = std::ptr::from_mut(text).addr() as u64;
            Game.cu(EE_UNITS_CU_DESCRIBE_GOAL, unit, t, 0, 0, &mut [0.0; 4]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        log: Vec<(i32, i64, i64)>,
        queue_count: Vec<i64>,
    }

    impl CuHost for Mock {
        fn cu(&mut self, op: i32, unit: u64, a: u64, b: i64, c: i64, _f: &mut [f32; 4]) -> i64 {
            assert_eq!((unit, a), (1, 9));
            self.log.push((op, b, c));
            match op {
                EE_UNITS_CU_GOAL_QUEUE_COUNT => {
                    if self.queue_count.is_empty() {
                        0
                    } else {
                        self.queue_count.remove(0)
                    }
                }
                EE_UNITS_CU_QUEUE_GOAL_COUNT => 2,
                EE_UNITS_CU_GOAL_KIND_OF => GOAL_LOCATION,
                EE_UNITS_CU_HAS_COMMAND | EE_UNITS_CU_COLLISION_STATE => 1,
                _ => 0,
            }
        }
    }

    impl Mock {
        fn count(&self, op: i32) -> usize {
            self.log.iter().filter(|e| e.0 == op).count()
        }
    }

    #[test]
    fn the_dump_writes_each_goal_twice_with_its_location() {
        let mut h = Mock { queue_count: vec![1, 1], ..Default::default() };
        // the goal reads go through a = 0: the mock wants a = 9 for all, so check the lines through the counts
        let mut h2 = Wrap(&mut h);
        out_of_synch_dump(&mut h2, 1, 9);
        assert_eq!(h.count(EE_UNITS_CU_DUMP_GOAL), 4);
        assert_eq!(h.count(EE_UNITS_CU_DUMP_LOCATION), 2);
        assert_eq!(h.count(EE_UNITS_CU_DUMP_LOCATION_Z), 2);
        assert_eq!(h.count(EE_UNITS_CU_DUMP_NOT_AUTO_WAYPOINT), 2);
        assert_eq!(h.count(EE_UNITS_CU_DUMP_GROUP), 1);
        assert_eq!(h.count(EE_UNITS_CU_DUMP_GENERATED_HEADER), 0);
        let parts: Vec<i64> = h.log.iter().filter(|e| e.0 == EE_UNITS_CU_DUMP_PART).map(|e| e.1).collect();
        assert_eq!(parts, [0, 1]);
    }

    #[test]
    fn describe_text_is_the_sprintfs() {
        assert_eq!(describe_text(Some("Idle"), 0, (3, 4), 1.5), "act Idle:coll 0:vel 1.5000:");
        assert_eq!(describe_text(None, 2, (3, -4), 0.25), "coll 2 / tile(3,-4):vel 0.2500:");
    }

    #[test]
    fn the_dump_record_is_filled_field_by_field() {
        let mut h = Mock::default();
        let mut h2 = Wrap(&mut h);
        dump_fill(&mut h2, 1);
        assert_eq!(h.count(EE_UNITS_CU_DUMP_ANGULAR_VELOCITY), 3);
        assert_eq!(h.count(EE_UNITS_CU_DUMP_QUEUE_SIZE), 2);
        assert_eq!(h.count(EE_UNITS_CU_DUMP_COLLISION_TILE), 2);
        assert_eq!(h.count(EE_UNITS_CU_DUMP_PROJECTILE_START), 3);
        let cells: Vec<(i64, i64)> =
            h.log.iter().filter(|e| e.0 == EE_UNITS_CU_DUMP_LOCATION_ELEMENT).map(|e| (e.1, e.2)).collect();
        assert_eq!(cells.len(), 16);
        assert_eq!((cells[0], cells[5], cells[15]), ((0, 0), (1, 1), (3, 3)));
    }

    /// the reads that pass another object than the file (the goal's kind) answered as if they named the file
    struct Wrap<'a>(&'a mut Mock);

    impl CuHost for Wrap<'_> {
        fn cu(&mut self, op: i32, unit: u64, _a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
            self.0.cu(op, unit, 9, b, c, f)
        }
    }
}
