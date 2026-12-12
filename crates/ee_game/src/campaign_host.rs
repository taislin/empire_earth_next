//! The campaign host (sim round 2; was `Campaign/EECampaignProgress.cpp`, now deleted): answers every
//! [`EeCampaignCpp`] operation in pure Rust, plus `EECampaign` creation/deletion and `ee_campaign_vec_op`.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::{c_char, c_void, CStr};
use core::ptr::addr_of;

use ee_base::fs::archive_obj::EeFsArchiveObj;
use ee_base::fs::cppobj::ee_fs_arch_find_file;
use ee_base::fs::path_obj::EeFsPath;
use ee_base::fs::spec::{EeFsSpec, EeFsString, TempSpec};
use ee_base::fs::{status, CppFile};
use ee_base::ustring::{ee_ustring_startup_path, EeUStringObj, EeUWideStringObj};
use ee_sim::scenario::elements::EESMMediaStrings;

use crate::campaign::{EeCampaignCpp as O, EeCampaignText};
use crate::gamecpp::global_objects as gobj;
use crate::gamecpp::globals as g;
use crate::gamecpp::wstr;
use crate::screens::fs_direct;

/// cbindgen:ignore
mod sys {

    pub(crate) use ee_base::ustring::fileio::ee_ustring_load_file;
    pub(crate) use ee_base::ustring::fileio::ee_ustring_save_file;
}

/// `EECampaign`'s member offsets (`mScenarios` a `std::vector<UWideString>`, then the 8 `UWideString` handles).
const CAMPAIGN_SCENARIOS: usize = 0;

/// 3-pointer `std::vector<UWideString>` layout (`begin`, `end`, `cap`), compatible with `CppWideVec` and
/// zero-initialized scratch slots.
#[repr(C)]
struct WideVec {
    first: *mut EeUWideStringObj,
    last: *mut EeUWideStringObj,
    end: *mut EeUWideStringObj,
}

/// `EECampaign` layout (`sizeof == 88`, `author_email` at 24, `required_civ` at 80).
#[repr(C)]
struct EeCampaignObj {
    scenarios: WideVec,
    author_email: EeUWideStringObj,
    author_name: EeUWideStringObj,
    background_image: EeUWideStringObj,
    description: EeUWideStringObj,
    campaign_name: EeUWideStringObj,
    directory: EeUWideStringObj,
    password: EeUWideStringObj,
    required_civ: EeUWideStringObj,
}

const _: () = {
    assert!(core::mem::size_of::<EeCampaignObj>() == 88);
    assert!(core::mem::offset_of!(EeCampaignObj, author_email) == 24);
    assert!(core::mem::offset_of!(EeCampaignObj, required_civ) == 80);
};

/// `std::vector<UWideString>` ops (pure Rust; was `Empire Earth.cpp`):
/// 0 = new, 1 = delete, 2 = clear, 3 = push_back(UWideString(text)).
///
/// # Safety
/// `p` is a live `WideVec*` for ops 1..=3; `text` is a C string (or null) for op 3.
pub unsafe fn ee_campaign_vec_op(op: u32, p: usize, text: *const c_char) -> i64 {
    match op {
        0 => Box::into_raw(Box::new(WideVec {
            first: core::ptr::null_mut(),
            last: core::ptr::null_mut(),
            end: core::ptr::null_mut(),
        })) as usize as i64,
        1 => {
            if p != 0 {
                let mut boxed = Box::from_raw(p as *mut WideVec);
                if !boxed.first.is_null() {
                    if boxed.last > boxed.first {
                        let len = boxed.last.offset_from(boxed.first) as usize;
                        for i in 0..len {
                            (*boxed.first.add(i)).free();
                        }
                    }
                    let cap = boxed.end.offset_from(boxed.first) as usize;
                    if cap > 0 {
                        let layout = std::alloc::Layout::array::<EeUWideStringObj>(cap).unwrap();
                        std::alloc::dealloc(boxed.first.cast(), layout);
                    }
                    boxed.first = core::ptr::null_mut();
                    boxed.last = core::ptr::null_mut();
                    boxed.end = core::ptr::null_mut();
                }
            }
            0
        }
        2 => {
            let v = &mut *(p as *mut WideVec);
            if !v.first.is_null() && v.last > v.first {
                let len = v.last.offset_from(v.first) as usize;
                for i in 0..len {
                    (*v.first.add(i)).free();
                }
                v.last = v.first;
            }
            0
        }
        _ => {
            let v = &mut *(p as *mut WideVec);
            let len = if v.first.is_null() { 0 } else { v.last.offset_from(v.first) as usize };
            let cap = if v.first.is_null() { 0 } else { v.end.offset_from(v.first) as usize };
            if len == cap {
                let new_cap = if cap == 0 { 4 } else { cap * 2 };
                let new_layout = std::alloc::Layout::array::<EeUWideStringObj>(new_cap).unwrap();
                let new_ptr = if cap == 0 {
                    std::alloc::alloc(new_layout) as *mut EeUWideStringObj
                } else {
                    let old_layout = std::alloc::Layout::array::<EeUWideStringObj>(cap).unwrap();
                    std::alloc::realloc(v.first.cast(), old_layout, new_layout.size()) as *mut EeUWideStringObj
                };
                assert!(!new_ptr.is_null(), "wide_vec_push allocation failed");
                v.first = new_ptr;
                v.last = new_ptr.add(len);
                v.end = new_ptr.add(new_cap);
            }
            let mut obj = EeUWideStringObj::new();
            if !text.is_null() {
                obj.assign_bytes(CStr::from_ptr(text).to_bytes());
            }
            v.last.write(obj);
            v.last = v.last.add(1);
            0
        }
    }
}

/// `new EECampaign` in pure Rust (`mDirectory = gStartupDirectory + "data\\"`, `mRequiredCiv = ""`,
/// `mBackgroundImage = ""`).
pub(crate) fn campaign_new() -> usize {
    let mut dir = EeUWideStringObj::new();
    let mut bytes = ee_base::ustring::startup_path(true).bytes().to_vec();
    bytes.extend_from_slice(b"data\\");
    dir.assign_bytes(&bytes);
    let mut bg = EeUWideStringObj::new();
    bg.assign_str("");
    let mut civ = EeUWideStringObj::new();
    civ.assign_str("");
    let obj = EeCampaignObj {
        scenarios: WideVec { first: core::ptr::null_mut(), last: core::ptr::null_mut(), end: core::ptr::null_mut() },
        author_email: EeUWideStringObj::new(),
        author_name: EeUWideStringObj::new(),
        background_image: bg,
        description: EeUWideStringObj::new(),
        campaign_name: EeUWideStringObj::new(),
        directory: dir,
        password: EeUWideStringObj::new(),
        required_civ: civ,
    };
    Box::into_raw(Box::new(obj)) as usize
}

/// The campaign editor keeps a single campaign for the lifetime of the process.
/// The UI thread owns its contents, including the scenario list used by load/save.
pub(crate) fn editor_campaign() -> usize {
    static EDITOR: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *EDITOR.get_or_init(campaign_new)
}

pub(crate) enum EditorField {
    AuthorEmail,
    AuthorName,
    Background,
    Description,
    Name,
    Directory,
    Password,
    RequiredCiv,
}

pub(crate) fn editor_string(field: EditorField) -> *mut ee_base::ustring::EeUWideString {
    // SAFETY: the editor owns this allocation permanently. Copy only the
    // requested string handle, without borrowing across any screen callback.
    let campaign = unsafe { &*(editor_campaign() as *const EeCampaignObj) };
    match field {
        EditorField::AuthorEmail => campaign.author_email.rec,
        EditorField::AuthorName => campaign.author_name.rec,
        EditorField::Background => campaign.background_image.rec,
        EditorField::Description => campaign.description.rec,
        EditorField::Name => campaign.campaign_name.rec,
        EditorField::Directory => campaign.directory.rec,
        EditorField::Password => campaign.password.rec,
        EditorField::RequiredCiv => campaign.required_civ.rec,
    }
}

/// `delete (EECampaign*)p` in pure Rust.
pub(crate) unsafe fn campaign_delete(p: usize) {
    if p == 0 {
        return;
    }
    let obj = Box::from_raw(p as *mut EeCampaignObj);
    if !obj.scenarios.first.is_null() {
        if obj.scenarios.last > obj.scenarios.first {
            let len = obj.scenarios.last.offset_from(obj.scenarios.first) as usize;
            for i in 0..len {
                (*obj.scenarios.first.add(i)).free();
            }
        }
        let cap = obj.scenarios.end.offset_from(obj.scenarios.first) as usize;
        if cap > 0 {
            let layout = std::alloc::Layout::array::<EeUWideStringObj>(cap).unwrap();
            std::alloc::dealloc(obj.scenarios.first.cast(), layout);
        }
    }
    for mut s in [
        obj.author_email,
        obj.author_name,
        obj.background_image,
        obj.description,
        obj.campaign_name,
        obj.directory,
        obj.password,
        obj.required_civ,
    ] {
        s.free();
    }
}
const CAMPAIGN_AUTHOR_EMAIL: usize = 24;
const CAMPAIGN_AUTHOR_NAME: usize = 32;
const CAMPAIGN_BACKGROUND: usize = 40;
const CAMPAIGN_DESCRIPTION: usize = 48;
const CAMPAIGN_NAME: usize = 56;
const CAMPAIGN_DIRECTORY: usize = 64;
const CAMPAIGN_PASSWORD: usize = 72;
const CAMPAIGN_REQUIRED_CIV: usize = 80;

const IDS_FILE_COULDNT_BE_OPENED: i64 = 7152;
const IDS_THERE_WAS_ERROR_READING_TAG: i64 = 7164;

fn startup(directory: bool) -> *const EeFsString {
    ee_ustring_startup_path(directory) as *const EeFsString
}

/// Temporary `EeFsString` (`UString`) freed on drop.
struct TempUStr(EeFsString);

impl Drop for TempUStr {
    fn drop(&mut self) {
        crate::gamecpp::wstr::free_fs_str(&mut self.0);
    }
}

/// `sprintf(out, format, first, second)` where `format` has at most two `%s` specifiers.
fn format_two_s(format: &[u8], first: &[u8], second: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(format.len() + first.len() + second.len());
    let mut i = 0;
    let mut arg = 0u8;
    while i < format.len() {
        if format[i] == b'%' && i + 1 < format.len() {
            match format[i + 1] {
                b's' => {
                    match arg {
                        0 => out.extend_from_slice(first),
                        1 => out.extend_from_slice(second),
                        _ => {}
                    }
                    arg += 1;
                    i += 2;
                    continue;
                }
                b'%' => {
                    out.push(b'%');
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out.push(format[i]);
        i += 1;
    }
    out
}

/// Answers one [`EeCampaignCpp`] operation.
pub(crate) fn answer(op: O, p: usize, a: &[i64; 4]) -> i64 {
    // SAFETY: each arm mirrors the original C++ statement on live objects owned by `campaign.rs`
    unsafe {
        let push_bytes = |sink: i64, bytes: &[u8]| {
            (*(sink as *mut EeCampaignText)).push(bytes);
        };
        let cbytes = |addr: i64| -> &'static [u8] {
            let ptr = core::ptr::with_exposed_provenance::<c_char>(addr as usize);
            if ptr.is_null() {
                b""
            } else {
                CStr::from_ptr(ptr).to_bytes()
            }
        };
        let temp_ustr = |addr: i64| -> TempUStr { TempUStr(EeFsString::from_bytes(cbytes(addr))) };
        let path_of = |path: usize| -> *mut EeFsPath { ee_render::ge::cppobj::counted::<EeFsPath>(path) };
        let wide_vec_slice = |vec: usize| -> &'static [EeUWideStringObj] {
            let ptrs = vec as *const *const EeUWideStringObj;
            let (begin, end) = (*ptrs, *ptrs.add(1));
            if begin.is_null() || end <= begin {
                &[]
            } else {
                core::slice::from_raw_parts(begin, end.offset_from(begin) as usize)
            }
        };
        match op {
            O::StartupVolume => {
                push_bytes(a[0], (*startup(false)).bytes());
                0
            }
            O::StartupDirectory => {
                push_bytes(a[0], (*startup(true)).bytes());
                0
            }
            O::ArchiveExtension => {
                push_bytes(a[0], wstr::narrow::obj(addr_of!(gobj::gU530B88) as usize).bytes());
                0
            }
            O::PathNew => fs_direct::path_new() as i64,
            O::PathDereference => {
                crate::screens::obj_direct::ref_release(p);
                0
            }
            O::PathAddDirectory => {
                fs_direct::path_add_directory(p, a[0] as usize);
                0
            }
            O::PathFindFile => {
                let name = temp_ustr(a[0]);
                let mut dir = TempSpec::startup();
                (*path_of(p)).find_file(&name.0, &mut *(a[1] as usize as *mut *mut EeFsSpec), &mut dir.0) as i64
            }
            O::SpecDelete => {
                fs_direct::spec_delete(p);
                0
            }
            O::SpecRemove => CppFile(p as *mut _).delete() as i64,
            O::ArchiveNew => {
                let mut arch = Box::new(EeFsArchiveObj {
                    archive_file: TempSpec::startup().into_inner(),
                    table: core::ptr::null_mut(),
                    mapping: core::ptr::null_mut(),
                    view: core::ptr::null(),
                    view_length: 0,
                });
                arch.init_file(&*(p as *const EeFsSpec));
                Box::into_raw(arch) as usize as i64
            }
            O::ArchiveOpen => (*(p as *mut EeFsArchiveObj)).open() as i64,
            O::ArchiveClose => {
                (*(p as *mut EeFsArchiveObj)).close();
                0
            }
            O::ArchiveDelete => {
                fs_direct::archive_delete(p);
                0
            }
            O::ArchiveSetTag => {
                (*(p as *mut EeFsArchiveObj)).set_tag(cbytes(a[0]), cbytes(a[1]));
                status::OK as i64
            }
            O::ArchiveFindFile => {
                let name = temp_ustr(a[0]);
                ee_fs_arch_find_file(p as *mut EeFsArchiveObj, &name.0, a[1] as usize as *mut *mut c_void) as i64
            }
            O::ArchiveCreate => {
                let list = &*(a[1] as usize as *const Vec<TempUStr>);
                let raw: Vec<EeFsString> = list.iter().map(|s| EeFsString { rec: s.0.rec }).collect();
                (*(p as *mut EeFsArchiveObj)).create_list(
                    &*core::ptr::with_exposed_provenance::<EeFsSpec>(a[0] as usize),
                    &raw,
                    0x1000,
                ) as i64
            }
            O::MemoryCopy => CppFile(p as *mut _).as_file_mut().copy(
                CStr::from_ptr(core::ptr::with_exposed_provenance::<c_char>(a[0] as usize)),
                false,
                true,
            ) as i64,
            O::NamesNew => Box::into_raw(Box::new(Vec::<TempUStr>::new())) as usize as i64,
            O::NamesPush => {
                (*(p as *mut Vec<TempUStr>)).push(temp_ustr(a[0]));
                0
            }
            O::NamesDelete => {
                drop(Box::from_raw(p as *mut Vec<TempUStr>));
                0
            }
            O::WidePush => ee_campaign_vec_op(3, p, core::ptr::with_exposed_provenance::<c_char>(a[0] as usize)),
            O::WideClear => ee_campaign_vec_op(2, p, core::ptr::null()),
            O::AvailablePoints => {
                let pl = crate::gamecpp::records::world_current_player(crate::gamecpp::records::g_world());
                (*ee_sim::units::player_objects::civilization_of(pl as u64)).mAvailablePoints as i64
            }
            O::AddPoints => {
                let pl = crate::gamecpp::records::world_current_player(crate::gamecpp::records::g_world());
                let civ = ee_sim::units::player_objects::civilization_of(pl as u64);
                crate::civilization::ee_gamecpp_civ_add_points(civ.cast(), a[0] as u32 as i32);
                0
            }
            O::CivBuilderEdit => {
                crate::screens::civ_whole_ffi::ee_screens_cb_edit_current();
                0
            }
            O::CivBuilderSave => {
                let bytes = cbytes(a[0]);
                crate::screens::civ_whole_ffi::ee_screens_cb_save_civilization(bytes.as_ptr(), bytes.len(), true) as i64
            }
            O::CivBuilderFree => {
                crate::screens::civ_whole_ffi::ee_screens_cb_free_civilization();
                0
            }
            O::ApplyCivilization => {
                let text = wstr::narrow::obj(p).string();
                let pl = crate::gamecpp::records::world_current_player(crate::gamecpp::records::g_world());
                crate::screens::civ_whole_ffi::ee_screens_civ_apply_file(text, pl as *mut c_void) as i64
            }
            O::MemberRequiredCiv => (p + CAMPAIGN_REQUIRED_CIV) as i64,
            O::MemberBackgroundImage => (p + CAMPAIGN_BACKGROUND) as i64,
            O::MemberCampaignName => (p + CAMPAIGN_NAME) as i64,
            O::MemberDescription => (p + CAMPAIGN_DESCRIPTION) as i64,
            O::MemberAuthorName => (p + CAMPAIGN_AUTHOR_NAME) as i64,
            O::MemberAuthorEmail => (p + CAMPAIGN_AUTHOR_EMAIL) as i64,
            O::MemberPassword => (p + CAMPAIGN_PASSWORD) as i64,
            O::MemberDirectory => (p + CAMPAIGN_DIRECTORY) as i64,
            O::MemberScenarios => (p + CAMPAIGN_SCENARIOS) as i64,
            O::WideAssign => {
                wstr::assign(p, cbytes(a[0]));
                0
            }
            O::DataPathFindFile => {
                let name = temp_ustr(a[0]);
                let path = &*path_of(g::get!(gDataPath) as usize);
                let mut dir = TempSpec::startup();
                path.find_file(&name.0, &mut *(a[1] as usize as *mut *mut EeFsSpec), &mut dir.0) as i64
            }
            O::DataPathExists => {
                let path = &*path_of(g::get!(gDataPath) as usize);
                (path.has_file_bytes(cbytes(a[0])) == 0) as i64
            }
            O::ArchiveGetTagInto => match (*(p as *const EeFsArchiveObj)).get_tag(cbytes(a[0])) {
                Some(value) => {
                    wstr::obj_mut(a[1] as usize).assign_bytes(value);
                    status::OK as i64
                }
                None => status::NOT_FOUND as i64,
            },
            O::LineNew => {
                let obj = Box::new(EeUStringObj::from_bytes(cbytes(a[0])));
                Box::into_raw(obj) as usize as i64
            }
            O::LineLoad => sys::ee_ustring_load_file(
                wstr::narrow::state(p).cast(),
                core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
            ) as i64,
            O::LineText => {
                push_bytes(a[0], wstr::narrow::obj(p).bytes());
                0
            }
            O::LineDelete => {
                let mut obj = Box::from_raw(p as *mut EeUStringObj);
                obj.free();
                0
            }
            O::MemoryDelete => {
                fs_direct::spec_delete(p);
                0
            }
            O::ScenariosClear => ee_campaign_vec_op(2, p + CAMPAIGN_SCENARIOS, core::ptr::null()),
            O::ScenariosPushStripped => {
                let w = wstr::WStr::from_text(cbytes(a[0]));
                let obj = wstr::obj_mut(w.0);
                let len = obj.length();
                if len > 4 {
                    obj.insert_str("", len - 4, true);
                }
                ee_campaign_vec_op(3, p + CAMPAIGN_SCENARIOS, obj.string())
            }
            O::ErrorReadingTag => {
                wstr::resource(p, IDS_THERE_WAS_ERROR_READING_TAG);
                0
            }
            O::ErrorCouldntOpen => {
                wstr::resource(p, IDS_FILE_COULDNT_BE_OPENED);
                0
            }
            O::WideText => {
                push_bytes(a[0], wstr::obj(p).bytes());
                0
            }
            O::WideAppend => {
                wstr::append(p, cbytes(a[0]));
                0
            }
            O::WideNew => Box::into_raw(Box::new(EeUWideStringObj::new())) as usize as i64,
            O::WideDelete => {
                let mut obj = Box::from_raw(p as *mut EeUWideStringObj);
                obj.free();
                0
            }
            O::WideListNew => ee_campaign_vec_op(0, 0, core::ptr::null()),
            O::WideListDelete => ee_campaign_vec_op(1, p, core::ptr::null()),
            O::WideListLen => wide_vec_slice(p).len() as i64,
            O::WideListAt => {
                let slice = wide_vec_slice(p);
                push_bytes(a[0], slice[a[1] as usize].bytes());
                0
            }
            O::WideListContains => {
                let needle = cbytes(a[0]);
                let found = wide_vec_slice(p).iter().any(|s| !s.string().is_null() && s.bytes() == needle);
                found as i64
            }
            O::ScenarioExtension => {
                push_bytes(a[0], wstr::narrow::obj(addr_of!(gobj::gScenarioExtension) as usize).bytes());
                0
            }
            O::CampaignExtension => {
                push_bytes(a[0], wstr::narrow::obj(addr_of!(gobj::gCampaignExtension) as usize).bytes());
                0
            }
            O::ScenarioPrefix => {
                push_bytes(a[0], wstr::obj(addr_of!(gobj::gU52A280) as usize).bytes());
                0
            }
            O::ResourceString => {
                wstr::resource(p, a[0] as i32 as i64);
                0
            }
            O::Sprintf => {
                let fmt = wstr::bytes(a[0] as usize);
                let out = format_two_s(&fmt, cbytes(a[1]), cbytes(a[2]));
                wstr::assign(p, &out);
                0
            }
            O::SpecNew => fs_direct::spec_new() as i64,
            O::SpecSetStartupVolume => {
                let s = p as *mut EeFsSpec;
                (*s).volume.assign(&*startup(false));
                0
            }
            O::SpecSetDirectory => {
                let s = p as *mut EeFsSpec;
                (*s).directory.assign_bytes(cbytes(a[0]));
                0
            }
            O::SpecSetFile => {
                let s = p as *mut EeFsSpec;
                (*s).file.assign_bytes(cbytes(a[0]));
                0
            }
            O::SpecCreate => CppFile(p as *mut _).create() as i64,
            O::SpecOpenWrite => CppFile(p as *mut _).open(2) as i64,
            O::SpecClose => CppFile(p as *mut _).close() as i64,
            O::SpecCopy => CppFile(p as *mut _).as_file_mut().copy(
                CStr::from_ptr(core::ptr::with_exposed_provenance::<c_char>(a[0] as usize)),
                false,
                false,
            ) as i64,
            O::SpecPathText => {
                let s = &*(p as *const EeFsSpec);
                let mut full = s.volume.bytes().to_vec();
                full.extend_from_slice(s.directory.bytes());
                full.extend_from_slice(s.file.bytes());
                push_bytes(a[0], &full);
                0
            }
            O::LineSave => {
                let line = temp_ustr(a[0]);
                sys::ee_ustring_save_file(line.0.usc().cast(), p as *mut c_void) as i64
            }
            O::ArchiveStatus => {
                let path = &*path_of(g::get!(gDataPath) as usize);
                let name = temp_ustr(a[0]);
                path.archive_status(&name.0, &mut *core::ptr::with_exposed_provenance_mut::<bool>(a[1] as usize));
                0
            }
            O::HeaderListMedia => {
                let src = crate::gamecpp::persist_parts::hdr_media(p) as *const [EeUWideStringObj; 7];
                let mut copy = EESMMediaStrings::new();
                for (k, s) in (*src).iter().enumerate() {
                    copy.string(k).assign_bytes(s.bytes());
                }
                let dir = wstr::WStr::from_text(cbytes(a[0]));
                let ok = ee_sim::scenario::entry::ee_scenario_en_media_files(
                    &mut copy,
                    dir.0 as *mut c_void,
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[1] as usize),
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[2] as usize),
                    a[3] != 0,
                );
                ok as i64
            }
            O::FileChecksum => {
                let pattern = temp_ustr(a[0]);
                crate::gamecpp::entry::ee_gamecpp_entry_file_checksum(
                    p as *mut c_void,
                    core::ptr::from_ref(&pattern.0).cast(),
                    0,
                ) as i64
            }
            O::BuiltInName => {
                let ptrs: [usize; 5] = [
                    addr_of!(gobj::gCampaignAOCRoman) as usize,
                    addr_of!(gobj::gCampaignAOCPacific) as usize,
                    addr_of!(gobj::gCampaignAOCAsian) as usize,
                    addr_of!(gobj::gCampaignEEDemo) as usize,
                    addr_of!(gobj::gCampaignEELearning) as usize,
                ];
                push_bytes(a[0], wstr::obj(ptrs[a[1] as usize]).bytes());
                0
            }
            O::BuiltInChecksum => {
                let vals: [i32; 5] = [
                    g::get!(gAOCRomanChecksum),
                    g::get!(gAOCPacificChecksum),
                    g::get!(gAOCAsianChecksum),
                    g::get!(gEEDemoChecksum),
                    g::get!(gEELearningChecksum),
                ];
                vals[a[0] as usize] as i64
            }
        }
    }
}
