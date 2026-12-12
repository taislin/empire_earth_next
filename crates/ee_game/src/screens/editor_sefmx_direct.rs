//! Editor lifecycle, camera, minimap and scenario operations on their Rust owners.
//! [`answer`] returns None for statements handled by the remaining game host.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::{c_char, c_void};
use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use ee_base::input::bindings::CachedBinding;
use ee_base::input::hotkey::{HotKeyEvent, ScanCode};
use ee_base::math::types::GeTransformation;
use ee_base::time::EeTimePoll;

use crate::gamecpp::globals::{get, set};
use crate::screens::editor_form::*;
use crate::screens::editor_sefmx::*;
use crate::screens::editor_tabsx::{EE_SCREENS_SEELX_MOUSE_X, EE_SCREENS_SEELX_MOUSE_Y};
use crate::screens::game_cpp::{Cpp as _, Ffi};
use crate::screens::{actions, world_form};

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

#[inline]
fn cptr<T>(h: usize) -> *const T {
    core::ptr::with_exposed_provenance(h)
}

/// `EESEOut`: the handle into i0 (low 32 bits) and i1 (high).
fn out(i: &mut [i32; 4], v: usize) -> i32 {
    i[0] = v as u64 as u32 as i32;
    i[1] = (v as u64 >> 32) as u32 as i32;
    0
}

/// Refresh the minimap texture before Iced draws the next editor frame.
pub(crate) fn update_minimap() {
    let map = get!(gMiniMap);
    if !map.is_null() {
        crate::gamecpp::minimap::ee_gamecpp_minimap_update_world_texture(map);
    }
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
        EE_SCREENS_SEFMX_POST_ACTION => crate::screens::actions_ffi::ee_screens_actions_post(ptr(p[0])),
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
        EE_SCREENS_SEFMX_FONT_SMALL => {
            let font = get!(gU531930);
            set!(gSeplScreenFont, font)
        }
        EE_SCREENS_SEFMX_FONT_LARGE => {
            let font = get!(gU531938);
            set!(gSeplScreenFont, font)
        }
        EE_SCREENS_SEFMX_FREE_CAMERA => set!(gFreeCamera, i[0] != 0),
        EE_SCREENS_SEFMX_B529065 => set!(gB529065, i[0] != 0),
        EE_SCREENS_SEFMX_B529066_OFF => set!(gB529066, false),
        EE_SCREENS_SEFMX_FOLLOWING_OFF => set!(gCameraFollowing, false),
        EE_SCREENS_SEFMX_B529068_OFF => set!(gB529068, false),
        EE_SCREENS_SEFMX_SIGHT_UPDATES_OFF => set!(gSightUpdatesEnabled, false),
        // ---- the world, the camera and the view
        EE_SCREENS_SEFMX_GAME_VIEW => crate::screens::cpp_direct::set_game_view(f[0], f[1], f[2], f[3]),
        EE_SCREENS_SEFMX_REBUILD_ACTIVE_UNITS => {
            crate::gamecpp::world::ee_gamecpp_world_rebuild_active(crate::gamecpp::records::g_world() as *mut c_void)
        }
        EE_SCREENS_SEFMX_REFRESH_UNITS => {
            crate::gamecpp::world::ee_gamecpp_world_sight_all(crate::gamecpp::records::g_world() as *mut c_void, false)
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
            use crate::gamecpp::rast::{game_viewport, view_rectangle};
            let r = view_rectangle(game_viewport());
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
        EE_SCREENS_SEFMX_MINIMAP => return Some(!get!(gMiniMap).is_null() as i32),
        EE_SCREENS_SEFMX_MINIMAP_REFRESH_VIEW => crate::gamecpp::minimap::refresh_view(get!(gMiniMap)),
        EE_SCREENS_SEFMX_MINIMAP_UPDATE => {
            crate::screens::mini_map_calls::ffi::ee_screens_mm_update(get!(gMiniMap) as usize)
        }
        EE_SCREENS_SEFMX_MINIMAP_REDRAW => crate::gamecpp::minimap::ee_gamecpp_minimap_redraw(get!(gMiniMap)),
        // ---- the units
        EE_SCREENS_SEFMX_UNIT_PLACED => {
            return Some(crate::gamecpp::records::with_unit(p[0] as _, |u| u.rts.mTileNode.is_some()) as i32);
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
    // SAFETY: the maker's arguments
    unsafe { sys::ee_screenscpp_sea_new(kind, core::ptr::null_mut(), a.as_ptr()) as usize }
}

/// The trigger-only save's file `FSFileSpec*` p0 (`SefxFile`).
fn file(p: [usize; 3]) -> usize {
    p[0]
}

/// The form's statements on its objects answered in Rust: the makers and deletes of the objects Rust owns (the
/// poll) or makes through an existing maker (bitmaps, actions, events, file specs), the reference counts, the keys,
/// the camera turns, the units' handles and the trigger-only save's files; None for the C++ host's.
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
    let ga = |kind: u32| crate::gamecpp::game_actions_cpp_host::ga_new(kind) as usize;
    unsafe {
        match op {
            // ---- the poll (a `TMPoll` is its Rust record: Rust's own)
            EE_SCREENS_SEFMX_NEW_POLL => {
                let poll = Box::into_raw(Box::new(EeTimePoll::default()));
                // SAFETY: the new poll
                ee_base::time::ee_time_poll_init(poll, 500, 0, false);
                return Some(out(i, poll as usize));
            }
            // SAFETY: the form's poll
            EE_SCREENS_SEFMX_POLL_START => ee_base::time::ee_time_poll_start(ptr::<EeTimePoll>(p[0])),
            EE_SCREENS_SEFMX_DELETE_POLL => {
                if p[0] != 0 {
                    // SAFETY: the poll NEW_POLL made, deleted once
                    drop(Box::from_raw(ptr::<EeTimePoll>(p[0])));
                }
            }
            // ---- the actions and events
            EE_SCREENS_SEFMX_NEW_SCROLL => return Some(out(i, ga(EE_SCREENS_GA_SCROLL))),
            EE_SCREENS_SEFMX_DEREF_SCROLL => Ffi.action_dereference(p[0]),
            EE_SCREENS_SEFMX_NEW_EXIT_ACTION => return Some(out(i, sea_new(EE_SCREENS_SEW_EXIT, [0; 4]))),
            _ if op == sex(EE_SCREENS_SEX_NEW_SAVE_ACTION) => {
                return Some(out(i, sea_new(EE_SCREENS_SEW_SAVE, [0; 4])))
            }
            _ if op == sex(EE_SCREENS_SEX_NEW_TEST_ACTION) => {
                return Some(out(i, sea_new(EE_SCREENS_SEW_TEST, [0; 4])))
            }
            _ if op == sex(EE_SCREENS_SEX_NEW_CENTER) => return Some(out(i, ga(EE_SCREENS_GA_CENTER_CAMERA))),
            _ if op == sex(EE_SCREENS_SEX_CENTER_UNIT) => {
                let id = super::editor_form_ffi::selected_unit_id(i[0] as u32);
                let unit = crate::rts::units::ee_rts_unit_resolve(id);
                // SAFETY: the live EEARust p0's record
                crate::screens::game_actions_ffi::ee_screens_ga_set_unit(actions::ga_fields(p[0]), unit);
            }
            _ if op == sex(EE_SCREENS_SEX_CENTER_LOCATION) => {
                // SAFETY: the live EEARust p0's record
                crate::screens::game_actions_ffi::ee_screens_ga_set_location(actions::ga_fields(p[0]), i[0], i[1]);
            }
            EE_SCREENS_SEFMX_PREVIEW_PLACEMENT => Ffi.mf_preview_placement_mouse(),
            EE_SCREENS_SEFMX_SCROLL_UPDATE => {
                let at = crate::gamecpp::msg_direct::mouse_position();
                // SAFETY: the live edge scroll's record
                crate::screens::game_actions_ffi::ee_screens_ga_scroll_update(actions::ga_fields(p[0]), at.x, at.y);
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
                SEFX_UNIT.store(crate::rts::units::ee_rts_unit_resolve(i[0] as u32) as usize, Ordering::Relaxed)
            }
            EE_SCREENS_SEFMX_RESOLVED => return Some(out(i, SEFX_UNIT.load(Ordering::Relaxed))),
            EE_SCREENS_SEFMX_UNIT_ID => {
                if p[0] == 0 {
                    return Some(-1);
                }
                return Some(crate::gamecpp::records::with_unit(p[0] as _, |u| u.rts.mUnitID as i32));
            }
            EE_SCREENS_SEFMX_UNIT_CARGO_ROOM | EE_SCREENS_SEFMX_UNIT_CARGO_COUNT => {
                let cx = crate::gamecpp::records::complex_of(p[0] as usize);
                let n = crate::gamecpp::records::with_unit(cx, |c| {
                    if op == EE_SCREENS_SEFMX_UNIT_CARGO_ROOM {
                        c.complex.mCargoRoom as i64
                    } else {
                        c.complex.mCargo.len() as i64
                    }
                });
                return Some((n > 0) as i32);
            }
            EE_SCREENS_SEFMX_UNIT_REFERENCE => crate::gamecpp::unit_reference(p[0] as _),
            EE_SCREENS_SEFMX_UNIT_DEREFERENCE => crate::gamecpp::unit_dereference(p[0] as _),
            // ---- the tab groups
            EE_SCREENS_SEFMX_NEW_TAB_GROUP => {
                // SAFETY: the live editor's Rust form; the tab's parts p0 and the index p2
                let g = {
                    crate::screens::editor_groups_ffi::create(
                        i[0] as u32,
                        ptr::<c_void>(p[1]),
                        ptr::<c_void>(p[0]),
                        &mut *ptr::<u32>(p[2]),
                    )
                };
                return Some(out(i, g));
            }
            EE_SCREENS_SEFMX_SET_RECTANGLE => {
                if let Some(form) = world_form::get(ptr(p[1])) {
                    form.set_rectangle(ge_rect(f));
                }
            }
            EE_SCREENS_SEFMX_MOUSE_BOUNDS_WINDOW => {
                let (w, h) = (Ffi.game_window_width() as f32, Ffi.game_window_height() as f32);
                let m = crate::gamecpp::records::g_mouse_rts();
                m.mBounds = ge_rect(&[0.0, 0.0, w, h]);
                // SAFETY: the mouse's own members
                ee_render::gfx::ffi::ee_gfx_mouse_clamp(&mut m.mPosition, &m.mBounds);
            }
            // ---- the camera turns
            EE_SCREENS_SEFMX_TURN_RESET => {
                *SEFX_TURN.lock().unwrap_or_else(|e| e.into_inner()) = GeTransformation::IDENTITY
            }
            EE_SCREENS_SEFMX_TURN_YPR => {
                let mut t = SEFX_TURN.lock().unwrap_or_else(|e| e.into_inner());
                // SAFETY: the transformation, held
                ee_base::math::ffi::ee_ge_t_set_orientation(&mut *t, 4, f[0], f[1], f[2]);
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
                // SAFETY: the live file spec
                return Some({ ee_base::fs::cppfile::file_open(file(p) as *mut c_void, write) } as i32);
            }
            EE_SCREENS_SEFMX_FILE_OPEN_READ => return Some(fs_direct::spec_open_read(file(p))),
            EE_SCREENS_SEFMX_FILE_CLOSE => fs_direct::spec_close(file(p)),
            EE_SCREENS_SEFMX_FILE_DELETE => Ffi.spec_delete(file(p)),
            EE_SCREENS_SEFMX_TEXT_OPEN => {
                // `PlatFOpen(gStartupVolume + gStartupDirectory + "ScenarioTriggers.txt", "w")`
                let mut path = Vec::new();
                for directory in [false, true] {
                    let s =
                        ee_base::ustring::ee_ustring_startup_path(directory) as *const ee_base::fs::spec::EeFsString;
                    // SAFETY: the startup strings are Rust-owned for the process
                    path.extend_from_slice((*s).bytes());
                }
                path.extend_from_slice(b"ScenarioTriggers.txt\0");
                // SAFETY: a C string and mode
                return Some(out(i, { sys::PlatFOpen(path.as_ptr().cast::<c_char>(), c"w".as_ptr()) } as usize));
            }
            // SAFETY: the open stream p2 and the bytes at p0
            EE_SCREENS_SEFMX_TEXT_WRITE => {
                libc::fwrite(cptr::<c_void>(p[0]), 1, i[0] as usize, ptr::<libc::FILE>(p[2]));
            }
            // SAFETY: the open stream p0
            EE_SCREENS_SEFMX_TEXT_CLOSE => {
                libc::fclose(ptr::<libc::FILE>(p[0]));
            }
            _ => return crate::screens::editor_more_direct::sefmx(op, p, i, f),
        }
    }
    Some(0)
}

/// cbindgen:ignore
mod sys {

    pub(crate) use crate::gamecpp::editor_actions_host::sea_new as ee_screenscpp_sea_new;
    pub(crate) use crate::gamecpp::editor_actions_host::see_wrap as ee_screenscpp_see_wrap;
    pub(crate) use ee_base::plat_sys::file::imp::PlatFOpen;
}

/// The unit tab's host ops and statements answered in Rust (were `ee_screenscpp_seunx` cases: `EE_SCREENS_SEUN_OP_*`
/// with p0 the tab's control, `EE_SCREENS_SEUNX_*` with p0 the made object's out slot, p1 the object, p2 a second
/// one); None for the C++ host's.
pub(crate) fn seunx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_seunx::*;
    use crate::screens::editor_unit::*;
    // SAFETY: p0 the statement's out slot where named
    let slot = |v: usize| unsafe { *(ptr::<usize>(p[0])) = v };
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
        EE_SCREENS_SEUNX_CLEAR_GHOSTS => {
            crate::gamecpp::world::ee_gamecpp_world_clear_ghosts(crate::gamecpp::records::g_world() as *mut c_void)
        }
        EE_SCREENS_SEUNX_GAME_VIEW => crate::screens::cpp_direct::set_game_view(f[0], f[1], f[2], f[3]),
        EE_SCREENS_SEUNX_CLEAR_B529066 => set!(gB529066, false),
        EE_SCREENS_SEUNX_CLEAR_FOLLOWING => set!(gCameraFollowing, false),
        EE_SCREENS_SEUNX_CLEAR_B529068 => set!(gB529068, false),
        EE_SCREENS_SEUNX_MINIMAP => return Some(!get!(gMiniMap).is_null() as i32),
        EE_SCREENS_SEUNX_MINIMAP_REFRESH => crate::gamecpp::minimap::refresh_view(get!(gMiniMap)),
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
        _ => return crate::screens::editor_seunx_direct::seunx(op, p, i, f),
    }
    Some(0)
}

/// `new EESEERust(kind, object)`: a Rust event of `kind` on `object`, wrapped.
pub(crate) fn see_on(kind: u32, object: usize) -> usize {
    let e = crate::screens::editor_whole_ffi::ee_screens_see_new(kind, object as *mut c_void);
    sys::ee_screenscpp_see_wrap(e) as usize
}

/// The terrain tab's host ops and statements answered in Rust (were `ee_screenscpp_setnx` cases: p0 the control or
/// the made object's out slot, p1 the form, the object or a control, p2 a second one); None for the C++ host's.
pub(crate) fn setnx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_setnx::*;
    use crate::screens::editor_terrain::*;
    // SAFETY: p0 the statement's out slot where named
    let slot = |v: usize| unsafe { *(ptr::<usize>(p[0])) = v };
    unsafe {
        match op {
            // ---- the text (`sSetnxText`) and the radios made with it
            EE_SCREENS_SETNX_STRING => get_string(i[0] as i64, &SETNX_TEXT),
            EE_SCREENS_SETNX_TEXT => {
                // the text's bytes (NUL-terminated; they live until the next string)
                slot(SETNX_TEXT.lock().unwrap_or_else(|e| e.into_inner()).as_ptr() as usize)
            }
            // ---- the terrain types and terrains (ee_data's tables)
            EE_SCREENS_SETN_OP_TYPE_TABLE | EE_SCREENS_SETNX_TT_GET => slot(terrain_type(i[0]) as usize),
            EE_SCREENS_SETNX_TT_COUNT => {
                return Some(ee_data::tables::ee_data_list_count(ee_data::tables::EeDataList::TerrainTypes) as i32)
            }
            EE_SCREENS_SETNX_TT_IN_EDITOR => {
                let t = terrain_type(i[0]);
                // SAFETY: a loaded terrain type's record
                return Some((!t.is_null() && { (*t).mIsInEditor }) as i32);
            }
            EE_SCREENS_SETNX_T_COUNT => return Some(ee_data::db_tables::terrains().len() as i32),
            EE_SCREENS_SETNX_T_IN_EDITOR => {
                let t = terrain(i[0]);
                // SAFETY: a loaded terrain's record
                return Some((!t.is_null() && { (*t).mIsInEditor }) as i32);
            }
            _ => return crate::screens::editor_sorted::setnx(op, p, i, f),
        }
    }
    Some(0)
}

/// `EETerrainTypeTable::Get(index)`: the terrain type `index`, NULL past the list.
fn terrain_type(index: i32) -> *const ee_data::tables::EeDataTerrainTypeFields {
    use ee_data::tables::{ee_data_list_count, ee_data_list_get, EeDataList};
    let k = index as u32 as usize;
    if k < ee_data_list_count(EeDataList::TerrainTypes) {
        ee_data_list_get(EeDataList::TerrainTypes, k) as *const ee_data::tables::EeDataTerrainTypeFields
    } else {
        core::ptr::null()
    }
}

/// `EETerrainTable::Get(index)`: the loaded terrain `index`, NULL past the table or for an entry with a negative id.
fn terrain(index: i32) -> *const ee_data::tables::EeDataTerrainFields {
    let t = ee_data::db_tables::terrains().at(index as u32 as usize) as *const ee_data::tables::EeDataTerrainFields;
    // SAFETY: a loaded terrain's record (its first base)
    if t.is_null() || unsafe { (*t).mID } < 0 {
        core::ptr::null()
    } else {
        t
    }
}

/// Map table discovery, random seed and whole-map actions.
pub(crate) fn sempx(op: u32, p: [usize; 3], i: &mut [i32; 4]) -> Option<i32> {
    use crate::screens::editor_map::EE_SCREENS_SEMP_OP_TERRAIN_COUNT;
    use crate::screens::editor_tabsx::*;
    use crate::screens::editor_whole::{EE_SCREENS_SEW_BLANK_MAP, EE_SCREENS_SEW_RANDOM_MAP};
    use ee_base::random::{ee_urandom_generate_int, EeURandom};
    let t = || terrain(i[0]);
    unsafe {
        match op {
            EE_SCREENS_SEMP_OP_TERRAIN_COUNT => return Some(ee_data::db_tables::terrains().len() as i32),
            EE_SCREENS_SEMPX_TERRAIN_EXISTS => return Some(!t().is_null() as i32),
            // SAFETY (the three): the loaded terrain i0 (the composer asked EXISTS first)
            EE_SCREENS_SEMPX_TERRAIN_IN_EDITOR => return Some({ (*t()).mIsInEditor } as i32),
            EE_SCREENS_SEMPX_TERRAIN_ID => return Some({ (*t()).mID } as i32),
            EE_SCREENS_SEMPX_TERRAIN_NAME => return Some({ (*t()).mNameID } as i32),
            EE_SCREENS_SEMPX_BLANK_MAP => {
                Ffi.action_dereference(sea_new(EE_SCREENS_SEW_BLANK_MAP, [i[0], i[1], i[2], 0]))
            }
            EE_SCREENS_SEMPX_RANDOM_MAP => {
                Ffi.action_dereference(sea_new(EE_SCREENS_SEW_RANDOM_MAP, [i[0], i[1], 0, 0]))
            }
            EE_SCREENS_SEMPX_RANDOM_NEW => {
                // `URandomIntegers()`: seed 0 taken as 1, the generator's constants
                let r = EeURandom { seed: 1, multiplier: 0x343fd, modulus: 0x8000_0000, increment: 0x269ec3 };
                return Some(out(i, Box::into_raw(Box::new(r)) as usize));
            }
            // SAFETY: the generator RANDOM_NEW made
            EE_SCREENS_SEMPX_RANDOM_SEED => (*(ptr::<EeURandom>(p[0]))).seed = ee_base::time::ee_time_get(),
            EE_SCREENS_SEMPX_RANDOM_DRAW => {
                // SAFETY: the generator RANDOM_NEW made
                return Some({ ee_urandom_generate_int(ptr::<EeURandom>(p[0]), 0, 1_000_000) } as i32);
            }
            EE_SCREENS_SEMPX_RANDOM_DELETE => {
                if p[0] != 0 {
                    // SAFETY: the generator RANDOM_NEW made, deleted once
                    drop(Box::from_raw(ptr::<EeURandom>(p[0])));
                }
            }
            _ => return None,
        }
    }
    Some(0)
}

/// The shared maker's statements answered in Rust (were `ee_screenscpp_sepx` cases: p0 the control or the action, p1
/// a label, a control or an event; a made object's handle into i0 and i1); None for the C++ host's.
pub(crate) fn sepx(op: u32, p: [usize; 3]) -> Option<i32> {
    use crate::screens::editor_sepl::*;
    use crate::screens::editor_seplx::*;
    match op {
        EE_SCREENS_SEPX_POST_ACTION => crate::screens::actions_ffi::ee_screens_actions_post(ptr(p[0])),
        EE_SCREENS_SEPX_ACTION_RELEASE => Ffi.action_dereference(p[0]),
        EE_SCREENS_SEPX_MINIMAP => return Some(!get!(gMiniMap).is_null() as i32),
        EE_SCREENS_SEPX_MINIMAP_REDRAW => crate::gamecpp::minimap::ee_gamecpp_minimap_redraw(get!(gMiniMap)),
        EE_SCREENS_SEPX_CIV_COUNT => return Some(ee_sim::tech::civ::ee_tech_civ_civilization_count() as i32),
        _ => return None,
    }
    Some(0)
}

// ---- the editor statement hosts' texts (once `gSefxText`, the form's and its tabs', and the terrain tab's
// `sSetnxText`): NUL-terminated

/// `gSefxText`.
static SEFX_TEXT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
/// `sSetnxText`.
static SETNX_TEXT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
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

/// `gSefxText`'s bytes (NUL-terminated; they live until its next string): the editor's exit question
/// (`EE_SCREENS_SEFMX_SEX + EE_SCREENS_SEX_ASK_EXIT`, the C++'s).
pub fn ee_screens_sefx_text() -> *const c_char {
    let mut t = SEFX_TEXT.lock().unwrap_or_else(|e| e.into_inner());
    if t.is_empty() {
        t.push(0);
    }
    t.as_ptr().cast::<c_char>()
}
