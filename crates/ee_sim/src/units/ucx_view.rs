//! The transports host's statements, using the current unit-class call's scratch buffers.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::rec::with_unit_mut;
use crate::units::uc_body::game::uc_host;
use crate::units::uc_view::Ctx;
use crate::units::ucg_ground::{EE_UNITS_UCG_TILE_ADD, EE_UNITS_UCG_TILE_REMOVE};
use crate::units::ucx_transports::*;

fn host(x: &Ctx<'_>, op: i32, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
    uc_host(op, [x.class, x.unit, a], [b, c], f)
}

/// The transports' statement `op` when it is one of these.
pub(crate) fn transports_view(
    scratch: &mut super::uc_scratch_view::Scratch,
    x: &Ctx<'_>,
    op: i32,
    b: i64,
    c: i64,
    f: &mut [f32; 4],
) -> Option<i64> {
    Some(match op {
        EE_UNITS_UCX_TILES_CLEAR => {
            scratch.boarding.clear();
            0
        }
        // `EEGetTilesAroundUnit(theUnit, a, 1, 0, false)` into the tiles
        EE_UNITS_UCX_TILES_AROUND => {
            let tiles = crate::units::uu_ffi::tiles_around(x.unit, x.a, 1, 0, false);
            scratch.boarding = tiles;
            0
        }
        // `EEPickTileNear(the tiles, theUnit, a, false, out)` (out returned in f[0..3])
        EE_UNITS_UCX_PICK_TILE_NEAR => {
            let mut out = [f[0], f[1], f[2]];
            let ok = crate::units::uu_ffi::pick_tile_near(&scratch.boarding, x.unit, x.a, false, &mut out);
            f[..3].copy_from_slice(&out);
            i64::from(ok)
        }
        // `a->SetResourceType(theClass->mResourceType)`, `a->SetResourceAmount(theClass->mResourceAmount)`
        EE_UNITS_UCX_SET_RESOURCE_TYPE | EE_UNITS_UCX_SET_RESOURCE_AMOUNT => {
            let class = &x.cls()?.unit_class().fields;
            let (ty, amount) = (class.mResourceType, class.mResourceAmount);
            with_unit_mut(x.a, |u| {
                if op == EE_UNITS_UCX_SET_RESOURCE_TYPE {
                    u.unit.mResourceType = ty as u32;
                } else {
                    u.unit.mResourceAmount = amount;
                }
            })?;
            0
        }
        EE_UNITS_UCX_COMPLEX_FIELD_OF => x.o()?.complex_unit_handle() as i64,
        EE_UNITS_UCX_CARGO_OF => x.o()?.cargo_handle(b as u32 as usize) as i64,
        EE_UNITS_UCX_TILE_ADD => host(x, EE_UNITS_UCG_TILE_ADD, x.a, b, c, f),
        EE_UNITS_UCX_TILE_REMOVE => host(x, EE_UNITS_UCG_TILE_REMOVE, x.a, b, c, f),
        _ => return None,
    })
}
