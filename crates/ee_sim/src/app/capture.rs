//! Binary simulation capture. The recording belongs to the world and can span games.
//! One stream lock protects the writer and the filters for each thread. No caller may
//! perform a simulation callback or emit another record while holding that lock.
//!
//! Prefer `world.recording` while a World is borrowed (player state, decision
//! sweeps, formations and path scopes). Across host callbacks carry an active
//! recording or a bound `capture_record::Record`, never a World or stream guard.
//!
//! Remaining migration boundaries are the driver controls below and callers
//! without a World argument. These include the legacy Record constructor,
//! technology and economy hosts, placement callbacks, geometry, combat,
//! scenario and unit probes. They still acquire a session from game_hooks.
//! Pass the caller's recording through those interfaces as owners become
//! available. Re-borrowing World here would break callbacks inside world reads.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{current, ThreadId};

use crate::world::game_hooks::recording;

#[derive(Default)]
struct Filters {
    exclusive: Option<ThreadId>,
    closed: bool,
    held: bool,
    only: HashMap<ThreadId, Vec<u32>>,
}

impl Filters {
    fn keeps(&self, tag: u32, thread: ThreadId) -> bool {
        !self.closed
            && !self.held
            && self.exclusive.is_none_or(|owner| thread == owner)
            && self.only.get(&thread).is_none_or(|tags| tags.contains(&tag))
    }

    fn set_only(&mut self, thread: ThreadId, tags: &[u32]) {
        if tags.is_empty() {
            self.only.remove(&thread);
        } else {
            self.only.insert(thread, only_tags(tags));
        }
    }
}

/// A record's bytes: the tag, the payload's size, the payload (little-endian).
pub fn record_bytes(tag: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// Up to four tags (the C++ interface's limit; more are dropped).
pub fn only_tags(tags: &[u32]) -> Vec<u32> {
    tags.iter().copied().take(4).collect()
}

#[derive(Default)]
pub struct Recording {
    stream: OnceLock<Option<Mutex<CaptureStream<BufWriter<File>>>>>,
}

impl std::fmt::Debug for Recording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recording").field("opened", &matches!(self.stream.get(), Some(Some(_)))).finish()
    }
}

impl Recording {
    fn stream(&self) -> Option<&Mutex<CaptureStream<BufWriter<File>>>> {
        self.stream
            .get_or_init(|| {
                let path = std::env::var_os("EE_SIM_CAPTURE")?;
                if path.is_empty() {
                    return None;
                }
                File::create(path).ok().map(|file| Mutex::new(CaptureStream::new(BufWriter::new(file))))
            })
            .as_ref()
    }
}

struct CaptureStream<W> {
    writer: W,
    filters: Filters,
    placement: crate::cp::place_capture::Scopes,
    decision_tables_done: bool,
    economy: crate::units::player_econ::EconCapture,
    combat: [crate::combat::capture_fold::Folder; 6],
}

impl<W> CaptureStream<W> {
    fn new(writer: W) -> Self {
        Self {
            writer,
            filters: Default::default(),
            placement: Default::default(),
            decision_tables_done: false,
            economy: Default::default(),
            combat: crate::combat::capture_fold::folders(),
        }
    }

    fn claim_decision_tables(&mut self) -> bool {
        !std::mem::replace(&mut self.decision_tables_done, true)
    }
}

impl Recording {
    fn with_stream<R>(&self, f: impl FnOnce(&mut CaptureStream<BufWriter<File>>) -> R) -> Option<R> {
        let mut stream = self.stream()?.lock().unwrap_or_else(|e| e.into_inner());
        Some(f(&mut stream))
    }

    /// Only access the scope metadata while locked. Player callbacks may
    /// emit records themselves, so run them after releasing the lock.
    pub(crate) fn with_economy<R>(
        &self,
        f: impl FnOnce(&mut crate::units::player_econ::EconCapture) -> R,
    ) -> Option<R> {
        self.with_stream(|s| f(&mut s.economy))
    }

    pub(crate) fn with_placement<R>(&self, f: impl FnOnce(&mut crate::cp::place_capture::Scopes) -> R) -> Option<R> {
        self.with_stream(|s| f(&mut s.placement))
    }

    pub(crate) fn fold_combat(&self, which: crate::combat::capture_fold::Batch, data: &[u8]) {
        self.with_stream(|s| {
            let folder = &mut s.combat[which as usize];
            folder.add(data, s.filters.keeps(folder.tag, current().id()), &mut s.writer);
        });
    }

    pub(crate) fn flush_combat(&self) {
        self.with_stream(|s| {
            for folder in &mut s.combat {
                folder.flush(s.filters.keeps(folder.tag, current().id()), &mut s.writer);
            }
        });
    }

    pub(crate) fn claim_decision_tables(&self) -> bool {
        self.with_stream(CaptureStream::claim_decision_tables).unwrap_or(false)
    }

    pub(crate) fn active(&self) -> bool {
        self.stream().is_some()
    }

    pub(crate) fn keeps(&self, tag: u32) -> bool {
        self.with_stream(|s| s.filters.keeps(tag, current().id())).unwrap_or(false)
    }

    pub(crate) fn commit(&self, tag: u32, payload: &[u8]) {
        self.with_stream(|s| {
            if s.filters.keeps(tag, current().id()) {
                let _ = s.writer.write_all(&record_bytes(tag, payload));
            }
        });
    }

    pub(crate) fn flush(&self) {
        self.with_stream(|s| {
            let _ = s.writer.flush();
        });
    }
}

/// Compatibility boundary for entry points without a World parameter. Acquire
/// once before callbacks. Inactive probes never lock the stream or retain an Arc.
pub(crate) fn active_recording() -> Option<Arc<Recording>> {
    recording().filter(|owner| owner.active())
}

pub fn ee_app_capture_active() -> bool {
    active_recording().is_some()
}

pub fn ee_app_capture_only(tags: &[u32]) {
    if let Some(owner) = recording() {
        owner.with_stream(|s| s.filters.set_only(current().id(), tags));
    }
}

pub fn ee_app_capture_exclusive(on: bool) {
    if let Some(owner) = recording() {
        owner.with_stream(|s| s.filters.exclusive = on.then(|| current().id()));
    }
}

pub fn ee_app_capture_close() {
    if let Some(owner) = recording() {
        owner.with_stream(|s| s.filters.closed = true);
    }
}

pub fn ee_app_capture_hold(on: bool) {
    if let Some(owner) = recording() {
        owner.with_stream(|s| s.filters.held = on);
    }
}

pub fn ee_app_capture_keeps(tag: u32) -> bool {
    recording().is_some_and(|owner| owner.keeps(tag))
}

pub fn commit(tag: u32, payload: &[u8]) {
    if let Some(owner) = recording() {
        owner.commit(tag, payload);
    }
}

pub fn ee_app_capture_flush() {
    if let Some(owner) = recording() {
        owner.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Use the real writer without changing EE_SIM_CAPTURE for other threads.
    fn recorded(run: impl FnOnce(&Arc<Recording>)) -> Vec<u8> {
        let name = format!("ee-sim-capture-{}-{:?}", std::process::id(), current().id());
        let path = std::env::temp_dir().join(name);
        let writer = BufWriter::new(File::create_new(&path).unwrap());
        let stream = OnceLock::from(Some(Mutex::new(CaptureStream::new(writer))));
        let owner = Arc::new(Recording { stream });
        run(&owner);
        owner.flush();
        drop(owner);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        bytes
    }

    #[test]
    fn records_keep_their_session_and_apply_filters_at_commit() {
        use crate::app::capture_record::Record;
        let bytes = recorded(move |owner| {
            let mut outer = Record::for_recording(1, owner.clone());
            outer.u32(7);
            // A nested callback writes first. Holding a record cannot lock the stream.
            owner.commit(2, b"inner");
            outer.commit();
            owner.with_stream(|s| s.filters.set_only(current().id(), &[2]));
            outer.commit();
            std::thread::scope(|scope| {
                scope.spawn(|| outer.commit());
            });
        });
        let outer = record_bytes(1, &7u32.to_le_bytes());
        assert_eq!(bytes, [record_bytes(2, b"inner"), outer.clone(), outer].concat());
    }

    #[test]
    fn held_combat_records_never_reach_the_writer() {
        let bytes = recorded(|owner| {
            owner.with_stream(|s| s.filters.held = true);
            owner.fold_combat(crate::combat::capture_fold::Batch::Condition, b"ignored");
            owner.with_stream(|s| s.filters.held = false);
            owner.flush_combat();
        });
        assert!(bytes.is_empty());
    }

    #[test]
    fn player_tick_uses_only_the_borrowed_world() {
        use crate::app::player_capture::{capture_player_state_in, statistics_digest};
        use crate::ids::PlayerId;
        use crate::world::player::Player;

        let id = PlayerId::new(2).unwrap();
        let mut player = Box::new(Player::new());
        player.rts.mPlayerID = 2;
        player.statistics.mEndTime = 31;
        player.events.events = Some(Box::default());
        player.saved.mResourceCaps[2] = 73;
        let stats = statistics_digest(&player.stats_store, 31);
        let events = player.events.events.as_ref().unwrap().digest();
        let mut world = crate::World::new();
        world.set_player(id, player);
        let handle = world.player_handle(id);
        let bytes = recorded(move |owner| {
            world.recording = owner.clone();
            capture_player_state_in(&world, handle, 19);
            world.clear();
            capture_player_state_in(&world, handle, 20);
        });
        assert_eq!(bytes.len(), 88);
        assert_eq!(&bytes[..4], b"PLST");
        assert_eq!(&bytes[4..8], &80u32.to_le_bytes());
        assert_eq!(&bytes[8..12], &2u32.to_le_bytes());
        assert_eq!(&bytes[12..16], &19u32.to_le_bytes());
        assert_eq!(&bytes[16..24], &stats.to_le_bytes());
        assert_eq!(&bytes[24..32], &events.to_le_bytes());
        assert_eq!(&bytes[48..52], &73u32.to_le_bytes());
    }

    #[test]
    fn decision_tables_are_emitted_once_per_recording_across_games() {
        let mut recording = CaptureStream::new(Vec::<u8>::new());
        assert!(recording.claim_decision_tables());
        assert!(!recording.claim_decision_tables());
        let mut next = CaptureStream::new(Vec::<u8>::new());
        assert!(next.claim_decision_tables());
        assert!(!recording.claim_decision_tables());
    }

    #[test]
    fn records_and_filters() {
        assert_eq!(record_bytes(0x4c424243, &[1, 2, 3]), vec![0x43, 0x42, 0x42, 0x4c, 3, 0, 0, 0, 1, 2, 3]);
        assert_eq!(record_bytes(7, &[]), vec![7, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(only_tags(&[1, 2, 3, 4, 5]), vec![1, 2, 3, 4]);
        let owner = current().id();
        let other = std::thread::spawn(|| current().id()).join().unwrap();
        let mut f = Filters::default();
        assert!(f.keeps(9, owner));
        f.set_only(owner, &[3, 9]);
        assert!(f.keeps(9, owner));
        f.set_only(owner, &[3]);
        assert!(!f.keeps(9, owner));
        assert!(f.keeps(9, other));
        f.set_only(owner, &[]);
        f.exclusive = Some(owner);
        assert!(!f.keeps(9, other));
        assert!(f.keeps(9, owner));
        f.exclusive = None;
        f.held = true;
        assert!(!f.keeps(9, owner));
        f.held = false;
        f.closed = true;
        assert!(!f.keeps(9, owner));
        assert!(Filters::default().keeps(9, owner));
    }

    #[test]
    fn recordings_belong_to_worlds_and_span_game_resets() {
        let mut a = crate::World::new();
        let b = crate::World::new();
        let original = a.recording.clone();
        assert!(!std::sync::Arc::ptr_eq(&original, &b.recording));
        a.clear();
        assert!(std::sync::Arc::ptr_eq(&original, &a.recording));
    }
}
