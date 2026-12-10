//! `extern "C"` for the scenario editor's instructions tab whole in Rust (`editor_instructions.rs`): the object
//! `EESEInstructions` holds, made, called and freed by it. The shared control ops (below 100) are
//! `ee_screenscpp_sepl` (`Scenario Editor/EESERBUnitTypes.cpp`), the tab's own `ee_screenscpp_sein`
//! (`Scenario Editor/EESEInstructions.cpp`).

use core::ffi::{c_char, c_void};

use ee_base::fs::spec::TempSpec;
use ee_base::ustring::EeUWideStringObj;

use crate::screens::editor_instructions::InstructionsTab;
use crate::screens::editor_players::SeplHost;

/// cbindgen:ignore
struct Host;

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        let p = p.map(|x| x as *mut c_void);
        unsafe {
            if op >= 700 {
                if let Some(r) = crate::screens::editor_trigx_ffi::sein(op, p.map(|x| x as usize), i, f) {
                    return r;
                }
                if let Some(r) = seinx(op, p.map(|x| x as usize), i) {
                    return r;
                }
                0
            } else {
                crate::screens::editor_world::host(op, i, f, |i, f| {
                    crate::screens::editor_direct::sepl(op, p.as_ptr(), i, f)
                })
            }
        }
    }
}

/// The instructions tab (opaque to C++).
pub struct EeScreensSeInstructions(InstructionsTab);

/// `EESEInstructions`' constructor: its controls made on `form` from the control index `*index` (advanced). Freed by
/// `ee_screens_sein_free`.
///
/// # Safety
/// `index` points at the form's next control index.
pub unsafe fn ee_screens_sein_new(form: *mut c_void, index: *mut u32) -> *mut EeScreensSeInstructions {
    let mut next = unsafe { *index };
    let t = InstructionsTab::new(&mut Host, form as usize, &mut next);
    unsafe { *index = next };
    Box::into_raw(Box::new(EeScreensSeInstructions(t)))
}

/// The destructor: every control deleted (the original's order), the object freed.
///
/// # Safety
/// `tab` comes from `ee_screens_sein_new` (or is NULL) and is not used again.
pub unsafe fn ee_screens_sein_free(tab: *mut EeScreensSeInstructions) {
    if tab.is_null() {
        return;
    }
    let b = unsafe { Box::from_raw(tab) };
    b.0.destroy(&mut Host);
}

/// One of the tab's members (`EE_SCREENS_SEIN_LOAD`, `_ENTER`, `_STORE`).
///
/// # Safety
/// `tab` comes from `ee_screens_sein_new` (or is NULL).
pub unsafe fn ee_screens_sein_call(tab: *const EeScreensSeInstructions, what: u32) {
    if !tab.is_null() {
        unsafe { &(*tab).0 }.call(&mut Host, what);
    }
}

// ---- the tab's statements on the media strings, its kept text and its export file (were `ee_screenscpp_seinx`'s
// cases over `EESMMediaStrings`, `sSeinText`, `sSeinName` and `sSeinFile`)

thread_local! {
    /// `sSeinText` and `sSeinName`: the text and the name moved between the media strings and the controls.
    static SEIN_TEXTS: core::cell::RefCell<Option<[EeUWideStringObj; 2]>> = const { core::cell::RefCell::new(None) };
    /// `sSeinFile`: the export file the tab looks for.
    static SEIN_FILE: core::cell::RefCell<Option<TempSpec>> = const { core::cell::RefCell::new(None) };
}

/// Run `f` on the scenario's media string `m` (`EE_SCREENS_SEINX_M_*`).
fn with_media<R>(m: i32, f: impl FnOnce(&mut ee_sim::wide_text::WideText) -> R) -> R {
    use crate::screens::editor_trigx::*;
    let mid =
        ee_sim::ids::ScenarioManagerId::from_raw(crate::screens::editor_trigx_ffi::scenario_manager() as usize as u64)
            .expect("live manager");
    ee_sim::scenario::store::with_manager_mut(mid, |mgr| {
        let s = &mut mgr.media_strings;
        f(match m {
            EE_SCREENS_SEINX_M_MAP => &mut s.mMapFile,
            EE_SCREENS_SEINX_M_MOVIE => &mut s.mMovieFile,
            EE_SCREENS_SEINX_M_SOUND => &mut s.mSoundFile,
            EE_SCREENS_SEINX_M_INSTRUCTIONS => &mut s.mInstructions,
            EE_SCREENS_SEINX_M_AFTERMATH => &mut s.mAftermath,
            EE_SCREENS_SEINX_M_HINTS => &mut s.mHints,
            _ => &mut s.mHistory,
        })
    })
    .expect("live manager")
}

/// The tab's statement `op` on its strings and its export file, or `None` for the C++'s (p0 a control).
///
/// # Safety
/// p0 is the live control the statement names.
pub(crate) unsafe fn seinx(op: u32, p: [usize; 3], i: &[i32; 4]) -> Option<i32> {
    use crate::screens::editor_direct::{combo_text, edit_set_text};
    use crate::screens::editor_instructions::EE_SCREENS_SEIN_OP_FILE_ENTRIES;
    use crate::screens::editor_trigx::*;
    use crate::screens::editor_trigx_ffi::wide_set;
    use crate::screens::shells_files::{EE_SCREENS_SKOP_FILE_ENTRIES, EE_SCREENS_SKOP_FILE_SELECT};
    use ee_base::ustring::{ee_uwstring_copy, ee_uwstring_length};
    use ee_ui::direct::{self, Cpp};
    use ee_ui::editobj::EeUiEditCall;
    let c = p[0] as Cpp;
    let shell = |op: u32, a: i64| {
        // SAFETY: the statement's live control (0 for one that is not a shell)
        unsafe {
            crate::screens::shells_ffi::ee_screens_shell_op_at(c as *const c_void, op, a, 0, core::ptr::null_mut())
        }
    };
    if let Some(r) = sein_file(op) {
        return Some(r);
    }
    SEIN_TEXTS.with(|t| {
        let mut t = t.borrow_mut();
        let [text, name] =
            t.get_or_insert_with(|| [EeUWideStringObj::from_bytes(b""), EeUWideStringObj::from_bytes(b"")]);
        // SAFETY: (every call) the live strings and the statement's live control
        unsafe {
            Some(match op {
                EE_SCREENS_SEIN_OP_FILE_ENTRIES => {
                    shell(EE_SCREENS_SKOP_FILE_ENTRIES, 0);
                    0
                }
                EE_SCREENS_SEINX_TEXT_MEDIA => {
                    let bytes = with_media(i[0], |m| m.bytes_vec());
                    text.assign_bytes(&bytes);
                    0
                }
                EE_SCREENS_SEINX_TEXT_EXPORT => {
                    let mid = ee_sim::ids::ScenarioManagerId::from_raw(
                        crate::screens::editor_trigx_ffi::scenario_manager() as usize as u64,
                    )
                    .expect("live manager");
                    if let Some(bytes) =
                        ee_sim::scenario::store::with_manager(mid, |mgr| mgr.data.mExportFileName.bytes_vec())
                    {
                        text.assign_bytes(&bytes);
                    }
                    0
                }
                EE_SCREENS_SEINX_FILE_SELECT => {
                    // (the C++'s `(int32_t)(long)`)
                    shell(EE_SCREENS_SKOP_FILE_SELECT, text as *const EeUWideStringObj as i64) as i32
                }
                EE_SCREENS_SEINX_TEXT_LENGTH => ee_uwstring_length(text.rec) as i32,
                EE_SCREENS_SEINX_LABEL_TEXT => {
                    let label = direct::combo_call(c, ee_ui::comboobj::EeUiComboCall::Part, 4, 0).unwrap_or(0) as Cpp;
                    crate::screens::hud_direct::label_set_text(label, text.bytes());
                    0
                }
                EE_SCREENS_SEINX_EDIT_MEDIA => {
                    let bytes = with_media(i[0], |m| m.bytes_vec());
                    edit_set_text(c, &bytes);
                    0
                }
                EE_SCREENS_SEINX_EDIT_ALL_TEXT => {
                    let all = direct::edit_call(c, EeUiEditCall::AllText, 0, 0).unwrap_or(0);
                    wide_set(text, &direct::c_bytes(all as *const c_void));
                    0
                }
                EE_SCREENS_SEINX_SET_MEDIA => {
                    let bytes = text.bytes().to_vec();
                    with_media(i[0], |m| m.assign_bytes(&bytes));
                    0
                }
                EE_SCREENS_SEINX_SET_MEDIA_LABEL => {
                    let bytes = combo_text(c);
                    with_media(i[0], |m| m.assign_bytes(&bytes));
                    0
                }
                EE_SCREENS_SEINX_FILE_NAME => {
                    sein_file_name(text.bytes());
                    0
                }
                EE_SCREENS_SEINX_NAME_STEM => {
                    ee_uwstring_copy(name.rec, text.rec, ee_uwstring_length(text.rec).wrapping_sub(4));
                    0
                }
                EE_SCREENS_SEINX_EDIT_STEM => {
                    edit_set_text(c, name.bytes());
                    0
                }
                EE_SCREENS_SEINX_EDIT_EMPTY => {
                    edit_set_text(c, b"");
                    0
                }
                EE_SCREENS_SEINX_SET_BUTTON_UP => {
                    // `SetTriggerEvent(kControlTriggerButtonUp, event p1)`
                    direct::control_call(c, ee_ui::controlobj::EeUiControlCall::SetTrigger, 1008, p[1] as isize);
                    0
                }
                _ => return None,
            })
        }
    })
}

/// `sSeinFile.SetFile(name)`.
fn sein_file_name(name: &[u8]) {
    let mut z = name.to_vec();
    z.push(0);
    SEIN_FILE.with(|f| {
        if let Some(f) = f.borrow_mut().as_mut() {
            // SAFETY: the live spec's string; a NUL-terminated text
            unsafe { ee_base::ustring::ee_ustring_assign_text(f.0.file.us(), z.as_ptr().cast::<c_char>()) };
        }
    });
}

thread_local! {
    /// `sSeinDirectories`: the scenarios', sounds' and movies' directories.
    static SEIN_DIRECTORIES: core::cell::RefCell<[Option<TempSpec>; 3]> = const { core::cell::RefCell::new([None, None, None]) };
}

/// The tab's statements on its three directories and its combo boxes (were `ee_screenscpp_seinx` cases; UI round
/// 14): `i0` the directory where named, p0 the path or the control, p2 the made object's out word.
pub(crate) fn sein_directories(op: u32, p: [usize; 3], i: &[i32; 4]) -> Option<i32> {
    use crate::screens::editor_sefmx_direct::text_fg;
    use crate::screens::editor_trigx::*;
    use ee_base::fs::spec::{ee_fs_spec_create_directory, ee_fs_spec_finish, ee_fs_spec_init, ee_fs_spec_is_directory};
    use ee_base::ustring::{ee_ustring_assign, ee_ustring_assign_text, ee_ustring_startup_path};
    use ee_ui::direct::{self, Cpp};
    const DIRECTORIES: [&[u8]; 3] = [b"data\\Scenarios\\\0", b"data\\Sounds\\\0", b"data\\Movies\\\0"];
    let startup = |directory: bool| ee_ustring_startup_path(directory);
    // SAFETY: p2 the statement's out word where named
    let out = |v: usize| unsafe { *(p[2] as *mut usize) = v };
    let k = i[0] as usize;
    let dir = |f: &mut dyn FnMut(&mut ee_base::fs::spec::EeFsSpec) -> i32| {
        SEIN_DIRECTORIES.with(|d| f(&mut d.borrow_mut()[k].get_or_insert_with(TempSpec::new).0))
    };
    // SAFETY: (every call) the live spec, the startup strings, the live controls the statement names
    unsafe {
        Some(match op {
            EE_SCREENS_SEINX_DIR_RESET => dir(&mut |spec| {
                // `sSeinDirectories[i0] = FSFileSpec()`: closed, the startup volume and directory, no file name
                ee_fs_spec_finish(spec);
                ee_ustring_assign_text(spec.file.us(), c"".as_ptr());
                ee_fs_spec_init(spec, startup(false), startup(true));
                0
            }),
            EE_SCREENS_SEINX_DIR_VOLUME => dir(&mut |spec| {
                ee_ustring_assign(spec.volume.us(), (*startup(false)).usc());
                0
            }),
            EE_SCREENS_SEINX_DIR_DIRECTORY => dir(&mut |spec| {
                let mut d = (*startup(true)).bytes().to_vec();
                d.extend_from_slice(DIRECTORIES[k]);
                ee_ustring_assign_text(spec.directory.us(), d.as_ptr().cast::<c_char>());
                0
            }),
            EE_SCREENS_SEINX_NEW_PATH => {
                out(crate::screens::fs_direct::path_new());
                0
            }
            EE_SCREENS_SEINX_ADD_DIRECTORY => dir(&mut |spec| {
                crate::screens::fs_direct::path_add_directory(p[0], spec as *mut _ as usize);
                0
            }),
            EE_SCREENS_SEINX_IS_DIRECTORY => dir(&mut |spec| ee_fs_spec_is_directory(spec) as i32),
            EE_SCREENS_SEINX_CREATE_DIRECTORY => dir(&mut |spec| {
                if ee_fs_spec_create_directory(spec) != 0 {
                    ee_base::error::verify(
                        "C:\\EEX\\Empire Earth\\Scenario Editor\\EEUIFScenarioEditor.cpp",
                        (536 + 3 * k) as u32,
                        "sSeinDirectories[i[0]].CreateDirectory() == keseOK",
                    );
                }
                0
            }),
            EE_SCREENS_SEINX_COMBO_GETEXT => {
                out(direct::combo_ge_text(p[0] as Cpp) as usize);
                0
            }
            EE_SCREENS_SEINX_YELLOW => {
                text_fg(p[0], [0.996_078_43, 0.968_627_45, 0.125_490_2]);
                0
            }
            EE_SCREENS_SEINX_LIST_BLUE => {
                crate::screens::editor_more_direct::combo_selected_bg(p[0], [0.0, 0.0, 1.0]);
                0
            }
            EE_SCREENS_SEINX_BOX_OPACITY => {
                // `PartOf(0)->SetBgOpacity(0.4f)`
                let part = direct::combo_call(p[0] as Cpp, ee_ui::comboobj::EeUiComboCall::Part, 0, 0).unwrap_or(0);
                direct::control_set_bg(part as Cpp, false, [0.4, 0.0, 0.0, 0.0]);
                0
            }
            EE_SCREENS_SEINX_ADD_CONTROL => {
                direct::form_call(p[0] as Cpp, ee_ui::formobj::EeUiFormCall::AddControl, p[1] as isize, 7);
                0
            }
            EE_SCREENS_SEINX_NEW_IMPORT => {
                out(crate::screens::editor_sefmx_direct::see_on(
                    crate::screens::editor_selt::EE_SCREENS_SEE_TEXT_IMPORT,
                    0,
                ));
                0
            }
            EE_SCREENS_SEINX_NEW_EXPORT => {
                out(crate::screens::editor_sefmx_direct::see_on(
                    crate::screens::editor_selt::EE_SCREENS_SEE_TEXT_EXPORT,
                    0,
                ));
                0
            }
            _ => return None,
        })
    }
}

/// The export file's statements (`sSeinFile`: reset, the startup volume, the scenarios' directory, open, close).
fn sein_file(op: u32) -> Option<i32> {
    use crate::screens::editor_trigx::*;
    use ee_base::fs::spec::{ee_fs_spec_close, ee_fs_spec_finish, ee_fs_spec_fopen, ee_fs_spec_init};
    use ee_base::ustring::{ee_ustring_assign, ee_ustring_assign_text, ee_ustring_startup_path};
    let startup = |directory: bool| ee_ustring_startup_path(directory);
    SEIN_FILE.with(|f| {
        let mut f = f.borrow_mut();
        // SAFETY: (every call) the live spec and the startup strings
        unsafe {
            if op == EE_SCREENS_SEINX_FILE_RESET {
                // `sSeinFile = FSFileSpec()`: closed, the startup volume and directory, no file name
                let spec = f.get_or_insert_with(TempSpec::new);
                ee_fs_spec_finish(&mut spec.0);
                ee_ustring_assign_text(spec.0.file.us(), c"".as_ptr());
                ee_fs_spec_init(&mut spec.0, startup(false), startup(true));
                return Some(0);
            }
            let spec = &mut f.as_mut()?.0;
            Some(match op {
                EE_SCREENS_SEINX_FILE_VOLUME => {
                    ee_ustring_assign(spec.volume.us(), (*startup(false)).usc());
                    0
                }
                EE_SCREENS_SEINX_FILE_DIRECTORY => {
                    let mut d = (*startup(true)).bytes().to_vec();
                    d.extend_from_slice(b"data\\Scenarios\\\0");
                    ee_ustring_assign_text(spec.directory.us(), d.as_ptr().cast::<c_char>());
                    0
                }
                EE_SCREENS_SEINX_FILE_OPEN => (ee_fs_spec_fopen(spec, c"r".as_ptr()) == 0) as i32,
                EE_SCREENS_SEINX_FILE_CLOSE => {
                    ee_fs_spec_close(spec);
                    0
                }
                _ => return None,
            })
        }
    })
}
