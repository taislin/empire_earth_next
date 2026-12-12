//! More of the scenario editor's single statements answered in Rust (UI round 14; were cases of
//! `ee_screenscpp_seet`/`_sect`, `_seetx`, `_sepl`, `_sepx`, `_sefmx`, `_seltx` and `_setnx` in Scenario
//! Editor/EEUIFScenarioEditor.cpp): the toolkit's calls on its Rust objects, the tables' reads, the file specs.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::{c_char, c_int, c_void};
use std::sync::Mutex;

use ee_base::math::types::{Ge2DPoint, GeRectangle};
use ee_base::time::EeTimePoll;
use ee_base::ustring::EeUWideStringObj;

use crate::screens::mouse_modes::{EeScreensBuildGateFields, EeScreensBuildWallFields, EeScreensSeUnitParts};

/// cbindgen:ignore
mod sys {

    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_create;
    pub(crate) use ee_sim::units::uck_dispatch::game::ee_units_uck_dispatch;
}

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

#[inline]
fn cptr<T>(h: usize) -> *const T {
    core::ptr::with_exposed_provenance(h)
}

/// `EEUnitClass::IsLandBuilding()` (its class body).
fn is_land_building(class: usize) -> bool {
    use ee_sim::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING;
    let n = core::ptr::null_mut();
    // SAFETY: a live unit class
    unsafe {
        sys::ee_units_uck_dispatch(EE_UNITS_BODY_IS_LAND_BUILDING, class as *mut c_void, n, 0, 0, 0, n.cast()) != 0
    }
}

use crate::gamecpp::db_media::EeGameTerrain;
use crate::gamecpp::globals::get;

/// The text of `length` bytes at `bytes` as the C++ made a `UWideString` of it (up to its first NUL).
///
/// # Safety
/// `bytes` holds `length` bytes.
unsafe fn wide(bytes: usize, length: i32) -> EeUWideStringObj {
    // SAFETY: the contract
    EeUWideStringObj::from_bytes(unsafe { core::slice::from_raw_parts(bytes as *const u8, length.max(0) as usize) })
}

/// Resource counts and sorted technology IDs shared by condition and effect screens.
pub(crate) fn seet(op: u32, i: &[i32; 4]) -> Option<i32> {
    use crate::screens::editor_effects::*;
    Some(match op {
        EE_SCREENS_SEET_OP_GRAPHIC_COUNT => ee_render::gfx::geffect_table::ee_gfx_geffect_count() as i32,
        EE_SCREENS_SEET_OP_BEHAVIOR_COUNT => 129,
        EE_SCREENS_SEET_OP_UNIT_TYPE_COUNT => ee_sim::units::uc_rest::ee_units_unit_type_count() as i32,
        EE_SCREENS_SEET_OP_TECH => crate::screens::editor_sorted::tech_at(i[2]),
        _ => return None,
    })
}

/// Kept formatted text of `EE_SCREENS_SEETX_FORMAT_*` (was `sSeetText`).
static SEET_TEXT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// `EESEWrite`: copies `bytes` into `buf` (cap `cap`) and answers the whole length.
///
/// # Safety
/// `buf` holds `cap.max(0)` writable bytes.
unsafe fn write_bytes(buf: usize, cap: i32, bytes: &[u8]) -> i32 {
    let n = bytes.len().min(cap.max(0) as usize);
    // SAFETY: the caller's contract
    unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), buf as *mut u8, n) };
    bytes.len() as i32
}

/// `EESEOut`: stores a handle in `i[0]` (low 32 bits) and `i[1]` (high 32 bits).
fn out_i(i: &mut [i32; 4], v: usize) -> i32 {
    let v = v as u64;
    i[0] = v as u32 as i32;
    i[1] = (v >> 32) as u32 as i32;
    0
}

fn unit_parts_new() -> usize {
    Box::into_raw(Box::new(EeScreensSeUnitParts {
        mBuildWall: crate::screens::placement_ffi::ee_screens_wall_new(true),
        mBuildGate: crate::screens::placement_ffi::ee_screens_gate_new(true),
    })) as usize
}

/// The unit tab's gate placement (`&SeunTab(tab)->mBuildGate`).
///
/// # Safety
/// `tab` is a live `EeScreensSeUnitParts`.
pub(crate) unsafe fn unit_gate<'a>(tab: usize) -> &'a mut EeScreensBuildGateFields {
    // SAFETY: the caller's contract
    unsafe { &mut (*(tab as *mut EeScreensSeUnitParts)).mBuildGate }
}

/// The unit tab's wall placement (`&SeunTab(tab)->mBuildWall`).
///
/// # Safety
/// `tab` is a live `EeScreensSeUnitParts`.
pub(crate) unsafe fn unit_wall<'a>(tab: usize) -> &'a mut EeScreensBuildWallFields {
    // SAFETY: the caller's contract
    unsafe { &mut (*(tab as *mut EeScreensSeUnitParts)).mBuildWall }
}

/// An `EEARust` prefix up to `mName` (ee/EEARust.h: `RustAction`, `mPoint`, `mEdges`, `mPoll`, strings).
#[repr(C)]
struct ActionWithText {
    action: crate::screens::actions::RustAction,
    point: Ge2DPoint,
    edges: GeRectangle,
    poll: EeTimePoll,
    text: EeUWideStringObj,
    player_name: EeUWideStringObj,
    game_name: EeUWideStringObj,
    file_name: ee_base::ustring::EeUStringObj,
    description: ee_base::ustring::EeUStringObj,
    name: ee_base::ustring::EeUStringObj,
}

/// The question answer callback `ee_screens_question_answer(group, which)` as a dialog callback.
fn qa_callback(group: u32, which: u32) -> Option<crate::gamecpp::server_direct::Callback> {
    let f = crate::screens::question_answers_ffi::ee_screens_question_answer(group, which);
    if f.is_null() {
        None
    } else {
        // SAFETY: `ee_screens_question_answer` returns a `void (*)(UIForm*)` callback
        Some(unsafe { core::mem::transmute::<*const c_void, crate::gamecpp::server_direct::Callback>(f) })
    }
}

/// `gUserInterface`.
fn user_interface() -> *mut c_void {
    get!(gUserInterface)
}

/// The trigger tab family's statements (were `ee_screenscpp_seetx` cases: p0 and p1 the objects, p2 the out word);
/// None for the C++ host's.
pub(crate) fn seetx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_effects::*;
    use crate::screens::editor_trigx::*;
    // SAFETY: p2 the statement's out word where named
    let out = |v: usize| unsafe { *(ptr::<usize>(p[2] as usize)) = v };
    let behavior = |k: i32| ee_data::tables::cp_behavior(k as usize);
    match op {
        EE_SCREENS_SEETX_FORMAT_NUMBER => {
            // SAFETY: p1 holds i0 bytes of format string
            let mut fmt = unsafe { wide(p[1], i[0]) };
            let mut buf = [0u8; 512];
            // SAFETY: NUL-terminated format string and stack buffer
            let n = unsafe {
                libc::snprintf(
                    buf.as_mut_ptr().cast::<c_char>(),
                    buf.len(),
                    fmt.bytes().as_ptr().cast::<c_char>(),
                    i[1] as u32 as u32,
                )
            };
            // SAFETY: temporary wide string
            unsafe { fmt.free() };
            let len = if n < 0 { 0 } else { (n as usize).min(buf.len() - 1) };
            *SEET_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = buf[..len].to_vec();
        }
        EE_SCREENS_SEETX_FORMAT_FLOAT => {
            let mut buf = [0u8; 512];
            // SAFETY: p0 is a NUL-terminated C format string
            let n = unsafe {
                libc::snprintf(buf.as_mut_ptr().cast::<c_char>(), buf.len(), cptr::<c_char>(p[0] as usize), f[0] as f64)
            };
            let len = if n < 0 { 0 } else { (n as usize).min(buf.len() - 1) };
            *SEET_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = buf[..len].to_vec();
        }
        EE_SCREENS_SEETX_KEPT_TEXT => {
            let text = SEET_TEXT.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: p2 holds i3 bytes
            return Some(unsafe { write_bytes(p[2], i[3], &text) });
        }
        EE_SCREENS_SEETX_GRAPHIC => out(ee_render::gfx::geffect_table::ee_gfx_geffect_get(i[0] as u32 as u32) as usize),
        EE_SCREENS_SEETX_UNIT_TYPE_CLASS => {
            out(crate::gamecpp::records::uc_at(ee_sim::units::uc_rest::ee_units_unit_type_at(i[0] as u32) as usize)
                as usize)
        }
        _ if (EE_SCREENS_SEETX_BEHAVIOR..EE_SCREENS_SEETX_BEHAVIOR + 16).contains(&op) => {
            let b = behavior(i[0]);
            return Some(match (op - EE_SCREENS_SEETX_BEHAVIOR) as i32 {
                EE_SCREENS_SEET_B_SETTABLE => b.mIsSettable as i32,
                EE_SCREENS_SEET_B_INT1_MIN => b.mIntValue1Min,
                EE_SCREENS_SEET_B_INT1_MAX => b.mIntValue1Max,
                EE_SCREENS_SEET_B_INT2_MIN => b.mIntValue2Min,
                EE_SCREENS_SEET_B_INT2_MAX => b.mIntValue2Max,
                EE_SCREENS_SEET_B_FLOAT_MIN => b.mFloatSliderMin,
                EE_SCREENS_SEET_B_FLOAT_MAX => b.mFloatSliderMax,
                EE_SCREENS_SEET_B_FLOAT_SCALE => b.mFloatSliderScale,
                _ => return None,
            });
        }
        _ => return None,
    }
    Some(0)
}

/// Direct world updates from the Players page.
pub(crate) fn sepl(op: u32, i: &mut [i32; 4]) -> Option<i32> {
    use crate::screens::editor_players::*;
    match op {
        EE_SCREENS_SEPL_OP_SET_STANCE => crate::gamecpp::world::ee_gamecpp_world_set_stance(
            crate::gamecpp::records::g_world() as *mut c_void,
            i[0] as u32,
            i[1] as i32,
            i[2] as i32,
        ),
        EE_SCREENS_SEPL_OP_MINIMAP_RECOLOR => crate::gamecpp::minimap::ee_gamecpp_minimap_recolor(get!(gMiniMap)),
        _ => return None,
    }
    Some(0)
}

/// The shared maker's statements (were `ee_screenscpp_sepx` cases: p2 the made control); None for the C++ host's.
pub(crate) fn sepx(op: u32, p: [usize; 3], i: &mut [i32; 4]) -> Option<i32> {
    use crate::screens::editor_sepl::*;
    use crate::screens::editor_seplx::*;
    // SAFETY: (every arm) live controls, players, and buffers per the statement contract
    unsafe {
        match op {
            EE_SCREENS_SEPX_SET_PLAYER_COLOR => {
                let mut rgb = [0.0; 3];
                ee_data::tables::ee_data_player_color(i[1] as usize, 0, &mut rgb);
                let pl = &mut *ee_sim::units::player_objects::objects_of(crate::gamecpp::records::g_player(
                    i[0] as usize,
                ) as u64);
                let changed = [pl.mColor.red, pl.mColor.green, pl.mColor.blue] != rgb;
                ee_sim::units::player_rest::set_player_color(&mut pl.mColor, &mut pl.mShadeColor, rgb);
                return Some(i32::from(changed));
            }
            EE_SCREENS_SEPX_POST_406 | EE_SCREENS_SEPX_POST_407 => {
                let pl = crate::gamecpp::records::g_player(i[0] as usize);
                let epoch = crate::tech_tree::objects::with_tree(crate::tech_tree::objects::player_tree(pl), |t| {
                    t.mStartEpoch as isize as usize
                });
                let msg = if op == EE_SCREENS_SEPX_POST_406 { 0x406 } else { 0x407 };
                crate::screens::editor_selt_direct::post_editor(msg, i[0] as isize as usize, epoch);
            }
            EE_SCREENS_SEPX_CIV_NAME_ID => {
                let c = ee_sim::tech::civ::ee_tech_civ_civilization(i[0] as u32).expect("a premade civilization");
                return Some(c.mNameID as i32);
            }
            EE_SCREENS_SEPX_CIV_FILE => {
                let c = ee_sim::tech::civ::ee_tech_civ_civilization(i[0] as u32).expect("a premade civilization");
                let bytes = core::ffi::CStr::from_ptr(c.mFileName.as_ptr()).to_bytes();
                return Some(write_bytes(p[1], i[3], bytes));
            }
            EE_SCREENS_SEPX_PLAYER_APPLY_CIV => {
                let pl = crate::gamecpp::records::g_player(i[0] as usize);
                let file = (*ee_sim::units::player_objects::names_of(pl as u64)).mCivilizationFile.as_obj().string();
                crate::screens::civ_whole_ffi::ee_screens_civ_apply_file(file, pl as *mut c_void);
            }
            // `GetLoadThread()->Post403((void*)(uintptr_t)i0, i1 != 0)`: a player's tech tree to reload
            EE_SCREENS_SEPX_POST_403 => {
                crate::screens::editor_selt_direct::post_editor(0x403, i[0] as isize as usize, (i[1] != 0) as usize)
            }
            EE_SCREENS_SEPX_TT_LAND_BUILDING => {
                return Some(is_land_building(crate::gamecpp::records::uc_at(i[0] as usize) as usize) as i32)
            }
            _ => return None,
        }
    }
    Some(0)
}

/// The form's statements (were `ee_screenscpp_sefmx` cases: p0 the statement's object); None for the C++ host's.
pub(crate) fn sefmx(op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_sefmx::*;
    use crate::screens::editor_selt_direct::{new, post};
    use crate::screens::editor_tabsx::EE_SCREENS_SEX_ASK_EXIT;
    // SAFETY: (every arm) live handles per the statement contract
    unsafe {
        match op {
            EE_SCREENS_SEFMX_NEW_QUICK_ACTION => {
                let act = crate::screens::editor_seunx_direct::ga_new(
                    crate::screens::game_actions::EE_SCREENS_GA_EDITOR_QUICK,
                );
                let ext = crate::screens::str_direct::g_ustring(
                    crate::gamecpp::global_objects::gScenarioExtension.as_mut_ptr().cast(),
                );
                ee_base::ustring::ee_ustring_assign((*(act as *mut ActionWithText)).name.rec, ext);
                return Some(out_i(i, act));
            }
            EE_SCREENS_SEFMX_CIVILIZATION_POINTS => {
                let civ = &mut *((p[1] + core::mem::size_of::<usize>()) as *mut crate::civilization::EeGameCivFields);
                let pts = crate::screens::es_direct::civ_builder_points() as i32 as u32;
                civ.mMaxPoints = pts;
                civ.mAvailablePoints = pts;
            }
            EE_SCREENS_SEFMX_NEW_UNIT_PARTS => return Some(out_i(i, unit_parts_new())),
            EE_SCREENS_SEFMX_DELETE_TAB_GROUP => {
                let parts = crate::screens::editor_groups_ffi::remove(p[0] as usize);
                if parts != 0 {
                    drop(Box::from_raw(parts as *mut EeScreensSeUnitParts));
                }
            }
            EE_SCREENS_SEFMX_SCROLL_EDGES => {
                let w = crate::screens::obj_direct::gb_window_width();
                let h = crate::screens::obj_direct::gb_window_height();
                (*(ptr::<ActionWithText>(p[0] as usize))).edges =
                    GeRectangle { bottom: h - 1.0, left: 0.0, right: w - 1.0, top: 0.0 };
            }
            x if x == EE_SCREENS_SEFMX_SEX + EE_SCREENS_SEX_ASK_EXIT => {
                let text =
                    core::ffi::CStr::from_ptr(crate::screens::editor_sefmx_direct::ee_screens_sefx_text()).to_bytes();
                crate::gamecpp::server_direct::error_display(
                    crate::screens::dialog::EE_SCREENS_DIALOG_YES_NO_CANCEL,
                    text,
                    core::ptr::null_mut(),
                    qa_callback(crate::screens::question_answers_ffi::EE_SCREENS_QA_SE_EXIT, 0),
                    qa_callback(crate::screens::question_answers_ffi::EE_SCREENS_QA_SE_EXIT, 1),
                    false,
                );
            }
            EE_SCREENS_SEFMX_OPEN_CIV_BUILDER => {
                let civ = (p[1] + core::mem::size_of::<usize>()) as *mut c_void;
                return Some(crate::screens::ui_objects_ffi::ee_screens_ui_post(
                    user_interface().cast(),
                    0x420,
                    civ,
                    core::ptr::dangling_mut::<c_void>(),
                ) as i32);
            }
            EE_SCREENS_SEFMX_NEW_LOAD_THREAD => {
                // `new EESELoadThread(p2, 0)`: the handle into i0 (low 32 bits) and i1 (high)
                return Some(out_i(i, new(p[2])));
            }
            // `Post401()` (leave the editor and quit), `Post404()`, `Post405()` (start the scenario test)
            EE_SCREENS_SEFMX_POST_401 => post(p[0], 0x401, 0, 0),
            EE_SCREENS_SEFMX_POST_404 => post(p[0], 0x404, 0, 0),
            EE_SCREENS_SEFMX_POST_405 => post(p[0], 0x405, 0, 0),
            EE_SCREENS_SEFMX_THREAD_POST => post(p[0], i[0] as u32 as u32, p[2], 0),
            _ => return None,
        }
    }
    Some(0)
}

/// The load thread's and the text actions' statements (were `ee_screenscpp_seltx` cases: p1 the terrain or the file
/// spec, p2 a text of a2 bytes); None for the C++ host's.
pub(crate) fn seltx(op: u32, p: [usize; 3], a: [i64; 4]) -> Option<i64> {
    use crate::screens::editor_selt::*;
    use ee_base::fs::spec::EeFsSpec;
    // `EETerrainTable::Get(a0)`: the loaded entry, 0 past the table's end or for a negative id
    let terrain = |index: i64| {
        let t = ee_data::db_tables::terrains().at(index as u32 as usize) as *const EeGameTerrain;
        // SAFETY: a loaded terrain
        if t.is_null() || unsafe { (*t).fields.mID } < 0 {
            core::ptr::null()
        } else {
            t
        }
    };
    let spec = ptr::<EeFsSpec>(p[1] as usize);
    // SAFETY: (every arm) the statement's contract: p1 a live terrain or file spec
    unsafe {
        Some(match op {
            EE_SCREENS_SELTX_POST_TEXT => {
                let lt = &*(cptr::<crate::screens::editor_selt_direct::EeScreensSeLoadThread>(p[0] as usize));
                let act = lt.mChangeLoadText as *mut ActionWithText;
                let mut text = wide(p[2], a[2] as i32);
                ee_base::ustring::ee_uwstring_assign((*act).text.rec, text.rec);
                text.free();
                crate::screens::es_direct::post_action(lt.mChangeLoadText);
                0
            }
            EE_SCREENS_SELTX_SET_CLASS_MEDIA => {
                let _world = crate::screens::editor_selt_ffi::WorldWriteIfUnlocked::acquire();
                crate::preload::set_unit_class_media(p[1], a[0]);
                0
            }
            EE_SCREENS_SELTX_GHOST => {
                let _world = crate::screens::editor_selt_ffi::WorldWriteIfUnlocked::acquire();
                let rot = if a[1] != 0 {
                    let group = super::editor_form_ffi::active_handle(
                        crate::screens::editor_form::EE_SCREENS_SEFM_GROUP
                            + crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_UNITS as u32,
                    );
                    crate::screens::editor_unit_ffi::ee_screens_seun_angle(group)
                } else {
                    0.0
                };
                sys::ee_units_ghost_create(a[0], ptr::<c_void>(p[1] as usize), rot, 0);
                0
            }
            EE_SCREENS_SELTX_FEOF => (libc::feof((*spec).stream as *mut libc::FILE) != 0) as i64,
            EE_SCREENS_SELTX_FGETS => {
                (!libc::fgets(ptr::<c_char>(p[2] as usize), a[3] as c_int, (*spec).stream as *mut libc::FILE).is_null())
                    as i64
            }
            EE_SCREENS_SELTX_WRITE_HEADER => {
                libc::fprintf((*spec).stream as *mut libc::FILE, c"{Version_%d}\n\n".as_ptr(), a[0] as i32) as u32
                    as i64
            }
            EE_SCREENS_SELTX_MESSAGE | EE_SCREENS_SELTX_FORM_MESSAGE => {
                let bytes = core::slice::from_raw_parts(cptr::<u8>(p[2] as usize), a[2].max(0) as usize);
                crate::gamecpp::server_direct::error_display(
                    crate::screens::dialog::EE_SCREENS_DIALOG_MESSAGE,
                    bytes,
                    core::ptr::null_mut(),
                    None,
                    None,
                    true,
                );
                0
            }
            EE_SCREENS_SELTX_QUESTION | EE_SCREENS_SELTX_FORM_QUESTION => {
                let bytes = core::slice::from_raw_parts(cptr::<u8>(p[2] as usize), a[2].max(0) as usize);
                let cb = qa_callback(crate::screens::question_answers_ffi::EE_SCREENS_QA_SEIA, u32::from(a[0] != 0));
                crate::gamecpp::server_direct::error_display(
                    crate::screens::dialog::EE_SCREENS_DIALOG_QUESTION,
                    bytes,
                    ptr::<c_void>(p[1] as usize),
                    cb,
                    None,
                    false,
                );
                0
            }
            EE_SCREENS_SELTX_SPEC_COPY => {
                let dst = crate::screens::fs_direct::spec_new();
                ee_base::fs::spec::ee_fs_spec_assign(dst as *mut EeFsSpec, spec);
                dst as i64
            }
            EE_SCREENS_SELTX_TERRAIN => terrain(a[0]) as usize as i64,
            EE_SCREENS_SELTX_TERRAIN_NAME_ID => (*terrain(a[0])).fields.mNameID as i64,
            EE_SCREENS_SELTX_TERRAIN_CLASSES => {
                (*(cptr::<EeGameTerrain>(p[1] as usize))).members.mUnitClassCount as i64
            }
            EE_SCREENS_SELTX_TERRAIN_CLASS => {
                *(*(cptr::<EeGameTerrain>(p[1] as usize))).members.mUnitClasses.add(a[0] as u32 as usize) as i64
            }
            EE_SCREENS_SELTX_FOPEN_W => ee_base::fs::cppfile::ee_fs_file_fopen(spec, c"w".as_ptr()) as i64,
            EE_SCREENS_SELTX_FOPEN_R => ee_base::fs::cppfile::ee_fs_file_fopen(spec, c"r".as_ptr()) as i64,
            EE_SCREENS_SELTX_CLOSE => {
                ee_base::fs::cppfile::ee_fs_file_close(spec);
                0
            }
            EE_SCREENS_SELTX_CLASS_LAND_BUILDING => {
                let _world = crate::gamecpp::WorldReadGuard::acquire();
                is_land_building(p[1]) as i64
            }
            EE_SCREENS_SELTX_SPEC_FILE => {
                // `SetFile(text)`: the text p2's a2 bytes
                let data = cptr::<u8>(p[2]);
                // SAFETY: the editor passes a2 readable bytes at p2 for this operation.
                let bytes =
                    if data.is_null() || a[2] <= 0 { &[] } else { core::slice::from_raw_parts(data, a[2] as usize) };
                let t = crate::screens::game_cpp::EeScreensShimText::of(bytes);
                crate::screens::fs_direct::spec_set_file(p[1], t);
                0
            }
            EE_SCREENS_SELTX_SPEC_DELETE => {
                crate::screens::fs_direct::spec_delete(p[1]);
                0
            }
            _ => return None,
        })
    }
}

/// The unit tab's statements answered in Rust (were `ee_screenscpp_seunx` cases).
pub(crate) fn seunx(op: u32, p: [usize; 3], i: &[i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_seunx::*;
    // SAFETY: (every arm) live tab, control, unit, and out pointers per the statement contract
    unsafe {
        match op {
            EE_SCREENS_SEUNX_POST_402 => {
                crate::screens::editor_selt_direct::post_editor(0x402, i[0] as isize as usize, i[1] as isize as usize);
            }
            EE_SCREENS_SEUNX_MOUSE_TILE => {
                let pos = crate::gamecpp::msg_direct::mouse_position();
                let mut pt = [0 as i32; 2];
                crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
                    core::ptr::from_ref(&pos).cast(),
                    p[0] as *mut *mut c_void,
                    pt.as_mut_ptr().cast(),
                    true,
                );
                *(ptr::<i32>(p[1] as usize)) = pt[0];
                *(ptr::<i32>(p[2] as usize)) = pt[1];
            }
            EE_SCREENS_SEUNX_GATE_FIELDS => {
                *(ptr::<usize>(p[0] as usize)) =
                    core::ptr::addr_of_mut!((*(ptr::<EeScreensSeUnitParts>(p[1] as usize))).mBuildGate) as usize;
            }
            EE_SCREENS_SEUNX_WALL_FIELDS => {
                *(ptr::<usize>(p[0] as usize)) =
                    core::ptr::addr_of_mut!((*(ptr::<EeScreensSeUnitParts>(p[1] as usize))).mBuildWall) as usize;
            }
            EE_SCREENS_SEUNX_GATE_WALL_OF_UNIT => {
                let (pl, cls) = (crate::gamecpp::records::unit_player(p[2]), crate::gamecpp::records::unit_class(p[2]));
                let tech = (*crate::gamecpp::records::uc_fields(cls)).mTechnology;
                let node = crate::tech_tree::objects::get(crate::tech_tree::objects::player_tree(pl), tech);
                let wt = crate::tech_tree::objects::unit_class(node.expect("the tree's tech node"), 0);
                (*(ptr::<EeScreensSeUnitParts>(p[1] as usize))).mBuildGate.wall_type = wt as i32;
            }
            EE_SCREENS_SEUNX_GATE_UPDATE | EE_SCREENS_SEUNX_WALL_UPDATE => {
                let tab = &mut *(ptr::<EeScreensSeUnitParts>(p[1] as usize));
                let mut call: crate::screens::hud_direct::FormCallHead = core::mem::zeroed();
                call.o.mForm = super::ui_objects::main_game_form();
                if op == EE_SCREENS_SEUNX_GATE_UPDATE {
                    call.o.mGate = core::ptr::from_mut(&mut tab.mBuildGate).cast();
                    crate::screens::main_form_ffi::ee_screens_gate_update(
                        core::ptr::from_mut(&mut call).cast(),
                        &mut tab.mBuildGate,
                        f[0],
                        f[1],
                    );
                } else {
                    call.o.mWall = core::ptr::from_mut(&mut tab.mBuildWall).cast();
                    crate::screens::main_form_ffi::ee_screens_wall_update(
                        core::ptr::from_mut(&mut call).cast(),
                        &mut tab.mBuildWall,
                        f[0],
                        f[1],
                    );
                }
            }
            _ => return None,
        }
    }
    Some(0)
}

/// Read one selection into a private status model. The call record lives only through Fill.
pub(crate) fn unit_status(unit: usize) -> crate::screens::editor_unit::status::UnitStatus {
    let mut fields = crate::screens::main_form_fields::EeScreensStatusBoxFields::default();
    let mut model = crate::iced_ui::hud_model::HudModel::default();
    // SAFETY: Fill reads the selected unit under the world guard, keeps no pointers
    // to the local fields or call, and the temporary text is freed once.
    unsafe {
        let mut call = crate::screens::hud_direct::BoxCallHead {
            o: crate::screens::hud_fields::EeScreensStatusBoxCallObjects {
                mBox: core::ptr::from_mut(&mut fields).cast(),
                mUnit: ptr::<c_void>(unit),
                mComplex: core::ptr::null_mut(),
            },
            text: EeUWideStringObj::from_bytes(b""),
        };
        crate::screens::status_box_ffi::fill_editor(core::ptr::from_mut(&mut call).cast(), unit != 0, &mut model);
        call.text.free();
    }
    crate::screens::editor_unit::status::UnitStatus::read(&model)
}

/// The terrain tab's statements answered in Rust (were `ee_screenscpp_setnx` cases); None for the C++ host's.
pub(crate) fn setnx(op: u32, _p: [usize; 3], i: &[i32; 4], _f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_setnx::*;
    // `GetLoadThread()->Post408(i0)`, `Post409(i0)`: a terrain type's media to load, to unload
    if op == EE_SCREENS_SETNX_POST_408 || op == EE_SCREENS_SETNX_POST_409 {
        let message = if op == EE_SCREENS_SETNX_POST_408 { 0x408 } else { 0x409 };
        crate::screens::editor_selt_direct::post_editor(message, i[0] as isize as usize, 0);
        return Some(0);
    }
    None
}
