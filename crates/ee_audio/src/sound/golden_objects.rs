//! The Sound Engine objects' golden (`golden_objects.txt`): what the unmodified C++ units did, printed by the
//! driver `tests/sound/se_golden.cpp` (random sequences of the public calls of SESoundManager, its nodes, SESample,
//! SEMixer, SEConductor and SEScore over fakes at the engine's seams). Here the same lines run over the Rust objects:
//! this module defines those seams as safe fakes, executes each line's call the way the C++ forwarders make it,
//! and rebuilds the line.
//!
//! `EE_SOUND_OBJECTS_GOLDEN=<file> cargo test -p ee_audio --lib golden_objects -- --nocapture` replays a long run.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;

use crate::dmusic::loader::Resolve;
use crate::mixer::mixer::SourceFn;
use crate::sound::conductorobj::*;
use crate::sound::managerobj::*;
use crate::sound::mixerobj::*;
use crate::sound::objects::*;

// ---- the fakes' state (the driver's globals)
#[derive(Default)]
struct World {
    line: String,
    next_ts: i32,
    wait_script: Vec<i32>,
    last_thread: Option<Arc<dyn Fn() + Send + Sync + 'static>>,
    precision: u32,
    sections: Vec<Option<Section>>,
    events: Vec<Option<Event>>,
    threads: Vec<Option<Thread>>,
    specs: Vec<Option<Vec<u8>>>,
    loaders: Vec<Option<Loader>>,
    segments: Vec<Option<Segment>>,
    perfs: Vec<Option<i32>>,
    // the plug-in
    samples: BTreeMap<usize, i32>,
    next_sample: i32,
    channels: u32,
    max_channels: u32,
    busy: Vec<i32>,
    fail_next: i32,
    play_time: i32,
    volume: f32,
    output_rate: u32,
    music_source: Option<(SourceFn, usize)>,
    module_valid: [bool; 4],
    module_index: i32,
    module_count: i32,
    module_next: u32,
    load_fail: bool,
    // dmusic
    next_dm: i32,
    fail_loader: bool,
    fail_performance: bool,
    fail_play: bool,
    // the paths
    path_refs: [u32; 2],
    finds: i32,
}

thread_local! {
    static W: RefCell<World> = RefCell::new(World { max_channels: 32, volume: 1.0, path_refs: [1, 1], busy: vec![0; 64], ..Default::default() });
}

fn w<R>(f: impl FnOnce(&mut World) -> R) -> R {
    W.with(|w| f(&mut w.borrow_mut()))
}

fn alloc<T>(tbl: &mut Vec<Option<T>>, val: T) -> usize {
    if let Some(i) = tbl.iter().position(Option::is_none) {
        tbl[i] = Some(val);
        i + 1
    } else {
        tbl.push(Some(val));
        tbl.len()
    }
}

fn t(s: String) {
    w(|w| {
        w.line.push(' ');
        w.line.push_str(&s);
    })
}

fn bits(f: f32) -> String {
    format!("{:08x}", f.to_bits())
}

// ---- the Thread System
struct Section {
    id: i32,
    depth: i32,
}
struct Event {
    id: i32,
}
struct Thread {
    id: i32,
}

fn next_ts() -> i32 {
    w(|w| {
        w.next_ts += 1;
        w.next_ts
    })
}

/// Re-exported fakes for `sound::sys` under `cfg(test)`.
pub(crate) mod fakes {
    pub(crate) use super::{
        dm_loader_add_resolver, dm_loader_create, dm_loader_get_segment, dm_loader_release, dm_performance_create,
        dm_performance_play_segment, dm_performance_play_transition, dm_performance_release, dm_performance_render_pcm,
        dm_performance_set_groove_level, dm_performance_set_reverb, dm_performance_set_volume, dm_performance_stop,
        dm_segment_get_repeats, dm_segment_release, dm_segment_set_repeats, ee_soundcpp_file_delete,
        ee_soundcpp_find_file, ee_soundcpp_fp_check, ee_soundcpp_fp_precision53, ee_soundcpp_path_dereference,
        ee_soundcpp_path_reference, ee_soundcpp_verify, ee_ts_event_clear, ee_ts_event_free, ee_ts_event_new,
        ee_ts_event_set, ee_ts_event_wait, ee_ts_event_wait_any, ee_ts_section_enter, ee_ts_section_free,
        ee_ts_section_leave, ee_ts_section_new, ee_ts_thread_free, ee_ts_thread_set_name, ee_ts_thread_spawn,
        ee_util_register_shutdown, first_module, general_midi_set, load_spim, module_is_valid, module_unload,
        next_module, read_plat_file, PlatGetLastError, PlatSleep,
    };
}

/// ee_util's shutdown list: `ee_sound_initialize` is not part of the golden.
pub(crate) fn ee_util_register_shutdown(_function: fn(bool)) -> i32 {
    0
}
pub(crate) fn ee_ts_section_new() -> usize {
    let id = next_ts();
    t(format!("cs+{id}"));
    w(|w| alloc(&mut w.sections, Section { id, depth: 0 }))
}
pub(crate) fn ee_ts_section_free(s: usize) {
    if s == 0 {
        return;
    }
    if let Some(sec) = w(|w| w.sections.get_mut(s - 1).and_then(Option::take)) {
        t(format!("cs-{}/{}", sec.id, sec.depth));
    }
}
pub(crate) fn ee_ts_section_enter(s: usize) {
    let id = w(|w| {
        let sec = w.sections[s - 1].as_mut().unwrap();
        sec.depth += 1;
        sec.id
    });
    t(format!("E{id}"));
}
pub(crate) fn ee_ts_section_leave(s: usize) {
    let id = w(|w| {
        let sec = w.sections[s - 1].as_mut().unwrap();
        sec.depth -= 1;
        sec.id
    });
    t(format!("L{id}"));
}
pub(crate) fn ee_ts_event_new(out: &mut usize, manual: bool) -> i32 {
    let id = next_ts();
    t(format!("ev+{id}{}", if manual { "m" } else { "" }));
    *out = w(|w| alloc(&mut w.events, Event { id }));
    0
}
pub(crate) fn ee_ts_event_free(e: usize) {
    if e == 0 {
        return;
    }
    if let Some(ev) = w(|w| w.events.get_mut(e - 1).and_then(Option::take)) {
        t(format!("ev-{}", ev.id));
    }
}
pub(crate) fn ee_ts_event_set(e: usize) -> i32 {
    let id = w(|w| w.events[e - 1].as_ref().unwrap().id);
    t(format!("set{id}"));
    0
}
pub(crate) fn ee_ts_event_clear(e: usize) -> i32 {
    let id = w(|w| w.events[e - 1].as_ref().unwrap().id);
    t(format!("clr{id}"));
    0
}
pub(crate) fn ee_ts_event_wait(e: usize, timeout: u32) -> i32 {
    let id = w(|w| w.events[e - 1].as_ref().unwrap().id);
    t(format!("wait{id}/{timeout}"));
    0
}
pub(crate) fn ee_ts_event_wait_any(events: &[usize], timeout: u32) -> i32 {
    let count = events.len();
    let (r, id) = w(|w| {
        let r = if w.wait_script.is_empty() { 0 } else { w.wait_script.remove(0) };
        let id = w.events[events[0] - 1].as_ref().unwrap().id;
        (r, id)
    });
    t(format!("any{id}/{count}/{timeout}>{r}"));
    r
}
pub(crate) fn ee_ts_thread_spawn(
    out: &mut usize,
    f: Box<dyn Fn() + Send + 'static>,
    stack: u32,
    suspended: bool,
) -> i32 {
    let id = next_ts();
    t(format!("th+{id}/{stack}/{}", suspended as i32));
    let f = std::sync::Mutex::new(f);
    w(|w| w.last_thread = Some(Arc::new(move || (f.lock().unwrap_or_else(|e| e.into_inner()))())));
    *out = w(|w| alloc(&mut w.threads, Thread { id }));
    0
}
pub(crate) fn ee_ts_thread_free(th: usize) -> i32 {
    if th == 0 {
        return 0;
    }
    if let Some(th) = w(|w| w.threads.get_mut(th - 1).and_then(Option::take)) {
        t(format!("th-{}", th.id));
    }
    0
}
pub(crate) fn ee_ts_thread_set_name(th: usize, name: &str) {
    let id = w(|w| w.threads[th - 1].as_ref().unwrap().id);
    t(format!("name{id}={name}"));
}

// ---- the platform, the engine's leaves
#[allow(non_snake_case)]
pub(crate) fn PlatSleep(ms: u32) {
    t(format!("sleep{ms}"));
}
#[allow(non_snake_case)]
pub(crate) fn PlatGetLastError() -> u32 {
    0
}
pub(crate) fn read_plat_file(path: &[u8]) -> Option<Vec<u8>> {
    let s = std::str::from_utf8(path.strip_suffix(b"\0").unwrap_or(path)).ok()?;
    #[cfg(not(windows))]
    let s = s.replace('\\', "/");
    let data = std::fs::read(s).ok()?;
    (!data.is_empty()).then_some(data)
}
pub(crate) fn ee_soundcpp_verify(_expression: &str, line: u32) {
    t(format!("VERIFY {line}"));
}
pub(crate) fn ee_soundcpp_fp_precision53() {
    t("fpp=10000".into());
    w(|w| w.precision = 0x10000);
}
pub(crate) fn ee_soundcpp_fp_check() {
    if w(|w| w.precision) != 0x10000 {
        ee_soundcpp_fp_precision53();
    }
}
/// A path is `W.path_refs[i]`'s index + 1.
pub(crate) fn ee_soundcpp_path_reference(path: usize) {
    w(|w| w.path_refs[path - 1] += 1);
}
pub(crate) fn ee_soundcpp_path_dereference(path: usize) {
    let zero = w(|w| {
        w.path_refs[path - 1] -= 1;
        w.path_refs[path - 1] == 0
    });
    if zero {
        t("path-deleted".into());
    }
}
pub(crate) fn ee_soundcpp_find_file(_path: usize, name: &str) -> usize {
    let name = name.as_bytes().to_vec();
    t(format!("find:{}", String::from_utf8_lossy(&name)));
    w(|w| w.finds += 1);
    if name.first() == Some(&b'm') {
        return 0;
    }
    w(|w| alloc(&mut w.specs, name))
}
pub(crate) fn ee_soundcpp_file_delete(f: usize) {
    if f != 0 {
        w(|w| {
            if let Some(slot) = w.specs.get_mut(f - 1) {
                *slot = None;
            }
        });
    }
}
fn is_valid() -> bool {
    t("isvalid".into());
    w(|w| w.module_valid[w.module_index as usize])
}
pub(crate) fn module_is_valid(_module: usize) -> bool {
    is_valid()
}
pub(crate) fn module_unload(_module: usize) {
    t("unload".into());
}
fn get_module(start: &mut EeSoundMixerStart, first: bool) -> i32 {
    let (next, count) = w(|w| {
        if first {
            w.module_next = 0;
        }
        (w.module_next, w.module_count)
    });
    t(format!("module{next}/{count}"));
    if next as i32 >= count {
        return 3;
    }
    w(|w| {
        w.module_index = w.module_next as i32;
        w.module_next += 1;
    });
    start.module = 1;
    0
}
pub(crate) fn first_module(start: &mut EeSoundMixerStart) -> i32 {
    get_module(start, true)
}
pub(crate) fn next_module(start: &mut EeSoundMixerStart) -> i32 {
    get_module(start, false)
}

// ---- the mixer plug-in
fn label(s: usize) -> i32 {
    w(|w| w.samples.get(&s).copied().unwrap_or(-1))
}
fn fail() -> i32 {
    w(|w| std::mem::take(&mut w.fail_next))
}
fn new_label(s: usize) -> i32 {
    w(|w| {
        w.next_sample += 1;
        w.samples.insert(s, w.next_sample);
        w.next_sample
    })
}
fn activate_mixer() -> i32 {
    t("activate".into());
    fail()
}
fn deactivate_mixer() -> i32 {
    t("deactivate".into());
    fail()
}
fn create_channels(count: u32, _out: usize) -> i32 {
    t(format!("create{count}"));
    w(|w| w.channels = count);
    0
}
fn destroy_channels() -> i32 {
    t("destroy".into());
    w(|w| w.channels = 0);
    0
}
fn delete_wave_data(s: usize) {
    t(format!("delwave:S{}", label(s)));
    w(|w| w.samples.remove(&s));
}
fn duplicate_sample(s: usize, out: &mut usize) -> i32 {
    let copy = ee_sound_sample_duplicate(s);
    ee_sound_sample_set_data(copy, ee_sound_sample_data(s));
    let from = label(s);
    let n = new_label(copy);
    t(format!("dup:S{from}>S{n}"));
    *out = copy;
    0
}
fn get_channel_count() -> u32 {
    t("chcount".into());
    w(|w| w.channels)
}
fn get_cpu_usage() -> f32 {
    t("cpu".into());
    0.25
}
fn get_direct_sound_interface() -> usize {
    t("ds".into());
    0
}
fn get_highest_timer_delay() -> u32 {
    t("delay".into());
    7
}
fn get_maximum_channel_count() -> u32 {
    t("maxch".into());
    w(|w| w.max_channels)
}
fn get_sample_playback_time(s: usize, total: &mut i32, remaining: &mut i32) -> i32 {
    let l = label(s);
    let p = w(|w| w.play_time);
    *total = 1000 + l * 10 + p;
    *remaining = l * 7 + p;
    t(format!("ptime:S{l}"));
    0
}
fn get_sample_offset(s: usize) -> u32 {
    t(format!("offset:S{}", label(s)));
    3
}
fn get_volume() -> f32 {
    t("getvol".into());
    w(|w| w.volume)
}
fn initialize_mixer(window: usize) {
    t(format!("init{}", (window != 0) as i32));
}
fn is_channel_busy_playing(channel: u32) -> i32 {
    t(format!("busy{channel}"));
    if channel < 64 {
        w(|w| w.busy[channel as usize])
    } else {
        0
    }
}
fn load_wave_data(spec: usize, s: usize) -> i32 {
    let name = w(|w| w.specs[spec - 1].as_ref().unwrap().clone());
    let n = new_label(s);
    t(format!("loadwave:{}>S{n}", String::from_utf8_lossy(&name)));
    if w(|w| w.load_fail) && name[0] == b'b' {
        return 9;
    }
    let len = name.len() as u32;
    ee_sound_sample_set_filename(s, &name);
    ee_sound_sample_set_data(s, (0x1000 + n) as usize);
    ee_sound_sample_set_length_in_bytes(s, len * 1000);
    ee_sound_sample_set_bits(s, 8);
    ee_sound_sample_set_length_in_samples(s, len * 500 + if name[1] == b'2' { 0 } else { 17 });
    ee_sound_sample_set_rate(s, if name[1] == b'3' { 0 } else { 22050 + len });
    0
}
fn mix_ahead() -> i32 {
    t("mixahead".into());
    4
}
fn play_channel(channel: u32) -> i32 {
    t(format!("playch{channel}"));
    fail()
}
fn process_message(message: u32, _p1: usize, _p2: usize) -> bool {
    t(format!("msg{message}"));
    true
}
fn set_channel_sample(channel: u32, s: usize) -> i32 {
    t(format!("setch{channel}:S{}", label(s)));
    let r = fail();
    if r == 0 {
        ee_sound_sample_set_mixer_channel(s, channel);
    }
    r
}
fn set_latency(ms: u32) -> i32 {
    t(format!("latency{ms}"));
    0
}
fn set_sample_looping(s: usize, looping: bool) {
    t(format!("loop:S{}={}", label(s), looping as i32));
    ee_sound_sample_set_the_is_looping(s, looping);
}
fn set_sample_offset(s: usize, offset: u32) -> i32 {
    t(format!("setoff:S{}={offset}", label(s)));
    0
}
fn set_sample_pan(s: usize, v: f32) -> i32 {
    t(format!("pan:S{}={}", label(s), bits(v)));
    let r = fail();
    ee_sound_sample_set_the_pan(s, v);
    r
}
fn set_sample_pitch(s: usize, v: f32) -> i32 {
    t(format!("pitch:S{}={}", label(s), bits(v)));
    let r = fail();
    ee_sound_sample_set_the_pitch(s, v);
    r
}
fn set_sample_volume(s: usize, v: f32) -> i32 {
    t(format!("vol:S{}={}", label(s), bits(v)));
    let r = fail();
    ee_sound_sample_set_the_volume(s, v);
    r
}
fn set_volume(v: f32) -> i32 {
    t(format!("mastervol={}", bits(v)));
    w(|w| w.volume = v);
    0
}
fn stop_all_channels() -> i32 {
    t("stopall".into());
    0
}
fn stop_channel(channel: u32) -> i32 {
    t(format!("stopch{channel}"));
    0
}
fn get_output_rate() -> u32 {
    t("rate".into());
    w(|w| w.output_rate)
}
fn set_music_source(source: EeSoundSource, context: usize) {
    t(format!("musicsrc{}", source.is_some() as i32));
    w(|w| w.music_source = source.map(|f| (f, context)));
}

pub(crate) fn load_spim(_module: usize) -> EeSoundSpim {
    EeSoundSpim {
        activate_mixer: Some(activate_mixer),
        create_channels: Some(create_channels),
        deactivate_mixer: Some(deactivate_mixer),
        delete_wave_data: Some(delete_wave_data),
        destroy_channels: Some(destroy_channels),
        duplicate_sample: Some(duplicate_sample),
        get_channel_count: Some(get_channel_count),
        get_cpu_usage: Some(get_cpu_usage),
        get_direct_sound_interface: Some(get_direct_sound_interface),
        get_highest_timer_delay: Some(get_highest_timer_delay),
        get_maximum_channel_count: Some(get_maximum_channel_count),
        get_sample_playback_time: Some(get_sample_playback_time),
        get_sample_offset: Some(get_sample_offset),
        get_volume: Some(get_volume),
        initialize_mixer: Some(initialize_mixer),
        is_channel_busy_playing: Some(is_channel_busy_playing),
        load_wave_data: Some(load_wave_data),
        play_channel: Some(play_channel),
        process_message: Some(process_message),
        set_channel_sample: Some(set_channel_sample),
        mix_ahead: Some(mix_ahead),
        set_latency: Some(set_latency),
        set_sample_offset: Some(set_sample_offset),
        set_sample_looping: Some(set_sample_looping),
        set_sample_pan: Some(set_sample_pan),
        set_sample_pitch: Some(set_sample_pitch),
        set_sample_volume: Some(set_sample_volume),
        set_volume: Some(set_volume),
        stop_all_channels: Some(stop_all_channels),
        stop_channel: Some(stop_channel),
        get_output_rate: Some(get_output_rate),
        set_music_source: Some(set_music_source),
    }
}

// ---- dmusic
struct Loader {
    id: i32,
    resolve: Option<Resolve>,
}
struct Segment {
    id: i32,
    repeats: u32,
}
fn next_dm() -> i32 {
    w(|w| {
        w.next_dm += 1;
        w.next_dm
    })
}
fn mark(fail: bool) -> &'static str {
    if fail {
        "!"
    } else {
        ""
    }
}
pub(crate) fn dm_loader_create(out: &mut usize, options: i32) -> i32 {
    let f = w(|w| w.fail_loader);
    t(format!("dmloader{options}{}", mark(f)));
    if f {
        return 1;
    }
    let id = next_dm();
    *out = w(|w| alloc(&mut w.loaders, Loader { id, resolve: None }));
    0
}
pub(crate) fn dm_loader_release(l: usize) {
    let id = if l == 0 { 0 } else { w(|w| w.loaders[l - 1].take().unwrap().id) };
    t(format!("dmloader-{id}"));
}
pub(crate) fn dm_loader_add_resolver(l: usize, resolve: Resolve) -> i32 {
    t("resolver".into());
    w(|w| w.loaders[l - 1].as_mut().unwrap().resolve = Some(resolve));
    0
}
pub(crate) fn dm_loader_get_segment(l: usize, name: &str, out: &mut usize) -> i32 {
    let mut resolve = w(|w| w.loaders[l - 1].as_mut().unwrap().resolve.take().unwrap());
    let data = resolve(name);
    w(|w| w.loaders[l - 1].as_mut().unwrap().resolve = Some(resolve));
    let len = data.as_ref().map_or(99, |d| d.len());
    let mut text = data.as_ref().map_or_else(|| b"-".to_vec(), |d| d.clone());
    for b in &mut text {
        if *b == b' ' || *b == b'\r' || *b == b'\n' {
            *b = b'_';
        }
    }
    t(format!("getseg:{name}={len}:{}", String::from_utf8_lossy(&text)));
    if data.is_none() || text.first() == Some(&b'F') {
        return 2;
    }
    let id = next_dm();
    *out = w(|w| alloc(&mut w.segments, Segment { id, repeats: 0 }));
    0
}
pub(crate) fn dm_segment_release(s: usize) {
    let id = w(|w| w.segments[s - 1].take().unwrap().id);
    t(format!("seg-{id}"));
}
pub(crate) fn dm_segment_get_repeats(s: usize) -> u32 {
    let (id, rep) = w(|w| {
        let seg = w.segments[s - 1].as_ref().unwrap();
        (seg.id, seg.repeats)
    });
    t(format!("getrep{id}"));
    rep
}
pub(crate) fn dm_segment_set_repeats(s: usize, r: u32) {
    let id = w(|w| {
        let seg = w.segments[s - 1].as_mut().unwrap();
        seg.repeats = r;
        seg.id
    });
    t(format!("setrep{id}={r}"));
}
pub(crate) fn dm_performance_create(out: &mut usize, rate: u32) -> i32 {
    let f = w(|w| w.fail_performance);
    t(format!("dmperf{rate}{}", mark(f)));
    if f {
        return 1;
    }
    let id = next_dm();
    *out = w(|w| alloc(&mut w.perfs, id));
    0
}
pub(crate) fn dm_performance_release(p: usize) {
    let id = if p == 0 { 0 } else { w(|w| w.perfs[p - 1].take().unwrap()) };
    t(format!("dmperf-{id}"));
}
fn seg_id(s: usize) -> i32 {
    if s == 0 {
        0
    } else {
        w(|w| w.segments[s - 1].as_ref().unwrap().id)
    }
}
pub(crate) fn dm_performance_play_segment(_p: usize, s: usize, timing: i32) -> i32 {
    let f = w(|w| w.fail_play);
    t(format!("playseg{}/{timing}{}", seg_id(s), mark(f)));
    if f {
        3
    } else {
        0
    }
}
pub(crate) fn dm_performance_play_transition(_p: usize, s: usize, e: i32, timing: i32) -> i32 {
    let f = w(|w| w.fail_play);
    t(format!("trans{}/{e}/{timing}{}", seg_id(s), mark(f)));
    if f {
        3
    } else {
        0
    }
}
pub(crate) fn dm_performance_set_volume(_p: usize, v: f32) {
    t(format!("dmvol={}", bits(v)));
}
pub(crate) fn dm_performance_set_groove_level(_p: usize, level: u8) {
    t(format!("groove={level}"));
}
pub(crate) fn dm_performance_stop(_p: usize, lookahead_ms: u32) {
    t(format!("dmstop{lookahead_ms}"));
}
pub(crate) fn dm_performance_set_reverb(_p: usize, enabled: bool, gain: f32, mix: f32, time: f32, hf: f32) {
    t(format!("reverb{}/{}/{}/{}/{}", enabled as i32, bits(gain), bits(mix), bits(time), bits(hf)));
}
/// The built-in general MIDI set (SEGeneralMIDI.c): four bytes here.
pub(crate) fn general_midi_set() -> &'static [u8] {
    b"RIFF"
}
pub(crate) fn dm_performance_render_pcm(_p: usize, buffer: &mut [f32], options: i32) -> i32 {
    t(format!("render{}/{options}", buffer.len()));
    buffer.fill(0.5);
    0
}

// ---- the replay
struct Replay {
    music: String,
    manager: usize,
    nodes: [usize; 8],
    seed: u64,
}

fn mixer_at(i: i32) -> usize {
    if i < 0 {
        return 0;
    }
    let mut m = 0usize;
    ee_sound_mixer_get(i as u32, &mut m);
    m
}

fn h(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}

/// The number after `key` in the expected line (a value the driver drew and printed only in a fake call).
fn drawn(expected: &str, key: &str) -> u32 {
    let i = expected.find(key).unwrap_or_else(|| panic!("{key} not in {expected}")) + key.len();
    expected[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
}

fn dump_samples() {
    let mut order: Vec<(i32, usize)> = w(|w| w.samples.iter().map(|(&p, &l)| (l, p)).collect());
    order.sort();
    for (l, s) in order {
        let raw = ee_sound_sample_filename(s);
        let file = std::str::from_utf8(raw.strip_suffix(b"\0").unwrap_or(&raw)).unwrap();
        t(format!(
            "S{l}[{},{:x},{},{},{},{},{},{},{},{},{}]",
            if file.is_empty() { "-" } else { file },
            ee_sound_sample_data(s),
            bits(ee_sound_sample_volume(s)),
            bits(ee_sound_sample_pan(s)),
            bits(ee_sound_sample_pitch(s)),
            ee_sound_sample_mixer_channel(s) as i32,
            ee_sound_sample_length_in_bytes(s),
            ee_sound_sample_length_in_samples(s),
            ee_sound_sample_bits(s),
            ee_sound_sample_rate(s),
            ee_sound_sample_is_looping(s) as i32
        ));
    }
}

fn path(k: i32) -> usize {
    if k == 2 {
        0
    } else {
        k as usize + 1
    }
}

fn b(v: bool) -> i32 {
    v as i32
}

impl Replay {
    fn set_node(&mut self, k: usize, n: usize) {
        if self.nodes[k] != 0 {
            ee_sound_node_dereference(self.nodes[k]);
        }
        self.nodes[k] = n;
    }

    /// Runs one line's call (its head is `head`) and returns the result text; `expected` is the driver's line.
    fn run(&mut self, head: &str, expected: &str) -> String {
        let a: Vec<&str> = head.split(' ').collect();
        let i = |k: usize| -> i64 { a[k].parse().unwrap() };
        let u = |k: usize| -> u32 { a[k].parse::<i64>().unwrap() as u32 };
        let m = self.manager;
        // conductor ops: "m<idx> c..."
        if a[0].starts_with('m') && a[0][1..].parse::<i32>().is_ok() && a.len() > 1 && a[1].starts_with('c') {
            let c = ee_sound_mixer_conductor(mixer_at(a[0][1..].parse().unwrap()));
            let a = &a[1..];
            let i = |k: usize| -> i64 { a[k].parse().unwrap() };
            return self.conductor(c, a, i, expected);
        }
        match a[0] {
            "seq" => unreachable!(),
            "init" => {
                w(|w| {
                    w.channels = a[1].parse().unwrap();
                    w.module_count = a[2].parse().unwrap();
                    for (k, ch) in a[3].bytes().enumerate() {
                        w.module_valid[k] = ch == b'1';
                    }
                });
                let seed = self.seed;
                if seed.is_multiple_of(5) {
                    t("shutdown-registered".into());
                }
                let mut start = EeSoundMixerStart {
                    directory: 0,
                    window: if seed.is_multiple_of(5) || seed % 2 == 1 { 8 } else { 0 },
                    module: 0,
                };
                let r = ee_sound_mixers_initialize(&mut start);
                format!("{r} {}", ee_sound_mixer_count())
            }
            "use0" => format!("{}", ee_sound_mixer_use(mixer_at(0))),
            "cfolder0" => {
                format!(
                    "{}",
                    ee_sound_conductor_set_music_folder(ee_sound_mixer_conductor(mixer_at(0)), self.music.as_bytes())
                )
            }
            "use" => {
                let mx = mixer_at(i(1) as i32);
                let r = ee_sound_mixer_use(mx);
                format!("{r} {} {}", b(ee_sound_mixer_active() == mx), b(ee_sound_mixer_active() != 0))
            }
            "getmixer" => {
                let mut out = usize::MAX;
                let r = ee_sound_mixer_get(u(1), &mut out);
                let v = if out == usize::MAX { 2 } else { b(out != 0) };
                format!("{r} {v} {}", ee_sound_mixer_count())
            }
            "mixer" => {
                let mx = mixer_at(i(1) as i32);
                let cpu = ee_sound_mixer_cpu_usage(mx);
                let ds = ee_sound_mixer_direct_sound(mx);
                t("getname".into());
                let v = is_valid();
                let p = ee_sound_mixer_process_message(mx, 5, 0, 0);
                let rate = ee_sound_mixer_output_rate(mx);
                format!("{} {} FakeMixer {} {} {rate}", bits(cpu), b(ds != 0), b(v), b(p))
            }
            "newmgr" => {
                let mx = ee_sound_mixer_active();
                self.manager = ee_sound_manager_new(path(i(3) as i32), mx, u(1), u(2));
                let (p1, p0) = w(|w| (w.path_refs[1], w.path_refs[0]));
                let av = ee_sound_manager_available_channels(self.manager);
                format!("{av} {p0} {p1}")
            }
            "delmgr" => {
                ee_sound_manager_free(m);
                self.manager = 0;
                "-".into()
            }
            "pool" => "-".into(),
            "nodes" => {
                for k in 0..8 {
                    self.set_node(k, 0);
                }
                "-".into()
            }
            "shutdown" => {
                ee_sound_mixers_delete_all();
                format!("{} {}", ee_sound_mixer_count(), b(ee_sound_mixer_active() != 0))
            }
            "cleanup" => {
                ee_sound_pool_cleanup();
                ee_sound_pool_cleanup();
                "-".into()
            }
            "samples" => {
                dump_samples();
                format!("{}", w(|w| w.samples.len()))
            }
            "load" => format!("{}", ee_sound_manager_load(m, a[1].as_bytes(), u(2), u(3)) as i32),
            "play" => format!("{}", ee_sound_manager_play(m, u(1), h(a[2]), h(a[3]), h(a[4]), a[5] == "1") as i32),
            "playn" => {
                let k = i(1) as usize;
                let n = ee_sound_manager_play_node(m, u(2), h(a[3]), 0.0, 1.0, a[4] == "1");
                if n != 0 {
                    self.set_node(k, n);
                    ee_sound_manager_node_instance_id(m, n);
                }
                let id = if n == 0 { -9 } else { ee_sound_manager_node_instance_id(m, n) as i32 };
                format!("{} {id}", b(n != 0))
            }
            "deref" => {
                self.set_node(i(1) as usize, 0);
                "-".into()
            }
            "refcopy" => {
                let (k, j) = (i(1) as usize, i(2) as usize);
                if self.nodes[k] != 0 && k != j {
                    ee_sound_node_reference(self.nodes[k]);
                    let n = self.nodes[k];
                    self.set_node(j, n);
                }
                "-".into()
            }
            "getref" => {
                let n = ee_sound_manager_get_and_reference(m, u(1));
                if n != 0 {
                    self.set_node(i(2) as usize, n);
                }
                format!("{}", b(n != 0))
            }
            "stop" => format!("{}", ee_sound_manager_stop(m, u(1), a[2] == "1")),
            "stopn" => format!("{}", ee_sound_manager_stop_node(m, self.nodes[i(1) as usize], a[2] == "1")),
            "get" => {
                let id = u(1);
                let left = ee_sound_manager_time_left(m, id);
                let rate = ee_sound_manager_sample_rate(m, id);
                let sid = ee_sound_manager_sample_id(m, id);
                let vol = ee_sound_manager_volume(m, id);
                let pitch = ee_sound_manager_pitch(m, id);
                let pan = ee_sound_manager_pan(m, id);
                let playing = ee_sound_manager_is_playing(m, id);
                let looping = ee_sound_manager_is_looping(m, id);
                format!(
                    "{} {} {} {} {} {} {rate} {left}",
                    b(looping),
                    b(playing),
                    bits(pan),
                    bits(pitch),
                    bits(vol),
                    sid as i32
                )
            }
            "getn" => {
                let n = self.nodes[i(1) as usize];
                let sid = ee_sound_manager_node_sample_id(m, n);
                let pitch = ee_sound_manager_node_pitch(m, n);
                let pan = ee_sound_manager_node_pan(m, n);
                let playing = ee_sound_manager_node_is_playing(m, n);
                let looping = ee_sound_manager_node_is_looping(m, n);
                let id = ee_sound_manager_node_instance_id(m, n);
                format!("{} {} {} {} {} {}", id as i32, b(looping), b(playing), bits(pan), bits(pitch), sid as i32)
            }
            "total" => format!("{}", ee_sound_manager_total_play_time(m, u(1))),
            op if op.starts_with("setn") => {
                let which: u32 = op[4..].parse().unwrap();
                let n = self.nodes[i(1) as usize];
                let r = if which == 3 {
                    ee_sound_manager_node_set_parameters(m, n, h(a[2]), h(a[3]), h(a[4]))
                } else {
                    ee_sound_manager_node_set(m, n, [0, 1, 2][which as usize], h(a[2]))
                };
                format!("{r}")
            }
            op if op.starts_with("set") && op.len() == 4 => {
                let id = u(1);
                let v = h(a[2]);
                let r = match &op[3..] {
                    "0" => ee_sound_manager_set_volume(m, id, v),
                    "1" => ee_sound_manager_set_pan(m, id, v),
                    "2" => ee_sound_manager_set_pitch(m, id, v),
                    _ => ee_sound_manager_set_parameters(m, id, v, h(a[3]), h(a[4])),
                };
                format!("{r}")
            }
            "oneshot" => format!("{}", ee_sound_manager_register_one_shot(m, u(1), u(2))),
            "stopos" => format!("{}", ee_sound_manager_stop_all_one_shots(m)),
            "unload" => format!("{}", ee_sound_manager_unload(m, u(1))),
            "maxch" => {
                let av = ee_sound_manager_available_channels(m);
                let r = ee_sound_manager_set_max_channels(m, u(1));
                format!("{r} {av}")
            }
            "pct" => format!("{}", ee_sound_manager_set_category_percentage(m, u(1), h(a[2]))),
            "prio" => format!("{}", ee_sound_manager_set_category_priority(m, u(1), u(2))),
            "setpath" => {
                let k = i(1) as i32;
                ee_sound_manager_set_path(m, path(k));
                let same = ee_sound_manager_path(m) == path(k);
                let (p0, p1) = w(|w| (w.path_refs[0], w.path_refs[1]));
                format!("{p0} {p1} {}", b(same))
            }
            "master" => {
                let r = ee_sound_manager_set_master_volume(m, h(a[1]));
                format!("{r} {}", bits(ee_sound_manager_master_volume(m)))
            }
            "misc" => {
                let lock = ee_sound_manager_lock(m) != 0;
                let av = ee_sound_manager_available_channels(m);
                let delay = ee_sound_manager_mixer_value(m, 0);
                let max = ee_sound_manager_mixer_value(m, 1);
                let ahead = ee_sound_manager_mix_ahead(m);
                let r = ee_sound_manager_set_latency(m, drawn(expected, " latency"));
                format!("{r} {ahead} {max} {delay} {av} {}", b(lock))
            }
            "rate" => format!("{}", ee_sound_manager_sample_rate(m, u(1))),
            "scav" => {
                ee_sound_manager_set_muted(m, a[1] == "1");
                let script: Vec<i32> = a[2]
                    .bytes()
                    .map(|c| match c {
                        b'0' => 0,
                        b't' => -1,
                        _ => -2,
                    })
                    .collect();
                w(|w| w.wait_script = script);
                let f = w(|w| w.last_thread.clone().unwrap());
                f();
                format!("0 {}", b(ee_sound_manager_muted(m)))
            }
            "busy" => {
                w(|w| {
                    for (k, ch) in a[1].bytes().enumerate() {
                        w.busy[k] = (ch - b'0') as i32;
                    }
                });
                "-".into()
            }
            "ptime" => {
                w(|w| w.play_time = i(1) as i32);
                "-".into()
            }
            "failnext" => {
                w(|w| w.fail_next = i(1) as i32);
                "-".into()
            }
            "dump" => {
                dump_samples();
                let av = ee_sound_manager_available_channels(m);
                format!("{av} {}", w(|w| w.finds))
            }
            "loadfail" => {
                w(|w| w.load_fail = a[1] == "1");
                "-".into()
            }
            "vol" => bits(ee_sound_manager_volume(m, u(1))),
            "idn" => {
                let n = self.nodes[i(1) as usize];
                let sid = ee_sound_manager_node_sample_id(m, n);
                let id = ee_sound_manager_node_instance_id(m, n);
                format!("{} {}", id as i32, sid as i32)
            }
            "maxmix" => {
                w(|w| w.max_channels = u(1));
                "-".into()
            }
            "left" => format!("{}", ee_sound_manager_time_left(m, u(1))),
            op => panic!("unknown op {op}"),
        }
    }

    fn conductor(&mut self, c: usize, a: &[&str], i: impl Fn(usize) -> i64, expected: &str) -> String {
        match a[0] {
            "cload" => {
                let mut id = -7;
                let r = ee_sound_conductor_load_score(c, a[1].as_bytes(), &mut id);
                format!("{r} {id}")
            }
            "cplay" => format!("{}", ee_sound_conductor_play(c, i(1) as i32)),
            "cqueue" => format!("{}", ee_sound_conductor_queue(c, i(1) as i32)),
            "cstop" => format!("{}", ee_sound_conductor_stop(c)),
            "ctrans" => format!("{}", ee_sound_conductor_transition_to(c, i(1) as i32, i(2) as u32)),
            "cunload" => format!("{}", ee_sound_conductor_unload_score(c, i(1) as i32)),
            "cstate" => format!("{}", ee_sound_conductor_set_state(c, i(1) as u32)),
            "cint" => format!("{}", ee_sound_conductor_set_intensity(c, i(1) as u32, a[2] == "1")),
            "cvol" => format!("{}", ee_sound_conductor_set_volume(c, h(a[1]))),
            "cfolder" => {
                let k = i(1);
                let folder = match k {
                    0 => String::new(),
                    1 => "x\\".into(),
                    _ => self.music.clone(),
                };
                let r = ee_sound_conductor_set_music_folder(c, folder.as_bytes());
                let raw = ee_sound_conductor_music_folder(c);
                let now = std::str::from_utf8(raw.strip_suffix(b"\0").unwrap_or(&raw)).unwrap().to_string();
                let shown = if k == 2 {
                    "@".to_string()
                } else if now.is_empty() {
                    "-".into()
                } else {
                    now
                };
                format!("{r} {shown}")
            }
            "creverb" => {
                let state = ee_sound_conductor_fields(c).reverb_state;
                let r = ee_sound_conductor_set_reverb(c, i(1) as u32);
                format!("{r} {state}")
            }
            "cstyle" => "0".into(),
            "cgroups" => {
                let r = ee_sound_conductor_set_channel_group_count(c, i(1) as u32);
                format!("{r} {}", ee_sound_conductor_fields(c).channel_group_count)
            }
            "cscore" => {
                let s = ee_sound_conductor_score(c, i(1) as i32);
                if s == 0 {
                    return "null".into();
                }
                let id = ee_sound_conductor_score_id(c, s);
                let rep = ee_sound_score_repeat_count(s);
                let n = {
                    let k = expected.find("setrep").unwrap();
                    let e = expected[k..].find('=').unwrap() + k + 1;
                    expected[e..].split(' ').next().unwrap().parse::<u32>().unwrap()
                };
                ee_sound_score_set_repeat_count(s, n);
                let now = ee_sound_score_repeat_count(s);
                let secondary = ee_sound_score_is_secondary(s);
                format!("{id} {} {rep} {now} 0", b(secondary))
            }
            "cscoreid0" => format!("{}", ee_sound_conductor_score_id(c, 0)),
            "cplaying" => format!("{}", ee_sound_conductor_playing(c)),
            "cget" => {
                let f = ee_sound_conductor_fields(c);
                format!("{} {} {} {} {}", f.state, f.intensity, bits(f.volume), f.reverb_state, f.channel_group_count)
            }
            "crender" => match w(|w| w.music_source) {
                Some((f, ctx)) => {
                    let mut frames = [0f32; 8];
                    f(ctx, &mut frames);
                    bits(frames[0])
                }
                None => "none".into(),
            },
            "cfail" => {
                w(|w| {
                    w.fail_play = a[1] == "1";
                    w.fail_performance = a[2] == "1";
                    w.fail_loader = a[3] == "1";
                });
                "-".into()
            }
            "crate" => {
                w(|w| w.output_rate = i(1) as u32);
                "-".into()
            }
            op => panic!("unknown conductor op {op}"),
        }
    }
}

/// Replays the golden text; panics at the first line that differs. Returns the number of lines.
fn replay(text: &str, music: &str) -> usize {
    let mut r = Replay { music: music.to_string(), manager: 0, nodes: [0; 8], seed: 0 };
    let mut n = 0;
    for line in text.lines() {
        n += 1;
        if let Some(seed) = line.strip_prefix("seq ") {
            r.seed = seed.parse().unwrap();
            w(|w| {
                w.fail_play = false;
                w.fail_performance = false;
                w.fail_loader = false;
                w.fail_next = 0;
                w.output_rate = 22050;
                w.load_fail = true;
                w.play_time = 0;
                w.busy = vec![0; 64];
            });
            continue;
        }
        let k = line.find(" :").unwrap_or_else(|| panic!("line {n}: {line}"));
        let head = &line[..k];
        w(|w| w.line = format!("{head} :"));
        let result = r.run(head, line);
        let mut got = w(|w| std::mem::take(&mut w.line));
        let _ = write!(got, " = {result}");
        assert_eq!(got, line, "golden line {n} differs");
    }
    n
}

fn music_folder() -> String {
    let d = std::env::temp_dir().join(format!("ee_sound_objects_music_{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    for (f, c) in [("a.sgt", &b"AAA"[..]), ("b.sgt", b"BB"), ("c.sgt", b"C C\r\n"), ("f.sgt", b"Fail")] {
        std::fs::write(d.join(f), c).unwrap();
    }
    let mut s = d.to_str().unwrap().to_string();
    s.push(if cfg!(windows) { '\\' } else { '/' });
    s
}

#[test]
fn golden_objects_replay() {
    let music = music_folder();
    let n = replay(include_str!("golden_objects.txt"), &music);
    println!("golden_objects: {n} lines replayed");
    if let Ok(file) = std::env::var("EE_SOUND_OBJECTS_GOLDEN") {
        // a long run continues the same process state only if it starts fresh: run it alone
        let text = std::fs::read_to_string(file).unwrap();
        let n = replay(&text[include_str!("golden_objects.txt").len()..], &music);
        println!("golden_objects: {n} more lines replayed");
    }
    // The fake mixer registry is process-wide. Exercise playback after the last
    // trace so these additional loads cannot affect the recorded handle sequence.
    menu_music_playback();
    let _ = std::fs::remove_dir_all(music.trim_end_matches(['\\', '/']));
}

fn menu_music_playback() {
    use crate::sound::menu_music;
    let mut r = Replay { music: String::new(), manager: 0, nodes: [0; 8], seed: 0 };
    w(|w| {
        w.fail_next = 0;
        w.busy.fill(0);
        w.max_channels = 8;
    });
    r.run("init 8 1 1000", "");
    r.run("use0", "");
    r.run("newmgr 2 8 0", "");
    let m = r.manager;
    w(|w| w.line.clear());
    menu_music::select(m, b"Song.wav");
    menu_music::update(m);
    assert!(w(|w| std::mem::take(&mut w.line)).contains("playch"));
    assert_eq!(w(|w| w.samples.len()), 1);
    let finds = w(|w| w.finds);
    menu_music::select(m, b"song.wav");
    menu_music::select(m, b"");
    menu_music::update(m);
    assert_eq!(w(|w| w.finds), finds);
    menu_music::set_volume(m, 0.0);
    menu_music::update(m);
    assert!(w(|w| std::mem::take(&mut w.line)).contains("stopch"));
    assert!(w(|w| w.samples.is_empty()));
    menu_music::set_volume(m, 0.75);
    menu_music::update(m);
    assert!(w(|w| std::mem::take(&mut w.line)).contains("playch"));
    assert_eq!(w(|w| w.samples.len()), 1);
    menu_music::select(m, b"none");
    menu_music::update(m);
    assert!(w(|w| std::mem::take(&mut w.line)).contains("stopch"));
    assert!(w(|w| w.samples.is_empty()));
    menu_music::select(m, b"Outro.wav");
    r.run("delmgr", "");
    r.run("shutdown", "");
    r.run("cleanup", "");
    assert!(w(|w| w.samples.is_empty()));
}
