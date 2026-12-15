//! TEST ONLY: the unit classes' bodies' record (UCBD; ee/EEUnitClassKinds.h `EEUCNote`; the units' lane, round 9:
//! its state and fold in Rust, the notes' words still gathered by the C++ wrappers). The outermost note of a thread
//! folds its words into the physics tick's FNV-1a 64; the record (the tick, the calls, the digest) is written when a
//! later tick's first note ends. Every 20,000 ticks the kinds' counts go to stderr (`EE-UCBD-COUNT`). Nothing is
//! noted unless the capture runs.

use super::notes::{Active, NoteStream};

/// "UCBD"
pub const UCBD: u32 = 0x4442_4355;
#[cfg(test)]
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
#[cfg(test)]
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Read the completion tick and publish a completed note batch.
pub trait UcbdWorld {
    fn ticks(&mut self) -> u32;
    fn record(&mut self, tick: u32, calls: u32, digest: u64);
    fn counts(&mut self, tick: u32, kinds: &[u32; 64]);
}

/// What a note reads of the world: the units' ids, the classes' types, a unit's path, location and goal, the C++
/// vectors' elements (the game: the views; the tests: a mock).
pub trait NoteWorld {
    /// `((const RTSUnit*)unit)->mUnitID` of a live unit
    fn unit_id(&mut self, unit: u64) -> u32;
    /// `class->mUnitType` of a live class
    fn class_type(&mut self, class: u64) -> u32;
    /// the complex unit's waypoints: location x, y, z, distance, start distance
    fn path(&mut self, unit: u64) -> Vec<[f32; 5]>;
    /// `mPhysicalModel.GetLocation()`'s x, y, z
    fn location(&mut self, unit: u64) -> [f32; 3];
    /// `mGoalState`: its kind and, a location (or heal) goal's, its point
    fn goal(&mut self, unit: u64) -> Option<(u8, Option<[f32; 3]>)>;
    /// the unit's `mHomeBase` (0: none)
    fn home_base(&mut self, unit: u64) -> u64;
    /// the unit's `mResourceAmount` and `mResourceType`
    fn resource(&mut self, unit: u64) -> (i32, u32);
}

/// A note (`EEUCNote`): its words gathered while it is on (the thread's outermost note with the capture running), in
/// the order the C++ wrote them; [`Note::end`] folds them.
pub struct Note {
    scope: Option<Active<64>>,
    words: Vec<u32>,
    owner: Option<game::Sink>,
}

impl Note {
    /// `EEUCNote theNote(kind)`.
    pub(super) fn begin(stream: Option<&NoteStream<64>>, kind: u32) -> Note {
        let mut n = Note { scope: stream.and_then(|stream| stream.enter(true)), words: Vec::new(), owner: None };
        n.i(i64::from(kind));
        n
    }
    pub fn is_on(&self) -> bool {
        self.scope.is_some()
    }
    pub fn words(&self) -> &[u32] {
        &self.words
    }
    /// `I`: a value (its low 32 bits)
    pub fn i(&mut self, v: i64) -> &mut Self {
        if self.scope.is_some() {
            self.words.push(v as u32);
        }
        self
    }
    /// `F`: a float's bits
    pub fn f(&mut self, v: f32) -> &mut Self {
        self.i(i64::from(v.to_bits()))
    }
    /// `P`: a point
    pub fn p(&mut self, p: [f32; 3]) -> &mut Self {
        self.f(p[0]).f(p[1]).f(p[2])
    }
    /// `T`: a tile
    pub fn t(&mut self, t: [i32; 2]) -> &mut Self {
        self.i(i64::from(t[0])).i(i64::from(t[1]))
    }
    /// `U`: a unit's id (-2: none)
    pub fn u<N: NoteWorld + ?Sized>(&mut self, n: &mut N, unit: u64) -> &mut Self {
        if self.scope.is_none() {
            return self;
        }
        let v = if unit == 0 { -2 } else { i64::from(n.unit_id(unit)) };
        self.i(v)
    }
    /// `C`: a class's unit type (-2: none)
    pub fn c<N: NoteWorld + ?Sized>(&mut self, n: &mut N, class: u64) -> &mut Self {
        if self.scope.is_none() {
            return self;
        }
        let v = if class == 0 { -2 } else { i64::from(n.class_type(class)) };
        self.i(v)
    }
    /// `Ts`: a tile vector's length and tiles
    pub fn ts(&mut self, tiles: &[[i32; 2]]) -> &mut Self {
        if self.scope.is_none() {
            return self;
        }
        self.i(tiles.len() as i64);
        for &t in tiles {
            self.t(t);
        }
        self
    }
    /// `Us` of a Rust list
    pub fn ul<N: NoteWorld + ?Sized>(&mut self, n: &mut N, units: &[u64]) -> &mut Self {
        if self.scope.is_none() {
            return self;
        }
        self.i(units.len() as i64);
        for &u in units {
            self.u(n, u);
        }
        self
    }
    /// `S`: a unit's path, location, goal kind (-1: none) and a location goal's point (-2: no unit)
    pub fn s<N: NoteWorld + ?Sized>(&mut self, n: &mut N, unit: u64) -> &mut Self {
        if self.scope.is_none() || unit == 0 {
            return self.i(-2);
        }
        let path = n.path(unit);
        self.i(path.len() as i64);
        for w in path {
            self.f(w[0]).f(w[1]).f(w[2]).f(w[3]).f(w[4]);
        }
        let at = n.location(unit);
        self.p(at);
        match n.goal(unit) {
            None => {
                self.i(-1);
            }
            Some((kind, point)) => {
                self.i(i64::from(kind));
                if let Some(p) = point {
                    self.p(p);
                }
            }
        }
        self
    }
    /// `U` of the unit's home base
    pub fn home<N: NoteWorld + ?Sized>(&mut self, n: &mut N, unit: u64) -> &mut Self {
        if self.scope.is_none() {
            return self;
        }
        let base = n.home_base(unit);
        self.u(n, base)
    }
    /// `I(mResourceAmount).I((long)mResourceType)`
    pub fn resource<N: NoteWorld + ?Sized>(&mut self, n: &mut N, unit: u64) -> &mut Self {
        if self.scope.is_none() {
            return self;
        }
        let (amount, kind) = n.resource(unit);
        self.i(i64::from(amount)).i(i64::from(kind))
    }
    /// The note's end (`~EEUCNote`): its words folded.
    pub fn end<W: UcbdWorld + ?Sized>(self, w: &mut W) {
        let Some(scope) = self.scope else { return };
        let tick = w.ticks();
        let output = scope.finish(tick, &self.words);
        if let Some((previous, calls, digest)) = output.record {
            w.record(previous, calls, digest);
        }
        if let Some(counts) = output.counts {
            w.counts(tick, &counts);
        }
    }
}

mod game {
    use super::*;
    use std::sync::Arc;

    pub(super) struct Sink {
        recording: Arc<crate::app::capture::Recording>,
    }

    impl Note {
        /// Bind a note to the session that supplied its diagnostics, including
        /// the clock sampled on return. Disabled sessions never allocate a stream.
        pub(crate) fn for_session(
            kind: u32,
            diagnostics: &crate::units::notes::Diagnostics,
            recording: &Arc<crate::app::capture::Recording>,
        ) -> Note {
            if !recording.active() {
                return Note::begin(None, kind);
            }
            let stream = diagnostics.class_bodies.get_or_init(Default::default);
            let mut note = Note::begin(Some(stream), kind);
            if note.is_on() {
                note.owner = Some(Sink { recording: recording.clone() });
            }
            note
        }

        pub(crate) fn commit(mut self) {
            if let Some(mut owner) = self.owner.take() {
                self.end(&mut owner);
            }
        }
    }

    impl UcbdWorld for Sink {
        fn ticks(&mut self) -> u32 {
            self.recording.clock.snapshot().map_or(0, |p| p.mNumTicksDone)
        }
        fn record(&mut self, tick: u32, calls: u32, digest: u64) {
            let mut r = crate::app::capture_record::Record::for_recording(UCBD, self.recording.clone());
            r.u32(tick);
            r.u32(calls);
            r.u32(digest as u32);
            r.u32((digest >> 32) as u32);
            r.commit();
        }
        fn counts(&mut self, tick: u32, kinds: &[u32; 64]) {
            let mut line = format!("EE-UCBD-COUNT {tick}");
            for (i, n) in kinds.iter().enumerate().take(50).skip(1) {
                line.push_str(&format!(" {i}:{n}"));
            }
            eprintln!("{line}");
        }
    }
}

#[cfg(test)]
#[path = "ucbd_note_tests.rs"]
mod tests;
