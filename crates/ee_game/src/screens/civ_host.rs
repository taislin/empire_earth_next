//! The civilization builder's host whole (UI lane round 11): every op of the C++ `ee_screenscpp_cb`
//! (`Civilization Builder/EECivilizationBuilder.cpp`) and of `EECBUIListBox::HostOp` (the list's half,
//! `EE_SCREENS_CBW_L_*`) in Rust over one-statement C++ shims (`ee_screenscpp_cbh_*`, `ee_screenscpp_cbl_*`), with
//! the civilization tables' queries read from `ee_sim::tech::civ` directly. `civ_whole_ffi.rs`' host calls
//! [`op`] with the FFI shims; the tests run it on the recording fake.

use ee_sim::tech::civ;

use crate::screens::civ_load::load_civilization;
use crate::screens::civ_whole::*;
use crate::screens::game_cpp::{Cpp, EeScreensShimOut, EeScreensShimText};

/// The text up to its first NUL (the C++ cases' `UWideString(theBytes.c_str())`).
fn c_str(text: &[u8]) -> &[u8] {
    text.iter().position(|&b| b == 0).map_or(text, |n| &text[..n])
}

/// The main game form's civilization builder button (0) or the large builder alert (else) (`EECBMainButton`).
fn main_button<C: Cpp + ?Sized>(c: &mut C, which: i64) -> usize {
    if which != 0 {
        return c.cbh_main_alert_button();
    }
    let id = c.cbh_main_game_form_id();
    let form = c.cbh_form(id);
    if form == 0 {
        0
    } else {
        c.cbh_main_builder_button(form)
    }
}

/// The push of a model-backed screen's form `form` (its screen and its open event).
fn push_model_backed(form: u32) {
    #[cfg(not(test))]
    if form == FORM_CHOICE as u32 {
        crate::screens::civ_choice_ffi::push();
    }
    #[cfg(test)]
    let _ = form;
}

/// The op `op` (`EE_SCREENS_CBW_*`) on `p` with `a`, `b`, `cc` and `text`; its texts and values in `out`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn op<C: Cpp + ?Sized>(
    c: &mut C,
    op: u32,
    p: usize,
    a: i64,
    b: i64,
    cc: i64,
    text: &[u8],
    out: &mut EeScreensCbOut,
) -> i64 {
    let t = EeScreensShimText::of(c_str(text));
    match op {
        // a model-backed screen's form is never created: its screen pushed (and its open event run), found on the
        // screen stack, its events its own
        EE_SCREENS_CBW_PUSH if !crate::iced_ui::creates_toolkit_form(a as u32) => {
            push_model_backed(a as u32);
            0
        }
        EE_SCREENS_CBW_CURRENT_IS if !crate::iced_ui::creates_toolkit_form(a as u32) => {
            (crate::iced_ui::nav_top_form() == Some(a as u32)) as i64
        }
        EE_SCREENS_CBW_FORM_EVENTS if !crate::iced_ui::creates_toolkit_form(a as u32) => 0,
        EE_SCREENS_CBW_CLOSE_FORM => c.cbh_close_form() as i64,
        EE_SCREENS_CBW_STRING => {
            let result = c.cbh_string_load(a as u32);
            c.cbh_string_out(EeScreensShimOut::of(&mut out.text));
            result as i64
        }
        EE_SCREENS_CBW_PERCENT => {
            c.cbh_format_percent();
            c.cbh_print_float(f32::from_bits(a as u32));
            c.cbh_string_out(EeScreensShimOut::of(&mut out.text));
            0
        }
        EE_SCREENS_CBW_RESERVED => {
            let name = c_str(text);
            let reserved = civ::with_tables(|t| {
                t.civilizations.iter().any(|entry| {
                    let file: Vec<u8> = entry.mFileName.iter().take_while(|&&b| b != 0).map(|&b| b as u8).collect();
                    file.eq_ignore_ascii_case(name)
                })
            });
            if !reserved {
                return 0;
            }
            c.cbh_format_reserved();
            c.cbh_print_text(t);
            c.cbh_string_out(EeScreensShimOut::of(&mut out.text));
            1
        }
        EE_SCREENS_CBW_LOOKUP_LEVEL => {
            let upgrade = a as u32;
            let level = civ::with_tables(|t| t.category_level(upgrade >> 16, upgrade & 0xffff));
            let (value, bonus) = level.as_ref().map_or((0.0f32, 0.0f32), |l| (l.mValue, l.mBonus));
            out.values.push(value.to_bits() as i64);
            out.values.push(bonus.to_bits() as i64);
            level.is_some() as i64
        }
        EE_SCREENS_CBW_EXTRA_COST => civ::with_tables(|t| t.extra_cost(a as u32)) as i64,
        EE_SCREENS_CBW_CATEGORY_NAME_ID => {
            let id = civ::with_tables(|t| t.category(a as u32).map(|category| category.mNameID));
            out.values.push(id.unwrap_or(0) as i64);
            id.is_some() as i64
        }
        EE_SCREENS_CBW_LEVEL_NAME_ID => civ::ee_tech_civ_level_name_id(a as u32) as i64,
        EE_SCREENS_CBW_IS_POWER_LEVEL => civ::ee_tech_civ_is_power_level(a as u32) as i64,
        EE_SCREENS_CBW_ALL_UPGRADES => {
            let upgrades = civ::with_tables(civ::CivTables::upgrades);
            out.values.extend(upgrades.into_iter().map(|u| u as i64));
            0
        }
        EE_SCREENS_CBW_UPGRADE_KEY => {
            let key = civ::with_tables(|t| t.upgrade_key(&civ::rules(), a as u32));
            out.text.extend_from_slice(key.as_deref().unwrap_or_default());
            key.is_some() as i64
        }
        EE_SCREENS_CBW_QUOTE => {
            c.cbh_quote(EeScreensShimText::of(text), EeScreensShimOut::of(&mut out.text));
            0
        }
        // the civilization's cost members (ee/EECivilization.h: the manager's tables, its purchased upgrades)
        EE_SCREENS_CBW_C_BASE_COST => ee_sim::tech::civilization::ee_tech_civ_base_cost(a as u32) as i32 as i64,
        EE_SCREENS_CBW_C_EXTRA_COST => civ::ee_tech_civ_extra_cost(a as u32) as i64,
        EE_SCREENS_CBW_C_COMPUTE => (a as i32).wrapping_add((b as i32).wrapping_mul(cc as i32)) as i64,
        EE_SCREENS_CBW_C_COUNT => {
            let list: Vec<u32> = (0..c.cbh_civ_purchased_count(p)).map(|i| c.cbh_civ_purchased(p, i)).collect();
            civ::ee_tech_civ_count_in_category(a as u32, &list) as i64
        }
        EE_SCREENS_CBW_C_AVAILABLE => c.cbh_civ_available(p) as i64,
        EE_SCREENS_CBW_C_UNCHANGED => c.cbh_civ_unchanged(p) as i64,
        EE_SCREENS_CBW_C_MAX => c.cbh_civ_max(p) as i64,
        EE_SCREENS_CBW_C_PURCHASED => {
            let count = c.cbh_civ_purchased_count(p);
            for i in 0..count {
                let upgrade = c.cbh_civ_purchased(p, i);
                out.values.push(upgrade as i64);
            }
            0
        }
        EE_SCREENS_CBW_C_NAME => {
            c.cbh_civ_name(p, EeScreensShimOut::of(&mut out.text));
            0
        }
        // the name's bytes, then the upgrades (little-endian u32s)
        EE_SCREENS_CBW_REQUEST => {
            let split = (b as usize).min(text.len());
            let name = c_str(&text[..split]);
            let upgrades = &text[split..split + (text.len() - split) / 4 * 4];
            let message = c.cbh_request_new(a as u8, EeScreensShimText::of(name), EeScreensShimText::of(upgrades));
            if c.cbh_multiplayer() {
                c.cbh_send_server(message);
            } else {
                c.cbh_message_execute(message);
                c.cbh_message_release(message);
            }
            0
        }
        EE_SCREENS_CBW_MULTIPLAYER => c.cbh_multiplayer() as i64,
        EE_SCREENS_CBW_GAME_RESULT => c.cbh_game_result() as i64,
        EE_SCREENS_CBW_PAUSE => c.cbh_pause() as i64,
        EE_SCREENS_CBW_UNPAUSE => c.cbh_unpause() as i64,
        EE_SCREENS_CBW_PLAYER_CIV => {
            let player = c.cbh_current_player();
            if player == 0 {
                0
            } else {
                c.cbh_player_civ(player) as i64
            }
        }
        EE_SCREENS_CBW_PLAYER_ID => c.cbh_player_id() as i64,
        EE_SCREENS_CBW_PLAYER_FLAG => {
            if a == 0 {
                c.cbh_civ_chosen() as i64
            } else {
                c.cbh_civ_locked() as i64
            }
        }
        EE_SCREENS_CBW_SET_PLAYER_FLAG => {
            if a == 0 {
                c.cbh_set_civ_chosen(b != 0);
            } else {
                c.cbh_set_civ_locked(b != 0);
            }
            0
        }
        EE_SCREENS_CBW_FREE_CAMERA => c.cbh_free_camera() as i64,
        EE_SCREENS_CBW_CAN_BUY => c.cbh_can_buy() as i64,
        EE_SCREENS_CBW_CAMPAIGN_NAME => {
            c.cbh_string_clear();
            let found = c.cbh_campaign_name();
            if found {
                c.cbh_string_out(EeScreensShimOut::of(&mut out.text));
            }
            found as i64
        }
        EE_SCREENS_CBW_CUSTOM_CIVS => c.cbh_custom_civs() as i64,
        EE_SCREENS_CBW_SOUND_LOAD => {
            let name: &[u8] = if a != 0 { b"sounds\\button2.wav" } else { b"sounds\\button1.wav" };
            c.cbh_sound_load(EeScreensShimText::of(name)) as i64
        }
        EE_SCREENS_CBW_SOUND_UNLOAD => {
            c.cbh_sound_unload(a as u32);
            0
        }
        EE_SCREENS_CBW_SOUND_PLAY => {
            c.cbh_sound_play(a as u32);
            0
        }
        EE_SCREENS_CBW_MESSAGE => {
            c.cbh_message(t);
            0
        }
        EE_SCREENS_CBW_QUESTION => {
            let answer = match a {
                EE_SCREENS_CBW_ANSWER_WRITE => 0,
                EE_SCREENS_CBW_ANSWER_DELETE => 1,
                _ => 2,
            };
            c.cbh_question(t, p, answer);
            0
        }
        EE_SCREENS_CBW_BLINK_FLAG => {
            c.cbh_set_blink_flag(a != 0);
            0
        }
        EE_SCREENS_CBW_MAIN_BUTTON => (main_button(c, a) != 0) as i64,
        EE_SCREENS_CBW_MAIN_BLINK => {
            let button = main_button(c, a);
            c.cbh_button_blink(button, b != 0);
            0
        }
        EE_SCREENS_CBW_MAIN_DISPLAY => {
            let button = main_button(c, a);
            c.control_set_display_mode(button, (b != 0) as u32);
            0
        }
        EE_SCREENS_CBW_F_DIRECTORY => {
            c.cbh_f_volume();
            c.cbh_f_directory(t);
            0
        }
        EE_SCREENS_CBW_F_NAME => {
            c.cbh_f_name(t);
            0
        }
        EE_SCREENS_CBW_F_OPEN => {
            if a != 0 {
                c.cbh_f_open_write() as i64
            } else {
                c.cbh_f_open_read() as i64
            }
        }
        EE_SCREENS_CBW_F_CLOSE => c.cbh_f_close() as i64,
        EE_SCREENS_CBW_F_DELETE => c.cbh_f_delete() as i64,
        EE_SCREENS_CBW_F_CREATE => c.cbh_f_create() as i64,
        EE_SCREENS_CBW_F_WRITE => c.cbh_f_write(EeScreensShimText::of(text)) as i64,
        EE_SCREENS_CBW_F_FILE => {
            c.cbh_f_file(EeScreensShimOut::of(&mut out.text));
            0
        }
        EE_SCREENS_CBW_STARTUP_DIRECTORY => {
            c.cbh_startup_directory(EeScreensShimOut::of(&mut out.text));
            0
        }
        EE_SCREENS_CBW_RELOAD_PLAYERS => {
            c.cbh_players_clear();
            let mut count = 0i64;
            let players = c.cbh_num_players();
            for i in 1..players {
                if c.cbh_player_civ_file_is(i, t) {
                    c.cbh_players_push(i);
                    count += 1;
                }
            }
            if count > 0 {
                let action = c.cbh_reset_players_new();
                c.cbh_post_action(action);
                c.cbh_action_release(action);
            }
            count
        }
        // the game's file, else (into the same name and upgrades) the user's
        EE_SCREENS_CBW_LOAD_CIVILIZATION => {
            c.cbh_string_clear();
            let mut upgrades = Vec::new();
            let name = c.cbh_string_at();
            let mut result = load_civilization(c, text, false, name, &mut upgrades);
            if result != 0 {
                result = load_civilization(c, text, true, name, &mut upgrades);
            }
            c.cbh_string_out(EeScreensShimOut::of(&mut out.text));
            out.values.extend(upgrades.iter().map(|&u| u as i64));
            result as i64
        }
        _ => 0,
    }
}

/// Encodes a `UiRect` in the `[bottom, left, right, top]` float order expected by
/// `ee_ui::formobj::EeUiFormCall::DrawClippedText` (`ee_ui::obj::buf_rect`).
#[allow(dead_code)] // called from #[cfg(not(test))] civ_direct2::cbl_draw_clipped and unit tests
pub(crate) fn cbl_clip_rect_buf(r: ee_ui::rect::UiRect) -> [f32; 4] {
    [r.bottom, r.left, r.right, r.top]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    fn run(fake: &mut Fake, op_: u32, p: usize, a: i64, b: i64, cc: i64, text: &[u8]) -> (i64, EeScreensCbOut) {
        let mut out = EeScreensCbOut::default();
        let r = op(fake, op_, p, a, b, cc, text, &mut out);
        (r, out)
    }

    #[test]
    fn the_request_splits_the_name_and_the_upgrades_and_runs_it_alone() {
        let mut fake = Fake::default();
        fake.answer("cbh_request_new", &[77]);
        let mut text = b"Rome".to_vec();
        text.extend_from_slice(&0x0002_0003u32.to_le_bytes());
        text.extend_from_slice(&5u32.to_le_bytes());
        run(&mut fake, EE_SCREENS_CBW_REQUEST, 0, 2, 4, 0, &text);
        assert_eq!(
            fake.calls(),
            "cbh_request_new(2, \"Rome\", \"\\u{3}\\0\\u{2}\\0\\u{5}\\0\\0\\0\")\n\
             cbh_multiplayer()\ncbh_message_execute(77)\ncbh_message_release(77)"
        );
        let mut fake = Fake::default();
        fake.answer("cbh_request_new", &[77]).answer("cbh_multiplayer", &[1]);
        run(&mut fake, EE_SCREENS_CBW_REQUEST, 0, 2, 4, 0, b"Rome");
        assert!(fake.calls().ends_with("cbh_multiplayer()\ncbh_send_server(77)"));
    }

    #[test]
    fn the_reload_posts_one_action_for_the_players_of_the_file() {
        let mut fake = Fake::default();
        fake.answer("cbh_num_players", &[4]).answer("cbh_player_civ_file_is", &[1, 0, 1]);
        fake.answer("cbh_reset_players_new", &[50]);
        let (r, _) = run(&mut fake, EE_SCREENS_CBW_RELOAD_PLAYERS, 0, 0, 0, 0, b"a.civ\0junk");
        assert_eq!(r, 2);
        assert_eq!(
            fake.calls(),
            "cbh_players_clear()\ncbh_num_players()\ncbh_player_civ_file_is(1, \"a.civ\")\ncbh_players_push(1)\n\
             cbh_player_civ_file_is(2, \"a.civ\")\ncbh_player_civ_file_is(3, \"a.civ\")\ncbh_players_push(3)\n\
             cbh_reset_players_new()\ncbh_post_action(50)\ncbh_action_release(50)"
        );
    }

    #[test]
    fn the_load_tries_the_users_directory_after_the_games() {
        let mut fake = Fake::default();
        // the game's file does not open; the user's is read into the same name
        fake.answer("cbh_string_at", &[21]).answer("civl_open", &[3, 4]).text("cbh_string_out", b"Name");
        let (r, out) = run(&mut fake, EE_SCREENS_CBW_LOAD_CIVILIZATION, 0, 0, 0, 0, b"x");
        assert_eq!((r, out.text, out.values), (4, b"Name".to_vec(), vec![]));
        let calls = fake.calls();
        let (game, user) = (calls.find("civl_directory(false, out)").unwrap(), calls.find("civl_directory(true, out)"));
        assert!(
            calls.starts_with("cbh_string_clear()\ncbh_string_at()\n") && user.is_some_and(|u| u > game),
            "{calls}"
        );
        assert!(calls.contains("civl_capture(\"x\", false, 3, 21, \"\")"), "{calls}");
        assert!(calls.ends_with("civl_capture(\"x\", true, 4, 21, \"\")\ncbh_string_out(out)"), "{calls}");
    }

    #[test]
    fn the_main_buttons_the_builder_on_its_form_and_the_alert() {
        let mut fake = Fake::default();
        fake.answer("cbh_main_game_form_id", &[1]).answer("cbh_form", &[10]);
        fake.answer("cbh_main_builder_button", &[11]);
        run(&mut fake, EE_SCREENS_CBW_MAIN_BLINK, 0, 0, 1, 0, b"");
        assert_eq!(
            fake.calls(),
            "cbh_main_game_form_id()\ncbh_form(1)\ncbh_main_builder_button(10)\ncbh_button_blink(11, true)"
        );
        let mut fake = Fake::default();
        fake.answer("cbh_main_alert_button", &[12]);
        run(&mut fake, EE_SCREENS_CBW_MAIN_DISPLAY, 0, 1, 0, 0, b"");
        assert_eq!(fake.calls(), "cbh_main_alert_button()\ncontrol_set_display_mode(12, 0)");
    }

    #[test]
    fn the_sound_names_and_the_question_answers() {
        let mut fake = Fake::default();
        run(&mut fake, EE_SCREENS_CBW_SOUND_LOAD, 0, 1, 0, 0, b"");
        run(&mut fake, EE_SCREENS_CBW_QUESTION, 5, EE_SCREENS_CBW_ANSWER_DELETE, 0, 0, b"Delete?");
        assert_eq!(fake.calls(), "cbh_sound_load(\"sounds\\\\button2.wav\")\ncbh_question(\"Delete?\", 5, 1)");
    }

    #[test]
    fn the_percent_prints_the_value_through_the_format() {
        let mut fake = Fake::default();
        fake.text("cbh_string_out", b" 12.5%");
        let (_, out) = run(&mut fake, EE_SCREENS_CBW_PERCENT, 0, 12.5f32.to_bits() as i64, 0, 0, b"");
        assert_eq!(out.text, b" 12.5%");
        assert_eq!(fake.calls(), "cbh_format_percent()\ncbh_print_float(12.5)\ncbh_string_out(out)");
    }

    #[test]
    fn cbl_clip_rect_buf_uses_bottom_left_right_top_order() {
        // Available Bonuses (EECBUIListBox, control type 1011) line rectangle at 1024x768:
        // left=512, top=160, right=890, bottom=176.
        // ee_ui::formobj::EeUiFormCall::DrawClippedText decodes f as [bottom, left, right, top].
        let r = ee_ui::rect::UiRect { bottom: 176.0, left: 512.0, right: 890.0, top: 160.0 };
        let f = cbl_clip_rect_buf(r);
        assert_eq!(f, [176.0, 512.0, 890.0, 160.0]);
        let (bottom, left, right, top) = (f[0], f[1], f[2], f[3]);
        assert!(top < bottom, "clip rect must not invert top ({top}) and bottom ({bottom})");
        assert!(left < right, "clip rect must not invert left ({left}) and right ({right})");
        assert_eq!((left, top, right, bottom), (r.left, r.top, r.right, r.bottom));
    }
}
