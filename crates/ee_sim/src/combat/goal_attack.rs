//! The attack-unit goal whole in Rust (R5b.2, the twelfth round; was `EEUGAttackUnit` 0x21d2f4..0x21e0c1): its state a
//! record by goal object (goal_objects.rs's table), its bodies over the goals' host (goal_objects.rs's `GoalHost`): the
//! constructor's and destructor's attacker counts and references, `SetTarget`, `RetargetGatePart`, `ReplaceUnit`,
//! `GetDestination`, `Suits`, the checksum part, `Save` and `Load` after the base goal's, `RepairPointers`. The trigger
//! test and the step are goals.rs's; the C++ formats the debug and out-of-synch texts.
//!
//! Units are handles (the `EEUnit*`'s address, 0 for none). Between `Load` and `RepairPointers` the target and attacker
//! hold the saved ids (`USavedID`: the id in the pointer's place), as the original's members did.

use super::goal_objects::{load_point, save_point};
use crate::combat::goal_objects::{goal_drop, set_goal_kind, GoalHost};
use crate::units::goal_obj::GoalFile;
use crate::world::goal::GoalKind;

/// `kUnitFamilyAnimal` (0x11), `kUnitCategoryGate` (0x19; ee/EEUnitClassIDs.h), the off-map tile.
const FAMILY_ANIMAL: u32 = 0x11;
const CATEGORY_GATE: u32 = 0x19;
const OFF_MAP: i32 = -10000;
const NO_ID: u32 = 0xffff_ffff;

/// An attack-unit goal's own state (the original's members).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeCombatAttackGoal {
    /// `mLocation`: the goal's destination (float bits)
    pub location: [u32; 3],
    /// `mAttacker`, `mTarget` (handles; the saved ids between Load and RepairPointers)
    pub attacker: u64,
    pub target: u64,
    /// `mTargetTileX`, `mTargetTileY`: the target's last known tile
    pub tile: [i32; 2],
    /// `mSidestepCount`
    pub sidestep: u32,
    /// `mIsConvert`
    pub convert: u8,
}

pub(crate) fn attack_of_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, goal: u64) -> EeCombatAttackGoal {
    crate::combat::goal_objects::with_goal_kind_for(owner, goal, |k| match k {
        Some(GoalKind::AttackUnit(a)) => *a,
        _ => EeCombatAttackGoal::default(),
    })
}

pub fn attack_of(goal: u64) -> EeCombatAttackGoal {
    attack_of_for(None, goal)
}

pub(crate) fn put(goal: u64, a: EeCombatAttackGoal) {
    set_goal_kind(goal, GoalKind::AttackUnit(a));
}

/// `EEUGAttackUnit(inAttacker, inTarget, inArg3, inIsConvert)`'s body after the base goal: the AI attacker count on a
/// mapped target, a multi-part target's attack part (not for a priest), the target referenced and its tile, the goal's
/// location the original target's tile centre, the attacker's player's attack (not on an animal).
pub fn create<H: GoalHost>(h: &mut H, goal: u64, attacker: u64, target: u64, convert: bool) {
    let mut a = EeCombatAttackGoal { attacker, convert: u8::from(convert), ..Default::default() };
    let mut chosen = target;
    if h.on_tile(target) {
        let complex = h.complex(target);
        if attacker != 0 {
            let flags = h.attacker(attacker);
            if !flags.human && !flags.projectile {
                h.add_attacker(complex);
            }
        }
        // (the original reads the attacker's class unchecked here)
        if h.linked_parts(complex) == 1 && !h.attacker(attacker).priest {
            chosen = h.attack_part(attacker, complex);
        }
    }
    a.target = chosen;
    if chosen != 0 {
        h.reference(chosen);
        a.tile = h.tile(chosen);
    } else {
        a.tile = [OFF_MAP, OFF_MAP];
    }
    let t = h.tile(target);
    a.location = [(t[0] as f32 + 0.5).to_bits(), (t[1] as f32 + 0.5).to_bits(), 0.0f32.to_bits()];
    if attacker != 0 && chosen != 0 && h.family(chosen) != FAMILY_ANIMAL {
        h.begin_attack(attacker, false);
    }
    a.sidestep = 0;
    put(goal, a);
}

/// The empty goal of the load (`EEUGAttackUnit(inArg)`: no target, no sidestep; the rest as the load reads it).
pub fn create_empty(goal: u64) {
    put(goal, EeCombatAttackGoal::default());
}

/// `~EEUGAttackUnit`: the player's attack ended (not on an animal), the AI attacker count, the target released. The
/// record goes.
pub fn destroy<H: GoalHost>(h: &mut H, goal: u64) {
    let a = attack_of(goal);
    if a.attacker != 0 && a.target != 0 && h.family(a.target) != FAMILY_ANIMAL {
        h.end_attack(a.attacker);
    }
    if a.target != 0 {
        if a.attacker != 0 {
            let flags = h.attacker(a.attacker);
            if !flags.human {
                let complex = h.complex(a.target);
                if complex != 0 && !flags.projectile && h.attackers(complex) > 0 {
                    h.remove_attacker(complex);
                }
            }
        }
        h.dereference(a.target);
    }
    goal_drop(goal);
}

/// `SetTarget(inTarget)`: the reference moved, the target's tile (-10000 without one).
pub fn set_target<H: GoalHost>(h: &mut H, goal: u64, target: u64) {
    let mut a = attack_of(goal);
    if a.target != 0 {
        h.dereference(a.target);
    }
    a.target = target;
    if target != 0 {
        h.verify_target(a.attacker, target);
        h.reference(target);
        a.tile = h.tile(target);
    } else {
        a.tile = [OFF_MAP, OFF_MAP];
    }
    put(goal, a);
}

/// `RetargetGatePart`: a gate target becomes the part `EEGetAttackPart` gives.
pub fn retarget_gate_part<H: GoalHost>(h: &mut H, goal: u64) {
    let a = attack_of(goal);
    if h.category(a.target) == CATEGORY_GATE {
        let complex = h.complex(a.target);
        let part = h.attack_part(a.attacker, complex);
        set_target(h, goal, part);
    }
}

/// `UpdateTargetTile`: the target's tile now.
pub fn update_target_tile<H: GoalHost>(h: &mut H, goal: u64) {
    let mut a = attack_of(goal);
    a.tile = h.tile(a.target);
    put(goal, a);
}

/// `ReplaceUnit(old, new)`: the attacker, or a target whose complex unit is the old unit (the reference moved).
pub fn replace_unit<H: GoalHost>(h: &mut H, goal: u64, old: u64, new: u64) {
    let mut a = attack_of(goal);
    if old == a.attacker {
        a.attacker = new;
    } else if a.target != 0 {
        let complex = h.complex(a.target);
        if complex != 0 && complex == old {
            h.dereference(a.target);
            a.target = new;
            h.reference(new);
        }
    } else {
        return;
    }
    put(goal, a);
}

/// `GetDestination(inUnit, out)`: a lead position on a moving target, else a firing position (both for the goal's
/// attacker) on the caller's point `inout` (the positions may leave parts of it); kept as the goal's location with the
/// target's tile; the unit's group told. Returns the point's bits.
pub fn destination<H: GoalHost>(h: &mut H, goal: u64, unit: u64, inout: [u32; 3]) -> [u32; 3] {
    let a = attack_of(goal);
    let complex = h.complex(a.target);
    let moving = complex != 0 && h.velocity(complex) > 0.0;
    let mut point = inout.map(f32::from_bits);
    h.attack_position(a.attacker, a.target, !moving, &mut point);
    let out = point.map(f32::to_bits);
    let mut a = attack_of(goal);
    a.location = out;
    put(goal, a);
    update_target_tile(h, goal);
    h.tell_group(unit, out);
    out
}

/// `Suits(inUnit)`: the target is another player's, an enemy of the unit's player, and (with an ammunition type) can
/// be attacked and is damaged by it (`EEDamageFactor` of its family).
pub fn suits<H: GoalHost>(h: &mut H, goal: u64, unit: u64) -> bool {
    let a = attack_of(goal);
    if a.target == 0 {
        return false;
    }
    let (own, other) = (h.player(unit), h.player(a.target));
    if other == own {
        return false;
    }
    let other_id = h.player_id(other);
    if !h.is_enemy(own, other_id) {
        return false;
    }
    let kind = h.ammo_type(unit);
    if kind < 0 {
        return true;
    }
    h.can_damage(a.target, kind)
}

/// The checksum's own part: the location's raw bits, the attacker's and target's ids, the target's last tile.
pub fn checksum<H: GoalHost>(h: &mut H, goal: u64) -> i32 {
    let a = attack_of(goal);
    let mut sum = 0i32;
    for b in a.location {
        sum = sum.wrapping_add(b as i32);
    }
    if a.attacker != 0 {
        sum = sum.wrapping_add(h.unit_id(a.attacker) as i32);
    }
    if a.target != 0 {
        sum = sum.wrapping_add(h.unit_id(a.target) as i32);
    }
    sum.wrapping_add(a.tile[0].wrapping_add(a.tile[1]))
}

/// `Save`'s own part after the base goal's: the target's id while the goal holds it (alive, or dying with the goal
/// ghosts' format `ghosts`), else -1; the attacker's id or -1; the target's last tile; the convert flag; with the live
/// state (`live`), the destination and the sidestep count. The first error is answered.
pub fn save<H: GoalHost>(h: &mut H, goal: u64, live: bool, ghosts: bool) -> i32 {
    let a = attack_of(goal);
    let held = a.target != 0 && (h.hit_points(a.target) > 0 || ghosts);
    let id = if held { h.unit_id(a.target) } else { NO_ID };
    let mut r = h.file().write_u32(id);
    if r != 0 {
        return r;
    }
    let id = if a.attacker != 0 { h.unit_id(a.attacker) } else { NO_ID };
    r = h.file().write_u32(id);
    if r != 0 {
        return r;
    }
    let mut file = h.file();
    for coord in a.tile {
        r = file.write_i32(coord);
        if r != 0 {
            return r;
        }
    }
    r = file.write_bool(a.convert != 0);
    if r == 0 && live {
        r = save_point(&mut file, a.location);
        if r == 0 {
            r = file.write_u32(a.sidestep);
        }
    }
    r
}

/// `Load`'s own part after the base goal's (version `major`.`minor`): the target's and attacker's saved ids, the
/// target's last tile, the convert flag (from 0.238), with the live state the destination and the sidestep count. A
/// failed read keeps what was read before it; the first error is answered.
pub fn load<H: GoalHost>(h: &mut H, goal: u64, major: u32, minor: u32, live: bool) -> i32 {
    let mut a = attack_of(goal);
    let finish = |a: EeCombatAttackGoal, r: i32| {
        put(goal, a);
        r
    };
    let mut file = h.file();
    let mut id = 0;
    let r = file.read_u32(&mut id);
    if r != 0 {
        return finish(a, r);
    }
    a.target = u64::from(id);
    let r = file.read_u32(&mut id);
    if r != 0 {
        return finish(a, r);
    }
    a.attacker = u64::from(id);
    for coord in &mut a.tile {
        let r = file.read_i32(coord);
        if r != 0 {
            return finish(a, r);
        }
    }
    let mut r = 0;
    if major == 0 && minor < 0xee {
        a.convert = 0;
    } else {
        let mut convert = a.convert != 0;
        r = file.read_bool(&mut convert);
        a.convert = u8::from(convert);
    }
    if r == 0 && live {
        r = load_point(&mut file, &mut a.location);
        if r == 0 {
            r = file.read_u32(&mut a.sidestep);
        }
    }
    finish(a, r)
}

/// `RepairPointers`: the saved ids back to units (the target out of the world a ghost the goal held), the target
/// referenced, its tile when none was saved, the attacker's player's attack counted as the running game counts it
/// (`live`: the save has the live state). 3 and both cleared when the target is gone.
pub fn repair<H: GoalHost>(h: &mut H, goal: u64, live: bool) -> i32 {
    let mut a = attack_of(goal);
    let mut result = 3;
    let target_id = a.target as u32;
    if target_id != NO_ID {
        let target = h.restore_target(target_id);
        a.target = target;
        if target != 0 {
            h.reference(target);
            result = 0;
            if a.tile == [0, 0] {
                a.tile = h.tile(target);
            }
            let attacker_id = a.attacker as u32;
            if attacker_id != NO_ID {
                a.attacker = h.find_unit(attacker_id, true);
                if a.attacker != 0 {
                    if !live || h.family(target) != FAMILY_ANIMAL {
                        h.begin_attack(a.attacker, live);
                    }
                    result = 0;
                }
            } else {
                a.attacker = 0;
            }
        } else {
            a.attacker = 0;
        }
    } else {
        a.target = 0;
        a.attacker = 0;
    }
    put(goal, a);
    result
}

// ---- the C ABI (the record's fields for the accessors; the bodies are goal_dispatch.rs's)

/// The record of the goal replaced by `*value` (the C++'s writes of single fields: the attacker, the location, the
/// sidestep count).
pub fn ee_combat_attack_set(goal: u64, value: &EeCombatAttackGoal) {
    put(goal, *value);
}

/// The attack goal's record by value (`EEUnitGoal::Attack()`).
pub fn ee_combat_attack_of(goal: u64) -> EeCombatAttackGoal {
    attack_of(goal)
}

pub fn set_attacker(goal: u64, attacker: u64) {
    let mut r = attack_of(goal);
    r.attacker = attacker;
    put(goal, r);
}

/// A completed detour also charges eight attempts to the path goal.
#[derive(Clone, Copy)]
pub enum Sidestep {
    Reset,
    Blocked,
    Completed { path: u64 },
}

impl Sidestep {
    #[cfg(not(test))]
    pub(crate) fn apply_for(self, owner: Option<&dyn crate::world::game_hooks::GameWorld>, attack: u64) {
        super::world_views::update_or_global(owner, |world| self.apply_in(world, attack));
    }

    #[cfg(not(test))]
    pub(crate) fn apply(self, attack: u64) {
        self.apply_for(None, attack);
    }

    pub(crate) fn apply_in(self, world: &mut crate::World, attack: u64) {
        // Resolve the attack after charging the path. The handles can alias.
        if let Self::Completed { path } = self {
            crate::units::goal_obj::goal_add_path_attempts_in(world, path, 8);
        }
        let goals = world.goals_mut();
        let mut state = match goals.kind_state(attack) {
            Some(GoalKind::AttackUnit(r)) => *r,
            _ => EeCombatAttackGoal::default(),
        };
        state.sidestep = match self {
            Self::Reset => 0,
            Self::Blocked => 1,
            Self::Completed { .. } => state.sidestep.wrapping_add(1),
        };
        goals.set_kind_state(attack, GoalKind::AttackUnit(state));
    }
}

#[cfg(test)]
#[path = "goal_attack_tests.rs"]
mod tests;
