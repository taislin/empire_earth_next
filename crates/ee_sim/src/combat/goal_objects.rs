//! The attack-ground, attack-unit (R5b.2, the twelfth round) and heal goals (the fourteenth) whole in Rust: each is an `EEUGRust` (the
//! core lane's goal class whose state and bodies are Rust's, ee/EEUGRust.h), its own state a record here keyed by the
//! goal object's address, its bodies over a host of the C++ objects' operations (ee_units' goal host, `EeCombatGoalTable`: the unit's
//! reach, location and group, the actions, the typed file calls). The trigger tests and steps were Rust already
//! (goals.rs); the C++ keeps the object (the base goal's fields and vtable) and the text formatting of the debug and
//! out-of-synch dumps.
//!
//! Determinism: the records are read and written by key only (a `BTreeMap`, never iterated in the game); the floats
//! are kept as their bits and copied, never computed, except `GetDestination`'s floors (`UMFloor`, ee_ge's).

use crate::combat::world_views::{read_world, write_world};
use crate::world::goal::GoalKind;

// ---- the host's operations (the goal host's, from 1000): `unit` the call's unit, `args` the arguments and answers

/// `inUnit->CanReachTile(args[0], args[1])`.
pub const EE_COMBAT_G_CAN_REACH_TILE: i32 = 1001;
/// the unit's location's x, y, z as float bits into `args[0..3]`.
pub const EE_COMBAT_G_UNIT_LOCATION: i32 = 1002;
/// `if (inUnit->mActiveGroup != NULL) inUnit->mActiveGroup->TellGroup(inUnit, point)`, the point's bits in
/// `args[0..3]`; answers whether the unit had a group.
pub const EE_COMBAT_G_TELL_GROUP: i32 = 1003;
/// `inUnit->StartAction(args[0]); inUnit->mUnitClass->ActionChanged(inUnit)`.
pub const EE_COMBAT_G_START_ACTION: i32 = 1004;
/// the file's `Write(float)` of the bits in `args[0]`; answers the result.
pub const EE_COMBAT_G_WRITE_F32: i32 = 1010;
/// the file's `Read(float)` into `args[0]` (bits; its value before the read in `args[0]` too); answers the result.
pub const EE_COMBAT_G_READ_F32: i32 = 1011;

/// `kActionInitialAttackState` (ee/EEUnitAction.h).
pub const ACTION_INITIAL_ATTACK_STATE: i64 = 2016;
/// `kActionCheckRange`: the attack goals' first action.
pub const ACTION_CHECK_RANGE: i32 = 2013;

/// The arguments and answers of one host operation.
pub type EeCombatGoalArgs = [i64; 8];

/// The C++ objects' operations behind the goals' bodies (a mock in the tests).
pub trait GoalHost {
    #[cfg(test)]
    fn records_world(&self) -> Option<&crate::World> {
        None
    }
    fn op(&mut self, code: i32, unit: u64, args: &mut EeCombatGoalArgs) -> i64;
    /// an operation with a second handle (ee_units' host's `b`)
    fn op_ab(&mut self, code: i32, a: u64, b: u64, args: &mut EeCombatGoalArgs) -> i64 {
        let _ = b;
        self.op(code, a, args)
    }
    /// the unit's class's name (empty without a class)
    fn class_name(&mut self, _unit: u64) -> String {
        String::new()
    }
}

/// The common goal I/O block (`EeUnitsGoalIo`: same type, no mirror mismatch).
pub type EeCombatGoalIo = crate::units::rust_goal::EeUnitsGoalIo;

/// The common goal host (`EeUnitsGoalHost`: same type, no mirror mismatch).
pub type EeCombatGoalTable = crate::units::rust_goal::EeUnitsGoalHost;

/// The goals' host over the C++ table: `args` are the block's ints, `unit` its first handle.
pub struct TableHost<'a>(pub &'a EeCombatGoalTable);

impl TableHost<'_> {
    /// An operation of ee_units' common host with its whole block (`a`, `b` the handles).
    pub fn call(&mut self, code: i32, a: u64, b: u64, io: &mut EeCombatGoalIo) -> i64 {
        #[cfg(not(test))]
        if let Some(v) = crate::units::goal_view::goal_view(code, a, b, io) {
            return v;
        }
        crate::units::goal_obj::base_host_op(self.0, code, [a, b], io)
    }
}

/// Resolve both links in one snapshot. A stale arena id is not a live part.
fn linked_parts(w: &crate::World, u: &crate::world::UnitView<'_>) -> i64 {
    i64::from(w.units().handle_of_opt(u.next_part_id()) != 0)
        | i64::from(w.units().handle_of_opt(u.previous_part_id()) != 0) << 1
}

/// The plain reads of the combat goals' operations, over the world views (the units' lane, round 2: they were
/// the combat goals' host's (`GoalOp`) one-line cases); None for another operation (or no unit), which the C++ answers.
#[cfg(not(test))]
fn view_read(code: i32, unit: u64) -> Option<i64> {
    use crate::combat::goal_attack::{
        EE_COMBAT_G_AMMO_TYPE, EE_COMBAT_G_CATEGORY, EE_COMBAT_G_COMPLEX, EE_COMBAT_G_FAMILY, EE_COMBAT_G_HIT_POINTS,
        EE_COMBAT_G_ID, EE_COMBAT_G_ON_TILE, EE_COMBAT_G_PARTS, EE_COMBAT_G_PLAYER, EE_COMBAT_G_VELOCITY,
    };
    use crate::combat::goal_dispatch::{EE_COMBAT_G_HAS_GROUP, EE_COMBAT_G_MAX_HIT_POINTS};
    if !matches!(
        code,
        EE_COMBAT_G_ON_TILE
            | EE_COMBAT_G_COMPLEX
            | EE_COMBAT_G_PARTS
            | EE_COMBAT_G_FAMILY
            | EE_COMBAT_G_CATEGORY
            | EE_COMBAT_G_ID
            | EE_COMBAT_G_HIT_POINTS
            | EE_COMBAT_G_VELOCITY
            | EE_COMBAT_G_PLAYER
            | EE_COMBAT_G_AMMO_TYPE
            | EE_COMBAT_G_MAX_HIT_POINTS
            | EE_COMBAT_G_HAS_GROUP
    ) {
        return None;
    }
    read_world(|w| {
        let u = crate::world::UnitView::from_world_handle(w, unit)?;
        Some(match code {
            EE_COMBAT_G_ON_TILE => i64::from(u.has_tile_node()),
            EE_COMBAT_G_COMPLEX => u.complex_unit_handle_in(w) as i64,
            EE_COMBAT_G_PARTS => linked_parts(w, &u),
            EE_COMBAT_G_FAMILY => u.class_in(w)?.family() as i64,
            EE_COMBAT_G_CATEGORY => u.class_in(w)?.category() as i64,
            EE_COMBAT_G_ID => i64::from(u.id()),
            EE_COMBAT_G_HIT_POINTS => u.hit_points(),
            EE_COMBAT_G_VELOCITY => {
                let v: f32 = u.complex_fields().mVelocity;
                i64::from(v.to_bits())
            }
            EE_COMBAT_G_PLAYER => u.player_in(w).map_or(0, |p| p.handle() as i64),
            EE_COMBAT_G_AMMO_TYPE => u.class_in(w)?.unit_class().fields.mAmmoType as i64,
            EE_COMBAT_G_MAX_HIT_POINTS => u.stats()?.max_hit_points(),
            _ => i64::from(u.active_group_handle() != 0),
        })
    })
}

#[cfg(test)]
fn view_read(_code: i32, _unit: u64) -> Option<i64> {
    None
}

/// The plain reads and stores with arguments over the world views (the units behaviour lane, round 1: they were
/// the combat goals' host's (`GoalOp`) cases): the location, the tiles, the attackers' count, the players' reads and attack count,
/// the class's flare flag, the heal's clock, the save's version flags. None for another operation.
#[cfg(not(test))]
fn view_op(code: i32, unit: u64, a: &mut EeCombatGoalArgs) -> Option<i64> {
    use crate::combat::goal_attack::{
        EE_COMBAT_G_ATTACKER_FLAGS, EE_COMBAT_G_CAN_BE_ATTACKED, EE_COMBAT_G_HUMAN, EE_COMBAT_G_NUM_ATTACKERS,
        EE_COMBAT_G_PLAYER_ATTACK, EE_COMBAT_G_PLAYER_READ, EE_COMBAT_G_PRIEST, EE_COMBAT_G_PROJECTILE,
        EE_COMBAT_G_TILE,
    };
    use crate::combat::goal_dispatch::EE_COMBAT_G_SAVE_FLAGS;
    use crate::combat::goal_heal::EE_COMBAT_G_HEAL_ENV;
    use crate::combat::world_views::write_unit;
    use crate::world::WorldView;
    if let Some(r) = capture_op(code, unit, a) {
        return Some(r);
    }
    if code == EE_COMBAT_G_SAVE_FLAGS {
        let (major, minor) = (a[0] as u32, a[1] as u32);
        return Some(
            i64::from(crate::units::build::save_has_live_state(major, minor))
                | i64::from(major > 0 || minor >= SAVE_GOAL_GHOSTS) << 1,
        );
    }
    if !matches!(
        code,
        EE_COMBAT_G_UNIT_LOCATION
            | EE_COMBAT_G_TILE
            | EE_COMBAT_G_NUM_ATTACKERS
            | EE_COMBAT_G_PLAYER_READ
            | EE_COMBAT_G_PLAYER_ATTACK
            | EE_COMBAT_G_CAN_BE_ATTACKED
            | EE_COMBAT_G_HEAL_ENV
            | EE_COMBAT_G_ATTACKER_FLAGS
    ) {
        return None;
    }
    if code == EE_COMBAT_G_ATTACKER_FLAGS && unit == 0 {
        return Some(0);
    }
    if code == EE_COMBAT_G_HEAL_ENV {
        return crate::combat::world_views::read_world(|w| {
            let wv = WorldView::from_world(w)?;
            a[0] = i64::from(wv.in_cinematic());
            a[1] = wv.tick_ms();
            Some(0)
        });
    }
    if code == EE_COMBAT_G_PLAYER_READ {
        return crate::combat::world_views::read_player(unit, |p| {
            if a[0] == 1 {
                p.saved.mEnemies.get(a[1] as usize).map_or(0, |&v| v as u64) as i64
            } else {
                p.rts.mPlayerID as i64
            }
        });
    }
    if code == EE_COMBAT_G_NUM_ATTACKERS {
        return write_unit(unit, |u| {
            let cx = &mut u.complex;
            cx.mNumAttackers = (cx.mNumAttackers as i64).wrapping_add(a[0]) as _;
            cx.mNumAttackers as i64
        });
    }
    match code {
        EE_COMBAT_G_UNIT_LOCATION => {
            let l = read_world(|w| crate::world::UnitView::from_world_handle(w, unit).map(|u| u.location_in(w)))?;
            a[0] = i64::from(l[0].to_bits());
            a[1] = i64::from(l[1].to_bits());
            a[2] = i64::from(l[2].to_bits());
            Some(0)
        }
        EE_COMBAT_G_TILE => {
            let (x, y) = read_world(|w| crate::world::UnitView::from_world_handle(w, unit).map(|u| u.tile_xy()))?;
            a[0] = x;
            a[1] = y;
            a[2] = x;
            a[3] = y;
            Some(0)
        }
        EE_COMBAT_G_ATTACKER_FLAGS => {
            let (player, projectile, priest) = read_world(|w| {
                let u = crate::world::UnitView::from_world_handle(w, unit)?;
                let player = u.player_in(w).map_or(0, |p| p.handle());
                let class = u.class_in(w)?;
                let projectile = class.unit_class().fields.mIsProjectile;
                let priest = matches!(class.category(), 0xd | 0xe | 0x1a | 0x1e);
                Some((player, projectile, priest))
            })?;
            // IsHuman calls through the unit utilities host after the World borrow ends.
            let human = crate::units::uu::UuHost::is_human(&mut crate::units::uu_host::Game, player);
            Some(
                if human { EE_COMBAT_G_HUMAN } else { 0 }
                    | if projectile { EE_COMBAT_G_PROJECTILE } else { 0 }
                    | if priest { EE_COMBAT_G_PRIEST } else { 0 },
            )
        }
        EE_COMBAT_G_CAN_BE_ATTACKED => {
            let flare = read_world(|w| {
                Some(crate::world::UnitView::from_world_handle(w, unit)?.class_in(w)?.unit_class().fields.mIsFlare)
            })?;
            Some(i64::from(!flare))
        }
        _ => {
            // the attacker's player's attack count and combat state
            let pid = read_world(|w| Some(crate::world::UnitView::from_world_handle(w, unit)?.player_in(w)?.handle()))?;
            crate::units::rec::with_player_mut(pid, |pl| {
                let attacks = pl.fields.mNumAttacks;
                if a[0] == 1 {
                    if attacks == 0 {
                        pl.saved.mCombatState = 2;
                    }
                    pl.fields.mNumAttacks = attacks.wrapping_add(1);
                } else if a[0] == -1 {
                    pl.fields.mNumAttacks = attacks.wrapping_sub(1);
                    if pl.fields.mNumAttacks == 0 {
                        pl.saved.mCombatState = 1;
                    }
                } else {
                    if attacks == 0 && a[1] == 0 {
                        pl.saved.mCombatState = 2;
                    }
                    pl.fields.mNumAttacks = attacks.wrapping_add(1);
                }
            });
            Some(0)
        }
    }
}

/// The goal host's projectile test and its TEST ONLY records (the units' behaviour lane, round 2; they were
/// EEUGRust.cpp `GoalOp`'s cases): the class's projectile class set, the CBGO record of a goal
/// call (`EECombatCaptureGoal`) and the CBSO record of a heal's work (`EECombatCaptureHealWork`), folded by
/// capture_fold.rs.
#[cfg(not(test))]
fn capture_op(code: i32, unit: u64, a: &mut EeCombatGoalArgs) -> Option<i64> {
    use crate::combat::capture_fold::{fold as fold_bytes, EE_COMBAT_FOLD_GOAL_OBJECTS, EE_COMBAT_FOLD_SHOTS};
    use crate::combat::goal_dispatch::{EE_COMBAT_G_CAPTURE, EE_COMBAT_G_PROJECTILE_CLASS};
    use crate::combat::goal_heal::EE_COMBAT_G_CAPTURE_HEAL_WORK;
    /// `EE_COMBAT_SO_HEAL_WORK`
    const SO_HEAL_WORK: u32 = 6;
    if !matches!(code, EE_COMBAT_G_PROJECTILE_CLASS | EE_COMBAT_G_CAPTURE | EE_COMBAT_G_CAPTURE_HEAL_WORK) {
        return None;
    }
    let fold = |which: crate::combat::capture_fold::Batch, words: &[u32]| {
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        fold_bytes(which, &bytes);
    };
    match code {
        EE_COMBAT_G_PROJECTILE_CLASS => read_world(|w| {
            let class = crate::world::UnitView::from_world_handle(w, unit)?.class_in(w)?;
            Some(i64::from(class.unit_class().links.mProjectileClass.and_then(|id| w.class(id)).is_some()))
        }),
        EE_COMBAT_G_CAPTURE => {
            let (unit_id, other_id) = read_world(|w| {
                let id_in = |h: u64| {
                    crate::combat::world_views::unit_id_in(w, h)
                        .and_then(|id| w.units().get(id))
                        .map_or(0, |u| u.rts.mUnitID)
                };
                (id_in(unit), id_in(a[2] as u64))
            });
            let words = [
                a[0] as u32,
                a[1] as u32,
                unit_id,
                other_id,
                a[3] as u32,
                a[4] as u32,
                a[5] as u32,
                a[6] as u32,
                a[7] as u32,
                (a[7] as u64 >> 32) as u32,
            ];
            fold(EE_COMBAT_FOLD_GOAL_OBJECTS, &words);
            Some(0)
        }
        _ => {
            let (unit_id, target_id, target_hp) = read_world(|w| {
                let unit_id = crate::combat::world_views::unit_id_in(w, unit)
                    .and_then(|id| w.units().get(id))
                    .map_or(0, |u| u.rts.mUnitID);
                let (tid, thp) = crate::combat::world_views::unit_id_in(w, a[0] as u64)
                    .and_then(|id| w.units().get(id))
                    .map_or((0, 0), |u| (u.rts.mUnitID, u.unit.mHitPoints as u32));
                (unit_id, tid, thp)
            });
            let words = [SO_HEAL_WORK, unit_id, target_id, target_hp, a[1] as u32];
            fold(EE_COMBAT_FOLD_SHOTS, &words);
            Some(0)
        }
    }
}

#[cfg(test)]
fn view_op(_code: i32, _unit: u64, _args: &mut EeCombatGoalArgs) -> Option<i64> {
    None
}

/// `EESaveHasGoalGhosts`' first version (0.275)
#[cfg(not(test))]
const SAVE_GOAL_GHOSTS: u32 = 275;

impl TableHost<'_> {
    /// the combat goals' host's (`GoalOp`) last compound and record cases (the units' lane, round 14): `TELL_GROUP` (the unit's
    /// active group told the point `a[0..3]`'s bits; 0 without a group, else 1) and `PATH_ATTEMPTS` (the goal's
    /// `mPathAttempts`). None for another operation.
    #[cfg(not(test))]
    fn group_op(&mut self, code: i32, unit: u64, a: &mut EeCombatGoalArgs) -> Option<i64> {
        match code {
            EE_COMBAT_G_TELL_GROUP => {
                let grouped = crate::combat::world_views::read_unit(unit, |u| u.complex.mActiveGroup.is_some())?;
                if !grouped {
                    return Some(0);
                }
                let mut io = EeCombatGoalIo::default();
                for (f, v) in io.f.iter_mut().zip(a.iter()).take(3) {
                    *f = f32::from_bits(*v as u32);
                }
                self.call(crate::units::goal_split::EE_UNITS_GOAL_HOST_X_TELL_GROUP, unit, 0, &mut io);
                Some(1)
            }
            crate::combat::goal_dispatch::EE_COMBAT_G_PATH_ATTEMPTS => {
                Some(i64::from(crate::units::goal_obj::goal_path_attempts(unit)))
            }
            _ => None,
        }
    }

    #[cfg(test)]
    fn group_op(&mut self, _code: i32, _unit: u64, _a: &mut EeCombatGoalArgs) -> Option<i64> {
        None
    }

    /// The operations the goals' common host answers (the units' `GoalOp`): the typed file calls, the references,
    /// the action started, the unit and ghost found, the hit points set. None for another.
    fn common_op(&mut self, code: i32, unit: u64, a: &mut EeCombatGoalArgs) -> Option<i64> {
        use crate::combat::goal_attack::{
            EE_COMBAT_G_DEREFERENCE, EE_COMBAT_G_FIND_GHOST, EE_COMBAT_G_FIND_UNIT, EE_COMBAT_G_READ_BOOL,
            EE_COMBAT_G_READ_I32, EE_COMBAT_G_READ_U32, EE_COMBAT_G_REFERENCE, EE_COMBAT_G_WRITE_BOOL,
            EE_COMBAT_G_WRITE_I32, EE_COMBAT_G_WRITE_U32,
        };
        use crate::combat::goal_heal::EE_COMBAT_G_SET_HIT_POINTS;
        use crate::units::rust_goal as g;
        let mut io = EeCombatGoalIo::default();
        // the typed file calls: GoalOp's kind 0 u32, 1 i32, 2 bool, 3 float bits, the value in i[1]
        let kind = match code {
            EE_COMBAT_G_WRITE_U32 | EE_COMBAT_G_READ_U32 => Some(0),
            EE_COMBAT_G_WRITE_I32 | EE_COMBAT_G_READ_I32 => Some(1),
            EE_COMBAT_G_WRITE_BOOL | EE_COMBAT_G_READ_BOOL => Some(2),
            EE_COMBAT_G_WRITE_F32 | EE_COMBAT_G_READ_F32 => Some(3),
            _ => None,
        };
        if let Some(kind) = kind {
            // GE3DPoint's Save and Load: 4 on a closed file
            if kind == 3 && self.call(g::EE_UNITS_GOAL_HOST_FILE_OPEN, 0, 0, &mut io) == 0 {
                return Some(4);
            }
            io.i[0] = kind;
            io.i[1] = a[0];
            let write = matches!(
                code,
                EE_COMBAT_G_WRITE_U32 | EE_COMBAT_G_WRITE_I32 | EE_COMBAT_G_WRITE_BOOL | EE_COMBAT_G_WRITE_F32
            );
            if write {
                return Some(self.call(g::EE_UNITS_GOAL_HOST_WRITE, 0, 0, &mut io));
            }
            let r = self.call(g::EE_UNITS_GOAL_HOST_READ, 0, 0, &mut io);
            a[0] = io.i[1];
            return Some(r);
        }
        match code {
            // EECombatAttackPosition(firing a[1], unit, target a[0], the point of a[2..5]'s bits): the point's bits
            // back in a[0..3] (was the combat goals' host's case)
            #[cfg(not(test))]
            crate::combat::goal_attack::EE_COMBAT_G_POSITION => {
                let mut p = [f32::from_bits(a[2] as u32), f32::from_bits(a[3] as u32), f32::from_bits(a[4] as u32)];
                crate::combat::cg_query::cgq_attack_position(a[1] != 0, unit, a[0] as u64, &mut p);
                for (k, v) in p.iter().enumerate() {
                    a[k] = i64::from(v.to_bits());
                }
                return Some(0);
            }
            // EECombatCondition(kind a[0], unit, event a[1], target a[2], goal a[3], no class)
            #[cfg(not(test))]
            crate::combat::goal_dispatch::EE_COMBAT_G_EVALUATE => {
                let r = crate::combat::cg_goal::ee_units_cg_condition(
                    a[0] as i32,
                    unit,
                    a[1] as u32,
                    a[2] as u64,
                    a[3] as u64,
                    0,
                );
                return Some(i64::from(r));
            }
            _ => {}
        }
        let (op, ha, hb) = match code {
            EE_COMBAT_G_REFERENCE => (g::EE_UNITS_GOAL_HOST_REFERENCE, unit, 0),
            EE_COMBAT_G_DEREFERENCE => (g::EE_UNITS_GOAL_HOST_DEREFERENCE, unit, 0),
            // StartAction, then the class's ActionChanged (i[1] 0)
            EE_COMBAT_G_START_ACTION => (g::EE_UNITS_GOAL_HOST_START_ACTION, unit, 0),
            EE_COMBAT_G_FIND_UNIT => (g::EE_UNITS_GOAL_HOST_FIND_UNIT, a[0] as u64, u64::from(a[1] != 0)),
            EE_COMBAT_G_FIND_GHOST => (g::EE_UNITS_GOAL_HOST_FIND_GHOST, a[0] as u64, 0),
            EE_COMBAT_G_SET_HIT_POINTS => (g::EE_UNITS_GOAL_HOST_SET_HIT_POINTS, unit, 0),
            // EEGetAttackPart: the unit utilities' noted entry point
            crate::combat::goal_attack::EE_COMBAT_G_ATTACK_PART => {
                return Some(crate::units::uu_direct::attack_part(unit, a[0] as u64) as i64)
            }
            _ => return None,
        };
        io.i[0] = a[0];
        Some(self.call(op, ha, hb, &mut io))
    }
}

impl GoalHost for TableHost<'_> {
    fn op(&mut self, code: i32, unit: u64, args: &mut EeCombatGoalArgs) -> i64 {
        if let Some(r) = view_read(code, unit) {
            return r;
        }
        if let Some(r) = view_op(code, unit, args) {
            return r;
        }
        if let Some(r) = self.common_op(code, unit, args) {
            return r;
        }
        if let Some(r) = self.group_op(code, unit, args) {
            return r;
        }
        let mut io = EeCombatGoalIo { i: *args, ..Default::default() };
        let r = self.call(code, unit, 0, &mut io);
        *args = io.i;
        r
    }
    fn op_ab(&mut self, code: i32, a: u64, b: u64, args: &mut EeCombatGoalArgs) -> i64 {
        let mut io = EeCombatGoalIo { i: *args, ..Default::default() };
        let r = self.call(code, a, b, &mut io);
        *args = io.i;
        r
    }
    fn class_name(&mut self, unit: u64) -> String {
        crate::combat::world_views::read_world(|w| {
            let u = w.units().get_by_handle(unit)?;
            let cls = w.unit_classes().get(u.unit.mUnitClass?)?;
            Some(cls.name_str().to_owned())
        })
        .unwrap_or_default()
    }
}

// ---- the records

/// An attack-ground goal: `mTarget`, the point attacked (float bits).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroundGoal {
    pub target: [u32; 3],
}

fn bits(p: [f32; 3]) -> [u32; 3] {
    [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]
}

/// The attack-ground goal's target point (float bits; 0 for a goal without a record).
pub fn ground_target_bits(goal: u64) -> [u32; 3] {
    ground_of(goal).target
}

/// Reads the goal-kind state of `goal` from `w`.
pub(crate) fn goal_kind_in(w: &crate::World, goal: u64) -> Option<&GoalKind> {
    w.goals().kind_state(goal)
}

/// Runs `f` with the goal-kind state of `goal` under a single [`crate::World`] read lock.
pub(crate) fn with_goal_kind<R>(goal: u64, f: impl FnOnce(Option<&GoalKind>) -> R) -> R {
    read_world(|w| f(goal_kind_in(w, goal)))
}

/// Sets the goal-kind state of `goal` under a single [`crate::World`] write lock.
pub(crate) fn set_goal_kind(goal: u64, kind: GoalKind) {
    write_world(|w| w.goals_mut().set_kind_state(goal, kind));
}

fn ground_of(goal: u64) -> GroundGoal {
    with_goal_kind(goal, |k| match k {
        Some(GoalKind::AttackGround(x)) => *x,
        _ => GroundGoal::default(),
    })
}

// ---- the attack-ground goal's bodies

/// `EEUGAttackGround::GetDestination(inUnit, outLocation)`: where the unit stands when it can reach the target's tile,
/// else the target; the unit's group told. Returns the location's bits.
pub fn ground_destination<H: GoalHost>(h: &mut H, goal: u64, unit: u64) -> [u32; 3] {
    let target = ground_of(goal).target;
    let y = ee_base::math::um::floor(f32::from_bits(target[1]));
    let x = ee_base::math::um::floor(f32::from_bits(target[0]));
    let mut args = [0i64; 8];
    args[0] = i64::from(x);
    args[1] = i64::from(y);
    let out = if h.op(EE_COMBAT_G_CAN_REACH_TILE, unit, &mut args) != 0 {
        let mut a = [0i64; 8];
        h.op(EE_COMBAT_G_UNIT_LOCATION, unit, &mut a);
        [a[0] as u32, a[1] as u32, a[2] as u32]
    } else {
        target
    };
    let mut a = [0i64; 8];
    for (slot, b) in a.iter_mut().zip(out) {
        *slot = i64::from(b);
    }
    h.op(EE_COMBAT_G_TELL_GROUP, unit, &mut a);
    out
}

/// `EEUGAttackGround::GetOutOfSynchChecksum`'s own part: the target's coordinates' raw bits summed (`long`s).
pub fn ground_checksum(goal: u64) -> i32 {
    let t = ground_of(goal).target;
    (t[2] as i32).wrapping_add((t[0] as i32).wrapping_add(t[1] as i32))
}

/// `Save`'s own part after the base goal's: the target point (`GE3DPoint::Save`: x, y, z as floats, the first error).
pub fn ground_save<H: GoalHost>(h: &mut H, goal: u64) -> i32 {
    let t = ground_of(goal).target;
    let mut result = 0;
    for b in t {
        let mut args = [0i64; 8];
        args[0] = i64::from(b);
        result = h.op(EE_COMBAT_G_WRITE_F32, 0, &mut args) as i32;
        if result != 0 {
            break;
        }
    }
    result
}

/// `Load`'s own part after the base goal's: the target point (`GE3DPoint::Load`: each coordinate read in place, the
/// first error stops; the ones read are kept).
pub fn ground_load<H: GoalHost>(h: &mut H, goal: u64) -> i32 {
    let mut t = ground_of(goal).target;
    let mut result = 0;
    for slot in t.iter_mut() {
        let mut args = [0i64; 8];
        args[0] = i64::from(*slot);
        result = h.op(EE_COMBAT_G_READ_F32, 0, &mut args) as i32;
        *slot = args[0] as u32;
        if result != 0 {
            break;
        }
    }
    set_goal_kind(goal, GoalKind::AttackGround(GroundGoal { target: t }));
    result
}

// ---- the C ABI (the accessors' reads; the bodies are goal_dispatch.rs's)

/// The attack-ground goal's target into `out` (0, 0, 0 for a goal without a record).
pub fn ee_combat_ground_target(goal: u64, out: &mut [f32; 3]) {
    let t = ground_of(goal).target;
    *out = [f32::from_bits(t[0]), f32::from_bits(t[1]), f32::from_bits(t[2])];
}

/// The attack-ground goal's target point by value (`GetGroundTarget()`).
pub fn ee_combat_ground_target_point(goal: u64) -> ee_base::math::types::Ge3DPoint {
    let t = ground_of(goal).target;
    ee_base::math::types::Ge3DPoint { x: f32::from_bits(t[0]), y: f32::from_bits(t[1]), z: f32::from_bits(t[2]) }
}

/// A new attack-ground goal's record (its target point).
pub fn ground_create(goal: u64, point: [f32; 3]) {
    set_goal_kind(goal, GoalKind::AttackGround(GroundGoal { target: bits(point) }));
}

/// The goal object goes: its record with it (any kind).
pub fn goal_drop(goal: u64) {
    write_world(|w| w.goals_mut().clear_kind_state(goal));
}

#[cfg(test)]
#[path = "goal_objects_tests.rs"]
mod tests;
