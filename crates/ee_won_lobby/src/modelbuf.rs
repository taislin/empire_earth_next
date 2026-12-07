//! The lobby model's buffers (LobbyModelHost.cpp, R6 WON round 33): a game's listing summary written and read, its
//! details read, the join request, the host's join check and reply, the joiner's reading of the reply, the join
//! statuses' texts and a player's bytes, in Rust over one-statement C++ ops (`BufHost` in
//! LobbyModelHost.cpp), in the original's order. The bytes are staging.rs's; the buffers, the game's hooks and the
//! model objects stay the C++ ones (the ops hold them by pointer; a local buffer, iterator or list is made, held
//! and released by ops where the local was made and went out of scope).
//!
//! A `ReadBufferException` never unwinds through this code: the read ops catch it and answer `THREW`, and the Rust
//! takes the original's catch branch.
//!
//! Reach: the LAN game writes and reads summaries, sends, admits and answers a join, reads the reply and the
//! players' bytes; the refusals (a full or running game, a duplicate name, a short request, the
//! game code's refusal), a short reply, a details read and the status texts run only in won_lobby33_test's golden
//! cases.

use std::ffi::c_void;

use ee_won_net::buffer::{EeWonReadBuffer, EeWonWriteBuffer};

/// The host's ops: each one statement.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonModelBufOp {
    /// `rb->pos()`.
    BufPos = 1,
    /// `rb->data()`.
    BufData,
    /// `rb->length()`.
    BufLength,
    /// `rb->SetPos((int)b)`.
    BufSetPos,
    /// `return ReadOr([&] { return (intptr_t)rb->ReadShort(); });`.
    ReadShort,
    /// `return ReadOr([&] { return (intptr_t)rb->ReadBool(); });`.
    ReadBool,
    /// `new WriteBuffer(0, true)`.
    WriteNew,
    /// `delete wb`.
    WriteFree,
    /// `wb->AppendBytes(reinterpret_cast<const void*>(b), (unsigned long)c)`.
    AppendBytes,
    /// `wb->AppendByte((unsigned char)b)`.
    AppendByte,
    /// `wb->AppendShort((short)b)`.
    AppendShort,
    /// `wb->SetShort((unsigned long)b, (short)c)`.
    SetShort,
    /// `HeldConst(wb->ToByteBuffer(true).get())`.
    ToByteBuffer,
    /// `reinterpret_cast<RefCount*>(a)->Release()`.
    Release,
    /// `Held(new GUIStringData(UnitsText(reinterpret_cast<const uint16_t*>(a), (size_t)b)))`.
    TextOfUnits,
    /// `Held(new GUIStringData(reinterpret_cast<const char*>(a)))`.
    TextOfBytes,
    /// `GetEmptyGUIStringData()`.
    TextEmpty,
    /// `reinterpret_cast<GUIStringData*>(a)->mLength`.
    TextLength,
    /// `g->GetGameType()`.
    GameType,
    /// `memcpy(reinterpret_cast<void*>(a), g->GetAddress().GetSixByte(), 6)`.
    GameAddressSixByte,
    /// `GetLobbyProductId()`.
    ProductId,
    /// `g->IsInProgress()`.
    InProgress,
    /// `g->GetPassword().length() != 0`.
    HasPassword,
    /// `g->GetInviteOnly()`.
    InviteOnly,
    /// `g->GetAskToJoin()`.
    AskToJoin,
    /// `g->GetSkill()`.
    Skill,
    /// `g->GetNumPlayers()`.
    NumPlayers,
    /// `g->GetMaxPlayers()`.
    MaxPlayers,
    /// `SinkBytes(a, Utf16LE((std::wstring)g->GetName()))`.
    NameUtf16,
    /// `g->WriteSummaryHook(*wb)`.
    WriteSummaryHook,
    /// `g->M(LobbyMC::GameStoreSummary, a, b)`.
    StoreSummary,
    /// `return ReadOr([&] { return (intptr_t)g->ReadSummaryHook(*rb); });`.
    ReadSummaryHook,
    /// `return ReadOr([&] { return (intptr_t)g->ReadDetailsHook(*rb); });`.
    ReadDetailsHook,
    /// `g->MSet(LobbyMF::GameHaveDetails, true)`.
    SetHaveDetails,
    /// `g->GetPing()`.
    Ping,
    /// `g->GetJoinGameRequestHook(*wb)`.
    JoinRequestHook,
    /// `g->IsFull()`.
    IsFull,
    /// `GetLobbyConfig()`.
    ConfigGet,
    /// `reinterpret_cast<LobbyConfig*>(a)->mAllowDuplicateNames`.
    ConfigAllowDuplicates,
    /// `Held(g->GetClients().get())`.
    ClientsGet,
    /// `reinterpret_cast<LobbyClientList*>(a)->GetCount()`.
    ListCount,
    /// `reinterpret_cast<LobbyClientList*>(a)->ClientAt((size_t)b)`.
    ListAt,
    /// `reinterpret_cast<LobbyClient*>(a)->GetName() == reinterpret_cast<LobbyClient*>(b)->GetName()`.
    ClientSameName,
    /// `Held(LobbyPlayer::CreatePlayer())`.
    PlayerCreate,
    /// `reinterpret_cast<LobbyClient*>(a)->SetPlayer(reinterpret_cast<LobbyPlayer*>(b))`.
    ClientSetPlayer,
    /// `reinterpret_cast<LobbyPlayer*>(a)->SetPing((unsigned short)b)`.
    PlayerSetPing,
    /// `return ReadOr([&] { return (intptr_t)g->HandleJoinGameRequestHook(*rb, reinterpret_cast<LobbyClient*>(b)); });`.
    JoinRequestHookRead,
    /// `g->MSet(LobbyMF::GameNumPlayers, (long)a)`.
    SetNumPlayers,
    /// `new LobbyClientSetIterator(reinterpret_cast<LobbyClientList*>(a))`.
    IterNew,
    /// `reinterpret_cast<LobbyClientSetIterator*>(a)->HasMore()`.
    IterHasMore,
    /// `reinterpret_cast<LobbyClientSetIterator*>(a)->Next(reinterpret_cast<LobbyClient**>(b))`.
    IterNext,
    /// `delete reinterpret_cast<LobbyClientSetIterator*>(a)`.
    IterFree,
    /// `reinterpret_cast<LobbyClient*>(a)->GetClientId()`.
    ClientId,
    /// `reinterpret_cast<LobbyPlayer*>(a)->WriteToBuffer(*reinterpret_cast<WriteBuffer*>(b))`.
    PlayerWrite,
    /// `g->GetJoinGameReplyHook(reinterpret_cast<LobbyClient*>(a), *reinterpret_cast<WriteBuffer*>(b))`.
    JoinReplyHook,
    /// `g->HandleJoinRequest(*rb, reinterpret_cast<LobbyClient*>(b), *reinterpret_cast<WriteBuffer*>(c))`.
    HandleJoinRequest,
    /// `g->FindClient((unsigned short)a)`.
    FindClient,
    /// `reinterpret_cast<LobbyPlayer*>(a)->ReadFromBuffer(*reinterpret_cast<ReadBuffer*>(b))`.
    PlayerReadFrom,
    /// `return ReadOr([&] { g->HandleJoinGameReplyHook(*rb); return (intptr_t)0; });`.
    JoinReplyHookRead,
    /// `HeldText(LOBBY_STRING(LobbyGameStatus_Success_String))`.
    StatusSuccess,
    /// `HeldText(LOBBY_STRING(LobbyGameStatus_GameFull_String))`.
    StatusGameFull,
    /// `HeldText(LOBBY_STRING(LobbyGameStatus_GameInProgress_String))`.
    StatusGameInProgress,
    /// `HeldText(LOBBY_STRING(LobbyGameStatus_UnpackFailure_String))`.
    StatusUnpackFailure,
    /// `HeldText(LOBBY_STRING(LobbyGameStatus_NotInvited_String))`.
    StatusNotInvited,
    /// `HeldText(LOBBY_STRING(LobbyGameStatus_CaptainRejectedYou_String))`.
    StatusCaptainRejectedYou,
    /// `HeldText(LOBBY_STRING(LobbyGameStatus_InvalidPassword_String))`.
    StatusInvalidPassword,
    /// `HeldText(LOBBY_STRING(LobbyGameStatus_DuplicateName_String))`.
    StatusDuplicateName,
    /// `HeldText(g->GetStatusStringHook((short)a))`.
    StatusHook,
    /// `return ReadOr([&] { return (intptr_t)pl->ReadData(*rb); });`.
    PlayerReadData,
    /// `pl->SetPing((unsigned short)a)`.
    SelfSetPing,
    /// `pl->SetReady(a != 0)`.
    SelfSetReady,
    /// `pl->GetPing()`.
    PlayerPing,
    /// `pl->GetReady()`.
    PlayerReady,
    /// `pl->WriteData(*wb)`.
    PlayerWriteData,
    /// `return ReadOr([&] { return (intptr_t)rb->ReadByte(); });`.
    ReadByte,
    /// `(intptr_t)pl->mModel` (an EELobbyPlayer's slot is read and written here).
    SelfModel,
}

/// The calls in (the object is the game, but for the player's calls).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonModelBufCall {
    /// `LobbyGame::WriteSummary(*(WriteBuffer*)a)`.
    WriteSummary = 1,
    /// `LobbyGame::ReadSummary(*(ReadBuffer*)a)`.
    ReadSummary,
    /// `LobbyGame::ReadDetails(*(ReadBuffer*)a)`.
    ReadDetails,
    /// `LobbyGame::GetJoinRequest()`: a held `ByteBuffer`.
    JoinRequest,
    /// `LobbyGame::HandleJoinRequest(*(ReadBuffer*)a, (LobbyClient*)b, *(WriteBuffer*)c)`.
    HandleJoinRequest,
    /// `LobbyGame::GetJoinReply(*(ReadBuffer*)a, (LobbyClient*)b)`: a held `ByteBuffer`.
    JoinReply,
    /// `LobbyGame::HandleJoinReply(*(ReadBuffer*)a)`.
    HandleJoinReply,
    /// `LobbyGame::GetStatusString(a)`: a held `GUIStringData`.
    StatusString,
    /// `LobbyPlayer::ReadFromBuffer(*(ReadBuffer*)a)` (the object is the player).
    PlayerReadFrom,
    /// `LobbyPlayer::WriteToBuffer(*(WriteBuffer*)a)` (the object is the player).
    PlayerWriteTo,
}

use crate::staging::EeWonGameSummary;
use EeWonModelBufOp as Op;

/// A read op whose statement threw `ReadBufferException` (LobbyModelHost.cpp's `ReadOr`).
const THREW: isize = isize::MIN;

/// The ops, `(op, a, b, c) -> result`.
type Out<'a> = &'a dyn Fn(Op, isize, isize, isize) -> isize;

fn append(o: Out, buffer: isize, bytes: &[u8]) {
    o(Op::AppendBytes, buffer, bytes.as_ptr() as isize, bytes.len() as isize);
}

fn write_summary(o: Out, out: isize) {
    let on = |op: Op| o(op, 0, 0, 0);
    let mut s = EeWonGameSummary { game_type: on(Op::GameType) as i32, ..EeWonGameSummary::default() };
    if s.game_type == 2 {
        o(Op::GameAddressSixByte, s.address.as_mut_ptr() as isize, 0, 0);
    } else {
        s.product_id = on(Op::ProductId) as u16;
    }
    s.in_progress = on(Op::InProgress) != 0;
    s.has_password = on(Op::HasPassword) != 0;
    s.invite_only = on(Op::InviteOnly) != 0;
    s.ask_to_join = on(Op::AskToJoin) != 0;
    s.skill = on(Op::Skill) as i32;
    s.players = on(Op::NumPlayers) as i32;
    s.open_slots = on(Op::MaxPlayers) as i32;
    let mut name: Vec<u8> = Vec::new();
    if s.game_type != 2 {
        o(Op::NameUtf16, &mut name as *mut Vec<u8> as isize, 0, 0);
    }
    let bytes = crate::staging::write_summary_fields(&s, &name);
    append(o, out, &bytes);
    o(Op::WriteSummaryHook, out, 0, 0);
}

/// ReadSummary: a short summary keeps the fields read before the cut (the model stores what was read).
fn read_summary(o: Out, buffer: isize) -> isize {
    let start = o(Op::BufPos, buffer, 0, 0) as i32;
    let data = o(Op::BufData, buffer, 0, 0) as *const u8;
    let length = o(Op::BufLength, buffer, 0, 0) as i32;
    let game_type = o(Op::GameType, 0, 0, 0) as i32;
    let product_id = o(Op::ProductId, 0, 0, 0) as u16;
    let slice = if data.is_null() || length <= start {
        &[][..]
    } else {
        // SAFETY: the buffer's bytes from `start` on
        unsafe { std::slice::from_raw_parts(data.wrapping_add(start as usize), (length - start) as usize) }
    };
    let (s, name) = crate::staging::read_summary_fields(slice, game_type, product_id);
    // the name's text when read, else an empty GUIString's (a default `GUIString` holds the empty data)
    let named = s.read & crate::staging::SUMMARY_NAME != 0;
    let text = if named {
        o(Op::TextOfUnits, name.as_ptr() as isize, name.len() as isize, 0)
    } else {
        o(Op::TextEmpty, 0, 0, 0)
    };
    o(Op::StoreSummary, &s as *const EeWonGameSummary as isize, text, 0);
    let r = if !s.ok {
        0
    } else {
        o(Op::BufSetPos, buffer, start as isize + s.rest as isize, 0);
        match o(Op::ReadSummaryHook, buffer, 0, 0) {
            THREW => 0,
            v => (v != 0) as isize,
        }
    };
    if named {
        o(Op::Release, text, 0, 0);
    }
    r
}

fn read_details(o: Out, buffer: isize) -> isize {
    match o(Op::ReadDetailsHook, buffer, 0, 0) {
        THREW | 0 => 0,
        _ => {
            o(Op::SetHaveDetails, 0, 0, 0);
            1
        }
    }
}

/// A held `ByteBuffer` of the write buffer's bytes; the buffer freed.
fn to_byte_buffer(o: Out, buffer: isize) -> isize {
    let r = o(Op::ToByteBuffer, buffer, 0, 0);
    o(Op::WriteFree, buffer, 0, 0);
    r
}

fn join_request(o: Out) -> isize {
    let buffer = o(Op::WriteNew, 0, 0, 0);
    let ping = o(Op::Ping, 0, 0, 0) as u16;
    append(o, buffer, &crate::staging::join_request_head(ping));
    o(Op::JoinRequestHook, buffer, 0, 0);
    to_byte_buffer(o, buffer)
}

/// HandleJoinRequest: the status; on success the player count and every player in `out`. The locals (the new
/// player, the game's client lists) are released in the original's reverse order at every return.
fn handle_join_request(o: Out, input: isize, client: isize, out: isize) -> isize {
    let check = crate::staging::host_join_check(o(Op::IsFull, 0, 0, 0) != 0, o(Op::InProgress, 0, 0, 0) != 0);
    if check != 0 {
        return check as isize;
    }
    let config = o(Op::ConfigGet, 0, 0, 0);
    let clients = o(Op::ClientsGet, 0, 0, 0);
    let release = |r: isize, player: isize| {
        o(Op::Release, clients, 0, 0);
        if player != 0 {
            o(Op::Release, player, 0, 0);
        }
        r
    };
    if config != 0 && o(Op::ConfigAllowDuplicates, config, 0, 0) == 0 {
        let n = o(Op::ListCount, clients, 0, 0) as usize;
        for i in 0..n {
            let member = o(Op::ListAt, clients, i as isize, 0);
            if o(Op::ClientSameName, member, client, 0) != 0 && member != client {
                return release(8, 0);
            }
        }
    }
    let player = o(Op::PlayerCreate, 0, 0, 0);
    o(Op::ClientSetPlayer, client, player, 0);
    // the try
    let id = o(Op::ReadShort, input, 0, 0);
    let result = if id == THREW {
        THREW
    } else {
        o(Op::PlayerSetPing, player, id as i16 as u16 as isize, 0);
        o(Op::JoinRequestHookRead, input, client, 0)
    };
    if result == THREW {
        o(Op::ClientSetPlayer, client, 0, 0);
        return release(4, player);
    }
    if result as i16 != 0 {
        o(Op::ClientSetPlayer, client, 0, 0);
        return release(result as i16 as isize, player);
    }
    let players = o(Op::NumPlayers, 0, 0, 0) as i32 + 1;
    o(Op::SetNumPlayers, players as isize, 0, 0);
    o(Op::AppendShort, out, players as isize, 0);
    let members = o(Op::ClientsGet, 0, 0, 0);
    let it = o(Op::IterNew, members, 0, 0);
    while o(Op::IterHasMore, it, 0, 0) != 0 {
        let mut other: isize = 0;
        let other_player = o(Op::IterNext, it, &mut other as *mut isize as isize, 0);
        if other_player != 0 {
            o(Op::AppendShort, out, o(Op::ClientId, other, 0, 0), 0);
            o(Op::PlayerWrite, other_player, out, 0);
        }
    }
    o(Op::JoinReplyHook, client, out, 0);
    o(Op::IterFree, it, 0, 0);
    o(Op::Release, members, 0, 0);
    release(0, player)
}

fn join_reply(o: Out, input: isize, client: isize) -> isize {
    let buffer = o(Op::WriteNew, 0, 0, 0);
    o(Op::AppendByte, buffer, 2, 0);
    o(Op::AppendShort, buffer, 0, 0);
    let status = o(Op::HandleJoinRequest, input, client, buffer);
    o(Op::SetShort, buffer, 1, status);
    to_byte_buffer(o, buffer)
}

fn handle_join_reply(o: Out, input: isize) -> isize {
    let result = o(Op::ReadShort, input, 0, 0);
    if result == THREW {
        return 4;
    }
    if result as i16 != 0 {
        return result as i16 as isize;
    }
    let count = match o(Op::ReadShort, input, 0, 0) {
        THREW => return 4,
        v => v as i16 as u16,
    };
    for _ in 0..count {
        let id = o(Op::ReadShort, input, 0, 0);
        if id == THREW {
            return 4;
        }
        let client = o(Op::FindClient, id as i16 as u16 as isize, 0, 0);
        if client != 0 {
            let player = o(Op::PlayerCreate, 0, 0, 0);
            if o(Op::PlayerReadFrom, player, input, 0) != 0 {
                o(Op::ClientSetPlayer, client, player, 0);
            }
            o(Op::Release, player, 0, 0);
        }
    }
    if o(Op::JoinReplyHookRead, input, 0, 0) == THREW {
        return 4;
    }
    result as i16 as isize
}

const STATUS_TEXTS: [Op; 8] = [
    Op::StatusSuccess,
    Op::StatusGameFull,
    Op::StatusGameInProgress,
    Op::StatusUnpackFailure,
    Op::StatusNotInvited,
    Op::StatusCaptainRejectedYou,
    Op::StatusInvalidPassword,
    Op::StatusDuplicateName,
];

fn status_string(o: Out, status: i16) -> isize {
    if let Some(k) = crate::model::status_text(status) {
        if let Some(&op) = STATUS_TEXTS.get(k as usize) {
            return o(op, 0, 0, 0);
        }
    }
    let custom = o(Op::StatusHook, status as isize, 0, 0);
    if o(Op::TextLength, custom, 0, 0) != 0 {
        return custom;
    }
    o(Op::Release, custom, 0, 0);
    // sprintf("%d")
    let digits = format!("{}\0", status as i32);
    o(Op::TextOfBytes, digits.as_ptr() as isize, 0, 0)
}

fn player_read_from(o: Out, buffer: isize) -> isize {
    let ping = o(Op::ReadShort, buffer, 0, 0);
    if ping == THREW {
        return 0;
    }
    o(Op::SelfSetPing, ping as i16 as u16 as isize, 0, 0);
    let ready = o(Op::ReadBool, buffer, 0, 0);
    if ready == THREW {
        return 0;
    }
    o(Op::SelfSetReady, ready, 0, 0);
    // EELobbyPlayer::ReadData: the slot's byte (R6 WON lobby and network round 38)
    let model = o(Op::SelfModel, 0, 0, 0);
    if crate::modelobj::get_ee_player_slot(model).is_some() {
        let s = o(Op::ReadByte, buffer, 0, 0);
        if s == THREW {
            return 0;
        }
        crate::modelobj::set_ee_player_slot(model, s as u8);
        return 1;
    }
    match o(Op::PlayerReadData, buffer, 0, 0) {
        THREW => 0,
        v => (v != 0) as isize,
    }
}

fn player_write_to(o: Out, buffer: isize) {
    let ping = o(Op::PlayerPing, 0, 0, 0) as u16;
    let ready = o(Op::PlayerReady, 0, 0, 0) != 0;
    append(o, buffer, &crate::staging::player_head(ping, ready));
    // EELobbyPlayer::WriteData: the slot's byte
    if let Some(slot) = crate::modelobj::get_ee_player_slot(o(Op::SelfModel, 0, 0, 0)) {
        o(Op::AppendByte, buffer, slot as isize, 0);
        return;
    }
    o(Op::PlayerWriteData, buffer, 0, 0);
}

fn call(which: EeWonModelBufCall, a: isize, b: isize, c: isize, o: Out) -> isize {
    type C = EeWonModelBufCall;
    match which {
        C::WriteSummary => {
            write_summary(o, a);
            0
        }
        C::ReadSummary => read_summary(o, a),
        C::ReadDetails => read_details(o, a),
        C::JoinRequest => join_request(o),
        C::HandleJoinRequest => handle_join_request(o, a, b, c),
        C::JoinReply => join_reply(o, a, b),
        C::HandleJoinReply => handle_join_reply(o, a),
        C::StatusString => status_string(o, a as i16),
        C::PlayerReadFrom => player_read_from(o, a),
        C::PlayerWriteTo => {
            player_write_to(o, a);
            0
        }
    }
}

/// A `WriteBuffer` the game's Rust makes (`new WriteBuffer(0, true)`): the C++ class's layout, its vtable pointer
/// NULL (WONBuffer.h asserts the size: the writer after the vtable). Only the class's inline non-virtual members
/// (the appends) ever run on it, here or in the game code's hooks; the Rust frees it.
#[repr(C)]
struct GameWriteBuffer {
    vtable: usize,
    writer: *mut EeWonWriteBuffer,
}

/// `new WriteBuffer(len_size, inc_field)` as a [`GameWriteBuffer`].
pub(crate) fn game_writer_new_cfg(len_size: u8, inc_field: bool) -> isize {
    let w = GameWriteBuffer { vtable: 0, writer: ee_won_net::buffer::ee_won_writer_new(len_size, inc_field) };
    Box::into_raw(Box::new(w)) as isize
}

/// `new WriteBuffer(0, true)` as a [`GameWriteBuffer`] (the lobby game's messages too: eegame.rs).
pub(crate) fn game_writer_new() -> isize {
    game_writer_new_cfg(0, true)
}

/// `delete wb` of a [`game_writer_new`] buffer.
pub(crate) fn game_writer_free(wb: isize) {
    // SAFETY: a buffer game_writer_new made, freed once, with its writer
    unsafe {
        let wb = Box::from_raw(wb as *mut GameWriteBuffer);
        ee_won_net::buffer::ee_won_writer_free(wb.writer);
    }
}

/// `new ByteBuffer(wb->ToByteBuffer(true))` with one reference: the bytes copied into the C++ buffer, the writer
/// emptied.
pub(crate) fn game_writer_take(wb: isize) -> *mut c_void {
    // SAFETY: a live writer; the bytes freed after the copy
    unsafe {
        let bytes = ee_won_net::buffer::ee_won_writer_to_bytes(writer(wb), true);
        let held = ee_won_net::cppnet::new_bytes((*bytes).bytes());
        drop(Box::from_raw(bytes));
        held
    }
}

/// A `WriteBuffer*`'s writer (`wb->mBuffer`, after the vtable pointer).
pub(crate) fn writer(wb: isize) -> *mut EeWonWriteBuffer {
    // SAFETY: a live WriteBuffer (the C++ class or a GameWriteBuffer)
    unsafe { (*(wb as *const GameWriteBuffer)).writer }
}

/// A `ReadBuffer*`'s state (the class is its `EeWonReadBuffer` by value: WONBuffer.h asserts it).
pub(crate) fn reader<'a>(rb: isize) -> &'a mut EeWonReadBuffer {
    // SAFETY: a live ReadBuffer
    unsafe { &mut *(rb as *mut EeWonReadBuffer) }
}

/// `rb->Read*()`: `n` bytes little-endian, or None past the end (`ReadBufferException`).
pub(crate) fn read_le(rb: isize, n: u64) -> Option<i64> {
    let r = reader(rb);
    let at = r.take(n)?;
    let mut v = [0u8; 8];
    // SAFETY: `take` checked the `n` bytes at `at`
    unsafe { std::ptr::copy_nonoverlapping(r.data.wrapping_add(at), v.as_mut_ptr(), n as usize) };
    Some(i64::from_le_bytes(v))
}

/// `ReadWString(text, 2)` as a new `GUIStringData*` with one reference, or None past the end.
pub(crate) fn read_wstring_held(rb: isize) -> Option<isize> {
    let r = reader(rb);
    let mut len = 0u32;
    // SAFETY: `r` is a live `EeWonReadBuffer`
    if !unsafe { ee_won_net::buffer::ee_won_reader_length(r, 2, &mut len) } {
        return None;
    }
    let byte_len = u64::from(len) * 2;
    let at = r.take(byte_len)?;
    let mut units = Vec::with_capacity(len as usize);
    // SAFETY: `take` checked `byte_len` bytes at `at`
    let bytes = unsafe { std::slice::from_raw_parts(r.data.wrapping_add(at), byte_len as usize) };
    for &chunk in bytes.as_chunks::<2>().0 {
        units.push(u32::from(u16::from_le_bytes(chunk)));
    }
    Some(ee_won_gui::guistrobj::gstr_from_units(&units) as isize)
}

/// A held text (`HeldText(GUIString&)`): the GUIString's data with a reference more.
fn held_text(gstring: *mut c_void) -> isize {
    // SAFETY: a live GUIString: one pointer to its data
    crate::lobbytext::held(unsafe { *(gstring as *const *mut ee_won_gui::guistrobj::EeWonGstr) })
}

/// EELobbyGame's text of a refused join (`EELobbyStatusString`, EELobbyGameHost.cpp's until WON lobby/net 43): its
/// three lobby strings, the empty text for any other answer; held.
fn ee_status_text(status: isize) -> isize {
    let name: &std::ffi::CStr = match status {
        1 => c"gEELobbyGameStatus_NotInSavedGame",
        2 => c"gEELobbyGameStatus_InvalidVersion",
        3 => c"gEELobbyGameStatus_CorruptBinaries",
        _ => return crate::lobbytext::held(ee_won_gui::guistrobj::ee_won_gstr_empty()),
    };
    // SAFETY: a name of the table
    held_text(crate::eeresource::named(name))
}

/// A hook's read (the Rust game's, None for the base's `plain`): THREW when it threw, else `f` of its answer.
fn hook_read(r: Option<isize>, plain: isize, f: fn(isize) -> isize) -> isize {
    match r {
        None => plain,
        Some(THREW) => THREW,
        Some(v) => f(v),
    }
}

/// The UTF-16 little-endian bytes of a text's units (`WideAppendUtf16LE`: a unit past U+FFFF as a surrogate pair).
fn utf16le(units: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(units.len() * 2);
    for &u in units {
        if u > 0xffff {
            let v = u - 0x10000;
            out.extend_from_slice(&((0xd800 + (v >> 10)) as u16).to_le_bytes());
            out.extend_from_slice(&((0xdc00 + (v & 0x3ff)) as u16).to_le_bytes());
        } else {
            out.extend_from_slice(&(u as u16).to_le_bytes());
        }
    }
    out
}

fn append_to(wb: isize, bytes: &[u8]) {
    // SAFETY: a live writer; the bytes live for the call
    unsafe { ee_won_net::buffer::ee_won_writer_append(writer(wb), bytes.as_ptr(), bytes.len() as u32) };
}

/// The game's answer to an op on `obj` (a `LobbyGame*`, or a `LobbyPlayer*` for the player's calls): each the
/// statement of LobbyModelHost.cpp's `BufHost` until WON lobby/net 43, on the Rust objects behind the C++ shells
/// (the readers and writers, the model, the Rust game's hooks; a plain game's and the player's virtual hooks are
/// the base's: no C++ class overrides them). A player is made by the model host's factory (C++).
#[allow(clippy::unnecessary_cast)] // `c_long` is 32 bits on Windows, 64 elsewhere
fn game_op(obj: isize, op: Op, a: isize, b: isize, c: isize) -> isize {
    use crate::eegame::EeWonEeGameCall as G;
    use crate::lobbyconf::{num_of, EeWonLobbyConfNum as N};
    use crate::modelobj::{self as mo, EeWonModelCall as MC, EeWonModelCursor, EeWonModelField as MF};
    if let Some(r) = crate::lobbytext::buf_op(op, a, b) {
        return r;
    }
    let ok = |v: bool| v as isize;
    let long = |v: isize| v as i32 as isize;
    match op {
        Op::BufPos => reader(a).pos as i32 as isize,
        Op::BufData => reader(a).data as isize,
        Op::BufLength => reader(a).length as u32 as isize,
        Op::BufSetPos => {
            reader(a).pos = b as i32 as i32;
            0
        }
        Op::ReadShort => read_le(a, 2).map_or(THREW, |v| v as i16 as isize),
        Op::ReadBool => read_le(a, 1).map_or(THREW, |v| ok(v as u8 != 0)),
        Op::ReadByte => read_le(a, 1).map_or(THREW, |v| v as u8 as isize),
        Op::WriteNew => game_writer_new(),
        Op::WriteFree => {
            game_writer_free(a);
            0
        }
        Op::AppendBytes => {
            // SAFETY: `c` bytes at `b`
            append_to(a, unsafe { std::slice::from_raw_parts(b as *const u8, c as usize) });
            0
        }
        Op::AppendByte => {
            append_to(a, &[b as u8]);
            0
        }
        Op::AppendShort => {
            append_to(a, &(b as i16).to_le_bytes());
            0
        }
        Op::SetShort => {
            let v = (c as i16).to_le_bytes();
            // SAFETY: a live writer
            unsafe { ee_won_net::buffer::ee_won_writer_set(writer(a), b as u32, v.as_ptr(), 2) };
            0
        }
        // `new ByteBuffer(wb->ToByteBuffer(true))` held: the bytes copied into the C++ buffer, the writer emptied
        Op::ToByteBuffer => game_writer_take(a) as isize,
        Op::Release => {
            ee_won_net::cppnet::ref_release(a as *mut c_void);
            0
        }
        Op::ConfigGet => crate::lobbyconf::ee_won_lobbyconf_current() as isize,
        // `GetLobbyProductId()`
        Op::ProductId => {
            crate::lobbyprv::ee_won_lobbyprv_get(crate::lobbyprv::EeWonLobbyPrvField::LanProductId) as u16 as isize
        }
        Op::ConfigAllowDuplicates => num_of(a, N::AllowDuplicateNames),
        Op::GameType => long(mo::get(obj, MF::GameType)),
        Op::GameAddressSixByte => {
            // SAFETY: the game's address and its six bytes, into the caller's six
            unsafe {
                let six = ee_won_net::ipobj::ee_won_ipaddr_six(mo::get(obj, MF::GameAddress) as *const _);
                std::ptr::copy_nonoverlapping(six as *const u8, a as *mut u8, 6);
            }
            0
        }
        Op::InProgress => ok(mo::get(obj, MF::GameInProgress) != 0),
        Op::HasPassword => ok(crate::lobbytext::len(mo::get(obj, MF::GamePassword)) != 0),
        Op::InviteOnly => ok(mo::get(obj, MF::GameInviteOnly) != 0),
        Op::AskToJoin => ok(mo::get(obj, MF::GameAskToJoin) != 0),
        Op::Skill => long(mo::get(obj, MF::GameSkill)),
        Op::NumPlayers => long(mo::get(obj, MF::GameNumPlayers)),
        Op::MaxPlayers => long(mo::get(obj, MF::GameOpenSlots)),
        Op::NameUtf16 => {
            let bytes = utf16le(&crate::lobbytext::units(mo::get(obj, MF::GameName)));
            // SAFETY: the sink is the caller's Vec
            // SAFETY: `a` is `&mut Vec<u8>` from `write_summary`
            unsafe { (*(a as *mut Vec<u8>)).extend_from_slice(&bytes) };
            0
        }
        Op::WriteSummaryHook => {
            mo::ee_hook(obj, G::WriteSummaryHook, a, 0);
            0
        }
        Op::StoreSummary => mo::call(obj, MC::GameStoreSummary, a, b, 0),
        Op::ReadSummaryHook => hook_read(mo::ee_hook(obj, G::ReadSummaryHook, a, 0), 1, |v| (v != 0) as isize),
        Op::ReadDetailsHook => hook_read(mo::ee_hook(obj, G::ReadDetailsHook, a, 0), 1, |v| (v != 0) as isize),
        Op::SetHaveDetails => {
            mo::set(obj, MF::GameHaveDetails, 1);
            0
        }
        Op::Ping => mo::get(obj, MF::GamePing) as u16 as isize,
        Op::JoinRequestHook => {
            mo::ee_hook(obj, G::GetJoinGameRequestHook, a, 0);
            0
        }
        Op::IsFull => ok(mo::call(obj, MC::GameIsFull, 0, 0, 0) != 0),
        // `Held(g->GetClients().get())`
        Op::ClientsGet => {
            let l = mo::get(obj, MF::GameClients);
            mo::hold(l);
            l
        }
        Op::ListCount => mo::call(a, MC::ListCount, 0, 0, 0),
        Op::ListAt => mo::call(a, MC::ListAt, b, 0, 0),
        Op::ClientSameName => ok(crate::lobbytext::equal(mo::get(a, MF::ClientName), mo::get(b, MF::ClientName))),
        Op::PlayerCreate => mo::new_player(obj),
        Op::ClientSetPlayer => {
            mo::set(a, MF::ClientPlayer, b);
            0
        }
        Op::PlayerSetPing => {
            mo::set(a, MF::PlayerPing, b as u16 as isize);
            0
        }
        Op::JoinRequestHookRead => {
            hook_read(mo::ee_hook(obj, G::HandleJoinGameRequestHook, a, b), 0, |v| v as i16 as isize)
        }
        Op::SetNumPlayers => {
            mo::set(obj, MF::GameNumPlayers, long(a));
            0
        }
        // a LobbyClientSetIterator: the list and its cursor
        Op::IterNew => Box::into_raw(Box::new((a, EeWonModelCursor::default()))) as isize,
        Op::IterHasMore | Op::IterNext => {
            // SAFETY: an iterator IterNew made
            let it = unsafe { &mut *(a as *mut (isize, EeWonModelCursor)) };
            if it.0 == 0 {
                return 0;
            }
            let cursor = &mut it.1 as *mut EeWonModelCursor as isize;
            if op == Op::IterHasMore {
                ok(mo::call(it.0, MC::ListSetHasMore, cursor, 0, 0) != 0)
            } else {
                mo::call(it.0, MC::ListSetNext, cursor, b, 0)
            }
        }
        Op::IterFree => {
            // SAFETY: an iterator IterNew made, freed once
            drop(unsafe { Box::from_raw(a as *mut (isize, EeWonModelCursor)) });
            0
        }
        Op::ClientId => mo::get(a, MF::ClientId) as u16 as isize,
        Op::PlayerWrite => game_call(a, EeWonModelBufCall::PlayerWriteTo, b, 0, 0),
        Op::JoinReplyHook => {
            mo::ee_hook(obj, G::GetJoinGameReplyHook, a, b);
            0
        }
        Op::HandleJoinRequest => game_call(obj, EeWonModelBufCall::HandleJoinRequest, a, b, c) as i16 as isize,
        Op::FindClient => mo::call(obj, MC::GameFindClient, a as u16 as isize, 0, 0),
        Op::PlayerReadFrom => ok(game_call(a, EeWonModelBufCall::PlayerReadFrom, b, 0, 0) != 0),
        Op::JoinReplyHookRead => hook_read(mo::ee_hook(obj, G::HandleJoinGameReplyHook, a, 0), 0, |_| 0),
        Op::StatusHook => ee_status_text(mo::ee_hook(obj, G::GetStatusStringHook, a as i16 as isize, 0).unwrap_or(0)),
        // the base player's ReadData (true) and WriteData (nothing): the EE player's slot is read before them
        Op::PlayerReadData => 1,
        Op::PlayerWriteData => 0,
        Op::SelfSetPing => {
            mo::set(obj, MF::PlayerPing, a as u16 as isize);
            0
        }
        Op::SelfSetReady => {
            mo::set(obj, MF::PlayerReady, ok(a != 0));
            0
        }
        Op::PlayerPing => mo::get(obj, MF::PlayerPing) as u16 as isize,
        Op::PlayerReady => ok(mo::get(obj, MF::PlayerReady) != 0),
        Op::SelfModel => mo::shell_model(obj),
        // the texts: lobbytext.rs above
        _ => 0,
    }
}

/// One of the model's buffer methods on `obj` in the game (`game_op` answering the ops).
pub(crate) fn game_call(obj: isize, which: EeWonModelBufCall, a: isize, b: isize, c: isize) -> isize {
    call(which, a, b, c, &|op, a, b, c| game_op(obj, op, a, b, c))
}

/// The game `game`'s `WriteSummary` into a new buffer: its bytes (None in a driver without the C++ classes).
pub(crate) fn summary_bytes(game: *mut c_void) -> Option<Vec<u8>> {
    if !ee_won_net::cppnet::bound() {
        return None;
    }
    let w = GameWriteBuffer { vtable: 0, writer: ee_won_net::buffer::ee_won_writer_new(0, true) };
    game_call(game as isize, EeWonModelBufCall::WriteSummary, &w as *const GameWriteBuffer as isize, 0, 0);
    // SAFETY: the live writer, freed after its bytes are copied
    unsafe {
        let n = ee_won_net::buffer::ee_won_writer_length(w.writer) as usize;
        let d = ee_won_net::buffer::ee_won_writer_data(w.writer);
        let v = if n == 0 || d.is_null() { Vec::new() } else { std::slice::from_raw_parts(d, n).to_vec() };
        ee_won_net::buffer::ee_won_writer_free(w.writer);
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn run(c: EeWonModelBufCall, a: [isize; 3], answer: &dyn Fn(Op, isize) -> isize) -> (isize, Vec<String>) {
        let log = RefCell::new(Vec::new());
        let o = |op: Op, a: isize, b: isize, c: isize| {
            log.borrow_mut().push(format!("{op:?} {a} {b} {c}"));
            answer(op, a)
        };
        let r = call(c, a[0], a[1], a[2], &o);
        (r, log.into_inner())
    }

    #[test]
    fn a_refused_join_frees_the_player_and_the_lists() {
        // a read past the end: status 4, the player taken back, the clients then the player released
        let (r, log) = run(EeWonModelBufCall::HandleJoinRequest, [10, 20, 30], &|op, _| match op {
            Op::ClientsGet => 0x40,
            Op::PlayerCreate => 0x50,
            Op::ReadShort => THREW,
            _ => 0,
        });
        assert_eq!(r, 4);
        assert_eq!(log[log.len() - 3..], ["ClientSetPlayer 20 0 0", "Release 64 0 0", "Release 80 0 0"]);
        // a duplicate name
        let (r, log) = run(EeWonModelBufCall::HandleJoinRequest, [10, 20, 30], &|op, _| match op {
            Op::ConfigGet => 7,
            Op::ClientsGet => 0x40,
            Op::ListCount => 2,
            Op::ListAt => 0x99,
            Op::ClientSameName => 1,
            _ => 0,
        });
        assert_eq!((r, log.last().unwrap().as_str()), (8, "Release 64 0 0"));
    }

    #[test]
    fn the_reply_and_the_status_texts() {
        let (r, log) = run(EeWonModelBufCall::HandleJoinReply, [10, 0, 0], &|op, _| match op {
            Op::ReadShort => 1,
            _ => 0,
        });
        assert_eq!((r, log.len()), (1, 1));
        let (r, _) = run(EeWonModelBufCall::StatusString, [0, 0, 0], &|op, _| (op == Op::StatusSuccess) as isize * 9);
        assert_eq!(r, 9);
        let (r, log) = run(EeWonModelBufCall::StatusString, [-3, 0, 0], &|op, _| (op == Op::TextOfBytes) as isize * 5);
        assert_eq!((r, log[log.len() - 2].as_str()), (5, "Release 0 0 0"));
    }
}
