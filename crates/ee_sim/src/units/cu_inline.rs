//! Two of `EEComplexUnit`'s inline members over its Rust records (units round 10; ee/EEUnit.h): the outermost
//! carrier (the `mPreviousPart` chain) and the velocity setter (`mVelocity`, `mF21C` against the stats' `mBC`). Both
//! read only record fields, so they are Rust's whole; the C++ members are one call each.

use crate::world::unit_fields::{EeCxxComplexUnit, EeUnitsComplexUnitFields, EeUnitsUnitFields};

/// `SetVelocity(value)`: the velocity (written only when it changes) and `mF21C`, at least the stats' `mBC`
/// (the original's `max(value, mBC)`: `value` unless `mBC` is greater).
pub fn set_velocity(cx: &mut EeUnitsComplexUnitFields, bc: f32, value: f32) {
    if value != cx.mVelocity {
        cx.mVelocity = value;
    }
    cx.mF21C = if value > bc { value } else { bc };
}

/// `EEComplexUnit::GetOutermostCarrier`.
///
/// # Safety
/// `unit` and its carriers are live complex units.
pub fn ee_units_cu_outermost_carrier(unit: *mut EeCxxComplexUnit) -> *mut EeCxxComplexUnit {
    if unit.is_null() {
        return unit;
    }
    crate::units::rec::with_units(|units| {
        let Some(mut cur_id) = units.id_of_handle(unit as u64) else {
            return unit;
        };
        while let Some(carrier_id) = units.get(cur_id).and_then(|u| u.complex.mPreviousPart) {
            cur_id = carrier_id;
        }
        units.handle_of(cur_id).map_or(unit, |h| std::ptr::with_exposed_provenance_mut(h as usize))
    })
}

/// `EEComplexUnit::SetVelocity`: `unit` and `cx` are the unit's two records, its `mStats` a live class upgrade.
pub fn ee_units_cu_set_velocity(unit: &EeUnitsUnitFields, cx: &mut EeUnitsComplexUnitFields, value: f32) {
    let bc = crate::units::rec::with_stats(crate::ids::StatsHandle::opt_u64(unit.mStats), |s| s.upgrade().fields.mBC)
        .unwrap_or(0.0);
    set_velocity(cx, bc, value);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_velocity_keeps_f21c_at_least_the_stats_minimum() {
        let mut cx = EeUnitsComplexUnitFields { mVelocity: 1.0, ..Default::default() };
        set_velocity(&mut cx, 2.0, 3.0);
        assert_eq!((cx.mVelocity, cx.mF21C), (3.0, 3.0));
        set_velocity(&mut cx, 2.0, 0.5);
        assert_eq!((cx.mVelocity, cx.mF21C), (0.5, 2.0));
        // a NaN value: `value > bc` is false, so mF21C takes mBC (as the C++ max macro)
        set_velocity(&mut cx, 2.0, f32::NAN);
        assert!(cx.mVelocity.is_nan());
        assert_eq!(cx.mF21C, 2.0);
    }
}
