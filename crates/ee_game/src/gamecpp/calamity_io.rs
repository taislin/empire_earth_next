//! Calamity serialization, updates, and the game implementation of the
//! simulation's typed contagion operations.

use std::ffi::c_void;

use ee_sim::tech::calamity_record::*;
use ee_sim::tech::calamity_update::{EeCalamityCall, EeCalamityParams, EeCalamityState};
use ee_sim::tech::contagion_save::*;
use ee_sim::tech::contagion_store::*;
use ee_sim::tech::ffi::{ee_calamity_start, ee_calamity_stop, ee_calamity_update};

use super::calamity::{calamity_call, ee_gamecpp_calamity_set_state, ee_gamecpp_calamity_state};
use super::calamity_hosts::*;
use super::persistent::Pf;
use ee_base::fs::CppFile;
use ee_data::value_codecs::{point_3d_load, point_3d_save, rect_load, rect_save};

use super::P;

/// `kErrorOK` (lle_enums.h).
const ERROR_OK: i32 = 0;

/// The I/O context of one calamity's Load or Save.
struct CalamityIoCtx<'a> {
    db: &'a ee_sim::tech::calamity_record::Calamities,
    calamity: P,
    file: Pf,
    loading: bool,
}

impl ee_sim::tech::calamity_record::CalamityIo for CalamityIoCtx<'_> {
    fn read_ulong(&mut self, out: &mut u32) -> i32 {
        self.file.read_ulong(out) as i32
    }
    fn read_long(&mut self, out: &mut i32) -> i32 {
        self.file.read_long(out) as i32
    }
    fn read_f32(&mut self, out: &mut f32) -> i32 {
        self.file.read_f32(out) as i32
    }
    fn read_bool(&mut self, out: &mut bool) -> i32 {
        self.file.read_bool(out) as i32
    }
    fn write_ulong(&mut self, value: u32) -> i32 {
        self.file.write_ulong(value) as i32
    }
    fn write_long(&mut self, value: i32) -> i32 {
        self.file.write_long(value) as i32
    }
    fn write_f32(&mut self, value: f32) -> i32 {
        self.file.write_f32(value) as i32
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.file.write_bool(value) as i32
    }
}
impl CalamityFile for CalamityIoCtx<'_> {
    fn target_id(&mut self) -> u32 {
        unit_id_or_none(crate::gamecpp::records::cal_links(self.calamity).mTargetUnit as P)
    }
    fn caster_id(&mut self) -> u32 {
        unit_id_or_none(crate::gamecpp::records::cal_links(self.calamity).mCasterUnit as P)
    }

    fn rectangle(&mut self) -> i32 {
        let r = &mut crate::gamecpp::records::cal_links(self.calamity).mRectangle;
        let file = CppFile(self.file.0 as *mut c_void);
        if self.loading {
            rect_load(r, file)
        } else {
            rect_save(r, file)
        }
    }
    fn target_location(&mut self) -> i32 {
        point_io(
            &mut crate::gamecpp::records::cal_links(self.calamity).mTargetLocation,
            self.file.0 as *mut c_void,
            self.loading,
        )
    }
    fn shake_location(&mut self) -> i32 {
        point_io(
            &mut crate::gamecpp::records::cal_links(self.calamity).mShakeLocation,
            self.file.0 as *mut c_void,
            self.loading,
        )
    }
    fn effect_generation(&mut self) -> i32 {
        effect_generations(self.calamity, self.file, self.loading)
    }
    fn class(&mut self) -> i32 {
        ee_gamecpp_calamity_io_class(self.db, self.calamity as *mut c_void, self.file.0 as *mut c_void, self.loading)
    }
    fn tile_x(&mut self) -> i32 {
        ee_gamecpp_calamity_io_tile(self.calamity as *mut c_void, self.file.0 as *mut c_void, self.loading, false)
    }
    fn tile_y(&mut self) -> i32 {
        ee_gamecpp_calamity_io_tile(self.calamity as *mut c_void, self.file.0 as *mut c_void, self.loading, true)
    }
    fn effect_handle(&mut self) -> i32 {
        let handle = &mut crate::gamecpp::records::cal_links(self.calamity).mEffectHandle;
        if self.loading {
            let mut value = handle.mValue;
            let result = self.file.read_ulong(&mut value) as i32;
            handle.mValue = value;
            result
        } else {
            self.file.write_ulong(handle.mValue) as i32
        }
    }
}

/// A location's `Load` or `Save` (GE3DPoint: three floats).
fn point_io(p: &mut ee_base::math::types::Ge3DPoint, file: *mut c_void, loading: bool) -> i32 {
    if loading {
        point_3d_load(p, CppFile(file))
    } else {
        point_3d_save(p, CppFile(file))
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
pub fn ee_gamecpp_calamity_io(
    db: &ee_sim::tech::calamity_record::Calamities,
    calamity: *mut c_void,
    file: *mut c_void,
    loading: bool,
) -> i32 {
    let c = calamity as P;
    let mut io = CalamityIoCtx { db, calamity: c, file: Pf(file as P), loading };
    let fields = super::records::ref_mut(crate::gamecpp::records::cal_fields(c));
    if loading {
        let mut f = *fields;
        let result = ee_sim::tech::calamity_record::load(&mut io, &mut f);
        *fields = f;
        result
    } else {
        let f = *fields;
        ee_sim::tech::calamity_record::save(&mut io, &f)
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

/// The active phase owns its input, including the time step only for updates.
pub fn class_run(
    owner: &crate::sim_world::WorldCell,
    env: &ee_sim::world::environment::Environment,
    phase: ee_sim::tech::calamity_class::Phase,
    class: P,
    calamity: P,
    params: &EeCalamityParams,
    sounds: [P; 2],
) -> i32 {
    use ee_sim::tech::calamity_class::Phase;
    let mut host =
        CalHost { class, calamity, sounds, units: Vec::new(), pending: 0, tiles: Vec::new(), scratch: Vec::new() };
    let mut state = ee_gamecpp_calamity_state(calamity as *mut c_void);
    let call = |s: &mut EeCalamityState, c: &EeCalamityCall| calamity_call(owner, env, &mut host, s, c);
    let r = match phase {
        Phase::Start => ee_calamity_start(params, &mut state, call) as i32,
        Phase::Stop => {
            ee_calamity_stop(params, &mut state, call);
            0
        }
        Phase::Update { elapsed } => ee_calamity_update(params, &mut state, elapsed, call) as i32,
    };
    ee_gamecpp_calamity_set_state(&state, calamity as *mut c_void);
    r
}

/// Simulation owns the helpers and runs the spread algorithm. Game operations
/// run synchronously so capture events and unit reference changes stay ordered.
pub(crate) struct GameContagion;

impl ContagionWorld for GameContagion {
    fn reference(&mut self, unit: u64, on: bool) {
        if on {
            super::unit_reference(unit as P)
        } else {
            super::unit_dereference(unit as P)
        }
    }

    fn mark(&mut self, unit: u64, calamity: u64, on: bool) {
        let cx = super::records::complex_of(unit as P);
        if cx != 0 {
            let class = super::records::cal_links(calamity as P).mClass as P;
            let flags = super::records::kl_mut(class).mClassFlags;
            let bits = &mut super::records::cx(cx).mCalamityFlags;
            if on {
                *bits |= flags;
            } else {
                *bits &= !flags;
            }
        }
    }

    fn infect(&mut self, functor: u64, unit: u64, calamity: u64) {
        super::calamity_objects::functor_infect(functor as P, unit as P, calamity as P);
    }
    fn cure(&mut self, functor: u64, unit: u64, calamity: u64) {
        super::calamity_objects::functor_cure(functor as P, unit as P, calamity as P);
    }
    fn apply(&mut self, functor: u64, unit: u64, calamity: u64, elapsed: f32) {
        super::calamity_objects::functor_apply(functor as P, unit as P, elapsed, calamity as P);
    }
    fn functor_update(&mut self, functor: u64, calamity: u64, elapsed: f32) {
        super::calamity_objects::functor_update(functor as P, elapsed, calamity as P);
    }
    fn near(&mut self, unit: u64, radius: f32, out: &mut Vec<u64>) {
        let at = super::gameops_direct::unit_position(unit as P);
        if super::records::cx(unit as P).mContainer.is_some() {
            return;
        }
        let [bottom, left, right, top] = near_area(at, radius);
        ee_sim::units::uu_ffi::collect_units((left, top, right, bottom), out);
    }
    fn can_infect(&mut self, functor: u64, unit: u64) -> bool {
        super::calamity_objects::functor_can_infect(functor as P, unit as P)
    }
    fn immune(&mut self, unit: u64) -> bool {
        let record = self.unit(unit);
        let Some(effect) = ee_sim::units::cu_world::immunity_graphic(record.complex) else { return false };
        self.capture(EE_CONTAGION_EVENT_NEW, record.id as i32, 2, 0.0, 0.0);
        if effect != 0 {
            super::gameops_direct::eff_unit(record.complex as P, &[effect as i64, 0, 0, 0, 0], &[]);
        }
        true
    }
    fn unit_by_id(&mut self, id: u32) -> u64 {
        super::map::world_unit(i64::from(id)) as u64
    }
    fn calamity_checksum(&mut self, calamity: u64) -> i32 {
        super::calamity_objects::ee_gamecpp_calamity_checksum(calamity as *mut c_void)
    }
    fn calamity_functor(&mut self, calamity: u64) -> u64 {
        let class = super::records::cal_links(calamity as P).mClass as P;
        super::records::kl_mut(class).mFunctor as P as u64
    }
    fn calamity_dump(&mut self, calamity: u64, file: u64) {
        super::calamity_objects::calamity_dump(calamity as P, file as P);
    }
    fn text(&mut self, file: u64, text: &str) {
        super::write_dump_text(file as P, text);
    }
    fn number(&mut self, file: u64, number: ContagionNumber<'_>) -> i32 {
        let f = Pf(file as P);
        (match number {
            ContagionNumber::ReadUlong(v) => f.read_ulong(v),
            ContagionNumber::ReadLong(v) => f.read_long(v),
            ContagionNumber::ReadFloat(v) => f.read_f32(v),
            ContagionNumber::WriteUlong(v) => f.write_ulong(v),
            ContagionNumber::WriteLong(v) => f.write_long(v),
            ContagionNumber::WriteFloat(v) => f.write_f32(v),
        }) as i32
    }
    fn capture(&mut self, kind: i32, a: i32, b: i32, x: f32, y: f32) {
        super::calamity_capture::ee_gamecpp_capture_contagion_event(kind, a, b, x, y);
    }
}
