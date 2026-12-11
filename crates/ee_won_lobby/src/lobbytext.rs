//! The lobby hosts' text and event cases answered in Rust in the game (R6 WON GUI round 40): every case that only
//! made, read, edited or released a lobby text (a `GUIString`, whose text is ee_won_gui's guistrobj.rs `EeWonGstr`
//! since round 39) or read a WONGUI event's members (compobj.rs `EeWonCompEventRec`, read in place) is answered here
//! before the C++ host, which lost the case. Reached from the controls' (lobbyctl.rs, rows.rs), the dialogs'
//! (lobbydlg.rs), the popups' (lobbypopup.rs), the logics' (logics.rs) and RoutingLogic's (routelogic.rs) game
//! dispatches, only while the WON GUI is the game's (`compobj::is_game`): the drivers' scripted worlds answer the ops
//! as before.
//!
//! The texts' conventions are the hosts': a text argument is a `GUIStringData*` (NULL reads as the empty text, the
//! hosts' `Txt`), a held text carries one reference, and a `GUIString*` is one pointer to its text (a heap
//! `GUIString` is a `Box` of one: [`gstring_new`]). The C++ statics the compound cases shared (the text being
//! built, the formatted text's strings, the column text, the item text's bytes) are this module's slots.

use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};

use ee_won_gui::compobj::{event_rec, is_game, EeWonCompEventRec};
use ee_won_gui::guistrobj::{
    self as gs, data_units, ee_won_gstr_edit, ee_won_gstr_empty, ee_won_gstr_new, ee_won_gstr_read, gstr_ref,
    gstr_release, EeWonGstr, EeWonGstrOp as GOp, EeWonGstrRead as GRead,
};

use crate::lobbyctl::EeWonLobbyCtlOp as Op;
use crate::resource::EeWonLobbyRes as R;
use ee_won_core::sound::SoundCall as SC;
use ee_won_core::text::WonText;

// `offsetof(TextListItem, mText)` (LobbyNetCtrlHost.cpp asserts it): the item's text pointer (its colour is its
// record): ee_won_gui records.rs's, one per platform.
use ee_won_gui::records::EE_WON_TEXT_ITEM_TEXT_AT;
/// `offsetof(ChatCommandParser, mParser)` (LobbyNetCtrlHost.cpp asserts it): the parser's Rust object.
pub const EE_WON_CHAT_PARSER_AT: usize = 16;

// ---- the texts

/// A text argument: NULL is the empty text.
fn t(p: isize) -> *mut EeWonGstr {
    if p == 0 {
        ee_won_gstr_empty()
    } else {
        p as *mut EeWonGstr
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
    unsafe { (*(p as *const EeWonGstr)).buf.length as isize }
}

/// One of `GUIString`'s reads of `a` against the text `b` (or the read's other argument) and `x`, `y`.
fn read(op: GRead, a: isize, other: isize, x: i32, y: i32) -> isize {
    // SAFETY: live texts (NULL reads as empty)
    unsafe { ee_won_gstr_read(op, a as *const EeWonGstr, other as *const c_void, x, y) as isize }
}

/// `a.findNoCase(b, 0)` of two texts.
pub(crate) fn find_no_case(a: isize, b: isize) -> isize {
    read(GRead::FindNoCase, a, b, 0, 0)
}

/// `a.CompareNoCase(b)` of two texts.
pub(crate) fn compare_no_case(a: isize, b: isize) -> isize {
    read(GRead::CompareNoCase, a, b, 0, 0)
}

/// Resource string `row`'s text (`gLobbyResources[row].mString`, read in place).
pub(crate) fn res(row: isize) -> isize {
    crate::resource::string_data(row as usize)
}

/// `p` with one reference more.
pub(crate) fn held(p: *mut EeWonGstr) -> isize {
    // SAFETY: a live text
    unsafe { gstr_ref(p) };
    p as isize
}

/// One reference fewer (the text freed at none).
pub(crate) fn release(p: isize) {
    if p != 0 {
        // SAFETY: a held text
        unsafe { gstr_release(p as *const EeWonGstr) };
    }
}

/// A new text of `n` bytes of UTF-8 at `bytes` (`GUIString(const char*, n)`), no reference.
pub(crate) fn narrow_new(bytes: isize, n: usize) -> *mut EeWonGstr {
    // SAFETY: `n` bytes at `bytes` (the callers' contract)
    unsafe { ee_won_gstr_new(GOp::AssignNarrow, bytes as *const c_void, n as u16 as i32, 0) }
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

/// A model text member as a control's text argument: in the game the model's value made a text (given back on
/// drop); in a driver's world the host's own text (its `MGet`, borrowed).
pub(crate) enum TextArg {
    Borrowed(isize),
    Made(GuiText),
}

impl TextArg {
    /// The model's text member `t` of `obj` made a text.
    pub(crate) fn model(obj: isize, t: crate::modelobj::ModelText) -> Self {
        TextArg::Made(GuiText::new(&crate::modelobj::text(obj, t)))
    }
    /// The text's `GUIStringData*`, live while this is.
    pub(crate) fn data(&self) -> isize {
        match self {
            TextArg::Borrowed(p) => *p,
            TextArg::Made(t) => t.data(),
        }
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
unsafe fn append(slot: *mut *mut EeWonGstr, text: isize) {
    let other: *const EeWonGstr = t(text);
    // SAFETY: the contract; `other` a live text
    unsafe { ee_won_gstr_edit(GOp::Append, slot, (&other as *const *const EeWonGstr).cast(), 0, len(text) as i32, 0) };
}

/// [`append`] for the lobby's other modules (errscreen.rs).
///
/// # Safety
/// As [`append`].
pub(crate) unsafe fn append_text(slot: *mut *mut EeWonGstr, text: isize) {
    // SAFETY: the contract
    unsafe { append(slot, text) }
}

/// `slot->append(ch)`.
///
/// # Safety
/// As [`append`].
unsafe fn append_unit(slot: *mut *mut EeWonGstr, ch: i32) {
    // SAFETY: the contract
    unsafe { ee_won_gstr_edit(GOp::AppendUnit, slot, std::ptr::null(), ch, 0, 0) };
}

/// `slot->append(GUIString(s))` of a narrow literal.
///
/// # Safety
/// As [`append`].
unsafe fn append_str(slot: *mut *mut EeWonGstr, s: &str) {
    let n = held(narrow_new(s.as_ptr() as isize, s.len()));
    // SAFETY: the contract
    unsafe { append(slot, n) };
    release(n);
}

/// A `GUIString` read in place: one text pointer with its reference (a C++ static's stand-in).
pub(crate) struct Slot(AtomicPtr<EeWonGstr>);

impl Slot {
    pub(crate) const fn new() -> Self {
        Slot(AtomicPtr::new(std::ptr::null_mut()))
    }
    /// The current `EeWonGstr*`.
    pub(crate) fn get(&self) -> *mut EeWonGstr {
        self.0.load(Ordering::Acquire)
    }
    /// The `GUIString*`.
    pub(crate) fn ptr(&self) -> *mut *mut EeWonGstr {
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

/// `*slot = GUIString(p)`: the new text referenced, the old one released (nothing for the same text; NULL: empty).
///
/// # Safety
/// `slot` is a `GUIString` (NULL or a held text).
pub(crate) unsafe fn assign(slot: *mut *mut EeWonGstr, p: isize) {
    let new = t(p);
    // SAFETY: the contract
    let old = unsafe { *slot };
    if old != new {
        // SAFETY: a live text
        unsafe { gstr_ref(new) };
        // SAFETY: the contract
        unsafe { *slot = new };
        release(old as isize);
    }
}

/// `new GUIString(p)` (NULL: the empty text): a heap `GUIString`, one pointer holding its reference.
pub(crate) fn gstring_new(p: isize) -> isize {
    let text = t(p);
    // SAFETY: a live text
    unsafe { gstr_ref(text) };
    Box::into_raw(Box::new(text)) as isize
}

/// `delete (GUIString*)g` of one [`gstring_new`] made.
pub(crate) fn gstring_free(g: isize) {
    if g != 0 {
        // SAFETY: the contract: a Box this module made
        let b = unsafe { Box::from_raw(g as *mut *mut EeWonGstr) };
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
    let (f, x): (*const EeWonGstr, *const EeWonGstr) = (t(format), t(a));
    // SAFETY: two GUIStrings (each one text pointer)
    let r = unsafe {
        ee_won_gui::localize::ee_won_gui_localize(
            (&f as *const *const EeWonGstr).cast(),
            (&x as *const *const EeWonGstr).cast(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    held(r)
}

/// `((ChatCommandParser*)p)->SetInput(((LobbyClient*)client)->GetName())` (in the game).
fn set_parser_input(p: isize, client: isize) {
    let name = crate::modelobj::text(client, crate::modelobj::ModelText::ClientName).units().to_vec();
    crate::chatobj::with_parser_mut(p, |cp| cp.set_text(crate::chatobj::EeWonChatParserText::Input, name));
}

// ---- the events

/// A game event's record (`None` outside the game: the host's world answers).
fn ev(e: isize) -> Option<EeWonCompEventRec> {
    // SAFETY: a live ComponentEvent (the hosts' argument)
    event_rec(e).map(|r| unsafe { *r })
}

/// A game event's kind (0 outside the game).
pub(crate) fn event_kind(e: isize) -> i32 {
    ev(e).map_or(0, |r| r.kind)
}

/// `((ComponentEvent*)e)->GetControlId()`: the event's component's control id (compmem.rs, read in place).
pub(crate) fn event_control_id(e: isize) -> Option<isize> {
    Some(ee_won_gui::compmem::control_id(ev(e)?.comp) as isize)
}

/// The logic manager's reads of a click and its item (WONLobbyPrv.cpp's LogicMgrHost until R6 WON round 54; `None`:
/// the host's): the clicked item and button, whether the item is a menu item (its kind: a Rust-made item has no
/// vtable) and its menu id, the event's control id.
pub(crate) fn logicmgr_op(op: crate::logicmgr::EeWonLogicMgrOp, a: isize) -> Option<isize> {
    use crate::logicmgr::EeWonLogicMgrOp as M;
    if !is_game() {
        return None;
    }
    Some(match op {
        M::ClickItem => ev(a)?.item,
        M::ClickButton => ev(a)?.button as isize,
        M::IsMenuItem => (a != 0 && item_rec(a).mKind == ee_won_gui::records::EeWonListItemKind::Menu) as isize,
        // SAFETY: a live menu item (the op's contract)
        M::MenuId => (unsafe { (*ee_won_gui::records::menu_item(a)).mMenuId }) as isize,
        M::ControlId => event_control_id(a)?,
        _ => return None,
    })
}

// ---- the list items (TextListItem's text and colour, ListItem's members: read in place)

fn item_text(item: isize) -> *mut *mut EeWonGstr {
    (item as usize + EE_WON_TEXT_ITEM_TEXT_AT) as *mut *mut EeWonGstr
}

fn item_rec(item: isize) -> &'static mut ee_won_gui::records::EeWonListItemRec {
    // SAFETY: a live game list item (the hosts' argument)
    unsafe { &mut *ee_won_gui::records::list_item(item) }
}

// ---- the C++ statics of the compound cases

/// ChatAddFormatted's strings and the array of their `GUIString*`s (`sEELobbyFmtStrings`, `sEELobbyFmtText`).
static FMT: [Slot; 2] = [Slot::new(), Slot::new()];
struct FmtTexts([*const *mut EeWonGstr; 2]);
// SAFETY: two pointers to the statics above, never written
unsafe impl Sync for FmtTexts {}
static FMT_TEXTS: FmtTexts = FmtTexts([FMT[0].0.as_ptr().cast_const(), FMT[1].0.as_ptr().cast_const()]);
/// EeColumn's text (`sEELobbyColumnText`).
static COLUMN: Slot = Slot::new();
/// `LOBBY_SOUND(row)->call(a)` (R6 WON GUI round 41: the sounds are soundobj.rs's).
fn snd(row: crate::resource::EeWonLobbyRes, call: ee_won_core::sound::SoundCall, a: isize) -> isize {
    crate::eesound::res_sound(row, call, a)
}

/// The controls' text and event ops (lobbyctl.rs and rows.rs, in the game; `None`: the host's).
pub(crate) fn ctl_op(op: Op, a: isize, b: isize, c: isize) -> Option<isize> {
    if !is_game() {
        return None;
    }
    let r = match op {
        Op::ResText => res(a),
        // the lobby music and the click and logon sounds
        Op::MusicResume => snd(R::LobbyGlobal_LobbyMusic_Sound, SC::Resume, 0),
        Op::MusicStop => snd(R::LobbyGlobal_LobbyMusic_Sound, SC::Stop, 0),
        Op::ClickSoundMute => snd(R::LobbyGlobal_ButtonClick_Sound, SC::SetMuted, a),
        Op::LogonSoundStop => snd(R::LobbyGlobal_SierraLogon_Sound, SC::Stop, 0),
        Op::TextFind => read(GRead::Find, a, b, 0, 0),
        Op::TextToInt => read(GRead::ToInt, a, 0, 0, 0),
        Op::TextCompareNoCase => read(GRead::CompareNoCase, a, b, 0, 0),
        Op::TextFindNoCase => read(GRead::FindNoCase, a, b, 0, 0),
        Op::TextFindRes => read(GRead::FindNoCase, a, res(b), 0, 0),
        Op::TextLen => len(a),
        Op::TextAt => units(a).get(b as usize).map_or(0, |&u| u as i32 as isize),
        Op::TextEquals => isize::from(read(GRead::Compare, a, b, 0, 0) == 0),
        Op::TextAlloc => narrow_new(a, b as usize) as isize,
        // an input box's `GetText()`, a combo box's `mEdit->GetText()` (no reference added)
        Op::InputText => input_text(a),
        Op::ComboEditText => input_text(combo_edit(a)),
        // `LobbyAddFilterValue(Txt(a), Txt(b))`, `LobbyRemoveFilterValue(Txt(a), Txt(b))`
        Op::AddFilterValue => {
            crate::persistobj::game_call_texts(crate::persistobj::EeWonPersistCall::AddFilterValue, a, b, 0)?
        }
        Op::RemoveFilterValue => {
            crate::persistobj::game_call_texts(crate::persistobj::EeWonPersistCall::RemoveFilterValue, a, b, 0)?
        }
        // the text's narrow bytes (UTF-8) into the buffer `b` of `c` bytes (as many as fit); their count
        Op::TextBytes => {
            let bytes = ee_won_core::guistring::narrow(&units(a), gs::EE_WON_GSTR_WCHAR as u32);
            let n = bytes.len().min(c as usize);
            if n > 0 {
                // SAFETY: the caller's buffer of `c` bytes
                unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), b as *mut u8, n) };
            }
            bytes.len() as isize
        }
        // the held text `a` (its reference now the result's) with the text `b`, or the bytes `b` of `c`, after it
        Op::TextAppend | Op::TextAppendBytes => {
            let mut s = a as *mut EeWonGstr;
            if op == Op::TextAppend {
                // SAFETY: `s` holds `a`'s reference
                unsafe { append(&mut s, b) };
            } else {
                let n = held(narrow_new(b, c as usize));
                // SAFETY: as above
                unsafe { append(&mut s, n) };
                release(n);
            }
            s as isize
        }
        // the chat parser's members
        Op::ParserNumber => {
            use crate::chatobj::EeWonChatParserNumber as N;
            let n = match b {
                0 => N::Prefix,
                1 => N::Error,
                _ => N::Command,
            };
            crate::chatobj::with_parser(a, |cp| cp.number(n) as i32 as isize)
        }
        Op::ParserText => {
            use crate::chatobj::EeWonChatParserText as T;
            let which = if b == 0 { T::TargetName } else { T::Text };
            crate::chatobj::with_parser(a, |cp| held_units(cp.text(which)))
        }
        Op::ParserHelp => crate::chatobj::with_parser_mut(a, |cp| held_units(cp.help(b as u16))),
        Op::ParserClients => crate::chatobj::with_parser(a, |cp| cp.object(0)),
        Op::ParserHandleInput => {
            let input_units = units(b);
            isize::from(crate::chatobj::with_parser_mut(a, |cp| cp.handle_input_list(&input_units)))
        }
        // `Held(LobbyFormatString(LOBBY_STRING(a), ((ChatCommandParser*)b)->GetTargetName()))`
        Op::FormatTarget => {
            let target = crate::chatobj::with_parser(b, |cp| {
                held_units(cp.text(crate::chatobj::EeWonChatParserText::TargetName))
            });
            let r = format(res(a), target);
            release(target);
            r
        }
        // the parser's prefix and command `b`, then the quoted name (`c`, else the target's), one reference
        Op::ParserCommandText => {
            let (prefix, cmd_units, target_units) = crate::chatobj::with_parser(a, |cp| {
                (
                    cp.number(crate::chatobj::EeWonChatParserNumber::Prefix) as i32,
                    cp.command_string(b as i32).to_vec(),
                    if c == 0 { cp.text(crate::chatobj::EeWonChatParserText::TargetName).to_vec() } else { Vec::new() },
                )
            });
            let mut s = held(ee_won_gstr_empty()) as *mut EeWonGstr;
            // SAFETY: `s` is the built text's reference
            unsafe {
                append_unit(&mut s, prefix);
                let command = held_units(&cmd_units);
                append(&mut s, command);
                release(command);
                append_str(&mut s, " \"");
                if c != 0 {
                    append(&mut s, c);
                } else {
                    let target = held_units(&target_units);
                    append(&mut s, target);
                    release(target);
                }
                append_str(&mut s, "\" ");
            }
            s as isize
        }
        Op::FmtSetString => {
            FMT.get(a as usize)?.set(b);
            0
        }
        Op::FmtTexts => FMT_TEXTS.0.as_ptr() as isize,
        Op::ColumnTextSet => {
            COLUMN.set(a);
            0
        }
        Op::ColumnText => COLUMN.ptr() as isize,
        // the events' members
        Op::EvType => ev(a)?.kind as isize,
        Op::EvComboItem | Op::EvTreeItem | Op::EvListItem => ev(a)?.item,
        Op::EventX => ev(a)?.x as isize,
        Op::EventY => ev(a)?.y as isize,
        Op::EventActiveSel | Op::EventDoubleClick => ev(a)?.flag as isize,
        Op::EventButton => ev(a)?.button as isize,
        Op::EventControlId => event_control_id(a)?,
        // a text row's text and colour
        Op::ItemSetText => {
            // SAFETY: a live text row's text
            unsafe { assign(item_text(a), b) };
            0
        }
        Op::ItemSetTextRes => {
            // SAFETY: as above
            unsafe { assign(item_text(a), res(b)) };
            0
        }
        Op::ItemTextErase => {
            // SAFETY: as above
            unsafe { assign(item_text(a), 0) };
            0
        }
        Op::ItemTextAppend => {
            // SAFETY: as above
            unsafe { append(item_text(a), b) };
            0
        }
        // SAFETY: two live text rows' texts
        Op::ItemTextCompare => {
            read(GRead::CompareNoCase, unsafe { *item_text(a) } as isize, unsafe { *item_text(b) } as isize, 0, 0)
        }
        // SAFETY: a live text row's text
        Op::TextItemIs => isize::from(read(GRead::Compare, unsafe { *item_text(a) } as isize, b, 0, 0) == 0),
        // SAFETY: a live text row's colour
        // SAFETY: a live text row's colour
        Op::ItemGetColor => (unsafe { (*ee_won_gui::records::text_list_item(a)).mColor }) as isize,
        Op::ItemSetColor => {
            // SAFETY: as above
            unsafe { (*ee_won_gui::records::text_list_item(a)).mColor = b as i32 };
            0
        }
        Op::ItemGetHeight => item_rec(a).mHeight as isize,
        Op::ItemGetTop => item_rec(a).mTop as isize,
        Op::ItemGetWidth => item_rec(a).mWidth as isize,
        Op::ItemGetSelected => isize::from(item_rec(a).mSelected),
        Op::ItemGetSelectable => isize::from(item_rec(a).mSelectable),
        Op::ItemSetHeight => {
            item_rec(a).mHeight = b as i32;
            0
        }
        Op::ItemSetTop => {
            item_rec(a).mTop = b as i32;
            0
        }
        Op::ItemSetWidth => {
            item_rec(a).mWidth = b as i32;
            0
        }
        Op::ItemSetSelected => {
            item_rec(a).mSelected = b != 0;
            0
        }
        Op::ItemSetSelectable => {
            item_rec(a).mSelectable = b != 0;
            0
        }
        _ => return None,
    };
    Some(r)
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

/// `GetWONStatusString` for the C++ (WONLobbyCore.h's inline): a text with one reference.
pub(crate) fn ee_won_lobby_status_string(status: i32) -> *mut EeWonGstr {
    status_string(status) as *mut EeWonGstr
}

/// The item text's bytes ItemText gave (`sDlgItemText`: valid until the next).
static ITEM_BYTES: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// The dialogs' text and event ops (lobbydlg.rs and dlgsplit.rs, in the game; `None`: the host's).
pub(crate) fn dlg_op(op: crate::lobbydlg::EeWonLobbyDlgOp, a: isize, b: isize) -> Option<isize> {
    use crate::lobbydlg::EeWonLobbyDlgOp as D;
    if !is_game() {
        return None;
    }
    let r = match op {
        D::EventDoubleClick => ev(a)?.flag as isize,
        D::EventButton => ev(a)?.button as isize,
        D::TextCompare => read(GRead::Compare, a, b, 0, 0),
        D::TextRecord => held_units(&wide_units(a, b as usize)),
        D::TextFormatRes => format(res(a), b),
        D::TitleNew => gstring_new(res(a)),
        D::TitleAppendSpace => {
            // SAFETY: a GUIString TitleNew made
            unsafe { append_str(a as *mut *mut EeWonGstr, " ") };
            0
        }
        // `((GUIString*)a)->append(((LobbyClient*)b)->GetName())` (WONLobbyPrv.cpp's until R6 WON round 54)
        D::TitleAppendName => {
            let n = GuiText::new(&crate::modelobj::name_of(b, true, false));
            // SAFETY: a GUIString TitleNew made; the name's text, live for the call
            unsafe { append(a as *mut *mut EeWonGstr, n.data()) };
            0
        }
        D::TitleFree => {
            gstring_free(a);
            0
        }
        // `GUIString((const char*)a).length()`
        D::NameLength => {
            // SAFETY: a NUL-terminated string
            let n = unsafe { std::ffi::CStr::from_ptr(a as *const std::ffi::c_char) }.to_bytes().len();
            let s = held(narrow_new(a, n));
            let l = len(s);
            release(s);
            l
        }
        // the text row's text as narrow bytes, valid until the next
        D::ItemText => {
            // SAFETY: a live text row's text
            let text = unsafe { *item_text(a) } as isize;
            let mut v = ee_won_core::guistring::narrow(&units(text), gs::EE_WON_GSTR_WCHAR as u32);
            v.push(0);
            let mut g = ITEM_BYTES.lock().unwrap_or_else(|e| e.into_inner());
            *g = v;
            g.as_ptr() as isize
        }
        _ => return None,
    };
    Some(r)
}

/// The popups' event ops (lobbypopup.rs, in the game).
pub(crate) fn popup_op(op: crate::lobbypopup::EeWonLobbyPopupOp, a: isize) -> Option<isize> {
    use crate::lobbypopup::EeWonLobbyPopupOp as P;
    match op {
        P::EventItem => Some(ev(a)?.item),
        P::EventButton => Some(ev(a)?.button as isize),
        // SAFETY: the game's live menu item `a` (the event's), its record (ee_won_gui records.rs)
        P::ItemMenuId => Some(unsafe { (*ee_won_gui::records::menu_item(a)).mMenuId } as isize),
        _ => None,
    }
}

/// The logics' text ops (InitLogic's: logics.rs, in the game). Its texts are heap `GUIString`s.
pub(crate) fn logic_op(op: crate::logics::EeWonLogicOp, a: isize, b: isize) -> Option<isize> {
    use crate::logics::EeWonLogicOp as L;
    if !is_game() {
        return None;
    }
    let slot = a as *mut *mut EeWonGstr;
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
            use crate::lobbyevt::EeWonLobbyEvtField as F;
            use crate::persistobj::EeWonPersistCall as P;
            let (name, password) = crate::lobbyevt::with_shell(a, |e| {
                let pw = if op == L::AddUserWithPassword { e.bytes(F::Password).to_vec() } else { Vec::new() };
                (e.bytes(F::UserName).to_vec(), pw)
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
/// (`new GUIString(..)` of a game's name or password, the parser's text and the dialogs' input texts) are
/// [`gstring_new`]'s, which TextFree gives back.
pub(crate) fn route_op(op: crate::routelogic::EeWonRouteLogicOp, logic: isize, a: isize, b: isize) -> Option<isize> {
    use crate::lobbydlg::EeWonLobbyDlgCall as C;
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
        // (the routing dialogs' slots: 0 add friend, 1 admin action, 3 create room, 5 password)
        R::DialogText => gstring_new(match a {
            1 => dialog_input(logic, 3, 0)?,
            2 => input_text(dlg_call(logic_dialog(logic, 3), C::GetPassword, 0, 0, 0)?),
            3 => dialog_input(logic, 5, 0)?,
            4 => dialog_input(logic, 1, 2)?,
            5 => dialog_input(logic, 0, 0)?,
            _ => return None,
        }),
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
        R::EventComponent => ev(a)?.comp,
        R::EventType => ev(a)?.kind as isize,
        _ => return None,
    };
    Some(r)
}

/// `offsetof(RustLogic, mDialog)`, the shell's dialog slots (`SmartPtr<Component>[6]`; DialogLogic.cpp registers it,
/// 0 in a driver's world).
static LOGIC_DIALOGS_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// `offsetof(ComboBox, mEdit)`, the combo box's input box (`SmartPtr<InputBox>`).
static COMBO_EDIT_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Registers `offsetof(RustLogic, mDialog)` and `offsetof(ComboBox, mEdit)` (the game, at static initialisation).
pub fn ee_won_lobbytext_dialog_at(logic_dialogs: usize, combo_edit: usize) {
    use std::sync::atomic::Ordering::Release;
    COMBO_EDIT_AT.store(combo_edit, Release);
    LOGIC_DIALOGS_AT.store(logic_dialogs, Release);
}

/// A combo box's `mEdit.get()` (0 outside the game).
pub(crate) fn combo_edit(combo: isize) -> isize {
    let at = COMBO_EDIT_AT.load(std::sync::atomic::Ordering::Acquire);
    if at == 0 || combo == 0 {
        return 0;
    }
    // SAFETY: a live ComboBox: its input box pointer at the registered offset
    of(combo + at as isize)
}

/// The shell `logic`'s dialog in slot `k` (`L->mDialog[k].get()`; 0 outside the game).
fn logic_dialog(logic: isize, k: usize) -> isize {
    if crate::logicshell::is_made(logic as *const std::ffi::c_void) {
        return crate::logicshell::dialog_at(logic as *const std::ffi::c_void, k) as isize;
    }
    let at = LOGIC_DIALOGS_AT.load(std::sync::atomic::Ordering::Acquire);
    if at == 0 || logic == 0 {
        return 0;
    }
    // SAFETY: a live RustLogic: its dialog slots (one pointer each) at the registered offset
    unsafe { *((logic as usize + at + k * std::mem::size_of::<usize>()) as *const isize) }
}

/// An input box's `GetText()` (its Rust box's real text; the empty text for NULL or outside the game).
fn input_text(input: isize) -> isize {
    if input == 0 {
        return ee_won_gstr_empty() as isize;
    }
    ee_won_gui::inputobj::game_real_text(input).unwrap_or_else(|| ee_won_gstr_empty() as isize)
}

/// `L->mDialog[k]->InputText(member)` (`None` outside the game).
fn dialog_input(logic: isize, k: usize, member: isize) -> Option<isize> {
    let input = dlg_call(logic_dialog(logic, k), crate::lobbydlg::EeWonLobbyDlgCall::Slot, member, 0, 0)?;
    Some(input_text(input))
}

/// Sets `L->mDialog[k]->InputText(member)` to `text` (`false` outside the game or if the control has no Rust box).
pub(crate) fn set_dialog_input(target: crate::lanview::DialogInputTarget, text: &str) -> bool {
    let Some(input) = dlg_call(
        logic_dialog(target.logic, target.slot),
        crate::lobbydlg::EeWonLobbyDlgCall::Slot,
        target.member,
        0,
        0,
    ) else {
        return false;
    };
    let units: Vec<u32> = text.chars().map(u32::from).collect();
    ee_won_gui::inputobj::game_set_text(input, &units)
}

/// The game's lobby dialog `d`'s Rust object (`None` outside the game, unregistered or not a lobby dialog).
pub(crate) fn dialog_rust(d: isize) -> Option<crate::lobbydlg::LobbyDlgRef> {
    if LOGIC_DIALOGS_AT.load(std::sync::atomic::Ordering::Acquire) == 0 || d == 0 || !is_game() {
        return None;
    }
    crate::lobbydlg::ee_won_lobbydlg_of(d as *const std::ffi::c_void)
}

/// `((LobbyRustDialog*)d)->LCall(call, a, b, c)` on the game's dialog `d` (`None` outside the game).
fn dlg_call(d: isize, call: crate::lobbydlg::EeWonLobbyDlgCall, a: isize, b: isize, c: isize) -> Option<isize> {
    let dlg = dialog_rust(d)?;
    Some(dlg.call(call, a, b, c))
}

/// DialogLogic's dialog texts (dlglogic.rs, in the game): the status dialog's texts and status, the OK/Cancel
/// dialog's texts and buttons.
pub(crate) fn dlglogic_op(
    op: crate::dlglogic::EeWonDlgLogicOp,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
) -> Option<isize> {
    use crate::dlglogic::EeWonDlgLogicOp as L;
    use crate::lobbydlg::EeWonLobbyDlgCall as C;
    use crate::resource::EeWonLobbyRes as Res;
    match op {
        L::StatusSetText => dlg_call(a, C::SetText, b, c, isize::from(d != 0)).map(|_| 0),
        // `((LobbyRustDialog*)a)->LCall(SetStartTick, WONTickCount())`
        L::StatusSetStartTick => dlg_call(a, C::SetStartTick, ee_won_net::ops::tick() as isize, 0, 0).map(|_| 0),
        // `GUIString aStatus = GetWONStatusString(b); a->SetStatus(aStatus, false)`
        L::StatusSetStatus => {
            if LOGIC_DIALOGS_AT.load(std::sync::atomic::Ordering::Acquire) == 0 || a == 0 || !is_game() {
                return None;
            }
            let status = status_string(b as i32);
            let slot = status;
            dlg_call(a, C::SetStatus, &slot as *const isize as isize, 0, 0);
            release(status);
            Some(0)
        }
        // `const GUIString* aButtons[2] = {&(Yes or OK), &(No or Cancel)}; a->SetText(b, c, aButtons)`
        L::OkCancelSetText => {
            let (first, second) = if d != 0 {
                (Res::LobbyGlobal_Yes_String, Res::LobbyGlobal_No_String)
            } else {
                (Res::LobbyGlobal_OK_String, Res::LobbyGlobal_Cancel_String)
            };
            let buttons = [crate::resource::string_slot(first as usize), crate::resource::string_slot(second as usize)];
            dlg_call(a, C::SetText, b, c, buttons.as_ptr() as isize).map(|_| 0)
        }
        _ => None,
    }
}

/// The EE game's text comparison (eegame.rs, in the game).
pub(crate) fn eegame_op(op: crate::eegame::EeWonEeGameOp, a: isize, b: isize) -> Option<isize> {
    use crate::eegame::EeWonEeGameOp as G;
    if !is_game() {
        return None;
    }
    match op {
        G::StringsEqual => Some(isize::from(read(GRead::Compare, a, b, 0, 0) == 0)),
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
        L::EventComponent => ev(a)?.comp,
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
