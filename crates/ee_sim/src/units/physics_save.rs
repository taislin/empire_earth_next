//! `EEPhysics`' saved state as a Rust record with its Load and Save (RUST_PLAN R5b.4, the twenty-eighth round): the
//! block `mCurrentTick` (+0x080 in the original) .. `mResourceTimerPending` (+0x0e8), the clocks, tick counters,
//! timing averages and the civilization timer's flags, is [`EeUnitsPhysicsSaved`], which the C++ class derives from
//! (`class EEPhysics : public RTSPhysics, public EeUnitsPhysicsSaved`, ee/EEPhysics.h): the members keep their names,
//! C++ types and order. `EEPhysics::Load` (two era bodies, the 0.206 game-over flag and the 0.250 resource timer) and
//! `Save` are [`load`] and [`save`] over the stream and the RTS seed, speed and counters.

#![allow(non_snake_case)]

use crate::units::save_prim::SaveIo;

/// `EEPhysics`' plain members (ee/EEPhysics.h), in the class's order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsPhysicsSaved {
    pub mCurrentTick: u32,
    pub mF84: f32,
    pub mTicksPerGameSecond: f32,
    pub mTickSeconds: f32,
    pub mTimeOfDayStep: f32,
    pub mGameClock: f32,
    pub mTickTime: f32,
    pub mAreaEffectsClock: f32,
    pub mShiftModeClock: f32,
    pub mTickTimeMs: i32,
    pub mTickStartTime: i32,
    pub mPreviousTickStartTime: i32,
    pub mTickRandom: i32,
    pub mNumTicksDone: u32,
    pub mTicksToProcess: u32,
    pub mTickGapSum: u32,
    pub mTickGapCount: u32,
    pub mTickWorkSum: u32,
    pub mTickWorkCount: u32,
    /// untouched by the constructor, its init and Load/Save
    pub mAutoSaveClock: i32,
    pub mGameTime: i32,
    pub mLD4: i32,
    pub mAveragePhysicsUpdateTime: i32,
    pub mAverageTimeBetweenPhysicsTicks: i32,
    pub mTimeOfDayRuns: bool,
    pub mGameStarted: bool,
    pub mBE2: bool,
    pub mCivTimerRuns: bool,
    pub mCivTimerFirstWarning: bool,
    pub mCivTimerSecondWarning: bool,
    pub mGameOver: bool,
    pub mBE7: bool,
    pub mResourceTimerPending: bool,
}

/// The single saved record for a game, shared with its physics worker.
/// Registration precedes worker construction. Publication lasts until the
/// worker has drained its messages, including the final shutdown tick.
#[derive(Debug, Default)]
pub struct SessionClock {
    // Milliseconds supplied by the game for UI sound throttling and media retirement.
    // This is not physics time and does not enter the save record.
    presentation_ms: std::sync::atomic::AtomicU32,
    saved: std::sync::Mutex<EeUnitsPhysicsSaved>,
    running: std::sync::atomic::AtomicBool,
}

impl SessionClock {
    /// Publish the timestamp carried by a new host input or physics tick.
    /// Replays can supply recorded timestamps or keep the offline default of zero.
    pub fn set_presentation_ms(&self, now: u32) {
        self.presentation_ms.store(now, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn presentation_ms(&self) -> u32 {
        self.presentation_ms.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn publish(&self) {
        self.running.store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn retire(&self) {
        self.running.store(false, std::sync::atomic::Ordering::Release);
    }

    /// Initialization and save/load also access the record before publication.
    pub fn saved(&self) -> EeUnitsPhysicsSaved {
        *self.saved.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn snapshot(&self) -> Option<EeUnitsPhysicsSaved> {
        self.running.load(std::sync::atomic::Ordering::Acquire).then(|| self.saved())
    }

    pub(crate) fn set_time_of_day_running(&self, enabled: bool) {
        if self.running.load(std::sync::atomic::Ordering::Acquire) {
            self.update(|saved| saved.mTimeOfDayRuns = enabled);
        }
    }

    /// Only modify fields here. Compute values and call into the engine
    /// outside the critical section, since those calls can read this clock.
    pub fn update(&self, edit: impl FnOnce(&mut EeUnitsPhysicsSaved)) {
        edit(&mut self.saved.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

/// `RTSPhysics::Load` (the base's part, first) and `RTSPhysics::Save`.
pub trait PhysicsSave: SaveIo {
    fn load_rts(&mut self) -> i32;
    fn save_rts(&mut self) -> i32;
}
const OK: i32 = 0;

/// `(long)` of a float as the x86 conversion does it (truncation; out of range or NaN: the integer indefinite).
fn truncate_long(value: f32) -> i32 {
    if value.is_nan() || value >= -(i32::MIN as f32) || value < i32::MIN as f32 {
        i32::MIN
    } else {
        value as i32
    }
}

/// A primitive read into a field (the field's value in, the read value out).
macro_rules! read {
    ($h:expr, $r:expr, $f:ident, $read:ident) => {{
        let mut v = $r.$f;
        let result = $h.$read(&mut v);
        $r.$f = v;
        result
    }};
}

/// `EEPhysics::Load`: the base's part, then the members in order while every read succeeds; up to 0.206 (minor
/// 0xce of major 0) the game-over flag is not saved and is cleared, later it is read, and from minor 0xfa the resource
/// timer follows. After the tick time its milliseconds are rounded (`UMFloatToLong`, as `UpdateTiming` does), after
/// the game clock the game time is its truncation; the two averages go through one carried `unsigned long`.
pub fn load(h: &mut impl PhysicsSave, r: &mut EeUnitsPhysicsSaved, major: u32, minor: u32) -> i32 {
    let old = major == 0 && minor <= 0xce;
    let mut value: u32 = 0;
    let mut result = h.load_rts();
    if result != OK {
        return result;
    }
    // the chain: each read only after the one before succeeded
    macro_rules! next {
        ($e:expr) => {
            if result == OK {
                result = $e;
            }
        };
    }
    next!(read!(h, r, mCurrentTick, read_ulong));
    next!(read!(h, r, mF84, read_float));
    next!(read!(h, r, mTicksPerGameSecond, read_float));
    next!(read!(h, r, mTickSeconds, read_float));
    next!(read!(h, r, mTimeOfDayStep, read_float));
    if result == OK {
        result = read!(h, r, mTickTime, read_float);
        r.mTickTimeMs = ee_base::math::um::lrintf(r.mTickTime) as i32;
    }
    next!(read!(h, r, mTickStartTime, read_long));
    next!(read!(h, r, mPreviousTickStartTime, read_long));
    next!(read!(h, r, mNumTicksDone, read_ulong));
    next!(read!(h, r, mTicksToProcess, read_ulong));
    next!(read!(h, r, mTickGapSum, read_ulong));
    next!(read!(h, r, mTickGapCount, read_ulong));
    next!(read!(h, r, mTickWorkSum, read_ulong));
    next!(read!(h, r, mTickWorkCount, read_ulong));
    if result == OK {
        result = read!(h, r, mGameClock, read_float);
        r.mGameTime = truncate_long(r.mGameClock);
    }
    if result == OK {
        result = h.read_ulong(&mut value);
        r.mAveragePhysicsUpdateTime = value as i32;
    }
    if result == OK {
        result = h.read_ulong(&mut value);
        r.mAverageTimeBetweenPhysicsTicks = value as i32;
    }
    next!(read!(h, r, mTimeOfDayRuns, read_bool));
    next!(read!(h, r, mAreaEffectsClock, read_float));
    next!(read!(h, r, mCivTimerRuns, read_bool));
    next!(read!(h, r, mCivTimerFirstWarning, read_bool));
    next!(read!(h, r, mCivTimerSecondWarning, read_bool));
    if old {
        r.mGameOver = false;
    } else {
        next!(read!(h, r, mGameOver, read_bool));
        if minor >= 0xfa {
            next!(read!(h, r, mResourceTimerPending, read_bool));
        }
    }
    result
}

/// `EEPhysics::Save`: the base's part, then the members in the load's order while every write succeeds (the two
/// averages as `unsigned long`s, the game-over flag and the resource timer always).
pub fn save(h: &mut impl PhysicsSave, r: &EeUnitsPhysicsSaved) -> i32 {
    let mut result = h.save_rts();
    macro_rules! next {
        ($e:expr) => {
            if result == OK {
                result = $e;
            }
        };
    }
    next!(h.write_ulong(r.mCurrentTick));
    next!(h.write_float(r.mF84));
    next!(h.write_float(r.mTicksPerGameSecond));
    next!(h.write_float(r.mTickSeconds));
    next!(h.write_float(r.mTimeOfDayStep));
    next!(h.write_float(r.mTickTime));
    next!(h.write_long(r.mTickStartTime));
    next!(h.write_long(r.mPreviousTickStartTime));
    next!(h.write_ulong(r.mNumTicksDone));
    next!(h.write_ulong(r.mTicksToProcess));
    next!(h.write_ulong(r.mTickGapSum));
    next!(h.write_ulong(r.mTickGapCount));
    next!(h.write_ulong(r.mTickWorkSum));
    next!(h.write_ulong(r.mTickWorkCount));
    next!(h.write_float(r.mGameClock));
    next!(h.write_ulong(r.mAveragePhysicsUpdateTime as u32));
    next!(h.write_ulong(r.mAverageTimeBetweenPhysicsTicks as u32));
    next!(h.write_bool(r.mTimeOfDayRuns));
    next!(h.write_float(r.mAreaEffectsClock));
    next!(h.write_bool(r.mCivTimerRuns));
    next!(h.write_bool(r.mCivTimerFirstWarning));
    next!(h.write_bool(r.mCivTimerSecondWarning));
    next!(h.write_bool(r.mGameOver));
    next!(h.write_bool(r.mResourceTimerPending));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::save_prim::Primitive;
    #[derive(Clone, Copy)]
    enum Value {
        U32(u32),
        I32(i32),
        F32(f32),
        Bool(bool),
    }
    #[derive(Default)]
    struct File {
        values: Vec<Value>,
        at: usize,
        fail_at: Option<usize>,
        primitives: usize,
        base_saved: bool,
    }
    impl PhysicsSave for File {
        fn load_rts(&mut self) -> i32 {
            assert_eq!(self.at, 0);
            0
        }
        fn save_rts(&mut self) -> i32 {
            assert_eq!(self.primitives, 0);
            self.base_saved = true;
            0
        }
    }
    impl SaveIo for File {
        fn transfer(&mut self, field: Primitive<'_>) -> i32 {
            self.primitives += 1;
            if self.fail_at == Some(self.primitives) {
                return 7;
            }
            match field {
                Primitive::WriteU32(v) => self.values.push(Value::U32(v)),
                Primitive::WriteI32(v) => self.values.push(Value::I32(v)),
                Primitive::WriteF32(v) => self.values.push(Value::F32(v)),
                Primitive::WriteBool(v) => self.values.push(Value::Bool(v)),
                _ => {
                    match (field, self.values[self.at]) {
                        (Primitive::ReadU32(v), Value::U32(w)) => *v = w,
                        (Primitive::ReadI32(v), Value::I32(w)) => *v = w,
                        (Primitive::ReadF32(v), Value::F32(w)) => *v = w,
                        (Primitive::ReadBool(v), Value::Bool(w)) => *v = w,
                        _ => panic!("wrong field type at {}", self.at),
                    }
                    self.at += 1;
                }
            }
            0
        }
    }
    fn sample() -> EeUnitsPhysicsSaved {
        EeUnitsPhysicsSaved {
            mCurrentTick: 1234,
            mF84: 0.25,
            mTicksPerGameSecond: 5.0,
            mTickSeconds: 0.2,
            mTimeOfDayStep: 0.01,
            mGameClock: 1999.75,
            mTickTime: 200.5,
            mAreaEffectsClock: 3.5,
            mTickStartTime: -5,
            mPreviousTickStartTime: 77,
            mNumTicksDone: 9,
            mTicksToProcess: 2,
            mTickGapSum: 1,
            mTickGapCount: 2,
            mTickWorkSum: 3,
            mTickWorkCount: 4,
            mAveragePhysicsUpdateTime: -1,
            mAverageTimeBetweenPhysicsTicks: 40,
            mTimeOfDayRuns: true,
            mCivTimerFirstWarning: true,
            mGameOver: true,
            mResourceTimerPending: true,
            ..Default::default()
        }
    }

    #[test]
    fn save_then_load_gives_the_saved_members() {
        let saved = sample();
        let mut f = File::default();
        assert_eq!(save(&mut f, &saved), 0);
        assert!(f.base_saved);
        assert_eq!(f.values.len(), 24);
        let mut back = EeUnitsPhysicsSaved { mShiftModeClock: 8.0, mAutoSaveClock: 3, ..Default::default() };
        assert_eq!(load(&mut f, &mut back, 0, 0x110), 0);
        assert_eq!(f.at, 24);
        let mut want = saved;
        // the derived members; the unsaved ones keep their values
        want.mTickTimeMs = 200; // lrintf(200.5): to even
        want.mGameTime = 1999;
        want.mShiftModeClock = 8.0;
        want.mAutoSaveClock = 3;
        assert_eq!(back, want);
    }

    #[test]
    fn the_eras_and_failures() {
        let saved = sample();
        let mut f = File::default();
        save(&mut f, &saved);
        // before 0.250 (minor 0xfa) no resource timer: one value left
        let mut back = EeUnitsPhysicsSaved::default();
        assert_eq!(load(&mut f, &mut back, 0, 0xf9), 0);
        assert_eq!(f.at, 23);
        assert!(back.mGameOver && !back.mResourceTimerPending);
        // up to 0.206 the game-over flag is not read and is cleared (here the next value is read as a bool anyway)
        let mut f2 = File { values: f.values[..22].to_vec(), ..Default::default() };
        let mut back = EeUnitsPhysicsSaved { mGameOver: true, ..Default::default() };
        assert_eq!(load(&mut f2, &mut back, 0, 0xce), 0);
        assert_eq!(f2.at, 22);
        assert!(!back.mGameOver);
        // a failed read stops the chain and is the result; the game-over flag still cleared in the old era
        let mut f3 = File { values: f.values.clone(), fail_at: Some(3), ..Default::default() };
        let mut back = EeUnitsPhysicsSaved { mGameOver: true, mTickSeconds: 9.0, ..Default::default() };
        assert_eq!(load(&mut f3, &mut back, 0, 0xce), 7);
        assert_eq!((f3.primitives, back.mF84, back.mTicksPerGameSecond, back.mTickSeconds), (3, 0.25, 0.0, 9.0));
        assert!(!back.mGameOver);
        // a failed base load returns before anything
        struct Fails;
        impl SaveIo for Fails {
            fn transfer(&mut self, _: Primitive<'_>) -> i32 {
                5
            }
        }
        impl PhysicsSave for Fails {
            fn load_rts(&mut self) -> i32 {
                5
            }
            fn save_rts(&mut self) -> i32 {
                5
            }
        }
        let mut back = EeUnitsPhysicsSaved { mGameOver: true, ..Default::default() };
        assert_eq!(load(&mut Fails, &mut back, 0, 0xce), 5);
        assert!(back.mGameOver);
        // a failed write: the rest are not written
        let mut f4 = File { fail_at: Some(2), ..Default::default() };
        assert_eq!(save(&mut f4, &saved), 7);
        assert_eq!(f4.primitives, 2);
    }

    #[test]
    fn the_game_time_truncates_as_x86() {
        assert_eq!(truncate_long(1999.75), 1999);
        assert_eq!(truncate_long(-2.5), -2);
        assert_eq!(truncate_long(f32::NAN), i32::MIN);
        assert_eq!(truncate_long(1e20), i32::MIN);
    }
}
