//! Compute a class upgrade from a fixed change or a percentage of its
//! base value, clamp the result by attribute kind, and record the change
//! for replay when the effect is pending.

use crate::scenario::aivar::lrintf;
use crate::scenario::effect_types::AttributeChange;
use crate::scenario::ftol;
use crate::scenario::host::Host;
use crate::scenario::host::ScenarioRead;

/// Scenario amounts are signed and integer adjustments wrap before the lower bound is applied.
#[derive(Clone, Copy)]
pub(super) struct Adjustment {
    pub percent: bool,
    pub add: bool,
    pub amount: i32,
}

impl Adjustment {
    fn scaled(self, base: f32) -> i32 {
        if self.percent {
            lrintf(base * self.amount as f32 * 0.01)
        } else {
            self.amount
        }
    }
    fn signed(self, amount: i32) -> i32 {
        if self.add {
            amount
        } else {
            amount.wrapping_neg()
        }
    }
    pub(super) fn integer(self, base: f32, current: i32) -> i32 {
        current.wrapping_add(self.signed(self.scaled(base))).max(0)
    }
    pub(super) fn hit_points(self, base: f32, current: i32) -> i32 {
        self.integer(base, current).max(1)
    }
    pub(super) fn flight_time(mut self, base: f32, current: i32) -> i32 {
        if !self.percent {
            self.amount = ftol(self.amount as f32 / 0.001 + 0.5)
        }
        self.integer(base, current)
    }
    pub(super) fn scalar(self, base: f32, current: f32) -> f32 {
        let delta = self.scaled(base) as f32;
        let result = current + if self.add { delta } else { -delta };
        if result < 0. {
            0.
        } else {
            result
        }
    }
    pub(super) fn armor(self, base: f32, current: f32) -> f32 {
        self.scalar(base, current - base) + base
    }
    pub(super) fn velocity(self, base: f32, current: f32) -> f32 {
        let delta = if self.percent { base * self.amount as f32 * 0.01 } else { self.amount as f32 / 20. };
        let result = if self.add { delta } else { -delta } + current;
        if result < 0.0001 {
            0.0001
        } else {
            result
        }
    }
    pub(super) fn flag(self, current: bool) -> bool {
        let amount = if self.percent { i32::from(self.amount > 0) } else { self.amount };
        self.signed(amount).wrapping_add(i32::from(current)) > 0
    }
    pub(super) fn camera(self, current: f32) -> f32 {
        self.signed(self.amount).wrapping_add(ftol(current * 100.)).max(0) as f32 * 0.01
    }
}

/// `EEModifyUnitAttribute(attribute, percent, player, its upgrade of unit_type, amount, mode)`: `player` -1 for none,
/// `unit_type` None for no upgrade (nothing changes, no pending effect).
pub fn modify_unit_attribute<H: Host + super::class_effects::ClassEffects>(
    h: &mut H,
    player: i32,
    unit_type: Option<u32>,
    change: AttributeChange,
) {
    let seed = h.read(ScenarioRead::CaptureSeed);
    let upgrade = unit_type.filter(|&ty| player >= 0 && h.modify_class(player, ty, change));
    if let Some(ty) = upgrade {
        h.queue_class_change(player, ty, change);
    }
    if seed >= 0 {
        h.capture_class_change(player, upgrade, change, seed as u32);
    }
}

/// `EEChangeUnit`'s amount for one unit value: a percent of `base` (rounded as `UMFloatToLong`) when `percent`, then
/// added to (`mode` 0) or taken from (1) `current`, or the amount itself (2, exactly); with `clamp`, at least 0.
pub fn unit_amount(percent: bool, mode: i32, amount: i32, base: f32, current: i32, clamp: bool) -> i32 {
    let mut a = if percent { lrintf(base * amount as f32 * 0.01f32) } else { amount };
    if mode == 0 {
        a = a.wrapping_add(current);
    } else if mode == 1 {
        a = current.wrapping_sub(a);
    }
    if clamp && a < 0 {
        a = 0;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::effect_trace::Trace;

    fn adjust(percent: bool, add: bool, amount: i32) -> Adjustment {
        Adjustment { percent, add, amount }
    }

    #[derive(Default)]
    struct World {
        log: Vec<String>,
        no_upgrade: bool,
        seed: Option<u32>,
    }

    impl Host for World {
        fn read(&mut self, op: ScenarioRead) -> i64 {
            assert_eq!(op, ScenarioRead::CaptureSeed);
            self.seed.map_or(-1, i64::from)
        }
        fn record(&mut self, op: Trace, a: &[i64]) -> i64 {
            match op {
                Trace::CaModify => {
                    self.log.push(format!("modify {:?}", a));
                    !self.no_upgrade as i64
                }
                Trace::CaPending => {
                    self.log.push(format!("pending {:?}", a));
                    0
                }
                Trace::CaCapture => {
                    let ty = u32::try_from(a[1]).ok();
                    self.log.push(format!("capture {ty:?} {} {}", a[3], a[5]));
                    0
                }
                _ => panic!("op {op}"),
            }
        }
    }

    #[test]
    fn class_changes_are_pending_even_for_an_unknown_attribute() {
        let mut w = World::default();
        modify_unit_attribute(
            &mut w,
            2,
            Some(7),
            AttributeChange { attribute: 26, percent: true, amount: 10, mode: 0 },
        );
        assert_eq!(w.log, ["modify [2, 7, 26, 1, 10, 0]", "pending [2, 7, 26, 1, 10, 0]"]);
        let mut w = World::default();
        modify_unit_attribute(&mut w, 2, Some(7), AttributeChange { attribute: 5, percent: false, amount: 1, mode: 0 });
        assert_eq!(w.log, ["modify [2, 7, 5, 0, 1, 0]", "pending [2, 7, 5, 0, 1, 0]"]);
        let mut w = World { no_upgrade: true, ..Default::default() };
        modify_unit_attribute(
            &mut w,
            2,
            Some(7),
            AttributeChange { attribute: 26, percent: false, amount: 1, mode: 0 },
        );
        modify_unit_attribute(
            &mut w,
            -1,
            Some(7),
            AttributeChange { attribute: 26, percent: false, amount: 1, mode: 0 },
        );
        assert_eq!(w.log, ["modify [2, 7, 26, 0, 1, 0]"]);
    }

    #[test]
    fn captures_follow_pending_changes_and_keep_missing_upgrades_absent() {
        let mut w = World { seed: Some(u32::MAX), ..Default::default() };
        modify_unit_attribute(
            &mut w,
            2,
            Some(7),
            AttributeChange { attribute: 27, percent: true, amount: -15, mode: 2 },
        );
        w.no_upgrade = true;
        modify_unit_attribute(
            &mut w,
            2,
            Some(7),
            AttributeChange { attribute: 27, percent: true, amount: -15, mode: 2 },
        );
        assert_eq!(
            w.log,
            [
                "modify [2, 7, 27, 1, -15, 2]",
                "pending [2, 7, 27, 1, -15, 2]",
                "capture Some(7) -15 4294967295",
                "modify [2, 7, 27, 1, -15, 2]",
                "capture None -15 4294967295",
            ]
        );
    }

    #[test]
    fn unit_amounts_by_mode() {
        assert_eq!(unit_amount(false, 0, 5, 0.0, 10, true), 15);
        assert_eq!(unit_amount(false, 1, 15, 0.0, 10, true), 0);
        assert_eq!(unit_amount(false, 1, 15, 0.0, 10, false), -5);
        assert_eq!(unit_amount(true, 2, 50, 30.0, 10, true), 15);
    }

    #[test]
    fn ints_add_subtract_and_clamp() {
        assert_eq!(adjust(false, true, 5).integer(0.0, 10), 15);
        assert_eq!(adjust(false, false, 50).integer(0.0, 10), 0);
        // 10 % of 125 is 12.5: rounded half to even
        assert_eq!(adjust(true, true, 10).integer(125.0, 100), 112);
        assert_eq!(adjust(false, false, 100).hit_points(0.0, 50), 1);
    }

    #[test]
    fn a_fixed_flight_time_is_in_seconds() {
        assert_eq!(adjust(false, true, 3).flight_time(0.0, 1000), 3000 + 1000);
        assert_eq!(adjust(true, true, 50).flight_time(2000.0, 0), 1000);
    }

    #[test]
    fn floats_and_armor() {
        assert_eq!(adjust(false, false, 3).scalar(0.0, 2.5), 0.0);
        assert_eq!(adjust(true, true, 50).scalar(7.0, 7.0), 11.0);
        // armor 5 over a base of 3: lowered by 4, the bonus 2 clamps at 0, back on the base
        assert_eq!(adjust(false, false, 4).armor(3.0, 5.0), 3.0);
        assert_eq!(adjust(false, true, 4).armor(3.0, 5.0), 9.0);
    }

    #[test]
    fn velocity_flag_and_camera() {
        assert_eq!(adjust(false, true, 10).velocity(0.0, 1.0), 1.0 + 10.0 / 20.0);
        assert_eq!(adjust(false, false, 100).velocity(0.0, 1.0), 0.0001);
        assert_eq!(i32::from(adjust(true, true, 7).flag(false)), 1);
        assert_eq!(i32::from(adjust(false, false, 1).flag(true)), 0);
        assert_eq!(adjust(false, true, 25).camera(0.5), 75.0 * 0.01);
    }
}
