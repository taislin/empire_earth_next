//! The game retains ownership of native sample lifetimes. Simulation reads the
//! same rows during class construction and playback, even with the arena borrowed.
use crate::ids::SoundInstanceHandle;
use ee_data::tables::EeDataSoundFields;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, RwLock, Weak};

#[derive(Debug)]
pub struct SoundRecord(Mutex<(EeDataSoundFields, u32)>);

impl SoundRecord {
    pub fn new(fields: EeDataSoundFields) -> Self {
        Self(Mutex::new((fields, 0)))
    }
    pub fn set_volume(&self, volume: f32) {
        self.0.lock().unwrap().0.mVolume = volume;
    }
    pub fn set_sample(&self, sample: u32) {
        self.0.lock().unwrap().1 = sample;
    }
    pub fn snapshot(&self) -> (EeDataSoundFields, u32) {
        *self.0.lock().unwrap()
    }
}

/// The game's sample row. The catalog holds weak references so replacing it
/// never unloads a sample while locked. A caller pins the row for one operation.
pub trait Sample: Send + Sync {
    fn snapshot(&self) -> (EeDataSoundFields, u32);
    fn load(&self) -> i32;
    fn unload(&self);
    fn one_shot(&self, params: [f32; 3]);
    fn play(&self, sample: u32, params: [f32; 3], looping: bool);
    fn referenced(&self, sample: u32, params: [f32; 3], looping: bool)
        -> Option<(SoundInstanceHandle, Arc<dyn Voice>)>;
}

/// One native reference to a playing node. A unit takes its own reference
/// before the temporary returned by playback is dropped.
pub trait Voice: Send + Sync + std::fmt::Debug {
    fn retain(&self) -> Arc<dyn Voice>;
    fn instance(&self) -> u32;
    fn sample(&self) -> u32;
    fn looping(&self) -> bool;
    fn stop(&self, immediate: bool);
    fn parameters(&self, params: [f32; 3]);
}

#[derive(Default, Debug)]
struct Index {
    handles: Vec<usize>,
    rows: BTreeMap<usize, Weak<dyn Sample>>,
    voices: BTreeMap<SoundInstanceHandle, Vec<Arc<dyn Voice>>>,
}

#[derive(Default, Debug)]
pub struct Sounds(RwLock<Index>);

impl Sounds {
    pub fn replace(&self, rows: impl Iterator<Item = (usize, Weak<dyn Sample>)>) {
        let (handles, rows) = rows.map(|(key, row)| (key, (key, row))).unzip();
        let mut index = self.0.write().unwrap();
        index.handles = handles;
        index.rows = rows;
    }

    pub fn handle(&self, id: u32) -> usize {
        self.0.read().unwrap().handles.get(id as usize).copied().unwrap_or_default()
    }

    pub fn record(&self, key: usize) -> Option<Arc<dyn Sample>> {
        self.0.read().unwrap().rows.get(&key)?.upgrade()
    }

    pub fn play(&self, handle: usize, playback: Playback) {
        let Some(row) = self.record(handle) else { return };
        let (fields, sample) = row.snapshot();
        let (params, looping) = playback.resolve(fields);
        row.play(sample, params, looping);
    }

    pub fn referenced(&self, handle: usize, params: [f32; 3]) -> Option<SoundInstanceHandle> {
        let row = self.record(handle)?;
        let (fields, sample) = row.snapshot();
        let (id, node) = row.referenced(sample, params, fields.mLooping)?;
        self.0.write().unwrap().voices.entry(id).or_default().push(node);
        Some(id)
    }

    pub fn voice(&self, id: SoundInstanceHandle) -> Option<Arc<dyn Voice>> {
        self.0.read().unwrap().voices.get(&id)?.last().cloned()
    }

    pub fn retain(&self, id: SoundInstanceHandle) {
        if let Some(node) = self.voice(id) {
            let owned = node.retain();
            self.0.write().unwrap().voices.entry(id).or_default().push(owned);
        }
    }

    /// Drain outstanding unit references before the game frees its native
    /// node pool. A sample table replacement alone leaves live voices intact.
    pub fn clear_voices(&self) {
        let voices = std::mem::take(&mut self.0.write().unwrap().voices);
        drop(voices);
    }

    pub fn release(&self, id: SoundInstanceHandle) {
        let node = {
            let mut index = self.0.write().unwrap();
            let Some(nodes) = index.voices.get_mut(&id) else { return };
            let node = nodes.pop();
            if nodes.is_empty() {
                index.voices.remove(&id);
            }
            node
        };
        drop(node);
    }
}

/// A direct sample play can inherit its configured volume or loop flag.
/// One-shots use the separate load, play and register path.
pub enum Playback {
    DefaultVolume,
    Spatial([f32; 3]),
    Once([f32; 3]),
}

impl Playback {
    fn resolve(self, fields: EeDataSoundFields) -> ([f32; 3], bool) {
        match self {
            Self::DefaultVolume => ([fields.mVolume, 0.0, 1.0], false),
            Self::Spatial(params) => (params, fields.mLooping),
            Self::Once(params) => (params, false),
        }
    }
}

impl Sounds {
    pub fn try_load(&self, handle: usize, load: bool) -> Option<i32> {
        let row = self.record(handle)?;
        Some(if load {
            row.load()
        } else {
            row.unload();
            0
        })
    }
    pub fn load_media(&self, handle: usize, load: bool) -> i32 {
        self.try_load(handle, load).unwrap_or(if load { 9 } else { 0 })
    }
    pub fn one_shot(&self, handle: usize, params: [f32; 3]) {
        if let Some(row) = self.record(handle) {
            row.one_shot(params);
        }
    }
    pub fn volume(&self, handle: u64) -> f32 {
        self.record(handle as usize).map_or_else(|| EeDataSoundFields::default().mVolume, |r| r.snapshot().0.mVolume)
    }
}

/// Keep the catalog that provided a link until playback. Only the handle
/// crosses class callbacks, not a pinned sample row.
pub struct Cue {
    pub handle: u64,
    pub(super) catalog: Arc<Sounds>,
}

impl Cue {
    pub(crate) fn new(world: &crate::World, handle: u64) -> Self {
        Self { handle, catalog: world.shared.sounds.clone() }
    }

    pub(crate) fn play(&self, playback: Playback) {
        self.catalog.play(self.handle as usize, playback);
    }
    pub(crate) fn one_shot(&self, params: [f32; 3]) {
        self.catalog.one_shot(self.handle as usize, params);
    }
    #[cfg(test)]
    pub(crate) fn mock(handle: u64) -> Self {
        Self { handle, catalog: Arc::default() }
    }
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
pub(crate) enum UnitCue {
    Death,
    Creation,
}

#[cfg(not(test))]
impl crate::units::cu_records::RecordQuery for UnitCue {
    type Value = Cue;
    fn resolve(self, world: &crate::World, unit: u64) -> Cue {
        let stats = world
            .units()
            .get_by_handle(unit)
            .and_then(|u| world.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats)));
        Cue::new(
            world,
            stats.map_or(0, |upgrade| match self {
                Self::Death => upgrade.links.mDeathSound.raw() as u64,
                Self::Creation => upgrade.links.mCreationSound.raw() as u64,
            }),
        )
    }
}

/// The node ID belongs to this unit's catalog. Keep both together when
/// leaving the world borrow. The voice is looked up at the actual playback
/// step so a sound callback can replace or remove it.
#[derive(Default)]
pub struct UnitAudio {
    pub catalog: Arc<Sounds>,
    pub current: Option<SoundInstanceHandle>,
}

impl UnitAudio {
    fn read(world: &crate::World, unit: u64) -> Self {
        Self {
            catalog: world.shared.sounds.clone(),
            current: world.units().get_by_handle(unit).and_then(|u| u.complex.mSound),
        }
    }

    pub fn voice(&self) -> Option<Arc<dyn Voice>> {
        self.catalog.voice(self.current?)
    }
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
pub(super) struct PlaybackSource;

#[cfg(not(test))]
impl crate::units::cu_records::RecordQuery for PlaybackSource {
    type Value = UnitAudio;
    fn resolve(self, world: &crate::World, unit: u64) -> UnitAudio {
        UnitAudio::read(world, unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Playing(Arc<Sounds>, Arc<()>);
    impl Voice for Playing {
        fn retain(&self) -> Arc<dyn Voice> {
            assert!(self.0 .0.try_write().is_ok());
            Arc::new(Self(self.0.clone(), self.1.clone()))
        }
        fn instance(&self) -> u32 {
            12
        }
        fn sample(&self) -> u32 {
            8
        }
        fn looping(&self) -> bool {
            true
        }
        fn stop(&self, _: bool) {}
        fn parameters(&self, _: [f32; 3]) {}
    }
    impl Drop for Playing {
        fn drop(&mut self) {
            assert!(self.0 .0.try_write().is_ok());
        }
    }

    struct Row {
        sounds: Arc<Sounds>,
        record: SoundRecord,
        live: Arc<()>,
    }
    impl Sample for Row {
        fn snapshot(&self) -> (EeDataSoundFields, u32) {
            self.record.snapshot()
        }
        fn load(&self) -> i32 {
            self.record.set_sample(8);
            0
        }
        fn unload(&self) {
            self.record.set_sample(0)
        }
        fn one_shot(&self, _: [f32; 3]) {
            panic!("unexpected one shot")
        }
        fn play(&self, _: u32, _: [f32; 3], _: bool) {
            panic!("stale row played")
        }
        fn referenced(
            &self,
            sample: u32,
            params: [f32; 3],
            looping: bool,
        ) -> Option<(SoundInstanceHandle, Arc<dyn Voice>)> {
            self.sounds.replace(std::iter::empty());
            self.unload();
            assert_eq!((sample, params, looping), (8, [0.25, -0.5, 1.5], true));
            Some((SoundInstanceHandle::from_raw(25)?, Arc::new(Playing(self.sounds.clone(), self.live.clone()))))
        }
    }

    fn install(sounds: &Arc<Sounds>) -> Arc<Row> {
        let row = Arc::new(Row {
            sounds: sounds.clone(),
            live: Arc::new(()),
            record: SoundRecord::new(EeDataSoundFields { mLooping: true, ..Default::default() }),
        });
        let weak = Arc::downgrade(&row);
        let weak: Weak<dyn Sample> = weak;
        sounds.replace([(7, weak)].into_iter());
        row
    }

    #[test]
    fn sound_rows_follow_the_owner_and_mirror_load_and_volume_changes() {
        let sounds = Arc::new(Sounds::default());
        let row = install(&sounds);
        assert_eq!(sounds.handle(0), 7);
        assert_eq!(sounds.handle(u32::MAX), 0);
        assert_eq!(Sounds::default().handle(0), 0);
        row.record.set_sample(34);
        row.record.set_volume(0.75);
        let (fields, id) = sounds.record(7).unwrap().snapshot();
        assert_eq!(id, 34);
        assert_eq!(Playback::DefaultVolume.resolve(fields), ([0.75, 0.0, 1.0], false));
        let params = [0.5, -0.25, 2.0];
        assert_eq!(Playback::Spatial(params).resolve(fields), (params, true));
        assert_eq!(Playback::Once(params).resolve(fields), (params, false));
        drop(row);
        assert!(sounds.record(7).is_none());
    }

    #[test]
    fn unit_voice_stays_with_its_world_and_is_resolved_after_playback() {
        let mut first = crate::World::new();
        let mut second = crate::World::new();
        let row = install(&first.shared.sounds);
        row.load();
        let id = first.shared.sounds.referenced(7, [0.25, -0.5, 1.5]).unwrap();
        let bind = |world: &mut crate::World| {
            let mut unit = Box::new(crate::world::Unit::new(true));
            unit.complex.mSound = Some(id);
            let (_, handle) = world.units_mut().insert(unit, false);
            UnitAudio::read(world, handle)
        };
        let a = bind(&mut first);
        let b = bind(&mut second);
        assert_eq!(a.voice().unwrap().sample(), 8);
        assert!(b.voice().is_none());
        first.shared.sounds.release(id);
        assert!(a.voice().is_none());
    }

    #[test]
    fn playback_can_unload_the_catalog_before_returning_its_node() {
        let world = crate::World::new();
        let cue = Cue::new(&world, 7);
        let sounds = world.shared.sounds.clone();
        drop(world);
        let row = install(&sounds);
        assert_eq!(row.load(), 0);
        let id = sounds.referenced(7, [0.25, -0.5, 1.5]).unwrap();
        assert_eq!(id.raw(), 25);
        assert_eq!(sounds.handle(0), 0);
        cue.play(Playback::DefaultVolume);
        sounds.retain(id);
        assert_eq!(Arc::strong_count(&row.live), 3);
        sounds.release(id);
        assert_eq!(sounds.voice(id).unwrap().sample(), 8);
        assert_eq!(Arc::strong_count(&row.live), 2);
        sounds.release(id);
        assert_eq!(Arc::strong_count(&row.live), 1);
        assert!(sounds.voice(id).is_none());
    }

    #[test]
    fn teardown_releases_all_outstanding_references_outside_the_lock() {
        let sounds = Arc::new(Sounds::default());
        let row = install(&sounds);
        row.load();
        let id = sounds.referenced(7, [0.25, -0.5, 1.5]).unwrap();
        sounds.retain(id);
        sounds.clear_voices();
        assert!(sounds.voice(id).is_none());
        assert_eq!(Arc::strong_count(&row.live), 1);
        sounds.release(id); // subsequent unit teardown
    }
}
