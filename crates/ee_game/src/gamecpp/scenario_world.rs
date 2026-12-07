//! The scenario manager's world statements on ee_game's exports (scenario/RTS round 5, fork G; were cases of
//! EEScenarioManager.cpp's `ee_scenariocpp_world_*` hosts): ee_sim's host_native.rs asks [`answer`] through the game
//! hooks (ee_sim world game_hooks.rs) after its own statements; None hands the operation on to the C++ host. Each answer
//! is the C++ statement's, with its conversions.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use ee_sim::scenario::effect::{
    EE_SCENARIO_WORLD_CAL_CAN_CAST, EE_SCENARIO_WORLD_CAL_GLOBAL, EE_SCENARIO_WORLD_CAL_LOCATION,
    EE_SCENARIO_WORLD_CAL_UNIT, EE_SCENARIO_WORLD_CAMERA_MOVE, EE_SCENARIO_WORLD_CAMERA_START,
    EE_SCENARIO_WORLD_SET_GAME_SPEED, EE_SCENARIO_WORLD_SET_STANCE, EE_SCENARIO_WORLD_SET_TIME_OF_DAY,
};
use ee_sim::scenario::effect_text::{
    EE_SCENARIO_WY_CAL_CLASS, EE_SCENARIO_WY_CAL_TYPE, EE_SCENARIO_WY_FORM_BLINK, EE_SCENARIO_WY_KEY_ADD,
    EE_SCENARIO_WY_KEY_CHANGED, EE_SCENARIO_WY_KEY_FOCUS, EE_SCENARIO_WY_KEY_FREE, EE_SCENARIO_WY_KEY_NEW,
    EE_SCENARIO_WY_KEY_OFFSET, EE_SCENARIO_WY_KEY_RATE, EE_SCENARIO_WY_KEY_TURN, EE_SCENARIO_WY_KEY_WAIT,
    EE_SCENARIO_WY_SCI_FORM, EE_SCENARIO_WY_SECTION_CLEAR, EE_SCENARIO_WY_SOUND_OBJECT, EE_SCENARIO_WY_SOUND_PLAY,
    EE_SCENARIO_WY_SOUND_REGISTER,
};
use ee_sim::scenario::run_state::EeScenarioRunState;
use ee_sim::scenario::task::EE_SCENARIO_WORLD_UPDATE_ACTIVE;
use ee_sim::scenario::world_compose::{
    EE_SCENARIO_WC_FLUSH, EE_SCENARIO_WC_PLACE_ON_GROUND, EE_SCENARIO_WC_T_ORIENT,
    EE_SCENARIO_WX_CAL_IS_VALID_LOCATION, EE_SCENARIO_WX_CAL_IS_VALID_TARGET, EE_SCENARIO_WX_CIV_ADD,
    EE_SCENARIO_WX_CIV_BLINK, EE_SCENARIO_WX_ENV_SET, EE_SCENARIO_WX_FACE_ORIENT, EE_SCENARIO_WX_FADE_IN,
    EE_SCENARIO_WX_FADE_OUT, EE_SCENARIO_WX_MAIN_FORM, EE_SCENARIO_WX_MINIMAP_REDRAW, EE_SCENARIO_WX_NODE_CREATE,
    EE_SCENARIO_WX_NODE_REFUSED, EE_SCENARIO_WX_POST_424, EE_SCENARIO_WX_REFRESH_GROUP, EE_SCENARIO_WX_REMOVE_PLAYER,
    EE_SCENARIO_WX_TERRAIN_PITCH, EE_SCENARIO_WX_TERRAIN_ROLL, EE_SCENARIO_WX_TRUMPETS, EE_SCENARIO_WX_TRUMPETS_PLAY,
};
use ee_sim::scenario::world_route::{ee_scenario_bits_f32 as fb, ee_scenario_f32_bits as bits};

use ee_base::math::transform::RotationOrder;

use crate::app::camera::EeAppCameraKey;
use crate::gamecpp::calamity_objects as cal;
use crate::gamecpp::records::{g_fields, g_player, g_rts, g_world};

/// The answer to world operation `op` (arguments `a`; `ctx` its context: an effect run's `EESMEffectRun*` for the
/// run's statements), None for the C++ host's.
pub(crate) fn answer(ctx: *mut c_void, op: u32, a: &[i64]) -> Option<i64> {
    let world = g_world() as *mut c_void;
    // SAFETY: `ctx` is a live `EeScenarioRun` for effect-run ops, and all handles in `a` are live game objects for `op`.
    unsafe {
        let run = || &mut (*(ctx as *mut ee_sim::scenario::run_state::EeScenarioRun)).state;
        // `gWorld.GetUnit((unsigned long)id)`, its complex unit, and the unit or NULL for a negative id
        let unit = |id: i64| ee_sim::world::game_hooks::world_unit(id as u32) as usize;
        let complex = |id: i64| crate::gamecpp::records::complex_ptr(unit(id));
        let unit_or_null = |id: i64| if id < 0 { 0 } else { unit(id) } as *mut c_void;
        // `USingleton<EECalamityManager>::GetInstance()`: handed over by the classes' load at start-up (as
        // calamity_hosts.rs reads it)
        let manager = cal::calamity_manager() as *mut c_void;
        let point = |s: &EeScenarioRunState| &s.mPoint as *const ee_base::math::types::Ge3DPoint as *const [f32; 3];
        match op {
            // the terrain under the run's ground transformation
            EE_SCENARIO_WX_TERRAIN_PITCH => {
                let s = run();
                s.mPitch = super::map::ee_gamecpp_map_terrain_pitch(g_rts().mMap as *mut c_void, &s.mGround);
                return Some(bits(s.mPitch));
            }
            EE_SCENARIO_WX_TERRAIN_ROLL => {
                let s = run();
                s.mRoll = super::map::ee_gamecpp_map_terrain_roll(g_rts().mMap as *mut c_void, &s.mGround);
                return Some(bits(s.mRoll));
            }
            EE_SCENARIO_WX_REMOVE_PLAYER => super::world::ee_gamecpp_world_remove_player(world, a[0] != 0, a[1] as u32),
            // the run's calamity class (units by id)
            EE_SCENARIO_WX_CAL_IS_VALID_TARGET => {
                let class = run().mCalamity as *mut c_void;
                return Some(
                    cal::ee_gamecpp_calamity_class_valid_target(class, complex(a[0]), unit(a[1]) as *mut c_void) as i64,
                );
            }
            EE_SCENARIO_WX_CAL_IS_VALID_LOCATION => {
                let class = run().mCalamity as *mut c_void;
                let (x, y) = (a[1] as i32 as u32, a[2] as i32 as u32);
                return Some(cal::ee_gamecpp_calamity_class_valid_location(class, complex(a[0]), x, y) as i64);
            }
            EE_SCENARIO_WX_NODE_REFUSED | EE_SCENARIO_WX_NODE_CREATE => {
                let s = run();
                let u = ee_sim::world::map::tile_cursor::unit(s.mNode as usize as u64) as usize;
                let r = ee_sim::units::rec::rts(u as u64);
                if op == EE_SCENARIO_WX_NODE_CREATE {
                    cal::ee_gamecpp_calamity_create(manager, 2, a[0] as u32, -1i32 as u32, (*r).mUnitID, 0, 0, 0);
                } else {
                    let (x, y) = ((*r).mTileX as u32, (*r).mTileY as u32);
                    let class = s.mCalamity as *mut c_void;
                    let refused = cal::ee_gamecpp_calamity_class_can_cast(
                        class,
                        core::ptr::null_mut(),
                        point(s),
                        x,
                        y,
                        true,
                        u as *mut c_void,
                    );
                    return Some((refused != 0) as i64);
                }
            }
            EE_SCENARIO_WORLD_CAL_CAN_CAST => {
                let s = run();
                let (x, y) = (a[0] as i32 as u32, a[1] as i32 as u32);
                let refused = cal::ee_gamecpp_calamity_class_can_cast(
                    s.mCalamity as *mut c_void,
                    core::ptr::null_mut(),
                    point(s),
                    x,
                    y,
                    true,
                    unit_or_null(a[2]),
                );
                return Some((refused == 0) as i64);
            }
            EE_SCENARIO_WORLD_CAL_GLOBAL => {
                cal::ee_gamecpp_calamity_create(manager, 0, a[0] as u32, 0, 0, 0, 0, 0);
            }
            EE_SCENARIO_WORLD_CAL_LOCATION => {
                cal::ee_gamecpp_calamity_create(manager, 1, a[0] as u32, -1i32 as u32, 0, a[1] as i32, a[2] as i32, 0);
            }
            EE_SCENARIO_WORLD_CAL_UNIT => {
                cal::ee_gamecpp_calamity_create(manager, 2, a[0] as u32, -1i32 as u32, a[1] as u32, 0, 0, 0);
            }
            EE_SCENARIO_WY_CAL_CLASS => {
                let class = cal::ee_gamecpp_calamity_class_of(manager, a[0] as i32 as u32);
                run().mCalamity = class as *mut _;
                return Some(!class.is_null() as i64);
            }
            EE_SCENARIO_WY_CAL_TYPE => {
                return Some(cal::ee_gamecpp_calamity_type(
                    manager,
                    a[0] as i32 as u32,
                    core::ptr::with_exposed_provenance_mut::<i32>(a[1] as usize),
                ) as i64);
            }
            EE_SCENARIO_WORLD_CAMERA_START => super::camera_io::start_path(),
            // the cinematic's camera key (a0 the key, a Rust allocation: `new EECameraKey` .. `delete`)
            EE_SCENARIO_WY_KEY_NEW => return Some(Box::into_raw(Box::<EeAppCameraKey>::default()) as i64),
            EE_SCENARIO_WY_KEY_OFFSET
            | EE_SCENARIO_WY_KEY_FOCUS
            | EE_SCENARIO_WY_KEY_TURN
            | EE_SCENARIO_WY_KEY_WAIT
            | EE_SCENARIO_WY_KEY_CHANGED
            | EE_SCENARIO_WY_KEY_RATE
            | EE_SCENARIO_WY_KEY_ADD => {
                let key = &mut *(core::ptr::with_exposed_provenance_mut::<EeAppCameraKey>(a[0] as usize));
                let f = ee_sim::scenario::world_route::ee_scenario_bits_f32;
                match op {
                    // `gWorld.mCameraControl.GetEndOffset()`
                    EE_SCENARIO_WY_KEY_OFFSET => key.mOffset = (*super::camera_io::fields()).mEndOffset,
                    EE_SCENARIO_WY_KEY_FOCUS => super::camera_host::ee_gamecpp_camera_unit_point(
                        core::ptr::with_exposed_provenance_mut::<c_void>(a[1] as usize),
                        core::ptr::from_mut(&mut key.mFocus).cast(),
                    ),
                    EE_SCENARIO_WY_KEY_TURN => {
                        let id = if a[1] != 0 {
                            crate::rts::units::ee_rts_unit_handle_id(ee_sim::units::rec::rts(a[1] as u64))
                        } else {
                            crate::app::camera::EE_APP_CAMERA_NO_UNIT
                        };
                        super::camera_io::unit_turn(id, &mut key.mT40);
                    }
                    EE_SCENARIO_WY_KEY_WAIT => key.mWait = f(a[1]),
                    EE_SCENARIO_WY_KEY_CHANGED => {
                        key.mChanged = a[1] != 0;
                        return Some(key.mChanged as i64);
                    }
                    EE_SCENARIO_WY_KEY_RATE => key.mRate = f(a[1]),
                    _ => {
                        super::camera_io::ee_gamecpp_camera_add_key(
                            core::ptr::null_mut(),
                            key as *const EeAppCameraKey as *const c_void,
                        );
                    }
                }
            }
            EE_SCENARIO_WY_KEY_FREE => {
                drop(Box::from_raw(core::ptr::with_exposed_provenance_mut::<EeAppCameraKey>(a[0] as usize)))
            }
            EE_SCENARIO_WC_FLUSH => {
                crate::rts::world::ffi::ee_rts_world_flush_queued_placements(world);
            }
            // `gWorld.mMap->PlaceUnitOnGround(unit)` (a0 the unit)
            EE_SCENARIO_WC_PLACE_ON_GROUND => super::map::ee_gamecpp_map_place_on_ground(
                core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
            ),
            EE_SCENARIO_WX_MINIMAP_REDRAW => super::minimap::ee_gamecpp_minimap_redraw(super::globals::get!(gMiniMap)),
            EE_SCENARIO_WX_CIV_BLINK => {
                crate::screens::civ_whole_ffi::ee_screens_cb_set_blinking(true);
            }
            EE_SCENARIO_WX_ENV_SET => {
                super::weather::ee_gamecpp_env_set_enabled(g_fields().mEnvironmentManager as *mut c_void, a[0] != 0)
            }
            EE_SCENARIO_WORLD_UPDATE_ACTIVE => super::world::ee_gamecpp_world_update_active(),
            EE_SCENARIO_WORLD_SET_STANCE => {
                super::world::ee_gamecpp_world_set_stance(world, a[0] as i32 as u32, a[1] as i32, a[2] as u32 as i32)
            }
            EE_SCENARIO_WORLD_SET_TIME_OF_DAY => super::world::ee_gamecpp_world_set_time_of_day(
                world,
                ee_sim::scenario::world_route::ee_scenario_bits_f32(a[0]),
            ),
            EE_SCENARIO_WORLD_SET_GAME_SPEED => super::app_direct::set_game_speed(g_world(), fb(a[0])),
            EE_SCENARIO_WORLD_CAMERA_MOVE => {
                let s = run();
                super::scenario_host::camera_move_to(
                    unit_or_null(a[0]) as usize,
                    s.mEnd,
                    (a[2] & 1) != 0,
                    (a[3] as i32) as f32,
                    unit_or_null(a[1]) as usize,
                    s.mStart,
                    (a[2] & 2) != 0,
                    fb(a[4]),
                    0.0,
                    0.0,
                );
            }
            EE_SCENARIO_WC_T_ORIENT => {
                run().mCreateTransform.set_orientation(RotationOrder::Ypr, fb(a[0]), 0.0, 0.0);
            }
            EE_SCENARIO_WX_FACE_ORIENT => {
                run().mFace.set_orientation(RotationOrder::Ypr, fb(a[0]), fb(a[1]), fb(a[2]));
            }
            EE_SCENARIO_WX_MAIN_FORM => return Some((!crate::screens::ui_objects::main_game_form().is_null()) as i64),
            EE_SCENARIO_WX_REFRESH_GROUP => {
                if let Some(r) = crate::screens::main_form_fields::record(crate::screens::ui_objects::main_game_form())
                {
                    (*r).mRefreshGroup = true;
                }
                return Some(1);
            }
            EE_SCENARIO_WX_CIV_ADD => {
                let pl = g_player(a[0] as u32 as usize);
                let civ = ee_sim::units::player_objects::civilization_of(pl as u64);
                crate::civilization::ee_gamecpp_civ_add_points(civ.cast(), a[1] as i32);
            }
            EE_SCENARIO_WX_TRUMPETS => {
                let s = crate::preload_media::sound_get(ee_sim::game_ids::EESoundID::kSoundTrumpets as u32);
                return Some((s != 0) as i64);
            }
            EE_SCENARIO_WX_TRUMPETS_PLAY => {
                let s = crate::preload_media::sound_get(ee_sim::game_ids::EESoundID::kSoundTrumpets as u32);
                crate::preload_media::ee_preload_play_sound(s as *mut c_void, 1.0, 0.0, 1.0);
            }
            EE_SCENARIO_WX_FADE_IN => super::scenario_host::graphics_post(0x506, 3000),
            EE_SCENARIO_WX_FADE_OUT => super::scenario_host::graphics_post(0x507, 3000),
            EE_SCENARIO_WX_POST_424 => {
                #[cfg(not(test))]
                crate::screens::ui_objects_ffi::ee_screens_ui_post_icon_bar_once(
                    super::globals::get!(gUserInterface).cast(),
                );
            }
            EE_SCENARIO_WY_SOUND_REGISTER => {
                let sm = super::globals::get!(gSoundManager) as usize;
                ee_audio::sound::managerobj::ee_sound_manager_register_one_shot(sm, a[0] as u32, a[1] as u32);
            }
            EE_SCENARIO_WY_SCI_FORM => {
                #[cfg(not(test))]
                return Some(crate::screens::sci_calls::ffi::ee_screens_sci_get() as i64);
                #[cfg(test)]
                return Some(0);
            }
            EE_SCENARIO_WY_SECTION_CLEAR => {
                let m = g_fields().mScenarioManager as *mut super::scenario_host::EeScenarioManagerLayout;
                let sec = (*m).mMediaStrings.section(a[0] as usize);
                sec.assign_str("");
            }
            EE_SCENARIO_WY_SOUND_OBJECT => {
                return Some(crate::preload_media::sound_get(a[0] as u32) as usize as i64);
            }
            EE_SCENARIO_WY_SOUND_PLAY => {
                crate::preload_media::ee_preload_play_sound(
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                    1.0,
                    0.0,
                    1.0,
                );
            }
            EE_SCENARIO_WY_FORM_BLINK => {
                #[cfg(not(test))]
                crate::screens::sci_calls::ffi::ee_screens_sci_set_blinking(true);
            }
            _ => return None,
        }
        Some(0)
    }
}
