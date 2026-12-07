//! `extern "C"` for the main game form's per-frame work (`main_form.rs`). The host is `ee_screenscpp_main_form`
//! (`User Interface Thread/EEUIFMainGame.cpp`): `call` is its record of one call (the form, the picked unit, the
//! held text, the chat line's colour, name, text and flags, the dialog message).

use core::ffi::c_void;

use crate::screens::main_form::{
    self, EeScreensMainFormIo, FormHost, EE_SCREENS_MF_OP_PREVIEW_WALL, EE_SCREENS_MF_OP_TEXT_GET,
    EE_SCREENS_MF_OP_TEXT_SET,
};

struct Host(*mut c_void);

impl Host {
    /// The call record's form (`EEUIFMGFormCall::mForm`, its first member: an `EEUIFMainGame*`).
    fn form(&self) -> *mut c_void {
        // SAFETY: the host's live call record, whose first member is the form (EEUIFMainGame.cpp asserts it)
        unsafe { *(self.0 as *const *mut c_void) }
    }
}

impl FormHost for Host {
    fn op(&mut self, op: u32, a: i64, b: i64, io: &mut EeScreensMainFormIo) -> i64 {
        if let Some(rec) = crate::screens::main_form_fields::record(self.form()) {
            // SAFETY: the call's live form's record; no call out while the reference lives
            if let Some(r) = crate::screens::main_form_fields::op(unsafe { &mut *rec }, op, a, b) {
                return r;
            }
        }
        if let Some(r) = crate::screens::hud_views::main_form(op, a) {
            return r;
        }
        if op == crate::screens::mouse_modes::EE_SCREENS_MF_OP_MD_UNIT
            || op == crate::screens::mouse_modes::EE_SCREENS_MF_OP_MD_FIRST_FIELD
        {
            // SAFETY: the host's live call record
            let (picked, first) = unsafe { crate::screens::hud_direct::picked_and_first(self.0.cast()) };
            if let Some(r) = crate::screens::hud_views::mouse_mode(op, a, picked, first) {
                return r;
            }
        }
        if let Some(r) = crate::screens::ui_direct::main_form(op, a, b) {
            return r;
        }
        if let Some(r) = crate::screens::hud_views::main_form_toolkit(self.form(), op, a, b) {
            return r;
        }
        // SAFETY: the host's live call record (its head's layout asserted in EEUIFMainGame.cpp)
        if let Some(r) = unsafe { crate::screens::hud_direct::main_form(self.0.cast(), op, a, b, io) } {
            return r;
        }
        if op == crate::screens::mouse_modes::EE_SCREENS_MF_OP_MD_SEND {
            if let Some(m) = crate::screens::hud_sends::mouse_mode(a, b, io) {
                crate::screens::hud_sends::send(&m);
                return 0;
            }
        }
        // the command buttons' ops: Rust over the C++ shims (status_button_calls.rs)
        if op >= crate::screens::status_button::EE_SCREENS_MF_OP_SB {
            let sb = op - crate::screens::status_button::EE_SCREENS_MF_OP_SB;
            let rec = self.0 as usize;
            return crate::screens::status_button_calls::call(
                &mut crate::screens::game_cpp::Ffi,
                rec,
                sb,
                a,
                b,
                io.n[0],
            );
        }
        if let Some(r) =
            crate::screens::main_form_calls::call(&mut crate::screens::game_cpp::Ffi, self.0 as usize, op, a, b, io)
        {
            return r;
        }
        // (the original C++ host's cases are main_form_calls.rs'; an op that is none of them answers 0)
        0
    }
    fn set_text(&mut self, text: &[u8]) {
        let mut io = EeScreensMainFormIo::default();
        self.op(EE_SCREENS_MF_OP_TEXT_SET, text.len() as i64, text.as_ptr() as i64, &mut io);
    }
    fn text(&mut self) -> Vec<u8> {
        let mut io = EeScreensMainFormIo::default();
        let len = self.op(EE_SCREENS_MF_OP_TEXT_GET, 0, 0, &mut io).max(0) as usize;
        let mut out = vec![0u8; len];
        self.op(EE_SCREENS_MF_OP_TEXT_GET, len as i64, out.as_mut_ptr() as i64, &mut io);
        out
    }
    fn preview_wall(&mut self, tiles: &[[i32; 2]]) {
        let mut io = EeScreensMainFormIo::default();
        self.op(EE_SCREENS_MF_OP_PREVIEW_WALL, tiles.len() as i64, tiles.as_ptr() as i64, &mut io);
    }
}

/// One of the form's host ops (`EE_SCREENS_MF_OP_*`) over the host's call record `call`, answered as the form's
/// own calls are (the Rust answers first, then the C++ host): the command buttons' form ops go here.
pub(crate) fn op(call: *mut c_void, op: u32, a: i64, b: i64, io: &mut EeScreensMainFormIo) -> i64 {
    Host(call).op(op, a, b, io)
}

/// `EEUIFMainGame::CopyData` over the host's call record: `UIForm::CopyData`'s result.
pub fn ee_screens_main_form_copy_data(call: *mut c_void) -> i64 {
    main_form::copy_data(&mut Host(call))
}

/// `EEUIFMainGame::DisplayChatLine` of the host's call record's colour, name, text and flags.
pub fn ee_screens_main_form_chat_line(call: *mut c_void) {
    main_form::display_chat_line(&mut Host(call));
}

/// `EEUIFMainGame::ShowInformation` of the host's call record's dialog message.
pub fn ee_screens_main_form_show_information(call: *mut c_void) {
    main_form::show_information(&mut Host(call));
}

/// `EEUIFMainGame`'s constructor after `UIForm`'s, over the host's call record (it reads no control).
pub fn ee_screens_main_form_construct(call: *mut c_void) {
    main_form::construct(&mut Host(call));
}

/// `EEUIFMainGame`'s constructor body: the form's record registered (`fields`, its `EeScreensMainFormFields` base),
/// then the construction (`ee_screens_main_form_construct`; `call`'s first word is the form).
///
/// # Safety
/// `call` is the constructor's live call record.
pub unsafe fn ee_screens_main_form_new(
    call: *mut c_void,
    fields: &mut crate::screens::main_form_fields::EeScreensMainFormFields,
) {
    // SAFETY: the contract (the record's first word is the form)
    let form = unsafe { *(call as *const *mut c_void) };
    crate::screens::main_form_fields::ee_screens_main_form_fields(form, fields);
    ee_screens_main_form_construct(call);
}

/// `EEUIFMainGame::SetUIState(state)`.
pub fn ee_screens_main_form_ui_state(call: *mut c_void, state: i64) {
    main_form::set_ui_state(&mut Host(call), state);
}

/// `form->SetUIState(state)` from Rust (`EEUIFMGFormCall(form)`: a call record of the form alone, its three strings
/// empty; nothing for a NULL form).
#[cfg(not(test))]
pub(crate) fn set_ui_state_of(form: *mut c_void, state: i64) {
    use crate::screens::hud_direct::{EeScreensFormCallObjects, FormCallHead};
    use ee_base::ustring::{ee_uwstring_delete, ee_uwstring_new, EeUWideStringObj};
    let wide = || EeUWideStringObj { rec: ee_uwstring_new() };
    // SAFETY: the objects are pointers and integers (all NULL / 0 but the form)
    let mut o: EeScreensFormCallObjects = unsafe { core::mem::zeroed() };
    o.mForm = form;
    let mut call = FormCallHead { o, text: wide(), name: wide(), chat: wide() };
    ee_screens_main_form_ui_state(core::ptr::from_mut(&mut call).cast(), state);
    // SAFETY: the three records made above, not used again
    unsafe {
        ee_uwstring_delete(call.text.rec);
        ee_uwstring_delete(call.name.rec);
        ee_uwstring_delete(call.chat.rec);
    }
}

/// `form->Rust(which, a)` (an `EE_SCREENS_MF_DO_*` member) from Rust, on a call record of the form alone (as
/// [`set_ui_state_of`]).
#[cfg(not(test))]
pub(crate) fn member_of(form: *mut c_void, which: u32, a: i64) -> i64 {
    use crate::screens::hud_direct::{EeScreensFormCallObjects, FormCallHead};
    use ee_base::ustring::{ee_uwstring_delete, ee_uwstring_new, EeUWideStringObj};
    let wide = || EeUWideStringObj { rec: ee_uwstring_new() };
    // SAFETY: the objects are pointers and integers (all NULL / 0 but the form)
    let mut o: EeScreensFormCallObjects = unsafe { core::mem::zeroed() };
    o.mForm = form;
    let mut call = FormCallHead { o, text: wide(), name: wide(), chat: wide() };
    let r = ee_screens_main_form_member(core::ptr::from_mut(&mut call).cast(), which, a);
    // SAFETY: the three records made above, not used again
    unsafe {
        ee_uwstring_delete(call.text.rec);
        ee_uwstring_delete(call.name.rec);
        ee_uwstring_delete(call.chat.rec);
    }
    r
}

/// `EEUIFMainGame::SetEntityGroup(group)`.
pub fn ee_screens_main_form_entity_group(call: *mut c_void, group: i64) {
    main_form::set_entity_group(&mut Host(call), group);
}

/// `EEUIFMainGame::BuildUnit(unit, tech)`.
pub fn ee_screens_main_form_build_unit(call: *mut c_void, unit: i64, tech: i64) {
    main_form::build_unit(&mut Host(call), unit, tech);
}

/// The start of a mode: `StartGate(tech)` (kind 0), `StartWall(tech)` (1), `StartCalamity(tech)` (2),
/// `StartFlare()` (3), `StartPatrol()` (4).
pub fn ee_screens_main_form_start(call: *mut c_void, kind: u32, tech: i64) {
    let h = &mut Host(call);
    match kind {
        0 => main_form::start_gate(h, tech),
        1 => main_form::start_wall(h, tech),
        2 => main_form::start_calamity(h, tech),
        3 => main_form::start_targeting(h, main_form::EE_SCREENS_MF_STATE_FLARE),
        _ => main_form::start_targeting(h, main_form::EE_SCREENS_MF_STATE_PATROL),
    }
}

/// `EEUIFMainGame::Rust(which, a)`: the member `which` (`EE_SCREENS_MF_DO_*`) with its argument; `DrawPolygons`'
/// answer, else 0.
pub fn ee_screens_main_form_member(call: *mut c_void, which: u32, a: i64) -> i64 {
    main_form::member(&mut Host(call), which, a)
}

/// `EEUIBuildWall::Update(x, y)` over the host's call record (its placement held) and the wall's members.
///
/// # Safety
/// `call` is the host's call record; `wall` the placement's live members.
pub unsafe fn ee_screens_wall_update(
    call: *mut c_void,
    wall: *mut crate::screens::mouse_modes::EeScreensBuildWallFields,
    x: f32,
    y: f32,
) {
    crate::screens::mouse_modes::wall_update(&mut Host(call), &crate::screens::hud_ctl::Rec::new(wall), x, y)
}

/// `EEUIBuildGate::Update(x, y)` over the host's call record (its placement held) and the gate's members.
///
/// # Safety
/// `call` is the host's call record; `gate` the placement's live members.
pub unsafe fn ee_screens_gate_update(
    call: *mut c_void,
    gate: *mut crate::screens::mouse_modes::EeScreensBuildGateFields,
    x: f32,
    y: f32,
) {
    crate::screens::mouse_modes::gate_update(&mut Host(call), &crate::screens::hud_ctl::Rec::new(gate), x, y)
}
