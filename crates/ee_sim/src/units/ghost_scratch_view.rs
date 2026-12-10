//! The placement ghosts' host's scratch values, kept here (the units' lane, round 14): EEGhostUnit.cpp's file
//! statics that one statement filled and the next read back (the fill square's and the preview's points, the picked
//! tile and its x and y, the wall piece's flag, the load's and save's file and value) are this thread's cells. The
//! statements that only stored or read them are answered here; the ones that still call C++ go to
//! `ee_units_ghost_host` with the cell's address in an operand the original left unused. ghost_body.rs's `Game`
//! asks [`ghost_scratch_view`] before [`ghost_view`](super::ghost_view::ghost_view).

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::cell::{Cell, RefCell};
use std::os::raw::c_void;

use crate::units::ghost_body::*;
use crate::units::ghost_make::*;
use crate::units::ghost_more::*;
use crate::units::obj_fields::{with_ghost, with_ghost_mut};
use ee_base::math::types::GeTransformation;

thread_local! {
    /// the fill square's position (`GE3DPoint(theGhost->mTransformation)`)
    static FILL: Cell<[f32; 3]> = const { Cell::new([0.0; 3]) };
    /// the preview's position
    static POSITION: Cell<[f32; 3]> = const { Cell::new([0.0; 3]) };
    /// the picked tile (an `EETile*`, not read) and the picked x and y
    static TILE: Cell<usize> = const { Cell::new(0) };
    static XY: Cell<[i32; 2]> = const { Cell::new([0; 2]) };
    /// `EEGetWallPiecePart`'s flag
    static PIECE: Cell<bool> = const { Cell::new(false) };
    /// the load's and save's file (an `FSFile*`) and the value read
    static FILE: Cell<u64> = const { Cell::new(0) };
    static VALUE: Cell<u32> = const { Cell::new(0) };
    /// the gate part's turned copy of the ghost's transformation (units round 15: was `sGhostTransform`)
    static TRANSFORM: Cell<GeTransformation> = Cell::new(GeTransformation::default());
    /// the gate preview's tiles (units round 16: was `sGhostPoints`)
    static POINTS: RefCell<Vec<[i32; 2]>> = const { RefCell::new(Vec::new()) };
    /// the checksum entry's text (units round 16: was `sGhostText`)
    static TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The ghost's player's `mPlayerID` (`%ld`).
fn player_id(ghost: u64) -> i32 {
    let player = with_ghost(ghost, |g| g.fields.mPlayer.raw() as u64).unwrap_or(0);
    crate::units::host_fwd::player_id_of(player) as i32
}

fn host(op: i32, ghost: u64, a: u64, b: i64, c: i64) -> i64 {
    (crate::host::game().ee_units_ghost_host)(op, ghost, a, b, c)
}

/// ghost_more.rs's body `what` on the ghost (`b` its value)
fn more(what: i32, ghost: u64, b: i64) -> i64 {
    crate::units::ghost_more::game::run_ghost_more(what, ghost, (0, b, 0));
    0
}

fn addr<T>(cell: &'static std::thread::LocalKey<Cell<T>>) -> u64 {
    cell.with(|c| c.as_ptr() as usize as u64)
}

/// The statement `op` when it is one of the scratch values'.
pub(crate) fn ghost_scratch_view(op: i32, ghost: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    let fl = |v: i64| f32::from_bits(v as u32);
    Some(match op {
        // `UMCeil(b)` (round to nearest, then up when below), as a float
        EE_UNITS_GHOST_UM_CEIL => {
            let v = fl(b);
            let mut r = ee_base::math::um::lrintf(v) as i32;
            if (r as f32) < v {
                r += 1;
            }
            i64::from((r as f32).to_bits())
        }
        // `EEIsLandTerrain(b)`: not deep or shallow water, cliff or space
        EE_UNITS_GHOST_IS_LAND_TERRAIN => i64::from(!matches!(b as i32, 1 | 10 | 9 | 12)),
        EE_UNITS_GHOST_NUM_GHOSTS => crate::app::ghosts::ee_app_ghost_count() as u32 as i64,
        EE_UNITS_GHOST_ADD => {
            if let Some(g) = crate::units::obj_fields::ghost_id(ghost) {
                crate::app::ghosts::push(g);
            }
            0
        }
        // Rust's answer directly with the scratch position by value (no raw cell pointer).
        EE_UNITS_GHOST_CAN_PLACE_AT => {
            let (player, cls_id) =
                with_ghost(ghost, |g| (g.fields.mPlayer.raw() as u64, g.fields.mUnitClass)).unwrap_or((0, None));
            let class = crate::units::host_fwd::class_fields_opt(crate::units::rec::class_handle(cls_id))
                .map_or(0, |k| k.mUnitType) as i32;
            i64::from(crate::units::uu_adapt::ee_units_uu_can_place_at(
                crate::units::host_fwd::free_camera() != 0,
                player,
                class,
                FILL.get(),
                b as i32,
                c as i32,
                false,
                0,
            ))
        }
        EE_UNITS_GHOST_POSITION_RESET => {
            POSITION.set([0.0; 3]);
            0
        }
        EE_UNITS_GHOST_POINT_UNIT_OR_TILE => host(op, ghost, a, addr(&TILE) as i64, addr(&POSITION) as i64),
        EE_UNITS_GHOST_POSITION => i64::from(POSITION.get()[b as usize].to_bits()),
        EE_UNITS_GHOST_SET_POSITION_PART => {
            let mut p = POSITION.get();
            p[b as usize] = f32::from_bits(c as u32);
            POSITION.set(p);
            0
        }
        EE_UNITS_GHOST_LOCATION_TO_TILE => {
            let (cls_id, mut tx, mut ty) = crate::units::obj_fields::with_ghost(ghost, |g| {
                (g.fields.mUnitClass, g.fields.mTileX, g.fields.mTileY)
            })
            .unwrap_or((None, 0, 0));
            let cls = crate::units::rec::class_handle(cls_id);
            crate::units::uck_dispatch::game::location_to_tile(cls, POSITION.get(), &mut tx, &mut ty);
            crate::units::obj_fields::with_ghost_mut(ghost, |g| {
                g.fields.mTileX = tx;
                g.fields.mTileY = ty;
            });
            0
        }
        EE_UNITS_GHOST_POINT_TILE_XY => host(op, ghost, a, addr(&TILE) as i64, addr(&XY) as i64),
        EE_UNITS_GHOST_SCRATCH_XY => XY.get()[b as usize] as i64,
        EE_UNITS_GHOST_PIECE_FLAG => i64::from(PIECE.get()),
        EE_UNITS_GHOST_TURN_GATE_PART => {
            let mut t = TRANSFORM.get();
            let animation = crate::units::ucn_noted::turn_gate_part(&mut t, b as i32, c as i32);
            TRANSFORM.set(t);
            more(EE_UNITS_GHOST_M_DO_SET_ANIMATION, ghost, animation as i64)
        }
        // units round 16: the C++ statements that were one Rust call
        EE_UNITS_GHOST_SET_FARM_SLOT => more(EE_UNITS_GHOST_M_DO_SET_FARM_SLOT_TILE, ghost, b),
        EE_UNITS_GHOST_SET_ANIMATION => more(EE_UNITS_GHOST_M_DO_SET_ANIMATION, ghost, b),
        EE_UNITS_GHOST_SCRATCH_POINTS_CLEAR => {
            POINTS.with_borrow_mut(Vec::clear);
            0
        }
        EE_UNITS_GHOST_GATE_TILES => {
            POINTS.with_borrow_mut(|p| {
                crate::units::ucn_noted::wall_gate_tiles_into(b as i32 as i32, c as i32 as i32, a as i32 as i32, p)
            });
            0
        }
        EE_UNITS_GHOST_SCRATCH_POINT => POINTS.with_borrow(|p| i64::from(p[b as usize][if c == 0 { 0 } else { 1 }])),
        EE_UNITS_GHOST_M_CHECKSUM_PLAYER_TEXT => {
            let text = format!("The Ghost Unit Player Number was: {}", player_id(ghost));
            TEXT.set(text.into_bytes());
            0
        }
        EE_UNITS_GHOST_M_SET_FILE => {
            FILE.set(a);
            0
        }
        EE_UNITS_GHOST_M_READ_ULONG => {
            let mut io = crate::units::player_save::EeUnitsPlayerSaveIo::default();
            let r = crate::units::save_prim::game::ee_units_save_primitive(
                crate::units::player_save::SaveCtx(FILE.get() as usize),
                crate::units::player_save::EE_UNITS_PLAYER_SAVE_READ_ULONG,
                &mut io,
            );
            VALUE.set(io.i as u32);
            i64::from(r)
        }
        EE_UNITS_GHOST_M_VALUE => VALUE.get() as i64,
        EE_UNITS_GHOST_M_WRITE_ULONG | EE_UNITS_GHOST_M_WRITE_PLAYER_ID => host(op, ghost, FILE.get(), b, c),
        EE_UNITS_GHOST_POSITION_FROM_TRANSFORM => {
            let m = with_ghost(ghost, |g| g.transformation.m)?;
            FILL.set([m[0][3], m[1][3], m[2][3]]);
            0
        }
        EE_UNITS_GHOST_SET_YAW => {
            with_ghost_mut(ghost, |g| {
                g.transformation.set_orientation(ee_base::math::transform::RotationOrder::Ypr, fl(b), 0.0, 0.0);
            })?;
            0
        }
        EE_UNITS_GHOST_SET_POSITION => {
            let [x, y, z] = POSITION.get();
            with_ghost_mut(ghost, |g| {
                let m = &mut g.transformation.m;
                (m[0][3], m[1][3], m[2][3]) = (x, y, z);
            })?;
            0
        }
        EE_UNITS_GHOST_SET_POSITION_XYZ => {
            with_ghost_mut(ghost, |g| {
                let m = &mut g.transformation.m;
                (m[0][3], m[1][3], m[2][3]) = (fl(b), fl(c), fl(a as i64));
            })?;
            0
        }
        EE_UNITS_GHOST_SET_X | EE_UNITS_GHOST_SET_Y | EE_UNITS_GHOST_SET_Z => {
            let row = match op {
                EE_UNITS_GHOST_SET_X => 0,
                EE_UNITS_GHOST_SET_Y => 1,
                _ => 2,
            };
            with_ghost_mut(ghost, |g| g.transformation.m[row][3] = fl(b))?;
            0
        }
        EE_UNITS_GHOST_M_LOAD_CLASS_MEDIA => {
            crate::units::player_rest::game::ee_units_player_rest(
                a as usize as *mut c_void,
                crate::units::player_rest::EE_UNITS_PLAYER_REST_MEDIA_CHECK,
                b as i32 as i64 as u64,
                0,
                0,
            );
            0
        }
        EE_UNITS_GHOST_WALL_PIECE_PART => {
            let mut flag = PIECE.get();
            let part = crate::units::ucb_release::game::ee_units_ucb_wall_piece_part(b as i32, &mut flag);
            PIECE.set(flag);
            i64::from(part)
        }
        EE_UNITS_GHOST_SCRATCH_TRANSFORM_GET => {
            let tr = with_ghost(ghost, |g| g.transformation)?;
            TRANSFORM.set(tr);
            0
        }
        EE_UNITS_GHOST_SCRATCH_TRANSFORM_SET => {
            let tr = TRANSFORM.get();
            with_ghost_mut(ghost, |g| g.transformation = tr)?;
            0
        }
        EE_UNITS_GHOST_ORIENT_WALL => {
            let set = with_ghost_mut(ghost, |g| {
                crate::units::uu_ffi::orient_wall_piece(&mut g.transformation, b as i32 as i32)
            })?;
            more(EE_UNITS_GHOST_M_DO_SET_ANIMATION, ghost, set as i64)
        }
        EE_UNITS_GHOST_M_CHECKSUM_CLASS_TEXT => {
            let cid = with_ghost(ghost, |g| g.fields.mUnitClass).flatten();
            let mut text = b"The Object Type was ".to_vec();
            if let Some(cid) = cid {
                crate::world::game_hooks::with_world(|w| {
                    if let Some(cls) = w.class(cid) {
                        text.extend_from_slice(cls.name_str().as_bytes());
                    }
                });
            }
            TEXT.set(text);
            0
        }
        _ => return None,
    })
}
