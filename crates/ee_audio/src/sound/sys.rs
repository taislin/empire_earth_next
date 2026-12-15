//! What the Sound Engine's objects reach outside the crate: the Thread System (`ee_base::ts::safe`), the music engine
//! (`crate::dmusic::seam`), the mixer plug-in (`crate::mixer::ffi`), the platform layer, and `ee_base` fs/error/util.
//! Under `cfg(test)`, the Sound Engine objects' golden replay (`golden_objects.rs`) provides fakes.

/// `DmResult_SUCCESS`, `DmLoader_DOWNLOAD`, `DmTiming_MEASURE`, `DmRender_FLOAT | DmRender_STEREO`.
pub(crate) const DM_SUCCESS: i32 = 0;
pub(crate) const DM_LOADER_DOWNLOAD: i32 = 1;
pub(crate) const DM_TIMING_MEASURE: i32 = 4;
pub(crate) const DM_RENDER_FLOAT_STEREO: i32 = 2 | 4;

/// `kTSWaitInfinite`, `kTSWaitTimeout`, `kTSWaitFailed` (`PLAT_WAIT_*`).
pub(crate) const WAIT_INFINITE: u32 = 0xffff_ffff;
pub(crate) const WAIT_TIMEOUT: i32 = -1;
pub(crate) const WAIT_FAILED: i32 = -2;

#[cfg(not(test))]
pub use ee_base::fs::spec::read_plat_file;

#[cfg(not(test))]
pub use ee_base::plat_core::time::PlatSleep;

#[cfg(not(test))]
#[allow(non_snake_case)]
pub fn PlatGetLastError() -> u32 {
    ee_base::plat_sys::thread::last_error()
}

#[cfg(not(test))]
pub(crate) fn ee_ts_section_new() -> usize {
    ee_base::ts::safe::section_new()
}
#[cfg(not(test))]
pub(crate) fn ee_ts_section_free(section: usize) {
    ee_base::ts::safe::section_free(section);
}
#[cfg(not(test))]
pub(crate) fn ee_ts_section_enter(section: usize) {
    ee_base::ts::safe::section_enter(section);
}
#[cfg(not(test))]
pub(crate) fn ee_ts_section_leave(section: usize) {
    ee_base::ts::safe::section_leave(section);
}
#[cfg(not(test))]
pub(crate) fn ee_ts_event_new(out: &mut usize, manual: bool) -> i32 {
    let h = ee_base::ts::safe::event_new(manual);
    *out = h;
    if h != 0 {
        0
    } else {
        1
    }
}
#[cfg(not(test))]
pub(crate) fn ee_ts_event_free(event: usize) {
    ee_base::ts::safe::event_free(event);
}
#[cfg(not(test))]
pub(crate) fn ee_ts_event_set(event: usize) -> i32 {
    ee_base::ts::safe::event_set(event)
}
#[cfg(not(test))]
pub(crate) fn ee_ts_event_clear(event: usize) -> i32 {
    ee_base::ts::safe::event_clear(event)
}
#[cfg(not(test))]
pub(crate) fn ee_ts_event_wait(event: usize, timeout: u32) -> i32 {
    ee_base::ts::safe::event_wait(event, timeout)
}
#[cfg(not(test))]
pub(crate) fn ee_ts_event_wait_any(events: &[usize], timeout: u32) -> i32 {
    ee_base::ts::safe::event_wait_any(events, timeout)
}
#[cfg(not(test))]
pub(crate) fn ee_ts_thread_spawn(
    out: &mut usize,
    f: Box<dyn Fn() + Send + 'static>,
    stack: u32,
    suspended: bool,
) -> i32 {
    let h = ee_base::ts::safe::thread_spawn(Box::new(f), stack, suspended);
    *out = h;
    if h != 0 {
        0
    } else {
        1
    }
}
#[cfg(not(test))]
pub(crate) fn ee_ts_thread_free(thread: usize) -> i32 {
    ee_base::ts::safe::thread_free(thread)
}
#[cfg(not(test))]
pub(crate) fn ee_ts_thread_set_name(thread: usize, name: &str) {
    ee_base::ts::safe::thread_set_name(thread, name);
}

#[cfg(not(test))]
pub(crate) fn ee_util_register_shutdown(function: fn(bool)) -> i32 {
    ee_base::util::register_shutdown_fn(function)
}

#[cfg(not(test))]
pub use crate::dmusic::seam::{
    dm_loader_add_resolver, dm_loader_create, dm_loader_get_segment, dm_loader_release, dm_performance_create,
    dm_performance_play_segment, dm_performance_play_transition, dm_performance_release, dm_performance_render_pcm,
    dm_performance_set_groove_level, dm_performance_set_reverb, dm_performance_set_volume, dm_performance_stop,
    dm_segment_get_repeats, dm_segment_release, dm_segment_set_repeats, general_midi_set,
};

#[cfg(not(test))]
pub fn load_spim(_module: usize) -> crate::sound::mixerobj::EeSoundSpim {
    crate::mixer::ffi::real_spim()
}

#[cfg(not(test))]
pub fn module_is_valid(_module: usize) -> bool {
    crate::mixer::ffi::plugin_is_valid()
}

#[cfg(not(test))]
pub fn module_unload(_module: usize) {}

#[cfg(not(test))]
pub fn first_module(start: &mut crate::sound::mixerobj::EeSoundMixerStart) -> i32 {
    start.module = crate::mixer::plugin::MODULE;
    0
}

#[cfg(not(test))]
pub fn next_module(start: &mut crate::sound::mixerobj::EeSoundMixerStart) -> i32 {
    start.module = 0;
    crate::mixer::plugin::NO_MORE_FILES
}

/// `ESVerify(__FILE__, line, expression)` (Sound Engine.cpp's file name, as the trampoline reported it).
#[cfg(not(test))]
pub fn ee_soundcpp_verify(expression: &str, line: u32) {
    ee_base::error::verify("C:\\EEX\\Low-Level Engine\\Sound Engine\\Sound Engine.cpp", line, expression);
}

/// `UMSetFloatingPointPrecision(kFPPrecision53)`.
#[cfg(not(test))]
pub fn ee_soundcpp_fp_precision53() {
    ee_base::util::ee_util_fp_set_precision(0x10000);
}

/// The scavenger loop's checks: 53-bit precision and round-to-nearest, set again when they differ.
#[cfg(not(test))]
pub fn ee_soundcpp_fp_check() {
    ee_base::util::ee_util_fp_check();
}

#[cfg(test)]
pub(crate) use crate::sound::golden_objects::fakes::{
    dm_loader_add_resolver, dm_loader_create, dm_loader_get_segment, dm_loader_release, dm_performance_create,
    dm_performance_play_segment, dm_performance_play_transition, dm_performance_release, dm_performance_render_pcm,
    dm_performance_set_groove_level, dm_performance_set_reverb, dm_performance_set_volume, dm_performance_stop,
    dm_segment_get_repeats, dm_segment_release, dm_segment_set_repeats, ee_soundcpp_file_delete, ee_soundcpp_find_file,
    ee_soundcpp_fp_check, ee_soundcpp_fp_precision53, ee_soundcpp_path_dereference, ee_soundcpp_path_reference,
    ee_soundcpp_verify, ee_ts_event_clear, ee_ts_event_free, ee_ts_event_new, ee_ts_event_set, ee_ts_event_wait,
    ee_ts_event_wait_any, ee_ts_section_enter, ee_ts_section_free, ee_ts_section_leave, ee_ts_section_new,
    ee_ts_thread_free, ee_ts_thread_set_name, ee_ts_thread_spawn, ee_util_register_shutdown, first_module,
    general_midi_set, load_spim, module_is_valid, module_unload, next_module, read_plat_file, PlatGetLastError,
    PlatSleep,
};

/// Calls `ee_soundcpp_verify` when `ok` is false (`ESVERIFY_AT(expression, line)`).
pub(crate) fn verify(ok: bool, expression: &'static [u8], line: u32) {
    if !ok {
        let s = std::str::from_utf8(expression.strip_suffix(b"\0").unwrap_or(expression)).unwrap_or("");
        ee_soundcpp_verify(s, line);
    }
}

/// The section's `Enter` ... `Leave` around `f` (a TSCriticalSection held as the C++ held it).
pub(crate) fn locked<R>(section: usize, f: impl FnOnce() -> R) -> R {
    ee_ts_section_enter(section);
    let r = f();
    ee_ts_section_leave(section);
    r
}
