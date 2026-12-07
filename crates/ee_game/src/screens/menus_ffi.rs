//! `extern "C"` for the screens that are Rust's whole (`menus.rs`, `settings_form.rs`): `EEScreenEvent::ProcessEvent`'s
//! dispatch, the control-event table, the menus' state, and the host over the C++ calls (`ee_screenscpp_*`,
//! `UI Events/EEScreens.cpp`).
#![allow(clippy::missing_safety_doc)]

use core::ffi::c_void;
use std::sync::Mutex;

use crate::screens::menus::*;
use crate::screens::single_player::EeScreensSinglePlayerSlot;

/// The menus' state (the UI thread's; locked only around its own reads and writes).
pub(crate) static MENUS: Mutex<Menus> = Mutex::new(Menus {
    descriptions: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
    first_scenarios: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
});

/// The event's form and entity (`UIForm*`, `UIEntity*`).
pub(crate) struct Form(pub(crate) *mut c_void, pub(crate) *mut c_void);

impl Form {
    pub(crate) fn op(&mut self, op: u32, a: u32, b: u32, c: u32, d: u32) -> u32 {
        if let Some(r) = crate::screens::ui_objects_ffi::screens(op, a, b) {
            return r;
        }
        if let Some(r) = crate::screens::ui_direct::screens(op, a, b) {
            return r;
        }
        if let Some(r) = crate::screens::toolkit::op(self.0, self.1, op, a, b, c, d) {
            return r;
        }
        let begun = crate::screens::sgvw::begin();
        if let Some(r) = crate::screens::game_view::op(self, op, a, b) {
            if let Some(g) = begun {
                crate::screens::sgvw::record(g, &format!("V {op} {a} {b} -> {r}"));
            }
            return r;
        }
        if op == crate::screens::main_game::EE_SCREENS_GAME_MG_CLOCK
            || op == crate::screens::main_game::EE_SCREENS_GAME_MG_SET_CLOCK
        {
            // the main game form's mClockMode (its record: main_form_fields)
            if let Some(rec) = crate::screens::main_form_fields::record(self.0) {
                // SAFETY: the main game form's events run on its live form
                let rec = unsafe { &mut *rec };
                if op == crate::screens::main_game::EE_SCREENS_GAME_MG_SET_CLOCK {
                    rec.mClockMode = a as i32;
                    return 0;
                }
                return rec.mClockMode as u32;
            }
        }
        if let Some(m) =
            crate::screens::hud_sends::screens(op, a, b, c, d, crate::screens::hud_views::current_player_index)
        {
            let r = crate::screens::hud_sends::send(&m);
            return if crate::screens::hud_sends::screens_answers(op) { r as u32 } else { 0 };
        }
        // the cases that are Rust's over the C++ shims (game_calls.rs), else the C++ host
        let moved =
            crate::screens::game_calls::call(&mut crate::screens::game_cpp::Ffi, self.0 as usize, op, a, b, c, d);
        // (the original C++ host's cases are screens_calls.rs'; an op that is none of them answers 0)
        let r = moved.unwrap_or(0);
        if let Some(g) = begun.filter(|_| crate::screens::sgvw::HOST_WORLD_OPS.contains(&op)) {
            crate::screens::sgvw::record(g, &format!("C {op} {a} {b} {c} {d} -> {r}"));
        }
        r
    }
    /// A text, `None` when the host says it is missing (`usize::MAX`).
    pub(crate) fn get_checked(&mut self, which: u32, arg: u32) -> Option<Vec<u8>> {
        if let Some(t) = crate::screens::toolkit::text(self.0, which, arg) {
            return Some(t);
        }
        let begun = crate::screens::sgvw::begin();
        if let Some(t) = crate::screens::game_view::text(self, which, arg) {
            if let Some(g) = begun {
                crate::screens::sgvw::record(g, &format!("T {which} {arg} -> {}", crate::screens::sgvw::quote(&t)));
            }
            return Some(t);
        }
        if let Some(t) =
            crate::screens::game_texts::text(&mut crate::screens::game_cpp::Ffi, self.0 as usize, which, arg)
        {
            return t;
        }
        // (the original C++ host's cases are texts_calls.rs'; a text that is none of them is empty)
        crate::screens::texts_calls::text(&mut crate::screens::game_cpp::Ffi, self.0 as usize, which, arg)
            .unwrap_or(Some(Vec::new()))
    }
    pub(crate) fn get(&mut self, which: u32, arg: u32) -> Vec<u8> {
        self.get_checked(which, arg).unwrap_or_default()
    }
    pub(crate) fn put(&mut self, which: u32, arg: u32, text: &[u8]) -> u32 {
        if let Some(r) = crate::screens::toolkit::put_text(self.0, which, arg, text) {
            return r;
        }
        if let Some(r) =
            crate::screens::game_texts::put(&mut crate::screens::game_cpp::Ffi, self.0 as usize, which, arg, text)
        {
            return r;
        }
        crate::screens::texts_calls::put(&mut crate::screens::game_cpp::Ffi, self.0 as usize, which, arg, text)
            .unwrap_or(0)
    }
}

impl crate::screens::custom_campaign::CustomCampaignHost for Form {
    fn set_trigger(&mut self, form: u32, control: u32, trigger: u32, event: u32) {
        self.op(EE_SCREENS_OP_TRIGGER, form, control, trigger, event);
    }
    fn set_open_event(&mut self, form: u32, event: u32) {
        self.op(EE_SCREENS_OP_OPEN_EVENT, form, event, 0, 0);
    }
    fn set_close_event(&mut self, form: u32, event: u32) {
        self.op(EE_SCREENS_OP_CLOSE_EVENT, form, event, 0, 0);
    }
    fn call(&mut self, op: u32, a: u32, b: u32, c: u32) -> u32 {
        self.op(op, a, b, c, 0)
    }
    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        self.get(which, arg)
    }
    fn put_text(&mut self, which: u32, arg: u32, text: &[u8]) -> u32 {
        self.put(which, arg, text)
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        self.get(EE_SCREENS_TEXT_STRING, id)
    }
    fn string_checked(&mut self, id: u32) -> Option<Vec<u8>> {
        self.get_checked(EE_SCREENS_TEXT_STRING_CHECKED, id)
    }
}

impl MenuHost for Form {
    fn push(&mut self, form: u32) {
        self.op(EE_SCREENS_OP_PUSH, form, 0, 0, 0);
    }
    fn pop(&mut self) {
        self.op(EE_SCREENS_OP_POP, 0, 0, 0, 0);
    }
    fn switch_to(&mut self, form: u32) {
        self.op(EE_SCREENS_OP_SWITCH, form, 0, 0, 0);
    }
    fn set_open_event(&mut self, form: u32, event: u32) {
        self.op(EE_SCREENS_OP_OPEN_EVENT, form, event, 0, 0);
    }
    fn show(&mut self, control: u32, mode: u32) {
        self.op(EE_SCREENS_OP_SHOW, control, mode, 0, 0);
    }
    fn set_label(&mut self, control: u32, text: &[u8]) {
        self.put(EE_SCREENS_TEXT_LABEL, control, text);
    }
    fn edit_text(&mut self, control: u32) -> Vec<u8> {
        self.get(EE_SCREENS_TEXT_EDIT, control)
    }
    fn set_edit_text(&mut self, control: u32, text: &[u8]) {
        self.put(EE_SCREENS_TEXT_EDIT, control, text);
    }
    fn add_hot_key(&mut self, key: u32, m1: u32, m2: u32, event: u32) {
        self.op(EE_SCREENS_OP_HOT_KEY, key, m1, m2, event);
    }
    fn set_close_event(&mut self, form: u32, event: u32) {
        self.op(EE_SCREENS_OP_CLOSE_EVENT, form, event, 0, 0);
    }
    fn set_trigger(&mut self, form: u32, control: u32, trigger: u32, event: u32) {
        self.op(EE_SCREENS_OP_TRIGGER, form, control, trigger, event);
    }
    fn open_form(&mut self, form: u32) {
        self.op(EE_SCREENS_OP_OPEN_FORM, form, 0, 0, 0);
    }
    fn entity_index(&mut self) -> u32 {
        self.op(EE_SCREENS_OP_ENTITY_INDEX, 0, 0, 0, 0)
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        self.get(EE_SCREENS_TEXT_STRING, id)
    }
    fn string_checked(&mut self, id: u32) -> Option<Vec<u8>> {
        self.get_checked(EE_SCREENS_TEXT_STRING_CHECKED, id)
    }
    fn message(&mut self, text: &[u8], last: bool) {
        self.put(EE_SCREENS_TEXT_MESSAGE, last as u32, text);
    }
    fn set_label_lines(&mut self, form: u32, control: u32, text: &[u8]) {
        self.put(EE_SCREENS_TEXT_LABEL_LINES, form << 16 | control, text);
    }
    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        self.get(which, arg)
    }
    fn set_campaign(&mut self, which: u32, text: &[u8]) {
        self.put(which, 0, text);
    }
    fn campaign_info(&mut self, name: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        if self.put(EE_SCREENS_TEXT_CAMPAIGN_LOAD, 0, name) == 0 {
            return None;
        }
        Some((self.get(EE_SCREENS_TEXT_CAMPAIGN_LOADED, 0), self.get(EE_SCREENS_TEXT_CAMPAIGN_CIV, 0)))
    }
    fn set_player_name(&mut self, name: &[u8]) {
        self.put(EE_SCREENS_TEXT_PLAYER, 0, name);
    }
    fn call_with(&mut self, op: u32, arg: u32) {
        self.op(op, arg, 0, 0, 0);
    }
    fn lobby_fill(&mut self, slots: &[EeScreensSinglePlayerSlot; 16], human: &[u8], computer: &[u8]) {
        crate::screens::lobby_calls::fill(&mut crate::screens::game_cpp::Ffi, slots, human, computer)
    }
    fn start_local_server(&mut self, human: &[u8]) {
        self.put(EE_SCREENS_TEXT_SERVER, 0, human);
    }
}

/// `EEScreenEvent::ProcessEvent`: the screen event `event` on `form` (`UIForm*`) from `entity`; `kErrorOK` (0).
pub unsafe fn ee_screens_event(event: u32, form: *mut c_void, entity: *mut c_void) -> i32 {
    let mut host = Form(form, entity);
    // (first: its posted loads' codes carry a slot in bits 16..23)
    if let Some(result) = crate::screens::civ_choice_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::campaign_editor_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::scenario_editor_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::splash_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::post_game_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::settings_form_ffi::dispatch(&mut host, event) {
        return result;
    }
    if crate::screens::custom_campaign::dispatch(&mut host, event) {
        return 0;
    }
    if crate::screens::save_load_ffi::dispatch(&mut host, event) {
        return 0;
    }
    if crate::screens::scenario_screens_ffi::dispatch(&mut host, event) {
        return 0;
    }
    if crate::screens::lobby_form_ffi::dispatch(&mut host, event) {
        return 0;
    }
    if let Some(result) = crate::screens::main_game_options_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::main_game_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::chat_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::hot_keys_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::diplomacy_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::camera_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::civ_builder_ffi::dispatch(&mut host, event) {
        return result;
    }
    if let Some(result) = crate::screens::debug_sound_ffi::dispatch(&mut host, event) {
        return result;
    }
    dispatch(&mut host, &MENUS, event);
    0
}
