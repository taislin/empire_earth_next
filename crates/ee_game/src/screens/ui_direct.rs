//! The UI cluster's host cases answered on Rust objects directly (round 2): the main game form's host
//! (`ee_screenscpp_main_form`) ops on the UI manager's and the main form's records, the toolkit's objects, the sound
//! manager (an `SESoundManager*` is its `EeSoundManager`) and the UI thread's posts. Each answer is its C++ case's
//! statement; an op that is not here goes on to the C++ host (`None`). Only the hosts' adapters call this module.

// (the casts of the C `unsigned long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

use std::sync::atomic::{AtomicBool, Ordering};

use crate::screens::uit_globals::sound_manager;
use ee_audio::sound::managerobj as sound;

use crate::screens::main_form::*;
use crate::screens::ui_objects;

/// `gUnitSelected` (0x56488c): a unit is selected (the main form draws the unit panels' backgrounds).
static UNIT_SELECTED: AtomicBool = AtomicBool::new(false);

/// The main game form's ops on the records, the main form's toolkit objects, the sound manager and the posts.
pub(crate) fn main_form(op: u32, a: i64, b: i64) -> Option<i64> {
    let main = ui_objects::main_game_form;
    Some(match op {
        EE_SCREENS_MF_OP_SET_UNIT_SELECTED => {
            UNIT_SELECTED.store(a != 0, Ordering::Relaxed);
            0
        }
        EE_SCREENS_MF_OP_UNIT_SELECTED => UNIT_SELECTED.load(Ordering::Relaxed) as i64,
        EE_SCREENS_MF_OP_REFRESH_MAIN_FORM => {
            if let Some(r) = crate::screens::main_form_fields::record(main()) {
                // SAFETY: the main game form's live record
                unsafe { (*r).mRefreshGroup = true };
            }
            0
        }
        // SAFETY: as above (the C++ read the form unchecked: a form is there whenever the HUD runs)
        EE_SCREENS_MF_OP_MAIN_UI_STATE => {
            crate::screens::main_form_fields::record(main()).map_or(0, |r| unsafe { (*r).mUIState } as i64)
        }
        EE_SCREENS_MF_OP_MAIN_ENTITY_GROUP => {
            crate::iced_ui::hud_model::record_group(a as u32, b != 0);
            0
        }
        EE_SCREENS_MF_OP_MAIN_BACKGROUND => {
            crate::iced_ui::hud_model::record_background(a as u32, b != 0);
            0
        }
        EE_SCREENS_MF_OP_UPDATE_JIT => {
            // (gUserInterface->UpdateJITManufacturing() when there is the UI object)
            crate::screens::ui_objects_ffi::post_if_ui(0x416);
            0
        }
        EE_SCREENS_MF_OP_SET_MUTED => {
            sound::ee_sound_manager_set_muted(sound_manager(), a != 0);
            0
        }
        EE_SCREENS_MF_OP_MUTED => i64::from(sound::ee_sound_manager_muted(sound_manager())),
        EE_SCREENS_MF_OP_PLAY_TIME => i64::from(sound::ee_sound_manager_total_play_time(sound_manager(), a as u32)),
        EE_SCREENS_MF_OP_LATENCY => {
            sound::ee_sound_manager_set_latency(sound_manager(), a as u32 as u32);
            0
        }
        _ => return None,
    })
}

/// `kFormSplash`, its `kSplashLoadLabel` (ee/EEUIManager.h).
const FORM_SPLASH: u32 = 23;
const SPLASH_LOAD_LABEL: u32 = 3;

/// The UI thread messages' handlers that only read the world and set a label (`ee_screenscpp_ui_message`).
pub(crate) fn ui_message(op: u32, a: i64) -> Option<i64> {
    use crate::screens::hud_direct::resource_string;
    use crate::screens::ui_thread::*;
    match op {
        EE_SCREENS_UI_OP_SHOW_EPOCH_NAME => {
            // ShowEpochName (0x2769da): the local player's epoch name in the main game form's title label
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            let t = crate::gamecpp::records::world_read();
            let id = ee_sim::world::WorldView::global(&t).and_then(|w| {
                let tree = w.player(w.current_player_index() as usize)?.tech_tree()?;
                Some(tree.with_fields(|f| f.mEpochNameID) as i64)
            });
            if let Some(id) = id {
                crate::iced_ui::hud_model::record_label(
                    EE_SCREENS_MF_CTL_TITLE as u32,
                    resource_string(id).unwrap_or(b""),
                );
            }
        }
        EE_SCREENS_UI_OP_LOADING_TEXT => {
            // ShowLoadingText (0x279fbc): the string on the splash form's load label while it is the current form (the
            // loading screen is model-backed: the top screen of all, its label its model's)
            let _frame = crate::frame::FrameGuard::hold();
            if super::ui_objects::manager().is_some() && crate::iced_ui::nav_top_form() == Some(FORM_SPLASH) {
                let text = resource_string(a).unwrap_or(b"");
                crate::iced_ui::with_nav_model(FORM_SPLASH, |model| model.set_label(SPLASH_LOAD_LABEL, text));
            }
        }
        _ => return None,
    }
    Some(0)
}

/// Physics requests attention on the options button.
pub(crate) fn options_button_blink() {
    crate::iced_ui::hud_model::record_blink(crate::iced_ui::hud::CTL_OPTIONS, true);
}

/// The screens' ops (`EEScreens.cpp`'s `ee_screenscpp_call`) on the main game form's toolkit objects and record.
pub(crate) fn screens(op: u32, a: u32, b: u32) -> Option<u32> {
    use crate::screens::main_game::*;
    use crate::screens::main_game_options::EE_SCREENS_GAME_GO_OPTIONS_BLINK_OFF;
    let main = ui_objects::main_game_form;
    match op {
        EE_SCREENS_GAME_MG_REFRESH_GROUP => {
            if let Some(r) = crate::screens::main_form_fields::record(main()) {
                // SAFETY: the main game form's live record
                unsafe { (*r).mRefreshGroup = true };
            }
        }
        EE_SCREENS_GAME_MG_CLOSE_BEHAVIORS => {
            // the behaviours' panel (entity group 9, background 0x97) closed
            crate::iced_ui::hud_model::record_group(9, false);
            crate::iced_ui::hud_model::record_background(0x97, false);
        }
        EE_SCREENS_GAME_MG_COPY_BITMAPS => crate::iced_ui::hud_model::copy_command_sprites(a, b),
        EE_SCREENS_GAME_GO_OPTIONS_BLINK_OFF => {
            crate::iced_ui::hud_model::record_blink(crate::iced_ui::hud::CTL_OPTIONS, false);
        }
        _ => return None,
    }
    Some(0)
}
