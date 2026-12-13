//! TEST ONLY: the unit utilities' record (UUTL, the unit utilities lane, round 1; in Rust from round 3). The
//! outermost call of a noted utility on its thread folds its kind, inputs and outputs (units as ids, floats as bits,
//! tile lists whole) into the physics tick's FNV-1a 64; the record (the tick, the calls, the digest) is written when a
//! later tick's first call comes. Nothing is noted unless the capture runs. Its golden came from the C++ utilities
//! (tools/sim_capture.py), whose notes were these words in this order.
//!
//! Utilities open a scoped note. The outermost one owns the recording for its world
//! and thread. Body events append to it in place, including events from nested calls.
//!
//! `EEComputeSoundParameters` (kind 82) is left out: its callers ask it only while a sound node is still playing (the
//! node the sound manager's scavenger thread frees when the mixer is done with it), so its call count follows the
//! audio device's real-time progress, not the game (PORT_LEARNINGS "main merge: the gates on the Lua AI"). Its own
//! nested calls stay unnoted, as before.

use super::notes::{self, Active};

use crate::units::uu_tiles::Tile;

/// `EEComputeSoundParameters`' kind (never recorded).
const KIND_SOUND_PARAMETERS: u32 = 82;
#[cfg(test)]
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
#[cfg(test)]
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// "UUTL", the record's tag (the first letter in the low byte)
const UUTL: u32 = u32::from_le_bytes(*b"UUTL");

#[cfg(not(test))]
fn enabled() -> bool {
    crate::app::capture::ee_app_capture_active()
}

#[cfg(not(test))]
fn ticks() -> u32 {
    crate::units::uu_cases::views::ticks()
}

#[cfg(not(test))]
fn publish(tick: u32, calls: u32, digest: u64) {
    crate::app::capture::commit(UUTL, &record(tick, calls, digest as u32, (digest >> 32) as u32));
}

/// The UUTL record's payload: its four words, little-endian (as `EESimCaptureRecord::U32` wrote them).
fn record(a: u32, b: u32, c: u32, d: u32) -> Vec<u8> {
    [a, b, c, d].iter().flat_map(|w| w.to_le_bytes()).collect()
}

#[cfg(test)]
#[test]
fn the_record_is_four_little_endian_words_under_uutl() {
    assert_eq!(UUTL, 0x4c54_5555);
    assert_eq!(record(1, 0x0302, 4, 0x0807_0605), vec![1, 0, 0, 0, 2, 3, 0, 0, 4, 0, 0, 0, 5, 6, 7, 8]);
}

#[cfg(test)]
#[derive(Debug, Default)]
pub(super) struct TestHost {
    active: bool,
    tick: u32,
    records: Vec<[u32; 4]>,
}

#[cfg(test)]
fn enabled() -> bool {
    notes::with(|d| d.utility_host.active)
}

#[cfg(test)]
fn ticks() -> u32 {
    notes::with(|d| d.utility_host.tick)
}

#[cfg(test)]
fn publish(tick: u32, calls: u32, digest: u64) {
    notes::with(|d| d.utility_host.records.push([tick, calls, digest as u32, (digest >> 32) as u32]));
}

/// UUTL hashes the output point even if a failed search leaves it unchanged.
/// Preserve that history in this world's diagnostics. The search can itself
/// record notes, so it must run with a local point and no outstanding borrow.
pub(super) fn gather_spot(search: impl FnOnce(&mut [f32; 3]) -> bool) -> bool {
    // An in-flight search belongs to the original world even if a callback clears it.
    let history = notes::with(|d| d.gather_spot.get_or_insert_with(Default::default).clone());
    let mut point = *history.lock().unwrap_or_else(|e| e.into_inner());
    let found = search(&mut point);
    *history.lock().unwrap_or_else(|e| e.into_inner()) = point;
    found
}

/// A suppressed sound calculation still owns a scope so its nested calls stay silent.
pub(crate) struct Note {
    on: bool,
    scope: Option<Active<128>>,
}

impl Note {
    pub(crate) fn begin(kind: u32) -> Note {
        let record = kind != KIND_SOUND_PARAMETERS;
        let scope = if enabled() {
            notes::with(|d| d.utilities.get_or_insert_with(Default::default).enter(record))
        } else {
            None
        };
        let note = Note { on: record && scope.is_some(), scope };
        note.i(i64::from(kind));
        note
    }
    /// Whether this note records (its inputs are worth reading).
    pub(crate) fn on(&self) -> bool {
        self.on
    }
    /// A word (a C++ `long`'s low 32 bits).
    pub(crate) fn i(&self, value: i64) -> &Self {
        if self.on {
            self.scope.as_ref().expect("recording utility").push(value as u32);
        }
        self
    }
    /// A bool.
    pub(crate) fn b(&self, value: bool) -> &Self {
        self.i(i64::from(value))
    }
    /// A float's bits.
    pub(crate) fn f(&self, value: f32) -> &Self {
        self.i(i64::from(value.to_bits()))
    }
    /// A point's three floats.
    pub(crate) fn p(&self, p: [f32; 3]) -> &Self {
        self.f(p[0]).f(p[1]).f(p[2])
    }
    /// A matrix's sixteen floats, row by row.
    pub(crate) fn m(&self, m: &[[f32; 4]; 4]) -> &Self {
        for row in m {
            for v in row {
                self.f(*v);
            }
        }
        self
    }
    /// A tile list: its length, then its pairs.
    pub(crate) fn t(&self, tiles: &[Tile]) -> &Self {
        self.i(tiles.len() as i64);
        for t in tiles {
            self.i(i64::from(t[0])).i(i64::from(t[1]));
        }
        self
    }
    /// A point list: its length, then its points.
    pub(crate) fn ps(&self, points: &[[f32; 3]]) -> &Self {
        self.i(points.len() as i64);
        for p in points {
            self.p(*p);
        }
        self
    }
    /// A unit by id (-2: none).
    pub(crate) fn u(&self, unit: u64) -> &Self {
        if self.on {
            self.i(unit_id(unit));
        }
        self
    }
    /// A unit list: its length, then its ids.
    pub(crate) fn us(&self, units: &[u64]) -> &Self {
        self.i(units.len() as i64);
        for u in units {
            self.u(*u);
        }
        self
    }
    /// A player by id (-2: none).
    pub(crate) fn pl(&self, player: u64) -> &Self {
        if self.on {
            self.i(player_id(player));
        }
        self
    }
    /// A class by unit type (-2: none).
    pub(crate) fn c(&self, class: u64) -> &Self {
        if self.on {
            self.i(class_type(class));
        }
        self
    }
    /// The units on each tile of the `size` x `size` footprint at (x, y), each tile's list closed by -3.
    pub(crate) fn foot(&self, x: i64, y: i64, size: i64) -> &Self {
        if self.on {
            for tx in x..x + size {
                for ty in y..y + size {
                    for u in tile_units(tx, ty) {
                        self.u(u);
                    }
                    self.i(-3);
                }
            }
        }
        self
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        if !self.on {
            return;
        }
        let tick = ticks();
        let output = self.scope.take().expect("recording utility").finish(tick, &[]);
        if let Some((previous, calls, digest)) = output.record {
            publish(previous, calls, digest);
        }
        if let Some(counts) = output.counts {
            let mut line = format!("EE-UU-COUNT {tick}");
            for k in &counts[1..] {
                line.push_str(&format!(" {k}"));
            }
            eprintln!("{line}");
        }
    }
}

/// A write made by a utility body, in the order it occurred.
pub(crate) fn event(a: i64, b: i64, c: i64) {
    if enabled() {
        if let Some(stream) = notes::with(|d| d.utilities.clone()) {
            stream.event(&[a as u32, b as u32, c as u32]);
        }
    }
}

#[cfg(not(test))]
fn unit_id(unit: u64) -> i64 {
    crate::units::rec::with_unit(unit, |u| i64::from(u.rts.mUnitID)).unwrap_or(-2)
}

#[cfg(not(test))]
fn player_id(player: u64) -> i64 {
    if player == 0 {
        return -2;
    }
    crate::units::uu_host::player_read(player, |p| i64::from(p.id()))
}

#[cfg(not(test))]
fn class_type(class: u64) -> i64 {
    if class == 0 {
        return -2;
    }
    crate::units::uu_host::class_read(class, |c| c.unit_type() as i64)
}

/// The units on tile (x, y) of the world's map, in its list's order (none off the map or without one).
#[cfg(not(test))]
fn tile_units(x: i64, y: i64) -> Vec<u64> {
    crate::units::uu_host::read(|t| {
        let Some(map) = crate::world::WorldView::global(t).and_then(|w| w.map()) else { return Vec::new() };
        let Some(tile) = map.tile(x, y) else { return Vec::new() };
        tile.units().map(|u| u.map_or(0, |u| u.handle())).collect()
    })
}

// the unit tests' world: handles are ids, every tile empty
#[cfg(test)]
fn unit_id(unit: u64) -> i64 {
    if unit == 0 {
        -2
    } else {
        unit as i64
    }
}
#[cfg(test)]
fn player_id(player: u64) -> i64 {
    unit_id(player)
}
#[cfg(test)]
fn class_type(class: u64) -> i64 {
    unit_id(class)
}
#[cfg(test)]
fn tile_units(_x: i64, _y: i64) -> Vec<u64> {
    Vec::new()
}

/// An event of the thread's recording note (the C++ host's writes: `UUEvent`).
pub fn ee_units_uu_note_event(a: i32, b: i32, c: i32) {
    event(i64::from(a), i64::from(b), i64::from(c));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fnv(words: &[u32]) -> u64 {
        let mut d = FNV_OFFSET;
        for w in words {
            for b in w.to_le_bytes() {
                d ^= u64::from(b);
                d = d.wrapping_mul(FNV_PRIME);
            }
        }
        d
    }

    fn reset(active: bool, tick: u32) {
        notes::with(|d| d.utility_host = TestHost { active, tick, records: Vec::new() });
    }

    fn set_tick(tick: u32) {
        notes::with(|d| d.utility_host.tick = tick);
    }

    fn records() -> Vec<[u32; 4]> {
        notes::with(|d| d.utility_host.records.clone())
    }

    #[test]
    fn a_failed_tree_search_records_the_previous_point_even_after_a_nested_search() {
        reset(true, 5);
        let previous = [1.25, 2.0, 3.5];
        assert!(gather_spot(|point| {
            *point = previous;
            true
        }));
        assert!(!gather_spot(|point| {
            let n = Note::begin(27);
            assert!(gather_spot(|inner| {
                *inner = [9.0; 3];
                true
            }));
            n.b(false).p(*point);
            false
        }));
        set_tick(6);
        drop(Note::begin(27));
        let digest = fnv(&[27, 0, 1.25f32.to_bits(), 2.0f32.to_bits(), 3.5f32.to_bits()]);
        assert_eq!(records().last(), Some(&[5, 1, digest as u32, (digest >> 32) as u32]));
        assert!(!gather_spot(|point| {
            assert_eq!(*point, previous);
            false
        }));
        reset(false, 7);
    }

    #[test]
    fn a_search_in_flight_does_not_overwrite_a_fresh_world() {
        assert!(gather_spot(|point| {
            *point = [42.0; 3];
            notes::with(|d| *d = Default::default());
            true
        }));
        assert!(!gather_spot(|point| {
            assert_eq!(*point, [0.0; 3]);
            false
        }));
    }

    #[test]
    fn notes_fold_the_outermost_calls_per_tick() {
        reset(true, 7);
        {
            // the previous ticks' state is folded away by the first call of tick 7
            let n = Note::begin(8);
            n.i(3).i(-4).u(9);
            {
                let inner = Note::begin(19);
                assert!(!inner.on(), "a nested note never records");
                inner.i(1);
            }
            event(1, 2, 3);
            n.b(true);
        }
        {
            let n = Note::begin(KIND_SOUND_PARAMETERS);
            assert!(!n.on(), "the sound parameters are never recorded");
            let inner = Note::begin(8);
            assert!(!inner.on());
        }
        let first = [8u32, 3, (-4i32) as u32, 9, 1, 2, 3, 1];
        {
            let n = Note::begin(14);
            n.f(1.5).t(&[[1, 2]]).us(&[0, 5]).pl(0).c(4);
        }
        {
            // the point, matrix and point-list words, and a footprint's empty tiles (-3 each)
            let n = Note::begin(14);
            n.p([1.0, 2.0, 3.0]).m(&[[0.5; 4]; 4]).ps(&[[4.0, 5.0, 6.0]]).foot(0, 0, 2);
        }
        let mut second = vec![14u32, 1.5f32.to_bits(), 1, 1, 2, 2, (-2i32) as u32, 5, (-2i32) as u32, 4];
        second.extend([14, 1.0f32.to_bits(), 2.0f32.to_bits(), 3.0f32.to_bits()]);
        second.extend([0.5f32.to_bits(); 16]);
        second.extend([1, 4.0f32.to_bits(), 5.0f32.to_bits(), 6.0f32.to_bits()]);
        second.extend([(-3i32) as u32; 4]);
        set_tick(8);
        {
            let _n = Note::begin(1);
        }
        let recs = records();
        let last = recs.last().copied().expect("tick 7's record written by tick 8's first call");
        let mut both = first.to_vec();
        both.extend_from_slice(&second);
        let mut d = FNV_OFFSET;
        for w in &both {
            for b in w.to_le_bytes() {
                d ^= u64::from(b);
                d = d.wrapping_mul(FNV_PRIME);
            }
        }
        assert_eq!(fnv(&both), d);
        assert_eq!(last, [7, 3, d as u32, (d >> 32) as u32]);
        // a call with the capture off records nothing
        reset(false, 9);
        {
            let n = Note::begin(8);
            assert!(!n.on());
        }
        assert!(records().is_empty());
        reset(true, 9);
        {
            let n = Note::begin(85);
            assert!(n.on());
            n.i(4);
            let inner = Note::begin(8);
            assert!(!inner.on());
            ee_units_uu_note_event(1, 2, 3);
        }
        set_tick(10);
        drop(Note::begin(1));
        let digest = fnv(&[85, 4, 1, 2, 3]);
        assert_eq!(records().last(), Some(&[9, 1, digest as u32, (digest >> 32) as u32]));
        reset(false, 0);
    }
}
