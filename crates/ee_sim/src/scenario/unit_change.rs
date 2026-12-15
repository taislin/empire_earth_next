//! Apply a fixed, random or percentage change to a unit attribute.
//! Reads, draws and writes are ordered so later changes see earlier results.

use crate::scenario::aivar::lrintf;
use crate::scenario::class_attribute::unit_amount;
use crate::scenario::ftol;

use crate::scenario::world_views::UnitEdit;
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct ChangeState {
    pub complex: bool,
    pub hp: i32,
    pub max_hp: i32,
    pub resource: bool,
    pub carry: i32,
    pub amount: i32,
    pub gathering: bool,
    pub resource_type: u32,
    pub max_flight: i32,
    pub flight: i32,
    pub capacity: i32,
    pub garrison: i32,
    pub max_ammo: u32,
    pub ammo: u32,
    pub class_scale: f32,
    pub scale: f32,
    pub reload: (i32, i32),
    pub power: (i32, i32),
    pub rotting: (i32, i32),
    pub variables: [i32; 3],
}

pub(super) trait ChangeHost {
    fn state(&self) -> Option<ChangeState>;
    fn random(&mut self, low: i32, high: i32) -> i32;
    fn edit(&mut self, edit: UnitEdit);
    fn hit_points(&mut self, hp: i32);
    fn kill(&mut self);
    fn resource_taken(&mut self);
    fn kill_resource(&mut self);
    fn add_garrison(&mut self, delta: i32);
    fn queue_load(&mut self);
    fn wait_for_cost(&mut self);
    fn action_changed(&mut self);
    fn pause(&mut self, paused: bool);
    fn scale(&mut self, scale: f32);
    fn built(&mut self, built: bool);
}

pub(crate) const ACTION_WAIT_FOR_GARRISON_COST: i64 = 12008;
const MODE_INCREASE: i32 = 0;
const MODE_DECREASE: i32 = 1;

/// The amount `EEChangeUnit` starts from: a draw in `[minimum, maximum]` when `maximum` is set, else `minimum`;
/// `random` draws again, from `[0, minimum]`, or (a percent) from a range that skips `minimum..=maximum`.
fn amount<H: ChangeHost>(h: &mut H, percent: bool, minimum: i32, maximum: u32, random_amount: bool) -> i32 {
    let mut a = if maximum != 0 { h.random(minimum, maximum as i32) } else { minimum };
    if random_amount {
        if !percent {
            a = h.random(0, minimum);
        } else {
            let rest = (if maximum > 100 { 0 } else { 100_u32.wrapping_sub(maximum) }) as i32;
            a = h.random(0, minimum.wrapping_add(rest));
            if a >= minimum {
                // `theAmount += 1 + (inMaximum - inMinimum)` in unsigned long
                let step = 1_u32.wrapping_add(maximum.wrapping_sub(minimum as u32));
                a = (a as u32).wrapping_add(step) as i32;
            }
        }
    }
    a
}

/// `EEChangeUnit(attribute, percent, unit, minimum, maximum, random, mode)` on the host's context unit.
#[allow(clippy::too_many_arguments)]
pub(super) fn change_unit<H: ChangeHost>(
    h: &mut H,
    attribute: u32,
    percent: bool,
    minimum: i32,
    maximum: u32,
    random_amount: bool,
    mode: i32,
) {
    let mut a = amount(h, percent, minimum, maximum, random_amount);
    let Some(unit) = h.state() else { return };
    let complex = unit.complex;
    type Counter = ((i32, i32), fn(i32) -> UnitEdit);
    let mut counter: Option<Counter> = None;
    match attribute {
        0 => {
            let hp = unit.hp;
            if hp > 0 {
                let max = unit.max_hp;
                a = unit_amount(percent, mode, a, max as f32, hp, false);
                if a < 1 {
                    if unit.resource {
                        h.edit(UnitEdit::ResourceAmount(0));
                        h.resource_taken();
                        h.kill_resource();
                    } else {
                        h.kill();
                    }
                } else {
                    h.hit_points(a);
                }
            }
        }
        1..=6 => {
            let carry = unit.carry;
            let current = unit.amount;
            a = unit_amount(percent, mode, a, carry as f32, current, true);
            if attribute == 1 {
                // any resource: a random type unless the unit is gathering, which keeps the type it gathers
                h.edit(UnitEdit::ResourceAmount(a));
                if !complex || !h.state().is_some_and(|u| u.gathering) {
                    let kind = h.random(2, 6);
                    h.edit(UnitEdit::ResourceType(kind as u32));
                }
                return;
            }
            let state: u32 = match attribute {
                2 => 4,
                3 => 5,
                4 => 3,
                5 => 2,
                _ => 6,
            };
            if complex && unit.gathering && unit.resource_type != state {
                return;
            }
            h.edit(UnitEdit::ResourceAmount(a));
            h.edit(UnitEdit::ResourceType(state));
        }
        7 if complex => {
            let time = if percent {
                let stats = unit.max_flight;
                lrintf(stats as f32 * a as f32 * 0.01f32)
            } else {
                ftol(a as f32 / 0.001f32 + 0.5f32)
            };
            let current = unit.flight;
            h.edit(UnitEdit::FlightTime(unit_amount(false, mode, time, 0.0, current, true)));
        }
        9 if complex => {
            let capacity = unit.capacity;
            if capacity > 0 {
                let count = unit.garrison;
                a = unit_amount(percent, mode, a, capacity as f32, count, true);
                let mut delta = a.wrapping_sub(count);
                if capacity < count.wrapping_add(delta) {
                    delta = capacity.wrapping_sub(count);
                }
                h.add_garrison(delta);
                if h.state().is_some_and(|after| after.garrison == capacity) {
                    h.queue_load();
                    h.wait_for_cost();
                    h.action_changed();
                }
            }
        }
        10 if complex => {
            // the class's ammunition as `(float)(unsigned long)`, the unit's as `(long)`
            let class = unit.max_ammo;
            let current = unit.ammo;
            a = unit_amount(percent, mode, a, class as f32, current as i32, true);
            if current != a as u32 {
                h.edit(UnitEdit::Ammunition(a as u32));
            }
        }
        11 if complex => h.pause(a != 0),
        12 if complex => {
            counter = Some((unit.reload, UnitEdit::ReloadTimer));
        }
        13 if complex => {
            let mut scale = if percent { unit.class_scale * a as f32 * 0.01f32 } else { a as f32 };
            if mode == MODE_INCREASE {
                scale += unit.scale;
            } else if mode == MODE_DECREASE {
                scale = unit.scale - scale;
            }
            if scale <= 0.0 {
                scale = 0.001;
            }
            h.scale(scale);
        }
        14 if complex => {
            counter = Some((unit.power, UnitEdit::Power));
        }
        15 if complex => {
            counter = Some((unit.rotting, UnitEdit::Rotting));
        }
        16 if complex => h.built(a != 0),
        17..=19 if complex => {
            let index = (attribute - 17) as usize;
            h.edit(UnitEdit::Variable(index, unit_amount(false, mode, a, 0., unit.variables[index], true)));
        }
        _ => {}
    }
    if let Some(((base, current), edit)) = counter {
        a = unit_amount(percent, mode, a, base as f32, current, true);
        if current != a {
            h.edit(edit(a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct World {
        state: Option<ChangeState>,
        draws: Vec<i32>,
        log: Vec<String>,
    }
    impl ChangeHost for World {
        fn state(&self) -> Option<ChangeState> {
            self.state
        }
        fn random(&mut self, low: i32, high: i32) -> i32 {
            self.log.push(format!("random {low} {high}"));
            self.draws.remove(0)
        }
        fn edit(&mut self, edit: UnitEdit) {
            self.log.push(format!("{edit:?}"))
        }
        fn hit_points(&mut self, hp: i32) {
            self.log.push(format!("hp {hp}"))
        }
        fn kill(&mut self) {
            self.log.push("kill".into())
        }
        fn resource_taken(&mut self) {
            self.log.push("taken".into())
        }
        fn kill_resource(&mut self) {
            self.log.push("kill_resource".into())
        }
        fn add_garrison(&mut self, delta: i32) {
            self.log.push(format!("garrison {delta}"));
            self.state.as_mut().unwrap().garrison += delta
        }
        fn queue_load(&mut self) {
            self.log.push("queue".into())
        }
        fn wait_for_cost(&mut self) {
            self.log.push("wait".into())
        }
        fn action_changed(&mut self) {
            self.log.push("changed".into())
        }
        fn pause(&mut self, paused: bool) {
            self.log.push(format!("pause {paused}"))
        }
        fn scale(&mut self, scale: f32) {
            self.log.push(format!("scale {scale}"))
        }
        fn built(&mut self, built: bool) {
            self.log.push(format!("built {built}"))
        }
    }
    fn unit(state: ChangeState) -> World {
        World { state: Some(state), ..Default::default() }
    }
    fn complex() -> ChangeState {
        ChangeState { complex: true, ..Default::default() }
    }
    #[test]
    fn the_draws_come_first_and_skip_the_percent_range() {
        let mut w = unit(ChangeState { hp: 50, max_hp: 100, ..complex() });
        w.draws = vec![30, 40];
        change_unit(&mut w, 0, true, 20, 60, true, 2);
        // [20, 60], then [0, 20 + 40]: 40 >= 20 skips past 60 (40 + 41), 81 % of 100
        assert_eq!(w.log, ["random 20 60", "random 0 60", "hp 81"]);
        let mut w = unit(complex());
        w.state = None;
        w.draws = vec![3];
        change_unit(&mut w, 0, false, 5, 0, true, 0);
        assert_eq!(w.log, ["random 0 5"]);
    }

    #[test]
    fn hit_points_kill_below_one() {
        let mut w = unit(ChangeState { hp: 10, resource: true, ..complex() });
        change_unit(&mut w, 0, false, 20, 0, false, 1);
        assert_eq!(w.log, ["ResourceAmount(0)", "taken", "kill_resource"]);
        let mut w = unit(ChangeState { hp: 10, ..complex() });
        change_unit(&mut w, 0, false, 20, 0, false, 1);
        assert_eq!(w.log, ["kill"]);
        let mut w = unit(ChangeState { hp: 0, ..complex() });
        change_unit(&mut w, 0, false, 20, 0, false, 0);
        assert!(w.log.is_empty());
    }

    #[test]
    fn resources_keep_a_gathered_type() {
        let mut w = unit(ChangeState { amount: 10, ..complex() });
        w.draws = vec![4];
        change_unit(&mut w, 1, false, 5, 0, false, 0);
        assert_eq!(w.log, ["ResourceAmount(15)", "random 2 6", "ResourceType(4)"]);
        let mut w = unit(ChangeState { gathering: true, resource_type: 3, ..complex() });
        change_unit(&mut w, 2, false, 5, 0, false, 2);
        assert!(w.log.is_empty());
        let mut w = unit(ChangeState { gathering: true, resource_type: 4, ..complex() });
        change_unit(&mut w, 2, false, 5, 0, false, 2);
        assert_eq!(w.log, ["ResourceAmount(5)", "ResourceType(4)"]);
    }

    #[test]
    fn flight_time_garrison_and_ammunition() {
        let mut w = unit(ChangeState { flight: 1000, ..complex() });
        change_unit(&mut w, 7, false, 3, 0, false, 0);
        assert_eq!(w.log, ["FlightTime(4000)"]);
        let mut w = unit(ChangeState { capacity: 5, garrison: 2, ..complex() });
        change_unit(&mut w, 9, false, 10, 0, false, 0);
        assert_eq!(w.log, ["garrison 3", "queue", "wait", "changed"]);
        let mut w = unit(ChangeState { ammo: 4, ..complex() });
        change_unit(&mut w, 10, false, 4, 0, false, 2);
        assert!(w.log.is_empty());
    }

    #[test]
    fn scale_counters_and_variables() {
        let mut w = unit(ChangeState { scale: 1., ..complex() });
        change_unit(&mut w, 13, false, 3, 0, false, 1);
        assert_eq!(w.log, ["scale 0.001"]);
        let mut w = unit(ChangeState { power: (200, 50), ..complex() });
        change_unit(&mut w, 14, true, 10, 0, false, 0);
        assert_eq!(w.log, ["Power(70)"]);
        let mut w = unit(ChangeState { variables: [0, 0, 7], ..complex() });
        change_unit(&mut w, 19, false, 9, 0, false, 1);
        assert_eq!(w.log, ["Variable(2, 0)"]);
        let mut w = unit(complex());
        w.state = Some(ChangeState::default());
        change_unit(&mut w, 16, false, 1, 0, false, 2);
        assert!(w.log.is_empty());
    }
}
