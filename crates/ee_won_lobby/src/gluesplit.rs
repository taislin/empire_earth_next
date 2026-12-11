//! The EE lobby glue host's multi-statement cases composed in Rust (R6 WON round 32): an op eeglue.rs, eegamefn.rs
//! or eewindow.rs sends that was a run of C++ statements in EELobbyGlueHost.cpp is answered here in the game, each
//! C++ statement one case of the same host (`EeWonEeGlueOp` from 500), in the original's order. Only while the
//! host is the game's (`ee_won_eeglue_set_game_host`): the drivers' scripted hosts (won_eeglue_test,
//! won_eewindow_test) still see the ops whole.
//!
//! The C++ locals the statements shared (the resource table, the player colour, the saved game's length, the
//! address list) are the host's statics, set and cleared by ops where the local was made and went out of scope.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::eeglue::{EeWonEeGlueField as F, EeWonEeGlueOp as Op};

/// Held `ResourceConfigTable*` (`RcBoxed`) while `ResInit`..`ResDone` runs in the game.
static RES_TABLE: AtomicUsize = AtomicUsize::new(0);

fn res_loader_cb(c: *mut std::ffi::c_void) {
    // SAFETY: `c` is the live `ComponentConfig*`
    unsafe { crate::eeglue::ee_won_eeglue_call(crate::eeglue::EeWonEeGlueCall::GetComponents, c as isize, 0, 0) };
}

/// The calls out: the host's op with its six arguments.
pub type Out<'a> = &'a dyn Fn(Op, isize, isize, isize, isize, isize, isize) -> isize;

/// The game's record layer (ee_game won_glue.rs, R6 WON lobby and network round 41): a leaf op on the options' or a
/// player's fields (`OptGet*`, `OptSet*`, `PlayerGet*`, `PlayerSet*`, ...) answered on the Rust records the C++
/// classes derive from, with its first argument (`None`: the host's own case).
pub type FieldLayer = for<'a> fn(Op, isize, Out<'a>) -> Option<isize>;

static FIELDS: std::sync::OnceLock<FieldLayer> = std::sync::OnceLock::new();

/// Binds the game's record layer (once; the game's host only, the drivers never bind it).
pub fn set_field_layer(layer: FieldLayer) {
    let _ = FIELDS.set(layer);
}

fn field(op: Op, a: isize, out: Out) -> Option<isize> {
    FIELDS.get().and_then(|f| f(op, a, out))
}

fn is_game() -> bool {
    ee_won_core::game::is_game()
}

/// The one-call cases answered on the game's Rust objects (R6 WON lobby/net round 44; EELobbyGlueHost.cpp's): a
/// lobby game's reads, a game list row's game, the paint's colour and font height, a combo box's clear.
fn game_one(op: Op, a: isize, b: isize) -> Option<isize> {
    use ee_won_gui::gfxobj::EeWonGfxCall as G;
    Some(match op {
        Op::GameRust => crate::modelobj::shell_ee(a),
        Op::GameIsHost => crate::modelobj::game_is_host(a) as isize,
        Op::ItemGame => crate::rows::ctl_op(crate::lobbyctl::EeWonLobbyCtlOp::RowGame, a, 0, 0).unwrap_or(isize::MIN),
        Op::SetColor => {
            crate::widgets::gcall(a, G::SetColor, b as i32, 0, 0, 0, 0);
            0
        }
        Op::FontHeight => crate::widgets::graphics_font_height(a),
        Op::ComboClear => crate::widgets::combo_clear(a)?,
        Op::SetProductName => {
            const PROD: [u16; 5] = [b'E' as u16, b'E' as u16, b'A' as u16, b'O' as u16, b'C' as u16];
            crate::gameprv::init_auth(&PROD, None);
            0
        }
        Op::ScreenHold => {
            let ct = crate::gameprv::ee_won_lobby_get_container();
            if !ct.is_null() {
                crate::hostops::rc(true, ct as isize);
            }
            ct as isize
        }
        Op::GlueLobbyShutdown => {
            crate::gameprv::ee_won_lobby_shutdown();
            0
        }
        Op::ResInit => {
            let tbl = ee_won_gui::compcfg::ee_won_cc_table_made();
            crate::hostops::rc(true, tbl as isize);
            let old = RES_TABLE.swap(tbl as usize, Ordering::AcqRel);
            if old != 0 {
                crate::hostops::rc(false, old as isize);
            }
            // SAFETY: tbl is a live RcBoxed resource table
            unsafe { ee_won_net::rckind::boxed_data(tbl) as isize }
        }
        Op::ResAddMusic => {
            let tbl = RES_TABLE.load(Ordering::Acquire) as *mut std::ffi::c_void;
            // SAFETY: tbl is the live resource table; static C strings
            unsafe {
                ee_won_gui::compcfg::ee_won_cc_table_add_sound(
                    tbl,
                    c"LobbyGlobal".as_ptr(),
                    c"LobbyMusic".as_ptr(),
                    crate::eesound::ee_won_eesound_music(),
                );
            }
            0
        }
        Op::ResAddLoader => {
            let tbl = RES_TABLE.load(Ordering::Acquire) as *mut std::ffi::c_void;
            crate::gameprv::add_loader(tbl, Some(res_loader_cb));
            0
        }
        Op::ResDone => {
            let old = RES_TABLE.swap(0, Ordering::AcqRel);
            if old != 0 {
                crate::hostops::rc(false, old as isize);
            }
            0
        }
        Op::FindConnectDialog => crate::gameprv::find_dialog_held(
            a as *mut std::ffi::c_void,
            crate::lobbydlg::EeWonLobbyDlgKind::Connect,
            c"EELobbyConnectDialog",
            c"EELobbyInit.cpp",
            329,
        ) as isize,
        Op::FindFileDialog => crate::gameprv::find_dialog_held(
            a as *mut std::ffi::c_void,
            crate::lobbydlg::EeWonLobbyDlgKind::File,
            c"EELobbyFileDialog",
            c"EELobbyInit.cpp",
            328,
        ) as isize,
        _ => return None,
    })
}

/// A lobby text (`GlueText(kind, value)`: eeglue.rs's `EeWonEeGlueText`) with one reference: a map type's name is
/// the host's (`MapTypeTextHeld`); in a driver's world the host's `TextHeld`.
fn text_held(kind: isize, value: isize, out: Out) -> isize {
    use crate::eeglue::EeWonEeGlueText as T;
    use crate::lobbytext as lt;
    if !is_game() {
        return out(Op::TextHeld, kind, value, 0, 0, 0, 0);
    }
    let empty = || lt::held(ee_won_gui::guistrobj::ee_won_gstr_empty());
    match kind {
        k if k == T::Resource as isize => {
            // SAFETY: the string's GUIString (one text pointer)
            lt::held(crate::eeresource::string_data(value as i32 as usize))
        }
        // `sprintf("%ld", (long)value)`
        k if k == T::Number as isize => {
            let s = (value as i32).to_string();
            lt::held(lt::narrow_new(s.as_ptr() as isize, s.len()))
        }
        k if k == T::MapType as isize => out(Op::MapTypeTextHeld, value, 0, 0, 0, 0, 0),
        k if k == T::Data as isize && value != 0 => lt::held(value as *mut _),
        _ => empty(),
    }
}

/// The op `op` with the arguments `v` answered here (`None`: the host's own case).
pub(crate) fn game_op(op: Op, v: [isize; 6], out: Out) -> Option<isize> {
    if let Some(r) = field(op, v[0], out) {
        return Some(r);
    }
    let o = |op: Op, a: isize, b: isize| {
        if let Some(r) = field(op, a, out) {
            return r;
        }
        if is_game() {
            if let Some(r) = game_one(op, a, b) {
                return r;
            }
        }
        out(op, a, b, 0, 0, 0, 0)
    };
    let [a, b, c, ..] = v;
    if is_game() {
        if let Some(r) = game_one(op, a, b) {
            return Some(r);
        }
    }
    let r = match op {
        // `GUIString aText = GlueText(b, c); return g->mFont->GetStringWidth(aText, 0, aText.length());`
        Op::TextWidth => {
            let t = text_held(b, c, out);
            let w = o(Op::GfxTextWidthHeld, a, t);
            o(Op::Release, t, 0);
            w
        }
        // the lobby's texts (`GlueText(kind, value)`), in the game
        Op::TextHeld => {
            if !is_game() {
                return None;
            }
            text_held(a, b, out)
        }
        // `((Graphics*)a)->DrawString(GlueText(b, c), d, e)`
        Op::DrawText => {
            if !is_game() {
                return None;
            }
            let t = text_held(b, c, out);
            let p = t as *const ee_won_gui::guistrobj::EeWonGstr;
            // SAFETY: the game's Graphics (its record first); the text a GUIString (one pointer) for the call
            unsafe {
                ee_won_gui::gfxrun::ee_won_graphics_call(
                    a as *mut ee_won_gui::gfxrun::EeWonGraphics,
                    ee_won_gui::gfxobj::EeWonGfxCall::DrawString,
                    v[3] as i32,
                    v[4] as i32,
                    crate::lobbytext::len(t) as i32,
                    0,
                    0,
                    0,
                    0,
                    (&p as *const *const ee_won_gui::guistrobj::EeWonGstr).cast(),
                )
            };
            crate::lobbytext::release(t);
            0
        }
        // `GlueText(b, c).findNoCase(*(const GUIString*)d, 0)`
        Op::TextFind => {
            if !is_game() {
                return None;
            }
            let t = text_held(b, c, out);
            let r = crate::lobbytext::find_no_case(t, crate::lobbytext::of(v[3]));
            crate::lobbytext::release(t);
            r
        }
        // `GlueText(a, b).CompareNoCase(GlueText(c, d))`
        Op::TextCompareNoCase => {
            if !is_game() {
                return None;
            }
            let (ta, tb) = (text_held(a, b, out), text_held(c, v[3], out));
            let r = crate::lobbytext::compare_no_case(ta, tb);
            crate::lobbytext::release(ta);
            crate::lobbytext::release(tb);
            r
        }
        // `LobbyAddGameOption(a ? "MapType" : "Epoch", GlueText(b, c), true)`
        Op::AddGameOption => {
            if !is_game() {
                return None;
            }
            let name: &str = if a != 0 { "MapType" } else { "Epoch" };
            let column = crate::lobbytext::held(crate::lobbytext::narrow_new(name.as_ptr() as isize, name.len()));
            let t = text_held(b, c, out);
            crate::persistobj::game_call_texts(crate::persistobj::EeWonPersistCall::AddGameOption, column, t, 1);
            crate::lobbytext::release(t);
            crate::lobbytext::release(column);
            0
        }
        Op::SetFactories => {
            // (the SDK's game and player factories are LobbyGame::CreateGame's and CreatePlayer's own: R6 WON round 55)
            crate::rows::ee_won_lobby_rows_ee_details(); // the game list's rows paint the EE game's details
            0
        }
        // `gEELobbyRootWindow->SetSoundDecoder(new EELobbySoundDecoder)` (R6 WON GUI round 41: eesound.rs's)
        Op::RootSoundDecoder => {
            crate::eesound::install_decoder();
            0
        }
        Op::AddResources => {
            for op in [
                Op::ResInit,
                Op::ResAllocGameOptions,
                Op::ResAllocPlayerOptions,
                Op::ResAllocColorButton,
                Op::ResAllocFileDialog,
                Op::ResAllocConnectDialog,
                Op::ResAddMusic,
                Op::ResAddLoader,
                Op::ResDone,
            ] {
                // the allocators Rust adds in the game (lobbyalloc.rs, R6 WON round 54)
                if op == Op::ResInit {
                    // (in the game the table's Rust object: its loader registered here, R6 WON round 54)
                    crate::eeresource::game_init(o(op, 0, 0));
                } else if !crate::lobbyalloc::glue(op) {
                    o(op, 0, 0);
                }
            }
            0
        }
        // `EEGetPlayerColor(a)`'s channels into the `float[3]` `b`
        Op::PlayerColor => {
            o(Op::PlayerColorGet, a, 0);
            o(Op::PlayerColorRed, b, 0);
            o(Op::PlayerColorGreen, b + 4, 0);
            o(Op::PlayerColorBlue, b + 8, 0);
            0
        }
        // `aData->mLength`, and with `b` its units copied to the `uint32_t*` `b` (R6 WON round 33)
        // (the game's units read in place since R6 WON GUI round 40; a driver's world answers the two ops)
        Op::StringUnits if ee_won_core::game::is_game() => {
            let u = crate::lobbytext::units(a);
            if b != 0 {
                // SAFETY: the caller's buffer of `mLength` units (the op's contract)
                unsafe { std::ptr::copy_nonoverlapping(u.as_ptr(), b as *mut u32, u.len()) };
            }
            u.len() as isize
        }
        Op::StringUnits => {
            let n = o(Op::StringLength, a, 0);
            if b != 0 {
                for i in 0..n.max(0) as u32 as isize {
                    // SAFETY: the caller's buffer of `mLength` units (the op's contract)
                    unsafe { *(b as *mut u32).offset(i) = o(Op::StringUnitAt, a, i) as u32 };
                }
            }
            n
        }
        Op::FindDialog => o(if b != 0 { Op::FindConnectDialog } else { Op::FindFileDialog }, a, 0),
        Op::SaveNew => {
            let s = o(Op::SaveAlloc, 0, 0);
            o(Op::SaveSetFile, s, a);
            s
        }
        Op::SaveLength => {
            o(Op::SaveLengthClear, 0, 0);
            o(Op::SaveGetLength, a, 0);
            o(Op::SaveLengthValue, 0, 0)
        }
        Op::SaveLoadHeader => {
            o(Op::SaveSetMajor, a, 0);
            o(Op::SaveSetMinor, a, 0);
            o(Op::SaveLoadFile, a, 0)
        }
        Op::OptionsBegin => {
            o(Op::OptionsWriteLock, 0, 0);
            o(Op::OptionsCopyLobby, 0, 0);
            o(Op::OptionsSetMultiplayer, 0, 0);
            o(Op::OptionsClearCheats, 0, 0);
            0
        }
        Op::AddressesGet => {
            o(Op::AddressListFill, 0, 0);
            let v = o(Op::AddressVectorNew, 0, 0);
            o(Op::AddressListClear, 0, 0);
            v
        }
        Op::DeleteCommunications => {
            o(Op::CommDelete, 0, 0);
            o(Op::CommClear, 0, 0);
            0
        }
        // the run loop's locks (EEUserInterface::ProcessActions' order)
        Op::LocksRelease => {
            o(Op::WorldWriteUnlock, 0, 0);
            o(Op::UiUnlockCopy, 0, 0);
            0
        }
        Op::LocksRetake => {
            o(Op::UiLockCopy, 0, 0);
            o(Op::WorldWriteLock, 0, 0);
            0
        }
        // the options' and players' fields: the field's own op (R6 WON round 35; an unknown field reads 0)
        Op::OptionsField if b == F::MapTypeIndex as isize => {
            o(Op::MapIndexClear, 0, 0);
            o(Op::OptGetMapTypeIndex, a, 0)
        }
        Op::OptionsField => opt_get(b).map_or(0, |op| o(op, a, 0)),
        Op::OptionsPlayer => player_get(c).map_or(0, |op| o(op, o(Op::OptionsPlayerAt, a, b), 0)),
        Op::OptionSet => opt_set(a).map_or(0, |op| o(op, b, 0)),
        Op::PlayerSet => player_set(a).map_or(0, |op| o(op, b, 0)),
        _ => return None,
    };
    Some(r)
}

/// The field ops (R6 WON round 35): a field's read of the options, its write of the game's options, a player's
/// read and the player being made's write (`None`: the original's `default` case, 0 and no statement).
fn opt_get(f: isize) -> Option<Op> {
    Some(match f {
        x if x == F::MapSize as isize => Op::OptGetMapSize,
        x if x == F::Resources as isize => Op::OptGetResources,
        x if x == F::EpochStart as isize => Op::OptGetEpochStart,
        x if x == F::EpochEnd as isize => Op::OptGetEpochEnd,
        x if x == F::Variant as isize => Op::OptGetVariant,
        x if x == F::Difficulty as isize => Op::OptGetDifficulty,
        x if x == F::GameSpeed as isize => Op::OptGetGameSpeed,
        x if x == F::UnitLimit as isize => Op::OptGetUnitLimit,
        x if x == F::WondersForVictory as isize => Op::OptGetWondersForVictory,
        x if x == F::RevealMap as isize => Op::OptGetRevealMap,
        x if x == F::AllowCustomCivs as isize => Op::OptGetAllowCustomCivs,
        x if x == F::LockTeams as isize => Op::OptGetLockTeams,
        x if x == F::LockSpeed as isize => Op::OptGetLockSpeed,
        x if x == F::Victory as isize => Op::OptGetVictory,
        _ => return None,
    })
}
fn opt_set(f: isize) -> Option<Op> {
    Some(match f {
        x if x == F::LoadType as isize => Op::OptSetLoadType,
        x if x == F::MapSize as isize => Op::OptSetMapSize,
        x if x == F::Resources as isize => Op::OptSetResources,
        x if x == F::EpochStart as isize => Op::OptSetEpochStart,
        x if x == F::EpochEnd as isize => Op::OptSetEpochEnd,
        x if x == F::Variant as isize => Op::OptSetVariant,
        x if x == F::Difficulty as isize => Op::OptSetDifficulty,
        x if x == F::GameSpeed as isize => Op::OptSetGameSpeed,
        x if x == F::UnitLimit as isize => Op::OptSetUnitLimit,
        x if x == F::WondersForVictory as isize => Op::OptSetWondersForVictory,
        x if x == F::RevealMap as isize => Op::OptSetRevealMap,
        x if x == F::AllowCustomCivs as isize => Op::OptSetAllowCustomCivs,
        x if x == F::LockTeams as isize => Op::OptSetLockTeams,
        x if x == F::LockSpeed as isize => Op::OptSetLockSpeed,
        x if x == F::Victory as isize => Op::OptSetVictory,
        _ => return None,
    })
}
fn player_get(f: isize) -> Option<Op> {
    Some(match f {
        x if x == F::Type as isize => Op::PlayerGetType,
        x if x == F::LoadedType as isize => Op::PlayerGetLoadedType,
        x if x == F::Slot as isize => Op::PlayerGetSlot,
        x if x == F::Color as isize => Op::PlayerGetColor,
        x if x == F::Team as isize => Op::PlayerGetTeam,
        x if x == F::StartingCitizens as isize => Op::PlayerGetStartingCitizens,
        x if x == F::IsLocal as isize => Op::PlayerGetIsLocal,
        x if x == F::IsReady as isize => Op::PlayerGetIsReady,
        x if x == F::B36 as isize => Op::PlayerGetB36,
        x if x == F::NameEmpty as isize => Op::PlayerGetNameEmpty,
        _ => return None,
    })
}
fn player_set(f: isize) -> Option<Op> {
    Some(match f {
        x if x == F::Type as isize => Op::PlayerSetType,
        x if x == F::LoadedType as isize => Op::PlayerSetLoadedType,
        x if x == F::Slot as isize => Op::PlayerSetSlot,
        x if x == F::Color as isize => Op::PlayerSetColor,
        x if x == F::Team as isize => Op::PlayerSetTeam,
        x if x == F::StartingCitizens as isize => Op::PlayerSetStartingCitizens,
        x if x == F::IsLocal as isize => Op::PlayerSetIsLocal,
        x if x == F::IsReady as isize => Op::PlayerSetIsReady,
        x if x == F::B36 as isize => Op::PlayerSetB36,
        _ => return None,
    })
}

/// The game host layer's lobby calls (ee_game won_host.rs, R6 WON lobby and network round 45: EELobbyGlueHost.cpp's
/// cases on the lobby's Rust objects).
pub mod game {
    /// `g->GetFont()->GetStringWidth(GUIString(data), 0, data->mLength)` on the game's Graphics `g`.
    pub fn text_width(g: isize, data: isize) -> isize {
        crate::widgets::graphics_string_width(g, &data as *const isize as isize)
    }

    /// A new text of the UTF-8 bytes (`GUIString(StringToWString(std::string(bytes), -1))`), one reference.
    pub fn held_utf8(bytes: &[u8]) -> isize {
        let units: Vec<u32> = String::from_utf8_lossy(bytes).chars().map(|c| c as u32).collect();
        crate::lobbytext::held_units(&units)
    }

    /// A new text of the UTF-8 bytes as [`held_utf8`] makes it, with no reference yet (`NewGUIStringData`).
    pub fn new_utf8(bytes: &[u8]) -> isize {
        let units: Vec<u32> = String::from_utf8_lossy(bytes).chars().map(|c| c as u32).collect();
        ee_won_gui::guistrobj::gstr_from_units(&units) as isize
    }

    /// `((ComboBox*)combo)->AddString(text)` (`text` a live text; None for another component).
    pub fn combo_add(combo: isize, text: isize) -> Option<isize> {
        let c = crate::widgets::combo(combo)?;
        Some(c.call(ee_won_gui::comboobj::EeWonComboCall::AddString, &text as *const isize as isize, -1, 0))
    }

    /// `LobbyMessageBox(title, text)` of two `GUIString`s' addresses (the glue's static texts; nothing without the
    /// lobby), shown, not waited for (P3-6 step 2): its caller goes on while it is up.
    pub fn message_box(title: isize, text: isize) {
        let Some(d) = crate::lobbyprv::dialog_logic() else { return };
        // readable by an external view (iced WonDialogs draws the lobby's boxes) while it is up
        let read =
            |g| crate::lobbytext::units(crate::lobbytext::of(g)).into_iter().filter_map(char::from_u32).collect();
        let shown =
            crate::lanview::push_dialog_texts(crate::lanview::LobbyDialogKind::MessageBox, read(title), read(text));
        d.begin_error(title, text, Box::new(move || drop(shown)));
    }

    /// `EE_LOBBY_STRING(name)`: the EE lobby string's `GUIString` address.
    pub fn ee_string(name: &std::ffi::CStr) -> isize {
        // SAFETY: a NUL-ended name of the table
        crate::eeresource::named(name) as isize
    }

    /// `LOBBY_STRING(row)`: the lobby resource row's `GUIString` address.
    pub fn lobby_string(row: crate::resource::EeWonLobbyRes) -> isize {
        crate::resource::string_slot(row as usize)
    }

    /// `LobbyFormatString(format, EELobbyStr(data))` (`format` a `GUIString`'s address), one reference.
    pub fn format_held(format: isize, data: isize) -> isize {
        let arg = if data == 0 { ee_won_gui::guistrobj::ee_won_gstr_empty() as isize } else { data };
        // SAFETY: a live GUIString and a GUIString view of a live text
        let t = unsafe {
            ee_won_gui::localize::ee_won_gui_localize(
                format as *const std::ffi::c_void,
                &arg as *const isize as *const std::ffi::c_void,
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        crate::lobbytext::held(t)
    }

    /// One reference fewer on a text.
    pub fn release(text: isize) {
        crate::lobbytext::release(text);
    }

    /// A text's UTF-8 bytes (`WStringToString(GUIString(data), -1)`; 0 is the empty text).
    pub fn utf8_of(data: isize) -> Vec<u8> {
        let ws = ee_won_gui::guistrobj::EE_WON_GSTR_WCHAR as u32;
        ee_won_core::guistring::narrow(&crate::lobbytext::units(data), ws)
    }

    /// `((LobbyGame*)game)->MAddr(LobbyMF::GameAddress).GetHostString(true)`.
    pub fn game_address_host(game: isize) -> Vec<u8> {
        let a = crate::modelobj::get(game, crate::modelobj::EeWonModelField::GameAddress);
        // SAFETY: the model's live address
        unsafe { (*(a as *const ee_won_net::ipobj::EeWonIpAddr)).host_string(true) }
    }

    /// `GetMyLobbyGame()->GetAddress().GetHostString(true)` (empty without a staging game).
    pub fn my_game_host() -> Vec<u8> {
        let Some(g) = crate::lobbyprv::my_game() else { return Vec::new() };
        game_address_host(g)
    }

    /// `GetMyLobbyClient()->GetName()`'s UTF-8 bytes (empty without a staging client).
    pub fn my_client_name() -> Vec<u8> {
        let Some(c) = crate::lobbyprv::my_client() else { return Vec::new() };
        crate::modelobj::text(c, crate::modelobj::ModelText::ClientName).narrow()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn run(op: Op, v: [isize; 6], answer: &dyn Fn(Op) -> isize) -> (Option<isize>, Vec<String>) {
        let log = RefCell::new(Vec::new());
        let out = |op: Op, a: isize, b: isize, _: isize, _: isize, _: isize, _: isize| {
            log.borrow_mut().push(format!("{op:?} {a} {b}"));
            answer(op)
        };
        let r = game_op(op, v, &out);
        (r, log.into_inner())
    }

    #[test]
    fn the_statements_run_in_the_original_order() {
        let (r, log) = run(Op::TextWidth, [7, 2, 9, 0, 0, 0], &|op| if op == Op::TextHeld { 40 } else { 13 });
        assert_eq!(
            (r, log),
            (Some(13), vec!["TextHeld 2 9".into(), "GfxTextWidthHeld 7 40".into(), "Release 40 0".into()])
        );
        let (r, log) = run(Op::SaveNew, [5, 0, 0, 0, 0, 0], &|op| if op == Op::SaveAlloc { 80 } else { 0 });
        assert_eq!((r, log), (Some(80), vec!["SaveAlloc 0 0".into(), "SaveSetFile 80 5".into()]));
        let (r, log) = run(Op::SaveLength, [80, 0, 0, 0, 0, 0], &|op| if op == Op::SaveLengthValue { 1234 } else { 0 });
        assert_eq!(
            (r, log),
            (Some(1234), vec!["SaveLengthClear 0 0".into(), "SaveGetLength 80 0".into(), "SaveLengthValue 0 0".into()])
        );
        let (r, log) = run(Op::SaveLoadHeader, [80, 0, 0, 0, 0, 0], &|op| (op == Op::SaveLoadFile) as isize);
        assert_eq!((r, log.len(), log[0].as_str()), (Some(1), 3, "SaveSetMajor 80 0"));
        let (_, log) = run(Op::PlayerColor, [3, 1000, 0, 0, 0, 0], &|_| 0);
        assert_eq!(
            log,
            vec!["PlayerColorGet 3 0", "PlayerColorRed 1000 0", "PlayerColorGreen 1004 0", "PlayerColorBlue 1008 0"]
        );
        let (_, log) = run(Op::LocksRelease, [0; 6], &|_| 0);
        assert_eq!(log, vec!["WorldWriteUnlock 0 0", "UiUnlockCopy 0 0"]);
        let (_, log) = run(Op::LocksRetake, [0; 6], &|_| 0);
        assert_eq!(log, vec!["UiLockCopy 0 0", "WorldWriteLock 0 0"]);
        let (_, log) = run(Op::AddResources, [0; 6], &|_| 0);
        assert_eq!((log.len(), log[0].as_str(), log[8].as_str()), (9, "ResInit 0 0", "ResDone 0 0"));
        let (r, log) = run(Op::FindDialog, [9, 1, 0, 0, 0, 0], &|_| 55);
        assert_eq!((r, log), (Some(55), vec!["FindConnectDialog 9 0".into()]));
        let (_, log) = run(Op::FindDialog, [9, 0, 0, 0, 0, 0], &|_| 55);
        assert_eq!(log, vec!["FindFileDialog 9 0"]);
        let (_, log) = run(Op::DeleteCommunications, [0; 6], &|_| 0);
        assert_eq!(log, vec!["CommDelete 0 0", "CommClear 0 0"]);
        assert_eq!(run(Op::MyGame, [0; 6], &|_| 0).0, None);
    }

    #[test]
    fn the_fields_are_one_op_each() {
        let (r, log) = run(Op::OptionsField, [70, F::MapSize as isize, 0, 0, 0, 0], &|_| 4);
        assert_eq!((r, log), (Some(4), vec!["OptGetMapSize 70 0".into()]));
        let (r, log) = run(Op::OptionsField, [70, F::MapTypeIndex as isize, 0, 0, 0, 0], &|_| 6);
        assert_eq!((r, log), (Some(6), vec!["MapIndexClear 0 0".into(), "OptGetMapTypeIndex 70 0".into()]));
        // the original's default cases: 0 and no statement
        assert_eq!(run(Op::OptionsField, [70, F::LoadType as isize, 0, 0, 0, 0], &|_| 6), (Some(0), vec![]));
        assert_eq!(run(Op::OptionSet, [F::MapTypeIndex as isize, 3, 0, 0, 0, 0], &|_| 6), (Some(0), vec![]));
        assert_eq!(run(Op::PlayerSet, [F::NameEmpty as isize, 3, 0, 0, 0, 0], &|_| 6), (Some(0), vec![]));
        assert_eq!(run(Op::OptionsPlayer, [70, 2, F::Victory as isize, 0, 0, 0], &|_| 6), (Some(0), vec![]));
        let (r, log) = run(Op::OptionsPlayer, [70, 2, F::Team as isize, 0, 0, 0], &|op| {
            if op == Op::OptionsPlayerAt {
                900
            } else {
                3
            }
        });
        assert_eq!((r, log), (Some(3), vec!["OptionsPlayerAt 70 2".into(), "PlayerGetTeam 900 0".into()]));
        let (_, log) = run(Op::OptionSet, [F::LoadType as isize, 5, 0, 0, 0, 0], &|_| 0);
        assert_eq!(log, vec!["OptSetLoadType 5 0"]);
        let (_, log) = run(Op::PlayerSet, [F::B36 as isize, 1, 0, 0, 0, 0], &|_| 0);
        assert_eq!(log, vec!["PlayerSetB36 1 0"]);
        // every field of the options reads through its own op
        for f in F::MapSize as isize..=F::Victory as isize {
            assert!(opt_get(f).is_some() && opt_set(f).is_some());
        }
        for f in F::Type as isize..=F::B36 as isize {
            assert!(player_get(f).is_some() && player_set(f).is_some());
        }
        assert!(player_get(F::NameEmpty as isize).is_some());
    }
}
