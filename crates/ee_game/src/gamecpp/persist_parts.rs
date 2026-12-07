//! The save's other chunks (game core lane, round 9): the players' (was EEPPlayerHelper.cpp, 0x14b22d..0x14b7a5:
//! the slot count, the local player, each player with its type and, for a computer player, its engine, AI id, the
//! next engine's state and the per-unit Lua state), the header's (EEPSaveGameHeader.cpp, 0x14b7a5..0x14bd64), the
//! multiplayer state's (EEPMultiplayerHelper.cpp: the physics and the network's tick counters), the calamities'
//! (EEPCalamityHelper.cpp: the active calamities and the contagions) and the checksum's (EEPChecksum.cpp). Each C++
//! call or member is a case of EEPPlayerHelper.cpp's `EEPHelpersOp` or EESaveLoad.cpp's `EECore9OpC`
//! ([`super::EeGameCpp`]'s lane C section); the methods forward here.

#![allow(non_snake_case)]
// the C++'s `inMajorVersion <= 0` on unsigned versions, kept as written
#![allow(clippy::unnecessary_cast, clippy::absurd_extreme_comparisons)]

use crate::gamecpp::{cpo, pobj};
use std::ffi::{c_void, CStr};

use ee_base::error::checksum::EeErrorChecksum;
use ee_base::ustring::{ee_ustring_save_file, EeUString, EeUStringObj, EeUWideStringObj};
use ee_sim::tech::calamity_record::EeCalamityFields;
use ee_sim::units::player_lists::{player_op, ListOp, EE_UNITS_LISTS_ALLIES};

use super::persistent::{Pf, PF_FAILED, PF_OK};
use super::{Owned, O, P};
use crate::physics;
use ee_net::net::ffi_comms::EeNetCommsField;
use ee_net::net::ffi_server::{EeNetSvGet, EeNetSvSet};

/// `EEPPlayerHelper`'s members from `mLocalPlayerIndex` (+0x18) to `mLoaded` (+0x21).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EePPlayerHelperFields {
    pub mLocalPlayerIndex: u32,
    pub mMaxPlayers: u32,
    pub mIsForLoading: bool,
    pub mLoaded: bool,
}

/// `kEECPEngineClassic`, `kEECPEngineNext` (cp_engine.rs).
const PP_ENGINE_CLASSIC: u8 = crate::cp_engine::EECPEngineKind::kEECPEngineClassic as u8;
const PP_ENGINE_NEXT: u8 = crate::cp_engine::EECPEngineKind::kEECPEngineNext as u8;
/// The bytes a saved script state may hold (64 MB).
const PP_STATE_LIMIT: u32 = 64 << 20;
/// The error of a helper not loaded (GetLocalPlayerIndex, GetPlayers).
const PP_NOT_LOADED: i64 = 13;

/// `EEPPlayerHelper` (player/tech round 12: a Rust allocation; the class and ee/EEPPlayerHelper.h went): the tag,
/// the saved players and the plain members.
#[repr(C)]
pub(super) struct PlayerChunk {
    tag: i32,
    players: Vec<P>,
    fields: EePPlayerHelperFields,
}

/// A new players chunk: for saving, the world's players (`from_world`), else for loading (three slots, local
/// player 0).
pub(super) fn new_players(from_world: bool) -> P {
    let p = Box::into_raw(Box::new(PlayerChunk {
        tag: super::persist_save::PS_TAG_PLAYERS as i32,
        players: Vec::new(),
        fields: EePPlayerHelperFields { mLocalPlayerIndex: 0, mMaxPlayers: 3, mIsForLoading: true, mLoaded: false },
    })) as P;
    if from_world {
        pph_from_world(p, super::records::g_world());
    }
    p
}

/// Frees a chunk [`new_players`] made.
///
/// # Safety
/// `p` came from [`new_players`] and is not used again.
pub(super) unsafe fn delete_players(p: P) {
    // SAFETY: the function's contract
    drop(unsafe { Box::from_raw(p as *mut PlayerChunk) });
}

fn chunk<'a>(helper: P) -> &'a mut PlayerChunk {
    // SAFETY: a live players chunk (its tag matched), used before the next call that changes it
    unsafe { &mut *(helper as *mut PlayerChunk) }
}

/// The players chunk's plain members.
pub(super) fn fields<'a>(helper: P) -> &'a mut EePPlayerHelperFields {
    &mut chunk(helper).fields
}

/// The players chunk's players (GetPlayers).
pub(super) fn players<'a>(helper: P) -> &'a mut Vec<P> {
    &mut chunk(helper).players
}

/// `ESVERIFY_AT` of the save and load bodies (the file was EESaveLoad.cpp's cases).
fn verify(ok: bool, line: u32, expression: &CStr) {
    if !ok {
        ee_base::error::verify_bytes(b"C:\\EEX\\Empire Earth\\Persistent\\EESaveLoad.cpp", line, expression.to_bytes());
    }
}

/// `gPhysics`.
fn physics() -> *mut c_void {
    super::globals::get!(gPhysics).cast()
}

/// `EEPPlayerHelper(EEWorld&)`: for saving, the world's existing players, slot count and current player.
fn pph_from_world(helper: P, w: P) {
    for i in 0..17 {
        let pl = crate::gamecpp::records::world_player(w, i as usize);
        if pl != 0 {
            players(helper).push(pl);
        }
    }
    let (current, max) =
        (crate::gamecpp::records::world(w).mCurrentPlayer, crate::gamecpp::records::world(w).mMaxPlayers);
    let f = fields(helper);
    f.mIsForLoading = false;
    f.mLocalPlayerIndex = current as u32;
    f.mLoaded = false;
    f.mMaxPlayers = max as u32;
}

/// `EEPPlayerHelper::GetLocalPlayerIndex`: the loaded local player index; 13 unless the chunk was loaded.
pub(super) fn pph_local_index(helper: P, out: &mut i32) -> i32 {
    let f = *fields(helper);
    if f.mIsForLoading && f.mLoaded {
        *out = f.mLocalPlayerIndex as i32;
        return PF_OK as i32;
    }
    PP_NOT_LOADED as i32
}

/// A length-prefixed byte block (a uint32 length, then the bytes; `limit` the most it may hold, `zero_fails` when 0 is
/// an error): the result and the bytes.
fn read_block(file: Pf, limit: u32, zero_fails: bool, fill: u8) -> (i64, Vec<u8>) {
    let mut len: u32 = 0;
    let mut r = file.read_ulong(&mut len);
    if r != PF_OK {
        return (r, Vec::new());
    }
    if zero_fails && (len == 0 || len > limit) {
        return (PF_FAILED, Vec::new());
    }
    if len == 0 {
        return (r, Vec::new());
    }
    if len > limit {
        return (PF_FAILED, Vec::new());
    }
    let mut bytes = vec![fill; len as usize];
    let (rr, read) = file.read_chars(bytes.as_mut_ptr(), len);
    r = rr;
    if r == PF_OK && read != len {
        r = PF_FAILED;
    }
    (r, bytes)
}

/// `EEPPlayerHelper::Load`: the slot count, the local player index and each player (human or computer), then each
/// player's ally list filled with the allies that share line of sight; the first read error.
pub(super) fn ee_gamecpp_pph_load(helper: *mut c_void, major: u32, minor: u32, file: *mut c_void) -> i32 {
    let (helper, file) = (helper as P, Pf(file as P));
    let mut r = PF_OK;
    if fields(helper).mIsForLoading {
        let mut count: u32 = 0;
        r = file.read_ulong(&mut count);
        if r == PF_OK {
            r = file.read_ulong(&mut fields(helper).mMaxPlayers);
            if r == PF_OK {
                r = file.read_ulong(&mut fields(helper).mLocalPlayerIndex);
                if r == PF_OK {
                    let mut i = 0;
                    while i < count && r == PF_OK {
                        r = load_player(helper, file, major, minor);
                        fields(helper).mLoaded = true;
                        i += 1;
                    }
                }
            }
        }
    }
    let list = players(helper).clone();
    for (i, &pi) in list.iter().enumerate() {
        for (j, &pj) in list.iter().enumerate() {
            // SAFETY: the player's record
            if j != i
                && ee_sim::world::player_fields::allied_with(pj as u64, pi as u64)
                && unsafe { (*crate::gamecpp::records::pl_saved(pj)).mSharedLOS }
            {
                player_op(pj as u64, EE_UNITS_LISTS_ALLIES, ListOp::Add(pi as u64));
            }
        }
    }
    r as i32
}

/// One player of Load: its type, the player made and loaded, a computer player's engine and AI (0.251, 0.253), the
/// next engine's state (0.252) and the per-unit Lua state (0.280).
fn load_player(helper: P, file: Pf, major: u32, minor: u32) -> i64 {
    let mut kind: i32 = 0;
    let mut r = file.read_long(&mut kind);
    if r != PF_OK {
        return r;
    }
    let pl = match kind {
        0 => super::player_alloc::new(super::player_alloc::NewKind::Human, 0, 0),
        1 => super::player_alloc::new(super::player_alloc::NewKind::Computer, 0, 0),
        3 => {
            verify(false, 251, c"false");
            0
        }
        _ => 0,
    };
    // an unknown player type (a corrupt save) makes no player: the load fails instead of calling through NULL
    r = if pl == 0 {
        PF_FAILED
    } else if ee_sim::units::player_kind::is_computer(pl as u64) {
        ee_sim::cp::player_game::ee_cp_pl_load(pl as u64, major, minor, file.0 as u64) as i64
    } else {
        super::player_hosts::player_load(pl, major as u32, minor as u32, file.0) as i64
    };
    let cp = if pl != 0 { pobj(pl).mComputerPlayer.raw() } else { 0 };
    // port: a computer player's engine from 0.251, from 0.253 the next engine's AI id after it; an AI the manifest
    // no longer lists fails the load; a seat saved with the deleted C++ classic plays the manifest's "classic"
    if r == PF_OK && kind == 1 && cp != 0 && (major > 0 || minor >= 251) {
        let mut engine = PP_ENGINE_CLASSIC;
        r = file.read_u8(&mut engine);
        cpo(cp).mEngine = PP_ENGINE_NEXT;
        if r == PF_OK && engine == PP_ENGINE_NEXT {
            let mut ai: Vec<u8> = b"boom".to_vec();
            if major > 0 || minor >= 253 {
                let (rr, bytes) = read_block(file, 64, true, 0);
                r = rr;
                if r == PF_OK {
                    ai = bytes;
                }
            }
            // SAFETY: the id's bytes
            if r == PF_OK
                && ai != b"none"
                && unsafe { crate::cp_engine::ee_cp_engine_by_id(ai.as_ptr(), ai.len()) }.is_null()
            {
                // SAFETY: the loaded player's record
                let id = unsafe { (*ee_sim::world::player_fields::rts_of(pl as u64)).mPlayerID };
                crate::ai_host::engine_log(&format!(
                    "the saved game's player {id} plays the AI '{}', which Data/ai/ais.json does not list: the game cannot be loaded",
                    String::from_utf8_lossy(&ai)
                ));
                r = PF_FAILED;
            }
            if r == PF_OK {
                crate::ai_host::set_ai(cp as *mut c_void, &ai);
            }
        }
    }
    // port: from 0.252 the next engine's state and its script's memory (0 for none)
    if r == PF_OK && kind == 1 && cp != 0 && (major > 0 || minor >= 252) {
        let (rr, bytes) = read_block(file, PP_STATE_LIMIT, false, 0);
        r = rr;
        if r == PF_OK
            && !bytes.is_empty()
            && !ee_sim::ai::next_game::next_load(ee_sim::ai::CpHandle::from(cp as u64), &bytes)
        {
            r = PF_FAILED;
        }
    }
    // port: from 0.280 the per-unit Lua interface's state (0 for none; EESaveHasUnitsLuaState)
    if r == PF_OK && kind == 1 && cp != 0 && ee_sim::save_versions::EESaveHasUnitsLuaState(major, minor) {
        let (rr, bytes) = read_block(file, PP_STATE_LIMIT, false, b' ');
        r = rr;
        if r == PF_OK
            && !bytes.is_empty()
            && !ee_sim::ai::units_bind::units_load(ee_sim::ai::CpHandle::from(cp as u64), &bytes)
        {
            r = PF_FAILED;
        }
    }
    if r == PF_OK {
        players(helper).push(pl);
    }
    r
}

fn write_block(file: Pf, bytes: &[u8]) -> i64 {
    let mut r = file.write_ulong(bytes.len() as u32);
    if r == PF_OK && !bytes.is_empty() {
        r = file.write_chars(bytes);
    }
    r
}

/// `EEPPlayerHelper::Save`: the player count, slot count, local player index and each player with its type (and a
/// computer player's engine, AI id, next engine's state and per-unit Lua state); fails for a loading chunk or no
/// players.
pub(super) fn ee_gamecpp_pph_save(helper: *mut c_void, major: u32, minor: u32, file: *mut c_void) -> i32 {
    let (helper, file) = (helper as P, Pf(file as P));
    let count = players(helper).len() as u32;
    let f = *fields(helper);
    if f.mIsForLoading || count == 0 {
        return PF_FAILED as i32;
    }
    let mut r = file.write_ulong(count);
    if r != PF_OK {
        return r as i32;
    }
    r = file.write_ulong(f.mMaxPlayers);
    if r != PF_OK {
        return r as i32;
    }
    r = file.write_ulong(f.mLocalPlayerIndex);
    if r != PF_OK {
        return r as i32;
    }
    let mut i = 0;
    while i < count && r == PF_OK {
        let pl = players(helper)[i as usize];
        let kind = player_type(pl);
        r = file.write_long(kind);
        if r == PF_OK {
            r = if ee_sim::units::player_kind::is_computer(pl as u64) {
                ee_sim::cp::player_game::ee_cp_pl_save(pl as u64, major, minor, file.0 as u64) as i64
            } else {
                super::player_hosts::player_save(pl, major as u32, minor as u32, file.0) as i64
            };
        }
        let cp = pobj(pl).mComputerPlayer.raw();
        if r == PF_OK && kind == 1 {
            // port: the computer player's engine (Load: from 0.251)
            r = file.write_u8(cpo(cp).mEngine);
        }
        if r == PF_OK && kind == 1 && cpo(cp).mEngine == PP_ENGINE_NEXT {
            // port: the next engine's AI id (Load: from 0.253)
            let mut ai = ee_sim::ai::next_game::engine_ai(cp as *mut c_void);
            if ai.is_empty() {
                ai = crate::ai_host::classic_ai_id().unwrap_or_else(|| b"none".to_vec());
            }
            r = write_block(file, &ai);
        }
        if r == PF_OK && kind == 1 {
            // port: the next engine's state (Load: from 0.252); a script's failure is logged, its state goes
            let mut bytes = Vec::new();
            ee_sim::ai::next_game::next_save(ee_sim::ai::CpHandle::from(cp as u64), &mut bytes);
            r = write_block(file, &bytes);
        }
        if r == PF_OK && kind == 1 {
            // port: the per-unit Lua interface's state (Load: from 0.280)
            let mut bytes = Vec::new();
            ee_sim::ai::units_bind::units_save(ee_sim::ai::CpHandle::from(cp as u64), &mut bytes);
            r = write_block(file, &bytes);
        }
        i += 1;
    }
    r as i32
}

/// GetPlayerType: 0 human, 1 computer, 3 both (asserts when neither).
fn player_type(pl: P) -> i32 {
    let computer = !pobj(pl).mComputerPlayer.is_null();
    let human = !pobj(pl).mHumanPlayer.is_null();
    verify(computer || human, 274, c"a[0] != 0");
    if computer && human {
        return 3;
    }
    if human {
        return 0;
    }
    1
}

// ---------------------------------------------------------------------------------------------- the header

/// `EEPSaveGameHeader`'s strings and numbers, its first base (player/tech round 10; the class has no vtable, so the
/// record is at the header's address). The game options, media strings and chunk tags are C++ members after it.
#[repr(C)]
pub struct EeGameSaveHeaderFields {
    /// "Load game name"
    pub mName: ee_base::ustring::EeUStringObj,
    /// "Load game description"
    pub mDescription: ee_base::ustring::EeUStringObj,
    pub mMajorVersion: u32,
    /// (LoadHeader: major 0 with minor < 0xc5 is too old)
    pub mMinorVersion: u32,
    pub mPlayerNames: ee_base::ustring::EeUStringObj,
    pub mDate: ee_base::ustring::EeUStringObj,
    pub mL4E4: u32,
    /// (3)
    pub mNumPlayers: u32,
    pub mChecksum: u32,
    /// the chunks' tags in save order (player/tech round 12: a Rust `Vec<c_long>` (was a C++ `std::vector<long>`),
    /// made by `hdr_init`, freed by [`ee_gamecpp_hdr_delete`])
    pub mChunkTypes: *mut c_void,
}

/// The header's chunk tags.
pub(crate) fn hdr_tags<'a>(header: P) -> &'a mut Vec<i32> {
    // SAFETY: a live header's list (made by its constructor)
    unsafe { &mut *((*hdr(header)).mChunkTypes as *mut Vec<i32>) }
}

/// `EEPSaveGameHeader` (player/tech round 13: a Rust allocation; its C++ constructor and destructor went): the
/// record, the game options (`EEGameOptions`), the scenario's seven media strings (`EESMMediaStrings`).
#[repr(C)]
struct HeaderM {
    base: EeGameSaveHeaderFields,
    options: super::global_objects::GameOptionsM,
    media: [super::global_objects::UWideStringM; 7],
}

// the options where the C++ class has them (EELobbyGlueHost.cpp's static_assert, won_glue.rs SAVE_HEADER_OPTIONS_AT)
const _: () = assert!(
    std::mem::offset_of!(HeaderM, options) == std::mem::size_of::<EeGameSaveHeaderFields>().div_ceil(8) * 8
        && std::mem::offset_of!(HeaderM, media)
            == std::mem::offset_of!(HeaderM, options) + std::mem::size_of::<super::global_objects::GameOptionsM>()
);

/// `&header->mGameOptions`.
pub(crate) fn hdr_options(header: P) -> P {
    header + std::mem::offset_of!(HeaderM, options)
}

/// `&header->mMediaStrings`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn hdr_media(header: P) -> P {
    header + std::mem::offset_of!(HeaderM, media)
}

/// The header's four strings (name, description, player names, date).
fn hdr_strings(header: P) -> [*mut EeUStringObj; 4] {
    let f = hdr(header);
    // SAFETY: the header's record (addresses only)
    unsafe {
        [
            std::ptr::addr_of_mut!((*f).mName),
            std::ptr::addr_of_mut!((*f).mDescription),
            std::ptr::addr_of_mut!((*f).mPlayerNames),
            std::ptr::addr_of_mut!((*f).mDate),
        ]
    }
}

/// `new EEPSaveGameHeader`: the members made in order (the strings, the options, the media strings), then the
/// constructor's body ([`hdr_init`]).
pub fn ee_gamecpp_hdr_new() -> *mut c_void {
    let l = std::alloc::Layout::new::<HeaderM>();
    // SAFETY: a non-zero size
    let header = unsafe { std::alloc::alloc_zeroed(l) } as P;
    if header == 0 {
        std::alloc::handle_alloc_error(l);
    }
    // SAFETY: the fresh header's zeroed members
    unsafe {
        for s in hdr_strings(header) {
            *s = EeUStringObj::new();
        }
        super::options::construct_in_place(hdr_options(header));
        for m in &mut (*(header as *mut HeaderM)).media {
            *m = EeUWideStringObj::new();
        }
        hdr_init(header);
    }
    header as *mut c_void
}

/// `delete header` of a header [`ee_gamecpp_hdr_new`] made (NULL: nothing): the chunk tags, then the members in
/// reverse order.
///
/// # Safety
/// `header` is NULL or a header [`ee_gamecpp_hdr_new`] made, not used after.
pub unsafe fn ee_gamecpp_hdr_delete(header: *mut c_void) {
    let header = header as P;
    if header == 0 {
        return;
    }
    // SAFETY: the function's contract
    unsafe {
        drop(Box::from_raw((*hdr(header)).mChunkTypes as *mut Vec<i32>));
        for m in (*(header as *mut HeaderM)).media.iter_mut().rev() {
            m.free();
        }
        super::options::destruct_in_place(hdr_options(header));
        for s in hdr_strings(header).into_iter().rev() {
            (*s).free();
        }
        std::alloc::dealloc(header as *mut u8, std::alloc::Layout::new::<HeaderM>());
    }
}

/// A header Rust makes and deletes when it goes (was `Owned::new(O::PsHeaderNew, O::PsHeaderDelete)`).
pub(crate) struct Header(pub P);

impl Header {
    pub(crate) fn new() -> Header {
        Header(ee_gamecpp_hdr_new() as P)
    }
}

impl Drop for Header {
    fn drop(&mut self) {
        // SAFETY: made by `new`, gone with the guard
        unsafe { ee_gamecpp_hdr_delete(self.0 as *mut c_void) };
    }
}

/// `new EEPSaveGameHeader` (the screens' shim; game_cpp.rs).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn hdr_new_usize() -> usize {
    ee_gamecpp_hdr_new() as usize
}

/// `delete header` (the screens' shim; game_cpp.rs).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn hdr_delete_usize(header: usize) {
    // SAFETY: the screens hand back a header they made with `hdr_new_usize`
    unsafe { ee_gamecpp_hdr_delete(header as *mut c_void) }
}

/// Header `header`'s record.
pub(crate) fn hdr(header: P) -> *mut EeGameSaveHeaderFields {
    header as *mut EeGameSaveHeaderFields
}

/// Header `header`'s record as a mutable reference.
pub(crate) fn hdr_mut<'a>(header: P) -> &'a mut EeGameSaveHeaderFields {
    // SAFETY: a live header's record
    unsafe { &mut *hdr(header) }
}

/// `EEPSaveGameHeader()`'s body (player/tech round 12: was EESaveLoad.cpp's): a placeholder name and description,
/// version 0.1, three players (the strings made by [`ee_gamecpp_hdr_new`]).
fn hdr_init(header: P) {
    let f = hdr_mut(header);
    f.mName.assign_str("Load game name");
    f.mDescription.assign_str("Load game description");
    f.mMajorVersion = 0;
    f.mL4E4 = 0;
    f.mChecksum = 0;
    f.mMinorVersion = 1;
    f.mNumPlayers = 3;
    f.mChunkTypes = Box::into_raw(Box::<Vec<i32>>::default()) as *mut c_void;
}

/// A header's string `s` loaded from (`save` false) or saved to `file` (`UString::Load` / `Save`).
fn hdr_string(s: &ee_base::ustring::EeUStringObj, file: Pf, save: bool) -> i64 {
    // SAFETY: the live header's string and the C++ file
    unsafe {
        if save {
            ee_base::ustring::ee_ustring_save_file(s.rec, file.0 as *mut c_void) as i64
        } else {
            ee_base::ustring::ee_ustring_load_file(s.rec, file.0 as *mut c_void) as i64
        }
    }
}

/// `EEPSaveGameHeader::Load`: the name and version part, then the body (a save older than 0.255 holds Windows-1252
/// text, converted as it loads); the first read error.
pub fn ee_gamecpp_hdr_load(header: *mut c_void, file: *mut c_void) -> i32 {
    let (header, file) = (header as P, Pf(file as P));
    let mut r = load_header(header, file);
    if r == PF_OK {
        let f = hdr_mut(header);
        let (maj, min) = (f.mMajorVersion, f.mMinorVersion);
        ee_base::ustring::ee_ustring_set_legacy_text_load(!ee_sim::save_versions::EESaveTextIsUtf8(maj, min));
        r = load_body(header, file);
        ee_base::ustring::ee_ustring_set_legacy_text_load(false);
    }
    r as i32
}

/// LoadHeader: the name, description and version; fails for saves older than 0.197.
fn load_header(header: P, file: Pf) -> i64 {
    let f = hdr_mut(header);
    let mut r = hdr_string(&f.mName, file, false);
    if r != PF_OK {
        return r;
    }
    r = hdr_string(&f.mDescription, file, false);
    if r != PF_OK {
        return r;
    }
    r = file.read_ulong(&mut f.mMajorVersion);
    if r != PF_OK {
        return r;
    }
    r = file.read_ulong(&mut f.mMinorVersion);
    if r == PF_OK && f.mMajorVersion <= 0 && f.mMinorVersion < 0xc5 {
        r = PF_FAILED;
    }
    r
}

/// `mMediaStrings.Load` / `Save` (ee_scenario entry.rs).
fn media_io(header: P, file: Pf, save: bool) -> i64 {
    #[cfg(not(test))]
    return ee_sim::scenario::entry::ee_scenario_en_media_io(
        hdr_media(header) as *mut c_void,
        file.0 as *mut c_void,
        save,
    ) as i64;
    #[cfg(test)]
    {
        let _ = (header, file, save);
        0
    }
}

/// LoadBody: the player names, date, game options, player count, chunk tags, media strings and checksum.
fn load_body(header: P, file: Pf) -> i64 {
    let mut r = hdr_string(&hdr_mut(header).mPlayerNames, file, false);
    if r == PF_OK {
        r = hdr_string(&hdr_mut(header).mDate, file, false);
    }
    if r == PF_OK {
        r = file.read_ulong(&mut hdr_mut(header).mL4E4);
    }
    if r == PF_OK {
        let (maj, min) = {
            let f = hdr_mut(header);
            (f.mMajorVersion, f.mMinorVersion)
        };
        r = super::options::ee_gamecpp_options_load(hdr_options(header) as *mut c_void, maj, min, file.0 as *mut c_void)
            as i64;
    }
    if r == PF_OK {
        r = file.read_ulong(&mut hdr_mut(header).mNumPlayers);
    }
    if r == PF_OK {
        hdr_tags(header).clear();
        let mut count: i32 = 0;
        r = file.read_long(&mut count);
        if r == PF_OK {
            let mut i = 0;
            while i < count && r == PF_OK {
                let mut value: u32 = 0;
                r = file.read_ulong(&mut value);
                if r == PF_OK {
                    hdr_tags(header).push(value as i32);
                }
                i += 1;
            }
            if r == PF_OK {
                r = media_io(header, file, false);
                if r == PF_OK {
                    r = file.read_ulong(&mut hdr_mut(header).mChecksum);
                }
            }
        }
    }
    r
}

/// `EEPSaveGameHeader::LoadFromFile`: a save file opened, copied into memory and its header read from there.
pub fn ee_gamecpp_hdr_load_from_file(header: *mut c_void, file: *mut c_void) -> i32 {
    let (header, file) = (header as P, file as P);
    let memory = super::persistent::MemFile::new(1000, 1);
    let mut r = Pf(file).open(1);
    if r != PF_OK {
        return r as i32;
    }
    r = memory.load(file);
    if r == PF_OK {
        Pf(file).close();
        r = ee_gamecpp_hdr_load(header as *mut c_void, memory.0 as *mut c_void) as i64;
        Pf(memory.0).close();
    }
    r as i32
}

/// `EEPSaveGameHeader::Save`: the name and version part, then the body; the first write error.
pub fn ee_gamecpp_hdr_save(header: *mut c_void, file: *mut c_void) -> i32 {
    let (header, file) = (header as P, Pf(file as P));
    // the header part
    let mut r = hdr_string(&hdr_mut(header).mName, file, true);
    if r != PF_OK {
        return r as i32;
    }
    r = hdr_string(&hdr_mut(header).mDescription, file, true);
    if r != PF_OK {
        return r as i32;
    }
    r = file.write_ulong(hdr_mut(header).mMajorVersion);
    if r == PF_OK {
        r = file.write_ulong(hdr_mut(header).mMinorVersion);
    }
    if r != PF_OK {
        return r as i32;
    }
    // the body
    r = hdr_string(&hdr_mut(header).mPlayerNames, file, true);
    if r != PF_OK {
        return r as i32;
    }
    r = hdr_string(&hdr_mut(header).mDate, file, true);
    if r != PF_OK {
        return r as i32;
    }
    r = file.write_ulong(hdr_mut(header).mL4E4);
    if r != PF_OK {
        return r as i32;
    }
    r = super::options::ee_gamecpp_options_save(hdr_options(header) as *mut c_void, file.0 as *mut c_void) as i64;
    if r != PF_OK {
        return r as i32;
    }
    r = file.write_ulong(hdr_mut(header).mNumPlayers);
    if r != PF_OK {
        return r as i32;
    }
    let tags = hdr_tags(header).clone();
    r = file.write_long(tags.len() as i32);
    if r != PF_OK {
        return r as i32;
    }
    for tag in tags {
        if r != PF_OK {
            break;
        }
        r = file.write_ulong(tag as u32);
    }
    if r != PF_OK {
        return r as i32;
    }
    r = media_io(header, file, true);
    if r == PF_OK {
        r = file.write_ulong(hdr_mut(header).mChecksum);
    }
    r as i32
}

// ---------------------------------------------------------------------------------------------- the multiplayer state

/// `EEPMultiplayerHelper::Load`: the physics state and the eight network tick counters; only the server's or client's
/// physics tick restored from them; the first read error.
pub fn ee_gamecpp_pmh_load(major: u32, minor: u32, file: *mut c_void) -> i32 {
    let file = Pf(file as P);
    // the message number, the client's CT and PT, the communications' CT and last tick, the server's last CT, CT, PT
    let mut v: [u32; 8] = [0; 8];
    // SAFETY: the game's physics and the live file (EEPhysics::Load)
    let mut r = physics::physics_load(physics() as usize, file.0, (major as u32, minor as u32)) as i64;
    for x in v.iter_mut() {
        if r != PF_OK {
            break;
        }
        r = file.read_ulong(x);
    }
    if r == PF_OK && super::net::present() {
        let comms = super::net::global();
        if comms.server != 0 {
            comms.sv_set(EeNetSvSet::CurrentPhysicsTick, v[7] as u32);
        } else {
            ee_net::net::ffi_client::ee_net_cl_set_current_physics_tick(comms.client, v[2] as u32);
        }
    }
    r as i32
}

/// `EEPMultiplayerHelper::Save`: the physics state and the server's or client's network tick counters (nothing for
/// versions up to 0.12); the first write error.
pub fn ee_gamecpp_pmh_save(major: u32, minor: u32, file: *mut c_void) -> i32 {
    let file = Pf(file as P);
    if major <= 0 && minor <= 12 {
        return PF_OK as i32;
    }
    let mut v: [u32; 8] = [0; 8];
    let comms = super::net::global();
    v[3] = comms.get(EeNetCommsField::CtsProcessed) as u32;
    // GetLastTickReceived: the field's `long` (-2 before the connection, -1 none) as an unsigned long
    v[4] = comms.get(EeNetCommsField::LastTickReceived) as i32 as i32 as u32;
    if comms.server != 0 {
        v[5] = comms.sv_get(EeNetSvGet::LastCtMessageId) as u32;
        v[6] = comms.current_ct() as u32;
        v[7] = comms.sv_get(EeNetSvGet::CurrentPhysicsTick) as u32;
        v[0] = ee_net::net::ffi_server::ee_net_sv_message_manager_current_number(comms.server) as u32;
    } else {
        v[1] = comms.current_ct() as u32;
        v[2] = ee_net::net::ffi_client::ee_net_cl_current_physics_tick(comms.client) as u32;
    }
    // SAFETY: as Load's (EEPhysics::Save)
    let mut r = physics::physics_save(physics() as usize, file.0) as i64;
    for &x in v.iter() {
        if r != PF_OK {
            return r as i32;
        }
        r = file.write_ulong(x);
    }
    r as i32
}

// ---------------------------------------------------------------------------------------------- the calamities

fn cal<'a>(calamity: P) -> &'a mut EeCalamityFields {
    // SAFETY: a live calamity's record, used before the next C++ call that changes it
    unsafe { &mut *crate::gamecpp::records::cal_fields(calamity) }
}

/// `EEPCalamityHelper::Load`: the active calamities, then the contagion manager; the contagion manager's error.
pub fn ee_gamecpp_pch_load(helper: *mut c_void, major: u32, minor: u32, file: *mut c_void) -> i32 {
    let (helper, file) = (helper as P, Pf(file as P));
    let list = pch(helper).calamities_new();
    let mut count: i32 = 0;
    file.read_long(&mut count);
    for _ in 0..count {
        let calamity = crate::gamecpp::calamity_objects::calamity_new(0, 0, false);
        // SAFETY: a new calamity and the open file (EECalamity::Load)
        unsafe { super::calamity_io::ee_gamecpp_calamity_io(calamity as *mut c_void, file.0 as *mut c_void, true) };
        list.push(calamity);
    }
    // the chunk's contagion manager and the open file (EEContagionManager::Load)
    pch(helper).contagion_manager().load(
        &mut ee_sim::tech::contagion_store_ffi::CppWorld,
        file.0 as u64,
        major,
        minor,
        ee_sim::save_versions::EESaveHasContagionCounter(major, minor),
    )
}

/// `EEPCalamityHelper::RepairPointers`: the loaded calamities reconnected to their caster and target units and their
/// media loaded (those whose units are gone deleted); then the contagions reconnected.
pub fn ee_gamecpp_pch_repair(helper: *mut c_void) -> i32 {
    let helper = helper as P;
    let Some(list) = pch(helper).calamities() else {
        return 0;
    };
    for slot in list.iter_mut() {
        let calamity = *slot;
        let mut error = 0;
        let class = super::records::cal_links(calamity).mClass as P;
        if class == 0 {
            error = 3;
        }
        let caster_id = cal(calamity).mOriginatingUnitID;
        let caster = crate::gamecpp::gameops_direct::world_unit(0, &[caster_id as i64], &[]) as usize;
        super::calamity_objects::ee_gamecpp_calamity_set_unit(calamity as *mut c_void, caster as *mut c_void, false);
        if caster == 0 {
            if caster_id as u32 == u32::MAX {
                crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_media_list(
                    class as *mut c_void,
                    ee_sim::tech::calamity_class::EE_CALAMITY_MEDIA_LOAD,
                    crate::gamecpp::records::g_player(0) as *mut c_void,
                    false,
                );
            } else {
                error = 9;
            }
        } else {
            crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_media_list(
                class as *mut c_void,
                ee_sim::tech::calamity_class::EE_CALAMITY_MEDIA_LOAD,
                crate::gamecpp::gameops_direct::un_player(caster, &[], &[]) as usize as *mut c_void,
                false,
            );
        }
        if cal(calamity).mHasTargetUnit {
            let target =
                crate::gamecpp::gameops_direct::world_unit(0, &[cal(calamity).mTargetUnitID as i64], &[]) as usize;
            super::calamity_objects::ee_gamecpp_calamity_set_unit(
                calamity as *mut std::ffi::c_void,
                target as *mut std::ffi::c_void,
                true,
            );
            if target == 0 {
                error = 3;
            }
        }
        if error == 0 {
            super::calamity_objects::ee_gamecpp_calamity_play_sound(calamity as *mut c_void);
        } else {
            super::calamity_objects::ee_gamecpp_calamity_delete(calamity as *mut c_void);
            *slot = 0;
        }
    }
    let ids: Vec<u64> = list.iter().map(|&c| c as u64).collect();
    // the chunk's contagion manager (EEContagionManager::RestorePointers)
    pch(helper).contagion_manager().restore(&mut ee_sim::tech::contagion_store_ffi::CppWorld, &ids);
    0
}

/// `EEPCalamityHelper::Save`: the calamity manager's active calamities (with their current target ids) and the world's
/// contagions.
pub fn ee_gamecpp_pch_save(major: u32, minor: u32, file: *mut c_void) -> i32 {
    let file = Pf(file as P);
    let active = crate::gamecpp::calamity_objects::calamity_manager();
    verify(active != 0, 334, c"a[0] != 0");
    if active == 0 {
        return 0;
    }
    let list = crate::gamecpp::calamity_objects::mgr(active).mCalamities.clone();
    file.write_long(list.len() as i32);
    for calamity in list {
        let calamity = calamity as P;
        let mut offset: i32 = 0;
        // SAFETY: the live manager, the calamity's class, our out value
        let found = unsafe {
            crate::gamecpp::calamity_objects::ee_gamecpp_calamity_index(
                active as *mut c_void,
                super::records::cal_links(calamity).mClass as *mut c_void,
                true,
                &mut offset,
            )
        };
        verify(
            found,
            349,
            c"EECalamityManager::Instance()->GetCalamityClassOffsetToSave(theCurrentCalamityClass, theCurrentClassOffset)",
        );
        let target = super::records::cal_links(calamity).mTargetUnit as P;
        let id = if target != 0 {
            // SAFETY: the target's record
            unsafe { (*crate::gamecpp::records::un_rts(target)).mUnitID }
        } else {
            u32::MAX
        };
        cal(calamity).mTargetUnitID = id;
        // SAFETY: a live calamity and the open file (EECalamity::Save)
        unsafe { super::calamity_io::ee_gamecpp_calamity_io(calamity as *mut c_void, file.0 as *mut c_void, false) };
    }
    // the world's contagions (gWorld.GetContagionManager(): its calamity chunk's)
    let world_helper = super::records::world(super::records::g_world()).mCalamityHelper as P;
    // the world's chunk's contagion manager and the open file (EEContagionManager::Save)
    pch(world_helper).contagion_manager().save(
        &mut ee_sim::tech::contagion_store_ffi::CppWorld,
        file.0 as u64,
        ee_sim::save_versions::EESaveHasContagionCounter(major, minor),
    )
}

// ---------------------------------------------------------------------------------------------- the checksum

/// `EEPCalamityHelper` (player/tech round 12: a Rust allocation; units round 22: its C++ header and the world's
/// GetContagionManager went, the C++ names it only as `class EEPCalamityHelper*`): the tag, the loaded calamities (null until a load; were a C++
/// `std::vector<EECalamity*>*`) and the contagion manager (the chunk's own; None only while it is deleted).
#[repr(C)]
pub(super) struct PchRecord {
    tag: i32,
    calamities: Option<Vec<P>>,
    contagion: Option<Box<ContagionManager>>,
}

type ContagionManager = ee_sim::tech::contagion_store::EeContagionManager;

impl PchRecord {
    /// The loaded calamities (`*mCalamities`), if any.
    pub(super) fn calamities(&mut self) -> Option<&mut Vec<P>> {
        self.calamities.as_mut()
    }
    /// The list deleted (not its calamities) and a new empty one made (Load's clear and new).
    fn calamities_new(&mut self) -> &mut Vec<P> {
        self.calamities.insert(Vec::new())
    }
    /// The contagion manager (`mContagionManager`).
    pub(super) fn contagion_manager(&mut self) -> &mut ContagionManager {
        self.contagion.as_mut().expect("a chunk always holds its manager")
    }
    /// The destructor's part (`clear`: the calamity list and the contagion manager deleted) and the constructor's
    /// (`fresh`: a new contagion manager); Reset does both.
    pub(super) fn reset(&mut self, clear: bool, fresh: bool) {
        if clear {
            self.calamities = None;
            self.contagion = None;
        }
        if fresh {
            self.contagion = Some(Box::default());
        }
    }
}

/// A new calamity chunk (`new EEPCalamityHelper`): no calamities, a new contagion manager.
pub(super) fn new_calamities() -> P {
    let mut c =
        Box::new(PchRecord { tag: super::persist_save::PS_TAG_CALAMITIES as i32, calamities: None, contagion: None });
    c.reset(false, true);
    Box::into_raw(c) as P
}

/// `delete` of a calamity chunk [`new_calamities`] made (nothing for null).
pub(super) fn delete_calamities(helper: P) {
    if helper != 0 {
        // SAFETY: made by `new_calamities`, freed once
        let mut c = unsafe { Box::from_raw(helper as *mut PchRecord) };
        c.reset(true, false);
    }
}

/// A live calamity helper's members.
pub(super) fn pch<'a>(helper: P) -> &'a mut PchRecord {
    // SAFETY: the callers' live helper
    unsafe { &mut *(helper as *mut PchRecord) }
}

fn checksum_set_mut<'a>(chunk: P) -> &'a mut EeErrorChecksum {
    // SAFETY: a live checksum chunk's ESChecksum::mRust (after the tag; EESaveLoad.cpp's static_assert)
    unsafe { &mut **(chunk as *const *mut EeErrorChecksum).add(1) }
}

/// `EEPChecksum::Load`: the verbose flag and the described checksum entries; the first read error.
pub fn ee_gamecpp_pc_load(chunk: *mut c_void, file: *mut c_void) -> i32 {
    let (chunk, file) = (chunk as P, Pf(file as P));
    let set = checksum_set_mut(chunk);
    set.clear();
    let mut verbose = false;
    let mut r = file.read_bool(&mut verbose);
    if r != PF_OK {
        return r as i32;
    }
    set.verbose = verbose;
    let mut count: i32 = 0;
    r = file.read_long(&mut count);
    if r != PF_OK {
        return r as i32;
    }
    let description = Owned::new(O::UStrNew, O::UStrFree);
    let mut i = 0;
    while i < count && r == PF_OK {
        // SAFETY: a live string and the load's live file
        r = unsafe {
            ee_base::ustring::ee_ustring_load_file(super::wstr::narrow::state(description.0), file.0 as *mut c_void)
        } as _;
        if r != PF_OK {
            i += 1;
            continue;
        }
        let mut value: u32 = 0;
        r = file.read_ulong(&mut value);
        if r == PF_OK {
            // SAFETY: the description's text (a live C++ `UString`), live until the next change of the string
            let bytes = unsafe { CStr::from_ptr((*(description.0 as *const EeUStringObj)).string()).to_bytes() };
            set.push(bytes, value);
        }
        i += 1;
    }
    r as i32
}

/// `EEPChecksum::Save`: the verbose flag and the described checksum entries; the first write error.
pub fn ee_gamecpp_pc_save(chunk: *mut c_void, file: *mut c_void) -> i32 {
    let (chunk, file) = (chunk as P, Pf(file as P));
    let set = checksum_set_mut(chunk);
    let count = set.entries.len();
    let mut r = file.write_bool(set.verbose);
    if r != PF_OK {
        return r as i32;
    }
    r = file.write_long(count as i32);
    if r != PF_OK {
        return r as i32;
    }
    let mut i = 0;
    while i < count && r == PF_OK {
        let entry = &set.entries[i];
        let mut us = EeUString::from_bytes(&entry.description);
        // SAFETY: live string saved to the live file
        r = unsafe { ee_ustring_save_file(&us, file.0 as *mut c_void) } as i64;
        us.free_buffer();
        if r == PF_OK {
            r = file.write_ulong(entry.checksum);
        }
        i += 1;
    }
    r as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_helper_fields_mirror_the_class() {
        let l = std::mem::size_of::<u32>();
        let f = EePPlayerHelperFields::default();
        let base = &f as *const _ as usize;
        assert_eq!(&f.mLoaded as *const _ as usize - base, 2 * l + 1);
    }

    #[test]
    fn the_engines_and_limits() {
        assert_eq!((PP_ENGINE_CLASSIC, PP_ENGINE_NEXT), (0, 1));
        assert_eq!(PP_STATE_LIMIT, 64 * 1024 * 1024);
    }
}
