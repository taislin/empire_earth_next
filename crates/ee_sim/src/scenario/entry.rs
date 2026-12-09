//! The scenario manager's C++ methods whose bodies were glue around a Rust call, whole in Rust: the capture records'
//! wrappers (`Evaluate`, `Execute`, `SetPlayerAttribute`, `ExpandTokens`, `FindPlacement`, the area queries,
//! `EEChangeUnit`, the manager's `Load`), the host contexts and stream tables each built (`EESMHostContext`,
//! `EESMStream`, the list and round hosts), the elements' `Load`/`Save`, `Copy`, `ReplaceUnit`, `SetName`,
//! `SetParent`, the area's methods and the manager's list entries. Each C++ method is now one statement calling an
//! `ee_scenario_en_*` function; the C++ answers the members and the single statements by operation
//! (`ee_scenariocpp_entry`, `EE_SCENARIO_EN_*`, Scenario Manager/EEScenarioHost.cpp) and its host callbacks are
//! `extern "C"` (`ee_scenariocpp_host_*`, `ee_scenariocpp_stream_io`, `ee_scenariocpp_list_op`,
//! `ee_scenariocpp_round_op`).
//!
//! Each composition keeps the C++'s order of calls (the capture's seed before the run, the record after it).

// `c_ulong` and `c_long` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;

/// Typed context passed to `ee_scenariocpp_world_y`.
pub enum EeScenarioYCtx<'a> {
    None,
    Unit(u64),
    Run(&'a mut crate::scenario::run_state::EeScenarioRun),
}

/// Typed I/O payload for `ee_scenariocpp_stream_io`.
pub enum EeScenarioStreamIo<'a> {
    ReadU32(&'a mut u32),
    ReadI32(&'a mut i32),
    ReadF32(&'a mut f32),
    ReadBool(&'a mut bool),
    WriteU32(u32),
    WriteI32(i32),
    WriteF32(f32),
    WriteBool(bool),
    LoadString(&'a mut ee_base::ustring::EeUWideStringObj),
    SaveString(&'a ee_base::ustring::EeUWideStringObj),
    LoadingScenario,
}

/// Typed I/O payload for `ee_scenariocpp_entry`.
pub enum EeScenarioEntryIo<'a> {
    None,
    Bytes(&'a [u8]),
    Verify { file: &'a [u8], line: u32, expr: &'a [u8] },
    Tiles(&'a [[i32; 2]]),
    OutBytes(&'a mut Vec<u8>),
}

/// The host context's record (`EESMHostContext`, ee/EEScenarioHost.h: the same pointers, C++-typed there).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeScenarioHostContext {
    pub condition: *mut c_void,
    pub unit: *mut c_void,
    pub effect: *mut c_void,
    pub object: *mut c_void,
    pub cursor: *mut c_void,
    pub tiles: *mut c_void,
}

impl Default for EeScenarioHostContext {
    fn default() -> Self {
        let n = std::ptr::null_mut();
        EeScenarioHostContext { condition: n, unit: n, effect: n, object: n, cursor: n, tiles: n }
    }
}

/// Typed target for string and id-list stream I/O in [`EeScenarioStreamContext`].
pub enum StreamTarget<'a> {
    Element(crate::ids::ScenarioElementId),
    ManagerStrings(crate::ids::ScenarioManagerId),
    ManagerMedia(crate::ids::ScenarioManagerId),
    ManagerMessage(crate::ids::ScenarioManagerId, usize),
    Media(&'a mut crate::scenario::elements::EESMMediaStrings),
}

/// The stream's context record (`EESMStream`, ee/EEScenarioHost.h).
pub struct EeScenarioStreamContext<'a> {
    pub file: *mut c_void,
    pub target: StreamTarget<'a>,
    pub trigger: *mut c_void,
    pub manager: *mut c_void,
    pub major: u32,
    pub minor: u32,
}

/// A name list out (`Get*Names`, `EE_SCENARIO_LS_NAMES`): the names' bytes, Rust-owned (was a C++
/// `std::vector<UWideString>`).
///
/// cbindgen:ignore
pub type EeScenarioNames = Vec<Vec<u8>>;

// ------------------------------------------------------------------------------------------- the C++ answers
// the members (`ee_scenariocpp_entry(op, object, a, 0)`: an address, a the slot of a string)
/// `static_cast<EeScenarioEffectFields*>(effect)`.
pub const EE_SCENARIO_EN_EFFECT_FIELDS: u32 = 0;
// (1 and 2, an effect's strings and objects, went: the effect is a Rust record, elements.rs)
pub const EE_SCENARIO_EN_CONDITION_FIELDS: u32 = 3;
// (4, a condition's string, went: the condition is a Rust record, elements.rs)
pub const EE_SCENARIO_EN_OBJECT_FIELDS: u32 = 5;
// (6 and 7, an object's name and units, went: the object is a Rust record, elements.rs)
pub const EE_SCENARIO_EN_TRIGGER_FIELDS: u32 = 8;
// (9, a trigger's string, went: the trigger is a Rust record, elements.rs)
/// The media strings' string `a` (aftermath, hints, history, movie file, sound file, instructions, map file).
pub const EE_SCENARIO_EN_MEDIA_STRING: u32 = 10;
pub const EE_SCENARIO_EN_MANAGER_FIELDS: u32 = 11;
/// `manager->mTimedEffects` (its record's, scenario/RTS round 5).
pub const EE_SCENARIO_EN_MANAGER_TIMED: u32 = 12;
/// `&manager->mData` (its strings and lists, a Rust record: elements.rs `EeScenarioManagerData`).
pub const EE_SCENARIO_EN_MANAGER_DATA: u32 = 13;
/// `&manager->mMediaStrings`.
pub const EE_SCENARIO_EN_MANAGER_MEDIA: u32 = 14;
pub const EE_SCENARIO_EN_MESSAGE_FIELDS: u32 = 15;
/// `&manager->mMessages` (the dialog messages, a Rust array: elements.rs `EeScenarioMessages`).
pub const EE_SCENARIO_EN_MANAGER_MESSAGES: u32 = 16;
pub const EE_SCENARIO_EN_AREA_FIELDS: u32 = 17;
// (18 and 19, an area's strings and tiles, went: the area is a Rust record, elements.rs)
// the single statements
/// `gWorld.mScenarioManager`.
pub const EE_SCENARIO_EN_MANAGER: u32 = 20;
/// `manager->Reset()`.
pub const EE_SCENARIO_EN_MANAGER_RESET: u32 = 21;
// (22, `effect->ExecuteUncaptured(a)`, went: the Rust makes the run, world_route.rs EE_SCENARIO_WORLD_RUN_*)
/// The save's version (major << 32 | minor), the capture's.
pub const EE_SCENARIO_EN_SAVE_VERSION: u32 = 23;
/// `unit->mUnitID`.
pub const EE_SCENARIO_EN_UNIT_ID: u32 = 24;
/// `gWorld.GetUnit(a)`.
pub const EE_SCENARIO_EN_UNIT_BY_ID: u32 = 25;
/// `gWorld.mScenarioManager->GetArea(a)`.
pub const EE_SCENARIO_EN_AREA_AT: u32 = 26;
/// `manager->mAreas.size()`.
pub const EE_SCENARIO_EN_AREA_COUNT: u32 = 27;
/// `manager->mAreas[a]`.
pub const EE_SCENARIO_EN_AREA_INDEX: u32 = 28;
/// A string's text (`(const char*)*string`).
pub const EE_SCENARIO_EN_STRING_TEXT: u32 = 29;
/// `*string = (const char*)a`.
pub const EE_SCENARIO_EN_STRING_SET_TEXT: u32 = 30;
/// `*string = *(const UWideString*)a`.
pub const EE_SCENARIO_EN_STRING_ASSIGN: u32 = 31;
// (32 .. 35, an id list's size, element, set and assignment, went with the object's list)
/// `gPhysics->mCurrentTick`.
pub const EE_SCENARIO_EN_PHYSICS_TICK: u32 = 36;
/// A tile list (`std::vector<U2DPoint<long>>`) assigned the `b` tiles at `a` (x and y of each, as longs).
pub const EE_SCENARIO_EN_TILES_ASSIGN: u32 = 37;

/// `manager->mPendingEffects.clear()`.
pub const EE_SCENARIO_EN_PENDING_CLEAR: u32 = 41;
/// The physics random stream's seed (the capture's `EE_SCENARIO_CAP_SEED` read).
pub const EE_SCENARIO_EN_CAPTURE_SEED: u32 = 42;
/// `gDataPath->FindFile(UWideString((const char*)a))` (0 when found).
pub const EE_SCENARIO_EN_DATA_FIND: u32 = 43;
/// The campaign's file prefix (`gU52A280`), its text.
pub const EE_SCENARIO_EN_CAMPAIGN_PREFIX: u32 = 44;
/// A string list (`std::vector<UWideString>`) appended `(const char*)a`.
pub const EE_SCENARIO_EN_STRINGS_PUSH_TEXT: u32 = 45;
/// `*string += (const char*)a`.
pub const EE_SCENARIO_EN_STRING_APPEND_TEXT: u32 = 46;
/// `ESVerify((const char*)p, a, (const char*)b)`: a failed check's report.
pub const EE_SCENARIO_EN_VERIFY: u32 = 47;

/// `IDS_SE_MAP_NONE` ("<NONE>"): a media name meaning no file.
pub const EE_SCENARIO_IDS_SE_MAP_NONE: u16 = 20009;

/// A media kind's folder and its two extensions (`GetMediaFile`: 0 movie, 1 sound, 2 map picture).
pub fn media_folder(kind: usize) -> (&'static str, [&'static str; 2]) {
    [("Movies\\", [".bik", ".bik"]), ("Sounds\\", [".wav", ".mp3"]), ("Scenarios\\", [".jpg", ".jpg"])][kind]
}

/// `GetMediaFile`'s search: no file for a name of `none` or empty; else the first of the two names found in the
/// folder (`find(path)` true when found), as found or, with `prefix`, with the campaign's prefix before its name;
/// `Err(first name)` when neither is found.
pub fn media_file(
    name: &str,
    none: &str,
    kind: usize,
    prefix: Option<&str>,
    find: &mut dyn FnMut(&str) -> bool,
) -> Result<Option<String>, String> {
    if name == none || name.is_empty() {
        return Ok(None);
    }
    let (folder, extensions) = media_folder(kind);
    let files = [format!("{name}{}", extensions[0]), format!("{name}{}", extensions[1])];
    for f in &files {
        let path = format!("{folder}{f}");
        if find(&path) {
            return Ok(Some(match prefix {
                Some(p) => format!("{folder}{p}{f}"),
                None => path,
            }));
        }
    }
    Err(files[0].clone())
}

/// The manager's list entries (`ee_scenario_en_list`).
pub const EE_SCENARIO_LS_RESET: u32 = 0;
pub const EE_SCENARIO_LS_SORT: u32 = 1;
pub const EE_SCENARIO_LS_NEW: u32 = 2;
/// `a` the index, `b` up.
pub const EE_SCENARIO_LS_MOVE: u32 = 3;
pub const EE_SCENARIO_LS_DELETE: u32 = 4;
pub const EE_SCENARIO_LS_DUPLICATE: u32 = 5;
/// `list` which, `p` the names out.
pub const EE_SCENARIO_LS_NAMES: u32 = 6;
/// `a` the id.
pub const EE_SCENARIO_LS_FIND: u32 = 7;
/// `p` the element.
pub const EE_SCENARIO_LS_INDEX_OF: u32 = 8;
/// `p` the object, `a` parent, `b` the value.
pub const EE_SCENARIO_LS_OBJECT_CHANGED: u32 = 9;

/// The manager's round entries (`ee_scenario_en_manager`).
pub const EE_SCENARIO_MN_UPDATE: u32 = 0;
pub const EE_SCENARIO_MN_SHOW_DIALOG: u32 = 1;
/// `Prepare`: the media unloaded, then the players' media prepared.
pub const EE_SCENARIO_MN_PREPARE: u32 = 2;
/// `Reset`: the numbers and the timed effects, the lists and their built-ins, the pending effects cleared.
pub const EE_SCENARIO_MN_RESET: u32 = 3;
// the manager's methods over its round host (`ee_scenario_en_round`; once each built the host in C++, EESMRoundHost)
/// The destructor's body (manager_compose.rs destroy).
pub const EE_SCENARIO_MN_DESTROY: u32 = 3000;
/// `EndCinematic`, `ExitCinematic`, `StartCinematic`, `ApplyPendingEffects` (cinematic.rs).
pub const EE_SCENARIO_MN_END_CINEMATIC: u32 = 3001;
pub const EE_SCENARIO_MN_EXIT_CINEMATIC: u32 = 3002;
pub const EE_SCENARIO_MN_START_CINEMATIC: u32 = 3003;
pub const EE_SCENARIO_MN_APPLY_PENDING: u32 = 3004;
/// `MoveCameraToStart` (manager_compose.rs).
pub const EE_SCENARIO_MN_MOVE_CAMERA: u32 = 3005;
/// `AddV134Effect(*effect)`, `SetTimedEffectHasRun(effect, a != 0)` (manager_compose.rs).
pub const EE_SCENARIO_MN_ADD_PENDING: u32 = 3006;
pub const EE_SCENARIO_MN_SET_TIMED_HAS_RUN: u32 = 3007;
/// `ReplaceUnit(a, b)` (cinematic.rs).
pub const EE_SCENARIO_MN_REPLACE_UNIT: u32 = 3008;

/// The text file host's context record (`EESMTextContext`, EEScenarioManager.cpp): the manager, the file.
#[derive(Clone, Copy, Debug)]
pub struct EeScenarioTextContext {
    pub manager: *mut c_void,
    pub file: *mut c_void,
}

/// The capture's wrapper of a run (the C++'s `if (!Active()) return run(); seed; r = run(); record(r, seed)`).
pub fn captured<R: Copy>(
    active: bool,
    seed: &mut dyn FnMut() -> u32,
    run: &mut dyn FnMut() -> R,
    record: &mut dyn FnMut(R, u32),
) -> R {
    if !active {
        return run();
    }
    let s = seed();
    let r = run();
    record(r, s);
    r
}

/// `ReplaceUnit`'s loop: each element equal to `old` (as the unsigned id) becomes `new`, by the list's statements.
pub fn replace_ids(
    count: usize,
    at: &mut dyn FnMut(usize) -> u64,
    set: &mut dyn FnMut(usize, u64),
    old: u64,
    new: u64,
) {
    for i in 0..count {
        if at(i) == old {
            set(i, new);
        }
    }
}

#[cfg(not(test))]
pub use game::*;

#[cfg(not(test))]
pub mod game {
    use std::ffi::c_void;

    use super::*;
    use crate::scenario::area;
    use crate::scenario::area_fields::EeScenarioAreaFields;
    use crate::scenario::area_fields::{self, EeScenarioAreaRect};
    use crate::scenario::elements::{self, EESMArea, EESMObject};
    use crate::scenario::fields::EeScenarioEffectFields;
    use crate::scenario::host::EeScenarioHost;
    use crate::scenario::lists::{self, EeScenarioListHost};
    use crate::scenario::round::EeScenarioRoundHost;
    use crate::scenario::sm_capture::EeScenarioCapVersion;
    use crate::scenario::sm_capture_game as cap;
    use crate::scenario::stream::EeScenarioStream;
    use crate::scenario::{cinematic, objeval, placement, save, text, trigger_members};
    use crate::world::unit_arrays::VecMember;

    mod sys {

        // the tile list is opaque to the C++ (it hands it back to ee_scenario_tiles_push)
    }

    thread_local! {
        /// GetUnits' list (`EE_SCENARIO_RX_OBJECT_GET_UNITS`, `_IDS_*`: the original's local, once the C++
        /// host's `sSMReadIDs`)
        static READ_IDS: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    /// One statement or member with optional typed I/O payload.
    fn en_call(entry_id: u32, p: *mut c_void, a: i64, io: EeScenarioEntryIo<'_>) -> i64 {
        use crate::world::view::WorldView;
        if entry_id == EE_SCENARIO_EN_UNIT_ID {
            return crate::scenario::world_views::read_unit(p as usize as u64, |u| u.rts.mUnitID as i64).unwrap_or(0);
        }
        // an element's numbers: the EESM* classes have no vtable (scenario/RTS round 3), so each record is its
        // class's first base, at the object's own address
        if matches!(
            entry_id,
            EE_SCENARIO_EN_EFFECT_FIELDS
                | EE_SCENARIO_EN_CONDITION_FIELDS
                | EE_SCENARIO_EN_OBJECT_FIELDS
                | EE_SCENARIO_EN_TRIGGER_FIELDS
                | EE_SCENARIO_EN_MESSAGE_FIELDS
                | EE_SCENARIO_EN_AREA_FIELDS
                | EE_SCENARIO_EN_MANAGER_FIELDS
        ) {
            return p as usize as i64;
        }
        // the manager's areas and pending effects: its lists are Rust's
        match entry_id {
            EE_SCENARIO_EN_AREA_AT => {
                let m = en_ptr(EE_SCENARIO_EN_MANAGER, std::ptr::null_mut(), 0);
                return opt_mgr_id(m)
                    .and_then(|mid| {
                        crate::scenario::store::with_manager(mid, |mgr| {
                            mgr.lists
                                .list(lists::EE_SCENARIO_LIST_AREAS)
                                .get(a as usize)
                                .map_or(0, |id| id.to_raw() as i64)
                        })
                    })
                    .unwrap_or(0);
            }
            EE_SCENARIO_EN_AREA_COUNT => {
                return opt_mgr_id(p)
                    .and_then(|mid| {
                        crate::scenario::store::with_manager(mid, |mgr| {
                            mgr.lists.list(lists::EE_SCENARIO_LIST_AREAS).len() as i64
                        })
                    })
                    .unwrap_or(0);
            }
            EE_SCENARIO_EN_AREA_INDEX => {
                return opt_mgr_id(p)
                    .and_then(|mid| {
                        crate::scenario::store::with_manager(mid, |mgr| {
                            mgr.lists.list(lists::EE_SCENARIO_LIST_AREAS)[a as usize].to_raw() as i64
                        })
                    })
                    .unwrap_or(0);
            }
            EE_SCENARIO_EN_PENDING_CLEAR => {
                if let Some(mid) = opt_mgr_id(p) {
                    crate::scenario::store::with_manager_mut(mid, |mgr| {
                        mgr.lists.list_mut(lists::EE_SCENARIO_LIST_PENDING).clear();
                    });
                }
                return 0;
            }
            EE_SCENARIO_EN_PHYSICS_TICK => {
                return crate::scenario::world_views::with_read(|t| {
                    WorldView::global(t).and_then(|w| w.physics()).map_or(0, |r| r.get().mCurrentTick as i64)
                });
            }
            _ => {}
        }
        if entry_id == EE_SCENARIO_EN_MANAGER_TIMED {
            return p as usize as i64;
        }
        (crate::host::game().ee_scenariocpp_entry)(entry_id, p as usize as u64, a, io)
    }
    /// One statement or member.
    fn en(op: u32, p: *mut c_void, a: i64) -> i64 {
        en_call(op, p, a, EeScenarioEntryIo::None)
    }
    /// One C++ member's value (`EE_SCENARIO_EN_*` on `p`).
    pub fn en_value(op: u32, p: *mut c_void) -> i64 {
        en(op, p, 0)
    }
    fn en_ptr(op: u32, p: *mut c_void, a: i64) -> *mut c_void {
        core::ptr::with_exposed_provenance_mut(en(op, p, a) as usize)
    }
    fn en_cstr(entry_id: u32, p: *mut c_void) -> Vec<u8> {
        let mut out = Vec::new();
        en_call(entry_id, p, 0, EeScenarioEntryIo::OutBytes(&mut out));
        out
    }

    fn elem_id(p: *mut c_void) -> crate::ids::ScenarioElementId {
        crate::ids::ScenarioElementId::from_raw(p as usize as u64).expect("live scenario element id")
    }
    fn opt_elem_id(p: *mut c_void) -> Option<crate::ids::ScenarioElementId> {
        crate::ids::ScenarioElementId::from_raw(p as usize as u64)
    }
    fn elem_ptr(id: crate::ids::ScenarioElementId) -> *mut c_void {
        core::ptr::with_exposed_provenance_mut(id.to_raw() as usize)
    }
    fn mgr_id(m: *mut c_void) -> crate::ids::ScenarioManagerId {
        crate::ids::ScenarioManagerId::from_raw(m as usize as u64).expect("live scenario manager id")
    }
    fn opt_mgr_id(m: *mut c_void) -> Option<crate::ids::ScenarioManagerId> {
        crate::ids::ScenarioManagerId::from_raw(m as usize as u64)
    }
    /// A copy of the manager `m`'s list `list` (`EE_SCENARIO_LIST_*`; a NULL manager's: empty).
    pub fn manager_list(m: *mut c_void, list: u32) -> Vec<crate::ids::ScenarioElementId> {
        let Some(mid) = opt_mgr_id(m) else {
            return Vec::new();
        };
        crate::scenario::store::with_manager(mid, |mgr| mgr.lists.list(list).clone()).unwrap_or_default()
    }
    fn active() -> bool {
        crate::app::capture::ee_app_capture_active()
    }
    fn seed() -> u32 {
        en(EE_SCENARIO_EN_CAPTURE_SEED, std::ptr::null_mut(), 0) as u32
    }
    fn save_version() -> EeScenarioCapVersion {
        en(EE_SCENARIO_EN_SAVE_VERSION, std::ptr::null_mut(), 0)
    }
    fn version(major: u32, minor: u32) -> EeScenarioCapVersion {
        ((major as u64 as i64) << 32) | (minor as u32 as i64)
    }

    /// A world call: the host world_route.rs names for `op` (the dispatcher's range tests, in its order).
    fn world(ctx: &mut crate::scenario::host::ScenarioHostTarget<'_>, op: u32, args: &[i64; 6]) -> i64 {
        use crate::scenario::world_route::{route, EeScenarioWorldRoute as R};
        let a: &[i64] = args;
        {
            if let Some(v) = crate::scenario::tech_native::world(op, a, &mut || {
                world(ctx, crate::scenario::world_compose::EE_SCENARIO_WX_EFFECT_TECH, &[0i64; 6])
            }) {
                return v;
            }
            {
                use crate::ids::ScenarioMessageId;
                use crate::scenario::effect_text::{
                    EE_SCENARIO_WY_MSG_ADD, EE_SCENARIO_WY_MSG_FREE, EE_SCENARIO_WY_MSG_NEW,
                };
                match op {
                    EE_SCENARIO_WY_MSG_NEW => return crate::scenario::store::new_message().to_raw() as i64,
                    EE_SCENARIO_WY_MSG_ADD => {
                        if let Some(id) = ScenarioMessageId::from_raw(a[0] as u64) {
                            let mgr = en_ptr(EE_SCENARIO_EN_MANAGER, null(), 0);
                            if let Some(mid) = opt_mgr_id(mgr) {
                                crate::scenario::store::with_mut(|s| {
                                    if let Some(copy) = s.message(id).map(|m| m.clone_of()) {
                                        if let Some(m) = s.manager_mut(mid) {
                                            m.messages.items.push(copy);
                                        }
                                    }
                                });
                            }
                        }
                        return 0;
                    }
                    EE_SCENARIO_WY_MSG_FREE => {
                        if let Some(id) = ScenarioMessageId::from_raw(a[0] as u64) {
                            crate::scenario::store::remove_message(id);
                        }
                        return 0;
                    }
                    _ => {}
                }
            }
            {
                use crate::ids::ScenarioElementId;
                use crate::scenario::ca_compose::{
                    EE_SCENARIO_WK_EFFECT_ADD, EE_SCENARIO_WK_EFFECT_FREE, EE_SCENARIO_WK_EFFECT_NEW,
                };
                use crate::scenario::read_compose::EE_SCENARIO_RX_EFFECT_COPY;
                match op {
                    EE_SCENARIO_WK_EFFECT_NEW => {
                        return crate::scenario::store::new_element(lists::EE_SCENARIO_LIST_EFFECTS)
                            .map_or(0, |id| id.to_raw() as i64)
                    }
                    EE_SCENARIO_WK_EFFECT_ADD => {
                        let m = en_ptr(EE_SCENARIO_EN_MANAGER, null(), 0);
                        let eff_p = core::ptr::with_exposed_provenance(a[0] as usize);
                        ee_scenario_en_round(m, EE_SCENARIO_MN_ADD_PENDING, eff_p, 0, 0);
                        return 0;
                    }
                    EE_SCENARIO_WK_EFFECT_FREE => {
                        if let Some(id) = ScenarioElementId::from_raw(a[0] as u64) {
                            crate::scenario::store::remove_element(id);
                        }
                        return 0;
                    }
                    EE_SCENARIO_RX_EFFECT_COPY => {
                        let src_p = ctx.host().effect;
                        if let (Some(to), Some(from)) = (ScenarioElementId::from_raw(a[0] as u64), opt_elem_id(src_p)) {
                            crate::scenario::store::with_two_elements(to, from, |dst, src| {
                                dst.as_effect_mut().unwrap().copy_from(src.as_effect().unwrap());
                            });
                        }
                        return 0;
                    }
                    _ => {}
                }
            }
            {
                use crate::scenario::read_compose::*;
                let obj_ptr = core::ptr::with_exposed_provenance_mut(a[0] as usize);
                match op {
                    EE_SCENARIO_RX_OBJECT_UNIT_COUNT => return with_object(obj_ptr, |o| o.mUnits.len() as i64),
                    EE_SCENARIO_RX_OBJECT_UNIT_AT => {
                        return with_object(obj_ptr, |o| o.mUnits.as_slice()[a[1] as usize] as i64)
                    }
                    EE_SCENARIO_RX_OBJECT_ATTRIBUTE => return with_object(obj_ptr, |o| o.mFields.mAttribute as i64),
                    EE_SCENARIO_RX_OBJECT_ATTRIBUTE_PERCENT => {
                        return with_object(obj_ptr, |o| o.mFields.mIsAttributePercent as i64)
                    }
                    _ => {}
                }
                let m = || en_ptr(EE_SCENARIO_EN_MANAGER, std::ptr::null_mut(), 0);
                let at = |list: u32| {
                    opt_mgr_id(m())
                        .and_then(|mid| {
                            crate::scenario::store::with_manager(mid, |mgr| {
                                mgr.lists.list(list).get(a[0] as u32 as usize).map_or(0, |id| id.to_raw() as i64)
                            })
                        })
                        .unwrap_or(0)
                };
                let find =
                    |list: u32| ee_scenario_en_list(m(), EE_SCENARIO_LS_FIND, list, a[0] as i32 as i64, 0, null());
                match op {
                    EE_SCENARIO_RX_OBJECT => return at(lists::EE_SCENARIO_LIST_OBJECTS),
                    EE_SCENARIO_RX_TRIGGER => return at(lists::EE_SCENARIO_LIST_TRIGGERS),
                    EE_SCENARIO_RX_CONDITION => return at(lists::EE_SCENARIO_LIST_CONDITIONS),
                    EE_SCENARIO_RX_FIND_OBJECT => return find(lists::EE_SCENARIO_LIST_OBJECTS),
                    EE_SCENARIO_RX_FIND_CONDITION => return find(lists::EE_SCENARIO_LIST_CONDITIONS),
                    EE_SCENARIO_RX_OBJECT_EVALUATE => {
                        return ee_scenario_en_object_evaluate(
                            core::ptr::with_exposed_provenance_mut(a[0] as usize),
                            false,
                        ) as i64
                    }
                    EE_SCENARIO_RX_CONDITION_EVALUATE => {
                        return ee_scenario_en_condition_evaluate(core::ptr::with_exposed_provenance_mut(a[0] as usize))
                            as i64
                    }
                    EE_SCENARIO_RX_OBJECT_UNIT_ATTRIBUTE => {
                        return ee_scenario_en_unit_attribute(
                            a[1] as u32,
                            a[2] != 0,
                            core::ptr::with_exposed_provenance_mut(a[3] as usize),
                        ) as i64
                    }
                    EE_SCENARIO_RX_OBJECT_GET_UNITS => {
                        let units = with_object(obj_ptr, |o| o.mUnits.as_slice().to_vec());
                        READ_IDS.with(|ids| *ids.borrow_mut() = units);
                        return 0;
                    }
                    EE_SCENARIO_RX_IDS_CLEAR => {
                        READ_IDS.with(|ids| ids.borrow_mut().clear());
                        return 0;
                    }
                    EE_SCENARIO_RX_IDS_COUNT => return READ_IDS.with(|ids| ids.borrow().len() as i64),
                    EE_SCENARIO_RX_IDS_AT => return READ_IDS.with(|ids| ids.borrow()[a[0] as usize] as i64),
                    _ => {}
                }
            }
            if let Some(value) = crate::scenario::world_views::answer(ctx, op, args, &Look) {
                return value;
            }
            let unit = |id: i64| en(EE_SCENARIO_EN_UNIT_BY_ID, std::ptr::null_mut(), id) as u64;
            let manager = || en_ptr(EE_SCENARIO_EN_MANAGER, std::ptr::null_mut(), 0);
            if let Some(value) = crate::scenario::host_native::world(ctx, op, a, &unit, &manager) {
                return value;
            }
            match route(op) {
                R::ChangeUnit => {
                    let unit = ctx.host().unit as usize as u64;
                    (crate::host::game().ee_scenariocpp_world_cu)(unit, op, args)
                }
                R::Class => (crate::host::game().ee_scenariocpp_world_class)(op, args),
                R::Read => (crate::host::game().ee_scenariocpp_world_read)(op, args),
                R::Text => {
                    use crate::scenario::effect_text::*;
                    let yctx = if op == EE_SCENARIO_WY_CU_QUEUE_GARRISON {
                        EeScenarioYCtx::Unit(ctx.host().unit as usize as u64)
                    } else if matches!(
                        op,
                        EE_SCENARIO_WY_FLARE | EE_SCENARIO_WY_CHAT_BOX | EE_SCENARIO_WY_CU_UNITS_CLEAR
                    ) {
                        EeScenarioYCtx::None
                    } else {
                        EeScenarioYCtx::Run(ctx.run_mut().expect("effect run"))
                    };
                    (crate::host::game().ee_scenariocpp_world_y)(yctx, op, args)
                }
                R::Object => {
                    if op == crate::scenario::object_reads::EE_SCENARIO_WZ_CHAT_TEXT {
                        let p = ctx.host().condition;
                        if let Some(id) = opt_elem_id(p) {
                            return crate::scenario::store::with_condition(id, |c| {
                                (crate::host::game().ee_scenariocpp_world_object)(Some(c), op, args)
                            })
                            .unwrap_or(0);
                        }
                    }
                    (crate::host::game().ee_scenariocpp_world_object)(None, op, args)
                }
                R::Create => {
                    (crate::host::game().ee_scenariocpp_world_create)(ctx.run_mut().expect("effect run"), op, args)
                }
                R::Atom => {
                    (crate::host::game().ee_scenariocpp_world_atom)(ctx.run_mut().expect("effect run"), op, args)
                }
                R::Run => (crate::host::game().ee_scenariocpp_host_world)(ctx.run_mut().expect("effect run"), op, args),
            }
        }
    }

    /// The world views' lookups through the C++ host: `gWorld.GetUnit(id)`, an effect's record.
    struct Look;
    impl crate::scenario::world_views::Lookups for Look {
        fn unit(&self, id: i64) -> u64 {
            en(EE_SCENARIO_EN_UNIT_BY_ID, std::ptr::null_mut(), id) as u64
        }
        fn effect(&self, effect: *mut c_void) -> Option<EeScenarioEffectFields> {
            opt_elem_id(effect).and_then(|id| crate::scenario::store::with_effect(id, |e| e.mFields))
        }
        fn area(&self, index: i64) -> Option<crate::ids::ScenarioElementId> {
            let m = en_ptr(EE_SCENARIO_EN_MANAGER, std::ptr::null_mut(), 0);
            opt_mgr_id(m).and_then(|mid| {
                crate::scenario::store::with_manager(mid, |mgr| {
                    mgr.lists.list(lists::EE_SCENARIO_LIST_AREAS).get(index as u32 as usize).copied()
                })
                .flatten()
            })
        }
        fn object(&self, index: i64) -> Option<crate::ids::ScenarioElementId> {
            let m = en_ptr(EE_SCENARIO_EN_MANAGER, std::ptr::null_mut(), 0);
            opt_mgr_id(m).and_then(|mid| {
                crate::scenario::store::with_manager(mid, |mgr| {
                    mgr.lists.list(lists::EE_SCENARIO_LIST_OBJECTS).get(index as u32 as usize).copied()
                })
                .flatten()
            })
        }
        fn trigger(&self, index: i64) -> Option<crate::ids::ScenarioElementId> {
            let m = en_ptr(EE_SCENARIO_EN_MANAGER, std::ptr::null_mut(), 0);
            opt_mgr_id(m).and_then(|mid| {
                crate::scenario::store::with_manager(mid, |mgr| {
                    mgr.lists.list(lists::EE_SCENARIO_LIST_TRIGGERS).get(index as u32 as usize).copied()
                })
                .flatten()
            })
        }
        fn change_unit(
            &self,
            attribute: u32,
            percent: bool,
            unit: u64,
            minimum: i32,
            maximum: u32,
            random: bool,
            mode: i32,
        ) {
            ee_scenario_en_change_unit(
                attribute,
                percent,
                core::ptr::with_exposed_provenance_mut(unit as usize),
                minimum,
                maximum,
                random,
                mode,
            );
        }
        fn area_center(&self, index: i64) -> i64 {
            let (x, y) = area_center_tile(en_ptr(EE_SCENARIO_EN_AREA_AT, std::ptr::null_mut(), index));
            crate::scenario::world_route::ee_scenario_pack_xy(x, y)
        }
    }

    /// The record `EE_SCENARIO_EN_*_FIELDS` operation `op` names of the element `element` (sm_capture_game.rs, the
    /// editor's object screen).
    pub fn element_record(op: u32, element: u64) -> u64 {
        en(op, core::ptr::with_exposed_provenance_mut(element as usize), 0) as u64
    }

    /// `gWorld.GetUnit((unsigned long)id)`'s handle (sm_capture_game.rs).
    pub(crate) fn unit_by_id(id: i64) -> u64 {
        en(EE_SCENARIO_EN_UNIT_BY_ID, std::ptr::null_mut(), id) as u64
    }

    /// A round operation: a dialog message's record, the world views' answer (world_views.rs round), else the C++
    /// host's.
    fn round_op(mid: crate::ids::ScenarioManagerId, op: u32, a: i64, b: i64, time: f32) -> i64 {
        use crate::scenario::cinematic::{EE_SCENARIO_ROUND_MESSAGE_SCROLL, EE_SCENARIO_ROUND_MESSAGE_UNIT};
        use crate::scenario::round::EE_SCENARIO_ROUND_MESSAGE_CINEMATIC;
        {
            use crate::scenario::cinematic::{
                EE_SCENARIO_ROUND_MEDIA_CLEAR, EE_SCENARIO_ROUND_MEDIA_COUNT, EE_SCENARIO_ROUND_MEDIA_UNLOAD,
                EE_SCENARIO_ROUND_MESSAGE_MOVE_TO, EE_SCENARIO_ROUND_MESSAGE_MOVE_TO_FACING,
                EE_SCENARIO_ROUND_POST_DIALOG,
            };
            use crate::scenario::manager_compose::{EE_SCENARIO_ROUND_EFFECT_COPY, EE_SCENARIO_ROUND_EFFECT_NEW};
            use crate::scenario::round::EE_SCENARIO_ROUND_CLEAR_CHAT;
            match op {
                EE_SCENARIO_ROUND_CLEAR_CHAT => {
                    crate::scenario::store::with_manager_mut(mid, |mgr| {
                        elements::clear_wide(&mut mgr.data.mLastChatText);
                    });
                    return 0;
                }
                EE_SCENARIO_ROUND_MEDIA_COUNT => {
                    return crate::scenario::store::with_manager(mid, |mgr| mgr.data.mUnitClassMedia.len() as i64)
                        .unwrap_or(0);
                }
                EE_SCENARIO_ROUND_MEDIA_CLEAR => {
                    crate::scenario::store::with_manager_mut(mid, |mgr| mgr.data.mUnitClassMedia.clear());
                    return 0;
                }
                EE_SCENARIO_ROUND_EFFECT_NEW => {
                    return crate::scenario::store::new_element(lists::EE_SCENARIO_LIST_EFFECTS)
                        .map_or(0, |id| id.to_raw() as i64)
                }
                EE_SCENARIO_ROUND_EFFECT_COPY => {
                    if let (Some(to), Some(from)) = (
                        crate::ids::ScenarioElementId::from_raw(a as u64),
                        crate::ids::ScenarioElementId::from_raw(b as u64),
                    ) {
                        crate::scenario::store::with_two_elements(to, from, |dst, src| {
                            dst.as_effect_mut().unwrap().copy_from(src.as_effect().unwrap());
                        });
                    }
                    return 0;
                }
                EE_SCENARIO_ROUND_POST_DIALOG
                | EE_SCENARIO_ROUND_MESSAGE_MOVE_TO
                | EE_SCENARIO_ROUND_MESSAGE_MOVE_TO_FACING => {
                    let mut copy =
                        crate::scenario::store::with_manager(mid, |mgr| mgr.messages.items[a as usize].clone_of())
                            .expect("live manager");
                    let r = (crate::host::game().ee_scenariocpp_round_op)(op, a, b, time, Some(&copy));
                    copy.destroy();
                    return r;
                }
                EE_SCENARIO_ROUND_MEDIA_UNLOAD => {
                    let entry = crate::scenario::store::with_manager(mid, |mgr| {
                        mgr.data.mUnitClassMedia.as_slice()[a as usize]
                    })
                    .expect("live manager");
                    return (crate::host::game().ee_scenariocpp_round_op)(
                        op,
                        entry.mPlayer as i64,
                        entry.mUnitClass as i64,
                        time,
                        None,
                    );
                }
                _ => {}
            }
        }
        if let Some(v) = round_list_op(mid, op, a, b, time)
            .or_else(|| record_round_op(mid, op))
            .or_else(|| message_round_op(mid, op, a))
        {
            return v;
        }
        if matches!(
            op,
            EE_SCENARIO_ROUND_MESSAGE_CINEMATIC | EE_SCENARIO_ROUND_MESSAGE_SCROLL | EE_SCENARIO_ROUND_MESSAGE_UNIT
        ) {
            let m = crate::scenario::store::with_manager(mid, |mgr| mgr.messages.items[a as usize].mFields)
                .expect("live manager");
            return match op {
                EE_SCENARIO_ROUND_MESSAGE_CINEMATIC => m.mIsCinematic as i64,
                EE_SCENARIO_ROUND_MESSAGE_SCROLL => m.mScrollSpeed as i64,
                // gWorld.GetUnit(mUnitID) != NULL
                _ => (unit_by_id(m.mUnitID as i64) != 0) as i64,
            };
        }
        if let Some(v) = crate::scenario::world_views::round(op, a) {
            return v;
        }
        crate::scenario::host_native::round(mid, op, a, b)
            .unwrap_or_else(|| (crate::host::game().ee_scenariocpp_round_op)(op, a, b, time, None))
    }

    /// A host write: the player record's members written in place (world_views.rs), the rest the host's.
    fn write(ctx: &mut crate::scenario::host::ScenarioHostTarget<'_>, op: u32, player: i32, args: [i64; 3]) {
        let [b, c, d] = args;
        if crate::scenario::world_views::write(op, player as i64, b, c) {
            return;
        }
        let hctx = ctx.host_mut();
        if crate::scenario::host_native::write(hctx, op, player, b, c, d) {
            return;
        }
        if (objeval::EE_SCENARIO_WRITE_OBJ_CLEAR..=objeval::EE_SCENARIO_WRITE_OBJ_TRUNCATE).contains(&op) {
            object_write(hctx.object, op, b);
            return;
        }
        (crate::host::game().ee_scenariocpp_host_write)(op, player, b, c, d)
    }

    /// Evaluate's change `op` (objeval.rs `EE_SCENARIO_WRITE_OBJ_*`) of the object `o`'s unit list.
    fn object_write(o: *mut c_void, op: u32, b: i64) {
        use crate::scenario::objeval::*;
        if op == EE_SCENARIO_WRITE_OBJ_COPY_PARENT {
            let parent = manager_list(en_ptr(EE_SCENARIO_EN_MANAGER, null(), 0), lists::EE_SCENARIO_LIST_OBJECTS)
                .get(b as usize)
                .and_then(|&id| crate::scenario::store::with_object(id, |obj| obj.mUnits.as_slice().to_vec()))
                .unwrap_or_default();
            with_object(o, |obj| obj.mUnits.assign(&parent));
            return;
        }
        with_object(o, |obj| {
            let units = &mut obj.mUnits;
            match op {
                EE_SCENARIO_WRITE_OBJ_CLEAR => units.clear(),
                EE_SCENARIO_WRITE_OBJ_ERASE => units.remove(b as usize),
                EE_SCENARIO_WRITE_OBJ_PUSH => units.push(b as u32 as u32),
                EE_SCENARIO_WRITE_OBJ_SHUFFLE => {
                    let mut empty = EeScenarioHostContext::default();
                    let mut h = host(&mut empty);
                    crate::scenario::condition::shuffle(&mut h, units.as_mut_slice());
                }
                _ => units.with(|v| v.truncate(b as usize)),
            }
        });
    }

    /// The object reads of the record (objeval.rs, placement.rs): a unit count and id of the context's object or of
    /// the manager's object `a`; else None.
    fn object_read(ctx: &crate::scenario::host::ScenarioHostTarget<'_>, op: u32, a: i32, b: i32) -> Option<i64> {
        use crate::scenario::objeval::{EE_SCENARIO_READ_OBJ_UNIT_AT, EE_SCENARIO_READ_OBJ_UNIT_COUNT};
        use crate::scenario::placement::{EE_SCENARIO_READ_OBJECT_UNIT_AT, EE_SCENARIO_READ_OBJECT_UNIT_COUNT};
        let indexed = |i: i32| {
            let m = en_ptr(EE_SCENARIO_EN_MANAGER, null(), 0);
            elem_ptr(
                crate::scenario::store::with_manager(mgr_id(m), |mgr| {
                    mgr.lists.list(lists::EE_SCENARIO_LIST_OBJECTS)[i as usize]
                })
                .expect("live manager"),
            )
        };
        let context = || ctx.host().object;
        Some(match op {
            EE_SCENARIO_READ_OBJ_UNIT_COUNT => with_object(context(), |o| o.mUnits.len() as i64),
            EE_SCENARIO_READ_OBJ_UNIT_AT => with_object(context(), |o| o.mUnits.as_slice()[a as usize] as u32 as i64),
            EE_SCENARIO_READ_OBJECT_UNIT_COUNT => with_object(indexed(a), |o| o.mUnits.len() as i64),
            EE_SCENARIO_READ_OBJECT_UNIT_AT => {
                with_object(indexed(a), |o| o.mUnits.as_slice()[b as usize] as u32 as i64)
            }
            _ => return None,
        })
    }

    /// A host read: the tech tree's are Rust's (tech_native.rs), the world's population limit its record's, the
    /// rest the C++'s.
    fn read(ctx: &mut crate::scenario::host::ScenarioHostTarget<'_>, op: u32, args: [i32; 4]) -> i64 {
        let [a, b, c, d] = args;
        if let Some(v) = crate::scenario::tech_native::read(op, a).or_else(|| object_read(ctx, op, a, b)) {
            return v;
        }
        if op == crate::scenario::host::EE_SCENARIO_READ_CAPTURE_SEED {
            // the capture's seed (-1 outside a capture)
            return if active() { seed() as i64 } else { -1 };
        }
        if op == crate::scenario::host::EE_SCENARIO_READ_WORLD_POPULATION_LIMIT {
            if let Some(limit) = crate::scenario::world_views::with_read(|t| {
                crate::world::view::WorldView::global(t).map(|w| w.player_population_limit())
            }) {
                return limit;
            }
        }
        let manager = || en_ptr(EE_SCENARIO_EN_MANAGER, null(), 0);
        let hctx = ctx.host_mut();
        crate::scenario::host_native::read(hctx, op, a, b, c, d, &unit_by_id, &manager)
            .unwrap_or_else(|| (crate::host::game().ee_scenariocpp_host_read)(op, a, b, c, d))
    }

    /// A text host op: the player count is the world's record's (`gWorld.mNumPlayers`), the rest the host's.
    #[allow(clippy::too_many_arguments)]
    fn text_op(
        ctx: &mut EeScenarioTextContext,
        op: u32,
        slot: u32,
        value: i32,
        element: *mut c_void,
        text: &std::ffi::CStr,
        text2: &std::ffi::CStr,
        out: &mut Vec<u8>,
    ) -> i64 {
        let get = op == text::EE_SCENARIO_TEXT_OP_GET;
        if op == text::EE_SCENARIO_TEXT_OP_PLAYERS {
            return crate::scenario::world_views::with_read(|t| {
                crate::world::view::WorldView::global(t).map_or(0, |w| w.num_players())
            }) as i64;
        }
        if slot == text::EE_SCENARIO_TEXT_CHAT && (get || op == text::EE_SCENARIO_TEXT_OP_SET) {
            crate::scenario::store::with_condition_mut(elem_id(element), |c| {
                if get {
                    out.extend_from_slice(&c.mChatText.bytes_vec());
                } else {
                    c.mChatText.assign_bytes(text.to_bytes());
                }
            });
            return 1;
        }
        if get || op == text::EE_SCENARIO_TEXT_OP_SET {
            crate::scenario::store::with_effect_mut(elem_id(element), |e| {
                let s = match slot {
                    text::EE_SCENARIO_TEXT_MESSAGE => &mut e.mMessage,
                    text::EE_SCENARIO_TEXT_NEW_NAME => &mut e.mNewName,
                    _ => &mut e.mDescription,
                };
                if get {
                    out.extend_from_slice(&s.bytes_vec());
                } else {
                    s.assign_bytes(text.to_bytes());
                }
            });
            return 1;
        }
        if op == text::EE_SCENARIO_TEXT_OP_CLEAR_ERRORS {
            crate::scenario::store::with_manager_mut(mgr_id(ctx.manager), |mgr| mgr.data.mImportErrors.clear());
            return 0;
        }
        if op == text::EE_SCENARIO_TEXT_OP_MEDIA || op == text::EE_SCENARIO_TEXT_OP_SET_MEDIA {
            crate::scenario::store::with_manager_mut(mgr_id(ctx.manager), |mgr| {
                let sec = mgr.media_strings.section(slot as usize);
                if op == text::EE_SCENARIO_TEXT_OP_MEDIA {
                    out.extend_from_slice(&sec.bytes_vec());
                } else {
                    sec.assign_bytes(text.to_bytes());
                }
            });
            return 1;
        }
        let ok = (crate::host::game().ee_scenariocpp_text_op)(ctx.file as usize as u64, op, value, text, text2, out);
        if op == text::EE_SCENARIO_TEXT_OP_ERROR_PUSH {
            crate::scenario::store::with_manager_mut(mgr_id(ctx.manager), |mgr| mgr.data.mImportErrors.push(out));
            return 0;
        }
        i64::from(ok)
    }

    fn host_object(index: i32) -> Option<crate::scenario::fields::EeScenarioObjectFields> {
        let m = en_ptr(EE_SCENARIO_EN_MANAGER, null(), 0);
        let id = opt_mgr_id(m).and_then(|mid| {
            crate::scenario::store::with_manager(mid, |mgr| {
                mgr.lists.list(lists::EE_SCENARIO_LIST_OBJECTS).get(index as u32 as usize).copied()
            })
            .flatten()
        })?;
        crate::scenario::store::with_object(id, |o| o.mFields)
    }

    /// The host table over `ctx`.
    fn table(ctx: crate::scenario::host::ScenarioHostTarget<'_>) -> EeScenarioHost<'_> {
        EeScenarioHost {
            ctx,
            read,
            players: (crate::host::game().ee_scenariocpp_host_players),
            write,
            tiles: (crate::host::game().ee_scenariocpp_host_tiles),
            world,
            object: host_object,
        }
    }

    /// The host table over `ctx`.
    fn host(ctx: &mut EeScenarioHostContext) -> EeScenarioHost<'_> {
        table(crate::scenario::host::ScenarioHostTarget::Host(ctx))
    }

    /// One effect run's call `op` (world_route.rs EE_SCENARIO_WORLD_RUN_*) on the host's run, argument `a`.
    fn run_op(h: &mut EeScenarioHost<'_>, op: u32, a: i64) -> i64 {
        let args = [a, 0, 0, 0, 0, 0];
        let unit = |id: i64| en(EE_SCENARIO_EN_UNIT_BY_ID, std::ptr::null_mut(), id) as u64;
        let manager = || en_ptr(EE_SCENARIO_EN_MANAGER, std::ptr::null_mut(), 0);
        if let Some(value) = crate::scenario::host_native::world(&mut h.ctx, op, &args, &unit, &manager) {
            return value;
        }
        (crate::host::game().ee_scenariocpp_host_world)(h.ctx.run_mut().expect("effect run"), op, &args)
    }

    /// `f` over a new effect run of effect `e` (the C++'s EESMEffectRun, the original's locals) and its host table;
    /// the run is freed after.
    fn with_run(e: *mut c_void, f: impl FnOnce(&mut EeScenarioHost<'_>)) {
        let mut run = crate::scenario::run_state::EeScenarioRun::new(e);
        let mut h = table(crate::scenario::host::ScenarioHostTarget::Run(&mut run));
        f(&mut h);
    }

    #[allow(clippy::too_many_arguments)]
    fn with_target_stream<'a, R>(
        file: *mut c_void,
        target: StreamTarget<'a>,
        trigger: *mut c_void,
        manager: *mut c_void,
        major: u32,
        minor: u32,
        io: fn(&mut EeScenarioStreamContext<'_>, u32, u32, u32, crate::scenario::stream::StreamArg<'_>) -> i32,
        f: impl FnOnce(&mut EeScenarioStream<'_>) -> R,
    ) -> R {
        let mut ctx = EeScenarioStreamContext { file, target, trigger, manager, major, minor };
        let mut call = |op: u32, slot: u32, index: u32, value: crate::scenario::stream::StreamArg<'_>| {
            io(&mut ctx, op, slot, index, value)
        };
        let mut table = EeScenarioStream { io: &mut call };
        f(&mut table)
    }

    fn with_element_stream<R>(
        file: *mut c_void,
        element: crate::ids::ScenarioElementId,
        trigger: *mut c_void,
        io: fn(&mut EeScenarioStreamContext<'_>, u32, u32, u32, crate::scenario::stream::StreamArg<'_>) -> i32,
        f: impl FnOnce(&mut EeScenarioStream<'_>) -> R,
    ) -> R {
        with_target_stream(file, StreamTarget::Element(element), trigger, null(), 0, 0, io, f)
    }

    /// A stream operation whose id list is an object's or effect's Rust array (`EeScenarioObjectUnits`), else
    /// [`stream_io`]'s.
    fn units_stream_io(
        ctx: &mut EeScenarioStreamContext<'_>,
        op: u32,
        slot: u32,
        index: u32,
        value: crate::scenario::stream::StreamArg<'_>,
    ) -> i32 {
        use crate::scenario::stream::*;
        if (EE_SCENARIO_IO_LIST_CLEAR..=EE_SCENARIO_IO_LIST_AT).contains(&op) {
            if let StreamTarget::Element(id) = ctx.target {
                crate::scenario::store::with_element_mut(id, |elem| {
                    if let Some(units) = elem.id_list_mut() {
                        match (op, value) {
                            (EE_SCENARIO_IO_LIST_CLEAR, _) => units.clear(),
                            (EE_SCENARIO_IO_LIST_PUSH, StreamArg::U32(v)) => units.push(v),
                            (EE_SCENARIO_IO_LIST_COUNT, StreamArg::U32Ref(v)) => *v = units.len() as u32,
                            (_, StreamArg::U32Ref(v)) => *v = units.as_slice()[index as usize],
                            _ => {}
                        }
                    }
                });
            }
            return 0;
        }
        stream_io(ctx, op, slot, index, value)
    }

    /// The list host over `manager` (`names` the name list out, `None` for none).
    fn with_lists<R>(
        manager: *mut c_void,
        names: Option<&mut EeScenarioNames>,
        f: impl FnOnce(&EeScenarioListHost<'_>) -> R,
    ) -> R {
        let host = EeScenarioListHost { manager: mgr_id(manager), names: std::cell::RefCell::new(names), op: list_op };
        f(&host)
    }

    /// A list operation: an element's numbers are the element itself (no vtable: its record is its first base), the
    /// rest the C++'s.
    fn list_op(
        mid: crate::ids::ScenarioManagerId,
        out_names: &std::cell::RefCell<Option<&mut EeScenarioNames>>,
        op: u32,
        list: u32,
        index: usize,
        element_h: usize,
        text: Option<&std::ffi::CStr>,
    ) -> *mut c_void {
        use crate::scenario::lists::*;
        let element: *mut c_void = core::ptr::with_exposed_provenance_mut(element_h);
        if op == EE_SCENARIO_LIST_OP_FIELDS {
            return element;
        }
        if op <= EE_SCENARIO_LIST_OP_PUSH {
            return crate::scenario::store::with_manager_mut(mid, |mgr| {
                let l = mgr.lists.list_mut(list);
                match op {
                    EE_SCENARIO_LIST_OP_COUNT => core::ptr::with_exposed_provenance_mut(l.len()),
                    EE_SCENARIO_LIST_OP_AT => l.get(index).map_or(std::ptr::null_mut(), |&id| elem_ptr(id)),
                    EE_SCENARIO_LIST_OP_SET => {
                        l[index] = elem_id(element);
                        std::ptr::null_mut()
                    }
                    EE_SCENARIO_LIST_OP_INSERT => {
                        l.insert(index, elem_id(element));
                        std::ptr::null_mut()
                    }
                    EE_SCENARIO_LIST_OP_ERASE => {
                        let _ = l.remove(index);
                        std::ptr::null_mut()
                    }
                    _ => {
                        l.push(elem_id(element));
                        std::ptr::null_mut()
                    }
                }
            })
            .unwrap_or(std::ptr::null_mut());
        }
        if op == EE_SCENARIO_LIST_OP_OUT_NAME {
            let bytes = text.map_or(&[][..], std::ffi::CStr::to_bytes);
            if let Some(out) = out_names.borrow_mut().as_deref_mut() {
                out.push(bytes.to_vec());
            }
            return std::ptr::null_mut();
        }
        if op == EE_SCENARIO_LIST_OP_MEDIA_KEEP {
            let media =
                crate::scenario::manager::EeScenarioUnitClassMedia { mPlayer: list as i32, mUnitClass: index as i32 };
            crate::scenario::store::with_manager_mut(mid, |mgr| mgr.data.mUnitClassMedia.push(media));
            return std::ptr::null_mut();
        }
        if op == EE_SCENARIO_LIST_OP_ANCHOR {
            ee_scenario_en_area_set_anchor(element, list as i32, index as isize as i32);
            return std::ptr::null_mut();
        }
        if (EE_SCENARIO_LIST_OP_CREATE..=EE_SCENARIO_LIST_OP_SET_ID).contains(&op) && elements::is_record(list) {
            match op {
                EE_SCENARIO_LIST_OP_CREATE => {
                    return crate::scenario::store::new_element(list).map_or(std::ptr::null_mut(), elem_ptr)
                }
                EE_SCENARIO_LIST_OP_COPY => {
                    let src_id = crate::scenario::store::with_manager(mid, |mgr| mgr.lists.list(list)[index])
                        .expect("live manager");
                    record_copy(list, element, elem_ptr(src_id));
                }
                EE_SCENARIO_LIST_OP_DESTROY => {
                    if let Some(id) = crate::ids::ScenarioElementId::from_raw(element_h as u64) {
                        crate::scenario::store::remove_element(id);
                    }
                }
                EE_SCENARIO_LIST_OP_SET_NAME if list == EE_SCENARIO_LIST_OBJECTS => {
                    let bytes = text.map_or(&[][..], std::ffi::CStr::to_bytes);
                    let mut name = crate::units::player_objects::UWideStringHandle::from_bytes(bytes);
                    ee_scenario_en_object_set_name(element, &name.as_obj());
                    elements::free_wide(&mut name);
                }
                EE_SCENARIO_LIST_OP_SET_NAME => {
                    let bytes = text.map_or(&[][..], std::ffi::CStr::to_bytes);
                    crate::scenario::store::set_element_name_bytes(elem_id(element), bytes);
                }
                EE_SCENARIO_LIST_OP_ID => {
                    return core::ptr::with_exposed_provenance_mut(
                        crate::scenario::store::element_id(elem_id(element)).unwrap_or(0) as usize,
                    )
                }
                EE_SCENARIO_LIST_OP_SET_ID => crate::scenario::store::set_element_id(elem_id(element), index as u32),
                _ => {}
            }
            return std::ptr::null_mut();
        }
        (crate::host::game().ee_scenariocpp_list_op)(op, list, index)
    }

    /// `to->Copy(*from)` of two elements of the Rust record kind `kind`.
    fn record_copy(kind: u32, to: *mut c_void, from: *mut c_void) {
        match kind {
            lists::EE_SCENARIO_LIST_AREAS => ee_scenario_en_area_copy(to, from),
            lists::EE_SCENARIO_LIST_OBJECTS => ee_scenario_en_object_copy(to, from),
            lists::EE_SCENARIO_LIST_TRIGGERS => {
                trigger_members::ee_scenario_trigger_member(
                    to,
                    trigger_members::EE_SCENARIO_TRM_COPY,
                    0,
                    from as usize as i64,
                    0,
                    0,
                );
            }
            lists::EE_SCENARIO_LIST_EFFECTS | lists::EE_SCENARIO_LIST_PENDING => {
                crate::scenario::store::with_two_elements(elem_id(to), elem_id(from), |dst, src| {
                    dst.as_effect_mut().unwrap().copy_from(src.as_effect().unwrap());
                });
            }
            _ => ee_scenario_en_condition_copy(to, from),
        }
    }

    /// `element->Load` (or `Save`) of an element of the Rust record kind `kind` on the stream context `ctx`'s file
    /// and version.
    fn record_io(kind: u32, element: *mut c_void, ctx: &EeScenarioStreamContext<'_>, save: bool) -> i32 {
        match kind {
            lists::EE_SCENARIO_LIST_AREAS => ee_scenario_en_area_io(element, ctx.file, save),
            lists::EE_SCENARIO_LIST_OBJECTS => ee_scenario_en_object_io(element, ctx.file, ctx.major, ctx.minor, save),
            lists::EE_SCENARIO_LIST_EFFECTS | lists::EE_SCENARIO_LIST_PENDING => {
                ee_scenario_en_effect_io(element, ctx.file, ctx.major, ctx.minor, save)
            }
            lists::EE_SCENARIO_LIST_TRIGGERS => ee_scenario_en_trigger_io(element, ctx.file, save),
            _ => ee_scenario_en_condition_io(element, ctx.file, save),
        }
    }

    /// A stream operation on the elements of the Rust record kinds (elements.rs) and on the strings, else None.
    fn record_stream_io(
        c: &mut EeScenarioStreamContext<'_>,
        op: u32,
        slot: u32,
        index: u32,
        value: crate::scenario::stream::StreamArg<'_>,
    ) -> Option<i32> {
        use crate::scenario::ids::EE_SCENARIO_SM_CONDITION_OBJECT;
        use crate::scenario::manager_compose::*;
        use crate::scenario::stream::*;
        use crate::units::player_objects::UWideStringHandle;
        use ee_base::fs::CppFile;
        use ee_base::ustring::{uwstring_load, uwstring_save};
        match (op, value) {
            (EE_SCENARIO_IO_LOAD_STRING | EE_SCENARIO_IO_SAVE_STRING, _) => {
                let mut file = CppFile(c.file);
                let io_str = |s: &mut UWideStringHandle, file: &mut CppFile| {
                    if op == EE_SCENARIO_IO_LOAD_STRING {
                        s.with_record_mut(|r| uwstring_load(r, file)).unwrap_or(0)
                    } else {
                        s.with_record(|r| uwstring_save(r, file)).unwrap_or(0)
                    }
                };
                return Some(match &mut c.target {
                    StreamTarget::Element(id) => crate::scenario::store::with_element_mut(*id, |elem| {
                        elem.string_mut(slot).map_or(0, |s| io_str(s, &mut file))
                    })
                    .unwrap_or(0),
                    StreamTarget::ManagerStrings(mid) => crate::scenario::store::with_manager_mut(*mid, |mgr| {
                        let s = if slot == 0 { &mut mgr.data.mExportFileName } else { &mut mgr.data.mLastChatText };
                        io_str(s, &mut file)
                    })
                    .unwrap_or(0),
                    StreamTarget::ManagerMedia(mid) => crate::scenario::store::with_manager_mut(*mid, |mgr| {
                        io_str(mgr.media_strings.section(slot as usize), &mut file)
                    })
                    .unwrap_or(0),
                    StreamTarget::ManagerMessage(mid, msg_idx) => {
                        let msg_idx = *msg_idx;
                        crate::scenario::store::with_manager_mut(*mid, |mgr| {
                            let msg = &mut mgr.messages.as_mut_slice()[msg_idx];
                            let s = if slot == 0 { &mut msg.mText } else { &mut msg.mSound };
                            io_str(s, &mut file)
                        })
                        .unwrap_or(0)
                    }
                    StreamTarget::Media(media) => io_str(media.string(slot as usize), &mut file),
                });
            }
            (EE_SCENARIO_IO_MESSAGES_COUNT, StreamArg::U32Ref(v)) => {
                *v = crate::scenario::store::with_manager(mgr_id(c.manager), |mgr| mgr.messages.len() as u32)
                    .unwrap_or(0);
                return Some(0);
            }
            (EE_SCENARIO_IO_MESSAGES_RESIZE, StreamArg::U32(v)) => {
                crate::scenario::store::with_manager_mut(mgr_id(c.manager), |mgr| mgr.messages.resize(v as usize));
                return Some(0);
            }
            (EE_SCENARIO_IO_MESSAGE_LOAD | EE_SCENARIO_IO_MESSAGE_SAVE, _) => {
                let save = op == EE_SCENARIO_IO_MESSAGE_SAVE;
                return Some(manager_message_io(mgr_id(c.manager), index as usize, c.file, (c.major, c.minor), save));
            }
            (EE_SCENARIO_IO_TRIGGER, StreamArg::PtrRef(v)) => {
                *v = c.trigger;
                return Some(0);
            }
            (EE_SCENARIO_IO_CONDITION_OBJECT_ZERO, StreamArg::Ptr(v)) => {
                let is_zero = opt_elem_id(v)
                    .and_then(|id| {
                        crate::scenario::store::with_condition(id, |cond| {
                            cond.mFields.mType == EE_SCENARIO_SM_CONDITION_OBJECT as u32
                                && cond.mFields.mObjectIndex == 0
                        })
                    })
                    .unwrap_or(false);
                return Some(is_zero as i32);
            }
            (op, value) => {
                if !elements::is_record(slot) {
                    return None;
                }
                match (op, value) {
                    (EE_SCENARIO_IO_ELEMENT_NEW, StreamArg::PtrRef(v)) => {
                        *v = crate::scenario::store::new_element(slot).map_or(null(), elem_ptr);
                    }
                    (EE_SCENARIO_IO_ELEMENT_READ, StreamArg::Ptr(v)) => return Some(record_io(slot, v, c, false)),
                    (EE_SCENARIO_IO_ELEMENT_FREE, StreamArg::Ptr(v)) => {
                        if let Some(id) = opt_elem_id(v) {
                            crate::scenario::store::remove_element(id);
                        }
                    }
                    (EE_SCENARIO_IO_ELEMENT_SAVE, _) => {
                        let e = crate::scenario::store::with_manager(mgr_id(c.manager), |mgr| {
                            elem_ptr(mgr.lists.list(slot)[index as usize])
                        })
                        .expect("live manager");
                        return Some(record_io(slot, e, c, true));
                    }
                    _ => return None,
                }
            }
        }
        Some(0)
    }

    /// `EE_SCENARIO_ROUND_DELETE_*` of a Rust record kind: every element of the manager `m`'s list freed, the list
    /// emptied; else None.
    fn record_round_op(mid: crate::ids::ScenarioManagerId, op: u32) -> Option<i64> {
        use crate::scenario::manager_compose::{EE_SCENARIO_ROUND_DELETE_PENDING, EE_SCENARIO_ROUND_DELETE_TRIGGERS};
        if !(EE_SCENARIO_ROUND_DELETE_TRIGGERS..=EE_SCENARIO_ROUND_DELETE_PENDING).contains(&op) {
            return None;
        }
        let kind = op - EE_SCENARIO_ROUND_DELETE_TRIGGERS;
        if !elements::is_record(kind) {
            return None;
        }
        let ids = crate::scenario::store::with_manager_mut(mid, |mgr| std::mem::take(mgr.lists.list_mut(kind)))
            .unwrap_or_default();
        for id in ids {
            crate::scenario::store::remove_element(id);
        }
        Some(0)
    }

    /// The capture's reads of the Rust record elements (sm_capture_game.rs), else None: an element's save into the
    /// memory file `a`, a condition's chat text.
    pub fn record_capture(op: u32, p: u64, a: i64, b: i64) -> Option<i64> {
        use crate::scenario::sm_capture::*;
        let e = core::ptr::with_exposed_provenance_mut(p as usize);
        Some(match op {
            EE_SCENARIO_CAP_SAVE_CONDITION => {
                ee_scenario_en_condition_io(e, core::ptr::with_exposed_provenance_mut(a as usize), true) as i64
            }
            EE_SCENARIO_CAP_SAVE_AREA => {
                ee_scenario_en_area_io(e, core::ptr::with_exposed_provenance_mut(a as usize), true) as i64
            }
            EE_SCENARIO_CAP_LAST_CHAT => {
                crate::scenario::store::with_manager(mgr_id(e), |mgr| mgr.data.mLastChatText.string() as i64)
                    .unwrap_or(0)
            }
            EE_SCENARIO_CAP_SAVE_TRIGGER => {
                ee_scenario_en_trigger_io(e, core::ptr::with_exposed_provenance_mut(a as usize), true) as i64
            }
            EE_SCENARIO_CAP_TRIGGER_CONDITIONS => {
                crate::scenario::store::with_trigger(elem_id(e), |t| t.mConditions.items.len() as i64).unwrap_or(0)
            }
            EE_SCENARIO_CAP_TRIGGER_EFFECTS => {
                crate::scenario::store::with_trigger(elem_id(e), |t| t.mEffects.items.len() as i64).unwrap_or(0)
            }
            EE_SCENARIO_CAP_SAVE_EFFECT => {
                let (major, minor) = ((b >> 32) as u32, b as u32 as u32);
                ee_scenario_en_effect_io(e, core::ptr::with_exposed_provenance_mut(a as usize), major, minor, true)
                    as i64
            }
            EE_SCENARIO_CAP_SAVE_OBJECT => {
                let (major, minor) = ((b >> 32) as u32, b as u32 as u32);
                ee_scenario_en_object_io(e, core::ptr::with_exposed_provenance_mut(a as usize), major, minor, true)
                    as i64
            }
            EE_SCENARIO_CAP_OBJECT_UNITS => with_object(e, |o| o.mUnits.len() as i64),
            EE_SCENARIO_CAP_OBJECT_UNIT => with_object(e, |o| o.mUnits.as_slice()[a as usize] as u32 as i64),
            EE_SCENARIO_CAP_CONDITION_CHAT => {
                crate::scenario::store::with_condition(elem_id(e), |c| c.mChatText.string() as i64).unwrap_or(0)
            }
            _ => return None,
        })
    }

    /// The round's operations on the manager `m`'s dialog messages, else None.
    fn message_round_op(mid: crate::ids::ScenarioManagerId, op: u32, a: i64) -> Option<i64> {
        use crate::scenario::cinematic::{EE_SCENARIO_ROUND_MESSAGE_ERASE, EE_SCENARIO_ROUND_MESSAGE_VOICED};
        use crate::scenario::round::EE_SCENARIO_ROUND_MESSAGE_COUNT;
        if !matches!(
            op,
            EE_SCENARIO_ROUND_MESSAGE_COUNT | EE_SCENARIO_ROUND_MESSAGE_ERASE | EE_SCENARIO_ROUND_MESSAGE_VOICED
        ) {
            return None;
        }
        crate::scenario::store::with_manager_mut(mid, |mgr| match op {
            EE_SCENARIO_ROUND_MESSAGE_COUNT => mgr.messages.len() as i64,
            EE_SCENARIO_ROUND_MESSAGE_ERASE => {
                mgr.messages.erase(a as usize);
                0
            }
            EE_SCENARIO_ROUND_MESSAGE_VOICED => {
                !mgr.messages.as_mut_slice()[a as usize].mSound.bytes_vec().is_empty() as i64
            }
            _ => unreachable!(),
        })
    }

    /// A round operation on the manager `mid`'s element lists (Rust's), else None.
    fn round_list_op(mid: crate::ids::ScenarioManagerId, op: u32, a: i64, b: i64, time: f32) -> Option<i64> {
        use crate::scenario::cinematic::{
            EE_SCENARIO_ROUND_OBJECT_COUNT, EE_SCENARIO_ROUND_OBJECT_REPLACE, EE_SCENARIO_ROUND_PENDING_COUNT,
            EE_SCENARIO_ROUND_PENDING_EXECUTE, EE_SCENARIO_ROUND_PENDING_EXISTS, EE_SCENARIO_ROUND_TRIGGER_FIELDS,
        };
        use crate::scenario::lists::{
            EE_SCENARIO_LIST_EFFECTS, EE_SCENARIO_LIST_OBJECTS, EE_SCENARIO_LIST_PENDING, EE_SCENARIO_LIST_TRIGGERS,
        };
        use crate::scenario::manager_compose::{
            EE_SCENARIO_ROUND_EFFECTS, EE_SCENARIO_ROUND_EFFECT_AT, EE_SCENARIO_ROUND_PENDING_PUSH,
        };
        use crate::scenario::round::{
            EE_SCENARIO_ROUND_EFFECT_EXISTS, EE_SCENARIO_ROUND_EVALUATE_TRIGGER, EE_SCENARIO_ROUND_EXECUTE,
            EE_SCENARIO_ROUND_TRIGGER_COUNT,
        };
        let at = |list: u32| {
            crate::scenario::store::with_manager(mid, |mgr| {
                mgr.lists.list(list).get(a as usize).map_or(std::ptr::null_mut(), |&id| elem_ptr(id))
            })
            .unwrap_or(std::ptr::null_mut())
        };
        let len =
            |list: u32| crate::scenario::store::with_manager(mid, |mgr| mgr.lists.list(list).len() as i64).unwrap_or(0);
        Some(match op {
            EE_SCENARIO_ROUND_TRIGGER_COUNT => len(EE_SCENARIO_LIST_TRIGGERS),
            EE_SCENARIO_ROUND_TRIGGER_FIELDS => at(EE_SCENARIO_LIST_TRIGGERS) as usize as i64,
            EE_SCENARIO_ROUND_EVALUATE_TRIGGER => {
                ee_scenario_en_trigger_evaluate(at(EE_SCENARIO_LIST_TRIGGERS), time);
                0
            }
            EE_SCENARIO_ROUND_EFFECTS => len(EE_SCENARIO_LIST_EFFECTS),
            EE_SCENARIO_ROUND_EFFECT_AT => at(EE_SCENARIO_LIST_EFFECTS) as usize as i64,
            EE_SCENARIO_ROUND_EFFECT_EXISTS => !at(EE_SCENARIO_LIST_EFFECTS).is_null() as i64,
            EE_SCENARIO_ROUND_EXECUTE => {
                ee_scenario_en_effect_execute(at(EE_SCENARIO_LIST_EFFECTS), b != 0);
                0
            }
            EE_SCENARIO_ROUND_PENDING_PUSH => {
                if let Some(id) = crate::ids::ScenarioElementId::from_raw(a as u64) {
                    crate::scenario::store::with_manager_mut(mid, |mgr| {
                        mgr.lists.list_mut(EE_SCENARIO_LIST_PENDING).push(id);
                    });
                }
                0
            }
            EE_SCENARIO_ROUND_PENDING_COUNT => len(EE_SCENARIO_LIST_PENDING),
            EE_SCENARIO_ROUND_PENDING_EXISTS => !at(EE_SCENARIO_LIST_PENDING).is_null() as i64,
            EE_SCENARIO_ROUND_PENDING_EXECUTE => {
                ee_scenario_en_effect_execute(at(EE_SCENARIO_LIST_PENDING), false);
                0
            }
            EE_SCENARIO_ROUND_OBJECT_COUNT => len(EE_SCENARIO_LIST_OBJECTS),
            EE_SCENARIO_ROUND_OBJECT_REPLACE => {
                ee_scenario_en_object_replace_unit(at(EE_SCENARIO_LIST_OBJECTS), (b >> 32) as i32, b as i32 as i32);
                0
            }
            _ => return None,
        })
    }

    /// A stream operation: the manager's lists are Rust's (an element kept, a list's count), the rest the C++'s.
    fn stream_io(
        ctx: &mut EeScenarioStreamContext<'_>,
        op: u32,
        slot: u32,
        index: u32,
        value: crate::scenario::stream::StreamArg<'_>,
    ) -> i32 {
        use crate::scenario::manager_compose::{EE_SCENARIO_IO_ELEMENT_KEEP, EE_SCENARIO_IO_LOADING_SCENARIO};
        use crate::scenario::stream::*;
        if op == EE_SCENARIO_IO_ELEMENT_KEEP || op == EE_SCENARIO_IO_ELEMENT_COUNT {
            crate::scenario::store::with_manager_mut(mgr_id(ctx.manager), |mgr| {
                let l = mgr.lists.list_mut(slot);
                match (op, value) {
                    (EE_SCENARIO_IO_ELEMENT_KEEP, StreamArg::Ptr(v)) => {
                        if let Some(id) = opt_elem_id(v) {
                            l.push(id);
                        }
                    }
                    (_, StreamArg::U32Ref(v)) => *v = l.len() as u32,
                    _ => {}
                }
            });
            return 0;
        }
        if op == EE_SCENARIO_IO_MEDIA || op == EE_SCENARIO_IO_MEDIA_SAVE {
            let save = op == EE_SCENARIO_IO_MEDIA_SAVE;
            return with_target_stream(
                ctx.file,
                StreamTarget::ManagerMedia(mgr_id(ctx.manager)),
                null(),
                null(),
                0,
                0,
                stream_io,
                |t| save::strings(t, 7, save),
            );
        }
        let io = match (op, value) {
            (EE_SCENARIO_IO_READ_ULONG, StreamArg::U32Ref(v)) => EeScenarioStreamIo::ReadU32(v),
            (EE_SCENARIO_IO_READ_LONG, StreamArg::I32Ref(v)) => EeScenarioStreamIo::ReadI32(v),
            (EE_SCENARIO_IO_READ_FLOAT, StreamArg::F32Ref(v)) => EeScenarioStreamIo::ReadF32(v),
            (EE_SCENARIO_IO_READ_BOOL, StreamArg::BoolRef(v)) => EeScenarioStreamIo::ReadBool(v),
            (EE_SCENARIO_IO_WRITE_ULONG, StreamArg::U32(v)) => EeScenarioStreamIo::WriteU32(v),
            (EE_SCENARIO_IO_WRITE_LONG, StreamArg::I32(v)) => EeScenarioStreamIo::WriteI32(v),
            (EE_SCENARIO_IO_WRITE_FLOAT, StreamArg::F32(v)) => EeScenarioStreamIo::WriteF32(v),
            (EE_SCENARIO_IO_WRITE_BOOL, StreamArg::Bool(v)) => EeScenarioStreamIo::WriteBool(v),
            (EE_SCENARIO_IO_LOADING_SCENARIO, _) => EeScenarioStreamIo::LoadingScenario,
            (op, value) => return record_stream_io(ctx, op, slot, index, value).unwrap_or(0),
        };
        (crate::host::game().ee_scenariocpp_stream_io)(ctx.file as usize as u64, io)
    }

    /// The round host over `manager` (`EESMRoundHost`).
    fn round_host(manager: *mut c_void) -> EeScenarioRoundHost {
        EeScenarioRoundHost { manager: mgr_id(manager), op: round_op }
    }

    fn null() -> *mut c_void {
        std::ptr::null_mut()
    }

    // SAFETY (every entry below): the C++ member passes its live `this` and its arguments as its own declaration
    // names them, on the thread that owns the object; no Rust reference lives across a call back into the C++.

    // --------------------------------------------------------------------------------------- the condition
    /// `EESMCondition::Evaluate` (with the SMCE record).
    pub fn ee_scenario_en_condition_evaluate(c: *mut c_void) -> bool {
        let mut run = || {
            let mut ctx = EeScenarioHostContext { condition: c, ..Default::default() };
            let mut h = host(&mut ctx);
            let cond = crate::scenario::store::with_condition(elem_id(c), |cond| {
                crate::scenario::condition::EeScenarioCondition::from(&cond.mFields)
            })
            .expect("live condition");
            crate::scenario::condition::evaluate(&mut h, &cond)
        };
        captured(active(), &mut seed, &mut run, &mut |r, s| cap::ee_scenario_cap_condition(c, r, s))
    }

    /// `EESMCondition::Load` / `Save`.
    pub fn ee_scenario_en_condition_io(c: *mut c_void, file: *mut c_void, save: bool) -> i32 {
        let cid = elem_id(c);
        let mut f = crate::scenario::store::with_condition(cid, |r| r.mFields).expect("live condition");
        let r = with_element_stream(file, cid, null(), stream_io, |t| {
            if save {
                save::condition_save(t, &f)
            } else {
                save::condition_load(t, &mut f)
            }
        });
        if !save {
            crate::scenario::store::with_condition_mut(cid, |r| r.mFields = f);
        }
        r
    }

    /// `EESMCondition::Copy`: the name, text and chat text, then every number.
    pub fn ee_scenario_en_condition_copy(c: *mut c_void, from: *mut c_void) {
        crate::scenario::store::with_two_elements(elem_id(c), elem_id(from), |dst, src| {
            let (to, src) = (dst.as_condition_mut().unwrap(), src.as_condition().unwrap());
            elements::assign_wide(&mut to.mName, &src.mName);
            elements::assign_wide(&mut to.mText, &src.mText);
            elements::assign_wide(&mut to.mChatText, &src.mChatText);
            to.mFields = src.mFields;
        });
    }

    // ------------------------------------------------------------------------------------------ the object
    /// Run `f` on the live object `o` in [`crate::scenario::store::ScenarioStore`].
    fn with_object<R>(o: *mut c_void, f: impl FnOnce(&mut EESMObject) -> R) -> R {
        crate::scenario::store::with_object_mut(elem_id(o), f).expect("live object")
    }

    /// `EESMObject::Evaluate` (with the SMOB record).
    pub fn ee_scenario_en_object_evaluate(o: *mut c_void, include_dead: bool) -> bool {
        let run = || {
            let mut ctx = EeScenarioHostContext { object: o, ..Default::default() };
            let mut t = crate::scenario::objeval::ObjectTable { host: host(&mut ctx), object: elem_id(o) };
            crate::scenario::objeval::evaluate(&mut t, include_dead)
        };
        if !active() {
            return run();
        }
        let before = cap::ee_scenario_cap_object_begin(o);
        let r = run();
        cap::ee_scenario_cap_object_end(o, include_dead, r, &before);
        r
    }

    /// `EESMObject::PickUnitType`.
    pub fn ee_scenario_en_object_pick_unit_type(o: *mut c_void) -> i32 {
        let mut ctx = EeScenarioHostContext::default();
        let mut h = host(&mut ctx);
        let filter = with_object(o, |obj| crate::scenario::object::EeScenarioObjectFilter::from(&obj.mFields));
        crate::scenario::object::pick_unit_type(&mut h, &filter) as i32
    }

    /// `EESMObject::GetUnitAttribute` (0 for no unit).
    pub fn ee_scenario_en_unit_attribute(attribute: u32, percent: bool, unit: *mut c_void) -> i32 {
        if unit.is_null() {
            return 0;
        }
        let mut ctx = EeScenarioHostContext { unit, ..Default::default() };
        let mut h = host(&mut ctx);
        crate::scenario::attribute::unit_attribute(&mut h, attribute as u32, percent) as i32
    }

    /// `EESMObject::FindPlacement` (with the SMFP record; a retry is the whole call again without the random try).
    pub fn ee_scenario_en_find_placement(
        o: *mut c_void,
        unit_type: u32,
        x: &mut f32,
        y: &mut f32,
        try_random: bool,
    ) -> bool {
        let mut location = [*x, *y];
        let r = if !active() {
            find_placement_uncaptured(o, unit_type, &mut location, try_random)
        } else {
            let s = seed();
            let r = find_placement_uncaptured(o, unit_type, &mut location, try_random);
            let (px, py) = if r { (location[0], location[1]) } else { (0.0, 0.0) };
            cap::ee_scenario_cap_placement(o, unit_type, try_random, r, px, py, s);
            r
        };
        *x = location[0];
        *y = location[1];
        r
    }

    fn find_placement_uncaptured(o: *mut c_void, unit_type: u32, location: &mut [f32; 2], random: bool) -> bool {
        let obj_fields = with_object(o, |obj| obj.mFields);
        let area = en_ptr(EE_SCENARIO_EN_AREA_AT, null(), obj_fields.mArea as i64);
        let record = (!area.is_null()).then(|| with_area_fields(area, |f| f.record()));
        let mut ctx = EeScenarioHostContext::default();
        let mut h = host(&mut ctx);
        let result =
            placement::find_placement(&mut h, &obj_fields, record.as_ref(), unit_type as u32, random, location);
        if result == placement::EE_SCENARIO_PLACEMENT_RETRY {
            if !active() {
                return find_placement_uncaptured(o, unit_type, location, false);
            }
            let s = seed();
            let r = find_placement_uncaptured(o, unit_type, location, false);
            let (px, py) = if r { (location[0], location[1]) } else { (0.0, 0.0) };
            cap::ee_scenario_cap_placement(o, unit_type, false, r, px, py, s);
            return r;
        }
        result == placement::EE_SCENARIO_PLACEMENT_FOUND
    }

    /// `EESMObject::Load` / `Save` (the name, the unit ids).
    pub fn ee_scenario_en_object_io(o: *mut c_void, file: *mut c_void, major: u32, minor: u32, save: bool) -> i32 {
        let oid = elem_id(o);
        let mut f = with_object(o, |obj| obj.mFields);
        let r = with_element_stream(file, oid, null(), units_stream_io, |t| {
            if save {
                save::object_save(t, &f, minor)
            } else {
                save::object_load(t, &mut f, major, minor)
            }
        });
        if !save {
            with_object(o, |obj| obj.mFields = f);
        }
        r
    }

    /// `EESMObject::ReplaceUnit`.
    pub fn ee_scenario_en_object_replace_unit(o: *mut c_void, old: i32, new: i32) {
        with_object(o, |obj| {
            let units = obj.mUnits.as_mut_slice();
            let count = units.len();
            let units = std::cell::RefCell::new(units);
            replace_ids(
                count,
                &mut |i| units.borrow()[i] as u64,
                &mut |i, v| units.borrow_mut()[i] = v as u32,
                old as u32 as u64,
                new as u32 as u64,
            );
        });
    }

    /// `EESMObject::Copy`: the name, every number, the units when selected on the map.
    pub fn ee_scenario_en_object_copy(o: *mut c_void, from: *mut c_void) {
        crate::scenario::store::with_two_elements(elem_id(o), elem_id(from), |dst, src| {
            let (to, src) = (dst.as_object_mut().unwrap(), src.as_object().unwrap());
            elements::assign_wide(&mut to.mName, &src.mName);
            to.mFields = src.mFields;
            if src.mFields.mIsSelectOnMap {
                to.mUnits.assign(src.mUnits.as_slice());
            }
        });
    }

    /// `EESMObject::SetName` (the manager renames the conditions that use the object).
    pub fn ee_scenario_en_object_set_name(o: *mut c_void, name: &ee_base::ustring::EeUWideStringObj) {
        with_object(o, |obj| obj.mName.assign_obj(name));
        let manager = en_ptr(EE_SCENARIO_EN_MANAGER, null(), 0);
        if !manager.is_null() {
            ee_scenario_en_list(manager, EE_SCENARIO_LS_OBJECT_CHANGED, 0, 0, 0, o);
        }
    }

    /// `EESMObject::SetParent` (the manager breaks a cycle).
    pub fn ee_scenario_en_object_set_parent(o: *mut c_void, parent: i32) {
        with_object(o, |obj| obj.mFields.mParent = parent as u32);
        let manager = en_ptr(EE_SCENARIO_EN_MANAGER, null(), 0);
        if !manager.is_null() {
            ee_scenario_en_list(manager, EE_SCENARIO_LS_OBJECT_CHANGED, 0, 1, parent as i64, o);
        }
    }

    /// `EEChangeUnit` (with the SMCU record: the unit read again by id after, as a kill may free it).
    pub fn ee_scenario_en_change_unit(
        attribute: u32,
        percent: bool,
        unit: *mut c_void,
        minimum: i32,
        maximum: u32,
        random: bool,
        mode: i32,
    ) {
        let s = if active() { seed() } else { 0 };
        let id: i32 = if unit.is_null() { -1 } else { en(EE_SCENARIO_EN_UNIT_ID, unit, 0) as i32 };
        {
            let mut ctx = EeScenarioHostContext { unit, ..Default::default() };
            let mut h = host(&mut ctx);
            crate::scenario::unit_change::change_unit(&mut h, attribute, percent, minimum, maximum, random, mode);
        }
        if active() {
            let args: [i32; 7] = [attribute as i32, percent as i32, id, minimum, maximum as i32, random as i32, mode];
            let after = if id >= 0 { en_ptr(EE_SCENARIO_EN_UNIT_BY_ID, null(), id as u32 as i64) } else { null() };
            cap::ee_scenario_cap_unit_change(0, &args, after, null(), null(), s, save_version());
        }
    }

    // ----------------------------------------------------------------------------------------- the trigger
    /// `EESMTrigger::Evaluate` (with the SMTE record).
    pub fn ee_scenario_en_trigger_evaluate(t: *mut c_void, time: f32) {
        let run = || {
            let mut ctx = EeScenarioHostContext::default();
            let mut h = host(&mut ctx);
            trigger_members::ee_scenario_trigger_evaluate_member(&mut h, t, time);
        };
        if !active() {
            run();
            return;
        }
        let before = cap::ee_scenario_cap_trigger_before(t);
        let s = seed();
        run();
        cap::ee_scenario_cap_trigger(t, &before, time, s);
    }

    /// `EESMTrigger::Load` / `Save` (the name, the text, the entries through the trigger).
    pub fn ee_scenario_en_trigger_io(t: *mut c_void, file: *mut c_void, save: bool) -> i32 {
        let tid = elem_id(t);
        let mut f = crate::scenario::store::with_trigger(tid, |tr| tr.mFields).expect("live trigger");
        let r = with_element_stream(file, tid, t, stream_io, |s| {
            if save {
                save::trigger_save(s, &f)
            } else {
                save::trigger_load(s, &mut f)
            }
        });
        if !save {
            crate::scenario::store::with_trigger_mut(tid, |tr| tr.mFields = f);
        }
        r
    }

    // ------------------------------------------------------------------------------------------ the effect
    /// `EESMEffect::SetPlayerAttribute` (with the SMPA record).
    pub fn ee_scenario_en_effect_set_player_attribute(
        e: *mut c_void,
        player: i32,
        attribute: u32,
        mode: i32,
        amount: i32,
    ) {
        let mut run = || {
            let mut ctx = EeScenarioHostContext { effect: e, ..Default::default() };
            let mut h = host(&mut ctx);
            crate::scenario::player::set_player_attribute(&mut h, player, attribute, mode, amount);
        };
        captured(active(), &mut seed, &mut run, &mut |(), s| {
            cap::ee_scenario_cap_player_attribute(player, attribute, mode, amount, s, save_version())
        });
    }

    /// `EESMEffect::Execute` (with the SMEX record; the run's context the C++'s EESMEffectRun).
    pub fn ee_scenario_en_effect_execute(e: *mut c_void, cinematic: bool) {
        let mut run = || {
            let fields = crate::scenario::store::with_effect(elem_id(e), |ef| ef.mFields).expect("live effect");
            with_run(e, |h| crate::scenario::effect::execute(h, &fields, cinematic));
        };
        captured(active(), &mut seed, &mut run, &mut |(), s| {
            cap::ee_scenario_cap_effect(e, cinematic, s, save_version())
        });
    }

    /// `EESMEffect::CreateUnits`: on its own effect run, the effect's object (none: nothing); create.rs's units, which
    /// become the object's units when it made any.
    pub fn ee_scenario_en_effect_create_units(e: *mut c_void) {
        use crate::scenario::world_route::{
            EE_SCENARIO_WORLD_RUN_CREATED, EE_SCENARIO_WORLD_RUN_OBJECT, EE_SCENARIO_WORLD_RUN_SET_UNITS,
        };
        with_run(e, |h| {
            let object: *mut c_void =
                core::ptr::with_exposed_provenance_mut(run_op(h, EE_SCENARIO_WORLD_RUN_OBJECT, 0) as usize);
            if object.is_null() {
                return;
            }
            let index = crate::scenario::store::with_effect(elem_id(e), |ef| ef.mFields.mObject).expect("live effect");
            let fields = with_object(object, |o| o.mFields);
            if crate::scenario::create::create_units(h, index as i32, &fields)
                && run_op(h, EE_SCENARIO_WORLD_RUN_CREATED, 0) > 0
            {
                run_op(h, EE_SCENARIO_WORLD_RUN_SET_UNITS, 0);
            }
        });
    }

    /// `EESMEffect::ExpandTokens` (with the SMTK record): `text` and `out` the C++ strings (they may be one).
    pub fn ee_scenario_en_effect_expand_tokens(e: *mut c_void, text: *mut c_void, out: *mut c_void) {
        let capture = active();
        let s = if capture { seed() } else { 0 };
        let kept = en_cstr(EE_SCENARIO_EN_STRING_TEXT, text);
        let mut ctx = EeScenarioHostContext { effect: e, ..Default::default() };
        let mut h = host(&mut ctx);
        let expanded = crate::scenario::tokens::expand_tokens(&mut h, &kept);
        let result = std::ffi::CString::new(expanded).unwrap_or_default();
        en_call(EE_SCENARIO_EN_STRING_SET_TEXT, out, 0, EeScenarioEntryIo::Bytes(result.as_bytes()));
        if capture {
            let done = en_cstr(EE_SCENARIO_EN_STRING_TEXT, out);
            cap::ee_scenario_cap_tokens(&kept, &done, s);
        }
    }

    /// `EESMEffect::Load` / `Save` (the eight strings, the object list: the record's).
    pub fn ee_scenario_en_effect_io(e: *mut c_void, file: *mut c_void, major: u32, minor: u32, save: bool) -> i32 {
        let eid = elem_id(e);
        let mut f = crate::scenario::store::with_effect(eid, |ef| ef.mFields).expect("live effect");
        let r = with_element_stream(file, eid, null(), units_stream_io, |t| {
            if save {
                save::effect_save(t, &f, major, minor)
            } else {
                save::effect_load(t, &mut f, major, minor)
            }
        });
        if !save {
            crate::scenario::store::with_effect_mut(eid, |ef| ef.mFields = f);
        }
        r
    }

    // ------------------------------------------------------------------------- the media strings, messages
    /// `EESMMediaStrings::Load` / `Save` (the seven strings).
    pub fn ee_scenario_en_media_io(
        m: &mut crate::scenario::elements::EESMMediaStrings,
        file: *mut c_void,
        save: bool,
    ) -> i32 {
        with_target_stream(file, StreamTarget::Media(m), null(), null(), 0, 0, stream_io, |t| save::strings(t, 7, save))
    }

    /// `EESMDialogMessage::Load` / `Save` for a manager's message at `index`.
    fn manager_message_io(
        mid: crate::ids::ScenarioManagerId,
        index: usize,
        file: *mut c_void,
        (major, minor): (u32, u32),
        save: bool,
    ) -> i32 {
        let mut n = crate::scenario::store::with_manager(mid, |mgr| {
            let message = &mgr.messages.as_slice()[index];
            save::MessageNumbers {
                scroll_speed: message.mFields.mScrollSpeed,
                unit_type: message.mFields.mUnitType,
                duration: message.mFields.mDuration,
                unit_id: message.mFields.mUnitID,
                cinematic: message.mFields.mIsCinematic,
            }
        })
        .expect("live manager");
        let r =
            with_target_stream(file, StreamTarget::ManagerMessage(mid, index), null(), null(), 0, 0, stream_io, |t| {
                save::message_io(t, &mut n, major, minor, save)
            });
        if !save {
            crate::scenario::store::with_manager_mut(mid, |mgr| {
                let message = &mut mgr.messages.as_mut_slice()[index];
                message.mFields.mScrollSpeed = n.scroll_speed;
                message.mFields.mUnitType = n.unit_type;
                message.mFields.mDuration = n.duration;
                message.mFields.mUnitID = n.unit_id;
                message.mFields.mIsCinematic = n.cinematic;
            });
        }
        r
    }

    // ----------------------------------------------------------------------------------------- the manager
    /// `EEScenarioManager::Load` (with the SMSV record): `Reset`, then the manager's save.
    pub fn ee_scenario_en_manager_load(m: *mut c_void, file: *mut c_void, major: u32, minor: u32) -> i32 {
        // `Reset()`
        ee_scenario_en_manager(m, EE_SCENARIO_MN_RESET);
        let r = manager_io(m, file, major, minor, false);
        if active() {
            cap::ee_scenario_cap_saved(m, 0, r as i32, version(major, minor));
        }
        r as i32
    }

    /// `EEScenarioManager::Save`.
    pub fn ee_scenario_en_manager_save(m: *mut c_void, file: *mut c_void, major: u32, minor: u32) -> i32 {
        manager_io(m, file, major, minor, true) as i32
    }

    fn manager_io(m: *mut c_void, file: *mut c_void, major: u32, minor: u32, save: bool) -> i32 {
        let mid = mgr_id(m);
        let (mut f, entries) = crate::scenario::store::with_manager(mid, |mgr| {
            (mgr.fields, if save { mgr.timed.entries.clone() } else { Vec::new() })
        })
        .expect("live manager");
        let r = with_target_stream(file, StreamTarget::ManagerStrings(mid), null(), m, major, minor, stream_io, |t| {
            if save {
                crate::scenario::manager::save(t, &f, &entries, minor)
            } else {
                crate::scenario::manager::load(t, &mut f, minor, &mut |e| {
                    crate::scenario::store::with_manager_mut(mid, |mgr| mgr.timed.entries.push(e));
                })
            }
        });
        if !save {
            crate::scenario::store::with_manager_mut(mid, |mgr| mgr.fields = f);
        }
        r
    }

    /// TEST ONLY: SMUP of manager `m` (`human` a human plays) with the save version.
    pub fn ee_scenario_en_cap_update(m: *const c_void, human: bool) {
        cap::ee_scenario_cap_update(m, human, save_version());
    }

    /// TEST ONLY: SMCU (`kind`, the 7 longs `args`, the unit, player and upgrade, the seed) with the save version.
    pub fn ee_scenario_en_cap_unit_change(
        kind: i32,
        args: &[i32; 7],
        unit: *const c_void,
        player: *const c_void,
        upgrade: *const c_void,
        seed: u32,
    ) {
        cap::ee_scenario_cap_unit_change(kind, args, unit, player, upgrade, seed, save_version());
    }

    /// The manager's methods over its round host (`EE_SCENARIO_MN_DESTROY` ..): `effect` the effect of the pending and
    /// timed ones, `a`, `b` their numbers.
    pub fn ee_scenario_en_round(m: *mut c_void, op: u32, effect: *const c_void, a: i32, b: i32) {
        use crate::scenario::manager_compose as mc;
        let h = round_host(m);
        match op {
            EE_SCENARIO_MN_DESTROY => mc::ee_scenario_manager_destroy(h),
            EE_SCENARIO_MN_END_CINEMATIC => cinematic::ee_scenario_end_cinematic(h),
            EE_SCENARIO_MN_EXIT_CINEMATIC => cinematic::ee_scenario_exit_cinematic(h),
            EE_SCENARIO_MN_START_CINEMATIC => cinematic::ee_scenario_start_cinematic(h),
            EE_SCENARIO_MN_APPLY_PENDING => cinematic::ee_scenario_apply_pending(h),
            EE_SCENARIO_MN_MOVE_CAMERA => mc::ee_scenario_move_camera_to_start(h),
            EE_SCENARIO_MN_ADD_PENDING => mc::ee_scenario_add_pending(h, effect),
            EE_SCENARIO_MN_SET_TIMED_HAS_RUN => mc::ee_scenario_set_timed_has_run(h, effect, a != 0),
            EE_SCENARIO_MN_REPLACE_UNIT => cinematic::ee_scenario_replace_unit(h, a, b),
            _ => {}
        }
    }

    /// `EEScenarioManager::Update`, `ShowDialogMessage`, `Prepare` (`EE_SCENARIO_MN_*`).
    pub fn ee_scenario_en_manager(m: *mut c_void, op: u32) {
        let mut h = round_host(m);
        match op {
            EE_SCENARIO_MN_UPDATE => crate::scenario::round::update(&mut h),
            EE_SCENARIO_MN_SHOW_DIALOG => crate::scenario::round::show_dialog(&mut h),
            EE_SCENARIO_MN_RESET => {
                crate::scenario::store::with_manager_mut(h.manager, |mgr| {
                    crate::scenario::manager::reset(&mut mgr.fields, &mut mgr.timed);
                });
                ee_scenario_en_list(m, EE_SCENARIO_LS_RESET, 0, 0, 0, null());
                en(EE_SCENARIO_EN_PENDING_CLEAR, m, 0);
            }
            EE_SCENARIO_MN_PREPARE => {
                cinematic::ee_scenario_unload_media(h, true);
                with_lists(m, None, |l| {
                    let mut ctx = EeScenarioHostContext::default();
                    let mut sh = host(&mut ctx);
                    lists::host_prepare_media(l, &mut sh);
                });
            }
            _ => {}
        }
    }

    /// `EESMMediaStrings::ListMediaFiles`: the sound and the map picture (not the movie) of the media strings `m`
    /// appended to `files` in lower case (`PlatMbsLwr`), each missing one's first name and a line feed appended to
    /// `error`; false when one is missing. `scenario` the scenario file's name (checked for its three parts).
    pub fn ee_scenario_en_media_files(
        m: &mut crate::scenario::elements::EESMMediaStrings,
        scenario: *mut c_void,
        files: *mut c_void,
        error: *mut c_void,
        prefix: bool,
    ) -> bool {
        let text = |s: *mut c_void| String::from_utf8_lossy(&en_cstr(EE_SCENARIO_EN_STRING_TEXT, s)).into_owned();
        let none = ee_base::util::strings::resource_string(EE_SCENARIO_IDS_SE_MAP_NONE).unwrap_or("");
        let mut result = true;
        for kind in 1..3usize {
            // the sound file (string 4), the map file (string 6)
            let name = String::from_utf8_lossy(&m.string(if kind == 1 { 4 } else { 6 }).bytes_vec()).into_owned();
            let campaign = if prefix {
                Some(String::from_utf8_lossy(&en_cstr(EE_SCENARIO_EN_CAMPAIGN_PREFIX, null())).into_owned())
            } else {
                None
            };
            let mut find = |path: &str| {
                let c = std::ffi::CString::new(path).unwrap_or_default();
                en_call(EE_SCENARIO_EN_DATA_FIND, null(), 0, EeScenarioEntryIo::Bytes(c.as_bytes())) == 0
            };
            match media_file(&name, none, kind, campaign.as_deref(), &mut find) {
                Ok(Some(file)) => {
                    let mut bytes = std::ffi::CString::new(file).unwrap_or_default().into_bytes_with_nul();
                    bytes.make_ascii_lowercase();
                    en_call(EE_SCENARIO_EN_STRINGS_PUSH_TEXT, files, 0, EeScenarioEntryIo::Bytes(&bytes));
                }
                Ok(None) => {}
                Err(first) => {
                    let parts = ee_base::ustring::tokenize(text(scenario).as_bytes(), b"/.\\").len();
                    if parts != 3 {
                        en_call(
                            EE_SCENARIO_EN_VERIFY,
                            null(),
                            0,
                            EeScenarioEntryIo::Verify {
                                file: b"C:\\EEX\\Empire Earth\\Scenario Manager\\EESMMediaStrings.cpp",
                                line: 182,
                                expr: b"theTokens.size() == 3",
                            },
                        );
                    }
                    let line = std::ffi::CString::new(first + "\n").unwrap_or_default();
                    en_call(EE_SCENARIO_EN_STRING_APPEND_TEXT, error, 0, EeScenarioEntryIo::Bytes(line.as_bytes()));
                    result = false;
                }
            }
        }
        result
    }

    /// `EEScenarioManager::ExportText` (`export`) or `ImportTriggerText` (`kind`, `validate`) of the open `file`.
    pub fn ee_scenario_en_text(m: *mut c_void, file: *mut c_void, export: bool, kind: u32, validate: bool) -> i32 {
        let mut ctx = EeScenarioTextContext { manager: m, file };
        with_lists(m, None, |l| {
            let mut op =
                |op, slot, value, element, text: &std::ffi::CStr, text2: &std::ffi::CStr, out: &mut Vec<u8>| {
                    text_op(&mut ctx, op, slot, value, element, text, text2, out)
                };
            let mut h = text::EeScenarioTextHost { op: &mut op };
            if export {
                text::ee_scenario_text_export(l, &mut h)
            } else {
                text::ee_scenario_text_import(l, &mut h, kind, validate)
            }
        })
    }

    /// `EEScenarioManager::Get*Names` into `out`.
    pub fn ee_scenario_en_list_names(m: *mut c_void, list: u32, out: &mut EeScenarioNames) {
        with_lists(m, Some(out), |l| lists::host_names(l, list));
    }

    /// The manager's list entries (`EE_SCENARIO_LS_*`; `Reset`'s lists, `SortList`, `NewEntry`, `MoveEntry`,
    /// `DeleteEntry`, `DuplicateEntry`, the `Find*ByID`s, `GetObjectIndex`, `ObjectChanged`): an
    /// element's address, a bool or an index.
    pub fn ee_scenario_en_list(m: *mut c_void, op: u32, list: u32, a: i64, b: i64, p: *mut c_void) -> i64 {
        with_lists(m, None, |l| match op {
            EE_SCENARIO_LS_RESET => {
                lists::host_reset(l);
                0
            }
            EE_SCENARIO_LS_SORT => {
                lists::host_sort(l, list);
                0
            }
            EE_SCENARIO_LS_NEW => lists::host_new(l, list) as usize as i64,
            EE_SCENARIO_LS_MOVE => {
                lists::host_move(l, list, a as u32, b != 0);
                0
            }
            EE_SCENARIO_LS_DELETE => lists::host_delete(l, list, a as u32) as i64,
            EE_SCENARIO_LS_DUPLICATE => lists::host_duplicate(l, list, a as u32) as usize as i64,
            EE_SCENARIO_LS_FIND => lists::host_find(l, list, a as i32) as usize as i64,
            EE_SCENARIO_LS_INDEX_OF => lists::host_index_of(l, list, p) as i64,
            EE_SCENARIO_LS_OBJECT_CHANGED => {
                crate::scenario::manager_compose::object_changed(l, p, a != 0, b as i32);
                0
            }
            _ => 0,
        })
    }

    // -------------------------------------------------------------------------------------------- the area
    /// Run `f` on the live area `a` in [`crate::scenario::store::ScenarioStore`].
    fn with_area<R>(a: *mut c_void, f: impl FnOnce(&mut EESMArea) -> R) -> R {
        crate::scenario::store::with_area_mut(elem_id(a), f).expect("live area")
    }
    fn with_area_fields<R>(a: *mut c_void, f: impl FnOnce(&mut EeScenarioAreaFields) -> R) -> R {
        with_area(a, |area| f(&mut area.mFields))
    }

    /// `EESMArea::SetAnchor`.
    pub fn ee_scenario_en_area_set_anchor(a: *mut c_void, x: i32, y: i32) {
        with_area(a, |area| {
            area.mFields.set_anchor(x, y);
            area.mTiles.clear();
        });
    }

    /// `EESMArea::SetRectangle` (as `GERectangle(left, top, right, bottom)`).
    pub fn ee_scenario_en_area_set_rectangle(a: *mut c_void, left: f32, top: f32, right: f32, bottom: f32) {
        with_area(a, |area| {
            area.mFields.set_rectangle(EeScenarioAreaRect { mBottom: bottom, mLeft: left, mRight: right, mTop: top });
            area.mTiles.clear();
        });
    }

    /// `EESMArea::Copy`: the name, the text, the numbers but the tile cache.
    pub fn ee_scenario_en_area_copy(a: *mut c_void, from: *mut c_void) {
        crate::scenario::store::with_two_elements(elem_id(a), elem_id(from), |dst, src| {
            let (to, src) = (dst.as_area_mut().unwrap(), src.as_area().unwrap());
            elements::assign_wide(&mut to.mName, &src.mName);
            elements::assign_wide(&mut to.mText, &src.mText);
            to.mFields.copy_from(&src.mFields);
        });
    }

    /// `EESMArea::ContainsUnit` (with the SMAR record kind 0).
    pub fn ee_scenario_en_area_contains_unit(a: *mut c_void, unit: *mut c_void) -> bool {
        let result = !unit.is_null() && {
            let mut ctx = EeScenarioHostContext { unit, ..Default::default() };
            let mut h = host(&mut ctx);
            let record = with_area_fields(a, |f| f.record());
            area::contains_unit(&mut h, &record)
        };
        if active() {
            let id: i32 = if unit.is_null() { -1 } else { en(EE_SCENARIO_EN_UNIT_ID, unit, 0) as i32 };
            cap::ee_scenario_cap_area(a, 0, id, 0, result as i32, 0, 0);
        }
        result
    }

    /// `EESMArea::ContainsTile` (with the SMAR record kind 1).
    pub fn ee_scenario_en_area_contains_tile(a: *mut c_void, x: i32, y: i32) -> bool {
        let result = {
            let mut ctx = EeScenarioHostContext::default();
            let mut h = host(&mut ctx);
            let record = with_area_fields(a, |f| f.record());
            area::contains_tile(&mut h, &record, x as i32, y as i32)
        };
        if active() {
            cap::ee_scenario_cap_area(a, 1, x, y, result as i32, 0, 0);
        }
        result
    }

    fn area_center_tile(a: *mut c_void) -> (i32, i32) {
        let (x, y) = {
            let mut ctx = EeScenarioHostContext::default();
            let mut h = host(&mut ctx);
            let mut record = with_area_fields(a, |f| f.record());
            let tile = area::center_tile(&mut h, &mut record);
            with_area_fields(a, |f| {
                f.mCenterTile.mX = record.center_x as i32;
                f.mCenterTile.mY = record.center_y as i32;
            });
            (tile.0 as i32, tile.1 as i32)
        };
        if active() {
            cap::ee_scenario_cap_area(a, 2, 0, 0, x, y, 0);
        }
        (x, y)
    }

    /// `EESMArea::GetTiles` (with the SMAR record kind 3): the cache rebuilt when empty or unread for 3000 ticks,
    /// every read restarting the timer, copied out to `out` (a `std::vector<U2DPoint<long>>`).
    pub fn ee_scenario_en_area_tiles(a: *mut c_void, out: *mut c_void) {
        use crate::scenario::area_fields::EeScenarioAreaPoint;
        let tick = en(EE_SCENARIO_EN_PHYSICS_TICK, null(), 0) as u32;
        let stale = with_area(a, |area| {
            let count = area.mTiles.len();
            if area.mFields.tiles_stale(count, tick) {
                area.mTiles.clear();
                Some(area.mFields.record())
            } else {
                None
            }
        });
        if let Some(record) = stale {
            let mut ctx = EeScenarioHostContext::default();
            let mut h = host(&mut ctx);
            let tiles: Vec<EeScenarioAreaPoint> = area::tiles(&mut h, &record)
                .into_iter()
                .map(|(x, y)| EeScenarioAreaPoint { mX: x as i32, mY: y as i32 })
                .collect();
            with_area(a, |area| area.mTiles.with(|v| v.extend_from_slice(&tiles)));
        }
        let (tiles_xy, time, hash) = with_area(a, |area| {
            area.mFields.mTilesTime = tick;
            let tiles_xy: Vec<[i32; 2]> = area.mTiles.as_slice().iter().map(|p| [p.mX, p.mY]).collect();
            let hash = if active() {
                crate::scenario::object_reads::tiles_hash(area.mTiles.as_slice().iter().map(|p| (p.mX, p.mY)))
            } else {
                0
            };
            (tiles_xy, area.mFields.mTilesTime as i32, hash)
        });
        en_call(EE_SCENARIO_EN_TILES_ASSIGN, out, 0, EeScenarioEntryIo::Tiles(&tiles_xy));
        if active() {
            cap::ee_scenario_cap_area(a, 3, time, 0, tiles_xy.len() as i32, 0, hash);
        }
    }

    /// `EESMArea::Load` / `Save` (the name, the text, the numbers through the save's copy).
    pub fn ee_scenario_en_area_io(a: *mut c_void, file: *mut c_void, save: bool) -> i32 {
        let aid = elem_id(a);
        let mut record = with_area(a, |area| area.mFields.save_record());
        let r = with_element_stream(file, aid, null(), stream_io, |t| {
            if save {
                save::area_save(t, &record)
            } else {
                save::area_load(t, &mut record)
            }
        });
        with_area_fields(a, |f| f.store_save_record(&record));
        r
    }

    /// The scenario manager's areas as the continent manager's `BuildRegions` reads them (`EEAIContinentManager`:
    /// for each area, [`area_fields::region_input`]), with their ids; empty without a manager.
    pub fn region_inputs() -> (Vec<crate::astar::manager::EeScenarioArea>, Vec<i32>) {
        let manager = en_ptr(EE_SCENARIO_EN_MANAGER, null(), 0);
        if manager.is_null() {
            return (Vec::new(), Vec::new());
        }
        let n = en(EE_SCENARIO_EN_AREA_COUNT, manager, 0) as usize;
        (0..n)
            .map(|i| {
                let area = en_ptr(EE_SCENARIO_EN_AREA_INDEX, manager, i as i64);
                let fields = (!area.is_null()).then(|| with_area_fields(area, |f| *f));
                area_fields::region_input(fields.as_ref())
            })
            .unzip()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_runs_once_without_the_capture() {
        let log = std::cell::RefCell::new(Vec::new());
        let r = captured(
            false,
            &mut || {
                log.borrow_mut().push("seed");
                7
            },
            &mut || {
                log.borrow_mut().push("run");
                true
            },
            &mut |_, _| log.borrow_mut().push("record"),
        );
        assert!(r);
        assert_eq!(*log.borrow(), vec!["run"]);
    }

    #[test]
    fn captured_takes_the_seed_before_the_run() {
        let log = std::cell::RefCell::new(Vec::new());
        let mut got = None;
        let r = captured(
            true,
            &mut || {
                log.borrow_mut().push("seed");
                7
            },
            &mut || {
                log.borrow_mut().push("run");
                5
            },
            &mut |r, s| {
                log.borrow_mut().push("record");
                got = Some((r, s));
            },
        );
        assert_eq!(r, 5);
        assert_eq!(got, Some((5, 7)));
        assert_eq!(*log.borrow(), vec!["seed", "run", "record"]);
    }

    #[test]
    fn media_files_are_searched_in_order() {
        let mut asked = Vec::new();
        // the second extension found, with the campaign prefix
        let r = media_file("intro", "<NONE>", 1, Some("pre_"), &mut |p| {
            asked.push(p.to_string());
            p.ends_with(".mp3")
        });
        assert_eq!(r, Ok(Some("Sounds\\pre_intro.mp3".to_string())));
        assert_eq!(asked, vec!["Sounds\\intro.wav", "Sounds\\intro.mp3"]);
        assert_eq!(media_file("map", "<NONE>", 2, None, &mut |_| true), Ok(Some("Scenarios\\map.jpg".into())));
        assert_eq!(media_file("<NONE>", "<NONE>", 2, None, &mut |_| true), Ok(None));
        assert_eq!(media_file("", "<NONE>", 1, None, &mut |_| true), Ok(None));
        assert_eq!(media_file("x", "<NONE>", 1, None, &mut |_| false), Err("x.wav".to_string()));
    }

    /// The trigger statements' entry ranges and the end operator (once EESMObject.cpp's static_assert).
    #[test]
    fn trigger_numbers() {
        use crate::scenario::trigger_members::{EE_SCENARIO_TR_CONDITIONS, EE_SCENARIO_TR_EFFECTS};
        assert_eq!(EE_SCENARIO_TR_EFFECTS - EE_SCENARIO_TR_CONDITIONS, 20);
        assert_eq!(crate::scenario::ids::EE_SCENARIO_SM_TRIGGER_OPERATOR_END, 0);
    }

    #[test]
    fn replace_ids_changes_every_match() {
        let mut v = vec![3u64, 5, 3, 7];
        let n = v.len();
        let copy = v.clone();
        replace_ids(n, &mut |i| copy[i], &mut |i, x| v[i] = x, 3, 9);
        assert_eq!(v, vec![9, 5, 9, 7]);
    }

    #[test]
    fn context_records_are_pointer_lists() {
        assert_eq!(std::mem::size_of::<EeScenarioHostContext>(), 6 * std::mem::size_of::<usize>());
        assert_eq!(std::mem::size_of::<EeScenarioTextContext>(), 2 * std::mem::size_of::<usize>());
        assert!(EeScenarioHostContext::default().unit.is_null());
    }
}
