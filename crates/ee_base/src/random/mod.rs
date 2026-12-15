//! `URandom` and `UMFloatToLong`: the engine's linear congruential generator with 32-bit state, and `lrintf`.
//!
//! The sequence must equal the C++ bit for bit (RUST_PLAN 2.1): `Generate` divides in `f64`, and the integer form
//! rounds with `lrintf` (round half to even).

/// The LCG constants of the C++ `URandom`.
const MULTIPLIER: u32 = 0x343fd;
const MODULUS: u32 = 0x8000_0000;
const INCREMENT: u32 = 0x269ec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct URandom {
    /// The current state, exposed for the plug-ins that carry the seed across the FFI seam.
    pub seed: u32,
}

impl URandom {
    /// A generator; a seed of 0 becomes 1, as the C++ constructor does (`SetSeed` has no such fix-up).
    pub fn new(seed: u32) -> Self {
        URandom { seed: if seed == 0 { 1 } else { seed } }
    }

    /// The next value of the series.
    pub fn next_in_series(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT) % MODULUS;
        self.seed
    }

    /// `URandom::Generate()`: the next value in [0, 1).
    pub fn generate(&mut self) -> f32 {
        (f64::from(self.next_in_series()) / f64::from(MODULUS)) as f32
    }

    /// `URandom::Generate(min, max)`.
    pub fn generate_range(&mut self, min: f32, max: f32) -> f32 {
        self.generate() * (max - min) + min
    }

    /// `URandomIntegers::Generate`: integers in `min..=max` (the C++ takes `long`s).
    pub fn generate_int(&mut self, min: i32, max: i32) -> i32 {
        let limit = max.wrapping_add(1);
        let value = self.generate() * limit.wrapping_sub(min) as f32 + min as f32;
        let result = float_to_long(value);
        if result == limit {
            max
        } else {
            result
        }
    }
}

/// `UMFloatToLong`: `lrintf` in the default rounding mode (round half to even). Out-of-range values are the x86
/// conversion's "indefinite" value on Windows, but these never occur in the generator's arithmetic.
pub fn float_to_long(value: f32) -> i32 {
    value.round_ties_even() as i32
}

/// The C++ `URandom` (`include/lle/URandom.h`, sizeof 16): the seed and the generator's own constants, which its
/// `Generate` uses (always the constants above in the game; `operator=` copies them).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EeURandom {
    pub seed: u32,
    pub multiplier: u32,
    pub modulus: u32,
    pub increment: u32,
}

impl Default for EeURandom {
    fn default() -> Self {
        Self { seed: 1, multiplier: MULTIPLIER, modulus: MODULUS, increment: INCREMENT }
    }
}

impl EeURandom {
    /// `NextInSeries`.
    pub fn next_in_series(&mut self) -> u32 {
        self.seed = self.multiplier.wrapping_mul(self.seed).wrapping_add(self.increment) % self.modulus;
        self.seed
    }

    /// `URandom::Generate()`: divide in double precision before rounding to float.
    pub fn generate(&mut self) -> f32 {
        self.next_in_series();
        (f64::from(self.seed) / f64::from(self.modulus)) as f32
    }

    /// `URandomIntegers::Generate(inMinimum, inMaximum)`: integers in `min..=max` (`long` arithmetic, `UMFloatToLong`).
    pub fn generate_int(&mut self, min: i32, max: i32) -> i32 {
        let limit = max.wrapping_add(1);
        let value = self.generate() * limit.wrapping_sub(min) as f32 + min as f32;
        let result = value.round_ties_even() as i32;
        if result == limit {
            max
        } else {
            result
        }
    }
}

use std::sync::{Arc, Mutex};

/// A single game-owned stream. Save/load and every draw use the same state.
/// Tracing is specific to this stream and never intercepts other generators.
#[derive(Default)]
pub struct RandomStream {
    state: Mutex<StreamState>,
}

type Observer = Arc<dyn Fn(&RandomStream, u32) + Send + Sync>;

#[derive(Default)]
struct StreamState {
    generator: EeURandom,
    observer: Option<Observer>,
}

impl std::fmt::Debug for RandomStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RandomStream").field("seed", &self.seed()).finish_non_exhaustive()
    }
}

impl RandomStream {
    pub fn seed(&self) -> u32 {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).generator.seed
    }

    pub fn set_seed(&self, seed: u32) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).generator.seed = seed;
    }

    pub fn set_trace(&self, observer: Option<Observer>) {
        let old = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::replace(&mut state.observer, observer)
        };
        drop(old);
    }

    pub fn generate(&self) -> f32 {
        let (draw, seed, observer) = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let draw = state.generator.generate();
            (draw, state.generator.seed, state.observer.clone())
        };
        // Trace callbacks may inspect the stream or disable themselves.
        if let Some(trace) = observer {
            trace(self, seed);
        }
        draw
    }

    pub fn generate_int(&self, min: i32, max: i32) -> i32 {
        let limit = max.wrapping_add(1);
        let value = self.generate() * limit.wrapping_sub(min) as f32 + min as f32;
        let result = crate::math::um::lrintf(value);
        if result == limit {
            max
        } else {
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = include_str!("golden.txt");

    fn rows(tag: &str) -> Vec<Vec<&'static str>> {
        GOLDEN.lines().map(|l| l.split('\t').collect::<Vec<_>>()).filter(|t| t[0] == tag).collect()
    }

    #[test]
    fn generate_matches_the_cpp_bit_for_bit() {
        for t in rows("random") {
            let mut r = URandom::new(t[1].parse().unwrap());
            let mut hex = String::new();
            for _ in 0..20 {
                hex.push_str(&format!("{:08x}", r.generate().to_bits()));
            }
            assert_eq!(hex, t[2], "{t:?}");
            assert_eq!(r.seed.to_string(), t[3], "{t:?}");
        }
    }

    #[test]
    fn series_matches_the_cpp() {
        for t in rows("series") {
            let mut r = URandom::new(t[1].parse().unwrap());
            let hex: String = (0..20).map(|_| format!("{:08x}", r.next_in_series())).collect();
            assert_eq!(hex, t[2], "{t:?}");
        }
    }

    #[test]
    fn integers_match_the_cpp() {
        for t in rows("integers") {
            let seed: u32 = t[1].parse().unwrap();
            let mut r = URandom { seed: if seed == 0 { 1 } else { seed } };
            let values: String = (0..20).map(|_| format!("{},", r.generate_int(-5, 9))).collect();
            assert_eq!(values, t[2], "{t:?}");
        }
    }

    #[test]
    fn ranges_match_the_cpp() {
        for t in rows("range") {
            let mut r = URandom::new(t[1].parse().unwrap());
            let hex: String = (0..10).map(|_| format!("{:08x}", r.generate_range(2.5, 7.0).to_bits())).collect();
            assert_eq!(hex, t[2], "{t:?}");
        }
    }

    #[test]
    fn packet_keys_match_the_cpp() {
        for t in rows("keys") {
            let mut r = URandom::new(777);
            let keys: String = (0..30).map(|_| format!("{},", (r.generate() * 254.0 + 1.0) as u32 as u8)).collect();
            assert_eq!(keys, t[1], "{t:?}");
        }
    }

    #[test]
    fn seed_zero_is_one_but_set_seed_is_raw() {
        assert_eq!(URandom::new(0).seed, 1);
        let mut raw = URandom { seed: 0 };
        // the series from a raw 0 state is the C++'s too: no fix-up
        assert_eq!(raw.next_in_series(), 0x269ec3);
    }

    #[test]
    fn lrintf_rounds_half_to_even() {
        assert_eq!(float_to_long(0.5), 0);
        assert_eq!(float_to_long(1.5), 2);
        assert_eq!(float_to_long(2.5), 2);
        assert_eq!(float_to_long(-0.5), 0);
        assert_eq!(float_to_long(-1.5), -2);
        assert_eq!(float_to_long(2.4999), 2);
    }

    #[test]
    fn generate_int_clamps_the_top_edge() {
        let mut r = URandom::new(1);
        for _ in 0..1000 {
            let v = r.generate_int(3, 5);
            assert!((3..=5).contains(&v));
        }
    }

    #[test]
    fn random_record_keeps_the_four_saved_words_in_order() {
        use std::mem::{align_of, offset_of, size_of};
        assert_eq!(size_of::<EeURandom>(), size_of::<[u32; 4]>());
        assert_eq!(align_of::<EeURandom>(), align_of::<[u32; 4]>());
        assert_eq!(offset_of!(EeURandom, seed), 0);
        assert_eq!(offset_of!(EeURandom, multiplier), 4);
        assert_eq!(offset_of!(EeURandom, modulus), 8);
        assert_eq!(offset_of!(EeURandom, increment), 12);
    }

    #[test]
    fn trace_can_disable_itself_after_observing_the_advanced_seed() {
        let seen = Arc::new(Mutex::new(None));
        let seen_by_trace = seen.clone();
        let stream = RandomStream::default();
        stream.set_trace(Some(Arc::new(move |source, seed| {
            assert_eq!(source.seed(), seed);
            *seen_by_trace.lock().unwrap() = Some(seed);
            source.set_trace(None);
        })));
        stream.generate();
        let first = stream.seed();
        stream.generate();
        assert_ne!(stream.seed(), first);
        assert_eq!(*seen.lock().unwrap(), Some(first));
    }

    #[test]
    fn session_seed_restore_preserves_both_draw_forms_including_zero() {
        let stream = RandomStream::default();
        let other = RandomStream::default();
        let mut expected = EeURandom { seed: 0, ..Default::default() };
        stream.set_seed(0);
        for _ in 0..200 {
            assert_eq!(stream.generate().to_bits(), expected.generate().to_bits());
            assert_eq!(stream.generate_int(-12, 15), expected.generate_int(-12, 15));
        }
        let saved = stream.seed();
        let next = stream.generate();
        stream.set_seed(saved);
        assert_eq!(stream.generate().to_bits(), next.to_bits());
        assert_eq!(other.seed(), 1);
    }

    #[test]
    fn physics_integer_draw_uses_the_engine_conversion_at_the_signed_boundary() {
        let stream = RandomStream::default();
        // A value rounded to 2^31 wraps on the engine's lrintf path.
        let near_limit = i32::MAX - 1;
        assert_eq!(stream.generate_int(near_limit, near_limit), i32::MIN);
    }

    #[test]
    fn the_cpp_record_draws_the_same_series() {
        let mut r = EeURandom { seed: 1, multiplier: MULTIPLIER, modulus: MODULUS, increment: INCREMENT };
        let mut u = URandom::new(1);
        for _ in 0..100 {
            assert_eq!(r.generate().to_bits(), u.generate().to_bits());
        }
        for _ in 0..100 {
            assert_eq!(r.generate_int(-5, 17), u.generate_int(-5, 17));
        }
        assert_eq!(r.next_in_series(), u.next_in_series());
    }
}
