//! `SESoundManager` whole in Rust: the manager's objects (the sound path, the mixer, the scavenger thread, its two
//! events and the lock) around its bookkeeping and decisions (`manager.rs`), over the Rust nodes and samples
//! (`objects.rs`). Managers are addressed by safe 1-based `usize` handles (0 = none).
//!
//! Every lock is taken where the C++ took it, and the checks the C++ made before taking it (a 0 node, a none
//! instance id) come first, before the manager is touched: the headless simulation calls `Stop(node)` on a 0
//! manager with a 0 node.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::sound::manager::{FileSpec, Host, Node, NodeFields, Sample, SoundManager, NONE};
use crate::sound::mixerobj::{self, spim};
use crate::sound::objects;
use crate::sound::sys;

/// A retained search source. A lookup can finish on the old path during SetPath.
#[cfg(not(test))]
pub type SoundPath = Option<Arc<dyn Fn(&str) -> Option<FileSpec> + Send + Sync>>;

/// The original reference-count trace addresses mock paths by index.
#[cfg(test)]
pub type SoundPath = usize;

/// The manager.
pub struct EeSoundManager {
    state: Mutex<SoundManager>,
    menu_music: Mutex<super::menu_music::State>,
    path: Mutex<SoundPath>,
    mixer: usize,
    thread: AtomicUsize,
    finished: AtomicUsize,
    exit: AtomicUsize,
    lock: usize,
    muted: AtomicBool,
    pace: Pace,
}

/// What paces the scavenger's passes.
enum Pace {
    /// Its thread: a pass every second of real time (the game).
    RealTime,
    /// The game's clock: a pass every second of game time, run by [`advance_game_clock`] (the headless simulation,
    /// whose mixer is on the game's clock too).
    GameClock(Mutex<GamePace>),
}

/// The game-clocked scavenger's place on the game's clock.
#[derive(Debug, Default)]
struct GamePace {
    /// the game time of the last advance; None before the first (the clock starts there)
    last_ms: Option<i64>,
    /// game time since the last pass
    since_pass_ms: i64,
}

/// A pass every second, as the scavenger thread's wait.
const SCAVENGE_INTERVAL_MS: i64 = 1000;

impl GamePace {
    /// The clock reached `game_ms`: the passes due since the last advance. A clock that went back (another game)
    /// starts again from there.
    fn advance_to(&mut self, game_ms: i64) -> i64 {
        let elapsed = match self.last_ms {
            Some(last) if game_ms >= last => game_ms - last,
            _ => 0,
        };
        self.last_ms = Some(game_ms);
        self.since_pass_ms += elapsed;
        let passes = self.since_pass_ms / SCAVENGE_INTERVAL_MS;
        self.since_pass_ms %= SCAVENGE_INTERVAL_MS;
        passes
    }
}

static MANAGERS: Mutex<Vec<Option<Arc<EeSoundManager>>>> = Mutex::new(Vec::new());

fn managers() -> std::sync::MutexGuard<'static, Vec<Option<Arc<EeSoundManager>>>> {
    MANAGERS.lock().unwrap_or_else(|e| e.into_inner())
}

fn get_manager(m: usize) -> Option<Arc<EeSoundManager>> {
    managers().get(m.wrapping_sub(1)).and_then(|o| o.clone())
}

pub(super) fn with_menu_music(m: usize, f: impl FnOnce(&mut super::menu_music::State)) {
    if let Some(manager) = get_manager(m) {
        let mut state = manager.menu_music.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut state);
    }
}

/// The objects as the decisions see them: the nodes and samples (Rust's), the manager's mixer and sound path.
struct Objects {
    mixer: usize,
    path: SoundPath,
}

impl Objects {
    fn spim(&self) -> mixerobj::EeSoundSpim {
        spim(self.mixer)
    }
}

impl Host for Objects {
    fn node_new(&mut self) -> Node {
        Node(objects::node_new())
    }
    fn node_reference(&mut self, n: Node) {
        objects::ee_sound_node_reference(n.0)
    }
    fn node_dereference(&mut self, n: Node) {
        objects::ee_sound_node_dereference(n.0)
    }
    fn node(&self, n: Node) -> NodeFields {
        objects::node_fields(n.0)
    }
    fn set_node(&mut self, n: Node, f: &NodeFields) {
        objects::node_set_fields(n.0, *f)
    }
    fn sample_is_looping(&self, s: Sample) -> bool {
        objects::ee_sound_sample_is_looping(s.0)
    }
    fn sample_set_looping(&mut self, s: Sample, looping: bool) {
        objects::ee_sound_sample_set_is_looping(s.0, looping)
    }
    fn sample_volume(&self, s: Sample) -> f32 {
        objects::ee_sound_sample_volume(s.0)
    }
    fn sample_pan(&self, s: Sample) -> f32 {
        objects::ee_sound_sample_pan(s.0)
    }
    fn sample_pitch(&self, s: Sample) -> f32 {
        objects::ee_sound_sample_pitch(s.0)
    }
    fn sample_set_volume(&mut self, s: Sample, v: f32) -> i32 {
        objects::ee_sound_sample_set_volume(s.0, v)
    }
    fn sample_set_pan(&mut self, s: Sample, v: f32) -> i32 {
        objects::ee_sound_sample_set_pan(s.0, v)
    }
    fn sample_set_pitch(&mut self, s: Sample, v: f32) -> i32 {
        objects::ee_sound_sample_set_pitch(s.0, v)
    }
    fn sample_mixer_channel(&self, s: Sample) -> u32 {
        objects::ee_sound_sample_mixer_channel(s.0)
    }
    fn sample_set_mixer_channel(&mut self, s: Sample, channel: u32) {
        objects::ee_sound_sample_set_mixer_channel(s.0, channel)
    }
    fn sample_length(&self, s: Sample) -> u32 {
        objects::ee_sound_sample_length_in_samples(s.0)
    }
    fn sample_rate(&self, s: Sample) -> u32 {
        objects::ee_sound_sample_rate(s.0)
    }
    fn sample_load(&mut self, file: &mut FileSpec) -> Sample {
        let s = objects::sample_new();
        #[cfg(not(test))]
        let spec = file.as_mut_ptr() as usize;
        #[cfg(test)]
        let spec = file.0;
        objects::ee_sound_sample_load_wave_data(s, spec);
        Sample(s)
    }
    fn sample_duplicate(&mut self, s: Sample) -> Option<Sample> {
        let mut copy = 0usize;
        self.spim().duplicate_sample.expect("SPIMDuplicateSample")(s.0, &mut copy);
        (copy != 0).then_some(Sample(copy))
    }
    fn sample_delete(&mut self, s: Option<Sample>) {
        if let Some(s) = s {
            objects::sample_delete(s.0)
        }
    }
    fn find_file(&mut self, name: &[u8]) -> Option<FileSpec> {
        let name = std::str::from_utf8(name).ok()?;
        #[cfg(not(test))]
        {
            self.path.as_ref()?(name)
        }
        #[cfg(test)]
        {
            if self.path == 0 {
                return None;
            }
            let f = sys::ee_soundcpp_find_file(self.path, name);
            (f != 0).then_some(FileSpec(f))
        }
    }
    fn file_delete(&mut self, f: FileSpec) {
        #[cfg(test)]
        sys::ee_soundcpp_file_delete(f.0);
        #[cfg(not(test))]
        drop(f);
    }
    fn stop_channel(&mut self, channel: u32) {
        self.spim().stop_channel.expect("SPIMStopChannel")(channel);
    }
    fn set_sample_offset(&mut self, s: Sample, offset: u32) {
        self.spim().set_sample_offset.expect("SPIMSetSampleOffset")(s.0, offset);
    }
    fn channel_state(&mut self, channel: u32) -> i32 {
        self.spim().is_channel_busy_playing.expect("SPIMIsChannelBusyPlaying")(channel)
    }
    fn playback_time(&mut self, s: Sample) -> (i32, i32) {
        let (mut total, mut remaining) = (0i32, 0i32);
        self.spim().get_sample_playback_time.expect("SPIMGetSamplePlayBackTime")(s.0, &mut total, &mut remaining);
        (total, remaining)
    }
    fn set_channel_sample(&mut self, channel: u32, s: Sample) -> i32 {
        self.spim().set_channel_sample.expect("SPIMSetChannelSample")(channel, s.0)
    }
    fn play_channel(&mut self, channel: u32) {
        self.spim().play_channel.expect("SPIMPlayChannel")(channel);
    }
    fn stop_all_channels(&mut self) {
        self.spim().stop_all_channels.expect("SPIMStopAllChannels")();
    }
    fn destroy_channels(&mut self) {
        self.spim().destroy_channels.expect("SPIMDestroyChannels")();
    }
    fn create_channels(&mut self, count: u32) -> i32 {
        self.spim().create_channels.expect("SPIMCreateChannels")(count, 0)
    }
}

impl EeSoundManager {
    /// The decisions under the manager's lock (taken by the caller where the C++ took it).
    fn run<R>(&self, f: impl FnOnce(&mut SoundManager, &mut Objects) -> R) -> R {
        let mut guard = self.state.try_lock().expect("ee_sound: the sound manager was re-entered");
        #[cfg(not(test))]
        let path = self.path.lock().unwrap().clone();
        #[cfg(test)]
        let path = *self.path.lock().unwrap();
        let mut h = Objects { mixer: self.mixer, path };
        f(&mut guard, &mut h)
    }

    fn locked<R>(&self, f: impl FnOnce(&mut SoundManager, &mut Objects) -> R) -> R {
        sys::locked(self.lock, || self.run(f))
    }
}

/// The host for the node-only calls (they touch the node and its sample, not the manager's mixer or path).
fn node_objects() -> Objects {
    Objects { mixer: 0, path: SoundPath::default() }
}

fn node_handle(n: Option<Node>) -> usize {
    n.map_or(0, |n| n.0)
}

/// `SESoundManager::Create(path, mixer, categoryCount, channelCount)`: the pool lock, the path reference, the
/// channel count (from the mixer when 0), the manager's lock, its two events and the scavenger thread.
pub fn ee_sound_manager_new(path: SoundPath, mixer: usize, category_count: u32, channel_count: u32) -> usize {
    sys::verify(mixer != 0, b"inMixer != NULL\0", 204);
    sys::verify(category_count > 0, b"inCategoryCount > 0\0", 205);
    objects::create_pool_lock();
    #[cfg(test)]
    if path != 0 {
        sys::ee_soundcpp_path_reference(path);
    }
    let channels =
        if channel_count != 0 { channel_count } else { spim(mixer).get_channel_count.expect("SPIMGetChannelCount")() };
    let state = SoundManager::new(category_count, channels);
    let lock = sys::ee_ts_section_new();
    let mgr = Arc::new(EeSoundManager {
        state: Mutex::new(state),
        menu_music: Mutex::default(),
        path: Mutex::new(path),
        mixer,
        thread: AtomicUsize::new(0),
        finished: AtomicUsize::new(0),
        exit: AtomicUsize::new(0),
        lock,
        muted: AtomicBool::new(false),
        pace: if ee_base::plat_core::sim::gPlatSimMode.get() != 0 {
            Pace::GameClock(Mutex::new(GamePace::default()))
        } else {
            Pace::RealTime
        },
    });
    let mut finished = 0usize;
    let r = sys::ee_ts_event_new(&mut finished, true);
    sys::verify(r == 0, b"TSScheduler::CreateEvent(this->mScavengerThreadFinishedEvent) == keseOK\0", 248);
    mgr.finished.store(finished, Ordering::SeqCst);

    let mut exit = 0usize;
    let r = sys::ee_ts_event_new(&mut exit, true);
    sys::verify(r == 0, b"TSScheduler::CreateEvent(this->mScavengerThreadExitEvent) == keseOK\0", 249);
    mgr.exit.store(exit, Ordering::SeqCst);

    let mgr_for_thread = Arc::clone(&mgr);
    let mut thread = 0usize;
    let r = sys::ee_ts_thread_spawn(&mut thread, Box::new(move || scavenger(&mgr_for_thread)), 0, false);
    sys::verify(
        r == 0,
        b"TSScheduler::CreateThread(this->mScavengerThread, SESoundManager::Scavenger, this) == keseOK\0",
        255,
    );
    mgr.thread.store(thread, Ordering::SeqCst);
    sys::ee_ts_thread_set_name(thread, "SoundScavngr");

    let mut tbl = managers();
    if let Some(i) = tbl.iter().position(Option::is_none) {
        tbl[i] = Some(mgr);
        i + 1
    } else {
        tbl.push(Some(mgr));
        tbl.len()
    }
}

/// `SESoundManager::Destroy` (the destructor): the scavenger stopped, the thread, events and lock gone, every paused
/// instance dropped, every sample and category deleted, the mixer's channels stopped and destroyed; the path
/// dereferenced.
pub fn ee_sound_manager_free(m: usize) {
    super::menu_music::release(m);
    let Some(me) = managers().get_mut(m.wrapping_sub(1)).and_then(Option::take) else {
        return;
    };
    let exit = me.exit.load(Ordering::SeqCst);
    let finished = me.finished.load(Ordering::SeqCst);
    let thread = me.thread.load(Ordering::SeqCst);
    sys::ee_ts_event_set(exit);
    sys::ee_ts_event_wait(finished, sys::WAIT_INFINITE);
    sys::ee_ts_thread_free(thread);
    sys::ee_ts_event_free(finished);
    sys::ee_ts_event_free(exit);
    sys::ee_ts_section_free(me.lock);
    me.run(|s, h| s.destroy(h));
    #[cfg(test)]
    let path = *me.path.lock().unwrap();
    drop(me);
    #[cfg(test)]
    if path != 0 {
        sys::ee_soundcpp_path_dereference(path);
    }
}

/// The scavenger thread: every second retires finished or silent channels, detaches the samples of silent paused
/// instances and restarts the loudest paused instances on free channels; the one-shot sounds are updated every turn.
fn scavenger(m: &Arc<EeSoundManager>) {
    let exit = m.exit.load(Ordering::SeqCst);
    let events = [exit];
    sys::ee_soundcpp_fp_precision53();
    if let Pace::GameClock(_) = m.pace {
        // the passes run on the game's clock (advance_game_clock): the thread only waits for the exit
        sys::ee_ts_event_wait(exit, sys::WAIT_INFINITE);
        sys::ee_ts_event_clear(exit);
        sys::ee_ts_event_set(m.finished.load(Ordering::SeqCst));
        return;
    }
    loop {
        sys::ee_soundcpp_fp_check();
        m.locked(|s, h| s.update_one_shots(h));
        match sys::ee_ts_event_wait_any(&events, 1000) {
            0 => {
                sys::ee_ts_event_clear(exit);
                break;
            }
            sys::WAIT_TIMEOUT => {
                let muted = m.muted.load(Ordering::SeqCst);
                m.locked(|s, h| s.scavenge(h, muted));
                sys::PlatSleep(1);
            }
            sys::WAIT_FAILED => {
                sys::PlatGetLastError();
            }
            _ => {}
        }
    }
    sys::ee_ts_event_set(m.finished.load(Ordering::SeqCst));
}

/// The game's clock reached `game_ms` (the headless simulation, after each communications tick, on the physics
/// thread): the game-clocked mixer mixes the game time since the last call, then each game-clocked manager runs
/// the scavenger's passes due, one per second of game time (the thread's pass, then its one-shot update). So a
/// sound plays for its length in game time, and whether a channel is free is the same in every run.
pub fn advance_game_clock(game_ms: i64) {
    crate::mixer::device::advance_game_clock(game_ms);
    let live: Vec<Arc<EeSoundManager>> = managers().iter().flatten().cloned().collect();
    for m in live {
        let Pace::GameClock(pace) = &m.pace else { continue };
        let passes = pace.lock().unwrap_or_else(|e| e.into_inner()).advance_to(game_ms);
        for _ in 0..passes {
            let muted = m.muted.load(Ordering::SeqCst);
            m.locked(|s, h| s.scavenge(h, muted));
            m.locked(|s, h| s.update_one_shots(h));
        }
    }
}

/// `GetAvailableChannels`.
pub fn ee_sound_manager_available_channels(m: usize) -> u32 {
    get_manager(m).map_or(0, |me| me.locked(|s, _| s.available_channels))
}

/// `GetInstanceID(node)` (`NONE`: no node).
pub fn ee_sound_manager_node_instance_id(m: usize, node: usize) -> u32 {
    if node == 0 {
        return NONE;
    }
    let Some(me) = get_manager(m) else {
        return NONE;
    };
    sys::locked(me.lock, || objects::node_fields(node).instance_id)
}

/// `GetSampleID(node)` (`NONE`: no node).
pub fn ee_sound_manager_node_sample_id(m: usize, node: usize) -> u32 {
    if node == 0 {
        return NONE;
    }
    let Some(me) = get_manager(m) else {
        return NONE;
    };
    sys::locked(me.lock, || objects::node_fields(node).sample_id)
}

/// `GetIsLooping(id)`.
pub fn ee_sound_manager_is_looping(m: usize, id: u32) -> bool {
    if id == NONE {
        return false;
    }
    get_manager(m).is_some_and(|me| me.locked(|s, h| s.is_looping(h, id)))
}

/// The node form (`false` without a node).
pub fn ee_sound_manager_node_is_looping(m: usize, node: usize) -> bool {
    if node == 0 {
        return false;
    }
    let Some(me) = get_manager(m) else {
        return false;
    };
    sys::locked(me.lock, || SoundManager::node_is_looping(&node_objects(), Node(node)))
}

/// The node form (`false` without a node).
pub fn ee_sound_manager_node_is_playing(m: usize, node: usize) -> bool {
    if node == 0 {
        return false;
    }
    let Some(me) = get_manager(m) else {
        return false;
    };
    sys::locked(me.lock, || SoundManager::node_is_playing(&node_objects(), Node(node)))
}

/// The node form (`0.0` without a node).
pub fn ee_sound_manager_node_pan(m: usize, node: usize) -> f32 {
    if node == 0 {
        return 0.0;
    }
    let Some(me) = get_manager(m) else {
        return 0.0;
    };
    sys::locked(me.lock, || SoundManager::node_pan(&node_objects(), Node(node)))
}

/// The node form (`0.0` without a node).
pub fn ee_sound_manager_node_pitch(m: usize, node: usize) -> f32 {
    if node == 0 {
        return 0.0;
    }
    let Some(me) = get_manager(m) else {
        return 0.0;
    };
    sys::locked(me.lock, || SoundManager::node_pitch(&node_objects(), Node(node)))
}

/// The instance-id form, under the lock.
pub fn ee_sound_manager_is_playing(m: usize, id: u32) -> bool {
    get_manager(m).is_some_and(|me| me.locked(|s, h| s.is_playing(h, id)))
}
pub fn ee_sound_manager_pan(m: usize, id: u32) -> f32 {
    get_manager(m).map_or(0.0, |me| me.locked(|s, h| s.pan(h, id)))
}
pub fn ee_sound_manager_pitch(m: usize, id: u32) -> f32 {
    get_manager(m).map_or(0.0, |me| me.locked(|s, h| s.pitch(h, id)))
}
pub fn ee_sound_manager_sample_id(m: usize, id: u32) -> u32 {
    get_manager(m).map_or(NONE, |me| me.locked(|s, h| s.sample_id(h, id)))
}
pub fn ee_sound_manager_sample_rate(m: usize, id: u32) -> u32 {
    get_manager(m).map_or(0, |me| me.locked(|s, h| s.sample_rate(h, id)))
}
pub fn ee_sound_manager_time_left(m: usize, id: u32) -> i32 {
    get_manager(m).map_or(-1, |me| me.locked(|s, h| s.time_left_of(h, id)))
}
pub fn ee_sound_manager_total_play_time(m: usize, id: u32) -> i32 {
    get_manager(m).map_or(-1, |me| me.locked(|s, h| s.total_play_time_of(h, id)))
}
pub fn ee_sound_manager_volume(m: usize, id: u32) -> f32 {
    get_manager(m).map_or(0.0, |me| me.locked(|s, h| s.volume(h, id)))
}
pub fn ee_sound_manager_unload(m: usize, id: u32) -> i32 {
    get_manager(m).map_or(9, |me| me.locked(|s, h| s.unload(h, id)))
}

/// `GetAndReferenceSoundInstance` (0: none).
pub fn ee_sound_manager_get_and_reference(m: usize, id: u32) -> usize {
    if id == NONE {
        return 0;
    }
    get_manager(m).map_or(0, |me| {
        me.locked(|s, h| {
            let n = s.find_instance(h, id);
            if let Some(n) = n {
                h.node_reference(n);
            }
            node_handle(n)
        })
    })
}

/// `Load` -> the sample id (`NONE`: not loaded).
pub fn ee_sound_manager_load(m: usize, name: &[u8], category: u32, max: u32) -> u32 {
    get_manager(m).map_or(NONE, |me| me.locked(|s, h| s.load(h, name, category, max)))
}

/// `PlayAndReturnReferencedNode` (0: not played).
pub fn ee_sound_manager_play_node(m: usize, sample_id: u32, volume: f32, pan: f32, pitch: f32, looping: bool) -> usize {
    get_manager(m).map_or(0, |me| me.locked(|s, h| node_handle(s.play(h, sample_id, volume, pan, pitch, looping))))
}

/// `Play` -> the new instance id (`NONE`: not played).
pub fn ee_sound_manager_play(m: usize, sample_id: u32, volume: f32, pan: f32, pitch: f32, looping: bool) -> u32 {
    let n = ee_sound_manager_play_node(m, sample_id, volume, pan, pitch, looping);
    if n == 0 {
        return NONE;
    }
    let Some(me) = get_manager(m) else {
        return NONE;
    };
    sys::locked(me.lock, || {
        let id = objects::node_fields(n).instance_id;
        objects::ee_sound_node_dereference(n);
        id
    })
}

/// `RegisterOneShotSound`.
pub fn ee_sound_manager_register_one_shot(m: usize, sample_id: u32, id: u32) -> i32 {
    get_manager(m).map_or(9, |me| me.locked(|s, h| s.register_one_shot(h, sample_id, id)))
}

/// `SetCategoryPercentage` -> the category's instance limit.
pub fn ee_sound_manager_set_category_percentage(m: usize, category: u32, percent: f32) -> u32 {
    let p = percent as f64;
    sys::verify((0.0..=1.0).contains(&p), b"inPercent >= 0.0 && inPercent <= 1.0\0", 2936);
    get_manager(m).map_or(0, |me| me.locked(|s, _| s.set_category_percentage(category, percent)))
}

/// `SetCategoryPriority`.
pub fn ee_sound_manager_set_category_priority(m: usize, category: u32, priority: u32) -> i32 {
    get_manager(m).map_or(9, |me| me.locked(|s, _| s.set_category_priority(category, priority)))
}

/// `SetMaxChannels`.
pub fn ee_sound_manager_set_max_channels(m: usize, count: u32) -> i32 {
    get_manager(m).map_or(9, |me| me.locked(|s, h| s.set_max_channels(h, count)))
}

/// `SetPath`: the old path dereferenced, the new one referenced.
pub fn ee_sound_manager_set_path(m: usize, path: SoundPath) {
    let Some(me) = get_manager(m) else {
        return;
    };
    let old = std::mem::replace(&mut *me.path.lock().unwrap(), path);
    #[cfg(not(test))]
    drop(old);
    #[cfg(test)]
    if old != 0 {
        sys::ee_soundcpp_path_dereference(old);
    }
    #[cfg(test)]
    if path != 0 {
        sys::ee_soundcpp_path_reference(path);
    }
}

/// `GetPath`.
#[cfg(test)]
pub fn ee_sound_manager_path(m: usize) -> usize {
    get_manager(m).map_or(0, |me| *me.path.lock().unwrap())
}

/// `SetVolume(id)`, `SetPan(id)`, `SetPitch(id)`, `SetSoundParameters(id)`: under the lock.
pub fn ee_sound_manager_set_volume(m: usize, id: u32, v: f32) -> i32 {
    get_manager(m).map_or(9, |me| me.locked(|s, h| s.set_volume(h, id, v)))
}
pub fn ee_sound_manager_set_pan(m: usize, id: u32, v: f32) -> i32 {
    get_manager(m).map_or(9, |me| me.locked(|s, h| s.set_pan(h, id, v)))
}
pub fn ee_sound_manager_set_pitch(m: usize, id: u32, v: f32) -> i32 {
    get_manager(m).map_or(9, |me| me.locked(|s, h| s.set_pitch(h, id, v)))
}
pub fn ee_sound_manager_set_parameters(m: usize, id: u32, volume: f32, pan: f32, pitch: f32) -> i32 {
    get_manager(m).map_or(9, |me| me.locked(|s, h| s.set_parameters(h, id, volume, pan, pitch)))
}

/// The node forms of `SetVolume`, `SetPan`, `SetPitch`: the lock is taken even without a node (as the C++ took it).
pub fn ee_sound_manager_node_set(m: usize, node: usize, which: u32, v: f32) -> i32 {
    let Some(me) = get_manager(m) else {
        return 0;
    };
    sys::locked(me.lock, || {
        if node == 0 {
            return 0;
        }
        let h = &mut node_objects();
        let n = Node(node);
        match which {
            0 => SoundManager::node_set_volume(h, n, v),
            1 => SoundManager::node_set_pan(h, n, v),
            _ => SoundManager::node_set_pitch(h, n, v),
        }
    })
}

/// `SetSoundParameters(node)` (no lock without a node).
pub fn ee_sound_manager_node_set_parameters(m: usize, node: usize, volume: f32, pan: f32, pitch: f32) -> i32 {
    if node == 0 {
        return 0;
    }
    let Some(me) = get_manager(m) else {
        return 0;
    };
    sys::locked(me.lock, || SoundManager::node_set_parameters(&mut node_objects(), Node(node), volume, pan, pitch))
}

/// `Stop(id, letFinish)`.
pub fn ee_sound_manager_stop(m: usize, id: u32, let_finish: bool) -> i32 {
    if id == NONE {
        return 0;
    }
    get_manager(m).map_or(0, |me| me.locked(|s, h| s.stop(h, id, let_finish)))
}

/// `Stop(node, flag)`: by the node's instance id, read under the lock.
pub fn ee_sound_manager_stop_node(m: usize, node: usize, flag: bool) -> i32 {
    if node == 0 {
        return 0;
    }
    let Some(me) = get_manager(m) else {
        return 0;
    };
    let id = sys::locked(me.lock, || objects::node_fields(node).instance_id);
    if id != NONE {
        ee_sound_manager_stop(m, id, flag);
    }
    0
}

/// `StopAllOneShotSounds`.
pub fn ee_sound_manager_stop_all_one_shots(m: usize) -> i32 {
    get_manager(m).map_or(0, |me| me.locked(|s, h| s.stop_all_one_shots(h)))
}

/// `GetCriticalSection` (a `TSCriticalSection` handle).
pub fn ee_sound_manager_lock(m: usize) -> usize {
    get_manager(m).map_or(0, |me| me.lock)
}

/// `GetIsMuted` / `SetIsMuted` (read by the scavenger's pass).
pub fn ee_sound_manager_muted(m: usize) -> bool {
    get_manager(m).is_some_and(|me| me.muted.load(Ordering::SeqCst))
}
pub fn ee_sound_manager_set_muted(m: usize, muted: bool) {
    if let Some(me) = get_manager(m) {
        me.muted.store(muted, Ordering::SeqCst);
    }
}

/// `GetHighestTimerDelay`, `GetMaxChannels` (the mixer's).
pub fn ee_sound_manager_mixer_value(m: usize, which: u32) -> u32 {
    let Some(me) = get_manager(m) else {
        return 0;
    };
    let s = spim(me.mixer);
    match which {
        0 => s.get_highest_timer_delay.expect("SPIMGetHighestTimerDelay")(),
        _ => s.get_maximum_channel_count.expect("SPIMGetMaximumChannelCount")(),
    }
}

/// `GetMasterVolume`.
pub fn ee_sound_manager_master_volume(m: usize) -> f32 {
    get_manager(m).map_or(0.0, |me| spim(me.mixer).get_volume.expect("SPIMGetVolume")())
}

/// `SetMasterVolume`, `SetLatency(ms)`, `MixAhead` (the mixer's results).
pub fn ee_sound_manager_set_master_volume(m: usize, v: f32) -> i32 {
    get_manager(m).map_or(9, |me| spim(me.mixer).set_volume.expect("SPIMSetVolume")(v))
}
pub fn ee_sound_manager_set_latency(m: usize, milliseconds: u32) -> i32 {
    get_manager(m).map_or(9, |me| spim(me.mixer).set_latency.expect("SPIMSetLatency")(milliseconds))
}
pub fn ee_sound_manager_mix_ahead(m: usize) -> i32 {
    get_manager(m).map_or(9, |me| spim(me.mixer).mix_ahead.expect("SPIMMixAhead")())
}

#[cfg(test)]
mod tests {
    use super::GamePace;

    #[test]
    fn the_game_clocked_scavenger_passes_once_a_game_second() {
        let mut p = GamePace::default();
        assert_eq!(p.advance_to(7000), 0, "the clock starts at the first advance");
        assert_eq!(p.advance_to(7999), 0);
        assert_eq!(p.advance_to(8000), 1);
        assert_eq!(p.advance_to(10500), 2);
        assert_eq!(p.advance_to(10999), 0);
        assert_eq!(p.advance_to(11000), 1);
        assert_eq!(p.advance_to(200), 0, "another game: the clock starts again there");
        assert_eq!(p.advance_to(1199), 0);
        assert_eq!(p.advance_to(1200), 1);
    }
}
