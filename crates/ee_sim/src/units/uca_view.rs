//! The air classes' host's statements answered over the world views (the units' lane, round 14):
//! EEUnitClassAir.cpp's reads and stores of plain members, its closest tile (this thread's cell, its address passed
//! in `a`) and the carrier's fighters (their technology ids passed in `c`). Asked by
//! [`kind_view`](super::uc_kind_view::kind_view) for the air kind after its plain reads.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::cell::Cell;

use crate::units::rec::{unit_view, with_unit_mut};
use crate::units::uc_body::game::uc_host;
use crate::units::uc_view::Ctx;
use crate::units::uca_air::*;

thread_local! {
    /// GetGroundHeight's closest tile's x and y (not read)
    static TILE: Cell<[i32; 2]> = const { Cell::new([0; 2]) };
}

fn host(x: &Ctx<'_>, op: i32, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
    uc_host(op, [x.class, x.unit, a], [b, c], f)
}

fn set_f(f: &mut [f32; 4], v: f32) -> i64 {
    f[0] = v;
    0
}

/// The air kind's statement `op` when it is one of these.
pub(crate) fn air_view(x: &Ctx<'_>, op: i32, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    let u = || x.u();
    Some(match op {
        EE_UNITS_UCA_HAS_PROJECTILE => i64::from(u()?.class()?.links().mProjectileClass.is_some()),
        EE_UNITS_UCA_LOCATION_OF => {
            let at = x.o()?.location();
            f[..3].copy_from_slice(&at);
            0
        }
        EE_UNITS_UCA_CRUISE => set_f(f, x.cls()?.unit_class().fields.mCruiseAltitude),
        EE_UNITS_UCA_CLOSEST_TILE => host(x, op, TILE.with(|t| t.as_ptr() as usize as u64), b, c, f),
        EE_UNITS_UCA_SET_COMMANDABLE => {
            with_unit_mut(x.unit, |u| u.complex.mIsCommandable = b != 0)?;
            0
        }
        EE_UNITS_UCA_SET_HEIGHT => {
            with_unit_mut(x.unit, |u| u.complex.mHeight = f[0])?;
            0
        }
        EE_UNITS_UCA_SET_STATS_FLIGHT_TIME => {
            let time: i32 = u()?.stats()?.upgrade().fields.mFlightTime;
            with_unit_mut(x.unit, |u| u.complex.mFlightTime = time)?;
            0
        }
        EE_UNITS_UCA_SET_AMMUNITION => {
            let ammunition: i32 = x.cls()?.unit_class().fields.mAmmunition;
            with_unit_mut(x.unit, |u| u.complex.mAmmunition = ammunition as u32)?;
            0
        }
        EE_UNITS_UCA_RANGE => set_f(f, u()?.stats()?.range()),
        EE_UNITS_UCA_LAUNCH_SPEED => set_f(f, u()?.stats()?.upgrade().fields.mLaunchSpeed),
        EE_UNITS_UCA_AREA_EFFECT => set_f(f, u()?.stats()?.upgrade().fields.mAreaEffect),
        EE_UNITS_UCA_SET_FLIGHT_TIME_OF => {
            with_unit_mut(x.a, |u| u.complex.mFlightTime = b as i32)?;
            0
        }
        EE_UNITS_UCA_TILE_HEIGHT => set_f(f, u()?.tile()?.height()),
        EE_UNITS_UCA_HOME_FACING => {
            let home = unit_view(x.t, u()?.home_base_handle())?;
            i64::from(home.complex_fields().mFacing)
        }
        EE_UNITS_UCA_TARGETS_ENEMIES => {
            let behavior = u()?.behavior_handle() as usize as *const ee_data::tables::EeDataUnitBehaviorFields;
            // SAFETY: the unit's behaviour (an EEUnitBehavior: its record is its only base)
            i64::from(unsafe {
                crate::world::unit_fields::bool_byte(std::ptr::addr_of!((*behavior).mCanTargetEnemies))
            })
        }
        _ => return None,
    })
}
