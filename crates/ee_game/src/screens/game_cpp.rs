//! Screen host calls. The production implementation dispatches directly to Rust functions.
//! Tests use a recording fake generated from the same list of signatures.

use core::fmt;

/// A borrow of the caller's bytes, including any embedded NULs.
#[derive(Clone, Copy)]
pub struct EeScreensShimText<'a>(&'a [u8]);

impl<'a> EeScreensShimText<'a> {
    pub fn of(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }

    pub fn bytes(self) -> &'a [u8] {
        self.0
    }
}

impl fmt::Debug for EeScreensShimText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", String::from_utf8_lossy(self.0))
    }
}

/// An exclusive borrow for one append operation.
pub struct EeScreensShimOut<'a>(pub(super) &'a mut Vec<u8>);

impl<'a> EeScreensShimOut<'a> {
    pub fn of(out: &'a mut Vec<u8>) -> Self {
        Self(out)
    }
}

impl fmt::Debug for EeScreensShimOut<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("out")
    }
}

/// A number a shim writes (an out argument of the call it makes: `unsigned long&`, `FSFileSpec*&`, `int32_t*`).
macro_rules! out_types {
    ($($(#[$m:meta])* $name:ident: $t:ty),*) => {$(
        $(#[$m])*
        pub struct $name<'a>(pub &'a mut $t);

        impl<'a> $name<'a> {
            pub fn of(out: &'a mut $t) -> Self {
                $name(out)
            }
        }

        impl fmt::Debug for $name<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("out")
            }
        }

        impl ShimArg for $name<'_> {
            #[cfg(test)]
            fn fake(self, name: &'static str, fake: &mut Fake) {
                let v = fake.outs.get_mut(name).and_then(|q| if q.is_empty() { None } else { Some(q.remove(0)) });
                *self.0 = v.unwrap_or(0) as $t;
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
    EeScreensShimLongOut: i32
);

/// Cursor placement always writes a three-component point.
pub struct EeScreensShimF32Out<'a>(pub &'a mut [f32; 3]);

impl fmt::Debug for EeScreensShimF32Out<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("out")
    }
}

impl ShimArg for EeScreensShimF32Out<'_> {
    #[cfg(test)]
    fn fake(self, name: &'static str, fake: &mut Fake) {
        if let Some(queue) = fake.outs.get_mut(name).filter(|q| !q.is_empty()) {
            self.0[0] = queue.remove(0) as f32;
        }
    }
}

/// A shim's argument type (only the fake asks it).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) trait ShimArg: Sized + fmt::Debug {
    /// The fake's part of the call (an out text gets the fake's next text for the shim).
    #[cfg(test)]
    fn fake(self, _name: &'static str, _fake: &mut Fake) {}
}

use super::area_effect_lists::EffectList;
use ee_sim::tech::area_effect::EeAreaEffectList;
impl ShimArg for EffectList {}
impl ShimArg for EeAreaEffectList {}

use super::hud_direct::{BoxCallHead, EeScreensCursorRead as CursorRead, FormCallHead};

#[cfg(test)]
impl fmt::Debug for FormCallHead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("form")
    }
}
#[cfg(test)]
impl ShimArg for &FormCallHead {}
#[cfg(test)]
impl ShimArg for &mut FormCallHead {}

#[cfg(test)]
impl fmt::Debug for BoxCallHead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("box")
    }
}
#[cfg(test)]
impl ShimArg for &BoxCallHead {}
#[cfg(test)]
impl ShimArg for &mut BoxCallHead {}

#[cfg(test)]
impl fmt::Debug for CursorRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("cursor")
    }
}
#[cfg(test)]
impl ShimArg for &CursorRead {}
#[cfg(test)]
impl ShimArg for &mut CursorRead {}

macro_rules! plain_args {
    ($($t:ty),*) => { $(impl ShimArg for $t {})* };
}
plain_args!(u8, u32, i32, u64, i64, usize, isize, f32, bool, EeScreensShimText<'_>);

impl ShimArg for &mut Vec<u8> {
    #[cfg(test)]
    fn fake(self, name: &'static str, fake: &mut Fake) {
        if let Some(queue) = fake.texts.get_mut(name).filter(|q| !q.is_empty()) {
            self.extend(queue.remove(0));
        }
    }
}

impl ShimArg for &mut u32 {
    #[cfg(test)]
    fn fake(self, name: &'static str, fake: &mut Fake) {
        if let Some(queue) = fake.outs.get_mut(name).filter(|q| !q.is_empty()) {
            *self = queue.remove(0) as u32;
        }
    }
}

#[cfg(test)]
impl ShimArg for &mut f32 {
    fn fake(self, name: &'static str, fake: &mut Fake) {
        if let Some(queue) = fake.outs.get_mut(name).filter(|q| !q.is_empty()) {
            *self = queue.remove(0) as f32;
        }
    }
}

#[cfg(test)]
impl ShimArg for &crate::screens::lobby_form::LobbyPlayer {}

#[cfg(test)]
impl ShimArg for &mut bool {
    fn fake(self, name: &'static str, fake: &mut Fake) {
        if let Some(queue) = fake.outs.get_mut(name).filter(|q| !q.is_empty()) {
            *self = queue.remove(0) != 0;
        }
    }
}

#[cfg(test)]
impl ShimRet for ee_base::time::EeTimeOfDay {
    fn from_fake(_: i64) -> Self {
        Self::default()
    }
}

impl ShimArg for &mut i32 {
    #[cfg(test)]
    fn fake(self, name: &'static str, fake: &mut Fake) {
        if let Some(queue) = fake.outs.get_mut(name).filter(|q| !q.is_empty()) {
            *self = queue.remove(0) as i32;
        }
    }
}

impl ShimArg for EeScreensShimOut<'_> {
    #[cfg(test)]
    fn fake(self, name: &'static str, fake: &mut Fake) {
        self.0.fake(name, fake);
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

// Only the original call-trace tests need these methods. No live host dispatches
// the toolkit's layout, control creation or button calls any more.
#[cfg(test)]
macro_rules! recorded_calls {
    ($(fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*) => {
        #[expect(clippy::too_many_arguments, reason = "the test recorder mirrors the eight arguments of cu_execute")]
        impl Fake {
            $(pub(super) fn $name(&mut self, $($arg: $ty),*) $(-> $ret)? {
                let args: Vec<String> = vec![$(format!("{:?}", $arg)),*];
                self.log.push(format!("{}({})", stringify!($name), args.join(", ")));
                ShimRet::from_fake(self.next(stringify!($name)))
            })*
        }
    };
}

#[cfg(test)]
recorded_calls! {
    fn hot_key_new() -> usize;
    fn hot_key_set_key(key: usize, code: u32);
    fn hot_key_set_just_pressed(key: usize, event: usize);
    fn chat_set_enter_trigger(form: usize, event: usize);
    fn form_add_hot_key(form: usize, key: usize);
    fn hot_key_delete(key: usize);

    fn up_attribute(call: usize) -> i64;
    fn up_set_attribute(call: usize, value: i64);
    fn up_level(call: usize) -> i64;
    fn up_set_level(call: usize, value: i64);
    fn up_last_message(call: usize) -> i64;
    fn up_set_last_message(call: usize, value: i64);
    fn up_editor(call: usize) -> bool;
    fn up_disabled(call: usize) -> bool;
    fn up_set_disabled(call: usize, value: bool);
    fn up_editor_complex(call: usize) -> usize;
    fn up_step(call: usize, unit: usize) -> f32;
    fn up_cost_factor(call: usize, unit: usize) -> f32;
    fn up_text_cost(call: usize, node: usize, unit: usize, factor: f32);
    fn up_sound(which: u32);
    fn up_help_label(call: usize) -> usize;
    fn up_bg_opacity(call: usize, opacity: f32);
    fn up_border_opacity(call: usize, opacity: f32);
    fn upx_allowed(call: usize, a: i64, b: i64) -> i64;
    fn upx_can_buy(call: usize, a: i64, b: i64) -> i64;
    fn upx_editor_unit(call: usize, a: i64, b: i64) -> i64;
    fn upx_can_raise(call: usize, a: i64, b: i64) -> i64;
    fn upx_maxed(call: usize, a: i64, b: i64) -> i64;
    fn upx_level(call: usize, a: i64, b: i64) -> i64;
    fn upx_text_name(call: usize, a: i64, b: i64);
    fn upx_text_gain(call: usize, a: i64, b: i64);
    fn upx_text_string(call: usize, a: i64, b: i64);
    fn upx_out_append(call: usize, a: i64, b: i64);
    fn upx_out_set(call: usize, a: i64, b: i64);
    fn upx_base_help(call: usize, a: i64, b: i64);
    fn upx_upgrade(call: usize, a: i64, b: i64);
    fn upx_out_length(call: usize, a: i64, b: i64) -> i64;
    fn upx_refusal_interval(call: usize, a: i64, b: i64) -> i64;
    fn upx_time(call: usize, a: i64, b: i64) -> i64;
    fn upx_chat(call: usize, a: i64, b: i64);
    fn upx_update_help(call: usize, a: i64, b: i64);
    fn upx_pressed(call: usize, a: i64, b: i64) -> i64;
    fn upx_base_button_up(call: usize, a: i64, b: i64);
    fn upx_base_move(call: usize, a: i64, b: i64) -> i64;
    fn upx_help_text(call: usize, a: i64, b: i64);
    fn upx_contains(call: usize, a: i64, b: i64) -> i64;
    fn upx_release_mouse(call: usize, a: i64, b: i64);
    fn upx_dirty(call: usize, a: i64, b: i64);
    fn upx_border_thickness(call: usize, a: i64, b: i64);
    fn upb_disabled(button: usize) -> bool;
    fn upb_base_button_down(button: usize);
    fn upb_update_help(button: usize);
    fn upb_base_copy_data(button: usize) -> i64;
    fn upb_cost_label(button: usize) -> usize;
    fn upb_label_dirty_rect(button: usize, label: usize);
    fn upb_label_copy_data(label: usize) -> i64;
    fn upb_can_upgrade(button: usize, unit: EeScreensShimPtrOut) -> bool;
    fn upb_base_mouse_over(button: usize);
    fn upb_capture(button: usize);
    fn upb_button_down(button: usize);
    fn upb_label_set_dirty(label: usize);
    fn upb_base_set_dirty(button: usize, dirty: bool);
    fn cu_set_listener(cu: usize, listener: usize);
    fn cu_listener_reference(cu: usize);
    fn cu_always_dirty(cu: usize);
    fn cu_model_new(cu: usize);
    fn cu_model_reference(cu: usize);
    fn cu_load_texture() -> u64;
    fn cu_set_texture(cu: usize, texture: u64);
    fn cu_listener_dereference(cu: usize);
    fn cu_model_dereference(cu: usize);
    fn cu_texture_dereference(cu: usize);
    fn su_pick() -> usize;
    fn su_lasso_type(ctl: usize, unit: usize, mode: i64);
    fn su_unit_release(unit: usize);
    fn su_lasso_box(ctl: usize, left: f32, top: f32, right: f32, bottom: f32, mode: i64);
    fn su_click(ctl: usize, mode: u32);
    fn su_point_at(ctl: usize);
    fn su_lasso_in_rect(ctl: usize, left: f32, top: f32, right: f32, bottom: f32, mode: i64);
    fn su_click_execute(ctl: usize, x: f32, y: f32);
    fn su_left_down(ctl: usize) -> i64;
    fn cu_model_scale(ctl: usize, v: f32);
    fn cu_model_draw(ctl: usize, screen: u32);
    fn cu_bounds_reset();
    fn cu_group_bounds();
    fn cu_bounds_center();
    fn cu_center_x() -> f32;
    fn cu_center_y() -> f32;
    fn cu_execute(ctl: usize, x: f32, y: f32, hit: bool, modifiers: u64, facing: bool, angle: f32, dragged: bool);

    fn dlg_text_load(ids: u32);
    fn dlg_button_set_text(button: usize);
    fn dlg_rect_side(side: u32) -> f32;
    fn dlg_show_button(button: usize);
    fn dlg_button_text_color(button: usize);
    fn dlg_button_text_transparent(button: usize);
    fn dlg_window_width() -> f32;
    fn dlg_window_height() -> f32;
    fn dlg_layout_reset();
    fn dlg_layout_left(v: f32);
    fn dlg_layout_right(v: f32);
    fn dlg_layout_top(v: f32);
    fn dlg_layout_bottom(v: f32);
    fn dlg_layout_calculate(width: f32, height: f32);
    fn dlg_font16_height() -> f32;
    fn dlg_font_create(height: i32);
    fn dlg_font_release();
    fn dlg_button_font(button: usize);
    fn dlg_new_label(dialog: usize) -> usize;
    fn dlg_new_edit(dialog: usize) -> usize;
    fn dlg_new_button(dialog: usize, kind: u32, index: u32) -> usize;
    fn dlg_edit_selected_color(edit: usize);
    fn dlg_edit_bg_color(edit: usize);
    fn dlg_edit_cursor_color(edit: usize);
    fn dlg_float(index: u32) -> f32;
    fn dlg_box_set_layout(dialog: usize);
    fn dlg_new_background(dialog: usize) -> usize;
    fn dlg_delete(control: usize);
    fn dlg_scale_background(background: usize);
    fn dlg_pressed(button: usize) -> bool;
}

/// The production screen host.
#[cfg(not(test))]
pub(crate) struct Ffi;

#[cfg(not(test))]
use crate::gamecpp::persist_parts;
#[cfg(not(test))]
use crate::gamecpp::persist_save;
#[cfg(not(test))]
use crate::iced_ui::hud_model;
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
use crate::screens::cu_direct;
#[cfg(not(test))]
use crate::screens::editor_more_direct;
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
        /// The screen operations shared by the game and its recording fake.
        #[allow(clippy::too_many_arguments)]
        #[cfg_attr(test, allow(dead_code))]
        pub(crate) trait Cpp {
            $( fn $name(&mut self, $($arg: $ty),*) $(-> $ret)?; )*
        }

        #[cfg(not(test))]
        impl Cpp for Ffi {
            $( fn $name(&mut self, $($arg: $ty),*) $(-> $ret)? {
                $($sym)::+($($arg),*)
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
    fn event_dereference(event: usize) = crate::screens::game_event::release;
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
    fn intro_get_map(spec: usize) = es_direct::intro_get_map;
    fn intro_open_map() -> bool = es_direct::intro_open_map;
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
    fn remove_player_new(slot: u8) -> usize = fs_direct::remove_player_new;
    fn post_action(action: usize) = es_direct::post_action;
    fn action_dereference(action: usize) = crate::gamecpp::game_actions_cpp_host::release;
    fn won_net() -> usize = es_direct::won_net;
    fn won_clear_game_list() = es_direct::won_clear_game_list;
    fn won_rejoin_room(flag: bool) -> bool = es_direct::won_rejoin_room;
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
    fn server_refuse_boot(server: usize, player: &crate::screens::lobby_form::LobbyPlayer) = es_direct::server_refuse_boot;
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
    fn display_rasterizer_count() -> u32 = es_direct::display_rasterizer_count;
    fn display_rasterizer_name(index: u32, out: EeScreensShimOut) = es_direct::display_rasterizer_name;
    fn display_screen_count(rasterizer: u32) -> u32 = es_direct::display_screen_count;
    fn display_screen_name(rasterizer: u32, screen: u32, out: EeScreensShimOut) = es_direct::display_screen_name;
    fn rasterizer_count() -> u32 = es_direct::rasterizer_count;
    fn rasterizer_name(index: u32, out: EeScreensShimOut) = es_direct::rasterizer_name;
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
    fn last_auto_save(out: EeScreensShimOut) = es_direct::last_auto_save;
    fn last_quick_save(out: EeScreensShimOut) = es_direct::last_quick_save;
    fn open_save_game_file(name: EeScreensShimText, directory: EeScreensShimText, spec: EeScreensShimPtrOut) -> i32 = ui15a_direct::open_save_game_file;
    fn spec_set_file(spec: usize, file: EeScreensShimText) = fs_direct::spec_set_file;
    fn post_load_saved_game(spec: usize) = ui15a_direct::post_load_saved_game;
    fn display_message(text: EeScreensShimText, flag: bool) = scr_direct::display_message;
    fn campaign_extension(out: EeScreensShimOut) = str_direct::campaign_extension;
    fn campaign_error_reset() = str_direct::campaign_error_reset;
    fn campaign_load(file: EeScreensShimText) -> bool = ui15a_direct::campaign_load;
    fn send_connection_request(name: EeScreensShimText) = ui15a_direct::send_connection_request;
    fn spec_set_volume_startup(spec: usize) = fs_direct::spec_set_volume_startup;
    fn spec_set_directory_startup(spec: usize, directory: EeScreensShimText) = fs_direct::spec_set_directory_startup;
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
    fn mini_map_refresh() = crate::gamecpp::minimap::ee_gamecpp_minimap_refresh;
    fn set_camera_following(following: bool) = es_direct::set_camera_following;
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
    fn time_of_day() -> ee_base::time::EeTimeOfDay = crate::gamecpp::time_of_day;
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
    fn pdcs_civs_clear() = ui15a_direct::pdcs_civs_clear;
    fn pdcs_civs_get() = ui15a_direct::pdcs_civs_get;
    fn pdcs_civs_count() -> u32 = ui15a_direct::pdcs_civs_count;
    fn civ_request_new() -> usize = civ_direct2::civ_request_new;
    fn comms_multiplayer() -> bool = es_direct::comms_multiplayer;
    fn send_to_server(message: usize) = es_direct::send_to_server;
    fn message_execute(message: usize) = crate::lle::nemsg::execute;
    fn message_dereference(message: usize) = crate::lle::nemsg::release;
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
    fn mini_map() -> bool = crate::rts::minimap::installed;
    fn world_write_lock() = input_direct::world_write_lock;
    fn world_write_unlock() = input_direct::world_write_unlock;
    fn world_read_lock() = input_direct::world_read_lock;
    fn world_read_unlock() = input_direct::world_read_unlock;
    fn mini_map_redraw_all() = crate::gamecpp::minimap::ee_gamecpp_minimap_redraw_all;
    fn game_window_client_origin() = tk_direct::game_window_client_origin;
    fn rasterizer_screen_count() -> u32 = input_direct::rasterizer_screen_count;
    fn rasterizer_release_screen(index: u32) = ui15a_direct::rasterizer_release_screen;
    fn delete_effect_batch_buffers() = ee_render::gfx::effect_batch::release_vertices;
    fn rasterizer_deactivate() -> i32 = input_direct::rasterizer_deactivate;
    fn verify_rasterizer_deactivated(result: i32) = ui15a_direct::verify_rasterizer_deactivated;
    fn rasterizer_select(index: i32) = ui15a_direct::rasterizer_select;
    fn gfx_post_set_rasterizer(screen: i32) = gfx_direct::post_set_rasterizer;
    fn menu_width() -> u32 = obj_direct::menu_width;
    fn menu_height() -> u32 = ui14a_direct::menu_height;
    fn manager_lock_for_copy() = uit_direct::manager_lock_for_copy;
    fn manager_unlock_for_copy() = uit_direct::manager_unlock_for_copy;
    fn civ_choice_push() = crate::screens::civ_choice_ffi::push;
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
    fn mini_map_redraw() = crate::gamecpp::minimap::ee_gamecpp_minimap_redraw;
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
    fn gfx_push_ui_render_object() = gfx_direct::push_ui_render_object;
    fn request_redraw() = crate::frame::request_redraw;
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
    fn new_editor_quick_load() -> usize = editor_more_direct::new_editor_quick_load;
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
    // EEUIFMainGame.cpp's (main_form_calls.rs)
    fn mf_set_ui_state(rec: &FormCallHead, state: i32) = ui14a_direct::mf_set_ui_state;
    fn mf_has_wall(rec: &FormCallHead) -> bool = uit_direct::mf_has_wall;
    fn mf_wall_cancel(rec: &FormCallHead) = uit_direct::mf_wall_cancel;
    fn mf_gate_cancel(rec: &FormCallHead) = uit_direct::mf_gate_cancel;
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
    fn picked_owned_by_current(rec: &FormCallHead) -> bool = ui14a_direct::picked_owned_by_current;
    fn picked_owner_hostile(rec: &FormCallHead) -> bool = player_direct::picked_owner_hostile;
    fn picked_seen_by_current(rec: &FormCallHead) -> bool = ui15a_direct::picked_seen_by_current;
    fn mf_first_from_group(rec: &mut FormCallHead) -> bool = ui14a_direct::mf_first_from_group;
    fn mf_first_clear(rec: &mut FormCallHead) = uit_direct::mf_first_clear;
    fn mf_first_selected(rec: &mut FormCallHead) -> bool = ui15a_direct::mf_first_selected;
    fn mf_has_first(rec: &FormCallHead) -> bool = uit_direct::mf_has_first;
    fn first_distance_squared(rec: &FormCallHead, x: f32, y: f32, z: f32) -> f32 = ui15a_direct::first_distance_squared;
    fn first_min_range(rec: &FormCallHead) -> f32 = ui14a_direct::first_min_range;
    fn player_add_event(x: i64, y: i64, kind: i32) = ui15a_direct::player_add_event;
    fn ghost_count() -> u32 = uit_globals::ghost_count;
    fn ghost_can_place(ghost: u32) -> bool = uit_direct::ghost_can_place;
    fn ghost_type(ghost: u32) -> u32 = uit_direct::ghost_type;
    fn ghost_tile_x(ghost: u32) -> i64 = uit_direct::ghost_tile_x;
    fn ghost_tile_y(ghost: u32) -> i64 = uit_direct::ghost_tile_y;
    fn build_set_queued(rec: &FormCallHead, queued: bool) = uit_direct::build_set_queued;
    fn build_at(rec: &FormCallHead, x: f32, y: f32) = ui14a_direct::build_at;
    fn camera_clear_unit_a() = crate::gamecpp::camera_io::ee_screenscpp_camera_clear_unit_a;
    fn camera_clear_unit_b() = crate::gamecpp::camera_io::ee_screenscpp_camera_clear_unit_b;
    fn hack_update(rec: &FormCallHead, x: f32, y: f32) = ui14a_direct::hack_update;
    fn hack_point(rec: &FormCallHead, x: f32, y: f32) = ui14a_direct::hack_point;
    fn hack_place(rec: &FormCallHead, x: f32, y: f32) = ui14a_direct::hack_place;
    fn mf_mouse_x(rec: &FormCallHead) -> f32 = obj_direct::mf_mouse_x;
    fn mf_mouse_y(rec: &FormCallHead) -> f32 = obj_direct::mf_mouse_y;
    fn mf_mouse_mode(rec: &FormCallHead) -> i64 = uit_direct::mf_mouse_mode;
    fn cinematic_ending() -> bool = ui15a_direct::cinematic_ending;
    fn post_cinematic_screen_shot() = ui_make::post_cinematic_screen_shot;
    fn end_cinematic_event_new() -> usize = ui14a_direct::end_cinematic_event_new;
    fn mf_start_selection(rec: &FormCallHead) = ui15a_direct::mf_start_selection;
    fn mf_start_command(rec: &FormCallHead) = ui15a_direct::mf_start_command;
    fn mf_wall_build(rec: &FormCallHead) = uit_direct::mf_wall_build;
    fn mf_gate_build(rec: &FormCallHead, x: f32, y: f32, direction: i32) = uit_direct::mf_gate_build;
    fn mf_gate_create_ghost(rec: &FormCallHead) = ui14a_direct::mf_gate_create_ghost;
    fn gate_preview(x: f32, y: f32, direction: EeScreensShimLongOut) = ui15a_direct::gate_preview;
    fn mf_wall_update(rec: &FormCallHead) = ui15a_direct::mf_wall_update;
    fn mf_gate_update(rec: &FormCallHead) = ui15a_direct::mf_gate_update;
    fn mf_group_reset(rec: &FormCallHead) = ui14a_direct::mf_group_reset;
    fn mf_group_refresh(rec: &FormCallHead) = ui14a_direct::mf_group_refresh;
    fn mf_current_group(rec: &FormCallHead) -> u32 = uit_direct::mf_current_group;
    fn panel_group(rec: &FormCallHead, kind: u32, call: u32) = crate::screens::panel_groups_ffi::ee_screens_group_call;
    fn mf_group_wants_refresh(rec: &FormCallHead) -> bool = ui14a_direct::mf_group_wants_refresh;
    fn mf_pick(rec: &mut FormCallHead) -> usize = tk_direct::mf_pick;
    fn mf_picked_is_wall(rec: &FormCallHead) -> bool = uit_direct::mf_picked_is_wall;
    fn mf_picked_tile_x(rec: &FormCallHead) -> i64 = uit_direct::mf_picked_tile_x;
    fn mf_picked_tile_y(rec: &FormCallHead) -> i64 = uit_direct::mf_picked_tile_y;
    fn mouse_tile(x: EeScreensShimLongOut, y: EeScreensShimLongOut) = ui15a_direct::mouse_tile;
    fn mf_picked_dereference(rec: &FormCallHead) = obj_direct::mf_picked_dereference;
    fn mf_picked_clear(rec: &mut FormCallHead) = uit_direct::mf_picked_clear;
    fn mf_form_gate_create_ghost(rec: &FormCallHead) = ui14a_direct::mf_form_gate_create_ghost;
    fn gate_preview_at_mouse(direction: EeScreensShimLongOut) = ui15a_direct::gate_preview_at_mouse;
    fn mf_wall_start_x(rec: &FormCallHead) -> f32 = uit_direct::mf_wall_start_x;
    fn mf_wall_start_y(rec: &FormCallHead) -> f32 = uit_direct::mf_wall_start_y;
    fn team_wonder_countdown(team: u32, value: &mut u32) -> usize = crate::gamecpp::teams::ee_screenscpp_team_wonder_countdown;
    fn mf_info_set_text(rec: &FormCallHead) = tk_direct::mf_info_set_text;
    fn mf_info_unit_type(rec: &FormCallHead) -> u32 = uit_direct::mf_info_unit_type;
    fn unit_class_count() -> u32 = ui14a_direct::unit_class_count;
    fn unit_class_exists(kind: u32) -> bool = ui14a_direct::unit_class_exists;
    fn player_class_has_button(kind: u32) -> bool = tech_direct::player_class_has_button;
    fn mf_info_portrait_id(rec: &FormCallHead) -> i64 = ui15a_direct::mf_info_portrait_id;
    fn mf_info_load_sound(rec: &FormCallHead, sample: EeScreensShimULongOut, length: EeScreensShimULongOut) = ui15a_direct::mf_info_load_sound;
    fn mf_poll_new(rec: &FormCallHead, milliseconds: u32) = ui14a_direct::mf_poll_new;
    fn mf_poll_start(rec: &FormCallHead) = ui14a_direct::mf_poll_start;
    fn game_size_width() -> u32 = obj_direct::game_size_width;
    fn game_size_height() -> u32 = obj_direct::game_size_height;
    fn mf_scroll_new(rec: &FormCallHead) = ui14a_direct::mf_scroll_new;
    fn mf_scroll_set_edges(rec: &FormCallHead, left: f32, top: f32, right: f32, bottom: f32) = ui15a_direct::mf_scroll_set_edges;
    fn mf_mouse_click_new(rec: &FormCallHead) = ui14a_direct::mf_mouse_click_new;
    fn mf_lasso_new(rec: &FormCallHead) = ui14a_direct::mf_lasso_new;
    fn mf_build_new(rec: &FormCallHead) = ui14a_direct::mf_build_new;
    fn mf_calamity_new(rec: &FormCallHead) = ui14a_direct::mf_calamity_new;
    fn mf_add_hot_key(rec: &FormCallHead, key: u32, modifier1: u32, modifier2: u32, modifier3: u32, event1: usize, event2: usize, event3: usize, event4: usize, id: u32, flag: bool) = tk_direct::mf_add_hot_key;
    fn mf_unit_load(rec: &mut FormCallHead, unit: u32) = ui15a_direct::mf_unit_load;
    fn mf_unit(rec: &FormCallHead) -> usize = uit_direct::mf_unit;
    fn mf_ghost_of_node(rec: &FormCallHead) = ui15a_direct::mf_ghost_of_node;
    fn mf_ghost_of_calamity(rec: &FormCallHead) = ui15a_direct::mf_ghost_of_calamity;
    fn mf_gate_set_technology(rec: &FormCallHead, technology: i32) = uit_direct::mf_gate_set_technology;
    fn mf_gate_wall_type_from_node(rec: &FormCallHead) = ui14a_direct::mf_gate_wall_type_from_node;
    fn mf_gate_class_from_node(rec: &FormCallHead) = uit_direct::mf_gate_class_from_node;
    fn mf_gate_initialize(rec: &FormCallHead) = uit_direct::mf_gate_initialize;
    fn mf_wall_set_technology(rec: &FormCallHead, technology: i32) = uit_direct::mf_wall_set_technology;
    fn mf_wall_initialize(rec: &FormCallHead) = uit_direct::mf_wall_initialize;
    fn selected_count() -> u32 = uit_world::selected_count;
    fn mf_caster_first(rec: &mut FormCallHead) = ui14a_direct::mf_caster_first;
    fn mf_caster_clear(rec: &mut FormCallHead) = uit_direct::mf_caster_clear;
    fn mf_has_caster(rec: &FormCallHead) -> bool = uit_direct::mf_has_caster;
    fn mf_calamity_set(rec: &FormCallHead, calamity: i32) = ui14a_direct::mf_calamity_set;
    fn mf_calamity_set_caster(rec: &FormCallHead) = ui14a_direct::mf_calamity_set_caster;
    fn mf_calamity_target_kind(rec: &FormCallHead) -> i64 = ui14a_direct::mf_calamity_target_kind;
    fn mouse_shift_off() = uit_direct::mouse_shift_off;
    fn mouse_set_pointer(pointer: i32) = uit_direct::mouse_set_pointer;
    fn mouse_set_bounds(left: f32, top: f32, right: f32, bottom: f32) = tk_direct::mouse_set_bounds;
    fn server_unpause(server: usize) = ui14a_direct::server_unpause;
    fn graphics() -> usize = gfx_direct::graphics;
    fn gfx_clear_render_objects() = gfx_direct::clear_render_objects;
    fn mf_main_group_open(rec: &FormCallHead) = ui14a_direct::mf_main_group_open;
    fn mf_main_group_clear_l20(rec: &FormCallHead) = ui14a_direct::mf_main_group_clear_l20;
    fn post_graphics_all() = gfx_direct::post_graphics_all;
    fn gfx_fade_in(value: u32) = gfx_direct::fade_in;
    fn mf_media_load(rec: &FormCallHead) = ui14a_direct::mf_media_load;
    fn mf_old_media_unload(rec: &FormCallHead) = ui14a_direct::mf_old_media_unload;
    fn mf_fps(rec: &FormCallHead) -> f32 = ui15a_direct::mf_fps;
    // EEUIShell.cpp's (shell_calls.rs)
    fn sound_unload_media(sound: usize) = ui14a_direct::sound_unload_media;
    fn selected_first_unit() -> usize = uit_world::selected_first_unit;
    fn player_group(group: u32) -> usize = ui14a_direct::player_group;
    fn group_count(group: usize) -> u32 = uit_world::group_count;
    fn group_first_unit(group: usize) -> usize = uit_world::group_first_unit;
    fn send_saved_group_select(group: u32, center_camera: bool) = ui14a_direct::send_saved_group_select;
    fn send_saved_group_add_selection(group: u32) = ui14a_direct::send_saved_group_add_selection;
    fn send_saved_group_create(group: u32) = ui14a_direct::send_saved_group_create;
    fn send_saved_group_clear(group: u32) = ui14a_direct::send_saved_group_clear;
    fn unit_stats_button(unit: usize) -> usize = uit_direct::unit_stats_button;
    fn shim_tile_clear() = uit_pick::shim_tile_clear;
    fn shim_point_clear() = uit_pick::shim_point_clear;
    fn pick_tile_xy(x: f32, y: f32, tile_x: EeScreensShimLongOut, tile_y: EeScreensShimLongOut) -> bool = uit_pick::pick_tile_xy;
    fn shim_tile_exists() -> bool = uit_pick::shim_tile_exists;
    fn shim_tile_height() -> f32 = ui15a_direct::shim_tile_height;
    fn pick_map_location(x: f32, y: f32) = uit_pick::pick_map_location;
    fn pick_unit_or_tile(x: f32, y: f32) = uit_pick::pick_unit_or_tile;
    fn shim_point_x() -> f32 = uit_pick::shim_point_x;
    fn shim_point_y() -> f32 = uit_pick::shim_point_y;
    fn map_tile_height(x: u32, y: u32, height: &mut f32) -> bool = ui15a_direct::map_tile_height;
    fn mouse_x() -> f32 = input_direct::mouse_x;
    fn mouse_y() -> f32 = input_direct::mouse_y;
    fn view_left() -> f32 = obj_direct::view_left;
    fn view_top() -> f32 = obj_direct::view_top;
    fn view_right() -> f32 = obj_direct::view_right;
    fn view_bottom() -> f32 = obj_direct::view_bottom;
    // EEUIManager.cpp's (ui_manager_calls.rs)
    fn um_load_database(manager: usize) = ui15a_direct::um_load_database;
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
    fn um_player_name(id: u32, out: EeScreensShimOut) = ui15a_direct::um_player_name;
    fn lobby_player_reset(slot: u32) = ui15a_direct::lobby_player_reset;
    fn lobby_player_set_type(slot: u32, value: u32) = uit_lobby::lobby_player_set_type;
    fn lobby_player_set_slot(slot: u32, value: u32) = uit_lobby::lobby_player_set_slot;
    fn lobby_player_set_color(slot: u32, value: u32) = uit_lobby::lobby_player_set_color;
    fn lobby_player_set_citizens(slot: u32, value: u32) = uit_lobby::lobby_player_set_citizens;
    fn lobby_player_set_local(slot: u32, value: bool) = uit_lobby::lobby_player_set_local;
    fn lobby_player_set_ready(slot: u32, value: bool) = uit_lobby::lobby_player_set_ready;
    fn comms_start_loading() = es_direct::send_scenario_start_loading;
    fn loading_saved_game() -> bool = uit_direct::loading_saved_game;
    fn game_screen_active() -> bool = uit_direct::game_screen_active;
    fn um_editor_form(manager: usize) -> usize = obj_direct::um_editor_form;
    fn um_new_editor(manager: usize) = ui_make::um_new_editor;
    fn um_delete_editor(manager: usize) = ui_make::um_delete_editor;
    fn um_clear_editor(manager: usize) = uit_direct::um_clear_editor;
    // EEUIFMGStatusBox.cpp's (status_box_calls.rs)
    fn sb_name_empty_fill(call: &BoxCallHead) -> bool = ui15a_direct::sb_name_empty_fill;
    fn sb_name_empty(call: &BoxCallHead) -> bool = ui15a_direct::sb_name_empty;
    fn sb_text_class_name(call: &mut BoxCallHead) = ui14a_direct::sb_text_class_name;
    fn sb_text_stats_name(call: &mut BoxCallHead) = ui15a_direct::sb_text_stats_name;
    fn sb_is_gate_fill(call: &BoxCallHead) -> bool = uit_direct::sb_is_gate_fill;
    fn sb_is_gate(call: &BoxCallHead) -> bool = ui14a_direct::sb_is_gate;
    fn sb_gate_locked(call: &BoxCallHead) -> bool = uit_direct::sb_gate_locked;
    fn sb_suffix_clear() = str_direct::sb_suffix_clear;
    fn sb_suffix_locked() = str_direct::sb_suffix_locked;
    fn sb_suffix_unlocked() = str_direct::sb_suffix_unlocked;
    fn sb_text_append_suffix(call: &mut BoxCallHead) = tk_direct::sb_text_append_suffix;
    fn sb_text_civ(call: &mut BoxCallHead) = ui15a_direct::sb_text_civ;
    fn sb_verify_armor_count() = ui15a_direct::sb_verify_armor_count;
    fn sb_verify_count() = ui15a_direct::sb_verify_count;
    fn sb_class_armor(call: &BoxCallHead, index: i64) -> i64 = ui14a_direct::sb_class_armor;
    fn sb_stats_class_armor(call: &BoxCallHead, index: i64) -> i64 = uit_direct::sb_stats_class_armor;
    fn sb_stats_armor(call: &BoxCallHead, index: i64) -> f32 = uit_direct::sb_stats_armor;
    fn sb_complex_unit_type(call: &BoxCallHead) -> i64 = ui14a_direct::sb_complex_unit_type;
    fn sb_count_queued(call: &BoxCallHead, improvement: i64, kind: i64) -> i64 = ui14a_direct::sb_count_queued;
    // EEUIFMGStatusButton.cpp's (status_button_calls.rs)
    fn sbt_unit(index: i64) -> usize = uit_world::sbt_unit;
    fn sbt_unit_get_power(unit: usize) -> i64 = ui14a_direct::sbt_unit_get_power;
    fn sbt_unit_power(unit: usize) -> i64 = uit_direct::sbt_unit_power;
    fn sbt_unit_cloaked(unit: usize) -> bool = ui14a_direct::sbt_unit_cloaked;
    fn sbt_unit_is_priest(unit: usize) -> bool = ui14a_direct::sbt_unit_is_priest;
    fn sbt_conversion_cost(unit: usize) -> i64 = ui15a_direct::sbt_conversion_cost;
    fn sbt_first_category(rec: &FormCallHead) -> i64 = ui14a_direct::sbt_first_category;
    fn sbt_first_type(rec: &FormCallHead) -> i64 = ui14a_direct::sbt_first_type;
    fn sbt_send_unload(rec: &FormCallHead) = ui14a_direct::sbt_send_unload;
    fn sbt_game_resources() -> i64 = uit_direct::sbt_game_resources;
    fn sbt_game_clock() -> f32 = uit_globals::sbt_game_clock;
    fn sbt_world_long(constant: i64) -> i64 = uit_lobby::sbt_world_long;
    fn sbt_string_clear() = str_direct::sbt_string_clear;
    fn sbt_string_load(id: i64) = str_direct::sbt_string_load;
    fn sbt_chat_add_string() = tk_direct::sbt_chat_add_string;
    fn sbt_shift() -> bool = obj_direct::sbt_shift;
    fn sbt_node_kind(node: usize) -> i64 = uit_direct::sbt_node_kind;
    fn sbt_calamity_class(calamity: i64) -> usize = ui15a_direct::sbt_calamity_class;
    fn sbt_calamity_cost(calamity: usize) -> i64 = ui14a_direct::sbt_calamity_cost;
    fn sbt_class(index: i64) -> usize = ui14a_direct::sbt_class;
    fn sbt_class_is_land_building(class: usize) -> bool = ui14a_direct::sbt_class_is_land_building;
    fn sbt_class_naval_building(class: usize) -> bool = uit_direct::sbt_class_naval_building;
    fn sbt_class_upgrade_named(class: usize) -> bool = ui15a_direct::sbt_class_upgrade_named;
    fn sbt_class_population(class: usize) -> i64 = ui14a_direct::sbt_class_population;
    fn sbt_in_fanatic_set(unit: i64) -> bool = ui14a_direct::sbt_in_fanatic_set;
    fn sbt_text_string(rec: &mut FormCallHead, id: i64) = ui14a_direct::sbt_text_string;
    fn sbt_node_hot_key(node: usize) -> usize = uit_globals::sbt_node_hot_key;
    fn sbt_text_upgrade_name(rec: &mut FormCallHead, class: i64) = ui15a_direct::sbt_text_upgrade_name;
    fn sbt_text_length(rec: &FormCallHead) -> i64 = tk_direct::sbt_text_length;
    fn sbt_trade_price(resource: i64, buy: bool) -> i64 = ui14a_direct::sbt_trade_price;
    fn sbt_main_group_l1c(value: i64) = ui14a_direct::sbt_main_group_l1c;
    fn sbt_main_group_reset() = ui14a_direct::sbt_main_group_reset;
    // EEUIFMGMainGroup.cpp's (main_group_calls.rs)
    fn mg_remove_hot_keys(group: usize) = ui15a_direct::mg_remove_hot_keys;
    fn mg_hide(group: usize, control: u32) = tk_direct::mg_hide;
    fn mg_show(group: usize, control: u32) = tk_direct::mg_show;
    fn mg_cancel_hidden(group: usize) -> bool = tk_direct::mg_cancel_hidden;
    fn mg_mode(group: usize) -> i64 = ui15a_direct::mg_mode;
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
    fn mg_saved_groups_reset() = ui15a_direct::mg_saved_groups_reset;
    fn mg_remove_cloak(unit: usize) = ui14a_direct::mg_remove_cloak;
    fn mg_add_cloak(unit: usize) = ui14a_direct::mg_add_cloak;
    fn mg_box_fill(group: usize, unit: usize) = ui15a_direct::mg_box_fill;
    fn mg_box_refresh(group: usize, unit: usize) = ui15a_direct::mg_box_refresh;
    fn mg_box_hide(group: usize) = ui15a_direct::mg_box_hide;
    fn mg_box_queued(group: usize, unit: usize) = ui15a_direct::mg_box_queued;
    fn hud_icon_bar_update() -> bool = hud_model::refresh_icons;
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
    fn mm_modifiers() -> u32 = input_direct::mm_modifiers;
    fn mm_window_width() -> u32 = obj_direct::mm_window_width;
    fn mm_window_height() -> u32 = obj_direct::mm_window_height;
    fn mm_pixel_to_map(row: u32, column: u32) -> f32 = mm_direct::mm_pixel_to_map;
    fn mm_bounds_edge(edge: u32) -> f32 = mm_direct::mm_bounds_edge;
    fn mm_tile_exists(x: i64, y: i64) -> bool = ui14a_direct::mm_tile_exists;
    fn mm_pointer() -> i64 = uit_direct::mm_pointer;
    fn mm_map_width() -> i32 = uit_direct::mm_map_width;
    fn mm_map_height() -> i32 = uit_direct::mm_map_height;
    fn mm_map_size() -> i32 = uit_direct::mm_map_size;
    fn mm_update_map_to_pixel(row: u32, column: u32) -> f32 = mm_direct::mm_update_map_to_pixel;
    fn mm_set_bounds(left: f32, top: f32, right: f32, bottom: f32) = mm_direct::mm_set_bounds;
    fn mm_set_transformation() = mm_direct::mm_set_transformation;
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
    fn gt_world_campaign_name(out: &mut Vec<u8>) = crate::gamecpp::stats_history::ee_screenscpp_gt_world_campaign_name;
    fn gt_record_count() -> u32 = crate::gamecpp::stats_history::ee_screenscpp_gt_record_count;
    fn gt_record_name(index: u32, out: &mut Vec<u8>) = crate::gamecpp::stats_history::ee_screenscpp_gt_record_name;
    fn gt_map_type(options: usize, out: EeScreensShimOut) = es_direct::gt_map_type;
    // EEUICCommandUnits.cpp's (command_units_calls.rs)
    // EEScreens.cpp's lobby (lobby_calls.rs)
    fn lobby_header() -> usize = es_direct::lobby_header;
    fn lobby_header_options(header: usize) -> usize = ui15a_direct::lobby_header_options;
    fn lobby_copy() -> usize = es_direct::lobby_copy;
    fn game_options_ptr() -> usize = es_direct::game_options_ptr;
    fn options_player(options: usize, index: u32) -> usize = es_direct::options_player;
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
    fn pr_series_value(index: u32) -> u32 = crate::gamecpp::stats_history::ee_screenscpp_pr_series_value;
    // EEScreens.cpp's dispatcher chain (screens_calls.rs)
    fn sc_hk_update_selection() = es_direct::sc_hk_update_selection;
    fn sc_hk_reset_saved() = ui15a_direct::sc_hk_reset_saved;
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
    fn sc_pgs_set_page(page: i32) = scr_rec::sc_pgs_set_page;
    fn sc_pgs_protocol() = ui15a_direct::sc_pgs_protocol;
    fn sc_preferences_save() -> i32 = cpp_direct::sc_preferences_save;
    // (the shim sweep: Rust called directly, by its symbol)
    fn world_pause(pause: bool) -> i32 = crate::gamecpp::world::ee_gamecpp_world_pause;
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
    fn tp_question(text: EeScreensShimText) = scr_direct::tp_question;
    fn tp_message(text: EeScreensShimText, close: bool) = scr_direct::tp_message;
    fn tp_mg_chat_log(text: EeScreensShimText) = es_direct::tp_mg_chat_log;
    fn tp_ch_chat(text: EeScreensShimText) = es_direct::tp_ch_chat;
    fn tp_campaign_name(text: EeScreensShimText) = es_direct::tp_campaign_name;
    fn tp_campaign_description(text: EeScreensShimText) = es_direct::tp_campaign_description;
    fn tp_campaign_first(text: EeScreensShimText) = es_direct::tp_campaign_first;
    fn tp_load_saved_name(text: EeScreensShimText) = es_direct::tp_load_saved_name;
    fn tp_load_scenario_name(text: EeScreensShimText) = es_direct::tp_load_scenario_name;
    fn tp_save_message(text: EeScreensShimText) = es_direct::tp_save_message;
    fn tp_save_action(name: EeScreensShimText, description: EeScreensShimText) = ui15a_direct::tp_save_action;
    fn tp_save_question(post: u32, text: EeScreensShimText) = scr_direct::tp_save_question;
    fn tp_le_map_type(text: EeScreensShimText) = es_direct::tp_le_map_type;
    fn tp_le_send_map_type(value: u32, text: EeScreensShimText) = es_direct::tp_le_send_map_type;
    fn tp_ui_manager() -> usize = es_direct::tp_ui_manager;
    fn tp_go_question(yes: u32, text: EeScreensShimText) = scr_direct::tp_go_question;
    fn tp_pgs_file_name(text: EeScreensShimText) = str_direct::tp_pgs_file_name;
    fn tp_pgs_error_clear() = str_direct::tp_pgs_error_clear;
    fn tp_pgs_campaign_load() -> u32 = ui15a_direct::tp_pgs_campaign_load;
    fn tp_pgs_campaign_name(text: EeScreensShimText) = es_direct::tp_pgs_campaign_name;
    fn tp_ce_question(form: usize, index: u32, text: EeScreensShimText) = scr_direct::tp_ce_question;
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
    fn tt_engine_ai(choice: u64) -> usize = ui15a_direct::tt_engine_ai;
    fn tt_engine_ai_name(ai: usize, out: EeScreensShimOut) = ui15a_direct::tt_engine_ai_name;
    // EEScreens.cpp's root calls (screens_calls.rs)
    fn rc_resize_menu() = es_direct::rc_resize_menu;
    fn rc_srand_time() = crate::native_runtime::seed_ui_random_from_clock;
    fn rc_rand() -> u32 = crate::native_runtime::ui_random;
    fn rc_ui_music_volume(volume: f32) = scr_direct::rc_ui_music_volume;
    fn rc_music_start() = cpp_direct::rc_music_start;
    fn rc_music_stop() = cpp_direct::rc_music_stop;
    fn rc_mouse_sensitivity(value: f32) = cpp_direct::rc_mouse_sensitivity;
    fn rc_left_handed(left: bool) = ee_base::input::bindings::set_mouse_left_handed;
    fn rc_apply_port() = crate::gamecpp::preferences::apply_port_g_prefs;
    fn rc_mip_filter(mode: u32) = es_direct::rc_mip_filter;
    fn rc_texture_resolution(value: i32) = cpp_direct::rc_texture_resolution;
    fn rc_ambient(enabled: bool) = crate::gamecpp::ambient_io::game_set_enabled;
    fn rc_display_rasterizers() -> u32 = es_direct::rc_display_rasterizers;
    fn rc_display_screens(rasterizer: u32) -> u32 = es_direct::rc_display_screens;
    fn rc_external_lobby() = crate::won_glue::entry::start_external_lobby;
    fn rc_delete_editor(manager: usize) = crate::screens::ui_manager_calls::ffi::ee_screens_um_delete_editor;
    fn rc_create_editor(manager: usize) = crate::screens::ui_manager_calls::ffi::ee_screens_um_create_editor;
    fn rc_start_editor(manager: usize) = crate::screens::ui_manager_ffi::start_editor;
    fn rc_forget_main_form() = es_direct::rc_forget_main_form;
    fn rc_show_single_player() = cpp_direct::rc_show_single_player;
    fn rc_campaign_all_open(open: bool) = es_direct::rc_campaign_all_open;
    fn rc_save_send() = es_direct::rc_save_send;
    fn rc_save_post() = es_direct::rc_save_post;
    fn rc_open_saved_main_form() = es_direct::rc_open_saved_main_form;
    fn rc_si_get_scenario() -> u32 = es_direct::rc_si_get_scenario;
    fn rc_si_post_load() = ui15a_direct::rc_si_post_load;
    fn rc_campaign_update_checksum() = es_direct::rc_campaign_update_checksum;
    fn rc_le_disconnect() = es_direct::rc_le_disconnect;
    fn rc_le_save_last_options() = crate::gamecpp::preferences::set_last_lobby_options;
    fn rc_le_rule(which: u32, arg: u32) -> u32 = lobby_form::le_rule;
    fn rc_go_request_pause() = es_direct::rc_go_request_pause;
    fn rc_go_exit() = cpp_direct::rc_go_exit;
    // EEUIFMainGame.cpp's host whole (main_form_calls.rs)
    fn mf_gate_direction(rec: &FormCallHead) -> i64 = uit_direct::mf_gate_direction;
    fn mf_set_gate_direction(rec: &FormCallHead, value: i64) = uit_direct::mf_set_gate_direction;
    fn mf_wall_state(rec: &FormCallHead) -> i64 = uit_direct::mf_wall_state;
    fn mf_set_wall_state(rec: &FormCallHead, value: i64) = uit_direct::mf_set_wall_state;
    fn mf_tooltip_shadow(rec: &FormCallHead) -> bool = tk_direct::mf_tooltip_shadow;
    fn mf_set_tooltip_shadow(rec: &FormCallHead, value: bool) = tk_direct::mf_set_tooltip_shadow;
    fn mf_build_tech(rec: &FormCallHead) -> i64 = uit_direct::mf_build_tech;
    fn mf_set_build_tech(rec: &FormCallHead, value: i64) = ui14a_direct::mf_set_build_tech;
    fn mf_poll(rec: &FormCallHead) -> i64 = ui14a_direct::mf_poll;
    fn mf_scroll(rec: &FormCallHead) = ui14a_direct::mf_scroll;
    fn mf_tile_x(x: i64) = obj_direct::mf_tile_x;
    fn mf_tile_y(y: i64) = obj_direct::mf_tile_y;
    fn mf_find_gate_wall(direction: EeScreensShimLongOut) -> bool = ui15a_direct::mf_find_gate_wall;
    fn mf_clear_ghosts() = cpp_direct::world_clear_ghosts;
    fn mf_tiles_clear() = ui15a_direct::mf_tiles_clear;
    fn mf_tiles_add() = ui15a_direct::mf_tiles_add;
    fn mf_preview_wall_call(rec: &FormCallHead) = ui15a_direct::mf_preview_wall_call;
    fn mf_preview_wall_form(rec: &FormCallHead) = ui15a_direct::mf_preview_wall_form;
    fn mf_preview_placement_mouse() = ui15a_direct::mf_preview_placement_mouse;
    fn mf_population() -> i64 = ui14a_direct::mf_population;
    fn mf_population_limit() -> i64 = ui15a_direct::mf_population_limit;
    fn mf_num_teams() -> i64 = crate::gamecpp::teams::ee_screenscpp_mf_num_teams;
    fn mf_label_player_color(rec: &FormCallHead, control: i64, player: i64) = ui15a_direct::mf_label_player_color;
    fn mf_wonder_format() = str_direct::mf_wonder_format;
    fn mf_wonder_print(rec: &mut FormCallHead, player: i64, time: i64) = ui15a_direct::mf_wonder_print;
    fn mf_text_time(rec: &mut FormCallHead) = ui15a_direct::mf_text_time;
    fn mf_comms_paused() -> bool = ui14a_direct::mf_comms_paused;
    fn mf_has_teams() -> bool = crate::gamecpp::teams::ee_screenscpp_mf_has_teams;
    fn mf_pause_text(rec: &FormCallHead, value: i64) = ui14a_direct::mf_pause_text;
    fn mf_lag_status() -> i64 = uit_world::mf_lag_status;
    fn mf_lag_color(rec: &FormCallHead, control: i64, player: i64) = ui15a_direct::mf_lag_color;
    fn mf_has_instructions() -> bool = ui15a_direct::mf_has_instructions;
    fn mf_update_cursor(rec: &FormCallHead) = ui14a_direct::mf_update_cursor;
    fn mf_info_duration(rec: &FormCallHead) -> i64 = uit_direct::mf_info_duration;
    fn mf_chat_top(rec: &FormCallHead, value: i64) = ui14a_direct::mf_chat_top;
    fn mf_hide_messages(rec: &FormCallHead) = ui14a_direct::mf_hide_messages;
    fn mf_create_group(rec: &FormCallHead, index: i64) = ui14a_direct::mf_create_group;
    fn mf_new_unit_hack(rec: &FormCallHead) = ui14a_direct::mf_new_unit_hack;
    fn mf_wall_terminate(rec: &FormCallHead) = uit_direct::mf_wall_terminate;
    fn mf_gate_terminate(rec: &FormCallHead) = uit_direct::mf_gate_terminate;
    fn mf_node_load(rec: &mut FormCallHead, technology: i64) = ui14a_direct::mf_node_load;
    fn mf_has_node(rec: &FormCallHead) -> bool = uit_direct::mf_has_node;
    fn mf_node_class_exists(rec: &FormCallHead) -> bool = uit_direct::mf_node_class_exists;
    fn mf_can_produce(rec: &mut FormCallHead, technology: i64) -> i64 = ui14a_direct::mf_can_produce;
    fn mf_play_sound(sound: i64) = uit_sound::mf_play_sound;
    fn mf_chat_log_error(rec: &FormCallHead) = tk_direct::mf_chat_log_error;
    fn mf_selected_count() -> i64 = uit_world::mf_selected_count;
    fn mf_node_calamity(rec: &FormCallHead) -> i64 = uit_direct::mf_node_calamity;
    fn mf_calamity_load(rec: &mut FormCallHead, calamity: i64) = ui15a_direct::mf_calamity_load;
    fn mf_has_calamity(rec: &FormCallHead) -> bool = uit_direct::mf_has_calamity;
    fn mf_calamity_cast(rec: &FormCallHead) = ui14a_direct::mf_calamity_cast;
    fn mf_user_paused() -> bool = uit_direct::mf_user_paused;
    fn mf_master_volume() = uit_sound::mf_master_volume;
    fn mf_mouse_position(x: f32, y: f32) = input_direct::mf_mouse_position;
    fn mf_fill_hack(rec: &FormCallHead) = ui14a_direct::mf_fill_hack;
    fn mf_has_techs() -> bool = tech_direct::mf_has_techs;
    fn mf_text_epoch_title(rec: &mut FormCallHead) = ui14a_direct::mf_text_epoch_title;
    fn mf_media_old_load(rec: &mut FormCallHead) = ui14a_direct::mf_media_old_load;
    fn mf_has_media_old(rec: &FormCallHead) -> bool = uit_direct::mf_has_media_old;
    fn mf_player_media_id() -> i64 = tech_direct::mf_player_media_id;
    fn mf_using_carbon() -> bool = uit_direct::mf_using_carbon;
    fn mf_media_get(rec: &mut FormCallHead, media: i64) = ui14a_direct::mf_media_get;
    fn mf_has_media(rec: &FormCallHead) -> bool = uit_direct::mf_has_media;
    fn md_point_reset() = obj_direct::md_point_reset;
    fn md_point(rec: &mut FormCallHead, x: f32, y: f32) -> bool = ui15a_direct::md_point;
    fn md_point_x() -> f32 = obj_direct::md_point_x;
    fn md_point_y() -> f32 = obj_direct::md_point_y;
    fn md_point_z() -> f32 = obj_direct::md_point_z;
    fn md_point_xy(rec: &mut FormCallHead, x: f32, y: f32, tile_x: EeScreensShimLongOut, tile_y: EeScreensShimLongOut) -> bool = ui15a_direct::md_point_xy;
    fn md_tile_seen(rec: &FormCallHead) -> bool = ui15a_direct::md_tile_seen;
    fn md_pick(rec: &mut FormCallHead, x: f32, y: f32) -> bool = tk_direct::md_pick;
    fn md_can_be_attacked(rec: &FormCallHead) -> bool = ui14a_direct::md_can_be_attacked;
    fn md_has_picked(rec: &FormCallHead) -> bool = uit_direct::md_has_picked;
    fn md_in_wonder_set(rec: &FormCallHead) -> bool = ui14a_direct::md_in_wonder_set;
    fn md_damage(a: i64, b: i64) -> f32 = uit_direct::md_damage;
    fn md_is_caster(rec: &FormCallHead) -> bool = uit_direct::md_is_caster;
    fn md_in_range_set(value: bool) = obj_direct::md_in_range_set;
    fn md_can_convert(rec: &FormCallHead, unit: i64) -> bool = ui15a_direct::md_can_convert;
    fn md_in_range() -> bool = obj_direct::md_in_range;
    fn md_send_load_garrison(rec: &FormCallHead) = ui14a_direct::md_send_load_garrison;
    fn md_send_unload(rec: &FormCallHead, x: i64, y: i64) = ui14a_direct::md_send_unload;
    fn md_send_heal(rec: &FormCallHead) = ui14a_direct::md_send_heal;
    fn md_send_convert(rec: &FormCallHead, shielded: bool) = ui14a_direct::md_send_convert;
    fn md_send_rally(rec: &FormCallHead, x: f32, y: f32, kind: i64, flag: i64) = ui14a_direct::md_send_rally;
    fn md_order_at_none(x: f32, y: f32) = uit_globals::md_order_at_none;
    fn md_order_at_picked(rec: &FormCallHead, x: f32, y: f32) = ui15a_direct::md_order_at_picked;
    fn md_order_at_complex(rec: &FormCallHead, x: f32, y: f32) = ui15a_direct::md_order_at_complex;
    fn md_calamity_effect(rec: &FormCallHead, x: f32, y: f32, z: f32) = ui15a_direct::md_calamity_effect;
    fn md_preview(rec: &FormCallHead) = ui15a_direct::md_preview;
    fn md_calamity_check(rec: &FormCallHead, x: f32, y: f32) -> i64 = ui14a_direct::md_calamity_check;
    fn md_in_game_view(rec: &FormCallHead, x: f32, y: f32) -> bool = ui14a_direct::md_in_game_view;
    fn md_entity_enabled(rec: &FormCallHead, group: i64) -> bool = tk_direct::md_entity_enabled;
    fn md_set_entity_group(rec: &FormCallHead, group: i64) = ui14a_direct::md_set_entity_group;
    fn md_gate_clear(rec: &FormCallHead) = uit_direct::md_gate_clear;
    // EEUIShell.cpp's (shell_calls.rs)
    fn sh_ghost_count() -> u32 = uit_globals::sh_ghost_count;
    fn sh_ghosts_enter() = es_direct::ghosts_lock_enter;
    fn sh_ghosts_leave() = es_direct::ghosts_lock_leave;
    fn sh_ghost_turns(index: u32) -> bool = ui15a_direct::sh_ghost_turns;
    fn sh_tr_from_ghost(index: u32) = ui15a_direct::sh_tr_from_ghost;
    fn sh_tr_orient(angle: f32) = ui15a_direct::sh_tr_orient;
    fn sh_tr_to_ghost(index: u32) = ui15a_direct::sh_tr_to_ghost;
    fn sh_editor_selected_count() -> u32 = ui15a_direct::sh_editor_selected_count;
    fn sh_editor_selected(index: u32) -> usize = ui15a_direct::sh_editor_selected;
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
    fn sci_manager() -> usize = scr_direct::sci_manager;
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
    fn hud_blink(index: u32, enabled: bool) = hud_model::record_blink;
    fn hud_visible(index: u32, shown: bool) = hud_model::record_visible;
    fn sci_set_info_blinking(form: usize, blinking: bool) = scr_rec::sci_set_info_blinking;
    // EEUIBUpgrade.cpp's (upgrade_calls.rs)
    fn up_unit_type(unit: usize) -> i64 = ui14a_direct::up_unit_type;
    fn up_class_exists(unit_type: i64) -> bool = ui14a_direct::up_class_exists;
    fn up_class_technology(unit_type: i64) -> i64 = ui14a_direct::up_class_technology;
    fn up_node(technology: i64) -> usize = tech_direct::up_node;
    // EEUIFMainGame.cpp's unit hack (unit_hack_calls.rs)
    fn uh_class_exists(index: i32) -> bool = uit_direct::uh_class_exists;
    fn uh_class_enabled(index: i32) -> bool = uit_direct::uh_class_enabled;
    fn uh_class_placeable(index: i32) -> bool = uit_direct::uh_class_placeable;
    fn uh_class_name(index: i32, name: EeScreensShimOut) = ui15a_direct::uh_class_name;
    fn uh_control_value() -> i32 = input_direct::uh_control_value;
    fn uh_send_place(unit_type: i32, x: f32, y: f32, flag: i32) = ui14a_direct::uh_send_place;
    fn uh_point(x: f32, y: f32) -> bool = ui15a_direct::uh_point;
    fn uh_point_x() -> f32 = obj_direct::uh_point_x;
    fn uh_point_y() -> f32 = obj_direct::uh_point_y;
    fn uh_point_reset() = obj_direct::uh_point_reset;
    // the select control's ops (select_units_ops.rs; EEUICSelectUnits::RustOp until UI lane round 16)
    fn uh_class_count() -> i32 = ui14a_direct::uh_class_count;
    fn uh_class_category(index: i32) -> i32 = uit_direct::uh_class_category;
    fn uh_class_type(index: i32) -> i32 = uit_direct::uh_class_type;
    fn uh_tile(x: f32, y: f32) -> bool = ui14a_direct::uh_tile;
    fn uh_player_skipped(player: i32) -> bool = uit_world::uh_player_skipped;
    fn uh_local_player() -> i32 = ui14a_direct::uh_local_player;
    fn uh_send_load(unit_type: i32) = ui14a_direct::uh_send_load;
    fn uh_in_view(x: f32, y: f32) -> bool = obj_direct::uh_in_view;
    // EEUIFMainGame.cpp's cursor (cursor_calls.rs)
    fn cursor_on_map() -> bool = crate::iced_ui::cursor_on_map;
    fn cur_pick(ctx: &mut CursorRead, flags: u32) = tk_direct::cur_pick;
    fn cur_has_target(ctx: &CursorRead) -> bool = uit_direct::cur_has_target;
    fn cur_t_on_tile(ctx: &CursorRead) -> bool = uit_direct::cur_t_on_tile;
    fn cur_t_disabled(ctx: &CursorRead) -> bool = uit_direct::cur_t_disabled;
    fn cur_t_protected(ctx: &CursorRead) -> bool = ui14a_direct::cur_t_protected;
    fn cur_t_has_complex(ctx: &CursorRead) -> bool = ui14a_direct::cur_t_has_complex;
    fn cur_t_has_model(ctx: &CursorRead) -> bool = ui15a_direct::cur_t_has_model;
    fn cur_t_scale(ctx: &CursorRead) -> f32 = ui14a_direct::cur_t_scale;
    fn cur_t_default_point(ctx: &CursorRead, point: EeScreensShimF32Out) = ui15a_direct::cur_t_default_point;
    fn cur_t_place(ctx: &CursorRead, x: f32, y: f32, z: f32, aim: EeScreensShimF32Out) = ui15a_direct::cur_t_place;
    fn cur_t_tile_x(ctx: &CursorRead) -> i32 = ui14a_direct::cur_t_tile_x;
    fn cur_t_tile_y(ctx: &CursorRead) -> i32 = ui14a_direct::cur_t_tile_y;
    fn cur_t_tile_height(ctx: &CursorRead) -> f32 = ui14a_direct::cur_t_tile_height;
    fn cur_can_gather(ctx: &CursorRead, flags: u32) -> bool = ui15a_direct::cur_can_gather;
    fn cur_set_shielded(shielded: bool) = obj_direct::cur_set_shielded;
    fn cur_convert(ctx: &CursorRead, index: u32) -> bool = ui15a_direct::cur_convert;
    fn cur_shielded() -> bool = obj_direct::cur_shielded;
    fn cur_flags(ctx: &CursorRead) -> i32 = uit_direct::cur_flags;
    fn cur_in_view() -> bool = obj_direct::cur_in_view;
    fn cur_release(ctx: &CursorRead) = obj_direct::cur_release;
    fn cur_seen(ctx: &CursorRead) -> bool = ui15a_direct::cur_seen;
    fn cur_t_targetable(ctx: &CursorRead) -> bool = uit_direct::cur_t_targetable;
    fn cur_can_heal(ctx: &CursorRead) -> bool = ui15a_direct::cur_can_heal;
    fn cur_sel_air_base(ctx: &CursorRead, index: u32) -> bool = ui14a_direct::cur_sel_air_base;
    fn cur_sel_crusader(ctx: &CursorRead, index: u32) -> bool = ui14a_direct::cur_sel_crusader;
    fn cur_sel_priest(ctx: &CursorRead, index: u32) -> bool = ui14a_direct::cur_sel_priest;
    fn cur_sel_can_attack(ctx: &CursorRead, index: u32) -> bool = ui15a_direct::cur_sel_can_attack;
    fn cur_cargo_can_attack(ctx: &CursorRead, index: u32, cargo: u32) -> bool = ui15a_direct::cur_cargo_can_attack;
    // EEScreens.cpp's hot keys (screens_more_calls.rs)
    fn hk_target_reset() = es_direct::hk_target_reset;
    fn hk_location_at() -> bool = ui15a_direct::hk_location_at;
    fn hk_tile_at(x: EeScreensShimLongOut, y: EeScreensShimLongOut) = ui15a_direct::hk_tile_at;
    fn hk_target_x() -> f32 = es_direct::hk_target_x;
    fn hk_target_y() -> f32 = es_direct::hk_target_y;
    fn hk_units_clear() = es_direct::hk_units_clear;
    fn hk_units_push(unit: u64) = es_direct::hk_units_push;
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
    fn cbh_close_form() -> i32 = civ_direct2::cbh_close_form;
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
    // EECivilizationManager.cpp's simulation host and premade list (civ_manager_calls.rs)
    fn civh_set_exists(set: i64) -> bool = civ_direct::civh_set_exists;
    fn civh_class_count() -> i64 = civ_direct::civh_class_count;
    fn civh_set_contains(set: i64, kind: i64) -> bool = civ_direct::civh_set_contains;
    fn civh_class_listed(kind: i64) -> bool = civ_direct::civh_class_listed;
    fn civh_upgrade(player: i32, kind: i64) -> usize = civ_direct::civh_upgrade;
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
    fn cu_camera_zoom() -> f32 = uit_direct::cu_camera_zoom;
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
    // EEUIShell.cpp's icon bar (icon_bar_ops.rs)
    fn ib_class_transport(unit: usize) -> bool = ui14a_direct::ib_class_transport;
    fn ib_class_air_base(unit: usize) -> bool = ui14a_direct::ib_class_air_base;
    fn ib_class_paratrooper_bomber(unit: usize) -> bool = ui14a_direct::ib_class_paratrooper_bomber;
    fn ib_class_family(unit: usize) -> i64 = ui14a_direct::ib_class_family;
    fn ib_queued_goal(unit: usize, goal: u64) -> bool = ui15a_direct::ib_queued_goal;
    fn ib_goals_empty(unit: usize) -> bool = ui14a_direct::ib_goals_empty;
    fn ib_goal_front_none(unit: usize) -> bool = ui14a_direct::ib_goal_front_none;
    // EECBCivilizationFiles.cpp's (civ_file_calls.rs)
    fn civf_load(ctx: &mut crate::screens::civ_file_calls::CivFileContext, user: bool) -> i64 = civ_direct2::civf_load;
    fn civf_name_string(ctx: &mut crate::screens::civ_file_calls::CivFileContext, id: i64) = str_direct::civf_name_string;
    fn civf_civ_clear(ctx: &mut crate::screens::civ_file_calls::CivFileContext) = player_direct::civf_civ_clear;
    fn civf_civ_points_to_max(ctx: &mut crate::screens::civ_file_calls::CivFileContext) = player_direct::civf_civ_points_to_max;
    fn civf_civ_set_points_and_max(ctx: &mut crate::screens::civ_file_calls::CivFileContext, points: u64) = player_direct::civf_civ_set_points_and_max;
    fn civf_civ_set_name(ctx: &mut crate::screens::civ_file_calls::CivFileContext) = player_direct::civf_civ_set_name;
    fn civf_civ_cost(ctx: &mut crate::screens::civ_file_calls::CivFileContext, upgrade: u32) -> u32 = player_direct::civf_civ_cost;
    fn civf_civ_max_points(ctx: &mut crate::screens::civ_file_calls::CivFileContext) -> u64 = player_direct::civf_civ_max_points;
    fn civf_civ_buy(ctx: &mut crate::screens::civ_file_calls::CivFileContext, upgrade: u32) = player_direct::civf_civ_buy;
    fn civf_civ_set_points(ctx: &mut crate::screens::civ_file_calls::CivFileContext) = player_direct::civf_civ_set_points;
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
    fn uim_motd(ui: usize, a: usize, b: usize) = str_direct::uim_motd;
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
    fn ael_count(list: EffectList) -> usize = ae_direct::ael_count;
    fn ael_at(list: EffectList, index: usize) -> usize = ae_direct::ael_at;
    fn ael_strength(effect: usize) -> i64 = crate::screens::area_effect_ffi::ee_screens_ae_strength;
    fn ael_remove(list: EffectList, effect: usize) = ae_direct::ael_remove;
    fn ael_modify(effect: usize, kind: i32, value: i32, out: &mut i32) -> bool = crate::screens::area_effect_ffi::ee_screens_ae_modify;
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
    fn ae_template(effect: usize) -> usize = civ_direct::ae_template;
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
    fn aem_update_area_effects(unit: usize, elapsed: f32) = ae_direct::aem_update_area_effects;
    fn aem_effects_release(manager: usize) = ae_direct::aem_effects_release;
    fn aem_effects_erase(manager: usize) = ae_direct::aem_effects_erase;
    fn aem_effects_add(manager: usize, effect: usize) = ae_direct::aem_effects_add;
    fn aem_templates_count(manager: usize) -> usize = ae_direct::aem_templates_count;
    fn aem_template_at(manager: usize, index: usize) -> usize = ae_direct::aem_template_at;
    fn aem_templates_clear(manager: usize) = ae_direct::aem_templates_clear;
    fn aem_effect_new(t: usize) -> usize = ae_direct::aem_effect_new;
    fn aem_set_effect_player(effect: usize, unit: usize) = civ_direct::aem_set_effect_player;
    fn ael_replace(list: EffectList, kept: EeAreaEffectList) = ae_direct::ael_replace;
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
    fn aec_active() -> bool = ee_sim::app::capture::ee_app_capture_active;
    // the civilization capture (civ_capture.rs)
    fn civc_player(index: i64) -> usize = civ_direct::civc_player;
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
    // the HUD classes' bodies (hud_bodies.rs, UI lane round 12)
    fn mfb_group_main(form: usize) = ui15a_direct::mfb_group_main;
    fn mfb_release_grab_scroll() = cpp_direct::mfb_release_grab_scroll;
    fn mfb_scroll_dereference(form: usize) = obj_direct::mfb_scroll_dereference;
    fn mfb_mouse_click_dereference(form: usize) = obj_direct::mfb_mouse_click_dereference;
    fn mfb_lasso_dereference(form: usize) = obj_direct::mfb_lasso_dereference;
    fn mfb_group_delete(form: usize) = ui15a_direct::mfb_group_delete;
    fn mfb_poll_delete(form: usize) = ui14a_direct::mfb_poll_delete;
    fn mfb_build_dereference(form: usize) = obj_direct::mfb_build_dereference;
    fn mfb_calamity_dereference(form: usize) = obj_direct::mfb_calamity_dereference;
    fn mfb_unit_hack_delete(form: usize) = ui14a_direct::mfb_unit_hack_delete;
    // the civilization manager's bodies (civ_manager_obj.rs, UI lane round 12)
    fn civm_file_open(file: usize) -> i32 = civ_direct2::civm_file_open;
    fn civm_read_chunk(file: usize) -> i32 = civ_direct2::civm_read_chunk;
    fn civm_chunk_bytes(out: EeScreensShimOut) = civ_direct2::civm_chunk_bytes;
    fn civm_read_byte(file: usize) -> i32 = civ_direct2::civm_read_byte;
    fn civm_byte() -> u8 = civ_direct2::civm_byte;
    fn civm_file_close(file: usize) = civ_direct2::civm_file_close;
    fn civm_powers_cost() -> i64 = civ_direct2::civm_powers_cost;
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
    // the status button's bodies (hud_more.rs, UI lane round 13)
    fn mff_read_bool(file: usize, field: &mut bool) -> i64 = ui15a_direct::mff_read_bool;
    fn mff_write_bool(file: usize, value: bool) -> i64 = ui15a_direct::mff_write_bool;
    // the free UI helpers' (ui_helpers.rs; EEScreens.cpp, EEUIManager.cpp)
    fn uh_translate(text: EeScreensShimText, id: u32, reference: bool) = str_direct::uh_translate;
    fn uh_comms_started() -> bool = es_direct::uh_comms_started;
    fn uh_comms_multiplayer() -> bool = es_direct::uh_comms_multiplayer;
    fn uh_has_scenario() -> bool = es_direct::uh_has_scenario;
    fn uh_is_campaign() -> bool = es_direct::uh_is_campaign;
    fn uh_intro_media_copy() = ui15a_direct::uh_intro_media_copy;
    fn uh_intro_media_prefix() = form_managers::uh_intro_media_prefix;
    fn uh_intro_has_media() -> bool = es_direct::uh_intro_has_media;
    fn uh_intro_set_loading_from_game(value: bool) = es_direct::uh_intro_set_loading_from_game;
    fn uh_intro_set_in_game(value: bool) = es_direct::uh_intro_set_in_game;
    fn uh_switch_to_form(id: u32) = es_direct::uh_switch_to_form;
    fn uh_open_form(id: u32) = es_direct::uh_open_form;
    fn uh_current_form_is(id: u32) -> bool = es_direct::uh_current_form_is;
    fn uh_in_game_form() -> bool = ui15a_direct::uh_in_game_form;
    fn uh_post_screen_shot(size: i32, plain: bool) = ui_make::uh_post_screen_shot;
}
