//! The one-statement C++ shims the UI lane's moved host cases call (UI lane round 7: "calling C++ from Rust is
//! fine"). Each shim is an `extern "C"` function of ONE statement in the host's own C++ file (`ee_screenscpp_*`, the
//! lane's files): a call on a C++ object of another lane (a form's backgrounds, a texture, the communications, the
//! campaign managers, the file specs), no logic. The logic that called them is Rust's (`game_calls.rs` and the
//! other `*_calls.rs` modules), generic over [`Cpp`] so that its tests run on [`Fake`], which logs every call.
//!
//! [`shims!`] makes, from one list, the trait, the FFI implementation ([`Ffi`], absent from a test binary) and the
//! fake. A shim's arguments are plain numbers, pointers (`usize`), [`EeScreensShimText`] (bytes handed in) and
//! [`EeScreensShimOut`] (a text the shim appends to with `ee_screens_shim_out`).

use core::ffi::c_void;
use core::fmt;

/// Bytes handed to a shim (valid for the call): `ee/EEScreensShims.h`'s `EeScreensShimText`.
#[derive(Clone, Copy)]
pub struct EeScreensShimText {
    pub ptr: *const u8,
    pub len: usize,
}

impl EeScreensShimText {
    pub fn of(bytes: &[u8]) -> Self {
        EeScreensShimText { ptr: bytes.as_ptr(), len: bytes.len() }
    }
}

impl fmt::Debug for EeScreensShimText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // SAFETY: a text lives for the call it is handed to (`of`'s slice)
        let bytes = if self.len == 0 { &[][..] } else { unsafe { core::slice::from_raw_parts(self.ptr, self.len) } };
        write!(f, "{:?}", String::from_utf8_lossy(bytes))
    }
}

/// A text a shim writes: the `Vec<u8>` the shim's `ee_screens_shim_out` calls append to.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct EeScreensShimOut(pub *mut c_void);

impl EeScreensShimOut {
    pub fn of(out: &mut Vec<u8>) -> Self {
        EeScreensShimOut(out as *mut Vec<u8> as *mut c_void)
    }
}

impl fmt::Debug for EeScreensShimOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("out")
    }
}

/// A number a shim writes (an out argument of the call it makes: `unsigned long&`, `FSFileSpec*&`, `int32_t*`).
macro_rules! out_types {
    ($($(#[$m:meta])* $name:ident: $t:ty),*) => {$(
        $(#[$m])*
        #[repr(transparent)]
        #[derive(Clone, Copy)]
        pub struct $name(pub *mut $t);

        impl $name {
            #[allow(dead_code)]
            pub fn of(out: &mut $t) -> Self {
                $name(out)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("out")
            }
        }

        impl ShimArg for $name {
            #[cfg(test)]
            fn fake(self, name: &'static str, fake: &mut Fake) {
                let v = fake.outs.get_mut(name).and_then(|q| if q.is_empty() { None } else { Some(q.remove(0)) });
                // SAFETY: the out number of the call
                unsafe { *self.0 = v.unwrap_or(0) as $t };
            }
        }
    )*};
}
out_types!(
    /// An `unsigned long&`.
    EeScreensShimULongOut: u32,
    /// A pointer out (`FSFileSpec*&`, as an address).
    EeScreensShimPtrOut: usize,
    /// An `int32_t*`.
    EeScreensShimI32Out: i32,
    /// A `long&`.
    EeScreensShimLongOut: i32,
    /// A `float*` (the C++ writes as many floats as the call says).
    EeScreensShimF32Out: f32
);

/// Appends `length` bytes at `text` to the shim's out text (`EeScreensShimOut`).
///
/// # Safety
/// `out` is an `EeScreensShimOut` of a live `Vec<u8>`; `text` holds `length` bytes (or `length` is 0).
pub unsafe fn ee_screens_shim_out(out: *mut c_void, text: *const u8, length: usize) {
    if out.is_null() || text.is_null() || length == 0 {
        return;
    }
    // SAFETY: the contract
    unsafe { (*(out as *mut Vec<u8>)).extend_from_slice(core::slice::from_raw_parts(text, length)) };
}

/// A shim's argument type (only the fake asks it).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) trait ShimArg: Copy + fmt::Debug {
    /// The fake's part of the call (an out text gets the fake's next text for the shim).
    #[cfg(test)]
    fn fake(self, _name: &'static str, _fake: &mut Fake) {}
}

macro_rules! plain_args {
    ($($t:ty),*) => { $(impl ShimArg for $t {})* };
}
plain_args!(u8, u32, i32, u64, i64, usize, isize, f32, bool, EeScreensShimText);

impl ShimArg for EeScreensShimOut {
    #[cfg(test)]
    fn fake(self, name: &'static str, fake: &mut Fake) {
        let text = fake.texts.get_mut(name).and_then(|q| if q.is_empty() { None } else { Some(q.remove(0)) });
        // SAFETY: the out text of the call (a live Vec<u8>)
        unsafe { (*(self.0 as *mut Vec<u8>)).extend_from_slice(&text.unwrap_or_default()) };
    }
}

/// A shim's answer type (the fake's answers are i64s).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) trait ShimRet {
    fn from_fake(v: i64) -> Self;
}

macro_rules! rets {
    ($($t:ty),*) => { $(impl ShimRet for $t { fn from_fake(v: i64) -> Self { v as $t } })* };
}
rets!(u8, u32, i32, u64, i64, usize, isize, f32);

impl ShimRet for () {
    fn from_fake(_: i64) -> Self {}
}

impl ShimRet for bool {
    fn from_fake(v: i64) -> Self {
        v != 0
    }
}

/// The recording fake: every call logged as `name(args)`; answers and out texts from per-shim queues (0 and an
/// empty text once a queue is empty).
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Fake {
    pub log: Vec<String>,
    pub answers: std::collections::BTreeMap<&'static str, Vec<i64>>,
    pub texts: std::collections::BTreeMap<&'static str, Vec<Vec<u8>>>,
    pub outs: std::collections::BTreeMap<&'static str, Vec<i64>>,
}

#[cfg(test)]
impl Fake {
    /// The shim `name` answers `values`, one per call.
    pub fn answer(&mut self, name: &'static str, values: &[i64]) -> &mut Self {
        self.answers.entry(name).or_default().extend_from_slice(values);
        self
    }
    /// The shim `name`'s out text is `text` (one per call).
    pub fn text(&mut self, name: &'static str, text: &[u8]) -> &mut Self {
        self.texts.entry(name).or_default().push(text.to_vec());
        self
    }
    /// The shim `name`'s out number is `value` (one per call).
    pub fn out(&mut self, name: &'static str, value: i64) -> &mut Self {
        self.outs.entry(name).or_default().push(value);
        self
    }
    fn next(&mut self, name: &'static str) -> i64 {
        match self.answers.get_mut(name) {
            Some(q) if !q.is_empty() => q.remove(0),
            _ => 0,
        }
    }
    /// The log, each call on its own line.
    pub fn calls(&self) -> String {
        self.log.join("\n")
    }
}

/// The FFI implementation of [`Cpp`]: the shims themselves.
#[cfg(not(test))]
pub(crate) struct Ffi;

/// One shim's FFI declaration: a C++ shim's symbol (one name), or nothing for a call Rust answers itself (a path:
/// `civ_direct::name`).
#[cfg(not(test))]
macro_rules! shim_extern {
    ([$sym:ident] ($($arg:ident : $ty:ty),*) $(-> $ret:ty)?) => {
        extern "C" {
            pub fn $sym($($arg: $ty),*) $(-> $ret)?;
        }
    };
    ([$($path:ident)::+] ($($arg:ident : $ty:ty),*) $(-> $ret:ty)?) => {};
}

/// One shim's FFI call: the C++ shim, or the Rust function that answers it (a path: the same arguments and answer,
/// made on the Rust objects directly; civ_direct.rs).
#[cfg(not(test))]
macro_rules! shim_call {
    ([$sym:ident] ($($arg:ident),*)) => {
        // SAFETY: the shim's own contract: the pointers the moved logic hands it are the C++ host's live objects,
        // as the C++ case had them
        unsafe { sys::$sym($($arg),*) }
    };
    ([$($path:ident)::+] ($($arg:ident),*)) => {
        // SAFETY: as the shims': some of the Rust functions are the former shims, their pointer arguments the
        // live objects the moved logic hands them
        #[allow(unused_unsafe)]
        unsafe {
            $($path)::+($($arg),*)
        }
    };
}

#[cfg(not(test))]
use crate::gamecpp::persist_parts;
#[cfg(not(test))]
use crate::gamecpp::persist_save;
#[cfg(not(test))]
use crate::rts::mouse_pointer;
#[cfg(not(test))]
use crate::screens::ae_direct;
#[cfg(not(test))]
use crate::screens::civ_direct;
#[cfg(not(test))]
use crate::screens::civ_direct2;
#[cfg(not(test))]
use crate::screens::cpp_direct;
#[cfg(not(test))]
use crate::screens::ctl_slots;
#[cfg(not(test))]
use crate::screens::cu_direct;
#[cfg(not(test))]
use crate::screens::es_direct;
#[cfg(not(test))]
use crate::screens::form_managers;
#[cfg(not(test))]
use crate::screens::fs_direct;
#[cfg(not(test))]
use crate::screens::gfx_direct;
#[cfg(not(test))]
use crate::screens::input_direct;
#[cfg(not(test))]
use crate::screens::lobby_form;
#[cfg(not(test))]
use crate::screens::mm_direct;
#[cfg(not(test))]
use crate::screens::obj_direct;
#[cfg(not(test))]
use crate::screens::player_direct;
#[cfg(not(test))]
use crate::screens::scr_direct;
#[cfg(not(test))]
use crate::screens::scr_rec;
#[cfg(not(test))]
use crate::screens::str_direct;
#[cfg(not(test))]
use crate::screens::tech_direct;
#[cfg(not(test))]
use crate::screens::tk_direct;
#[cfg(not(test))]
use crate::screens::ui14a_direct;
#[cfg(not(test))]
use crate::screens::ui15a_direct;
#[cfg(not(test))]
use crate::screens::ui_make;
#[cfg(not(test))]
use crate::screens::uit_dialog;
#[cfg(not(test))]
use crate::screens::uit_direct;
#[cfg(not(test))]
use crate::screens::uit_globals;
#[cfg(not(test))]
use crate::screens::uit_lobby;
#[cfg(not(test))]
use crate::screens::uit_pick;
#[cfg(not(test))]
use crate::screens::uit_sound;
#[cfg(not(test))]
use crate::screens::uit_world;

macro_rules! shims {
    ($( fn $name:ident ( $($arg:ident : $ty:ty),* ) $(-> $ret:ty)? = $($sym:ident)::+ ; )*) => {
        /// The C++ shims (one statement each; some are only the FFI hosts', absent from a test binary), and the
        /// calls Rust answers itself (`= module::name`; the tests' fake records both alike).
        #[allow(clippy::too_many_arguments)]
        #[cfg_attr(test, allow(dead_code))]
        pub(crate) trait Cpp {
            $( fn $name(&mut self, $($arg: $ty),*) $(-> $ret)?; )*
        }

        #[cfg(not(test))]
        mod sys {
            #[allow(unused_imports)]
            use super::*;
            $( shim_extern!([$($sym)::+] ($($arg: $ty),*) $(-> $ret)?); )*
        }

        #[cfg(not(test))]
        impl Cpp for Ffi {
            $( fn $name(&mut self, $($arg: $ty),*) $(-> $ret)? {
                shim_call!([$($sym)::+] ($($arg),*))
            } )*
        }

        #[cfg(test)]
        impl Cpp for Fake {
            $( fn $name(&mut self, $($arg: $ty),*) $(-> $ret)? {
                let args: Vec<String> = vec![$(format!("{:?}", $arg)),*];
                $( ShimArg::fake($arg, stringify!($name), self); )*
                self.log.push(format!("{}({})", stringify!($name), args.join(", ")));
                ShimRet::from_fake(self.next(stringify!($name)))
            } )*
        }
    };
}

shims! {
    // EEScreens.cpp's (game_calls.rs)
    fn slider_event_new(form: usize, label: u32) -> usize = ui_make::slider_event_new;
    fn control_set_range_trigger(form: usize, control: u32, event: usize) = scr_direct::control_set_range_trigger;
    fn slider_event_add_string(event: usize, text: EeScreensShimText) = scr_direct::slider_event_add_string;
    fn event_dereference(event: usize) = obj_direct::ref_release;
    fn set_game_view(left: f32, top: f32, right: f32, bottom: f32) = cpp_direct::set_game_view;
    fn sound_object(id: u32) -> usize = ui15a_direct::sound_object;
    fn sound_load_media(sound: usize) = ui15a_direct::sound_load_media;
    fn sound_play(sound: usize) = ui15a_direct::sound_play;
    fn sound_hot_key_alarm() -> usize = ui15a_direct::sound_hot_key_alarm;
    fn game_window() -> usize = obj_direct::game_window;
    fn game_window_os(window: usize) -> usize = obj_direct::game_window_os;
    fn settings_window_mode() -> u32 = es_direct::settings_window_mode;
    fn window_set_fixed_size(window: usize, fixed: i32) = es_direct::window_set_fixed_size;
    fn window_set_fullscreen(window: usize, full: i32) = es_direct::window_set_fullscreen;
    fn display_logical_size(width: EeScreensShimI32Out, height: EeScreensShimI32Out) -> i32 = es_direct::display_logical_size;
    fn window_set_size(window: usize, width: i32, height: i32) = es_direct::window_set_size;
    fn civ_clear_upgrades() = ui15a_direct::civ_clear_upgrades;
    fn civ_reset_points() = ui15a_direct::civ_reset_points;
    fn civ_builder_points() -> i32 = es_direct::civ_builder_points;
    fn civ_set_points_and_max(points: i32) = ui15a_direct::civ_set_points_and_max;
    fn open_civ_builder() = ui15a_direct::open_civ_builder;
    fn lobby_options_write_lock() = es_direct::lobby_options_write_lock;
    fn options_from_last_game() = ui15a_direct::options_from_last_game;
    fn screen_event_new(event: u32) -> usize = cpp_direct::screen_event_new;
    fn post_event(event: usize) = es_direct::post_event;
    fn server_dynamic() -> usize = es_direct::server_dynamic;
    fn server_paused(server: usize) -> bool = es_direct::server_paused;
    fn server_pause(server: usize) = es_direct::server_pause;
    fn post_pause_information(paused: bool) = es_direct::post_pause_information;
    fn intro_set_flag(which: u32, value: bool) = es_direct::intro_set_flag;
    fn intro_get_sound(spec: usize) = es_direct::intro_get_sound;
    fn spec_new() -> usize = fs_direct::spec_new;
    fn spec_file(spec: usize, out: EeScreensShimOut) = fs_direct::spec_file;
    fn spec_delete(spec: usize) = fs_direct::spec_delete;
    fn sound_set_latency(milliseconds: u32) = es_direct::sound_set_latency;
    fn load_sound(file: EeScreensShimText, sample: EeScreensShimULongOut, id: EeScreensShimULongOut) = ui15a_direct::load_sound;
    fn sound_register_one_shot(sample: u32, id: u32) = es_direct::sound_register_one_shot;
    fn form_background(form: usize, id: u32) -> usize = scr_direct::form_background;
    fn intro_get_map(spec: usize) = es_direct::intro_get_map;
    fn background_texture_file(background: usize, out: EeScreensShimOut) = scr_direct::background_texture_file;
    fn form_remove_background(form: usize, background: usize) = scr_direct::form_remove_background;
    fn intro_open_map() -> bool = es_direct::intro_open_map;
    fn form_lock_background(form: usize) = scr_direct::form_lock_background;
    fn map_background_new(id: u32, file: EeScreensShimText, description: usize, form: usize, priority: u32) -> usize = ui_make::map_background_new;
    fn background_open(background: usize) = scr_direct::background_open;
    fn background_load(background: usize) = scr_direct::background_load;
    fn form_unlock_background(form: usize) = scr_direct::form_unlock_background;
    fn options_write_lock() = es_direct::options_write_lock;
    fn options_write_unlock() = es_direct::options_write_unlock;
    fn options_read_lock() = es_direct::options_read_lock;
    fn options_read_unlock() = es_direct::options_read_unlock;
    fn options_set_defaults() = es_direct::options_set_defaults;
    fn options_set_load_type(load_type: i32) = scr_rec::options_set_load_type;
    fn options_campaign_difficulty() = es_direct::options_campaign_difficulty;
    fn options_campaign_name() = es_direct::options_campaign_name;
    fn options_campaign_checksum() = es_direct::options_campaign_checksum;
    fn options_campaign_scenario() = es_direct::options_campaign_scenario;
    fn options_campaign_first_map() = es_direct::options_campaign_first_map;
    fn load_scenario_name_from_intro() = es_direct::load_scenario_name_from_intro;
    fn options_map_type_from_intro() = es_direct::options_map_type_from_intro;
    fn options_set_multiplayer(multiplayer: bool) = scr_rec::options_set_multiplayer;
    fn delete_communications() = ui15a_direct::delete_communications;
    fn new_local_server() = ui15a_direct::new_local_server;
    fn server_start_threads() = es_direct::server_start_threads;
    fn server_set_load_responses(value: bool) = es_direct::server_set_load_responses;
    fn server_stop_ping() = es_direct::server_stop_ping;
    fn server_set_load_state(value: bool) = es_direct::server_set_load_state;
    fn set_local_player_out(value: bool) = es_direct::set_local_player_out;
    fn send_scenario_start_loading() = es_direct::send_scenario_start_loading;
    fn campaign_background_image(out: EeScreensShimOut) = es_direct::campaign_background_image;
    fn scenario_prefix(out: EeScreensShimOut) = str_direct::scenario_prefix;
    fn data_find_file(file: EeScreensShimText, spec: EeScreensShimPtrOut) -> i32 = fs_direct::data_find_file;
    fn campaign_set_difficulty(level: i32) = es_direct::campaign_set_difficulty;
    fn set_difficulty_level(level: i32) = es_direct::set_difficulty_level;
    fn set_difficulty_level2(level: i32) = es_direct::set_difficulty_level2;
    fn options_set_difficulty(level: i32) = scr_rec::options_set_difficulty;
    fn combo_text_colour(form: usize, control: u32, red: f32, green: f32, blue: f32) = scr_direct::combo_text_colour;
    fn label_text_colour(form: usize, control: u32, red: f32, green: f32, blue: f32) = scr_direct::label_text_colour;
    fn remove_player_new(slot: u8) -> usize = fs_direct::remove_player_new;
    fn post_action(action: usize) = es_direct::post_action;
    fn action_dereference(action: usize) = obj_direct::ref_release;
    fn won_net() -> usize = es_direct::won_net;
    fn won_clear_game_list() = es_direct::won_clear_game_list;
    fn won_rejoin_room(flag: bool) -> bool = es_direct::won_rejoin_room;
    fn won_leave_room() = es_direct::won_leave_room;
    fn won_info_reset() = es_direct::won_info_reset;
    fn lobby_start_time_now() = es_direct::lobby_start_time_now;
    fn server_allow_new_players(allow: bool) = es_direct::server_allow_new_players;
    fn server_set_game_state(state: u32) = es_direct::server_set_game_state;
    fn won_info_load() = es_direct::won_info_load;
    fn won_info_flags() -> u32 = es_direct::won_info_flags;
    fn won_info_set_flags(flags: u32) = es_direct::won_info_set_flags;
    fn won_info_set_players(players: u8) = es_direct::won_info_set_players;
    fn won_info_set_humans(humans: u8) = es_direct::won_info_set_humans;
    fn won_info_players() -> u8 = es_direct::won_info_players;
    fn won_info_humans() -> u8 = es_direct::won_info_humans;
    fn won_info_store() = es_direct::won_info_store;
    fn server_reset_xfer() = ui15a_direct::server_reset_xfer;
    fn send_full_player(index: u32) = es_direct::send_full_player;
    fn find_generator(options: usize, line: EeScreensShimULongOut) -> i32 = es_direct::find_generator;
    fn lobby_boot() -> usize = es_direct::lobby_boot;
    fn server_refuse_boot(server: usize) = es_direct::server_refuse_boot;
    fn lobby_has_file() -> bool = es_direct::lobby_has_file;
    fn server_abort_xfer(id: u32) = es_direct::server_abort_xfer;
    fn server_xfer_lobby_file(slot: u8, id: EeScreensShimULongOut) = ui15a_direct::server_xfer_lobby_file;
    fn physics_post(message: u32) = es_direct::physics_post;
    fn post_enter_scenario_editor() -> i32 = es_direct::post_enter_scenario_editor;
    fn user_pause_new() -> usize = ui15a_direct::user_pause_new;
    fn form_music(form: u32, out: EeScreensShimOut) = scr_direct::form_music;
    fn form_set_music(form: u32, text: EeScreensShimText) = scr_direct::form_set_music;
    fn manager_pop() = scr_direct::manager_pop;
    fn manager_swap(form: u32) = scr_direct::manager_swap;
    fn save_main_game_form() = es_direct::save_main_game_form;
    // EEScreens.cpp's texts (game_texts.rs)
    fn pdcs_selection(selection: EeScreensShimULongOut) -> i32 = scr_direct::pdcs_selection;
    fn pdcs_line(selection: u32, out: EeScreensShimOut) = scr_direct::pdcs_line;
    fn display_rasterizer_count() -> u32 = es_direct::display_rasterizer_count;
    fn display_rasterizer_name(index: u32, out: EeScreensShimOut) = es_direct::display_rasterizer_name;
    fn display_screen_count(rasterizer: u32) -> u32 = es_direct::display_screen_count;
    fn display_screen_name(rasterizer: u32, screen: u32, out: EeScreensShimOut) = es_direct::display_screen_name;
    fn rasterizer_count() -> u32 = es_direct::rasterizer_count;
    fn rasterizer_name(index: u32, out: EeScreensShimOut) = es_direct::rasterizer_name;
    fn form_control(form: usize, control: u32) -> usize = scr_direct::form_control;
    fn check_box_label(check: usize) -> usize = scr_direct::check_box_label;
    fn label_text(label: usize, out: EeScreensShimOut) = scr_direct::label_text_out;
    fn archive_new() -> usize = fs_direct::archive_new;
    fn archive_set(archive: usize, spec: usize) = fs_direct::archive_set;
    fn data_add_archive(archive: usize) = fs_direct::data_add_archive;
    fn set_data_paths() = cpp_direct::set_data_paths;
    fn archive_delete(archive: usize) = fs_direct::archive_delete;
    fn scenario_extension(out: EeScreensShimOut) = str_direct::scenario_extension;
    fn header_new() -> usize = persist_parts::hdr_new_usize;
    fn header_delete(header: usize) = persist_parts::hdr_delete_usize;
    fn header_load(header: usize, spec: usize) -> i32 = scr_direct::header_load;
    fn header_set_major(header: usize) = scr_rec::header_set_major;
    fn header_set_minor(header: usize) = scr_rec::header_set_minor;
    fn campaign_update_checksum() = es_direct::campaign_update_checksum;
    fn intro_media_from_header(header: usize) = ui15a_direct::intro_media_from_header;
    fn intro_prefix_media() = es_direct::intro_prefix_media;
    fn intro_set_file(spec: usize) = form_managers::intro_set_file;
    fn parse_cheat(text: EeScreensShimText, code: EeScreensShimLongOut, parameter: EeScreensShimLongOut) = ui15a_direct::parse_cheat;
    fn send_cheat(code: i64, parameter: i64) = es_direct::send_cheat;
    fn button_font(form: usize, control: u32) -> usize = scr_direct::button_font;
    fn button_set_text(form: usize, control: u32, text: EeScreensShimText, font: usize) = scr_direct::button_set_text;
    fn last_auto_save(out: EeScreensShimOut) = es_direct::last_auto_save;
    fn last_quick_save(out: EeScreensShimOut) = es_direct::last_quick_save;
    fn open_save_game_file(name: EeScreensShimText, directory: EeScreensShimText, spec: EeScreensShimPtrOut) -> i32 = ui15a_direct::open_save_game_file;
    fn spec_set_file(spec: usize, file: EeScreensShimText) = fs_direct::spec_set_file;
    fn post_load_saved_game(spec: usize) = ui15a_direct::post_load_saved_game;
    fn display_message(text: EeScreensShimText, flag: bool) = scr_direct::display_message;
    fn manager_form_control(form: u32, control: u32) -> usize = scr_direct::manager_form_control;
    fn label_delete_array(label: usize) = scr_direct::label_delete_array;
    fn label_append_text(label: usize, text: EeScreensShimText) = scr_direct::label_append_text;
    fn campaign_extension(out: EeScreensShimOut) = str_direct::campaign_extension;
    fn campaign_error_reset() = str_direct::campaign_error_reset;
    fn campaign_load(file: EeScreensShimText) -> bool = ui15a_direct::campaign_load;
    fn send_connection_request(name: EeScreensShimText) = ui15a_direct::send_connection_request;
    fn path_new() -> usize = fs_direct::path_new;
    fn path_dereference(path: usize) = obj_direct::ref_release;
    fn spec_set_volume_startup(spec: usize) = fs_direct::spec_set_volume_startup;
    fn spec_set_directory_startup(spec: usize, directory: EeScreensShimText) = fs_direct::spec_set_directory_startup;
    fn path_add_directory(path: usize, spec: usize) = fs_direct::path_add_directory;
    fn file_list_add_extension(list: usize, extension: EeScreensShimText) = scr_direct::file_list_add_extension;
    fn file_list_set_paths(list: usize, path: usize) = scr_direct::file_list_set_paths;
    fn file_list_create(list: usize) = scr_direct::file_list_create;
    fn file_list_find(list: usize, name: EeScreensShimText, index: EeScreensShimULongOut) -> bool = scr_direct::file_list_find;
    fn list_select(list: usize, index: u32) = scr_direct::list_select;
    fn list_scroll_to(list: usize, index: u32) = scr_direct::list_scroll_to;
    fn spec_open_read(spec: usize) -> i32 = fs_direct::spec_open_read;
    fn spec_close(spec: usize) = fs_direct::spec_close;
    fn shim_message_reset() = str_direct::shim_message_reset;
    fn validate_save_game(spec: usize) -> bool = es_direct::validate_save_game;
    fn display_shim_message() = scr_direct::display_shim_message;
    fn lobby_options_write_unlock() = es_direct::lobby_options_write_unlock;
    fn lobby_options_set_defaults() = es_direct::lobby_options_set_defaults;
    fn lobby_options_set_load_type(load_type: i32) = es_direct::lobby_options_set_load_type;
    fn lobby_options_map_type_from_spec(spec: usize) = es_direct::lobby_options_map_type_from_spec;
    fn load_saved_game_name_from_spec(spec: usize) = es_direct::load_saved_game_name_from_spec;
    fn game_state_single() = es_direct::game_state_single;
    fn set_game_state_load_type(load_type: i32) = es_direct::set_game_state_load_type;
    fn load_scenario_name_from_spec(spec: usize) = es_direct::load_scenario_name_from_spec;
    fn lobby_header_delete() = fs_direct::lobby_header_delete;
    fn lobby_header_new() = fs_direct::lobby_header_new;
    fn lobby_file_clear() = es_direct::lobby_file_clear;
    fn debug_sound_label(id: u32) -> usize = scr_direct::debug_sound_label;
    fn label_set_text(label: usize, text: EeScreensShimText) = scr_direct::label_set_text_in;
    fn pgs_send(host: EeScreensShimText, port: u32, payload: EeScreensShimText) = ui15a_direct::pgs_send;
    fn pdcs_name_reset() = str_direct::pdcs_name_reset;
    fn pdcs_upgrades_clear() = civ_direct2::pdcs_upgrades_clear;
    fn pdcs_load(file: EeScreensShimText) -> u32 = civ_direct2::pdcs_load;
    // EEScreens.cpp's more calls (game_calls_more.rs)
    fn player_event_new() -> usize = ui15a_direct::player_event_new;
    fn hot_key_unit_x(index: u32) -> f32 = es_direct::hot_key_unit_x;
    fn hot_key_unit_y(index: u32) -> f32 = es_direct::hot_key_unit_y;
    fn hot_key_unit_z(index: u32) -> f32 = es_direct::hot_key_unit_z;
    fn camera_set_changed() = crate::gamecpp::camera_io::ee_screenscpp_camera_set_changed;
    fn camera_set_location(x: f32, y: f32, z: f32, flag1: bool, flag2: bool) = crate::gamecpp::camera_io::ee_screenscpp_camera_set_location;
    fn mini_map_refresh() = crate::gamecpp::minimap::ee_screenscpp_mini_map_refresh;
    fn set_camera_following(following: bool) = es_direct::set_camera_following;
    fn hot_key_new() -> usize = obj_direct::hot_key_new;
    fn hot_key_set_key(key: usize, code: u32) = scr_direct::hot_key_set_key;
    fn hot_key_set_just_pressed(key: usize, event: usize) = scr_direct::hot_key_set_just_pressed;
    fn chat_set_enter_trigger(form: usize, event: usize) = scr_direct::chat_set_enter_trigger;
    fn form_add_hot_key(form: usize, key: usize) = scr_direct::form_add_hot_key;
    fn hot_key_delete(key: usize) = scr_direct::hot_key_delete;
    fn ghosts_lock_enter() = es_direct::ghosts_lock_enter;
    fn world_clear_ghosts() = cpp_direct::world_clear_ghosts;
    fn ghosts_lock_leave() = es_direct::ghosts_lock_leave;
    fn spec_delete_file(spec: usize) -> i32 = fs_direct::spec_delete_file;
    fn spec_create(spec: usize) = fs_direct::spec_create;
    fn spec_fopen_append(spec: usize) -> i32 = fs_direct::spec_fopen_append;
    fn add_chat_log(text: EeScreensShimText, value: i32) = es_direct::add_chat_log;
    fn world_dump_media(spec: usize, leaks: bool) = es_direct::world_dump_media;
    fn send_enter_shift() = es_direct::send_enter_shift;
    fn send_exit_shift() = es_direct::send_exit_shift;
    fn protocol_clear() = es_direct::protocol_clear;
    fn protocol_load() = ui15a_direct::protocol_load;
    fn world_move_player_to_editor() = ui15a_direct::world_move_player_to_editor;
    fn time_of_day(time: usize) = ui15a_direct::time_of_day;
    fn saved_game_extension(out: EeScreensShimOut) = str_direct::saved_game_extension;
    fn settings_set_last_quick_save(name: EeScreensShimText) = es_direct::settings_set_last_quick_save;
    fn preferences_save() -> bool = cpp_direct::preferences_save;
    fn send_save_to_all(name: EeScreensShimText) = es_direct::send_save_to_all;
    fn current_player() -> usize = es_direct::current_player;
    fn lead_unit_id(player: u64) -> u64 = scr_rec::lead_unit_id;
    fn world_unit(id: u64) -> usize = es_direct::world_unit;
    fn camera_follow(unit: usize, follow: bool) = crate::gamecpp::camera_io::ee_screenscpp_camera_follow;
    fn main_group_selected_unit() -> usize = ui15a_direct::main_group_selected_unit;
    fn unit_has_complex(unit: usize) -> bool = uit_direct::sh_unit_has_complex;
    fn unit_has_class(unit: usize) -> bool = scr_rec::unit_has_class;
    fn unit_class_command(unit: usize, index: u32) -> u32 = scr_rec::unit_class_command;
    fn formation_new(kind: i32) -> usize = es_direct::formation_new;
    fn send_change_formation(kind: i32) = es_direct::send_change_formation;
    fn main_form_group_disable(group: u32) = scr_direct::main_form_group_disable;
    fn main_form_background_visible(id: u32, visible: bool) = scr_direct::main_form_background_visible;
    fn formation_set_b5c(formation: usize) = es_direct::formation_set_b5c;
    fn selected_group_set_formation(formation: usize) = ui15a_direct::selected_group_set_formation;
    fn formation_dereference(formation: usize) = es_direct::formation_dereference;
    fn bitmap_set_corners(form: usize, control: u32, tlu: f32, tlv: f32, tru: f32, trv: f32, bru: f32, brv: f32, blu: f32, blv: f32) = scr_direct::bitmap_set_corners;
    fn button_text_player_colour(form: usize, control: u32, player: u32) = scr_direct::button_text_player_colour;
    fn label_text_player_colour(form: usize, control: u32, player: u32) = scr_direct::label_text_player_colour;
    fn control_id(control: usize) -> u32 = scr_direct::control_id;
    fn control_index(control: usize) -> u32 = scr_direct::control_index;
    fn control_border(control: usize) -> u32 = scr_direct::control_border;
    fn pgs_status_bar_new(id: u32, form: usize, index: u32, border: u32) -> usize = obj_direct::pgs_status_bar_new;
    fn status_bar_clear_text(bar: usize) = scr_direct::status_bar_clear_text;
    fn form_add_control(form: usize, control: usize, group: u32) = scr_direct::form_add_control;
    fn control_string_id(form: usize, control: u32) -> u32 = scr_direct::control_string_id;
    fn control_set_string_id(form: usize, control: u32, id: u32) = scr_direct::control_set_string_id;
    fn bar_copy_text_style(form: usize, from: u32, to: u32) = scr_direct::bar_copy_text_style;
    fn form_ui_bit_depth(form: usize) -> u32 = scr_direct::form_ui_bit_depth;
    fn form_screen(form: usize) -> u32 = scr_direct::form_screen;
    fn texture_load(name: EeScreensShimText, description: usize) -> usize = ui15a_direct::texture_load;
    fn texture_alpha_modulate(texture: usize) = obj_direct::texture_alpha_modulate;
    fn texture_color_modulate(texture: usize) = obj_direct::texture_color_modulate;
    fn texture_min_filter(texture: usize, mode: u32) = obj_direct::texture_min_filter;
    fn texture_mag_filter(texture: usize, mode: u32) = obj_direct::texture_mag_filter;
    fn texture_mip_point(texture: usize) = obj_direct::texture_mip_point;
    fn texture_mip_bias(texture: usize, bias: f32) = obj_direct::texture_mip_bias;
    fn texture_clamp(texture: usize) = obj_direct::texture_clamp;
    fn bitmap_new() -> usize = obj_direct::bitmap_new;
    fn bitmap_set_texture(bitmap: usize, texture: usize, screen: u32) = obj_direct::bitmap_set_texture;
    fn bitmap_stretch_to_control(bitmap: usize, form: usize, control: u32, width: f32, height: f32, screen: u32) = obj_direct::bitmap_stretch_to_control;
    fn ui_bitmap_new(id: u32, bitmap: usize, form: usize, rectangle: u32, index: u32) -> usize = obj_direct::ui_bitmap_new;
    fn bitmap_dereference(bitmap: usize) = obj_direct::ref_release;
    fn spec_first_file(search: usize, pattern: EeScreensShimText, found: usize) -> i32 = fs_direct::spec_first_file;
    fn spec_next_file(search: usize, found: usize) -> i32 = fs_direct::spec_next_file;
    fn form_remove_control(form: usize, control: usize, flag: u32) = scr_direct::form_remove_control;
    fn control_delete(control: usize) = scr_direct::control_delete;
    fn pgs_campaign_first_from_civ() = es_direct::pgs_campaign_first_from_civ;
    fn pgs_campaign_description() = es_direct::pgs_campaign_description;
    fn pgs_campaign_is_demo() -> bool = es_direct::pgs_campaign_is_demo;
    fn pgs_campaign_is_learning() -> bool = es_direct::pgs_campaign_is_learning;
    fn pgs_campaign_set_all_open(open: bool) = es_direct::pgs_campaign_set_all_open;
    fn pgs_campaign_set_name(name: EeScreensShimText) = es_direct::pgs_campaign_set_name;
    fn pgs_campaign_set_first(name: EeScreensShimText) = es_direct::pgs_campaign_set_first;
    fn pgs_campaign_set_description(text: EeScreensShimText) = es_direct::pgs_campaign_set_description;
    fn lobby_options_read_lock() = es_direct::lobby_options_read_lock;
    fn lobby_options_read_unlock() = es_direct::lobby_options_read_unlock;
    fn background_left(background: usize) -> f32 = scr_direct::background_left;
    fn background_top(background: usize) -> f32 = scr_direct::background_top;
    fn background_right(background: usize) -> f32 = scr_direct::background_right;
    fn background_set_rect(background: usize, left: f32, top: f32, right: f32, bottom: f32) = scr_direct::background_set_rect;
    fn background_set_visible(background: usize, visible: bool) = scr_direct::background_set_visible;
    fn cb_list_set_auto_select(list: usize, value: bool) = scr_direct::cb_list_set_auto_select;
    fn cb_list_set_show_points(list: usize, value: bool) = civ_direct::cb_list_set_show_points;
    fn cb_list_set_select_upgrades_only(list: usize, value: bool) = civ_direct::cb_list_set_select_upgrades_only;
    fn cb_list_set_sort(list: usize, value: bool) = civ_direct::cb_list_set_sort;
    fn cb_list_set_colour(list: usize, red: f32, green: f32, blue: f32) = civ_direct::cb_list_set_colour;
    fn pdcs_civs_clear() = ui15a_direct::pdcs_civs_clear;
    fn pdcs_civs_get() = ui15a_direct::pdcs_civs_get;
    fn pdcs_civs_count() -> u32 = ui15a_direct::pdcs_civs_count;
    fn civ_request_new() -> usize = civ_direct2::civ_request_new;
    fn comms_multiplayer() -> bool = es_direct::comms_multiplayer;
    fn send_to_server(message: usize) = es_direct::send_to_server;
    fn message_execute(message: usize) = crate::lle::nemsg::execute;
    fn message_dereference(message: usize) = crate::lle::nemsg::release;
    fn combo_add_extension(form: usize, control: u32, extension: EeScreensShimText) = scr_direct::combo_add_extension;
    fn combo_set_paths(form: usize, control: u32, path: usize) = scr_direct::combo_set_paths;
    fn combo_create(form: usize, control: u32) = scr_direct::combo_create;
    fn combo_insert_line(form: usize, control: u32, text: EeScreensShimText, index: u32) = scr_direct::combo_insert_line;
    fn combo_select(form: usize, control: u32, index: u32) = scr_direct::combo_select;
    fn lobby_copy_exists() -> bool = es_direct::lobby_copy_exists;
    fn lobby_copy_new() = ui15a_direct::lobby_copy_new;
    fn lobby_copy_from_options() = ui15a_direct::lobby_copy_from_options;
    fn lobby_copy_clear_load_type() = ui15a_direct::lobby_copy_clear_load_type;
    fn options_from_lobby_copy() = ui15a_direct::options_from_lobby_copy;
    // EEUserInterface.cpp's (ui_calls.rs)
    fn gfx_post_pause() = gfx_direct::post_pause;
    fn gfx_paused() -> bool = uit_direct::gfx_paused;
    fn sleep(milliseconds: u32) = obj_direct::sleep;
    fn pointer_shown() -> bool = mouse_pointer::shown;
    fn game_window_width() -> u32 = obj_direct::game_window_width;
    fn game_window_height() -> u32 = obj_direct::game_window_height;
    fn pointer_post(message: u32) = mouse_pointer::post_message;
    fn pointer_post_surface(message: u32) = ui15a_direct::pointer_post_surface;
    fn change_game_screen(width: u32, height: u32, flag: bool) = crate::screens::ui_manager_ffi::ee_screens_change_game_screen;
    fn manager_relayout_all() = input_direct::manager_relayout_all;
    fn mini_map() -> usize = crate::gamecpp::minimap::ee_screenscpp_mini_map;
    fn world_write_lock() = input_direct::world_write_lock;
    fn world_write_unlock() = input_direct::world_write_unlock;
    fn world_read_lock() = input_direct::world_read_lock;
    fn world_read_unlock() = input_direct::world_read_unlock;
    fn mini_map_redraw_all() = crate::gamecpp::minimap::ee_screenscpp_mini_map_redraw_all;
    fn game_window_client_origin() = tk_direct::game_window_client_origin;
    fn rasterizer_screen_count() -> u32 = input_direct::rasterizer_screen_count;
    fn rasterizer_release_screen(index: u32) = ui15a_direct::rasterizer_release_screen;
    fn delete_effect_batch_buffers() = crate::gamecpp::effect_host::ee_gamecpp_fx_batch_delete;
    fn rasterizer_deactivate() -> i32 = input_direct::rasterizer_deactivate;
    fn verify_rasterizer_deactivated(result: i32) = ui15a_direct::verify_rasterizer_deactivated;
    fn rasterizer_select(index: i32) = ui15a_direct::rasterizer_select;
    fn gfx_post_set_rasterizer(screen: i32) = gfx_direct::post_set_rasterizer;
    fn manager_change_rasterizer() = input_direct::manager_change_rasterizer;
    fn menu_width() -> u32 = obj_direct::menu_width;
    fn menu_height() -> u32 = ui14a_direct::menu_height;
    fn manager_lock_for_copy() = uit_direct::manager_lock_for_copy;
    fn manager_unlock_for_copy() = uit_direct::manager_unlock_for_copy;
    fn manager_form_visible(form: u32) -> bool = uit_direct::manager_form_visible;
    fn control_set_display_mode(control: usize, mode: u32) = obj_direct::control_set_display_mode;
    fn label_append_wide(label: usize, text: usize) = tk_direct::label_append_wide;
    fn select_server_event_new() -> usize = ui_make::select_server_event_new;
    fn manager_form_set_open_event(form: u32, event: usize) = uit_direct::manager_form_set_open_event;
    fn manager_form_set_close_event(form: u32, event: usize) = uit_direct::manager_form_set_close_event;
    fn check_box_checked(check: usize) -> bool = obj_direct::check_box_checked;
    fn won_password_from_edit(edit: usize) = ui15a_direct::won_password_from_edit;
    fn won_password_clear() = str_direct::won_password_clear;
    fn multiplayer_string_from_edit(edit: usize) = ui15a_direct::multiplayer_string_from_edit;
    fn manager_pop_to(form: u32) = uit_direct::manager_pop_to;
    fn manager_push(form: u32) = uit_direct::manager_push;
    fn manager_form(form: u32) -> usize = uit_direct::manager_form;
    fn keyboard_refresh() = input_direct::keyboard_refresh;
    fn mouse_input_lock_enter() = tk_direct::mouse_input_lock_enter;
    fn mouse_refresh() = input_direct::mouse_refresh;
    fn mouse_update() = input_direct::mouse_update;
    fn mouse_input_lock_leave() = tk_direct::mouse_input_lock_leave;
    fn manager_update_ui() = input_direct::manager_update_ui;
    fn lobby_shown() -> bool = crate::won_glue::entry::lobby_shown;
    fn actions_process() = uit_direct::actions_process;
    fn ui_resume_graphics(ui: usize) = ui14a_direct::ui_resume_graphics;
    fn continents_clear() = ui15a_direct::continents_clear;
    fn continents_build_regions() = ui15a_direct::continents_build_regions;
    fn player_register_herds(player: u32) = ui14a_direct::player_register_herds;
    fn player_assign_herds(player: u32) = ui14a_direct::player_assign_herds;
    fn player_register_towns(player: u32) = ui14a_direct::player_register_towns;
    fn player_assign_towns(player: u32) = ui14a_direct::player_assign_towns;
    fn player_refresh_resource_centres(player: u32) = ui14a_direct::player_refresh_resource_centres;
    fn player_refresh_town_groups(player: u32) = uit_world::player_refresh_town_groups;
    fn mini_map_redraw() = crate::gamecpp::minimap::ee_screenscpp_mini_map_redraw;
    fn ambient_enable_from_settings() = crate::gamecpp::ambient_io::game_set_enabled_by_preference;
    fn ambient_restart() = crate::gamecpp::ambient_io::game_restart;
    fn world_options_set_load_type(load_type: i32) = uit_direct::world_options_set_load_type;
    fn world_options_set_map_type(name: EeScreensShimText) = ui15a_direct::world_options_set_map_type;
    fn header_load_file(header: usize, file: usize) -> i32 = scr_direct::header_load;
    fn server_set_humans(humans: u32) = ui14a_direct::server_set_humans;
    fn server_set_multiplayer(multiplayer: bool) = ui14a_direct::server_set_multiplayer;
    fn options_map_type_from_file(file: usize) = ui15a_direct::options_map_type_from_file;
    fn mouse_resume() = input_direct::mouse_resume;
    fn keyboard_resume() = input_direct::keyboard_resume;
    fn mouse_suspend() = input_direct::mouse_suspend;
    fn keyboard_suspend() = input_direct::keyboard_suspend;
    fn set_locale_all(locale: EeScreensShimText) = tk_direct::set_locale_all;
    fn set_locale_numeric_english() = tk_direct::set_locale_numeric_english;
    fn set_locale_ctype_c() = tk_direct::set_locale_ctype_c;
    fn query_locale() = tk_direct::query_locale;
    fn ui_render_object_new() = gfx_direct::ui_render_object_new;
    fn gfx_push_ui_render_object() = gfx_direct::push_ui_render_object;
    fn gfx_set_flag54(flag: bool) = gfx_direct::set_flag54;
    fn gfx_post_resume() = gfx_direct::post_resume;
    fn fpu_set_precision_53() = tk_direct::fpu_set_precision_53;
    fn fpu_precision_is_53() -> bool = tk_direct::fpu_precision_is_53;
    fn fpu_rounding_mode() -> u32 = tk_direct::fpu_rounding_mode;
    fn fpu_set_rounding_mode(mode: u32) = tk_direct::fpu_set_rounding_mode;
    fn camera_update(seconds: f32) = crate::gamecpp::camera_io::ee_screenscpp_camera_update;
    fn gfx_release_scene() = gfx_direct::release_scene;
    fn gfx_wait_50a() = gfx_direct::wait_50a;
    fn physics_post_init() = cpp_direct::physics_post_init;
    fn physics_run_owed_ticks() = cpp_direct::physics_run_owed_ticks;
    fn physics_init() = cpp_direct::physics_init;
    fn communications() -> usize = uit_globals::communications;
    fn new_client() = ui15a_direct::new_client;
    fn client_start_threads() = ui14a_direct::client_start_threads;
    fn boot_client_new(id: i32) -> usize = ui15a_direct::boot_client_new;
    fn music_pause() = ui15a_direct::music_pause;
    fn ambient_stop_sounds() = crate::gamecpp::ambient_io::game_stop_sounds;
    fn ambient_pause() = crate::gamecpp::ambient_io::game_pause;
    fn chat_log_clear() = uit_direct::chat_log_clear;
    fn civ_builder_button_blinking(blinking: bool) = uit_globals::civ_builder_button_blinking;
    fn player_civilization_chosen() = uit_direct::player_civilization_chosen;
    fn player_civilization_locked() = uit_direct::player_civilization_locked;
    fn event_process(event: usize, entity: usize) = scr_direct::event_process;
    fn quick_save_set_load(action: usize) = uit_direct::quick_save_set_load;
    fn chat_entry_new() -> usize = crate::screens::chat_log_ffi::ee_screens_chat_entry_blank;
    fn chat_entry_text_from_dialog(entry: usize, dialog: usize) = tk_direct::chat_entry_text_from_dialog;
    fn chat_entry_set_type(entry: usize, kind: u32) = crate::screens::chat_log_ffi::ee_screens_chat_entry_set_kind;
    fn chat_log_add(entry: usize) = crate::screens::chat_log_ffi::ee_screens_chat_entry_add;
    fn chat_entry_delete(entry: usize) = crate::screens::chat_log_ffi::ee_screens_chat_entry_delete;
    fn set_quit_flag() = crate::won_glue::entry::set_quit_flag;
    fn boot_client_host_gone_new() -> usize = ui15a_direct::boot_client_host_gone_new;
    fn client_disconnect() = ui14a_direct::client_disconnect;
    fn conductor() -> usize = uit_globals::conductor;
    fn conductor_volume() -> f32 = ui15a_direct::conductor_volume;
    fn sound_manager() -> usize = uit_globals::sound_manager;
    fn master_volume() -> f32 = uit_sound::master_volume;
    // the window events' one-call ops (ui_calls.rs ui_event; the C++ switch until UI lane round 16)
    fn ui_has_keyboard() -> bool = input_direct::ui_has_keyboard;
    fn ui_has_mouse() -> bool = input_direct::ui_has_mouse;
    fn ui_has_window_and_mouse() -> bool = input_direct::ui_has_window_and_mouse;
    fn ui_has_pointer() -> bool = mouse_pointer::exists;
    fn ui_has_window() -> bool = obj_direct::ui_has_window;
    fn ui_lobby_open() -> bool = crate::won_glue::entry::lobby_open;
    fn ui_lobby_shutdown() = crate::won_glue::entry::lobby_shutdown;
    fn ui_set_music_volume(volume: f32) = ui15a_direct::ui_set_music_volume;
    fn ui_set_master_volume(volume: f32) = uit_sound::ui_set_master_volume;
    fn ui_mute(muted: bool) = tk_direct::ui_mute;
    fn ui_center_mouse() = tk_direct::ui_center_mouse;
    fn ui_pointer_post(message: u32) = mouse_pointer::post_message;
    fn ui_pointer_shown() -> bool = mouse_pointer::shown;
    fn ui_mute_in_background() -> bool = uit_direct::ui_mute_in_background;
    fn ui_full_screen() -> bool = obj_direct::ui_full_screen;
    fn ui_minimize() = tk_direct::ui_minimize;
    fn ui_ime_result(text: usize) = tk_direct::ui_ime_result;
    fn ui_translated_key(text: usize) = tk_direct::ui_translated_key;
    fn ime_composition(text: EeScreensShimText, attributes: EeScreensShimText, cursor: u32) = tk_direct::ime_composition;
    // EEUIFMainGame.cpp's (main_form_calls.rs)
    fn mf_set_ui_state(rec: usize, state: i32) = ui14a_direct::mf_set_ui_state;
    fn mf_has_wall(rec: usize) -> bool = uit_direct::mf_has_wall;
    fn mf_wall_cancel(rec: usize) = uit_direct::mf_wall_cancel;
    fn mf_gate_cancel(rec: usize) = uit_direct::mf_gate_cancel;
    fn mouse_left_just_pressed() -> bool = input_direct::mouse_left_just_pressed;
    fn mouse_left_down() -> bool = input_direct::mouse_left_down;
    fn mouse_left_just_unpressed() -> bool = input_direct::mouse_left_just_unpressed;
    fn mouse_right_just_pressed() -> bool = input_direct::mouse_right_just_pressed;
    fn mouse_right_down() -> bool = input_direct::mouse_right_down;
    fn mouse_right_just_unpressed() -> bool = input_direct::mouse_right_just_unpressed;
    fn key_shift_value() -> i32 = input_direct::key_shift_value;
    fn key_exists(key: u32) -> bool = input_direct::key_exists;
    fn key_value(key: u32) -> bool = input_direct::key_value;
    fn key_just_pressed(key: u32) -> bool = input_direct::key_just_pressed;
    fn rasterizer_view_contains(x: f32, y: f32) -> bool = obj_direct::rasterizer_view_contains;
    fn view_contains(x: f32, y: f32) -> bool = obj_direct::view_contains;
    fn picked_owned_by_current(rec: usize) -> bool = ui14a_direct::picked_owned_by_current;
    fn picked_owner_hostile(rec: usize) -> bool = player_direct::picked_owner_hostile;
    fn picked_seen_by_current(rec: usize) -> bool = ui15a_direct::picked_seen_by_current;
    fn mf_first_from_group(rec: usize) -> bool = ui14a_direct::mf_first_from_group;
    fn mf_first_clear(rec: usize) = uit_direct::mf_first_clear;
    fn mf_first_selected(rec: usize) -> bool = ui15a_direct::mf_first_selected;
    fn mf_has_first(rec: usize) -> bool = uit_direct::mf_has_first;
    fn first_distance_squared(rec: usize, x: f32, y: f32, z: f32) -> f32 = ui15a_direct::first_distance_squared;
    fn first_min_range(rec: usize) -> f32 = ui14a_direct::first_min_range;
    fn player_add_event(x: i64, y: i64, kind: i32) = ui15a_direct::player_add_event;
    fn ghost_count() -> u32 = uit_globals::ghost_count;
    fn ghost_can_place(ghost: u32) -> bool = uit_direct::ghost_can_place;
    fn ghost_type(ghost: u32) -> u32 = uit_direct::ghost_type;
    fn ghost_tile_x(ghost: u32) -> i64 = uit_direct::ghost_tile_x;
    fn ghost_tile_y(ghost: u32) -> i64 = uit_direct::ghost_tile_y;
    fn build_set_queued(rec: usize, queued: bool) = uit_direct::build_set_queued;
    fn build_at(rec: usize, x: f32, y: f32) = ui14a_direct::build_at;
    fn camera_clear_unit_a() = crate::gamecpp::camera_io::ee_screenscpp_camera_clear_unit_a;
    fn camera_clear_unit_b() = crate::gamecpp::camera_io::ee_screenscpp_camera_clear_unit_b;
    fn hack_update(rec: usize, x: f32, y: f32) = ui14a_direct::hack_update;
    fn hack_point(rec: usize, x: f32, y: f32) = ui14a_direct::hack_point;
    fn hack_place(rec: usize, x: f32, y: f32) = ui14a_direct::hack_place;
    fn mf_mouse_x(rec: usize) -> f32 = obj_direct::mf_mouse_x;
    fn mf_mouse_y(rec: usize) -> f32 = obj_direct::mf_mouse_y;
    fn mf_mouse_mode(rec: usize) -> i64 = uit_direct::mf_mouse_mode;
    fn cinematic_ending() -> bool = ui15a_direct::cinematic_ending;
    fn post_cinematic_screen_shot() = ui_make::post_cinematic_screen_shot;
    fn end_cinematic_event_new() -> usize = ui14a_direct::end_cinematic_event_new;
    fn mf_start_selection(rec: usize) = ui15a_direct::mf_start_selection;
    fn mf_start_command(rec: usize) = ui15a_direct::mf_start_command;
    fn mf_wall_build(rec: usize) = uit_direct::mf_wall_build;
    fn mf_gate_build(rec: usize, x: f32, y: f32, direction: i32) = uit_direct::mf_gate_build;
    fn mf_gate_create_ghost(rec: usize) = ui14a_direct::mf_gate_create_ghost;
    fn gate_preview(x: f32, y: f32, direction: EeScreensShimLongOut) = ui15a_direct::gate_preview;
    fn mf_wall_update(rec: usize) = ui15a_direct::mf_wall_update;
    fn mf_gate_update(rec: usize) = ui15a_direct::mf_gate_update;
    fn mf_error_lock_enter(rec: usize) = obj_direct::mf_error_lock_enter;
    fn mf_error_lock_leave(rec: usize) = obj_direct::mf_error_lock_leave;
    fn mf_group_reset(rec: usize) = ui14a_direct::mf_group_reset;
    fn mf_group_refresh(rec: usize) = ui14a_direct::mf_group_refresh;
    fn mf_current_group(rec: usize) -> u32 = uit_direct::mf_current_group;
    fn panel_group(rec: usize, kind: u32, call: u32) = crate::screens::panel_groups_ffi::ee_screens_group_call;
    fn mf_group_wants_refresh(rec: usize) -> bool = ui14a_direct::mf_group_wants_refresh;
    fn mf_pick(rec: usize) -> usize = tk_direct::mf_pick;
    fn mf_picked_is_wall(rec: usize) -> bool = uit_direct::mf_picked_is_wall;
    fn mf_picked_tile_x(rec: usize) -> i64 = uit_direct::mf_picked_tile_x;
    fn mf_picked_tile_y(rec: usize) -> i64 = uit_direct::mf_picked_tile_y;
    fn mouse_tile(x: EeScreensShimLongOut, y: EeScreensShimLongOut) = ui15a_direct::mouse_tile;
    fn mf_picked_dereference(rec: usize) = obj_direct::mf_picked_dereference;
    fn mf_picked_clear(rec: usize) = uit_direct::mf_picked_clear;
    fn mf_form_gate_create_ghost(rec: usize) = ui14a_direct::mf_form_gate_create_ghost;
    fn gate_preview_at_mouse(direction: EeScreensShimLongOut) = ui15a_direct::gate_preview_at_mouse;
    fn mf_wall_start_x(rec: usize) -> f32 = uit_direct::mf_wall_start_x;
    fn mf_wall_start_y(rec: usize) -> f32 = uit_direct::mf_wall_start_y;
    fn team_wonder_countdown(team: u32, value: EeScreensShimULongOut) -> usize = crate::gamecpp::teams::ee_screenscpp_team_wonder_countdown;
    fn mf_info_set_text(rec: usize) = tk_direct::mf_info_set_text;
    fn mf_control(rec: usize, control: u32) -> usize = obj_direct::mf_control;
    fn mf_info_unit_type(rec: usize) -> u32 = uit_direct::mf_info_unit_type;
    fn unit_class_count() -> u32 = ui14a_direct::unit_class_count;
    fn unit_class_exists(kind: u32) -> bool = ui14a_direct::unit_class_exists;
    fn player_class_has_button(kind: u32) -> bool = tech_direct::player_class_has_button;
    fn mf_info_set_face(rec: usize, bitmap: usize, portrait: usize) = ui15a_direct::mf_info_set_face;
    fn ui_bitmap_set_bitmap(control: usize, bitmap: usize) = ui15a_direct::ui_bitmap_set_bitmap;
    fn control_refresh_opacity(control: usize) = obj_direct::control_refresh_opacity;
    fn mf_info_load_sound(rec: usize, sample: EeScreensShimULongOut, length: EeScreensShimULongOut) = ui15a_direct::mf_info_load_sound;
    fn mf_poll_new(rec: usize, milliseconds: u32) = ui14a_direct::mf_poll_new;
    fn mf_poll_start(rec: usize) = ui14a_direct::mf_poll_start;
    fn game_size_width() -> u32 = obj_direct::game_size_width;
    fn game_size_height() -> u32 = obj_direct::game_size_height;
    fn mf_scroll_new(rec: usize) = ui14a_direct::mf_scroll_new;
    fn mf_scroll_set_edges(rec: usize, left: f32, top: f32, right: f32, bottom: f32) = ui15a_direct::mf_scroll_set_edges;
    fn mf_mouse_click_new(rec: usize) = ui14a_direct::mf_mouse_click_new;
    fn mf_lasso_new(rec: usize) = ui14a_direct::mf_lasso_new;
    fn mf_build_new(rec: usize) = ui14a_direct::mf_build_new;
    fn mf_calamity_new(rec: usize) = ui14a_direct::mf_calamity_new;
    fn mf_wheel_zoom_new(rec: usize, code: u32) = ui15a_direct::mf_wheel_zoom_new;
    fn mf_set_wheel_event(rec: usize) = tk_direct::mf_set_wheel_event;
    fn mf_grab_scroll_new(rec: usize, code: u32) = ui15a_direct::mf_grab_scroll_new;
    fn mf_set_middle_pressed_event(rec: usize) = tk_direct::mf_set_middle_pressed_event;
    fn mf_set_middle_unpressed_event(rec: usize) = tk_direct::mf_set_middle_unpressed_event;
    fn mf_add_hot_key(rec: usize, key: u32, modifier1: u32, modifier2: u32, modifier3: u32, event1: usize, event2: usize, event3: usize, event4: usize, id: u32, flag: bool) = tk_direct::mf_add_hot_key;
    fn mf_unit_load(rec: usize, unit: u32) = ui15a_direct::mf_unit_load;
    fn mf_unit(rec: usize) -> usize = uit_direct::mf_unit;
    fn mf_ghost_of_node(rec: usize) = ui15a_direct::mf_ghost_of_node;
    fn mf_ghost_of_calamity(rec: usize) = ui15a_direct::mf_ghost_of_calamity;
    fn mf_gate_set_technology(rec: usize, technology: i32) = uit_direct::mf_gate_set_technology;
    fn mf_gate_wall_type_from_node(rec: usize) = ui14a_direct::mf_gate_wall_type_from_node;
    fn mf_gate_class_from_node(rec: usize) = uit_direct::mf_gate_class_from_node;
    fn mf_gate_initialize(rec: usize) = uit_direct::mf_gate_initialize;
    fn mf_wall_set_technology(rec: usize, technology: i32) = uit_direct::mf_wall_set_technology;
    fn mf_wall_initialize(rec: usize) = uit_direct::mf_wall_initialize;
    fn selected_count() -> u32 = uit_world::selected_count;
    fn mf_caster_first(rec: usize) = ui14a_direct::mf_caster_first;
    fn mf_caster_clear(rec: usize) = uit_direct::mf_caster_clear;
    fn mf_has_caster(rec: usize) -> bool = uit_direct::mf_has_caster;
    fn mf_calamity_set(rec: usize, calamity: i32) = ui14a_direct::mf_calamity_set;
    fn mf_calamity_set_caster(rec: usize) = ui14a_direct::mf_calamity_set_caster;
    fn mf_calamity_target_kind(rec: usize) -> i64 = ui14a_direct::mf_calamity_target_kind;
    fn mouse_shift_off() = uit_direct::mouse_shift_off;
    fn mouse_set_pointer(pointer: i32) = uit_direct::mouse_set_pointer;
    fn mouse_set_bounds(left: f32, top: f32, right: f32, bottom: f32) = tk_direct::mouse_set_bounds;
    fn server_unpause(server: usize) = ui14a_direct::server_unpause;
    fn graphics() -> usize = gfx_direct::graphics;
    fn gfx_clear_render_objects() = gfx_direct::clear_render_objects;
    fn mf_cancel_button_up(rec: usize, event: usize) = obj_direct::mf_cancel_button_up;
    fn mf_cancel_right_button_up(rec: usize, event: usize) = obj_direct::mf_cancel_right_button_up;
    fn mf_main_group_open(rec: usize) = ui14a_direct::mf_main_group_open;
    fn mf_main_group_clear_l20(rec: usize) = ui14a_direct::mf_main_group_clear_l20;
    fn post_graphics_all() = gfx_direct::post_graphics_all;
    fn gfx_fade_in(value: u32) = gfx_direct::fade_in;
    fn mf_media_load(rec: usize) = ui14a_direct::mf_media_load;
    fn mf_old_media_unload(rec: usize) = ui14a_direct::mf_old_media_unload;
    fn shell_op(control: usize, op: u32) = tk_direct::shell_op;
    fn mf_background(rec: usize, id: u32) -> usize = tk_direct::mf_background;
    fn background_draw(background: usize) = tk_direct::background_draw;
    fn mf_fps(rec: usize) -> f32 = ui15a_direct::mf_fps;
    // EEUIShell.cpp's (shell_calls.rs)
    fn shell_text_fg(control: usize, which: u32, red: f32, green: f32, blue: f32) = ui15a_direct::shell_text_fg;
    fn shell_text_transparent(control: usize, which: u32) = ui15a_direct::shell_text_transparent;
    fn shell_button_set_text(control: usize, text: EeScreensShimText, font: usize) = tk_direct::shell_button_set_text;
    fn shell_combo_append(control: usize, text: EeScreensShimText) = tk_direct::shell_combo_append;
    fn shell_combo_line_count(control: usize) -> u32 = obj_direct::shell_combo_line_count;
    fn shell_combo_line_is(control: usize, line: u32, text: usize) -> bool = obj_direct::shell_combo_line_is;
    fn sound_unload_media(sound: usize) = ui14a_direct::sound_unload_media;
    fn sound_sample_id(sound: usize) -> u32 = uit_pick::sound_sample_id;
    fn selected_first_unit() -> usize = uit_world::selected_first_unit;
    fn player_group(group: u32) -> usize = ui14a_direct::player_group;
    fn group_count(group: usize) -> u32 = uit_world::group_count;
    fn group_first_unit(group: usize) -> usize = uit_world::group_first_unit;
    fn send_saved_group_select(group: u32, add: bool) = ui14a_direct::send_saved_group_select;
    fn send_saved_group_add_selection(group: u32) = ui14a_direct::send_saved_group_add_selection;
    fn send_saved_group_create(group: u32) = ui14a_direct::send_saved_group_create;
    fn send_saved_group_clear(group: u32) = ui14a_direct::send_saved_group_clear;
    fn unit_stats_button(unit: usize) -> usize = uit_direct::unit_stats_button;
    fn button_set_face(button: usize, bitmap: usize, control: usize) = ui15a_direct::button_set_face;
    fn button_cell_u(button: usize) -> f32 = ui14a_direct::button_cell_u;
    fn button_cell_v(button: usize) -> f32 = ui14a_direct::button_cell_v;
    fn button_texture(button: usize) -> usize = ui14a_direct::button_texture;
    fn texture_reference(texture: usize) = obj_direct::texture_reference;
    fn texture_dereference(texture: usize) = obj_direct::texture_dereference;
    fn bitmap_at_button(bitmap: usize, control: usize) = obj_direct::bitmap_at_button;
    fn shell_draw_bitmap(control: usize, bitmap: usize) = obj_direct::shell_draw_bitmap;
    fn shell_slot(control: usize, slot: u32) -> usize = uit_direct::shell_slot;
    fn shell_clear_slot(control: usize, slot: u32) = uit_direct::shell_clear_slot;
    fn text_delete(text: usize) = obj_direct::text_delete;
    fn control_width(control: usize) -> f32 = obj_direct::control_width;
    fn control_height(control: usize) -> f32 = obj_direct::control_height;
    fn shim_tile_clear() = uit_pick::shim_tile_clear;
    fn shim_point_clear() = uit_pick::shim_point_clear;
    fn pick_tile_xy(x: f32, y: f32, tile_x: EeScreensShimLongOut, tile_y: EeScreensShimLongOut) -> bool = uit_pick::pick_tile_xy;
    fn shim_tile_exists() -> bool = uit_pick::shim_tile_exists;
    fn shim_tile_height() -> f32 = ui15a_direct::shim_tile_height;
    fn pick_map_location(x: f32, y: f32) = uit_pick::pick_map_location;
    fn pick_unit_or_tile(x: f32, y: f32) = uit_pick::pick_unit_or_tile;
    fn shim_point_x() -> f32 = uit_pick::shim_point_x;
    fn shim_point_y() -> f32 = uit_pick::shim_point_y;
    fn shim_point_z() -> f32 = uit_pick::shim_point_z;
    fn map_tile_load(x: u32, y: u32) = ui15a_direct::map_tile_load;
    fn shim_map_tile_exists() -> bool = ui15a_direct::shim_map_tile_exists;
    fn shim_map_tile_height() -> f32 = ui15a_direct::shim_map_tile_height;
    fn mouse_x() -> f32 = input_direct::mouse_x;
    fn mouse_y() -> f32 = input_direct::mouse_y;
    fn shell_mouse_x(control: usize) -> f32 = tk_direct::shell_mouse_x;
    fn shell_mouse_y(control: usize) -> f32 = tk_direct::shell_mouse_y;
    fn view_left() -> f32 = obj_direct::view_left;
    fn view_top() -> f32 = obj_direct::view_top;
    fn view_right() -> f32 = obj_direct::view_right;
    fn view_bottom() -> f32 = obj_direct::view_bottom;
    // EEUIManager.cpp's (ui_manager_calls.rs)
    fn um_call_manager(call: usize) -> usize = uit_direct::um_call_manager;
    fn um_register_game_event(manager: usize) = ui15a_direct::um_register_game_event;
    fn um_register_wns_event(manager: usize) = ui15a_direct::um_register_wns_event;
    fn um_register_form_event(manager: usize) = ui15a_direct::um_register_form_event;
    fn um_load_database(manager: usize) = ui15a_direct::um_load_database;
    fn um_add_like(manager: usize, control: usize) -> i64 = ui15a_direct::um_add_like;
    fn um_move(moves: usize) -> i64 = ui15a_direct::um_move;
    fn um_clear_u138(manager: usize) = uit_direct::um_clear_u138;
    fn um_save_form_set_activate(manager: usize, event: usize) = ui15a_direct::um_save_form_set_activate;
    fn um_set_in_editor(manager: usize) = uit_direct::um_set_in_editor;
    fn um_clear_multiplayer() = uit_direct::um_clear_multiplayer;
    fn comms_present() -> bool = uit_globals::comms_present;
    fn comms_delete() = ui15a_direct::delete_communications;
    fn um_new_server() = ui15a_direct::new_local_server;
    fn server_clear_load_responses() = ui14a_direct::server_clear_load_responses;
    fn lobby_set_map_size(value: u32) = uit_lobby::lobby_set_map_size;
    fn lobby_set_load_type(value: u32) = uit_lobby::lobby_set_load_type;
    fn lobby_set_epoch_prehistoric() = uit_lobby::lobby_set_epoch_prehistoric;
    fn lobby_set_variant(value: u32) = uit_lobby::lobby_set_variant;
    fn um_name_human(call: usize) = ui15a_direct::um_name_human;
    fn um_name_computer(call: usize) = ui15a_direct::um_name_computer;
    fn lobby_player_reset(slot: u32) = ui15a_direct::lobby_player_reset;
    fn lobby_player_set_type(slot: u32, value: u32) = uit_lobby::lobby_player_set_type;
    fn um_lobby_player_set_name(call: usize, slot: u32, name: u32) = ui15a_direct::um_lobby_player_set_name;
    fn lobby_player_set_slot(slot: u32, value: u32) = uit_lobby::lobby_player_set_slot;
    fn lobby_player_set_color(slot: u32, value: u32) = uit_lobby::lobby_player_set_color;
    fn lobby_player_set_citizens(slot: u32, value: u32) = uit_lobby::lobby_player_set_citizens;
    fn lobby_player_set_local(slot: u32, value: bool) = uit_lobby::lobby_player_set_local;
    fn lobby_player_set_ready(slot: u32, value: bool) = uit_lobby::lobby_player_set_ready;
    fn comms_start_loading() = es_direct::send_scenario_start_loading;
    fn um_key_load(key: u32) = ui15a_direct::um_key_load;
    fn um_key_just_pressed() -> bool = ui15a_direct::um_key_just_pressed;
    fn um_current_form(manager: usize) -> usize = uit_direct::um_current_form;
    fn form_keyboard_captured(form: usize) -> bool = uit_direct::form_keyboard_captured;
    fn loading_saved_game() -> bool = uit_direct::loading_saved_game;
    fn form_manager(form: usize) -> usize = uit_direct::form_manager;
    fn um_in_editor(manager: usize) -> bool = uit_direct::um_in_editor;
    fn game_screen_active() -> bool = uit_direct::game_screen_active;
    fn um_editor_form(manager: usize) -> usize = obj_direct::um_editor_form;
    fn um_main_game_form(manager: usize) -> usize = obj_direct::um_main_game_form;
    fn um_new_cancel(form: usize) -> usize = ui_make::um_new_cancel;
    fn um_new_load_unit() -> usize = ui14a_direct::um_new_load_unit;
    fn um_new_wns_open() -> usize = ui_make::um_new_wns_open;
    fn um_new_wns_cancel() -> usize = ui_make::um_new_wns_cancel;
    fn um_new_editor(manager: usize) = ui_make::um_new_editor;
    fn um_delete_editor(manager: usize) = ui_make::um_delete_editor;
    fn um_clear_editor(manager: usize) = uit_direct::um_clear_editor;
    fn um_form_data_id(data: usize) -> u32 = uit_direct::um_form_data_id;
    fn um_base_create_form(manager: usize, data: usize) -> usize = ui_make::um_base_create_form;
    fn um_new_main_game(manager: usize, data: usize) -> usize = ui_make::um_new_main_game;
    fn bt_type(table: usize) -> u32 = uit_lobby::bt_type;
    fn bt_form_id(table: usize) -> u32 = uit_lobby::bt_form_id;
    fn bt_attribute1(table: usize) -> bool = uit_lobby::bt_attribute1;
    fn bt_attribute2(table: usize) -> bool = uit_lobby::bt_attribute2;
    fn bt_attribute3(table: usize) -> bool = uit_lobby::bt_attribute3;
    fn um_form_by_id(manager: usize, id: u32) -> usize = uit_direct::um_form_by_id;
    fn um_new_generic_background(manager: usize, table: usize, form: usize, flags: u32) -> usize = ui_make::um_new_generic_background;
    fn ct_form_id(table: usize) -> u32 = obj_direct::ct_form_id;
    fn ct_type(table: usize) -> u32 = tk_direct::ct_type;
    fn um_window_width(manager: usize) -> u32 = tk_direct::um_window_width;
    fn um_window_height(manager: usize) -> u32 = tk_direct::um_window_height;
    fn form_exclusive_coords(form: usize) -> bool = obj_direct::form_exclusive_coords;
    fn um_parent_set(left: f32, top: f32, right: f32, bottom: f32) = obj_direct::um_parent_set;
    fn ct_layout_rectangle(table: usize, form: usize) = ui15a_direct::ct_layout_rectangle;
    fn ct_strings(manager: usize, table: usize) = ui15a_direct::ct_strings;
    fn um_strings_clear() = ui15a_direct::um_strings_clear;
    fn ct_new_mini_map(table: usize, form: usize) -> usize = ui_make::ct_new_mini_map;
    fn ct_new_status_button(manager: usize, table: usize) -> usize = ui_make::ct_new_status_button;
    fn ct_new_error_log(table: usize, form: usize) -> usize = ui_make::ct_new_error_log;
    fn ct_new_attribute(table: usize, form: usize) -> usize = ui_make::ct_new_attribute;
    fn ct_new_status_bar(table: usize, form: usize) -> usize = ui_make::ct_new_status_bar;
    fn ct_new_select_units(manager: usize, table: usize, form: usize) -> usize = ui_make::ct_new_select_units;
    fn ct_new_command_units(manager: usize, table: usize, form: usize) -> usize = ui_make::ct_new_command_units;
    fn ct_new_portrait(table: usize, form: usize) -> usize = ui_make::ct_new_portrait;
    fn ct_setup_font(manager: usize, table: usize) = ui15a_direct::ct_setup_font;
    fn ct_new_cb_list_box(table: usize, form: usize) -> usize = ui_make::ct_new_cb_list_box;
    fn ct_new_rooms_box(table: usize, form: usize) -> usize = ui_make::ct_new_rooms_box;
    fn ct_new_games_box(table: usize, form: usize) -> usize = ui_make::ct_new_games_box;
    fn ct_new_stat_box(table: usize, form: usize) -> usize = ui_make::ct_new_stat_box;
    fn ct_new_saved_group(table: usize, form: usize) -> usize = ui_make::ct_new_saved_group;
    fn ct_normal_bitmap(table: usize, form: usize) -> usize = ui15a_direct::ct_normal_bitmap;
    fn ct_pressed_bitmap(table: usize, form: usize) -> usize = ui15a_direct::ct_pressed_bitmap;
    fn um_button_set_normal(button: usize, bitmap: usize) = obj_direct::um_button_set_normal;
    fn um_button_set_pressed(button: usize, bitmap: usize) = obj_direct::um_button_set_pressed;
    fn um_bitmap_dereference(bitmap: usize) = obj_direct::ref_release;
    fn ct_new_pgs_graph(table: usize, form: usize) -> usize = ui15a_direct::ct_new_pgs_graph;
    fn ct_graph_font(graph: usize, table: usize) = ui15a_direct::ct_graph_font;
    fn ct_graph_font_color(graph: usize, table: usize) = ui15a_direct::ct_graph_font_color;
    fn ct_new_ping(table: usize, form: usize) -> usize = ui_make::ct_new_ping;
    fn um_button_control(button: usize) -> usize = obj_direct::um_button_control;
    // EEUIFMGStatusBox.cpp's (status_box_calls.rs)
    fn sb_upgrade_queued(call: usize, ctl: i64) -> i64 = uit_direct::sb_upgrade_queued;
    fn sb_control_set_dirty(call: usize, ctl: i64) = obj_direct::sb_control_set_dirty;
    fn sb_upgrade_set_queued(call: usize, ctl: i64, count: i64) = uit_direct::sb_upgrade_set_queued;
    fn sb_upgrade_attribute(call: usize, ctl: i64) -> i64 = uit_direct::sb_upgrade_attribute;
    fn sb_upgrade_set_attribute(call: usize, ctl: i64, value: i64) = uit_direct::sb_upgrade_set_attribute;
    fn sb_upgrade_cost_label_clear(call: usize, ctl: i64) = uit_direct::sb_upgrade_cost_label_clear;
    fn sb_upgrade_cost_label(call: usize, ctl: i64, label: i64) = ui14a_direct::sb_upgrade_cost_label;
    fn sb_upgrade_update_cost(call: usize, ctl: i64) = ui14a_direct::sb_upgrade_update_cost;
    fn sb_name_empty_fill(call: usize) -> bool = ui15a_direct::sb_name_empty_fill;
    fn sb_name_empty(call: usize) -> bool = ui15a_direct::sb_name_empty;
    fn sb_text_class_name(call: usize) = ui14a_direct::sb_text_class_name;
    fn sb_text_stats_name(call: usize) = ui15a_direct::sb_text_stats_name;
    fn sb_is_gate_fill(call: usize) -> bool = uit_direct::sb_is_gate_fill;
    fn sb_is_gate(call: usize) -> bool = ui14a_direct::sb_is_gate;
    fn sb_gate_locked(call: usize) -> bool = uit_direct::sb_gate_locked;
    fn sb_suffix_clear() = str_direct::sb_suffix_clear;
    fn sb_suffix_locked() = str_direct::sb_suffix_locked;
    fn sb_suffix_unlocked() = str_direct::sb_suffix_unlocked;
    fn sb_text_append_suffix(call: usize) = tk_direct::sb_text_append_suffix;
    fn sb_text_civ(call: usize) = ui15a_direct::sb_text_civ;
    fn sb_bar_control(call: usize, ctl: i64) -> usize = ui15a_direct::sb_bar_control;
    fn sb_icon_rect(icon: i64) -> usize = uit_direct::sb_icon_rect;
    fn sb_bar_range(call: usize, ctl: i64, value: i64) = obj_direct::sb_bar_range;
    fn sb_bar_value(call: usize, ctl: i64, value: i64) = obj_direct::sb_bar_value;
    fn sb_bar_color(call: usize, ctl: i64, color: u32) = ui15a_direct::sb_bar_color;
    fn sb_bar_enabled(call: usize, ctl: i64, enabled: bool) = uit_direct::sb_bar_enabled;
    fn sb_stretch(call: usize, icon: i64, rectangle: i64, ctl: i64) = ui15a_direct::sb_stretch;
    fn sb_button_set_normal(call: usize, ctl: i64, icon: i64) = obj_direct::sb_button_set_normal;
    fn sb_button_set_pressed(call: usize, ctl: i64, icon: i64) = obj_direct::sb_button_set_pressed;
    fn sb_button_normal_is(call: usize, ctl: i64, icon: i64) -> bool = obj_direct::sb_button_normal_is;
    fn sb_button_pressed_is(call: usize, ctl: i64, icon: i64) -> bool = obj_direct::sb_button_pressed_is;
    fn sb_portrait_set_unit(call: usize) = ui14a_direct::sb_portrait_set_unit;
    fn sb_portrait_clear(call: usize) = ui14a_direct::sb_portrait_clear;
    fn sb_portrait_update(call: usize) = ui14a_direct::sb_portrait_update;
    fn sb_verify_armor_count() = ui15a_direct::sb_verify_armor_count;
    fn sb_verify_count() = ui15a_direct::sb_verify_count;
    fn sb_main_background(id: u32) -> usize = obj_direct::sb_main_background;
    fn sb_background_set_visible(background: usize, visible: bool) = tk_direct::sb_background_set_visible;
    fn sb_value_differs(call: usize, ctl: i64) -> bool = tk_direct::sb_value_differs;
    fn sb_value2_differs(call: usize, ctl: i64) -> bool = tk_direct::sb_value2_differs;
    fn sb_set_value(call: usize, ctl: i64) = tk_direct::sb_set_value;
    fn sb_set_value2(call: usize, ctl: i64) = tk_direct::sb_set_value2;
    fn sb_class_armor(call: usize, index: i64) -> i64 = ui14a_direct::sb_class_armor;
    fn sb_stats_class_armor(call: usize, index: i64) -> i64 = uit_direct::sb_stats_class_armor;
    fn sb_stats_armor(call: usize, index: i64) -> f32 = uit_direct::sb_stats_armor;
    fn sb_complex_unit_type(call: usize) -> i64 = ui14a_direct::sb_complex_unit_type;
    fn sb_count_queued(call: usize, improvement: i64, kind: i64) -> i64 = ui14a_direct::sb_count_queued;
    fn sb_new_bitmap(icon: i64) = obj_direct::sb_new_bitmap;
    fn sb_primary_width() -> u32 = ui15a_direct::sb_primary_width;
    fn sb_set_description(call: usize, drop: i32) = ui15a_direct::sb_set_description;
    fn sb_description(call: usize) -> usize = ui15a_direct::sb_description;
    fn sb_set_texture(call: usize, index: i64, texture: usize) = uit_direct::sb_set_texture;
    fn sb_set_rect(icon: i64, left: f32, top: f32, right: f32, bottom: f32) = uit_direct::sb_set_rect;
    fn sb_texture_width(call: usize, index: i64) -> u32 = obj_direct::sb_texture_width;
    fn sb_texture_height(call: usize, index: i64) -> u32 = obj_direct::sb_texture_height;
    fn sb_bitmap_set_texture(icon: i64, call: usize, index: i64) = obj_direct::sb_bitmap_set_texture;
    fn sb_bitmap_set_coordinates(icon: i64, u0: f32, v0: f32, u1: f32, v1: f32) = obj_direct::sb_bitmap_set_coordinates;
    fn sb_bitmap_scale(icon: i64, x: f32, y: f32) = obj_direct::sb_bitmap_scale;
    fn sb_icons_set_loaded(loaded: bool) = uit_globals::sb_icons_set_loaded;
    fn sb_bitmap(icon: i64) -> usize = uit_direct::sb_bitmap;
    fn sb_bitmap_dereference(icon: i64) = obj_direct::sb_bitmap_dereference;
    fn sb_bitmap_clear(icon: i64) = uit_direct::sb_bitmap_clear;
    fn sb_set_reload_description(drop: i32) = ui15a_direct::sb_set_reload_description;
    fn sb_reload(index: i64) -> i64 = ui15a_direct::sb_reload;
    fn sb_bar_bitmap(bar: usize, bitmap: usize) = ui15a_direct::sb_bar_bitmap;
    fn sb_bar_stretch(bar: usize, bitmap: usize, rectangle: usize) = obj_direct::sb_bar_stretch;
    fn sb_bar_dirty(bar: usize) = obj_direct::sb_bar_dirty;
    // EEUIFMGStatusButton.cpp's (status_button_calls.rs)
    fn sbt_unit(index: i64) -> usize = uit_world::sbt_unit;
    fn sbt_unit_get_power(unit: usize) -> i64 = ui14a_direct::sbt_unit_get_power;
    fn sbt_unit_power(unit: usize) -> i64 = uit_direct::sbt_unit_power;
    fn sbt_unit_cloaked(unit: usize) -> bool = ui14a_direct::sbt_unit_cloaked;
    fn sbt_unit_is_priest(unit: usize) -> bool = ui14a_direct::sbt_unit_is_priest;
    fn sbt_conversion_cost(unit: usize) -> i64 = ui15a_direct::sbt_conversion_cost;
    fn sbt_first_category(rec: usize) -> i64 = ui14a_direct::sbt_first_category;
    fn sbt_first_type(rec: usize) -> i64 = ui14a_direct::sbt_first_type;
    fn sbt_send_unload(rec: usize) = ui14a_direct::sbt_send_unload;
    fn sbt_send_research(rec: usize, shift: bool) = ui14a_direct::sbt_send_research;
    fn sbt_send_remove(rec: usize, shift: bool) = ui14a_direct::sbt_send_remove;
    fn sbt_start_patrol(rec: usize) = ui14a_direct::sbt_start_patrol;
    fn sbt_start_flare(rec: usize) = ui14a_direct::sbt_start_flare;
    fn sbt_build_unit(rec: usize) = ui14a_direct::sbt_build_unit;
    fn sbt_start_wall(rec: usize) = ui14a_direct::sbt_start_wall;
    fn sbt_start_gate(rec: usize) = ui14a_direct::sbt_start_gate;
    fn sbt_start_calamity(rec: usize) = ui14a_direct::sbt_start_calamity;
    fn sbt_game_resources() -> i64 = uit_direct::sbt_game_resources;
    fn sbt_game_clock() -> f32 = uit_globals::sbt_game_clock;
    fn sbt_world_long(constant: i64) -> i64 = uit_lobby::sbt_world_long;
    fn sbt_string_clear() = str_direct::sbt_string_clear;
    fn sbt_string_load(id: i64) = str_direct::sbt_string_load;
    fn sbt_chat_add_string() = tk_direct::sbt_chat_add_string;
    fn sbt_shift() -> bool = obj_direct::sbt_shift;
    fn sbt_is_command(rec: usize) -> bool = uit_direct::sbt_is_command;
    fn sbt_node(rec: usize) -> usize = ui14a_direct::sbt_node;
    fn sbt_node_kind(node: usize) -> i64 = uit_direct::sbt_node_kind;
    fn sbt_node_class(node: usize) -> i64 = uit_direct::sbt_node_class;
    fn sbt_node_makes_unit(node: usize) -> i64 = uit_direct::sbt_node_makes_unit;
    fn sbt_node_calamity(node: usize) -> i64 = uit_direct::sbt_node_calamity;
    fn sbt_node_name_id(node: usize) -> i64 = uit_direct::sbt_node_name_id;
    fn sbt_node_contains(node: usize, unit: i64) -> bool = ui14a_direct::sbt_node_contains;
    fn sbt_node_calamity_class(node: usize) -> usize = ui15a_direct::sbt_node_calamity_class;
    fn sbt_calamity_class(calamity: i64) -> usize = ui15a_direct::sbt_calamity_class;
    fn sbt_calamity_cost(calamity: usize) -> i64 = ui14a_direct::sbt_calamity_cost;
    fn sbt_class(index: i64) -> usize = ui14a_direct::sbt_class;
    fn sbt_class_is_land_building(class: usize) -> bool = ui14a_direct::sbt_class_is_land_building;
    fn sbt_class_naval_building(class: usize) -> bool = uit_direct::sbt_class_naval_building;
    fn sbt_class_upgrade_named(class: usize) -> bool = ui15a_direct::sbt_class_upgrade_named;
    fn sbt_class_population(class: usize) -> i64 = ui14a_direct::sbt_class_population;
    fn sbt_can_produce(rec: usize, count: i64) -> bool = ui14a_direct::sbt_can_produce;
    fn sbt_can_produce_quiet(rec: usize) -> bool = ui14a_direct::sbt_can_produce_quiet;
    fn sbt_button_up(rec: usize) = ctl_slots::sbt_button_up;
    fn sbt_mouse_inside(rec: usize) -> bool = tk_direct::sbt_mouse_inside;
    fn sbt_count_text(rec: usize, text: EeScreensShimText) = obj_direct::sbt_count_text;
    fn sbt_in_fanatic_set(unit: i64) -> bool = ui14a_direct::sbt_in_fanatic_set;
    fn sbt_text_string(rec: usize, id: i64) = ui14a_direct::sbt_text_string;
    fn sbt_button_object_of(rec: usize) -> usize = ui14a_direct::sbt_button_object_of;
    fn sbt_object_hot_key(object: usize) -> usize = ui14a_direct::sbt_object_hot_key;
    fn sbt_node_hot_key(node: usize) -> usize = uit_globals::sbt_node_hot_key;
    fn sbt_hot_key_name(rec: usize, hot_key: usize) = ui15a_direct::sbt_hot_key_name;
    fn sbt_text_upgrade_name(rec: usize, class: i64) = ui15a_direct::sbt_text_upgrade_name;
    fn sbt_text_node_cost(rec: usize, node: usize) = ui14a_direct::sbt_text_node_cost;
    fn sbt_text_length(rec: usize) -> i64 = tk_direct::sbt_text_length;
    fn sbt_trade_price(resource: i64, buy: bool) -> i64 = ui14a_direct::sbt_trade_price;
    fn sbt_has_object(rec: usize) -> bool = uit_direct::sbt_has_object;
    fn sbt_set_draw_icon(rec: usize, draw: bool) = uit_direct::sbt_set_draw_icon;
    fn sbt_object_pressed_icon(rec: usize) = ui15a_direct::sbt_object_pressed_icon;
    fn sbt_object_face_icon(rec: usize) = ui15a_direct::sbt_object_face_icon;
    fn sbt_main_group_l1c(value: i64) = ui14a_direct::sbt_main_group_l1c;
    fn sbt_main_group_reset() = ui14a_direct::sbt_main_group_reset;
    fn sbt_object(button: usize) -> usize = uit_direct::sbt_object;
    fn sbt_object_release(button: usize) = uit_sound::sbt_object_release;
    fn sbt_object_clear(button: usize) = uit_direct::sbt_object_clear;
    fn sbt_object_acquire(button: usize) = uit_sound::sbt_object_acquire;
    fn sbt_set_object(button: usize, index: u32) = ui14a_direct::sbt_set_object;
    fn sbt_set_node_object(button: usize, technology: i64) = ui14a_direct::sbt_set_node_object;
    fn sbt_set_count(button: usize, count: i64) = uit_direct::sbt_set_count;
    fn sbt_set_command(button: usize, command: bool) = uit_direct::sbt_set_command;
    fn sbt_set_button(button: usize, index: u32) = uit_direct::sbt_set_button;
    fn sbt_set_technology(button: usize, technology: i64) = uit_direct::sbt_set_technology;
    fn sbt_set_unit_type(button: usize, kind: u32) = uit_direct::sbt_set_unit_type;
    fn sbt_set_unit_id(button: usize, id: u32) = uit_direct::sbt_set_unit_id;
    fn sbt_icon_dereference(button: usize) = obj_direct::sbt_icon_dereference;
    fn sbt_queue_delete(button: usize) = obj_direct::sbt_queue_delete;
    fn sbt_dither_dereference(button: usize) = obj_direct::sbt_dither_dereference;
    fn sbt_draw_icon(button: usize) -> bool = uit_direct::sbt_draw_icon;
    fn sbt_icon_white(button: usize) = obj_direct::sbt_icon_white;
    fn sbt_draw_icon_bitmap(button: usize) = obj_direct::sbt_draw_icon_bitmap;
    fn sbt_available(button: usize) -> bool = uit_direct::sbt_available;
    fn sbt_dither_at_drawn(button: usize) = obj_direct::sbt_dither_at_drawn;
    fn sbt_draw_dither(button: usize) = obj_direct::sbt_draw_dither;
    fn sbt_base_draw_polygons(button: usize) -> i64 = obj_direct::sbt_base_draw_polygons;
    fn sbt_show_count(button: usize) -> bool = uit_direct::sbt_show_count;
    fn sbt_draw_count(button: usize) = ui15a_direct::sbt_draw_count;
    fn sbt_base_draw_text(button: usize) -> i64 = obj_direct::sbt_base_draw_text;
    fn sbt_pressed(button: usize) -> bool = obj_direct::sbt_pressed;
    fn sbt_up(button: usize) = ctl_slots::sbt_up;
    fn sbt_icon_at(button: usize, x: f32, y: f32) = obj_direct::sbt_icon_at;
    fn sbt_queue_at(button: usize, x: f32, y: f32) = obj_direct::sbt_queue_at;
    fn sbt_base_set_location(button: usize, x: f32, y: f32) = obj_direct::sbt_base_set_location;
    fn sbt_normal_bitmap(button: usize, manager: usize, table: usize) -> usize = ui15a_direct::sbt_normal_bitmap;
    fn sbt_pressed_bitmap(button: usize, manager: usize, table: usize) -> usize = ui15a_direct::sbt_pressed_bitmap;
    fn sbt_set_pressed_bitmap(button: usize, bitmap: usize) = obj_direct::sbt_set_pressed_bitmap;
    fn sbt_set_normal_bitmap(button: usize, bitmap: usize) = obj_direct::sbt_set_normal_bitmap;
    fn sbt_set_f13x(button: usize, value: f32) = uit_direct::sbt_set_f13x;
    fn sbt_icon_new(button: usize) = obj_direct::sbt_icon_new;
    fn sbt_left(button: usize) -> f32 = obj_direct::sbt_left;
    fn sbt_top(button: usize) -> f32 = obj_direct::sbt_top;
    fn sbt_queue_new(button: usize, table: usize) = obj_direct::sbt_queue_new;
    fn sbt_queue_verify(button: usize) = ui15a_direct::sbt_queue_verify;
    fn sbt_queue_setup(button: usize, table: usize) = ui15a_direct::sbt_queue_setup;
    fn sbt_load_dither(manager: usize) -> usize = ui15a_direct::sbt_load_dither;
    fn sbt_dither_new(button: usize) = obj_direct::sbt_dither_new;
    fn sbt_dither_texture(button: usize, texture: usize, manager: usize) = obj_direct::sbt_dither_texture;
    fn sbt_texture_width(texture: usize) -> f32 = obj_direct::sbt_texture_width;
    fn sbt_texture_height(texture: usize) -> f32 = obj_direct::sbt_texture_height;
    fn sbt_dither_stretch(button: usize, rectangle: usize, width: f32, height: f32, manager: usize) = obj_direct::sbt_dither_stretch;
    // EEUIFMGMainGroup.cpp's (main_group_calls.rs)
    fn mg_owner(group: usize) -> usize = ui15a_direct::mg_owner;
    fn mg_main_form() -> usize = obj_direct::mg_main_form;
    fn mg_remove_hot_keys(group: usize) = ui15a_direct::mg_remove_hot_keys;
    fn mg_hide(group: usize, control: u32) = tk_direct::mg_hide;
    fn mg_show(group: usize, control: u32) = tk_direct::mg_show;
    fn mg_button(group: usize, control: u32) -> usize = tk_direct::mg_button;
    fn mg_control(group: usize, control: u32) -> usize = tk_direct::mg_control;
    fn mg_cancel_hidden(group: usize) -> bool = tk_direct::mg_cancel_hidden;
    fn mg_mode(group: usize) -> i64 = uit_direct::mg_mode;
    fn mg_unit_complex(unit: usize) -> usize = uit_direct::mg_unit_complex;
    fn mg_unit_alive(unit: usize) -> bool = uit_direct::mg_unit_alive;
    fn mg_unit_player(unit: usize) -> usize = uit_direct::mg_unit_player;
    fn mg_unit_in_fanatic_set(unit: usize) -> bool = ui14a_direct::mg_unit_in_fanatic_set;
    fn mg_unit_class_type(unit: usize) -> u32 = uit_direct::mg_unit_class_type;
    fn mg_unit_id(unit: usize) -> u32 = uit_direct::mg_unit_id;
    fn mg_class_command(unit: usize, index: u32) -> u64 = uit_direct::mg_class_command;
    fn mg_research_count(unit: usize) -> i64 = ui15a_direct::mg_research_count;
    fn mg_research_tech(unit: usize, index: i64) -> i64 = ui15a_direct::mg_research_tech;
    fn mg_complex_built(complex: usize) -> bool = uit_direct::mg_complex_built;
    fn mg_complex_commandable(complex: usize) -> bool = uit_direct::mg_complex_commandable;
    fn mg_complex_rally(complex: usize) -> bool = ui15a_direct::mg_complex_rally;
    fn mg_complex_airport(complex: usize) -> bool = uit_direct::mg_complex_airport;
    fn mg_research_queued(complex: usize, node: usize) -> bool = ui15a_direct::mg_research_queued;
    fn mg_current_player() -> usize = uit_world::mg_current_player;
    fn mg_player_observer(player: usize) -> bool = uit_direct::mg_player_observer;
    fn mg_player_human(player: usize) -> bool = ui14a_direct::mg_player_human;
    fn mg_player_fanaticism(player: usize) -> bool = ui14a_direct::mg_player_fanaticism;
    fn mg_player_jit(player: usize) -> bool = ui14a_direct::mg_player_jit;
    fn mg_player_jit_on(player: usize) -> bool = uit_direct::mg_player_jit_on;
    fn mg_player_node(player: usize, technology: i64) -> usize = tech_direct::mg_player_node;
    fn mg_button_object(index: u32) -> usize = ui14a_direct::mg_button_object;
    fn mg_object_position(object: usize) -> i64 = uit_direct::mg_object_position;
    fn mg_object_id(object: usize) -> i64 = uit_direct::mg_object_id;
    fn mg_node_object(node: usize) -> usize = uit_direct::mg_node_object;
    fn mg_node_available(node: usize) -> bool = ui14a_direct::mg_node_available;
    fn mg_node_allowed(node: usize) -> bool = uit_direct::mg_node_allowed;
    fn mg_hot_key_always_fire(key: usize) = tk_direct::mg_hot_key_always_fire;
    fn mg_add_hot_key(group: usize, key: usize) = ui15a_direct::mg_add_hot_key;
    fn mg_hot_key_copy(group: usize, key: usize) -> usize = ui15a_direct::mg_hot_key_copy;
    fn mg_hot_key_shift(key: usize) = tk_direct::mg_hot_key_shift;
    fn mg_hot_key_delete(key: usize) = tk_direct::mg_hot_key_delete;
    fn mg_hot_key_event_new(button: usize, pressed: bool) -> usize = ui_make::mg_hot_key_event_new;
    fn mg_hot_key_pressed_event(key: usize, event: usize) = tk_direct::mg_hot_key_pressed_event;
    fn mg_hot_key_unpressed_event(key: usize, event: usize) = tk_direct::mg_hot_key_unpressed_event;
    // the screen events with arguments (cpp_events.rs)
    fn ev_open_form(form: usize) -> i32 = ui14a_direct::ev_open_form;
    fn ev_load_unit(form: usize) = ui14a_direct::ev_load_unit;
    fn ev_timer_expired() -> i32 = crate::screens::civ_whole_ffi::ee_screens_cb_timer_expired;
    fn ev_end_cinematic() = ui14a_direct::ev_end_cinematic;
    fn mg_button_hot_key_down(button: usize) = ui15a_direct::mg_button_hot_key_down;
    fn mg_saved_groups_reset() = ui15a_direct::mg_saved_groups_reset;
    fn mg_remove_cloak(unit: usize) = ui14a_direct::mg_remove_cloak;
    fn mg_add_cloak(unit: usize) = ui14a_direct::mg_add_cloak;
    fn mg_box_fill(group: usize, unit: usize) = ui15a_direct::mg_box_fill;
    fn mg_box_refresh(group: usize, unit: usize) = ui15a_direct::mg_box_refresh;
    fn mg_box_hide(group: usize) = ui15a_direct::mg_box_hide;
    fn mg_box_queued(group: usize, unit: usize) = ui15a_direct::mg_box_queued;
    fn mg_box_bind(group: usize, slot: u32, control: u32) = ui15a_direct::mg_box_bind;
    fn mg_box_pair(group: usize, index: u32) = ui15a_direct::mg_box_pair;
    fn mg_icon_bar_update(control: usize) = tk_direct::mg_icon_bar_update;
    fn mg_unit_behavior_is(unit: usize, behavior: i64) -> bool = ui15a_direct::mg_unit_behavior_is;
    fn mg_object_has_hot_key(index: u32) -> bool = ui14a_direct::mg_object_has_hot_key;
    fn mg_object_hot_key(index: u32) -> usize = ui14a_direct::mg_object_hot_key;
    fn mg_minutes_seconds(time: u32, minutes: EeScreensShimULongOut, seconds: EeScreensShimULongOut) = uit_globals::mg_minutes_seconds;
    fn mg_timer_text(group: usize, control: u32, text: EeScreensShimText) = ui15a_direct::mg_timer_text;
    fn mg_world_unit(id: u32) -> usize = uit_world::mg_world_unit;
    fn mg_player_unit(id: u32) -> usize = ui15a_direct::mg_player_unit;
    fn mg_formation_type() -> i64 = es_direct::mg_formation_type;
    fn mg_verify(line: i64) = ui15a_direct::mg_verify;
    fn mg_time_left(unit: usize, queue: i64) -> i64 = ui14a_direct::mg_time_left;
    fn mg_queue_size(unit: usize) -> i64 = ui14a_direct::mg_queue_size;
    fn mg_queue_key(unit: usize, index: u32) -> i64 = ui14a_direct::mg_queue_key;
    // EEUIMiniMap.cpp's (mini_map_calls.rs)
    fn mm_rect_left(rect: usize) -> f32 = mm_direct::mm_rect_left;
    fn mm_rect_top(rect: usize) -> f32 = mm_direct::mm_rect_top;
    fn mm_action_new(map: usize) = ui14a_direct::mm_action_new;
    fn mm_set_origin(map: usize, x: f32, y: f32) = mm_direct::mm_set_origin;
    fn mm_set_lines(map: usize, draw: bool) = uit_direct::mm_set_lines;
    fn mm_line_drawn(map: usize, line: u32) -> bool = mm_direct::mm_line_drawn;
    fn mm_set_show_flare(map: usize, show: bool) = uit_direct::mm_set_show_flare;
    fn mm_set_flare_blink(map: usize, blink: bool) = uit_direct::mm_set_flare_blink;
    fn mm_show_flare(map: usize) -> bool = uit_direct::mm_show_flare;
    fn mm_flare_blink(map: usize) -> bool = uit_direct::mm_flare_blink;
    fn mm_action(map: usize) -> usize = uit_direct::mm_action;
    fn mm_action_dereference(map: usize) = obj_direct::mm_action_dereference;
    fn mm_origin_x(map: usize) -> f32 = mm_direct::mm_origin_x;
    fn mm_origin_y(map: usize) -> f32 = mm_direct::mm_origin_y;
    fn mm_map_rect(map: usize) -> usize = obj_direct::mm_map_rect;
    fn mm_drawn_rect(map: usize) -> usize = obj_direct::mm_drawn_rect;
    fn mm_rect_right(rect: usize) -> f32 = mm_direct::mm_rect_right;
    fn mm_rect_bottom(rect: usize) -> f32 = mm_direct::mm_rect_bottom;
    fn mm_flare_on() -> bool = ui14a_direct::mm_flare_on;
    fn mm_update_world_texture() = cpp_direct::mm_update_world_texture;
    fn mm_corner_x(corner: u32) -> f32 = mm_direct::mm_corner_x;
    fn mm_corner_y(corner: u32) -> f32 = mm_direct::mm_corner_y;
    fn mm_window_width() -> u32 = obj_direct::mm_window_width;
    fn mm_window_height() -> u32 = obj_direct::mm_window_height;
    fn mm_flare_point_x() -> f32 = ui14a_direct::mm_flare_point_x;
    fn mm_flare_point_y() -> f32 = ui14a_direct::mm_flare_point_y;
    fn mm_map_to_pixel(row: u32, column: u32) -> f32 = mm_direct::mm_map_to_pixel;
    fn mm_pixel_to_map(row: u32, column: u32) -> f32 = mm_direct::mm_pixel_to_map;
    fn mm_flare_texture() -> usize = mm_direct::mm_flare_texture;
    fn mm_texture_height(texture: usize) -> u32 = obj_direct::mm_texture_height;
    fn mm_texture_width(texture: usize) -> u32 = obj_direct::mm_texture_width;
    fn mm_flare_location_x() -> f32 = mm_direct::mm_flare_location_x;
    fn mm_flare_location_y() -> f32 = mm_direct::mm_flare_location_y;
    fn mm_flare_width() -> f32 = mm_direct::mm_flare_width;
    fn mm_free_camera() -> bool = uit_globals::mm_free_camera;
    fn mm_bitmap_at_origin(bitmap: u32, map: usize) = mm_direct::mm_bitmap_at_origin;
    fn mm_bitmap_scale(bitmap: u32, x: f32, y: f32) = mm_direct::mm_bitmap_scale;
    fn mm_flare_color(blink: bool) = mm_direct::mm_flare_color;
    fn mm_redraw_all() = uit_direct::mm_redraw_all;
    fn mm_flare_at(x: f32, y: f32) = mm_direct::mm_flare_at;
    fn mm_line_start(map: usize, line: u32, x: f32, y: f32) = mm_direct::mm_line_start;
    fn mm_line_end(map: usize, line: u32, x: f32, y: f32) = mm_direct::mm_line_end;
    fn mm_base_copy_data(map: usize) -> i64 = obj_direct::mm_base_copy_data;
    fn mm_description() -> usize = obj_direct::mm_description;
    fn mm_set_description() = obj_direct::mm_set_description;
    fn mm_bitmap_new(bitmap: u32) = mm_direct::mm_bitmap_new;
    fn mm_bitmap(bitmap: u32) -> usize = mm_direct::mm_bitmap;
    fn mm_bitmap_dereference(bitmap: u32) = obj_direct::mm_bitmap_dereference;
    fn mm_bitmap_clear(bitmap: u32) = mm_direct::mm_bitmap_clear;
    fn texture_wrap(texture: usize) = obj_direct::texture_wrap;
    fn mm_flare_texture_set(texture: usize) = mm_direct::mm_flare_texture_set;
    fn mm_terrain_enter() = mm_direct::mm_terrain_enter;
    fn mm_terrain_leave() = mm_direct::mm_terrain_leave;
    fn mm_base_draw(map: usize) -> i64 = obj_direct::mm_base_draw;
    fn mm_draw_bitmap(map: usize, bitmap: u32) -> i64 = mm_direct::mm_draw_bitmap;
    fn mm_draw_line(map: usize, line: u32) -> i64 = tk_direct::mm_draw_line;
    fn mm_save_view_rect(map: usize) = ui15a_direct::mm_save_view_rect;
    fn mm_viewport_load(map: usize) = ui15a_direct::mm_viewport_load;
    fn mm_viewport_clip(left: f32, top: f32, right: f32, bottom: f32) = ui15a_direct::mm_viewport_clip;
    fn mm_viewport_saved() = ui15a_direct::mm_viewport_saved;
    fn mm_viewport_apply(map: usize) = ui15a_direct::mm_viewport_apply;
    fn mm_mouse_x(map: usize) -> f32 = obj_direct::mm_mouse_x;
    fn mm_mouse_y(map: usize) -> f32 = obj_direct::mm_mouse_y;
    fn mm_form_mouse_x(map: usize) -> f32 = uit_direct::mm_form_mouse_x;
    fn mm_form_mouse_y(map: usize) -> f32 = uit_direct::mm_form_mouse_y;
    fn mm_bounds_edge(edge: u32) -> f32 = mm_direct::mm_bounds_edge;
    fn mm_modifiers() -> u32 = input_direct::mm_modifiers;
    fn mm_action_mode(map: usize, mode: i64) = uit_direct::mm_action_mode;
    fn mm_action_point(map: usize, x: f32, y: f32) = ui15a_direct::mm_action_point;
    fn mm_action_modifiers(map: usize, modifiers: u32) = uit_direct::mm_action_modifiers;
    fn mm_post_action(map: usize) = ui14a_direct::mm_post_action;
    fn mm_capture(map: usize) = obj_direct::mm_capture;
    fn mm_base_set_location(map: usize, x: f32, y: f32) = obj_direct::mm_base_set_location;
    fn mm_border(map: usize) -> u32 = obj_direct::mm_border;
    fn mm_tile_exists(x: i64, y: i64) -> bool = ui14a_direct::mm_tile_exists;
    fn mm_send_flare(x: i64, y: i64) = ui14a_direct::mm_send_flare;
    fn mm_pointer_clear() = uit_direct::mm_pointer_clear;
    fn mm_has_capture(map: usize) -> bool = obj_direct::mm_has_capture;
    fn mm_left_down(map: usize) -> bool = obj_direct::mm_left_down;
    fn mm_pointer() -> i64 = uit_direct::mm_pointer;
    fn mm_form_ui_state_clear(map: usize) = ui14a_direct::mm_form_ui_state_clear;
    fn mm_map_width() -> i32 = uit_direct::mm_map_width;
    fn mm_map_height() -> i32 = uit_direct::mm_map_height;
    fn mm_map_size() -> i32 = uit_direct::mm_map_size;
    fn mm_update_map_to_pixel(minimap: usize, row: u32, column: u32) -> f32 = mm_direct::mm_update_map_to_pixel;
    fn mm_world_coordinates(extent: f32) = mm_direct::mm_world_coordinates;
    fn mm_set_bounds(left: f32, top: f32, right: f32, bottom: f32) = mm_direct::mm_set_bounds;
    fn mm_set_transformation(minimap: usize) = ui15a_direct::mm_set_transformation;
    fn mm_terrain_texture_set(minimap: usize) = mm_direct::mm_terrain_texture_set;
    fn mm_world_texture_set(minimap: usize) = mm_direct::mm_world_texture_set;
    // EEUIBGenericBackground.cpp's (backgrounds_calls.rs)
    fn gb_set_opacity(bg: usize, opacity: f32) = uit_direct::gb_set_opacity;
    fn gb_set_flags(bg: usize, flags: u32) = uit_direct::gb_set_flags;
    fn gb_set_color(bg: usize, color: usize) = uit_direct::gb_set_color;
    fn gb_set_scale_x(bg: usize, scale: f32) = uit_direct::gb_set_scale_x;
    fn gb_set_scale_y(bg: usize, scale: f32) = uit_direct::gb_set_scale_y;
    fn gb_rasterizer(bg: usize) -> usize = uit_direct::gb_rasterizer;
    fn gb_screen(bg: usize) -> u32 = uit_direct::gb_screen;
    fn gb_color(bg: usize) -> usize = uit_direct::gb_color;
    fn gb_opacity(bg: usize) -> f32 = uit_direct::gb_opacity;
    fn gb_bitmap(bg: usize) -> usize = tk_direct::gb_bitmap;
    fn gb_stretch(bitmap: usize, t0: f32, t1: f32, t2: f32, t3: f32, d0: f32, d1: f32, d2: f32, d3: f32, cell: u32, screen: u32) = obj_direct::gb_stretch;
    fn gb_coordinates_load(bitmap: usize) = obj_direct::gb_coordinates_load;
    fn gb_coordinates_set(bitmap: usize, a: u32, b: u32, c: u32, d: u32) = obj_direct::gb_coordinates_set;
    fn gb_swap_scale(bitmap: usize) = obj_direct::gb_swap_scale;
    fn gb_bitmap_at(bitmap: usize, x: f32, y: f32) = obj_direct::gb_bitmap_at;
    fn gb_draw(bg: usize, bitmap: usize, screen: u32) -> i64 = obj_direct::gb_draw;
    fn gb_base_open(bg: usize) = es_direct::gb_base_open;
    fn gb_window_width() -> f32 = obj_direct::gb_window_width;
    fn gb_window_height() -> f32 = obj_direct::gb_window_height;
    fn gb_designed_width(bg: usize) -> f32 = uit_direct::gb_designed_width;
    fn gb_designed_height(bg: usize) -> f32 = uit_direct::gb_designed_height;
    fn mb_file_clear() = obj_direct::mb_file_clear;
    fn mb_image_clear() = obj_direct::mb_image_clear;
    fn mb_secondary_surface() -> usize = tk_direct::mb_secondary_surface;
    fn mb_screen() -> usize = tk_direct::mb_screen;
    fn mb_desc_reset() = obj_direct::mb_desc_reset;
    fn mb_desc_pixel_format(surface: usize) = obj_direct::mb_desc_pixel_format;
    fn mb_desc_pixel_depth(surface: usize) = obj_direct::mb_desc_pixel_depth;
    fn mb_desc_system_memory() = obj_direct::mb_desc_system_memory;
    fn mb_desc_volatility(value: u32) = obj_direct::mb_desc_volatility;
    fn mb_desc_m14(value: u32) = obj_direct::mb_desc_m14;
    fn mb_desc_mip_levels(value: u32) = obj_direct::mb_desc_mip_levels;
    fn mb_desc_3d(value: bool) = obj_direct::mb_desc_3d;
    fn mb_desc_transparency(value: bool) = obj_direct::mb_desc_transparency;
    fn mb_open_save_game_file(bg: usize) -> i64 = tk_direct::mb_open_save_game_file;
    fn mb_directory_reset() = tk_direct::mb_directory_reset;
    fn mb_directory_volume() = tk_direct::mb_directory_volume;
    fn mb_directory_directory() = tk_direct::mb_directory_directory;
    fn mb_path_new() -> usize = fs_direct::path_new;
    fn mb_path_add(path: usize) = tk_direct::mb_path_add;
    fn mb_path_find(path: usize, bg: usize) -> i64 = tk_direct::mb_path_find;
    fn mb_path_dereference(path: usize) = obj_direct::ref_release;
    fn mb_is_png() -> bool = tk_direct::mb_is_png;
    fn mb_attributes_png() -> i64 = ui15a_direct::mb_attributes_png;
    fn mb_attributes_jpg() -> i64 = ui15a_direct::mb_attributes_jpg;
    fn mb_create_image(screen: usize) = tk_direct::mb_create_image;
    fn mb_load_png() -> i64 = ui15a_direct::mb_load_png;
    fn mb_load_jpg() -> i64 = ui15a_direct::mb_load_jpg;
    fn mb_width() -> u32 = obj_direct::mb_width;
    fn mb_height() -> u32 = obj_direct::mb_height;
    fn mb_cell_desc() = obj_direct::mb_cell_desc;
    fn mb_cell_texture() = obj_direct::mb_cell_texture;
    fn mb_cell_width(width: u32) = obj_direct::mb_cell_width;
    fn mb_cell_height(height: u32) = obj_direct::mb_cell_height;
    fn mb_columns_rows(bg: usize, columns: u32, rows: u32) = tk_direct::mb_columns_rows;
    fn mb_texture_description(bg: usize) = tk_direct::mb_texture_description;
    fn mb_texture_rectangle(bg: usize, right: f32, bottom: f32) = tk_direct::mb_texture_rectangle;
    fn mb_create_cell(screen: usize) -> i64 = tk_direct::mb_create_cell;
    fn mb_source(left: f32, top: f32, right: f32, bottom: f32) = obj_direct::mb_source;
    fn mb_destination(width: f32, height: f32) = obj_direct::mb_destination;
    fn mb_copy() -> i64 = obj_direct::mb_copy;
    fn mb_make_texture(screen: usize) -> usize = tk_direct::mb_make_texture;
    fn mb_cell_texture_set(bg: usize, texture: usize, column: u32, row: u32) = tk_direct::mb_cell_texture_set;
    fn mb_cell_dereference() = obj_direct::mb_cell_dereference;
    fn mb_image() -> bool = obj_direct::mb_image;
    fn mb_image_dereference() = obj_direct::mb_image_dereference;
    fn mb_file() -> bool = obj_direct::mb_file;
    fn mb_file_delete() = tk_direct::mb_file_delete;
    fn mb_keep_picture(bg: usize) = tk_direct::mb_keep_picture;
    fn mb_forget_picture(bg: usize) = tk_direct::mb_forget_picture;
    // EEScreens.cpp's campaign editor model (campaign_model_calls.rs)
    fn cem_kept_clear() = str_direct::cem_kept_clear;
    fn cem_string(id: u32) -> u32 = str_direct::cem_string;
    fn cem_set_name(text: EeScreensShimText) = es_direct::cem_set_name;
    fn cem_set_author(text: EeScreensShimText) = es_direct::cem_set_author;
    fn cem_set_email(text: EeScreensShimText) = es_direct::cem_set_email;
    fn cem_set_background(text: EeScreensShimText) = es_direct::cem_set_background;
    fn cem_set_civilization(text: EeScreensShimText) = es_direct::cem_set_civilization;
    fn cem_set_description(text: EeScreensShimText) = es_direct::cem_set_description;
    fn cem_set_password(text: EeScreensShimText) = es_direct::cem_set_password;
    fn cem_scenarios_clear() = ui15a_direct::cem_scenarios_clear;
    fn cem_scenarios_add(text: EeScreensShimText) = ui15a_direct::cem_scenarios_add;
    fn cem_set_scenarios() = ui15a_direct::cem_set_scenarios;
    fn cem_load(file: EeScreensShimText) -> u32 = ui15a_direct::cem_load;
    fn cem_save() -> u32 = ui15a_direct::cem_save;
    fn cem_lines_clear() = ui15a_direct::cem_lines_clear;
    fn cem_list() -> u32 = ui15a_direct::cem_list;
    fn cem_delete_reset() = fs_direct::cem_delete_reset;
    fn cem_delete_volume() = fs_direct::cem_delete_volume;
    fn cem_delete_directory() = fs_direct::cem_delete_directory;
    fn cem_delete_file(text: EeScreensShimText) = fs_direct::cem_delete_file;
    fn cem_delete() -> bool = fs_direct::cem_delete;
    fn cem_files_clear() = str_direct::cem_files_clear;
    fn cem_spec_clear() = es_direct::cem_spec_clear;
    fn cem_file_clear() = es_direct::cem_file_clear;
    fn cem_path_new(index: u32) = fs_direct::cem_path_new;
    fn cem_set_directory() = es_direct::cem_set_directory;
    fn cem_directory_volume() = fs_direct::cem_directory_volume;
    fn cem_directory_scenarios() = fs_direct::cem_directory_scenarios;
    fn cem_directory_campaigns() = fs_direct::cem_directory_campaigns;
    fn cem_path_add(index: u32) = fs_direct::cem_path_add;
    fn cem_list_scenario_files() = str_direct::cem_list_scenario_files;
    fn cem_list_campaign_files() = str_direct::cem_list_campaign_files;
    fn cem_built_in(text: EeScreensShimText) -> u32 = es_direct::cem_built_in;
    fn cem_find_campaign() -> i64 = ui15a_direct::cem_find_campaign;
    fn cem_archive_new() -> usize = fs_direct::cem_archive_new;
    fn cem_archive_open(archive: usize) -> i64 = fs_direct::cem_archive_open;
    fn cem_archive_find(archive: usize, text: EeScreensShimText) -> i64 = ui15a_direct::cem_archive_find;
    fn cem_archive_close(archive: usize) = fs_direct::cem_archive_close;
    fn cem_archive_delete(archive: usize) = fs_direct::cem_archive_delete;
    fn cem_file_open() -> i64 = fs_direct::cem_file_open;
    fn cem_file_length(length: EeScreensShimULongOut) -> i64 = fs_direct::cem_file_length;
    fn cem_file_read() = fs_direct::cem_file_read;
    fn cem_file_byte() -> u32 = es_direct::cem_file_byte;
    fn cem_file_checksum(text: EeScreensShimText) -> u64 = fs_direct::cem_file_checksum;
    fn cem_differs_format() = str_direct::cem_differs_format;
    fn cem_differs_print(text: EeScreensShimText, name: EeScreensShimText) = str_direct::cem_differs_print;
    fn cem_differs_show() = scr_direct::cem_differs_show;
    fn cem_file_close() = fs_direct::cem_file_close;
    fn cem_file_delete() = ui15a_direct::cem_file_delete;
    fn cem_path_dereference(index: u32) = fs_direct::cem_path_dereference;
    fn cem_spec_delete() = fs_direct::cem_spec_delete;
    fn cem_name(out: EeScreensShimOut) = es_direct::cem_name;
    fn cem_author(out: EeScreensShimOut) = es_direct::cem_author;
    fn cem_email(out: EeScreensShimOut) = es_direct::cem_email;
    fn cem_background(out: EeScreensShimOut) = es_direct::cem_background;
    fn cem_civilization(out: EeScreensShimOut) = es_direct::cem_civilization;
    fn cem_description(out: EeScreensShimOut) = es_direct::cem_description;
    fn cem_password(out: EeScreensShimOut) = es_direct::cem_password;
    fn cem_scenario_count() -> u32 = ui15a_direct::cem_scenario_count;
    fn cem_scenario(index: u32, out: EeScreensShimOut) = ui15a_direct::cem_scenario;
    fn cem_kept(out: EeScreensShimOut) = str_direct::cem_kept;
    fn cem_line_count() -> u32 = ui15a_direct::cem_line_count;
    fn cem_line(index: u32, out: EeScreensShimOut) = ui15a_direct::cem_line;
    fn cem_file_count() -> u32 = str_direct::cem_file_count;
    fn cem_file_name(index: u32, out: EeScreensShimOut) = str_direct::cem_file_name;
    fn cem_scenario_extension(out: EeScreensShimOut) = str_direct::cem_scenario_extension;
    fn cem_campaign_extension(out: EeScreensShimOut) = str_direct::cem_campaign_extension;
    // EEScreens.cpp's read views (game_view_calls.rs)
    fn gv_sound_manager() -> usize = es_direct::gv_sound_manager;
    fn gv_has_conductor() -> bool = es_direct::gv_has_conductor;
    fn gv_conductor() -> usize = es_direct::gv_conductor;
    fn gv_rasterizer_count() -> u32 = es_direct::gv_rasterizer_count;
    fn gv_rasterizer_is_current(index: u32) -> bool = es_direct::gv_rasterizer_is_current;
    fn gv_display_rasterizers() -> u32 = es_direct::gv_display_rasterizers;
    fn gv_not_korean() -> bool = cpp_direct::gv_not_korean;
    fn gv_pgs_page() -> i32 = es_direct::gv_pgs_page;
    fn gv_pgs_screenshots() -> bool = es_direct::gv_pgs_screenshots;
    fn gv_grab_scroll_speed() -> f32 = es_direct::gv_grab_scroll_speed;
    fn gv_settings_zoom() -> bool = scr_rec::gv_settings_zoom;
    fn gv_zoom_enabled() -> bool = es_direct::gv_zoom_enabled;
    fn gv_difficulty() -> i32 = es_direct::gv_difficulty;
    fn gv_free_camera() -> bool = es_direct::gv_free_camera;
    fn gv_screen_active() -> bool = uit_direct::game_screen_active;
    fn gv_saved_main_form() -> bool = es_direct::gv_saved_main_form;
    fn gv_max_zoom() -> f32 = es_direct::gv_max_zoom;
    fn gv_hidden_mode() -> i32 = es_direct::gv_hidden_mode;
    fn gv_has_header() -> bool = es_direct::gv_has_header;
    fn gv_header_players() -> u32 = scr_rec::gv_header_players;
    fn gv_comms() -> bool = es_direct::gv_comms;
    fn gv_is_server() -> bool = es_direct::gv_is_server;
    fn gv_is_client() -> bool = es_direct::gv_is_client;
    fn gv_multiplayer_session() -> bool = es_direct::gv_multiplayer_session;
    fn gv_cts_processed() -> u32 = es_direct::gv_cts_processed;
    fn gv_server_migrating() -> bool = es_direct::gv_server_migrating;
    fn gv_client_playback() -> bool = es_direct::gv_client_playback;
    fn gv_humans() -> u32 = es_direct::gv_humans;
    fn gv_camera_mode() -> i32 = scr_rec::gv_camera_mode;
    fn gv_lock_speed() -> bool = es_direct::gv_lock_speed;
    fn gv_zoom() -> f32 = scr_rec::gv_zoom;
    fn gv_scenario_game() -> bool = es_direct::gv_scenario_game;
    fn gv_speed_step() -> f32 = es_direct::gv_speed_step;
    fn gv_speed_low() -> f32 = es_direct::gv_speed_low;
    fn gv_speed_high() -> f32 = es_direct::gv_speed_high;
    fn gv_main_form() -> bool = scr_direct::gv_main_form;
    fn gv_hot_key_mode() -> u32 = obj_direct::gv_hot_key_mode;
    fn gv_red(player: u32) -> f32 = es_direct::gv_red;
    fn gv_green(player: u32) -> f32 = es_direct::gv_green;
    fn gv_blue(player: u32) -> f32 = es_direct::gv_blue;
    fn gv_campaign_checksum() -> u32 = es_direct::gv_campaign_checksum;
    fn gv_all_scenarios_open() -> bool = es_direct::gv_all_scenarios_open;
    fn gv_intro_in_game() -> bool = es_direct::gv_intro_in_game;
    fn gv_intro_loading() -> bool = es_direct::gv_intro_loading;
    fn gv_intro_campaign() -> bool = es_direct::gv_intro_campaign;
    fn gv_intro_scroll() -> bool = es_direct::gv_intro_scroll;
    fn gt_rasterizer_name(out: EeScreensShimOut) = es_direct::gt_rasterizer_name;
    fn gt_default_rasterizer_name(out: EeScreensShimOut) = es_direct::gt_default_rasterizer_name;
    fn gt_audio_device(out: EeScreensShimOut) = es_direct::gt_audio_device;
    fn gt_default_audio_device(out: EeScreensShimOut) = es_direct::gt_default_audio_device;
    fn gt_game_version(out: EeScreensShimOut) = str_direct::gt_game_version;
    fn gt_player_name(out: EeScreensShimOut) = str_direct::gt_player_name;
    fn gt_campaign_roman(out: EeScreensShimOut) = str_direct::gt_campaign_roman;
    fn gt_campaign_pacific(out: EeScreensShimOut) = str_direct::gt_campaign_pacific;
    fn gt_campaign_asian(out: EeScreensShimOut) = str_direct::gt_campaign_asian;
    fn gt_campaign_learning(out: EeScreensShimOut) = str_direct::gt_campaign_learning;
    fn gt_saved_game_extension(out: EeScreensShimOut) = str_direct::gt_saved_game_extension;
    fn gt_scenario_extension(out: EeScreensShimOut) = str_direct::gt_scenario_extension;
    fn gt_campaign_extension(out: EeScreensShimOut) = str_direct::gt_campaign_extension;
    fn gt_u530bc8(out: EeScreensShimOut) = str_direct::gt_u530bc8;
    fn gt_campaign_error(out: EeScreensShimOut) = str_direct::gt_campaign_error;
    fn gt_load_saved_game_name(out: EeScreensShimOut) = str_direct::gt_load_saved_game_name;
    fn gt_load_scenario_name(out: EeScreensShimOut) = str_direct::gt_load_scenario_name;
    fn gt_lobby_missing(out: EeScreensShimOut) = str_direct::gt_lobby_missing;
    fn gt_campaign_editor_translated(out: EeScreensShimOut) = str_direct::gt_campaign_editor_translated;
    fn gt_campaign_description(out: EeScreensShimOut) = es_direct::gt_campaign_description;
    fn gt_campaign_civilization(out: EeScreensShimOut) = es_direct::gt_campaign_civilization;
    fn gt_campaign_name(out: EeScreensShimOut) = es_direct::gt_campaign_name;
    fn gt_campaign_form_description(out: EeScreensShimOut) = es_direct::gt_campaign_form_description;
    fn gt_intro_briefing(out: EeScreensShimOut) = form_managers::gt_intro_briefing;
    fn gt_intro_hints(out: EeScreensShimOut) = form_managers::gt_intro_hints;
    fn gt_intro_history(out: EeScreensShimOut) = form_managers::gt_intro_history;
    fn gt_player(index: u32) -> usize = es_direct::gt_player;
    fn gt_player_name_of(player: usize, out: EeScreensShimOut) = es_direct::gt_player_name_of;
    fn gt_player_civilization(player: usize, out: EeScreensShimOut) = es_direct::gt_player_civilization;
    fn gt_world_campaign_name(out: EeScreensShimOut) = crate::gamecpp::stats_history::ee_screenscpp_gt_world_campaign_name;
    fn gt_record_count() -> u32 = crate::gamecpp::stats_history::ee_screenscpp_gt_record_count;
    fn gt_record_name(index: u32, out: EeScreensShimOut) = crate::gamecpp::stats_history::ee_screenscpp_gt_record_name;
    fn gt_map_type(options: usize, out: EeScreensShimOut) = es_direct::gt_map_type;
    // EEUIFMGStatusBar.cpp's (status_bar_calls.rs)
    fn sba_set_pressed(bar: usize, pressed: bool) = uit_direct::sba_set_pressed;
    fn sba_border(bar: usize) -> f32 = obj_direct::sba_border;
    fn sba_rect_left(rect: usize) -> f32 = obj_direct::sba_rect_left;
    fn sba_rect_top(rect: usize) -> f32 = obj_direct::sba_rect_top;
    fn sba_rect_right(rect: usize) -> f32 = obj_direct::sba_rect_right;
    fn sba_rect_bottom(rect: usize) -> f32 = obj_direct::sba_rect_bottom;
    fn sba_rect_width(rect: usize) -> f32 = obj_direct::sba_rect_width;
    fn sba_rect_height(rect: usize) -> f32 = obj_direct::sba_rect_height;
    fn sba_icon_new(bar: usize, form: usize, left: f32, top: f32, right: f32, bottom: f32) = obj_direct::sba_icon_new;
    fn sba_bar_new(bar: usize, form: usize, left: f32, top: f32, right: f32, bottom: f32) = obj_direct::sba_bar_new;
    fn sba_bar_verify(bar: usize) = ui15a_direct::sba_bar_verify;
    fn sba_bar_green(bar: usize) = obj_direct::sba_bar_green;
    fn sba_bar_grey(bar: usize) = obj_direct::sba_bar_grey;
    fn sba_bar_opaque(bar: usize) = obj_direct::sba_bar_opaque;
    fn sba_bar_top(bar: usize) -> f32 = obj_direct::sba_bar_top;
    fn sba_bar_bottom(bar: usize) -> f32 = obj_direct::sba_bar_bottom;
    fn sba_closest_font(height: u32) -> usize = obj_direct::sba_closest_font;
    fn sba_font_has_bitmap(font: usize) -> bool = tk_direct::sba_font_has_bitmap;
    fn sba_form_gdi(form: usize) -> bool = obj_direct::sba_form_gdi;
    fn sba_font_bitmap_new(font: usize, form: usize) = ui_make::sba_font_bitmap_new;
    fn sba_font_dereference(font: usize) = obj_direct::ref_release;
    fn sba_value_new(bar: usize, which: u32, font: usize, form: usize, left: f32, top: f32, right: f32, bottom: f32) = obj_direct::sba_value_new;
    fn sba_value_verify(bar: usize) = ui15a_direct::sba_value_verify;
    fn sba_value_right(bar: usize, which: u32) = obj_direct::sba_value_right;
    fn sba_value_white(bar: usize, which: u32) = obj_direct::sba_value_white;
    fn sba_value_transparent(bar: usize, which: u32) = obj_direct::sba_value_transparent;
    fn sba_bitmap140_new(bar: usize) = obj_direct::sba_bitmap140_new;
    fn sba_bitmap144_new(bar: usize) = obj_direct::sba_bitmap144_new;
    fn sba_count_new(bar: usize, font: usize) = obj_direct::sba_count_new;
    fn sba_left(bar: usize) -> f32 = obj_direct::sba_left;
    fn sba_top(bar: usize) -> f32 = obj_direct::sba_top;
    fn sba_count_at(bar: usize, x: f32, y: f32) = obj_direct::sba_count_at;
    fn sba_count_white(bar: usize) = obj_direct::sba_count_white;
    fn sba_count_transparent(bar: usize) = obj_direct::sba_count_transparent;
    fn sba_set_show_count(bar: usize, show: bool) = uit_direct::sba_set_show_count;
    fn sba_black(bar: usize) = obj_direct::sba_black;
    fn sba_bg_opaque(bar: usize) = obj_direct::sba_bg_opaque;
    fn sba_bar_delete(bar: usize) = ui15a_direct::sba_bar_delete;
    fn sba_icon_delete(bar: usize) = ui15a_direct::sba_icon_delete;
    fn sba_value_delete(bar: usize, which: u32) = ui15a_direct::sba_value_delete;
    fn sba_bitmap140_dereference(bar: usize) = obj_direct::sba_bitmap140_dereference;
    fn sba_bitmap144_dereference(bar: usize) = obj_direct::sba_bitmap144_dereference;
    fn sba_count_delete(bar: usize) = obj_direct::sba_count_delete;
    fn sba_base_copy_data(bar: usize) -> i64 = obj_direct::sba_base_copy_data;
    fn sba_bar_copy_data(bar: usize) -> i64 = obj_direct::sba_bar_copy_data;
    fn sba_icon_copy_data(bar: usize) -> i64 = tk_direct::sba_icon_copy_data;
    fn sba_value_copy_data(bar: usize, which: u32) -> i64 = obj_direct::sba_value_copy_data;
    fn sba_queued(bar: usize) -> i64 = uit_direct::sba_queued;
    fn sba_count_text(bar: usize, text: EeScreensShimText) = obj_direct::sba_count_text;
    fn sba_copy_enabled(bar: usize) = uit_direct::sba_copy_enabled;
    fn sba_copied_enabled(bar: usize) -> bool = uit_direct::sba_copied_enabled;
    fn sba_button_draw_polygons(bar: usize) -> i64 = obj_direct::sba_button_draw_polygons;
    fn sba_icon_draw_polygons(bar: usize) -> i64 = obj_direct::sba_icon_draw_polygons;
    fn sba_bar_draw_polygons(bar: usize) -> i64 = obj_direct::sba_bar_draw_polygons;
    fn sba_value_draw_polygons(bar: usize, which: u32) -> i64 = obj_direct::sba_value_draw_polygons;
    fn sba_count_x(bar: usize) -> f32 = obj_direct::sba_count_x;
    fn sba_count_y(bar: usize) -> f32 = obj_direct::sba_count_y;
    fn sba_width(bar: usize) -> f32 = obj_direct::sba_width;
    fn sba_height(bar: usize) -> f32 = obj_direct::sba_height;
    fn sba_control_draw_text(bar: usize) -> i64 = obj_direct::sba_control_draw_text;
    fn sba_bar_draw_text(bar: usize) -> i64 = obj_direct::sba_bar_draw_text;
    fn sba_icon_draw_text(bar: usize) -> i64 = tk_direct::sba_icon_draw_text;
    fn sba_value_draw_text(bar: usize, which: u32) -> i64 = obj_direct::sba_value_draw_text;
    fn sba_value2_has_text(bar: usize) -> bool = obj_direct::sba_value2_has_text;
    fn sba_show_count(bar: usize) -> bool = uit_direct::sba_show_count;
    fn sba_draw_count(bar: usize, left: f32, top: f32, right: f32, bottom: f32) -> i64 = obj_direct::sba_draw_count;
    // EEUICCommandUnits.cpp's (command_units_calls.rs)
    fn cu_set_listener(cu: usize, listener: usize) = uit_direct::cu_set_listener;
    fn cu_listener_reference(cu: usize) = obj_direct::cu_listener_reference;
    fn cu_always_dirty(cu: usize) = uit_sound::cu_always_dirty;
    fn cu_model_new(cu: usize) = ui15a_direct::cu_model_new;
    fn cu_model_reference(cu: usize) = obj_direct::cu_model_reference;
    fn cu_point(cu: usize, index: u32, x: f32, y: f32, z: f32) = cu_direct::cu_point;
    fn cu_normal(cu: usize, index: u32) = cu_direct::cu_normal;
    fn cu_coordinate(cu: usize, index: u32, u: f32, v: f32) = cu_direct::cu_coordinate;
    fn cu_vertex1(cu: usize, polygon: u32, vertex: u32) = cu_direct::cu_vertex1;
    fn cu_vertex2(cu: usize, polygon: u32, vertex: u32) = cu_direct::cu_vertex2;
    fn cu_vertex3(cu: usize, polygon: u32, vertex: u32) = cu_direct::cu_vertex3;
    fn cu_polygon_start(cu: usize) = cu_direct::cu_polygon_start;
    fn cu_polygon_length(cu: usize) = cu_direct::cu_polygon_length;
    fn cu_vertex_start(cu: usize) = cu_direct::cu_vertex_start;
    fn cu_vertex_length(cu: usize) = cu_direct::cu_vertex_length;
    fn cu_bounds(cu: usize) = cu_direct::cu_bounds;
    fn cu_set_description() = obj_direct::cu_set_description;
    fn cu_description() -> usize = obj_direct::cu_description;
    fn cu_set_texture(cu: usize, texture: usize) = uit_direct::cu_set_texture;
    fn texture_alpha_texture(texture: usize) = obj_direct::texture_alpha_texture;
    fn texture_color_texture(texture: usize) = obj_direct::texture_color_texture;
    fn cu_material_texture(cu: usize) = cu_direct::cu_material_texture;
    fn cu_listener_dereference(cu: usize) = obj_direct::cu_listener_dereference;
    fn cu_model_dereference(cu: usize) = obj_direct::cu_model_dereference;
    fn cu_texture_dereference(cu: usize) = obj_direct::cu_texture_dereference;
    // EEScreens.cpp's lobby (lobby_calls.rs)
    fn lobby_header() -> usize = es_direct::lobby_header;
    fn lobby_header_options(header: usize) -> usize = ui15a_direct::lobby_header_options;
    fn lobby_copy() -> usize = es_direct::lobby_copy;
    fn game_options_ptr() -> usize = es_direct::game_options_ptr;
    fn options_player(options: usize, index: u32) -> usize = es_direct::options_player;
    fn lobby_boot_new() = fs_direct::lobby_boot_new;
    fn lp_kind(p: usize) -> u64 = scr_rec::lp_kind;
    fn lp_loaded_type(p: usize) -> i64 = scr_rec::lp_loaded_type;
    fn lp_ping(p: usize) -> f32 = scr_rec::lp_ping;
    fn lp_slot(p: usize) -> u64 = scr_rec::lp_slot;
    fn lp_color(p: usize) -> u64 = scr_rec::lp_color;
    fn lp_team(p: usize) -> u64 = scr_rec::lp_team;
    fn lp_citizens(p: usize) -> u64 = scr_rec::lp_citizens;
    fn lp_transfer(p: usize) -> u64 = scr_rec::lp_transfer;
    fn lp_is_local(p: usize) -> bool = scr_rec::lp_is_local;
    fn lp_is_ready(p: usize) -> bool = scr_rec::lp_is_ready;
    fn lp_b36(p: usize) -> bool = scr_rec::lp_b36;
    fn lp_engine(p: usize) -> u64 = scr_rec::lp_engine;
    fn lp_name(p: usize, out: EeScreensShimOut) = es_direct::lp_name;
    fn lp_set_kind(p: usize, v: u64) = scr_rec::lp_set_kind;
    fn lp_set_loaded_type(p: usize, v: i64) = scr_rec::lp_set_loaded_type;
    fn lp_set_name(p: usize, name: EeScreensShimText) = es_direct::lp_set_name;
    fn lp_set_ping(p: usize, v: f32) = scr_rec::lp_set_ping;
    fn lp_set_slot(p: usize, v: u64) = scr_rec::lp_set_slot;
    fn lp_set_color(p: usize, v: u64) = scr_rec::lp_set_color;
    fn lp_set_team(p: usize, v: u64) = scr_rec::lp_set_team;
    fn lp_set_citizens(p: usize, v: u64) = scr_rec::lp_set_citizens;
    fn lp_set_transfer(p: usize, v: u64) = scr_rec::lp_set_transfer;
    fn lp_set_is_local(p: usize, v: bool) = scr_rec::lp_set_is_local;
    fn lp_set_is_ready(p: usize, v: bool) = scr_rec::lp_set_is_ready;
    fn lp_set_b36(p: usize, v: bool) = scr_rec::lp_set_b36;
    fn lp_set_engine(p: usize, v: u64) = scr_rec::lp_set_engine;
    fn lo_load_type(o: usize) -> i64 = scr_rec::lo_load_type;
    fn lo_map_size(o: usize) -> i64 = scr_rec::lo_map_size;
    fn lo_resources(o: usize) -> i64 = scr_rec::lo_resources;
    fn lo_epoch_start(o: usize) -> i64 = scr_rec::lo_epoch_start;
    fn lo_epoch_end(o: usize) -> i64 = scr_rec::lo_epoch_end;
    fn lo_unit_limit(o: usize) -> i64 = scr_rec::lo_unit_limit;
    fn lo_wonders(o: usize) -> i64 = scr_rec::lo_wonders;
    fn lo_variant(o: usize) -> i64 = scr_rec::lo_variant;
    fn lo_difficulty(o: usize) -> i64 = scr_rec::lo_difficulty;
    fn lo_speed(o: usize) -> i64 = scr_rec::lo_speed;
    fn lo_multiplayer(o: usize) -> bool = scr_rec::lo_multiplayer;
    fn lo_record_games(o: usize) -> bool = scr_rec::lo_record_games;
    fn lo_custom_civs(o: usize) -> bool = scr_rec::lo_custom_civs;
    fn lo_reveal_map(o: usize) -> bool = scr_rec::lo_reveal_map;
    fn lo_lock_teams(o: usize) -> bool = scr_rec::lo_lock_teams;
    fn lo_lock_speed(o: usize) -> bool = scr_rec::lo_lock_speed;
    fn lo_cheat_codes(o: usize) -> bool = scr_rec::lo_cheat_codes;
    fn lo_victory(o: usize) -> bool = scr_rec::lo_victory;
    fn lobby_set_option(option: u32, value: i64) = crate::screens::lobby_form_ffi::ee_screens_lobby_set_option;
    fn send_full_options() = es_direct::send_full_options;
    fn lobby_boot_delete() = fs_direct::lobby_boot_delete;
    fn lobby_boot_clear() = es_direct::lobby_boot_clear;
    fn world_lobby_single() = scr_rec::world_lobby_single;
    fn lobby_player_set_name(slot: u32, name: EeScreensShimText) = es_direct::lobby_player_set_name;
    fn ll_open_lobby(file: EeScreensShimText, directory: EeScreensShimText) -> i64 = ui15a_direct::ll_open_lobby;
    fn lobby_file() -> usize = es_direct::lobby_file;
    fn ll_check_clear() = es_direct::ll_check_clear;
    fn ll_open_check(file: EeScreensShimText, directory: EeScreensShimText) -> i64 = ui15a_direct::ll_open_check;
    fn ll_check_file() -> usize = es_direct::ll_check_file;
    fn ll_options_from_header(header: usize) = ui15a_direct::ll_options_from_header;
    fn ll_missing_clear() = persist_save::ll_missing_clear;
    fn ll_check_start(header: usize) -> bool = ui15a_direct::ll_check_start;
    fn ll_current_from_game() = ui15a_direct::ll_current_from_game;
    fn ll_current_load_type(load_type: u32) = ui15a_direct::ll_current_load_type;
    fn ll_check_load(header: usize) -> bool = ui15a_direct::ll_check_load;
    fn lobby_missing_clear() = str_direct::lobby_missing_clear;
    fn le_map_display(options: usize, out: EeScreensShimOut) = es_direct::le_map_display;
    fn ll_missing_count() -> u32 = persist_save::ll_missing_count;
    fn lobby_missing_add(index: u32) = persist_save::lobby_missing_add;
    // EEScreens.cpp's post-game summary (post_game_calls.rs)
    fn pgs_records() -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pgs_records;
    fn pgs_start_time() -> i32 = crate::gamecpp::stats_history::ee_screenscpp_pgs_start_time;
    fn pgs_end_time() -> i32 = crate::gamecpp::stats_history::ee_screenscpp_pgs_end_time;
    fn pgs_current_record() -> i32 = crate::gamecpp::stats_history::ee_screenscpp_pgs_current_record;
    fn pgs_tile_count() -> i32 = crate::gamecpp::stats_history::ee_screenscpp_pgs_tile_count;
    fn pgs_victory_enabled() -> bool = crate::gamecpp::stats_history::ee_screenscpp_pgs_victory_enabled;
    fn pgs_is_scenario() -> bool = crate::gamecpp::stats_history::ee_screenscpp_pgs_is_scenario;
    fn pgs_is_campaign() -> bool = crate::gamecpp::stats_history::ee_screenscpp_pgs_is_campaign;
    fn pgs_current_slot() -> u8 = crate::gamecpp::stats_history::ee_screenscpp_pgs_current_slot;
    fn pgs_level(index: u32) -> u32 = scr_rec::pgs_level;
    fn pr_red(record: u32) -> f32 = crate::gamecpp::stats_history::ee_screenscpp_pr_red;
    fn pr_green(record: u32) -> f32 = crate::gamecpp::stats_history::ee_screenscpp_pr_green;
    fn pr_blue(record: u32) -> f32 = crate::gamecpp::stats_history::ee_screenscpp_pr_blue;
    fn pr_result(record: u32) -> i32 = crate::gamecpp::stats_history::ee_screenscpp_pr_result;
    fn pr_team(record: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_team;
    fn pr_end_time(record: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_end_time;
    fn pr_resource(record: u32, index: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_resource;
    fn pr_score(record: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_score;
    fn pr_economy_score(record: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_economy_score;
    fn pr_epoch_score(record: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_epoch_score;
    fn pr_military_score(record: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_military_score;
    fn pr_tech_score(record: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_tech_score;
    fn pr_slot(record: u32) -> u8 = crate::gamecpp::stats_history::ee_screenscpp_pr_slot;
    fn pr_human(record: u32) -> bool = crate::gamecpp::stats_history::ee_screenscpp_pr_human;
    fn pr_value(record: u32, series: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_value;
    fn pr_last_value(record: u32, series: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_last_value;
    fn pr_increases(record: u32, series: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_increases;
    fn pr_series_load(record: u32, series: u32) = crate::gamecpp::stats_history::ee_screenscpp_pr_series_load;
    fn pr_series_count() -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_series_count;
    fn pr_series_time(index: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_series_time;
    fn pr_series_value(index: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_series_value;
    fn pgs_graph_add_series(form: usize, pairs: usize, count: u32, series: u32, record: u32) = scr_direct::pgs_graph_add_series;
    fn pgs_window_width(form: usize) -> u32 = ui15a_direct::pgs_window_width;
    fn pgs_window_height(form: usize) -> u32 = ui15a_direct::pgs_window_height;
    // EEScreens.cpp's dispatcher chain (screens_calls.rs)
    fn sc_hk_update_selection() = es_direct::sc_hk_update_selection;
    fn sc_hk_reset_saved() = ui15a_direct::sc_hk_reset_saved;
    fn sc_hk_group_button(form: usize, control: u32) = scr_direct::sc_hk_group_button;
    fn sc_ch_mouse_inside(form: usize) -> bool = scr_direct::sc_ch_mouse_inside;
    fn sc_cl_unpause() = cpp_direct::sc_cl_unpause;
    fn sc_mg_clear_gate_ghosts(form: usize) = uit_direct::sc_mg_clear_gate_ghosts;
    fn sc_mg_set_ui_state(form: usize, state: i32) = ui15a_direct::sc_mg_set_ui_state;
    fn sc_mg_pointer(pointer: i32) = uit_direct::mouse_set_pointer;
    fn sc_mg_show_dialog() -> u32 = cpp_direct::sc_mg_show_dialog;
    fn sc_mg_entity_group(form: usize, group: u32) = ui15a_direct::sc_mg_entity_group;
    fn sc_mg_set_hidden_mode(mode: u32) = es_direct::sc_mg_set_hidden_mode;
    fn sc_units_first() -> usize = es_direct::sc_units_first;
    fn sc_unit_next(unit: usize) -> usize = ui15a_direct::sc_unit_next;
    fn sc_unit_complex(unit: usize) -> usize = uit_direct::mg_unit_complex;
    fn sc_complex_can_be_hidden(complex: usize) -> bool = scr_rec::sc_complex_can_be_hidden;
    fn sc_complex_mark_moved(complex: usize) = scr_rec::sc_complex_mark_moved;
    fn sc_mg_set_camera_mode(mode: u32) = scr_rec::sc_mg_set_camera_mode;
    fn sc_mg_zoom_style() = scr_rec::sc_mg_zoom_style;
    fn sc_cam_freeze(frozen: bool) = scr_rec::sc_cam_freeze;
    fn sc_mouse_entity_clear() = es_direct::sc_mouse_entity_clear;
    fn sc_mouse_entity_load(axis: u32) = ui15a_direct::sc_mouse_entity_load;
    fn sc_mouse_entity_present() -> bool = es_direct::sc_mouse_entity_present;
    fn sc_mouse_entity_value() -> i64 = ui15a_direct::sc_mouse_entity_value;
    fn sc_mouse_entity_normalized() -> i64 = ui15a_direct::sc_mouse_entity_normalized;
    fn sc_cam_revolve(x: f32, y: f32) = scr_rec::sc_cam_revolve;
    fn sc_cam_rotate(x: f32, y: f32) = scr_rec::sc_cam_rotate;
    fn sc_cam_scroll(x: f32, y: f32) = scr_rec::sc_cam_scroll;
    fn sc_cam_reset_zoom() = scr_rec::sc_cam_reset_zoom;
    fn sc_cam_changed() = scr_rec::sc_cam_changed;
    fn sc_cam_set_zoom(zoom: f32) = scr_rec::sc_cam_set_zoom;
    fn sc_cam_cos(angle: f32) -> f32 = ee_base::math::ffi::ee_ge_um_cos;
    fn sc_ds_button_number(form: usize, control: u32) -> u32 = scr_direct::sc_ds_button_number;
    fn sc_ds_label_number(form: usize, control: u32) -> u32 = scr_direct::sc_ds_label_number;
    fn sc_pgs_set_page(page: i32) = scr_rec::sc_pgs_set_page;
    fn sc_pgs_set_r(index: u32, value: f32) = es_direct::sc_pgs_set_r;
    fn sc_pgs_apply_r(form: usize, control: u32) = scr_direct::sc_pgs_apply_r;
    fn sc_pgs_new_manager(form: usize) = scr_direct::pgs_new_manager;
    fn sc_pgs_is_bitmap(form: usize, control: u32) -> bool = obj_direct::sc_pgs_is_bitmap;
    fn sc_pgs_protocol() = ui15a_direct::sc_pgs_protocol;
    fn sc_preferences_save() -> i32 = cpp_direct::sc_preferences_save;
    fn sc_pdcs_fill(form: usize, control: u32) = scr_direct::sc_pdcs_fill;
    // (the shim sweep: Rust called directly, by its symbol)
    fn world_pause(pause: bool) -> i32 = crate::gamecpp::world::ee_gamecpp_world_pause;
    fn sc_pdcs_control(index: u32) -> usize = scr_direct::sc_pdcs_control;
    fn sc_pdcs_clear_stats() = ui15a_direct::sc_pdcs_clear_stats;
    fn sc_pdcs_set_upgrades() = civ_direct2::sc_pdcs_set_upgrades;
    fn sc_pdcs_hide_label() = scr_direct::sc_pdcs_hide_label;
    fn sc_pdcs_reset() = ui15a_direct::sc_pdcs_reset;
    fn sc_dsu_clear() = es_direct::sc_dsu_clear;
    fn sc_dsu_unit_clear() = es_direct::sc_dsu_unit_clear;
    fn sc_dsu_first_selected() -> bool = es_direct::sc_dsu_first_selected;
    fn sc_dsu_has_complex() -> bool = es_direct::sc_dsu_has_complex;
    fn sc_dsu_sound1() = es_direct::sc_dsu_sound1;
    fn sc_dsu_sound2() = es_direct::sc_dsu_sound2;
    fn sc_dsu_sound3() = es_direct::sc_dsu_sound3;
    fn sc_dsu_sound4() = es_direct::sc_dsu_sound4;
    fn sc_dsu_sound5() = es_direct::sc_dsu_sound5;
    fn sc_dsu_sound6() = es_direct::sc_dsu_sound6;
    fn sc_dsu_sound7() = ui15a_direct::sc_dsu_sound7;
    fn sc_dsu_sound8() = ui15a_direct::sc_dsu_sound8;
    fn sc_dsu_sound9() = ui15a_direct::sc_dsu_sound9;
    fn sc_dsu_sound10() = ui15a_direct::sc_dsu_sound10;
    fn sc_dsu_has_sound() -> bool = es_direct::sc_dsu_has_sound;
    fn sc_dsu_volume(volume: f32) = ui15a_direct::sc_dsu_volume;
    fn sc_ce_is_edit(form: usize, control: u32) -> bool = scr_direct::sc_ce_is_edit;
    fn sc_ce_is_label(form: usize, control: u32) -> bool = scr_direct::sc_ce_is_label;
    fn sc_ce_is_list(form: usize, control: u32) -> bool = obj_direct::sc_ce_is_list;
    fn sc_ce_is_combo(form: usize, control: u32) -> bool = obj_direct::sc_ce_is_combo;
    fn sc_won_net_clear() = es_direct::sc_won_net_clear;
    fn sc_won_net_delete(won: usize) = cpp_direct::sc_won_net_delete;
    fn sc_send_player_information(a: u32, b: u32, value: i32) = es_direct::sc_send_player_information;
    fn sc_send_game_option(option: i32, value: i32) = es_direct::sc_send_game_option;
    fn sc_send_start_loading(flag: u8, time: i32) = es_direct::sc_send_start_loading;
    fn sc_game_state_multiplayer(multiplayer: bool) = scr_rec::sc_game_state_multiplayer;
    // EEScreens.cpp's texts (texts_calls.rs)
    fn tp_player(text: EeScreensShimText) = es_direct::tp_player;
    fn tp_rasterizer_setting(text: EeScreensShimText) = es_direct::tp_rasterizer_setting;
    fn tp_audio_device(text: EeScreensShimText) = es_direct::tp_audio_device;
    fn tp_campaign_built_in(text: EeScreensShimText) -> u32 = es_direct::tp_campaign_built_in;
    fn tp_message_none_found(text: EeScreensShimText) = scr_direct::tp_message_none_found;
    fn tp_message_close_campaign(text: EeScreensShimText) = scr_direct::tp_message_close_campaign;
    fn tp_cs_scenario_name(text: EeScreensShimText) = es_direct::tp_cs_scenario_name;
    fn tp_question(form: usize, text: EeScreensShimText) = scr_direct::tp_question;
    fn tp_message(text: EeScreensShimText, close: bool) = scr_direct::tp_message;
    fn tp_mg_chat_log(text: EeScreensShimText) = es_direct::tp_mg_chat_log;
    fn tp_ch_chat(text: EeScreensShimText) = es_direct::tp_ch_chat;
    fn tp_cl_append(text: EeScreensShimText) = scr_direct::tp_cl_append;
    fn tp_campaign_name(text: EeScreensShimText) = es_direct::tp_campaign_name;
    fn tp_campaign_description(text: EeScreensShimText) = es_direct::tp_campaign_description;
    fn tp_campaign_first(text: EeScreensShimText) = es_direct::tp_campaign_first;
    fn tp_load_saved_name(text: EeScreensShimText) = es_direct::tp_load_saved_name;
    fn tp_load_scenario_name(text: EeScreensShimText) = es_direct::tp_load_scenario_name;
    fn tp_question_delete(form: usize, control: u32, text: EeScreensShimText) = scr_direct::tp_question_delete;
    fn tp_save_message(text: EeScreensShimText) = es_direct::tp_save_message;
    fn tp_save_action(name: EeScreensShimText, description: EeScreensShimText) = ui15a_direct::tp_save_action;
    fn tp_save_question(post: u32, text: EeScreensShimText) = scr_direct::tp_save_question;
    fn tp_le_map_type(text: EeScreensShimText) = es_direct::tp_le_map_type;
    fn tp_le_send_map_type(value: u32, text: EeScreensShimText) = es_direct::tp_le_send_map_type;
    fn tp_le_chat(text: EeScreensShimText) = es_direct::tp_le_chat;
    fn tp_le_boot_question(text: EeScreensShimText) = scr_direct::tp_le_boot_question;
    fn tp_ui_manager() -> usize = es_direct::tp_ui_manager;
    fn tp_go_question(manager: usize, yes: u32, text: EeScreensShimText) = scr_direct::tp_go_question;
    fn tp_pgs_bar(form: usize, control: u32, text: EeScreensShimText) = scr_direct::tp_pgs_bar;
    fn tp_csel_form() = scr_direct::tp_csel_form;
    fn tp_pgs_campaign_get() = es_direct::tp_pgs_campaign_get;
    fn tp_pgs_file_name(text: EeScreensShimText) = str_direct::tp_pgs_file_name;
    fn tp_pgs_error_clear() = str_direct::tp_pgs_error_clear;
    fn tp_pgs_campaign_load() -> u32 = ui15a_direct::tp_pgs_campaign_load;
    fn tp_pgs_campaign_name(text: EeScreensShimText) = es_direct::tp_pgs_campaign_name;
    fn tp_pdcs_label(text: EeScreensShimText) = scr_direct::tp_pdcs_label;
    fn tp_ce_question(manager: usize, form: usize, index: u32, text: EeScreensShimText) = scr_direct::tp_ce_question;
    fn tp_ce_lines_clear() = str_direct::tp_ce_lines_clear;
    fn tp_ce_lines_add(text: EeScreensShimText) = str_direct::tp_ce_lines_add;
    fn tp_ce_lines_append(form: usize, control: u32) = str_direct::tp_ce_lines_append;
    fn tp_ce_bg_equals(form: usize, index: u32, text: EeScreensShimText) -> bool = scr_direct::tp_ce_bg_equals;
    fn tt_pdcs_civ_name_id(index: u32) -> u32 = ui15a_direct::tt_pdcs_civ_name_id;
    fn tt_pdcs_civ_file(index: u32, out: EeScreensShimOut) = ui15a_direct::tt_pdcs_civ_file;
    fn tt_spec_installed_directory(spec: usize) = es_direct::tt_spec_installed_directory;
    fn tt_spec_fopen_read(spec: usize) -> i32 = fs_direct::tt_spec_fopen_read;
    fn tt_spec_scan_server(spec: usize) = ui15a_direct::tt_spec_scan_server;
    fn tt_server_host(out: EeScreensShimOut) = es_direct::tt_server_host;
    fn tt_server_port(out: EeScreensShimOut) = es_direct::tt_server_port;
    fn tt_cf_files_clear() = str_direct::tt_cf_files_clear;
    fn tt_cf_path_new() = fs_direct::tt_cf_path_new;
    fn tt_cf_directory_reset() = fs_direct::tt_cf_directory_reset;
    fn tt_cf_directory_volume() = fs_direct::tt_cf_directory_volume;
    fn tt_cf_directory_campaigns() = fs_direct::tt_cf_directory_campaigns;
    fn tt_cf_path_add() = fs_direct::tt_cf_path_add;
    fn tt_cf_list_campaigns() = str_direct::tt_cf_list_campaigns;
    fn tt_cf_path_dereference() = fs_direct::tt_cf_path_dereference;
    fn tt_lines_count() -> u32 = str_direct::tt_lines_count;
    fn tt_line(index: u32, out: EeScreensShimOut) = str_direct::tt_line;
    fn tt_list_clear() = ui15a_direct::tt_list_clear;
    fn tt_adapters_protocol_clear() = es_direct::tt_adapters_protocol_clear;
    fn tt_adapters_protocol() = ui15a_direct::tt_adapters_protocol;
    fn tt_adapters_has_protocol() -> bool = es_direct::tt_adapters_has_protocol;
    fn tt_adapters_enumerate() = ui15a_direct::tt_adapters_enumerate;
    fn tt_list_count() -> u32 = ui15a_direct::tt_list_count;
    fn tt_list_item(index: u32, out: EeScreensShimOut) = ui15a_direct::tt_list_item;
    fn tt_output_devices() -> u32 = es_direct::tt_output_devices;
    fn tt_output_device(index: u32, out: EeScreensShimOut) = es_direct::tt_output_device;
    fn tt_cs_scenarios() = ui15a_direct::tt_cs_scenarios;
    fn tt_cs_progress_new() = fs_direct::tt_cs_progress_new;
    fn tt_cs_progress_load() -> i64 = ui15a_direct::tt_cs_progress_load;
    fn tt_cs_progress_completed() = ui15a_direct::tt_cs_progress_completed;
    fn tt_cs_progress_delete() = fs_direct::tt_cs_progress_delete;
    fn tt_cs_progress_format() = str_direct::tt_cs_progress_format;
    fn tt_cs_progress_print(a: u32, b: u32) = str_direct::tt_cs_progress_print;
    fn tt_text_out(out: EeScreensShimOut) = str_direct::tt_text_out;
    fn tt_generator_display(index: u32, out: EeScreensShimOut) = es_direct::tt_generator_display;
    fn tt_generator_name(index: u32, out: EeScreensShimOut) = es_direct::tt_generator_name;
    fn tt_engine_ai(choice: u64) -> usize = crate::cp_engine::engine_by_choice_addr;
    fn tt_engine_ai_name(ai: usize, out: EeScreensShimOut) = ui15a_direct::tt_engine_ai_name;
    // EEScreens.cpp's root calls (screens_calls.rs)
    fn rc_resize_menu() = es_direct::rc_resize_menu;
    fn rc_srand_time() = es_direct::rc_srand_time;
    fn rc_rand() -> u32 = es_direct::rc_rand;
    fn rc_ui_music_volume(volume: f32) = scr_direct::rc_ui_music_volume;
    fn rc_music_start() = cpp_direct::rc_music_start;
    fn rc_music_stop() = cpp_direct::rc_music_stop;
    fn rc_mouse_sensitivity(value: f32) = cpp_direct::rc_mouse_sensitivity;
    fn rc_left_handed(left: bool) = ee_ui::lle_manager::ee_ui_manager_set_mouse_left_handed;
    fn rc_apply_port() = crate::gamecpp::preferences::apply_port_g_prefs;
    fn rc_mip_filter(mode: u32) = es_direct::rc_mip_filter;
    fn rc_texture_resolution(value: i32) = cpp_direct::rc_texture_resolution;
    fn rc_ambient(enabled: bool) = crate::gamecpp::ambient_io::game_set_enabled;
    fn rc_display_rasterizers() -> u32 = es_direct::rc_display_rasterizers;
    fn rc_display_screens(rasterizer: u32) -> u32 = es_direct::rc_display_screens;
    fn rc_external_lobby() = crate::won_glue::entry::start_external_lobby;
    fn rc_delete_editor(manager: usize) = crate::screens::ui_manager_calls::ffi::ee_screens_um_delete_editor;
    fn rc_create_editor(manager: usize) = crate::screens::ui_manager_calls::ffi::ee_screens_um_create_editor;
    fn rc_start_editor(manager: usize) = ui15a_direct::rc_start_editor;
    fn rc_forget_main_form() = es_direct::rc_forget_main_form;
    fn rc_show_single_player() = cpp_direct::rc_show_single_player;
    fn rc_campaign_all_open(open: bool) = es_direct::rc_campaign_all_open;
    fn rc_save_send() = es_direct::rc_save_send;
    fn rc_save_post() = es_direct::rc_save_post;
    fn rc_open_saved_main_form() = es_direct::rc_open_saved_main_form;
    fn rc_si_get_scenario() -> u32 = es_direct::rc_si_get_scenario;
    fn rc_si_post_load() = ui15a_direct::rc_si_post_load;
    fn rc_campaign_update_checksum() = es_direct::rc_campaign_update_checksum;
    fn rc_le_bitmap_on(form: usize, control: u32) = scr_direct::rc_le_bitmap_on;
    fn rc_le_bitmap_off(form: usize, control: u32) = scr_direct::rc_le_bitmap_off;
    fn rc_le_ping(form: usize, control: u32, ping: f32) = scr_direct::rc_le_ping;
    fn rc_le_disconnect() = es_direct::rc_le_disconnect;
    fn rc_le_save_last_options() = crate::gamecpp::preferences::set_last_lobby_options;
    fn rc_le_start_ping() = es_direct::rc_le_start_ping;
    fn rc_le_rule(which: u32, arg: u32) -> u32 = lobby_form::le_rule;
    fn rc_go_request_pause() = es_direct::rc_go_request_pause;
    fn rc_go_exit() = cpp_direct::rc_go_exit;
    // EEUIFMainGame.cpp's host whole (main_form_calls.rs)
    fn mf_gate_direction(rec: usize) -> i64 = uit_direct::mf_gate_direction;
    fn mf_set_gate_direction(rec: usize, value: i64) = uit_direct::mf_set_gate_direction;
    fn mf_wall_state(rec: usize) -> i64 = uit_direct::mf_wall_state;
    fn mf_set_wall_state(rec: usize, value: i64) = uit_direct::mf_set_wall_state;
    fn mf_tooltip_shadow(rec: usize) -> bool = tk_direct::mf_tooltip_shadow;
    fn mf_set_tooltip_shadow(rec: usize, value: bool) = tk_direct::mf_set_tooltip_shadow;
    fn mf_build_tech(rec: usize) -> i64 = uit_direct::mf_build_tech;
    fn mf_set_build_tech(rec: usize, value: i64) = ui14a_direct::mf_set_build_tech;
    fn mf_log_line(rec: usize, index: i64) = ui15a_direct::mf_log_line;
    fn mf_poll(rec: usize) -> i64 = ui14a_direct::mf_poll;
    fn mf_scroll(rec: usize) = ui14a_direct::mf_scroll;
    fn mf_tile_x(x: i64) = obj_direct::mf_tile_x;
    fn mf_tile_y(y: i64) = obj_direct::mf_tile_y;
    fn mf_find_gate_wall(direction: EeScreensShimLongOut) -> bool = ui15a_direct::mf_find_gate_wall;
    fn mf_clear_ghosts() = cpp_direct::world_clear_ghosts;
    fn mf_tiles_clear() = ui15a_direct::mf_tiles_clear;
    fn mf_tiles_add() = ui15a_direct::mf_tiles_add;
    fn mf_preview_wall_call(rec: usize) = ui15a_direct::mf_preview_wall_call;
    fn mf_preview_wall_form(rec: usize) = ui15a_direct::mf_preview_wall_form;
    fn mf_preview_placement_mouse() = ui15a_direct::mf_preview_placement_mouse;
    fn mf_population() -> i64 = ui14a_direct::mf_population;
    fn mf_population_limit() -> i64 = ui15a_direct::mf_population_limit;
    fn mf_num_teams() -> i64 = crate::gamecpp::teams::ee_screenscpp_mf_num_teams;
    fn mf_label_player_color(rec: usize, control: i64, player: i64) = ui15a_direct::mf_label_player_color;
    fn mf_wonder_format() = str_direct::mf_wonder_format;
    fn mf_wonder_print(rec: usize, player: i64, time: i64) = ui15a_direct::mf_wonder_print;
    fn mf_text_time(rec: usize) = ui15a_direct::mf_text_time;
    fn mf_comms_paused() -> bool = ui14a_direct::mf_comms_paused;
    fn mf_has_teams() -> bool = crate::gamecpp::teams::ee_screenscpp_mf_has_teams;
    fn mf_pause_text(rec: usize, value: i64) = ui14a_direct::mf_pause_text;
    fn mf_lag_status() -> i64 = uit_world::mf_lag_status;
    fn mf_lag_color(rec: usize, control: i64, player: i64) = ui15a_direct::mf_lag_color;
    fn mf_has_instructions() -> bool = ui15a_direct::mf_has_instructions;
    fn mf_update_cursor(rec: usize) = ui14a_direct::mf_update_cursor;
    fn mf_info_duration(rec: usize) -> i64 = uit_direct::mf_info_duration;
    fn mf_chat_top(rec: usize, value: i64) = ui14a_direct::mf_chat_top;
    fn mf_hide_messages(rec: usize) = ui14a_direct::mf_hide_messages;
    fn mf_create_error_lock(rec: usize) = ui15a_direct::mf_create_error_lock;
    fn mf_create_group(rec: usize, index: i64) = ui14a_direct::mf_create_group;
    fn mf_new_unit_hack(rec: usize) = ui14a_direct::mf_new_unit_hack;
    fn mf_wall_terminate(rec: usize) = uit_direct::mf_wall_terminate;
    fn mf_gate_terminate(rec: usize) = uit_direct::mf_gate_terminate;
    fn mf_node_load(rec: usize, technology: i64) = ui14a_direct::mf_node_load;
    fn mf_has_node(rec: usize) -> bool = uit_direct::mf_has_node;
    fn mf_node_class_exists(rec: usize) -> bool = uit_direct::mf_node_class_exists;
    fn mf_can_produce(rec: usize, technology: i64) -> i64 = ui14a_direct::mf_can_produce;
    fn mf_play_sound(sound: i64) = uit_sound::mf_play_sound;
    fn mf_chat_log_error(rec: usize) = tk_direct::mf_chat_log_error;
    fn mf_selected_count() -> i64 = uit_world::mf_selected_count;
    fn mf_node_calamity(rec: usize) -> i64 = uit_direct::mf_node_calamity;
    fn mf_calamity_load(rec: usize, calamity: i64) = ui15a_direct::mf_calamity_load;
    fn mf_has_calamity(rec: usize) -> bool = uit_direct::mf_has_calamity;
    fn mf_calamity_cast(rec: usize) = ui14a_direct::mf_calamity_cast;
    fn mf_user_paused() -> bool = uit_direct::mf_user_paused;
    fn mf_master_volume() = uit_sound::mf_master_volume;
    fn mf_mouse_position(x: f32, y: f32) = input_direct::mf_mouse_position;
    fn mf_fill_hack(rec: usize) = ui14a_direct::mf_fill_hack;
    fn mf_has_techs() -> bool = tech_direct::mf_has_techs;
    fn mf_text_epoch_title(rec: usize) = ui14a_direct::mf_text_epoch_title;
    fn mf_unit_info_background(rec: usize) = tk_direct::mf_unit_info_background;
    fn mf_media_old_load(rec: usize) = ui14a_direct::mf_media_old_load;
    fn mf_has_media_old(rec: usize) -> bool = uit_direct::mf_has_media_old;
    fn mf_player_media_id() -> i64 = tech_direct::mf_player_media_id;
    fn mf_using_carbon() -> bool = uit_direct::mf_using_carbon;
    fn mf_media_get(rec: usize, media: i64) = ui14a_direct::mf_media_get;
    fn mf_has_media(rec: usize) -> bool = uit_direct::mf_has_media;
    fn mf_bg_texture(rec: usize, background: i64, texture: i64) = ui15a_direct::mf_bg_texture;
    fn md_captured(rec: usize) -> bool = tk_direct::md_captured;
    fn md_point_reset() = obj_direct::md_point_reset;
    fn md_point(rec: usize, x: f32, y: f32) -> bool = ui15a_direct::md_point;
    fn md_point_x() -> f32 = obj_direct::md_point_x;
    fn md_point_y() -> f32 = obj_direct::md_point_y;
    fn md_point_z() -> f32 = obj_direct::md_point_z;
    fn md_point_xy(rec: usize, x: f32, y: f32, tile_x: EeScreensShimLongOut, tile_y: EeScreensShimLongOut) -> bool = ui15a_direct::md_point_xy;
    fn md_tile_seen(rec: usize) -> bool = ui15a_direct::md_tile_seen;
    fn md_pick(rec: usize, x: f32, y: f32) -> bool = tk_direct::md_pick;
    fn md_can_be_attacked(rec: usize) -> bool = ui14a_direct::md_can_be_attacked;
    fn md_has_picked(rec: usize) -> bool = uit_direct::md_has_picked;
    fn md_in_wonder_set(rec: usize) -> bool = ui14a_direct::md_in_wonder_set;
    fn md_damage(a: i64, b: i64) -> f32 = uit_direct::md_damage;
    fn md_is_caster(rec: usize) -> bool = uit_direct::md_is_caster;
    fn md_in_range_set(value: bool) = obj_direct::md_in_range_set;
    fn md_can_convert(rec: usize, unit: i64) -> bool = ui15a_direct::md_can_convert;
    fn md_in_range() -> bool = obj_direct::md_in_range;
    fn md_send_load_garrison(rec: usize) = ui14a_direct::md_send_load_garrison;
    fn md_send_unload(rec: usize, x: i64, y: i64) = ui14a_direct::md_send_unload;
    fn md_send_heal(rec: usize) = ui14a_direct::md_send_heal;
    fn md_send_convert(rec: usize, shielded: bool) = ui14a_direct::md_send_convert;
    fn md_send_rally(rec: usize, x: f32, y: f32, kind: i64, flag: i64) = ui14a_direct::md_send_rally;
    fn md_order_at_none(x: f32, y: f32) = uit_globals::md_order_at_none;
    fn md_order_at_picked(rec: usize, x: f32, y: f32) = ui15a_direct::md_order_at_picked;
    fn md_order_at_complex(rec: usize, x: f32, y: f32) = ui15a_direct::md_order_at_complex;
    fn md_calamity_effect(rec: usize, x: f32, y: f32, z: f32) = ui15a_direct::md_calamity_effect;
    fn md_preview(rec: usize) = ui15a_direct::md_preview;
    fn md_calamity_check(rec: usize, x: f32, y: f32) -> i64 = ui14a_direct::md_calamity_check;
    fn md_in_game_view(rec: usize, x: f32, y: f32) -> bool = ui14a_direct::md_in_game_view;
    fn md_entity_enabled(rec: usize, group: i64) -> bool = tk_direct::md_entity_enabled;
    fn md_set_entity_group(rec: usize, group: i64) = ui14a_direct::md_set_entity_group;
    fn md_gate_clear(rec: usize) = uit_direct::md_gate_clear;
    // EEUIShell.cpp's (shell_calls.rs)
    fn sh_files_clear() = str_direct::sh_files_clear;
    fn sh_files_list(path: usize, pattern: usize) = str_direct::sh_files_list;
    fn sh_files_count() -> u32 = str_direct::sh_files_count;
    fn sh_text_from_file(index: u32) = str_direct::sh_text_from_file;
    fn sh_text_trim4() = str_direct::sh_text_trim4;
    fn sh_combo_append_text(control: usize) = tk_direct::sh_combo_append_text;
    fn sh_numbered_format(id: i64) = str_direct::sh_numbered_format;
    fn sh_numbered_print(number: u32) = str_direct::sh_numbered_print;
    fn sh_radio_clear_down_checked(control: usize) = obj_direct::sh_radio_clear_down_checked;
    fn sh_radio_clear_up_checked(control: usize) = obj_direct::sh_radio_clear_up_checked;
    fn sh_radio_clear_down_unchecked(control: usize) = obj_direct::sh_radio_clear_down_unchecked;
    fn sh_radio_clear_up_unchecked(control: usize) = obj_direct::sh_radio_clear_up_unchecked;
    fn sh_form_list_selection(control: usize, id: i64, selection: EeScreensShimULongOut) -> i64 = obj_direct::sh_form_list_selection;
    fn sh_editor_player(selection: EeScreensShimULongOut) = ui15a_direct::sh_editor_player;
    fn sh_tech_tree_move(a: i32, b: i32, c: i32, flag: bool) = ui15a_direct::sh_tech_tree_move;
    fn sh_combo_list_selection(control: usize, selection: EeScreensShimULongOut) = obj_direct::sh_combo_list_selection;
    fn sh_bitmap_new() -> usize = obj_direct::bitmap_new;
    fn sh_bitmap_texture_form(bitmap: usize, texture: usize, control: usize) = obj_direct::sh_bitmap_texture_form;
    fn sh_bitmap_texture_global(bitmap: usize, texture: usize) = obj_direct::sh_bitmap_texture_global;
    fn sh_bitmap_coords(bitmap: usize, left: f32, top: f32, right: f32, bottom: f32) = obj_direct::sh_bitmap_coords;
    fn sh_texture_width(texture: usize) -> f32 = obj_direct::sh_texture_width;
    fn sh_texture_height(texture: usize) -> f32 = obj_direct::sh_texture_height;
    fn sh_has_user_interface() -> bool = uit_globals::sh_has_user_interface;
    fn sh_post_select_tab(tab: u8, page: i32) = ui14a_direct::sh_post_select_tab;
    fn sh_select_tab(control: usize, tab: u8, page: i32) = ui15a_direct::sh_select_tab;
    fn sh_list_current(control: usize, selection: EeScreensShimULongOut) -> i64 = obj_direct::sh_list_current;
    fn sh_form_control(control: usize, id: i64) -> usize = uit_direct::sh_form_control;
    fn sh_is_radio(control: usize) -> bool = obj_direct::sh_is_radio;
    fn sh_radio_checked(control: usize) -> bool = obj_direct::sh_radio_checked;
    fn sh_check_checked(control: usize) -> bool = obj_direct::sh_check_checked;
    fn sh_tech_name_id(technology: i64) -> i64 = tech_direct::sh_tech_name_id;
    fn sh_tech_class_name_id(technology: i64) -> i64 = tech_direct::sh_tech_class_name_id;
    fn sh_player_tree(selection: u32) -> usize = tech_direct::sh_player_tree;
    fn sh_tree_data_id(tree: usize, technology: i64) -> i64 = tech_direct::sh_tree_data_id;
    fn sh_tree_depends(tree: usize, technology: i64, on: i64) -> i64 = ui14a_direct::sh_tree_depends;
    fn sh_tree_set_obsoleted(tree: usize, technology: i64, obsoleted: bool) = ui14a_direct::sh_tree_set_obsoleted;
    fn sh_tree_epoch_reached(tree: usize, technology: i64) -> bool = ui14a_direct::sh_tree_epoch_reached;
    fn sh_tree_obsoleted(tree: usize, technology: i64) -> i64 = ui14a_direct::sh_tree_obsoleted;
    fn sh_tree_mark_player(tree: usize) = ui15a_direct::sh_tree_mark_player;
    fn sh_class_name_id(unit_class: i64) -> i64 = uit_direct::sh_class_name_id;
    fn sh_class_epoch(unit_class: i64) -> i64 = uit_direct::sh_class_epoch;
    fn sh_class_family(unit_class: i64) -> i64 = uit_direct::sh_class_family;
    fn sh_list_insert(control: usize, text: usize, index: i64) = ui15a_direct::sh_list_insert;
    fn sh_list_data(control: usize, index: i64, out: EeScreensShimOut) = obj_direct::sh_list_data;
    fn sh_unit_name_id(unit: usize) -> i64 = uit_direct::sh_unit_name_id;
    fn sh_unit_id(unit: usize) -> u32 = ui14a_direct::sh_unit_id;
    fn sh_ghost_count() -> u32 = uit_globals::sh_ghost_count;
    fn sh_ghosts_enter() = es_direct::ghosts_lock_enter;
    fn sh_ghosts_leave() = es_direct::ghosts_lock_leave;
    fn sh_ghost_turns(index: u32) -> bool = ui15a_direct::sh_ghost_turns;
    fn sh_tr_from_ghost(index: u32) = ui15a_direct::sh_tr_from_ghost;
    fn sh_tr_orient(angle: f32) = ui15a_direct::sh_tr_orient;
    fn sh_tr_to_ghost(index: u32) = ui15a_direct::sh_tr_to_ghost;
    fn sh_editor_selected_count(control: usize) -> u32 = ui15a_direct::sh_editor_selected_count;
    fn sh_editor_selected(control: usize, index: u32) -> usize = ui15a_direct::sh_editor_selected;
    fn sh_unit_has_complex(unit: usize) -> bool = uit_direct::sh_unit_has_complex;
    fn sh_unit_turns(unit: usize) -> bool = uit_direct::sh_unit_turns;
    fn sh_tr_from_unit(unit: usize) = ui15a_direct::sh_tr_from_unit;
    fn sh_tr_to_unit(unit: usize) = ui15a_direct::sh_tr_to_unit;
    fn sh_key_load(which: u32) -> i64 = ui15a_direct::sh_key_load;
    fn sh_key_just_pressed() -> bool = ui15a_direct::sh_key_just_pressed;
    fn sh_key_just_unpressed() -> bool = ui15a_direct::sh_key_just_unpressed;
    fn sh_key_value() -> i64 = ui15a_direct::sh_key_value;
    fn sh_screen_line(x: f32, y: f32) = ui15a_direct::sh_screen_line;
    fn sh_line_start_x() -> f32 = obj_direct::sh_line_start_x;
    fn sh_line_start_y() -> f32 = obj_direct::sh_line_start_y;
    fn sh_line_start_z() -> f32 = obj_direct::sh_line_start_z;
    fn sh_line_direction_x() -> f32 = obj_direct::sh_line_direction_x;
    fn sh_line_direction_y() -> f32 = obj_direct::sh_line_direction_y;
    fn sh_line_direction_z() -> f32 = obj_direct::sh_line_direction_z;
    fn sh_right_down(control: usize) -> bool = obj_direct::sh_right_down;
    fn sh_left_down(control: usize) -> bool = obj_direct::sh_left_down;
    fn sh_has_capture(control: usize) -> bool = obj_direct::sh_has_capture;
    fn sh_paint_area(paint: usize, left: i32, top: i32, right: i32, bottom: i32) -> i64 = ui14a_direct::sh_paint_area;
    fn sh_slider_max(control: usize, id: i64) -> i64 = obj_direct::sh_slider_max;
    fn sh_slider_current(control: usize, id: i64) -> u32 = obj_direct::sh_slider_current;
    fn sh_rasterizer(control: usize) -> usize = obj_direct::sh_rasterizer;
    fn sh_screen_index(control: usize) -> u32 = obj_direct::sh_screen_index;
    fn sh_copied_draw_rectangle(control: usize) -> usize = obj_direct::sh_copied_draw_rectangle;
    // EEUIEScenarioIntroEvents.cpp's (sci_calls.rs)
    fn sci_map(m: usize) -> usize = scr_rec::sci_map;
    fn sci_file(m: usize) -> usize = scr_rec::sci_file;
    fn sci_sound(m: usize) -> usize = scr_rec::sci_sound;
    fn sci_delete_map(m: usize) = form_managers::sci_delete_map;
    fn sci_delete_file(m: usize) = form_managers::sci_delete_file;
    fn sci_delete_sound(m: usize) = form_managers::sci_delete_sound;
    fn sci_map_null(m: usize) = scr_rec::sci_map_null;
    fn sci_file_null(m: usize) = scr_rec::sci_file_null;
    fn sci_sound_null(m: usize) = scr_rec::sci_sound_null;
    fn sci_form() -> usize = scr_direct::sci_form;
    fn sci_form_manager(form: usize) -> usize = scr_direct::sci_form_manager;
    fn sci_new() -> usize = form_managers::sci_new;
    fn sci_form_set_manager(form: usize, m: usize) = scr_direct::sci_form_set_manager;
    fn sci_map_name(m: usize, out: EeScreensShimOut) = form_managers::sci_map_name;
    fn sci_sound_name(m: usize, out: EeScreensShimOut) = form_managers::sci_sound_name;
    fn sci_file_name(m: usize, out: EeScreensShimOut) = scr_rec::sci_file_name;
    fn sci_open_map(m: usize, name: EeScreensShimText) -> i64 = form_managers::sci_open_map;
    fn sci_open_file(m: usize, name: EeScreensShimText) -> i64 = form_managers::sci_open_file;
    fn sci_find_file(m: usize, name: EeScreensShimText) -> i64 = scr_rec::sci_find_file;
    fn sci_open_sound(m: usize, name: EeScreensShimText) -> i64 = form_managers::sci_open_sound;
    fn sci_spec_from_map(m: usize, spec: usize) = scr_rec::sci_spec_from_map;
    fn sci_spec_from_file(m: usize, spec: usize) = scr_rec::sci_spec_from_file;
    fn sci_spec_from_sound(m: usize, spec: usize) = scr_rec::sci_spec_from_sound;
    fn sci_has_instructions(m: usize) -> bool = form_managers::sci_has_instructions;
    fn sci_has_hints(m: usize) -> bool = form_managers::sci_has_hints;
    fn sci_has_history(m: usize) -> bool = form_managers::sci_has_history;
    fn sci_main_form() -> usize = scr_direct::sci_main_form;
    fn sci_main_control(form: usize, control: u32) -> usize = scr_direct::sci_main_control;
    fn sci_set_info_blinking(form: usize, blinking: bool) = scr_rec::sci_set_info_blinking;
    fn sci_button_blinking(button: usize, blinking: bool) = obj_direct::sci_button_blinking;
    fn sci_button_shown(button: usize) = obj_direct::sci_button_shown;
    fn sci_button_hidden(button: usize) = obj_direct::sci_button_hidden;
    // EEUIBUpgrade.cpp's (upgrade_calls.rs)
    fn up_attribute(call: usize) -> i64 = uit_direct::up_attribute;
    fn up_set_attribute(call: usize, value: i64) = uit_direct::up_set_attribute;
    fn up_level(call: usize) -> i64 = uit_direct::up_level;
    fn up_set_level(call: usize, value: i64) = uit_direct::up_set_level;
    fn up_last_message(call: usize) -> i64 = uit_direct::up_last_message;
    fn up_set_last_message(call: usize, value: i64) = uit_direct::up_set_last_message;
    fn up_editor(call: usize) -> bool = uit_direct::up_editor;
    fn up_disabled(call: usize) -> bool = uit_direct::up_disabled;
    fn up_set_disabled(call: usize, value: bool) = uit_direct::up_set_disabled;
    fn up_editor_complex(call: usize) -> usize = ui15a_direct::up_editor_complex;
    fn up_step(call: usize, unit: usize) -> f32 = uit_direct::up_step;
    fn up_cost_factor(call: usize, unit: usize) -> f32 = uit_direct::up_cost_factor;
    fn up_unit_type(unit: usize) -> i64 = ui14a_direct::up_unit_type;
    fn up_class_exists(unit_type: i64) -> bool = ui14a_direct::up_class_exists;
    fn up_class_technology(unit_type: i64) -> i64 = ui14a_direct::up_class_technology;
    fn up_node(technology: i64) -> usize = tech_direct::up_node;
    fn up_text_cost(call: usize, node: usize, unit: usize, factor: f32) = ui14a_direct::up_text_cost;
    fn up_sound(which: u32) = uit_sound::up_sound;
    fn up_help_label(call: usize) -> usize = tk_direct::up_help_label;
    fn up_help_label_set(label: usize, call: usize) = tk_direct::up_help_label_set;
    fn up_bg_opacity(call: usize, opacity: f32) = obj_direct::up_bg_opacity;
    fn up_border_opacity(call: usize, opacity: f32) = tk_direct::up_border_opacity;
    fn up_bar_enabled(call: usize) -> bool = uit_direct::up_bar_enabled;
    fn up_bar_pressed(call: usize) -> bool = uit_direct::up_bar_pressed;
    fn up_has_capture(call: usize) -> bool = tk_direct::up_has_capture;
    fn up_inside_form_mouse(call: usize) -> bool = obj_direct::up_inside_form_mouse;
    fn up_inside_location(call: usize) -> bool = obj_direct::up_inside_location;
    fn up_icon_left(call: usize) -> f32 = obj_direct::up_icon_left;
    fn up_icon_top(call: usize) -> f32 = obj_direct::up_icon_top;
    fn up_icon_set_location(call: usize, x: f32, y: f32) = tk_direct::up_icon_set_location;
    // EEUIFMainGame.cpp's unit hack (unit_hack_calls.rs)
    fn uh_class_exists(index: i32) -> bool = uit_direct::uh_class_exists;
    fn uh_class_enabled(index: i32) -> bool = uit_direct::uh_class_enabled;
    fn uh_class_placeable(index: i32) -> bool = uit_direct::uh_class_placeable;
    fn uh_class_name(index: i32, name: EeScreensShimOut) = ui15a_direct::uh_class_name;
    fn uh_combo_append(form: usize, line: EeScreensShimText) = tk_direct::uh_combo_append;
    fn uh_combo_trigger(form: usize) -> usize = tk_direct::uh_combo_trigger;
    fn uh_combo_set_trigger(form: usize, event: usize) = tk_direct::uh_combo_set_trigger;
    fn uh_combo_select_first(form: usize) = tk_direct::uh_combo_select_first;
    fn event_reference(event: usize) = obj_direct::ref_reference;
    fn uh_combo_selection(form: usize, selection: EeScreensShimULongOut) = tk_direct::uh_combo_selection;
    fn uh_object_list_selection(form: usize, selection: EeScreensShimULongOut) -> i32 = obj_direct::uh_object_list_selection;
    fn uh_player_list_selection(form: usize, selection: EeScreensShimULongOut) -> i32 = obj_direct::uh_player_list_selection;
    fn uh_control_value() -> i32 = input_direct::uh_control_value;
    fn uh_send_place(unit_type: i32, x: f32, y: f32, flag: i32) = ui14a_direct::uh_send_place;
    fn uh_point(x: f32, y: f32) -> bool = ui15a_direct::uh_point;
    fn uh_point_x() -> f32 = obj_direct::uh_point_x;
    fn uh_point_y() -> f32 = obj_direct::uh_point_y;
    fn uh_point_reset() = obj_direct::uh_point_reset;
    // the improvement button's one-statement host ops (upgrade_ops.rs)
    fn upx_allowed(call: usize, a: i64, b: i64) -> i64 = uit_world::upx_allowed;
    fn upx_can_buy(call: usize, a: i64, b: i64) -> i64 = ui14a_direct::upx_can_buy;
    fn upx_editor_unit(call: usize, a: i64, b: i64) -> i64 = ui15a_direct::upx_editor_unit;
    fn upx_can_raise(call: usize, a: i64, b: i64) -> i64 = ui14a_direct::upx_can_raise;
    fn upx_maxed(call: usize, a: i64, b: i64) -> i64 = ui14a_direct::upx_maxed;
    fn upx_level(call: usize, a: i64, b: i64) -> i64 = ui14a_direct::upx_level;
    fn upx_text_name(call: usize, a: i64, b: i64) = ui15a_direct::upx_text_name;
    fn upx_text_gain(call: usize, a: i64, b: i64) = ui15a_direct::upx_text_gain;
    fn upx_text_string(call: usize, a: i64, b: i64) = ui14a_direct::upx_text_string;
    fn upx_out_append(call: usize, a: i64, b: i64) = str_direct::upx_out_append;
    fn upx_out_set(call: usize, a: i64, b: i64) = str_direct::upx_out_set;
    fn upx_out_bytes(call: usize, a: i64, b: i64) = str_direct::upx_out_bytes;
    fn upx_base_help(call: usize, a: i64, b: i64) = ctl_slots::upx_base_help;
    fn upx_upgrade(call: usize, a: i64, b: i64) = ui15a_direct::upx_upgrade;
    fn upx_out_length(call: usize, a: i64, b: i64) -> i64 = str_direct::upx_out_length;
    fn upx_refusal_interval(call: usize, a: i64, b: i64) -> i64 = uit_lobby::upx_refusal_interval;
    fn upx_time(call: usize, a: i64, b: i64) -> i64 = uit_globals::upx_time;
    fn upx_chat(call: usize, a: i64, b: i64) = tk_direct::upx_chat;
    fn upx_update_help(call: usize, a: i64, b: i64) = tk_direct::upx_update_help;
    fn upx_pressed(call: usize, a: i64, b: i64) -> i64 = tk_direct::upx_pressed;
    fn upx_base_button_up(call: usize, a: i64, b: i64) = ctl_slots::upx_base_button_up;
    fn upx_base_move(call: usize, a: i64, b: i64) -> i64 = ctl_slots::upx_base_move;
    fn upx_help_text(call: usize, a: i64, b: i64) = ctl_slots::upx_help_text;
    fn upx_contains(call: usize, a: i64, b: i64) -> i64 = obj_direct::upx_contains;
    fn upx_release_mouse(call: usize, a: i64, b: i64) = tk_direct::upx_release_mouse;
    fn upx_cost_differs(call: usize, a: i64, b: i64) -> i64 = tk_direct::upx_cost_differs;
    fn upx_cost_set(call: usize, a: i64, b: i64) = tk_direct::upx_cost_set;
    fn upx_dirty(call: usize, a: i64, b: i64) = obj_direct::upx_dirty;
    fn upx_border_thickness(call: usize, a: i64, b: i64) = tk_direct::upx_border_thickness;
    fn upx_bar_set_pressed(call: usize, a: i64, b: i64) = uit_direct::upx_bar_set_pressed;
    fn upx_bar_base_l_down(call: usize) -> i64 = ctl_slots::upx_bar_base_l_down;
    fn upx_bar_base_l_up(call: usize) -> i64 = ctl_slots::upx_bar_base_l_up;
    fn upx_bar_base_r_down(call: usize) -> i64 = ctl_slots::upx_bar_base_r_down;
    // the select control's ops (select_units_ops.rs; EEUICSelectUnits::RustOp until UI lane round 16)
    fn su_pick() -> usize = tk_direct::su_pick;
    fn su_lasso_type(ctl: usize, unit: usize, mode: i64) = ui15a_direct::su_lasso_type;
    fn su_unit_release(unit: usize) = obj_direct::su_unit_release;
    fn su_lasso_box(ctl: usize, left: f32, top: f32, right: f32, bottom: f32, mode: i64) = ui14a_direct::su_lasso_box;
    fn su_click(ctl: usize, mode: u32) = ui14a_direct::su_click;
    fn su_point_at(ctl: usize) = ui15a_direct::su_point_at;
    fn su_lasso_in_rect(ctl: usize, left: f32, top: f32, right: f32, bottom: f32, mode: i64) = ui14a_direct::su_lasso_in_rect;
    fn su_click_execute(ctl: usize, x: f32, y: f32) = ui14a_direct::su_click_execute;
    fn su_left_down(ctl: usize) -> i64 = ctl_slots::su_left_down;
    fn uh_class_count() -> i32 = ui14a_direct::uh_class_count;
    fn uh_class_category(index: i32) -> i32 = uit_direct::uh_class_category;
    fn uh_class_type(index: i32) -> i32 = uit_direct::uh_class_type;
    fn uh_combo_clear(form: usize) = tk_direct::uh_combo_clear;
    fn uh_tile(x: f32, y: f32) -> bool = ui14a_direct::uh_tile;
    fn uh_player_skipped(player: i32) -> bool = uit_world::uh_player_skipped;
    fn uh_local_player() -> i32 = ui14a_direct::uh_local_player;
    fn uh_send_load(unit_type: i32) = ui14a_direct::uh_send_load;
    fn uh_in_view(x: f32, y: f32) -> bool = obj_direct::uh_in_view;
    // EEUIFMainGame.cpp's cursor (cursor_calls.rs)
    fn cur_mouse_over(ctx: usize) -> usize = ui15a_direct::cur_mouse_over;
    fn cur_command_units(ctx: usize) -> usize = obj_direct::cur_command_units;
    fn cur_pick(ctx: usize, flags: u32) = tk_direct::cur_pick;
    fn cur_has_target(ctx: usize) -> bool = uit_direct::cur_has_target;
    fn cur_t_on_tile(ctx: usize) -> bool = uit_direct::cur_t_on_tile;
    fn cur_t_disabled(ctx: usize) -> bool = uit_direct::cur_t_disabled;
    fn cur_t_protected(ctx: usize) -> bool = ui14a_direct::cur_t_protected;
    fn cur_t_has_complex(ctx: usize) -> bool = ui14a_direct::cur_t_has_complex;
    fn cur_t_has_model(ctx: usize) -> bool = ui15a_direct::cur_t_has_model;
    fn cur_t_scale(ctx: usize) -> f32 = ui14a_direct::cur_t_scale;
    fn cur_t_default_point(ctx: usize, point: EeScreensShimF32Out) = ui15a_direct::cur_t_default_point;
    fn cur_t_place(ctx: usize, x: f32, y: f32, z: f32, aim: EeScreensShimF32Out) = ui15a_direct::cur_t_place;
    fn cur_t_tile_x(ctx: usize) -> i32 = ui14a_direct::cur_t_tile_x;
    fn cur_t_tile_y(ctx: usize) -> i32 = ui14a_direct::cur_t_tile_y;
    fn cur_t_tile_height(ctx: usize) -> f32 = ui14a_direct::cur_t_tile_height;
    fn cur_can_gather(ctx: usize, flags: u32) -> bool = ui15a_direct::cur_can_gather;
    fn cur_set_shielded(shielded: bool) = obj_direct::cur_set_shielded;
    fn cur_convert(ctx: usize, index: u32) -> bool = ui15a_direct::cur_convert;
    fn cur_shielded() -> bool = obj_direct::cur_shielded;
    fn cur_flags(ctx: usize) -> i32 = uit_direct::cur_flags;
    fn cur_in_view() -> bool = obj_direct::cur_in_view;
    fn cur_release(ctx: usize) = obj_direct::cur_release;
    fn cur_seen(ctx: usize) -> bool = ui15a_direct::cur_seen;
    fn cur_t_targetable(ctx: usize) -> bool = uit_direct::cur_t_targetable;
    fn cur_can_heal(ctx: usize) -> bool = ui15a_direct::cur_can_heal;
    fn cur_sel_air_base(ctx: usize, index: u32) -> bool = ui14a_direct::cur_sel_air_base;
    fn cur_sel_crusader(ctx: usize, index: u32) -> bool = ui14a_direct::cur_sel_crusader;
    fn cur_sel_priest(ctx: usize, index: u32) -> bool = ui14a_direct::cur_sel_priest;
    fn cur_sel_can_attack(ctx: usize, index: u32) -> bool = ui15a_direct::cur_sel_can_attack;
    fn cur_cargo_can_attack(ctx: usize, index: u32, cargo: u32) -> bool = ui15a_direct::cur_cargo_can_attack;
    // EEUIFError.cpp's (dialog_calls.rs)
    fn dlg_text_load(ids: u32) = str_direct::dlg_text_load;
    fn dlg_button_set_text(button: usize) = tk_direct::dlg_button_set_text;
    fn dlg_callback(index: u32) -> usize = crate::screens::dialog_inputs_ffi::ee_screens_dlg_callback;
    fn dlg_edit_text(edit: usize) -> usize = obj_direct::dlg_edit_text;
    fn dlg_data() -> usize = crate::screens::dialog_inputs_ffi::ee_screens_dlg_data;
    fn dlg_message_align(label: usize, alignment: u32) = obj_direct::dlg_message_align;
    fn dlg_message_text(label: usize) = tk_direct::dlg_message_text;
    fn dlg_rect_side(side: u32) -> f32 = uit_dialog::dlg_rect_side;
    fn dlg_set_callback(button: usize, callback: usize, data: usize) = tk_direct::dlg_set_callback;
    fn dlg_show_button(button: usize) = obj_direct::dlg_show_button;
    fn dlg_set_close(button: usize) = tk_direct::dlg_set_close;
    fn dlg_button_text_color(button: usize) = obj_direct::dlg_button_text_color;
    fn dlg_button_text_transparent(button: usize) = obj_direct::dlg_button_text_transparent;
    fn dlg_window_width() -> f32 = obj_direct::dlg_window_width;
    fn dlg_window_height() -> f32 = obj_direct::dlg_window_height;
    fn dlg_layout_reset() = uit_dialog::dlg_layout_reset;
    fn dlg_layout_left(v: f32) = uit_dialog::dlg_layout_left;
    fn dlg_layout_right(v: f32) = uit_dialog::dlg_layout_right;
    fn dlg_layout_top(v: f32) = uit_dialog::dlg_layout_top;
    fn dlg_layout_bottom(v: f32) = uit_dialog::dlg_layout_bottom;
    fn dlg_layout_calculate(width: f32, height: f32) = uit_dialog::dlg_layout_calculate;
    fn dlg_font16_height() -> f32 = tk_direct::dlg_font16_height;
    fn dlg_font_create(height: i32) = obj_direct::dlg_font_create;
    fn dlg_font_release() = obj_direct::dlg_font_release;
    fn dlg_button_font(button: usize) = obj_direct::dlg_button_font;
    fn dlg_new_label(dialog: usize) -> usize = obj_direct::dlg_new_label;
    fn dlg_new_edit(dialog: usize) -> usize = obj_direct::dlg_new_edit;
    fn dlg_new_button(dialog: usize, kind: u32, index: u32) -> usize = ui_make::dlg_new_button;
    fn dlg_edit_selected_color(edit: usize) = tk_direct::dlg_edit_selected_color;
    fn dlg_edit_bg_color(edit: usize) = tk_direct::dlg_edit_bg_color;
    fn dlg_edit_cursor_color(edit: usize) = tk_direct::dlg_edit_cursor_color;
    fn dlg_float(index: u32) -> f32 = obj_direct::dlg_float;
    fn dlg_box_set_layout(dialog: usize) = ui15a_direct::dlg_box_set_layout;
    fn dlg_new_background(dialog: usize) -> usize = ui_make::dlg_new_background;
    fn dlg_delete(control: usize) = tk_direct::dlg_delete;
    fn dlg_scale_background(background: usize) = ui15a_direct::dlg_scale_background;
    fn dlg_pressed(button: usize) -> bool = tk_direct::dlg_pressed;
    fn dlg_pressed_callback(button: usize) -> usize = tk_direct::dlg_pressed_callback;
    fn dlg_pressed_data(button: usize) -> usize = tk_direct::dlg_pressed_data;
    fn dlg_post_closed(dialog: usize, callback: usize, data: usize) = ui14a_direct::dlg_post_closed;
    // EEScreens.cpp's hot keys and selections (screens_more_calls.rs)
    fn hk_target_reset() = es_direct::hk_target_reset;
    fn hk_location_at() -> bool = ui15a_direct::hk_location_at;
    fn hk_tile_at(x: EeScreensShimLongOut, y: EeScreensShimLongOut) = ui15a_direct::hk_tile_at;
    fn hk_target_x() -> f32 = es_direct::hk_target_x;
    fn hk_target_y() -> f32 = es_direct::hk_target_y;
    fn hk_units_clear() = es_direct::hk_units_clear;
    fn hk_units_push(unit: u64) = es_direct::hk_units_push;
    fn sel_control(form: usize, control: u32) -> usize = scr_direct::sel_control;
    fn sel_list(control: usize, selection: EeScreensShimULongOut) -> i32 = scr_direct::sel_list;
    fn sel_combo(control: usize, selection: EeScreensShimULongOut) -> i32 = scr_direct::sel_combo;
    // EEScreens.cpp's chat log file (chat_log_ffi.rs)
    fn cl_read_ulong(file: usize, value: EeScreensShimULongOut) -> i32 = es_direct::cl_read_ulong;
    fn cl_read_string(file: usize) -> i32 = es_direct::cl_read_string;
    fn cl_read_colour(file: usize) -> i32 = es_direct::cl_read_colour;
    fn cl_string(text: EeScreensShimOut) = str_direct::cl_string;
    fn cl_red() -> f32 = es_direct::cl_red;
    fn cl_green() -> f32 = es_direct::cl_green;
    fn cl_blue() -> f32 = es_direct::cl_blue;
    fn cl_set_red(v: f32) = es_direct::cl_set_red;
    fn cl_set_green(v: f32) = es_direct::cl_set_green;
    fn cl_set_blue(v: f32) = es_direct::cl_set_blue;
    fn cl_write_ulong(file: usize, value: u32) -> i32 = es_direct::cl_write_ulong;
    fn cl_write_string(file: usize, text: EeScreensShimText) -> i32 = es_direct::cl_write_string;
    fn cl_write_colour(file: usize) -> i32 = es_direct::cl_write_colour;
    // EECivilizationBuilder.cpp's builder host whole and EECBUIListBox's list ops (civ_host.rs)
    fn cbh_form(id: u32) -> usize = civ_direct::cbh_form;
    fn cbh_control_by_id(form: usize, id: u32) -> usize = civ_direct::cbh_control_by_id;
    fn cbh_control(form: usize, index: u32) -> usize = civ_direct::cbh_control;
    fn cbh_as_edit(control: usize) -> usize = civ_direct::cbh_as_edit;
    fn cbh_as_label(control: usize) -> usize = civ_direct::cbh_as_label;
    fn cbh_as_file_list(control: usize) -> usize = scr_direct::cbh_as_file_list;
    fn cbh_as_list(control: usize) -> usize = scr_direct::cbh_as_list;
    fn cbh_edit_text(edit: usize, out: EeScreensShimOut) = civ_direct::cbh_edit_text;
    fn cbh_edit_set_text(edit: usize, text: EeScreensShimText) = civ_direct::cbh_edit_set_text;
    fn cbh_edit_select(edit: usize) = civ_direct::cbh_edit_select;
    fn cbh_edit_index(edit: usize) -> u32 = civ_direct::cbh_edit_index;
    fn cbh_form_set_tab_stop(form: usize, index: u32) = civ_direct::cbh_form_set_tab_stop;
    fn cbh_label_text(label: usize, out: EeScreensShimOut) = civ_direct::cbh_label_text;
    fn cbh_label_set_text(label: usize, text: EeScreensShimText) = civ_direct::cbh_label_set_text;
    fn cbh_label_set_number(label: usize, number: i32) = civ_direct::cbh_label_set_number;
    fn cbh_push(form: usize) -> i32 = civ_direct::cbh_push;
    fn cbh_close_form() -> i32 = civ_direct2::cbh_close_form;
    fn cbh_current_form() -> usize = civ_direct::cbh_current_form;
    fn cbh_path_new() = civ_direct2::cbh_path_new;
    fn cbh_spec_volume() = civ_direct2::cbh_spec_volume;
    fn cbh_spec_directory() = civ_direct2::cbh_spec_directory;
    fn cbh_path_add() = civ_direct2::cbh_path_add;
    fn cbh_fl_set_paths(list: usize) = civ_direct2::cbh_fl_set_paths;
    fn cbh_fl_add_extension(list: usize) = scr_direct::cbh_fl_add_extension;
    fn cbh_fl_create_entries(list: usize) = scr_direct::cbh_fl_create_entries;
    fn cbh_path_release() = civ_direct2::cbh_path_release;
    fn cbh_fl_selection(list: usize, index: EeScreensShimULongOut) -> i32 = scr_direct::cbh_fl_selection;
    fn cbh_fl_line(list: usize, line: u32, out: EeScreensShimOut) = scr_direct::cbh_fl_line;
    fn cbh_fl_delete(list: usize) -> i32 = scr_direct::cbh_fl_delete;
    fn cbh_screen_event(code: u32) -> usize = civ_direct2::cbh_screen_event;
    fn cbh_form_set_open_event(form: usize, event: usize) = civ_direct::cbh_form_set_open_event;
    fn cbh_form_set_close_event(form: usize, event: usize) = civ_direct::cbh_form_set_close_event;
    fn cbh_event_release(event: usize) = civ_direct2::cbh_event_release;
    fn cbh_form_id(form: usize) -> u32 = civ_direct::cbh_form_id;
    fn cbh_string_load(id: u32) -> i32 = str_direct::cbh_string_load;
    fn cbh_string_out(out: EeScreensShimOut) = str_direct::cbh_string_out;
    fn cbh_format_percent() = str_direct::cbh_format_percent;
    fn cbh_format_reserved() = str_direct::cbh_format_reserved;
    fn cbh_print_float(value: f32) = civ_direct2::cbh_print_float;
    fn cbh_print_text(text: EeScreensShimText) = civ_direct2::cbh_print_text;
    fn cbh_quote(text: EeScreensShimText, out: EeScreensShimOut) = civ_direct2::cbh_quote;
    fn cbh_civ_available(civ: usize) -> i32 = civ_direct::cbh_civ_available;
    fn cbh_civ_unchanged(civ: usize) -> i32 = civ_direct::cbh_civ_unchanged;
    fn cbh_civ_max(civ: usize) -> i32 = civ_direct::cbh_civ_max;
    fn cbh_civ_purchased_count(civ: usize) -> u32 = civ_direct::cbh_civ_purchased_count;
    fn cbh_civ_purchased(civ: usize, index: u32) -> u32 = civ_direct::cbh_civ_purchased;
    fn cbh_civ_name(civ: usize, out: EeScreensShimOut) = civ_direct2::cbh_civ_name;
    fn cbh_request_new(player: u8, name: EeScreensShimText, upgrades: EeScreensShimText) -> usize = civ_direct2::cbh_request_new;
    fn cbh_multiplayer() -> bool = civ_direct::cbh_multiplayer;
    fn cbh_send_server(message: usize) = civ_direct2::cbh_send_server;
    fn cbh_message_execute(message: usize) = civ_direct2::cbh_message_execute;
    fn cbh_message_release(message: usize) = civ_direct2::cbh_message_release;
    fn cbh_game_result() -> i32 = civ_direct::cbh_game_result;
    fn cbh_pause() -> i32 = civ_direct::cbh_pause;
    fn cbh_unpause() -> i32 = civ_direct::cbh_unpause;
    fn cbh_current_player() -> usize = civ_direct::cbh_current_player;
    fn cbh_player_civ(player: usize) -> usize = civ_direct::cbh_player_civ;
    fn cbh_player_id() -> u8 = civ_direct::cbh_player_id;
    fn cbh_civ_chosen() -> bool = civ_direct::cbh_civ_chosen;
    fn cbh_civ_locked() -> bool = civ_direct::cbh_civ_locked;
    fn cbh_set_civ_chosen(value: bool) = civ_direct::cbh_set_civ_chosen;
    fn cbh_set_civ_locked(value: bool) = civ_direct::cbh_set_civ_locked;
    fn cbh_free_camera() -> bool = civ_direct::cbh_free_camera;
    fn cbh_can_buy() -> bool = civ_direct::cbh_can_buy;
    fn cbh_campaign_name() -> bool = civ_direct2::cbh_campaign_name;
    fn cbh_custom_civs() -> bool = civ_direct::cbh_custom_civs;
    fn cbh_sound_load(name: EeScreensShimText) -> u32 = civ_direct::cbh_sound_load;
    fn cbh_sound_unload(sound: u32) = civ_direct::cbh_sound_unload;
    fn cbh_sound_play(sound: u32) = civ_direct::cbh_sound_play;
    fn cbh_message(text: EeScreensShimText) = civ_direct2::cbh_message;
    fn cbh_question(text: EeScreensShimText, form: usize, answer: u32) = civ_direct2::cbh_question;
    fn cbh_set_blink_flag(value: bool) = civ_direct2::cbh_set_blink_flag;
    fn cbh_main_builder_button(form: usize) -> usize = civ_direct2::cbh_main_builder_button;
    fn cbh_main_alert_button() -> usize = scr_direct::cbh_main_alert_button;
    fn cbh_main_game_form_id() -> u32 = civ_direct::cbh_main_game_form_id;
    fn cbh_button_blink(button: usize, value: bool) = scr_direct::cbh_button_blink;
    fn cbh_f_volume() = civ_direct2::cbh_f_volume;
    fn cbh_f_directory(text: EeScreensShimText) = civ_direct2::cbh_f_directory;
    fn cbh_f_name(text: EeScreensShimText) = civ_direct2::cbh_f_name;
    fn cbh_f_open_read() -> i32 = civ_direct2::cbh_f_open_read;
    fn cbh_f_open_write() -> i32 = civ_direct2::cbh_f_open_write;
    fn cbh_f_close() -> i32 = civ_direct2::cbh_f_close;
    fn cbh_f_delete() -> i32 = civ_direct2::cbh_f_delete;
    fn cbh_f_create() -> i32 = civ_direct2::cbh_f_create;
    fn cbh_f_write(bytes: EeScreensShimText) -> i32 = civ_direct2::cbh_f_write;
    fn cbh_f_file(out: EeScreensShimOut) = civ_direct2::cbh_f_file;
    fn cbh_startup_directory(out: EeScreensShimOut) = civ_direct2::cbh_startup_directory;
    fn cbh_num_players() -> u32 = civ_direct::cbh_num_players;
    fn cbh_player_civ_file_is(player: u32, file: EeScreensShimText) -> bool = civ_direct2::cbh_player_civ_file_is;
    fn cbh_players_clear() = civ_direct2::cbh_players_clear;
    fn cbh_players_push(player: u32) = civ_direct2::cbh_players_push;
    fn cbh_reset_players_new() -> usize = civ_direct2::cbh_reset_players_new;
    fn cbh_post_action(action: usize) = civ_direct2::cbh_post_action;
    fn cbh_action_release(action: usize) = civ_direct2::cbh_action_release;
    fn cbh_string_clear() = str_direct::cbh_string_clear;
    fn cbh_string_at() -> usize = str_direct::cbh_string_at;
    fn cbl_count(list: usize) -> u32 = civ_direct::cbl_count;
    fn cbl_line(list: usize, line: u32, out: EeScreensShimOut) = civ_direct::cbl_line;
    fn cbl_set_line(list: usize, line: u32, text: EeScreensShimText) = civ_direct2::cbl_set_line;
    fn cbl_append(list: usize, text: EeScreensShimText) = civ_direct::cbl_append;
    fn cbl_delete(list: usize, line: u32) = civ_direct::cbl_delete;
    fn cbl_delete_all(list: usize) = civ_direct::cbl_delete_all;
    fn cbl_select(list: usize, line: u32, fire: bool, scroll: bool) = civ_direct::cbl_select;
    fn cbl_current(list: usize, index: EeScreensShimULongOut) -> i32 = civ_direct::cbl_current;
    fn cbl_auto(list: usize) -> bool = civ_direct::cbl_auto;
    fn cbl_has(list: usize) -> bool = civ_direct::cbl_has;
    fn cbl_index(list: usize) -> u32 = civ_direct::cbl_index;
    fn cbl_dirty(list: usize) = civ_direct::cbl_dirty;
    fn cbl_upgrades_only(list: usize) -> bool = civ_direct::cbl_upgrades_only;
    fn cbl_show_points(list: usize) -> bool = civ_direct::cbl_show_points;
    fn cbl_sort(list: usize) -> bool = civ_direct::cbl_sort;
    fn cbl_copied_points(list: usize) -> bool = civ_direct::cbl_copied_points;
    fn cbl_set_upgrades_only(list: usize, value: bool) = civ_direct::cbl_set_upgrades_only;
    fn cbl_set_show_points(list: usize, value: bool) = civ_direct::cbl_set_show_points;
    fn cbl_set_sort(list: usize, value: bool) = civ_direct::cbl_set_sort;
    fn cbl_set_copied_points(list: usize, value: bool) = civ_direct::cbl_set_copied_points;
    fn cbl_draw_base(list: usize) = ctl_slots::cbl_draw_base;
    fn cbl_draw_count(list: usize) -> u32 = civ_direct::cbl_draw_count;
    fn cbl_copy_line(list: usize, line: u32, out: EeScreensShimOut) = civ_direct2::cbl_copy_line;
    fn cbl_rect_copy(list: usize) = civ_direct2::cbl_rect_copy;
    fn cbl_rect_left() -> f32 = civ_direct2::cbl_rect_left;
    fn cbl_rect_right() -> f32 = civ_direct2::cbl_rect_right;
    fn cbl_rect_set_left(value: f32) = civ_direct2::cbl_rect_set_left;
    fn cbl_rect_set_right(value: f32) = civ_direct2::cbl_rect_set_right;
    fn cbl_rect_set_top(value: f32) = civ_direct2::cbl_rect_set_top;
    fn cbl_rect_set_bottom(value: f32) = civ_direct2::cbl_rect_set_bottom;
    fn cbl_line_height(list: usize) -> u32 = civ_direct::cbl_line_height;
    fn cbl_copy_top(list: usize) -> f32 = civ_direct2::cbl_copy_top;
    fn cbl_text(list: usize) -> usize = civ_direct2::cbl_text;
    fn cbl_font_bold(text: usize) = civ_direct2::cbl_font_bold;
    fn cbl_font_plain(text: usize) = civ_direct2::cbl_font_plain;
    fn cbl_align_right(text: usize) = civ_direct2::cbl_align_right;
    fn cbl_align_left(text: usize) = civ_direct2::cbl_align_left;
    fn cbl_text_set(text: usize, value: EeScreensShimText) = civ_direct2::cbl_text_set;
    fn cbl_colour_header(text: usize, list: usize) = civ_direct::cbl_colour_header;
    fn cbl_colour(text: usize, red: f32, green: f32, blue: f32) = civ_direct2::cbl_colour;
    fn cbl_location_top_right(text: usize) = civ_direct2::cbl_location_top_right;
    fn cbl_location_top_left(text: usize) = civ_direct2::cbl_location_top_left;
    fn cbl_draw_clipped(list: usize, text: usize) -> i32 = civ_direct2::cbl_draw_clipped;
    fn cbl_draw_end(list: usize) -> i32 = civ_direct::cbl_draw_end;
    // EECivilizationManager.cpp's simulation host and premade list (civ_manager_calls.rs)
    fn civh_set_exists(set: i64) -> bool = civ_direct::civh_set_exists;
    fn civh_class_count() -> i64 = civ_direct::civh_class_count;
    fn civh_set_contains(set: i64, kind: i64) -> bool = civ_direct::civh_set_contains;
    fn civh_class_listed(kind: i64) -> bool = civ_direct::civh_class_listed;
    fn civh_upgrade(player: i32, kind: i64) -> usize = civ_direct::civh_upgrade;
    fn civh_upgrade_class(up: usize) -> usize = civ_direct::civh_upgrade_class;
    fn civh_upgrade_fields(up: usize) -> usize = civ_direct::civh_upgrade_fields;
    fn civh_class_fields(k: usize) -> usize = civ_direct::civh_class_fields;
    fn civh_put_range(up: usize, v: f32) = civ_direct2::civh_put_range;
    fn civh_put_max_velocity(up: usize, v: f32) = civ_direct2::civh_put_max_velocity;
    fn civh_variant_factor(kind: i64) -> f32 = civ_direct2::civh_variant_factor;
    fn civh_hit_points(player: i32, kind: i64, factor: f32) = civ_direct2::civh_hit_points;
    fn civh_first_unit(player: i32) -> usize = civ_direct::civh_first_unit;
    fn civh_next_unit(unit: usize) -> usize = civ_direct::civh_next_unit;
    fn civh_unit_type(unit: usize) -> u64 = civ_direct::civh_unit_type;
    fn civh_sight_on(unit: usize) = civ_direct2::civh_sight_on;
    fn civh_sight_off(unit: usize) = civ_direct2::civh_sight_off;
    fn civh_population_limit(player: i32) -> i64 = civ_direct2::civh_population_limit;
    fn civh_recompute_area_effects(player: i32) = civ_direct::civh_recompute_area_effects;
    fn civh_show_selection_areas(player: i32) = civ_direct2::civh_show_selection_areas;
    fn civh_research(player: i32, kind: i64) = civ_direct::civh_research;
    fn civh_node(player: i32, kind: i64) -> usize = civ_direct::civh_node;
    fn civh_node_researched(node: usize) -> bool = civ_direct::civh_node_researched;
    fn civh_node_research(node: usize) = civ_direct::civh_node_research;
    fn civh_node_set_allowed(node: usize, v: bool) = civ_direct::civh_node_set_allowed;
    fn civh_node_set_obsolete(node: usize) = civ_direct::civh_node_set_obsolete;
    fn civh_sound(kind: i64) -> usize = civ_direct2::civh_sound;
    fn civh_sound_load(sound: usize) = civ_direct2::civh_sound_load;
    fn civh_add_sound(player: i32, sound: usize) = civ_direct::civh_add_sound;
    fn civh_effect(kind: i64) -> usize = civ_direct2::civh_effect;
    fn civh_effect_load(effect: usize) = civ_direct2::civh_effect_load;
    fn civh_add_effect(player: i32, effect: usize) = civ_direct2::civh_add_effect;
    fn civh_pulse_sight(player: i32, radius: f32, kind: i64) = civ_direct::civh_pulse_sight;
    fn civh_camouflage(player: i32) = civ_direct::civh_camouflage;
    fn cbl_tabable(list: usize) -> bool = civ_direct::cbl_tabable;
    // EEUICPortrait.cpp's (portrait_calls.rs)
    fn pt_has_unit(p: usize) -> bool = uit_direct::pt_has_unit;
    fn pt_button_release(p: usize) = uit_globals::pt_button_release;
    fn pt_unit_release(p: usize) = ui15a_direct::pt_unit_release;
    fn pt_set_unit(p: usize, unit: usize) = uit_direct::pt_set_unit;
    fn pt_unit_acquire(p: usize) = ui15a_direct::pt_unit_acquire;
    fn pt_button_take(p: usize) = uit_direct::pt_button_take;
    fn pt_button_acquire(p: usize) = uit_globals::pt_button_acquire;
    fn pt_face_texture(p: usize) = ui15a_direct::pt_face_texture;
    fn pt_face_bitmap(p: usize) = ui15a_direct::pt_face_bitmap;
    fn pt_level(p: usize) -> u64 = uit_direct::pt_level;
    fn pt_first_bar(p: usize) -> bool = uit_direct::pt_first_bar;
    fn pt_second_bar(p: usize) -> bool = uit_direct::pt_second_bar;
    fn pt_set_level(p: usize, v: u64) = uit_direct::pt_set_level;
    fn pt_set_first_bar(p: usize, v: bool) = uit_direct::pt_set_first_bar;
    fn pt_set_second_bar(p: usize, v: bool) = uit_direct::pt_set_second_bar;
    fn pt_set_show_level(p: usize, v: bool) = uit_direct::pt_set_show_level;
    fn pt_unit_complex(p: usize) -> usize = ui14a_direct::pt_unit_complex;
    fn pt_researched(unit: usize) -> i64 = ui14a_direct::pt_researched;
    fn pt_node(id: i64) -> usize = tech_direct::pt_node;
    fn pt_node_makes_unit(node: usize) -> bool = uit_direct::pt_node_makes_unit;
    fn pt_node_upgrade(p: usize, node: usize) -> usize = ui14a_direct::pt_node_upgrade;
    fn pt_upgrade_build_scale(up: usize) -> f32 = uit_direct::pt_upgrade_build_scale;
    fn pt_node_build_time(node: usize) -> i64 = uit_globals::pt_node_build_time;
    fn pt_improvement_level(unit: usize, kind: i64) -> i64 = ui15a_direct::pt_improvement_level;
    fn pt_improvement_time(kind: i64) -> i64 = ui15a_direct::pt_improvement_time;
    fn pt_improvement_time2(kind: i64) -> i64 = ui15a_direct::pt_improvement_time2;
    fn pt_progress(unit: usize) -> f32 = ui14a_direct::pt_progress;
    fn pt_total_cost(unit: usize) -> i64 = ui15a_direct::pt_total_cost;
    fn pt_points_max() -> i64 = uit_lobby::pt_points_max;
    fn pt_text(p: usize, text: EeScreensShimText) = obj_direct::pt_text;
    fn pt_update_help(p: usize) = uit_direct::pt_update_help;
    fn pt_contains(p: usize, left: f32, top: f32, right: f32, bottom: f32) -> bool = obj_direct::pt_contains;
    fn pt_unit_building(p: usize) -> bool = ui15a_direct::pt_unit_building;
    fn pt_strings_clear() = str_direct::pt_strings_clear;
    fn pt_name_clear() = str_direct::pt_name_clear;
    fn pt_format_research() = str_direct::pt_format_research;
    fn pt_format_improvement() = str_direct::pt_format_improvement;
    fn pt_name_unit_class(node: usize) = ui14a_direct::pt_name_unit_class;
    fn pt_name_node(node: usize) = ui14a_direct::pt_name_node;
    fn pt_name_improvement(p: usize) = ui15a_direct::pt_name_improvement;
    fn pt_help_print() = str_direct::pt_help_print;
    fn pt_unit_hp_positive(p: usize) -> bool = uit_direct::pt_unit_hp_positive;
    fn pt_unit_on_tile(p: usize) -> bool = uit_direct::pt_unit_on_tile;
    fn pt_unit_complex_field(p: usize) -> usize = uit_direct::pt_unit_complex_field;
    fn pt_sound() = uit_sound::pt_sound;
    fn pt_new_bitmap(p: usize) = obj_direct::pt_new_bitmap;
    fn pt_bitmap_location(p: usize, x: f32, y: f32) = obj_direct::pt_bitmap_location;
    fn pt_draw_init(p: usize, rect: EeScreensShimF32Out) = uit_direct::pt_draw_init;
    fn pt_new_text(p: usize, height: f32) = obj_direct::pt_new_text;
    fn pt_text_align_right(p: usize) = obj_direct::pt_text_align_right;
    fn pt_text_transparent(p: usize) = obj_direct::pt_text_transparent;
    fn pt_text_color(p: usize) = obj_direct::pt_text_color;
    fn pt_text_location(p: usize, x: f32, y: f32) = obj_direct::pt_text_location;
    fn pt_delete_text(p: usize) = obj_direct::pt_delete_text;
    fn pt_bitmap_release(p: usize) = obj_direct::pt_bitmap_release;
    fn pt_draw_text_base(p: usize) = obj_direct::pt_draw_text_base;
    fn pt_draw_level(p: usize) -> i32 = obj_direct::pt_draw_level;
    // EEUICCommandUnits.cpp's (command_units_ops.rs)
    fn cu_screen() -> u32 = cu_direct::cu_screen;
    fn cu_save_ambient_color() = cu_direct::cu_save_ambient_color;
    fn cu_save_viewport() = cu_direct::cu_save_viewport;
    fn cu_ambient_intensity() -> f32 = cu_direct::cu_ambient_intensity;
    fn cu_lighting(screen: u32) -> u64 = cu_direct::cu_lighting;
    fn cu_zbuffer(screen: u32) -> u64 = cu_direct::cu_zbuffer;
    fn cu_zcompare(screen: u32) -> u64 = cu_direct::cu_zcompare;
    fn cu_depth_range(near: f32, far: f32) = cu_direct::cu_depth_range;
    fn cu_set_viewport_view(screen: u32) = cu_direct::cu_set_viewport_view;
    fn cu_set_zbuffer_test_only(screen: u32) = cu_direct::cu_set_zbuffer_test_only;
    fn cu_set_zcompare_less(screen: u32) = cu_direct::cu_set_zcompare_less;
    fn cu_set_ambient_white(screen: u32) = cu_direct::cu_set_ambient_white;
    fn cu_set_ambient_intensity(v: f32, screen: u32) = cu_direct::cu_set_ambient_intensity;
    fn cu_set_lighting(v: u64, screen: u32) = cu_direct::cu_set_lighting;
    fn cu_set_zbuffer(v: u64, screen: u32) = cu_direct::cu_set_zbuffer;
    fn cu_set_zcompare(v: u64, screen: u32) = cu_direct::cu_set_zcompare;
    fn cu_restore_viewport(screen: u32) = cu_direct::cu_restore_viewport;
    fn cu_restore_ambient_color(screen: u32) = cu_direct::cu_restore_ambient_color;
    fn cu_transform_reset() = cu_direct::cu_transform_reset;
    fn cu_transform_yaw(yaw: f32) = cu_direct::cu_transform_yaw;
    fn cu_transform_position(x: f32, y: f32, z: f32) = cu_direct::cu_transform_position;
    fn cu_model_frame(ctl: usize) = cu_direct::cu_model_frame;
    fn cu_camera_zoom() -> f32 = uit_direct::cu_camera_zoom;
    fn cu_model_scale(ctl: usize, v: f32) = cu_direct::cu_model_scale;
    fn cu_model_transform(ctl: usize) = cu_direct::cu_model_transform;
    fn cu_model_prepare(ctl: usize) = cu_direct::cu_model_prepare;
    fn cu_model_draw(ctl: usize, screen: u32) = cu_direct::cu_model_draw;
    fn cu_half_width() -> f32 = cu_direct::cu_half_width;
    fn cu_x_center() -> f32 = cu_direct::cu_x_center;
    fn cu_y_center() -> f32 = cu_direct::cu_y_center;
    fn cu_ortho() -> bool = cu_direct::cu_ortho;
    fn cu_near(x: f32, y: f32, z: f32) = cu_direct::cu_near;
    fn cu_far(x: f32, y: f32, z: f32) = cu_direct::cu_far;
    fn cu_denorm_persp_near() = cu_direct::cu_denorm_persp_near;
    fn cu_denorm_persp_far() = cu_direct::cu_denorm_persp_far;
    fn cu_denorm_ortho_near() = cu_direct::cu_denorm_ortho_near;
    fn cu_denorm_ortho_far() = cu_direct::cu_denorm_ortho_far;
    fn cu_line_define() = cu_direct::cu_line_define;
    fn cu_line_solve(z: f32) = cu_direct::cu_line_solve;
    fn cu_target_x() -> f32 = cu_direct::cu_target_x;
    fn cu_target_y() -> f32 = cu_direct::cu_target_y;
    fn cu_target_z() -> f32 = cu_direct::cu_target_z;
    fn cu_point_set(x: f32, y: f32, z: f32) = cu_direct::cu_point_set;
    fn cu_point_at(x: f32, y: f32) -> bool = cu_direct::cu_point_at;
    fn cu_bounds_reset() = cu_direct::cu_bounds_reset;
    fn cu_group_bounds() = cu_direct::cu_group_bounds;
    fn cu_bounds_center() = cu_direct::cu_bounds_center;
    fn cu_center_x() -> f32 = cu_direct::cu_center_x;
    fn cu_center_y() -> f32 = cu_direct::cu_center_y;
    fn cu_execute(ctl: usize, x: f32, y: f32, hit: bool, modifiers: u64, facing: bool, angle: f32, dragged: bool) = cu_direct::cu_execute;
    // EEUIShell.cpp's icon bar (icon_bar_ops.rs)
    fn ib_class_transport(unit: usize) -> bool = ui14a_direct::ib_class_transport;
    fn ib_class_air_base(unit: usize) -> bool = ui14a_direct::ib_class_air_base;
    fn ib_class_paratrooper_bomber(unit: usize) -> bool = ui14a_direct::ib_class_paratrooper_bomber;
    fn ib_class_family(unit: usize) -> i64 = ui14a_direct::ib_class_family;
    fn ib_queued_goal(unit: usize, goal: u64) -> bool = ui15a_direct::ib_queued_goal;
    fn ib_goals_empty(unit: usize) -> bool = ui14a_direct::ib_goals_empty;
    fn ib_goal_front_none(unit: usize) -> bool = ui14a_direct::ib_goal_front_none;
    fn ib_select_these(ids: usize, count: u64) -> usize = ui15a_direct::ib_select_these;
    fn ib_send(message: usize) = ui14a_direct::ib_send;
    fn ib_sound(p: usize, slot: u32) = tk_direct::ib_sound;
    fn ib_ctrl() -> bool = obj_direct::ib_ctrl;
    fn ib_shift() -> bool = obj_direct::ib_shift;
    fn ib_mouse_x(p: usize) -> f32 = obj_direct::ib_mouse_x;
    fn ib_contains(p: usize) -> bool = obj_direct::ib_contains;
    fn ib_button_acquire(button: usize) = uit_globals::ib_button_acquire;
    fn ib_button_release(button: usize) = uit_globals::ib_button_release;
    fn ib_icon_texture(p: usize, button: usize) = ui15a_direct::ib_icon_texture;
    fn ib_icon_face(p: usize, button: usize, left: f32, top: f32, right: f32, bottom: f32) = ui15a_direct::ib_icon_face;
    fn ib_slot_location(p: usize, slot: u32, x: f32, y: f32) = obj_direct::ib_slot_location;
    fn ib_slot_draw(p: usize, slot: u32) -> i64 = obj_direct::ib_slot_draw;
    // EECBCivilizationFiles.cpp's (civ_file_calls.rs)
    fn civf_load(ctx: usize, user: bool) -> i64 = civ_direct2::civf_load;
    fn civf_name(ctx: usize) -> usize = str_direct::civf_name;
    fn civf_name_characters(ctx: usize) -> u32 = str_direct::civf_name_characters;
    fn civf_upgrades(ctx: usize) -> usize = str_direct::civf_upgrades;
    fn civf_upgrade_count(ctx: usize) -> usize = str_direct::civf_upgrade_count;
    fn civf_name_string(ctx: usize, id: i64) = str_direct::civf_name_string;
    fn civf_civ_clear(ctx: usize) = player_direct::civf_civ_clear;
    fn civf_civ_points_to_max(ctx: usize) = player_direct::civf_civ_points_to_max;
    fn civf_civ_set_points_and_max(ctx: usize, points: u64) = player_direct::civf_civ_set_points_and_max;
    fn civf_civ_set_name(ctx: usize) = player_direct::civf_civ_set_name;
    fn civf_civ_can_afford(ctx: usize, upgrade: u32) = player_direct::civf_civ_can_afford;
    fn civf_cost() -> u64 = player_direct::civf_cost;
    fn civf_civ_max_points(ctx: usize) -> u64 = player_direct::civf_civ_max_points;
    fn civf_civ_buy(ctx: usize, upgrade: u32) = player_direct::civf_civ_buy;
    fn civf_civ_set_points(ctx: usize) = player_direct::civf_civ_set_points;
    fn civf_can_buy() -> bool = civ_direct::civf_can_buy;
    fn civf_custom_civs() -> bool = civ_direct::civf_custom_civs;
    fn civf_scenario_game() -> bool = civ_direct::civf_scenario_game;
    fn civf_in_scenario_editor() -> bool = scr_direct::civf_in_scenario_editor;
    fn civf_multiplayer() -> bool = civ_direct::civf_multiplayer;
    fn civf_send(message: usize) = civ_direct2::civf_send;
    fn civf_execute(message: usize) = civ_direct2::civf_execute;
    fn civf_release(message: usize) = civ_direct2::civf_release;
    fn civf_refuse_format() = str_direct::civf_refuse_format;
    fn civf_chat_type() = civ_direct2::civf_chat_type;
    fn civf_chat() = civ_direct2::civf_chat;
    fn civf_random() = civ_direct2::civf_random;
    fn civf_strings_clear() = str_direct::civf_strings_clear;
    fn civf_text_clear() = str_direct::civf_text_clear;
    // EEAreaEffect.cpp's host (area_effect_host.rs)
    fn aeh_set_contains(t: usize, set: i32) -> bool = civ_direct::aeh_set_contains;
    fn aeh_tech_node(player: i32, t: usize) -> usize = civ_direct::aeh_tech_node;
    fn aeh_node_kind(node: usize) -> i64 = civ_direct::aeh_node_kind;
    fn aeh_player(index: i32) -> usize = civ_direct::aeh_player;
    fn aeh_allied(player: usize, other: usize) -> bool = ae_direct::aeh_allied;
    fn aeh_enemy(player: usize, other: usize) -> bool = civ_direct::aeh_enemy;
    fn aeh_built(t: usize) -> bool = civ_direct::aeh_built;
    fn aeh_repairable(t: usize) -> bool = ae_direct::aeh_repairable;
    fn aeh_position_x(t: usize) -> f32 = civ_direct::aeh_position_x;
    fn aeh_position_y(t: usize) -> f32 = civ_direct::aeh_position_y;
    fn aeh_tile_x(v: i32) = ae_direct::aeh_tile_x;
    fn aeh_tile_y(v: i32) = ae_direct::aeh_tile_y;
    fn aeh_continent() -> i32 = ae_direct::aeh_continent;
    fn aeh_carrier(t: usize) -> usize = civ_direct::aeh_carrier;
    fn aeh_unit_type(t: usize) -> u64 = civ_direct::aeh_unit_type;
    fn aeh_planet(carrier: usize) -> i32 = civ_direct::aeh_planet;
    fn aeh_hit_points(t: usize) -> i32 = civ_direct::aeh_hit_points;
    fn aeh_max_hit_points(t: usize) -> i32 = civ_direct::aeh_max_hit_points;
    fn aeh_in_cinematic() -> bool = civ_direct::aeh_in_cinematic;
    fn aeh_set_hit_points(t: usize, v: i32) = ae_direct::aeh_set_hit_points;
    fn aeh_cloak(t: usize) = ae_direct::aeh_cloak;
    fn aeh_has_camouflage(t: usize) -> bool = civ_direct::aeh_has_camouflage;
    fn aeh_camouflage_set_exists() -> bool = civ_direct::aeh_camouflage_set_exists;
    fn aeh_camouflage_set_contains(t: usize) -> bool = civ_direct::aeh_camouflage_set_contains;
    fn aeh_idle(t: usize) -> bool = ae_direct::aeh_idle;
    fn aeh_camouflage_timer(t: usize) -> u64 = civ_direct::aeh_camouflage_timer;
    fn aeh_u32c(t: usize) -> i64 = civ_direct::aeh_u32c;
    fn aeh_current_player() -> usize = civ_direct::aeh_current_player;
    fn aeh_set_cloakable_own(t: usize) = ae_direct::aeh_set_cloakable_own;
    fn aeh_minimap_hide(t: usize) = ae_direct::aeh_minimap_hide;
    fn aeh_owner(effect: usize) -> usize = civ_direct::aeh_owner;
    fn aeh_owner_scale(owner: usize) -> f32 = civ_direct::aeh_owner_scale;
    fn aeh_leadership(owner: usize) -> f32 = civ_direct::aeh_leadership;
    fn aeh_garrison_bonus(owner: usize) -> f32 = civ_direct::aeh_garrison_bonus;
    fn aeh_rect_top(v: i32) = ae_direct::aeh_rect_top;
    fn aeh_rect_left(v: i32) = ae_direct::aeh_rect_left;
    fn aeh_rect_right(v: i32) = ae_direct::aeh_rect_right;
    fn aeh_rect_bottom(v: i32) = ae_direct::aeh_rect_bottom;
    fn aeh_units_clear() = ae_direct::aeh_units_clear;
    fn aeh_count_in_rect(effect: usize) -> i32 = ae_direct::aeh_count_in_rect;
    fn aeh_count_in_range(effect: usize, x: i32, y: i32, range: f32) -> i32 = ae_direct::aeh_count_in_range;
    // EEAEManager.cpp's (area_effect_manager.rs)
    fn aem_units_clear() = ae_direct::aem_units_clear;
    fn aem_rect_top(v: i32) = ae_direct::aem_rect_top;
    fn aem_rect_left(v: i32) = ae_direct::aem_rect_left;
    fn aem_rect_bottom(v: i32) = ae_direct::aem_rect_bottom;
    fn aem_rect_right(v: i32) = ae_direct::aem_rect_right;
    fn aem_collect_alive() = ae_direct::aem_collect_alive;
    fn aem_units_count() -> usize = ae_direct::aem_units_count;
    fn aem_unit_complex(index: usize) -> usize = ae_direct::aem_unit_complex;
    fn aem_list_count(list: usize) -> usize = ae_direct::aem_list_count;
    fn aem_list_at(list: usize, index: usize) -> usize = ae_direct::aem_list_at;
    fn aem_unit_protected(unit: usize) -> bool = ae_direct::aem_unit_protected;
    fn aem_effect_radius(effect: usize) -> f32 = civ_direct::aem_effect_radius;
    fn aem_effect_kind(effect: usize) -> i64 = civ_direct::aem_effect_kind;
    fn aem_covers(effect: usize, player: u64, unit: usize, x: f32, y: f32) -> bool = crate::screens::area_effect_ffi::ee_screens_ae_covers;
    fn aem_affecting_add(unit: usize, effect: usize) = ae_direct::aem_affecting_add;
    fn aem_applied_to(effect: usize, unit: usize) = crate::screens::area_effect_ffi::ee_screens_ae_applied_to;
    fn aem_effects_count(manager: usize) -> usize = ae_direct::aem_effects_count;
    fn aem_effects_at(manager: usize, index: usize) -> usize = ae_direct::aem_effects_at;
    fn aem_is_immunity(effect: usize) -> bool = crate::screens::area_effect_ffi::ee_screens_ae_is_immunity;
    fn aem_affects_player(effect: usize, player: i64, other: u64) -> bool = crate::screens::area_effect_ffi::ee_screens_ae_affects_player;
    fn aem_affects_player_reversed(effect: usize, player: i64, other: u64) -> bool = crate::screens::area_effect_ffi::ee_screens_ae_affects_player_reversed;
    fn aem_in_range(effect: usize, x: f32, y: f32) -> bool = crate::screens::area_effect_ffi::ee_screens_ae_in_range;
    // EEUserInterface.cpp's message host (ui_message_calls.rs)
    fn uim_pause(ui: usize) = ui14a_direct::uim_pause;
    fn uim_resume(ui: usize) = ui14a_direct::uim_resume;
    fn uim_status_value(form: usize, control: u64, value: i64) = obj_direct::uim_status_value;
    fn uim_resize_game(ui: usize) = ui14a_direct::uim_resize_game;
    fn uim_resize_menu(ui: usize) = ui14a_direct::uim_resize_menu;
    fn uim_screen_active() = uit_direct::uim_screen_active;
    fn uim_post_load_game() = ui15a_direct::uim_post_load_game;
    fn uim_has_manager() -> bool = uit_globals::uim_has_manager;
    fn uim_main_form() -> usize = obj_direct::uim_main_form;
    fn uim_main_rust(main: usize, which: u32, a: i64) = ui14a_direct::uim_main_rust;
    fn uim_gfx_post_pause() -> bool = gfx_direct::uim_post_pause;
    fn uim_gfx_paused() -> bool = uit_direct::uim_gfx_paused;
    fn uim_gfx_post_resume() = gfx_direct::post_resume;
    fn uim_reset_gfx_values() = crate::screens::ui_manager_ffi::ee_screens_reset_graphics_values;
    fn uim_capture_event(capture: usize) -> bool = ui15a_direct::uim_capture_event;
    fn uim_capture_post(capture: usize) = gfx_direct::capture_post;
    fn uim_capture_wait(capture: usize) = ui15a_direct::uim_capture_wait;
    fn uim_capture_event_free(capture: usize) = ui15a_direct::uim_capture_event_free;
    fn uim_capture_width(capture: usize) -> i64 = ui15a_direct::uim_capture_width;
    fn uim_capture_surface_release(capture: usize) = ui15a_direct::uim_capture_surface_release;
    fn uim_capture_delete(capture: usize) = ui_make::uim_capture_delete;
    fn uim_verify(line: u32) = ui15a_direct::uim_verify;
    fn uim_post_gfx_all() = gfx_direct::post_graphics_all;
    fn uim_error_has_callback(data: usize) -> bool = uit_globals::uim_error_has_callback;
    fn uim_error_callback(data: usize) = uit_globals::uim_error_callback;
    fn uim_delete_form(form: usize) = ui15a_direct::uim_delete_form;
    fn uim_delete_error_data(data: usize) = ui14a_direct::uim_delete_error_data;
    fn uim_chat_show(main: usize, entry: usize) = ui15a_direct::uim_chat_show;
    fn uim_chat_type(entry: usize) -> i64 = crate::screens::chat_log_ffi::ee_screens_chat_entry_kind;
    fn uim_chat_log(entry: usize) = crate::screens::chat_log_ffi::ee_screens_chat_entry_log;
    fn uim_delete_chat(entry: usize) = crate::screens::chat_log_ffi::ee_screens_chat_entry_free;
    fn uim_show_information(main: usize, info: usize) = ui15a_direct::uim_show_information;
    fn uim_delete_dialog(dialog: usize) = tk_direct::uim_delete_dialog;
    fn uim_icon_bar_posted_clear(ui: usize) = uit_direct::uim_icon_bar_posted_clear;
    fn uim_change_rasterizer(ui: usize, a: i64, b: i64) = ui14a_direct::uim_change_rasterizer;
    fn uim_post_event(event: usize) = es_direct::post_event;
    fn uim_select_tab(tab: u8, b: i64) = ui15a_direct::uim_select_tab;
    fn uim_saved_group(main: usize, control: u64) = ui15a_direct::uim_saved_group;
    fn uim_select_server(ui: usize) = ui14a_direct::uim_select_server;
    fn uim_motd(ui: usize, a: usize, b: usize) = ui14a_direct::uim_motd;
    fn uim_delete_wstring(text: usize) = ui_make::uim_delete_wstring;
    // EEUserInterface.cpp's game host (ui_game_calls.rs)
    fn ug_screen_active(active: bool) = uit_direct::ug_screen_active;
    fn ug_path_reset() = ui15a_direct::ug_path_reset;
    fn ug_sight_on() = uit_globals::ug_sight_on;
    fn ug_restart_units() = cpp_direct::ug_restart_units;
    fn ug_land_continents() = crate::screens::ui_manager_ffi::ee_screens_update_land_continents;
    fn ug_resize_game(ui: usize, a: bool, b: bool) = ui14a_direct::ug_resize_game;
    fn ug_resize_menu(ui: usize, a: bool, b: bool) = ui14a_direct::ug_resize_menu;
    fn ug_physics_post(message: u64) = ui15a_direct::ug_physics_post;
    fn ug_prepare_save() = cpp_direct::ug_prepare_save;
    fn ug_music() = uit_globals::ug_music;
    fn ug_save_scenario() -> i64 = ui15a_direct::ug_save_scenario;
    fn ug_save_error() = ui15a_direct::ug_save_error;
    fn ug_max_players() = cpp_direct::ug_max_players;
    fn ug_collect_computers() = uit_globals::ug_collect_computers;
    fn ug_apply_engines() = cpp_direct::ug_apply_engines;
    fn ug_timer_running() -> bool = uit_direct::ug_timer_running;
    fn ug_state_clear() = cpp_direct::ug_state_clear;
    fn ug_stop_sounds() = crate::gamecpp::startup::ee_gamecpp_startup_stop_sounds;
    fn ug_options_defaults() = uit_world::ug_options_defaults;
    fn ug_file_name_length(file: usize) -> u64 = ui15a_direct::ug_file_name_length;
    fn ug_file_scenario_at(file: usize) -> u64 = ui15a_direct::ug_file_scenario_at;
    fn ug_post_load(a: bool, b: bool) = ui15a_direct::ug_post_load;
    fn ug_delete_file(file: usize) = fs_direct::spec_delete;
    fn ug_update_interface(ui: usize) = ui14a_direct::ug_update_interface;
    fn ug_free_camera() -> bool = uit_globals::ug_free_camera;
    fn ug_sim_run() -> bool = ui15a_direct::ug_sim_run;
    fn ug_wait_preload() = cpp_direct::ug_wait_preload;
    fn ug_world_clear() = cpp_direct::ug_world_clear;
    fn ug_one_record() -> bool = crate::gamecpp::stats_history::ee_screenscpp_ug_one_record;
    fn ug_has_communications() -> bool = uit_globals::ug_has_communications;
    fn ug_is_client() -> bool = uit_globals::ug_is_client;
    fn ug_server_lost_after_loading() -> bool = ui14a_direct::ug_server_lost_after_loading;
    fn ug_unload_media() = crate::gamecpp::startup::ee_gamecpp_startup_unload_media;
    fn ug_lobby_open() -> bool = crate::won_glue::entry::lobby_open;
    fn ug_create_editor() = cpp_direct::ug_create_editor;
    fn ug_load_scendefault() -> i64 = ui15a_direct::ug_load_scendefault;
    fn ug_stop_one_shots() = uit_sound::ug_stop_one_shots;
    fn ug_graphics_paused() -> bool = uit_direct::ug_graphics_paused;
    fn ug_can_buy_civ() -> bool = uit_world::ug_can_buy_civ;
    fn ug_custom_civs() -> bool = uit_direct::ug_custom_civs;
    fn ug_civ_edit() -> i32 = crate::screens::civ_whole_ffi::ee_screens_cb_edit_civilization;
    fn ug_civ_create(civ: usize, reload: bool) -> i32 = crate::screens::civ_whole_ffi::ee_screens_cb_create_civilization;
    // EEAEManager.cpp's Load and running state (area_effect_running.rs)
    fn aes_unit_complex(unit: usize) -> usize = civ_direct::aes_unit_complex;
    fn aes_own_count(unit: usize) -> usize = ae_direct::aes_own_count;
    fn aes_own_at(unit: usize, index: usize) -> usize = ae_direct::aes_own_at;
    fn aes_affecting_count(unit: usize) -> usize = ae_direct::aes_affecting_count;
    fn aes_affecting_at(unit: usize, index: usize) -> usize = ae_direct::aes_affecting_at;
    fn aes_unit_id(unit: usize) -> u64 = civ_direct::aes_unit_id;
    fn aes_effect_x(effect: usize) -> f32 = civ_direct::aes_effect_x;
    fn aes_effect_y(effect: usize) -> f32 = civ_direct::aes_effect_y;
    fn aes_set_x(effect: usize, v: f32) = civ_direct::aes_set_x;
    fn aes_set_y(effect: usize, v: f32) = civ_direct::aes_set_y;
    fn aes_world_unit(id: u64) -> usize = ae_direct::aes_world_unit;
    fn aes_affecting_clear(unit: usize) = ae_direct::aes_affecting_clear;
    fn aes_clear_effects() = civ_direct::aes_clear_effects;
    fn aes_add_active(effect: usize) = civ_direct::aes_add_active;
    fn aes_debug_lost(count: u64) = ae_direct::aes_debug_lost;
    fn aes_after_load(state: usize) = ae_direct::aes_after_load;
    fn aes_file_open(file: usize) = ae_direct::aes_file_open;
    fn aes_file_read_count(file: usize, count: EeScreensShimULongOut) -> i32 = ae_direct::aes_file_read_count;
    fn aes_data_clear() = ae_direct::aes_data_clear;
    fn aes_data_read(file: usize) -> i32 = ae_direct::aes_data_read;
    fn aes_data_id() -> i64 = ae_direct::aes_data_id;
    fn aes_template_new() -> usize = ae_direct::aes_template_new;
    fn aes_template_init(t: usize) -> bool = ae_direct::aes_template_init;
    fn aes_template_error() = ae_direct::aes_template_error;
    fn aes_templates_push(manager: usize, t: usize) = ae_direct::aes_templates_push;
    fn aes_file_close(file: usize) = ae_direct::aes_file_close;
    fn aem_manager() -> usize = ae_direct::aem_manager;
    // EEAreaEffectTemplate.cpp's (area_effect_lists.rs)
    fn ael_count(list: usize) -> usize = ae_direct::ael_count;
    fn ael_at(list: usize, index: usize) -> usize = ae_direct::ael_at;
    fn ael_strength(effect: usize) -> i64 = crate::screens::area_effect_ffi::ee_screens_ae_strength;
    fn ael_remove(list: usize, effect: usize) = ae_direct::ael_remove;
    fn ael_add(list: usize, effect: usize) = ae_direct::ael_add;
    fn ael_modify(effect: usize, kind: i64, value: usize, out: usize) -> bool = crate::screens::area_effect_ffi::ee_screens_ae_modify;
    fn ael_show_on(effect: usize, unit: usize) = crate::screens::area_effect_ffi::ee_screens_ae_show_on;
    fn ael_mark_dirty(effect: usize) = crate::screens::area_effect_ffi::ee_screens_ae_mark_dirty;
    fn ael_set_location(effect: usize, x: f32, y: f32) = civ_direct::ael_set_location;
    fn ael_recount(effect: usize, value: f32) = crate::screens::area_effect_ffi::ee_screens_ae_recount;
    fn ael_tick(effect: usize, unit: usize, elapsed: f32) = crate::screens::area_effect_ffi::ee_screens_ae_tick;
    fn ael_t_effect(t: usize) -> usize = ae_direct::ael_t_effect;
    fn ael_t_effect18(t: usize) -> usize = ae_direct::ael_t_effect18;
    fn ael_t_media(t: usize) -> usize = ae_direct::ael_t_media;
    fn ael_effect_load(effect: usize, on_demand: bool) = ae_direct::ael_effect_load;
    fn ael_effect_unload(effect: usize) = ae_direct::ael_effect_unload;
    fn ael_media_load(media: usize) = ae_direct::ael_media_load;
    fn ael_media_unload(media: usize) = ae_direct::ael_media_unload;
    // UI lane round 12: the area effects whole (area_effect_obj.rs, area_effect_capture.rs)
    fn ae_fields(effect: usize) -> usize = civ_direct::ae_fields;
    fn ae_template(effect: usize) -> usize = civ_direct::ae_template;
    fn ae_template_fields(t: usize) -> usize = civ_direct::ae_template_fields;
    fn ae_set_template(effect: usize, t: usize) = civ_direct::ae_set_template;
    fn ae_template_reference(t: usize) = ae_direct::ae_template_reference;
    fn ae_template_dereference(t: usize) = ae_direct::ae_template_dereference;
    fn ae_set_unit(effect: usize, unit: usize) = civ_direct::ae_set_unit;
    fn ae_unit_reference(unit: usize) = ae_direct::ae_unit_reference;
    fn ae_unit_dereference(unit: usize) = ae_direct::ae_unit_dereference;
    fn ae_morale_bonus() -> i64 = ae_direct::ae_morale_bonus;
    fn ae_unit_player_id(unit: usize) -> i32 = civ_direct::ae_unit_player_id;
    fn ae_create_unit_effect(unit: usize, effect: usize) = ae_direct::ae_create_unit_effect;
    fn aet_set_effect(t: usize, effect: usize) = ae_direct::aet_set_effect;
    fn aet_set_effect18(t: usize, effect: usize) = ae_direct::aet_set_effect18;
    fn aet_set_media(t: usize, media: usize) = ae_direct::aet_set_media;
    fn ae_graphic_effect_get(id: i32) -> usize = ae_direct::ae_graphic_effect_get;
    fn ae_graphic_effect_reference(effect: usize) = ae_direct::ae_graphic_effect_reference;
    fn ae_graphic_effect_dereference(effect: usize) = ae_direct::ae_graphic_effect_dereference;
    fn ae_media_get(id: i32) -> usize = ae_direct::ae_media_get;
    fn aem_for_each(pass: u32, arg: usize, player: u64, elapsed: f32, x: f32, y: f32) = ae_direct::aem_for_each;
    fn aem_apply_area_effects(unit: usize) = ae_direct::aem_apply_area_effects;
    fn aem_remove_affecting(unit: usize) = ae_direct::aem_remove_affecting;
    fn aem_affecting_list(unit: usize) -> usize = ae_direct::aem_affecting_list;
    fn aem_update_area_effects(unit: usize, elapsed: f32) = ae_direct::aem_update_area_effects;
    fn aem_effects_release(manager: usize) = ae_direct::aem_effects_release;
    fn aem_effects_erase(manager: usize) = ae_direct::aem_effects_erase;
    fn aem_effects_add(manager: usize, effect: usize) = ae_direct::aem_effects_add;
    fn aem_templates_count(manager: usize) -> usize = ae_direct::aem_templates_count;
    fn aem_template_at(manager: usize, index: usize) -> usize = ae_direct::aem_template_at;
    fn aem_templates_clear(manager: usize) = ae_direct::aem_templates_clear;
    fn aem_effect_new(t: usize) -> usize = ae_direct::aem_effect_new;
    fn aem_set_effect_player(effect: usize, unit: usize) = civ_direct::aem_set_effect_player;
    fn ael_list_new() -> usize = ae_direct::ael_list_new;
    fn ael_list_assign(list: usize, other: usize) = ae_direct::ael_list_assign;
    fn ael_list_free(list: usize) = ae_direct::ael_list_free;
    fn aec_num_players() -> u64 = civ_direct::aec_num_players;
    fn aec_player(index: u64) -> usize = civ_direct::aec_player;
    fn aec_first_unit(player: usize) -> usize = civ_direct::aec_first_unit;
    fn aec_next_unit(unit: usize) -> usize = civ_direct::aec_next_unit;
    fn aec_cloakable(unit: usize) -> bool = civ_direct::aec_cloakable;
    fn aec_cloaked(unit: usize) -> bool = civ_direct::aec_cloaked;
    fn aec_checksum(effect: usize) -> i64 = civ_direct::aec_checksum;
    fn aec_template_count() -> usize = civ_direct::aec_template_count;
    fn aec_template_at(index: usize) -> usize = civ_direct::aec_template_at;
    fn aec_effect_index(effect: usize) -> i32 = ae_direct::aec_effect_index;
    fn aec_media_count() -> u64 = ae_direct::aec_media_count;
    fn aec_media_at(index: u64) -> usize = ae_direct::aec_media_at;
    fn aec_mem_new() -> usize = ae_direct::aec_mem_new;
    fn aec_mem_save(file: usize) = ae_direct::aec_mem_save;
    fn aec_mem_position(file: usize, out: EeScreensShimLongOut) = ae_direct::aec_mem_position;
    fn aec_mem_bytes(file: usize, out: EeScreensShimOut, length: usize) = ae_direct::aec_mem_bytes;
    fn aec_mem_free(file: usize) = ae_direct::aec_mem_free;
    fn aec_active() -> bool = ee_sim::app::capture::ee_app_capture_active;
    // the civilization capture (civ_capture.rs)
    fn civc_player(index: i64) -> usize = civ_direct::civc_player;
    fn civc_player_saved(player: usize) -> usize = civ_direct::civc_player_saved;
    fn civc_player_fields(player: usize) -> usize = civ_direct::civc_player_fields;
    fn civc_types_clear() = civ_direct::civc_types_clear;
    fn civc_collect(set: i64) = civ_direct::civc_collect;
    fn civc_types_count() -> usize = civ_direct::civc_types_count;
    fn civc_type_at(index: usize) -> i64 = civ_direct::civc_type_at;
    fn civc_class_upgrade(player: usize, kind: i64) -> usize = civ_direct::civc_class_upgrade;
    fn civc_media_count(player: usize) -> u64 = civ_direct::civc_media_count;
    fn civc_name_at() -> usize = str_direct::civc_name_at;
    fn civc_name_clear() = str_direct::civc_name_clear;
    fn civc_name(out: EeScreensShimOut) = str_direct::civc_name;
    fn civc_name_length() -> u32 = str_direct::civc_name_length;
    fn civc_civ(player: usize) -> usize = civ_direct::civc_civ;
    fn civc_civ_purchased_count(civ: usize) -> usize = civ_direct::civc_civ_purchased_count;
    fn civc_civ_purchased_at(civ: usize, index: usize) -> u32 = civ_direct::civc_civ_purchased_at;
    fn civc_civ_deferred_count(civ: usize) -> usize = civ_direct::civc_civ_deferred_count;
    fn civc_civ_deferred_at(civ: usize, index: usize) -> u32 = civ_direct::civc_civ_deferred_at;
    fn civc_civ_name(civ: usize, out: EeScreensShimOut) = civ_direct2::civc_civ_name;
    fn civc_civ_available(civ: usize) -> u32 = civ_direct::civc_civ_available;
    fn civc_civ_max(civ: usize) -> u32 = civ_direct::civc_civ_max;
    fn civc_civ_no_points(civ: usize) -> bool = civ_direct::civc_civ_no_points;
    fn civc_civ_unchanged(civ: usize) -> bool = civ_direct::civc_civ_unchanged;
    // EEUIShell.cpp's factories and bars (shell_factories.rs, UI lane round 12)
    fn sf_shell_op(control: usize, op: u32, a: i64, b: i64, f: EeScreensShimF32Out) -> i64 = tk_direct::sf_shell_op;
    fn sf_slot_set(control: usize, slot: u32, value: usize) = uit_direct::sf_slot_set;
    fn sf_slots(control: usize) -> usize = uit_direct::sf_slots;
    fn sf_bitmap_new() -> usize = obj_direct::bitmap_new;
    fn sf_normal_bitmap(table: usize, form: usize, left: f32, top: f32, right: f32, bottom: f32) -> usize = ui15a_direct::sf_normal_bitmap;
    fn sf_sound(id: u32) -> usize = ui14a_direct::sf_sound;
    fn sf_sound_load(sound: usize) = ui14a_direct::sf_sound_load;
    fn sf_sound_sample(sound: usize) -> usize = tk_direct::sf_sound_sample;
    fn sf_table_bg_opacity(table: usize) -> f32 = obj_direct::sf_table_bg_opacity;
    fn sf_table_always_dirty(table: usize) -> bool = obj_direct::sf_table_always_dirty;
    fn sf_table_font(table: usize) -> usize = obj_direct::sf_table_font;
    fn sf_set_always_dirty(control: usize, on: bool) = obj_direct::sf_set_always_dirty;
    fn sf_bg_color_of_table(control: usize, table: usize) = obj_direct::sf_bg_color_of_table;
    fn sf_bg_opacity(control: usize, opacity: f32) = obj_direct::sf_bg_opacity;
    fn sf_bold_font(font: usize) -> usize = ui15a_direct::sf_bold_font;
    fn sf_text_new(font: usize) -> usize = obj_direct::text_new;
    fn sf_table_setup_text(table: usize, text: usize) = ui15a_direct::sf_table_setup_text;
    fn sf_text_at_top_left(text: usize, control: usize) = obj_direct::sf_text_at_top_left;
    fn bars_rhombus_new() -> usize = tk_direct::bars_rhombus_new;
    fn bars_rhombus_free(rhombus: usize) = tk_direct::bars_rhombus_free;
    fn bars_rhombus_color(rhombus: usize, red: f32, green: f32, blue: f32) = tk_direct::bars_rhombus_color;
    fn bars_copy_text_rect(control: usize, out: EeScreensShimF32Out) = ui15a_direct::bars_copy_text_rect;
    fn bars_line_height(control: usize) -> u64 = ui15a_direct::bars_line_height;
    fn bars_rhombus_rect(rhombus: usize, left: f32, top: f32, right: f32, bottom: f32) = tk_direct::bars_rhombus_rect;
    fn bars_draw(control: usize, rhombus: usize) -> i64 = tk_direct::bars_draw;
    fn sf_icon_bar_new(table: usize, form: usize) -> usize = ui_make::sf_icon_bar_new;
    fn sf_chat_line_new(table: usize, form: usize, opacity_bits: i64) -> usize = ui_make::sf_chat_line_new;
    // the HUD classes' bodies (hud_bodies.rs, UI lane round 12)
    fn mfb_group_main(form: usize) = ui15a_direct::mfb_group_main;
    fn mfb_unit_info(form: usize) -> usize = uit_direct::mfb_unit_info;
    fn mfb_background_visible(background: usize) -> bool = tk_direct::mfb_background_visible;
    fn mfb_background_contains(background: usize, x: f32, y: f32) -> bool = tk_direct::mfb_background_contains;
    fn mfb_view_contains(x: f32, y: f32) -> bool = obj_direct::mfb_view_contains;
    fn mfb_grab_scroll_dereference(form: usize) = obj_direct::mfb_grab_scroll_dereference;
    fn mfb_release_grab_scroll() = cpp_direct::mfb_release_grab_scroll;
    fn mfb_wheel_zoom_dereference(form: usize) = obj_direct::mfb_wheel_zoom_dereference;
    fn mfb_scroll_dereference(form: usize) = obj_direct::mfb_scroll_dereference;
    fn mfb_mouse_click_dereference(form: usize) = obj_direct::mfb_mouse_click_dereference;
    fn mfb_lasso_dereference(form: usize) = obj_direct::mfb_lasso_dereference;
    fn mfb_destroy_error_section(form: usize) = ui15a_direct::mfb_destroy_error_section;
    fn mfb_group_delete(form: usize) = ui15a_direct::mfb_group_delete;
    fn mfb_poll_delete(form: usize) = ui14a_direct::mfb_poll_delete;
    fn mfb_build_dereference(form: usize) = obj_direct::mfb_build_dereference;
    fn mfb_calamity_dereference(form: usize) = obj_direct::mfb_calamity_dereference;
    fn mfb_unit_hack_delete(form: usize) = ui14a_direct::mfb_unit_hack_delete;
    fn upb_set_num_queued(button: usize, value: i64) = uit_direct::upb_set_num_queued;
    fn upb_set_level(button: usize, value: i64) = uit_direct::upb_set_level;
    fn upb_set_last_message(button: usize, value: u64) = uit_direct::upb_set_last_message;
    fn upb_set_cost_label(button: usize, label: usize) = uit_direct::upb_set_cost_label;
    fn upb_bg_opacity(button: usize, opacity: f32) = obj_direct::upb_bg_opacity;
    fn upb_border_opacity(button: usize, opacity: f32) = uit_sound::upb_border_opacity;
    fn upb_border_thickness(button: usize, thickness: u32) = uit_sound::upb_border_thickness;
    fn upb_set_disabled(button: usize, value: bool) = uit_direct::upb_set_disabled;
    fn upb_disabled(button: usize) -> bool = ui14a_direct::upb_disabled;
    fn upb_base_button_down(button: usize) = tk_direct::upb_base_button_down;
    fn upb_update_help(button: usize) = uit_direct::upb_update_help;
    fn upb_base_copy_data(button: usize) -> i64 = obj_direct::upb_base_copy_data;
    fn upb_cost_label(button: usize) -> usize = uit_direct::upb_cost_label;
    fn upb_label_dirty_rect(button: usize, label: usize) = obj_direct::upb_label_dirty_rect;
    fn upb_label_copy_data(label: usize) -> i64 = tk_direct::upb_label_copy_data;
    fn upb_base_draw_text(button: usize) -> i64 = obj_direct::upb_base_draw_text;
    fn upb_label_draw_text(label: usize) -> i64 = tk_direct::upb_label_draw_text;
    fn upb_can_upgrade(button: usize, unit: EeScreensShimPtrOut) -> bool = ui14a_direct::upb_can_upgrade;
    fn upb_base_mouse_over(button: usize) = tk_direct::upb_base_mouse_over;
    fn upb_capture(button: usize) = tk_direct::upb_capture;
    fn upb_button_down(button: usize) = tk_direct::upb_button_down;
    fn upb_label_set_dirty(label: usize) = obj_direct::upb_label_set_dirty;
    fn upb_base_set_dirty(button: usize, dirty: bool) = obj_direct::upb_base_set_dirty;
    fn cbb_setup_text(table: usize, list: usize) = civ_direct2::cbb_setup_text;
    fn cbb_set_header_colour(list: usize, red: f32, green: f32, blue: f32) = civ_direct::cbb_set_header_colour;
    fn cbb_set_select_upgrades_only(list: usize, value: bool) = civ_direct::cbb_set_select_upgrades_only;
    fn cbb_set_show_points(list: usize, value: bool) = civ_direct::cbb_set_show_points;
    fn cbb_set_tabable(list: usize, value: bool) = civ_direct::cbb_set_tabable;
    fn cbb_scroll_bg_colour(list: usize, red: f32, green: f32, blue: f32) = civ_direct::cbb_scroll_bg_colour;
    fn cbb_scroll_bg_opacity(list: usize, opacity: f32) = civ_direct::cbb_scroll_bg_opacity;
    fn cbb_lines_count(lines: usize) -> usize = civ_direct2::cbb_lines_count;
    fn cbb_line(lines: usize, index: usize, out: EeScreensShimOut) = civ_direct2::cbb_line;
    fn cbb_base_copy_data(list: usize) -> i64 = scr_direct::cbb_base_copy_data;
    fn cbb_selection(list: usize) -> u64 = civ_direct::cbb_selection;
    fn cbb_copied_no_selection(list: usize) = civ_direct::cbb_copied_no_selection;
    fn cbb_copy_header(list: usize) = civ_direct::cbb_copy_header;
    fn cbb_copy_show_points(list: usize) = civ_direct::cbb_copy_show_points;
    fn cbb_set_sort_lines(list: usize, value: bool) = civ_direct::cbb_set_sort_lines;
    // the civilization manager's bodies (civ_manager_obj.rs, UI lane round 12)
    fn civm_file_open(file: usize) -> i32 = civ_direct2::civm_file_open;
    fn civm_read_chunk(file: usize) -> i32 = civ_direct2::civm_read_chunk;
    fn civm_chunk_bytes(out: EeScreensShimOut) = civ_direct2::civm_chunk_bytes;
    fn civm_read_byte(file: usize) -> i32 = civ_direct2::civm_read_byte;
    fn civm_byte() -> u8 = civ_direct2::civm_byte;
    fn civm_file_close(file: usize) = civ_direct2::civm_file_close;
    fn civm_powers_cost() -> i64 = civ_direct2::civm_powers_cost;
    fn civm_purchased_count(player: usize) -> usize = civ_direct::civm_purchased_count;
    fn civm_purchased_data(player: usize) -> usize = civ_direct::civm_purchased_data;
    // the civilization file load (civ_load.rs, UI lane round 12)
    fn civl_directory(user: bool, out: EeScreensShimOut) = civ_direct2::civl_directory;
    fn civl_global_close() = civ_direct2::civl_global_close;
    fn civl_find(path: EeScreensShimText, out: EeScreensShimPtrOut) -> i32 = civ_direct2::civl_find;
    fn civl_spec_new() -> usize = civ_direct2::civl_spec_new;
    fn civl_global_volume() = civ_direct2::civl_global_volume;
    fn civl_global_directory(directory: EeScreensShimText) = civ_direct2::civl_global_directory;
    fn civl_global_file(file: EeScreensShimText) = civ_direct2::civl_global_file;
    fn civl_spec_assign_global(spec: usize) = civ_direct2::civl_spec_assign_global;
    fn civl_open(spec: usize) -> i32 = civ_direct2::civl_open;
    fn civl_length(spec: usize, out: EeScreensShimULongOut) -> i32 = civ_direct2::civl_length;
    fn civl_buffer_resize(size: u64) = civ_direct2::civl_buffer_resize;
    fn civl_read(spec: usize, size: u64) -> i32 = civ_direct2::civl_read;
    fn civl_buffer(out: EeScreensShimOut) = civ_direct2::civl_buffer;
    fn civl_set_name(name: usize, text: EeScreensShimText) = str_direct::civl_set_name;
    fn civl_message(text: EeScreensShimText) = civ_direct2::civl_message;
    fn civl_close(spec: usize) = civ_direct2::civl_close;
    fn civl_delete(spec: usize) = civ_direct2::civl_delete;
    fn civl_capture(name: EeScreensShimText, user: bool, result: i64, out_name: usize, upgrades: EeScreensShimText) = civ_direct2::civl_capture;
    // the settings form's display questions (display_modes.rs, UI lane round 12)
    fn disp_rasterizer_count() -> usize = es_direct::disp_rasterizer_count;
    fn disp_rasterizer_index(r: usize) -> u64 = es_direct::disp_rasterizer_index;
    fn disp_screen_count(r: usize) -> usize = es_direct::disp_screen_count;
    fn disp_screen_index(r: usize, s: usize) -> u64 = es_direct::disp_screen_index;
    fn disp_mode_count(r: usize, s: usize) -> usize = es_direct::disp_mode_count;
    fn disp_mode_width(r: usize, s: usize, m: usize) -> u64 = es_direct::disp_mode_width;
    fn disp_mode_height(r: usize, s: usize, m: usize) -> u64 = es_direct::disp_mode_height;
    fn disp_mode_refresh(r: usize, s: usize, m: usize) -> u64 = es_direct::disp_mode_refresh;
    fn disp_mode_bits(r: usize, s: usize, m: usize) -> u64 = es_direct::disp_mode_bits;
    fn disp_current_width(screen: u32) -> u64 = es_direct::disp_current_width;
    fn disp_current_height(screen: u32) -> u64 = es_direct::disp_current_height;
    fn disp_current_refresh(screen: u32) -> u64 = es_direct::disp_current_refresh;
    fn disp_current_bits(screen: u32) -> u64 = es_direct::disp_current_bits;
    fn disp_game_size(percent: u32, windowed: bool, width: EeScreensShimULongOut, height: EeScreensShimULongOut) = ui15a_direct::disp_game_size;
    // the attribute button's and the status button's bodies (hud_more.rs, UI lane round 13)
    fn att_new_text(attr: usize, font: usize) -> usize = obj_direct::att_new_text;
    fn att_text_transparent(attr: usize) = obj_direct::att_text_transparent;
    fn att_text_fg(attr: usize, color: usize) = obj_direct::att_text_fg;
    fn att_left(attr: usize) -> f32 = obj_direct::att_left;
    fn att_top(attr: usize) -> f32 = obj_direct::att_top;
    fn att_border(attr: usize) -> u32 = obj_direct::att_border;
    fn att_text_set_location(attr: usize, x: f32, y: f32) = obj_direct::att_text_set_location;
    fn att_base_copy_data(attr: usize) -> i64 = obj_direct::att_base_copy_data;
    fn att_queued(attr: usize) -> i64 = uit_direct::att_queued;
    fn att_level_text(attr: usize, text: EeScreensShimText) = obj_direct::att_level_text;
    fn att_set_show(attr: usize, show: bool) = uit_direct::att_set_show;
    fn att_show(attr: usize) -> bool = uit_direct::att_show;
    fn att_text_x(attr: usize) -> f32 = obj_direct::att_text_x;
    fn att_text_y(attr: usize) -> f32 = obj_direct::att_text_y;
    fn att_height(attr: usize) -> u32 = obj_direct::att_height;
    fn att_width(attr: usize) -> u32 = obj_direct::att_width;
    fn att_base_draw_text(attr: usize) -> i64 = obj_direct::att_base_draw_text;
    fn att_draw_level(attr: usize, left: f32, top: f32, right: f32, bottom: f32) -> i64 = obj_direct::att_draw_level;
    fn sbm_is_command(button: usize) -> bool = uit_direct::sbm_is_command;
    fn sbm_capture_mouse(button: usize) = tk_direct::sbm_capture_mouse;
    fn sbm_base_button_down(button: usize) = tk_direct::sbm_base_button_down;
    fn sbm_state(button: usize) -> u32 = uit_sound::sbm_state;
    fn sbm_hot_key_up(button: usize) = uit_globals::sbm_hot_key_up;
    fn sbm_base_tabbed_from(button: usize) = tk_direct::sbm_base_tabbed_from;
    fn mff_read_bool(file: usize, field: usize) -> i64 = ui15a_direct::mff_read_bool;
    fn mff_write_bool(file: usize, value: bool) -> i64 = ui15a_direct::mff_write_bool;
    fn mff_error_enter(form: usize) = obj_direct::mff_error_enter;
    fn mff_error_set(form: usize, index: u32, text: usize) = ui15a_direct::mff_error_set;
    fn mff_strings_changed(form: usize) = uit_direct::mff_strings_changed;
    fn mff_error_leave(form: usize) = obj_direct::mff_error_leave;
    // the free UI helpers' (ui_helpers.rs; EEScreens.cpp, EEUIManager.cpp)
    fn uh_translate(text: EeScreensShimText, id: u32, reference: bool) = str_direct::uh_translate;
    fn uh_form(id: u32) -> usize = scr_direct::uh_form;
    fn uh_comms_started() -> bool = es_direct::uh_comms_started;
    fn uh_comms_multiplayer() -> bool = es_direct::uh_comms_multiplayer;
    fn uh_has_scenario() -> bool = es_direct::uh_has_scenario;
    fn uh_is_campaign() -> bool = es_direct::uh_is_campaign;
    fn uh_intro_media_copy() = ui15a_direct::uh_intro_media_copy;
    fn uh_intro_media_prefix() = form_managers::uh_intro_media_prefix;
    fn uh_intro_has_media() -> bool = es_direct::uh_intro_has_media;
    fn uh_intro_set_loading_from_game(value: bool) = es_direct::uh_intro_set_loading_from_game;
    fn uh_intro_set_in_game(value: bool) = es_direct::uh_intro_set_in_game;
    fn uh_switch_to_form(form: usize) = es_direct::uh_switch_to_form;
    fn uh_in_game_form() -> bool = ui15a_direct::uh_in_game_form;
    fn uh_post_screen_shot(size: i32, plain: bool) = ui_make::uh_post_screen_shot;
}
