//! The combat queries' C++ entry points (EECombatGoals.cpp's `EECombatWorld`, `EECombatComputeDamage`,
//! `EECombatAttackPosition`, `EECombatFindDropLocation`, `EECombatHitDistanceSquared`, `EECombatIsSeenBy`,
//! `EECombatFindImpactUnit`, `EECombatIsInReach`, `EECombatIsStillReachable`, `EECombatIsGateClosed`,
//! `EECombatHealInRange`, `EECombatIsEnemyWithinRange`): each built the call's query context and host and called
//! ee_combat's function over it. The context and host are now Rust's (cg_context.rs, units round 21: one per call,
//! the unit, goal and class of the call, the host handed to a Rust body); the tile, point and amount marshalling and
//! the host-read captures (CBQR) of IsStillReachable and IsGateClosed are here.
//! Nested hosts inherit a copy of their caller's capture scope.

// `c_long` and `c_ulong` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::combat::damage::EeCombatDamageCall;

/// A query call's context: the call's unit, goal and class, Attacked's goal and its helper's clone,
/// ApplyHit's unit effect, Attacked's reach tile, FireShot's drop point, Attacked's units near, and
/// EEIsSeenBy's footprint tiles.
#[derive(Clone, Debug, Default)]
pub struct QueryContext {
    #[cfg(test)]
    pub(crate) fixture: Option<Box<crate::combat::world::tests::World>>,
    pub unit: u64,
    pub goal: u64,
}

/// Each record family suppresses only its own descendants. A shot update
/// can start an action and both may issue a query, each producing one record.
/// The caller keeps its own scope, including across early returns.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CaptureScope {
    pub(crate) query: bool,
    pub(crate) action: bool,
    pub(crate) update: bool,
}

impl CaptureScope {
    pub(crate) fn in_query(self) -> Self {
        Self { query: true, ..self }
    }

    /// Return the scope for callbacks and whether this step owns a CBSO record.
    pub(crate) fn shot(mut self, update: bool) -> (Self, bool) {
        let active = if update { &mut self.update } else { &mut self.action };
        let outer = !*active;
        *active = true;
        (self, outer)
    }
}

// ---- the TEST ONLY capture records' function codes (ee/EECombatGoals.h's enums before; the C++ uses these)

/// CBQR: one call of a read behind the hosts, its outcome: the function, the unit's and target's ids (0 without
/// one), the result and what the call left behind. A read made inside another captured read records nothing.
/// FindImpactUnit: extra 0 the unit hit's id, 1 the owner's mIsFiringHigh
pub const EE_COMBAT_HR_IMPACT_UNIT: u32 = 1;
/// IsStillReachable: extra 0 mPathAttempts, 1 the ignored targets' count
pub const EE_COMBAT_HR_STILL_REACHABLE: u32 = 2;
/// IsGateClosed
pub const EE_COMBAT_HR_GATE_CLOSED: u32 = 3;
/// EEIsEnemyWithinRange: extra 0 mTargetSearchTimer
pub const EE_COMBAT_HR_ENEMY_IN_RANGE: u32 = 4;
/// IsInReach: extra 0 mWeaponTagPoint before, 1 after
pub const EE_COMBAT_HR_IN_REACH: u32 = 5;
/// FacesPoint: extra 0, 1 the point's x, y bits, 2 inUseTolerance
pub const EE_COMBAT_HR_FACES_POINT: u32 = 6;
/// FacesTarget: extra 2 inUseTolerance
pub const EE_COMBAT_HR_FACES_TARGET: u32 = 7;

/// CBSO: the outcome of a shot's ActionChanged or Update or of the heal goal's Work (only the outermost call of
/// each kind)
pub const EE_COMBAT_SO_PROJECTILE_ACTION: u32 = 1;
pub const EE_COMBAT_SO_MISSILE_ACTION: u32 = 2;
pub const EE_COMBAT_SO_PROJECTILE_UPDATE: u32 = 3;
pub const EE_COMBAT_SO_MISSILE_UPDATE: u32 = 4;
pub const EE_COMBAT_SO_TORPEDO_UPDATE: u32 = 5;
pub const EE_COMBAT_SO_HEAL_WORK: u32 = 6;

/// CBXR: one call of the eighth round's reads (every call records). IsTargetIgnored: extra 0 inCheckLocation, 1
/// the list's size after, 2 its hash
pub const EE_COMBAT_XR_IS_IGNORED: u32 = 1;
/// IgnoreTarget: extra 1 the list's size after, 2 its hash
pub const EE_COMBAT_XR_IGNORE: u32 = 2;
/// CanReachUnit
pub const EE_COMBAT_XR_CAN_REACH_UNIT: u32 = 3;
/// EEIsAttackReachable: extra 0, 1 the tile's x, y after
pub const EE_COMBAT_XR_ATTACK_REACHABLE: u32 = 4;
/// IsOnTileBorderingTarget
pub const EE_COMBAT_XR_BORDERING: u32 = 5;

/// CBXA: the outcome of FireShot, Attacked, ApplyHit and ApplyAreaDamage at each call's end
pub const EE_COMBAT_XA_FIRE_SHOT: u32 = 1;
/// inBefore: the last attacker's id before
pub const EE_COMBAT_XA_ATTACKED: u32 = 2;
pub const EE_COMBAT_XA_APPLY_HIT: u32 = 3;
/// inBefore: the victims' FNV-1a 32 (id, hit points, resource amount)
pub const EE_COMBAT_XA_AREA_DAMAGE: u32 = 4;

#[cfg(not(test))]
use crate::combat::capture_units::game::ee_combat_capture_read;

/// `EECombatCaptureHostRead` (`which` 0, three extras) and `EECombatCaptureXRead` (1, two) with the extras as
/// arguments.
#[allow(clippy::too_many_arguments)]
pub fn ee_combat_capture_read_of(
    which: u32,
    func: u32,
    unit: u64,
    target: u64,
    result: i32,
    e0: u32,
    e1: u32,
    e2: u32,
) {
    #[cfg(not(test))]
    {
        ee_combat_capture_read(which, func, unit, target, result, &[e0, e1, e2]);
    }
    #[cfg(test)]
    let _ = (which, func, unit, target, result, e0, e1, e2);
}

/// Combat decisions and the reads recorded alongside them.
pub trait Queries {
    fn attack_reachable(&mut self, unit: u64, target: u64) -> (bool, Option<(i32, i32)>);
    fn compute_damage(&mut self, unit: u64, target: u64, class: u64, call: &mut EeCombatDamageCall) -> bool;
    fn attack_position(&mut self, firing: bool, attacker: u64, target: u64, point: &mut [f32; 3]);
    fn find_drop_location(&mut self, unit: u64, target: u64, point: &mut [f32; 3]) -> u64;
    fn hit_distance_squared(&mut self, unit: u64, target: u64, x: f32, y: f32) -> f32;
    fn is_seen_by(&mut self, unit: u64, player: Option<u64>, explored: bool) -> bool;
    fn impact_unit(&mut self, unit: u64) -> u64;
    fn in_reach(&mut self, unit: u64, target: u64) -> bool;
    /// `ee_combat_still_reachable` over a host of `unit` and `goal`; then the unit's `mIgnoredTargets.size()`
    fn still_reachable(&mut self, unit: u64, goal: u64) -> (bool, u32);
    fn gate_closed(&mut self, unit: u64, goal: u64) -> bool;
    fn heal_in_range(&mut self, healer: u64, target: u64) -> bool;
    fn enemy_in_range(&mut self, unit: u64) -> bool;
    /// the attack goal's `GetAttackTarget()`
    fn attack_target(&mut self, goal: u64) -> u64;
    /// the goal's `mPathAttempts`
    fn path_attempts(&mut self, goal: u64) -> u32;
    /// the unit's `mTargetSearchTimer`
    fn search_timer(&mut self, unit: u64) -> u32;
    /// `EECombatCaptureHostRead(func, unit, target, result, extra0, extra1)` (`which` 0) or `EECombatCaptureXRead`
    /// (1)
    fn capture_read(&mut self, which: u32, func: u32, unit: u64, target: u64, result: bool, extra: [u32; 2]);
    /// a unit's `mHitPoints`
    fn hit_points(&mut self, unit: u64) -> i32;
    /// `candidate->DistanceSquaredTo(target)` (two complex units)
    fn distance_squared_to(&mut self, candidate: u64, target: u64) -> f32;
    /// `EECombatCapture(tag, in, out)`: the record of the bytes when the capture runs
    fn capture(&mut self, tag: u32, bytes: &[u8]);
    /// the unit's class's facts the reach tests read
    fn class_facts(&mut self, unit: u64) -> ClassFacts;
    /// the unit's `mIgnoredTargets` (each entry's tile, from tile, unit id, time)
    fn ignored_targets(&mut self, unit: u64, target: u64) -> Option<([u32; 2], Vec<crate::combat::world::Ignored>)>;
    /// `ee_combat_capture_fold(which, bytes)`
    fn fold(&mut self, which: crate::combat::capture_fold::Batch, bytes: &[u8]);
    /// the unit's `mGoalState` and its `mKind` (0, 0 for none)
    fn goal_state(&mut self, unit: u64) -> (u64, u8);
}

/// `EECombatCaptureIgnored(func, unit, target, result, checkLocation)`: the X-reads fold of the call (CBXR) with
/// the ignored targets' count and FNV-1a 32 hash, when the capture runs.
pub fn capture_ignored<Q: Queries + ?Sized>(q: &mut Q, func: u32, unit: u64, target: u64, result: i32, check: u32) {
    let Some(([unit_id, target_id], entries)) = q.ignored_targets(unit, target) else { return };
    let mut hash = 0x811c_9dc5u32;
    for e in &entries {
        let fields = [e.mTileX as u32, e.mTileY as u32, e.mFromX as u32, e.mFromY as u32, e.mUnitID, e.mTime];
        for b in fields.iter().flat_map(|f| f.to_le_bytes()) {
            hash = (hash ^ u32::from(b)).wrapping_mul(0x0100_0193);
        }
    }
    let record = [func, unit_id, target_id, result as u32, check, entries.len() as u32, hash];
    let bytes: Vec<u8> = record.iter().flat_map(|w| w.to_le_bytes()).collect();
    q.fold(crate::combat::capture_fold::EE_COMBAT_FOLD_X_READS, &bytes);
}

/// `kGoalAttackUnit`
const GOAL_ATTACK_UNIT: u8 = 2;

/// What `EECombatFacesPoint` reads of the class, the unit and the C++.
pub trait Facing {
    /// the class's `mFiringArc`, `mFacingOffset`, `mFiresBroadside`
    fn class_arc(&mut self, class: u64) -> (f32, f32, bool);
    /// the unit's location (`mMatrix` rows), its class's unit type, `mIsSpecialAttack`
    fn unit_facts(&mut self, unit: u64) -> ([[f32; 4]; 4], i32, bool);
    fn model_parts(&mut self, unit: u64) -> i32;
    fn stats_scale(&mut self, unit: u64) -> f32;
    fn turret(&mut self, unit: u64, index: i32) -> crate::combat::reads::EeCombatTurret;
}

/// `EECombatFacesPoint(class, unit, location, useTolerance)`: ee_combat's facing test over the class's arc, the
/// unit's location and turrets (the scale read only with turrets).
pub fn faces_point<F: Facing + ?Sized>(f: &mut F, class: u64, unit: u64, x: f32, y: f32, use_tolerance: bool) -> bool {
    let (location, unit_type, special) = f.unit_facts(unit);
    let (firing_arc, facing_offset, broadside) = f.class_arc(class);
    let mut i = crate::combat::reads::EeCombatFacingIn {
        location: [0.0; 16],
        point: [x, y],
        use_tolerance: i32::from(use_tolerance),
        firing_arc,
        facing_offset,
        fires_broadside: i32::from(broadside),
        unit_type,
        special_attack: i32::from(special),
        turrets: 0,
        scale: 0.0,
    };
    for (r, row) in location.iter().enumerate() {
        i.location[r * 4..r * 4 + 4].copy_from_slice(row);
    }
    i.turrets = f.model_parts(unit);
    if i.turrets > 0 {
        i.scale = f.stats_scale(unit);
    }
    crate::combat::reads::faces_point(&i, |index| f.turret(unit, index))
}

/// `EECombatShotTarget(unit)`: the attack goal's target (0 without an attack-unit goal).
pub fn shot_target<Q: Queries + ?Sized>(q: &mut Q, unit: u64) -> u64 {
    match q.goal_state(unit) {
        (goal, GOAL_ATTACK_UNIT) if goal != 0 => q.attack_target(goal),
        _ => 0,
    }
}

/// A unit class's members the reach tests read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClassFacts {
    pub inner_sphere: f32,
    pub is_wall: bool,
    pub is_tree: bool,
    pub unit_type: u32,
    pub category: u32,
}

/// "CBRW", "CBRT"
const CBRW: u32 = u32::from_le_bytes(*b"CBRW");
const CBRT: u32 = u32::from_le_bytes(*b"CBRT");
/// `kUnitTypeRoboticFarm`, `kUnitCategoryNavalCitizen` (ee/EEUnitClassIDs.h)
const UNIT_TYPE_ROBOTIC_FARM: u32 = 0x33a;
const CATEGORY_NAVAL_CITIZEN: u32 = 0x16;

/// The reach record's bytes and the result (`EECombatCapture`'s payload).
fn reach_bytes(i: &crate::combat::EeCombatReachIn, out: i32) -> Vec<u8> {
    let words = [
        i.distance_squared.to_bits(),
        i.radius.to_bits(),
        i.other_radius.to_bits(),
        i.scale.to_bits(),
        i.flag_a as u32,
        i.flag_b as u32,
        out as u32,
    ];
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// `EEIsInWorkReach(unit, target)`: ee_combat's work reach over the two classes and the units' squared distance, its
/// CBRW record.
pub fn in_work_reach<Q: Queries + ?Sized>(q: &mut Q, unit: u64, target: u64) -> bool {
    let (u, t) = (q.class_facts(unit), q.class_facts(target));
    let i = crate::combat::EeCombatReachIn {
        distance_squared: q.distance_squared_to(unit, target),
        radius: u.inner_sphere,
        other_radius: t.inner_sphere,
        scale: 0.0,
        flag_a: i32::from(t.is_wall),
        flag_b: i32::from(t.unit_type == UNIT_TYPE_ROBOTIC_FARM),
    };
    let out = crate::combat::work_reach(&i);
    q.capture(CBRW, &reach_bytes(&i, out));
    out != 0
}

/// `EEIsInGatherReach(distance, unit, target)`: ee_combat's gather reach, its CBRT record.
pub fn in_gather_reach<Q: Queries + ?Sized>(q: &mut Q, distance_squared: f32, unit: u64, target: u64) -> bool {
    let (u, t) = (q.class_facts(unit), q.class_facts(target));
    let i = crate::combat::EeCombatReachIn {
        distance_squared,
        radius: u.inner_sphere,
        other_radius: t.inner_sphere,
        scale: 0.0,
        flag_a: i32::from(t.is_tree),
        flag_b: i32::from(u.category == CATEGORY_NAVAL_CITIZEN),
    };
    let out = crate::combat::gather_reach(&i);
    q.capture(CBRT, &reach_bytes(&i, out));
    out != 0
}

/// "CBFS", as `EE_COMBAT_TAG` builds it (the first letter in the low byte)
const CBFS: u32 = u32::from_le_bytes(*b"CBFS");

/// `EEFOFindNewTargetNearOldTarget::Virtual04/08` (EENearOldScreen): ee_combat's screen of a living candidate
/// within `range` (squared) of the old target, its CBFS record (the screen record, the result).
pub fn near_old_screen<Q: Queries + ?Sized>(q: &mut Q, candidate: u64, target: u64, range: f32) -> bool {
    let hit_points = q.hit_points(candidate);
    let (accepted, read) =
        crate::combat::screen::screen_accepts(hit_points, range, || q.distance_squared_to(candidate, target));
    let words = [
        crate::combat::screen::EE_COMBAT_SCREEN_KIND_NEAR_OLD as u32,
        hit_points as u32,
        range.to_bits(),
        u32::from(read.is_some()),
        read.unwrap_or(0.0).to_bits(),
        u32::from(accepted),
    ];
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    q.capture(CBFS, &bytes);
    accepted
}

/// `EECombatComputeDamage`: the amount written only when the call answers true.
#[allow(clippy::too_many_arguments)]
pub fn compute_damage<Q: Queries + ?Sized>(
    q: &mut Q,
    form: i32,
    unit: u64,
    target: u64,
    class: u64,
    attack: f32,
    ammo: i32,
    weapon: i32,
    friendly_factor: f32,
    out_amount: &mut i32,
) -> bool {
    let mut call =
        EeCombatDamageCall { form, attack, ammo: ammo as i32, weapon: weapon as i32, friendly_factor, amount: 0 };
    if !q.compute_damage(unit, target, class, &mut call) {
        return false;
    }
    *out_amount = call.amount as i32;
    true
}

/// `EECombatIsStillReachable`: its CBQR record (the target before, the goal's path attempts and the ignored
/// targets' count after) when the outermost host read.
pub(crate) fn still_reachable<Q: Queries + ?Sized>(scope: CaptureScope, q: &mut Q, unit: u64, goal: u64) -> bool {
    let target = q.attack_target(goal);
    let (reachable, ignored) = q.still_reachable(unit, goal);
    if !scope.query {
        let attempts = q.path_attempts(goal);
        q.capture_read(0, EE_COMBAT_HR_STILL_REACHABLE, unit, target, reachable, [attempts, ignored]);
    }
    reachable
}

/// `EECombatIsGateClosed`: its CBQR record (the target after) when the outermost host read.
pub(crate) fn gate_closed<Q: Queries + ?Sized>(scope: CaptureScope, q: &mut Q, unit: u64, goal: u64) -> bool {
    let closed = q.gate_closed(unit, goal);
    if !scope.query {
        let target = q.attack_target(goal);
        q.capture_read(0, EE_COMBAT_HR_GATE_CLOSED, unit, target, closed, [0, 0]);
    }
    closed
}

/// `EEIsEnemyWithinRange(unit)` (EEFOFindNewTargetNearOldTarget.cpp): its CBQR record (the search timer after)
/// when the outermost host read.
pub(crate) fn is_enemy_within_range<Q: Queries + ?Sized>(scope: CaptureScope, q: &mut Q, unit: u64) -> bool {
    let in_range = q.enemy_in_range(unit);
    if !scope.query {
        let timer = q.search_timer(unit);
        q.capture_read(0, EE_COMBAT_HR_ENEMY_IN_RANGE, unit, 0, in_range, [timer, 0]);
    }
    in_range
}

/// `EEIsAttackReachable(unit, target, outTile)` (EEFOFindNewTargetNearOldTarget.cpp): the world's attack-reachable
/// test from the tile and into it, its CBXR record (the tile after).
pub fn is_attack_reachable<Q: Queries + ?Sized>(q: &mut Q, unit: u64, target: u64, x: &mut i32, y: &mut i32) -> bool {
    let (reachable, tile) = q.attack_reachable(unit, target);
    if let Some((tx, ty)) = tile {
        *x = tx;
        *y = ty;
    }
    q.capture_read(1, EE_COMBAT_XR_ATTACK_REACHABLE, unit, target, reachable, [*x as u32, *y as u32]);
    reachable
}

/// cbindgen:ignore
#[cfg(not(test))]
mod facing {
    use super::*;
    use crate::combat::world_views::{inspect_or_global, read_class_for, stats_in};
    use crate::world::game_hooks::GameWorld;

    pub struct Game<'a>(pub Option<&'a dyn GameWorld>);

    impl Facing for Game<'_> {
        fn class_arc(&mut self, class: u64) -> (f32, f32, bool) {
            read_class_for(self.0, class, |c| (c.fields.mFiringArc, c.fields.mFacingOffset, c.fields.mFiresBroadside))
                .expect("a live class")
        }
        fn unit_facts(&mut self, unit: u64) -> ([[f32; 4]; 4], i32, bool) {
            inspect_or_global(self.0, |w| {
                let u = crate::world::UnitView::from_world_handle(w, unit)?;
                let class = u.class_in(w).expect("a unit's class");
                Some((u.transform_in(w), class.unit_type() as i32, u.complex_fields().mIsSpecialAttack))
            })
            .expect("a live unit")
        }
        fn model_parts(&mut self, unit: u64) -> i32 {
            let model = crate::units::host_fwd::unit_model_state(unit);
            model.assets.graphics.turret_count(model.handle) as i32
        }
        fn stats_scale(&mut self, unit: u64) -> f32 {
            inspect_or_global(self.0, |w| {
                stats_in(w, &crate::world::UnitView::from_world_handle(w, unit)?).map(|s| s.scale())
            })
            .unwrap_or_default()
        }
        fn turret(&mut self, unit: u64, index: i32) -> crate::combat::reads::EeCombatTurret {
            let mut out = crate::combat::reads::EeCombatTurret::default();
            let model = crate::units::host_fwd::unit_model_state(unit);
            if let Some(part) = model.assets.graphics.turret(model.handle, index as usize) {
                out.position = part.position;
                out.transformation.copy_from_slice(part.transform.as_flattened());
            } else {
                out.transformation = [0.; 16];
            }
            out.angle = inspect_or_global(self.0, |w| {
                crate::world::UnitView::from_world_handle(w, unit)
                    .map_or(0., |u| u.complex_fields().mTurretAngles[index as usize])
            });
            out
        }
    }
}

// Rust entry points of other modules called by their C names (their modules are private).
/// cbindgen:ignore
#[cfg(not(test))]
pub(crate) mod rust_calls {}

/// The query host's footprint read (`EeCombatQueryHost::footprint_tile`, cg_context.rs's host): the tile
/// of `object`'s footprint nearest to the context's unit, `mUnit->GetNearestFootprintTile(object, &x, &y)`.
#[cfg(not(test))]
pub fn footprint_tile(ctx: Option<&std::cell::RefCell<QueryContext>>, object: u64) -> [i32; 2] {
    let unit = ctx.map_or(0, |c| c.borrow().unit);
    let (x, y) = crate::units::eu_body::game::run_nearest_footprint_tile(unit, object);
    [x, y]
}

#[cfg(not(test))]
pub(crate) fn faces_point_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    (class, unit): (u64, u64),
    (x, y): (f32, f32),
    use_tolerance: bool,
) -> bool {
    faces_point(&mut facing::Game(owner), class, unit, x, y, use_tolerance)
}

/// `EECombatFacesPoint(class, unit, location, useTolerance)` (the point's x, y)
#[cfg(not(test))]
pub fn ee_units_cgq_faces_point(class: u64, unit: u64, x: f32, y: f32, use_tolerance: bool) -> bool {
    faces_point_for(None, (class, unit), (x, y), use_tolerance)
}

/// cbindgen:ignore
#[cfg(not(test))]
mod game {
    use super::*;
    use crate::combat::cg_context::{with_context_for as with, with_stored_query_for};
    use crate::combat::world_views::{inspect_or_global, read_unit_for};
    use crate::world::game_hooks::GameWorld;

    #[derive(Default)]
    pub struct Game<'a> {
        world: Option<&'a dyn GameWorld>,
        owner: Option<std::sync::Arc<crate::app::capture::Recording>>,
    }

    impl<'a> Game<'a> {
        pub(super) fn for_owner(world: Option<&'a dyn GameWorld>) -> Self {
            Self { world, owner: None }
        }
    }

    impl Queries for Game<'_> {
        fn attack_reachable(&mut self, unit: u64, target: u64) -> (bool, Option<(i32, i32)>) {
            with_stored_query_for(self.world, unit, 0, |h| crate::combat::world::attack_reachable(h, unit, target))
        }
        fn compute_damage(&mut self, unit: u64, target: u64, class: u64, call: &mut EeCombatDamageCall) -> bool {
            with(self.world, (unit, 0), class, |h| {
                crate::combat::damage::ee_combat_compute_damage(call, unit, target, h)
            })
        }
        fn attack_position(&mut self, firing: bool, attacker: u64, target: u64, point: &mut [f32; 3]) {
            with(self.world, (attacker, 0), 0, |h| {
                crate::combat::leaves::host_attack_position(firing, attacker, target, h, point)
            })
        }
        fn find_drop_location(&mut self, unit: u64, target: u64, point: &mut [f32; 3]) -> u64 {
            with(self.world, (unit, 0), 0, |h| crate::combat::leaves::host_find_drop_location(unit, target, h, point))
        }
        fn hit_distance_squared(&mut self, unit: u64, target: u64, x: f32, y: f32) -> f32 {
            with(self.world, (unit, 0), 0, |h| crate::combat::leaves::host_hit_distance_squared(unit, target, x, y, h))
        }
        fn is_seen_by(&mut self, unit: u64, player: Option<u64>, explored: bool) -> bool {
            with(self.world, (0, 0), 0, |h| crate::combat::leaves::host_is_seen_by(unit, player, explored, h))
        }
        fn impact_unit(&mut self, unit: u64) -> u64 {
            with(self.world, (unit, 0), 0, |h| {
                let mut q = h.query;
                crate::combat::reads::host_impact_unit(unit, &mut q)
            })
        }
        fn in_reach(&mut self, unit: u64, target: u64) -> bool {
            with(self.world, (unit, 0), 0, |h| {
                let mut q = h.query;
                crate::combat::reads::host_in_reach(unit, target, &mut q)
            })
        }
        fn still_reachable(&mut self, unit: u64, goal: u64) -> (bool, u32) {
            with(self.world, (unit, goal), 0, |h| {
                let mut q = h.query;
                let r = crate::combat::reads::host_still_reachable(unit, &mut q);
                (r, crate::combat::query_views::QueryReads::ignored_count(&mut q, unit))
            })
        }
        fn gate_closed(&mut self, unit: u64, goal: u64) -> bool {
            with(self.world, (unit, goal), 0, |h| {
                let mut q = h.query;
                crate::combat::reads::host_gate_closed(&mut q)
            })
        }
        fn heal_in_range(&mut self, healer: u64, target: u64) -> bool {
            with(self.world, (healer, 0), 0, |h| {
                let mut q = h.query;
                crate::combat::reads::host_heal_in_range(healer, target, &mut q)
            })
        }
        fn enemy_in_range(&mut self, unit: u64) -> bool {
            with(self.world, (unit, 0), 0, |h| {
                let mut q = h.query;
                crate::combat::reads::host_enemy_in_range(unit, &mut q)
            })
        }
        fn attack_target(&mut self, goal: u64) -> u64 {
            crate::combat::goal_attack::attack_of_for(self.world, goal).target
        }
        fn path_attempts(&mut self, goal: u64) -> u32 {
            crate::units::goal_obj::goal_path_attempts(goal) as u32
        }
        fn search_timer(&mut self, unit: u64) -> u32 {
            read_unit_for(self.world, unit, |u| u.complex.mTargetSearchTimer as u32).expect("a live unit")
        }
        fn hit_points(&mut self, unit: u64) -> i32 {
            inspect_or_global(self.world, |w| {
                self.owner = w.shared.recording.active().then(|| w.shared.recording.clone());
                w.units().get_by_handle(unit).expect("a live unit").unit.mHitPoints
            })
        }
        fn distance_squared_to(&mut self, candidate: u64, target: u64) -> f32 {
            inspect_or_global(self.world, |w| {
                let a = crate::world::UnitView::from_world_handle(w, candidate)?.complex_unit_in(w)?;
                let b = crate::world::UnitView::from_world_handle(w, target)?.complex_unit_in(w)?;
                Some(crate::units::unit_geom::distance_squared_to(&a, &b))
            })
            .expect("live units")
        }
        fn class_facts(&mut self, unit: u64) -> ClassFacts {
            inspect_or_global(self.world, |w| {
                self.owner = w.shared.recording.active().then(|| w.shared.recording.clone());
                let u = crate::world::UnitView::from_world_handle(w, unit).expect("a live unit");
                let class = u.class_in(w).expect("a unit's class");
                let cf = &class.unit_class().fields;
                ClassFacts {
                    inner_sphere: cf.mInnerCollisionSphere,
                    is_wall: cf.mIsWall,
                    is_tree: cf.mIsTree,
                    unit_type: cf.mUnitType as u32,
                    category: cf.mCategory as u32,
                }
            })
        }
        fn ignored_targets(
            &mut self,
            unit: u64,
            target: u64,
        ) -> Option<([u32; 2], Vec<crate::combat::world::Ignored>)> {
            inspect_or_global(self.world, |w| {
                if !w.shared.recording.active() {
                    return None;
                }
                self.owner = Some(w.shared.recording.clone());
                let ids = [unit, target].map(|h| crate::units::rec::unit_in(w, h).map_or(0, |u| u.rts.mUnitID));
                let ignored =
                    crate::units::rec::unit_in(w, unit).map(|u| u.complex.mIgnoredTargets.clone()).unwrap_or_default();
                Some((ids, ignored))
            })
        }
        fn fold(&mut self, which: crate::combat::capture_fold::Batch, bytes: &[u8]) {
            if let Some(owner) = &self.owner {
                owner.fold_combat(which, bytes);
            }
        }
        fn goal_state(&mut self, unit: u64) -> (u64, u8) {
            inspect_or_global(self.world, |w| {
                crate::world::UnitView::from_world_handle(w, unit)
                    .map_or((0, 0), |u| (u.goal_handle(), u.goal_in(w).map_or(0, |(k, _)| k)))
            })
        }
        fn capture(&mut self, tag: u32, bytes: &[u8]) {
            if let Some(owner) = &self.owner {
                owner.commit(tag, bytes);
            }
        }
        fn capture_read(&mut self, which: u32, func: u32, unit: u64, target: u64, result: bool, extra: [u32; 2]) {
            use crate::combat::capture_units::game::{capture_read_for, ReadCapture};
            capture_read_for(
                self.world,
                ReadCapture { which, func, unit, target, result: i32::from(result), extra: [extra[0], extra[1], 0] },
            );
        }
    }
}

// Internal entry points (each the query's whole body over `game::Game`).

/// `EECombatComputeDamage(form, unit, target, attack, ammo, weapon, friendly, outAmount)` (`class` the unit's)
#[cfg(not(test))]
#[allow(clippy::too_many_arguments)]
pub fn cgq_compute_damage(
    form: i32,
    unit: u64,
    target: u64,
    class: u64,
    attack: f32,
    ammo: i32,
    weapon: i32,
    friendly_factor: f32,
    out_amount: &mut i32,
) -> bool {
    compute_damage(
        &mut game::Game::default(),
        form,
        unit,
        target,
        class,
        attack,
        ammo,
        weapon,
        friendly_factor,
        out_amount,
    )
}

#[cfg(not(test))]
pub(crate) fn attack_position_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    firing: bool,
    (attacker, target): (u64, u64),
    point: &mut [f32; 3],
) {
    game::Game::for_owner(owner).attack_position(firing, attacker, target, point)
}

/// `EECombatAttackPosition(firing, attacker, target, ioLocation)` (the point's three floats)
#[cfg(not(test))]
pub fn cgq_attack_position(firing: bool, attacker: u64, target: u64, point: &mut [f32; 3]) {
    attack_position_for(None, firing, (attacker, target), point)
}

#[cfg(not(test))]
pub(crate) fn find_drop_location_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    target: u64,
    point: &mut [f32; 3],
) -> u64 {
    game::Game::for_owner(owner).find_drop_location(unit, target, point)
}

/// `EECombatFindDropLocation(unit, target, outLocation)`
#[cfg(not(test))]
pub fn ee_units_cgq_find_drop_location(unit: u64, target: u64, point: &mut [f32; 3]) -> u64 {
    find_drop_location_for(None, unit, target, point)
}

#[cfg(not(test))]
pub(crate) fn hit_distance_squared_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    target: u64,
    (x, y): (f32, f32),
) -> f32 {
    game::Game::for_owner(owner).hit_distance_squared(unit, target, x, y)
}

/// `EECombatHitDistanceSquared(unit, target, x, y)`
#[cfg(not(test))]
pub fn cgq_hit_distance_squared(unit: u64, target: u64, x: f32, y: f32) -> f32 {
    hit_distance_squared_for(None, unit, target, (x, y))
}

#[cfg(not(test))]
pub(crate) fn is_seen_by_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    player: u64,
    explored: bool,
) -> bool {
    game::Game::for_owner(owner).is_seen_by(unit, Some(player), explored)
}

/// `EECombatIsSeenBy(unit, player, explored)`
#[cfg(not(test))]
pub fn ee_units_cgq_is_seen_by(unit: u64, player: u64, explored: bool) -> bool {
    is_seen_by_for(None, unit, player, explored)
}

#[cfg(not(test))]
pub(crate) fn seen_by_current(unit: u64) -> bool {
    game::Game::default().is_seen_by(unit, None, true)
}

/// `EECombatFindImpactUnit(unit)`
#[cfg(not(test))]
pub fn cgq_impact_unit(unit: u64) -> u64 {
    game::Game::default().impact_unit(unit)
}

/// `EECombatIsInReach(unit, target)`
#[cfg(not(test))]
pub fn cgq_in_reach(unit: u64, target: u64) -> bool {
    game::Game::default().in_reach(unit, target)
}

#[cfg(not(test))]
pub(crate) fn still_reachable_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    goal: u64,
) -> bool {
    still_reachable(CaptureScope::default(), &mut game::Game::for_owner(owner), unit, goal)
}

/// `EECombatIsStillReachable(unit, goal)` with its CBQR record
#[cfg(not(test))]
pub fn cgq_still_reachable(unit: u64, goal: u64) -> bool {
    still_reachable_for(None, unit, goal)
}

#[cfg(not(test))]
pub(crate) fn gate_closed_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, unit: u64, goal: u64) -> bool {
    gate_closed(CaptureScope::default(), &mut game::Game::for_owner(owner), unit, goal)
}

/// `EECombatIsGateClosed(unit, goal)` with its CBQR record
#[cfg(not(test))]
pub fn cgq_gate_closed(unit: u64, goal: u64) -> bool {
    gate_closed_for(None, unit, goal)
}

#[cfg(not(test))]
pub(crate) fn enemy_within_range_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, unit: u64) -> bool {
    is_enemy_within_range(CaptureScope::default(), &mut game::Game::for_owner(owner), unit)
}

/// `EEIsEnemyWithinRange(unit)` with its CBQR record
#[cfg(not(test))]
pub fn cgq_is_enemy_within_range(unit: u64) -> bool {
    enemy_within_range_for(None, unit)
}

#[cfg(not(test))]
pub(crate) fn is_attack_reachable_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    target: u64,
    (x, y): (&mut i32, &mut i32),
) -> bool {
    is_attack_reachable(&mut game::Game::for_owner(owner), unit, target, x, y)
}

/// `EEIsAttackReachable(unit, target, outTile)` with its CBXR record (`x`, `y` the tile's longs)
#[cfg(not(test))]
pub fn cgq_is_attack_reachable(unit: u64, target: u64, x: &mut i32, y: &mut i32) -> bool {
    is_attack_reachable_for(None, unit, target, (x, y))
}

/// `EENearOldScreen`: a candidate of the old target's screen (`range` its `mDistanceSquared`) with its CBFS record
#[cfg(not(test))]
pub fn cgq_near_old_screen(candidate: u64, target: u64, range: f32) -> bool {
    near_old_screen(&mut game::Game::default(), candidate, target, range)
}

/// `EEIsInWorkReach(unit, target)` with its CBRW record
#[cfg(not(test))]
pub fn cgq_in_work_reach(unit: u64, target: u64) -> bool {
    in_work_reach(&mut game::Game::default(), unit, target)
}

/// `EEIsInGatherReach(distance, unit, target)` with its CBRT record
#[cfg(not(test))]
pub fn cgq_in_gather_reach(distance_squared: f32, unit: u64, target: u64) -> bool {
    in_gather_reach(&mut game::Game::default(), distance_squared, unit, target)
}

#[cfg(not(test))]
pub(crate) fn in_contact_range_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    target: u64,
    distance_squared: f32,
) -> bool {
    crate::combat::cg_context::with_stored_query_for(owner, unit, 0, |h| {
        crate::combat::leaves::in_contact_range(h, unit, target, distance_squared)
    })
}

/// `EEIsInContactRange(unit, target, distance)`
#[cfg(not(test))]
pub fn cgq_in_contact_range(unit: u64, target: u64, distance_squared: f32) -> bool {
    in_contact_range_for(None, unit, target, distance_squared)
}

/// `EECombatCaptureIgnored(func, unit, target, result, checkLocation)` (CBXR's fold)
#[cfg(not(test))]
pub fn cgq_capture_ignored(func: u32, unit: u64, target: u64, result: i32, check: u32) {
    capture_ignored(&mut game::Game::default(), func, unit, target, result, check)
}

#[cfg(not(test))]
pub(crate) fn shot_target_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, unit: u64) -> u64 {
    shot_target(&mut game::Game::for_owner(owner), unit)
}

/// `EECombatShotTarget(unit)`
#[cfg(not(test))]
pub fn cgq_shot_target(unit: u64) -> u64 {
    shot_target_for(None, unit)
}

#[cfg(not(test))]
pub(crate) fn attack_reachable_from_zero_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    target: u64,
) -> bool {
    let (mut x, mut y): (i32, i32) = (0, 0);
    is_attack_reachable_for(owner, unit, target, (&mut x, &mut y))
}

/// The query host's `ATTACK_REACHABLE` (`EEIsAttackReachable` from a zero tile, its CBXR record)
#[cfg(not(test))]
pub fn cgq_attack_reachable_from_zero(unit: u64, target: u64) -> bool {
    attack_reachable_from_zero_for(None, unit, target)
}

#[cfg(not(test))]
pub(crate) fn heal_in_range_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    healer: u64,
    target: u64,
) -> bool {
    game::Game::for_owner(owner).heal_in_range(healer, target)
}

/// `EECombatHealInRange(healer, target)`
#[cfg(not(test))]
pub fn cgq_heal_in_range(healer: u64, target: u64) -> bool {
    heal_in_range_for(None, healer, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        log: Vec<String>,
        tile_out: Option<(i32, i32)>,
        answer: bool,
        ignored: u32,
        damage: Option<i32>,
        hp: i32,
        captured: Vec<(u32, Vec<u8>)>,
        folded: Vec<(crate::combat::capture_fold::Batch, Vec<u8>)>,
    }

    impl Queries for Mock {
        fn attack_reachable(&mut self, unit: u64, target: u64) -> (bool, Option<(i32, i32)>) {
            self.log.push(format!("reachable {unit} {target}"));
            (self.answer, self.tile_out)
        }
        fn compute_damage(&mut self, unit: u64, target: u64, class: u64, call: &mut EeCombatDamageCall) -> bool {
            self.log.push(format!("damage {unit} {target} {class} {} {} {}", call.form, call.ammo, call.weapon));
            match self.damage {
                Some(a) => {
                    call.amount = a;
                    true
                }
                None => false,
            }
        }
        fn attack_position(&mut self, _: bool, _: u64, _: u64, _: &mut [f32; 3]) {}
        fn find_drop_location(&mut self, _: u64, _: u64, _: &mut [f32; 3]) -> u64 {
            0
        }
        fn hit_distance_squared(&mut self, _: u64, _: u64, _: f32, _: f32) -> f32 {
            0.0
        }
        fn is_seen_by(&mut self, _: u64, _: Option<u64>, _: bool) -> bool {
            false
        }
        fn impact_unit(&mut self, _: u64) -> u64 {
            0
        }
        fn in_reach(&mut self, _: u64, _: u64) -> bool {
            false
        }
        fn still_reachable(&mut self, unit: u64, goal: u64) -> (bool, u32) {
            self.log.push(format!("still {unit} {goal}"));
            (self.answer, self.ignored)
        }
        fn gate_closed(&mut self, unit: u64, goal: u64) -> bool {
            self.log.push(format!("gate {unit} {goal}"));
            self.answer
        }
        fn heal_in_range(&mut self, _: u64, _: u64) -> bool {
            false
        }
        fn enemy_in_range(&mut self, unit: u64) -> bool {
            self.log.push(format!("enemy {unit}"));
            self.answer
        }
        fn attack_target(&mut self, goal: u64) -> u64 {
            self.log.push(format!("target {goal}"));
            goal + 100
        }
        fn path_attempts(&mut self, goal: u64) -> u32 {
            self.log.push(format!("attempts {goal}"));
            3
        }
        fn search_timer(&mut self, unit: u64) -> u32 {
            self.log.push(format!("timer {unit}"));
            250
        }
        fn hit_points(&mut self, unit: u64) -> i32 {
            self.log.push(format!("hp {unit}"));
            self.hp
        }
        fn distance_squared_to(&mut self, candidate: u64, target: u64) -> f32 {
            self.log.push(format!("distance {candidate} {target}"));
            9.0
        }
        fn capture(&mut self, tag: u32, bytes: &[u8]) {
            self.captured.push((tag, bytes.to_vec()));
        }
        fn ignored_targets(
            &mut self,
            unit: u64,
            target: u64,
        ) -> Option<([u32; 2], Vec<crate::combat::world::Ignored>)> {
            self.log.push(format!("ignored {unit}"));
            let ids = [unit, target].map(|h| if h == 0 { 0 } else { h as u32 + 1000 });
            Some((
                ids,
                vec![crate::combat::world::Ignored {
                    mTileX: 1,
                    mTileY: 2,
                    mFromX: 3,
                    mFromY: 4,
                    mUnitID: 5,
                    mTime: 6,
                }],
            ))
        }
        fn fold(&mut self, which: crate::combat::capture_fold::Batch, bytes: &[u8]) {
            self.folded.push((which, bytes.to_vec()));
        }
        fn goal_state(&mut self, unit: u64) -> (u64, u8) {
            (unit + 50, if unit == 1 { 2 } else { 4 })
        }
        fn class_facts(&mut self, unit: u64) -> ClassFacts {
            self.log.push(format!("class {unit}"));
            if unit == 1 {
                ClassFacts { inner_sphere: 0.5, category: 0x16, ..Default::default() }
            } else {
                ClassFacts { inner_sphere: 1.0, is_wall: true, is_tree: true, unit_type: 0x33a, ..Default::default() }
            }
        }
        fn capture_read(&mut self, which: u32, func: u32, unit: u64, target: u64, result: bool, extra: [u32; 2]) {
            let w = if which == 0 { "capture" } else { "xcapture" };
            self.log.push(format!("{w} {func} {unit} {target} {result} {extra:?}"));
        }
    }

    #[test]
    fn no_reachable_tile_preserves_and_captures_the_input_coordinates() {
        let mut m = Mock::default();
        let (mut x, mut y) = (3, 4);
        assert!(!is_attack_reachable(&mut m, 8, 9, &mut x, &mut y));
        assert_eq!((x, y), (3, 4));
        assert_eq!(m.log, ["reachable 8 9", "xcapture 4 8 9 false [3, 4]"]);
    }

    #[test]
    fn the_damage_amount_is_written_only_on_true() {
        let mut out: i32 = -1;
        let mut m = Mock::default();
        assert!(!compute_damage(&mut m, 1, 2, 3, 4, 5.0, 6, 7, 0.5, &mut out));
        assert_eq!(out, -1);
        let mut m = Mock { damage: Some(42), ..Default::default() };
        assert!(compute_damage(&mut m, 1, 2, 3, 4, 5.0, 6, 7, 0.5, &mut out));
        assert_eq!(out, 42);
        assert_eq!(m.log, ["damage 2 3 4 1 6 7"]);
    }

    #[test]
    fn still_reachable_records_the_target_before_and_the_counts_after() {
        let mut m = Mock { answer: true, ignored: 2, ..Default::default() };
        assert!(still_reachable(CaptureScope::default(), &mut m, 5, 6));
        assert_eq!(m.log, ["target 6", "still 5 6", "attempts 6", "capture 2 5 106 true [3, 2]"]);
        // nested inside another host read: no record
        let mut m = Mock::default();
        let nested = CaptureScope::default().in_query();
        assert!(!still_reachable(nested, &mut m, 5, 6));
        assert_eq!(m.log, ["target 6", "still 5 6"]);
    }

    #[test]
    fn gate_closed_records_the_target_after() {
        let mut m = Mock { answer: true, ..Default::default() };
        assert!(gate_closed(CaptureScope::default(), &mut m, 5, 6));
        assert_eq!(m.log, ["gate 5 6", "target 6", "capture 3 5 106 true [0, 0]"]);
    }

    #[test]
    fn the_enemy_test_records_the_timer_after() {
        let mut m = Mock { answer: true, ..Default::default() };
        assert!(is_enemy_within_range(CaptureScope::default(), &mut m, 8));
        assert_eq!(m.log, ["enemy 8", "timer 8", "capture 4 8 0 true [250, 0]"]);
    }

    #[test]
    fn attack_reachable_asks_the_world_from_the_tile_and_records_it_after() {
        let mut m = Mock { answer: true, tile_out: Some((12, 13)), ..Default::default() };
        let (mut x, mut y): (i32, i32) = (3, 4);
        assert!(is_attack_reachable(&mut m, 8, 9, &mut x, &mut y));
        assert_eq!((x, y), (12, 13));
        assert_eq!(m.log, ["reachable 8 9", "xcapture 4 8 9 true [12, 13]"]);
    }

    #[test]
    fn the_near_old_screen_reads_the_distance_of_a_living_candidate_only() {
        let mut m = Mock { hp: 10, ..Default::default() };
        assert!(near_old_screen(&mut m, 1, 2, 25.0));
        assert_eq!(m.log, ["hp 1", "distance 1 2"]);
        let w: Vec<u32> = m.captured[0].1.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(m.captured[0].0, 0x5346_4243);
        assert_eq!(w, [1, 10, 25.0f32.to_bits(), 1, 9.0f32.to_bits(), 1]);
        let mut m = Mock { hp: 0, ..Default::default() };
        assert!(!near_old_screen(&mut m, 1, 2, 25.0));
        assert_eq!(m.log, ["hp 1"]);
        let w: Vec<u32> = m.captured[0].1.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(w, [1, 0, 25.0f32.to_bits(), 0, 0, 0]);
    }

    fn words(b: &[u8]) -> Vec<u32> {
        b.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
    }

    #[test]
    fn the_reach_tests_record_their_inputs_and_result() {
        let mut m = Mock::default();
        let r = in_work_reach(&mut m, 1, 2);
        assert_eq!(m.log, ["class 1", "class 2", "distance 1 2"]);
        let (tag, b) = &m.captured[0];
        assert_eq!(*tag, CBRW);
        assert_eq!(words(b), [9.0f32.to_bits(), 0.5f32.to_bits(), 1.0f32.to_bits(), 0, 1, 1, u32::from(r)]);
        let mut m = Mock::default();
        let r = in_gather_reach(&mut m, 100.0, 1, 2);
        let (tag, b) = &m.captured[0];
        assert_eq!(*tag, CBRT);
        assert_eq!(words(b)[..6], [100.0f32.to_bits(), 0.5f32.to_bits(), 1.0f32.to_bits(), 0, 1, 1]);
        assert_eq!(words(b)[6], u32::from(r));
    }

    #[test]
    fn the_ignored_capture_hashes_the_entries() {
        let mut m = Mock::default();
        capture_ignored(&mut m, 2, 7, 0, 1, 0);
        let (which, b) = &m.folded[0];
        assert_eq!(*which, crate::combat::capture_fold::EE_COMBAT_FOLD_X_READS);
        let mut hash = 0x811c_9dc5u32;
        for f in [1u32, 2, 3, 4, 5, 6] {
            for byte in f.to_le_bytes() {
                hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
            }
        }
        assert_eq!(words(b), [2, 1007, 0, 1, 0, 1, hash]);
    }

    #[test]
    fn the_shot_target_is_an_attack_unit_goals_target() {
        let mut m = Mock::default();
        assert_eq!(shot_target(&mut m, 1), 151);
        assert_eq!(shot_target(&mut m, 2), 0);
    }

    struct FacingMock {
        log: Vec<String>,
        parts: i32,
    }

    impl Facing for FacingMock {
        fn class_arc(&mut self, class: u64) -> (f32, f32, bool) {
            self.log.push(format!("class {class}"));
            (1.0, 0.5, true)
        }
        fn unit_facts(&mut self, unit: u64) -> ([[f32; 4]; 4], i32, bool) {
            self.log.push(format!("unit {unit}"));
            ([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]], 7, false)
        }
        fn model_parts(&mut self, unit: u64) -> i32 {
            self.log.push(format!("parts {unit}"));
            self.parts
        }
        fn stats_scale(&mut self, unit: u64) -> f32 {
            self.log.push(format!("scale {unit}"));
            1.0
        }
        fn turret(&mut self, unit: u64, index: i32) -> crate::combat::reads::EeCombatTurret {
            self.log.push(format!("turret {unit} {index}"));
            crate::combat::reads::EeCombatTurret::default()
        }
    }

    #[test]
    fn facing_reads_the_scale_only_with_turrets() {
        let mut m = FacingMock { log: Vec::new(), parts: 0 };
        let _ = faces_point(&mut m, 1, 2, 3.0, 4.0, true);
        assert_eq!(m.log, ["unit 2", "class 1", "parts 2"]);
        let mut m = FacingMock { log: Vec::new(), parts: 1 };
        let _ = faces_point(&mut m, 1, 2, 3.0, 4.0, true);
        assert_eq!(&m.log[..4], ["unit 2", "class 1", "parts 2", "scale 2"]);
    }

    #[test]
    fn nested_shot_actions_are_silent_without_suppressing_updates_or_siblings() {
        let root = CaptureScope::default();
        let (action, outer) = root.shot(false);
        assert!(outer);
        assert!(!action.shot(false).1);
        let (update, outer) = action.shot(true);
        assert!(outer);
        assert!(!update.shot(true).1);
        assert!(!update.shot(false).1);
        assert!(!update.query);
        assert!(update.in_query().query);
        assert!(root.shot(false).1);
    }

    #[test]
    fn nested_queries_execute_without_emitting_or_suppressing_the_next_record() {
        let mut m = Mock { answer: true, ..Default::default() };
        let scope = CaptureScope::default();
        assert!(gate_closed(scope.in_query(), &mut m, 5, 6));
        assert!(is_enemy_within_range(scope.in_query(), &mut m, 8));
        assert!(gate_closed(scope, &mut m, 5, 6));
        assert_eq!(m.log, ["gate 5 6", "enemy 8", "gate 5 6", "target 6", "capture 3 5 106 true [0, 0]"]);
    }
}
