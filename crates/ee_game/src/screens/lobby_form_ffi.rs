//! The lobby's host over the C++ calls (`lobby_form.rs`; `UI Events/EEScreens.cpp`), its state and the functions the
//! user interface thread calls (`EEUserInterface.cpp`'s posted lobby updates). The lobby's form (26) is model-backed
//! (`lobby_model.rs`): its controls are the iced runtime's model, its screen on the screen stack.
// `c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the host's `u32` stay
#![allow(clippy::unnecessary_cast)]

use std::sync::Mutex;

use crate::screens::lobby_form::*;
use crate::screens::lobby_model::{check_label, on_lobby, ControlOp, LobbyAct};
use crate::screens::menus::{
    EE_SCREENS_OP_ENTITY_INDEX, EE_SCREENS_TEXT_EDIT, EE_SCREENS_TEXT_LABEL, EE_SCREENS_TEXT_STRING,
};
use crate::screens::menus_ffi::Form;
use crate::screens::scenario_screens_ffi::ee_screenscpp_form;
use crate::screens::settings_form::{EE_SCREENS_TEXT_COMBO_APPEND, EE_SCREENS_TEXT_COMBO_INSERT};

/// The lobby's state (the UI thread's; locked only around its own reads and writes).
static LOBBY: Mutex<LobbyForm> = Mutex::new(LobbyForm::new());

/// The posted event that opens the lobby's form (the session's `OpenForm(kFormLobby)`: the top form swapped for it;
/// the form is model-backed, so it has no form object to post).
pub(crate) const EE_SCREENS_LE_OPEN_FORM: u32 = 0x1a28;

/// The form's events' runs at most a call (a fired event may fire another).
const FIRED_LIMIT: usize = 256;

/// `f` on the lobby's host over `host` (the event's form and entity; `entity`, the control the event came from, by
/// its index); then the trigger events the form's controls fired, each on its control.
fn on_model<R>(host: &mut Form, entity: u32, f: impl FnOnce(&mut dyn LobbyHost) -> R) -> R {
    let event_is_lobby = host.0.is_null()
        || ee_ui::direct::form_call(host.0, ee_ui::formobj::EeUiFormCall::FormId, 0, 0) as u32 != LE_FORM_LOAD;
    let r = f(&mut LobbyFormHost { game: Form(host.0, host.1), entity, event_is_lobby });
    for _ in 0..FIRED_LIMIT {
        let Some((event, control)) = crate::iced_ui::with_lobby(|m| m.fired.pop_front()) else { break };
        let mut h = LobbyFormHost::new(control);
        crate::screens::lobby_form::dispatch(&mut h, &LOBBY, event);
    }
    r
}

/// One of the lobby's events; false for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> bool {
    dispatch_on(host, event, 0)
}

/// One of the lobby's events from its control `entity` (an index); false for another form's.
pub(crate) fn dispatch_on(host: &mut Form, event: u32, entity: u32) -> bool {
    if event == EE_SCREENS_LE_OPEN_FORM {
        open(true);
        return true;
    }
    is_lobby_event(event) && on_model(host, entity, |h| crate::screens::lobby_form::dispatch(h, &LOBBY, event))
}

/// The form's open event set (`SetEvent`).
pub(crate) fn set_open_event(event: u32) {
    crate::iced_ui::with_lobby(|m| m.open_event = event);
}

/// The session's `OpenForm(kFormLobby)`, posted to the UI thread (the form has no object to post).
pub(crate) fn post_open() {
    let mut host = Form(core::ptr::null_mut(), core::ptr::null_mut());
    host.op(crate::screens::save_load::EE_SCREENS_OP_POST_EVENT, EE_SCREENS_LE_OPEN_FORM, 0, 0, 0);
}

/// The single player server's `Push(kFormLobby)`: at once, as the manager's push was (the server's lobby updates
/// that follow find the form current).
pub(crate) fn push() {
    open(false);
}

/// The form opened (`OpenForm`: the toolkit's top form swapped for it; `Push`: pushed on it): its controls as their
/// table rows have them, the screen pushed on the screen stack, its open event.
fn open(swap: bool) {
    let event = crate::iced_ui::with_lobby(|m| {
        m.reset();
        m.open_event
    });
    if crate::iced_ui::nav_top_form() != Some(LE_FORM_LOBBY) {
        if swap && !crate::iced_ui::nav_pop() {
            let manager = ee_ui::direct::manager_of(core::ptr::null_mut());
            ee_ui::direct::manager_call(manager, ee_ui::managerobj::EeUiManagerCall::Pop, 0, 0, 0);
        }
        crate::iced_ui::nav_push(LE_FORM_LOBBY);
    }
    if event != 0 {
        dispatch(&mut Form(core::ptr::null_mut(), core::ptr::null_mut()), event);
    }
}

/// A control of the form picked, checked or clicked as a person does (the fixture's commands): the control's
/// trigger event run.
pub(crate) fn act(control: u32, act: LobbyAct) {
    crate::iced_ui::with_lobby(|m| match act {
        LobbyAct::Pick(line) => {
            m.pick(control, line);
        }
        LobbyAct::Check(checked) => m.check(control, checked),
        LobbyAct::Click => m.click(control),
    });
    on_model(&mut Form(core::ptr::null_mut(), core::ptr::null_mut()), 0, |_| ());
}

/// A combo box's line set without its event (the screen's own pick runs the event itself).
pub(crate) fn set_line(control: u32, line: u32) {
    crate::iced_ui::with_lobby(|m| {
        m.apply(ControlOp::Select { control, line });
    });
}

/// A check box set without its event.
pub(crate) fn set_checked(control: u32, checked: bool) {
    crate::iced_ui::with_lobby(|m| m.control(control).checked = checked);
}

/// The lobby's host: the form's controls are the model's (`lobby_model.rs`, the iced runtime's, one leaf op at a
/// time), everything else (the game's calls, the load screen's form 4) the screens' host's, on the event's form
/// and entity (`game`). `entity` is the control a lobby event came from (its index); `event_is_lobby`, whether the
/// event's form is the lobby's.
pub(crate) struct LobbyFormHost {
    game: Form,
    entity: u32,
    event_is_lobby: bool,
}

impl LobbyFormHost {
    /// The host outside an event (an event of control `entity`'s, or 0).
    pub(crate) fn new(entity: u32) -> LobbyFormHost {
        LobbyFormHost { game: Form(core::ptr::null_mut(), core::ptr::null_mut()), entity, event_is_lobby: true }
    }

    /// The screens' host on form `form` (the event's: [`LE_FORM_EVENT`]; the same entity).
    fn on(&self, form: u32) -> Form {
        if form == LE_FORM_EVENT {
            Form(self.game.0, self.game.1)
        } else {
            Form(ee_screenscpp_form(form), self.game.1)
        }
    }
}

impl LobbyHost for LobbyFormHost {
    fn call(&mut self, form: u32, op: u32, a: u32, b: u32, c: u32, d: u32) -> u32 {
        if on_lobby(form, self.event_is_lobby) {
            if op == EE_SCREENS_OP_ENTITY_INDEX {
                return self.entity;
            }
            if let Ok(control_op) = ControlOp::try_from((op, [a, b, c, d])) {
                return crate::iced_ui::with_lobby(|m| m.apply(control_op));
            }
        }
        self.on(form).op(op, a, b, c, d)
    }
    fn text(&mut self, form: u32, which: u32, arg: u32) -> Vec<u8> {
        self.text_checked(form, which, arg).unwrap_or_default()
    }
    fn text_checked(&mut self, form: u32, which: u32, arg: u32) -> Option<Vec<u8>> {
        if on_lobby(form, self.event_is_lobby) {
            if which == EE_SCREENS_TEXT_EDIT {
                return Some(crate::iced_ui::with_lobby(|m| m.control(arg).text.clone()));
            }
            if which == EE_SCREENS_TEXT_LE_CHECK_LABEL {
                return check_label(arg).map(|id| self.string(id));
            }
        }
        self.on(form).get_checked(which, arg)
    }
    fn put_text(&mut self, form: u32, which: u32, arg: u32, text: &[u8]) -> u32 {
        if on_lobby(form, self.event_is_lobby) {
            let put = |m: &mut crate::screens::lobby_model::LobbyControls| match which {
                EE_SCREENS_TEXT_LABEL => m.control(arg).text = text.to_vec(),
                EE_SCREENS_TEXT_COMBO_APPEND => m.control(arg).append(text),
                // (control << 16 | line)
                _ => m.control(arg >> 16).insert(arg & 0xffff, text),
            };
            if matches!(which, EE_SCREENS_TEXT_LABEL | EE_SCREENS_TEXT_COMBO_APPEND | EE_SCREENS_TEXT_COMBO_INSERT) {
                crate::iced_ui::with_lobby(put);
                return 0;
            }
        }
        self.on(form).put(which, arg, text)
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        self.game.get(EE_SCREENS_TEXT_STRING, id)
    }
    fn selection(&mut self, form: u32, control: u32) -> (bool, u32) {
        if on_lobby(form, self.event_is_lobby) {
            return crate::iced_ui::with_lobby(|m| m.control(control).current());
        }
        let (result, out) = crate::screens::screens_more_calls::selection(
            &mut crate::screens::game_cpp::Ffi,
            self.on(form).0 as usize,
            control,
            false,
        );
        (result == 0, out)
    }
    fn player(&mut self, source: u32, index: u32) -> LobbyPlayer {
        crate::screens::lobby_calls::player(&mut crate::screens::game_cpp::Ffi, source, index)
    }
    fn put_player(&mut self, source: u32, index: u32, player: &LobbyPlayer) {
        crate::screens::lobby_calls::put_player(&mut crate::screens::game_cpp::Ffi, source, index, player)
    }
    fn options(&mut self, source: u32) -> EeScreensLobbyOptionsRecord {
        crate::screens::lobby_calls::options(&mut crate::screens::game_cpp::Ffi, source)
    }
}

/// `LobbyUpdatePlayer`: the given parts (`LobbyShowPlayer`'s flags) of one slot's row.
pub fn ee_screens_lobby_update_player(slot: i32, flags: i32) {
    on_model(&mut Form(core::ptr::null_mut(), core::ptr::null_mut()), 0, |h| update_player(h, &LOBBY, slot, flags));
}

/// `LobbyUpdateGameOptions`: the lobby's game options redrawn.
pub fn ee_screens_lobby_update_game_options() {
    on_model(&mut Form(core::ptr::null_mut(), core::ptr::null_mut()), 0, |h| update_game_options(h));
}

/// `LobbyUpdateForm`: the lobby's end epoch, its events and its controls enabled.
pub fn ee_screens_lobby_update_form() {
    on_model(&mut Form(core::ptr::null_mut(), core::ptr::null_mut()), 0, |h| update_form(h, &LOBBY));
}

/// `LobbyShowTransferProgress`: a client's file transfer on its row.
pub fn ee_screens_lobby_show_transfer_progress(slot: u8, progress: u8) {
    on_model(&mut Form(core::ptr::null_mut(), core::ptr::null_mut()), 0, |h| show_transfer_progress(h, slot, progress));
}

/// An option of the lobby's options (`EEMGameOptions`' numbers, `EE_SCREENS_OPTION_*`; 0 the load type, 17 the
/// victory flag) set to `value` (the C++ `long`'s: truncated to `c_long`; a flag is set when non-zero).
pub fn ee_screens_lobby_set_option(option: u32, value: i64) {
    use crate::screens::lobby_options::*;
    let o = crate::gamecpp::records::lobby_options();
    let v = value as i32;
    let on = v != 0;
    match option as i32 {
        0 => o.mLoadType = v as u32,
        EE_SCREENS_OPTION_MAP_SIZE => o.mMapSize = v as u32,
        EE_SCREENS_OPTION_RESOURCES => o.mResources = v as u32,
        EE_SCREENS_OPTION_EPOCH_START => o.mEpochStart = v,
        EE_SCREENS_OPTION_EPOCH_END => o.mEpochEnd = v,
        EE_SCREENS_OPTION_UNIT_LIMIT => o.mUnitLimit = v as u32,
        EE_SCREENS_OPTION_WONDERS => o.mWondersForVictory = v as u32,
        EE_SCREENS_OPTION_VARIANT => o.mVariant = v as u32,
        EE_SCREENS_OPTION_DIFFICULTY => o.mDifficulty = v as u32,
        EE_SCREENS_OPTION_SPEED => o.mGameSpeed = v as u32,
        EE_SCREENS_OPTION_RECORD_GAMES => o.mRecordGames = on,
        EE_SCREENS_OPTION_CUSTOM_CIVS => o.mAllowCustomCivs = on,
        EE_SCREENS_OPTION_REVEAL_MAP => o.mRevealMap = on,
        EE_SCREENS_OPTION_LOCK_TEAMS => o.mLockTeams = on,
        EE_SCREENS_OPTION_LOCK_SPEED => o.mLockSpeed = on,
        EE_SCREENS_OPTION_CHEAT_CODES => o.mCheatCodes = on,
        17 => o.mVictory = on,
        _ => {}
    }
}
