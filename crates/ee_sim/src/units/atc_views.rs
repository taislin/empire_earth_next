//! The air traffic control's plain reads over the world views (the units' state lane, round 1): every
//! `EE_UNITS_ATC_*` read that is a member of the unit, its class or the units its members name is answered here in
//! place; the C++ host (Physics Thread/EEAirTrafficControl.cpp) keeps the reference counts, the setters and the
//! world calls (kill, reroute, the exiting unit, the id lookup, the dump's lines).

// `c_ulong` and `c_long` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::atc::*;

/// `kUnitCategoryAirplane`, `kUnitCategoryPlanetSpaceship` (ee/EEUnitClassIDs.h)
const CATEGORY_AIRPLANE: u64 = 3;
const CATEGORY_PLANET_SPACESHIP: u64 = 0x22;

/// The read `op` of `unit` (with `other` for `IN_CARGO`); None for one the C++ host answers, or before the layout
/// is registered (the tests' mock host).
pub(crate) fn view_call(op: i32, unit: Unit, other: Unit, io: &mut EeUnitsAtcIo) -> Option<i64> {
    if !crate::world::game_hooks::is_installed() {
        return None;
    }
    crate::units::goal_obj::with_world_read(|t| {
        let u = crate::units::rec::unit_view(t, unit as usize as u64)?;
        if !u.is_complex() {
            return None;
        }
        let class = || u.class().map(|c| &c.unit_class().fields);
        Some(match op {
            EE_UNITS_ATC_WEIGHT => class()?.mWeight as i64,
            EE_UNITS_ATC_TRANSPORT_CAPACITY => class()?.mTransportCapacity as i64,
            EE_UNITS_ATC_CLEARANCE => i64::from(u.complex_fields().mIsClearanceGranted),
            EE_UNITS_ATC_HIT_POINTS => u.hit_points(),
            EE_UNITS_ATC_CARGO_ROOM => u.complex_fields().mCargoRoom as i64,
            EE_UNITS_ATC_IN_CARGO => {
                let o = other as usize as u64;
                i64::from((0..u.cargo_len()).any(|i| u.cargo_handle(i) == o))
            }
            EE_UNITS_ATC_FAMILY => u.class()?.family() as i64,
            EE_UNITS_ATC_COMMAND_TYPE => i64::from(u.command_type()),
            EE_UNITS_ATC_TILE => {
                let (x, y) = u.tile_xy();
                io.a = x;
                io.b = y;
                0
            }
            EE_UNITS_ATC_LOCATION => {
                io.p = u.location();
                0
            }
            EE_UNITS_ATC_AIR_TRAFFIC_TYPE => class()?.mAirTrafficType as i64,
            EE_UNITS_ATC_CRUISE_ALTITUDE => {
                io.f = class()?.mCruiseAltitude;
                0
            }
            EE_UNITS_ATC_IN_CONTAINER => i64::from(u.container_handle() != 0),
            EE_UNITS_ATC_IS_AIRCRAFT => {
                let c = u.class()?.category();
                i64::from(c == CATEGORY_AIRPLANE || c == CATEGORY_PLANET_SPACESHIP)
            }
            EE_UNITS_ATC_HOME_BASE => u.home_base_handle() as i64,
            EE_UNITS_ATC_UNIT_ID => i64::from(u.id()),
            _ => return None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_layout_no_answer() {
        // the unit tests register no layout: the mock hosts answer
        if !crate::world::game_hooks::is_installed() {
            let mut io = EeUnitsAtcIo::default();
            assert_eq!(view_call(EE_UNITS_ATC_WEIGHT, std::ptr::null_mut(), std::ptr::null_mut(), &mut io), None);
        }
    }

    use crate::units::rec;

    fn host(_: usize, op: i32, [unit, _]: [u64; 2], _: &mut EeUnitsAtcIo) -> i64 {
        if matches!(op, EE_UNITS_ATC_REFERENCE | EE_UNITS_ATC_DEREFERENCE) {
            rec::with_units_mut(|units| {
                let id = units.id_of_handle(unit).expect("registered airport");
                if op == EE_UNITS_ATC_REFERENCE {
                    assert_eq!(units.add_holder(id), Some(2));
                } else {
                    assert_eq!(units.release_holder(id), Some(1));
                }
            });
        }
        0
    }

    #[test]
    fn the_entry_points_call_the_registered_host() {
        let (id, handle) =
            rec::with_units_mut(|units| units.insert(Box::new(crate::world::unit::Unit::new(true)), false));
        let airport = handle as usize as Unit;
        let holders = || rec::with_units(|units| units.holders(id));
        let p = ee_units_atc_new(host);
        host_add_airport(p, airport);
        assert_eq!(holders(), Some(2));
        assert_eq!(with_atc(p, |a| a.slot_count()), Some(1));
        assert_eq!(with_atc(p, |a| a.slot_airport(0)), Some(airport));
        assert_eq!(host_queue_length(p, airport), 0);
        assert_eq!(with_atc(p, |a| a.cargo(1)), Some(0));
        ee_units_atc_remove_airport(p, airport);
        assert_eq!(with_atc(p, |a| a.slot_count()), Some(0));
        delete(p);
        assert_eq!(with_atc(p, |a| a.slot_count()), None);
        // the airport's reference was taken and given back
        assert_eq!(holders(), Some(1));
        assert!(rec::with_units_mut(|units| units.remove(id)).is_some());
    }
}
