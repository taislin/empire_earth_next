//! The calamities' C++ glue in Rust (were EECalamity.cpp's `EECalamityIoCall` and the Load/Save frames,
//! EECalamityUpdate.cpp's `EECalamityRun`, EEContagionManager.cpp's `ee_contagion_world`): the saved game's I/O
//! switch of a calamity's record, a class's run over its host (the class, the calamity, the two sounds, the searches'
//! vectors: a C++ `EECalamityUpdateHost` made and deleted around the run, the calamity's members in and out), and
//! the world under the Rust contagion manager. The calamity's members are its records (game core 26: were
//! EEContagionManager.cpp's `EECore11OpC5` cases).

use std::ffi::c_void;

use ee_sim::tech::calamity_record::*;
use ee_sim::tech::calamity_update::{EeCalamityCall, EeCalamityParams, EeCalamityReply, EeCalamityState};
use ee_sim::tech::contagion_save::*;
use ee_sim::tech::contagion_store::*;
use ee_sim::tech::ffi::{ee_calamity_start, ee_calamity_stop, ee_calamity_update};

use super::calamity::{ee_gamecpp_calamity_call, ee_gamecpp_calamity_set_state, ee_gamecpp_calamity_state};
use super::calamity_hosts::*;
use super::persistent::Pf;
use ee_render::geval::values::{ee_ge_3d_point_load, ee_ge_3d_point_save, ee_ge_rect_load, ee_ge_rect_save};

use super::P;

/// `kErrorOK`, `kErrorFailed` (lle_enums.h).
const ERROR_OK: i32 = 0;
const ERROR_FAILED: i32 = 9;

/// The I/O context of one calamity's Load or Save.
struct CalamityIo {
    calamity: P,
    file: Pf,
    loading: bool,
}

/// The calamity record's I/O (ee_sim calamity_record.rs `EE_CALAMITY_IO_*`): the numbers through the FSFile overload
/// the original called, the members by part.
unsafe extern "C" fn calamity_io_call(ctx: *mut c_void, op: u32, value: *mut c_void) -> i32 {
    let io = &*(ctx as *const CalamityIo);
    let (c, f, l) = (io.calamity, io.file, io.loading);
    let file = f.0 as *mut c_void;
    match op {
        EE_CALAMITY_IO_READ_ULONG => f.read_ulong(&mut *(value as *mut u32)) as i32,
        EE_CALAMITY_IO_READ_LONG => f.read_long(&mut *(value as *mut i32)) as i32,
        EE_CALAMITY_IO_READ_FLOAT => f.read_f32(&mut *(value as *mut f32)) as i32,
        EE_CALAMITY_IO_READ_BOOL => f.read_bool(&mut *(value as *mut bool)) as i32,
        EE_CALAMITY_IO_WRITE_ULONG => f.write_ulong(*(value as *const u32)) as i32,
        EE_CALAMITY_IO_WRITE_LONG => f.write_long(*(value as *const i32)) as i32,
        EE_CALAMITY_IO_WRITE_FLOAT => f.write_f32(*(value as *const f32)) as i32,
        EE_CALAMITY_IO_WRITE_BOOL => f.write_bool(*(value as *const bool)) as i32,
        EE_CALAMITY_IO_RECTANGLE => {
            let r = &mut crate::gamecpp::records::cal_links(c).mRectangle;
            if l {
                ee_ge_rect_load(r, file)
            } else {
                ee_ge_rect_save(r, file)
            }
        }
        EE_CALAMITY_IO_TARGET_LOCATION => {
            point_io(&raw mut crate::gamecpp::records::cal_links(c).mTargetLocation, file, l)
        }
        EE_CALAMITY_IO_SHAKE_LOCATION => {
            point_io(&raw mut crate::gamecpp::records::cal_links(c).mShakeLocation, file, l)
        }
        EE_CALAMITY_IO_EFFECT_GENERATION => effect_generations(c, f, l),
        EE_CALAMITY_IO_CLASS => ee_gamecpp_calamity_io_class(c as *mut c_void, f.0 as *mut c_void, l),
        EE_CALAMITY_IO_TARGET_ID => {
            *(value as *mut u32) = unit_id_or_none(crate::gamecpp::records::cal_links(c).mTargetUnit as P);
            ERROR_OK
        }
        EE_CALAMITY_IO_CASTER_ID => {
            *(value as *mut u32) = unit_id_or_none(crate::gamecpp::records::cal_links(c).mCasterUnit as P);
            ERROR_OK
        }
        EE_CALAMITY_IO_TILE_X => ee_gamecpp_calamity_io_tile(c as *mut c_void, f.0 as *mut c_void, l, false),
        EE_CALAMITY_IO_TILE_Y => ee_gamecpp_calamity_io_tile(c as *mut c_void, f.0 as *mut c_void, l, true),
        EE_CALAMITY_IO_EFFECT_HANDLE => {
            // `Read`/`Write` of the handle's 32-bit value
            let handle = &mut crate::gamecpp::records::cal_links(c).mEffectHandle;
            if l {
                let mut v = handle.mValue as u32;
                let r = f.read_ulong(&mut v) as i32;
                handle.mValue = v as u32;
                r
            } else {
                f.write_ulong(handle.mValue as u32) as i32
            }
        }
        _ => ERROR_FAILED,
    }
}

/// A location's `Load` or `Save` (GE3DPoint: three floats).
unsafe fn point_io(p: *mut ee_base::math::types::Ge3DPoint, file: *mut c_void, loading: bool) -> i32 {
    if loading {
        ee_ge_3d_point_load(&mut *p, file)
    } else {
        ee_ge_3d_point_save(&*p, file)
    }
}

/// `unit != NULL ? unit->GetUnitID() : -1` (an id as unsigned long).
fn unit_id_or_none(unit: P) -> u32 {
    if unit == 0 {
        u32::MAX
    } else {
        crate::gamecpp::records::rts(unit).mUnitID
    }
}

/// The effect generations as `FSLoadVector` / `FSSaveVector` (ee/EEVectorIO.h) read and wrote them: the count, then
/// each `long`; a load appends to the six the construction made; the last read's result, the first write error.
fn effect_generations(c: P, f: Pf, loading: bool) -> i32 {
    if loading {
        let mut size: u32 = 0;
        let mut result = f.read_ulong(&mut size) as i32;
        let mut element: i32 = 0;
        for _ in 0..size {
            result = f.read_long(&mut element) as i32;
            super::records::cal_tail(c).mEffectGeneration.push(element);
        }
        return result;
    }
    let values = super::records::cal_tail(c).mEffectGeneration.clone();
    let mut result = f.write_ulong(values.len() as u32) as i32;
    for v in values {
        if result != ERROR_OK {
            break;
        }
        result = f.write_long(v) as i32;
    }
    result
}

/// EECalamity::Load (`loading`) or Save: the calamity's record read from or written to the saved game (the class by
/// id; target and caster as ids, -1 if none); the first error.
///
/// # Safety
/// `calamity` and `file` are live.
pub unsafe fn ee_gamecpp_calamity_io(calamity: *mut c_void, file: *mut c_void, loading: bool) -> i32 {
    let c = calamity as P;
    let mut io = CalamityIo { calamity: c, file: Pf(file as P), loading };
    let ffi = EeCalamityIoFfi { ctx: core::ptr::from_mut(&mut io).cast(), call: Some(calamity_io_call) };
    let fields = crate::gamecpp::records::cal_fields(c);
    if loading {
        let mut f = *fields;
        let result = ee_sim::tech::calamity_record::load_ffi(&mut f, ffi);
        *fields = f;
        result
    } else {
        let f = *fields;
        ee_sim::tech::calamity_record::save_ffi(&f, ffi)
    }
}

/// A class's run's host (game core round 25: Rust's; was ee/EECalamityUpdate.h's C++ `EECalamityUpdateHost`, made
/// and deleted around each run): the class, the calamity, its class's sound and secondary sound (UpdateSound's), the
/// last units-near search, a class step's object for its next step (the cloak's area effect), the steps' tile
/// searches and their own unit searches.
pub struct CalHost {
    pub class: P,
    pub calamity: P,
    pub sounds: [P; 2],
    pub units: Vec<u64>,
    pub pending: P,
    pub tiles: Vec<ee_sim::units::uu_tiles::Tile>,
    pub scratch: Vec<u64>,
}

/// A class's run (`which`: ee_sim calamity_class.rs `EE_CALAMITY_RUN_*`) over its host: the class, the calamity and
/// the two sounds in a new [`CalHost`], the calamity's members read before and written after.
pub fn class_run(which: u32, class: P, calamity: P, params: &EeCalamityParams, sounds: [P; 2], elapsed: f32) -> i32 {
    let mut host =
        CalHost { class, calamity, sounds, units: Vec::new(), pending: 0, tiles: Vec::new(), scratch: Vec::new() };
    // SAFETY: the live calamity; the host lives through the run
    unsafe {
        let mut state = ee_gamecpp_calamity_state(calamity as *mut c_void);
        let ctx = core::ptr::from_mut(&mut host).cast::<c_void>();
        let call = |s: &mut EeCalamityState, c: &EeCalamityCall| {
            let mut reply = EeCalamityReply::default();
            ee_gamecpp_calamity_call(ctx, s, c, &mut reply);
            reply
        };
        let r = match which {
            ee_sim::tech::calamity_class::EE_CALAMITY_RUN_START => ee_calamity_start(params, &mut state, call) as i32,
            ee_sim::tech::calamity_class::EE_CALAMITY_RUN_STOP => {
                ee_calamity_stop(params, &mut state, call);
                0
            }
            _ => ee_calamity_update(params, &mut state, elapsed, call) as i32,
        };
        ee_gamecpp_calamity_set_state(&state, calamity as *mut c_void);
        r
    }
}

/// Two complex units' locations' squared distance (`mPhysicalModel.GetLocation().DistanceSquaredTo(..)`).
#[cfg_attr(test, allow(dead_code))]
fn location_distance_squared(a: u64, b: u64) -> f32 {
    use ee_base::math::types::GeTransformation;
    // SAFETY: a read of two live complex units (the contagion's units)
    let t = crate::gamecpp::records::world_read();
    // SAFETY: as above
    let at = |u: u64| unsafe { ee_sim::world::view::UnitView::of(&t, u) }.map_or([[0.0; 4]; 4], |v| v.transform());
    GeTransformation { m: at(a) }.distance_squared_to(&GeTransformation { m: at(b) })
}

/// A float's bits as the world answers it.
fn float_bits(v: f32) -> i64 {
    v.to_bits() as i64
}

/// The contagion manager's file I/O (`ContagionNumber`).
fn contagion_file(f: Pf, number: ContagionNumber<'_>) -> i64 {
    match number {
        ContagionNumber::ReadUlong(v) => f.read_ulong(v),
        ContagionNumber::ReadLong(v) => f.read_long(v),
        ContagionNumber::ReadFloat(v) => f.read_f32(v),
        ContagionNumber::WriteUlong(v) => f.write_ulong(v),
        ContagionNumber::WriteLong(v) => f.write_long(v),
        ContagionNumber::WriteFloat(v) => f.write_f32(v),
    }
}

/// The contagion world's export, out of the generated headers (ee_sim's tech.h declares it: the Rust store calls it).
/// cbindgen:ignore
pub(crate) mod world {
    use super::*;

    /// The world under the Rust contagion manager and helpers (ee_sim contagion_store.rs `EE_CONTAGION_WORLD_*`): each
    /// op the original helper's or manager's statement on the units, functors and calamities by address.
    #[cfg_attr(test, allow(dead_code))]
    pub fn ee_contagion_world(op: u32, a: u64, b: u64, c: u64, x: f32, io: EeContagionWorldIo<'_>) -> i64 {
        use crate::gamecpp::calamity_objects as fo;
        let (pa, ia, ib) = (a as P, a as i64, b as i64);
        // SAFETY: `a`, `b`, `c` are live game handles for `op`; `io` is a safe typed Rust payload.
        unsafe {
            match op {
                EE_CONTAGION_WORLD_REFERENCE => ee_gamecpp_contagion_reference(a, b),
                EE_CONTAGION_WORLD_MARK => ee_gamecpp_contagion_mark(a, b, c),
                // the functor's steps by path (calamity_objects.rs)
                EE_CONTAGION_WORLD_INFECT => {
                    fo::ee_gamecpp_functor_infect(a as P as *mut c_void, b as P as *mut c_void, c as P as *mut c_void);
                    0
                }
                EE_CONTAGION_WORLD_CURE => {
                    fo::ee_gamecpp_functor_cure(a as P as *mut c_void, b as P as *mut c_void, c as P as *mut c_void);
                    0
                }
                EE_CONTAGION_WORLD_APPLY => {
                    fo::ee_gamecpp_functor_apply(
                        a as P as *mut c_void,
                        b as P as *mut c_void,
                        x,
                        c as P as *mut c_void,
                    );
                    0
                }
                EE_CONTAGION_WORLD_FUNCTOR_UPDATE => {
                    fo::ee_gamecpp_functor_update(a as P as *mut c_void, x, c as P as *mut c_void);
                    0
                }
                EE_CONTAGION_WORLD_NEAR => {
                    if let EeContagionWorldIo::Near(out) = io {
                        ee_gamecpp_contagion_near(a, x, out)
                    } else {
                        0
                    }
                }
                EE_CONTAGION_WORLD_CAN_INFECT => fo::functor_can_infect(pa, b as P) as i64,
                EE_CONTAGION_WORLD_IMMUNE => ee_gamecpp_contagion_immune(a),
                EE_CONTAGION_WORLD_RANDOM => float_bits(crate::gamecpp::physics_random()),
                EE_CONTAGION_WORLD_DISTANCE => float_bits(location_distance_squared(a, b)),
                EE_CONTAGION_WORLD_UNIT => crate::gamecpp::map::world_unit(ia) as i64,
                EE_CONTAGION_WORLD_CALAMITY_CHECKSUM => {
                    crate::gamecpp::calamity_objects::ee_gamecpp_calamity_checksum(pa as *mut c_void) as i64
                }
                EE_CONTAGION_WORLD_CALAMITY_INDEX => ee_gamecpp_contagion_calamity_index(a),
                EE_CONTAGION_WORLD_CALAMITY_FUNCTOR => {
                    (*crate::gamecpp::records::kl_fields(crate::gamecpp::records::cal_links(pa).mClass as P)).mFunctor
                        as P as i64
                }
                EE_CONTAGION_WORLD_CALAMITY_DUMP => {
                    crate::gamecpp::calamity_objects::ee_gamecpp_calamity_dump(
                        pa as *mut c_void,
                        ib as P as *mut c_void,
                    );
                    0
                }
                EE_CONTAGION_WORLD_TEXT => {
                    if let EeContagionWorldIo::Text(text) = io {
                        let mut bytes = text.as_bytes().to_vec();
                        bytes.push(0);
                        crate::gamecpp::crt_fputs(b as P, bytes.as_ptr().cast());
                    }
                    0
                }
                EE_CONTAGION_WORLD_FILE => {
                    if let EeContagionWorldIo::Number(number) = io {
                        contagion_file(Pf(b as P), number)
                    } else {
                        ERROR_FAILED as i64
                    }
                }
                EE_CONTAGION_WORLD_CAPTURE => {
                    // CONT (TEST ONLY)
                    if let EeContagionWorldIo::Capture(y) = io {
                        crate::gamecpp::calamity_capture::ee_gamecpp_capture_contagion_event(
                            a as i32, b as i32, c as i32, x, y,
                        );
                    }
                    0
                }
                _ => {
                    ee_base::error::verify("C:\\EEX\\Empire Earth\\Calamities\\EEContagionManager.cpp", 1, "false");
                    0
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_float_bits_are_the_unsigned_word() {
        assert_eq!(float_bits(1.0), 0x3f80_0000);
        assert_eq!(float_bits(-0.0), 0x8000_0000);
        assert!(float_bits(-1.0) > 0);
    }

    #[test]
    fn an_unknown_calamity_io_op_fails_without_a_host_call() {
        let mut io = CalamityIo { calamity: 0, file: Pf(0), loading: true };
        let r = unsafe { calamity_io_call(core::ptr::from_mut(&mut io).cast(), 0xffff, std::ptr::null_mut()) };
        assert_eq!(r, ERROR_FAILED);
    }
}
