//! Text conversions for lobby logic and the network model.
//! A null text argument denotes the empty string. A held text carries one reference.
//! A `GUIString` is a single pointer to its text, boxed by [`gstring_new`] when needed.

use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};

use crate::text_handle::{self as gs, data_units, ee_won_gstr_empty, gstr_ref, gstr_release, TextHandle};
use ee_won_core::game::is_game;

use crate::resource::EeWonLobbyRes as R;
use ee_won_core::sound::SoundCall as SC;
use ee_won_core::text::WonText;

/// `offsetof(ChatCommandParser, mParser)` (LobbyNetCtrlHost.cpp asserts it): the parser's Rust object.
pub const EE_WON_CHAT_PARSER_AT: usize = 16;

// ---- the texts

/// A text argument: NULL is the empty text.
fn t(p: isize) -> *mut TextHandle {
    if p == 0 {
        ee_won_gstr_empty()
    } else {
        p as *mut TextHandle
    }
}

/// A text's units (NULL: none).
pub(crate) fn units(p: isize) -> Vec<u32> {
    // SAFETY: a live text or NULL (the hosts' arguments)
    unsafe { data_units(p as *const c_void) }
}

/// A text's length (`mLength`; NULL: 0).
pub(crate) fn len(p: isize) -> isize {
    if p == 0 {
        return 0;
    }
    // SAFETY: a live text
    unsafe { (*(p as *const TextHandle)).value.len() as isize }
}

/// Compare two live host values using the same platform case mapping as chat.
fn compare(a: isize, b: isize) -> isize {
    ee_won_core::guistring::compare(&units(a), &units(b)) as isize
}

/// Resource string `row`'s text (`gLobbyResources[row].mString`, read in place).
pub(crate) fn res(row: isize) -> isize {
    crate::resource::string_data(row as usize)
}

/// `p` with one reference more.
pub(crate) fn held(p: *mut TextHandle) -> isize {
    // SAFETY: a live text
    unsafe { gstr_ref(p) };
    p as isize
}

/// One reference fewer (the text freed at none).
pub(crate) fn release(p: isize) {
    if p != 0 {
        // SAFETY: a held text
        unsafe { gstr_release(p as *const TextHandle) };
    }
}

/// A new text of `n` bytes of UTF-8 at `bytes` (`GUIString(const char*, n)`), no reference.
pub(crate) fn narrow_new(bytes: isize, n: usize) -> *mut TextHandle {
    let n = usize::from(n as u16);
    if bytes == 0 || n == 0 {
        return gs::gstr_from_units(&[]);
    }
    // SAFETY: the caller provides n readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(bytes as *const u8, n) };
    gs::gstr_from_units(&ee_won_core::guistring::widen(bytes, gs::EE_WON_GSTR_WCHAR as u32))
}

/// A new text of the units, one reference.
pub(crate) fn held_units(u: &[u32]) -> isize {
    held(gs::gstr_from_units(u))
}

/// A new text of the units with no reference (`NewGUIStringData`: its taker's first release frees it).
pub(crate) fn new_units(u: &[u32]) -> isize {
    gs::gstr_from_units(u) as isize
}

/// The empty text with one reference more.
pub(crate) fn held_empty() -> isize {
    held(ee_won_gstr_empty())
}

/// A held text of a `GUIString*` (`HeldText(GUIString&)`): its data with a reference more.
pub(crate) fn held_gstring(gstring: isize) -> isize {
    held(t(of(gstring)))
}

/// A logic text (the model's, a transfer's: a [`WonText`] value since P3-6b) made a `GUIString` where the GUI takes
/// one: a new text with one reference, given back when this drops (a taker adds its own).
pub(crate) struct GuiText(isize);

impl GuiText {
    pub(crate) fn new(text: &WonText) -> Self {
        GuiText(held_units(text.units()))
    }
    /// The text's `GUIStringData*`, live while this is.
    pub(crate) fn data(&self) -> isize {
        self.0
    }
}

impl Drop for GuiText {
    fn drop(&mut self) {
        release(self.0);
    }
}

/// The logic text of a GUI text (NULL: the empty text).
pub(crate) fn won_text(p: isize) -> WonText {
    WonText::from_units(&units(p))
}

/// `slot->append(text, 0, text.length())` (copied first when shared).
///
/// # Safety
/// `slot` holds a live text with its reference.
unsafe fn append(slot: *mut *mut TextHandle, text: isize) {
    // SAFETY: the caller holds the slot and its reference, including for a self-append.
    let old = unsafe { *slot } as isize;
    let mut value = units(old);
    value.extend(units(text));
    // SAFETY: replace before relinquishing the old handle.
    unsafe { *slot = held_units(&value) as *mut TextHandle };
    release(old);
}

/// [`append`] for callers holding a shared text handle.
///
/// # Safety
/// As [`append`].
pub(crate) unsafe fn append_text(slot: *mut *mut TextHandle, text: isize) {
    // SAFETY: the contract
    unsafe { append(slot, text) }
}

/// `slot->append(GUIString(s))` of a narrow literal.
///
/// # Safety
/// As [`append`].
unsafe fn append_str(slot: *mut *mut TextHandle, s: &str) {
    let n = held(narrow_new(s.as_ptr() as isize, s.len()));
    // SAFETY: the contract
    unsafe { append(slot, n) };
    release(n);
}

/// A `GUIString` read in place: one text pointer with its reference (a C++ static's stand-in).
pub(crate) struct Slot(AtomicPtr<TextHandle>);

impl Slot {
    pub(crate) const fn new() -> Self {
        Slot(AtomicPtr::new(std::ptr::null_mut()))
    }
    /// The current `TextHandle*`.
    pub(crate) fn get(&self) -> *mut TextHandle {
        self.0.load(Ordering::Acquire)
    }
    /// The `GUIString*`.
    pub(crate) fn ptr(&self) -> *mut *mut TextHandle {
        self.0.as_ptr()
    }
    /// `slot = GUIString(p)` (NULL: the empty text).
    pub(crate) fn set(&self, p: isize) {
        let new = t(p);
        let old = self.0.load(Ordering::Acquire);
        if old != new {
            // SAFETY: a live text
            unsafe { gstr_ref(new) };
            self.0.store(new, Ordering::Release);
            release(old as isize);
        }
    }
}

/// `new GUIString(p)` (NULL: the empty text): a heap `GUIString`, one pointer holding its reference.
pub(crate) fn gstring_new(p: isize) -> isize {
    let text = t(p);
    // SAFETY: a live text
    unsafe { gstr_ref(text) };
    Box::into_raw(Box::new(text)) as isize
}

/// A new `GUIString` of the units (the routing logic's text of a dialog's answer), freed by [`gstring_free`].
pub(crate) fn gstring_of_units(u: &[u32]) -> isize {
    gstring_new(new_units(u))
}

/// `delete (GUIString*)g` of one [`gstring_new`] made.
pub(crate) fn gstring_free(g: isize) {
    if g != 0 {
        // SAFETY: the contract: a Box this module made
        let b = unsafe { Box::from_raw(g as *mut *mut TextHandle) };
        release(*b as isize);
    }
}

/// A `GUIString*`'s text (NULL `GUIString*`: none).
pub(crate) fn of(g: isize) -> isize {
    if g == 0 {
        return 0;
    }
    // SAFETY: a live GUIString (one text pointer)
    unsafe { *(g as *const isize) }
}

/// `LobbyFormatString(format, a)`: a new text with one reference (both arguments texts).
pub(crate) fn format(format: isize, a: isize) -> isize {
    held_units(&ee_won_core::localize::get_str(&units(format), &[Some(units(a))]))
}

/// `((ChatCommandParser*)p)->SetInput(((LobbyClient*)client)->GetName())` (in the game).
fn set_parser_input(p: isize, client: isize) {
    let name = crate::modelobj::text(client, crate::modelobj::ModelText::ClientName).units().to_vec();
    crate::chatobj::with_parser_mut(p, |cp| cp.set_text(crate::chatobj::EeWonChatParserText::Input, name));
}

/// `LOBBY_SOUND(row)->call(a)` (R6 WON GUI round 41: the sounds are soundobj.rs's).
fn snd(row: crate::resource::EeWonLobbyRes, call: ee_won_core::sound::SoundCall, a: isize) -> isize {
    crate::eesound::res_sound(row, call, a)
}

/// A wide text of `count` UTF-16 units at `p` (`WonWideSink`: as they are with a 2-byte `wchar_t`, else UTF-32).
pub(crate) fn wide_units(p: isize, count: usize) -> Vec<u32> {
    if count == 0 {
        return Vec::new();
    }
    // SAFETY: `count` units at `p` (the callers' contract)
    let u = unsafe { std::slice::from_raw_parts(p as *const u16, count) };
    if gs::EE_WON_GSTR_WCHAR == 2 {
        u.iter().map(|&x| x as u32).collect()
    } else {
        ee_won_net::text::utf32_from_utf16(u)
    }
}

/// `GetWONStatusString(status)` (WONStatusString.cpp until R6 WON GUI round 40): the status's resource text, or the
/// general one with the status's description, with one reference.
pub(crate) fn status_string(status: i32) -> isize {
    let (row, general) = crate::statusstr::status_text(status);
    let text = res(row as isize);
    if !general {
        return held(t(text));
    }
    // SAFETY: a static string or this thread's latest unnamed one, NUL-terminated
    let d = unsafe { std::ffi::CStr::from_ptr(ee_won_net::ffi_net::ee_won_status_text(status)) };
    let desc = held(narrow_new(d.as_ptr() as isize, d.to_bytes().len()));
    let r = format(text, desc);
    release(desc);
    r
}

/// The logics' text ops (InitLogic's: logics.rs, in the game). Its texts are heap `GUIString`s.
pub(crate) fn logic_op(op: crate::logics::EeWonLogicOp, a: isize, b: isize) -> Option<isize> {
    use crate::logics::EeWonLogicOp as L;
    if !is_game() {
        return None;
    }
    let slot = a as *mut *mut TextHandle;
    let r = match op {
        L::TextNew => gstring_new(if a >= 0 { res(a) } else { 0 }),
        L::MusicSetLooping => snd(R::LobbyGlobal_LobbyMusic_Sound, SC::SetLooping, 1),
        L::MusicPlay => snd(R::LobbyGlobal_LobbyMusic_Sound, SC::Play, 0),
        L::MusicStop => snd(R::LobbyGlobal_LobbyMusic_Sound, SC::Stop, 0),
        L::TextAppendRes => {
            // SAFETY: a GUIString TextNew made
            unsafe { append(slot, res(b)) };
            0
        }
        L::TextAppendComma => {
            // SAFETY: as above
            unsafe { append_str(slot, ", ") };
            0
        }
        L::TextAppendText => {
            // SAFETY: as above
            unsafe { append(slot, of(b)) };
            0
        }
        L::TextLength => len(of(a)),
        L::TextFree => {
            gstring_free(a);
            0
        }
        // AccountLogic's saved users of a lobby event's name (and password): `LobbyAddUser(name, password, false)`,
        // `LobbyFindUser(name)`
        L::AddUserNamed | L::AddUserNoPassword | L::AddUserWithPassword | L::FindUserOfEvent => {
            use crate::persistobj::EeWonPersistCall as P;
            let (name, password) = crate::account_data::with_fields(a, |e| {
                let pw = if op == L::AddUserWithPassword { e.password.clone() } else { Vec::new() };
                (e.username.clone(), pw)
            })?;
            let call = if op == L::FindUserOfEvent { P::FindUser } else { P::AddUser };
            crate::persistobj::game_text_call(call, &name, &password, 0)?
        }
        // `new GUIString(LobbyFormatString(LOBBY_STRING(a), GetWONStatusString(b)))`
        L::TextStatus => {
            let s = status_string(b as i32);
            let f = format(res(a), s);
            release(s);
            let g = gstring_new(f);
            release(f);
            g
        }
        _ => return None,
    };
    Some(r)
}

/// RoutingLogic's texts and event members (routelogic.rs, in the game, for the shell `logic`): its heap texts
/// (`new GUIString(..)` of a game's name or password, or the parser's text) are
/// [`gstring_new`]'s, which TextFree gives back.
pub(crate) fn route_op(op: crate::routelogic::EeWonRouteLogicOp, a: isize, b: isize) -> Option<isize> {
    use crate::routelogic::EeWonRouteLogicOp as R;
    if !is_game() {
        return None;
    }
    // a held text as a new heap GUIString
    let boxed = |t: isize| {
        let g = gstring_new(t);
        release(t);
        g
    };
    let r = match op {
        R::TextFree => {
            gstring_free(a);
            0
        }
        R::GameText => {
            use crate::modelobj::ModelText as MT;
            let text = crate::modelobj::text(a, if b == 0 { MT::GameName } else { MT::GamePassword });
            gstring_new(GuiText::new(&text).data())
        }
        R::ParserText => {
            let text =
                crate::chatobj::with_parser(a, |cp| held_units(cp.text(crate::chatobj::EeWonChatParserText::Text)));
            boxed(text)
        }
        // the parser's (`a`) `GetRoomFlags()`, `GetCommand()`, `GetDuration()`, `GetTarget()`, `GetClients()`
        R::ParserNum => {
            use crate::chatobj::EeWonChatParserNumber as N;
            crate::chatobj::with_parser(a, |cp| match b {
                0 => cp.number(N::RoomFlags) as u32 as isize,
                1 => cp.number(N::Command) as i32 as isize,
                2 => cp.number(N::Duration) as u32 as isize,
                3 => cp.object(1),
                4 => cp.object(0),
                _ => 0,
            })
        }
        // `((ChatCommandParser*)a)->SetInput(((LobbyClient*)b)->GetName())`
        R::ParserSetInput => {
            set_parser_input(a, b);
            0
        }
        #[cfg(test)]
        R::TextLength => len(of(a)),
        // the text's units (to `b` when not 0); 0 is the empty text
        R::TextUnits => {
            let u = units(of(a));
            if b != 0 {
                // SAFETY: the caller's buffer of the text's length
                unsafe { std::ptr::copy_nonoverlapping(u.as_ptr(), b as *mut u32, u.len()) };
            }
            u.len() as isize
        }
        _ => return None,
    };
    Some(r)
}

/// The EE game's text comparison (eegame.rs, in the game).
pub(crate) fn eegame_op(op: crate::eegame::EeWonEeGameOp, a: isize, b: isize) -> Option<isize> {
    use crate::eegame::EeWonEeGameOp as G;
    if !is_game() {
        return None;
    }
    match op {
        G::StringsEqual => Some(isize::from(compare(a, b) == 0)),
        _ => None,
    }
}

/// The LAN logic's event member and the parser's texts (lanobj.rs, in the game).
pub(crate) fn lobby_op(op: crate::lobbyhost::EeWonLobbyOp, a: isize, b: isize) -> Option<isize> {
    use crate::lobbyhost::EeWonLobbyOp as L;
    // an object argument, read only in the game (a driver's world passes made-up values)
    let game = |p: isize| is_game().then_some(p);
    // `Take(b, bytes)`: the bytes given to the sink `b`
    let take = |bytes: Vec<u8>| {
        // SAFETY: the op's sink (a live Vec<u8>, or NULL)
        unsafe { crate::lobbyhost::ee_won_lobby_sink(b as *mut c_void, bytes.as_ptr(), bytes.len()) };
        0
    };
    let r = match op {
        L::LogonSoundStop => is_game().then(|| snd(R::LobbyGlobal_SierraLogon_Sound, SC::Stop, 0))?,
        // `Take(b, LanUtf16(((LobbyClient*)a)->GetName()))`
        L::ClientNameTake => take(crate::routelogic::utf16le(
            crate::modelobj::text(game(a)?, crate::modelobj::ModelText::ClientName).units(),
        )),
        // `Take(b, LanUtf16(((ChatCommandParser*)a)->GetText()))`
        L::ParserTextTake => {
            let bytes = crate::chatobj::with_parser(game(a)?, |cp| {
                crate::routelogic::utf16le(cp.text(crate::chatobj::EeWonChatParserText::Text))
            });
            take(bytes)
        }
        // the parser's (`a`) `GetRoomFlags()`, `GetTarget()`, `GetCommand()`
        L::ParserRoomFlags | L::ParserTarget | L::ParserCommand => {
            use crate::chatobj::EeWonChatParserNumber as N;
            crate::chatobj::with_parser(game(a)?, |cp| match op {
                L::ParserRoomFlags => cp.number(N::RoomFlags) as u32 as isize,
                L::ParserTarget => cp.object(1),
                _ => cp.number(N::Command) as i32 as isize,
            })
        }
        // `((ChatCommandParser*)a)->SetInput(((LobbyClient*)b)->GetName())`
        L::ParserSetInputName => {
            set_parser_input(a, game(b)?);
            0
        }
        _ => return None,
    };
    Some(r)
}

/// A record's name: a new text of `count` UTF-16 units at `units16`, held (modelobj.rs's and modelbuf.rs's
/// TextOfUnits, in the game).
pub(crate) fn model_text(units16: isize, count: isize) -> Option<isize> {
    is_game().then(|| held_units(&wide_units(units16, count as usize)))
}

/// The game buffers' text ops (modelbuf.rs, in the game).
pub(crate) fn buf_op(op: crate::modelbuf::EeWonModelBufOp, a: isize, b: isize) -> Option<isize> {
    use crate::modelbuf::EeWonModelBufOp as B;
    use crate::resource::EeWonLobbyRes as Res;
    if !is_game() {
        return None;
    }
    let status = |r: Res| Some(held(t(res(r as isize))));
    match op {
        B::TextOfUnits => model_text(a, b),
        // `NewGUIStringData((const char*)a)` held
        B::TextOfBytes => {
            // SAFETY: a NUL-terminated string
            let n = unsafe { std::ffi::CStr::from_ptr(a as *const std::ffi::c_char) }.to_bytes().len();
            Some(held(narrow_new(a, n)))
        }
        // the empty text, no reference added
        B::TextEmpty => Some(ee_won_gstr_empty() as isize),
        B::TextLength => Some(len(a)),
        B::StatusSuccess => status(Res::LobbyGameStatus_Success_String),
        B::StatusGameFull => status(Res::LobbyGameStatus_GameFull_String),
        B::StatusGameInProgress => status(Res::LobbyGameStatus_GameInProgress_String),
        B::StatusUnpackFailure => status(Res::LobbyGameStatus_UnpackFailure_String),
        B::StatusNotInvited => status(Res::LobbyGameStatus_NotInvited_String),
        B::StatusCaptainRejectedYou => status(Res::LobbyGameStatus_CaptainRejectedYou_String),
        B::StatusInvalidPassword => status(Res::LobbyGameStatus_InvalidPassword_String),
        B::StatusDuplicateName => status(Res::LobbyGameStatus_DuplicateName_String),
        _ => None,
    }
}
