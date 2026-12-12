//! More of the screens' game calls (`ee_screenscpp_call`'s chain, `UI Events/EEScreens.cpp`) in Rust (UI lane
//! round 7), as `game_calls.rs`: the hot keys', the chat form's, the main game form's, the
//! post-game summary's, the loading screen's and the civilization choice's cases that were
//! more than one C++ statement, over the one-statement shims of [`Cpp`].

#[cfg(test)]
use crate::screens::chat::EE_SCREENS_OP_CH_SEND_KEYS;
use crate::screens::civ_choice::{EE_SCREENS_GAME_PDCS_CIVS, EE_SCREENS_GAME_PDCS_REQUEST};
use crate::screens::game_cpp::{Cpp, EeScreensShimOut as Out, EeScreensShimText as Text};
use crate::screens::hot_keys::{EE_SCREENS_GAME_HK_CENTER, EE_SCREENS_GAME_HK_PLAYER_EVENT};
use crate::screens::lobby_form::EE_SCREENS_GAME_LE_RANDOM_MAP_OPTIONS;
use crate::screens::main_game::{
    EE_SCREENS_GAME_MG_CLEAR_GHOSTS, EE_SCREENS_GAME_MG_DUMP_MEDIA, EE_SCREENS_GAME_MG_FOLLOW_LEAD,
    EE_SCREENS_GAME_MG_QUICK_SAVE, EE_SCREENS_GAME_MG_SELECTED_COMMAND, EE_SCREENS_GAME_MG_SET_FORMATION,
    EE_SCREENS_GAME_MG_SHIFT, EE_SCREENS_GAME_MG_TO_EDITOR,
};
use crate::screens::post_game::{
    EE_SCREENS_GAME_PGS_CAMPAIGN_CLEAR, EE_SCREENS_GAME_PGS_CAMPAIGN_SETUP, EE_SCREENS_GAME_PGS_REJOIN,
};
use crate::screens::splash::EE_SCREENS_GAME_SS_LOCK;

/// `TMGetTimeOfDay`'s `TMTime` (month 0-based, day, year, hour, minute, second).
#[repr(C)]
#[derive(Default)]
struct Time([u32; 6]);

fn time_of_day<C: Cpp + ?Sized>(c: &mut C) -> Time {
    let mut t = Time::default();
    c.time_of_day(&mut t as *mut Time as usize);
    t
}

/// The original chat form installed an edit trigger and a hot key together.
/// Live chat binds Enter to the navigation model in menus_ffi.
#[cfg(test)]
fn replay_chat_keys(c: &mut crate::screens::game_cpp::Fake, form: usize, a: u32) {
    const KEY_RETURN: u32 = 0x1c;
    let key = c.hot_key_new();
    let event = c.screen_event_new(a);
    c.hot_key_set_key(key, KEY_RETURN);
    c.hot_key_set_just_pressed(key, event);
    c.chat_set_enter_trigger(form, event);
    c.event_dereference(event);
    c.form_add_hot_key(form, key);
    c.hot_key_delete(key);
}

/// The ghost units cleared under their lock.
fn clear_ghosts<C: Cpp + ?Sized>(c: &mut C) {
    c.ghosts_lock_enter();
    c.world_clear_ghosts();
    c.ghosts_lock_leave();
}

/// The case of `op`, `None` for an op that is not here.
pub(crate) fn call<C: Cpp + ?Sized>(c: &mut C, form: usize, op: u32, a: u32, b: u32, cc: u32, d: u32) -> Option<u32> {
    Some(match op {
        // the hot keys' (hot_keys.rs)
        EE_SCREENS_GAME_HK_PLAYER_EVENT => {
            let action = c.player_event_new();
            c.post_action(action);
            c.action_dereference(action);
            0
        }
        EE_SCREENS_GAME_HK_CENTER => {
            // the camera on the unit, the mini map refreshed, the camera no longer following
            let (x, y, z) = (c.hot_key_unit_x(a), c.hot_key_unit_y(a), c.hot_key_unit_z(a));
            c.camera_set_changed();
            c.camera_set_location(x, y, z, false, true);
            c.mini_map_refresh();
            c.set_camera_following(false);
            0
        }
        // the main game form's (main_game.rs)
        EE_SCREENS_GAME_MG_CLEAR_GHOSTS => {
            clear_ghosts(c);
            0
        }
        EE_SCREENS_GAME_MG_DUMP_MEDIA => {
            // Media Dump.txt in the startup folder (replaced when a), the loaded media (and leaks when b) appended
            let file = c.spec_new();
            c.spec_set_volume_startup(file);
            c.spec_set_directory_startup(file, Text::of(b""));
            c.spec_set_file(file, Text::of(b"Media Dump.txt"));
            if a != 0 {
                c.spec_delete_file(file);
            }
            c.spec_create(file);
            let r = c.spec_fopen_append(file);
            if r == 0 {
                c.add_chat_log(Text::of(b"Dumped Media Information."), r);
                c.world_dump_media(file, b != 0);
                c.spec_close(file);
            }
            c.spec_delete(file);
            r as u32
        }
        EE_SCREENS_GAME_MG_SHIFT => {
            if a != 0 {
                c.send_enter_shift();
            } else {
                c.send_exit_shift();
            }
            0
        }
        EE_SCREENS_GAME_MG_TO_EDITOR => {
            // back from a test game to the scenario editor: the ghosts cleared, the player to the editor slot, the
            // simulation stopped, the editor switch and the pause posted
            c.protocol_clear();
            clear_ghosts(c);
            c.protocol_load();
            c.world_move_player_to_editor();
            c.physics_post(0x402);
            let r = c.post_enter_scenario_editor();
            c.post_pause_information(true);
            r as u32
        }
        EE_SCREENS_GAME_MG_QUICK_SAVE => {
            // the timestamped quick save (remembered in the settings) to every player
            let t = time_of_day(c);
            let extension = {
                let mut e = Vec::new();
                c.saved_game_extension(Out::of(&mut e));
                e
            };
            let [month, day, year, hour, minute, second] = t.0;
            let mut name = format!(
                "QuickSave {:4}.{:02}.{:02} - {:02}h.{:02}m.{:02}s",
                year,
                month.wrapping_add(1),
                day,
                hour,
                minute,
                second
            )
            .into_bytes();
            name.extend_from_slice(&extension);
            c.settings_set_last_quick_save(Text::of(&name));
            c.preferences_save();
            c.send_save_to_all(Text::of(&name));
            0
        }
        EE_SCREENS_GAME_MG_FOLLOW_LEAD => {
            let player = c.current_player();
            let lead = c.lead_unit_id(player as u64);
            let unit = c.world_unit(lead);
            c.camera_follow(unit, a != 0);
            if a == 0 {
                c.camera_set_changed();
            }
            0
        }
        EE_SCREENS_GAME_MG_SELECTED_COMMAND => {
            let unit = c.main_group_selected_unit();
            if unit == 0 || !c.unit_has_complex(unit) || !c.unit_has_class(unit) {
                return Some(0);
            }
            c.unit_class_command(unit, a)
        }
        EE_SCREENS_GAME_MG_SET_FORMATION => {
            // the selected group's formation, posted; the formation menu closed
            let formation = c.formation_new(a as i32);
            c.send_change_formation(a as i32);
            c.main_form_group_disable(8);
            c.main_form_background_visible(0x98, false);
            c.formation_set_b5c(formation);
            c.selected_group_set_formation(formation);
            c.formation_dereference(formation);
            0
        }
        // the post-game summary's (post_game.rs)
        EE_SCREENS_GAME_PGS_REJOIN => {
            if c.won_net() != 0 {
                c.won_rejoin_room(false);
            }
            0
        }
        EE_SCREENS_GAME_PGS_CAMPAIGN_SETUP => {
            c.pgs_campaign_first_from_civ();
            c.pgs_campaign_description();
            let open = c.pgs_campaign_is_demo() || c.pgs_campaign_is_learning();
            c.pgs_campaign_set_all_open(open);
            0
        }
        EE_SCREENS_GAME_PGS_CAMPAIGN_CLEAR => {
            c.pgs_campaign_set_name(Text::of(b""));
            c.pgs_campaign_set_first(Text::of(b""));
            c.pgs_campaign_set_description(Text::of(b""));
            0
        }
        // the loading screen's (splash.rs)
        EE_SCREENS_GAME_SS_LOCK => {
            if a != 0 {
                c.lobby_options_read_lock();
            } else {
                c.lobby_options_read_unlock();
            }
            0
        }
        // the civilization choice form's (civ_choice.rs)
        EE_SCREENS_GAME_PDCS_CIVS => {
            c.pdcs_civs_clear();
            c.pdcs_civs_get();
            c.pdcs_civs_count()
        }
        EE_SCREENS_GAME_PDCS_REQUEST => {
            let request = c.civ_request_new();
            if c.comms_multiplayer() {
                c.send_to_server(request);
            } else {
                c.message_execute(request);
                c.message_dereference(request);
            }
            0
        }
        // the lobby's game type: the options copied (the assignment checks each value) with load type 0, and back
        EE_SCREENS_GAME_LE_RANDOM_MAP_OPTIONS => {
            if !c.lobby_copy_exists() {
                c.lobby_copy_new();
            }
            c.lobby_copy_from_options();
            c.lobby_copy_clear_load_type();
            c.options_from_lobby_copy();
            0
        }
        _ => return crate::screens::screens_calls::call(c, form, op, a, b, cc, d),
    })
}

#[cfg(test)]
#[path = "game_calls_more_tests.rs"]
mod tests;
