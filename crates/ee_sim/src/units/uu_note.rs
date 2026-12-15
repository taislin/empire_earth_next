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

#[cfg(test)]
use super::notes;
use super::notes::{Active, NoteStream};
use crate::app::capture::Recording;
use std::sync::{Arc, Mutex};

use crate::units::uu_tiles::Tile;

/// `EEComputeSoundParameters`' kind (never recorded).
const KIND_SOUND_PARAMETERS: u32 = 82;
#[cfg(test)]
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
#[cfg(test)]
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// "UUTL", the record's tag (the first letter in the low byte)
const UUTL: u32 = u32::from_le_bytes(*b"UUTL");

/// Only the digest is per game. The output and clock survive a reset.
/// Cloning a stream pins the old game for in-flight calls, without holding
/// the stream-selection lock while a callback or output operation runs.
#[derive(Default)]
pub(crate) struct Utilities(Mutex<Option<NoteStream<128>>>);

impl Utilities {
    pub(crate) fn reset(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    }

    pub(super) fn stream(&self) -> NoteStream<128> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).clone()
    }

    pub(super) fn existing(&self) -> Option<NoteStream<128>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

pub(crate) struct Session<'a> {
    owner: Output<'a>,
    stream: Option<NoteStream<128>>,
}

impl Session<'static> {
    pub(crate) fn from_world(world: &crate::World) -> Self {
        let owner = &world.shared.recording;
        #[cfg(test)]
        let active = world.unit_diagnostics.utility_host.active;
        #[cfg(not(test))]
        let active = owner.active();
        Self { owner: Output::Owned(owner.clone()), stream: active.then(|| owner.utilities.stream()) }
    }
}

impl<'a> Session<'a> {
    /// Pure geometry can run before registration, on a standalone recording,
    /// or inside an existing world borrow.
    pub(crate) fn borrowed(source: &'a Recording) -> Self {
        Self { owner: Output::Borrowed(source), stream: source.active().then(|| source.utilities.stream()) }
    }
}

enum Output<'a> {
    Owned(Arc<Recording>),
    Borrowed(&'a Recording),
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
    records: Vec<[u32; 4]>,
}

#[cfg(test)]
fn publish(tick: u32, calls: u32, digest: u64) {
    notes::with(|d, _| d.utility_host.records.push([tick, calls, digest as u32, (digest >> 32) as u32]));
}

/// UUTL hashes the output point even if a failed search leaves it unchanged.
/// Preserve that history in this world's diagnostics. The search can itself
/// record notes, so it must run with a local point and no outstanding borrow.
pub(super) fn gather_spot(history: &Mutex<[f32; 3]>, search: impl FnOnce(&mut [f32; 3]) -> bool) -> bool {
    // An in-flight search belongs to the original world even if a callback clears it.
    let mut point = *history.lock().unwrap_or_else(|e| e.into_inner());
    let found = search(&mut point);
    *history.lock().unwrap_or_else(|e| e.into_inner()) = point;
    found
}

/// A suppressed sound calculation still owns a scope so its nested calls stay silent.
pub(crate) struct Note<'a> {
    on: bool,
    scope: Option<(Active<128>, Output<'a>)>,
}

impl Note<'static> {
    /// Only used by live gameplay operations whose host requires the active world.
    /// Pure geometry with a caller-owned recorder uses a borrowed session.
    pub(crate) fn begin(kind: u32) -> Self {
        Self::for_session(kind, Some(super::uu_cases::read_records(|view| Session::from_world(view.0))))
    }
}

impl<'a> Note<'a> {
    pub(crate) fn for_session(kind: u32, session: Option<Session<'a>>) -> Self {
        let record = kind != KIND_SOUND_PARAMETERS;
        let scope = session.and_then(|s| Some((s.stream?.enter(record)?, s.owner)));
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
            self.scope.as_ref().expect("recording utility").0.push(value as u32);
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
    /// Already resolved units in original traversal order.
    pub(crate) fn ids(&self, ids: impl ExactSizeIterator<Item = u32>) -> &Self {
        if self.on {
            self.i(ids.len() as i64);
            for id in ids {
                self.i(i64::from(id));
            }
        }
        self
    }

    /// A unit list: its length, then its ids.
    pub(crate) fn us(&self, units: &[u64]) -> &Self {
        if self.on {
            self.ids(unit_ids(units).into_iter());
        }
        self
    }

    /// For append-only searches, encode the original prefix, returned
    /// count and complete output in their original word order. Resolve each
    /// handle once, releasing the world before writing to the note.
    pub(super) fn appended(&self, units: &[u64], before: usize, count: i32) {
        if self.on {
            let ids = unit_ids(units);
            self.ids(ids[..before].iter().copied()).i(count.into()).ids(ids.into_iter());
        }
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
        if self.on && size > 0 {
            // A region edit may move or remove units. Walk the published
            // tile chains only after the operation and release the world
            // before appending words to the note stream.
            let words = super::uu_cases::read_records(|reader| {
                let world = reader.0;
                let map = crate::units::rec::MapSource::Published.select(world);
                let mut words = Vec::new();
                for tx in x..x + size {
                    for ty in y..y + size {
                        if let Some(tile) = map.and_then(|map| map.tile(tx, ty)) {
                            words.extend(
                                crate::world::TileView::from_tile(tile)
                                    .units_in(world)
                                    .map(|unit| unit.map_or(-2, |u| i64::from(u.id()))),
                            );
                        }
                        words.push(-3);
                    }
                }
                words
            });
            for word in words {
                self.i(word);
            }
        }
        self
    }
}

impl Drop for Note<'_> {
    fn drop(&mut self) {
        if !self.on {
            return;
        }
        let (scope, owner) = self.scope.take().expect("recording utility");
        let owner = match &owner {
            Output::Owned(owned) => owned.as_ref(),
            Output::Borrowed(borrowed) => *borrowed,
        };
        let tick = owner.clock.snapshot().map_or(0, |clock| clock.mNumTicksDone);
        let output = scope.finish(tick, &[]);
        if let Some((previous, calls, digest)) = output.record {
            #[cfg(test)]
            publish(previous, calls, digest);
            #[cfg(not(test))]
            owner.commit(UUTL, &record(previous, calls, digest as u32, (digest >> 32) as u32));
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

/// A utility write only appends to an already open call on this thread.
/// Grab its stream alongside the operands and release the world first.
pub(super) fn event(stream: Option<NoteStream<128>>, words: [i32; 3]) {
    if let Some(stream) = stream {
        stream.event(&words.map(|word| word as u32));
    }
}

/// A missing handle uses the low word of -2, including null list nodes.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn unit_id_in(w: &crate::World, unit: u64) -> i64 {
    super::rec::unit_in(w, unit).map_or(-2, |record| i64::from(record.rts.mUnitID))
}

/// A missing handle uses the low word of -2, including null list nodes.
fn unit_ids(units: &[u64]) -> Vec<u32> {
    if units.is_empty() {
        return Vec::new();
    }
    #[cfg(not(test))]
    {
        (&crate::astar::world_view::RegisteredWorld as &dyn crate::world::game_hooks::GameWorld)
            .inspect(|w| units.iter().map(|&u| unit_id_in(w, u) as u32).collect())
    }
    #[cfg(test)]
    {
        units.iter().map(|&u| unit_id(u) as u32).collect()
    }
}

#[cfg(not(test))]
fn unit_id(unit: u64) -> i64 {
    (&crate::astar::world_view::RegisteredWorld as &dyn crate::world::game_hooks::GameWorld)
        .inspect(|w| unit_id_in(w, unit))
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
mod tests {
    use super::*;

    #[test]
    fn geometry_uses_the_recorders_clock_without_installing_a_world() {
        let world = crate::World::new();
        let recording = &world.shared.recording;
        assert!(Arc::ptr_eq(&recording.clock, &world.shared.clock));
        assert!(!Note::for_session(31, Some(Session::borrowed(recording))).on());
        assert!(recording.utilities.existing().is_none());
    }

    #[test]
    fn sessions_keep_their_digest_across_nested_calls_and_detach_on_reset() {
        let mut world = crate::World::new();
        assert!(!Note::for_session(8, Some(Session::from_world(&world))).on());
        assert!(world.shared.recording.utilities.existing().is_none());
        world.unit_diagnostics.utility_host.active = true;
        let outer = Note::for_session(8, Some(Session::from_world(&world)));
        assert!(outer.on());
        assert!(!Note::for_session(8, Some(Session::from_world(&world))).on());
        world.clear();
        assert!(world.shared.recording.utilities.existing().is_none());
        world.unit_diagnostics.utility_host.active = true;
        let next = Note::for_session(8, Some(Session::from_world(&world)));
        assert!(next.on());
        drop(outer);
        assert!(!Note::for_session(8, Some(Session::from_world(&world))).on());
        drop(next);
        assert!(Note::for_session(8, Some(Session::from_world(&world))).on());
    }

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

    fn gather_spot(search: impl FnOnce(&mut [f32; 3]) -> bool) -> bool {
        let history = notes::with(|d, _| d.gather_spot.get_or_init(Default::default).clone());
        super::gather_spot(&history, search)
    }

    fn reset(active: bool, tick: u32) {
        notes::with(|d, _| d.utility_host = TestHost { active, records: Vec::new() });
        set_tick(tick);
    }

    fn set_tick(tick: u32) {
        let clock = notes::with(|_, shared| shared.clock.clone());
        clock.update(|data| data.mNumTicksDone = tick);
        clock.publish();
    }

    fn utilities() -> Option<NoteStream<128>> {
        notes::with(|_, owner| owner.recording.utilities.existing())
    }

    fn records() -> Vec<[u32; 4]> {
        notes::with(|d, _| d.utility_host.records.clone())
    }

    #[test]
    fn append_notes_preserve_existing_units_and_missing_ids() {
        reset(true, 101);
        let start = records().len();
        {
            let n = Note::begin(40);
            n.i(6).i(2).appended(&[42, 0, 4, 42], 2, 2);
        }
        set_tick(102);
        drop(Note::begin(40));
        let digest = fnv(&[40, 6, 2, 2, 42, (-2i32) as u32, 2, 4, 42, (-2i32) as u32, 4, 42]);
        assert!(records().len() > start);
        assert_eq!(records().last(), Some(&[101, 1, digest as u32, (digest >> 32) as u32]));
        reset(false, 103);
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
            notes::with(|d, _| *d = Default::default());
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
            event(utilities(), [1, 2, 3]);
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
            event(utilities(), [1, 2, 3]);
        }
        set_tick(10);
        drop(Note::begin(1));
        let digest = fnv(&[85, 4, 1, 2, 3]);
        assert_eq!(records().last(), Some(&[9, 1, digest as u32, (digest >> 32) as u32]));
        reset(false, 0);
    }
}
