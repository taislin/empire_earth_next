//! Binary simulation capture. The recording belongs to the world and can span games.
//! One stream lock protects the writer and the filters for each thread. No caller may
//! perform a simulation callback or emit another record while holding that lock.
//!
//! Prefer `world.shared.recording` while a World is borrowed (player state, decision
//! sweeps, formations and path scopes). Across host callbacks carry an active
//! recording or a bound `capture_record::Record`, never a World or stream guard.
//!
//! The caller supplies the output writer. Standalone worlds start with capture disabled.

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::thread::{current, ThreadId};

/// A consistency check failed. The caller decides whether to stop the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Divergence {
    UnitStore,
    UnitStep,
    GroupCommand,
}

type Sink = Box<dyn Write + Send>;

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

/// What to capture after the area manager finishes its passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaTick {
    Inactive,
    WithTemplates,
    EffectsOnly,
}

#[derive(Default)]
pub struct Recording {
    pub(crate) clock: std::sync::Arc<crate::units::physics_save::SessionClock>,
    unit_notes: Mutex<crate::units::notes::Notes>,
    pub(crate) utilities: crate::units::uu_note::Utilities,
    astar_events: std::sync::atomic::AtomicBool,
    pub(crate) path_query: std::sync::atomic::AtomicBool,
    pub(crate) continent_query: std::sync::atomic::AtomicBool,
    pub(super) sight: super::sight_capture::Scopes,
    stream: OnceLock<Mutex<CaptureStream<Sink>>>,
}

impl Recording {
    /// Lock only while folding words or checking a store read. A host callback
    /// may start another action or note on the same recording.
    pub(crate) fn unit_notes(&self) -> std::sync::MutexGuard<'_, crate::units::notes::Notes> {
        self.unit_notes.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Include the individual A* queries in addition to their count and digest.
    pub fn set_astar_events(&self, enabled: bool) {
        self.astar_events.store(enabled, std::sync::atomic::Ordering::Relaxed);
    }

    pub(crate) fn astar_events(&self) -> bool {
        self.astar_events.load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl std::fmt::Debug for Recording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recording").field("opened", &self.active()).finish()
    }
}

impl Recording {
    /// Attach the game-provided writer once, before running the session.
    /// A second attachment cannot redirect an existing session's records.
    pub fn attach(&self, writer: impl Write + Send + 'static, full_combat_tags: &[u32]) -> std::io::Result<()> {
        self.stream
            .set(Mutex::new(CaptureStream::new(Box::new(writer), full_combat_tags)))
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::AlreadyExists, "capture already attached"))
    }
}

struct CaptureStream<W> {
    writer: W,
    filters: Filters,
    placement: crate::cp::place_capture::Scopes,
    decision_tables_done: bool,
    civ_manager_done: bool,
    area_templates_done: bool,
    economy: crate::units::player_econ::EconCapture,
    combat: [crate::combat::capture_fold::Folder; 6],
}

impl<W> CaptureStream<W> {
    fn new(writer: W, full_combat_tags: &[u32]) -> Self {
        Self {
            writer,
            filters: Default::default(),
            placement: Default::default(),
            decision_tables_done: false,
            civ_manager_done: false,
            area_templates_done: false,
            economy: Default::default(),
            combat: crate::combat::capture_fold::folders(full_combat_tags),
        }
    }

    fn claim_decision_tables(&mut self) -> bool {
        !std::mem::replace(&mut self.decision_tables_done, true)
    }
}

impl Recording {
    fn with_stream<R>(&self, f: impl FnOnce(&mut CaptureStream<Sink>) -> R) -> Option<R> {
        let mut stream = self.stream.get()?.lock().unwrap_or_else(|e| e.into_inner());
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

    pub fn flush_combat(&self) {
        self.with_stream(|s| {
            for folder in &mut s.combat {
                folder.flush(s.filters.keeps(folder.tag, current().id()), &mut s.writer);
            }
        });
    }

    /// Reserve the first upgrade's manager header before its nested file loads.
    pub(crate) fn claim_civ_manager(&self) -> bool {
        self.with_stream(|s| !std::mem::replace(&mut s.civ_manager_done, true)).unwrap_or(false)
    }

    /// Reserve AETP once per stream. Release the lock before any template,
    /// effect or save callbacks, which may themselves produce records.
    pub fn begin_area_tick(&self) -> AreaTick {
        self.with_stream(|s| {
            if std::mem::replace(&mut s.area_templates_done, true) {
                AreaTick::EffectsOnly
            } else {
                AreaTick::WithTemplates
            }
        })
        .unwrap_or(AreaTick::Inactive)
    }

    pub(crate) fn claim_decision_tables(&self) -> bool {
        self.with_stream(CaptureStream::claim_decision_tables).unwrap_or(false)
    }

    pub fn active(&self) -> bool {
        self.stream.get().is_some()
    }

    pub fn keeps(&self, tag: u32) -> bool {
        self.with_stream(|s| s.filters.keeps(tag, current().id())).unwrap_or(false)
    }

    pub fn commit(&self, tag: u32, payload: &[u8]) {
        self.with_stream(|s| {
            if s.filters.keeps(tag, current().id()) {
                let _ = s.writer.write_all(&record_bytes(tag, payload));
            }
        });
    }

    pub fn flush(&self) {
        self.with_stream(|s| {
            let _ = s.writer.flush();
        });
    }
}

impl Recording {
    pub fn only(&self, tags: &[u32]) {
        self.with_stream(|s| s.filters.set_only(current().id(), tags));
    }
    pub fn exclusive(&self, on: bool) {
        self.with_stream(|s| s.filters.exclusive = on.then(|| current().id()));
    }
    pub fn close(&self) {
        self.with_stream(|s| s.filters.closed = true);
    }
    pub fn hold(&self, on: bool) {
        self.with_stream(|s| s.filters.held = on);
    }
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Arc;

    /// Use the real writer without changing EE_SIM_CAPTURE for other threads.
    pub(crate) fn recorded(run: impl FnOnce(&Arc<Recording>)) -> Vec<u8> {
        recorded_as("main", run)
    }

    pub(crate) fn recorded_as(label: &str, run: impl FnOnce(&Arc<Recording>)) -> Vec<u8> {
        recorded_on(label, Default::default(), run)
    }

    fn recorded_on(label: &str, owner: Arc<Recording>, run: impl FnOnce(&Arc<Recording>)) -> Vec<u8> {
        #[derive(Clone, Default)]
        struct Memory(Arc<Mutex<Vec<u8>>>);
        impl Write for Memory {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let sink = Memory::default();
        owner.attach(sink.clone(), &[]).unwrap_or_else(|err| panic!("{label}: {err}"));
        run(&owner);
        owner.flush();
        let mut bytes = sink.0.lock().unwrap();
        std::mem::take(&mut *bytes)
    }

    #[test]
    fn interleaved_worlds_do_not_redirect_or_share_capture() {
        let a = crate::World::new();
        let b = crate::World::new();
        assert!(!a.shared.recording.active() && !b.shared.recording.active());
        let first = recorded_on("one", a.shared.recording.clone(), |one| {
            one.commit(1, b"before");
            b.shared.recording.commit(2, b"disabled");
            let second = recorded_on("two", b.shared.recording.clone(), |two| {
                one.commit(1, b"after");
                two.commit(2, b"other");
            });
            assert_eq!(second, record_bytes(2, b"other"));
        });
        assert_eq!(first, [record_bytes(1, b"before"), record_bytes(1, b"after")].concat());
    }

    #[test]
    fn staged_calamities_record_only_to_their_session_and_release_it_on_teardown() {
        use crate::world::game_hooks::SharedWorld;
        let live = SharedWorld::default();
        let staged = SharedWorld::default();
        let writer = Arc::downgrade(&staged.recording);
        let tag = u32::from_le_bytes(*b"CALK");
        let live_bytes = recorded_on("live", live.recording.clone(), |_| {
            let staged_bytes = recorded_on("staged", staged.recording.clone(), |_| {
                staged.environment.calamities.recording.commit(tag, b"staged");
                live.environment.calamities.recording.commit(tag, b"live");
            });
            assert_eq!(staged_bytes, record_bytes(tag, b"staged"));
        });
        assert_eq!(live_bytes, record_bytes(tag, b"live"));
        drop(staged);
        assert!(writer.upgrade().is_none());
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
    fn damage_rows_and_effect_points_replay_from_their_supplied_recording() {
        use crate::combat::{
            capture::{records, replay, tag},
            captured::effect_weapon_point,
            damage_table::prepare_damage_tables,
            geometry::{EeCombatWeaponIn, EE_COMBAT_WEAPON_KIND_POINT},
            DAMAGE_COLUMNS,
        };
        let bytes = recorded(|owner| {
            let rows = [[7; DAMAGE_COLUMNS], [23; DAMAGE_COLUMNS]];
            prepare_damage_tables(owner, &rows, 0.01, 0.75, 1.25);
            let input = EeCombatWeaponIn {
                kind: EE_COMBAT_WEAPON_KIND_POINT,
                list_present: 1,
                chain: 1,
                scale: 2.,
                point: [3., 1., 4.],
                ..Default::default()
            };
            effect_weapon_point(owner, 3, &input, &[[1.; 16], [2.; 16]], &mut [0.; 3]);
        });
        let records = records(&bytes).unwrap();
        assert_eq!(records.iter().map(|r| r.tag).collect::<Vec<_>>(), [tag(b"CBDT"), tag(b"CBDT"), tag(b"CBEW")]);
        assert_eq!(&records[2].payload[..4], &3i32.to_le_bytes());
        for record in &records {
            assert_eq!(replay(record), Some(Ok(true)));
        }
    }

    #[test]
    fn network_decisions_use_the_supplied_session_and_respect_its_filters() {
        use crate::netmsg::decisions::{capture_decision, payload, DecisionKind};
        let tag = u32::from_le_bytes(*b"NMDC");
        let bytes = recorded(|owner| {
            capture_decision(owner, DecisionKind::CommandRuns, &[7, -2]);
            owner.with_stream(|s| s.filters.set_only(current().id(), &[1]));
            capture_decision(owner, DecisionKind::SelectionMarksLocal, &[19]);
        });
        assert_eq!(bytes, record_bytes(tag, &payload(DecisionKind::CommandRuns, &[7, -2])));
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
        use crate::app::player_capture::statistics_digest;
        use crate::ids::PlayerId;
        use crate::units::{player::PlayerQuery, player_tick::ViewedUnits};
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
        let bytes = recorded_on("player", world.shared.recording.clone(), move |_| {
            world.set_player(id, player);
            let handle = world.player_handle(id);
            assert_eq!(ViewedUnits::Begin(19).read(&world, handle), (false, false));
            // A recheck after unview must not record the player a second time.
            assert_eq!(ViewedUnits::AfterUnview.read(&world, handle), (false, false));
            world.clear();
            assert_eq!(ViewedUnits::Begin(20).read(&world, handle), (false, false));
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
    fn area_templates_are_independent_of_civilizations_and_other_streams() {
        let disabled = Recording::default();
        assert_eq!(disabled.begin_area_tick(), AreaTick::Inactive);
        for _ in 0..2 {
            let bytes = recorded(|owner| {
                assert_eq!(owner.begin_area_tick(), AreaTick::WithTemplates);
                assert!(owner.claim_civ_manager());
                owner.commit(4, b"reentry");
                assert_eq!(owner.begin_area_tick(), AreaTick::EffectsOnly);
            });
            assert_eq!(bytes, record_bytes(4, b"reentry"));
        }
    }

    #[test]
    fn civilization_header_is_claimed_once_for_each_recording() {
        for _ in 0..2 {
            let bytes = recorded(|owner| {
                assert!(owner.claim_civ_manager());
                owner.commit(7, b"nested");
                assert!(!owner.claim_civ_manager());
            });
            assert_eq!(bytes, record_bytes(7, b"nested"));
        }
    }

    #[test]
    fn decision_tables_are_emitted_once_per_recording_across_games() {
        let mut recording = CaptureStream::new(Vec::<u8>::new(), &[]);
        assert!(recording.claim_decision_tables());
        assert!(!recording.claim_decision_tables());
        let mut next = CaptureStream::new(Vec::<u8>::new(), &[]);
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
        let original = a.shared.recording.clone();
        assert!(!std::sync::Arc::ptr_eq(&original, &b.shared.recording));
        a.clear();
        assert!(std::sync::Arc::ptr_eq(&original, &a.shared.recording));
    }

    #[test]
    fn effect_sweep_filters_are_local_to_the_recording_and_end_after_the_sweep() {
        let tags = [*b"EFSW", *b"EFST", *b"EFMU"].map(u32::from_le_bytes);
        let other = u32::from_le_bytes(*b"NMDC");
        let disabled = Recording::default();
        disabled.only(&tags);
        disabled.exclusive(true);
        disabled.commit(tags[0], b"ignored");
        disabled.exclusive(false);
        disabled.only(&[]);
        assert!(!disabled.active());
        assert!(!disabled.keeps(tags[0]));

        let bytes = recorded(|owner| {
            owner.only(&tags);
            owner.exclusive(true);
            std::thread::scope(|scope| {
                scope.spawn(|| owner.commit(tags[0], b"other thread"));
            });
            owner.commit(other, b"unrelated");
            for tag in tags {
                owner.commit(tag, b"effect");
            }
            owner.exclusive(false);
            owner.only(&[]);
            owner.commit(other, b"resumed");
            std::thread::scope(|scope| {
                scope.spawn(|| owner.commit(tags[0], b"other thread resumed"));
            });
        });
        let mut expected = tags.map(|tag| record_bytes(tag, b"effect")).concat();
        expected.extend(record_bytes(other, b"resumed"));
        expected.extend(record_bytes(tags[0], b"other thread resumed"));
        assert_eq!(bytes, expected);
    }
}
