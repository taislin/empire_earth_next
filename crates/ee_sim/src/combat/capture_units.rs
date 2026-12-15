//! TEST ONLY: the combat records of a unit's state (the units' lane, round 5; were EECombatGoals.cpp's
//! `EECombatCaptureShot`, `EECombatCaptureXAction`, `EECombatCaptureHostRead`, `EECombatCaptureXRead`): each call's
//! words, read through the world views, then folded (capture_fold.rs: CBSO, CBXA, CBQR, CBXR). The C++ callers
//! call these entry points through ee/EECombatGoals.h's inline members of the same names.

use crate::combat::goal_dispatch::{GOAL_ATTACK_GROUND, GOAL_ATTACK_UNIT};

/// What a shot's and an action's record read of a unit (`EEComplexUnit`'s members).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UnitFacts {
    pub id: u32,
    pub command: u32,
    pub animation: u32,
    pub physics_action: u32,
    pub hit_points: u32,
    /// the goal's kind (None: no goal) and, for an attack goal, its target's id (0 none); for an attack-ground goal,
    /// its point's bits
    pub goal: Option<u8>,
    pub attack_target: u32,
    pub ground: [u32; 3],
    pub location: [f32; 3],
    pub rotting: u32,
    pub flight_time: u32,
    pub cloaked: u32,
    pub opacity: f32,
    pub velocity: f32,
    pub population: u32,
    pub tile_x: u32,
    pub reload_timer: u32,
    pub weapon_tag_point: u32,
    pub ammunition: u32,
    pub special_attack: bool,
    pub firing_high: bool,
    pub experience: u32,
    pub resource_amount: u32,
    pub last_attacker: u32,
    pub target_search_timer: u32,
}

/// CBSO's 22 words (`EECombatCaptureShot(func, unit, before)`).
pub fn shot_words(func: u32, u: &UnitFacts, before: u32) -> [u32; 22] {
    let mut r = [0u32; 22];
    r[0] = func;
    r[1] = u.id;
    r[2] = before;
    r[3] = u.command;
    r[4] = u.animation;
    r[5] = u.physics_action;
    r[6] = u.hit_points;
    r[7] = u.goal.map_or(0xffff_ffff, u32::from);
    match u.goal {
        Some(GOAL_ATTACK_UNIT) => r[8] = u.attack_target,
        Some(GOAL_ATTACK_GROUND) => r[9..12].copy_from_slice(&u.ground),
        _ => {}
    }
    r[12] = u.location[0].to_bits();
    r[13] = u.location[1].to_bits();
    r[14] = u.location[2].to_bits();
    r[15] = u.rotting;
    r[16] = u.flight_time;
    r[17] = u.cloaked;
    r[18] = u.opacity.to_bits();
    r[19] = u.velocity.to_bits();
    r[20] = u.population;
    r[21] = u.tile_x;
    r
}

/// CBXA's 20 words (`EECombatCaptureXAction(func, unit, target, before)`; `target` the target's facts, if any).
pub fn action_words(func: u32, u: &UnitFacts, target: Option<&UnitFacts>, before: u32) -> [u32; 20] {
    [
        func,
        u.id,
        target.map_or(0, |t| t.id),
        before,
        u.command,
        u.animation,
        u.hit_points,
        u.reload_timer,
        u.weapon_tag_point,
        u.ammunition,
        u.flight_time,
        u32::from(u.special_attack),
        u32::from(u.firing_high),
        u.experience,
        u.goal.map_or(0xffff_ffff, u32::from),
        // EECombatShotTarget: the attack goal's target
        if u.goal == Some(GOAL_ATTACK_UNIT) { u.attack_target } else { 0 },
        target.map_or(0, |t| t.hit_points),
        target.map_or(0, |t| t.resource_amount),
        u.last_attacker,
        u.target_search_timer,
    ]
}

/// Resolve the impact, current goal and owner in one post-query snapshot.
/// The goal state (not the active goal used by CBSO) determines the target.
fn impact_words(w: &crate::World, unit: u64, found: u64) -> [u32; 7] {
    let source = w.units().get_by_handle(unit);
    let target = source
        .and_then(|u| u.complex.mGoalState)
        .and_then(|id| w.goals().get(id))
        .filter(|g| g.kind == GOAL_ATTACK_UNIT)
        .and_then(|g| match &g.state {
            crate::world::GoalKind::AttackUnit(attack) => w.units().get_by_handle(attack.target),
            _ => None,
        });
    let firing = source
        .and_then(|u| u.complex.mOwner)
        .and_then(|id| w.units().get(id))
        .map_or(u32::MAX, |owner| u32::from(owner.complex.mIsFiringHigh));
    [
        crate::combat::cg_query::EE_COMBAT_HR_IMPACT_UNIT,
        source.map_or(0, |u| u.rts.mUnitID),
        target.map_or(0, |u| u.rts.mUnitID),
        u32::from(found != 0),
        w.units().get_by_handle(found).map_or(0, |u| u.rts.mUnitID),
        firing,
        0,
    ]
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

#[cfg(not(test))]
pub use game::{ee_combat_capture_shot, ee_combat_capture_x_action};

#[cfg(not(test))]
#[allow(clippy::unnecessary_cast)] // c_ulong and c_long are 64 bits off Windows
pub(crate) mod game {
    use super::*;
    use crate::combat::capture_fold::{
        EE_COMBAT_FOLD_HOST_READS, EE_COMBAT_FOLD_SHOTS, EE_COMBAT_FOLD_X_ACTIONS, EE_COMBAT_FOLD_X_READS,
    };
    use crate::combat::world_views::{read_world, unit_id_in};
    use crate::world::UnitView;

    /// A unit's id through the units arena (0 for no unit), resolved against `w`.
    fn id_in(w: &crate::World, unit: u64) -> u32 {
        unit_id_in(w, unit).and_then(|id| w.units().get(id)).map_or(0, |u| u.rts.mUnitID)
    }

    fn facts_in(w: &crate::World, u: &UnitView<'_>) -> UnitFacts {
        let mut f = UnitFacts {
            id: u.id(),
            hit_points: u.hit_points() as u32,
            resource_amount: u.resource_amount() as u32,
            tile_x: u.tile_xy().0 as u32,
            ..Default::default()
        };
        if !u.is_complex() {
            return f;
        }
        let c = u.complex_fields();
        f.command = u.command_type();
        f.animation = c.mAnimation as u32;
        f.physics_action = c.mCurrentPhysicsAction as u32;
        let goal_id = c.mActiveGoal;
        f.goal = goal_id.and_then(|gid| w.goals().get(gid).map(|x| x.kind));
        match f.goal {
            Some(GOAL_ATTACK_UNIT) => {
                let target = match goal_id.and_then(|gid| w.goals().get(gid).map(|x| &x.state)) {
                    Some(crate::world::GoalKind::AttackUnit(a)) => a.target,
                    _ => 0,
                };
                f.attack_target = id_in(w, target);
            }
            Some(GOAL_ATTACK_GROUND) => {
                f.ground = match goal_id.and_then(|gid| w.goals().get(gid).map(|x| &x.state)) {
                    Some(crate::world::GoalKind::AttackGround(g)) => g.target,
                    _ => [0; 3],
                };
            }
            _ => {}
        }
        f.location = u.location_in(w);
        f.rotting = c.mRottingAwayTime as u32;
        f.flight_time = c.mFlightTime as u32;
        f.cloaked = c.mCloaked as u32;
        f.opacity = c.mOpacity;
        f.velocity = c.mVelocity;
        f.population = u.player_id().and_then(|pid| w.player(pid)).map_or(0, |p| p.saved.mPopulationCount as u32);
        f.reload_timer = c.mReloadTimer as u32;
        f.weapon_tag_point = c.mWeaponTagPoint as u32;
        f.ammunition = c.mAmmunition as u32;
        f.special_attack = c.mIsSpecialAttack;
        f.firing_high = c.mIsFiringHigh;
        f.experience = u32::from(c.mExperience);
        f.last_attacker = c.mLastAttacker.and_then(|id| w.units().get(id)).map_or(0, |v| v.rts.mUnitID);
        f.target_search_timer = c.mTargetSearchTimer as u32;
        f
    }

    pub(crate) fn capture_impact(unit: u64, found: u64) {
        if let Some((owner, words)) = read_world(|w| {
            w.shared.recording.active().then(|| (w.shared.recording.clone(), impact_words(w, unit, found)))
        }) {
            owner.fold_combat(EE_COMBAT_FOLD_HOST_READS, &bytes(&words));
        }
    }

    #[derive(Clone, Copy)]
    pub(crate) struct ShotCapture {
        pub func: u32,
        pub unit: u64,
        pub before: u32,
    }

    pub(crate) fn capture_shot_for(
        world_owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        recording: &crate::app::capture::Recording,
        shot: ShotCapture,
    ) {
        let facts = |w: &crate::World| {
            let view = UnitView::from_world_handle(w, shot.unit)?;
            Some(facts_in(w, &view))
        };
        let u = match world_owner {
            Some(owner) => owner.inspect(facts),
            None => read_world(facts),
        };
        if let Some(u) = u {
            recording.fold_combat(EE_COMBAT_FOLD_SHOTS, &bytes(&shot_words(shot.func, &u, shot.before)));
        }
    }

    /// `EECombatCaptureShot(func, unit, before)` (CBSO).
    pub fn ee_combat_capture_shot(owner: &crate::app::capture::Recording, func: u32, unit: u64, before: u32) {
        capture_shot_for(None, owner, ShotCapture { func, unit, before });
    }

    #[derive(Clone, Copy)]
    pub(crate) struct XActionCapture {
        pub func: u32,
        pub unit: u64,
        pub target: u64,
        pub before: u32,
    }

    pub(crate) fn capture_x_action_for(
        world_owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        cap: XActionCapture,
    ) {
        let sample = |w: &crate::World| {
            if !w.shared.recording.active() {
                return None;
            }
            let uview = UnitView::from_world_handle(w, cap.unit)?;
            let u = facts_in(w, &uview);
            let target = UnitView::from_world_handle(w, cap.target).map(|v| facts_in(w, &v));
            Some((w.shared.recording.clone(), u, target))
        };
        let pair = match world_owner {
            Some(owner) => owner.inspect(sample),
            None => read_world(sample),
        };
        if let Some((owner, u, target)) = pair {
            owner.fold_combat(
                EE_COMBAT_FOLD_X_ACTIONS,
                &bytes(&action_words(cap.func, &u, target.as_ref(), cap.before)),
            );
        }
    }

    /// `EECombatCaptureXAction(func, unit, target, before)` (CBXA; `target` 0: none).
    pub fn ee_combat_capture_x_action(func: u32, unit: u64, target: u64, before: u32) {
        capture_x_action_for(None, XActionCapture { func, unit, target, before });
    }

    #[derive(Clone, Copy)]
    pub(crate) struct ReadCapture {
        pub which: u32,
        pub func: u32,
        pub unit: u64,
        pub target: u64,
        pub result: i32,
        pub extra: [u32; 3],
    }

    pub(crate) fn capture_read_for(world_owner: Option<&dyn crate::world::game_hooks::GameWorld>, cap: ReadCapture) {
        let e = cap.extra;
        let sample = |w: &crate::World| {
            w.shared.recording.active().then(|| (w.shared.recording.clone(), id_in(w, cap.unit), id_in(w, cap.target)))
        };
        let Some((owner, unit_id, target_id)) = (match world_owner {
            Some(owner) => owner.inspect(sample),
            None => read_world(sample),
        }) else {
            return;
        };
        let head = [cap.func, unit_id, target_id, cap.result as u32];
        if cap.which == 0 {
            owner.fold_combat(
                EE_COMBAT_FOLD_HOST_READS,
                &bytes(&[head[0], head[1], head[2], head[3], e[0], e[1], e[2]]),
            );
        } else {
            owner.fold_combat(EE_COMBAT_FOLD_X_READS, &bytes(&[head[0], head[1], head[2], head[3], e[0], e[1]]));
        }
    }

    /// `EECombatCaptureHostRead(func, unit, target, result, extras)` (CBQR; `which` 0) and `EECombatCaptureXRead`
    /// (CBXR; 1, the first two extras).
    pub fn ee_combat_capture_read(which: u32, func: u32, unit: u64, target: u64, result: i32, extra: &[u32; 3]) {
        capture_read_for(None, ReadCapture { which, func, unit, target, result, extra: *extra });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impact_records_the_goal_target_separately_from_the_unit_hit() {
        use crate::world::{GoalKind, Unit};
        let mut w = crate::World::new();
        let mut add = |id| {
            let mut u = Box::new(Unit::new(true));
            u.rts.mUnitID = id;
            w.units_mut().insert(u, false)
        };
        let (source, shot) = add(11);
        let (owner, _) = add(12);
        let (_, target) = add(13);
        let (_, found) = add(14);
        assert_eq!(impact_words(&w, shot, 0), [1, 11, 0, 0, 0, u32::MAX, 0]);
        let goal = w.goals_mut().alloc(GOAL_ATTACK_UNIT, false, 0);
        w.goals_mut().get_mut(goal).unwrap().state =
            GoalKind::AttackUnit(crate::combat::goal_attack::EeCombatAttackGoal { target, ..Default::default() });
        w.units_mut().get_mut(owner).unwrap().complex.mIsFiringHigh = true;
        let u = w.units_mut().get_mut(source).unwrap();
        u.complex.mOwner = Some(owner);
        u.complex.mGoalState = Some(goal);
        assert_eq!(impact_words(&w, shot, found), [1, 11, 13, 1, 14, 1, 0]);
    }

    #[test]
    fn a_shot_record_puts_the_goal_target_where_its_kind_says() {
        let mut u = UnitFacts {
            id: 7,
            goal: Some(GOAL_ATTACK_UNIT),
            attack_target: 9,
            ground: [1, 2, 3],
            ..Default::default()
        };
        u.location = [1.0, 2.0, 3.0];
        let r = shot_words(5, &u, 4);
        assert_eq!(&r[..3], &[5, 7, 4]);
        assert_eq!(r[7], 2);
        assert_eq!(&r[8..12], &[9, 0, 0, 0]);
        assert_eq!(r[12], 1.0f32.to_bits());
        u.goal = Some(GOAL_ATTACK_GROUND);
        assert_eq!(&shot_words(5, &u, 4)[8..12], &[0, 1, 2, 3]);
        u.goal = None;
        let r = shot_words(5, &u, 4);
        assert_eq!(r[7], 0xffff_ffff);
        assert_eq!(&r[8..12], &[0, 0, 0, 0]);
    }

    #[test]
    fn an_action_record_reads_its_target() {
        let u = UnitFacts {
            id: 1,
            goal: Some(GOAL_ATTACK_UNIT),
            attack_target: 3,
            special_attack: true,
            ..Default::default()
        };
        let t = UnitFacts { id: 3, hit_points: 40, resource_amount: 2, ..Default::default() };
        let r = action_words(2, &u, Some(&t), 8);
        assert_eq!(&r[..4], &[2, 1, 3, 8]);
        assert_eq!(r[11], 1);
        assert_eq!(&r[14..18], &[2, 3, 40, 2]);
        let r = action_words(2, &UnitFacts::default(), None, 0);
        assert_eq!(r[2], 0);
        assert_eq!(r[14], 0xffff_ffff);
        assert_eq!(r[15], 0);
    }

    #[test]
    fn words_are_little_endian_bytes() {
        assert_eq!(bytes(&[1, 0x0102_0304]), vec![1, 0, 0, 0, 4, 3, 2, 1]);
    }
}
