//! `extern "C"` for the load thread and the text actions (`editor_selt.rs`): the C++ members forward here; the
//! statements go to `ee_screenscpp_seltx` (`Scenario Editor/EESELoadThread.cpp`), the `_R_` ones are answered here.

use core::ffi::c_void;
use core::ptr::null_mut;

use ee_ui::direct::{self, Cpp};
use ee_ui::formobj::EeUiFormCall;

use crate::screens::editor_selt::*;

/// `kFPPrecision53` (`_PC_53`).
const FP_PRECISION53: u32 = 0x10000;

/// Acquires [`crate::gamecpp::world_write_lock`] when the calling thread holds no [`crate::sim_world`] guard yet.
pub(crate) struct WorldWriteIfUnlocked {
    acquired: bool,
}

impl WorldWriteIfUnlocked {
    pub(crate) fn acquire() -> Self {
        if crate::sim_world::is_locked_on_current_thread() {
            Self { acquired: false }
        } else {
            crate::gamecpp::world_write_lock(true);
            Self { acquired: true }
        }
    }
}

impl Drop for WorldWriteIfUnlocked {
    fn drop(&mut self) {
        if self.acquired {
            crate::gamecpp::world_write_lock(false);
        }
    }
}

/// One statement: the `_R_` ones here, the others the C++'s.
fn statement(op: u32, p: [usize; 3], a: [i64; 4]) -> i64 {
    use ee_base::util::fp;
    match op {
        // the class p1's name string and unit type (its record)
        // SAFETY: the statement's live class
        EE_SCREENS_SELTX_CLASS_NAME_ID => {
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            unsafe { (*crate::gamecpp::records::uc_fields(p[1])).mNameStringID as i64 }
        }
        // SAFETY: as above
        EE_SCREENS_SELTX_CLASS_TYPE => {
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            unsafe { (*crate::gamecpp::records::uc_fields(p[1])).mUnitType as i64 }
        }
        // `gUnitClassTable[a0]`
        EE_SCREENS_SELTX_CLASS => {
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            crate::gamecpp::records::uc_at(a[0] as usize) as i64
        }
        EE_SCREENS_SELTX_R_FP_IS53 => (fp::ee_util_fp_precision() == FP_PRECISION53) as i64,
        EE_SCREENS_SELTX_R_FP_SET53 => {
            fp::ee_util_fp_set_precision(FP_PRECISION53);
            0
        }
        EE_SCREENS_SELTX_R_FP_ROUNDING => fp::ee_util_fp_rounding() as i64,
        EE_SCREENS_SELTX_R_FP_ROUND0 => {
            fp::ee_util_fp_set_rounding(0);
            0
        }
        // a loaded object's release (UReferenceCounter's: Rust's)
        EE_SCREENS_SELTX_DEREFERENCE => {
            crate::screens::obj_direct::ref_release(p[1]);
            0
        }
        EE_SCREENS_SELTX_MAP_EXISTS => {
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            !crate::gamecpp::records::g_rts().mMap.is_null() as i64
        }
        EE_SCREENS_SELTX_R_SLEEP => {
            ee_base::plat_core::time::PlatSleep(1);
            0
        }
        EE_SCREENS_SELTX_R_EDIT_TEXT => {
            let edit = direct::form_call(p[0] as Cpp, EeUiFormCall::ControlById, a[0] as u32 as isize, 0);
            let text = crate::screens::editor_direct::edit_line(edit as Cpp);
            let n = text.len().min(a[3].max(0) as usize);
            // SAFETY: p2 holds a3 bytes (the statement's contract)
            unsafe { core::ptr::copy_nonoverlapping(text.as_ptr(), p[2] as *mut u8, n) };
            text.len() as i64
        }
        // the text actions' payload (EeScreensSeltInfo, once the actions' members and EESEImportInfo)
        EE_SCREENS_SELTX_EXPORT_FILE | EE_SCREENS_SELTX_IMPORT_FILE => unsafe { info_at(p[0]) }.spec as i64,
        EE_SCREENS_SELTX_IMPORT_VALIDATE => unsafe { info_at(p[0]) }.validate as i64,
        EE_SCREENS_SELTX_INFO_NEW => info_new(p[1], a[0] != 0) as i64,
        EE_SCREENS_SELTX_INFO_DELETE => {
            seia_info_free(p[1] as *mut c_void);
            0
        }
        EE_SCREENS_SELTX_POST_EXPORT => post_text(EE_SCREENS_SEW_TEXT_EXPORT, info_new(p[1], false)),
        EE_SCREENS_SELTX_POST_IMPORT => {
            let info = unsafe { info_at(p[1]) };
            post_text(EE_SCREENS_SEW_TEXT_IMPORT, info_new(info.spec, info.validate))
        }
        EE_SCREENS_SELTX_TEXT_VERSION => EE_SCREENS_SELT_TEXT_VERSION,
        // player p1's mTechnologies->Get(a0)->LoadMedia(p1) / UnloadMedia(p1) (the tree is Rust's: tech_tree objects.rs)
        EE_SCREENS_SELTX_TECH_LOAD_MEDIA | EE_SCREENS_SELTX_TECH_UNLOAD_MEDIA => {
            use crate::tech_tree::objects::{ee_gamecpp_tech_obj_media, get, player_tree};
            let _world = WorldWriteIfUnlocked::acquire();
            let node = get(player_tree(p[1]), a[0] as u32 as i32).expect("the tree's tech node");
            ee_gamecpp_tech_obj_media(node, p[1] as *mut c_void, op == EE_SCREENS_SELTX_TECH_LOAD_MEDIA);
            0
        }
        // the manager's import errors (its Rust record): their count, error a0 into p2's a3 bytes
        EE_SCREENS_SELTX_ERROR_COUNT | EE_SCREENS_SELTX_ERROR => {
            use ee_sim::scenario::entry::{element_record, EE_SCENARIO_EN_MANAGER};
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            let mid = ee_sim::ids::ScenarioManagerId::from_raw(element_record(EE_SCENARIO_EN_MANAGER, 0))
                .expect("live manager");
            ee_sim::scenario::store::with_manager(mid, |mgr| {
                let errors = &mgr.data.mImportErrors;
                if op == EE_SCREENS_SELTX_ERROR_COUNT {
                    return errors.items.len() as i64;
                }
                // SAFETY: a0 indexes the errors (the caller's loop); p2 holds a3 bytes
                unsafe {
                    let text = errors.items[a[0] as usize].bytes_vec();
                    let n = text.len().min(a[3].max(0) as usize);
                    core::ptr::copy_nonoverlapping(text.as_ptr(), p[2] as *mut u8, n);
                    text.len() as i64
                }
            })
            .unwrap_or(0)
        }
        // the spec p1's file name against the manager's export file name (`UWideString(GetFile())`), or stored there
        EE_SCREENS_SELTX_NAME_CHANGED | EE_SCREENS_SELTX_SET_EXPORT_NAME => {
            use ee_base::ustring::EeUWideStringObj;
            use ee_sim::scenario::entry::{element_record, EE_SCENARIO_EN_MANAGER};
            let _world = WorldWriteIfUnlocked::acquire();
            // SAFETY: the statement's live spec p1
            let file = unsafe { core::ffi::CStr::from_ptr(ee_base::fs::spec::file_name(p[1] as *const c_void)) };
            let mid = ee_sim::ids::ScenarioManagerId::from_raw(element_record(EE_SCENARIO_EN_MANAGER, 0))
                .expect("live manager");
            let mut w = EeUWideStringObj::from_bytes(file.to_bytes());
            let r = ee_sim::scenario::store::with_manager_mut(mid, |mgr| {
                let name = &mut mgr.data.mExportFileName;
                if op == EE_SCREENS_SELTX_NAME_CHANGED {
                    (w.bytes() != name.bytes_vec().as_slice()) as i64
                } else {
                    name.assign_bytes(w.bytes());
                    0
                }
            })
            .unwrap_or(0);
            // SAFETY: the temporary, freed once
            unsafe { w.free() };
            r
        }
        EE_SCREENS_SELTX_WRITE_HEADER => crate::screens::editor_more_direct::seltx(
            op,
            [p[0], p[1], p[2]],
            [EE_SCREENS_SELT_TEXT_VERSION, a[1], a[2], a[3]],
        )
        .unwrap_or(0),
        _ => world(op, p, a)
            .or_else(|| crate::screens::editor_more_direct::seltx(op, p, a))
            .or_else(|| crate::screens::editor_selt_direct::answer(op, p, a))
            .unwrap_or(0),
    }
}

/// The statements on the world, its players and the user interface (were `ee_screenscpp_seltx` cases: each the call
/// the C++ made, on the Rust object it forwarded to); None for the C++'s.
fn world(op: u32, p: [usize; 3], a: [i64; 4]) -> Option<i64> {
    use crate::gamecpp::{h, records, O};
    /// cbindgen:ignore
    mod sys {

        pub(crate) use crate::gamecpp::editor_actions_host::sea_new as ee_screenscpp_sea_new;
        pub(crate) use crate::rts::units::ffi::ee_rts_eeplayer_release_pending_units;
        pub(crate) use crate::rts::units::ffi::ee_rts_player_remove_killed_units;
        pub(crate) use crate::rts::world::ffi::ee_rts_world_flush_queued_placements;
        pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_text;
        pub(crate) use ee_sim::units::player_rest::game::ee_units_player_rest;
    }
    use ee_sim::units::player_rest::{
        EE_UNITS_PLAYER_REST_LOAD_ALL_CLASS_MEDIA as LOAD_ALL, EE_UNITS_PLAYER_REST_RELOAD_TECH_TREE as RELOAD,
        EE_UNITS_PLAYER_REST_UNLOAD_ALL_CLASS_MEDIA as UNLOAD_ALL,
    };
    let player = p[1] as *mut c_void;
    let ui = || crate::gamecpp::globals::get!(gUserInterface) as *const c_void;
    let post = |message: u32| {
        // SAFETY: the live user interface
        unsafe { crate::screens::ui_objects_ffi::ee_screens_ui_post(ui().cast(), message, null_mut(), null_mut()) };
    };
    let mesh = || crate::gamecpp::rast::render_terrain_of_mut(records::g_rts().mMap as usize);
    let editor = || crate::screens::editor_form_ffi::editor_rust() as usize;
    // SAFETY: (every arm) the statement's live objects, as the C++ statement used them
    unsafe {
        match op {
            EE_SCREENS_SELTX_LEAVE_EDITOR => post(0x410),
            EE_SCREENS_SELTX_START_TEST => post(0x40f),
            EE_SCREENS_SELTX_START_TEST2 => post(0x415),
            EE_SCREENS_SELTX_POST_EVENT => {
                crate::screens::ui_objects_ffi::ee_screens_ui_post_event(ui().cast(), p[1] as *mut c_void, null_mut());
            }
            EE_SCREENS_SELTX_SHOW_LOADED => {
                crate::screens::ui_objects_ffi::ee_screens_ui_show_loaded(ui().cast(), player)
            }
            EE_SCREENS_SELTX_READ_LOCK => crate::screens::input_direct::world_read_lock(),
            EE_SCREENS_SELTX_READ_UNLOCK => crate::screens::input_direct::world_read_unlock(),
            EE_SCREENS_SELTX_WRITE_LOCK => crate::screens::input_direct::world_write_lock(),
            EE_SCREENS_SELTX_WRITE_UNLOCK => crate::screens::input_direct::world_write_unlock(),
            EE_SCREENS_SELTX_PLAYER => {
                let _world = crate::gamecpp::WorldReadGuard::acquire();
                return Some(records::g_player(a[0] as usize) as i64);
            }
            EE_SCREENS_SELTX_LOAD_ALL_MEDIA => {
                let _world = WorldWriteIfUnlocked::acquire();
                sys::ee_units_player_rest(player, LOAD_ALL, 0, 0, 0);
            }
            EE_SCREENS_SELTX_UNLOAD_ALL_MEDIA => {
                let _world = WorldWriteIfUnlocked::acquire();
                sys::ee_units_player_rest(player, UNLOAD_ALL, 0, 0, 0);
            }
            EE_SCREENS_SELTX_RELOAD_TECH => {
                let _world = WorldWriteIfUnlocked::acquire();
                sys::ee_units_player_rest(player, RELOAD, 0, (a[0] != 0) as i64, 0);
            }
            EE_SCREENS_SELTX_TERRAIN_LOAD => {
                let _world = WorldWriteIfUnlocked::acquire();
                crate::gamecpp::db_media::ee_gamecpp_db_terrain_mesh(player, mesh(), true);
            }
            EE_SCREENS_SELTX_TERRAIN_UNLOAD => {
                let _world = WorldWriteIfUnlocked::acquire();
                crate::gamecpp::db_media::ee_gamecpp_db_terrain_mesh(player, mesh(), false);
            }
            EE_SCREENS_SELTX_LOAD_CLASS_BUTTONS => {
                let _world = WorldWriteIfUnlocked::acquire();
                h(O::PlLoadButtons, p[1] as _, &[a[0] as i32 as i64]);
            }
            EE_SCREENS_SELTX_UNLOAD_CLASS_MEDIA => {
                let _world = WorldWriteIfUnlocked::acquire();
                h(O::PlUnloadClassMedia, p[1] as _, &[a[0] as i32 as i64]);
            }
            EE_SCREENS_SELTX_UNLOAD_CLASS_BUTTONS => {
                let _world = WorldWriteIfUnlocked::acquire();
                h(O::PlUnloadClassButtons, p[1] as _, &[a[0] as i32 as i64]);
            }
            EE_SCREENS_SELTX_ADD_PENDING => {
                let _world = WorldWriteIfUnlocked::acquire();
                h(O::PlAddPendingUnits, p[1] as _, &[0, 0]);
            }
            EE_SCREENS_SELTX_FLUSH_PLACEMENTS => {
                let _world = WorldWriteIfUnlocked::acquire();
                sys::ee_rts_world_flush_queued_placements(records::g_world() as _);
            }
            EE_SCREENS_SELTX_REMOVE_KILLED => {
                let _world = WorldWriteIfUnlocked::acquire();
                sys::ee_rts_player_remove_killed_units(player);
            }
            EE_SCREENS_SELTX_RELEASE_PENDING => {
                let _world = WorldWriteIfUnlocked::acquire();
                sys::ee_rts_eeplayer_release_pending_units(player);
            }
            EE_SCREENS_SELTX_EXPORT_TEXT | EE_SCREENS_SELTX_IMPORT_TEXT => {
                let _world = WorldWriteIfUnlocked::acquire();
                let manager = records::g_fields().mScenarioManager as *mut c_void;
                let spec = p[1] as *mut c_void;
                return Some(if op == EE_SCREENS_SELTX_EXPORT_TEXT {
                    sys::ee_scenario_en_text(manager, spec, true, 0, false)
                } else {
                    sys::ee_scenario_en_text(manager, spec, false, a[0] as u32, a[1] != 0)
                } as i64);
            }
            EE_SCREENS_SELTX_REFRESH_GROUP | EE_SCREENS_SELTX_RESUME_GROUP => {
                use crate::screens::editor_form::{EE_SCREENS_SEFM_RESUME_GROUP, EE_SCREENS_SEFM_STORE_GROUP};
                let what = if op == EE_SCREENS_SELTX_REFRESH_GROUP {
                    EE_SCREENS_SEFM_STORE_GROUP
                } else {
                    EE_SCREENS_SEFM_RESUME_GROUP
                };
                crate::screens::editor_calls::sefm_call(editor(), what, 0, 0, core::ptr::null());
            }
            // a new spec, its volume the startup volume, its directory the scenarios'
            EE_SCREENS_SELTX_SPEC_NEW => return Some(h(O::FileSpecNew, 0, &[])),
            EE_SCREENS_SELTX_SPEC_VOLUME => {
                h(O::FileSpecSetVolumeStartup, p[1] as _, &[]);
            }
            EE_SCREENS_SELTX_SPEC_DIRECTORY => {
                h(O::FileSpecSetStartupData, p[1] as _, &[0]);
            }
            EE_SCREENS_SELTX_POST_TEXT_ACTION => {
                let action = sys::ee_screenscpp_sea_new(a[0] as u32, player, [0i32; 4].as_ptr());
                crate::screens::actions_ffi::ee_screens_actions_post(action);
            }
            _ => return None,
        }
    }
    Some(0)
}

/// The payload behind a text action's or an import question's handle.
///
/// # Safety
/// `info` comes from `info_new` and is live.
unsafe fn info_at(info: usize) -> EeScreensSeltInfo {
    unsafe { *(info as *const EeScreensSeltInfo) }
}

/// A payload with its own copy of the spec `spec` (the original's `FSFileSpec` copy into the action or the info).
fn info_new(spec: usize, validate: bool) -> usize {
    let spec = crate::screens::editor_more_direct::seltx(EE_SCREENS_SELTX_SPEC_COPY, [0, spec, 0], [0; 4]).unwrap_or(0)
        as usize;
    Box::into_raw(Box::new(EeScreensSeltInfo { spec, validate })) as usize
}

/// The text action of `kind` on `info` posted to the user interface.
fn post_text(kind: u32, info: usize) -> i64 {
    // (Rust's own statement: the C++ host has had no case for it since scenario/RTS round 6, when a direct call here
    // left the action unposted)
    world(EE_SCREENS_SELTX_POST_TEXT_ACTION, [0, info, 0], [kind as i64, 0, 0, 0]).unwrap_or(0)
}

/// A payload freed with its spec (the action's destructor, the import question's answer).
pub fn seia_info_free(info: *mut c_void) {
    // SAFETY: `info` comes from `info_new` and is not used after
    let info = unsafe { Box::from_raw(info as *mut EeScreensSeltInfo) };
    crate::screens::fs_direct::spec_delete(info.spec);
}

fn host() -> impl FnMut(u32, [usize; 3], [i64; 4]) -> i64 {
    statement
}

/// `EESELoadThread::EESELoadThread(editor, priority)`.
pub fn ee_screens_selt_construct(thread: *mut c_void, editor: *mut c_void, priority: i32) {
    construct(&mut host(), thread as usize, editor as usize, priority as i64);
}

/// `EESELoadThread::~EESELoadThread()`.
pub fn ee_screens_selt_destroy(thread: *mut c_void) {
    destroy(&mut host(), thread as usize);
}

/// `EESELoadThread::Main(thread)` (the thread procedure).
pub fn ee_screens_selt_main(thread: *mut c_void) -> u32 {
    main(&mut host(), thread as usize)
}

/// The text actions' `Virtual4` (`action` its [`EeScreensSeltInfo`]): the export (`import` false) or the import.
pub fn ee_screens_seia_run(action: *mut c_void, import_text: bool) {
    if import_text {
        import(&mut host(), action as usize);
    } else {
        export(&mut host(), action as usize);
    }
}

/// The questions' answers: `EESEExportTextAnswer(spec)` (`import` false) or `EESEImportTextAnswer(info)`.
pub fn ee_screens_seia_answer(p: *mut c_void, import_text: bool) {
    if import_text {
        import_answer(&mut host(), p as usize);
    } else {
        export_answer(&mut host(), p as usize);
    }
}

/// The buttons' events' `ProcessEvent(form)` (the `EESEERust` kinds `EE_SCREENS_SEE_TEXT_*`): the export (`import`
/// false) or the import.
pub fn ee_screens_seia_event(form: *mut c_void, import_text: bool) -> i32 {
    (if import_text { import_event(&mut host(), form as usize) } else { export_event(&mut host(), form as usize) })
        as i32
}
