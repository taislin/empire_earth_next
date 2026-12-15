//! Editor lifecycle, camera, minimap and scenario operations on their Rust owners.
//! [`answer`] returns None for statements handled by the remaining game host.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use ee_base::input::bindings::CachedBinding;
use ee_base::input::hotkey::{HotKeyEvent, ScanCode};
use ee_base::math::types::GeTransformation;

use crate::gamecpp::globals::set;
use crate::screens::editor_form::*;
use crate::screens::editor_sefmx::*;
use crate::screens::editor_tabsx::{EE_SCREENS_SEELX_MOUSE_X, EE_SCREENS_SEELX_MOUSE_Y};
use crate::screens::game_cpp::{Cpp as _, Ffi};
use crate::screens::world_form;

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

/// Preserve platform text-mode output for the trigger report.
pub(crate) fn write_trigger_report(text: &[u8]) {
    let mut report = ee_base::fs::spec::TempSpec::startup();
    report.0.file.assign_bytes(b"ScenarioTriggers.txt");
    if report.0.fopen(c"w") == 0 {
        report.0.write_stream(text);
    }
}

/// `EESEOut`: the handle into i0 (low 32 bits) and i1 (high).
fn out(i: &mut [i32; 4], v: usize) -> i32 {
    i[0] = v as u64 as u32 as i32;
    i[1] = (v as u64 >> 32) as u32 as i32;
    0
}

/// The form's statements answered in Rust: p0 the statement's object, p1 the form, p2 a second object (as
/// `ee_screenscpp_sefmx` takes them); None for the C++ host's.
pub(crate) fn answer(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    let seelx = |k: u32| EE_SCREENS_SEFMX_SEELX + k;
    match op {
        EE_SCREENS_SEFMX_FORM_OPEN => {
            if let Some(form) = world_form::get(ptr(p[1])) {
                form.open();
            }
        }
        // ---- the events and actions
        EE_SCREENS_SEFMX_SEE_EVENT => return Some(out(i, see_on(i[0] as u32, p[2]))),
        EE_SCREENS_SEFMX_DEREF_ACTION => Ffi.action_dereference(p[0]),
        EE_SCREENS_SEFMX_POST_ACTION => crate::screens::actions_ffi::ee_screens_actions_post(p[0]),
        EE_SCREENS_SEFMX_SCREEN_EVENT => return Some(out(i, Ffi.screen_event_new(i[0] as u32))),
        EE_SCREENS_SEFMX_EVENT_RELEASE => Ffi.event_dereference(p[0]),
        // ---- the form
        EE_SCREENS_SEFMX_MOUSE_X | EE_SCREENS_SEFMX_MOUSE_Y => {
            let at = crate::gamecpp::msg_direct::mouse_position();
            f[0] = if op == EE_SCREENS_SEFMX_MOUSE_X { at.x } else { at.y };
        }
        EE_SCREENS_SEFMX_REDRAW_ALL => {
            crate::frame::request_redraw();
        }
        // ---- the fonts and the game's flags
        EE_SCREENS_SEFMX_FONT_SMALL => crate::gamecpp::startup::select_editor_font(false),
        EE_SCREENS_SEFMX_FONT_LARGE => crate::gamecpp::startup::select_editor_font(true),
        EE_SCREENS_SEFMX_B529065 => set!(gB529065, i[0] != 0),
        EE_SCREENS_SEFMX_B529066_OFF => set!(gB529066, false),
        EE_SCREENS_SEFMX_B529068_OFF => set!(gB529068, false),
        EE_SCREENS_SEFMX_SIGHT_UPDATES_OFF => {
            let _guard = crate::gamecpp::WorldReadGuard::acquire();
            ee_sim::units::uu_cases::set_sight_updates(false);
        }
        // ---- the world, the camera and the view
        EE_SCREENS_SEFMX_GAME_VIEW => crate::screens::cpp_direct::set_game_view(f[0], f[1], f[2], f[3]),
        EE_SCREENS_SEFMX_REFRESH_UNITS => {
            if let Some(owner) =
                super::editor_form_ffi::editor_owner(p[1]).or_else(|| super::ui_objects::ui().map(|ui| ui.owner))
            {
                crate::gamecpp::world::ee_gamecpp_world_sight_all(
                    owner,
                    crate::gamecpp::records::g_world() as *mut c_void,
                    false,
                );
            }
        }
        EE_SCREENS_SEFMX_CAMERA_MODE => crate::gamecpp::camera_io::set_mode(i[0] as i32),
        EE_SCREENS_SEFMX_CAMERA_MODE_PREFERRED => {
            crate::gamecpp::camera_io::set_mode(crate::gamecpp::records::settings().mZoomStyle)
        }
        EE_SCREENS_SEFMX_CAMERA_CHANGED => crate::gamecpp::camera_io::set_changed(),
        EE_SCREENS_SEFMX_VIEW_LEFT
        | EE_SCREENS_SEFMX_VIEW_TOP
        | EE_SCREENS_SEFMX_VIEW_RIGHT
        | EE_SCREENS_SEFMX_VIEW_BOTTOM => {
            let r = crate::gamecpp::rast::game_viewport_ref().view_rectangle;
            f[0] = match op {
                EE_SCREENS_SEFMX_VIEW_LEFT => r.left,
                EE_SCREENS_SEFMX_VIEW_TOP => r.top,
                EE_SCREENS_SEFMX_VIEW_RIGHT => r.right,
                _ => r.bottom,
            };
        }
        _ if op == seelx(EE_SCREENS_SEELX_MOUSE_X) => f[0] = crate::gamecpp::msg_direct::mouse_position().x,
        _ if op == seelx(EE_SCREENS_SEELX_MOUSE_Y) => f[0] = crate::gamecpp::msg_direct::mouse_position().y,
        // ---- the mini map
        EE_SCREENS_SEFMX_MINIMAP => return Some(crate::rts::minimap::installed() as i32),
        EE_SCREENS_SEFMX_MINIMAP_REFRESH_VIEW => crate::gamecpp::minimap::refresh_view(),
        EE_SCREENS_SEFMX_MINIMAP_UPDATE => crate::screens::mini_map_calls::ffi::ee_screens_mm_update(),
        EE_SCREENS_SEFMX_MINIMAP_REDRAW => crate::gamecpp::minimap::ee_gamecpp_minimap_redraw(),
        // ---- the units
        EE_SCREENS_SEFMX_UNIT_PLACED => {
            let placed = super::editor_form_ffi::editor_owner(p[1]).is_some_and(|owner| {
                owner.inspect(std::panic::Location::caller(), |w| {
                    w.units().get_by_handle(p[0] as u64).is_some_and(|u| u.rts.mTileNode.is_some())
                })
            });
            return Some(placed as i32);
        }
        _ => return objects(op, p, i, f),
    }
    Some(0)
}

/// The keys the form reads or binds, by `EE_SCREENS_SEFM_KEY_*` (once `sSefmKeys`).
const SEFM_KEYS: [u32; EE_SCREENS_SEFM_KEY_COUNT as usize] = {
    use ee_base::lle_enums::ISKeyCode::*;
    [
        kKeySemicolon as u32,
        kKeySlash as u32,
        kKeyT as u32,
        kKeyShift as u32,
        kKeyAlt as u32,
        kKey1 as u32,
        kKey2 as u32,
        kKey3 as u32,
        kKey4 as u32,
        kKey5 as u32,
        kKey6 as u32,
        kKey7 as u32,
        kKey8 as u32,
        kKeyRBracket as u32,
        kKeyLBracket as u32,
        kKeyGrave as u32,
        kKeyHome as u32,
        kKeyS as u32,
        kKeyL as u32,
        kKeyTab as u32,
        kKeyD as u32,
        kKeyControl as u32,
        kKeyNone as u32,
    ]
};

/// The key of `EE_SCREENS_SEFM_KEY_*` `k`.
pub(super) fn sefm_key(k: i32) -> u32 {
    SEFM_KEYS[k as usize]
}

/// `sSefxKey`: the keyboard's entity `EE_SCREENS_SEFMX_KEY_FETCH` fetched.
static SEFX_KEY: CachedBinding = CachedBinding::empty();
/// `sSefxUnit`: the unit `EE_SCREENS_SEFMX_RESOLVE` resolved.
static SEFX_UNIT: AtomicUsize = AtomicUsize::new(0);
/// `sSefxTurn`: the camera turns' transformation (a fresh one each sequence: `EE_SCREENS_SEFMX_TURN_RESET`).
static SEFX_TURN: Mutex<GeTransformation> = Mutex::new(GeTransformation::IDENTITY);
/// A `GERectangle(left, top, right, bottom)` of four floats.
fn ge_rect(f: &[f32]) -> ee_base::math::types::GeRectangle {
    ee_base::math::types::GeRectangle { left: f[0], top: f[1], right: f[2], bottom: f[3] }
}

/// The world's camera's `SetOffsetTurn(sSefxTurn, immediate)` (`offset`) or `SetViewTurn(sSefxTurn, false)`.
fn camera_turn(offset: bool, immediate: bool) {
    let t = *SEFX_TURN.lock().unwrap_or_else(|e| e.into_inner());
    if offset {
        crate::gamecpp::camera_io::set_offset_turn(&t, immediate);
    } else {
        crate::gamecpp::camera_io::set_view_turn(&t, immediate);
    }
}

/// `new EESEARust(kind, NULL, a...)` (an `EEAction*`).
fn sea_new(kind: u32, a: [i32; 4]) -> usize {
    sys::ee_screenscpp_sea_new(kind, 0, a)
}

/// The trigger-only save's file `FSFileSpec*` p0 (`SefxFile`).
fn file(p: [usize; 3]) -> usize {
    p[0]
}

/// Dispatch the editor form's object, input and camera operations.
fn objects(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_tabsx::{
        EE_SCREENS_SEX_CENTER_LOCATION, EE_SCREENS_SEX_CENTER_UNIT, EE_SCREENS_SEX_NEW_CENTER,
        EE_SCREENS_SEX_NEW_SAVE_ACTION, EE_SCREENS_SEX_NEW_TEST_ACTION,
    };
    use crate::screens::editor_whole::{EE_SCREENS_SEW_EXIT, EE_SCREENS_SEW_SAVE, EE_SCREENS_SEW_TEST};
    use crate::screens::fs_direct;
    use crate::screens::game_actions::{EE_SCREENS_GA_CENTER_CAMERA, EE_SCREENS_GA_SCROLL};
    use crate::screens::game_cpp::EeScreensShimText as T;
    let sex = |k: u32| EE_SCREENS_SEFMX_SEX + k;
    use crate::gamecpp::game_actions_cpp_host::{ga_new as ga, with_fields};
    match op {
        // ---- the actions and events
        EE_SCREENS_SEFMX_NEW_SCROLL => return Some(out(i, ga(EE_SCREENS_GA_SCROLL))),
        EE_SCREENS_SEFMX_DEREF_SCROLL => Ffi.action_dereference(p[0]),
        EE_SCREENS_SEFMX_NEW_EXIT_ACTION => return Some(out(i, sea_new(EE_SCREENS_SEW_EXIT, [0; 4]))),
        _ if op == sex(EE_SCREENS_SEX_NEW_SAVE_ACTION) => return Some(out(i, sea_new(EE_SCREENS_SEW_SAVE, [0; 4]))),
        _ if op == sex(EE_SCREENS_SEX_NEW_TEST_ACTION) => return Some(out(i, sea_new(EE_SCREENS_SEW_TEST, [0; 4]))),
        _ if op == sex(EE_SCREENS_SEX_NEW_CENTER) => return Some(out(i, ga(EE_SCREENS_GA_CENTER_CAMERA))),
        _ if op == sex(EE_SCREENS_SEX_CENTER_UNIT) => {
            let id = super::editor_form_ffi::selected_unit_id(i[0] as u32);
            with_fields(p[0], |fields| crate::screens::game_actions_ffi::set_camera_unit(fields, id));
        }
        _ if op == sex(EE_SCREENS_SEX_CENTER_LOCATION) => {
            with_fields(p[0], |fields| {
                crate::screens::game_actions_ffi::ee_screens_ga_set_location(fields, i[0], i[1])
            });
        }
        EE_SCREENS_SEFMX_SCROLL_UPDATE => {
            let at = crate::gamecpp::msg_direct::mouse_position();
            with_fields(p[0], |fields| {
                crate::screens::game_actions_ffi::ee_screens_ga_scroll_update(fields, at.x, at.y)
            });
        }
        EE_SCREENS_SEFMX_MUSIC_PAUSE => Ffi.music_pause(),
        // ---- the text (`gSefxText`)
        EE_SCREENS_SEFMX_STRING => get_string(i[0] as i64, &SEFX_TEXT),
        EE_SCREENS_SEFMX_MUSIC_TEXT => {
            if let Some(form) = world_form::get(ptr(p[1])) {
                form.set_music(&text_of(&SEFX_TEXT));
            }
        }
        // ---- the keyboard's keys
        EE_SCREENS_SEFMX_KEY_FETCH => {
            SEFX_KEY.bind_key(ScanCode(sefm_key(i[0])));
        }
        EE_SCREENS_SEFMX_KEY_JUST_PRESSED => {
            return Some(SEFX_KEY.test(HotKeyEvent::JustPressed) as i32);
        }
        EE_SCREENS_SEFMX_KEY_DOWN => return Some((SEFX_KEY.value() != 0) as i32),
        // ---- the units
        EE_SCREENS_SEFMX_RESOLVE => {
            let unit = super::editor_form_ffi::editor_owner(p[1]).map_or(0, |owner| {
                owner.inspect(std::panic::Location::caller(), |w| {
                    ee_sim::units::ffi::UnitLookup::Live.resolve_in(w, i[0] as u32)
                })
            });
            SEFX_UNIT.store(unit, Ordering::Relaxed);
        }
        EE_SCREENS_SEFMX_RESOLVED => return Some(out(i, SEFX_UNIT.load(Ordering::Relaxed))),
        EE_SCREENS_SEFMX_UNIT_ID => {
            if p[0] == 0 {
                return Some(-1);
            }
            let id = super::editor_form_ffi::editor_owner(p[1])
                .and_then(|owner| {
                    owner.inspect(std::panic::Location::caller(), |w| {
                        Some(w.units().get_by_handle(p[0] as u64)?.rts.mUnitID as i32)
                    })
                })
                .unwrap_or(-1);
            return Some(id);
        }
        EE_SCREENS_SEFMX_UNIT_CARGO_ROOM | EE_SCREENS_SEFMX_UNIT_CARGO_COUNT => {
            let n = super::editor_form_ffi::editor_owner(p[1])
                .and_then(|owner| {
                    owner.inspect(std::panic::Location::caller(), |w| {
                        let unit = w.units().get_by_handle(p[0] as u64)?;
                        let c = w.units().get(unit.unit.mComplexUnit?)?;
                        Some(if op == EE_SCREENS_SEFMX_UNIT_CARGO_ROOM {
                            c.complex.mCargoRoom as i64
                        } else {
                            c.complex.mCargo.len() as i64
                        })
                    })
                })
                .unwrap_or(0);
            return Some((n > 0) as i32);
        }
        EE_SCREENS_SEFMX_UNIT_REFERENCE => crate::gamecpp::unit_reference(p[0] as _),
        EE_SCREENS_SEFMX_UNIT_DEREFERENCE => crate::gamecpp::unit_dereference(p[0] as _),
        // ---- the tab groups
        EE_SCREENS_SEFMX_NEW_TAB_GROUP => {
            let mut index = i[2] as u32;
            let g = crate::screens::editor_groups_ffi::create(
                i[0] as u32,
                ptr::<c_void>(p[1]),
                ptr::<c_void>(p[0]),
                &mut index,
            );
            i[2] = index as i32;
            return Some(out(i, g));
        }
        EE_SCREENS_SEFMX_SET_RECTANGLE => {
            if let Some(form) = world_form::get(ptr(p[1])) {
                form.set_rectangle(ge_rect(f));
            }
        }
        EE_SCREENS_SEFMX_MOUSE_BOUNDS_WINDOW => {
            let (w, h) = (Ffi.game_window_width() as f32, Ffi.game_window_height() as f32);
            ee_render::gfx::input_views::set_mouse_bounds(ge_rect(&[0.0, 0.0, w, h]), true);
        }
        // ---- the camera turns
        EE_SCREENS_SEFMX_TURN_RESET => {
            *SEFX_TURN.lock().unwrap_or_else(|e| e.into_inner()) = GeTransformation::IDENTITY
        }
        EE_SCREENS_SEFMX_TURN_YPR => {
            let mut t = SEFX_TURN.lock().unwrap_or_else(|e| e.into_inner());
            t.set_orientation(ee_base::math::transform::RotationOrder::Ypr, f[0], f[1], f[2]);
        }
        EE_SCREENS_SEFMX_CAMERA_OFFSET_TURN => camera_turn(true, i[0] != 0),
        EE_SCREENS_SEFMX_TURN_VIEW => camera_turn(false, false),
        // ---- the trigger-only save's files
        EE_SCREENS_SEFMX_FILE_NEW => return Some(out(i, Ffi.spec_new())),
        EE_SCREENS_SEFMX_FILE_VOLUME => fs_direct::spec_set_volume_startup(file(p)),
        EE_SCREENS_SEFMX_FILE_DIRECTORY => fs_direct::spec_set_directory_startup(file(p), T::of(b"")),
        EE_SCREENS_SEFMX_FILE_TRIGGERS => fs_direct::spec_set_file(file(p), T::of(b"ScenarioTriggers.scn")),
        EE_SCREENS_SEFMX_FILE_CREATE => fs_direct::spec_create(file(p)),
        EE_SCREENS_SEFMX_FILE_OPEN_WRITE => {
            let write = ee_base::lle_enums::FSFileAccess::kFileAccessWrite as u32;
            return Some(ee_base::fs::CppFile(file(p) as *mut c_void).open(write));
        }
        EE_SCREENS_SEFMX_FILE_OPEN_READ => return Some(fs_direct::spec_open_read(file(p))),
        EE_SCREENS_SEFMX_FILE_CLOSE => fs_direct::spec_close(file(p)),
        EE_SCREENS_SEFMX_FILE_DELETE => Ffi.spec_delete(file(p)),
        _ => return crate::screens::editor_more_direct::sefmx(op, p, i, f),
    }
    Some(0)
}

/// cbindgen:ignore
mod sys {

    pub(crate) use crate::gamecpp::editor_actions_host::sea_new as ee_screenscpp_sea_new;
    pub(crate) use crate::gamecpp::editor_actions_host::see_wrap as ee_screenscpp_see_wrap;
}

/// The unit tab's host ops and statements answered in Rust (were `ee_screenscpp_seunx` cases: `EE_SCREENS_SEUN_OP_*`
/// with p0 the tab's control, `EE_SCREENS_SEUNX_*` with p0 the made object's out slot, p1 the object, p2 a second
/// one); None for the C++ host's.
pub(crate) fn seunx(
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
    op: u32,
    p: [usize; 3],
    i: &mut [i32; 4],
    f: &mut [f32; 4],
    out: &mut usize,
) -> Option<i32> {
    use crate::screens::editor_seunx::*;
    use crate::screens::editor_unit::*;
    let mut slot = |v: usize| *out = v;
    match op {
        // ---- the host ops
        EE_SCREENS_SEUN_OP_REDRAW => {
            crate::frame::request_redraw();
        }
        EE_SCREENS_SEUN_OP_CLEAR_SELECTION => {
            crate::screens::editor_calls::sefm_call(EE_SCREENS_SEFM_CLEAR_SELECTION, 0, 0, None);
        }
        EE_SCREENS_SEUN_OP_SELECTED_COUNT => {
            return Some(crate::screens::editor_calls::sefm_selected_count() as i32);
        }
        EE_SCREENS_SEUN_OP_IN_VIEW => return Some(Ffi.view_contains(f[0], f[1]) as i32),
        // ---- the statements
        EE_SCREENS_SEUNX_RELEASE_ACTION => Ffi.action_dereference(p[1]),
        EE_SCREENS_SEUNX_CLEAR_GHOSTS => crate::gamecpp::world::clear_ghosts(owner),
        EE_SCREENS_SEUNX_GAME_VIEW => crate::screens::cpp_direct::set_game_view(f[0], f[1], f[2], f[3]),
        EE_SCREENS_SEUNX_CLEAR_B529066 => set!(gB529066, false),
        EE_SCREENS_SEUNX_CLEAR_FOLLOWING => session.camera.set_following(false),
        EE_SCREENS_SEUNX_CLEAR_B529068 => set!(gB529068, false),
        EE_SCREENS_SEUNX_MINIMAP => return Some(crate::rts::minimap::installed() as i32),
        EE_SCREENS_SEUNX_MINIMAP_REFRESH => crate::gamecpp::minimap::refresh_view(),
        EE_SCREENS_SEUNX_REDRAW_ALL => {
            crate::frame::request_redraw();
        }
        EE_SCREENS_SEUNX_TYPE_AT => {
            let classes = crate::screens::editor_form_ffi::unit_classes(p[1]);
            return Some(classes.ids.get(i[0] as usize).copied().unwrap_or(-1));
        }
        EE_SCREENS_SEUNX_L_PRESSED => return Some(Ffi.mouse_left_just_pressed() as i32),
        EE_SCREENS_SEUNX_L_RELEASED => return Some(Ffi.mouse_left_just_unpressed() as i32),
        EE_SCREENS_SEUNX_L_DOWN => return Some(Ffi.mouse_left_down() as i32),
        EE_SCREENS_SEUNX_R_DOWN => return Some(Ffi.mouse_right_down() as i32),
        EE_SCREENS_SEUNX_R_PRESSED => return Some(Ffi.mouse_right_just_pressed() as i32),
        EE_SCREENS_SEUNX_R_RELEASED => return Some(Ffi.mouse_right_just_unpressed() as i32),
        EE_SCREENS_SEUNX_GET_UNIT => slot(Ffi.world_unit(i[0] as u32 as u64)),
        EE_SCREENS_SEUNX_PLAYER => slot(crate::gamecpp::records::g_player(i[0] as u32 as usize) as usize),
        _ => return crate::screens::editor_seunx_direct::seunx(owner, session, op, p, i, f, out),
    }
    Some(0)
}

/// `new EESEERust(kind, object)`: a Rust event of `kind` on `object`, wrapped.
pub(crate) fn see_on(kind: u32, object: usize) -> usize {
    let e = crate::screens::editor_whole_ffi::ee_screens_see_new(kind, object as *mut c_void);
    sys::ee_screenscpp_see_wrap(e)
}

/// Map table discovery, random seed and whole-map actions.
pub(crate) fn sempx(op: u32, i: &[i32; 4]) -> Option<i32> {
    use crate::screens::editor_map::EE_SCREENS_SEMP_OP_TERRAIN_COUNT;
    use crate::screens::editor_tabsx::*;
    use crate::screens::editor_whole::{EE_SCREENS_SEW_BLANK_MAP, EE_SCREENS_SEW_RANDOM_MAP};
    let t = || super::editor_setnx::terrain(i[0] as u32 as usize);
    match op {
        EE_SCREENS_SEMP_OP_TERRAIN_COUNT => return Some(ee_data::db_tables::terrains().len() as i32),
        EE_SCREENS_SEMPX_TERRAIN_EXISTS => return Some(t().is_some() as i32),
        EE_SCREENS_SEMPX_TERRAIN_IN_EDITOR => {
            return Some(t().is_some_and(|row| crate::gamecpp::records::terrain(row.table).mIsInEditor) as i32)
        }
        EE_SCREENS_SEMPX_TERRAIN_ID => return t().map(|row| row.id),
        EE_SCREENS_SEMPX_TERRAIN_NAME => {
            return t().map(|row| crate::gamecpp::records::terrain(row.table).mNameID as i32)
        }
        EE_SCREENS_SEMPX_BLANK_MAP => Ffi.action_dereference(sea_new(EE_SCREENS_SEW_BLANK_MAP, [i[0], i[1], i[2], 0])),
        EE_SCREENS_SEMPX_RANDOM_MAP => Ffi.action_dereference(sea_new(EE_SCREENS_SEW_RANDOM_MAP, [i[0], i[1], 0, 0])),
        EE_SCREENS_SEMPX_RANDOM_DRAW => return Some(map_seed(ee_base::time::ee_time_get())),
        _ => return None,
    }
    Some(0)
}

/// The shared maker's statements answered in Rust (were `ee_screenscpp_sepx` cases: p0 the control or the action, p1
/// a label, a control or an event; a made object's handle into i0 and i1); None for the C++ host's.
pub(crate) fn sepx(op: u32, p: [usize; 3]) -> Option<i32> {
    use crate::screens::editor_sepl::*;
    match op {
        EE_SCREENS_SEPX_POST_ACTION => crate::screens::actions_ffi::ee_screens_actions_post(p[0]),
        EE_SCREENS_SEPX_ACTION_RELEASE => Ffi.action_dereference(p[0]),
        EE_SCREENS_SEPX_MINIMAP => return Some(crate::rts::minimap::installed() as i32),
        EE_SCREENS_SEPX_MINIMAP_REDRAW => crate::gamecpp::minimap::ee_gamecpp_minimap_redraw(),
        _ => return None,
    }
    Some(0)
}

/// `gSefxText`.
static SEFX_TEXT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
/// The text, NUL-terminated (an empty one before its first string).
fn text_of(text: &Mutex<Vec<u8>>) -> Vec<u8> {
    let t = text.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if t.is_empty() {
        vec![0]
    } else {
        t
    }
}

/// `gResource->GetString(id, text)`: the language string (at most 4,499 bytes); a missing one leaves the text and
/// records the native error, as `UResourceFile::GetString`.
fn get_string(id: i64, text: &Mutex<Vec<u8>>) {
    match ee_base::util::strings::resource_string_for_get(id as u16) {
        Some(t) => *text.lock().unwrap_or_else(|e| e.into_inner()) = t,
        None => {
            ee_base::error::ee_error_record_native(1814);
        }
    }
}

/// Keep an owned copy while the dialog is displayed. The next string can replace the buffer.
pub(crate) fn exit_question() -> Vec<u8> {
    question_text(&SEFX_TEXT)
}
