//! Unit and combat goals share a single set of typed requests.

use crate::combat::goal_attack::{self as attack, attack_of};
use crate::combat::goal_heal::{self as heal, heal_of, ACTION_TURN_TO_FACE_HEALEE, GOAL_HEAL_UNIT};
use crate::combat::goal_objects::{
    goal_drop, ground_checksum, ground_create, ground_destination, ground_load, ground_save, ground_target_bits,
    EeCombatGoalIo, EeCombatGoalTable, GoalCapture, GoalHost, TableHost, ACTION_CHECK_RANGE,
};
use crate::units::rust_goal::GoalAction;

/// `kGoalAttackUnit`, `kGoalAttackGround`.
pub const GOAL_ATTACK_UNIT: u8 = 2;
pub const GOAL_ATTACK_GROUND: u8 = 3;
use crate::combat::goals::CombatGoal;

fn bits_of(p: [f32; 3]) -> [u32; 3] {
    [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]
}

fn floats(p: [u32; 3]) -> [f32; 3] {
    [f32::from_bits(p[0]), f32::from_bits(p[1]), f32::from_bits(p[2])]
}

fn append<H: GoalHost + ?Sized>(h: &mut TextHost<'_, H>, text: &str) {
    (h.append)(text);
}

/// The texts' sink and the reads they make.
struct TextHost<'a, H: GoalHost + ?Sized> {
    host: &'a mut H,
    append: &'a mut dyn FnMut(&str),
}

impl<H: GoalHost + ?Sized> TextHost<'_, H> {
    fn id(&mut self, unit: u64) -> u32 {
        self.host.text_id(unit)
    }
    fn name(&mut self, unit: u64) -> String {
        self.host.class_name(unit)
    }
    fn tile(&mut self, unit: u64) -> (i32, i32) {
        self.host.text_tile(unit)
    }
    fn hit_points(&mut self, unit: u64) -> i32 {
        self.host.text_health(unit)
    }
}

/// The ground goal's texts: the out-of-synch dump, the debug line and text.
fn ground_text<H: GoalHost + ?Sized>(op: GoalAction, goal: u64, h: &mut TextHost<'_, H>) {
    let t = floats(ground_target_bits(goal));
    let text = match op {
        GoalAction::Dump => format!(
            "OUT OF SYNCH DUMP:  Attack Ground Location({:6.6}, {:6.6}, {:6.6})\n",
            f64::from(t[0]),
            f64::from(t[1]),
            f64::from(t[2])
        ),
        GoalAction::DebugLine => format!(" attack grnd {:.2},{:.2}:", f64::from(t[0]), f64::from(t[1])),
        _ => format!("Attack Ground {:.2},{:.2}\n", f64::from(t[0]), f64::from(t[1])),
    };
    append(h, &text);
}

/// The attack goal's texts.
fn attack_text<H: GoalHost + ?Sized>(op: GoalAction, goal: u64, h: &mut TextHost<'_, H>) {
    let a = attack_of(goal);
    match op {
        GoalAction::Dump => {
            let l = floats(a.location);
            append(
                h,
                &format!(
                    "EEUGAttackUnit::DumpOOSInformation - The Actual Destination is ({:6.6}, {:6.6}, {:6.6})\n",
                    f64::from(l[0]),
                    f64::from(l[1]),
                    f64::from(l[2])
                ),
            );
            let (id, name) = (h.id(a.attacker), h.name(a.attacker));
            append(h, &format!("EEUGAttackUnit::DumpOOSInformation - The attacking unit #{id:08x} is a {name}\n"));
            let (id, name) =
                if a.target != 0 { (h.id(a.target), h.name(a.target)) } else { (0xffff_ffff, "???".to_string()) };
            append(h, &format!("EEUGAttackUnit::DumpOOSInformation - The target unit #{id:08x} is a {name}\n"));
            append(
                h,
                &format!(
                    "EEUGAttackUnit::DumpOOSInformation - The last known target X,Y({}, {})\n",
                    a.tile[0], a.tile[1]
                ),
            );
            append(h, &format!("EEUGAttackUnit::DumpOOSInformation - Is this a convert goal? {:2}\n", a.convert != 0));
        }
        GoalAction::DebugLine => {
            append(h, "attack");
            if a.target != 0 {
                let (id, hp) = (h.id(a.target), h.hit_points(a.target));
                append(h, &format!(" unit (uid {}, hp {}):", id & 0xff_ffff, hp));
            }
        }
        _ => {
            append(h, "Attack\n");
            if a.target == 0 {
                return;
            }
            let (name, tile, hp) = (h.name(a.target), h.tile(a.target), h.hit_points(a.target));
            let max = h.host.max_hit_points(a.target);
            append(
                h,
                &format!(
                    "Target Unit: {} at ({},{})\nTarget Health: {}/{} ({:.2}%)\n",
                    name,
                    tile.0,
                    tile.1,
                    hp,
                    max,
                    f64::from(hp as f32 / max as f32)
                ),
            );
        }
    }
}

/// The heal goal's texts: the out-of-synch dump (the base goal's that followed is empty), the debug line (the
/// location goal's: `EEUGLocation::GetDebugLine`, its auto-waypoint flag false) and text.
fn heal_text<H: GoalHost + ?Sized>(op: GoalAction, goal: u64, h: &mut TextHost<'_, H>) {
    let x = heal_of(goal);
    match op {
        GoalAction::Dump => {
            let id = if x.target != 0 { h.id(x.target) } else { 0xffff_ffff };
            append(
                h,
                &format!(
                    "OUT OF SYNCH DUMP:  EEUGHealUnit - Healee unit id is #{id:08x}
"
                ),
            );
            append(
                h,
                &format!(
                    "OUT OF SYNCH DUMP:  EEUGHealUnit - Elasped Time in Milliseconds {}
",
                    x.elapsed as i32
                ),
            );
        }
        GoalAction::DebugLine => {
            let l = floats(x.location);
            append(h, &format!("loc {:.2},{:.2},{:.2}: auto(0)", f64::from(l[0]), f64::from(l[1]), f64::from(l[2])));
        }
        _ => {
            append(
                h, "Heal
",
            );
            if x.target == 0 {
                return;
            }
            let (name, tile, hp) = (h.name(x.target), h.tile(x.target), h.hit_points(x.target));
            let max = h.host.max_hit_points(x.target);
            append(
                h,
                &format!(
                    "Target Unit: {} at ({},{})
Target Health: {}/{} ({:.2}%)
",
                    name,
                    tile.0,
                    tile.1,
                    hp,
                    max,
                    f64::from(100.0f32 * hp as f32 / max as f32)
                ),
            );
        }
    }
}

/// One operation of a heal goal (see [`body`]).
#[allow(clippy::too_many_arguments)]
fn heal_body<H: GoalHost>(
    op: GoalAction,
    goal: u64,
    a: u64,
    b: u64,
    point: &mut [f32; 3],
    h: &mut H,
    text: &mut dyn FnMut(&str),
) -> i64 {
    let target = heal_of(goal).target;
    match op {
        GoalAction::NewHeal => {
            heal::create(h, goal, a);
            0
        }
        GoalAction::HealNewEmpty => {
            heal::create_empty(goal);
            0
        }
        GoalAction::Destroy => {
            heal::destroy(h, goal);
            goal_drop(goal);
            0
        }
        GoalAction::Clone => {
            let copy = h.allocate_goal(GOAL_HEAL_UNIT, b != 0);
            heal::create(h, copy, target);
            copy as i64
        }
        GoalAction::Dump | GoalAction::DebugLine | GoalAction::DebugText => {
            heal_text(op, goal, &mut TextHost { host: h, append: text });
            0
        }
        GoalAction::Checksum => i64::from(heal::checksum(h, goal)),
        GoalAction::Location => {
            *point = floats(heal::location(h, goal, bits_of(*point)));
            0
        }
        GoalAction::Destination => {
            *point = floats(heal::destination(h, goal, a, bits_of(*point)));
            0
        }
        GoalAction::StartAction => ACTION_TURN_TO_FACE_HEALEE,
        GoalAction::Step => {
            h.step(CombatGoal::Heal, a, goal, target);
            0
        }
        GoalAction::Evaluate => i64::from(h.evaluate(CombatGoal::Heal, a, b as u32, target, goal)),
        GoalAction::Load => i64::from(heal::load(h, goal)),
        GoalAction::Save => i64::from(heal::save(h, goal)),
        GoalAction::Repair => i64::from(heal::repair(h, goal)),
        GoalAction::ReplaceUnit => {
            heal::replace_unit(h, goal, a, b);
            0
        }
        GoalAction::MaxPathAttempts => 3,
        GoalAction::Suits => {
            let result = heal::suits(h, goal, a);
            h.capture(a, target, GoalCapture::Suits { kind: GOAL_HEAL_UNIT, result, point: [0; 3] });
            i64::from(result)
        }
        GoalAction::Work => {
            heal::work(h, goal, a);
            0
        }
        // the start (empty), the owner, the path attempts, the base goal's empty slots
        _ => 0,
    }
}

/// One operation of a combat goal of `kind` over the goals' host `h` (the texts appended through `text`; the
/// location and destination in `point`). The operation's result.
#[allow(clippy::too_many_arguments)]
pub fn body<H: GoalHost>(
    op: GoalAction,
    kind: u8,
    goal: u64,
    a: u64,
    b: u64,
    point: &mut [f32; 3],
    h: &mut H,
    text: &mut dyn FnMut(&str),
) -> i64 {
    if kind == GOAL_HEAL_UNIT {
        return heal_body(op, goal, a, b, point, h, text);
    }
    let ground = kind == GOAL_ATTACK_GROUND;
    let combat_kind = if ground { CombatGoal::AttackGround } else { CombatGoal::AttackUnit };
    match op {
        GoalAction::NewGround => {
            ground_create(goal, *point);
            0
        }
        GoalAction::NewAttack { convert } => {
            attack::create(h, goal, a, b, convert);
            0
        }
        GoalAction::AttackNewEmpty => {
            attack::create_empty(goal);
            0
        }
        GoalAction::SetTarget => {
            attack::set_target(h, goal, a);
            0
        }
        GoalAction::RetargetGate => {
            attack::retarget_gate_part(h, goal);
            0
        }
        GoalAction::UpdateTile => {
            attack::update_target_tile(h, goal);
            0
        }
        GoalAction::Destroy => {
            if !ground {
                attack::destroy(h, goal);
            }
            goal_drop(goal);
            0
        }
        GoalAction::Clone => {
            let copy = h.allocate_goal(kind, b != 0);
            if ground {
                ground_create(copy, floats(ground_target_bits(goal)));
            } else {
                let x = attack_of(goal);
                attack::create(h, copy, x.attacker, x.target, x.convert != 0);
            }
            copy as i64
        }
        GoalAction::Dump | GoalAction::DebugLine | GoalAction::DebugText => {
            let mut t = TextHost { host: h, append: text };
            if ground {
                ground_text(op, goal, &mut t);
            } else {
                // (the base goal's dump that followed is empty)
                attack_text(op, goal, &mut t);
            }
            0
        }
        GoalAction::Checksum => i64::from(if ground { ground_checksum(goal) } else { attack::checksum(h, goal) }),
        GoalAction::Location => {
            *point = floats(if ground { ground_target_bits(goal) } else { attack_of(goal).location });
            0
        }
        GoalAction::Destination => {
            let out =
                if ground { ground_destination(h, goal, a) } else { attack::destination(h, goal, a, bits_of(*point)) };
            *point = floats(out);
            let (target, tile) = if ground { (0, [0, 0]) } else { (attack_of(goal).target, attack_of(goal).tile) };
            let grouped = h.has_group(a);
            h.capture(a, target, GoalCapture::Destination { kind, grouped, point: out, tile });
            0
        }
        GoalAction::StartAction => i64::from(ACTION_CHECK_RANGE),
        GoalAction::SetOwner => {
            if !ground {
                let mut x = attack_of(goal);
                x.attacker = a;
                crate::combat::goal_attack::put(goal, x);
            }
            0
        }
        GoalAction::Step => {
            let target = if ground { 0 } else { attack_of(goal).target };
            h.step(combat_kind, a, goal, target);
            0
        }
        GoalAction::Evaluate => {
            let target = if ground { 0 } else { attack_of(goal).target };
            i64::from(h.evaluate(combat_kind, a, b as u32, target, goal))
        }
        GoalAction::Load => {
            if ground {
                i64::from(ground_load(h, goal))
            } else {
                let live = crate::units::build::save_has_live_state(a as u32, b as u32);
                i64::from(attack::load(h, goal, a as u32, b as u32, live))
            }
        }
        GoalAction::Save => {
            if ground {
                i64::from(ground_save(h, goal))
            } else {
                // the version's flags (`a`, `b`: the major and minor version)
                let live = crate::units::build::save_has_live_state(a as u32, b as u32);
                i64::from(attack::save(h, goal, live, a as u32 > 0 || b as u32 >= 275))
            }
        }
        GoalAction::Repair => {
            if ground {
                0
            } else {
                let live = crate::units::build::save_has_live_state(a as u32, b as u32);
                i64::from(attack::repair(h, goal, live))
            }
        }
        GoalAction::Start => {
            h.start_attack(a);
            0
        }
        GoalAction::ReplaceUnit => {
            if !ground {
                attack::replace_unit(h, goal, a, b);
            }
            0
        }
        GoalAction::MaxPathAttempts => {
            if ground {
                3
            } else {
                i64::from(h.path_attempts(goal)) + 1
            }
        }
        GoalAction::Suits => {
            let (result, target, point) = if ground {
                let r = h.has_projectile(a);
                (r, 0, ground_target_bits(goal))
            } else {
                (attack::suits(h, goal, a), attack_of(goal).target, [0; 3])
            };
            h.capture(a, target, GoalCapture::Suits { kind, result, point });
            i64::from(result)
        }
        GoalAction::SetPathAttempts => {
            if !ground && a == 0 {
                let mut x = attack_of(goal);
                x.sidestep = 0;
                crate::combat::goal_attack::put(goal, x);
            }
            0
        }
        _ => 0,
    }
}

/// Safe internal dispatch for combat goal kinds.
pub(crate) fn run_combat_goal(
    dispatch: (GoalAction, u8),
    goal: u64,
    targets: (u64, u64),
    io: &mut EeCombatGoalIo,
    table: &EeCombatGoalTable,
) -> i64 {
    let (op, kind) = dispatch;
    let (a, b) = targets;
    let mut h = TableHost(table);
    let mut point = [io.f[0], io.f[1], io.f[2]];
    let mut texts: Vec<String> = Vec::new();
    let result = body(op, kind, goal, a, b, &mut point, &mut h, &mut |t: &str| texts.push(t.to_string()));
    for t in texts {
        table.append(&t);
    }
    io.f[..3].copy_from_slice(&point);
    result
}

#[cfg(test)]
#[path = "goal_dispatch_tests.rs"]
mod tests;
