//! Scenario editor load thread, media updates and scenario text import and export.
//! Localization requests carry the filename captured from the instructions model.
//! Each probe and queued action opens a separate file in the scenario directory.

// (the casts of the C `unsigned long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

#[path = "editor_selt_queue.rs"]
pub(crate) mod queue;
use queue::{Command, Inbox};

use crate::screens::hud_direct::{atoi, resource_string};

// A statement carries two handles, two numeric arguments and an optional payload.

/// The messages': `gUserInterface->LeaveScenarioEditor()`, `StartScenarioTest()`, `StartScenarioTest2()`,
/// `PostEvent(p1, NULL)`, p1's `Dereference()`, `ShowLoadedObject(p1)`.
pub const EE_SCREENS_SELTX_LEAVE_EDITOR: u32 = 20;
pub const EE_SCREENS_SELTX_START_TEST: u32 = 21;
pub const EE_SCREENS_SELTX_START_TEST2: u32 = 22;
pub const EE_SCREENS_SELTX_POST_EVENT: u32 = 23;
pub const EE_SCREENS_SELTX_DEREFERENCE: u32 = 24;
pub const EE_SCREENS_SELTX_SHOW_LOADED: u32 = 25;
/// The handlers': `gWorld.mLock`'s `ReadLock()`, `ReadUnlock()`, `WriteLock()`, `WriteUnlock()`; `gWorld.mPlayers[a0]`;
/// `mChangeLoadText->Post(the text)`; player p1's `LoadAllClassMedia()`, `UnloadAllClassMedia()`, its
/// `mTechnologies->Get(a0)`'s `LoadMedia(p1)` / `UnloadMedia(p1)`.
pub const EE_SCREENS_SELTX_READ_LOCK: u32 = 30;
pub const EE_SCREENS_SELTX_READ_UNLOCK: u32 = 31;
pub const EE_SCREENS_SELTX_WRITE_LOCK: u32 = 32;
pub const EE_SCREENS_SELTX_WRITE_UNLOCK: u32 = 33;
pub const EE_SCREENS_SELTX_PLAYER: u32 = 34;
pub const EE_SCREENS_SELTX_POST_TEXT: u32 = 35;
pub const EE_SCREENS_SELTX_LOAD_ALL_MEDIA: u32 = 36;
pub const EE_SCREENS_SELTX_UNLOAD_ALL_MEDIA: u32 = 37;
pub const EE_SCREENS_SELTX_TECH_LOAD_MEDIA: u32 = 38;
pub const EE_SCREENS_SELTX_TECH_UNLOAD_MEDIA: u32 = 39;
/// Get the terrain and a snapshot of its media, then load or unload the mesh.
pub const EE_SCREENS_SELTX_TERRAIN: u32 = 40;
pub const EE_SCREENS_SELTX_MAP_EXISTS: u32 = 41;
pub const EE_SCREENS_SELTX_TERRAIN_LOAD: u32 = 43;
pub const EE_SCREENS_SELTX_TERRAIN_UNLOAD: u32 = 44;
/// `gUnitClassTable[a0]`; player p1's `SetUnitClassMedia(a0, 0x7f)`, `LoadUnitClassButtons(a0)`,
/// `UnloadUnitClassMedia(a0)`, `UnloadUnitClassButtons(a0)`; class p1's `mNameStringID`, `mUnitType`,
/// `IsLandBuilding()`; `EEGhostUnit::Create(mEditor->GetMouseLocation(), a0, player p1, a1 != 0 (not a land
/// building) ? the unit tab's angle (`ee_screens_seun_angle`) : 0, false)`.
pub const EE_SCREENS_SELTX_CLASS: u32 = 50;
pub const EE_SCREENS_SELTX_SET_CLASS_MEDIA: u32 = 51;
pub const EE_SCREENS_SELTX_LOAD_CLASS_BUTTONS: u32 = 52;
pub const EE_SCREENS_SELTX_UNLOAD_CLASS_MEDIA: u32 = 53;
pub const EE_SCREENS_SELTX_UNLOAD_CLASS_BUTTONS: u32 = 54;
pub const EE_SCREENS_SELTX_GHOST: u32 = 59;
/// Player p1's `ReloadTechTree(a0 != 0)`, `gWorld.FlushQueuedPlacements()`, its `AddPendingUnits(0, 0)`,
/// `RemoveKilledUnits()`, `ReleasePendingUnits()`.
pub const EE_SCREENS_SELTX_RELOAD_TECH: u32 = 60;
pub const EE_SCREENS_SELTX_FLUSH_PLACEMENTS: u32 = 61;
pub const EE_SCREENS_SELTX_ADD_PENDING: u32 = 62;
pub const EE_SCREENS_SELTX_REMOVE_KILLED: u32 = 63;
pub const EE_SCREENS_SELTX_RELEASE_PENDING: u32 = 64;

/// Operations on the text file opened for a single import or export.
pub const EE_SCREENS_SELTX_FOPEN_W: u32 = 73;
pub const EE_SCREENS_SELTX_FOPEN_R: u32 = 74;
pub const EE_SCREENS_SELTX_CLOSE: u32 = 75;
pub const EE_SCREENS_SELTX_FGETS: u32 = 77;
pub const EE_SCREENS_SELTX_REFRESH_GROUP: u32 = 78;
pub const EE_SCREENS_SELTX_RESUME_GROUP: u32 = 79;
pub const EE_SCREENS_SELTX_WRITE_HEADER: u32 = 80;
pub const EE_SCREENS_SELTX_TEXT_VERSION: u32 = 81;
/// The manager's: `ExportText(*p1)`, `ImportTriggerText(*p1, a0, a1 != 0)`, `mImportErrors.size()`,
/// `mImportErrors[a0]` (out), `UWideString(p1->GetFile()) != mExportFileName`, `mExportFileName = p1->GetFile()`.
pub const EE_SCREENS_SELTX_EXPORT_TEXT: u32 = 82;
pub const EE_SCREENS_SELTX_IMPORT_TEXT: u32 = 83;
pub const EE_SCREENS_SELTX_ERROR_COUNT: u32 = 84;
pub const EE_SCREENS_SELTX_ERROR: u32 = 85;
pub const EE_SCREENS_SELTX_NAME_CHANGED: u32 = 86;
pub const EE_SCREENS_SELTX_SET_EXPORT_NAME: u32 = 87;
pub const EE_SCREENS_SELTX_MESSAGE: u32 = 90;
pub const EE_SCREENS_SELTX_FORM_MESSAGE: u32 = 91;
/// Submit a localization job, optionally after a confirmation dialog.
pub const EE_SCREENS_SELTX_LOCALIZATION: u32 = 92;
pub const EE_SCREENS_SELTX_RELEASE_EVENT: u32 = 93;
pub const EE_SCREENS_SELTX_SPEC_NEW: u32 = 100;
pub const EE_SCREENS_SELTX_SPEC_DELETE: u32 = 102;
pub const EE_SCREENS_SELTX_SPEC_VOLUME: u32 = 103;
pub const EE_SCREENS_SELTX_SPEC_DIRECTORY: u32 = 104;
pub const EE_SCREENS_SELTX_SPEC_FILE: u32 = 105;
/// The trigger text files' version (`{Version_1}`; the original's `gSETextVersion` 0x4c2cb8, .data = 1).
pub const EE_SCREENS_SELT_TEXT_VERSION: i64 = 1;
/// A dialog and the resulting action each own the chosen scenario filename.
/// The open file and its stream never cross a thread or outlive a single operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Localization {
    Export(Vec<u8>),
    Import { file: Vec<u8>, validate: bool },
}

impl Localization {
    fn submit(self, x: &mut Seltx, prompt: Option<&[u8]>) {
        x(EE_SCREENS_SELTX_LOCALIZATION, [0; 2], [0; 2], Transfer::Localization(self, prompt));
    }

    pub fn run(&self, x: &mut Seltx) {
        let spec = st(x, EE_SCREENS_SELTX_SPEC_NEW, 0, 0, 0) as usize;
        let name = match self {
            Self::Export(name) | Self::Import { file: name, .. } => name,
        };
        set_scenario_path(x, spec, name);
        match self {
            Self::Export(_) => export(x, spec),
            Self::Import { validate, .. } => import(x, spec, name, *validate),
        }
        st(x, EE_SCREENS_SELTX_SPEC_DELETE, 0, spec, 0);
    }
}

/// The statements answered in Rust by the adapter: `UMGetFloatingPointPrecision() == kFPPrecision53`,
/// `UMSetFloatingPointPrecision(kFPPrecision53)`, `UMGetFloatingPointRoundingMode()`,
/// `UMSetFloatingPointRoundingMode(0)`, `PlatSleep(1)`; the form p0's control a0 (an edit box)'s `GetText(0)` (out).
pub const EE_SCREENS_SELTX_R_FP_IS53: u32 = 900;
pub const EE_SCREENS_SELTX_R_FP_SET53: u32 = 901;
pub const EE_SCREENS_SELTX_R_FP_ROUNDING: u32 = 902;
pub const EE_SCREENS_SELTX_R_FP_ROUND0: u32 = 903;
pub const EE_SCREENS_SELTX_R_SLEEP: u32 = 904;
pub const EE_SCREENS_SELTX_R_EDIT_TEXT: u32 = 905;

// ---- the numbers
/// The messages (`kThreadMessageQuit`, `kLoadThread*`).
const MSG_QUIT: u32 = 0x401;
const MSG_GHOST: u32 = 0x402;
const MSG_RELOAD_TECH: u32 = 0x403;
const MSG_START_TEST: u32 = 0x404;
const MSG_START_TEST2: u32 = 0x405;
const MSG_LOAD_EPOCHS: u32 = 0x406;
const MSG_UNLOAD_EPOCHS: u32 = 0x407;
const MSG_LOAD_TERRAIN: u32 = 0x408;
const MSG_UNLOAD_TERRAIN: u32 = 0x409;
const MSG_POST_EVENT: u32 = 0x40b;
const MSG_SHOW_LOADED: u32 = 0x40c;
/// The strings (ee/EEStringIDs.h; EESELoadThread.cpp asserts them).
pub const EE_SCREENS_SELTX_IDS_LOADING_EPOCH_FOR_PLAYER: i64 = 30297;
pub const EE_SCREENS_SELTX_IDS_LOADING_FOR_PLAYER: i64 = 30298;
pub const EE_SCREENS_SELTX_IDS_LOADING_TERRAIN: i64 = 31527;
pub const EE_SCREENS_SELTX_IDS_YOU_MUST_ENTER_FILE_NAME_BEFORE: i64 = 10015;
pub const EE_SCREENS_SELTX_IDS_REPLACE_FILE_ON_DISK: i64 = 10018;
pub const EE_SCREENS_SELTX_IDS_FILE_NAME_NOT_FOUND: i64 = 10019;
pub const EE_SCREENS_SELTX_IDS_FILE_ERROR: i64 = 10024;
pub const EE_SCREENS_SELTX_IDS_FILE_EXPORTED_SUCCESSFULLY: i64 = 10025;
pub const EE_SCREENS_SELTX_IDS_EXPORTED_FILE_NAME_HAS_CHANGED: i64 = 10026;
pub const EE_SCREENS_SELTX_IDS_FILE_IMPORTED_SUCCESSFULLY: i64 = 10031;
pub const EE_SCREENS_SELTX_IDS_IMPORTING_FILE_REPLACES_ALL_TEXT: i64 = 10032;
pub const EE_SCREENS_SELTX_IDS_FOLLOWING_ERRORS_OCCURRED_WHILE_IMPORTING: i64 = 10033;
pub const EE_SCREENS_SELTX_IDS_LCL_FILE_HAS_INVALID_VERSION: i64 = 10057;
/// The instructions screen's localization edit box (`kSEInstructionsLocalizationEditBox`).
pub const EE_SCREENS_SELTX_LOCALIZATION_EDIT: i64 = 0x45b;
/// `fgets`' buffer (0x200 bytes).
const LINE_BUFFER: usize = 0x200;

#[derive(Default)]
pub struct TerrainMedia {
    pub name_id: i32,
    pub classes: Box<[i32]>,
}

/// Values copied while holding the world read lock. No class borrow survives the unlock.
#[derive(Default, Clone, Copy)]
pub struct PlacementClass {
    pub name_id: i64,
    pub unit_type: i64,
    pub land_building: bool,
}

/// Data transferred in one synchronous load-thread operation.
pub enum Transfer<'a> {
    Terrain(&'a mut TerrainMedia),
    Class(&'a mut PlacementClass),
    Localization(Localization, Option<&'a [u8]>),
    None,
    Text(&'a [u8]),
    Output(&'a mut Vec<u8>),
    Line(&'a mut [u8; LINE_BUFFER]),
}

pub type Seltx<'a> = dyn FnMut(u32, [usize; 2], [i64; 2], Transfer<'_>) -> i64 + 'a;

fn st(x: &mut Seltx, op: u32, p0: usize, p1: usize, a0: i64) -> i64 {
    x(op, [p0, p1], [a0, 0], Transfer::None)
}

fn st_text(x: &mut Seltx, op: u32, p0: usize, p1: usize, a0: i64, text: &[u8]) -> i64 {
    x(op, [p0, p1], [a0, 0], Transfer::Text(text))
}

fn read_text(x: &mut Seltx, op: u32, p0: usize, p1: usize, a0: i64) -> Vec<u8> {
    let mut text = Vec::new();
    x(op, [p0, p1], [a0, 0], Transfer::Output(&mut text));
    text
}

/// `gResource->GetString(id, out)`: the string, or `out` left as it was when there is none.
fn get_string(id: i64, out: &mut Vec<u8>) {
    if let Some(s) = resource_string(id) {
        *out = s.to_vec();
    }
}

/// One argument of [`c_format`].
pub enum EeScreensSeltArg<'a> {
    Text(&'a [u8]),
    Number(i64),
}

/// The CRT's `sprintf` over the conversions the loading lines use: `%s`, `%d` / `%i` / `%ld` (the `int`), `%u` /
/// `%lu`, `%%`; any other conversion is copied as written.
pub fn c_format(format: &[u8], args: &[EeScreensSeltArg]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut next = args.iter();
    let mut i = 0;
    while i < format.len() {
        let c = format[i];
        if c != b'%' {
            out.push(c);
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < format.len() && format[j] == b'l' {
            j += 1;
        }
        match format.get(j) {
            Some(b'%') if j == i + 1 => out.push(b'%'),
            Some(b's') => {
                if let Some(EeScreensSeltArg::Text(t)) = next.next() {
                    out.extend_from_slice(t);
                }
            }
            Some(b'd') | Some(b'i') => {
                if let Some(EeScreensSeltArg::Number(n)) = next.next() {
                    out.extend_from_slice((*n as i32).to_string().as_bytes());
                }
            }
            Some(b'u') => {
                if let Some(EeScreensSeltArg::Number(n)) = next.next() {
                    out.extend_from_slice((*n as u32).to_string().as_bytes());
                }
            }
            Some(_) => out.extend_from_slice(&format[i..=j]),
            None => {
                out.extend_from_slice(&format[i..]);
                j = format.len();
            }
        }
        i = j + 1;
    }
    out
}

// ------------------------------------------------------------------------------------------------ the load thread

/// Return the references retained by the editor for messages that never ran.
pub(crate) fn discard(x: &mut Seltx, t: usize, item: Command) {
    let Command::Post { id, first, .. } = item else { return };
    let release = match id {
        MSG_POST_EVENT => EE_SCREENS_SELTX_RELEASE_EVENT,
        MSG_SHOW_LOADED => EE_SCREENS_SELTX_DEREFERENCE,
        _ => return,
    };
    st(x, release, t, first, 0);
}

/// Process one message per iteration with the editor's floating-point mode.
pub(crate) fn main(x: &mut Seltx, inbox: Inbox) {
    let t = inbox.id();
    st(x, EE_SCREENS_SELTX_R_FP_SET53, t, 0, 0);
    loop {
        let item = inbox.receive();
        if st(x, EE_SCREENS_SELTX_R_FP_IS53, t, 0, 0) == 0 {
            st(x, EE_SCREENS_SELTX_R_FP_SET53, t, 0, 0);
        }
        if st(x, EE_SCREENS_SELTX_R_FP_ROUNDING, t, 0, 0) != 0 {
            st(x, EE_SCREENS_SELTX_R_FP_ROUND0, t, 0, 0);
        }
        let mut done = false;
        match item {
            Some(Command::Post { id, first, second }) => {
                handle_message(x, t, id, first, second);
                done = matches!(id, MSG_QUIT | MSG_START_TEST | MSG_START_TEST2);
            }
            Some(Command::Barrier(reply)) => {
                let _ = reply.send(());
            }
            None => {}
        }
        st(x, EE_SCREENS_SELTX_R_SLEEP, t, 0, 0);
        if done {
            break;
        }
    }
    inbox.close();
    while let Some(item) = inbox.receive() {
        discard(x, t, item);
    }
}

/// `EESELoadThread::HandleMessage`.
pub fn handle_message(x: &mut Seltx, t: usize, message: u32, p1: usize, p2: usize) {
    match message {
        MSG_QUIT => {
            st(x, EE_SCREENS_SELTX_LEAVE_EDITOR, t, 0, 0);
        }
        MSG_GHOST => handle_402(x, t, p1 as u32, p2 as u32),
        MSG_LOAD_EPOCHS => handle_406(x, t, p1 as u32, p2 as u32),
        MSG_RELOAD_TECH => handle_403(x, t, p1 as u32, p2 != 0),
        MSG_START_TEST => {
            st(x, EE_SCREENS_SELTX_START_TEST, t, 0, 0);
        }
        MSG_POST_EVENT => {
            st(x, EE_SCREENS_SELTX_POST_EVENT, t, p1, 0);
            st(x, EE_SCREENS_SELTX_RELEASE_EVENT, t, p1, 0);
        }
        MSG_LOAD_TERRAIN => handle_408(x, t, p1 as u32, false),
        MSG_SHOW_LOADED => {
            st(x, EE_SCREENS_SELTX_SHOW_LOADED, t, p1, 0);
            st(x, EE_SCREENS_SELTX_DEREFERENCE, t, p1, 0);
        }
        MSG_START_TEST2 => {
            st(x, EE_SCREENS_SELTX_START_TEST2, t, 0, 0);
        }
        MSG_UNLOAD_EPOCHS => handle_407(x, t, p1 as u32, p2 as u32),
        MSG_UNLOAD_TERRAIN => handle_408(x, t, p1 as u32, true),
        _ => {}
    }
}

/// The player `index` read under the world's read lock.
fn locked_player(x: &mut Seltx, t: usize, index: u32) -> usize {
    st(x, EE_SCREENS_SELTX_READ_LOCK, t, 0, 0);
    let player = st(x, EE_SCREENS_SELTX_PLAYER, t, 0, index as i64) as usize;
    st(x, EE_SCREENS_SELTX_READ_UNLOCK, t, 0, 0);
    player
}

fn post_text(x: &mut Seltx, t: usize, text: &[u8]) {
    st_text(x, EE_SCREENS_SELTX_POST_TEXT, t, 0, 0, text);
}

/// The epoch `epoch`'s title string id (`EEEpochTitleID`).
fn epoch_title(epoch: u32) -> i64 {
    // Handle406 runs on the editor loader after locked_player releases its read lock.
    let _world = crate::gamecpp::WorldReadGuard::acquire();
    ee_sim::tech::tech_ids::ee_tech_epoch_title_id(epoch as i32) as i64
}

/// `Handle406`: the player's unit media and the first `count` epochs' tech media loaded, "Loading <epoch>" shown.
pub fn handle_406(x: &mut Seltx, t: usize, player_index: u32, count: u32) {
    let (mut format, mut text, mut name) = (Vec::new(), Vec::new(), Vec::new());
    let player = locked_player(x, t, player_index);
    get_string(EE_SCREENS_SELTX_IDS_LOADING_EPOCH_FOR_PLAYER, &mut format);
    let line =
        |name: &[u8]| c_format(&format, &[EeScreensSeltArg::Text(name), EeScreensSeltArg::Number(player_index as i64)]);
    if !format.is_empty() {
        get_string(epoch_title(0), &mut name);
        text = line(&name);
    }
    post_text(x, t, &text);
    st(x, EE_SCREENS_SELTX_LOAD_ALL_MEDIA, t, player, 0);
    for i in 0..count {
        if !format.is_empty() {
            get_string(epoch_title(i), &mut name);
            text = line(&name);
        }
        post_text(x, t, &text);
        st(x, EE_SCREENS_SELTX_TECH_LOAD_MEDIA, t, player, i as i64);
    }
    post_text(x, t, b"");
}

/// `Handle408`: a terrain type and its unit classes' media and buttons loaded ("Loading <terrain>" shown) or
/// unloaded for player 0.
pub fn handle_408(x: &mut Seltx, t: usize, terrain_index: u32, unload: bool) {
    let player = st(x, EE_SCREENS_SELTX_PLAYER, t, 0, 0) as usize;
    let mut media = TerrainMedia::default();
    let terrain =
        x(EE_SCREENS_SELTX_TERRAIN, [t, 0], [terrain_index as i64, 0], Transfer::Terrain(&mut media)) as usize;
    if terrain == 0 || st(x, EE_SCREENS_SELTX_MAP_EXISTS, t, 0, 0) == 0 {
        return;
    }
    let (mesh, class_media, buttons) = if unload {
        (EE_SCREENS_SELTX_TERRAIN_UNLOAD, EE_SCREENS_SELTX_UNLOAD_CLASS_MEDIA, EE_SCREENS_SELTX_UNLOAD_CLASS_BUTTONS)
    } else {
        let format = string(EE_SCREENS_SELTX_IDS_LOADING_TERRAIN);
        let name = string(i64::from(media.name_id));
        post_text(x, t, &c_format(&format, &[EeScreensSeltArg::Text(&name)]));
        (EE_SCREENS_SELTX_TERRAIN_LOAD, EE_SCREENS_SELTX_SET_CLASS_MEDIA, EE_SCREENS_SELTX_LOAD_CLASS_BUTTONS)
    };
    st(x, mesh, t, terrain, 0);
    for &class in media.classes.iter() {
        let class = i64::from(class);
        if st(x, EE_SCREENS_SELTX_CLASS, t, 0, class) != 0 {
            st(x, class_media, t, player, class);
            st(x, buttons, t, player, class);
        }
    }
    if !unload {
        post_text(x, t, b"");
    }
}

/// Same class-body selection as the simulation's IsLandBuilding dispatcher.
pub fn is_land_building(category: u32) -> bool {
    use ee_sim::units::cls_dispatch::{EE_UNITS_BODY_IS_LAND_BUILDING, EE_UNIT_CLASS_BODIES};
    matches!(EE_UNIT_CLASS_BODIES[EE_UNITS_BODY_IS_LAND_BUILDING].get(category as usize), Some(1 | 3))
}

/// `Handle402`: a unit class's media loaded for a player, its placement ghost made at the mouse (turned as the unit
/// tab's unless it is a land building), the media unloaded again.
pub fn handle_402(x: &mut Seltx, t: usize, class_index: u32, player_index: u32) {
    let (mut format, mut name, mut text) = (Vec::new(), Vec::new(), Vec::new());
    st(x, EE_SCREENS_SELTX_READ_LOCK, t, 0, 0);
    let mut class = PlacementClass::default();
    let exists = x(EE_SCREENS_SELTX_CLASS, [t, 0], [class_index as i64, 0], Transfer::Class(&mut class)) != 0;
    let player = st(x, EE_SCREENS_SELTX_PLAYER, t, 0, player_index as i64) as usize;
    st(x, EE_SCREENS_SELTX_READ_UNLOCK, t, 0, 0);
    if !exists || player == 0 {
        return;
    }
    get_string(EE_SCREENS_SELTX_IDS_LOADING_FOR_PLAYER, &mut format);
    get_string(class.name_id, &mut name);
    if !format.is_empty() {
        text = c_format(&format, &[EeScreensSeltArg::Text(&name), EeScreensSeltArg::Number(player_index as i64)]);
    }
    post_text(x, t, &text);
    let unit_type = class.unit_type;
    st(x, EE_SCREENS_SELTX_SET_CLASS_MEDIA, t, player, unit_type);
    let turned = !class.land_building;
    x(EE_SCREENS_SELTX_GHOST, [t, player], [unit_type, turned as i64], Transfer::None);
    st(x, EE_SCREENS_SELTX_UNLOAD_CLASS_MEDIA, t, player, unit_type);
    post_text(x, t, b"");
}

/// `Handle403`: the player's tech tree reloaded under the world's write lock, its pending and killed units settled.
pub fn handle_403(x: &mut Seltx, t: usize, player_index: u32, flag: bool) {
    st(x, EE_SCREENS_SELTX_WRITE_LOCK, t, 0, 0);
    let player = st(x, EE_SCREENS_SELTX_PLAYER, t, 0, player_index as i64) as usize;
    st(x, EE_SCREENS_SELTX_RELOAD_TECH, t, player, flag as i64);
    st(x, EE_SCREENS_SELTX_FLUSH_PLACEMENTS, t, 0, 0);
    st(x, EE_SCREENS_SELTX_ADD_PENDING, t, player, 0);
    st(x, EE_SCREENS_SELTX_REMOVE_KILLED, t, player, 0);
    st(x, EE_SCREENS_SELTX_RELEASE_PENDING, t, player, 0);
    st(x, EE_SCREENS_SELTX_WRITE_UNLOCK, t, 0, 0);
}

/// `Handle407`: the player's unit media and the first `count` epochs' tech media unloaded.
pub fn handle_407(x: &mut Seltx, t: usize, player_index: u32, count: u32) {
    let player = locked_player(x, t, player_index);
    st(x, EE_SCREENS_SELTX_UNLOAD_ALL_MEDIA, t, player, 0);
    for i in 0..count {
        st(x, EE_SCREENS_SELTX_TECH_UNLOAD_MEDIA, t, player, i as i64);
    }
}

// ------------------------------------------------------------------------------------------- the text actions

fn message(x: &mut Seltx, text: &[u8]) {
    st_text(x, EE_SCREENS_SELTX_MESSAGE, 0, 0, 0, text);
}

fn string(id: i64) -> Vec<u8> {
    let mut s = Vec::new();
    get_string(id, &mut s);
    s
}

/// `EESEIAExport::Virtual4`: the scenario's text written to the chosen file under its version header, the success
/// (and a changed file name) or a file error shown.
fn export(x: &mut Seltx, file: usize) {
    let mut error = Vec::new();
    if st(x, EE_SCREENS_SELTX_FOPEN_W, 0, file, 0) == 0 {
        st(x, EE_SCREENS_SELTX_REFRESH_GROUP, 0, 0, 0);
        if st(x, EE_SCREENS_SELTX_WRITE_HEADER, 0, file, 0) != 0 {
            if st(x, EE_SCREENS_SELTX_EXPORT_TEXT, 0, file, 0) != 0 {
                get_string(EE_SCREENS_SELTX_IDS_FILE_ERROR, &mut error);
                message(x, &error);
            } else {
                let mut text = string(EE_SCREENS_SELTX_IDS_FILE_EXPORTED_SUCCESSFULLY);
                if st(x, EE_SCREENS_SELTX_NAME_CHANGED, 0, file, 0) != 0 {
                    get_string(EE_SCREENS_SELTX_IDS_EXPORTED_FILE_NAME_HAS_CHANGED, &mut error);
                    text.push(b'\n');
                    text.extend_from_slice(&error);
                }
                st(x, EE_SCREENS_SELTX_SET_EXPORT_NAME, 0, file, 0);
                message(x, &text);
            }
            st(x, EE_SCREENS_SELTX_CLOSE, 0, file, 0);
            return;
        }
        st(x, EE_SCREENS_SELTX_CLOSE, 0, file, 0);
    }
    get_string(EE_SCREENS_SELTX_IDS_FILE_ERROR, &mut error);
    message(x, &error);
}

fn set_scenario_path(x: &mut Seltx, spec: usize, name: &[u8]) {
    st(x, EE_SCREENS_SELTX_SPEC_VOLUME, 0, spec, 0);
    st(x, EE_SCREENS_SELTX_SPEC_DIRECTORY, 0, spec, 0);
    st_text(x, EE_SCREENS_SELTX_SPEC_FILE, 0, spec, 0, name);
}

/// Bind the filename at the time of the click. A later edit must not change a pending answer.
fn scenario_spec(x: &mut Seltx, form: usize, spec: usize) -> Option<Vec<u8>> {
    let mut name = read_text(x, EE_SCREENS_SELTX_R_EDIT_TEXT, form, 0, EE_SCREENS_SELTX_LOCALIZATION_EDIT);
    if name.is_empty() {
        st_text(
            x,
            EE_SCREENS_SELTX_FORM_MESSAGE,
            form,
            0,
            0,
            &string(EE_SCREENS_SELTX_IDS_YOU_MUST_ENTER_FILE_NAME_BEFORE),
        );
        return None;
    }
    name.extend_from_slice(b".lcl");
    set_scenario_path(x, spec, &name);
    Some(name)
}

/// `EESEIEExport::ProcessEvent`: the export to `data\Scenarios\<name>.lcl`, asking first when the file exists; the
/// open's result (nonzero when the file was new).
pub fn export_event(x: &mut Seltx, form: usize) -> i64 {
    let spec = st(x, EE_SCREENS_SELTX_SPEC_NEW, 0, 0, 0) as usize;
    let mut result = 0;
    if let Some(file) = scenario_spec(x, form, spec) {
        result = st(x, EE_SCREENS_SELTX_FOPEN_R, 0, spec, 0);
        if result == 0 {
            st(x, EE_SCREENS_SELTX_CLOSE, 0, spec, 0);
            Localization::Export(file).submit(x, Some(&string(EE_SCREENS_SELTX_IDS_REPLACE_FILE_ON_DISK)));
        } else {
            Localization::Export(file).submit(x, None);
        }
    }
    st(x, EE_SCREENS_SELTX_SPEC_DELETE, 0, spec, 0);
    result
}

/// `EESEIEImport::ProcessEvent`: asks to confirm the import of `data\Scenarios\<name>.lcl` (validating first);
/// the open's result.
pub fn import_event(x: &mut Seltx, form: usize) -> i64 {
    let spec = st(x, EE_SCREENS_SELTX_SPEC_NEW, 0, 0, 0) as usize;
    let mut result = 0;
    if let Some(file) = scenario_spec(x, form, spec) {
        result = st(x, EE_SCREENS_SELTX_FOPEN_R, 0, spec, 0);
        if result == 0 {
            let text = string(EE_SCREENS_SELTX_IDS_IMPORTING_FILE_REPLACES_ALL_TEXT);
            Localization::Import { file, validate: true }.submit(x, Some(&text));
            st(x, EE_SCREENS_SELTX_CLOSE, 0, spec, 0);
        } else {
            st_text(x, EE_SCREENS_SELTX_FORM_MESSAGE, form, 0, 0, &string(EE_SCREENS_SELTX_IDS_FILE_NAME_NOT_FOUND));
        }
    }
    st(x, EE_SCREENS_SELTX_SPEC_DELETE, 0, spec, 0);
    result
}

/// The `{Version_n}` header's number: the text after the first `{Version_` up to the next `}`, `None` without both.
pub fn header_version(line: &[u8]) -> Option<u32> {
    const TAG: &[u8] = b"{Version_";
    let start = line.windows(TAG.len()).position(|w| w == TAG)? + TAG.len();
    let rest = &line[start..];
    let end = rest.iter().position(|&c| c == b'}')?;
    Some(atoi(&rest[..end]) as u32)
}

/// `EESEIAImport::Virtual4`: the trigger text read from the file after its version header is checked; a validation
/// run lists the errors and asks to import anyway; the file closed on every path.
fn import(x: &mut Seltx, file: usize, name: &[u8], validate: bool) {
    let mut line = Vec::new();
    if st(x, EE_SCREENS_SELTX_FOPEN_R, 0, file, 0) == 0 {
        let mut buffer = [0u8; LINE_BUFFER];
        let read = x(EE_SCREENS_SELTX_FGETS, [0, file], [0; 2], Transfer::Line(&mut buffer)) != 0;
        line = if read {
            buffer[..buffer.iter().position(|&c| c == 0).unwrap_or(LINE_BUFFER)].to_vec()
        } else {
            Vec::new()
        };
        if let Some(version) = header_version(&line) {
            if version <= st(x, EE_SCREENS_SELTX_TEXT_VERSION, 0, 0, 0) as u32 {
                let failed =
                    x(EE_SCREENS_SELTX_IMPORT_TEXT, [0, file], [version as i64, validate as i64], Transfer::None) != 0;
                if failed {
                    if validate {
                        get_string(EE_SCREENS_SELTX_IDS_FOLLOWING_ERRORS_OCCURRED_WHILE_IMPORTING, &mut line);
                        line.extend_from_slice(b"\n\n");
                        let mut i = 0;
                        while i < st(x, EE_SCREENS_SELTX_ERROR_COUNT, 0, 0, 0) {
                            line.extend_from_slice(&read_text(x, EE_SCREENS_SELTX_ERROR, 0, 0, i));
                            line.extend_from_slice(b"\n\n");
                            i += 1;
                        }
                        Localization::Import { file: name.to_vec(), validate: false }.submit(x, Some(&line));
                    }
                } else {
                    message(x, &string(EE_SCREENS_SELTX_IDS_FILE_IMPORTED_SUCCESSFULLY));
                }
                st(x, EE_SCREENS_SELTX_RESUME_GROUP, 0, 0, 0);
                st(x, EE_SCREENS_SELTX_CLOSE, 0, file, 0);
                return;
            }
        }
        get_string(EE_SCREENS_SELTX_IDS_LCL_FILE_HAS_INVALID_VERSION, &mut line);
    } else {
        get_string(EE_SCREENS_SELTX_IDS_FILE_ERROR, &mut line);
    }
    st(x, EE_SCREENS_SELTX_CLOSE, 0, file, 0);
    message(x, &line);
}

#[cfg(test)]
#[path = "editor_selt_tests.rs"]
mod tests;
